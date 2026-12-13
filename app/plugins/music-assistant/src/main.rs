//! CTnext plug-in for Music Assistant: what plays (title, artist, cover, time in the
//! song) and playback and volume, on one or more Music Assistant servers, through their
//! HTTP API (`POST /api` with a long-lived token).
//!
//! It runs in CTnext's sandbox (network only) and speaks CTnext's plug-in protocol (see
//! plugins/README.md). Covers come as JPEG or PNG; they are made into small PNGs here.

use ctnext_plugin_kit::http::{self, Server};
use ctnext_plugin_kit::io::{self, Shown};
use ctnext_plugin_kit::{clock, mdns, number, param, picture};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const POLL: Duration = Duration::from_secs(1);
const STATUS_EVERY: Duration = Duration::from_secs(60);
/// After a change made here, what the server reports waits this long.
const HOLD: Duration = Duration::from_millis(2000);
/// A list of players read this recently is used for an action.
const FRESH: Duration = Duration::from_secs(3);
const QUEUE: usize = 256;
const MAX_LISTS: usize = 4;
const MAX_ANSWER: usize = 8 * 1024 * 1024;
/// Covers are sent this big (a 3 × 3 block is 270 pixels).
const COVER_SIDE: usize = 300;
/// Covers kept, per address.
const COVERS_KEPT: usize = 16;
/// A cover the server could not give (it answered, but not with a picture): asked again
/// after this.
const COVER_RETRY: Duration = Duration::from_secs(30);
/// A cover not fetched because the server did not answer at all (right after the Mac
/// woke the network is often not up yet): asked again soon, else the cover stayed away
/// for half a minute after waking.
const COVER_RETRY_UNREACHED: Duration = Duration::from_secs(3);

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

/// A player as far as the keys need it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Player {
    id: String,
    name: String,
    /// "playing", "paused", "idle"…
    state: String,
    available: bool,
    volume: Option<i64>,
    muted: bool,
    title: String,
    artist: String,
    album: String,
    image: String,
    /// Seconds into the song, now.
    elapsed: Option<f64>,
    duration: Option<f64>,
}

impl Player {
    fn playing(&self) -> bool {
        self.state == "playing"
    }
}

struct Shared {
    language: String,
    conns: HashMap<String, Conn>,
    watch: Vec<Watch>,
    shown: Shown,
    /// Per connection: when read, and the players.
    players: HashMap<String, (Instant, Vec<Value>)>,
    /// Set here: (until, volume, muted) per (connection, player).
    held: HashMap<(String, String), Held>,
    /// Covers read, by server and URL; one that failed: tried again after the time
    /// with it (see COVER_RETRY).
    covers: Vec<(String, Option<String>, Instant, Duration)>,
    found: Vec<mdns::Found>,
    /// What CTnext's "Pause and resume" paused: (the page's settings then, the player).
    hushed: Vec<(Map<String, Value>, String)>,
}

/// A change made here: until when it counts, and the volume or mute it set.
type Held = (Instant, Option<i64>, Option<bool>);

type Sh = Arc<Mutex<Shared>>;

fn lock(s: &Sh) -> MutexGuard<'_, Shared> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

