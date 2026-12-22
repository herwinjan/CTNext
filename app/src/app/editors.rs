//! The editors on the right: what a key, button or knob does, its picture and pickers.

use super::*;

/// Lists the editors pick from: installed apps and Raycast commands.
pub struct Catalog {
    pub apps: Vec<catalog::AppEntry>,
    pub rc_cmds: Vec<catalog::RaycastCommand>,
    pub rc_scripts: Vec<catalog::RaycastScript>,
}

impl Catalog {
    pub fn load() -> Catalog {
        Catalog { apps: catalog::list_apps(), rc_cmds: catalog::list_raycast_commands(), rc_scripts: catalog::list_raycast_scripts() }
    }
}

/// What the plug-in key name needs to know.
pub(super) struct Ed<'a> {
    /// The plug-in settings of the page being edited.
    pub(super) page_plugins: &'a std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
}

pub(super) const REC_ID: &str = "ctnext-recording";
pub(super) const REC_RESULT: &str = "ctnext-recorded";

/// Turns a pressed key plus modifiers into "cmd+shift+z" style text.
pub(super) fn shortcut_from(key: egui::Key, m: egui::Modifiers) -> Option<String> {
    let name = key.name().to_lowercase();
    let name = match name.as_str() {
        "minus" => "-",
        "equals" | "plus" => "=",
        "comma" => ",",
        "period" => ".",
        "semicolon" => ";",
        "slash" => "/",
        "backslash" => "\\",
        "openbracket" => "[",
        "closebracket" => "]",
        "backtick" => "`",
        "quote" => "'",
        "enter" => "return",
        "delete" => "forwarddelete",
        other => other,
    }
    .to_string();
    actions::key_known(&name).then_some(())?;
    let mut parts = Vec::new();
    if m.ctrl {
        parts.push("ctrl");
    }
    if m.alt {
        parts.push("alt");
    }
    if m.shift {
        parts.push("shift");
    }
    if m.mac_cmd {
        parts.push("cmd");
    }
    let mut s = parts.join("+");
    if !s.is_empty() {
        s.push('+');
    }
    s.push_str(&name);
    Some(s)
}

/// Catches the next key combination while recording (called before the panels).
pub(super) fn capture_recording(ctx: &egui::Context) {
    let rec_id = egui::Id::NULL.with(REC_ID);
    if ctx.data(|d| d.get_temp::<String>(rec_id)).is_none() {
        return;
    }
    let found = ctx.input_mut(|i| {
        let mut found: Option<String> = None;
        i.events.retain(|e| match e {
            egui::Event::Key { key, physical_key, pressed, modifiers, .. } => {
                if *pressed && found.is_none() {
                    found = shortcut_from(physical_key.unwrap_or(*key), *modifiers);
                }
                false
            }
            egui::Event::Copy => {
                found.get_or_insert("cmd+c".into());
                false
            }
            egui::Event::Cut => {
                found.get_or_insert("cmd+x".into());
                false
            }
            egui::Event::Paste(_) => {
                found.get_or_insert("cmd+v".into());
                false
            }
            egui::Event::Text(_) => false,
            _ => true,
        });
        found
    });
    if let Some(f) = found {
        ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with(REC_RESULT), f));
    }
}

/// Choose an app: a searchable list of installed apps plus "Open…" for
/// apps elsewhere. `none` adds a first entry that clears the choice.
pub(super) fn app_picker(ui: &mut egui::Ui, id: &str, value: &mut String, cat: &Catalog, none: Option<&str>) -> bool {
    let mut changed = false;
    let mut items: Vec<(String, String)> = Vec::new();
    if let Some(n) = none {
        items.push((n.to_string(), String::new()));
    }
    let offset = items.len();
    items.extend(cat.apps.iter().map(|a| (a.name.clone(), a.place.to_string())));
    let shown = if value.trim().is_empty() { none.unwrap_or(t!("Choose an app")).to_string() } else { catalog::app_display(value) };
    let width = ui.available_width() - 80.0;
    ui.horizontal(|ui| {
        if let Some(i) = search_picker(ui, id, &shown, width, &items) {
            *value = if i < offset { String::new() } else { cat.apps[i - offset].path.clone() };
            changed = true;
        }
        if ui.button(t!("Open…")).on_hover_text(t!("Choose an app somewhere else")).clicked() {
            let start = if std::path::Path::new("/Applications").exists() { "/Applications" } else { "/" };
            if let Some(p) =
                rfd::FileDialog::new().set_title(t!("Choose an app")).set_directory(start).add_filter(t!("Application"), &["app", "exe"]).pick_file()
            {
                *value = p.to_string_lossy().to_string();
                changed = true;
            }
        }
    });
    if value.contains('/') {
        ui.label(egui::RichText::new(value.as_str()).small().color(Color32::GRAY));
    }
    changed
}

