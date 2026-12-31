//! Setting up the console from an AI agent, through the Model Context Protocol (MCP).
//!
//! Three parts:
//! - this file: the tools an agent has, as plain functions on the profiles (what it may
//!   read, what it may change, and every check on what it sends);
//! - `server.rs`: the door of the running CTnext, a socket in its own folder that is only
//!   there while the owner has switched this on;
//! - `stdio.rs`: `ctnext --mcp`, the small program an agent starts; it speaks MCP with
//!   the agent and passes each call through that door.
//!
//! An agent can lay out profiles, pages, keys, knobs and buttons. It cannot press
//! anything, cannot remove a page or profile, and reads no secrets (those are in the
//! keychain, not in the profiles). An action that starts something is shown to the
//! owner first (`Outcome::Change::review`), as for settings from a file.
//!
//! The texts here are for the agent, not for the person: always English, not translated.

use crate::config::{Action, Finding, KeyBinding, KeyStyle, KnobBinding, MAX_PAGES, MAX_STATES, PALETTE, Page, Profile};
use crate::plugins::Manifest;
use crate::protocol::Model;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

pub mod server;
pub mod stdio;
#[cfg(test)]
mod tests;

/// The longest request taken (one line). A whole page of keys with macros fits many
/// times; anything longer is refused unread.
pub const MAX_REQUEST: usize = 256 * 1024;
/// Controls changed by one call.
const MAX_CHANGES: usize = 100;
/// A name on a key, page or profile.
const MAX_NAME: usize = 40;
/// Any other text of an action (a command, a link, text to type).
const MAX_TEXT: usize = 2000;
/// Steps of one macro, and macros inside macros.
const MAX_STEPS: usize = 50;
const MAX_DEPTH: usize = 2;
const MAX_PROFILES: usize = 100;

/// The names of the square buttons as printed on the console, in their order.
const SQUARE_NAMES: [&str; 12] = ["Home", "Enter", "Undo", "Save", "Keyboard", "Fn (left)", "A", "B", "C", "D", "Fn (right)", "E"];

/// One call of a tool.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Request {
    pub tool: String,
    #[serde(default)]
    pub args: Value,
}

/// What a call leads to.
#[derive(Debug)]
pub enum Outcome {
    /// Something to tell the agent; nothing changes.
    Read(String),
    /// New profiles to put in place of the current ones.
    Change {
        profiles: Vec<Profile>,
        /// What to tell the agent once they are in place.
        said: String,
        /// The profile that changed or was added (for CTnext's own log).
        profile: String,
        /// New actions that start something: the owner says yes or no first.
        review: Vec<Finding>,
    },
}

/// The tools, as MCP lists them.
pub fn tools() -> Value {
    let profile = json!({ "type": "string", "description": "Name of the profile, as get_overview gives it." });
    let page = json!({ "type": "integer", "minimum": 1, "description": "Page number, counted from 1." });
    let action = json!({ "type": "object", "description": "An action, in the format describe_actions explains. {\"type\":\"None\"} empties it." });
    // (apart: one json! that deep goes past the macro's limit)
    let second = json!({
        "type": "object",
        "description": "Touch key only: a second state (on/off). Each press does what the state shown does and goes to the next state (after the last, the first again). {\"remove\": true} takes it away, with any further states.",
        "properties": { "label": { "type": "string" }, "icon": { "type": "string" }, "action": { "type": "object" }, "remove": { "type": "boolean" } }
    });
    let more = json!({
        "type": "array",
        "maxItems": MAX_STATES - 2,
        "description": "Touch key with a second state only: its states 3, 4, … in order, each {label, icon, action}. What an item leaves out stays as that state has it (a new state starts as the key looks, doing nothing); states after the list are removed, so [] leaves two states.",
        "items": { "type": "object", "properties": { "label": { "type": "string" }, "icon": { "type": "string" }, "action": { "type": "object" } } }
    });
    json!([
        {
            "name": "get_overview",
            "description": "Lists the profiles of the Loupedeck CT console as CTnext has them, with their pages, and which one is shown now. Start here.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_page",
            "description": "One page of a profile: its 12 touch keys (4 columns, 3 rows; key 1 is top left, key 12 bottom right) and the 6 knobs next to the screen (1-3 left from top to bottom, 4-6 right).",
            "inputSchema": { "type": "object", "properties": { "profile": profile, "page": page }, "required": ["profile", "page"] }
        },
        {
            "name": "get_buttons",
            "description": "The controls of a profile that are the same on every page: the 8 round buttons, the 12 square buttons and the big wheel.",
            "inputSchema": { "type": "object", "properties": { "profile": profile }, "required": ["profile"] }
        },
        {
            "name": "describe_actions",
            "description": "Explains every kind of action a control can have, with the exact JSON to send, the Lightroom Classic commands and the actions of the installed plug-ins. Read this before set_controls.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "list_icons",
            "description": "The icons a key or knob can show. Use a name as \"tabler:<name>\".",
            "inputSchema": { "type": "object", "properties": { "query": { "type": "string", "description": "Part of a name, to narrow the list." } } }
        },
        {
            "name": "set_controls",
            "description": "Changes keys, knobs and buttons of one profile. Only the fields you send change; the rest of a control stays. All changes of one call go in together or not at all. Actions that start an app, command, script or link, type text in a macro or use a plug-in are shown to the owner in CTnext, who must allow them: collect those in one call. The owner can undo a call with Cmd+Z in CTnext.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "profile": profile,
                    "changes": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": MAX_CHANGES,
                        "items": {
                            "type": "object",
                            "properties": {
                                "control": { "type": "string", "enum": ["key", "knob", "round", "square", "wheel"] },
                                "page": { "type": "integer", "minimum": 1, "description": "For a key: its page. For a knob: the knob page, as get_page gives it in knob_page." },
                                "number": { "type": "integer", "minimum": 1, "description": "Which one: key 1-12, knob 1-6, round 1-8, square 1-12. Not for the wheel." },
                                "clear": { "type": "boolean", "description": "Empty the control first (name, icon and actions)." },
                                "label": { "type": "string", "description": "The name shown on it, at most 40 characters." },
                                "color": { "type": "string", "description": "\"#rrggbb\"." },
                                "icon": { "type": "string", "description": "\"tabler:<name>\" from list_icons, or \"\" for none." },
                                "style": { "type": "string", "enum": ["dark", "filled", "outlined", "icon_only", "minimal"], "description": "Keys only: how the touch key looks." },
                                "action": action,
                                "fn_action": { "type": "object", "description": "Round or square button: what it does while a Fn button of the console is held." },
                                "left": { "type": "object", "description": "Knob or wheel: turning left." },
                                "right": { "type": "object", "description": "Knob or wheel: turning right." },
                                "press": { "type": "object", "description": "Knob or wheel: pressing it." },
                                "hint": { "type": "string", "description": "Knob only: a small text of its own under its name on the console (at most 40 characters); \"\" for what CTnext says it does." },
                                "second": second,
                                "more": more
                            },
                            "required": ["control"]
                        }
                    }
                },
                "required": ["profile", "changes"]
            }
        },
        {
            "name": "add_page",
            "description": "Adds an empty page at the end of a profile and says its number.",
            "inputSchema": {
                "type": "object",
                "properties": { "profile": profile, "name": { "type": "string" }, "color": { "type": "string", "description": "\"#rrggbb\" for its keys; left out: the next colour of CTnext's palette." } },
                "required": ["profile", "name"]
            }
        },
        {
            "name": "rename_page",
            "description": "Gives a page another name.",
            "inputSchema": { "type": "object", "properties": { "profile": profile, "page": page, "name": { "type": "string" } }, "required": ["profile", "page", "name"] }
        },
        {
            "name": "add_knob_page",
            "description": "Adds a knob page with six empty knobs, after the knob page \"after\" (left out: at the end), in a profile with knob pages of its own (see get_overview: knob_pages). A profile without them has the knobs on its key pages: add_page then brings new knobs.",
            "inputSchema": { "type": "object", "properties": { "profile": profile, "name": { "type": "string" }, "after": { "type": "integer", "minimum": 1 } }, "required": ["profile", "name"] }
        },
        {
            "name": "rename_knob_page",
            "description": "Gives a knob page of its own another name.",
            "inputSchema": { "type": "object", "properties": { "profile": profile, "knob_page": { "type": "integer", "minimum": 1 }, "name": { "type": "string" } }, "required": ["profile", "knob_page", "name"] }
        },
        {
            "name": "set_workspace",
            "description": "Puts a key page in a workspace (by name; a new name makes a new one; \"\" for none). Swiping and next/previous page stay among the pages of one workspace. get_overview shows each page's workspace.",
            "inputSchema": { "type": "object", "properties": { "profile": profile, "page": page, "workspace": { "type": "string" } }, "required": ["profile", "page", "workspace"] }
        },
        {
            "name": "rename_workspace",
            "description": "Gives a workspace another name, on all its key, knob and wheel pages.",
            "inputSchema": { "type": "object", "properties": { "profile": profile, "workspace": { "type": "string" }, "name": { "type": "string" } }, "required": ["profile", "workspace", "name"] }
        },
        {
            "name": "add_profile",
            "description": "Adds a profile with one empty page. With \"app\" it comes up by itself while that app is in front (the app's name as in the Applications folder, e.g. \"Photoshop\").",
            "inputSchema": { "type": "object", "properties": { "name": { "type": "string" }, "app": { "type": "string" } }, "required": ["name"] }
        }
    ])
}

