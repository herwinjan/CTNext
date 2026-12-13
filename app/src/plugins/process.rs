//! A plug-in as a running program: starting it in its sandbox, reading what it says within the limits, and watching over it.

use super::*;

/// Makes sure the plug-in runs, or is being started. Never waits: checking its files
/// and starting it happen on a thread of their own, not on the console's and not while
/// holding the plug-ins (messages meanwhile wait, a few, in `pending`).
pub(super) fn ensure_running(p: &mut Plugin) -> Result<(), String> {
    if p.proc.is_some() || p.starting.is_some() {
        return Ok(());
    }
    if let Some(why) = &p.broken {
        return Err(t!("Plug-in \"{p0}\" is stopped: {why}", p0 = p.m.name, why = why));
    }
    if p.retry_at.is_some_and(|r| Instant::now() < r) {
        return Err(t!("Plug-in \"{p0}\" is starting again in a moment", p0 = p.m.name));
    }
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    p.starting = Some(n);
    let (id, dir, m, builtin) = (p.m.id.clone(), p.dir.clone(), p.m.clone(), p.builtin);
    // (no thread: not left "starting" for good, which would never start it again)
    if let Err(e) = std::thread::Builder::new().name("ctnext-plugin-start".into()).spawn(move || start_in_background(id, n, dir, m, builtin)) {
        p.starting = None;
        return Err(t!("Plug-in \"{p0}\" could not start: {e}", p0 = p.m.name, e = e));
    }
    Ok(())
}

