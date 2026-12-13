//! Plug-ins: small programs that add actions to CTnext (the first: Bang & Olufsen).
//!
//! A plug-in is a folder with `plugin.json` (what it is, what it may do, its actions)
//! and its program. CTnext starts the program when it is needed and talks with it
//! through one JSON message per line (see plugins/README.md).
//!
//! Safety:
//! - every plug-in runs as its own program inside a macOS sandbox: it cannot read your
//!   files, cannot start other programs, cannot press keys or move the mouse, cannot
//!   control other apps; it can only write in its own data folder, and reach the
//!   network when it asked for that permission;
//! - a plug-in you add yourself only runs after you allowed it, having seen what it
//!   may do; when its files change afterwards, it has to be allowed again;
//! - the messages are limited in size and number, and all a plug-in can do in CTnext
//!   is answer: show a short text on a key, give a list to choose from, report a problem.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

mod process;
pub use process::*;
mod files;
pub use files::*;
#[cfg(test)]
mod tests;

/// The protocol version CTnext speaks.
pub const PROTOCOL: u32 = 1;
/// The longest message line a plug-in may send (a picture, or a list of all items of a
/// big Home Assistant, fits).
const MAX_LINE: usize = 2 * 1024 * 1024;
/// Pictures a plug-in may send per second, and how big (pixels per side).
const MAX_IMAGES: u32 = 10;
const MAX_IMAGE_SIDE: u32 = 1024;
/// Messages per second a plug-in may send; more are left out.
const MAX_RATE: u32 = 100;
/// A plug-in sending this many per second is stopped.
const KILL_RATE: u32 = 2000;
/// Lists kept per plug-in (the least recently asked go first), and questions waiting
/// for an answer.
const MAX_LISTS: usize = 40;
const MAX_WAITING: usize = 64;
/// Lines kept in a plug-in's log.
const MAX_LOG: usize = 200;
/// A plug-in nobody needs is stopped after this.
const IDLE: Duration = Duration::from_secs(300);
/// Lists to choose from are asked again after this.
const CHOICES_FRESH: Duration = Duration::from_secs(20);
/// Entries taken from a list a plug-in gives (a Home Assistant can have thousands).
const MAX_CHOICES: usize = 5000;
/// Values from before in one face message (a day at one a minute, and some).
const MAX_HISTORY: usize = 3000;
/// After this many crashes in five minutes, a plug-in is not started again.
const MAX_CRASHES: usize = 5;
const MAX_PLUGINS: usize = 32;
/// Messages waiting to go to a plug-in. When it doesn't read them, more are refused.
const QUEUE: usize = 256;
/// Actions and questions kept while a plug-in starts; more are refused.
const PENDING: usize = 32;
/// A plug-in that leaves its queue full this long is stopped.
const STUCK: Duration = Duration::from_secs(5);
/// How often the files of a running added plug-in are checked again.
const RECHECK: Duration = Duration::from_secs(30);
/// What a plug-in folder may hold. A folder over these is refused, not partly checked.
const MAX_FILES: usize = 2000;
const MAX_BYTES: u64 = 300_000_000;
const MAX_DEPTH: usize = 6;

// ---- what a plug-in says about itself ----

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Default)]
pub struct Choice {
    pub value: String,
    pub label: String,
    /// A shorter name for on a key (when chosen, the key gets it as its name).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub short: String,
}

impl Choice {
    /// The name for on a key.
    pub fn key_name(&self) -> &str {
        if self.short.is_empty() { &self.label } else { &self.short }
    }
}

/// A setting of an action, or of a page ("page_settings").
#[derive(Clone, Debug, Deserialize, Serialize, Default)]
pub struct Param {
    pub id: String,
    pub name: String,
    /// "choice", "number" or "text".
    #[serde(rename = "type", default = "choice")]
    pub kind: String,
    /// A list the plug-in gives when asked ("devices", "sources"…).
    #[serde(default)]
    pub choices: String,
    /// A fixed list.
    #[serde(default)]
    pub options: Vec<Choice>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub default: String,
}

fn choice() -> String {
    "choice".into()
}

#[derive(Clone, Debug, Deserialize, Serialize, Default)]
pub struct ActionSpec {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub params: Vec<Param>,
    /// It shows something on its key (a value, on/off).
    #[serde(default)]
    pub shows: bool,
    /// It shows a picture (a cover) instead of the key's icon.
    #[serde(default)]
    pub picture: bool,
    /// It only shows something: a press does nothing (and is not sent to the plug-in).
    #[serde(default)]
    pub shows_only: bool,
}

/// What one connection of a plug-in has: e.g. "Server" with an address and a token.
#[derive(Clone, Debug, Deserialize, Serialize, Default)]
pub struct ConnSpec {
    /// What one is called ("Server").
    pub name: String,
    /// Its fields: "text", "number", "choice", or "secret" (kept in the keychain).
    pub fields: Vec<Param>,
}

/// The list of a plug-in's connections, given by CTnext itself (for a page setting or
/// an action's own choice).
pub const CONNECTIONS_LIST: &str = "@connections";

