//! The settings file: its defaults, reading it with every check, writing it safely, and its backups.

use super::*;

/// The largest settings file (or backup) read: settings are about a megabyte; pictures
/// are files of their own. A damaged or planted file of gigabytes is not taken in whole
/// before it is looked at.
const MAX_SETTINGS: u64 = 100_000_000;

/// The settings file as text, at most `max` bytes (a larger one is an error).
fn read_settings(path: &std::path::Path, max: u64) -> std::io::Result<String> {
    use std::io::Read;
    let mut text = String::new();
    std::fs::File::open(path)?.take(max + 1).read_to_string(&mut text)?;
    if text.len() as u64 > max {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, t!("the file is larger than {p0} MB", p0 = max / 1_000_000)));
    }
    Ok(text)
}

impl Default for Config {
    fn default() -> Self {
        Config {
            profiles: vec![Profile::general()],
            brightness: 8,
            follow_front_app: true,
            auto_connect: true,
            combined_screen: false,
            take_over: true,
            templates_added: false,
            wheel_ring: 0,
            ignore_helpers: true,
            lamp_brightness: lamp_default(),
            square_colors_set: true,
            keyboard_mode_set: true,
            final_cut_shows_set: true,
            helper_apps: helper_apps(),
            panel_name: default_name(),
            show_in_dock: false,
            dock_settings_only: false,
            show_window_at_start: false,
            inspector_open: false,
            keep_logi_closed: false,
            help_open: true,
            start_at_login: false,
            advanced: false,
            last_port: None,
            vibrate: true,
            ghost_rim: GHOST_RIM,
            show_hints: true,
            letter_tiles: false,
            check_updates: true,
            plugins: BTreeMap::new(),
            language: String::new(),
            agent_access: false,
            model_choice: None,
            last_model: Default::default(),
            last_one_screen: false,
            load_problem: None,
            save_blocked: false,
        }
    }
}

pub(super) fn default_true() -> bool {
    true
}

pub(super) fn default_name() -> String {
    "CTnext".into()
}

impl Config {
    pub fn path() -> PathBuf {
        dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("CTnext").join("instellingen.json")
    }

    /// Settings saved by the first versions (before the rename).
    pub(super) fn old_path() -> PathBuf {
        dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("Paneel").join("instellingen.json")
    }

    pub fn load() -> Config {
        let path = if Self::path().exists() { Self::path() } else { Self::old_path() };
        let mut c = Self::load_from(&path, &backup::dir());
        if !c.keyboard_mode_set {
            c.keyboard_mode_set = true;
            for p in &mut c.profiles {
                p.set_up_keyboard_mode();
            }
            let _ = c.save();
        }
        if !c.final_cut_shows_set {
            // once: profiles imported from an original Final Cut profile before this
            // was made at import (the person need not import again)
            c.final_cut_shows_set = true;
            for p in c.profiles.iter_mut().filter(|p| p.app.contains("com.apple.FinalCut") || p.app.contains("Final Cut")) {
                crate::original_import::show_final_cut_corrections(p);
            }
            let _ = c.save();
        }
        if !c.square_colors_set {
            // once: now that the square buttons light up, the Fn buttons get their own colour
            c.square_colors_set = true;
            for p in &mut c.profiles {
                for i in [5, 10] {
                    if matches!(p.square[i].action, Action::MacFn { .. }) && p.square[i].color == [255, 255, 255] {
                        p.square[i].color = FN_BLUE;
                    }
                }
            }
            let _ = c.save();
        }
        if !c.templates_added {
            // once: ready-made profiles for these apps, unless one is there already
            c.templates_added = true;
            for t in crate::templates::all() {
                if !c.profiles.iter().any(|p| p.app == t.app || p.name == t.name) {
                    c.profiles.push(t);
                }
            }
            let _ = c.save();
        }
        c
    }

    /// Reads the settings at `path`. An unreadable file is never silently replaced:
    /// it is kept as "instellingen (onleesbaar …).json" and the newest backup in
    /// `backups` is used instead.
    pub fn load_from(path: &std::path::Path, backups: &std::path::Path) -> Config {
        Self::load_limited(path, backups, MAX_SETTINGS)
    }

