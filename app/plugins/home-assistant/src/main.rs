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
/// A list's message stays under CTnext's line limit (2 MB).
const MAX_LIST_BYTES: usize = 1900 * 1024;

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
            let s = lock(&sh);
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
                    let mut s = lock(&sh);
                    s.states.insert(key.clone(), v.clone());
                    let held = s.held.get(&key).filter(|(until, _)| Instant::now() < *until).map(|(_, b)| *b);
                    face(&language, w, &v, held)
                }
                // can't reach it: CTnext shows a sign, and the reason in the Inspector
                Err(e) => json!({ "problem": problem_text(&language, &e) }),
            };
            lock(&sh).shown.face(&w.id, f);
        }
    }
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
    items.sort_by_key(|i| i.1.to_lowercase());
    Ok(items)
}

/// The list as a message, kept under CTnext's line limit (the last entries go first).
fn list_message(id: &Value, items: Vec<(String, String, String)>) -> Value {
    let all = items.len();
    let mut items: Vec<Value> = items.into_iter().map(|(value, label, short)| json!({ "value": value, "label": label, "short": short })).collect();
    loop {
        let msg = json!({ "type": "choices", "id": id, "items": items });
        if msg.to_string().len() <= MAX_LIST_BYTES || items.is_empty() {
            if items.len() < all {
                io::log(format!("list cut to {} of {all} items (too long for one message)", items.len()));
            }
            return msg;
        }
        let keep = items.len() * 9 / 10;
        items.truncate(keep);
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
            Ok(items) => io::send(list_message(&id, items)),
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
        // a big home: the list stays under the line limit
        let many: Vec<(String, String, String)> =
            (0..20000).map(|i| (format!("sensor.s{i}"), format!("A long friendly name for sensor number {i} · sensor.s{i}"), format!("Sensor {i}"))).collect();
        let msg = list_message(&json!(1), many);
        assert!(msg.to_string().len() <= MAX_LIST_BYTES);
        assert!(msg["items"].as_array().unwrap().len() > 1000);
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
