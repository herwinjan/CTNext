//! HTTPS through macOS itself (NSURLSession): the server's certificate is checked the
//! way Safari checks it. Not followed: redirects (the token could go along elsewhere).
#![allow(unsafe_code)] // see AGENTS.md: system calls (AppKit, CoreGraphics, keychain, sandbox, DNS-SD)

use crate::http::{Answer, Server};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{AllocAnyThread, DefinedClass, define_class, msg_send};
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSObject, NSObjectProtocol, NSString, NSURL, NSURLRequest, NSURLResponse, NSURLSession,
    NSURLSessionConfiguration, NSURLSessionDataDelegate, NSURLSessionDataTask, NSURLSessionDelegate, NSURLSessionResponseDisposition, NSURLSessionTask,
    NSURLSessionTaskDelegate,
};
use std::sync::{Mutex, mpsc};
use std::time::Duration;

/// What one request gathers while the answer comes in.
struct Gather {
    limit: usize,
    status: Option<u16>,
    body: Vec<u8>,
    too_large: bool,
    done: Option<mpsc::Sender<Result<Answer, String>>>,
}

pub struct Ivars {
    gather: Mutex<Gather>,
}

define_class!(
    /// Takes the answer piece by piece and stops it as soon as it is larger than allowed
    /// (a server can't fill the memory first); says no to every redirect (the token could
    /// go along elsewhere: the answer is then the redirect itself, an error).
    #[unsafe(super(NSObject))]
    #[name = "CTnextPluginAnswer"]
    #[ivars = Ivars]
    struct Receiver;

    unsafe impl NSObjectProtocol for Receiver {}
    unsafe impl NSURLSessionDelegate for Receiver {}
    unsafe impl NSURLSessionTaskDelegate for Receiver {
        #[unsafe(method(URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:))]
        fn redirect(
            &self,
            _s: &NSURLSession,
            _t: &NSURLSessionTask,
            _r: &NSHTTPURLResponse,
            _new: &NSURLRequest,
            handler: &block2::DynBlock<dyn Fn(*mut NSURLRequest)>,
        ) {
            handler.call((std::ptr::null_mut(),));
        }

        #[unsafe(method(URLSession:task:didCompleteWithError:))]
        fn finished(&self, _s: &NSURLSession, _t: &NSURLSessionTask, error: Option<&NSError>) {
            let Ok(mut g) = self.ivars().gather.lock() else { return };
            let result = if g.too_large {
                Err("answer too large".to_string())
            } else if let Some(e) = error {
                Err(e.localizedDescription().to_string())
            } else {
                g.status.map(|status| Answer { status, body: std::mem::take(&mut g.body) }).ok_or_else(|| "no answer".to_string())
            };
            if let Some(tx) = g.done.take() {
                let _ = tx.send(result);
            }
        }
    }
    unsafe impl NSURLSessionDataDelegate for Receiver {
        #[unsafe(method(URLSession:dataTask:didReceiveResponse:completionHandler:))]
        fn answer_starts(
            &self,
            _s: &NSURLSession,
            task: &NSURLSessionDataTask,
            response: &NSURLResponse,
            handler: &block2::DynBlock<dyn Fn(NSURLSessionResponseDisposition)>,
        ) {
            let go = match self.ivars().gather.lock() {
                Ok(mut g) => {
                    g.status = response.downcast_ref::<NSHTTPURLResponse>().map(|r| r.statusCode().clamp(0, u16::MAX as isize) as u16);
                    // it says it is larger than allowed: not taken at all
                    let said = response.expectedContentLength();
                    if said > 0 && said as u64 > g.limit as u64 {
                        g.too_large = true;
                    }
                    !g.too_large
                }
                Err(_) => false,
            };
            if !go {
                task.cancel();
            }
            handler.call((if go { NSURLSessionResponseDisposition::Allow } else { NSURLSessionResponseDisposition::Cancel },));
        }

        #[unsafe(method(URLSession:dataTask:didReceiveData:))]
        fn piece(&self, _s: &NSURLSession, task: &NSURLSessionDataTask, data: &NSData) {
            let Ok(mut g) = self.ivars().gather.lock() else { return };
            if g.too_large {
                return;
            }
            if g.body.len() + data.len() > g.limit {
                // more than allowed: stop now, before taking it in
                g.too_large = true;
                g.body = Vec::new();
                drop(g);
                task.cancel();
                return;
            }
            g.body.extend_from_slice(&data.to_vec());
        }
    }
);

impl Receiver {
    fn new(limit: usize, done: mpsc::Sender<Result<Answer, String>>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(Ivars { gather: Mutex::new(Gather { limit, status: None, body: Vec::new(), too_large: false, done: Some(done) }) });
        // SAFETY: plain NSObject init of a freshly allocated instance of our own class, as define_class! expects.
        unsafe { msg_send![super(this), init] }
    }
}

