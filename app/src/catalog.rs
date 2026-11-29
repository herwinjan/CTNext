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

/// Apps in ~/Applications, /Applications and the system apps folder
/// (one level of sub-folders, like Utilities, included).
pub fn list_apps() -> Vec<AppEntry> {
    let mut out = Vec::new();
    let places: Vec<(PathBuf, &'static str)> =
        vec![(home().join("Applications"), "~/Apps"), (PathBuf::from("/Applications"), "/Apps"), (PathBuf::from("/System/Applications"), t!("System"))];
    for (dir, place) in places {
        scan_apps(&dir, place, 0, &mut out);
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

/// Commands of the installed Raycast extensions, read from their manifests.
pub fn list_raycast_commands() -> Vec<RaycastCommand> {
    let mut out = Vec::new();
    let dir = home().join(".config/raycast/extensions");
    let Ok(rd) = std::fs::read_dir(dir) else { return out };
    for e in rd.flatten() {
        let Ok(text) = std::fs::read_to_string(e.path().join("package.json")) else { continue };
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
        let Ok(text) = std::fs::read_to_string(&p) else { continue };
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
    fn lists_local_things() {
        let apps = super::list_apps();
        let cmds = super::list_raycast_commands();
        let scripts = super::list_raycast_scripts();
        println!("apps={} raycast={} scripts={}", apps.len(), cmds.len(), scripts.len());
        for c in cmds.iter().filter(|c| c.extension.contains("Music")) {
            println!("  {} -> {} silent={} args={:?}", c.title, c.link, c.silent, c.args);
        }
        for s in &scripts {
            println!("  script {} ({})", s.title, s.package);
        }
        assert!(super::percent_encode("{\"a\":1}") == "%7B%22a%22%3A1%7D");
    }
}
