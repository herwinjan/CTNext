//! The door of the running CTnext for `ctnext --mcp`: a socket in CTnext's own folder.
//! It is there only while the owner has switched agents on, and only programs of this
//! user can reach it (the folder is the user's own; the socket is made for them alone).
//!
//! One call at a time: a line in (a `Request` as JSON), a line out
//! (`{"ok":…,"text":…}`). The call itself is done by the app, on its own thread, where
//! the settings live; this thread only carries it there and back.

use super::{MAX_REQUEST, Request};
use serde_json::json;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

/// How long a caller may take to send its line (all of it, not each piece: one that
/// sends a byte now and then would keep the door shut for everyone), and to take the answer.
const SLOW: Duration = Duration::from_secs(5);

/// A stream that ends with an error once `until` has passed, however slowly it comes in.
pub(super) struct Deadline<'a> {
    pub(super) stream: &'a UnixStream,
    pub(super) until: std::time::Instant,
}

impl Read for Deadline<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self.until.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "too slow"));
        }
        // (a zero timeout would mean "wait for ever")
        self.stream.set_read_timeout(Some(left.max(Duration::from_millis(1))))?;
        let mut stream = self.stream;
        stream.read(buf)
    }
}
/// How long the app may take to answer: the owner may be reading a question.
pub const ANSWER: Duration = Duration::from_secs(600);

/// Where the socket is: next to the settings.
pub fn path() -> PathBuf {
    crate::config::Config::path().with_file_name("agent.sock")
}

/// A call waiting for the app, with the way back.
pub struct Job {
    pub request: Request,
    reply: Sender<(bool, String)>,
}

impl Job {
    pub fn answer(self, ok: bool, text: String) {
        // (the caller may have given up: then nobody is waiting)
        let _ = self.reply.send((ok, text));
    }
}

pub struct Server {
    jobs: Receiver<Job>,
    stop: Arc<AtomicBool>,
    path: PathBuf,
}

/// One line of at most `max` bytes, without its line end. `None`: the end of the input.
/// `Some(Err)`: the line was longer (the rest of it is skipped) or could not be read.
pub fn read_line(input: &mut impl BufRead, max: usize) -> Option<Result<Vec<u8>, String>> {
    let mut line = Vec::new();
    match input.by_ref().take(max as u64 + 1).read_until(b'\n', &mut line) {
        Err(e) => return Some(Err(e.to_string())),
        Ok(0) => return None,
        Ok(_) => {}
    }
    if line.last() != Some(&b'\n') && line.len() > max {
        // too long: read on to its end, keeping nothing
        loop {
            let mut rest = Vec::new();
            match input.by_ref().take(64 * 1024).read_until(b'\n', &mut rest) {
                Ok(0) | Err(_) => break,
                Ok(_) if rest.last() == Some(&b'\n') => break,
                Ok(_) => {}
            }
        }
        return Some(Err(format!("longer than {max} bytes")));
    }
    while matches!(line.last(), Some(b'\n' | b'\r')) {
        line.pop();
    }
    Some(Ok(line))
}

impl Server {
    /// Opens the door at `path`; `wake` is called (from the door's thread) when a call
    /// is waiting.
    pub fn start(path: PathBuf, wake: impl Fn() + Send + 'static) -> Result<Server, String> {
        // one left by a CTnext that was stopped hard: only one CTnext runs at a time
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).map_err(|e| e.to_string())?;
        // for this user alone, whatever the folder above it allows
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, jobs) = mpsc::channel();
        let stopped = stop.clone();
        std::thread::Builder::new()
            .name("agents".into())
            .spawn(move || {
                for stream in listener.incoming() {
                    if stopped.load(Ordering::Relaxed) {
                        break;
                    }
                    if let Ok(stream) = stream {
                        serve(stream, &tx, &wake);
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Server { jobs, stop, path })
    }

    /// The next call waiting, if any.
    pub fn next(&self) -> Option<Job> {
        self.jobs.try_recv().ok()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // the door's thread waits for a caller: this one lets it see it should stop
        let _ = UnixStream::connect(&self.path);
        let _ = std::fs::remove_file(&self.path);
    }
}

/// One caller: its line to the app, the app's answer back.
fn serve(stream: UnixStream, jobs: &Sender<Job>, wake: &impl Fn()) {
    let _ = stream.set_write_timeout(Some(SLOW));
    let mut input = BufReader::new(Deadline { stream: &stream, until: std::time::Instant::now() + SLOW });
    let (ok, text) = match read_line(&mut input, MAX_REQUEST) {
        // (the caller that only woke this thread, or one that went away)
        None => return,
        Some(Err(e)) => (false, format!("The request could not be read ({e}).")),
        Some(Ok(line)) => match serde_json::from_slice::<Request>(&line) {
            Err(e) => (false, format!("The request was not understood ({e}).")),
            Ok(request) => {
                let (reply, answer) = mpsc::channel();
                if jobs.send(Job { request, reply }).is_err() {
                    return;
                }
                wake();
                answer.recv_timeout(ANSWER).unwrap_or((false, "CTnext did not answer in time.".into()))
            }
        },
    };
    let mut out = &stream;
    let _ = writeln!(out, "{}", json!({ "ok": ok, "text": text }));
}

/// Sends one call through the door at `path` and gives the answer: whether it went
/// well, and what to tell the agent.
pub fn ask(path: &Path, request: &serde_json::Value) -> (bool, String) {
    const CLOSED: &str = "CTnext is not running, or agents are switched off there. Ask the owner to start CTnext and to turn on \"Let AI agents on this Mac set up the console\" in CTnext → Settings → General.";
    let Ok(stream) = UnixStream::connect(path) else { return (false, CLOSED.into()) };
    let _ = stream.set_write_timeout(Some(SLOW));
    // (a little longer than the app waits for the owner, so its own answer comes first)
    let _ = stream.set_read_timeout(Some(ANSWER + SLOW));
    let mut out = &stream;
    if writeln!(out, "{request}").is_err() {
        return (false, CLOSED.into());
    }
    // an answer holds at most a page or the list of actions: far below this
    match read_line(&mut BufReader::new(&stream), 4 * 1024 * 1024) {
        Some(Ok(line)) => match serde_json::from_slice::<serde_json::Value>(&line) {
            Ok(v) => (v["ok"].as_bool().unwrap_or(false), v["text"].as_str().unwrap_or("").to_string()),
            Err(_) => (false, "CTnext gave an answer that could not be read.".into()),
        },
        _ => (false, "CTnext gave no answer.".into()),
    }
}