fn tr(language: &str, en: &'static str) -> &'static str {
    let german = match en {
        "Nothing playing" => "Es läuft nichts",
        "Muted" => "Stumm",
        "Not muted" => "Nicht stumm",
        "Off" => "Aus",
        "No answer" => "Keine Antwort",
        "Token not accepted" => "Token nicht akzeptiert",
        "Unexpected answer from the server" => "Unerwartete Antwort vom Server",
        "No token: add it in Plug-ins" => "Kein Token: trage es unter Plug-ins ein",
        "Add a Music Assistant server in Plug-ins" => "Füge unter Plug-ins einen Music Assistant-Server hinzu",
        "That server is gone: choose another" => "Diesen Server gibt es nicht mehr: wähle einen anderen",
        "Choose a player (on the page or in Plug-ins)" => "Wähle einen Player (bei der Seite oder unter Plug-ins)",
        "Player not found" => "Player nicht gefunden",
        "players" => "Player",
        "player" => "Player",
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
        "Nothing playing" => "Er speelt niets",
        "Muted" => "Gedempt",
        "Not muted" => "Niet gedempt",
        "Off" => "Uit",
        "No answer" => "Geen antwoord",
        "Token not accepted" => "Sleutel niet geaccepteerd",
        "Unexpected answer from the server" => "Onverwacht antwoord van de server",
        "No token: add it in Plug-ins" => "Geen sleutel: vul hem in bij Plug-ins",
        "Add a Music Assistant server in Plug-ins" => "Voeg een Music Assistant-server toe bij Plug-ins",
        "That server is gone: choose another" => "Die server bestaat niet meer: kies een andere",
        "Choose a player (on the page or in Plug-ins)" => "Kies een speler (bij de pagina of in Plug-ins)",
        "Player not found" => "Speler niet gevonden",
        "players" => "spelers",
        "player" => "speler",
        "Too many actions at once: one was skipped" => "Te veel acties tegelijk: er is er een overgeslagen",
        _ => en,
    }
}

// ---- servers ----

fn conn_of(sh: &Sh, params: &Map<String, Value>, context: &Map<String, Value>) -> Result<(String, Server, String), String> {
    let s = lock(sh);
    let id = Some(param(params, "connection")).filter(|c| !c.is_empty()).unwrap_or_else(|| param(context, "connection"));
    if id.is_empty() {
        return Err(tr(&s.language, "Add a Music Assistant server in Plug-ins").into());
    }
    let c = s.conns.get(&id).ok_or_else(|| tr(&s.language, "That server is gone: choose another").to_string())?;
    let server = c.server.clone().map_err(|e| format!("{}: {e}", c.name))?;
    if c.token.trim().is_empty() {
        return Err(format!("{}: {}", c.name, tr(&s.language, "No token: add it in Plug-ins")));
    }
    Ok((id, server, c.token.trim().to_string()))
}

static NEXT_MESSAGE: AtomicU64 = AtomicU64::new(1);

/// One command through Music Assistant's HTTP API; its result.
fn command(language: &str, server: &Server, token: &str, cmd: &str, args: Value) -> Result<Value, String> {
    let id = NEXT_MESSAGE.fetch_add(1, Ordering::Relaxed).to_string();
    let body = json!({ "message_id": id, "command": cmd, "args": args }).to_string();
    let a = http::request(server, "POST", "/api", Some(token), Some(&body), MAX_ANSWER)?;
    // an answer that can't be read is no success (an error page can be anything)
    let v = match a.json() {
        Ok(v) => v,
        Err(e) if (200..300).contains(&a.status) => return Err(e),
        Err(_) => Value::Null,
    };
    let said = || {
        ["details", "error", "message"]
            .iter()
            .find_map(|k| v.get(*k).and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_string))
            .unwrap_or_else(|| a.text().chars().take(120).collect())
    };
    match a.status {
        401 | 403 => return Err(tr(language, "Token not accepted").into()),
        200..=299 => {}
        s => return Err(format!("HTTP {s}: {}", said())),
    }
    if v.get("error_code").is_some_and(|e| !e.is_null()) {
        return Err(said());
    }
    // the result, whether wrapped ({"message_id", "result"}) or not
    match v {
        Value::Object(ref m) if m.contains_key("result") => Ok(m["result"].clone()),
        other => Ok(other),
    }
}

fn now_unix() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// A player from what the server says (field names of several versions).
fn read_player(v: &Value, now: f64) -> Option<Player> {
    let id = v["player_id"].as_str()?.to_string();
    let text = |x: &Value| x.as_str().unwrap_or("").to_string();
    let name = [&v["display_name"], &v["name"]].iter().map(|x| text(x)).find(|n| !n.is_empty()).unwrap_or_else(|| id.clone());
    let state = [&v["playback_state"], &v["state"]].iter().map(|x| text(x)).find(|s| !s.is_empty()).unwrap_or_default();
    let m = &v["current_media"];
    let artist = [&m["artist"], &m["artist_str"]].iter().map(|x| text(x)).find(|a| !a.is_empty()).unwrap_or_default();
    let duration = m["duration"].as_f64().filter(|d| d.is_finite() && *d > 0.0);
    // where the song is: the time read, plus the time since then while it plays
    let (at, updated) = if m["elapsed_time"].is_number() {
        (&m["elapsed_time"], &m["elapsed_time_last_updated"])
    } else {
        (&v["elapsed_time"], &v["elapsed_time_last_updated"])
    };
    let elapsed = at.as_f64().filter(|e| e.is_finite()).map(|e| {
        let since = updated.as_f64().filter(|u| u.is_finite() && *u > 0.0 && state == "playing").map(|u| (now - u).max(0.0)).unwrap_or(0.0);
        let e = (e + since).max(0.0);
        duration.map(|d| e.min(d)).unwrap_or(e)
    });
    Some(Player {
        id,
        name,
        state,
        available: v["available"].as_bool().unwrap_or(true),
        volume: v["volume_level"].as_f64().filter(|x| x.is_finite()).map(|x| x.round().clamp(0.0, 100.0) as i64),
        muted: v["volume_muted"].as_bool().unwrap_or(false),
        title: text(&m["title"]),
        artist,
        album: text(&m["album"]),
        image: text(&m["image_url"]),
        elapsed,
        duration,
    })
}

