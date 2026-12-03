//! A small HTTP/1.1 client for servers in the home network and beyond. Plain http with
//! our own code; https through macOS itself (see https.rs), with the certificate checked.
//! One request per connection.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(4);

/// Where a server is: from "http://host:port/base" (or "host:port").
#[derive(Clone, Debug, PartialEq)]
pub struct Server {
    pub host: String,
    pub port: u16,
    /// A path in front of every request ("" or "/something").
    pub base: String,
    /// https: encrypted, the server's certificate checked.
    pub tls: bool,
}

impl Server {
    /// Reads an address as people type it. `default_port` when it has none.
    pub fn parse(address: &str, default_port: u16) -> Result<Server, String> {
        let a = address.trim();
        if a.is_empty() {
            return Err("no address".into());
        }
        let lower = a.to_ascii_lowercase();
        let tls = lower.starts_with("https://");
        let a = if tls {
            &a[8..]
        } else if lower.starts_with("http://") {
            &a[7..]
        } else {
            a
        };
        let (hostport, base) = match a.find('/') {
            Some(i) => (&a[..i], a[i..].trim_end_matches('/').to_string()),
            None => (a, String::new()),
        };
        // [v6]:port, host:port, host
        let (host, port) = if let Some(rest) = hostport.strip_prefix('[') {
            let (h, p) = rest.split_once(']').ok_or("bad address")?;
            (h.to_string(), p.strip_prefix(':').map(str::to_string))
        } else {
            match hostport.rsplit_once(':') {
                Some((h, p)) if !h.contains(':') => (h.to_string(), Some(p.to_string())),
                _ => (hostport.to_string(), None),
            }
        };
        let port = match port {
            Some(p) => p.parse().map_err(|_| "bad port")?,
            None if tls => 443,
            None => default_port,
        };
        let ok_host = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || "-._:".contains(c));
        if !ok_host || base.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err("bad address".into());
        }
        Ok(Server { host, port, base, tls })
    }

    pub fn addr(&self) -> Result<SocketAddr, String> {
        let host = self.host.trim_end_matches('.');
        let addrs: Vec<SocketAddr> = (host, self.port).to_socket_addrs().map_err(|e| format!("{host}: {e}"))?.collect();
        addrs.iter().find(|a| a.is_ipv4()).or(addrs.first()).copied().ok_or_else(|| format!("{host}: no address"))
    }
}

/// An answer: status and body.
pub struct Answer {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Answer {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).to_string()
    }

    /// The body as JSON (an empty body is null; anything else unreadable is an error).
    pub fn json(&self) -> Result<serde_json::Value, String> {
        if self.body.iter().all(u8::is_ascii_whitespace) {
            return Ok(serde_json::Value::Null);
        }
        serde_json::from_slice(&self.body).map_err(|e| format!("unreadable answer ({e})"))
    }
}

/// One request. `token`: sent as "Authorization: Bearer". `limit`: the largest answer
/// taken (a larger one is an error, not cut off).
pub fn request(server: &Server, method: &str, path: &str, token: Option<&str>, body: Option<&str>, limit: usize) -> Result<Answer, String> {
    if server.tls {
        return crate::https::request(server, method, path, token, body, limit, TIMEOUT);
    }
    request_to(server.addr()?, server, method, path, token, body, limit)
}

/// The same, to an address already looked up (a plug-in that keeps addresses, because
/// looking up a ".local" name takes a moment). Plain http only.
pub fn request_to(
    addr: SocketAddr,
    server: &Server,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<&str>,
    limit: usize,
) -> Result<Answer, String> {
    let mut s = TcpStream::connect_timeout(&addr, TIMEOUT).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(TIMEOUT)).ok();
    s.set_write_timeout(Some(TIMEOUT)).ok();
    let host = server.host.trim_end_matches('.');
    let host = if host.contains(':') { format!("[{host}]") } else { host.to_string() };
    let mut req =
        format!("{method} {}{path} HTTP/1.1\r\nHost: {host}:{}\r\nConnection: close\r\nAccept: */*\r\nUser-Agent: CTnext\r\n", server.base, server.port);
    if let Some(t) = token.filter(|t| !t.is_empty()) {
        if t.chars().any(|c| c.is_control()) {
            return Err("the token has odd characters".into());
        }
        req.push_str(&format!("Authorization: Bearer {t}\r\n"));
    }
    let body = body.unwrap_or("");
    if method != "GET" {
        req.push_str(&format!("Content-Type: application/json\r\nContent-Length: {}\r\n", body.len()));
    }
    req.push_str("\r\n");
    req.push_str(body);
    s.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    // read in pieces with one deadline for the whole answer: the read timeout alone counts
    // per piece, so a server sending a byte every few seconds could hold this for hours
    let deadline = std::time::Instant::now() + TIMEOUT * 3;
    let cap = limit + 64 * 1024 + 1;
    let mut raw = Vec::new();
    let mut piece = [0u8; 16 * 1024];
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            return Err("the answer took too long".into());
        }
        s.set_read_timeout(Some(left.min(TIMEOUT))).ok();
        let n = s.read(&mut piece).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&piece[..n]);
        if raw.len() >= cap {
            return Err("answer too large".into());
        }
    }
    let a = parse(&raw)?;
    if a.body.len() > limit {
        return Err("answer too large".into());
    }
    Ok(a)
}

