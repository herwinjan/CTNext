//! CTnext plug-in for Bang & Olufsen devices (the Mozart platform: Beosound, Beolab,
//! Beovision), through B&O's open Mozart API on the home network.
//!
//! It speaks CTnext's plug-in protocol (see plugins/README.md): one JSON message per
//! line on stdin and stdout. It runs in CTnext's sandbox: network only, no files of
//! the person, no other programs.

use ctnext_plugin_kit::http;

/// The largest answer of a device taken (its full state is far smaller).
const MAX_ANSWER: usize = 4_000_000;
mod mdns;

use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::net::SocketAddr;
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How often shown values are refreshed.
const POLL: Duration = Duration::from_secs(1);
/// A device that does not answer is asked again after this.
const UNREACHABLE_PAUSE: Duration = Duration::from_secs(5);
/// How long an action waits for the devices to be found right after the start.
const FIND_WAIT: Duration = Duration::from_secs(4);
/// A value read this recently is used for "one step up" instead of asking again.
const FRESH: Duration = Duration::from_secs(3);
/// After a change made here, the device's own reports wait this long.
const HOLD: Duration = Duration::from_millis(2500);
/// Actions waiting to be handed to their device, and waiting per device. More are
/// refused (and said so) rather than piling up.
const QUEUE: usize = 256;
const DEVICE_QUEUE: usize = 64;
/// At most this many devices get a worker.
const MAX_WORKERS: usize = 32;

fn held(until: Option<Instant>) -> bool {
    until.is_some_and(|u| Instant::now() < u)
}

/// Everything the threads share.
struct Shared {
    started: Instant,
    devices: Vec<mdns::Found>,
    addrs: HashMap<String, SocketAddr>,
    watch: Vec<Watch>,
    state: HashMap<String, Snapshot>,
    faces_sent: HashMap<String, Value>,
    language: String,
    workers: HashMap<String, SyncSender<Job>>,
}

#[derive(Clone, Debug)]
struct Watch {
    id: String,
    action: String,
    params: Map<String, Value>,
    context: Map<String, Value>,
}