/// Ends a plug-in's process: asked first, after 2 seconds for sure.
pub(super) fn end(mut proc: Proc) {
    let _ = proc.tx.try_send(json!({ "type": "stop" }).to_string());
    drop(proc.tx);
    std::thread::spawn(move || {
        let until = Instant::now() + Duration::from_secs(2);
        while Instant::now() < until {
            if let Ok(Some(_)) = proc.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = proc.child.kill();
        let _ = proc.child.wait();
    });
}

pub(super) fn start_in_background(id: String, n: u64, dir: PathBuf, m: Arc<Manifest>, builtin: bool) {
    // an added plug-in: still the files that were allowed? (read without holding anything)
    let fp = if builtin { String::new() } else { fingerprint(&dir).unwrap_or_default() };
    if let Some(h) = host() {
        launch(h, id, n, dir, m, builtin, fp);
    }
}

pub(super) fn launch(h: &'static Host, id: String, n: u64, dir: PathBuf, m: Arc<Manifest>, builtin: bool, fp: String) {
    let mine = |p: &Plugin| p.m.id == id && p.starting == Some(n);
    {
        let mut s = h.lk();
        let st = &mut *s;
        // stopped, removed or started otherwise meanwhile: not any more
        let Some(p) = st.plugins.iter_mut().find(|p| mine(p)) else { return };
        if !builtin {
            p.fingerprint = fp;
        }
        if !allowed(p, &st.setup) {
            let why = t!("Plug-in \"{p0}\" changed since you allowed it: allow it again in Plug-ins", p0 = p.m.name);
            given_up(p, why.clone());
            drop(s);
            h.tell(Event::Log(why));
            h.tell(Event::Changed);
            return;
        }
    }
    let started = start(h, &dir, &m);
    #[cfg(test)]
    if tests::LATE.lock().unwrap().contains(&dir) {
        // a slow moment here: the plug-in is already talking
        std::thread::sleep(Duration::from_millis(400));
    }
    let mut s = h.lk();
    let st = &mut *s;
    let Some(p) = st.plugins.iter_mut().find(|p| mine(p)) else {
        // not wanted any more: its readers never begin (the go is dropped)
        if let Ok((proc, _go)) = started {
            end(proc);
        }
        return;
    };
    p.starting = None;
    let event = match started {
        Ok((proc, go)) => {
            p.proc = Some(proc);
            // registered: now what it says can be taken (it may have spoken already)
            go.release();
            p.note(t!("Started").into());
            let _ = send(p, json!({ "type": "hello", "protocol": PROTOCOL, "language": crate::i18n::code(), "ctnext": env!("CARGO_PKG_VERSION") }));
            p.conn_sent = None;
            send_connections(p, &st.connections);
            // what came in meanwhile, in order
            for line in std::mem::take(&mut p.pending) {
                let _ = send_line(p, line);
            }
            p.watch_sent = None;
            send_watch(p, &st.watch, &st.setup);
            None
        }
        Err(e) => {
            p.retry_at = Some(Instant::now() + Duration::from_secs(10));
            let why = t!("Plug-in \"{p0}\" could not start: {e}", p0 = p.m.name, e = e);
            given_up(p, e);
            Some(why)
        }
    };
    drop(s);
    if let Some(why) = event {
        h.tell(Event::Log(why));
    }
    h.tell(Event::Changed);
}

/// A start that did not happen: what waited for it is dropped (and said so).
pub(super) fn given_up(p: &mut Plugin, why: String) {
    p.starting = None;
    let dropped = p.pending.len();
    p.pending.clear();
    p.waiting.clear();
    p.choices.retain(|_, c| matches!(c, Cached::Ready(..)));
    p.note(why);
    if dropped > 0 {
        p.note(t!("{n} waiting actions were not done", n = dropped));
    }
}

/// A path as an SBPL string (refused when it has characters that could break out).
pub(super) fn sb_path(p: &Path) -> Result<String, String> {
    let s = p.to_str().ok_or_else(|| t!("unusual characters in a folder name").to_string())?;
    if s.contains('"') || s.contains('\\') || s.chars().any(char::is_control) {
        return Err(t!("unusual characters in a folder name").into());
    }
    Ok(format!("\"{s}\""))
}

/// The sandbox a plug-in runs in: its own program and folder to read, its data folder
/// to write, the network only when allowed; nothing else (no files of yours, no other
/// programs, no keyboard, mouse or other apps).
pub fn sandbox_profile(exe: &Path, dir: &Path, data: &Path, network: bool) -> Result<String, String> {
    let (exe, dir, data) = (sb_path(exe)?, sb_path(dir)?, sb_path(data)?);
    let mut p = format!(
        r#"(version 1)
(deny default)
(import "system.sb")
(allow process-exec (literal {exe}))
(allow file-read* (subpath {dir}) (literal {exe}) (subpath "/usr/lib") (subpath "/System/Library")
    (literal "/private/etc/hosts") (literal "/private/etc/resolv.conf") (literal "/private/etc/services")
    (literal "/dev/null") (literal "/dev/urandom") (literal "/dev/random"))
(allow file-read* file-write* (subpath {data}))
"#
    );
    if network {
        // IP only: "network-outbound" alone also reaches local (unix) sockets, and through
        // e.g. Docker's or ssh-agent's the Mac's files after all. The one local socket
        // allowed is the system's name and Bonjour service (DNS-SD talks to it).
        p.push_str(
            r#"(allow network-outbound (remote ip "*:*"))
(allow network-outbound (remote unix-socket (path-literal "/private/var/run/mDNSResponder")))
(allow system-socket)
(allow mach-lookup (global-name "com.apple.mDNSResponder") (global-name "com.apple.dnssd.service")
    (global-name "com.apple.SystemConfiguration.configd") (global-name "com.apple.SystemConfiguration.DNSConfiguration"))
"#,
        );
    }
    Ok(p)
}

/// The go for a started plug-in's readers: they take its messages only once the plug-in
/// is registered (its first words would otherwise not find it). Dropped: they end.
pub(super) struct Go([mpsc::Sender<()>; 2]);

impl Go {
    pub(super) fn release(self) {
        for tx in self.0 {
            let _ = tx.send(());
        }
    }
}

pub(super) fn start(h: &'static Host, dir: &Path, m: &Manifest) -> Result<(Proc, Go), String> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let generation = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let exe = test_program(dir).unwrap_or_else(|| program(dir, m));
    let exe = exe.canonicalize().map_err(|_| t!("its program {p0} is missing", p0 = m.program).to_string())?;
    let dir = dir.canonicalize().map_err(|e| e.to_string())?;
    if !cfg!(debug_assertions) && !exe.starts_with(&dir) {
        return Err(t!("its program is not in its folder").into());
    }
    let data = data_dir(&m.id);
    std::fs::create_dir_all(data.join("tmp")).map_err(|e| e.to_string())?;
    let data = data.canonicalize().map_err(|e| e.to_string())?;
    let profile = sandbox_profile(&exe, &dir, &data, m.network())?;
    let mut child = Command::new("/usr/bin/sandbox-exec")
        .arg("-p")
        .arg(profile)
        .arg(&exe)
        .env_clear()
        .env("HOME", &data)
        .env("TMPDIR", data.join("tmp"))
        .env("LANG", "en_US.UTF-8")
        .env("PATH", "/usr/bin:/bin")
        .current_dir(&data)
        .args(test_args(&dir))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let stdin = child.stdin.take().ok_or("no stdin")?;
    let stdout = child.stdout.take().ok_or("no stdout")?;
    let stderr = child.stderr.take().ok_or("no stderr")?;
    let (tx, rx) = mpsc::sync_channel::<String>(QUEUE);
    let _ = std::thread::Builder::new().name("ctnext-plugin-in".into()).spawn(move || {
        let mut w = std::io::BufWriter::new(stdin);
        while let Ok(line) = rx.recv() {
            if writeln!(w, "{line}").and_then(|_| w.flush()).is_err() {
                return;
            }
        }
    });
    let id = m.id.clone();
    let id2 = id.clone();
    let (go_out, wait_out) = mpsc::channel::<()>();
    let (go_err, wait_err) = mpsc::channel::<()>();
    let _ = std::thread::Builder::new().name("ctnext-plugin-out".into()).spawn(move || {
        if wait_out.recv().is_ok() {
            read_messages(h, id, generation, stdout)
        }
    });
    let _ = std::thread::Builder::new().name("ctnext-plugin-err".into()).spawn(move || {
        if wait_err.recv().is_ok() {
            read_stderr(h, id2, generation, stderr)
        }
    });
    Ok((Proc { child, tx, generation, full_since: None, checked: Instant::now() }, Go([go_out, go_err])))
}

/// A stand-in plug-in's program and arguments in the tests (a real one gets none).
pub(super) fn test_args(_dir: &Path) -> Vec<String> {
    #[cfg(test)]
    if let Some((_, a)) = tests::STANDIN.lock().unwrap().get(_dir) {
        return a.clone();
    }
    Vec::new()
}

pub(super) fn test_program(_dir: &Path) -> Option<PathBuf> {
    #[cfg(test)]
    if let Some((exe, _)) = tests::STANDIN.lock().unwrap().get(_dir) {
        return Some(exe.clone());
    }
    None
}

/// One line of at most `MAX_LINE` bytes, its newline not counted (None: the end;
/// Err: a line that is too long).
pub(super) fn read_line(r: &mut impl BufRead) -> Option<Result<String, ()>> {
    let mut buf = Vec::new();
    match r.by_ref().take(MAX_LINE as u64 + 1).read_until(b'\n', &mut buf) {
        Ok(0) => None,
        // (a line of exactly MAX_LINE bytes has its newline as byte MAX_LINE + 1)
        Ok(_) if buf.len() > MAX_LINE && buf.last() != Some(&b'\n') => Some(Err(())),
        Ok(_) => Some(Ok(String::from_utf8_lossy(&buf).trim_end().to_string())),
        Err(_) => None,
    }
}

pub(super) fn with_plugin(h: &Host, id: &str, generation: u64, f: impl FnOnce(&mut Plugin, &mut State) -> Vec<Event>) {
    let events = {
        let mut s = h.lk();
        let st = &mut *s;
        let Some(i) = st.plugins.iter().position(|p| p.m.id == id && p.proc.as_ref().is_some_and(|x| x.generation == generation)) else { return };
        // take it out for a moment: f may need the rest of the state too
        let mut p = st.plugins.remove(i);
        let ev = f(&mut p, st);
        st.plugins.insert(i, p);
        ev
    };
    for e in events {
        h.tell(e);
    }
}

/// Lines of a plug-in's error output taken per second; more are dropped before the
/// plug-ins are held, so a plug-in writing without end can't slow the console.
pub(super) const STDERR_PER_SECOND: u32 = 20;

pub(super) fn read_stderr(h: &Host, id: String, generation: u64, err: impl Read) {
    let mut r = BufReader::new(err);
    let mut second = (Instant::now(), 0u32);
    let mut tail = false;
    while let Some(line) = read_line(&mut r) {
        // (a line that is too long is read and dropped, 2 MB at a time at most: it never
        // holds the plug-ins, so the count below, which guards that, needn't see it; the
        // first piece that fits after it is its end, no line of its own, and goes too)
        let Ok(line) = line else {
            tail = true;
            continue;
        };
        if std::mem::take(&mut tail) {
            continue;
        }
        if line.trim().is_empty() {
            continue;
        }
        if second.0.elapsed() >= Duration::from_secs(1) {
            second = (Instant::now(), 0);
        }
        second.1 += 1;
        if second.1 > STDERR_PER_SECOND {
            continue;
        }
        with_plugin(h, &id, generation, |p, _| {
            p.note(cut(&line, 300));
            vec![]
        });
    }
}

/// Text from a plug-in for a log: on one line, without invisible direction or format
/// characters, so it can't pose as a line of CTnext or another plug-in.
pub(super) fn one_line(s: &str) -> String {
    let invisible = |c: char| matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}');
    s.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).filter(|c| !c.is_control() && !invisible(*c)).collect()
}

