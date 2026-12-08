//! Profiles on their way out and in: export, import with its pictures, unique names, and the review of actions that start something.

use super::*;

/// A profile as exported, with the pictures of its own: they are files on this Mac, so
/// they travel in the file (PNG, base64), named by their file name.
#[derive(Serialize, Deserialize)]
pub struct Exported {
    /// Marks the file (1).
    pub ctnext_profile: u32,
    pub profile: Profile,
    #[serde(default)]
    pub pictures: BTreeMap<String, String>,
}

/// Every picture setting of a profile (keys, knobs, buttons, the wheel and its pages).
pub(super) fn icons_mut(p: &mut Profile) -> Vec<&mut String> {
    let mut out = Vec::new();
    for page in p.pages.iter_mut().chain(p.knob_pages.iter_mut()) {
        for k in &mut page.keys {
            let KeyBinding { icon, second, more, .. } = k;
            out.push(icon);
            // (the pictures of its other states go along too)
            out.extend(second.iter_mut().chain(more.iter_mut()).map(|s| &mut s.icon));
        }
        out.extend(page.knobs.iter_mut().map(|k| &mut k.icon));
    }
    out.extend(p.round.iter_mut().chain(p.square.iter_mut()).map(|k| &mut k.icon));
    out.push(&mut p.wheel.icon);
    for w in &mut p.wheel_pages {
        out.extend(w.items.iter_mut().map(|k| &mut k.icon));
        out.push(&mut w.turn.icon);
    }
    out
}

/// Export and import share these limits, so CTnext can always take back what it wrote.
pub const MAX_PROFILE_FILE: u64 = 20_000_000;
pub const MAX_PICTURES: usize = 200;
pub const MAX_PICTURE_BYTES: usize = 2_000_000;
/// The export format this CTnext reads and writes.
pub(super) const EXPORT_VERSION: u32 = 1;

/// The text of an exported profile: the profile and its own pictures. Refused (with the
/// reason, ready to show) when it would not come back whole on import.
pub fn export_text(p: &Profile) -> Result<String, String> {
    use base64::Engine;
    // what goes out must come back in: the import refuses a profile this big
    if let Some(why) = p.too_big() {
        return Err(t!("Not exported: {why}", why = why));
    }
    let mut p = p.clone();
    let mut pictures = BTreeMap::new();
    for icon in icons_mut(&mut p) {
        if icon.is_empty() || icon.starts_with("tabler:") {
            continue;
        }
        let path = std::path::Path::new(icon.as_str());
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(String::from) else { continue };
        if pictures.contains_key(&name) {
            continue;
        }
        let own = crate::icons::own_picture_bytes(path).map_err(|why| t!("Not exported: picture {name} {why}", name = name, why = why))?;
        if let Some(bytes) = own {
            if bytes.len() > MAX_PICTURE_BYTES {
                return Err(t!("Not exported: picture {name} is larger than 2 MB", name = name));
            }
            // the same check the import does: what goes out must come back in
            if crate::icons::picture_path(&bytes).is_none() {
                return Err(t!("Not exported: picture {name} {why}", name = name, why = t!("is damaged or no PNG")));
            }
            pictures.insert(name, base64::engine::general_purpose::STANDARD.encode(bytes));
        }
    }
    if pictures.len() > MAX_PICTURES {
        return Err(t!("Not exported: the profile has {n} pictures of its own, at most {max} can go along", n = pictures.len(), max = MAX_PICTURES));
    }
    let text = serde_json::to_string_pretty(&Exported { ctnext_profile: EXPORT_VERSION, profile: p, pictures }).map_err(|e| e.to_string())?;
    if text.len() as u64 > MAX_PROFILE_FILE {
        return Err(t!("Not exported: with its pictures the file would be larger than 20 MB").to_string());
    }
    Ok(text)
}

/// What an imported file brings: the profiles, and the pictures that come with them
/// (stored only once the import is accepted, see `crate::icons::store_picture`).
pub struct Imported {
    pub profiles: Vec<Profile>,
    pub pictures: Vec<Vec<u8>>,
}