#[derive(Clone, Debug, Deserialize, Serialize, Default)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    /// The program, in the plug-in's folder.
    pub program: String,
    pub protocol: u32,
    /// What it may do beyond the minimum: "network", "buzz", "background".
    #[serde(default)]
    pub permissions: Vec<String>,
    /// Settings per page (and a default for all pages), e.g. which device.
    #[serde(default)]
    pub page_settings: Vec<Param>,
    /// Servers or accounts it talks to, set up in the Plug-ins window (address, token…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connections: Option<ConnSpec>,
    #[serde(default)]
    pub actions: Vec<ActionSpec>,
    /// Takes part in "Pause and resume": gets `{"type":"hush","on":true}` to pause what
    /// plays and remember it, and `"on":false` to play that again.
    #[serde(default)]
    pub pauses: bool,
    /// language -> English text -> translation
    #[serde(default)]
    pub translations: BTreeMap<String, BTreeMap<String, String>>,
}

/// Permissions a plug-in can ask for.
pub const PERMISSIONS: &[&str] = &["network", "buzz", "background"];
/// The least time between two buzzes of one plug-in; one sooner is left out.
const BUZZ_EVERY: Duration = Duration::from_secs(2);

impl Manifest {
    /// A text of the plug-in in CTnext's language.
    pub fn tr<'a>(&'a self, s: &'a str) -> &'a str {
        self.translations.get(crate::i18n::code()).and_then(|t| t.get(s)).map(String::as_str).unwrap_or(s)
    }

    pub fn action(&self, id: &str) -> Option<&ActionSpec> {
        self.actions.iter().find(|a| a.id == id)
    }

    pub fn network(&self) -> bool {
        self.permissions.iter().any(|p| p == "network")
    }

    /// It may give the console a short buzz (a signal).
    pub fn buzz(&self) -> bool {
        self.permissions.iter().any(|p| p == "buzz")
    }

    /// It keeps running while a profile uses it, also when none of its keys is in view.
    pub fn background(&self) -> bool {
        self.permissions.iter().any(|p| p == "background")
    }

    /// Reads and checks a plug-in's description.
    pub fn read(dir: &Path) -> Result<Manifest, String> {
        use std::io::Read;
        const MAX: u64 = 512 * 1024;
        // a plain file only (no link to /dev/zero, no pipe that never ends), and never more
        // than MAX read: this runs before anyone was asked about the plug-in
        let file = open_plain(&dir.join("plugin.json")).map_err(|_| t!("No plugin.json in this folder").to_string())?;
        let mut text = String::new();
        file.take(MAX + 1).read_to_string(&mut text).map_err(|e| e.to_string())?;
        if text.len() as u64 > MAX {
            return Err(t!("plugin.json is too large").into());
        }
        let m: Manifest = serde_json::from_str(&text).map_err(|e| t!("plugin.json is not valid: {e}", e = e))?;
        m.check()?;
        Ok(m)
    }

    fn check(&self) -> Result<(), String> {
        let plain = |s: &str, max: usize| !s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if !plain(&self.id, 40) || self.id.starts_with('-') {
            return Err(t!("The plug-in's id may only have letters, digits and dashes").into());
        }
        if !plain(&self.program, 64) {
            return Err(t!("The plug-in's program must be a plain file name in its folder").into());
        }
        if self.protocol != PROTOCOL {
            return Err(t!("This plug-in is made for another version of CTnext (protocol {p0})", p0 = self.protocol));
        }
        if let Some(p) = self.permissions.iter().find(|p| !PERMISSIONS.contains(&p.as_str())) {
            return Err(t!("Unknown permission: {p}", p = p));
        }
        let long = |s: &String| s.chars().count() > 300;
        // every text it shows: bounded, on one line (it can't stretch or garble a window)
        let shown = |s: &String, max: usize| s.chars().count() <= max && !s.chars().any(char::is_control);
        let option_ok = |o: &Choice| shown(&o.value, 500) && shown(&o.label, 300) && shown(&o.short, 60);
        let param_ok = |p: &Param| {
            plain(&p.id, 40)
                && !long(&p.name)
                && p.options.len() <= 200
                && p.options.iter().all(option_ok)
                && shown(&p.default, 500)
                && (p.choices.is_empty() || p.choices == CONNECTIONS_LIST || plain(&p.choices, 40))
        };
        let params_ok = |ps: &[Param]| ps.len() <= 20 && ps.iter().all(|p| param_ok(p) && ["choice", "number", "text"].contains(&p.kind.as_str()));
        let translations_ok = self.translations.len() <= 40
            && self.translations.iter().all(|(lang, words)| {
                plain(lang, 10) && words.len() <= 2000 && words.iter().all(|(k, v)| k.chars().count() <= 2000 && v.chars().count() <= 2000)
            });
        if !shown(&self.version, 40) || !shown(&self.author, 100) || !shown(&self.name, 300) || !translations_ok {
            return Err(t!("plugin.json has too much, or names that are not allowed").into());
        }
        if let Some(c) = &self.connections {
            let fields_ok = !c.fields.is_empty()
                && c.fields.len() <= 10
                && c.fields.iter().all(|p| param_ok(p) && ["choice", "number", "text", "secret"].contains(&p.kind.as_str()));
            if long(&c.name) || c.name.is_empty() || !fields_ok {
                return Err(t!("plugin.json has too much, or names that are not allowed").into());
            }
        }
        if self.actions.len() > 200
            || long(&self.name)
            || self.description.chars().count() > 2000
            || !params_ok(&self.page_settings)
            || self.actions.iter().any(|a| !plain(&a.id, 40) || long(&a.name) || a.description.chars().count() > 1000 || !params_ok(&a.params))
        {
            return Err(t!("plugin.json has too much, or names that are not allowed").into());
        }
        Ok(())
    }
}

