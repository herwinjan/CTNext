//! CTnext plug-in for Home Assistant: states on keys ("Solar" with "200 W" under it),
//! switching lights and switches, scenes and scripts, brightness on a knob. One or more
//! Home Assistant servers, through their REST API with a long-lived access token.
//!
//! It runs in CTnext's sandbox (network only) and speaks CTnext's plug-in protocol (see
//! plugins/README.md).

use ctnext_plugin_kit::http::{self, Server};
use ctnext_plugin_kit::io::{self, Shown};
use ctnext_plugin_kit::{mdns, param};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How often shown states are read again.
const POLL: Duration = Duration::from_secs(1);
/// How often each server's status is checked.
const STATUS_EVERY: Duration = Duration::from_secs(60);
/// After a change made here, what the server reports waits this long (a light takes a
/// moment to get to its new brightness).
const HOLD: Duration = Duration::from_millis(2000);
/// Actions waiting; more are refused (and said so).
const QUEUE: usize = 256;
/// Lists being made at once.
const MAX_LISTS: usize = 4;
/// The largest answer taken (all states of a big home).
const MAX_ANSWER: usize = 16 * 1024 * 1024;
/// The history handed to CTnext for a key's graph: this far back...
const HISTORY_SECS: i64 = 24 * 3600;
/// ...asked again for the same item only after this long (CTnext keeps what it got and
/// adds the new values itself).
const HISTORY_AGAIN: Duration = Duration::from_secs(6 * 3600);
/// The largest history answer taken (a sensor that changes every second, for a piece).
const MAX_HISTORY_ANSWER: usize = 8 * 1024 * 1024;
/// The history is asked in pieces of this long, the newest first: a day of a meter that
/// changes every second is too much for one answer in time.
const HISTORY_PIECE_SECS: i64 = 2 * 3600;
/// A history read is handed to a key or wheel place that shows its item this long;
/// one that shows it later gets a fresh one (asked again).
const HISTORY_FRESH: Duration = Duration::from_secs(5 * 60);
/// Not asked again for the same item sooner than this (a place still waiting).
const HISTORY_RETRY: Duration = Duration::from_secs(60);
/// Histories being read at once (each on its own thread, so the keys never wait).
const MAX_HISTORY_READS: usize = 2;

struct Conn {
    name: String,
    server: Result<Server, String>,
    token: String,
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
    /// Last read per (connection, item): the state object.
    states: HashMap<(String, String), Value>,
    /// Set here: (until, brightness 0-100) per (connection, light).
    held: HashMap<(String, String), (Instant, i64)>,
    found: Vec<mdns::Found>,
    /// When the history of an item was last asked, per (connection, item).
    history_at: HashMap<(String, String), Instant>,
    /// Histories read, per (connection, item): the values, when they came, and the keys
    /// (watch ids) they were handed to. Every key that shows the item gets them (the same
    /// meter on a key and on the wheel, say); kept for a few minutes.
    history_ready: Ready,
}

type Sh = Arc<Mutex<Shared>>;

fn lock(s: &Sh) -> MutexGuard<'_, Shared> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

