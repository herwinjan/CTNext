//! obs-websocket 5 (built into OBS Studio 28 and later): one WebSocket connection with
//! JSON text messages `{op, d}`. Hello (0) → Identify (1) → Identified (2); then
//! requests (6) and their responses (7), matched by `requestId`. No events are asked for:
//! what keys show is read again once a second.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Message, WebSocket};

/// The largest message taken from OBS (a scene list of a big setup is far less).
pub const MAX_MESSAGE: usize = 4 * 1024 * 1024;
/// The address when none is filled in: OBS's own default.
pub const DEFAULT_ADDRESS: &str = "ws://localhost:4455";
const DEFAULT_PORT: u16 = 4455;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
/// How long an answer from OBS may take.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(3);
/// Longest wait before trying a connection again.
const BACKOFF_MAX: Duration = Duration::from_secs(30);
/// The highest message kind obs-websocket 5 has (RequestBatchResponse).
const MAX_OP: u64 = 9;
/// Longest challenge or salt taken from Hello (OBS's are 44 characters).
const MAX_AUTH_FIELD: usize = 1024;

/// Why something with OBS didn't work.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// Nothing answers at the address: OBS isn't running, its websocket server is off,
    /// or the address is wrong.
    Unreachable(String),
    /// OBS refused the password.
    Password,
    /// OBS asks for a password and none is filled in.
    NoPassword,
    /// The address can't be used.
    Address(String),
    /// OBS answered, but the request failed there (`requestStatus`).
    Request { code: i64, comment: String },
    /// Anything else on the line: a damaged or late answer, a closed connection.
    Protocol(String),
}

impl Error {
    /// The connection itself is in doubt (not just one request that OBS refused).
    pub fn breaks_link(&self) -> bool {
        !matches!(self, Error::Request { .. })
    }
}

// ---- the address ----

#[derive(Clone, Debug, PartialEq)]
pub struct Address {
    pub host: String,
    pub port: u16,
}

impl Address {
    pub fn url(&self) -> String {
        if self.host.contains(':') { format!("ws://[{}]:{}/", self.host, self.port) } else { format!("ws://{}:{}/", self.host, self.port) }
    }
}

/// "ws://192.168.1.20:4455", "localhost:4455", "studio.local" (port 4455), "" (this Mac).
pub fn parse_address(text: &str) -> Result<Address, Error> {
    let t = text.trim();
    if t.len() > 300 {
        return Err(Error::Address("too long".into()));
    }
    let t = if t.is_empty() { DEFAULT_ADDRESS } else { t };
    let lower = t.to_ascii_lowercase();
    let rest = if lower.starts_with("ws://") {
        &t[5..]
    } else if lower.contains("://") {
        return Err(Error::Address(format!("\"{t}\": use ws://, as OBS shows under Tools → WebSocket Server Settings")));
    } else {
        t
    };
    // a path after the host is not used by OBS
    let hostport = rest.split('/').next().unwrap_or("");
    let (host, port) = if let Some(inner) = hostport.strip_prefix('[') {
        // [IPv6]:port
        let (h, after) = inner.split_once(']').ok_or_else(|| Error::Address(format!("\"{t}\"")))?;
        (h, after.strip_prefix(':'))
    } else if hostport.matches(':').count() == 1 {
        let (h, p) = hostport.split_once(':').unwrap_or((hostport, ""));
        (h, Some(p))
    } else {
        (hostport, None)
    };
    let port = match port {
        None => DEFAULT_PORT,
        Some(p) => p.parse::<u16>().ok().filter(|p| *p > 0).ok_or_else(|| Error::Address(format!("\"{t}\": no port like 4455")))?,
    };
    let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b':' | b'%');
    if host.is_empty() || host.len() > 253 || !host.bytes().all(plain) {
        return Err(Error::Address(format!("\"{t}\"")));
    }
    Ok(Address { host: host.to_string(), port })
}

// ---- messages ----