// ---- what the person chose ----

/// Per plug-in: allowed (for one exact version of its files), and its defaults.
#[derive(Clone, Debug, Deserialize, Serialize, Default, PartialEq)]
pub struct Setup {
    /// On (a plug-in that comes with CTnext is on until turned off).
    pub on: bool,
    /// The files as they were when allowed (for added plug-ins).
    #[serde(default)]
    pub fingerprint: String,
    /// Default settings for all pages (e.g. the device).
    #[serde(default)]
    pub defaults: BTreeMap<String, String>,
    /// Its servers or accounts (their secrets are in the keychain, not here).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connections: Vec<Connection>,
    /// The one used where a page or action doesn't choose.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub default_connection: String,
    /// Its buzzes are switched off (for a plug-in that may buzz the console).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_buzz: bool,
}

/// One server or account of a plug-in.
#[derive(Clone, Debug, Deserialize, Serialize, Default, PartialEq)]
pub struct Connection {
    /// Stays the same when it is renamed (pages and keys refer to it).
    pub id: String,
    pub name: String,
    /// Its fields, without the secret ones.
    #[serde(default)]
    pub values: BTreeMap<String, String>,
}

impl Setup {
    /// The connection to use: `wanted` when there is one by that id, else the default,
    /// else the only one.
    pub fn connection(&self, wanted: &str) -> Option<&Connection> {
        let by = |id: &str| self.connections.iter().find(|c| !id.is_empty() && c.id == id);
        by(wanted).or_else(|| by(&self.default_connection)).or_else(|| (self.connections.len() == 1).then(|| &self.connections[0]))
    }
}

// ---- running them ----

/// What a plug-in shows on a key.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Face {
    pub text: String,
    pub on: Option<bool>,
    /// 0..1, e.g. the volume.
    pub level: Option<f32>,
    /// It can't reach what it shows (a device not found, a server not answering): why.
    pub problem: Option<String>,
    /// A symbol that fits the state ("tabler:player-pause" while it plays): shown
    /// instead of the key's own when that is none or one of the same kind.
    pub icon: Option<String>,
    /// What the state means, shown as the key's colour instead of its own.
    pub tone: Option<Tone>,
}

/// What a state means. A plug-in names it; the colour is CTnext's, so every plug-in's
/// "good" looks the same and text stays readable on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    Good,
    Alert,
    Busy,
}

impl Tone {
    /// None for a word we don't know: the key keeps its own colour.
    pub fn named(name: &str) -> Option<Tone> {
        match name {
            "good" => Some(Tone::Good),
            "alert" => Some(Tone::Alert),
            "busy" => Some(Tone::Busy),
            _ => None,
        }
    }

    pub fn color(self) -> [u8; 3] {
        match self {
            Tone::Good => [30, 150, 70],
            Tone::Alert => [215, 50, 45],
            Tone::Busy => [40, 120, 235],
        }
    }
}

/// A symbol a plug-in may put on a key: one of CTnext's own, nothing else.
fn known_symbol(icon: &str) -> Option<String> {
    let name = icon.strip_prefix("tabler:")?;
    crate::symbols::svg(name).map(|_| icon.to_string())
}

/// A key or knob that shows a plug-in action (`id`: "k3", "n0"...).
#[derive(Clone, Debug, PartialEq)]
pub struct Watch {
    pub id: String,
    pub plugin: String,
    pub action: String,
    pub params: BTreeMap<String, String>,
    pub page: BTreeMap<String, String>,
}

impl Watch {
    /// What it measures, the same on every page and key that shows it (for its graph:
    /// see `crate::history`).
    pub fn series(&self) -> String {
        format!("{}\u{1f}{}\u{1f}{:?}\u{1f}{:?}", self.plugin, self.action, self.params, self.page)
    }
}

pub enum Event {
    /// New values to show on the console.
    Faces,
    /// A problem to put in CTnext's log.
    Log(String),
    /// Something to redraw in the window (a list came in, a state changed).
    Changed,
    /// A short buzz of the console (a plug-in's signal).
    Buzz,
}

/// A list to choose from, as far as it is known.
#[derive(Clone, Debug, PartialEq)]
pub enum Choices {
    Loading,
    Ready(Vec<Choice>),
    Failed(String),
}

enum Cached {
    Loading(Instant),
    Ready(Instant, Vec<Choice>),
    Failed(Instant, String),
}

struct Proc {
    child: Child,
    tx: SyncSender<String>,
    generation: u64,
    /// Since when its queue is full (it doesn't read).
    full_since: Option<Instant>,
    /// When its files were last checked.
    checked: Instant,
}