/// The few texts it shows, in CTnext's language.
fn tr(language: &str, en: &'static str) -> &'static str {
    let german = match en {
        "On" => "Ein",
        "Off" => "Aus",
        "Open" => "Offen",
        "Closed" => "Geschlossen",
        "Unavailable" => "Nicht verfügbar",
        "No answer" => "Keine Antwort",
        "Choose an item" => "Element wählen",
        "Choose an item first" => "Wähle zuerst ein Element",
        "The state itself" => "Der Zustand selbst",
        "Token not accepted" => "Token nicht akzeptiert",
        "No token: add it in Plug-ins" => "Kein Token: trage es unter Plug-ins ein",
        "Not found" => "Nicht gefunden",
        "Add a Home Assistant server in Plug-ins" => "Füge unter Plug-ins einen Home Assistant-Server hinzu",
        "That server is gone: choose another" => "Diesen Server gibt es nicht mehr: wähle einen anderen",
        "items" => "Elemente",
        "item" => "Element",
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
        "Open" => "Open",
        "Closed" => "Dicht",
        "Unavailable" => "Niet beschikbaar",
        "No answer" => "Geen antwoord",
        "Choose an item" => "Kies een item",
        "Choose an item first" => "Kies eerst een item",
        "The state itself" => "De toestand zelf",
        "Token not accepted" => "Sleutel niet geaccepteerd",
        "No token: add it in Plug-ins" => "Geen sleutel: vul hem in bij Plug-ins",
        "Not found" => "Niet gevonden",
        "Add a Home Assistant server in Plug-ins" => "Voeg een Home Assistant-server toe bij Plug-ins",
        "That server is gone: choose another" => "Die server bestaat niet meer: kies een andere",
        "items" => "items",
        "item" => "item",
        "Too many actions at once: one was skipped" => "Te veel acties tegelijk: er is er een overgeslagen",
        _ => en,
    }
}

// ---- servers ----

/// The server for an action or shown item: its own choice, else the page's (CTnext has
/// put the default there already).
fn conn_of(sh: &Sh, params: &Map<String, Value>, context: &Map<String, Value>) -> Result<(String, Server, String), String> {
    let s = lock(sh);
    let id = Some(param(params, "connection")).filter(|c| !c.is_empty()).unwrap_or_else(|| param(context, "connection"));
    if id.is_empty() {
        return Err(tr(&s.language, "Add a Home Assistant server in Plug-ins").into());
    }
    let c = s.conns.get(&id).ok_or_else(|| tr(&s.language, "That server is gone: choose another").to_string())?;
    let server = c.server.clone().map_err(|e| format!("{}: {e}", c.name))?;
    if c.token.trim().is_empty() {
        return Err(format!("{}: {}", c.name, tr(&s.language, "No token: add it in Plug-ins")));
    }
    Ok((id, server, c.token.trim().to_string()))
}

/// One call to Home Assistant's REST API (`path` after /api).
fn api(language: &str, server: &Server, token: &str, method: &str, path: &str, body: Option<&Value>) -> Result<Value, String> {
    let body = body.map(Value::to_string);
    let a = http::request(server, method, &format!("/api{path}"), Some(token), body.as_deref(), MAX_ANSWER)?;
    match a.status {
        200..=299 => a.json(),
        401 | 403 => Err(tr(language, "Token not accepted").into()),
        404 => Err(tr(language, "Not found").into()),
        s => {
            let text: String = a.text().chars().take(120).collect();
            Err(format!("HTTP {s}: {text}"))
        }
    }
}

/// An item id as Home Assistant has them ("sensor.solar_power").
fn valid_entity(e: &str) -> bool {
    let plain = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    e.split_once('.').is_some_and(|(d, n)| plain(d) && plain(n)) && e.len() <= 255
}

fn domain(e: &str) -> &str {
    e.split('.').next().unwrap_or("")
}

// ---- what a key shows ----

/// A number as people read it: fewer decimals for bigger numbers; a decimal comma in Dutch.
fn number_text(language: &str, v: f64) -> String {
    let a = v.abs();
    let decimals = if a >= 100.0 {
        0
    } else if a >= 10.0 {
        1
    } else {
        2
    };
    let mut t = format!("{v:.decimals$}");
    if t.contains('.') {
        t = t.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if t == "-0" {
        t = "0".into();
    }
    if language == "nl" { t.replace('.', ",") } else { t }
}

/// The state of an item as text: "200 W", "21,5 °C", "Aan", "Niet beschikbaar".
fn state_text(language: &str, s: &Value) -> String {
    let state = s["state"].as_str().unwrap_or("");
    let unit = s["attributes"]["unit_of_measurement"].as_str().unwrap_or("");
    match state {
        "unavailable" => return tr(language, "Unavailable").into(),
        "unknown" | "" => return "—".into(),
        "on" => return tr(language, "On").into(),
        "off" => return tr(language, "Off").into(),
        "open" => return tr(language, "Open").into(),
        "closed" => return tr(language, "Closed").into(),
        _ => {}
    }
    let text = match state.parse::<f64>() {
        Ok(v) if v.is_finite() => number_text(language, v),
        _ => state.replace('_', " "),
    };
    if unit.is_empty() { text } else { format!("{text} {unit}") }
}

/// An attribute's value as text: a lamp's brightness as a percentage, numbers like
/// states, yes/no, lists and the like in short.
fn attribute_text(language: &str, name: &str, v: &Value) -> String {
    match v {
        Value::Null => "—".into(),
        Value::Bool(b) => tr(language, if *b { "On" } else { "Off" }).into(),
        Value::Number(n) if name == "brightness" => format!("{}%", (n.as_f64().unwrap_or(0.0) / 255.0 * 100.0).round().clamp(0.0, 100.0)),
        Value::Number(n) => n.as_f64().filter(|f| f.is_finite()).map(|f| number_text(language, f)).unwrap_or_else(|| n.to_string()),
        Value::String(s) => match s.parse::<f64>() {
            Ok(f) if f.is_finite() => number_text(language, f),
            _ => s.replace('_', " "),
        },
        Value::Array(a) => a.iter().map(|x| attribute_text(language, name, x)).collect::<Vec<_>>().join(", "),
        Value::Object(_) => v.to_string(),
    }
}

/// Attributes not worth showing on a key.
fn plain_attribute(name: &str) -> bool {
    !matches!(
        name,
        "friendly_name" | "unit_of_measurement" | "icon" | "entity_picture" | "supported_features" | "attribution" | "supported_color_modes" | "restored"
    )
}

/// "current_temperature" → "Current temperature".
fn attribute_name(name: &str) -> String {
    let t = name.replace('_', " ");
    let mut c = t.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

fn is_on(s: &Value) -> bool {
    matches!(s["state"].as_str(), Some("on" | "open" | "opening" | "playing" | "home" | "unlocked" | "heat" | "cool" | "auto"))
}

/// A light's brightness, 0-100 (0 when off).
fn brightness(s: &Value) -> Option<i64> {
    if s["state"] == "off" {
        return Some(0);
    }
    s["attributes"]["brightness"].as_f64().map(|b| (b / 255.0 * 100.0).round().clamp(0.0, 100.0) as i64)
}

fn face(language: &str, w: &Watch, s: &Value, held: Option<i64>) -> Value {
    let unavailable = s["state"] == "unavailable";
    match w.action.as_str() {
        "state" => {
            // one of its attributes, or the state itself
            let attribute = param(&w.params, "attribute");
            if !attribute.is_empty() && attribute != "state" {
                return json!({ "text": attribute_text(language, &attribute, &s["attributes"][attribute.as_str()]) });
            }
            let mut f = json!({ "text": state_text(language, s) });
            if unavailable {
                f["on"] = json!(false);
            }
            if s["attributes"]["unit_of_measurement"] == "%"
                && let Some(v) = s["state"].as_str().and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite())
            {
                f["level"] = json!((v / 100.0).clamp(0.0, 1.0));
            }
            f
        }
        "toggle" => {
            if unavailable {
                return json!({ "text": tr(language, "Unavailable"), "on": false });
            }
            let mut f = json!({ "text": state_text(language, s), "on": is_on(s) });
            if domain(&param(&w.params, "entity")) == "light"
                && let Some(b) = held.or_else(|| brightness(s)).filter(|b| *b > 0)
            {
                f["level"] = json!(b as f64 / 100.0);
            }
            f
        }
        "brightness" => {
            if unavailable {
                return json!({ "text": tr(language, "Unavailable"), "on": false });
            }
            let b = held.or_else(|| brightness(s)).unwrap_or(0);
            json!({ "text": format!("{b}%"), "level": b as f64 / 100.0, "on": b > 0 })
        }
        _ => json!({}),
    }
}

/// Reads the states the keys show (each item once) and sends what changed.
fn poller(sh: Sh, poke: Receiver<()>) {
    loop {
        let _ = poke.recv_timeout(POLL);
        while poke.try_recv().is_ok() {}
        let (watch, language) = {
            let mut s = lock(&sh);
            // (a history read is handed over within moments; kept a while for a key shown
            // a little later)
            s.history_ready.retain(|_, (_, at, _)| at.elapsed() < HISTORY_AGAIN);
            (s.watch.clone(), s.language.clone())
        };
        let mut read: HashMap<(String, String), Result<Value, String>> = HashMap::new();
        // a server that gave no answer this round is not asked again until the next one:
        // one server off must not hold up the keys of the others (4 s per item)
        let mut silent: HashMap<String, String> = HashMap::new();
        for w in &watch {
            let entity = param(&w.params, "entity");
            let result = (|| {
                if !valid_entity(&entity) {
                    return Err(tr(&language, "Choose an item").to_string());
                }
                let (conn, server, token) = conn_of(&sh, &w.params, &w.context)?;
                let key = (conn, entity.clone());
                if let Some(r) = read.get(&key) {
                    return r.clone().map(|v| (key, v));
                }
                if let Some(e) = silent.get(&key.0) {
                    return Err(e.clone());
                }
                let r = api(&language, &server, &token, "GET", &format!("/states/{}", http::escape(&entity)), None);
                if let Err(e) = &r
                    && no_answer(e)
                {
                    silent.insert(key.0.clone(), e.clone());
                }
                read.insert(key.clone(), r.clone());
                r.map(|v| (key, v))
            })();
            let f = match result {
                Ok((key, v)) => {
                    let (held, history_due, past) = {
                        let mut s = lock(&sh);
                        s.states.insert(key.clone(), v.clone());
                        let held = s.held.get(&key).filter(|(until, _)| Instant::now() < *until).map(|(_, b)| *b);
                        // a number shown on a key: what it was over the last day, once, for
                        // its graph (read on the side; handed over with a next face)
                        let number = w.action == "state"
                            && matches!(param(&w.params, "attribute").as_str(), "" | "state")
                            && v["state"].as_str().is_some_and(|x| x.parse::<f64>().is_ok());
                        let hand = if number { hand_history(&mut s.history_ready, &key, &w.id) } else { Hand::Given };
                        let due = hand == Hand::Missing
                            && s.history_at.get(&key).is_none_or(|at| at.elapsed() >= HISTORY_RETRY)
                            && HISTORY_READS.load(Ordering::SeqCst) < MAX_HISTORY_READS;
                        if due {
                            s.history_at.insert(key.clone(), Instant::now());
                        }
                        // what was read, for each key once
                        let past = if let Hand::Give(past) = hand { Some(past) } else { None };
                        (held, due, past)
                    };
                    if history_due && let Ok((_, server, token)) = conn_of(&sh, &w.params, &w.context) {
                        read_history(&sh, key.clone(), server, token);
                    }
                    let mut f = face(&language, w, &v, held);
                    if let Some(past) = past {
                        f["history"] = json!(past.iter().map(|(t, v)| json!([t, v])).collect::<Vec<_>>());
                    }
                    f
                }
                // can't reach it: CTnext shows a sign, and the reason in the Inspector
                Err(e) => json!({ "problem": problem_text(&language, &e) }),
            };
            lock(&sh).shown.face(&w.id, f);
        }
    }
}

type Ready = HashMap<(String, String), (Vec<(i64, f64)>, Instant, Vec<String>)>;

#[derive(Debug, PartialEq)]
enum Hand {
    /// Its history, for this key or wheel place now.
    Give(Vec<(i64, f64)>),
    /// It got it already (also after showing another page and coming back).
    Given,
    /// None read lately: to be asked.
    Missing,
}

/// The history of item `key` for watch `id`: each key or wheel place that shows the
/// item gets it once (the same meter on a key and on the wheel), from a read of the last
/// few minutes. A place is the watch id without its number after the point, which
/// changes when a page is shown again.
fn hand_history(ready: &mut Ready, key: &(String, String), id: &str) -> Hand {
    let place = id.rsplit_once('.').map(|(p, _)| p).unwrap_or(id);
    let Some((past, at, given)) = ready.get_mut(key) else { return Hand::Missing };
    if given.iter().any(|g| g == place) {
        return Hand::Given;
    }
    if at.elapsed() >= HISTORY_FRESH {
        return Hand::Missing;
    }
    given.push(place.to_string());
    Hand::Give(past.clone())
}

static HISTORY_READS: AtomicUsize = AtomicUsize::new(0);

/// Reads the history of (connection, item) on its own thread; it is handed over with
/// the item's next face.
fn read_history(sh: &Sh, key: (String, String), server: Server, token: String) {
    HISTORY_READS.fetch_add(1, Ordering::SeqCst);
    let sh = sh.clone();
    let started = std::thread::Builder::new().name("history".into()).spawn(move || {
        let past = history(&server, &token, &key.1);
        if !past.is_empty() {
            // (the places that got an older one keep theirs)
            let mut s = lock(&sh);
            let given = s.history_ready.remove(&key).map(|(_, _, g)| g).unwrap_or_default();
            s.history_ready.insert(key, (past, Instant::now(), given));
        }
        HISTORY_READS.fetch_sub(1, Ordering::SeqCst);
    });
    if started.is_err() {
        HISTORY_READS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// What item `entity` was over the last day, a value a minute at most ((unix seconds,
/// value), oldest first), asked in pieces, the newest first. As far back as the server
/// answers: an old Home Assistant, or one too slow, gives less or nothing, and the
/// graph then starts later.
fn history(server: &Server, token: &str, entity: &str) -> Vec<(i64, f64)> {
    let now = jiff::Timestamp::now().as_second();
    let mut points = Vec::new();
    for piece in 0..HISTORY_SECS / HISTORY_PIECE_SECS {
        let (Ok(start), Ok(end)) =
            (jiff::Timestamp::from_second(now - (piece + 1) * HISTORY_PIECE_SECS), jiff::Timestamp::from_second(now - piece * HISTORY_PIECE_SECS))
        else {
            break;
        };
        let path = format!(
            "/api/history/period/{start}?end_time={}&filter_entity_id={}&minimal_response&no_attributes",
            http::escape(&end.to_string()),
            http::escape(entity)
        );
        // (why it stops, in CTnext's log: this happens once per item every few hours)
        let a = match http::request(server, "GET", &path, Some(token), None, MAX_HISTORY_ANSWER) {
            Ok(a) => a,
            Err(e) => {
                io::log(format!("History of {entity}: {e}"));
                break;
            }
        };
        if !(200..=299).contains(&a.status) {
            let text: String = a.text().chars().take(120).collect();
            io::log(format!("History of {entity}: HTTP {}: {text}", a.status));
            break;
        }
        let answer = match a.json() {
            Ok(v) => v,
            Err(e) => {
                io::log(format!("History of {entity}: {e}"));
                break;
            }
        };
        // (the minutes of this piece: a value a minute keeps a day at 1440)
        points.extend(per_minute(&history_points(&answer)));
    }
    io::log(format!("History of {entity}: {} values", points.len()));
    per_minute(&points)
}

/// The numbers in Home Assistant's history answer ([[{state, last_changed}, …]]).
fn history_points(v: &Value) -> Vec<(i64, f64)> {
    v.as_array()
        .and_then(|lists| lists.first())
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let value = e["state"].as_str()?.parse::<f64>().ok().filter(|v| v.is_finite())?;
            let at: jiff::Timestamp = e["last_changed"].as_str()?.parse().ok()?;
            Some((at.as_second(), value))
        })
        .collect()
}

/// At most one value a minute: the average of each minute (a day is 1440 at most).
fn per_minute(points: &[(i64, f64)]) -> Vec<(i64, f64)> {
    let mut points = points.to_vec();
    points.sort_by_key(|p| p.0);
    let mut out: Vec<(i64, f64, u32)> = Vec::new();
    for (t, v) in points {
        let minute = t - t.rem_euclid(60);
        match out.last_mut() {
            Some((m, sum, n)) if *m == minute => {
                *sum += v;
                *n += 1;
            }
            _ => out.push((minute, v, 1)),
        }
    }
    out.into_iter().map(|(m, sum, n)| (m, sum / f64::from(n))).collect()
}

/// The server gave no answer at all (not an error about one item).
fn no_answer(e: &str) -> bool {
    let lower = e.to_lowercase();
    lower.contains("refused") || lower.contains("timed out") || lower.contains("no address") || lower.contains("unreachable")
}

/// Why it can't reach the server, as people read it.
fn problem_text(language: &str, e: &str) -> String {
    if no_answer(e) { format!("{}: {e}", tr(language, "No answer")) } else { e.to_string() }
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

/// The actions, one at a time in the order they came. Turns of a knob that came in
/// together count as one change.
fn worker(sh: Sh, rx: Receiver<Job>, poke: Sender<()>) {
    while let Ok(first) = rx.recv() {
        let mut jobs = vec![first];
        jobs.extend(rx.try_iter());
        let mut i = 0;
        while i < jobs.len() {
            let mut steps = ctnext_plugin_kit::number(&jobs[i].params, "step", 5);
            let mut j = i + 1;
            while jobs[i].action == "brightness"
                && j < jobs.len()
                && jobs[j].action == "brightness"
                && jobs[j].params == jobs[i].params
                && jobs[j].context == jobs[i].context
            {
                steps += ctnext_plugin_kit::number(&jobs[j].params, "step", 5);
                j += 1;
            }
            if let Err(e) = run(&sh, &jobs[i], steps) {
                io::report(e);
            }
            i = j;
        }
        let _ = poke.send(());
    }
}

/// The service an "activate" item is started with.
fn activate_service(entity: &str) -> &'static str {
    match domain(entity) {
        "scene" => "scene/turn_on",
        "script" => "script/turn_on",
        "button" => "button/press",
        "input_button" => "input_button/press",
        "automation" => "automation/trigger",
        _ => "homeassistant/turn_on",
    }
}

/// "light.turn_on" → "light/turn_on" (refused when it isn't one).
fn service_path(service: &str) -> Result<String, String> {
    let plain = |s: &str| !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    match service.trim().split_once('.') {
        Some((d, a)) if plain(d) && plain(a) => Ok(format!("{d}/{a}")),
        _ => Err(format!("\"{service}\" is not an action like light.turn_on")),
    }
}

fn run(sh: &Sh, job: &Job, steps: i64) -> Result<(), String> {
    let language = lock(sh).language.clone();
    let (conn, server, token) = conn_of(sh, &job.params, &job.context)?;
    let entity = param(&job.params, "entity");
    let call = |path: &str, body: Value| api(&language, &server, &token, "POST", &format!("/services/{path}"), Some(&body)).map(|_| ());
    let need_entity = || if valid_entity(&entity) { Ok(()) } else { Err(tr(&language, "Choose an item").to_string()) };
    match job.action.as_str() {
        "toggle" => {
            need_entity()?;
            // a lock knows only lock/unlock: which one depends on how it is now
            let state = if domain(&entity) == "lock" && !matches!(param(&job.params, "mode").as_str(), "on" | "off") {
                let known = lock(sh).states.get(&(conn.clone(), entity.clone())).and_then(|v| v["state"].as_str().map(String::from));
                match known {
                    Some(s) => s,
                    None => api(&language, &server, &token, "GET", &format!("/states/{}", http::escape(&entity)), None)
                        .ok()
                        .and_then(|v| v["state"].as_str().map(String::from))
                        .unwrap_or_default(),
                }
            } else {
                String::new()
            };
            call(&switch_service(&entity, &param(&job.params, "mode"), &state), json!({ "entity_id": entity }))
        }
        "activate" => {
            need_entity()?;
            call(activate_service(&entity), json!({ "entity_id": entity }))
        }
        "brightness" => {
            need_entity()?;
            let key = (conn, entity.clone());
            // shown at once; the light follows
            {
                let mut s = lock(sh);
                let now =
                    s.held.get(&key).filter(|(u, _)| Instant::now() < *u).map(|(_, b)| *b).or_else(|| s.states.get(&key).and_then(brightness)).unwrap_or(0);
                s.held.insert(key.clone(), (Instant::now() + HOLD, (now + steps).clamp(0, 100)));
            }
            show_now(sh, &key);
            call("light/turn_on", json!({ "entity_id": entity, "brightness_step_pct": steps.clamp(-100, 100) })).inspect_err(|_| {
                lock(sh).held.remove(&key);
            })
        }
        "service" => {
            let path = service_path(&param(&job.params, "service"))?;
            let data = param(&job.params, "data");
            let mut body = if data.trim().is_empty() {
                Map::new()
            } else {
                match serde_json::from_str::<Value>(&data) {
                    Ok(Value::Object(m)) => m,
                    _ => return Err("Extra data is not a JSON object like {\"brightness_pct\": 50}".into()),
                }
            };
            if valid_entity(&entity) && !body.contains_key("entity_id") {
                body.insert("entity_id".into(), json!(entity));
            }
            call(&path, Value::Object(body))
        }
        other => Err(format!("unknown action {other}")),
    }
}

/// The keys showing this light now, from what is known (after a change made here).
fn show_now(sh: &Sh, key: &(String, String)) {
    let (watch, language, state, held) = {
        let s = lock(sh);
        let held = s.held.get(key).filter(|(u, _)| Instant::now() < *u).map(|(_, b)| *b);
        (s.watch.clone(), s.language.clone(), s.states.get(key).cloned(), held)
    };
    let Some(state) = state else { return };
    for w in watch {
        if param(&w.params, "entity") == key.1 && conn_of(sh, &w.params, &w.context).is_ok_and(|(c, _, _)| c == key.0) {
            let f = face(&language, &w, &state, held);
            lock(sh).shown.face(&w.id, f);
        }
    }
}

// ---- lists ----

/// The service that switches an item: on, off or the other way round (`mode`). Most
/// take homeassistant/turn_on…; a lock and a cover have their own words for it.
fn switch_service(entity: &str, mode: &str, state: &str) -> String {
    match (domain(entity), mode) {
        ("lock", "on") => "lock/lock".into(),
        ("lock", "off") => "lock/unlock".into(),
        ("lock", _) => {
            if state == "locked" {
                "lock/unlock".into()
            } else {
                "lock/lock".into()
            }
        }
        ("cover", "on") => "cover/open_cover".into(),
        ("cover", "off") => "cover/close_cover".into(),
        ("cover", _) => "cover/toggle".into(),
        (_, "on") => "homeassistant/turn_on".into(),
        (_, "off") => "homeassistant/turn_off".into(),
        _ => "homeassistant/toggle".into(),
    }
}

/// Which items a list has.
fn in_list(list: &str, entity: &str) -> bool {
    match list {
        "entities" => true,
        "switchables" => {
            matches!(domain(entity), "light" | "switch" | "fan" | "input_boolean" | "automation" | "cover" | "siren" | "humidifier" | "media_player" | "lock")
        }
        "lights" => domain(entity) == "light",
        "activatables" => matches!(domain(entity), "scene" | "script" | "button" | "input_button" | "automation"),
        _ => false,
    }
}

/// The address to offer for a server found on the network.
fn server_address(f: &mdns::Found) -> (String, String) {
    let txt = |k| mdns::txt_value(&f.txt, k).filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("none"));
    let address = txt("internal_url")
        .filter(|u| u.starts_with("http://"))
        .or_else(|| txt("base_url").filter(|u| u.starts_with("http://")))
        .unwrap_or_else(|| format!("http://{}:{}", f.host.trim_end_matches('.'), f.port));
    let name = txt("location_name").unwrap_or_else(|| f.name.clone());
    (address.clone(), format!("{name} ({address})"))
}

fn choices(sh: &Sh, list: &str, context: &Map<String, Value>) -> Result<Vec<(String, String, String)>, String> {
    if list == "servers" {
        // a moment for Bonjour right after the start
        for _ in 0..30 {
            if !lock(sh).found.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        return Ok(lock(sh)
            .found
            .iter()
            .map(|f| {
                let (a, l) = server_address(f);
                (a, l.clone(), l)
            })
            .collect());
    }
    let language = lock(sh).language.clone();
    let (_, server, token) = conn_of(sh, &Map::new(), context)?;
    if list == "attributes" {
        // the attributes of the item chosen above it
        let entity = param(context, "entity");
        if !valid_entity(&entity) {
            return Err(tr(&language, "Choose an item first").into());
        }
        let s = api(&language, &server, &token, "GET", &format!("/states/{}", http::escape(&entity)), None)?;
        let mut items = vec![("state".to_string(), format!("{} · {}", tr(&language, "The state itself"), state_text(&language, &s)), String::new())];
        if let Some(attrs) = s["attributes"].as_object() {
            for (k, v) in attrs {
                if !plain_attribute(k) {
                    continue;
                }
                let mut shown: String = attribute_text(&language, k, v).chars().take(60).collect();
                if shown.is_empty() {
                    shown = "—".into();
                }
                items.push((k.clone(), format!("{} · {shown}", attribute_name(k)), String::new()));
            }
        }
        return Ok(items);
    }
    let all = api(&language, &server, &token, "GET", "/states", None)?;
    let mut items: Vec<(String, String, String)> = all
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let id = s["entity_id"].as_str()?;
            if !valid_entity(id) || !in_list(list, id) {
                return None;
            }
            let name = s["attributes"]["friendly_name"].as_str().filter(|n| !n.is_empty()).unwrap_or(id);
            Some((id.to_string(), format!("{name} · {id}"), name.to_string()))
        })
        .collect();
    // the name for on a key: without the device's name that its other items share
    let names: Vec<String> = items.iter().map(|i| i.2.clone()).collect();
    for (item, short) in items.iter_mut().zip(short_names(&names)) {
        item.2 = short;
    }
    items.sort_by_key(|i| i.1.to_lowercase());
    Ok(items)
}

