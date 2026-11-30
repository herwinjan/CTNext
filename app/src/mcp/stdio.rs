//! `ctnext --mcp`: the program an AI agent starts. It speaks the Model Context Protocol
//! on its input and output (JSON-RPC, one message per line) and passes each tool call to
//! the running CTnext (see `server.rs`). It changes nothing itself and opens no window.

use super::server::read_line;
use serde_json::{Value, json};
use std::io::{BufRead, Write};

/// The protocol versions this speaks; the newest first (the one offered to a client that
/// asks for another).
const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
/// The longest message taken from the agent.
const MAX_MESSAGE: usize = 1024 * 1024;

const INSTRUCTIONS: &str = "CTnext drives a Loupedeck CT console on this Mac. With these tools you lay out its profiles and pages: touch keys, knobs, round and square buttons and the wheel. Start with get_overview, read describe_actions before changing anything, and look at a page before you change it. You cannot press anything or remove pages. Actions that start something are shown to the owner in CTnext first.";

pub fn run() {
    let path = super::server::path();
    serve(std::io::stdin().lock(), std::io::stdout().lock(), |call| super::server::ask(&path, call));
}

/// Answers the messages on `input` until it ends. `call` does a tool call
/// (`{"tool":…,"args":…}`) and says whether it went well, with the text for the agent.
pub fn serve(mut input: impl BufRead, mut out: impl Write, mut call: impl FnMut(&Value) -> (bool, String)) {
    while let Some(line) = read_line(&mut input, MAX_MESSAGE) {
        let answer = match line {
            Err(e) => Some(error(Value::Null, -32700, &format!("Message not read: {e}."))),
            Ok(line) if line.iter().all(|b| b.is_ascii_whitespace()) => None,
            Ok(line) => match serde_json::from_slice::<Value>(&line) {
                Err(_) => Some(error(Value::Null, -32700, "Message is not JSON.")),
                Ok(message) => answer(&message, &mut call),
            },
        };
        if let Some(a) = answer
            && (writeln!(out, "{a}").is_err() || out.flush().is_err())
        {
            // nobody is listening any more
            return;
        }
    }
}

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// The answer to one message; none for a notification (a message without an id).
fn answer(message: &Value, call: &mut impl FnMut(&Value) -> (bool, String)) -> Option<Value> {
    let Some(method) = message["method"].as_str() else {
        // (an answer to something we never asked, or not a message at all)
        return message
            .get("id")
            .filter(|_| message.get("result").is_none() && message.get("error").is_none())
            .map(|id| error(id.clone(), -32600, "Not a request."));
    };
    let id = message.get("id")?.clone();
    let result = match method {
        "initialize" => {
            let asked = message["params"]["protocolVersion"].as_str().unwrap_or("");
            json!({
                "protocolVersion": VERSIONS.iter().find(|v| **v == asked).unwrap_or(&VERSIONS[0]),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "ctnext", "title": "CTnext", "version": env!("CARGO_PKG_VERSION") },
                "instructions": INSTRUCTIONS,
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": super::tools() }),
        "tools/call" => {
            let name = message["params"]["name"].as_str().unwrap_or("");
            if !super::is_tool(name) {
                return Some(error(id, -32602, "Unknown tool."));
            }
            let args = match &message["params"]["arguments"] {
                Value::Null => json!({}),
                a => a.clone(),
            };
            let (ok, text) = call(&json!({ "tool": name, "args": args }));
            json!({ "content": [{ "type": "text", "text": text }], "isError": !ok })
        }
        _ => return Some(error(id, -32601, "Method not found.")),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}