/// A drop-down with a search field. Returns the index picked.
pub(super) fn search_picker(ui: &mut egui::Ui, id: &str, selected: &str, width: f32, items: &[(String, String)]) -> Option<usize> {
    let mut picked = None;
    let filter_id = egui::Id::NULL.with((id, "filter"));
    egui::ComboBox::from_id_salt(id).width(width).height(340.0).selected_text(selected).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(
        ui,
        |ui| {
            let mut filter = ui.data(|d| d.get_temp::<String>(filter_id)).unwrap_or_default();
            let r = ui.add(egui::TextEdit::singleline(&mut filter).hint_text(t!("🔍 search…")).desired_width(f32::INFINITY));
            if !r.has_focus() && filter.is_empty() {
                r.request_focus();
            }
            ui.data_mut(|d| d.insert_temp(filter_id, filter.clone()));
            let f = filter.to_lowercase();
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                let mut shown = 0;
                for (i, (label, sub)) in items.iter().enumerate() {
                    if !f.is_empty() && !label.to_lowercase().contains(&f) && !sub.to_lowercase().contains(&f) {
                        continue;
                    }
                    shown += 1;
                    let text = egui::RichText::new(label.as_str());
                    let resp = ui.horizontal(|ui| {
                        let b = ui.selectable_label(label == selected, text);
                        ui.label(egui::RichText::new(sub.as_str()).small().color(Color32::GRAY));
                        b
                    });
                    if resp.inner.clicked() {
                        picked = Some(i);
                        ui.data_mut(|d| d.remove::<String>(filter_id));
                        ui.close();
                    }
                }
                if shown == 0 {
                    ui.label(egui::RichText::new(t!("Nothing found")).color(Color32::GRAY));
                }
            });
        },
    );
    picked
}

/// The kind "Plug-in" (in the menu: the installed plug-ins themselves).
pub(super) const PLUGIN_KIND: usize = 32;

/// The kinds of action by group, most used first. ("Nog niet beschikbaar" is never offered.)
pub(super) const KIND_GROUPS: &[(&str, &[usize])] = &[
    ("KEYS AND MOUSE", &[1, 2, 24, 22, 25, 37, 8]),
    ("APPS AND WEB", &[3, 38, 4, 5]),
    ("RAYCAST", &[13, 14]),
    ("MEDIA AND SOUND", &[18, 6, 29, 7, 40, 41]),
    ("MAC", &[21, 36]),
    ("LIGHTROOM", &[15]),
    ("FINAL CUT PRO", &[33, 34]),
    ("DAVINCI RESOLVE", &[35]),
    ("PREMIERE PRO", &[44]),
    ("PLUG-INS", &[32]),
    ("CONSOLE", &[9, 10, 11, 42, 17, 23, 43, 30, 28, 31, 27, 12, 26, 39]),
    ("OTHER", &[19, 20, 45, 0]),
];

/// A symbol for a kind of action (index into Action::KINDS).
pub(super) fn kind_symbol(kind: usize) -> &'static str {
    match kind {
        0 => "∅",
        1 => "⌘",
        2 => "✏",
        3 => "🚀",
        4 => "🌐",
        5 => "$",
        6 => "🔉",
        7 => "🔇",
        8 => "↕",
        9 => "➡",
        10 => "⬅",
        11 => "#",
        12 => "☀",
        13 | 14 => "⚡",
        15 => "📷",
        16 => "⚠",
        17 => "◎",
        18 => "⏯",
        19 => "⛓",
        20 => "⏱",
        21 => "🖥",
        22 => "🌐",
        23 => "◉",
        43 => "⌂",
        45 => "↶",
        24 => "⇧",
        25 => "🖱",
        26 => "🕐",
        27 => "⌨",
        28 => "🏠",
        29 => "🔊",
        30 => "⇄",
        31 => "↩",
        32 => "🧩",
        33 => "🎨",
        34 => "✨",
        35 => "🎨",
        36 => "📋",
        37 => "👆",
        38 => "📄",
        39 => "⏲",
        40 => "🎧",
        41 => "🔔",
        42 => "👁",
        44 => "🎬",
        _ => "•",
    }
}