/// The players of a server (fresh enough, else read now).
fn players(sh: &Sh, conn: &str, server: &Server, token: &str, max_age: Duration) -> Result<Vec<Value>, String> {
    if let Some((at, list)) = lock(sh).players.get(conn)
        && at.elapsed() < max_age
    {
        return Ok(list.clone());
    }
    let language = lock(sh).language.clone();
    let list = command(&language, server, token, "players/all", json!({}))?;
    let list: Vec<Value> = list.as_array().cloned().ok_or_else(|| tr(&language, "Unexpected answer from the server").to_string())?;
    lock(sh).players.insert(conn.to_string(), (Instant::now(), list.clone()));
    Ok(list)
}

/// The player for an action or key: its own choice, else the page's, else the only one.
fn player_of(sh: &Sh, list: &[Value], params: &Map<String, Value>, context: &Map<String, Value>) -> Result<Player, String> {
    let language = lock(sh).language.clone();
    let now = now_unix();
    let all: Vec<Player> = list.iter().filter_map(|v| read_player(v, now)).collect();
    let wanted = Some(param(params, "player")).filter(|p| !p.is_empty()).unwrap_or_else(|| param(context, "player"));
    if wanted.is_empty() {
        return match all.as_slice() {
            [only] => Ok(only.clone()),
            _ => Err(tr(&language, "Choose a player (on the page or in Plug-ins)").into()),
        };
    }
    all.into_iter().find(|p| p.id == wanted).ok_or_else(|| tr(&language, "Player not found").into())
}

// ---- what a key shows ----

/// "Title\nArtist" (or album); nothing playing: says so.
fn now_playing(language: &str, p: &Player) -> String {
    let second = if p.artist.is_empty() { &p.album } else { &p.artist };
    match (p.title.is_empty(), second.is_empty()) {
        (true, _) => tr(language, "Nothing playing").into(),
        (false, true) => p.title.clone(),
        (false, false) => format!("{}\n{second}", p.title),
    }
}

/// "1:23 / 3:45", "1:23" or "-2:22".
fn time_text(p: &Player, format: &str) -> String {
    let Some(e) = p.elapsed else { return String::new() };
    match (format, p.duration) {
        ("elapsed", _) | (_, None) => clock(e),
        ("remaining", Some(d)) => format!("-{}", clock(d - e)),
        (_, Some(d)) => format!("{} / {}", clock(e), clock(d)),
    }
}

fn progress(p: &Player) -> Option<f64> {
    Some((p.elapsed? / p.duration?).clamp(0.0, 1.0))
}