/// Is `name` one of the tools?
pub fn is_tool(name: &str) -> bool {
    tools().as_array().is_some_and(|t| t.iter().any(|x| x["name"] == name))
}

/// Does what a tool asks, on a copy: nothing is changed here. `shown` is the profile and
/// page CTnext shows now; `console` the console it is for; `plugins` the plug-ins that are
/// allowed to run.
pub fn call(profiles: &[Profile], shown: (usize, usize), console: Model, plugins: &[Arc<Manifest>], request: &Request) -> Result<Outcome, String> {
    let args = &request.args;
    if !(args.is_object() || args.is_null()) {
        return Err("The arguments must be a JSON object.".into());
    }
    match request.tool.as_str() {
        "get_overview" => Ok(Outcome::Read(pretty(&overview(profiles, shown, console)))),
        "get_page" => {
            let p = profile(profiles, args)?;
            let n = page_number(&profiles[p], args)?;
            Ok(Outcome::Read(pretty(&page_json(&profiles[p], n))))
        }
        "get_buttons" => {
            let p = &profiles[profile(profiles, args)?];
            Ok(Outcome::Read(pretty(&json!({
                "profile": p.name,
                "round": p.round.iter().enumerate().map(|(i, k)| key_json(k, json!({ "number": i + 1 }))).collect::<Vec<_>>(),
                "square": p.square.iter().enumerate().map(|(i, k)| key_json(k, json!({ "number": i + 1, "printed": SQUARE_NAMES.get(i) }))).collect::<Vec<_>>(),
                "wheel": knob_json(&p.wheel, json!({})),
                "wheel_pages": p.wheel_pages.iter().map(|w| w.name.as_str()).collect::<Vec<_>>(),
                "note": "Round 1-8 normally go to pages; the two Fn squares and Keyboard are the console's own: leave them unless asked. Wheel pages can be read here but not changed."
            }))))
        }
        "describe_actions" => Ok(Outcome::Read(describe_actions(plugins))),
        "list_icons" => {
            let q = args["query"].as_str().unwrap_or("").to_lowercase();
            let names: Vec<&str> =
                crate::symbols::PICKER.iter().filter(|(n, words)| q.is_empty() || n.contains(&q) || words.contains(&q)).map(|(n, _)| *n).collect();
            Ok(Outcome::Read(pretty(&json!({ "use_as": "tabler:<name>", "icons": names }))))
        }
        "set_controls" => set_controls(profiles, console, plugins, args),
        "add_page" => {
            let p = profile(profiles, args)?;
            let name = name_of(args, "name")?;
            let mut all = profiles.to_vec();
            let prof = &mut all[p];
            if prof.pages.len() >= MAX_PAGES {
                return Err(format!("Profile \"{}\" already has {MAX_PAGES} pages, the most there can be.", prof.name));
            }
            let color = match args["color"].as_str() {
                Some(c) => color(c)?,
                None => PALETTE[prof.pages.len() % PALETTE.len()],
            };
            let at = prof.pages.len();
            prof.insert_page(at, Page::empty(&name, color));
            let number = all[p].pages.len();
            let knobs = if all[p].knob_pages.is_empty() { "" } else { " This profile has knob pages of its own: the new page shows one of those." };
            Ok(Outcome::Change {
                said: format!("Page {number} (\"{name}\") added to profile \"{}\".{knobs}", all[p].name),
                profile: all[p].name.clone(),
                profiles: all,
                review: Vec::new(),
            })
        }
        "rename_page" => {
            let p = profile(profiles, args)?;
            let n = page_number(&profiles[p], args)?;
            let name = name_of(args, "name")?;
            let mut all = profiles.to_vec();
            all[p].pages[n].name = name.clone();
            Ok(Outcome::Change {
                said: format!("Page {} of profile \"{}\" is now called \"{name}\".", n + 1, all[p].name),
                profile: all[p].name.clone(),
                profiles: all,
                review: Vec::new(),
            })
        }
        "add_knob_page" => {
            let p = profile(profiles, args)?;
            let name = name_of(args, "name")?;
            let mut all = profiles.to_vec();
            let prof = &mut all[p];
            if prof.knob_pages.is_empty() {
                return Err(format!("Profile \"{}\" has no knob pages of its own: its knobs are on its key pages, and add_page brings new ones.", prof.name));
            }
            let count = prof.knob_pages.len();
            let after = match &args["after"] {
                Value::Null => count,
                _ => index(args, "after", count, "knob page")? + 1,
            };
            // (in the workspace of the one it comes after, so swiping reaches it)
            let mut page = Page::empty(&name, PALETTE[0]);
            page.group = prof.knob_pages.get(after.saturating_sub(1)).map(|k| k.group.clone()).unwrap_or_default();
            let at = prof
                .insert_knob_page(after, page)
                .ok_or_else(|| format!("Profile \"{}\" already has {MAX_PAGES} knob pages, the most there can be.", prof.name))?;
            Ok(Outcome::Change {
                said: format!("Knob page {} (\"{name}\") added to profile \"{}\". The key pages keep the knob pages they had.", at + 1, all[p].name),
                profile: all[p].name.clone(),
                profiles: all,
                review: Vec::new(),
            })
        }
        "rename_knob_page" => {
            let p = profile(profiles, args)?;
            if profiles[p].knob_pages.is_empty() {
                return Err(format!("Profile \"{}\" has no knob pages of its own.", profiles[p].name));
            }
            let n = index(args, "knob_page", profiles[p].knob_pages.len(), "knob page")?;
            let name = name_of(args, "name")?;
            let mut all = profiles.to_vec();
            all[p].knob_pages[n].name = name.clone();
            Ok(Outcome::Change {
                said: format!("Knob page {} of profile \"{}\" is now called \"{name}\".", n + 1, all[p].name),
                profile: all[p].name.clone(),
                profiles: all,
                review: Vec::new(),
            })
        }
        "set_workspace" => {
            let p = profile(profiles, args)?;
            let n = page_number(&profiles[p], args)?;
            let workspace = clean(args["workspace"].as_str().ok_or("\"workspace\" must be a text (\"\" for none).")?.trim(), MAX_NAME, "workspace")?;
            let mut all = profiles.to_vec();
            all[p].pages[n].group = workspace.clone();
            let said = if workspace.is_empty() {
                format!("Page {} of profile \"{}\" is in no workspace now.", n + 1, all[p].name)
            } else {
                format!("Page {} of profile \"{}\" is in workspace \"{workspace}\" now.", n + 1, all[p].name)
            };
            Ok(Outcome::Change { said, profile: all[p].name.clone(), profiles: all, review: Vec::new() })
        }
        "rename_workspace" => {
            let p = profile(profiles, args)?;
            let old = args["workspace"].as_str().ok_or("\"workspace\" is missing.")?;
            if !profiles[p].workspaces().iter().any(|w| w == old) {
                return Err(format!(
                    "Profile \"{}\" has no workspace \"{}\" (see get_overview).",
                    profiles[p].name,
                    old.chars().take(MAX_NAME).collect::<String>()
                ));
            }
            let name = name_of(args, "name")?;
            let mut all = profiles.to_vec();
            all[p].rename_workspace(old, &name);
            Ok(Outcome::Change {
                said: format!("Workspace \"{old}\" of profile \"{}\" is now called \"{name}\".", all[p].name),
                profile: all[p].name.clone(),
                profiles: all,
                review: Vec::new(),
            })
        }
        "add_profile" => {
            if profiles.len() >= MAX_PROFILES {
                return Err(format!("There are {MAX_PROFILES} profiles already, the most there can be."));
            }
            let wanted = name_of(args, "name")?;
            let app = match &args["app"] {
                Value::Null => String::new(),
                v => clean(v.as_str().ok_or("\"app\" must be a text.")?, MAX_NAME * 2, "app")?,
            };
            if crate::lightroom::is_classic(&app) {
                // CTnext makes that one itself, with its link to Lightroom
                return Err("A profile for Lightroom Classic is made in CTnext itself: ask the owner to click + next to the profiles and choose Lightroom Classic. After that you can change it here.".into());
            }
            // CTnext's own start for a profile: page buttons, Fn and keyboard mode in place
            let mut new = Profile::empty();
            new.app = app.clone();
            // "Go to profile" goes by name, so names are unique
            new.name = crate::config::unique_name(profiles, &wanted, None);
            new.normalise();
            let mut all = profiles.to_vec();
            let name = new.name.clone();
            all.push(new);
            let follows = if app.is_empty() { String::new() } else { format!(" It comes up while \"{app}\" is in front.") };
            Ok(Outcome::Change {
                said: format!("Profile \"{name}\" added, with one empty page.{follows}"),
                profile: name.clone(),
                profiles: all,
                review: Vec::new(),
            })
        }
        other => Err(format!("There is no tool \"{}\".", other.chars().take(60).collect::<String>())),
    }
}

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