pub(super) fn cut(s: &str, n: usize) -> String {
    let t: String = s.chars().filter(|c| !c.is_control() || *c == '\n').take(n).collect();
    if s.chars().count() > n { format!("{t}…") } else { t }
}

/// A message read, made ready before the plug-ins are held: a picture is decoded here.
pub(super) enum Incoming {
    Message(Value),
    /// A picture for a shown item (None: no picture any more).
    Image(String, Option<Arc<crate::icons::Rgba>>),
    /// Unreadable, or a picture too many: left out.
    Skip(Option<String>),
}

pub(super) fn prepare_message(line: &str, images: &mut (Instant, u32)) -> Incoming {
    let Ok(msg) = serde_json::from_str::<Value>(line) else { return Incoming::Skip(None) };
    if msg["type"] != "image" {
        return Incoming::Message(msg);
    }
    let id = msg["id"].as_str().unwrap_or("").to_string();
    let Some(data) = msg["png"].as_str().filter(|d| !d.is_empty()) else { return Incoming::Image(id, None) };
    if images.0.elapsed() >= Duration::from_secs(1) {
        *images = (Instant::now(), 0);
    }
    images.1 += 1;
    if images.1 > MAX_IMAGES {
        return Incoming::Skip(None);
    }
    match base64_decode(data).and_then(|bytes| crate::icons::decode_png(&bytes, MAX_IMAGE_SIDE)) {
        Some(img) => Incoming::Image(id, Some(Arc::new(img))),
        None => Incoming::Skip(Some(t!("it sent a picture that is not a readable PNG (at most {n}×{n})", n = MAX_IMAGE_SIDE))),
    }
}

