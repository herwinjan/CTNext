//! Talking with CTnext: one JSON message per line on stdout; CTnext's on stdin.

use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::sync::Mutex;

static OUT: Mutex<()> = Mutex::new(());

pub fn send(v: Value) {
    let _g = OUT.lock().unwrap_or_else(|e| e.into_inner());
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}

/// A problem (also in CTnext's log).
pub fn report(text: impl Into<String>) {
    send(json!({ "type": "error", "text": text.into() }));
}

/// A line in the plug-in's messages.
pub fn log(text: impl Into<String>) {
    send(json!({ "type": "log", "text": text.into() }));
}

/// CTnext stops a plug-in that writes a line over 2 MB: a list stays under this.
pub const MAX_LIST_BYTES: usize = 1900 * 1024;

/// The answer to a "choices" question: (value, label, short) per item, kept under
/// CTnext's line limit (the last entries go first, and the log says so). A device or
/// server that sends huge names makes the list shorter, never stops the plug-in.
pub fn choices_message(id: &Value, items: Vec<(String, String, String)>) -> Value {
    let all = items.len();
    let mut items: Vec<Value> = items.into_iter().map(|(value, label, short)| json!({ "value": value, "label": label, "short": short })).collect();
    loop {
        let msg = json!({ "type": "choices", "id": id, "items": items });
        if msg.to_string().len() <= MAX_LIST_BYTES || items.is_empty() {
            if items.len() < all {
                log(format!("list cut to {} of {all} items (too long for one message)", items.len()));
            }
            return msg;
        }
        let keep = items.len() * 9 / 10;
        items.truncate(keep);
    }
}

/// How a connection is doing (shown in the Plug-ins window).
pub fn status(connection: &str, ok: bool, text: impl Into<String>) {
    send(json!({ "type": "status", "connection": connection, "ok": ok, "text": text.into() }));
}

/// What was last sent per shown item, so only changes go out; and only for the items
/// shown now (a late answer for one that changed is dropped).
#[derive(Default)]
pub struct Shown {
    current: Vec<String>,
    faces: HashMap<String, Value>,
    images: HashMap<String, String>,
}

impl Shown {
    /// The items shown now (from `watch`): what was sent for others is forgotten.
    pub fn set_current(&mut self, ids: Vec<String>) {
        self.faces.retain(|id, _| ids.contains(id));
        self.images.retain(|id, _| ids.contains(id));
        self.current = ids;
    }

    /// Sends a face when it changed. False when the id is not shown (any more).
    pub fn face(&mut self, id: &str, face: Value) -> bool {
        if !self.current.iter().any(|c| c == id) {
            return false;
        }
        if self.faces.get(id) != Some(&face) {
            self.faces.insert(id.to_string(), face.clone());
            let mut msg = json!({ "type": "face", "id": id });
            if let (Some(m), Some(f)) = (msg.as_object_mut(), face.as_object()) {
                m.extend(f.clone());
            }
            send(msg);
        }
        true
    }

    /// Sends a picture (base64 PNG, "" for none) when it changed; `key` says which
    /// picture it is, so the same one isn't sent again.
    pub fn image(&mut self, id: &str, key: &str, png: impl FnOnce() -> Option<String>) {
        if !self.current.iter().any(|c| c == id) || self.images.get(id).map(String::as_str) == Some(key) {
            return;
        }
        let data = if key.is_empty() { Some(String::new()) } else { png() };
        if let Some(data) = data {
            self.images.insert(id.to_string(), key.to_string());
            send(json!({ "type": "image", "id": id, "png": data }));
        }
    }

    /// Whether a picture by this key was sent for the item already.
    pub fn has_image(&self, id: &str, key: &str) -> bool {
        self.images.get(id).map(String::as_str) == Some(key)
    }
}

/// Reads CTnext's messages until it closes the line or says "stop".
pub fn read(mut handle: impl FnMut(&Value)) {
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        if msg["type"] == "stop" {
            break;
        }
        handle(&msg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_list_or_huge_names_stay_under_ctnexts_line_limit() {
        // a big home
        let many: Vec<(String, String, String)> =
            (0..20000).map(|i| (format!("sensor.s{i}"), format!("A long friendly name for sensor number {i} · sensor.s{i}"), format!("Sensor {i}"))).collect();
        let msg = choices_message(&json!(1), many);
        assert!(msg.to_string().len() <= MAX_LIST_BYTES);
        assert!(msg["items"].as_array().unwrap().len() > 1000);
        // a device that answers with names of megabytes
        let huge = vec![("a".to_string(), "x".repeat(3_000_000), "y".to_string()); 3];
        assert!(choices_message(&json!(2), huge).to_string().len() <= MAX_LIST_BYTES);
    }

    #[test]
    fn only_changes_and_only_current_items() {
        let mut s = Shown::default();
        s.set_current(vec!["k0.1".into()]);
        assert!(s.face("k0.1", json!({ "text": "a" })));
        assert!(!s.face("k0.0", json!({ "text": "late" })));
        let mut made = 0;
        s.image("k0.1", "cover-1", || {
            made += 1;
            Some("x".into())
        });
        s.image("k0.1", "cover-1", || {
            made += 1;
            Some("x".into())
        });
        assert_eq!(made, 1, "the same picture is made and sent once");
        assert!(s.has_image("k0.1", "cover-1"));
        s.set_current(vec!["k0.2".into()]);
        assert!(!s.has_image("k0.1", "cover-1"));
    }
}