struct Plugin {
    m: Arc<Manifest>,
    dir: PathBuf,
    builtin: bool,
    fingerprint: String,
    proc: Option<Proc>,
    log: VecDeque<String>,
    crashes: Vec<Instant>,
    retry_at: Option<Instant>,
    /// Stopped for good (until CTnext starts again or it is restarted by hand).
    broken: Option<String>,
    last_use: Instant,
    watch_sent: Option<Value>,
    choices: HashMap<String, Cached>,
    waiting: HashMap<u64, String>,
    rate: (Instant, u32),
    /// Being started (in the background: checking its files may take a while); the
    /// number tells this start from a later one.
    starting: Option<u64>,
    /// Messages for it while it starts, sent once it runs.
    pending: VecDeque<String>,
    /// How each of its connections is doing, as it says: (works, text).
    status: BTreeMap<String, (bool, String)>,
    /// The connections it was last given.
    conn_sent: Option<Value>,
    /// When it last buzzed the console.
    buzzed: Option<Instant>,
}

impl Plugin {
    fn note(&mut self, line: String) {
        let line = one_line(&line);
        let stamp = crate::util::clock::Local::now();
        self.log.push_back(format!("{:02}:{:02}:{:02}  {line}", stamp.hour, stamp.minute, stamp.second));
        while self.log.len() > MAX_LOG {
            self.log.pop_front();
        }
    }
}

struct State {
    plugins: Vec<Plugin>,
    setup: BTreeMap<String, Setup>,
    /// What is watched, each with the id the plug-in knows it by: a new one whenever the
    /// key or knob shows something else, so a late answer about the old can't land on it.
    watch: Vec<(Watch, String)>,
    /// Shown values, by the plug-in's id of the item.
    faces: HashMap<String, Face>,
    /// Shown pictures, the same way.
    images: HashMap<String, Arc<crate::icons::Rgba>>,
    next_id: u64,
    /// Per plug-in: its connections as it gets them (secrets read from the keychain).
    connections: HashMap<String, Value>,
    /// Plug-ins the profiles use (installed or not): one of them that asked for
    /// "background" keeps running.
    kept: Vec<String>,
}

struct Host {
    state: Mutex<State>,
    listener: Box<dyn Fn(Event) + Send + Sync>,
}

static HOST: OnceLock<Host> = OnceLock::new();

fn host() -> Option<&'static Host> {
    HOST.get()
}

impl Host {
    fn lk(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn tell(&self, e: Event) {
        (self.listener)(e);
    }
}

/// Where the plug-ins that come with CTnext are (in the app).
fn builtin_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.parent()?.join("Resources").join("plugins"))
}

/// Where the plug-ins you add go.
pub fn user_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("CTnext").join("plugins")
}

/// Each plug-in's own folder for its data (the only place it may write).
fn data_dir(id: &str) -> PathBuf {
    if cfg!(test) {
        return std::env::temp_dir().join(format!("ctnext-test-data-{}", std::process::id())).join(id);
    }
    dirs::config_dir().unwrap_or_default().join("CTnext").join("plugin-data").join(id)
}

/// The plug-in's program: in its folder (or, while developing, next to CTnext).
fn program(dir: &Path, m: &Manifest) -> PathBuf {
    let p = dir.join(&m.program);
    if !p.exists()
        && cfg!(debug_assertions)
        && let Some(next) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(&m.program)))
    {
        return next;
    }
    p
}

fn scan() -> Vec<Plugin> {
    let mut out: Vec<Plugin> = Vec::new();
    let mut dirs: Vec<(PathBuf, bool)> = Vec::new();
    if let Some(b) = builtin_dir() {
        dirs.push((b, true));
    }
    // while developing: the plug-ins in the source folder
    if cfg!(debug_assertions) {
        dirs.push((PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("plugins"), true));
        // only these, for checking the window (see CTNEXT_SHOT_PLUGINS)
        if let Some(only) = std::env::var_os("CTNEXT_PLUGIN_DIR") {
            dirs = vec![(PathBuf::from(only), true)];
        }
    }
    dirs.push((user_dir(), false));
    for (base, builtin) in dirs {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(&base).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        entries.sort();
        for dir in entries {
            if out.len() >= MAX_PLUGINS {
                break;
            }
            let m = match Manifest::read(&dir) {
                Ok(m) => m,
                Err(e) => {
                    crate::util::logfile::write(&t!("Plug-in in {p0} not loaded: {e}", p0 = dir.display(), e = e));
                    continue;
                }
            };
            // one per id: one that comes with CTnext wins
            if out.iter().any(|p| p.m.id == m.id) {
                continue;
            }
            let fingerprint = if builtin { String::new() } else { fingerprint(&dir).unwrap_or_default() };
            out.push(Plugin {
                m: Arc::new(m),
                dir,
                builtin,
                fingerprint,
                proc: None,
                log: VecDeque::new(),
                crashes: Vec::new(),
                retry_at: None,
                broken: None,
                last_use: Instant::now(),
                watch_sent: None,
                choices: HashMap::new(),
                waiting: HashMap::new(),
                rate: (Instant::now(), 0),
                starting: None,
                pending: VecDeque::new(),
                status: BTreeMap::new(),
                conn_sent: None,
                buzzed: None,
            });
        }
    }
    out
}

/// Is this plug-in allowed to run?
fn allowed(p: &Plugin, setup: &BTreeMap<String, Setup>) -> bool {
    match setup.get(&p.m.id) {
        Some(s) if p.builtin => s.on,
        None => p.builtin,
        Some(s) => s.on && !s.fingerprint.is_empty() && s.fingerprint == p.fingerprint,
    }
}