type Settings = std::collections::BTreeMap<String, String>;

/// One setting of a plug-in (of an action or a page): a list, a whole number or a
/// text. `context`: the page settings a list depends on (the device, say);
/// `empty`: the name of "nothing chosen here" (for lists that may stay empty).
pub(super) fn plugin_param(
    ui: &mut egui::Ui,
    id: &str,
    m: &crate::plugins::Manifest,
    p: &crate::plugins::Param,
    value: &mut String,
    context: &Settings,
    empty: Option<String>,
) -> bool {
    use crate::plugins::{Choice, Choices};
    let mut changed = false;
    match p.kind.as_str() {
        "number" => {
            let start = p.default.trim().parse::<f64>().unwrap_or(0.0);
            let mut n = value.trim().parse::<f64>().unwrap_or(start).round() as i64;
            let (lo, hi) = (p.min.unwrap_or(-1000.0).round() as i64, p.max.unwrap_or(1000.0).round() as i64);
            let r = ui.add(egui::DragValue::new(&mut n).range(lo..=hi).speed(0.2));
            let text = n.to_string();
            if (r.changed() || value.is_empty()) && *value != text {
                *value = text;
                changed = true;
            }
        }
        "text" => changed |= ui.add(egui::TextEdit::singleline(value).desired_width(ui.available_width() - 8.0)).changed(),
        _ => {
            let (items, note): (Vec<Choice>, Option<String>) = if p.choices.is_empty() {
                (p.options.iter().map(|o| Choice { value: o.value.clone(), label: m.tr(&o.label).to_string(), short: String::new() }).collect(), None)
            } else {
                match crate::plugins::choices(&m.id, &p.choices, context) {
                    Choices::Ready(v) => (v, None),
                    Choices::Loading => {
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
                        (Vec::new(), None)
                    }
                    Choices::Failed(e) => {
                        ui.ctx().request_repaint_after(std::time::Duration::from_secs(3));
                        (Vec::new(), Some(e))
                    }
                }
            };
            if value.is_empty() && empty.is_none() && p.default.is_empty() {
                // nothing chosen yet: say so
            } else if value.is_empty() && empty.is_none() {
                *value = p.default.clone();
                changed = true;
            }
            let loading = items.is_empty() && note.is_none() && !p.choices.is_empty();
            let shown = if loading {
                t!("Loading…").to_string()
            } else if value.is_empty() {
                empty.clone().unwrap_or_else(|| t!("Choose").to_string())
            } else {
                items.iter().find(|c| c.value == *value).map(|c| c.label.clone()).unwrap_or_else(|| value.clone())
            };
            egui::ComboBox::from_id_salt(id).width(ui.available_width() - 8.0).truncate().height(420.0).selected_text(shown).show_ui(ui, |ui| {
                // a list from a plug-in (all items of a Home Assistant…) or a long one
                // gets a search field: by name and by id ("sensor.p1_meter_power")
                let search_id = egui::Id::NULL.with((id, "search"));
                let mut search: String = ui.data_mut(|d| d.get_temp(search_id)).unwrap_or_default();
                if !p.choices.is_empty() || items.len() > 12 {
                    let field = ui.add(egui::TextEdit::singleline(&mut search).hint_text(t!("Search")).desired_width(f32::INFINITY));
                    if field.changed() {
                        ui.data_mut(|d| d.insert_temp(search_id, search.clone()));
                    }
                    if !field.has_focus() && search.is_empty() {
                        field.request_focus();
                    }
                }
                if let Some(e) = &empty {
                    changed |= ui.selectable_value(value, String::new(), e).changed();
                }
                let wanted = search.to_lowercase();
                let mut hits =
                    items.iter().filter(|c| wanted.is_empty() || c.label.to_lowercase().contains(&wanted) || c.value.to_lowercase().contains(&wanted));
                for c in hits.by_ref().take(400) {
                    changed |= ui.selectable_value(value, c.value.clone(), &c.label).changed();
                }
                let more = hits.count();
                if more > 0 {
                    ui.label(egui::RichText::new(t!("{n} more: search to find them", n = more)).small().color(Color32::GRAY));
                }
                if items.is_empty() && note.is_none() && !loading {
                    ui.label(egui::RichText::new(t!("Nothing to choose")).small().color(Color32::GRAY));
                }
            });
            if let Some(n) = note {
                ui.label(egui::RichText::new(n).small().color(Color32::GRAY));
            }
        }
    }
    changed
}