fn face(language: &str, w: &Watch, p: &Player) -> Value {
    if !p.available {
        return json!({ "text": tr(language, "Off"), "on": false });
    }
    let bar = param(&w.params, "bar") != "off";
    let mut f = match w.action.as_str() {
        "now_playing" => json!({ "text": now_playing(language, p), "on": p.playing() }),
        "cover" => {
            let text = match param(&w.params, "text").as_str() {
                "none" => String::new(),
                "title" => p.title.clone(),
                _ => time_text(p, "both"),
            };
            json!({ "text": text, "on": p.playing() })
        }
        "time" => json!({ "text": time_text(p, &param(&w.params, "format")), "on": p.playing() }),
        "playback" => {
            // the song's title only when asked; the symbol says what a press does
            let text = if param(&w.params, "text") == "title" { p.title.clone() } else { String::new() };
            match param(&w.params, "command").as_str() {
                "play_pause" | "" => json!({ "text": text, "on": p.playing(),
                    "icon": if p.playing() { "tabler:player-pause" } else { "tabler:player-play" } }),
                _ => json!({ "text": text }),
            }
        }
        "volume" => match p.volume {
            Some(v) => json!({ "text": v.to_string(), "level": v as f64 / 100.0, "on": !p.muted }),
            None => json!({}),
        },
        "mute" => json!({ "text": tr(language, if p.muted { "Muted" } else { "Not muted" }), "on": p.muted }),
        _ => json!({}),
    };
    if bar
        && matches!(w.action.as_str(), "cover" | "time")
        && let Some(l) = progress(p)
    {
        f["level"] = json!(l);
    }
    f
}