/// One request (see `http::request`).
pub fn request(server: &Server, method: &str, path: &str, token: Option<&str>, body: Option<&str>, limit: usize, timeout: Duration) -> Result<Answer, String> {
    let host = server.host.trim_end_matches('.');
    let host = if host.contains(':') { format!("[{host}]") } else { host.to_string() };
    let url = format!("https://{host}:{}{}{path}", server.port, server.base);
    request_url(&url, method, token, body, limit, timeout)
}

/// One request to a full URL (also plain http, for the tests).
fn request_url(url: &str, method: &str, token: Option<&str>, body: Option<&str>, limit: usize, timeout: Duration) -> Result<Answer, String> {
    let ns_url = NSURL::URLWithString(&NSString::from_str(url)).ok_or("bad address")?;
    let req = NSMutableURLRequest::requestWithURL(&ns_url);
    req.setHTTPMethod(&NSString::from_str(method));
    req.setTimeoutInterval(timeout.as_secs_f64());
    req.setValue_forHTTPHeaderField(Some(&NSString::from_str("*/*")), &NSString::from_str("Accept"));
    req.setValue_forHTTPHeaderField(Some(&NSString::from_str("CTnext")), &NSString::from_str("User-Agent"));
    if let Some(t) = token.filter(|t| !t.is_empty()) {
        if t.chars().any(|c| c.is_control()) {
            return Err("the token has odd characters".into());
        }
        req.setValue_forHTTPHeaderField(Some(&NSString::from_str(&format!("Bearer {t}"))), &NSString::from_str("Authorization"));
    }
    if method != "GET" {
        req.setValue_forHTTPHeaderField(Some(&NSString::from_str("application/json")), &NSString::from_str("Content-Type"));
        req.setHTTPBody(Some(&NSData::with_bytes(body.unwrap_or("").as_bytes())));
    }
    // nothing kept: no cookies, no cache (and nowhere to write them in the sandbox)
    let config = NSURLSessionConfiguration::ephemeralSessionConfiguration();
    config.setTimeoutIntervalForRequest(timeout.as_secs_f64());
    config.setTimeoutIntervalForResource(timeout.as_secs_f64() * 3.0);
    let (tx, rx) = mpsc::channel::<Result<Answer, String>>();
    let receiver = Receiver::new(limit, tx);
    // SAFETY: the configuration and delegate are live objects; the session keeps its delegate until it is invalidated, and None asks for its own queue.
    let session = unsafe { NSURLSession::sessionWithConfiguration_delegate_delegateQueue(&config, Some(ProtocolObject::from_ref(&*receiver)), None) };
    let task = session.dataTaskWithRequest(&req);
    task.resume();
    let result = rx.recv_timeout(timeout * 3 + Duration::from_secs(1)).unwrap_or_else(|_| {
        task.cancel();
        Err("timed out".into())
    });
    session.finishTasksAndInvalidate();
    result
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    /// A server that sends far more than allowed: the request stops with "too large"
    /// (taken in pieces, not first all of it), with and without a length it says up front.
    #[test]
    fn a_too_large_answer_is_stopped_while_it_comes_in() {
        for says_length in [true, false] {
            let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = server.local_addr().unwrap().port();
            let sent = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let sent2 = sent.clone();
            std::thread::spawn(move || {
                let Ok((mut c, _)) = server.accept() else { return };
                let mut req = [0u8; 2048];
                let _ = c.read(&mut req);
                let head = if says_length { "HTTP/1.1 200 OK\r\nContent-Length: 50000000\r\n\r\n" } else { "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n" };
                let _ = c.write_all(head.as_bytes());
                let piece = vec![b'x'; 64 * 1024];
                for _ in 0..(50_000_000 / piece.len()) {
                    if c.write_all(&piece).is_err() {
                        break;
                    }
                    sent2.fetch_add(piece.len(), std::sync::atomic::Ordering::Relaxed);
                }
            });
            let r = super::request_url(&format!("http://127.0.0.1:{port}/"), "GET", None, None, 100_000, std::time::Duration::from_secs(5));
            assert_eq!(r.err().as_deref(), Some("answer too large"), "says its length: {says_length}");
            assert!(sent.load(std::sync::atomic::Ordering::Relaxed) < 50_000_000, "all of it was taken first");
        }
        // within the limit: the whole answer
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let Ok((mut c, _)) = server.accept() else { return };
            let mut req = [0u8; 2048];
            let _ = c.read(&mut req);
            let _ = c.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello");
        });
        let a = super::request_url(&format!("http://127.0.0.1:{port}/"), "GET", None, None, 100_000, std::time::Duration::from_secs(5)).unwrap();
        assert_eq!((a.status, a.body.as_slice()), (200, &b"hello"[..]));
    }
}