/// The profile named in `args` (upper and lower case alike).
fn profile(profiles: &[Profile], args: &Value) -> Result<usize, String> {
    let wanted = args["profile"].as_str().ok_or("\"profile\" is missing: the name of a profile, as get_overview gives it.")?;
    profiles.iter().position(|p| p.name == wanted).or_else(|| profiles.iter().position(|p| p.name.to_lowercase() == wanted.to_lowercase())).ok_or_else(|| {
        let names: Vec<&str> = profiles.iter().map(|p| p.name.as_str()).take(MAX_PROFILES).collect();
        format!("There is no profile \"{}\". The profiles are: {}.", wanted.chars().take(60).collect::<String>(), names.join(", "))
    })
}

/// A number counted from 1 in `args`, as an index, below `count`.
fn index(args: &Value, field: &str, count: usize, what: &str) -> Result<usize, String> {
    let n = args[field].as_u64().ok_or_else(|| format!("\"{field}\" is missing: a number from 1 to {count}."))?;
    if n == 0 || n > count as u64 {
        return Err(format!("There is no {what} {n}: they go from 1 to {count}."));
    }
    Ok(n as usize - 1)
}

fn page_number(p: &Profile, args: &Value) -> Result<usize, String> {
    index(args, "page", p.pages.len(), "page")
}

/// The waits of one macro together, at most (10 minutes).
const MAX_TOTAL_WAIT_MS: u64 = 600_000;

/// A character that shows as nothing or changes how the text around it shows (the
/// direction marks and overrides, zero-width characters, the soft hyphen).
fn is_hidden(c: char) -> bool {
    matches!(c, '\u{00AD}' | '\u{061C}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
}

/// A text from outside: within its length, without control characters.
fn clean(text: &str, max: usize, what: &str) -> Result<String, String> {
    if text.chars().count() > max {
        return Err(format!("The {what} is longer than {max} characters."));
    }
    if text.chars().any(|c| c.is_control()) {
        return Err(format!("The {what} has a control character (a line break, a tab) in it."));
    }
    Ok(text.to_string())
}

fn name_of(args: &Value, field: &str) -> Result<String, String> {
    let name = clean(args[field].as_str().ok_or_else(|| format!("\"{field}\" is missing."))?.trim(), MAX_NAME, "name")?;
    if name.is_empty() {
        return Err("The name is empty.".into());
    }
    Ok(name)
}

fn color(text: &str) -> Result<[u8; 3], String> {
    let hex = text
        .strip_prefix('#')
        .filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("A colour is written as \"#rrggbb\", e.g. \"#ff8800\".")?;
    let part = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0);
    Ok([part(0), part(2), part(4)])
}