/// Status and body of a raw answer (with Content-Length, chunked, or until closed).
pub fn parse(raw: &[u8]) -> Result<Answer, String> {
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").ok_or("incomplete answer")?;
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let body = &raw[split + 4..];
    let status: u16 = head.split_whitespace().nth(1).and_then(|s| s.parse().ok()).ok_or("no status")?;
    let header = |name: &str| {
        head.lines().skip(1).find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim().eq_ignore_ascii_case(name).then(|| v.trim().to_ascii_lowercase())
        })
    };
    let body = if header("transfer-encoding").is_some_and(|v| v.contains("chunked")) {
        dechunk(body)?
    } else if let Some(n) = header("content-length") {
        let n: usize = n.parse().map_err(|_| "bad length")?;
        body.get(..n).ok_or("incomplete answer")?.to_vec()
    } else {
        body.to_vec()
    };
    Ok(Answer { status, body })
}

fn dechunk(mut b: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let line_end = b.windows(2).position(|w| w == b"\r\n").ok_or("incomplete answer")?;
        let size_text = String::from_utf8_lossy(&b[..line_end]);
        let size = usize::from_str_radix(size_text.split(';').next().unwrap_or("").trim(), 16).map_err(|_| "bad chunk size")?;
        b = &b[line_end + 2..];
        if size == 0 {
            return Ok(out);
        }
        if b.len() < size {
            return Err("incomplete answer".into());
        }
        out.extend_from_slice(&b[..size]);
        b = b.get(size + 2..).unwrap_or(&[]);
    }
}

/// A piece of a URL path or query, made safe.
pub fn escape(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_as_people_type_them() {
        let s = |a: &str| Server::parse(a, 8123);
        let plain = |host: &str, port| Server { host: host.into(), port, base: String::new(), tls: false };
        assert_eq!(s("homeassistant.local").unwrap(), plain("homeassistant.local", 8123));
        assert_eq!(s("http://192.168.1.5:8124/").unwrap(), plain("192.168.1.5", 8124));
        assert_eq!(s("HTTP://192.168.1.5:8124/").unwrap(), plain("192.168.1.5", 8124));
        assert_eq!(s("http://ha.local:80/sub/").unwrap().base, "/sub");
        assert_eq!(s("[fe80::1]:8095").unwrap(), plain("fe80::1", 8095));
        // https: port 443 unless it says another
        assert_eq!(s("https://x.ui.nabu.casa").unwrap(), Server { host: "x.ui.nabu.casa".into(), port: 443, base: String::new(), tls: true });
        assert_eq!(s("HTTPS://ha.local:8123/").unwrap(), Server { host: "ha.local".into(), port: 8123, base: String::new(), tls: true });
        assert!(s("").is_err());
        assert!(s("ha.local:port").is_err());
        assert!(s("ha local").is_err());
    }

    #[test]
    fn server_answers_are_read_by_length_and_by_chunks() {
        let a = parse(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello-extra").unwrap();
        assert_eq!((a.status, a.text()), (200, "hello".into()));
        let a = parse(b"HTTP/1.1 201 Created\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nWiki\r\n5\r\npedia\r\n0\r\n\r\n").unwrap();
        assert_eq!(a.text(), "Wikipedia");
        assert!(parse(b"HTTP/1.1 200 OK\r\nContent-Length: 50\r\n\r\n{\"a\":").is_err());
        assert!(parse(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nWiki\r\n").is_err());
        assert!(parse(b"HTTP/1.1 200").is_err());
        let a = parse(b"HTTP/1.1 200 OK\r\n\r\n{\"x\":").unwrap();
        assert!(a.json().is_err());
        assert_eq!(parse(b"HTTP/1.1 200 OK\r\n\r\n").unwrap().json().unwrap(), serde_json::Value::Null);
    }

    #[test]
    fn a_name_in_an_address_is_escaped() {
        assert_eq!(escape("light.living room/1"), "light.living%20room%2F1");
    }

    /// A damaged or hostile server answer gives an error or an answer, never a panic
    /// (AGENTS.md, rule 18): cut off anywhere, bytes changed, absurd lengths.
    #[test]
    fn damaged_answers_are_survived() {
        let good: &[&[u8]] = &[
            b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello",
            b"HTTP/1.1 201 Created\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nWiki\r\n5\r\npedia\r\n0\r\n\r\n",
        ];
        for g in good {
            for cut in 0..=g.len() {
                let _ = parse(&g[..cut]);
            }
            for at in 0..g.len() {
                for b in [0xFF, 0x00, b'9', b'f', b'\n'] {
                    let mut v = g.to_vec();
                    v[at] = b;
                    let _ = parse(&v);
                }
            }
        }
        let _ = parse(b"HTTP/1.1 200 OK\r\nContent-Length: 18446744073709551616\r\n\r\nx");
        let _ = parse(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nffffffffffffffffff\r\nx");
        let _ = parse(b"HTTP/1.1 99999999999 OK\r\n\r\n");
    }
}