/// One message from OBS: its kind (`op`) and its data (`d`, an object).
pub fn parse(text: &str) -> Result<(u64, Value), Error> {
    if text.len() > MAX_MESSAGE {
        return Err(Error::Protocol("message too large".into()));
    }
    // serde_json stops at 128 levels deep, so a deeply nested message is an error too
    let v: Value = serde_json::from_str(text).map_err(|e| Error::Protocol(format!("damaged message: {e}")))?;
    let op = v["op"].as_u64().filter(|op| *op <= MAX_OP).ok_or_else(|| Error::Protocol("message without a known op".into()))?;
    let d = v.get("d").filter(|d| d.is_object()).cloned().ok_or_else(|| Error::Protocol("message without data".into()))?;
    Ok((op, d))
}

/// What OBS says first.
#[derive(Clone, Debug, PartialEq)]
pub struct Hello {
    /// (challenge, salt) when OBS asks for a password.
    pub auth: Option<(String, String)>,
    pub websocket_version: String,
}

pub fn parse_hello(d: &Value) -> Result<Hello, Error> {
    let rpc = d["rpcVersion"].as_i64().ok_or_else(|| Error::Protocol("Hello without rpcVersion".into()))?;
    if rpc < 1 {
        return Err(Error::Protocol(format!("unknown rpcVersion {rpc}")));
    }
    let auth = match d.get("authentication") {
        None | Some(Value::Null) => None,
        Some(a) => {
            let field = |k: &str| a[k].as_str().filter(|s| !s.is_empty() && s.len() <= MAX_AUTH_FIELD).map(String::from);
            match (field("challenge"), field("salt")) {
                (Some(c), Some(s)) => Some((c, s)),
                _ => return Err(Error::Protocol("Hello with a damaged authentication".into())),
            }
        }
    };
    let websocket_version = d["obsWebSocketVersion"].as_str().unwrap_or("").chars().take(40).collect();
    Ok(Hello { auth, websocket_version })
}

/// obs-websocket's answer to a challenge:
/// base64(sha256(base64(sha256(password + salt)) + challenge)).
pub fn auth_string(password: &str, salt: &str, challenge: &str) -> String {
    let secret = ctnext_plugin_kit::base64(&Sha256::digest(format!("{password}{salt}").as_bytes()));
    ctnext_plugin_kit::base64(&Sha256::digest(format!("{secret}{challenge}").as_bytes()))
}

/// The Identify message for a Hello: no events (keys are polled).
pub fn identify(hello: &Hello, password: &str) -> Result<Value, Error> {
    let mut d = json!({ "rpcVersion": 1, "eventSubscriptions": 0 });
    if let Some((challenge, salt)) = &hello.auth {
        if password.is_empty() {
            return Err(Error::NoPassword);
        }
        d["authentication"] = json!(auth_string(password, salt, challenge));
    }
    Ok(json!({ "op": 1, "d": d }))
}

pub fn request_message(kind: &str, id: &str, data: &Value) -> Value {
    let mut d = json!({ "requestType": kind, "requestId": id });
    if data.as_object().is_some_and(|m| !m.is_empty()) {
        d["requestData"] = data.clone();
    }
    json!({ "op": 6, "d": d })
}

/// The answer in a response (op 7) to request `id`; None when it answers another one.
pub fn parse_response(d: &Value, id: &str) -> Option<Result<Value, Error>> {
    if d["requestId"].as_str() != Some(id) {
        return None;
    }
    let status = &d["requestStatus"];
    let Some(ok) = status["result"].as_bool() else {
        return Some(Err(Error::Protocol("response without a result".into())));
    };
    if ok {
        let data = d.get("responseData").filter(|r| r.is_object()).cloned().unwrap_or_else(|| json!({}));
        Some(Ok(data))
    } else {
        let code = status["code"].as_i64().unwrap_or(0);
        let comment = status["comment"].as_str().unwrap_or("").chars().take(200).collect();
        Some(Err(Error::Request { code, comment }))
    }
}