/// Starts the plug-ins host. `listener` hears about new values, problems and changes.
pub fn init(setup: BTreeMap<String, Setup>, listener: impl Fn(Event) + Send + Sync + 'static) {
    init_host(setup, listener, true);
}

/// For the demo view: the plug-ins, but nothing on disk is tidied up.
pub fn init_demo(setup: BTreeMap<String, Setup>) {
    init_host(setup, |_| {}, false);
}

fn init_host(setup: BTreeMap<String, Setup>, listener: impl Fn(Event) + Send + Sync + 'static, tidy: bool) {
    if HOST.get().is_some() {
        return;
    }
    // a replacing that was broken off: the old plug-in back first, then the rest goes
    if tidy {
        recover_staging(&staging_dir(), &user_dir());
    }
    let h = Host {
        state: Mutex::new(State {
            plugins: scan(),
            setup,
            watch: Vec::new(),
            faces: HashMap::new(),
            images: HashMap::new(),
            next_id: 1,
            connections: HashMap::new(),
            kept: Vec::new(),
        }),
        listener: Box::new(listener),
    };
    if HOST.set(h).is_ok() {
        refresh_connections();
        let _ = std::thread::Builder::new().name("ctnext-plugins".into()).spawn(supervise);
    }
}

/// Reads the plug-in folders again (after adding or removing one).
pub fn rescan() {
    let Some(h) = host() else { return };
    // reading and fingerprinting the folders takes a while: not while the plug-ins are held,
    // or the console (which asks them what to show) would wait for it
    let fresh = scan();
    let mut s = h.lk();
    for p in &mut s.plugins {
        stop(p);
    }
    s.plugins = fresh;
    drop(s);
    refresh_connections();
    h.tell(Event::Changed);
}

/// The person's choices changed (allowed, defaults).
pub fn set_setup(setup: BTreeMap<String, Setup>) {
    let Some(h) = host() else { return };
    let mut s = h.lk();
    s.setup = setup;
    let st = &mut *s;
    // the defaults are part of what is shown: new ids, the old values go
    for (w, wire) in &mut st.watch {
        st.next_id += 1;
        *wire = format!("{}.{}", w.id, st.next_id);
    }
    st.faces.clear();
    st.images.clear();
    for p in &mut st.plugins {
        if !allowed(p, &st.setup) {
            stop(p);
        }
        // the defaults are part of what it is asked: ask again
        p.watch_sent = None;
        p.choices.clear();
    }
    drop(s);
    refresh_connections();
    h.tell(Event::Changed);
}

/// What a plug-in gets about its connections: all their fields, the secret ones read
/// from the keychain (by `secret`).
fn connections_msg(plugin: &str, m: &Manifest, setup: Option<&Setup>, secret: &dyn Fn(&str) -> Option<String>) -> Option<Value> {
    let spec = m.connections.as_ref()?;
    let items: Vec<Value> = setup
        .map(|s| s.connections.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|c| {
            let mut values = serde_json::Map::new();
            for f in &spec.fields {
                let v = if f.kind == "secret" {
                    secret(&crate::secrets::account(plugin, &c.id, &f.id)).unwrap_or_default()
                } else {
                    c.values.get(&f.id).cloned().unwrap_or_default()
                };
                values.insert(f.id.clone(), json!(v));
            }
            json!({ "id": c.id, "name": c.name, "values": values })
        })
        .collect();
    Some(json!({ "type": "connections", "items": items }))
}

/// Reads the connections again (the keychain without holding the plug-ins) and gives
/// the running plug-ins theirs when they changed.
fn refresh_connections() {
    let Some(h) = host() else { return };
    let (plugins, setup) = {
        let s = h.lk();
        (s.plugins.iter().map(|p| (p.m.id.clone(), p.m.clone())).collect::<Vec<_>>(), s.setup.clone())
    };
    let msgs: HashMap<String, Value> =
        plugins.iter().filter_map(|(id, m)| Some((id.clone(), connections_msg(id, m, setup.get(id), &crate::secrets::get)?))).collect();
    let mut s = h.lk();
    let st = &mut *s;
    st.connections = msgs;
    for p in &mut st.plugins {
        send_connections(p, &st.connections);
    }
}

fn send_connections(p: &mut Plugin, all: &HashMap<String, Value>) {
    let Some(msg) = all.get(&p.m.id) else { return };
    if p.proc.is_none() || p.conn_sent.as_ref() == Some(msg) {
        return;
    }
    if send(p, msg.clone()).is_ok() {
        p.conn_sent = Some(msg.clone());
        // what it said about the old ones may not hold
        p.status.clear();
    }
}

/// What the window shows about a plug-in.
#[derive(Clone, Debug)]
pub struct Info {
    pub manifest: Arc<Manifest>,
    pub dir: PathBuf,
    pub builtin: bool,
    pub allowed: bool,
    /// Added and allowed before, but its files changed since.
    pub changed: bool,
    pub running: bool,
    pub problem: Option<String>,
    pub log: Vec<String>,
    /// Per connection: (works, what it says).
    pub status: BTreeMap<String, (bool, String)>,
}