fn color_text(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// An icon as the agent sees it: a built-in one by name; a picture of the owner's own
/// only as "(own picture)" (its place on this Mac is nothing an agent needs).
fn icon_text(icon: &str) -> &str {
    if icon.is_empty() || icon.starts_with("tabler:") { icon } else { "(own picture)" }
}

fn icon(text: &str) -> Result<String, String> {
    if text.is_empty() {
        return Ok(String::new());
    }
    match text.strip_prefix("tabler:") {
        Some(name) if crate::symbols::svg(name).is_some() => Ok(text.to_string()),
        _ => Err(format!("There is no icon \"{}\": use \"tabler:<name>\" with a name from list_icons, or \"\".", text.chars().take(60).collect::<String>())),
    }
}

/// An action as the agent sees it: page numbers counted from 1, as everywhere here.
fn action_json(a: &Action) -> Value {
    let mut a = a.clone();
    a.walk_mut(&mut |x| {
        if let Action::GotoPage { page }
        | Action::GotoKnobPage { page }
        | Action::GotoWheelPage { page }
        | Action::HoldPage { page }
        | Action::MacFn { page: Some(page), .. } = x
        {
            *page = page.saturating_add(1);
        }
    });
    serde_json::to_value(&a).unwrap_or(Value::Null)
}

fn key_json(k: &KeyBinding, mut out: Value) -> Value {
    out["label"] = json!(k.label);
    out["color"] = json!(color_text(k.color));
    out["icon"] = json!(icon_text(&k.icon));
    out["action"] = action_json(&k.action);
    if k.fn_action != Action::None {
        out["fn_action"] = action_json(&k.fn_action);
    }
    let state = |s: &crate::config::KeyState| json!({ "label": s.label, "icon": icon_text(&s.icon), "action": action_json(&s.action) });
    if let Some(s) = &k.second {
        out["second"] = state(s);
    }
    if !k.more.is_empty() {
        out["more"] = Value::Array(k.more.iter().map(state).collect());
    }
    out
}

fn knob_json(k: &KnobBinding, mut out: Value) -> Value {
    out["label"] = json!(k.label);
    out["color"] = json!(color_text(k.color));
    out["icon"] = json!(icon_text(&k.icon));
    out["left"] = action_json(&k.left);
    out["right"] = action_json(&k.right);
    out["press"] = action_json(&k.press);
    if !k.hint.is_empty() {
        out["hint"] = json!(k.hint);
    }
    out
}

fn overview(profiles: &[Profile], shown: (usize, usize), console: Model) -> Value {
    let list: Vec<Value> = profiles
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut v = json!({
                "name": p.name,
                "for_app": if p.app.is_empty() { Value::Null } else { json!(p.app) },
                "pages": p.pages.iter().enumerate().map(|(n, pg)| {
                    let mut v = json!({ "page": n + 1, "name": pg.name });
                    if !pg.group.is_empty() {
                        v["workspace"] = json!(pg.group);
                    }
                    v
                }).collect::<Vec<_>>(),
            });
            if !p.knob_pages.is_empty() {
                v["knob_pages"] = json!(p.knob_pages.iter().enumerate().map(|(n, pg)| json!({ "knob_page": n + 1, "name": pg.name })).collect::<Vec<_>>());
            }
            if i == 0 {
                v["main_profile"] = json!(true);
            }
            v
        })
        .collect();
    json!({
        "console": if console.has_lower_half() {
            "Loupedeck CT: 12 touch keys and 6 knobs per page; 8 round buttons, 12 square buttons and a big wheel per profile."
        } else {
            "Loupedeck Live: 12 touch keys and 6 knobs per page; 8 round buttons per profile. It has no square buttons and no wheel: those of a profile are not used."
        },
        "shown_now": profiles.get(shown.0).map(|p| json!({ "profile": p.name, "page": shown.1.min(p.pages.len().saturating_sub(1)) + 1 })),
        "profiles": list,
    })
}

fn page_json(p: &Profile, n: usize) -> Value {
    let page = &p.pages[n];
    let knob_page = p.default_knobs(n);
    let knobs = &p.knob_pages()[knob_page];
    let mut v = json!({
        "profile": p.name,
        "page": n + 1,
        "name": page.name,
        "keys": page.keys.iter().enumerate().map(|(i, k)| {
            let mut out = key_json(k, json!({ "number": i + 1, "row": i / 4 + 1, "column": i % 4 + 1 }));
            out["style"] = serde_json::to_value(k.style).unwrap_or(Value::Null);
            if (k.block.w, k.block.h) != (1, 1) {
                out["covers"] = json!(format!("{} wide, {} high", k.block.w, k.block.h));
            }
            out
        }).collect::<Vec<_>>(),
        "knob_page": knob_page + 1,
        "knobs": knobs.knobs.iter().enumerate().map(|(i, k)| knob_json(k, json!({ "number": i + 1, "side": if i < 3 { "left" } else { "right" } }))).collect::<Vec<_>>(),
    });
    if !p.knob_pages.is_empty() {
        v["note"] = json!(format!(
            "This profile has knob pages of its own (\"{}\" is shown with this page): several key pages can share one, so changing a knob changes it for all of them.",
            knobs.name
        ));
    }
    v
}

/// One change of `set_controls`, as sent. An unknown field is refused, so a misspelled
/// one is not silently skipped.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    control: String,
    page: Option<usize>,
    number: Option<usize>,
    #[serde(default)]
    clear: bool,
    label: Option<String>,
    color: Option<String>,
    icon: Option<String>,
    style: Option<KeyStyle>,
    action: Option<Action>,
    fn_action: Option<Action>,
    left: Option<Action>,
    right: Option<Action>,
    press: Option<Action>,
    hint: Option<String>,
    second: Option<SecondIn>,
    more: Option<Vec<StateIn>>,
}

/// A further state of a key with several (see `KeyBinding::more`), as sent.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StateIn {
    label: Option<String>,
    icon: Option<String>,
    action: Option<Action>,
}

/// The second state of a key with two, as sent (see `KeyBinding::second`).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SecondIn {
    label: Option<String>,
    icon: Option<String>,
    action: Option<Action>,
    #[serde(default)]
    remove: bool,
}

/// What a profile offers to check an action against.
struct Limits<'a> {
    pages: usize,
    knob_pages: usize,
    wheel_pages: usize,
    profiles: Vec<&'a str>,
    plugins: &'a [Arc<Manifest>],
}

