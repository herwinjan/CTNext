//! CTnext plug-in for OBS Studio: recording, streaming, the virtual camera and the replay
//! buffer on keys (with how long it has been running), switching scenes, muting audio
//! inputs. One or more OBS's, through obs-websocket 5 (built into OBS 28 and later).
//!
//! It runs in CTnext's sandbox (network only) and speaks CTnext's plug-in protocol (see
//! plugins/README.md).

mod obs;

use ctnext_plugin_kit::io::{self, Shown};
use ctnext_plugin_kit::{clock, param};
use obs::{Error, Link};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// How often what keys show is read again.
const POLL: Duration = Duration::from_secs(1);
/// How often each connection's status is checked.
const STATUS_EVERY: Duration = Duration::from_secs(10);
/// Actions waiting; more are refused (and said so).
const QUEUE: usize = 64;
/// Lists being made at once.
const MAX_LISTS: usize = 4;
/// Connections and shown items taken from CTnext.
const MAX_CONNECTIONS: usize = 50;
const MAX_WATCH: usize = 200;
/// Scenes and inputs in a list; inputs asked whether they have sound.
const MAX_LIST_ITEMS: usize = 500;
const MAX_INPUTS_CHECKED: usize = 200;
/// Longest scene or input name used (OBS has no limit; a key can't show more anyway).
const MAX_NAME: usize = 1000;

type SharedLink = Arc<Mutex<Link>>;

struct Conn {
    name: String,
    link: SharedLink,
}

#[derive(Clone, Debug)]
struct Watch {
    id: String,
    action: String,
    params: Map<String, Value>,
    context: Map<String, Value>,
}

struct Shared {
    language: String,
    conns: HashMap<String, Conn>,
    watch: Vec<Watch>,
    shown: Shown,
    /// The last status sent per connection.
    status: HashMap<String, (bool, String)>,
}

type Sh = Arc<Mutex<Shared>>;

fn lock(s: &Sh) -> MutexGuard<'_, Shared> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

fn lock_link(l: &SharedLink) -> MutexGuard<'_, Link> {
    l.lock().unwrap_or_else(|e| e.into_inner())
}