/// The name a plug-in action gives its key: the key name of what is chosen in its first
/// list from the plug-in (a scene, a favourite, a source…), when that list is known.
pub(super) fn plugin_key_name(a: &Action, ed: &Ed) -> Option<String> {
    let Action::Plugin { plugin, action, params, .. } = a else { return None };
    let m = crate::plugins::manifest(plugin)?;
    let spec = m.action(action)?;
    let p = spec.params.iter().find(|p| !p.choices.is_empty())?;
    let value = params.get(&p.id).filter(|v| !v.is_empty())?;
    let mut context = ed.page_plugins.get(plugin.as_str()).cloned().unwrap_or_default();
    for s in &m.page_settings {
        if let Some(v) = params.get(&s.id).filter(|v| !v.is_empty()) {
            context.insert(s.id.clone(), v.clone());
        }
    }
    match crate::plugins::choices(plugin, &p.choices, &context) {
        crate::plugins::Choices::Ready(items) => items.iter().find(|c| c.value == *value).map(|c| c.key_name().to_string()),
        _ => None,
    }
}

/// Keys used everywhere, one click each under the key field.
pub(super) const QUICK_KEYS: &[(&str, &str)] = &[
    ("Undo", "cmd+z"),
    ("Redo", "cmd+shift+z"),
    ("Cut", "cmd+x"),
    ("Copy", "cmd+c"),
    ("Paste", "cmd+v"),
    ("Save", "cmd+s"),
    ("Delete", "delete"),
    ("Space", "space"),
    ("Enter", "return"),
    ("Esc", "escape"),
    ("←", "left"),
    ("→", "right"),
    ("↑", "up"),
    ("↓", "down"),
    ("Zoom +", "cmd+="),
    ("Zoom −", "cmd+-"),
];

/// Textures of icon files for the editor, made once.
#[derive(Clone, Default)]
pub(super) struct IconTextures(Arc<Mutex<HashMap<String, Option<egui::TextureHandle>>>>);

pub(super) fn icon_texture(ui: &egui::Ui, path: &str, white: bool) -> Option<egui::TextureHandle> {
    let store = ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<IconTextures>(egui::Id::NULL.with("icon-tex")).clone());
    let mut map = store.0.lk();
    let key = format!("{path}|{white}");
    map.entry(key.clone())
        .or_insert_with(|| {
            let img = crate::icons::load(path)?;
            let mut px = img.px.clone();
            if white {
                for p in px.chunks_mut(4) {
                    p[0] = 255;
                    p[1] = 255;
                    p[2] = 255;
                }
            }
            Some(ui.ctx().load_texture(key, egui::ColorImage::from_rgba_unmultiplied([img.w, img.h], &px), egui::TextureOptions::LINEAR))
        })
        .clone()
}

pub(super) const LAYOUTS: [(crate::config::WheelLayout, &str); 8] = [
    (crate::config::WheelLayout::List, "List of sliders"),
    (crate::config::WheelLayout::Halves, "2 areas (top, bottom)"),
    (crate::config::WheelLayout::Thirds, "3 areas side by side"),
    (crate::config::WheelLayout::Grid, "4 areas (grid)"),
    (crate::config::WheelLayout::Cross, "4 areas (cross)"),
    (crate::config::WheelLayout::Clock, "Clock with date"),
    (crate::config::WheelLayout::Info, "Time, date and moon phase"),
    (crate::config::WheelLayout::Colour, "Colour wheel (Final Cut Pro)"),
];

pub(super) fn zone_names(layout: crate::config::WheelLayout) -> &'static [&'static str] {
    use crate::config::WheelLayout::*;
    match layout {
        List | Clock | Info | Colour => &[],
        Halves => &["Top", "Bottom"],
        Thirds => &["Left", "Middle", "Right"],
        Grid => &["Top left", "Top right", "Bottom left", "Bottom right"],
        Cross => &["Top", "Right", "Bottom", "Left"],
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_kind_of_action_is_in_one_group() {
        let mut seen = vec![0; crate::config::Action::KINDS.len()];
        for (_, kinds) in super::KIND_GROUPS {
            for &k in *kinds {
                seen[k] += 1;
            }
        }
        for (k, n) in seen.iter().enumerate() {
            // 16: an original command not linked yet, never picked by hand
            let want = if k == 16 { 0 } else { 1 };
            assert_eq!(*n, want, "{}", crate::config::Action::KINDS[k]);
        }
    }
}