/// The profiles in an imported file (an exported profile with its pictures, one profile,
/// or whole settings), checked and put right (12 keys, 6 knobs, numbers within bounds);
/// the error is ready to show.
pub fn profiles_from_file(text: &str) -> Result<Imported, String> {
    let mut pictures = Vec::new();
    let mut found: Vec<Profile> = if let Ok(e) = serde_json::from_str::<Exported>(text) {
        let (p, pics) = with_pictures(e)?;
        pictures = pics;
        vec![p]
    } else {
        match serde_json::from_str::<Profile>(text) {
            Ok(p) => vec![p],
            Err(_) => match serde_json::from_str::<Config>(text) {
                Ok(c) => c.profiles,
                Err(e) => return Err(t!("This is not a CTnext profile: {e}", e = e)),
            },
        }
    };
    if found.len() > 100 {
        return Err(t!("Importing failed: more than 100 profiles in one file").to_string());
    }
    if let Some(why) = found.iter().find_map(Profile::too_big) {
        return Err(t!("Importing failed: {why}", why = why));
    }
    for p in &mut found {
        p.normalise();
    }
    Ok(Imported { profiles: found, pictures })
}

/// A picture's bytes from its base64 text, within the limit (counted after decoding).
pub(super) fn picture_bytes(data: &str) -> Result<Vec<u8>, String> {
    use base64::Engine;
    // a text far longer than any picture allowed: not even decoded
    if data.len() > MAX_PICTURE_BYTES / 3 * 4 + 8 {
        return Err(t!("is larger than 2 MB").to_string());
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| t!("is damaged or no PNG").to_string())?;
    if bytes.len() > MAX_PICTURE_BYTES {
        return Err(t!("is larger than 2 MB").to_string());
    }
    Ok(bytes)
}

/// An exported profile's pictures (each checked to be a PNG CTnext can use) and its keys
/// pointing at where they will be. Nothing is written yet: that happens once the import is
/// accepted. A file from a newer CTnext, or with more than the limits, is refused whole.
pub(super) fn with_pictures(e: Exported) -> Result<(Profile, Vec<Vec<u8>>), String> {
    if e.ctnext_profile != EXPORT_VERSION {
        return Err(t!("This profile was exported by a newer CTnext (format {v}); update CTnext to import it", v = e.ctnext_profile));
    }
    if e.pictures.len() > MAX_PICTURES {
        return Err(t!("Importing failed: more than {max} pictures in the file", max = MAX_PICTURES));
    }
    let mut p = e.profile;
    let mut stored: BTreeMap<String, String> = BTreeMap::new();
    let mut keep = Vec::new();
    for (name, data) in &e.pictures {
        // a damaged or too large picture: the whole file is refused, said out loud (not a
        // profile taken in with keys quietly missing their picture)
        let bytes = picture_bytes(data).map_err(|why| t!("Importing failed: picture {name} {why}", name = name, why = why))?;
        let path = crate::icons::picture_path(&bytes).ok_or_else(|| t!("Importing failed: picture {name} is damaged or no PNG", name = name))?;
        stored.insert(name.clone(), path);
        keep.push(bytes);
    }
    for icon in icons_mut(&mut p) {
        if icon.is_empty() || icon.starts_with("tabler:") {
            continue;
        }
        let name = std::path::Path::new(icon.as_str()).file_name().and_then(|n| n.to_str()).map(String::from);
        // its own picture, now in this Mac's icons folder; one that didn't come along: none
        *icon = name.and_then(|n| stored.get(&n).cloned()).unwrap_or_default();
    }
    Ok((p, keep))
}

/// A profile name no other profile has (profile `skip` aside): `wanted`, else
/// "wanted 2", "wanted 3"… "Naar profiel" goes by name, so names must be unique.
pub fn unique_name(profiles: &[Profile], wanted: &str, skip: Option<usize>) -> String {
    let taken = |n: &str| profiles.iter().enumerate().any(|(i, p)| Some(i) != skip && p.name == n);
    if !taken(wanted) {
        return wanted.to_string();
    }
    // there are fewer profiles than numbers, so one of the first len + 2 is free
    (2..profiles.len() + 3).map(|k| format!("{wanted} {k}")).find(|n| !taken(n)).unwrap_or_else(|| format!("{wanted} {}", profiles.len() + 3))
}

/// Settings from an earlier version may have two profiles with one name: the later
/// ones get a number (buttons that go "to" that name kept going to the first one).
pub fn make_names_unique(profiles: &mut [Profile]) {
    for i in 1..profiles.len() {
        if profiles[..i].iter().any(|p| p.name == profiles[i].name) {
            let name = unique_name(profiles, &profiles[i].name, Some(i));
            profiles[i].name = name;
        }
    }
}