/// Why OBS closed the connection. 4009 is obs-websocket's "authentication failed".
pub fn close_error(code: Option<u16>, reason: &str) -> Error {
    match code {
        Some(4009) => Error::Password,
        Some(c) => {
            let reason: String = reason.chars().take(120).collect();
            Error::Protocol(if reason.is_empty() { format!("OBS closed the connection ({c})") } else { format!("OBS closed the connection ({c}: {reason})") })
        }
        None => Error::Protocol("OBS closed the connection".into()),
    }
}

/// The wait before the next try after `failures` failed ones in a row: 1, 2, 4… seconds,
/// at most 30.
pub fn backoff(failures: u32) -> Duration {
    let secs = 1u64 << failures.saturating_sub(1).min(5);
    Duration::from_secs(secs).min(BACKOFF_MAX)
}

// ---- the connection ----

type Socket = WebSocket<TcpStream>;

/// One message from OBS; a ping is answered by tungstenite itself.
fn read_message(ws: &mut Socket, deadline: Instant) -> Result<(u64, Value), Error> {
    loop {
        if Instant::now() >= deadline {
            return Err(Error::Protocol("no answer in time".into()));
        }
        match ws.read() {
            Ok(Message::Text(t)) => return parse(t.as_str()),
            Ok(Message::Close(frame)) => {
                return Err(match frame {
                    Some(f) => close_error(Some(u16::from(f.code)), f.reason.as_str()),
                    None => close_error(None, ""),
                });
            }
            Ok(Message::Binary(_)) => return Err(Error::Protocol("unexpected binary message".into())),
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(tungstenite::Error::Capacity(_)) => return Err(Error::Protocol("message too large".into())),
            Err(e) => return Err(Error::Protocol(e.to_string())),
        }
    }
}

/// A connection to one OBS, made when needed and made again (with growing waits) when
/// it breaks.
pub struct Link {
    address: String,
    password: String,
    ws: Option<Socket>,
    /// OBS's own version ("31.0.2"), once connected.
    pub version: String,
    next_id: u64,
    failures: u32,
    retry_at: Option<Instant>,
    last_error: Option<Error>,
}

impl Link {
    pub fn new(address: &str, password: &str) -> Link {
        Link {
            address: address.to_string(),
            password: password.to_string(),
            ws: None,
            version: String::new(),
            next_id: 0,
            failures: 0,
            retry_at: None,
            last_error: None,
        }
    }

    /// Whether it was made with these settings (else a new one is made).
    pub fn has_settings(&self, address: &str, password: &str) -> bool {
        self.address == address && self.password == password
    }

    #[cfg(test)]
    pub fn connected(&self) -> bool {
        self.ws.is_some()
    }

    /// Connected, or the reason why not. While waiting for the next try, the last
    /// reason comes back without trying.
    pub fn ensure(&mut self, now: Instant) -> Result<(), Error> {
        if self.ws.is_some() {
            return Ok(());
        }
        if let (Some(at), Some(e)) = (self.retry_at, &self.last_error)
            && now < at
        {
            return Err(e.clone());
        }
        match self.connect() {
            Ok(ws) => {
                self.ws = Some(ws);
                self.failures = 0;
                self.retry_at = None;
                self.last_error = None;
                // OBS's version for the status line; not having it is no reason to fail
                self.version = self
                    .exchange("GetVersion", &json!({}))
                    .ok()
                    .and_then(|v| v["obsVersion"].as_str().map(|s| s.chars().take(40).collect()))
                    .unwrap_or_default();
                Ok(())
            }
            Err(e) => {
                self.failed(now, e.clone());
                Err(e)
            }
        }
    }

    fn failed(&mut self, now: Instant, e: Error) {
        self.ws = None;
        self.failures = self.failures.saturating_add(1).min(10);
        self.retry_at = Some(now + backoff(self.failures));
        self.last_error = Some(e);
    }