pub fn list() -> Vec<Info> {
    let Some(h) = host() else { return Vec::new() };
    let s = h.lk();
    s.plugins
        .iter()
        .map(|p| {
            let setup = s.setup.get(&p.m.id);
            Info {
                manifest: p.m.clone(),
                dir: p.dir.clone(),
                builtin: p.builtin,
                allowed: allowed(p, &s.setup),
                changed: !p.builtin && setup.is_some_and(|x| x.on && x.fingerprint != p.fingerprint),
                running: p.proc.is_some(),
                problem: p.broken.clone(),
                log: p.log.iter().cloned().collect(),
                status: p.status.clone(),
            }
        })
        .collect()
}

/// A plug-in action whose picture (a cover) takes the place of the key's icon.
pub fn brings_picture(a: &crate::config::Action) -> bool {
    match a {
        crate::config::Action::Plugin { plugin, action, .. } => manifest(plugin).is_some_and(|m| m.action(action).is_some_and(|s| s.picture)),
        _ => false,
    }
}

pub fn manifest(id: &str) -> Option<Arc<Manifest>> {
    host()?.lk().plugins.iter().find(|p| p.m.id == id).map(|p| p.m.clone())
}

/// The fingerprint to allow a plug-in with (its files as they are now).
pub fn current_fingerprint(id: &str) -> Option<String> {
    host()?.lk().plugins.iter().find(|p| p.m.id == id).map(|p| p.fingerprint.clone())
}