/// Puts profiles from elsewhere (a file) next to `existing`: each gets a name of its own,
/// and their "Naar profiel" buttons that went to one of them follow its new name.
pub fn add_profiles(existing: &mut Vec<Profile>, mut found: Vec<Profile>) {
    let start = existing.len();
    let mut renamed = std::collections::HashMap::new();
    for p in found.drain(..) {
        let old = p.name.clone();
        existing.push(p);
        let at = existing.len() - 1;
        let name = unique_name(existing, &old, Some(at));
        // a button "to Foto" went to the first Foto of the file: it follows that one,
        // whatever later ones with the same name are called now
        renamed.entry(old).or_insert(name.clone());
        existing[at].name = name;
    }
    renamed.retain(|old, new| old != new);
    if renamed.is_empty() {
        return;
    }
    for p in &mut existing[start..] {
        p.for_each_action_mut(&mut |a| {
            if let Action::GotoProfile { name } = a
                && let Some(new) = renamed.get(name)
            {
                *name = new.clone();
            }
        });
    }
}

/// Renames a profile (to a name no other profile has); buttons that go to it ("Naar
/// profiel") follow the new name.
pub fn rename_profile(profiles: &mut [Profile], i: usize, name: &str) {
    let Some(old) = profiles.get(i).map(|p| p.name.clone()) else { return };
    let name = &unique_name(profiles, name, Some(i));
    profiles[i].name = name.to_string();
    for p in profiles.iter_mut() {
        p.for_each_action_mut(&mut |a| {
            if let Action::GotoProfile { name: n } = a
                && *n == old
            {
                *n = name.to_string();
            }
        });
    }
}

/// Calls `f` with each action of a key, knob, page or profile (not the steps inside
/// macros), and where it is ("Pagina 1 · toets 3 met Fn").
pub type Visit<'a> = dyn FnMut(String, &mut Action) + 'a;

impl KeyBinding {
    /// No name, picture or action: nothing is lost when it is covered or cleared.
    pub fn is_empty(&self) -> bool {
        self.label.is_empty()
            && self.icon.is_empty()
            && self.action == Action::None
            && self.fn_action == Action::None
            && self.second.is_none()
            && self.more.is_empty()
    }

    pub fn for_each_top(&mut self, place: &str, f: &mut Visit) {
        f(place.to_string(), &mut self.action);
        f(t!("{place} with Fn", place = place), &mut self.fn_action);
        for (i, s) in self.other_states_mut().enumerate() {
            match i {
                0 => f(t!("{place}, second state", place = place), &mut s.action),
                _ => f(t!("{place}, state {n}", place = place, n = i + 2), &mut s.action),
            }
        }
    }
}

impl KnobBinding {
    pub fn for_each_top(&mut self, place: &str, f: &mut Visit) {
        f(t!("{place} left", place = place), &mut self.left);
        f(t!("{place} right", place = place), &mut self.right);
        f(t!("{place} press", place = place), &mut self.press);
        // (with Fn held: judged, bounded and followed like the others)
        f(t!("{place} left with Fn", place = place), &mut self.fn_left);
        f(t!("{place} right with Fn", place = place), &mut self.fn_right);
        f(t!("{place} press with Fn", place = place), &mut self.fn_press);
    }
}

/// One action of outside settings to be judged: where it sits and what it does.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub place: String,
    pub what: String,
}

/// Every action (or macro) that starts something, with its place and real detail.
pub fn review(visit: &mut dyn FnMut(&mut Visit)) -> Vec<Finding> {
    let mut out = Vec::new();
    visit(&mut |place, a| {
        if a.needs_review() {
            out.push(Finding { place, what: a.full_detail() })
        }
    });
    out
}

/// So many findings are listed in a question, and so many characters of each: a question
/// taller than the screen cannot be read.
pub const REVIEW_LISTED: usize = 10;
pub const REVIEW_DETAIL: usize = 400;

/// The findings as a question lists them, and whether all of them is in it. When it is
/// not, a question must not offer to take them: a yes would cover what was not shown.
pub fn review_listing(found: &[Finding]) -> (String, bool) {
    let mut text = String::new();
    let mut whole = found.len() <= REVIEW_LISTED;
    for f in found.iter().take(REVIEW_LISTED) {
        let detail: String = f.what.chars().take(REVIEW_DETAIL).collect();
        let cut = detail.len() < f.what.len();
        whole &= !cut;
        text.push_str(&format!("\n{}\n{detail}{}\n", f.place, if cut { "…" } else { "" }));
    }
    if found.len() > REVIEW_LISTED {
        text.push_str(&format!("\n{}\n", t!("… and {n} more that do not fit here.", n = found.len() - REVIEW_LISTED)));
    }
    (text, whole)
}

/// Takes those out: such an action, or the whole macro it is in, does nothing then.
pub fn drop_reviewed(visit: &mut dyn FnMut(&mut Visit)) {
    visit(&mut |_, a| {
        if a.needs_review() {
            *a = Action::None
        }
    });
}