/// Standard base64 (with or without padding).
pub(super) fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let bytes = s.trim_end_matches('=').as_bytes();
    if bytes.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            n |= val(c)? << (18 - 6 * i);
        }
        let got = chunk.len() * 6 / 8;
        out.extend_from_slice(&n.to_be_bytes()[1..1 + got]);
    }
    Some(out)
}

pub(super) fn set_image(p: &Plugin, st: &mut State, id: &str, img: Option<Arc<crate::icons::Rgba>>) -> Vec<Event> {
    // only for its own keys, as they are now
    if !st.watch.iter().any(|(w, wire)| wire == id && w.plugin == p.m.id) {
        return vec![];
    }
    match img {
        Some(img) => {
            st.images.insert(id.to_string(), img);
        }
        None => {
            if st.images.remove(id).is_none() {
                return vec![];
            }
        }
    }
    vec![Event::Faces]
}

pub(super) fn read_messages(h: &Host, id: String, generation: u64, out: impl Read) {
    let mut r = BufReader::new(out);
    let mut images = (Instant::now(), 0u32);
    while let Some(line) = read_line(&mut r) {
        let mut stop_it = false;
        match line {
            Err(()) => {
                with_plugin(h, &id, generation, |p, _| {
                    p.broken = Some(t!("it sent a message that is too large").into());
                    stop(p);
                    vec![Event::Changed]
                });
                return;
            }
            Ok(line) => {
                let incoming = prepare_message(&line, &mut images);
                with_plugin(h, &id, generation, |p, st| {
                    // at most so many messages a second
                    if p.rate.0.elapsed() >= Duration::from_secs(1) {
                        p.rate = (Instant::now(), 0);
                    }
                    p.rate.1 += 1;
                    if p.rate.1 > KILL_RATE {
                        p.broken = Some(t!("it sent far too many messages").into());
                        stop(p);
                        stop_it = true;
                        return vec![Event::Changed];
                    }
                    // over the limit, logs and status lines go; what a key shows and the answer to
                    // a list are kept: the plug-in sends those only once (when they change), so
                    // dropping one would leave a key wrong or a list "loading" (the kill limit
                    // still stops a plug-in that floods)
                    let needed = matches!(&incoming, Incoming::Image(..))
                        || matches!(&incoming, Incoming::Message(m) if matches!(m["type"].as_str(), Some("face" | "choices")));
                    if p.rate.1 > MAX_RATE && !needed {
                        return vec![];
                    }
                    match incoming {
                        Incoming::Message(msg) => handle(p, st, &msg),
                        Incoming::Image(id, img) => set_image(p, st, &id, img),
                        Incoming::Skip(Some(why)) => {
                            p.note(why);
                            vec![]
                        }
                        Incoming::Skip(None) => vec![],
                    }
                })
            }
        }
        if stop_it {
            return;
        }
    }
}