/// The few texts it shows, in CTnext's language.
fn tr(language: &str, en: &'static str) -> &'static str {
    let german = match en {
        "On" => "Ein",
        "Off" => "Aus",
        "Muted" => "Stumm",
        "Reconnecting" => "Verbinde neu",
        "Not found" => "Nicht gefunden",
        "Choose a scene" => "Szene wählen",
        "Choose an input" => "Eingang wählen",
        "connected" => "verbunden",
        "OBS not running or websocket off" => "OBS läuft nicht oder WebSocket ist aus",
        "Password not accepted" => "Passwort nicht akzeptiert",
        "OBS asks for a password: add it in Plug-ins" => "OBS verlangt ein Passwort: trage es unter Plug-ins ein",
        "Address not usable" => "Adresse nicht verwendbar",
        "Add an OBS connection in Plug-ins" => "Füge unter Plug-ins eine OBS-Verbindung hinzu",
        "That connection is gone: choose another" => "Diese Verbindung gibt es nicht mehr: wähle eine andere",
        "Too many actions at once: one was skipped" => "Zu viele Aktionen auf einmal: eine wurde übersprungen",
        _ => en,
    };
    if language == "de" {
        return german;
    }
    if language != "nl" {
        return en;
    }
    match en {
        "On" => "Aan",
        "Off" => "Uit",
        "Muted" => "Gedempt",
        "Reconnecting" => "Opnieuw verbinden",
        "Not found" => "Niet gevonden",
        "Choose a scene" => "Kies een scène",
        "Choose an input" => "Kies een ingang",
        "connected" => "verbonden",
        "OBS not running or websocket off" => "OBS draait niet of WebSocket staat uit",
        "Password not accepted" => "Wachtwoord niet geaccepteerd",
        "OBS asks for a password: add it in Plug-ins" => "OBS vraagt een wachtwoord: vul het in bij Plug-ins",
        "Address not usable" => "Adres niet bruikbaar",
        "Add an OBS connection in Plug-ins" => "Voeg een OBS-verbinding toe bij Plug-ins",
        "That connection is gone: choose another" => "Die verbinding bestaat niet meer: kies een andere",
        "Too many actions at once: one was skipped" => "Te veel acties tegelijk: er is er een overgeslagen",
        _ => en,
    }
}

/// An error as people read it.
fn error_text(language: &str, e: &Error) -> String {
    match e {
        Error::Unreachable(_) => tr(language, "OBS not running or websocket off").into(),
        Error::Password => tr(language, "Password not accepted").into(),
        Error::NoPassword => tr(language, "OBS asks for a password: add it in Plug-ins").into(),
        Error::Address(a) => format!("{}: {a}", tr(language, "Address not usable")),
        Error::Request { code, comment } if comment.is_empty() => format!("OBS: error {code}"),
        Error::Request { comment, .. } => format!("OBS: {comment}"),
        Error::Protocol(t) => format!("OBS: {t}"),
    }
}

// ---- connections ----

/// The connection for an action or shown item: its own choice, else the page's (CTnext
/// has put the default there already).
fn conn_of(sh: &Sh, params: &Map<String, Value>, context: &Map<String, Value>) -> Result<(String, SharedLink), String> {
    let s = lock(sh);
    let id = Some(param(params, "connection")).filter(|c| !c.is_empty()).unwrap_or_else(|| param(context, "connection"));
    if id.is_empty() {
        return Err(tr(&s.language, "Add an OBS connection in Plug-ins").into());
    }
    let c = s.conns.get(&id).ok_or_else(|| tr(&s.language, "That connection is gone: choose another").to_string())?;
    Ok((id, c.link.clone()))
}

fn set_connections(sh: &Sh, msg: &Value) {
    let mut s = lock(sh);
    let mut conns = HashMap::new();
    for c in msg["items"].as_array().into_iter().flatten().take(MAX_CONNECTIONS) {
        let id = c["id"].as_str().unwrap_or("").to_string();
        if id.is_empty() {
            continue;
        }
        let address = c["values"]["address"].as_str().unwrap_or("");
        let password = c["values"]["password"].as_str().unwrap_or("");
        // an unchanged connection keeps its link (and stays connected)
        let link = match s.conns.get(&id) {
            Some(old) if lock_link(&old.link).has_settings(address, password) => old.link.clone(),
            _ => Arc::new(Mutex::new(Link::new(address, password))),
        };
        conns.insert(id, Conn { name: c["name"].as_str().unwrap_or("").chars().take(120).collect(), link });
    }
    s.conns = conns;
    s.status.clear();
}

fn set_watch(sh: &Sh, msg: &Value) {
    let items: Vec<Watch> = msg["items"]
        .as_array()
        .into_iter()
        .flatten()
        .take(MAX_WATCH)
        .map(|i| Watch {
            id: i["id"].as_str().unwrap_or("").to_string(),
            action: i["action"].as_str().unwrap_or("").to_string(),
            params: i["params"].as_object().cloned().unwrap_or_default(),
            context: i["context"].as_object().cloned().unwrap_or_default(),
        })
        .collect();
    let mut s = lock(sh);
    s.shown.set_current(items.iter().map(|w| w.id.clone()).collect());
    s.watch = items;
}

// ---- what a key shows ----

/// How long an output has run: from `outputDuration` (milliseconds), else from
/// `outputTimecode` ("01:02:03.456"); "" when neither is there.
fn elapsed(d: &Value) -> String {
    if let Some(ms) = d["outputDuration"].as_f64().filter(|m| m.is_finite() && *m >= 0.0) {
        return clock(ms / 1000.0);
    }
    let Some(tc) = d["outputTimecode"].as_str() else { return String::new() };
    let mut parts = tc.split('.').next().unwrap_or("").split(':').map(|p| p.parse::<u64>().ok());
    match (parts.next().flatten(), parts.next().flatten(), parts.next().flatten(), parts.next()) {
        (Some(h), Some(m), Some(s), None) if m < 60 && s < 60 && h < 100_000 => clock((h * 3600 + m * 60 + s) as f64),
        _ => String::new(),
    }
}

/// A recording or stream: off, or running with its time ("● 12:03"); a paused recording
/// with "‖" and the busy colour.
fn output_face(language: &str, d: &Value) -> Value {
    if !d["outputActive"].as_bool().unwrap_or(false) {
        return json!({ "text": tr(language, "Off"), "on": false });
    }
    let time = elapsed(d);
    if d["outputReconnecting"].as_bool().unwrap_or(false) {
        return json!({ "text": tr(language, "Reconnecting"), "on": true, "tone": "busy" });
    }
    if d["outputPaused"].as_bool().unwrap_or(false) {
        return json!({ "text": format!("‖ {time}").trim_end(), "on": true, "tone": "busy" });
    }
    json!({ "text": format!("● {time}").trim_end(), "on": true, "tone": "alert" })
}

fn mute_face(language: &str, muted: bool) -> Value {
    if muted { json!({ "text": tr(language, "Muted"), "on": false, "tone": "alert" }) } else { json!({ "text": tr(language, "On"), "on": true }) }
}

/// What an action asks OBS to show it: (request, its data).
fn status_request(w: &Watch) -> Option<(&'static str, Value)> {
    match w.action.as_str() {
        "record" => Some(("GetRecordStatus", json!({}))),
        "stream" => Some(("GetStreamStatus", json!({}))),
        "virtualcam" => Some(("GetVirtualCamStatus", json!({}))),
        "scene" => Some(("GetCurrentProgramScene", json!({}))),
        "mute" => Some(("GetInputMute", json!({ "inputName": param(&w.params, "input") }))),
        _ => None,
    }
}

/// A key's face from OBS's answer.
fn face(language: &str, w: &Watch, answer: &Result<Value, Error>) -> Value {
    let d = match answer {
        Ok(d) => d,
        // can't reach OBS: CTnext shows a sign, and the reason in the Inspector
        Err(e) if e.breaks_link() => return json!({ "problem": error_text(language, e) }),
        // 600: the scene or input isn't there (any more)
        Err(Error::Request { code: 600, .. }) => return json!({ "text": tr(language, "Not found"), "on": false }),
        Err(_) => return json!({ "text": "—", "on": false }),
    };
    match w.action.as_str() {
        "record" | "stream" => output_face(language, d),
        "virtualcam" => {
            let on = d["outputActive"].as_bool().unwrap_or(false);
            json!({ "text": tr(language, if on { "On" } else { "Off" }), "on": on })
        }
        "scene" => {
            // obs-websocket 5.0 calls it currentProgramSceneName; later versions also sceneName
            let current = d["sceneName"].as_str().or_else(|| d["currentProgramSceneName"].as_str()).unwrap_or("");
            json!({ "on": !current.is_empty() && current == param(&w.params, "scene") })
        }
        "mute" => mute_face(language, d["inputMuted"].as_bool().unwrap_or(false)),
        _ => json!({}),
    }
}

/// Reads what the keys show (each request once per round) and sends what changed.
fn poller(sh: Sh, poke: Receiver<()>) {
    loop {
        let _ = poke.recv_timeout(POLL);
        while poke.try_recv().is_ok() {}
        let (watch, language) = {
            let s = lock(&sh);
            (s.watch.clone(), s.language.clone())
        };
        let mut read: HashMap<(String, String), Result<Value, Error>> = HashMap::new();
        for w in &watch {
            let Some((kind, data)) = status_request(w) else { continue };
            let f = match missing_choice(&language, w) {
                Some(f) => f,
                None => match conn_of(&sh, &w.params, &w.context) {
                    Err(e) => json!({ "problem": e }),
                    Ok((conn, link)) => {
                        let key = (conn, format!("{kind} {data}"));
                        let answer = read.entry(key).or_insert_with(|| lock_link(&link).request(kind, &data));
                        face(&language, w, answer)
                    }
                },
            };
            lock(&sh).shown.face(&w.id, f);
        }
    }
}

/// The face of an item whose scene or input is not chosen yet.
fn missing_choice(language: &str, w: &Watch) -> Option<Value> {
    match w.action.as_str() {
        "scene" if param(&w.params, "scene").is_empty() => Some(json!({ "text": tr(language, "Choose a scene"), "on": false })),
        "mute" if param(&w.params, "input").is_empty() => Some(json!({ "text": tr(language, "Choose an input"), "on": false })),
        _ => None,
    }
}

// ---- doing things ----

struct Job {
    action: String,
    params: Map<String, Value>,
    context: Map<String, Value>,
}

fn start_action(queue: &SyncSender<Job>, msg: &Value, language: &str) {
    let job = Job {
        action: msg["action"].as_str().unwrap_or("").to_string(),
        params: msg["params"].as_object().cloned().unwrap_or_default(),
        context: msg["context"].as_object().cloned().unwrap_or_default(),
    };
    if let Err(TrySendError::Full(_)) = queue.try_send(job) {
        io::report(tr(language, "Too many actions at once: one was skipped"));
    }
}

/// The actions, one at a time in the order they came.
fn worker(sh: Sh, rx: Receiver<Job>, poke: Sender<()>) {
    while let Ok(job) = rx.recv() {
        if let Err(e) = run(&sh, &job) {
            io::report(e);
        }
        let _ = poke.send(());
    }
}

/// The request for an action with its mode: (request, data, already-so is fine).
fn action_request(action: &str, params: &Map<String, Value>) -> Result<(&'static str, Value, bool), String> {
    let mode = param(params, "mode");
    let output = |toggle, start, stop| match mode.as_str() {
        "start" | "on" => (start, true),
        "stop" | "off" => (stop, true),
        _ => (toggle, false),
    };
    let empty = json!({});
    Ok(match action {
        "record" => {
            if mode == "pause" {
                ("ToggleRecordPause", empty, false)
            } else {
                let (r, f) = output("ToggleRecord", "StartRecord", "StopRecord");
                (r, empty, f)
            }
        }
        "stream" => {
            let (r, f) = output("ToggleStream", "StartStream", "StopStream");
            (r, empty, f)
        }
        "virtualcam" => {
            let (r, f) = output("ToggleVirtualCam", "StartVirtualCam", "StopVirtualCam");
            (r, empty, f)
        }
        "replay" => ("SaveReplayBuffer", empty, false),
        "scene" => {
            let scene = param(params, "scene");
            if scene.is_empty() {
                return Err("Choose a scene".into());
            }
            ("SetCurrentProgramScene", json!({ "sceneName": scene }), false)
        }
        "mute" => {
            let input = param(params, "input");
            if input.is_empty() {
                return Err("Choose an input".into());
            }
            match mode.as_str() {
                "mute" => ("SetInputMute", json!({ "inputName": input, "inputMuted": true }), false),
                "unmute" => ("SetInputMute", json!({ "inputName": input, "inputMuted": false }), false),
                _ => ("ToggleInputMute", json!({ "inputName": input }), false),
            }
        }
        other => return Err(format!("unknown action {other}")),
    })
}

fn run(sh: &Sh, job: &Job) -> Result<(), String> {
    let language = lock(sh).language.clone();
    let (request, data, already_fine) = action_request(&job.action, &job.params).map_err(|e| match e.as_str() {
        "Choose a scene" => tr(&language, "Choose a scene").to_string(),
        "Choose an input" => tr(&language, "Choose an input").to_string(),
        _ => e,
    })?;
    let (_, link) = conn_of(sh, &job.params, &job.context)?;
    let result = lock_link(&link).request(request, &data);
    match result {
        Ok(_) => Ok(()),
        // 500/501: the output already runs, or doesn't: "start" or "stop" had nothing to do
        Err(Error::Request { code: 500 | 501, .. }) if already_fine => Ok(()),
        Err(e) => Err(error_text(&language, &e)),
    }
}

// ---- lists ----

/// A name OBS gave, if it is one we can use.
fn usable_name(v: &Value) -> Option<String> {
    v.as_str().filter(|n| !n.is_empty() && n.len() <= MAX_NAME).map(String::from)
}

/// The scenes in OBS's order (top of its list first).
fn scene_items(d: &Value) -> Vec<(String, String, String)> {
    let mut scenes: Vec<(i64, String)> = d["scenes"]
        .as_array()
        .into_iter()
        .flatten()
        .take(MAX_LIST_ITEMS)
        .filter_map(|s| Some((s["sceneIndex"].as_i64().unwrap_or(0), usable_name(&s["sceneName"])?)))
        .collect();
    // OBS numbers its list from the bottom up
    scenes.sort_by_key(|s| std::cmp::Reverse(s.0));
    scenes.into_iter().map(|(_, n)| (n.clone(), n.clone(), n)).collect()
}

fn choices(sh: &Sh, list: &str, context: &Map<String, Value>) -> Result<Vec<(String, String, String)>, String> {
    let language = lock(sh).language.clone();
    let (_, link) = conn_of(sh, &Map::new(), context)?;
    let text = |e: Error| error_text(&language, &e);
    match list {
        "scenes" => {
            let d = lock_link(&link).request("GetSceneList", &json!({})).map_err(text)?;
            Ok(scene_items(&d))
        }
        "inputs" => {
            let d = lock_link(&link).request("GetInputList", &json!({})).map_err(text)?;
            let names: Vec<String> =
                d["inputs"].as_array().into_iter().flatten().filter_map(|i| usable_name(&i["inputName"])).take(MAX_INPUTS_CHECKED).collect();
            // only inputs with sound can be muted: OBS refuses GetInputMute for the others
            let mut items = Vec::new();
            for n in names {
                let r = lock_link(&link).request("GetInputMute", &json!({ "inputName": n }));
                match r {
                    Ok(_) => items.push((n.clone(), n.clone(), n)),
                    Err(e) if e.breaks_link() => return Err(text(e)),
                    Err(_) => {}
                }
            }
            items.sort_by_key(|i| i.1.to_lowercase());
            Ok(items)
        }
        other => Err(format!("unknown list {other}")),
    }
}

fn answer_choices(sh: &Sh, msg: &Value, busy: &Arc<AtomicUsize>) {
    let id = msg["id"].clone();
    if busy.fetch_add(1, Ordering::SeqCst) >= MAX_LISTS {
        busy.fetch_sub(1, Ordering::SeqCst);
        return io::send(json!({ "type": "choices", "id": id, "error": "busy, try again" }));
    }
    let list = msg["list"].as_str().unwrap_or("").to_string();
    let context = msg["context"].as_object().cloned().unwrap_or_default();
    let (sh, busy) = (sh.clone(), busy.clone());
    std::thread::spawn(move || {
        match choices(&sh, &list, &context) {
            Ok(items) => io::send(io::choices_message(&id, items)),
            Err(e) => io::send(json!({ "type": "choices", "id": id, "error": e })),
        }
        busy.fetch_sub(1, Ordering::SeqCst);
    });
}

// ---- connections' status ----

/// Checks each connection now and then (and when they change), and sends its status
/// when it changed: "OBS 31.0.2 connected", or why not.
fn status_checker(sh: Sh, changed: Receiver<()>) {
    loop {
        let (conns, language) = {
            let s = lock(&sh);
            let conns: Vec<(String, String, SharedLink)> = s.conns.iter().map(|(id, c)| (id.clone(), c.name.clone(), c.link.clone())).collect();
            (conns, s.language.clone())
        };
        for (id, _name, link) in conns {
            let now = {
                let mut l = lock_link(&link);
                // a cheap request also notices a connection OBS closed
                match l.request("GetVersion", &json!({})) {
                    Ok(v) => {
                        let version = v["obsVersion"].as_str().map(|s| s.chars().take(40).collect::<String>()).unwrap_or_else(|| l.version.clone());
                        (true, format!("OBS {version} {}", tr(&language, "connected")).replace("  ", " "))
                    }
                    Err(e) => (false, error_text(&language, &e)),
                }
            };
            let mut s = lock(&sh);
            if s.status.get(&id) != Some(&now) {
                io::status(&id, now.0, now.1.clone());
                s.status.insert(id, now);
            }
        }
        let _ = changed.recv_timeout(STATUS_EVERY);
        while changed.try_recv().is_ok() {}
    }
}

fn main() {
    let sh: Sh =
        Arc::new(Mutex::new(Shared { language: "en".into(), conns: HashMap::new(), watch: Vec::new(), shown: Shown::default(), status: HashMap::new() }));
    let (poke_tx, poke_rx) = mpsc::channel();
    let (status_tx, status_rx) = mpsc::channel();
    let (queue, incoming) = mpsc::sync_channel(QUEUE);
    {
        let sh = sh.clone();
        std::thread::spawn(move || poller(sh, poke_rx));
    }
    {
        let (sh, poke) = (sh.clone(), poke_tx.clone());
        std::thread::spawn(move || worker(sh, incoming, poke));
    }
    {
        let sh = sh.clone();
        std::thread::spawn(move || status_checker(sh, status_rx));
    }
    io::send(json!({ "type": "ready" }));
    let busy = Arc::new(AtomicUsize::new(0));
    io::read(|msg| match msg["type"].as_str().unwrap_or("") {
        "hello" => lock(&sh).language = msg["language"].as_str().unwrap_or("en").chars().take(10).collect(),
        "connections" => {
            set_connections(&sh, msg);
            let _ = status_tx.send(());
            let _ = poke_tx.send(());
        }
        "run" => {
            let language = lock(&sh).language.clone();
            start_action(&queue, msg, &language);
        }
        "choices" => answer_choices(&sh, msg, &busy),
        "watch" => {
            set_watch(&sh, msg);
            let _ = poke_tx.send(());
        }
        _ => {}
    });
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(action: &str, params: Value) -> Watch {
        Watch { id: "k0.1".into(), action: action.into(), params: params.as_object().cloned().unwrap(), context: Map::new() }
    }

    #[test]
    fn a_recording_shows_its_time_and_whether_it_runs() {
        let rec = w("record", json!({}));
        let running =
            face("en", &rec, &Ok(json!({ "outputActive": true, "outputPaused": false, "outputDuration": 723_400, "outputTimecode": "00:12:03.400" })));
        assert_eq!(running["text"], "● 12:03");
        assert_eq!((running["on"].clone(), running["tone"].clone()), (json!(true), json!("alert")));
        // only the timecode, over an hour
        let long = face("en", &rec, &Ok(json!({ "outputActive": true, "outputTimecode": "01:02:05.000" })));
        assert_eq!(long["text"], "● 1:02:05");
        let paused = face("en", &rec, &Ok(json!({ "outputActive": true, "outputPaused": true, "outputDuration": 5000 })));
        assert_ne!(paused["tone"], running["tone"], "a pause looks different from recording");
        assert!(paused["text"].as_str().unwrap().ends_with("0:05"));
        let off = face("nl", &rec, &Ok(json!({ "outputActive": false })));
        assert_eq!((off["text"].clone(), off["on"].clone()), (json!("Uit"), json!(false)));
        assert!(off.get("tone").is_none());
    }

    #[test]
    fn a_damaged_timecode_shows_no_time_rather_than_a_wrong_one() {
        for tc in ["", "12:03", "aa:bb:cc", "00:99:00.0", "1:2:3:4", "99999999999999999999:00:00"] {
            assert_eq!(elapsed(&json!({ "outputTimecode": tc })), "", "{tc}");
        }
        assert_eq!(elapsed(&json!({ "outputDuration": -5 })), elapsed(&json!({ "outputTimecode": "x" })));
        assert_eq!(face("en", &w("stream", json!({})), &Ok(json!({ "outputActive": true, "outputTimecode": "bad" })))["text"], "●");
    }

    #[test]
    fn unreachable_obs_greys_the_key_but_a_refused_request_does_not() {
        let rec = w("record", json!({}));
        let gone = face("nl", &rec, &Err(Error::Unreachable("refused".into())));
        assert_eq!(gone["problem"], "OBS draait niet of WebSocket staat uit");
        assert_eq!(face("en", &rec, &Err(Error::Password))["problem"], "Password not accepted");
        let missing = face("en", &w("mute", json!({ "input": "Mic" })), &Err(Error::Request { code: 600, comment: String::new() }));
        assert!(missing.get("problem").is_none());
        assert_eq!(missing["on"], false);
    }

    #[test]
    fn a_muted_input_is_dim_and_red_and_the_current_scene_is_lit() {
        let mic = w("mute", json!({ "input": "Mic" }));
        assert_eq!(face("en", &mic, &Ok(json!({ "inputMuted": true }))), json!({ "text": "Muted", "on": false, "tone": "alert" }));
        assert_eq!(face("en", &mic, &Ok(json!({ "inputMuted": false })))["on"], true);
        let scene = w("scene", json!({ "scene": "Camera" }));
        assert_eq!(face("en", &scene, &Ok(json!({ "currentProgramSceneName": "Camera" })))["on"], true);
        assert_eq!(face("en", &scene, &Ok(json!({ "sceneName": "Slides", "currentProgramSceneName": "Slides" })))["on"], false);
        assert_eq!(face("en", &w("scene", json!({ "scene": "" })), &Ok(json!({ "currentProgramSceneName": "" })))["on"], false);
    }

    #[test]
    fn modes_choose_the_matching_request() {
        let p = |mode: &str| json!({ "mode": mode, "scene": "Camera", "input": "Mic" }).as_object().cloned().unwrap();
        let req = |a: &str, m: &str| action_request(a, &p(m)).unwrap().0;
        assert_eq!(req("record", "toggle"), "ToggleRecord");
        assert_eq!(req("record", "pause"), "ToggleRecordPause");
        assert_eq!(req("stream", "stop"), "StopStream");
        assert_eq!(req("virtualcam", "start"), "StartVirtualCam");
        assert_eq!(req("replay", ""), "SaveReplayBuffer");
        assert_eq!(action_request("mute", &p("mute")).unwrap().1["inputMuted"], true);
        assert_eq!(req("mute", "toggle"), "ToggleInputMute");
        assert_eq!(action_request("scene", &p("")).unwrap().1["sceneName"], "Camera");
        assert!(action_request("scene", &Map::new()).is_err());
        assert!(action_request("nonsense", &Map::new()).is_err());
    }

    #[test]
    fn scenes_are_listed_in_obss_order_and_odd_names_are_left_out() {
        let d = json!({ "scenes": [
            { "sceneIndex": 0, "sceneName": "Bottom" },
            { "sceneIndex": 2, "sceneName": "Top" },
            { "sceneIndex": 1, "sceneName": "Middle" },
            { "sceneIndex": 3, "sceneName": "" },
            { "sceneIndex": 4, "sceneName": 5 },
            { "sceneIndex": 5, "sceneName": "x".repeat(MAX_NAME + 1) }
        ] });
        let names: Vec<String> = scene_items(&d).into_iter().map(|i| i.0).collect();
        assert_eq!(names, ["Top", "Middle", "Bottom"]);
        assert!(scene_items(&json!({ "scenes": "nope" })).is_empty());
    }
}
