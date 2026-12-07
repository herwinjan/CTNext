//! Lists of things you can pick: installed apps and Raycast commands/scripts.

use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct AppEntry {
    pub name: String,
    pub path: String,
    pub place: &'static str,
}

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

const FINDER: &str = "/System/Library/CoreServices/Finder.app";

/// Apps in ~/Applications, /Applications and the system apps folder
/// (one level of sub-folders, like Utilities, included).
pub fn list_apps() -> Vec<AppEntry> {
    let mut out = Vec::new();
    let places: Vec<(PathBuf, &'static str)> =
        vec![(home().join("Applications"), "~/Apps"), (PathBuf::from("/Applications"), "/Apps"), (PathBuf::from("/System/Applications"), t!("System"))];
    for (dir, place) in places {
        scan_apps(&dir, place, 0, &mut out);
    }
    // Finder is in none of those folders (it lives among macOS's own services, with
    // much that is no app to open), yet people open it and make profiles for it.
    let finder = Path::new(FINDER);
    if finder.is_dir() {
        out.push(AppEntry { name: "Finder".into(), path: FINDER.into(), place: t!("System") });
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out.dedup_by(|a, b| a.name == b.name && a.place == b.place);
    out
}

fn scan_apps(dir: &Path, place: &'static str, depth: u8, out: &mut Vec<AppEntry>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let fname = e.file_name().to_string_lossy().to_string();
        if fname.ends_with(".app") {
            out.push(AppEntry { name: fname.trim_end_matches(".app").to_string(), path: p.to_string_lossy().to_string(), place });
        } else if depth < 1 && p.is_dir() && !fname.starts_with('.') {
            scan_apps(&p, place, depth + 1, out);
        }
    }
}

/// Short display name for an app given as name or full path.
pub fn app_display(name_or_path: &str) -> String {
    // "bundle:com.adobe.Photoshop|Photoshop": the name after the bar
    if let Some(rest) = name_or_path.strip_prefix("bundle:") {
        return rest.split_once('|').map(|(_, n)| n).unwrap_or(rest).to_string();
    }
    Path::new(name_or_path).file_name().map(|f| f.to_string_lossy().trim_end_matches(".app").to_string()).unwrap_or_else(|| name_or_path.to_string())
}

#[derive(Clone, Debug)]
pub struct RaycastCommand {
    pub title: String,
    pub extension: String,
    pub link: String,
    pub args: Vec<String>,
    /// Runs without opening a window (best for knobs and buttons).
    pub silent: bool,
}

#[derive(Clone, Debug)]
pub struct RaycastScript {
    pub title: String,
    pub package: String,
    pub path: String,
}

/// A Raycast manifest larger than this is not read (they are a few KB).
const MAX_MANIFEST: u64 = 1_000_000;
/// The part of a Raycast script read for its `@raycast.` fields.
const MAX_SCRIPT_HEAD: u64 = 64 * 1024;

/// The start of a file, at most `max` bytes (None: unreadable). A file cut short
/// reads as broken JSON or as fewer lines, never as a huge one in memory.
pub(crate) fn read_at_most(path: &Path, max: u64) -> Option<String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(max).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Commands of the installed Raycast extensions, read from their manifests.
pub fn list_raycast_commands() -> Vec<RaycastCommand> {
    let mut out = Vec::new();
    let dir = home().join(".config/raycast/extensions");
    let Ok(rd) = std::fs::read_dir(dir) else { return out };
    for e in rd.flatten() {
        let Some(text) = read_at_most(&e.path().join("package.json"), MAX_MANIFEST) else { continue };
        let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
        let Some(name) = v["name"].as_str() else { continue };
        let owner = v["owner"].as_str().or(v["author"].as_str()).unwrap_or("raycast");
        let ext_title = v["title"].as_str().unwrap_or(name).to_string();
        for c in v["commands"].as_array().into_iter().flatten() {
            let Some(cmd) = c["name"].as_str() else { continue };
            let mode = c["mode"].as_str().unwrap_or("view");
            if mode == "menu-bar" {
                continue;
            }
            let args = c["arguments"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str().map(String::from)).collect();
            out.push(RaycastCommand {
                title: c["title"].as_str().unwrap_or(cmd).to_string(),
                extension: ext_title.clone(),
                link: format!("raycast://extensions/{owner}/{name}/{cmd}"),
                args,
                silent: mode == "no-view",
            });
        }
    }
    out.sort_by_key(|c| (c.extension.to_lowercase(), c.title.to_lowercase()));
    out
}

/// Raycast script commands from the default scripts folder.
pub fn list_raycast_scripts() -> Vec<RaycastScript> {
    let mut out = Vec::new();
    let dir = home().join(".config/raycast/scripts");
    let Ok(rd) = std::fs::read_dir(dir) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_file() {
            continue;
        }
        // (only its first lines are read for the fields; a huge script stays on disk)
        let Some(text) = read_at_most(&p, MAX_SCRIPT_HEAD) else { continue };
        let field = |k: &str| text.lines().take(40).find_map(|l| l.split_once(&format!("@raycast.{k} ")).map(|(_, v)| v.trim().to_string()));
        let Some(title) = field("title") else { continue };
        out.push(RaycastScript { title, package: field("packageName").unwrap_or_default(), path: p.to_string_lossy().to_string() });
    }
    out.sort_by_key(|s| (s.package.to_lowercase(), s.title.to_lowercase()));
    out
}

pub fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_links_arguments_are_percent_encoded() {
        // (the apps and Raycast commands of this Mac are not looked at: a test stays out
        // of the owner's folders, AGENTS.md rule 19a)
        assert_eq!(super::percent_encode("{\"a\":1}"), "%7B%22a%22%3A1%7D");
    }

    #[test]
    fn a_huge_raycast_file_is_read_only_up_to_the_limit() {
        let path = std::env::temp_dir().join(format!("ctnext-test-raycast-{}.json", std::process::id()));
        std::fs::write(&path, "x".repeat(10_000)).unwrap();
        assert!(super::read_at_most(&path, 100).unwrap().len() <= 100);
        assert_eq!(super::read_at_most(&path.with_extension("gone"), 100), None);
        let _ = std::fs::remove_file(&path);
    }
}