/// The settings the plug-in gets for a page: its defaults, with the page's own on top.
/// With connections: "connection" is the action's own choice, else the page's, else the
/// default (always one that exists).
fn context(setup: &BTreeMap<String, Setup>, plugin: &str, page: &BTreeMap<String, String>, params: &BTreeMap<String, String>) -> Value {
    let mut c = serde_json::Map::new();
    let s = setup.get(plugin);
    if let Some(s) = s {
        for (k, v) in &s.defaults {
            if !v.is_empty() {
                c.insert(k.clone(), json!(v));
            }
        }
    }
    for (k, v) in page {
        if !v.is_empty() {
            c.insert(k.clone(), json!(v));
        }
    }
    if let Some(s) = s.filter(|s| !s.connections.is_empty()) {
        let wanted = params
            .get("connection")
            .filter(|v| !v.is_empty())
            .cloned()
            .or_else(|| c.get("connection").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_default();
        match s.connection(&wanted) {
            Some(conn) => {
                c.insert("connection".into(), json!(conn.id));
            }
            None => {
                c.remove("connection");
            }
        }
    }
    Value::Object(c)
}

/// What a plug-in gets as an action's values: its own choice of connection is left out,
/// as `context` has decided which one holds (a removed one: the default instead).
fn settled(params: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    params.iter().filter(|(k, _)| *k != "connection").map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// Does a plug-in action.
pub fn run(plugin: &str, action: &str, params: &BTreeMap<String, String>, page: &BTreeMap<String, String>) -> Result<(), String> {
    let h = host().ok_or_else(|| t!("Plug-ins are not available").to_string())?;
    let mut s = h.lk();
    let ctx = context(&s.setup, plugin, page, params);
    let st = &mut *s;
    let p = st.plugins.iter_mut().find(|p| p.m.id == plugin).ok_or_else(|| t!("Plug-in \"{plugin}\" is not installed", plugin = plugin))?;
    if !allowed(p, &st.setup) {
        return Err(t!("Plug-in \"{p0}\" is not allowed (see Plug-ins)", p0 = p.m.name));
    }
    let Some(spec) = p.m.action(action) else {
        return Err(t!("Plug-in \"{p0}\" has no action \"{action}\"", p0 = p.m.name, action = action));
    };
    // one that only shows (a sensor's value): a press does nothing
    if spec.shows_only {
        return Ok(());
    }
    p.last_use = Instant::now();
    ensure_running(p)?;
    let msg = json!({ "type": "run", "action": action, "params": settled(params), "context": ctx });
    send(p, msg)
}

/// "Pause and resume": tells the allowed plug-ins that take part to pause what plays
/// (`on`), or to play again what they paused. Started if needed: the pause must reach
/// them; the resume only goes to the running ones, as a stopped one has nothing paused.
pub fn hush(on: bool, page: &BTreeMap<String, BTreeMap<String, String>>) {
    let Some(h) = host() else { return };
    let mut s = h.lk();
    let st = &mut *s;
    // the others taking part: a plug-in can leave to them what they play (B&O leaves an
    // AirPlay stream to Music Assistant, which sends it)
    let taking: Vec<String> = st.plugins.iter().filter(|p| p.m.pauses && allowed(p, &st.setup)).map(|p| p.m.id.clone()).collect();
    for p in st.plugins.iter_mut().filter(|p| p.m.pauses) {
        if !allowed(p, &st.setup) {
            continue;
        }
        if on {
            p.last_use = Instant::now();
            if let Err(e) = ensure_running(p) {
                p.note(e);
                continue;
            }
        } else if p.proc.is_none() {
            continue;
        }
        // its device or player: the page's (else the default), as for its actions there
        let ctx = context(&st.setup, &p.m.id, page.get(&p.m.id).unwrap_or(&BTreeMap::new()), &BTreeMap::new());
        let others: Vec<&String> = taking.iter().filter(|id| **id != p.m.id).collect();
        let _ = send(p, json!({ "type": "hush", "on": on, "context": ctx, "others": others }));
    }
}

/// The keys and knobs that show plug-in actions now (all of them, each time).
pub fn watch(items: Vec<Watch>) {
    let Some(h) = host() else { return };
    let mut s = h.lk();
    if s.watch.len() == items.len() && s.watch.iter().zip(&items).all(|((a, _), b)| a == b) {
        return;
    }
    let st = &mut *s;
    // an item that stays the same keeps its id (and value); anything else gets a new one
    let old = std::mem::take(&mut st.watch);
    for w in items {
        let wire = match old.iter().find(|(o, _)| *o == w) {
            Some((_, wire)) => wire.clone(),
            None => {
                st.next_id += 1;
                format!("{}.{}", w.id, st.next_id)
            }
        };
        st.watch.push((w, wire));
    }
    st.faces.retain(|wire, _| st.watch.iter().any(|(_, x)| x == wire));
    st.images.retain(|wire, _| st.watch.iter().any(|(_, x)| x == wire));
    for p in &mut st.plugins {
        let mine = st.watch.iter().any(|(w, _)| w.plugin == p.m.id);
        if mine && allowed(p, &st.setup) {
            p.last_use = Instant::now();
            if let Err(e) = ensure_running(p) {
                p.note(e);
                continue;
            }
        }
        send_watch(p, &st.watch, &st.setup);
    }
}

fn send_watch(p: &mut Plugin, watch: &[(Watch, String)], setup: &BTreeMap<String, Setup>) {
    if p.proc.is_none() {
        return;
    }
    let items: Vec<Value> = watch
        .iter()
        .filter(|(w, _)| w.plugin == p.m.id && p.m.action(&w.action).is_some_and(|a| a.shows))
        .map(|(w, wire)| {
            json!({
                "id": wire, "action": w.action, "params": settled(&w.params), "context": context(setup, &p.m.id, &w.page, &w.params),
            })
        })
        .collect();
    let msg = json!({ "type": "watch", "items": items });
    if p.watch_sent.as_ref() == Some(&msg) {
        return;
    }
    if send(p, msg.clone()).is_ok() {
        p.watch_sent = Some(msg);
    }
}

/// The plug-ins the profiles use, installed or not: one of them that asked for
/// "background" keeps running (also one added after this was said); the others stop
/// when none of their keys is in view.
pub fn keep(ids: Vec<String>) {
    let Some(h) = host() else { return };
    h.lk().kept = ids;
}

/// Is this plug-in to run now: it shows something on the console, or it works in the
/// background for a profile that uses it.
fn needed(m: &Manifest, watch: &[(Watch, String)], kept: &[String]) -> bool {
    watch.iter().any(|(w, _)| w.plugin == m.id && m.action(&w.action).is_some_and(|a| a.shows)) || (m.background() && kept.contains(&m.id))
}

/// What a key or knob shows now (`id` as in `Watch`).
pub fn face(id: &str) -> Option<Face> {
    let s = host()?.lk();
    let (_, wire) = s.watch.iter().find(|(w, _)| w.id == id)?;
    s.faces.get(wire).cloned()
}

/// What key or knob `id` measures (see `Watch::series`), while it is watched.
pub fn series_of(id: &str) -> Option<String> {
    let s = host()?.lk();
    s.watch.iter().find(|(w, _)| w.id == id).map(|(w, _)| w.series())
}

/// The picture a key or block shows now (`id` as in `Watch`).
pub fn image(id: &str) -> Option<Arc<crate::icons::Rgba>> {
    let s = host()?.lk();
    let (_, wire) = s.watch.iter().find(|(w, _)| w.id == id)?;
    s.images.get(wire).cloned()
}

/// A list to choose from (asked once, then kept a little while).
pub fn choices(plugin: &str, list: &str, page: &BTreeMap<String, String>) -> Choices {
    let Some(h) = host() else { return Choices::Failed(t!("Plug-ins are not available").into()) };
    let mut s = h.lk();
    let ctx = context(&s.setup, plugin, page, &BTreeMap::new());
    let key = format!("{list}\n{ctx}");
    let next_id = s.next_id;
    let st = &mut *s;
    let Some(p) = st.plugins.iter_mut().find(|p| p.m.id == plugin) else {
        return Choices::Failed(t!("Plug-in \"{plugin}\" is not installed", plugin = plugin));
    };
    if !allowed(p, &st.setup) {
        return Choices::Failed(t!("Plug-in \"{p0}\" is not allowed (see Plug-ins)", p0 = p.m.name));
    }
    // its connections: CTnext knows them itself
    if list == CONNECTIONS_LIST {
        let all = st.setup.get(plugin).map(|s| s.connections.clone()).unwrap_or_default();
        return Choices::Ready(all.into_iter().map(|c| Choice { value: c.id, short: c.name.clone(), label: c.name }).collect());
    }
    match p.choices.get(&key) {
        Some(Cached::Ready(at, items)) if at.elapsed() < CHOICES_FRESH => return Choices::Ready(items.clone()),
        Some(Cached::Loading(at)) if at.elapsed() < Duration::from_secs(15) => return Choices::Loading,
        Some(Cached::Failed(at, e)) if at.elapsed() < Duration::from_secs(5) => return Choices::Failed(e.clone()),
        _ => {}
    }
    // while asking again, the old list stays in view
    let old = match p.choices.get(&key) {
        Some(Cached::Ready(_, items)) => Some(items.clone()),
        _ => None,
    };
    p.last_use = Instant::now();
    if let Err(e) = ensure_running(p) {
        return Choices::Failed(e);
    }
    if send(p, json!({ "type": "choices", "id": next_id, "list": list, "context": ctx })).is_err() {
        return Choices::Failed(t!("The plug-in does not answer").into());
    }
    p.waiting.insert(next_id, key.clone());
    // bounded: lists asked for once (every item's attributes, every page) and questions
    // never answered would otherwise pile up for the whole session
    while p.waiting.len() > MAX_WAITING
        && let Some(oldest) = p.waiting.keys().min().copied()
    {
        p.waiting.remove(&oldest);
    }
    while p.choices.len() >= MAX_LISTS
        && let Some(oldest) = p
            .choices
            .iter()
            .filter(|(k, _)| **k != key)
            .min_by_key(|(_, c)| match c {
                Cached::Loading(at) | Cached::Ready(at, _) | Cached::Failed(at, _) => *at,
            })
            .map(|(k, _)| k.clone())
    {
        p.choices.remove(&oldest);
    }
    match old {
        // keep it until the new one is there
        Some(items) => {
            p.choices.insert(key, Cached::Ready(Instant::now(), items.clone()));
            st.next_id += 1;
            Choices::Ready(items)
        }
        None => {
            p.choices.insert(key, Cached::Loading(Instant::now()));
            st.next_id += 1;
            Choices::Loading
        }
    }
}

/// Stops and starts a plug-in again (also one that kept crashing).
pub fn restart(id: &str) {
    let Some(h) = host() else { return };
    let mut s = h.lk();
    if let Some(p) = s.plugins.iter_mut().find(|p| p.m.id == id) {
        stop(p);
        p.broken = None;
        p.crashes.clear();
        p.retry_at = None;
        p.choices.clear();
        p.note(t!("Restarted by hand").into());
    }
    drop(s);
    h.tell(Event::Changed);
}

/// Stops all plug-ins (CTnext quits).
pub fn stop_all() {
    let Some(h) = host() else { return };
    let mut s = h.lk();
    for p in &mut s.plugins {
        stop(p);
    }
}

fn stop(p: &mut Plugin) {
    if let Some(proc) = p.proc.take() {
        end(proc);
    }
    // a start under way is not wanted any more
    p.starting = None;
    p.pending.clear();
    p.conn_sent = None;
    p.status.clear();
    p.watch_sent = None;
    p.waiting.clear();
    p.choices.retain(|_, c| matches!(c, Cached::Ready(..)));
}

/// Puts a message in the plug-in's queue; never waits. A full queue refuses it, and a
/// plug-in that keeps it full is stopped.
fn send(p: &mut Plugin, msg: Value) -> Result<(), String> {
    send_line(p, msg.to_string())
}

fn send_line(p: &mut Plugin, line: String) -> Result<(), String> {
    let Some(proc) = p.proc.as_mut() else {
        // starting: kept for a moment (a few)
        if p.starting.is_some() {
            if p.pending.len() >= PENDING {
                return Err(t!("The plug-in is still starting: this was skipped").into());
            }
            p.pending.push_back(line);
            return Ok(());
        }
        return Err(t!("The plug-in is not running").into());
    };
    match proc.tx.try_send(line) {
        Ok(()) => {
            proc.full_since = None;
            Ok(())
        }
        Err(TrySendError::Full(_)) => {
            let since = *proc.full_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= STUCK {
                p.broken = Some(t!("it stopped taking messages").into());
                stop(p);
            }
            Err(t!("The plug-in is busy: this was skipped").into())
        }
        Err(TrySendError::Disconnected(_)) => Err(t!("The plug-in does not answer").into()),
    }
}

/// What a plug-in action is called ("Bang & Olufsen: Volume up/down").
pub fn describe(plugin: &str, action: &str, params: &BTreeMap<String, String>) -> String {
    let Some(m) = manifest(plugin) else { return t!("Plug-in {plugin}: {action}", plugin = plugin, action = action) };
    let Some(a) = m.action(action) else { return format!("{}: {action}", m.tr(&m.name)) };
    // a fixed choice reads better than its value
    let extra: Vec<String> = a
        .params
        .iter()
        .filter_map(|p| {
            let v = params.get(&p.id).filter(|v| !v.is_empty())?;
            Some(p.options.iter().find(|o| o.value == *v).map(|o| m.tr(&o.label).to_string()).unwrap_or_else(|| {
                if p.kind == "number" && v.parse::<f64>().is_ok_and(|n| n > 0.0) && p.min.is_some_and(|m| m < 0.0) { format!("+{v}") } else { v.clone() }
            }))
        })
        .collect();
    let mut out = format!("{}: {}", m.tr(&m.name), m.tr(&a.name));
    if !extra.is_empty() {
        out.push_str(&format!(" ({})", extra.join(", ")));
    }
    out
}