/// An action as sent, checked, with its page numbers turned into CTnext's own (from 0).
fn checked(mut a: Action, l: &Limits, depth: usize) -> Result<Action, String> {
    let text = |t: &str, what: &str| -> Result<(), String> {
        if t.chars().count() > MAX_TEXT {
            return Err(format!("The {what} is longer than {MAX_TEXT} characters."));
        }
        if t.trim().is_empty() {
            return Err(format!("The {what} is empty."));
        }
        // the owner approves what the question shows: nothing in it may look different
        // from what it does (a line break pushing the rest out of sight, a character that
        // turns text around or is invisible). Text to type may have its lines and tabs.
        let typed = what == "text";
        if t.chars().any(|c| is_hidden(c) || (c.is_control() && !(typed && matches!(c, '\n' | '\t')))) {
            return Err(format!("The {what} has a line break, a control character or an invisible character in it."));
        }
        Ok(())
    };
    let step = |v: i32, max: i32, what: &str| if (-max..=max).contains(&v) { Ok(()) } else { Err(format!("\"{what}\" goes from -{max} to {max}.")) };
    let page = |n: &mut usize, count: usize, what: &str| -> Result<(), String> {
        if *n == 0 || *n > count {
            return Err(format!("There is no {what} {n}: they go from 1 to {count}."));
        }
        *n -= 1;
        Ok(())
    };
    let one_of = |v: &str, list: &[(&str, &str)], what: &str| {
        if list.iter().any(|(id, _)| *id == v) {
            Ok(())
        } else {
            Err(format!(
                "\"{}\" is no {what}; choose from: {}.",
                v.chars().take(40).collect::<String>(),
                list.iter().map(|(id, _)| *id).collect::<Vec<_>>().join(", ")
            ))
        }
    };
    match &mut a {
        Action::None
        | Action::Mute
        | Action::NextPage
        | Action::PrevPage
        | Action::MacFn { page: None, .. }
        | Action::WheelHome
        | Action::BackToApp
        | Action::KeyboardMode
        | Action::MainProfile
        | Action::Back
        | Action::Timer
        | Action::Clipboard => {}
        Action::Lightroom { parameter, direction } => {
            let slider = crate::lightroom::PARAMETERS.iter().any(|(p, _)| p == parameter);
            let turned = slider || crate::lightroom::is_adjustable(parameter);
            if !(slider || crate::lightroom::is_command(parameter)) {
                return Err(format!("\"{}\" is no Lightroom slider or command (see describe_actions).", parameter.chars().take(60).collect::<String>()));
            }
            text(parameter, "Lightroom command")?;
            let max = if crate::lightroom::is_adjustable(parameter) { 2 } else { 1 };
            if !turned && *direction != 0 {
                return Err("A Lightroom command that is pressed has direction 0.".into());
            }
            step(*direction, max, "direction")?;
        }
        Action::Shortcut { keys } => {
            text(keys, "shortcut")?;
            let (mods, key) = crate::actions::parse_shortcut(keys);
            if let Some(m) = mods.iter().find(|m| !["cmd", "shift", "alt", "ctrl", "fn"].contains(&m.as_str())) {
                return Err(format!("\"{}\" is no modifier key: use cmd, shift, alt, ctrl.", m.chars().take(20).collect::<String>()));
            }
            if !crate::actions::is_key_name(&key) {
                return Err(format!("\"{}\" is no key CTnext knows (see describe_actions).", key.chars().take(20).collect::<String>()));
            }
        }
        Action::Text { text: t } => {
            text(t, "text")?;
            if t.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
                return Err("The text has a control character in it.".into());
            }
        }
        Action::OpenApp { name, .. } => text(name, "app name")?,
        Action::OpenUrl { url } => {
            text(url, "link")?;
            if !(url.starts_with("https://") || url.starts_with("http://")) {
                return Err("A link starts with https:// or http://.".into());
            }
        }
        Action::Shell { command } => text(command, "command")?,
        Action::AudioOutput { device } => {
            if !device.is_empty() {
                text(device, "sound output")?;
            }
        }
        Action::PlaySound { path } | Action::OpenFile { path } => {
            text(path, "path")?;
            if !(path.starts_with('/') || path.starts_with("~/")) {
                return Err("A path starts with / or ~/ (the home folder).".into());
            }
        }
        Action::Volume { step: s } => step(*s, 100, "step")?,
        Action::Brightness { step: s } => step(*s, 10, "step")?,
        Action::Scroll { dx, dy } | Action::Mouse { dx, dy, .. } => {
            step(*dx, 500, "dx")?;
            step(*dy, 500, "dy")?;
        }
        Action::GotoPage { page: n } | Action::HoldPage { page: n } | Action::MacFn { page: Some(n), .. } => page(n, l.pages, "page")?,
        Action::GotoKnobPage { page: n } => page(n, l.knob_pages, "knob page")?,
        Action::GotoWheelPage { page: n } => page(n, l.wheel_pages, "wheel page")?,
        Action::Unavailable { .. } => return Err("\"Unavailable\" marks a command CTnext cannot do: it cannot be set.".into()),
        Action::Raycast { link, title, args } => {
            text(link, "Raycast link")?;
            text(title, "title")?;
            if !link.starts_with("raycast://") {
                return Err("A Raycast link starts with raycast://.".into());
            }
            if args.len() > 20 || args.iter().any(|(k, v)| k.len() > 100 || v.chars().count() > MAX_TEXT) {
                return Err("Too many or too long Raycast arguments.".into());
            }
        }
        Action::RaycastScript { path, title } => {
            text(path, "script path")?;
            text(title, "title")?;
        }
        Action::Media { command } => one_of(command, &crate::config::MEDIA, "media command")?,
        Action::System { function } => one_of(function, &crate::config::SYSTEM, "macOS function")?,
        Action::FinalCutApply { what, name } => {
            one_of(what, &[("effect", ""), ("transition", "")], "kind (effect or transition)")?;
            text(name, "name")?;
            if name.trim().is_empty() || name.chars().count() > crate::finalcut::MAX_NAME || name.chars().any(char::is_control) {
                return Err("Give the name of the effect or transition as Final Cut Pro's browser shows it.".into());
            }
        }
        Action::FinalCut { control, step: s } => {
            one_of(control, crate::finalcut::CONTROLS, "Final Cut Pro colour control")?;
            step(*s, crate::finalcut::MAX_STEP, "step")?;
        }
        Action::Resolve { control, step: s } => {
            one_of(control, crate::resolve::CONTROLS, "DaVinci Resolve colour control")?;
            step(*s, crate::resolve::MAX_STEP, "step")?;
        }
        Action::Premiere { control, step: s } => {
            one_of(control, &crate::premiere_link::choices(), "Premiere Pro control")?;
            step(*s, crate::premiere_link::MAX_STEP, "step")?;
        }
        Action::Info { what } => one_of(what, crate::config::INFO, "thing an info key shows")?,
        Action::HoldKey { key } => one_of(key, crate::actions::HOLD_KEYS, "key to hold")?,
        Action::Click { button, with } => {
            one_of(button, &crate::config::CLICKS, "mouse button")?;
            if !with.is_empty() {
                one_of(with, crate::actions::HOLD_KEYS, "key to hold")?;
            }
        }
        Action::Wait { ms } => {
            if *ms > 60_000 {
                return Err("A wait is at most 60000 ms.".into());
            }
        }
        Action::SetVolume { level } => {
            if *level > 100 {
                return Err("A volume level goes from 0 to 100.".into());
            }
        }
        Action::GotoProfile { name } => {
            if !l.profiles.contains(&name.as_str()) {
                return Err(format!("There is no profile \"{}\" to go to.", name.chars().take(60).collect::<String>()));
            }
        }
        Action::Sequence { steps } => {
            if depth >= MAX_DEPTH {
                return Err(format!("Macros inside macros go at most {MAX_DEPTH} deep."));
            }
            if steps.is_empty() || steps.len() > MAX_STEPS {
                return Err(format!("A macro has 1 to {MAX_STEPS} steps."));
            }
            for s in steps.iter_mut() {
                *s = checked(std::mem::take(s), l, depth + 1)?;
            }
            // its waits together, macros inside it too: a key is not busy for hours
            // (each wait alone is at most a minute, but there can be thousands)
            if depth == 0 {
                let mut total: u64 = 0;
                for s in steps.iter_mut() {
                    s.walk_mut(&mut |x| {
                        if let Action::Wait { ms } = x {
                            total = total.saturating_add(*ms as u64);
                        }
                    });
                }
                if total > MAX_TOTAL_WAIT_MS {
                    return Err(format!("The waits of a macro come to at most {} minutes together.", MAX_TOTAL_WAIT_MS / 60_000));
                }
            }
        }
        Action::Plugin { plugin, action, params, .. } => {
            let m = l.plugins.iter().find(|m| m.id == *plugin).ok_or_else(|| {
                format!("There is no plug-in \"{}\" that is allowed to run (see describe_actions).", plugin.chars().take(60).collect::<String>())
            })?;
            let spec = m.action(action).ok_or_else(|| format!("Plug-in \"{}\" has no action \"{}\".", m.id, action.chars().take(60).collect::<String>()))?;
            for (k, v) in params.iter() {
                if !spec.params.iter().any(|p| p.id == *k) {
                    return Err(format!("Action \"{}\" of plug-in \"{}\" has no setting \"{}\".", spec.id, m.id, k.chars().take(60).collect::<String>()));
                }
                if v.chars().count() > MAX_TEXT || v.chars().any(|c| c.is_control()) {
                    return Err(format!("Setting \"{k}\" is too long or has a control character in it."));
                }
            }
        }
    }
    Ok(a)
}