    fn connect(&self) -> Result<Socket, Error> {
        let address = parse_address(&self.address)?;
        let unreachable = |e: &dyn std::fmt::Display| Error::Unreachable(e.to_string());
        let addrs = (address.host.as_str(), address.port).to_socket_addrs().map_err(|e| unreachable(&e))?;
        let mut last = Error::Unreachable("no address".into());
        let mut stream = None;
        for a in addrs.take(4) {
            match TcpStream::connect_timeout(&a, CONNECT_TIMEOUT) {
                Ok(s) => {
                    stream = Some(s);
                    break;
                }
                Err(e) => last = unreachable(&e),
            }
        }
        let stream = stream.ok_or(last)?;
        stream.set_read_timeout(Some(ANSWER_TIMEOUT)).map_err(|e| unreachable(&e))?;
        stream.set_write_timeout(Some(ANSWER_TIMEOUT)).map_err(|e| unreachable(&e))?;
        let _ = stream.set_nodelay(true);
        let config = WebSocketConfig::default().max_message_size(Some(MAX_MESSAGE)).max_frame_size(Some(MAX_MESSAGE));
        let (mut ws, _) = tungstenite::client::client_with_config(address.url(), stream, Some(config)).map_err(|e| unreachable(&e))?;
        let deadline = Instant::now() + ANSWER_TIMEOUT;
        let hello = loop {
            let (op, d) = read_message(&mut ws, deadline)?;
            if op == 0 {
                break parse_hello(&d)?;
            }
        };
        let id = identify(&hello, &self.password)?;
        ws.send(Message::text(id.to_string())).map_err(|e| Error::Protocol(e.to_string()))?;
        loop {
            let (op, _) = read_message(&mut ws, deadline)?;
            if op == 2 {
                return Ok(ws);
            }
        }
    }

    /// One request; its response data, or why not.
    fn exchange(&mut self, kind: &str, data: &Value) -> Result<Value, Error> {
        let ws = self.ws.as_mut().ok_or_else(|| Error::Protocol("not connected".into()))?;
        self.next_id = self.next_id.wrapping_add(1);
        let id = format!("ctnext-{}", self.next_id);
        ws.send(Message::text(request_message(kind, &id, data).to_string())).map_err(|e| Error::Protocol(e.to_string()))?;
        let deadline = Instant::now() + ANSWER_TIMEOUT;
        loop {
            // other messages (a late answer to an earlier request) are passed over; the
            // deadline ends a stream of them
            let (op, d) = read_message(ws, deadline)?;
            if op == 7
                && let Some(r) = parse_response(&d, &id)
            {
                return r;
            }
        }
    }