/// Shorter names for on a key: the words at the start that a name shares with all the
/// other names that start with its first word (a device's name, "HW-p1meter" or
/// "FRITZ!Box 7583 VDSL") are left out, so "HW-p1meter Power phase 1" becomes "Power
/// phase 1". A name that is the only one of its kind, or that would be left empty,
/// stays whole.
fn short_names(names: &[String]) -> Vec<String> {
    // (a few thousand items at most; bounded words per name)
    let words: Vec<Vec<&str>> = names.iter().map(|n| n.split_whitespace().take(40).collect()).collect();
    words
        .iter()
        .zip(names)
        .map(|(w, name)| {
            let Some(first) = w.first() else { return name.clone() };
            let kin: Vec<&Vec<&str>> = words.iter().filter(|o| o.first() == Some(first)).collect();
            if kin.len() < 2 {
                return name.clone();
            }
            // how many words all of its kind share
            let shared = (1..w.len()).take_while(|&n| kin.iter().all(|o| o.len() > n && o[n] == w[n])).count() + 1;
            if shared >= w.len() { name.clone() } else { w[shared..].join(" ") }
        })
        .collect()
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

// ---- servers' status ----

/// Checks each server: reachable, token accepted, how many items.
fn status_checker(sh: Sh, changed: Receiver<()>) {
    loop {
        let (conns, language) = {
            let s = lock(&sh);
            let conns: Vec<(String, Result<Server, String>, String)> = s.conns.iter().map(|(id, c)| (id.clone(), c.server.clone(), c.token.clone())).collect();
            (conns, s.language.clone())
        };
        for (id, server, token) in conns {
            let result = (|| {
                let server = server?;
                if token.trim().is_empty() {
                    return Err(tr(&language, "No token: add it in Plug-ins").to_string());
                }
                let all = api(&language, &server, token.trim(), "GET", "/states", None)?;
                Ok(all.as_array().map(Vec::len).unwrap_or(0))
            })();
            match result {
                Ok(n) => io::status(&id, true, format!("{n} {}", tr(&language, if n == 1 { "item" } else { "items" }))),
                Err(e) => io::status(&id, false, e),
            }
        }
        let _ = changed.recv_timeout(STATUS_EVERY);
        while changed.try_recv().is_ok() {}
    }
}

// ---- messages from CTnext ----

fn set_connections(sh: &Sh, msg: &Value) {
    let mut conns = HashMap::new();
    for c in msg["items"].as_array().into_iter().flatten().take(50) {
        let id = c["id"].as_str().unwrap_or("").to_string();
        if id.is_empty() {
            continue;
        }
        let address = c["values"]["address"].as_str().unwrap_or("");
        conns.insert(
            id,
            Conn {
                name: c["name"].as_str().unwrap_or("").to_string(),
                server: Server::parse(address, 8123),
                token: c["values"]["token"].as_str().unwrap_or("").to_string(),
            },
        );
    }
    let mut s = lock(sh);
    s.conns = conns;
    // states read from other servers mean nothing now
    s.states.clear();
}

fn set_watch(sh: &Sh, msg: &Value) {
    let items: Vec<Watch> = msg["items"]
        .as_array()
        .into_iter()
        .flatten()
        .take(200)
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

fn main() {
    let sh: Sh = Arc::new(Mutex::new(Shared {
        language: "en".into(),
        conns: HashMap::new(),
        watch: Vec::new(),
        shown: Shown::default(),
        states: HashMap::new(),
        held: HashMap::new(),
        history_at: HashMap::new(),
        history_ready: HashMap::new(),
        found: Vec::new(),
    }));
    let (poke_tx, poke_rx) = mpsc::channel();
    let (status_tx, status_rx) = mpsc::channel();
    let (queue, incoming) = mpsc::sync_channel(QUEUE);
    {
        let sh = sh.clone();
        std::thread::spawn(move || mdns::browse("_home-assistant._tcp", move |list| lock(&sh).found = list));
    }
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
        "hello" => lock(&sh).language = msg["language"].as_str().unwrap_or("en").to_string(),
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

    #[test]
    fn every_key_that_shows_an_item_gets_its_history_once() {
        let mut ready: Ready = HashMap::new();
        let key = ("home".to_string(), "sensor.power".to_string());
        assert_eq!(hand_history(&mut ready, &key, "k11.5"), Hand::Missing, "nothing read yet: ask");
        ready.insert(key.clone(), (vec![(1, 2.0)], Instant::now(), Vec::new()));
        // the wheel first, then the key: both get it (the key once got nothing)
        assert!(matches!(hand_history(&mut ready, &key, "w0.5"), Hand::Give(_)));
        assert!(matches!(hand_history(&mut ready, &key, "k11.5"), Hand::Give(_)));
        assert_eq!(hand_history(&mut ready, &key, "w0.5"), Hand::Given, "not twice");
        // the same key after another page was shown (a new number): it has it already
        assert_eq!(hand_history(&mut ready, &key, "k11.9"), Hand::Given);
        // a place showing it later than a few minutes: asked afresh, not an old one
        if let Some(old) = Instant::now().checked_sub(HISTORY_FRESH + Duration::from_secs(1))
            && let Some(entry) = ready.get_mut(&key)
        {
            entry.1 = old;
            assert_eq!(hand_history(&mut ready, &key, "k3.9"), Hand::Missing);
        }
    }

    #[test]
    fn the_history_for_a_graph_is_its_numbers_at_most_one_a_minute() {
        let answer = json!([[
            { "entity_id": "sensor.power", "state": "100", "last_changed": "2026-12-10T10:00:05+00:00", "attributes": {} },
            { "state": "120", "last_changed": "2026-12-10T10:00:35.123456+00:00" },
            { "state": "unavailable", "last_changed": "2026-12-10T10:01:00+00:00" },
            { "state": "90", "last_changed": "2026-12-10T10:02:10+00:00" },
            { "state": "80", "last_changed": "not a time" }
        ]]);
        let points = per_minute(&history_points(&answer));
        assert_eq!(points.len(), 2, "two minutes with a number; no word, no broken time");
        assert_eq!(points[0].1, 110.0, "the minute's average");
        assert!(points[0].0 < points[1].0 && points[1].0 - points[0].0 == 120);
        // damaged answers: nothing, no panic
        for bad in [json!(null), json!([]), json!([{}]), json!([[1, "x", null]]), json!("text")] {
            assert!(history_points(&bad).is_empty());
        }
    }

    #[test]
    fn a_name_on_a_key_leaves_out_the_device_name_its_other_items_share() {
        let names: Vec<String> = [
            "HW-p1meter Power phase 1",
            "HW-p1meter Power phase 2",
            "HW-p1meter Energy import",
            "FRITZ!Box 7583 VDSL Download throughput",
            "FRITZ!Box 7583 VDSL External IP",
            "Gas meter Gas",
            "Kitchen",
            "Kitchen light",
            "",
        ]
        .map(String::from)
        .to_vec();
        let short = short_names(&names);
        assert_eq!(short[0], "Power phase 1", "the device's name, not the words only some share");
        assert_eq!(short[2], "Energy import");
        assert_eq!(short[3], "Download throughput", "all the words every item of the device has");
        assert_eq!(short[5], "Gas meter Gas", "the only one of its kind stays whole");
        assert_eq!(short[6], "Kitchen", "nothing would be left: whole");
        assert_eq!(short[7], "light");
        assert_eq!(short[8], "");
        assert_eq!(short.len(), names.len());
    }

    fn st(state: &str, attrs: Value) -> Value {
        json!({ "entity_id": "sensor.x", "state": state, "attributes": attrs })
    }

    fn w(action: &str, entity: &str) -> Watch {
        Watch { id: "k0.1".into(), action: action.into(), params: json!({ "entity": entity }).as_object().cloned().unwrap(), context: Map::new() }
    }

    #[test]
    fn states_as_people_read_them() {
        assert_eq!(state_text("nl", &st("200.0", json!({ "unit_of_measurement": "W" }))), "200 W");
        assert_eq!(state_text("nl", &st("21.46", json!({ "unit_of_measurement": "°C" }))), "21,5 °C");
        assert_eq!(state_text("en", &st("21.46", json!({ "unit_of_measurement": "°C" }))), "21.5 °C");
        assert_eq!(state_text("en", &st("3.14159", json!({}))), "3.14");
        assert_eq!(state_text("en", &st("2345.6", json!({ "unit_of_measurement": "kWh" }))), "2346 kWh");
        assert_eq!(state_text("nl", &st("on", json!({}))), "Aan");
        assert_eq!(state_text("nl", &st("unavailable", json!({}))), "Niet beschikbaar");
        assert_eq!(state_text("en", &st("partly_cloudy", json!({}))), "partly cloudy");
        assert_eq!(state_text("en", &st("unknown", json!({}))), "—");
        assert_eq!(number_text("en", -0.001), "0");
    }

    #[test]
    fn faces_of_the_actions() {
        let solar = st("200", json!({ "unit_of_measurement": "W" }));
        assert_eq!(face("nl", &w("state", "sensor.solar"), &solar, None), json!({ "text": "200 W" }));
        let battery = st("80", json!({ "unit_of_measurement": "%" }));
        assert_eq!(face("en", &w("state", "sensor.battery"), &battery, None)["level"], 0.8);
        let lamp = st("on", json!({ "brightness": 128 }));
        assert_eq!(face("nl", &w("toggle", "light.desk"), &lamp, None), json!({ "text": "Aan", "on": true, "level": 0.5 }));
        assert_eq!(face("en", &w("brightness", "light.desk"), &lamp, Some(70))["text"], "70%");
        let off = st("off", json!({}));
        assert_eq!(face("en", &w("brightness", "light.desk"), &off, None)["on"], false);
        assert_eq!(face("en", &w("toggle", "switch.x"), &st("unavailable", json!({})), None)["on"], false);
        // an attribute instead of the state
        let thermostat = st("heat", json!({ "current_temperature": 20.46, "hvac_modes": ["heat", "off"], "brightness": 128 }));
        let attr = |a: &str| {
            let mut x = w("state", "climate.living");
            x.params.insert("attribute".into(), json!(a));
            x
        };
        assert_eq!(face("nl", &attr("current_temperature"), &thermostat, None)["text"], "20,5");
        assert_eq!(face("nl", &attr("brightness"), &thermostat, None)["text"], "50%");
        assert_eq!(face("en", &attr("hvac_modes"), &thermostat, None)["text"], "heat, off");
        assert_eq!(face("en", &attr("missing"), &thermostat, None)["text"], "—");
        assert_eq!(face("en", &attr("state"), &thermostat, None)["text"], "heat");
        assert_eq!(attribute_name("current_temperature"), "Current temperature");
    }

    #[test]
    fn items_and_actions_are_checked() {
        assert!(valid_entity("sensor.solar_power"));
        assert!(!valid_entity("sensor"));
        assert!(!valid_entity("sensor./../x"));
        assert!(!valid_entity("Sensor.X"));
        assert_eq!(service_path("light.turn_on").unwrap(), "light/turn_on");
        assert!(service_path("light/turn_on").is_err());
        assert!(service_path("light.turn on").is_err());
        assert_eq!(activate_service("scene.movie"), "scene/turn_on");
        assert_eq!(activate_service("automation.lights"), "automation/trigger");
        assert!(in_list("switchables", "light.a") && !in_list("switchables", "sensor.a"));
        assert!(in_list("activatables", "script.go") && !in_list("lights", "switch.a"));
    }

    #[test]
    fn found_servers_and_long_lists() {
        let mut txt = Vec::new();
        for item in ["location_name=Thuis", "internal_url=http://192.168.1.10:8123", "base_url=http://homeassistant.local:8123"] {
            txt.push(item.len() as u8);
            txt.extend_from_slice(item.as_bytes());
        }
        let f = mdns::Found { name: "Thuis".into(), host: "ha.local.".into(), port: 8123, txt };
        assert_eq!(server_address(&f).0, "http://192.168.1.10:8123");
        let bare = mdns::Found { name: "HA".into(), host: "ha.local.".into(), port: 8123, txt: Vec::new() };
        assert_eq!(server_address(&bare), ("http://ha.local:8123".into(), "HA (http://ha.local:8123)".into()));
    }

    /// A lock and a cover are switched with their own services; a lock the other way
    /// round from how it is now (Home Assistant has no toggle for it).
    #[test]
    fn locks_and_covers_use_their_own_services() {
        assert_eq!(switch_service("lock.front", "", "locked"), "lock/unlock");
        assert_eq!(switch_service("lock.front", "", "unlocked"), "lock/lock");
        assert_eq!(switch_service("lock.front", "off", "locked"), "lock/unlock");
        assert_eq!(switch_service("cover.garage", "on", ""), "cover/open_cover");
        assert_eq!(switch_service("cover.garage", "", ""), "cover/toggle");
        assert_eq!(switch_service("light.kitchen", "", ""), "homeassistant/toggle");
        assert_eq!(switch_service("switch.x", "off", ""), "homeassistant/turn_off");
    }
}