/// Its place, in the words the owner sees in the question.
fn place(p: &Profile, c: &Change, page: usize) -> String {
    let front = format!("{}: ", p.name);
    let n = c.number.unwrap_or(0);
    match c.control.as_str() {
        "key" => {
            let at = t!("{place}Page {p0} ({p1}) · ", place = front, p0 = page + 1, p1 = p.pages[page].name);
            t!("{place}key {p0}", place = at, p0 = n)
        }
        "knob" => {
            let name = &p.knob_pages()[page].name;
            let at = if p.knob_pages.is_empty() {
                t!("{place}Page {p0} ({p1}) · ", place = front, p0 = page + 1, p1 = name)
            } else {
                t!("{place}Knob page {p0} ({p1}) · ", place = front, p0 = page + 1, p1 = name)
            };
            t!("{place}knob {p0}", place = at, p0 = n)
        }
        "round" => t!("{place}Round button {p0}", place = front, p0 = n),
        "square" => t!("{place}Square button {p0}", place = front, p0 = n),
        _ => t!("{place}Wheel", place = front),
    }
}

fn set_controls(profiles: &[Profile], console: Model, plugins: &[Arc<Manifest>], args: &Value) -> Result<Outcome, String> {
    let p = profile(profiles, args)?;
    let changes = args["changes"].as_array().ok_or("\"changes\" is missing: a list of changes.")?;
    if changes.is_empty() || changes.len() > MAX_CHANGES {
        return Err(format!("One call takes 1 to {MAX_CHANGES} changes."));
    }
    let mut all = profiles.to_vec();
    let limits = Limits {
        pages: profiles[p].pages.len(),
        knob_pages: profiles[p].knob_pages().len(),
        wheel_pages: profiles[p].wheel_pages.len(),
        profiles: profiles.iter().map(|x| x.name.as_str()).collect(),
        plugins,
    };
    let mut review = Vec::new();
    for (i, raw) in changes.iter().enumerate() {
        let at = |e: String| format!("Change {}: {e} Nothing was changed.", i + 1);
        let c: Change = serde_json::from_value(raw.clone()).map_err(|e| at(format!("not understood ({e}).")))?;
        let prof = &mut all[p];
        let is_key = matches!(c.control.as_str(), "key" | "round" | "square");
        let is_knob = matches!(c.control.as_str(), "knob" | "wheel");
        if !(is_key || is_knob) {
            return Err(at("\"control\" is key, knob, round, square or wheel.".into()));
        }
        if !console.has_lower_half() && matches!(c.control.as_str(), "square" | "wheel") {
            return Err(at(format!("this console ({}) has no square buttons and no wheel.", console.name())));
        }
        if is_key && (c.left.is_some() || c.right.is_some() || c.press.is_some()) {
            return Err(at("a key or button has \"action\" and \"fn_action\", not left, right or press.".into()));
        }
        if (c.second.is_some() || c.more.is_some()) && c.control != "key" {
            return Err(at("only a touch key has a \"second\" state or \"more\".".into()));
        }
        if c.more.as_ref().is_some_and(|m| m.len() > MAX_STATES - 2) {
            return Err(at(format!("a key has at most {MAX_STATES} states: \"more\" holds at most {} of them.", MAX_STATES - 2)));
        }
        if c.more.is_some() && c.second.as_ref().is_some_and(|s| s.remove) {
            return Err(at("\"more\" needs a second state, and this change removes it.".into()));
        }
        if c.hint.is_some() && c.control != "knob" {
            return Err(at("only a knob has a \"hint\".".into()));
        }
        if is_knob && (c.action.is_some() || c.fn_action.is_some() || c.style.is_some()) {
            return Err(at("a knob or the wheel has left, right and press, not \"action\", \"fn_action\" or \"style\".".into()));
        }
        if c.style.is_some() && c.control != "key" {
            return Err(at("only a touch key has a \"style\".".into()));
        }
        let raw_args = json!({ "page": c.page, "number": c.number });
        let (page, number) = match c.control.as_str() {
            "key" => (index(&raw_args, "page", prof.pages.len(), "page").map_err(at)?, index(&raw_args, "number", 12, "key").map_err(at)?),
            "knob" => (index(&raw_args, "page", prof.knob_pages().len(), "knob page").map_err(at)?, index(&raw_args, "number", 6, "knob").map_err(at)?),
            "round" => (0, index(&raw_args, "number", 8, "round button").map_err(at)?),
            "square" => (0, index(&raw_args, "number", 12, "square button").map_err(at)?),
            _ => (0, 0),
        };
        let label = c.label.as_deref().map(|l| clean(l, MAX_NAME, "label")).transpose().map_err(at)?;
        let colour = c.color.as_deref().map(color).transpose().map_err(at)?;
        let picture = c.icon.as_deref().map(icon).transpose().map_err(at)?;
        let act = |a: &Option<Action>| a.clone().map(|a| checked(a, &limits, 0)).transpose();
        let (action, fn_action, left, right, press) =
            (act(&c.action).map_err(at)?, act(&c.fn_action).map_err(at)?, act(&c.left).map_err(at)?, act(&c.right).map_err(at)?, act(&c.press).map_err(at)?);
        let hint = c.hint.as_deref().map(|h| clean(h.trim(), MAX_NAME, "hint")).transpose().map_err(at)?;
        let second = match &c.second {
            Some(s) if s.remove => Some(None),
            Some(s) => Some(Some((
                s.label.as_deref().map(|l| clean(l, MAX_NAME, "label of the second state")).transpose().map_err(at)?,
                s.icon.as_deref().map(icon).transpose().map_err(at)?,
                act(&s.action).map_err(at)?,
            ))),
            None => None,
        };
        let mut more = Vec::new();
        for (n, s) in c.more.iter().flatten().enumerate() {
            let what = format!("label of state {}", n + 3);
            more.push((
                s.label.as_deref().map(|l| clean(l, MAX_NAME, &what)).transpose().map_err(at)?,
                s.icon.as_deref().map(icon).transpose().map_err(at)?,
                act(&s.action).map_err(at)?,
            ));
        }
        let where_ = place(prof, &c, page);
        if is_key {
            let k = match c.control.as_str() {
                "key" => &mut prof.pages[page].keys[number],
                "round" => &mut prof.round[number],
                _ => &mut prof.square[number],
            };
            let before = k.clone();
            if c.clear {
                // its colour stays: an emptied key still belongs to its page
                *k = KeyBinding { color: k.color, page_color: k.page_color, ..Default::default() };
            }
            if let Some(l) = label {
                k.label = l;
            }
            if let Some(col) = colour {
                k.color = col;
                k.page_color = false;
            }
            if let Some(pic) = picture {
                k.icon_tint = !pic.is_empty();
                k.icon = pic;
            }
            if let Some(s) = c.style {
                k.style = s;
            }
            if let Some(a) = action {
                k.action = a;
            }
            if let Some(a) = fn_action {
                k.fn_action = a;
            }
            match second {
                Some(None) => {
                    k.second = None;
                    k.more.clear();
                }
                Some(Some((label, pic, action))) => {
                    // a new one starts as the first looks, doing nothing yet
                    let s = k.second.get_or_insert_with(|| crate::config::KeyState {
                        label: k.label.clone(),
                        icon: k.icon.clone(),
                        icon_tint: k.icon_tint,
                        ..Default::default()
                    });
                    if let Some(l) = label {
                        s.label = l;
                    }
                    if let Some(p) = pic {
                        s.icon_tint = !p.is_empty();
                        s.icon = p;
                    }
                    if let Some(a) = action {
                        s.action = a;
                    }
                }
                None => {}
            }
            if c.more.is_some() {
                if k.second.is_none() {
                    return Err(at("\"more\" needs a second state first: send \"second\" too.".into()));
                }
                k.more.truncate(more.len());
                for (n, (label, pic, action)) in more.into_iter().enumerate() {
                    if n >= k.more.len() {
                        // a new one starts as the first looks, doing nothing yet
                        k.more.push(crate::config::KeyState { label: k.label.clone(), icon: k.icon.clone(), icon_tint: k.icon_tint, ..Default::default() });
                    }
                    let Some(s) = k.more.get_mut(n) else { break };
                    if let Some(l) = label {
                        s.label = l;
                    }
                    if let Some(p) = pic {
                        s.icon_tint = !p.is_empty();
                        s.icon = p;
                    }
                    if let Some(a) = action {
                        s.action = a;
                    }
                }
            }
            // only what is new is asked about: what was there, the owner already has
            let mut was = before;
            let old = crate::config::review(&mut |f| was.for_each_top(&where_, f));
            review.extend(crate::config::review(&mut |f| k.for_each_top(&where_, f)).into_iter().filter(|f| !old.contains(f)));
        } else {
            let k = if c.control == "knob" { &mut prof.knob_pages_mut()[page].knobs[number] } else { &mut prof.wheel };
            let before = k.clone();
            if c.clear {
                *k = KnobBinding { color: k.color, ..Default::default() };
            }
            if let Some(h) = hint {
                k.hint = h;
            }
            if let Some(l) = label {
                k.label = l;
            }
            if let Some(col) = colour {
                k.color = col;
            }
            if let Some(pic) = picture {
                k.icon_tint = !pic.is_empty();
                k.icon = pic;
            }
            if let Some(a) = left {
                k.left = a;
            }
            if let Some(a) = right {
                k.right = a;
            }
            if let Some(a) = press {
                k.press = a;
            }
            let mut was = before;
            let old = crate::config::review(&mut |f| was.for_each_top(&where_, f));
            review.extend(crate::config::review(&mut |f| k.for_each_top(&where_, f)).into_iter().filter(|f| !old.contains(f)));
        }
    }
    let name = all[p].name.clone();
    let n = changes.len();
    Ok(Outcome::Change {
        said: format!("{n} control(s) of profile \"{name}\" changed. The owner can undo this with Cmd+Z in CTnext."),
        profile: name.clone(),
        profiles: all,
        review,
    })
}