    /// `load_from`, with a file larger than `max` bytes taken as one that cannot be read.
    pub(super) fn load_limited(path: &std::path::Path, backups: &std::path::Path, max: u64) -> Config {
        let note = |line: &str| {
            if !cfg!(test) {
                crate::util::logfile::write(line)
            }
        };
        // the newest backup that can be read, if any
        let from_backup = || backup::list_in(backups).iter().find_map(|b| backup::read_limited(b, max).ok().map(|c| (b.when.clone(), c)));
        let keep_aside = |why: &str| -> bool {
            let keep = path.with_file_name(format!("instellingen ({why} {}).json", crate::util::logfile::now().replace(':', ".")));
            std::fs::copy(path, &keep).is_ok()
        };
        let mut c: Config = match read_settings(path, max) {
            // the first start: nothing saved yet
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Config::default(),
            // there, but it can't be read (permissions, disk): never replace it unseen
            Err(e) => {
                note(&t!("ERROR: settings cannot be read ({e})", e = e));
                let kept = keep_aside("niet te lezen");
                let (mut c, said) = match from_backup() {
                    Some((when, c)) => (c, t!("backup of {when} loaded", when = when)),
                    None => (Config::default(), t!("default settings loaded").to_string()),
                };
                c.save_blocked = !kept;
                c.load_problem = Some(t!(
                    "Your settings could not be read ({e}); {said}.{p0}",
                    e = e,
                    said = said,
                    p0 = if kept { "" } else { t!(" Changes are not saved, so the old file stays.") }
                ));
                c
            }
            Ok(text) => match serde_json::from_str(&text) {
                Ok(c) => c,
                Err(e) => {
                    let kept = keep_aside("onleesbaar");
                    note(&t!("ERROR: settings unreadable ({e}); {p0}", e = e, p0 = if kept { t!("kept aside") } else { t!("keeping it aside failed") }));
                    let (mut c, said) = match from_backup() {
                        Some((when, c)) => {
                            note(&t!("Backup of {when} loaded", when = when));
                            (c, t!("backup of {when} loaded", when = when))
                        }
                        None => (Config::default(), t!("default settings loaded").to_string()),
                    };
                    c.save_blocked = !kept;
                    c.load_problem =
                        Some(t!("Your settings were damaged; {said}. The damaged file is kept aside as \"instellingen (onleesbaar …).json\".", said = said));
                    c
                }
            },
        };
        if c.profiles.is_empty() {
            c.profiles.push(Profile::general());
        }
        for p in &mut c.profiles {
            p.normalise();
        }
        make_names_unique(&mut c.profiles);
        c
    }

    /// Only the language setting, read before anything else (see i18n::init).
    pub fn language_setting() -> String {
        read_settings(&Self::path(), MAX_SETTINGS)
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v.get("language")?.as_str().map(String::from))
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(&Self::path(), &backup::dir())
    }

    /// Writes the settings to `path`, after an hourly backup into `backups`.
    pub fn save_to(&self, path: &std::path::Path, backups: &std::path::Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        if self.save_blocked {
            return Err(t!("not saved: the old settings file could not be read or kept aside").into());
        }
        if let Err(e) = backup::keep_in(path, backups)
            && !cfg!(test)
        {
            crate::util::logfile::write(&t!("Making a backup failed: {e}", e = e));
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        // write next to it, on disk for sure, then swap: a power cut leaves either
        // the old file or the new one, never half a file
        let tmp = path.with_extension("json.tmp");
        {
            use std::io::Write;
            let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
            f.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
            f.sync_all().map_err(|e| e.to_string())?;
        }
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())?;
        // and the folder, so the swap itself is on disk too
        if let Some(dir) = path.parent()
            && let Ok(d) = std::fs::File::open(dir)
        {
            let _ = d.sync_all();
        }
        Ok(())
    }
}