/// What was last read from a device (each part with when it was read).
#[derive(Clone, Default)]
struct Snapshot {
    volume: Option<(Instant, Volume)>,
    playback: Option<(Instant, Playback)>,
    mode: Option<(Instant, Option<i64>)>,
    adjust: Option<(Instant, Adjust)>,
    power: Option<(Instant, String)>,
    unreachable_until: Option<Instant>,
    /// Just changed here: until then, what the device reports does not replace it
    /// (it brings its volume up gradually and reports the steps in between).
    volume_hold: Option<Instant>,
    adjust_hold: Option<Instant>,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Volume {
    level: i64,
    max: i64,
    muted: bool,
}

#[derive(Clone, Default, PartialEq)]
struct Playback {
    state: String,
    title: String,
    artist: String,
    source_id: String,
    source_name: String,
    album: String,
    /// Who sends it (e.g. "Music Assistant"), when the source says.
    sender: String,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Adjust {
    bass: i64,
    treble: i64,
    loudness: bool,
}

struct Job {
    action: String,
    params: Map<String, Value>,
}

type Sh = Arc<Mutex<Shared>>;

fn lock(s: &Sh) -> MutexGuard<'_, Shared> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

// ---- talking to CTnext ----

static OUT: Mutex<()> = Mutex::new(());

fn send(v: Value) {
    let _g = OUT.lock().unwrap_or_else(|e| e.into_inner());
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}

fn report(text: impl Into<String>) {
    send(json!({ "type": "error", "text": text.into() }));
}

fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

fn param(m: &Map<String, Value>, k: &str) -> String {
    m.get(k).map(text_of).unwrap_or_default()
}

fn number(m: &Map<String, Value>, k: &str, default: i64) -> i64 {
    let t = param(m, k);
    t.trim().parse::<f64>().map(|f| f.round() as i64).unwrap_or(default)
}

/// The few texts the plug-in shows on the keys, in CTnext's language.
fn tr(language: &str, en: &'static str) -> &'static str {
    let german = match en {
        "Muted" => "Stumm",
        "Not muted" => "Nicht stumm",
        "On" => "Ein",
        "Standby" => "Standby",
        "Choose device" => "Gerät wählen",
        "Not found" => "Nicht gefunden",
        "No answer" => "Keine Antwort",
        "Choose a B&O device: in the page settings or in Plug-ins (default device)." => {
            "Wähle ein B&O-Gerät: bei der Seite oder unter Plug-ins (Standardgerät)."
        }
        "B&O device not found on the network" => "B&O-Gerät im Netzwerk nicht gefunden",
        "TV" => "TV",
        "Button" => "Taste",
        "Radio" => "Radio",
        "App" => "App",
        _ => en,
    };
    if language == "de" {
        return german;
    }
    if language != "nl" {
        return en;
    }
    match en {
        "Muted" => "Gedempt",
        "Not muted" => "Niet gedempt",
        "On" => "Aan",
        "Standby" => "Stand-by",
        "Choose device" => "Kies toestel",
        "Not found" => "Niet gevonden",
        "No answer" => "Geen antwoord",
        "Choose a B&O device: in the page settings or in Plug-ins (default device)." => {
            "Kies een B&O-toestel: bij de pagina of in Plug-ins (standaardtoestel)."
        }
        "B&O device not found on the network" => "B&O-toestel niet gevonden in het netwerk",
        "TV" => "Tv",
        "Button" => "Knop",
        "Radio" => "Radio",
        "App" => "App",
        _ => en,
    }
}

// ---- the devices ----

/// The device an action or a shown value is for: its own choice, else the page's,
/// else the only one there is.
fn pick(sh: &Sh, params: &Map<String, Value>, context: &Map<String, Value>, wait: bool) -> Result<mdns::Found, &'static str> {
    let wanted = Some(param(params, "device")).filter(|d| !d.is_empty()).unwrap_or_else(|| param(context, "device"));
    loop {
        {
            let s = lock(sh);
            let hit = if wanted.is_empty() {
                if s.devices.len() == 1 { s.devices.first().cloned() } else { None }
            } else {
                s.devices.iter().find(|d| d.serial == wanted).cloned()
            };
            if let Some(d) = hit {
                return Ok(d);
            }
            let searching = s.started.elapsed() < FIND_WAIT;
            if !(wait && searching) {
                return Err(if wanted.is_empty() && s.devices.len() != 1 {
                    "Choose a B&O device: in the page settings or in Plug-ins (default device)."
                } else {
                    "B&O device not found on the network"
                });
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// One call to a device's API: the answer as JSON (null when it has none; an answer
/// that is not JSON is an error, not "nothing").
fn api(sh: &Sh, dev: &mdns::Found, method: &str, path: &str, body: Option<Value>) -> Result<Value, String> {
    let server = http::Server { host: dev.host.clone(), port: dev.port, base: String::new(), tls: false };
    let cached = lock(sh).addrs.get(&dev.serial).copied();
    let addr = match cached {
        Some(a) => a,
        None => {
            let a = server.addr()?;
            lock(sh).addrs.insert(dev.serial.clone(), a);
            a
        }
    };
    let body_text = body.map(|b| b.to_string());
    let answer = http::request_to(addr, &server, method, &format!("/api/v1/{path}"), None, body_text.as_deref(), MAX_ANSWER);
    let (status, text) = match answer {
        Ok(a) => (a.status, String::from_utf8_lossy(&a.body).to_string()),
        Err(e) => {
            // the address may have changed: look it up again next time
            lock(sh).addrs.remove(&dev.serial);
            return Err(format!("{}: {e}", dev.name));
        }
    };
    let v: Value = if text.trim().is_empty() {
        Value::Null
    } else {
        match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(_) if status >= 300 => Value::Null,
            Err(e) => return Err(format!("{}: unreadable answer ({e})", dev.name)),
        }
    };
    if status >= 300 {
        let why = v.get("errorMessage").and_then(Value::as_str).filter(|m| !m.is_empty()).map(str::to_string).unwrap_or_else(|| format!("HTTP {status}"));
        return Err(format!("{}: {why}", dev.name));
    }
    Ok(v)
}

/// A piece of an API path, made safe (ids, Beolink names with '@').
fn seg(s: &str) -> String {
    // "." and ".." would be read as a step up the path
    if s.chars().all(|c| c == '.') {
        return s.replace('.', "%2E");
    }
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~@:".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn read_volume(sh: &Sh, dev: &mdns::Found) -> Result<Volume, String> {
    let v = api(sh, dev, "GET", "sound/volume", None)?;
    let vol = Volume {
        level: v["level"]["level"].as_i64().ok_or_else(|| missing(dev, "volume"))?,
        max: v["maximum"]["level"].as_i64().filter(|m| *m > 0).unwrap_or(100),
        muted: v["muted"]["muted"].as_bool().ok_or_else(|| missing(dev, "mute"))?,
    };
    let mut s = lock(sh);
    let e = s.state.entry(dev.serial.clone()).or_default();
    // still getting there: keep the level that was asked for
    let vol = match (&e.volume, held(e.volume_hold)) {
        (Some((_, mine)), true) => Volume { level: mine.level, muted: mine.muted, ..vol },
        _ => vol,
    };
    e.volume = Some((Instant::now(), vol));
    Ok(vol)
}

fn read_playback(sh: &Sh, dev: &mdns::Found) -> Result<Playback, String> {
    let v = api(sh, dev, "GET", "playback/state", None)?;
    if !v.is_object() {
        return Err(missing(dev, "playback"));
    }
    let p = Playback {
        state: v["state"]["value"].as_str().unwrap_or("").to_string(),
        title: v["metadata"]["title"].as_str().unwrap_or("").to_string(),
        artist: v["metadata"]["artistName"].as_str().unwrap_or("").to_string(),
        source_id: v["source"]["id"].as_str().unwrap_or("").to_string(),
        source_name: v["source"]["name"].as_str().unwrap_or("").to_string(),
        album: v["metadata"]["albumName"].as_str().unwrap_or("").to_string(),
        sender: v["metadata"]["organization"].as_str().unwrap_or("").to_string(),
    };
    lock(sh).state.entry(dev.serial.clone()).or_default().playback = Some((Instant::now(), p.clone()));
    Ok(p)
}

fn read_mode(sh: &Sh, dev: &mdns::Found) -> Result<Option<i64>, String> {
    let v = api(sh, dev, "GET", "sound/listening-modes/active", None)?;
    if !v.is_object() {
        return Err(missing(dev, "listening mode"));
    }
    let id = v["id"].as_i64();
    lock(sh).state.entry(dev.serial.clone()).or_default().mode = Some((Instant::now(), id));
    Ok(id)
}

fn read_adjust(sh: &Sh, dev: &mdns::Found) -> Result<Adjust, String> {
    let v = api(sh, dev, "GET", "state", None)?;
    let a = &v["soundSettings"]["adjustments"];
    let adj = Adjust {
        bass: a["bass"].as_i64().ok_or_else(|| missing(dev, "bass"))?,
        treble: a["treble"].as_i64().ok_or_else(|| missing(dev, "treble"))?,
        loudness: a["loudness"].as_bool().ok_or_else(|| missing(dev, "loudness"))?,
    };
    let mut s = lock(sh);
    let e = s.state.entry(dev.serial.clone()).or_default();
    let adj = match (&e.adjust, held(e.adjust_hold)) {
        (Some((_, mine)), true) => *mine,
        _ => adj,
    };
    e.adjust = Some((Instant::now(), adj));
    Ok(adj)
}

fn read_power(sh: &Sh, dev: &mdns::Found) -> Result<String, String> {
    let v = api(sh, dev, "GET", "state/power", None)?;
    let p = v["value"].as_str().ok_or_else(|| missing(dev, "power"))?.to_string();
    lock(sh).state.entry(dev.serial.clone()).or_default().power = Some((Instant::now(), p.clone()));
    Ok(p)
}

/// An answer without what it should have.
fn missing(dev: &mdns::Found, what: &str) -> String {
    format!("{}: no {what} in the answer", dev.name)
}

fn fresh<T: Clone>(x: &Option<(Instant, T)>) -> Option<T> {
    x.as_ref().filter(|(at, _)| at.elapsed() < FRESH).map(|(_, v)| v.clone())
}

/// Does one action on a device. `steps`: for the volume, bass and treble the summed
/// steps of turns that came in together.
fn run(sh: &Sh, dev: &mdns::Found, action: &str, params: &Map<String, Value>, steps: i64) -> Result<(), String> {
    let snap = lock(sh).state.get(&dev.serial).cloned().unwrap_or_default();
    match action {
        "volume" | "volume_level" => {
            let vol = match fresh(&snap.volume) {
                Some(v) => v,
                None => read_volume(sh, dev)?,
            };
            let level = if action == "volume" { vol.level + steps } else { number(params, "level", 30) };
            let level = level.clamp(0, vol.max);
            // shown at once; the device follows
            set_volume(sh, dev, Volume { level, ..vol });
            api(sh, dev, "PUT", "sound/volume/level", Some(json!({ "level": level }))).inspect_err(|_| release(sh, dev))?;
        }
        "mute" => {
            let vol = match fresh(&snap.volume) {
                Some(v) => v,
                None => read_volume(sh, dev)?,
            };
            let muted = match param(params, "mode").as_str() {
                "on" => true,
                "off" => false,
                _ => !vol.muted,
            };
            set_volume(sh, dev, Volume { muted, ..vol });
            api(sh, dev, "PUT", "sound/volume/mute", Some(json!({ "muted": muted }))).inspect_err(|_| release(sh, dev))?;
        }
        "playback" | "now_playing" => {
            let command = if action == "now_playing" { "play_pause".to_string() } else { param(params, "command") };
            let api_command = match command.as_str() {
                "play" => "play",
                "pause" => "pause",
                "stop" => "stop",
                "next" => "skip",
                "previous" => "prev",
                _ => {
                    if read_playback(sh, dev)?.state == "started" {
                        "pause"
                    } else {
                        "play"
                    }
                }
            };
            api(sh, dev, "POST", &format!("playback/command/{api_command}"), None)?;
        }
        "source" => {
            api(sh, dev, "POST", &format!("playback/sources/active/{}", seg(&param(params, "source"))), None)?;
        }
        "content" => {
            let uri = param(params, "content");
            api(sh, dev, "POST", "scene/run", Some(json!({ "actionList": [ { "type": "triggerContent", "contentId": uri } ] })))?;
        }
        "preset" => {
            api(sh, dev, "POST", &format!("playback/preset/{}/trigger", seg(&param(params, "preset"))), None)?;
        }
        "scene" => {
            api(sh, dev, "POST", &format!("scene/{}/trigger", seg(&param(params, "scene"))), None)?;
        }
        "listening_mode" => {
            api(sh, dev, "POST", &format!("sound/listening-modes/{}/activate", seg(&param(params, "mode"))), None)?;
        }
        "bass" | "treble" => {
            let adj = match fresh(&snap.adjust) {
                Some(a) => a,
                None => read_adjust(sh, dev)?,
            };
            let now = if action == "bass" { adj.bass } else { adj.treble };
            let value = (now + steps).clamp(-10, 10);
            let mut new = adj;
            if action == "bass" {
                new.bass = value
            } else {
                new.treble = value
            }
            set_adjust(sh, dev, new);
            api(sh, dev, "PUT", &format!("sound/settings/adjustments/{action}"), Some(json!({ "value": value }))).inspect_err(|_| release(sh, dev))?;
        }
        "loudness" => {
            let adj = match fresh(&snap.adjust) {
                Some(a) => a,
                None => read_adjust(sh, dev)?,
            };
            let on = match param(params, "mode").as_str() {
                "on" => true,
                "off" => false,
                _ => !adj.loudness,
            };
            set_adjust(sh, dev, Adjust { loudness: on, ..adj });
            api(sh, dev, "PUT", "sound/settings/adjustments/loudness", Some(json!({ "value": on }))).inspect_err(|_| release(sh, dev))?;
        }
        "join" => {
            api(sh, dev, "POST", &format!("beolink/join/{}", seg(&param(params, "peer"))), None)?;
        }
        "expand" => {
            api(sh, dev, "POST", &format!("beolink/expand/{}", seg(&param(params, "peer"))), None)?;
        }
        "leave" => {
            api(sh, dev, "POST", "beolink/leave", None)?;
        }
        "standby" => {
            api(sh, dev, "PUT", "state/standby", None)?;
        }
        "all_standby" => {
            api(sh, dev, "POST", "beolink/allstandby", None)?;
        }
        "stand" => {
            let motion = Some(param(params, "motion")).filter(|m| !m.is_empty()).unwrap_or_else(|| "stepCW".into());
            api(sh, dev, "POST", "stand/move", Some(json!({ "standMotion": motion })))?;
        }
        other => return Err(format!("unknown action {other}")),
    }
    Ok(())
}

/// A volume asked for here: kept and shown right away.
fn set_volume(sh: &Sh, dev: &mdns::Found, vol: Volume) {
    {
        let mut s = lock(sh);
        let e = s.state.entry(dev.serial.clone()).or_default();
        e.volume = Some((Instant::now(), vol));
        e.volume_hold = Some(Instant::now() + HOLD);
    }
    show_now(sh, dev);
}

fn set_adjust(sh: &Sh, dev: &mdns::Found, adj: Adjust) {
    {
        let mut s = lock(sh);
        let e = s.state.entry(dev.serial.clone()).or_default();
        e.adjust = Some((Instant::now(), adj));
        e.adjust_hold = Some(Instant::now() + HOLD);
    }
    show_now(sh, dev);
}

/// The change did not go through: what the device says counts again.
fn release(sh: &Sh, dev: &mdns::Found) {
    let mut s = lock(sh);
    if let Some(e) = s.state.get_mut(&dev.serial) {
        e.volume_hold = None;
        e.adjust_hold = None;
        e.volume = None;
        e.adjust = None;
    }
}

/// Sends the faces of this device's shown keys now, from what is known.
fn show_now(sh: &Sh, dev: &mdns::Found) {
    let (watch, language, snap) = {
        let s = lock(sh);
        (s.watch.clone(), s.language.clone(), s.state.get(&dev.serial).cloned().unwrap_or_default())
    };
    for w in watch {
        if need(&w.action).is_some() && pick(sh, &w.params, &w.context, false).is_ok_and(|d| d.serial == dev.serial) {
            send_face(sh, &w.id, face(&language, &w, &snap));
        }
    }
}

/// Turns of the same knob that came in together count as one change.
fn merges(action: &str) -> bool {
    matches!(action, "volume" | "bass" | "treble")
}

/// One worker per device: its actions in order, never two at once on one device.
fn worker(sh: Sh, dev: mdns::Found, rx: Receiver<Job>, poke: Sender<()>) {
    let mut dev = dev;
    while let Ok(first) = rx.recv() {
        // the device as it is known now (its address or port may have changed since this
        // worker started); by serial number, which stays
        if let Some(now) = lock(&sh).devices.iter().find(|d| d.serial == dev.serial) {
            dev = now.clone();
        }
        let mut jobs = vec![first];
        jobs.extend(rx.try_iter());
        let mut i = 0;
        while i < jobs.len() {
            let action = jobs[i].action.clone();
            let mut steps = number(&jobs[i].params, "step", 1);
            let mut j = i + 1;
            while merges(&action) && j < jobs.len() && jobs[j].action == action {
                steps += number(&jobs[j].params, "step", 1);
                j += 1;
            }
            if let Err(e) = run(&sh, &dev, &action, &jobs[i].params, steps) {
                report(e);
            }
            i = j;
        }
        let _ = poke.send(());
    }
}

/// An action as it came in, with what it needs to find its device.
struct Incoming {
    action: String,
    params: Map<String, Value>,
    context: Map<String, Value>,
}

fn start_action(queue: &SyncSender<Incoming>, msg: &Value) {
    let job = Incoming {
        action: msg["action"].as_str().unwrap_or("").to_string(),
        params: msg["params"].as_object().cloned().unwrap_or_default(),
        context: msg["context"].as_object().cloned().unwrap_or_default(),
    };
    if let Err(TrySendError::Full(_)) = queue.try_send(job) {
        report("Too many actions at once: one was skipped");
    }
}

/// Hands the actions to their device's worker, one at a time and in the order they
/// came: "volume to 20" and then "volume up" stay in that order. (Finding the device
/// may wait a moment right after the start: here, not on the reading thread.)
fn dispatcher(sh: Sh, poke: Sender<()>, rx: Receiver<Incoming>) {
    while let Ok(Incoming { action, params, context }) = rx.recv() {
        let dev = match pick(&sh, &params, &context, true) {
            Ok(d) => d,
            Err(e) => {
                let language = lock(&sh).language.clone();
                report(tr(&language, e));
                continue;
            }
        };
        let mut s = lock(&sh);
        if !s.workers.contains_key(&dev.serial) {
            if s.workers.len() >= MAX_WORKERS {
                drop(s);
                report(format!("{}: too many devices", dev.name));
                continue;
            }
            let (tx, rx) = mpsc::sync_channel(DEVICE_QUEUE);
            let (sh2, dev2, poke2) = (sh.clone(), dev.clone(), poke.clone());
            std::thread::spawn(move || worker(sh2, dev2, rx, poke2));
            s.workers.insert(dev.serial.clone(), tx);
        }
        let Some(tx) = s.workers.get(&dev.serial) else { continue };
        match tx.try_send(Job { action, params }) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                drop(s);
                report(format!("{}: busy, an action was skipped", dev.name));
            }
            Err(TrySendError::Disconnected(_)) => {
                s.workers.remove(&dev.serial);
            }
        }
    }
}

// ---- lists to choose from ----

/// One entry of a list: value, label in the list, and the shorter name for a key.
type Item = (String, String, String);

fn choices(sh: &Sh, list: &str, context: &Map<String, Value>) -> Result<Vec<Item>, String> {
    let language = lock(sh).language.clone();
    if list == "devices" {
        let _ = pick(sh, &Map::new(), &Map::new(), true);
        return Ok(lock(sh).devices.iter().map(|d| (d.serial.clone(), d.name.clone(), d.name.clone())).collect());
    }
    // the shorter key names, where they differ from the label
    let mut short: HashMap<String, String> = HashMap::new();
    let dev = pick(sh, &Map::new(), context, true).map_err(|e| tr(&language, e).to_string())?;
    let mut out: Vec<(String, String)> = Vec::new();
    match list {
        "sources" => {
            let v = api(sh, &dev, "GET", "playback/sources", None)?;
            for s in v["items"].as_array().into_iter().flatten() {
                if s["isEnabled"].as_bool() == Some(false) {
                    continue;
                }
                out.push((text_of(&s["id"]), text_of(&s["name"])));
            }
        }
        "content" => {
            let v = api(sh, &dev, "GET", "content", None)?;
            let mut items: Vec<(String, String, String)> = Vec::new();
            for (_, c) in v.as_object().into_iter().flatten() {
                let uri = text_of(&c["contentUri"]);
                let cats: Vec<String> = c["categories"].as_array().into_iter().flatten().map(text_of).collect();
                let source = text_of(&c["source"]["value"]);
                let group = if cats.iter().any(|c| c == "hdmi") {
                    "HDMI"
                } else if source == "netRadio" {
                    tr(&language, "Radio")
                } else if cats.iter().any(|c| c == "app") {
                    tr(&language, "App")
                } else if source == "tv" {
                    tr(&language, "TV")
                } else {
                    ""
                };
                let label = text_of(&c["label"]);
                let shown = if group.is_empty() { label.clone() } else { format!("{group} · {label}") };
                short.insert(uri.clone(), label);
                items.push((group.to_string(), shown, uri));
            }
            items.sort();
            out = items.into_iter().map(|(_, l, u)| (u, l)).collect();
        }
        "presets" => {
            let v = api(sh, &dev, "GET", "setup/presets", None)?;
            // a favourite can also pick a sound mode and a listening position: say which,
            // or three of them may all be called "Apple TV"
            let modes = api(sh, &dev, "GET", "sound/listening-modes", None).unwrap_or(Value::Null);
            let scenes = api(sh, &dev, "GET", "scenes", None).unwrap_or(Value::Null);
            let mode_name = |id: &Value| modes.as_array().into_iter().flatten().find(|m| m["id"] == *id).map(|m| text_of(&m["name"]));
            let position_name = |group: &Value| {
                scenes
                    .as_object()
                    .into_iter()
                    .flatten()
                    .find(|(_, s)| s["actionList"].as_array().into_iter().flatten().any(|a| a["type"] == "speakerGroup" && a["speakerGroupId"] == *group))
                    .map(|(_, s)| text_of(&s["label"]))
                    .filter(|l| !l.is_empty())
            };
            let mut items: Vec<(i64, String, String)> = Vec::new();
            for (k, p) in v.as_object().into_iter().flatten() {
                let title = Some(text_of(&p["title"])).filter(|t| !t.is_empty()).unwrap_or_else(|| text_of(&p["name"]));
                let actions = p["actionList"].as_array().cloned().unwrap_or_default();
                let mode = actions.iter().find(|a| a["type"] == "listeningMode").and_then(|a| mode_name(&a["listeningModeId"]));
                let position = actions.iter().find(|a| a["type"] == "speakerGroup").and_then(|a| position_name(&a["speakerGroupId"]));
                let mut label = format!("{} {k} · {title}", tr(&language, "Button"));
                for extra in [&mode, &position].into_iter().flatten() {
                    label.push_str(&format!(" · {extra}"));
                }
                short.insert(
                    k.clone(),
                    match &mode {
                        Some(m) => format!("{title}\n{m}"),
                        None => title.clone(),
                    },
                );
                items.push((k.parse().unwrap_or(i64::MAX), k.clone(), label));
            }
            items.sort();
            out = items.into_iter().map(|(_, k, l)| (k, l)).collect();
        }
        "scenes" => {
            let v = api(sh, &dev, "GET", "scenes", None)?;
            for (id, s) in v.as_object().into_iter().flatten() {
                let label = text_of(&s["label"]);
                if !label.is_empty() {
                    out.push((id.clone(), label));
                }
            }
            out.sort_by_key(|a| a.1.to_lowercase());
        }
        "listening_modes" => {
            let v = api(sh, &dev, "GET", "sound/listening-modes", None)?;
            for m in v.as_array().into_iter().flatten() {
                out.push((text_of(&m["id"]), text_of(&m["name"])));
            }
        }
        "peers" => {
            let v = api(sh, &dev, "GET", "beolink/peers", None)?;
            for p in v.as_array().into_iter().flatten() {
                out.push((text_of(&p["jid"]), text_of(&p["friendlyName"])));
            }
            out.sort_by_key(|a| a.1.to_lowercase());
        }
        other => return Err(format!("unknown list {other}")),
    }
    Ok(out
        .into_iter()
        .map(|(v, l)| {
            let s = short.remove(&v).unwrap_or_else(|| l.clone());
            (v, l, s)
        })
        .collect())
}

fn answer_choices(sh: &Sh, msg: &Value) {
    let id = msg["id"].clone();
    let list = msg["list"].as_str().unwrap_or("").to_string();
    let context = msg["context"].as_object().cloned().unwrap_or_default();
    let sh = sh.clone();
    std::thread::spawn(move || match choices(&sh, &list, &context) {
        Ok(items) => send(ctnext_plugin_kit::io::choices_message(&id, items)),
        Err(e) => send(json!({ "type": "choices", "id": id, "error": e })),
    });
}

// ---- values shown on the keys ----

/// "Now playing": title and artist (or album); without a title (music sent without
/// details, e.g. through DLNA) the source and who sends it.
fn now_playing(p: &Playback) -> String {
    let second = if !p.artist.is_empty() { &p.artist } else { &p.album };
    match (p.title.is_empty(), second.is_empty()) {
        (false, false) => format!("{}\n{second}", p.title),
        (false, true) => p.title.clone(),
        (true, _) if !p.sender.is_empty() && p.sender != p.source_name => format!("{}\n{}", p.source_name, p.sender),
        (true, _) => p.source_name.clone(),
    }
}

/// What a shown action needs to know about its device.
#[derive(Clone, Copy, PartialEq)]
enum Need {
    Volume,
    Playback,
    Mode,
    Adjust,
    Power,
}

fn need(action: &str) -> Option<Need> {
    Some(match action {
        "volume" | "volume_level" | "mute" => Need::Volume,
        "playback" | "now_playing" | "source" => Need::Playback,
        "listening_mode" => Need::Mode,
        "bass" | "treble" | "loudness" => Need::Adjust,
        "standby" => Need::Power,
        _ => return None,
    })
}

/// The face of one shown action, from what is known about its device.
fn face(language: &str, w: &Watch, s: &Snapshot) -> Value {
    let t = |en| tr(language, en);
    let v = |x: &Option<(Instant, Volume)>| x.as_ref().map(|(_, v)| *v);
    match w.action.as_str() {
        "volume" | "volume_level" => match v(&s.volume) {
            Some(vol) => json!({ "text": vol.level.to_string(), "level": vol.level as f64 / vol.max.max(1) as f64, "on": !vol.muted }),
            None => json!({}),
        },
        "mute" => match v(&s.volume) {
            Some(vol) => json!({ "text": if vol.muted { t("Muted") } else { t("Not muted") }, "on": vol.muted }),
            None => json!({}),
        },
        "playback" | "now_playing" => match &s.playback {
            Some((_, p)) => {
                let playing = p.state == "started";
                if w.action == "now_playing" {
                    json!({ "text": now_playing(p), "on": playing })
                } else {
                    // the song's title only when asked; the symbol says what a press does
                    let text = if param(&w.params, "text") == "title" { p.title.clone() } else { String::new() };
                    if matches!(param(&w.params, "command").as_str(), "play_pause" | "") {
                        json!({ "text": text, "on": playing,
                            "icon": if playing { "tabler:player-pause" } else { "tabler:player-play" } })
                    } else {
                        json!({ "text": text })
                    }
                }
            }
            None => json!({}),
        },
        "source" => match &s.playback {
            Some((_, p)) => json!({ "on": p.source_id == param(&w.params, "source") }),
            None => json!({}),
        },
        "listening_mode" => match &s.mode {
            Some((_, m)) => json!({ "on": m.map(|m| m.to_string()) == Some(param(&w.params, "mode")) }),
            None => json!({}),
        },
        "bass" | "treble" | "loudness" => match &s.adjust {
            Some((_, a)) => match w.action.as_str() {
                "bass" => json!({ "text": format!("{:+}", a.bass), "level": (a.bass + 10) as f64 / 20.0 }),
                "treble" => json!({ "text": format!("{:+}", a.treble), "level": (a.treble + 10) as f64 / 20.0 }),
                _ => json!({ "on": a.loudness }),
            },
            None => json!({}),
        },
        "standby" => match &s.power {
            Some((_, p)) => json!({ "text": if p == "on" { t("On") } else { t("Standby") }, "on": p == "on" }),
            None => json!({}),
        },
        _ => json!({}),
    }
}

fn send_face(sh: &Sh, id: &str, face: Value) {
    let mut s = lock(sh);
    // an answer that came in after the keys changed: not for the keys there now
    if !s.watch.iter().any(|w| w.id == id) || s.faces_sent.get(id) == Some(&face) {
        return;
    }
    s.faces_sent.insert(id.to_string(), face.clone());
    drop(s);
    let mut msg = json!({ "type": "face", "id": id });
    if let (Some(m), Some(f)) = (msg.as_object_mut(), face.as_object()) {
        m.extend(f.clone());
    }
    send(msg);
}

/// Reads what the shown keys need, once a second (and right after an action).
fn poller(sh: Sh, poke: Receiver<()>) {
    loop {
        let _ = poke.recv_timeout(POLL);
        while poke.try_recv().is_ok() {}
        let (watch, language) = {
            let s = lock(&sh);
            (s.watch.clone(), s.language.clone())
        };
        if watch.is_empty() {
            continue;
        }
        // per device: what it must be asked, and which keys show it
        let mut per: Vec<(mdns::Found, Vec<Need>, Vec<Watch>)> = Vec::new();
        for w in watch {
            let Some(n) = need(&w.action) else { continue };
            match pick(&sh, &w.params, &w.context, false) {
                Ok(d) => match per.iter_mut().find(|(x, _, _)| x.serial == d.serial) {
                    Some((_, needs, ws)) => {
                        if !needs.contains(&n) {
                            needs.push(n);
                        }
                        ws.push(w);
                    }
                    None => per.push((d, vec![n], vec![w])),
                },
                Err(e) => {
                    // can't reach it: CTnext shows a sign, and the reason in the Inspector
                    send_face(&sh, &w.id, json!({ "problem": tr(&language, e) }));
                }
            }
        }
        for (dev, needs, ws) in per {
            let paused = lock(&sh).state.get(&dev.serial).and_then(|s| s.unreachable_until).is_some_and(|u| Instant::now() < u);
            if paused {
                continue;
            }
            let mut ok = true;
            for n in needs {
                let r = match n {
                    Need::Volume => read_volume(&sh, &dev).map(|_| ()),
                    Need::Playback => read_playback(&sh, &dev).map(|_| ()),
                    Need::Mode => read_mode(&sh, &dev).map(|_| ()),
                    Need::Adjust => read_adjust(&sh, &dev).map(|_| ()),
                    Need::Power => read_power(&sh, &dev).map(|_| ()),
                };
                if r.is_err() {
                    ok = false;
                    break;
                }
            }
            let snap = {
                let mut s = lock(&sh);
                let e = s.state.entry(dev.serial.clone()).or_default();
                e.unreachable_until = (!ok).then(|| Instant::now() + UNREACHABLE_PAUSE);
                e.clone()
            };
            for w in ws {
                let f = if ok { face(&language, &w, &snap) } else { json!({ "problem": format!("{}: {}", dev.name, tr(&language, "No answer")) }) };
                send_face(&sh, &w.id, f);
            }
        }
    }
}

fn set_watch(sh: &Sh, poke: &Sender<()>, msg: &Value) {
    let items: Vec<Watch> = msg["items"]
        .as_array()
        .into_iter()
        .flatten()
        .take(200)
        .map(|i| Watch {
            id: text_of(&i["id"]),
            action: text_of(&i["action"]),
            params: i["params"].as_object().cloned().unwrap_or_default(),
            context: i["context"].as_object().cloned().unwrap_or_default(),
        })
        .collect();
    let mut s = lock(sh);
    // CTnext forgets the faces of keys no longer watched: send them anew next time
    s.faces_sent.retain(|id, _| items.iter().any(|w| w.id == *id));
    s.watch = items;
    drop(s);
    let _ = poke.send(());
}

/// A "Pause and resume" request from CTnext.
struct Hush {
    on: bool,
    context: Map<String, Value>,
    /// Other plug-ins taking part.
    others: bool,
}

/// CTnext's "Pause and resume": pauses the page's device when it plays and remembers it,
/// or plays again the one it paused. One request at a time, in the order they came.
fn husher(sh: Sh, poke: Sender<()>, rx: Receiver<Hush>) {
    let mut paused: Vec<String> = Vec::new();
    while let Ok(Hush { on, context, others }) = rx.recv() {
        // only the page's device (else the default): speakers that hang on it, such as
        // BeoLabs, play along and are left alone (waits while devices are being found)
        let devices: Vec<mdns::Found> = if on {
            match pick(&sh, &Map::new(), &context, true) {
                Ok(d) => vec![d],
                Err(e) => {
                    let language = lock(&sh).language.clone();
                    report(tr(&language, e));
                    Vec::new()
                }
            }
        } else {
            lock(&sh).devices.clone()
        };
        let playing = |d: &mdns::Found| read_playback(&sh, d).is_ok_and(|p| takes_part(&p, others));
        let command = |d: &mdns::Found, c: &str| {
            if let Err(e) = api(&sh, d, "POST", &format!("playback/command/{c}"), None) {
                report(e);
            }
        };
        paused = hush_step(on, &devices, std::mem::take(&mut paused), playing, command);
        // the keys showing play or pause follow
        let _ = poke.send(());
    }
}

/// Whether a device's playing is paused here: it plays, and it is not an AirPlay stream
/// while another plug-in takes part (Music Assistant sends those: it pauses and plays them
/// at the source, which is quick; through the device, playing again was slow or failed).
fn takes_part(p: &Playback, others: bool) -> bool {
    p.state == "started" && !(others && p.source_id == "airPlay")
}

/// One "Pause and resume" step: `on` pauses the devices that play and gives them (with
/// those paused before), else the paused ones play again and none stays remembered.
fn hush_step(
    on: bool,
    devices: &[mdns::Found],
    paused: Vec<String>,
    mut playing: impl FnMut(&mdns::Found) -> bool,
    mut command: impl FnMut(&mdns::Found, &str),
) -> Vec<String> {
    if on {
        let mut now: Vec<String> = Vec::new();
        for d in devices {
            if playing(d) {
                command(d, "pause");
                now.push(d.serial.clone());
            }
        }
        // (asked twice without a "play" between: the first ones stay remembered)
        for s in paused {
            if !now.contains(&s) {
                now.push(s);
            }
        }
        now
    } else {
        for d in devices.iter().filter(|d| paused.contains(&d.serial)) {
            command(d, "play");
        }
        Vec::new()
    }
}

fn main() {
    let sh: Sh = Arc::new(Mutex::new(Shared {
        started: Instant::now(),
        devices: Vec::new(),
        addrs: HashMap::new(),
        watch: Vec::new(),
        state: HashMap::new(),
        faces_sent: HashMap::new(),
        language: "en".into(),
        workers: HashMap::new(),
    }));
    let (poke_tx, poke_rx) = mpsc::channel();
    {
        let sh = sh.clone();
        let poke = poke_tx.clone();
        std::thread::spawn(move || {
            mdns::browse(move |list| {
                let mut s = lock(&sh);
                // a device that moved: its old address is no good
                s.addrs.retain(|serial, _| list.iter().any(|d| d.serial == *serial));
                s.devices = list;
                drop(s);
                let _ = poke.send(());
            })
        });
    }
    {
        let sh = sh.clone();
        std::thread::spawn(move || poller(sh, poke_rx));
    }
    let (hush_tx, hush_rx) = mpsc::channel();
    {
        let (sh, poke) = (sh.clone(), poke_tx.clone());
        std::thread::spawn(move || husher(sh, poke, hush_rx));
    }
    let (queue, incoming) = mpsc::sync_channel(QUEUE);
    {
        let (sh, poke) = (sh.clone(), poke_tx.clone());
        std::thread::spawn(move || dispatcher(sh, poke, incoming));
    }
    send(json!({ "type": "ready" }));
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        match msg["type"].as_str().unwrap_or("") {
            "hello" => lock(&sh).language = msg["language"].as_str().unwrap_or("en").to_string(),
            "run" => start_action(&queue, &msg),
            "choices" => answer_choices(&sh, &msg),
            "watch" => set_watch(&sh, &poke_tx, &msg),
            "hush" => {
                let _ = hush_tx.send(Hush {
                    on: msg["on"].as_bool().unwrap_or(false),
                    context: msg["context"].as_object().cloned().unwrap_or_default(),
                    others: msg["others"].as_array().is_some_and(|o| !o.is_empty()),
                });
            }
            "stop" => break,
            _ => {}
        }
    }
    // CTnext closed the line or asked to stop
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Pause and resume": only the devices that played are paused, and only those play
    /// again; a device that was off stays off.
    #[test]
    fn pause_and_resume_plays_again_only_the_devices_that_played() {
        let dev = |s: &str| mdns::Found { serial: s.into(), name: s.into(), host: String::new(), port: 0 };
        let devices = [dev("theatre"), dev("kitchen")];
        let mut told = Vec::new();
        let paused = hush_step(true, &devices, Vec::new(), |d| d.serial == "theatre", |d, c| told.push(format!("{c} {}", d.serial)));
        assert_eq!(told, ["pause theatre"]);
        let left = hush_step(false, &devices, paused, |_| true, |d, c| told.push(format!("{c} {}", d.serial)));
        assert_eq!(told, ["pause theatre", "play theatre"], "the kitchen, not playing before, stays off");
        assert!(left.is_empty());
    }

    /// An AirPlay stream is left to the other plug-in taking part (it sends it); with
    /// none, the device pauses it itself.
    #[test]
    fn an_airplay_stream_is_left_to_another_plugin_that_takes_part() {
        let p = Playback { state: "started".into(), source_id: "airPlay".into(), ..Default::default() };
        assert!(!takes_part(&p, true));
        assert!(takes_part(&p, false));
        let radio = Playback { source_id: "netRadio".into(), ..p.clone() };
        assert!(takes_part(&radio, true));
    }

    fn w(action: &str, params: Value) -> Watch {
        Watch { id: "k1".into(), action: action.into(), params: params.as_object().cloned().unwrap_or_default(), context: Map::new() }
    }

    #[test]
    fn faces_follow_the_state() {
        let now = Instant::now();
        let s = Snapshot {
            volume: Some((now, Volume { level: 32, max: 80, muted: false })),
            playback: Some((
                now,
                Playback {
                    state: "started".into(),
                    title: "Song".into(),
                    artist: "Band".into(),
                    source_id: "spotify".into(),
                    source_name: "Spotify".into(),
                    ..Default::default()
                },
            )),
            mode: Some((now, Some(2))),
            adjust: Some((now, Adjust { bass: -2, treble: 3, loudness: true })),
            power: Some((now, "standby".into())),
            unreachable_until: None,
            volume_hold: None,
            adjust_hold: None,
        };
        assert_eq!(face("nl", &w("volume", json!({})), &s), json!({ "text": "32", "level": 0.4, "on": true }));
        assert_eq!(face("nl", &w("mute", json!({})), &s)["text"], "Niet gedempt");
        // playing: the pause symbol (what a press does), no text unless asked
        assert_eq!(face("en", &w("playback", json!({ "command": "play_pause" })), &s), json!({ "text": "", "on": true, "icon": "tabler:player-pause" }));
        assert_eq!(face("en", &w("playback", json!({ "command": "play_pause", "text": "title" })), &s)["text"], "Song");
        assert_eq!(face("en", &w("playback", json!({ "command": "next" })), &s), json!({ "text": "" }));
        assert_eq!(face("en", &w("now_playing", json!({})), &s)["text"], "Song\nBand");
        assert_eq!(face("en", &w("source", json!({ "source": "spotify" })), &s), json!({ "on": true }));
        assert_eq!(face("en", &w("source", json!({ "source": "tv" })), &s), json!({ "on": false }));
        assert_eq!(face("en", &w("listening_mode", json!({ "mode": "2" })), &s), json!({ "on": true }));
        assert_eq!(face("en", &w("bass", json!({})), &s)["text"], "-2");
        assert_eq!(face("en", &w("treble", json!({})), &s)["text"], "+3");
        assert_eq!(face("nl", &w("standby", json!({})), &s)["text"], "Stand-by");
        // nothing read yet: nothing shown
        assert_eq!(face("en", &w("volume", json!({})), &Snapshot::default()), json!({}));
    }

    #[test]
    fn now_playing_says_what_it_can() {
        let p = |title: &str, artist: &str, album: &str, sender: &str| Playback {
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            sender: sender.into(),
            source_name: "HomeMedia".into(),
            ..Default::default()
        };
        assert_eq!(now_playing(&p("Song", "Band", "Album", "")), "Song\nBand");
        assert_eq!(now_playing(&p("Song", "", "Album", "")), "Song\nAlbum");
        assert_eq!(now_playing(&p("NPO Radio 5", "", "", "")), "NPO Radio 5");
        // music sent without details (DLNA)
        assert_eq!(now_playing(&p("", "", "", "Music Assistant")), "HomeMedia\nMusic Assistant");
        assert_eq!(now_playing(&p("", "", "", "")), "HomeMedia");
    }

    fn shared(devices: Vec<mdns::Found>) -> Sh {
        Arc::new(Mutex::new(Shared {
            started: Instant::now(),
            devices,
            addrs: HashMap::new(),
            watch: Vec::new(),
            state: HashMap::new(),
            faces_sent: HashMap::new(),
            language: "en".into(),
            workers: HashMap::new(),
        }))
    }

    /// "Volume to 20" and then "volume up" reach the device's worker in that order.
    #[test]
    fn actions_stay_in_order() {
        let dev = mdns::Found { serial: "1".into(), name: "Theatre".into(), host: "theatre.local.".into(), port: 80 };
        let sh = shared(vec![dev]);
        // the device's worker: here only its queue, to see what arrives
        let (worker_tx, worker_rx) = mpsc::sync_channel(DEVICE_QUEUE);
        lock(&sh).workers.insert("1".into(), worker_tx);
        let (queue, incoming) = mpsc::sync_channel(QUEUE);
        let p = |v: Value| v.as_object().cloned().unwrap();
        start_action(&queue, &json!({ "action": "volume_level", "params": { "level": "20", "device": "1" } }));
        start_action(&queue, &json!({ "action": "volume", "params": { "step": "1", "device": "1" } }));
        drop(queue);
        let (poke, _poked) = mpsc::channel();
        dispatcher(sh, poke, incoming);
        let got: Vec<(String, Map<String, Value>)> = worker_rx.try_iter().map(|j| (j.action, j.params)).collect();
        assert_eq!(
            got,
            vec![("volume_level".to_string(), p(json!({ "level": "20", "device": "1" }))), ("volume".to_string(), p(json!({ "step": "1", "device": "1" }))),]
        );
    }

    /// An answer for a key as it was before (it changed meanwhile) is not sent.
    #[test]
    fn late_faces_are_not_sent() {
        let sh = shared(Vec::new());
        lock(&sh).watch = vec![Watch { id: "k0.7".into(), ..w("volume", json!({})) }];
        send_face(&sh, "k0.6", json!({ "text": "old" }));
        assert!(!lock(&sh).faces_sent.contains_key("k0.6"));
        send_face(&sh, "k0.7", json!({ "text": "new" }));
        assert!(lock(&sh).faces_sent.contains_key("k0.7"));
    }

    #[test]
    fn paths_are_made_safe() {
        assert_eq!(seg("3150.1315010.37774732@products.bang-olufsen.com"), "3150.1315010.37774732@products.bang-olufsen.com");
        assert_eq!(seg("a/../b c"), "a%2F..%2Fb%20c");
        assert_eq!(seg(".."), "%2E%2E");
    }

    #[test]
    fn a_number_setting_is_read_from_text_or_falls_back() {
        let m = json!({ "step": "-3", "level": 40, "bad": "x" }).as_object().cloned().unwrap();
        assert_eq!((number(&m, "step", 1), number(&m, "level", 0), number(&m, "bad", 7), number(&m, "none", 5)), (-3, 40, 7, 5));
    }
}