fn describe_actions(plugins: &[Arc<Manifest>]) -> String {
    let mut out = String::from(ACTIONS);
    out.push_str("\n## Lightroom Classic sliders (turned: direction -1 or 1; direction 0 resets)\n");
    out.push_str(&crate::lightroom::PARAMETERS.iter().map(|(id, name)| format!("{id} ({name})")).collect::<Vec<_>>().join(", "));
    out.push_str("\n\n## Lightroom Classic commands (pressed: direction 0)\n");
    out.push_str(&crate::lightroom::COMMANDS.iter().map(|(id, name)| format!("{id} ({name})")).collect::<Vec<_>>().join(", "));
    out.push_str("\nTurned like a knob (direction -2..2, 0 resets): CropRotate, CropSize, Zoom, SpotSize, SpotFeather.\n");
    out.push_str("With an argument: \"Preset~Folder|Name\", \"Filter~rating=3\", \"Export~Folder/Name\", \"Aspect~16:9\".\n");
    out.push_str("\n## Plug-ins that are allowed to run\n");
    if plugins.is_empty() {
        out.push_str("None.\n");
    }
    for m in plugins {
        out.push_str(&format!("\n### {} (plugin \"{}\")\n{}\n", m.name, m.id, m.description));
        for a in &m.actions {
            out.push_str(&format!(
                "- action \"{}\": {}{}",
                a.id,
                a.name,
                if a.description.is_empty() { String::new() } else { format!(" ({})", a.description) }
            ));
            for p in &a.params {
                let options = if p.options.is_empty() {
                    if p.choices.is_empty() {
                        String::new()
                    } else {
                        " (chosen from a list of the plug-in: leave it out and let the owner pick it in CTnext)".to_string()
                    }
                } else {
                    format!(" = {}", p.options.iter().map(|o| o.value.as_str()).collect::<Vec<_>>().join(" | "))
                };
                out.push_str(&format!("\n    setting \"{}\" ({}, {}){options}", p.id, p.name, p.kind));
            }
            out.push('\n');
        }
    }
    out
}