/// Automatic backups of the settings file: at most one an hour, in "reservekopieën" next
/// to the settings. All of the last two days are kept, then one a day for a month: a
/// mistake noticed a week later can still be put right.
pub mod backup {
    use super::Config;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime};

    const ALL_FOR: Duration = Duration::from_secs(2 * 24 * 3600);
    const DAILY_FOR: Duration = Duration::from_secs(30 * 24 * 3600);
    const EVERY: Duration = Duration::from_secs(3600);

    pub fn dir() -> PathBuf {
        Config::path().parent().map(Path::to_path_buf).unwrap_or_default().join("reservekopieën")
    }

    /// A backup on disk.
    #[derive(Clone)]
    pub struct Backup {
        pub path: PathBuf,
        /// "2026-11-21 14:00:03"
        pub when: String,
    }

    /// The backups, newest first.
    pub fn list() -> Vec<Backup> {
        list_in(&dir())
    }

    /// The backups in `dir`, newest first.
    pub fn list_in(dir: &Path) -> Vec<Backup> {
        let mut out: Vec<Backup> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .filter_map(|path| {
                let stem = path.file_stem()?.to_str()?.strip_prefix("instellingen ")?.to_string();
                // "2026-11-21 14.00.03" -> "2026-11-21 14:00:03"
                let when = stem.replace('.', ":");
                Some(Backup { path, when })
            })
            .collect();
        // by when the file was written, not by its name: a name in local time sorts wrong
        // around the change to winter time
        let written = |b: &Backup| std::fs::metadata(&b.path).and_then(|m| m.modified()).ok();
        out.sort_by(|a, b| written(b).cmp(&written(a)).then_with(|| b.when.cmp(&a.when)));
        out
    }

    /// Which of the backups (written at these times, newest first) go: none of the last
    /// two days; older ones, all but the newest of each day; after a month, all.
    pub fn to_remove(written: &[SystemTime], now: SystemTime) -> Vec<usize> {
        let mut days_kept = std::collections::HashSet::new();
        let mut out = Vec::new();
        for (i, t) in written.iter().enumerate() {
            let age = now.duration_since(*t).unwrap_or_default();
            if age < ALL_FOR {
                continue;
            }
            // (a time jiff cannot hold: counted with 1970, so never kept as a day of its own)
            let day = jiff::Timestamp::try_from(*t).unwrap_or(jiff::Timestamp::UNIX_EPOCH).to_zoned_datetime(jiff::tz::TimeZone::system()).date();
            if age > DAILY_FOR || !days_kept.insert(day) {
                out.push(i);
            }
        }
        out
    }

    /// Copies the settings file before it is overwritten, if the newest backup is old enough.
    pub fn keep_in(settings: &Path, dir: &Path) -> Result<(), String> {
        if !settings.exists() {
            return Ok(());
        }
        let newest = list_in(dir).first().and_then(|b| std::fs::metadata(&b.path).ok()?.modified().ok());
        if newest.is_some_and(|t| SystemTime::now().duration_since(t).unwrap_or_default() < EVERY) {
            return Ok(());
        }
        make_in(settings, dir)
    }

    /// Makes a backup now (also before a backup is put back).
    pub fn make(settings: &Path) -> Result<(), String> {
        make_in(settings, &dir())
    }

    pub fn make_in(settings: &Path, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let name = format!("instellingen {}.json", crate::util::logfile::now().replace(':', "."));
        std::fs::copy(settings, dir.join(name)).map_err(|e| e.to_string())?;
        let all = list_in(dir);
        let written: Vec<SystemTime> =
            all.iter().map(|b| std::fs::metadata(&b.path).and_then(|m| m.modified()).unwrap_or_else(|_| SystemTime::now())).collect();
        for i in to_remove(&written, SystemTime::now()) {
            if let Some(old) = all.get(i) {
                let _ = std::fs::remove_file(&old.path);
            }
        }
        Ok(())
    }

    /// Reads the profiles from a backup.
    pub fn read(b: &Backup) -> Result<Config, String> {
        read_limited(b, super::MAX_SETTINGS)
    }

    /// `read`, with a backup larger than `max` bytes taken as one that cannot be read.
    pub(in crate::config) fn read_limited(b: &Backup, max: u64) -> Result<Config, String> {
        let text = super::read_settings(&b.path, max).map_err(|e| e.to_string())?;
        let mut c: Config = serde_json::from_str(&text).map_err(|e| t!("Backup unreadable: {e}", e = e))?;
        for p in &mut c.profiles {
            p.normalise();
        }
        // an old backup may have two profiles with one name, as old settings may
        super::make_names_unique(&mut c.profiles);
        if c.profiles.is_empty() {
            return Err(t!("This backup has no profiles").into());
        }
        Ok(c)
    }
}