/// What a plug-in said. All it can do: show values, answer lists, report.
pub(super) fn handle(p: &mut Plugin, st: &mut State, msg: &Value) -> Vec<Event> {
    match msg["type"].as_str().unwrap_or("") {
        "ready" => vec![Event::Changed],
        "face" => {
            let id = msg["id"].as_str().unwrap_or("");
            // only for its own keys, as they are now
            let Some(series) = st.watch.iter().find(|(w, wire)| wire == id && w.plugin == p.m.id).map(|(w, _)| w.series()) else {
                return vec![];
            };
            // what it knows from before, for the key's graph: [[unix seconds, value], …]
            if let Some(past) = msg["history"].as_array() {
                let past: Vec<(i64, f64)> =
                    past.iter().take(MAX_HISTORY).filter_map(|p| Some((p.get(0)?.as_i64()?, p.get(1)?.as_f64().filter(|v| v.is_finite())?))).collect();
                crate::history::add_past(&series, &past);
                // (once per item every few hours: whether a graph got its history)
                crate::util::logfile::write(&format!("{}: {} values from before for a graph ({id})", p.m.id, past.len()));
            }
            let face = Face {
                text: cut(msg["text"].as_str().unwrap_or(""), 60),
                on: msg["on"].as_bool(),
                level: msg["level"].as_f64().filter(|l| l.is_finite()).map(|l| l.clamp(0.0, 1.0) as f32),
                problem: msg["problem"].as_str().filter(|p| !p.trim().is_empty()).map(|p| cut(p, 120)),
                icon: msg["icon"].as_str().and_then(known_symbol),
                tone: msg["tone"].as_str().and_then(Tone::named),
            };
            if st.faces.get(id) == Some(&face) {
                return vec![];
            }
            // its number, for the key's graph
            if let Some(v) = crate::config::leading_number(&face.text) {
                crate::history::add(&series, v);
            }
            st.faces.insert(id.to_string(), face);
            vec![Event::Faces]
        }
        "choices" => {
            let Some(key) = msg["id"].as_u64().and_then(|n| p.waiting.remove(&n)) else { return vec![] };
            let entry = match msg["error"].as_str() {
                Some(e) => Cached::Failed(Instant::now(), cut(e, 300)),
                None => Cached::Ready(
                    Instant::now(),
                    msg["items"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .take(MAX_CHOICES)
                        .map(|c| Choice {
                            value: cut(c["value"].as_str().unwrap_or(""), 500),
                            label: cut(c["label"].as_str().unwrap_or(""), 120),
                            short: cut(c["short"].as_str().unwrap_or(""), 60),
                        })
                        .filter(|c| !c.value.is_empty())
                        .collect(),
                ),
            };
            p.choices.insert(key, entry);
            vec![Event::Changed]
        }
        "log" => {
            p.note(cut(msg["text"].as_str().unwrap_or(""), 300));
            vec![]
        }
        "status" => {
            // only about its own connections
            let id = msg["connection"].as_str().unwrap_or("");
            if !st.setup.get(&p.m.id).is_some_and(|s| s.connections.iter().any(|c| c.id == id)) {
                return vec![];
            }
            let now = (msg["ok"].as_bool().unwrap_or(false), cut(msg["text"].as_str().unwrap_or(""), 120));
            if p.status.get(id) == Some(&now) {
                return vec![];
            }
            p.status.insert(id.to_string(), now);
            vec![Event::Changed]
        }
        "buzz" => {
            if buzz_now(p, st, Instant::now()) {
                vec![Event::Buzz]
            } else {
                vec![]
            }
        }
        "error" => {
            // into CTnext's own log: one line, so it can't pose as a line of CTnext
            let text = one_line(&cut(msg["text"].as_str().unwrap_or(""), 300));
            p.note(text.clone());
            vec![Event::Log(format!("{}: {text}", p.m.name))]
        }
        _ => vec![],
    }
}

/// May this plug-in buzz the console now? Only one that asked for it and was not
/// silenced in the Plug-ins window, and not right after its last buzz (a plug-in can't
/// keep the console humming).
pub(super) fn buzz_now(p: &mut Plugin, st: &State, now: Instant) -> bool {
    let silenced = st.setup.get(&p.m.id).is_some_and(|s| s.no_buzz);
    if !p.m.buzz() || silenced || p.buzzed.is_some_and(|at| now.saturating_duration_since(at) < BUZZ_EVERY) {
        return false;
    }
    p.buzzed = Some(now);
    true
}

/// Watches the running plug-ins: restarts one that stopped (while needed, a few times),
/// stops one that nobody needed for a while.
pub(super) fn supervise() {
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let Some(h) = host() else { return };
        let mut changed = recheck_files(h);
        {
            let mut s = h.lk();
            let st = &mut *s;
            for p in &mut st.plugins {
                let ended = match p.proc.as_mut() {
                    Some(proc) => match proc.child.try_wait() {
                        Ok(Some(status)) => Some(status.to_string()),
                        Ok(None) => None,
                        Err(e) => Some(e.to_string()),
                    },
                    None => None,
                };
                if let Some(how) = ended {
                    p.proc = None;
                    p.watch_sent = None;
                    p.waiting.clear();
                    p.note(t!("Stopped ({how})", how = how));
                    p.crashes.retain(|at| at.elapsed() < Duration::from_secs(300));
                    p.crashes.push(Instant::now());
                    if p.crashes.len() >= MAX_CRASHES {
                        p.broken = Some(t!("it kept stopping").into());
                    } else {
                        p.retry_at = Some(Instant::now() + Duration::from_secs(1 << p.crashes.len().min(5)));
                    }
                    changed = true;
                }
                // one that doesn't take its messages any more
                if p.proc.as_ref().and_then(|x| x.full_since).is_some_and(|t| t.elapsed() >= STUCK) {
                    p.broken = Some(t!("it stopped taking messages").into());
                    stop(p);
                    changed = true;
                }
                // what it should show, when that could not be sent before
                send_watch(p, &st.watch, &st.setup);
                let needed = needed(&p.m, &st.watch, &st.kept);
                // (one holding what "Pause and resume" paused keeps it until the resume)
                let holding = p.m.pauses && crate::hush::active();
                if p.proc.is_some() && !needed && !holding && p.last_use.elapsed() > IDLE {
                    stop(p);
                    p.note(t!("Stopped: not needed").into());
                    changed = true;
                }
                if p.proc.is_none() && needed && p.broken.is_none() && allowed(p, &st.setup) && p.retry_at.is_none_or(|r| Instant::now() >= r) {
                    let _ = ensure_running(p);
                    changed = true;
                }
            }
        }
        if changed {
            h.tell(Event::Changed);
        }
    }
}

/// A running added plug-in whose files changed is stopped (it has to be allowed
/// again). The files are read without holding the host.
pub(super) fn recheck_files(h: &Host) -> bool {
    let due: Vec<(String, PathBuf, String, u64)> = {
        let s = h.lk();
        s.plugins
            .iter()
            .filter(|p| !p.builtin)
            .filter_map(|p| {
                let proc = p.proc.as_ref().filter(|x| x.checked.elapsed() >= RECHECK)?;
                Some((p.m.id.clone(), p.dir.clone(), p.fingerprint.clone(), proc.generation))
            })
            .collect()
    };
    let mut changed = false;
    for (id, dir, was, generation) in due {
        let now = fingerprint(&dir).unwrap_or_default();
        let mut s = h.lk();
        let Some(p) = s.plugins.iter_mut().find(|p| p.m.id == id && p.proc.as_ref().is_some_and(|x| x.generation == generation)) else { continue };
        if now == was {
            if let Some(proc) = p.proc.as_mut() {
                proc.checked = Instant::now();
            }
            continue;
        }
        stop(p);
        p.fingerprint = now;
        p.note(t!("Stopped: its files changed. Allow it again in Plug-ins.").into());
        changed = true;
    }
    changed
}