/// The fixed part of `describe_actions`.
const ACTIONS: &str = r#"# Actions in CTnext

An action is a JSON object with a "type". Page numbers count from 1.

## Keyboard and text
{"type":"Shortcut","keys":"cmd+shift+z"}   modifiers cmd, shift, alt, ctrl, then one key: a letter, a digit,
    f1-f12, return, tab, space, delete, escape, forwarddelete, home, end, pageup, pagedown, left, right, up, down,
    or one of - = [ ] ; ' , . / \ `
{"type":"Text","text":"Hello"}             types the text
{"type":"HoldKey","key":"alt"}             holds alt, cmd, shift or ctrl while the button is held
{"type":"System","function":"mission_control"}   mission_control, app_windows, desktop, apps, screenshot, spotlight, display_sleep,
    brightness_up, brightness_down (the Mac's own screen), ctnext_window (shows CTnext's window)

## Sound, screen, mouse
{"type":"Volume","step":5}     the Mac's volume up (or down with a negative step); for a knob: left -5, right 5
{"type":"SetVolume","level":30}
{"type":"Mute"}
{"type":"Media","command":"playpause"}     playpause, pause, hush, play, next, previous
                                            (hush: pauses what plays and lights the button; pressed again, that plays again)
{"type":"Brightness","step":1}             the console's own screen brightness
{"type":"Scroll","dx":0,"dy":-3}           scrolls; for a knob or the wheel
{"type":"Mouse","dx":10,"dy":0,"drag":false}
{"type":"Click","button":"left","with":"alt"}   a click where the pointer is: left, right or double; with "", alt, cmd, shift or ctrl held

## Moving around on the console
{"type":"NextPage"} {"type":"PrevPage"} {"type":"GotoPage","page":2}
{"type":"GotoKnobPage","page":1} {"type":"GotoWheelPage","page":1}
{"type":"WheelHome"}              the big wheel back to the wheel of the page shown
{"type":"HoldPage","page":5}               shows page 5 while the round or square button is held
{"type":"GotoProfile","name":"Photoshop"} {"type":"MainProfile"} {"type":"Back"}

## Showing something
{"type":"Info","what":"time"}              time, seconds, date, week, moon, clock (the key shows it)
{"type":"Clipboard"}                       a key shows the start of what was copied; pressing pastes it

## Lightroom Classic (only works in a profile for Lightroom Classic)
{"type":"Lightroom","parameter":"Exposure2012","direction":1}   a slider: left -1, right 1, press 0 (reset)
{"type":"Lightroom","parameter":"ToolCrop","direction":0}       a command

## Final Cut Pro (works while Final Cut Pro is in front; CTnext shows the clip's colour wheels or colour board itself)
{"type":"FinalCut","control":"temperature","step":1}   for a knob: left -1, right 1, press 0 (back to rest). Controls:
    colour wheels: temperature, tint, hue, mix, and for each of global, shadows, midtones, highlights:
    global_saturation, global_brightness, global_red, global_green, global_blue
    global_push_x, global_push_y (the wheel's colour pushed right or up, as a finger on the wheel does)
    colour board, for each of the same four: board_color_global (amount), board_angle_global,
    board_saturation_global, board_exposure_global
    Color Adjustments correction: adj_exposure, adj_contrast, adj_brightness, adj_highlights, adj_black_point,
    adj_shadows, adj_saturation, adj_highlights_warmth, adj_highlights_tint, adj_midtones_warmth,
    adj_midtones_tint, adj_shadows_warmth, adj_shadows_tint
    Video inspector (must be showing): opacity, scale, rotation, position_x, position_y
    for a key, adding a correction to the clip: add_wheels, add_board, add_curves, add_huesat, add_adjustments (step 0)
    (DaVinci Resolve has its own: {"type":"Resolve","control":"contrast","step":1} with temp, tint, contrast, pivot,
    mid_detail, lift_y/_r/_g/_b, gamma_…, gain_…, offset_r/_g/_b, color_boost, shadows, highlights, saturation, hue, lum_mix)
    for a key, showing the clip's correction of a kind (adds one when it has none): show_wheels, show_board,
    show_curves, show_huesat, show_adjustments (step 0)

{"type":"FinalCutApply","what":"effect","name":"Gaussian"}   applies an effect ("effect") or a transition ("transition")
    to what is selected in Final Cut Pro, by its name in Final Cut's browser (in Final Cut's language)

{"type":"Premiere","control":"motionScale","step":1}   turns an effect setting of the clips selected in Premiere Pro
    (needs CTnext's panel open in Premiere; step 0 puts it back): motionPositionX, motionPositionY, motionScale,
    opacityOpacity, cropLeft, cropTop, cropRight, cropBottom, cropEdgeFeather, and Lumetri Color's
    Lumetri.Basic.Exposure/Contrast/Highlights/Shadows/Whites/Blacks/Temperature/Tint/Saturation,
    Lumetri.Creative.FadedFilm/Sharpen/Intensity/Vibrance/Saturation/TintBalance,
    Lumetri.HSLSecondary.Key.Denoise/Key.Blur/Temperature/Tint/Contrast/Sharpen

## Several steps (a macro)
{"type":"Sequence","steps":[{"type":"Shortcut","keys":"cmd+a"},{"type":"Wait","ms":200},{"type":"Shortcut","keys":"cmd+c"}]}
{"type":"BackToApp"}                       in a Sequence: the app in front at the press comes back (after an OpenApp step)

## Actions the owner must allow in CTnext before they are set
{"type":"OpenApp","name":"Safari"}
{"type":"OpenUrl","url":"https://example.com"}
{"type":"Shell","command":"say hello"}
{"type":"Raycast","link":"raycast://extensions/...","title":"...","args":{}}
{"type":"RaycastScript","path":"/path/to/script.sh","title":"..."}
{"type":"Plugin","plugin":"<id>","action":"<id>","params":{"<setting>":"<value>"}}
Also: a macro with one of these or with a Text step, and a Text with a line break.
Put all of these in one set_controls call: the owner then gets one question. Refused: nothing of that call is set.

## Other
{"type":"None"}            does nothing
{"type":"MacFn"}           the Mac's Fn key, held (the console's Fn buttons)
{"type":"MacFn","page":5}  the same, and page 5 is shown while it is held (the Fn page)
{"type":"MacFn","page":5,"to":"console"}  only the console's Fn (page and Fn actions); the Mac sees no Fn
{"type":"MacFn","to":"mac"} only the Mac's Fn key; no page, no Fn actions on the console
{"type":"KeyboardMode"}    the console's keyboard mode (the Keyboard button)

## Good practice
- Look at a page with get_page before changing it, and leave what is not asked for alone.
- Give every key a short label (it must fit a small key: about 10 characters) and an icon from list_icons.
- A knob gets a matching pair: left and right opposite steps, press to reset or mute.
- Shortcuts are the app's own: check them for the app in question rather than guessing.
"#;