/// Where to fetch a cover, and whether the token may go along (only to the server itself).
fn cover_request(server: &Server, url: &str) -> Option<(Server, String, bool)> {
    let url = url.trim();
    if url.is_empty() {
        return None;
    }
    let with_size = |path: String| if path.contains("imageproxy") && !path.contains("size=") { format!("{path}&size={COVER_SIDE}") } else { path };
    if url.starts_with('/') {
        return Some((server.clone(), with_size(url.to_string()), true));
    }
    if let Some(rest) = url.strip_prefix("http://") {
        let (hostport, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let there = Server::parse(hostport, 80).ok()?;
        let ours = there.host == server.host && there.port == server.port && !server.tls;
        let path = if path.is_empty() { "/".to_string() } else { path.to_string() };
        return Some((there, if ours { with_size(format!("{}{path}", server.base)) } else { path }, ours));
    }
    // https (a streaming service's picture): through the server's image proxy
    Some((server.clone(), format!("/imageproxy?path={}&size={COVER_SIDE}", http::escape(url)), true))
}

/// The cover as CTnext takes it (kept, so each is read once).
fn cover(sh: &Sh, server: &Server, token: &str, url: &str) -> Option<String> {
    // two servers can have the same (relative) URL for different pictures
    let key = format!("{}:{}{}\n{url}", server.host, server.port, server.base);
    {
        let mut s = lock(sh);
        s.covers.retain(|(_, c, at, retry)| c.is_some() || at.elapsed() < *retry);
        if let Some((_, c, _, _)) = s.covers.iter().find(|(k, _, _, _)| *k == key) {
            return c.clone();
        }
    }
    // (the error, and whether the server answered)
    let made = (|| {
        let (there, path, ours) = cover_request(server, url).ok_or(("no address".to_string(), true))?;
        // the path as the server wants it: without its own base again
        let there = if ours { Server { base: String::new(), ..there } } else { there };
        let a = http::request(&there, "GET", &path, ours.then_some(token), None, 10 * 1024 * 1024).map_err(|e| (e, false))?;
        if a.status != 200 {
            return Err((format!("HTTP {}", a.status), true));
        }
        picture::for_ctnext(&a.body, COVER_SIDE).map_err(|e| (e, true))
    })();
    let (made, retry) = match made {
        Ok(png) => (Some(png), COVER_RETRY),
        Err((e, answered)) => {
            io::log(format!("cover {url}: {e}"));
            (None, if answered { COVER_RETRY } else { COVER_RETRY_UNREACHED })
        }
    };
    let mut s = lock(sh);
    s.covers.push((key, made.clone(), Instant::now(), retry));
    if s.covers.len() > COVERS_KEPT {
        s.covers.remove(0);
    }
    made
}

/// Why it can't reach the server, as people read it.
fn problem_text(language: &str, e: &str) -> String {
    let lower = e.to_lowercase();
    if lower.contains("refused") || lower.contains("timed out") || lower.contains("no address") || lower.contains("unreachable") {
        format!("{}: {e}", tr(language, "No answer"))
    } else {
        e.to_string()
    }
}

/// Reads the players the keys show (each server once) and sends what changed.
fn poller(sh: Sh, poke: Receiver<()>) {
    loop {
        let _ = poke.recv_timeout(POLL);
        while poke.try_recv().is_ok() {}
        let (watch, language) = {
            let s = lock(&sh);
            (s.watch.clone(), s.language.clone())
        };
        let mut read: HashMap<String, Result<Vec<Value>, String>> = HashMap::new();
        for w in &watch {
            let result = (|| -> Result<(Player, Server, String), String> {
                let (conn, server, token) = conn_of(&sh, &w.params, &w.context)?;
                let list = match read.get(&conn) {
                    Some(r) => r.clone()?,
                    None => {
                        let r = players(&sh, &conn, &server, &token, Duration::ZERO);
                        read.insert(conn.clone(), r.clone());
                        r?
                    }
                };
                let mut p = player_of(&sh, &list, &w.params, &w.context)?;
                // a change made here counts for a moment
                if let Some((until, vol, muted)) = lock(&sh).held.get(&(conn, p.id.clone()))
                    && Instant::now() < *until
                {
                    if let Some(v) = vol {
                        p.volume = Some(*v);
                    }
                    if let Some(m) = muted {
                        p.muted = *m;
                    }
                }
                Ok((p, server, token))
            })();
            match result {
                Ok((p, server, token)) => {
                    let f = face(&language, w, &p);
                    lock(&sh).shown.face(&w.id, f);
                    if w.action == "cover" {
                        let key = if p.available { p.image.clone() } else { String::new() };
                        if !lock(&sh).shown.has_image(&w.id, &key) {
                            let png = if key.is_empty() { None } else { cover(&sh, &server, &token, &key) };
                            match png {
                                Some(png) => lock(&sh).shown.image(&w.id, &key, || Some(png)),
                                // can't be read now: none for the moment, tried again later
                                None => lock(&sh).shown.image(&w.id, "", || None),
                            }
                        }
                    }
                }
                Err(e) => {
                    // can't reach it: CTnext shows a sign, and the reason in the Inspector
                    lock(&sh).shown.face(&w.id, json!({ "problem": problem_text(&language, &e) }));
                }
            }
        }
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

/// The actions, one at a time in the order they came; volume turns that came in together
/// count as one change.
fn worker(sh: Sh, rx: Receiver<Job>, poke: Sender<()>) {
    while let Ok(first) = rx.recv() {
        let mut jobs = vec![first];
        jobs.extend(rx.try_iter());
        let mut i = 0;
        while i < jobs.len() {
            let mut steps = number(&jobs[i].params, "step", 2);
            let mut j = i + 1;
            while jobs[i].action == "volume"
                && j < jobs.len()
                && jobs[j].action == "volume"
                && jobs[j].params == jobs[i].params
                && jobs[j].context == jobs[i].context
            {
                steps += number(&jobs[j].params, "step", 2);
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

/// The player command for a playback choice.
fn playback_command(what: &str) -> &'static str {
    match what {
        "play" => "players/cmd/play",
        "pause" => "players/cmd/pause",
        "stop" => "players/cmd/stop",
        "next" => "players/cmd/next",
        "previous" => "players/cmd/previous",
        _ => "players/cmd/play_pause",
    }
}

/// The job of a "Pause and resume" request (no action of the plug-in has this id).
const HUSH: &str = "\u{0}hush";

/// "Pause and resume": pauses the page's player when it plays and remembers it, or plays
/// again the ones paused (with the server they were on).
fn hush(sh: &Sh, job: &Job) -> Result<(), String> {
    let language = lock(sh).language.clone();
    if job.params.get("on").and_then(Value::as_bool) == Some(true) {
        let (conn, server, token) = conn_of(sh, &Map::new(), &job.context)?;
        // what plays right now, not what was read a while ago
        let list = players(sh, &conn, &server, &token, Duration::ZERO)?;
        let p = player_of(sh, &list, &Map::new(), &job.context)?;
        if p.playing() {
            command(&language, &server, &token, "players/cmd/pause", json!({ "player_id": p.id }))?;
            lock(sh).hushed.push((job.context.clone(), p.id));
        }
        return Ok(());
    }
    let paused = std::mem::take(&mut lock(sh).hushed);
    for (context, id) in paused {
        let (_, server, token) = conn_of(sh, &Map::new(), &context)?;
        command(&language, &server, &token, "players/cmd/play", json!({ "player_id": id }))?;
    }
    Ok(())
}

fn run(sh: &Sh, job: &Job, steps: i64) -> Result<(), String> {
    if job.action == HUSH {
        return hush(sh, job);
    }
    let language = lock(sh).language.clone();
    let (conn, server, token) = conn_of(sh, &job.params, &job.context)?;
    let list = players(sh, &conn, &server, &token, FRESH)?;
    let p = player_of(sh, &list, &job.params, &job.context)?;
    let key = (conn.clone(), p.id.clone());
    let cmd = |c: &str, args: Value| command(&language, &server, &token, c, args).map(|_| ());
    let held = lock(sh).held.get(&key).filter(|(u, _, _)| Instant::now() < *u).cloned();
    let result = match job.action.as_str() {
        "playback" => {
            // for finding double taps: what was sent, and the state the server reported just before
            let c = playback_command(&param(&job.params, "command"));
            io::log(format!("{}: {c} (the server said: {})", p.name, p.state));
            cmd(c, json!({ "player_id": p.id }))
        }
        "now_playing" | "cover" | "time" => cmd("players/cmd/play_pause", json!({ "player_id": p.id })),
        "volume" => {
            let now = held.and_then(|h| h.1).or(p.volume).unwrap_or(0);
            let level = (now + steps).clamp(0, 100);
            lock(sh).held.insert(key.clone(), (Instant::now() + HOLD, Some(level), None));
            cmd("players/cmd/volume_set", json!({ "player_id": p.id, "volume_level": level }))
        }
        "mute" => {
            let muted_now = held.and_then(|h| h.2).unwrap_or(p.muted);
            let muted = match param(&job.params, "mode").as_str() {
                "on" => true,
                "off" => false,
                _ => !muted_now,
            };
            lock(sh).held.insert(key.clone(), (Instant::now() + HOLD, None, Some(muted)));
            cmd("players/cmd/volume_mute", json!({ "player_id": p.id, "muted": muted }))
        }
        other => Err(format!("unknown action {other}")),
    };
    if result.is_err() {
        lock(sh).held.remove(&key);
    }
    // the next read shows what happened
    lock(sh).players.remove(&conn);
    result
}

// ---- lists ----

fn server_address(f: &mdns::Found) -> (String, String) {
    let base = mdns::txt_value(&f.txt, "base_url").filter(|u| u.starts_with("http://"));
    let address = base.unwrap_or_else(|| format!("http://{}:{}", f.host.trim_end_matches('.'), f.port));
    (address.clone(), format!("{} ({address})", f.name))
}

fn choices(sh: &Sh, list: &str, context: &Map<String, Value>) -> Result<Vec<(String, String, String)>, String> {
    match list {
        "servers" => {
            for _ in 0..30 {
                if !lock(sh).found.is_empty() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Ok(lock(sh)
                .found
                .iter()
                .map(|f| {
                    let (a, l) = server_address(f);
                    (a, l.clone(), l)
                })
                .collect())
        }
        "players" => {
            let (conn, server, token) = conn_of(sh, &Map::new(), context)?;
            let now = now_unix();
            let mut items: Vec<(String, String, String)> =
                players(sh, &conn, &server, &token, FRESH)?.iter().filter_map(|v| read_player(v, now)).map(|p| (p.id, p.name.clone(), p.name)).collect();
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
            Ok(items) => io::send(io::choices_message(&id, items.into_iter().take(1000).collect())),
            Err(e) => io::send(json!({ "type": "choices", "id": id, "error": e })),
        }
        busy.fetch_sub(1, Ordering::SeqCst);
    });
}

// ---- servers' status ----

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
                let list = command(&language, &server, token.trim(), "players/all", json!({}))?;
                list.as_array().map(Vec::len).ok_or_else(|| tr(&language, "Unexpected answer from the server").to_string())
            })();
            match result {
                Ok(n) => io::status(&id, true, format!("{n} {}", tr(&language, if n == 1 { "player" } else { "players" }))),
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
        conns.insert(
            id,
            Conn {
                name: c["name"].as_str().unwrap_or("").to_string(),
                server: Server::parse(c["values"]["address"].as_str().unwrap_or(""), 8095),
                token: c["values"]["token"].as_str().unwrap_or("").to_string(),
            },
        );
    }
    let mut s = lock(sh);
    s.conns = conns;
    s.players.clear();
    s.covers.clear();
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
        players: HashMap::new(),
        held: HashMap::new(),
        covers: Vec::new(),
        found: Vec::new(),
        hushed: Vec::new(),
    }));
    let (poke_tx, poke_rx) = mpsc::channel();
    let (status_tx, status_rx) = mpsc::channel();
    let (queue, incoming) = mpsc::sync_channel(QUEUE);
    {
        let sh = sh.clone();
        std::thread::spawn(move || mdns::browse("_mass._tcp", move |list| lock(&sh).found = list));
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
        // CTnext's "Pause and resume" (in line with the actions, see `hush`)
        "hush" => {
            let mut params = Map::new();
            params.insert("on".into(), json!(msg["on"].as_bool().unwrap_or(false)));
            let job = Job { action: HUSH.into(), params, context: msg["context"].as_object().cloned().unwrap_or_default() };
            let _ = queue.try_send(job);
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

    fn playing(now: f64) -> Value {
        json!({ "player_id": "media_player.theatre", "display_name": "Theatre", "playback_state": "playing", "available": true,
            "volume_level": 35, "volume_muted": false,
            "elapsed_time": 60.0, "elapsed_time_last_updated": now - 23.0,
            "current_media": { "title": "Song", "artist": "Band", "album": "Album", "image_url": "http://ma.local:8095/imageproxy?path=x", "duration": 225.0 } })
    }

    #[test]
    fn players_of_several_versions() {
        let now = 1_000_000.0;
        let p = read_player(&playing(now), now).unwrap();
        assert_eq!((p.name.as_str(), p.state.as_str(), p.volume, p.title.as_str()), ("Theatre", "playing", Some(35), "Song"));
        assert_eq!(p.elapsed, Some(83.0), "the time read plus the time since");
        // an older one: "name" and "state", and the time in current_media; paused: no running on
        let old = json!({ "player_id": "p2", "name": "Kitchen", "state": "paused",
            "current_media": { "title": "T", "elapsed_time": 10.0, "elapsed_time_last_updated": now - 50.0, "duration": 100.0 } });
        let p = read_player(&old, now).unwrap();
        assert_eq!((p.name.as_str(), p.state.as_str(), p.elapsed), ("Kitchen", "paused", Some(10.0)));
        assert!(read_player(&json!({ "name": "no id" }), now).is_none());
    }

    #[test]
    fn faces_of_the_actions() {
        let now = 1_000_000.0;
        let p = read_player(&playing(now), now).unwrap();
        assert_eq!(face("nl", &w("now_playing", json!({})), &p), json!({ "text": "Song\nBand", "on": true }));
        assert_eq!(face("en", &w("time", json!({})), &p)["text"], "1:23 / 3:45");
        assert_eq!(face("en", &w("time", json!({ "format": "remaining" })), &p)["text"], "-2:22");
        let cover = face("en", &w("cover", json!({})), &p);
        assert_eq!(cover["text"], "1:23 / 3:45");
        assert!((cover["level"].as_f64().unwrap() - 83.0 / 225.0).abs() < 1e-9);
        assert!(face("en", &w("cover", json!({ "bar": "off", "text": "none" })), &p).get("level").is_none());
        assert_eq!(face("en", &w("volume", json!({})), &p), json!({ "text": "35", "level": 0.35, "on": true }));
        let idle = Player { available: true, ..Default::default() };
        assert_eq!(face("nl", &w("now_playing", json!({})), &idle)["text"], "Er speelt niets");
        // play/pause: the symbol says what a press does; the title only when asked
        let pp = w("playback", json!({ "command": "play_pause" }));
        assert_eq!(face("nl", &pp, &p), json!({ "text": "", "on": true, "icon": "tabler:player-pause" }));
        assert_eq!(face("nl", &pp, &idle)["icon"], "tabler:player-play");
        assert_eq!(face("nl", &w("playback", json!({ "command": "play_pause", "text": "title" })), &p)["text"], "Song");
        assert_eq!(face("nl", &w("mute", json!({})), &Player { available: false, ..Default::default() })["text"], "Uit");
    }

    /// A server on this Mac that gives one answer to each request.
    fn answering(answer: &'static str) -> Server {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut c in l.incoming().flatten().take(4) {
                let mut buf = [0u8; 4096];
                let _ = c.read(&mut buf);
                let _ = c.write_all(answer.as_bytes());
            }
        });
        Server::parse(&format!("http://127.0.0.1:{port}"), 8095).unwrap()
    }

    /// Status 200 with JSON broken off is no success, and a list must be a list.
    #[test]
    fn an_unreadable_answer_is_an_error() {
        let broken = answering("HTTP/1.1 200 OK\r\nContent-Length: 14\r\n\r\n{\"result\": [1,");
        assert!(command("en", &broken, "t", "players/all", json!({})).is_err());
        let fine = answering("HTTP/1.1 200 OK\r\nContent-Length: 13\r\n\r\n{\"result\":[]}");
        assert_eq!(command("en", &fine, "t", "players/all", json!({})).unwrap(), json!([]));
        let sh: Sh = Arc::new(Mutex::new(Shared {
            language: "en".into(),
            conns: HashMap::new(),
            watch: Vec::new(),
            shown: Shown::default(),
            players: HashMap::new(),
            held: HashMap::new(),
            covers: Vec::new(),
            found: Vec::new(),
            hushed: Vec::new(),
        }));
        let not_a_list = answering("HTTP/1.1 200 OK\r\nContent-Length: 13\r\n\r\n{\"result\":{}}");
        assert!(players(&sh, "c1", &not_a_list, "t", Duration::ZERO).is_err());
    }

    /// A cover the server did not answer for (no network yet after waking) is asked
    /// again sooner than one the server answered without a picture.
    #[test]
    fn a_cover_not_reached_is_tried_again_sooner_than_one_refused() {
        let sh: Sh = Arc::new(Mutex::new(Shared {
            language: "en".into(),
            conns: HashMap::new(),
            watch: Vec::new(),
            shown: Shown::default(),
            players: HashMap::new(),
            held: HashMap::new(),
            covers: Vec::new(),
            found: Vec::new(),
            hushed: Vec::new(),
        }));
        let refused = answering("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
        assert_eq!(cover(&sh, &refused, "t", "/imageproxy?path=a"), None);
        // a port nobody listens on
        let closed = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let unreached = Server::parse(&format!("http://127.0.0.1:{closed}"), 8095).unwrap();
        assert_eq!(cover(&sh, &unreached, "t", "/imageproxy?path=a"), None);
        let s = lock(&sh);
        let retry = |server: &Server| s.covers.iter().find(|(k, ..)| k.contains(&format!(":{}", server.port))).map(|(.., r)| *r).unwrap();
        assert!(retry(&unreached) < retry(&refused));
    }

    #[test]
    fn covers_go_to_the_right_place() {
        let ma = Server::parse("http://ma.local:8095", 8095).unwrap();
        // its own image proxy: with the token, and a size
        let (s, path, token) = cover_request(&ma, "http://ma.local:8095/imageproxy?path=abc&provider=x").unwrap();
        assert_eq!((s.host.as_str(), s.port, path.as_str(), token), ("ma.local", 8095, "/imageproxy?path=abc&provider=x&size=300", true));
        // another server: never the token
        let (s, path, token) = cover_request(&ma, "http://cdn.example:80/a.jpg").unwrap();
        assert_eq!((s.host.as_str(), path.as_str(), token), ("cdn.example", "/a.jpg", false));
        // https (no TLS here): through the server's image proxy
        let (s, path, _) = cover_request(&ma, "https://i.scdn.co/image/ab67").unwrap();
        assert_eq!(s.host, "ma.local");
        assert_eq!(path, "/imageproxy?path=https%3A%2F%2Fi.scdn.co%2Fimage%2Fab67&size=300");
        assert!(cover_request(&ma, "").is_none());
    }

    #[test]
    fn commands_and_found_servers() {
        assert_eq!(playback_command("next"), "players/cmd/next");
        assert_eq!(playback_command("anything"), "players/cmd/play_pause");
        let f = mdns::Found { name: "Music Assistant".into(), host: "ma.local.".into(), port: 8095, txt: Vec::new() };
        assert_eq!(server_address(&f).0, "http://ma.local:8095");
    }
}
