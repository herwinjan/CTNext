//! Shared parts of CTnext's plug-ins (see plugins/README.md): talking with CTnext, a
//! small HTTP client, finding servers with Bonjour, and pictures as CTnext takes them.

pub mod http;
mod https;
pub mod io;
pub mod mdns;
pub mod picture;

use serde_json::{Map, Value};

/// A JSON value as text ("" for null, objects and lists).
pub fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

/// A setting as text ("" when not there).
pub fn param(m: &Map<String, Value>, k: &str) -> String {
    m.get(k).map(text_of).unwrap_or_default()
}

/// A setting as a whole number.
pub fn number(m: &Map<String, Value>, k: &str, default: i64) -> i64 {
    param(m, k).trim().parse::<f64>().map(|f| f.round() as i64).unwrap_or(default)
}

/// Standard base64, with padding.
pub fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// "1:05" or "1:02:05".
pub fn clock(seconds: f64) -> String {
    let s = if seconds.is_finite() { seconds.max(0.0) as u64 } else { 0 };
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_encodes_as_the_standard_says() {
        assert_eq!(super::base64(b"hello"), "aGVsbG8=");
        assert_eq!(super::base64(b"Man"), "TWFu");
        assert_eq!(super::base64(b""), "");
    }

    #[test]
    fn a_play_time_reads_as_minutes_or_hours_and_never_below_zero() {
        assert_eq!((super::clock(65.4), super::clock(3725.0), super::clock(-3.0)), ("1:05".into(), "1:02:05".into(), "0:00".into()));
    }
}