    /// One request, connecting first when needed. A broken connection is dropped and
    /// made again on a later request.
    pub fn request(&mut self, kind: &str, data: &Value) -> Result<Value, Error> {
        self.ensure(Instant::now())?;
        let r = self.exchange(kind, data);
        if let Err(e) = &r
            && e.breaks_link()
        {
            // the first try after a break comes soon: OBS may just have restarted
            self.failures = 0;
            self.failed(Instant::now(), e.clone());
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn the_auth_string_follows_the_obs_websocket_formula() {
        // expected values made with Python's hashlib and base64 from the same formula
        let docs = auth_string("supersecretpassword", "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=", "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY=");
        assert_eq!(docs, "1Ct943GAT+6YQUUX47Ia/ncufilbe6+oD6lY+5kaCu4=");
        assert_eq!(auth_string("wachtwoord", "zout", "uitdaging"), "VNpNriUQjfFK4TX1RKeeblDFA7EQxNY5hEkCj8NAwwg=");
    }

    #[test]
    fn addresses_as_people_type_them_are_understood() {
        let a = |h: &str, p| Address { host: h.into(), port: p };
        assert_eq!(parse_address("").unwrap(), a("localhost", 4455));
        assert_eq!(parse_address(" ws://192.168.1.20:4456/ ").unwrap(), a("192.168.1.20", 4456));
        assert_eq!(parse_address("studio.local").unwrap(), a("studio.local", 4455));
        assert_eq!(parse_address("WS://[::1]:4455").unwrap().url(), "ws://[::1]:4455/");
        for bad in ["wss://x:4455", "http://x", "x:0", "x:99999", "x:port", "a b", "ws://", "[::1", &"x".repeat(400)] {
            assert!(matches!(parse_address(bad), Err(Error::Address(_))), "{bad}");
        }
    }

    #[test]
    fn hello_identify_and_responses_are_read() {
        let (op, d) = parse(r#"{"op":0,"d":{"obsWebSocketVersion":"5.5.2","rpcVersion":1,"authentication":{"challenge":"c","salt":"s"}}}"#).unwrap();
        assert_eq!(op, 0);
        let hello = parse_hello(&d).unwrap();
        assert_eq!(hello.auth, Some(("c".into(), "s".into())));
        assert_eq!(identify(&hello, "pw").unwrap()["d"]["authentication"], auth_string("pw", "s", "c"));
        assert_eq!(identify(&hello, ""), Err(Error::NoPassword));
        let open = parse_hello(&json!({ "rpcVersion": 1 })).unwrap();
        assert!(identify(&open, "").unwrap()["d"].get("authentication").is_none());

        let (op, d) = parse(r#"{"op":7,"d":{"requestType":"GetRecordStatus","requestId":"ctnext-3","requestStatus":{"result":true,"code":100},"responseData":{"outputActive":true}}}"#).unwrap();
        assert_eq!(op, 7);
        assert!(parse_response(&d, "ctnext-2").is_none(), "an answer to another request");
        assert_eq!(parse_response(&d, "ctnext-3").unwrap().unwrap()["outputActive"], true);
        let failed = json!({ "requestId": "x", "requestStatus": { "result": false, "code": 600, "comment": "No source was found" } });
        assert_eq!(parse_response(&failed, "x").unwrap(), Err(Error::Request { code: 600, comment: "No source was found".into() }));
        assert_eq!(close_error(Some(4009), "Authentication failed."), Error::Password);
    }

    /// Damaged, cut-off, oddly shaped and oversized messages from the network are errors,
    /// never a panic.
    #[test]
    fn hostile_messages_are_errors_not_crashes() {
        let full = r#"{"op":7,"d":{"requestId":"a","requestStatus":{"result":true}}}"#;
        for n in 0..full.len() {
            let _ = parse(&full[..n]);
        }
        for bad in ["", "null", "[]", "{}", r#"{"op":"0","d":{}}"#, r#"{"op":99,"d":{}}"#, r#"{"op":-1,"d":{}}"#, r#"{"op":0,"d":[]}"#, r#"{"op":0}"#, "\u{0}"]
        {
            assert!(parse(bad).is_err(), "{bad}");
        }
        let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
        assert!(parse(&deep).is_err());
        let huge = format!(r#"{{"op":7,"d":{{"x":"{}"}}}}"#, "a".repeat(MAX_MESSAGE));
        assert!(parse(&huge).is_err());
        // a Hello with damaged fields
        for d in [
            json!({}),
            json!({ "rpcVersion": 0 }),
            json!({ "rpcVersion": 1, "authentication": {} }),
            json!({ "rpcVersion": 1, "authentication": { "challenge": 5, "salt": "s" } }),
        ] {
            assert!(parse_hello(&d).is_err(), "{d}");
        }
        let long = json!({ "rpcVersion": 1, "authentication": { "challenge": "c".repeat(MAX_AUTH_FIELD + 1), "salt": "s" } });
        assert!(parse_hello(&long).is_err());
        // a response with damaged fields
        assert!(matches!(parse_response(&json!({ "requestId": "a" }), "a"), Some(Err(Error::Protocol(_)))));
        assert_eq!(parse_response(&json!({ "requestId": "a", "requestStatus": { "result": true }, "responseData": 5 }), "a"), Some(Ok(json!({}))));
    }

    #[test]
    fn the_wait_before_another_try_grows_and_stays_bounded() {
        assert!(backoff(1) < backoff(2) && backoff(2) < backoff(3));
        assert_eq!(backoff(u32::MAX), BACKOFF_MAX);
        assert_eq!(backoff(10), BACKOFF_MAX);
    }

    /// A small server on this Mac that plays OBS for one connection: Hello asking for a
    /// password, then it checks Identify and answers requests with `answer`.
    fn fake_obs(answer: fn(&str) -> Value) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("ws://{}", listener.local_addr().unwrap());
        let t = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(stream).unwrap();
            let hello =
                json!({ "op": 0, "d": { "obsWebSocketVersion": "5.5.2", "rpcVersion": 1, "authentication": { "challenge": "uitdaging", "salt": "zout" } } });
            ws.send(Message::text(hello.to_string())).unwrap();
            let mut asked = Vec::new();
            let Ok(Message::Text(t)) = ws.read() else { return asked };
            let v: Value = serde_json::from_str(t.as_str()).unwrap();
            assert_eq!(v["op"], 1);
            if v["d"]["authentication"] != auth_string("wachtwoord", "zout", "uitdaging") {
                let _ = ws.close(Some(tungstenite::protocol::CloseFrame { code: 4009u16.into(), reason: "Authentication failed.".into() }));
                let _ = ws.flush();
                return asked;
            }
            ws.send(Message::text(json!({ "op": 2, "d": { "negotiatedRpcVersion": 1 } }).to_string())).unwrap();
            while let Ok(Message::Text(t)) = ws.read() {
                let v: Value = serde_json::from_str(t.as_str()).unwrap();
                let kind = v["d"]["requestType"].as_str().unwrap_or("").to_string();
                // first an answer to a request nobody asked, which must be passed over
                let stray = json!({ "op": 7, "d": { "requestType": kind, "requestId": "other", "requestStatus": { "result": false, "code": 600 } } });
                ws.send(Message::text(stray.to_string())).unwrap();
                let r = json!({ "op": 7, "d": { "requestType": kind, "requestId": v["d"]["requestId"], "requestStatus": { "result": true, "code": 100 }, "responseData": answer(&kind) } });
                ws.send(Message::text(r.to_string())).unwrap();
                asked.push(kind);
            }
            asked
        });
        (address, t)
    }

    #[test]
    fn a_connection_logs_in_with_the_password_and_gets_answers() {
        let (address, server) = fake_obs(|kind| match kind {
            "GetVersion" => json!({ "obsVersion": "31.0.2" }),
            "GetRecordStatus" => json!({ "outputActive": true, "outputPaused": false, "outputDuration": 723_000 }),
            _ => json!({}),
        });
        let mut link = Link::new(&address, "wachtwoord");
        let status = link.request("GetRecordStatus", &json!({})).unwrap();
        assert_eq!(status["outputActive"], true);
        assert_eq!(link.version, "31.0.2");
        drop(link);
        assert_eq!(server.join().unwrap(), vec!["GetVersion", "GetRecordStatus"]);
    }

    #[test]
    fn a_wrong_password_is_reported_as_such() {
        let (address, server) = fake_obs(|_| json!({}));
        let mut link = Link::new(&address, "fout");
        assert_eq!(link.request("GetVersion", &json!({})), Err(Error::Password));
        assert!(!link.connected());
        // the next request comes before the wait is over: the same answer, without trying
        assert_eq!(link.ensure(Instant::now()), Err(Error::Password));
        server.join().unwrap();
    }

    #[test]
    fn nothing_listening_means_unreachable() {
        // a port that was free a moment ago
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let mut link = Link::new(&format!("ws://127.0.0.1:{port}"), "");
        assert!(matches!(link.request("GetVersion", &json!({})), Err(Error::Unreachable(_))));
    }

    /// Something at the address that sends one huge message instead of a Hello: refused
    /// before it is all read, and the link is not made.
    #[test]
    fn an_oversized_message_on_the_line_is_refused() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("ws://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(stream).unwrap();
            // the client may hang up halfway: that is the point
            let _ = ws.send(Message::text("x".repeat(MAX_MESSAGE + 1)));
        });
        let mut link = Link::new(&address, "");
        assert!(matches!(link.request("GetVersion", &json!({})), Err(Error::Protocol(_))));
        assert!(!link.connected());
        server.join().unwrap();
    }
}
