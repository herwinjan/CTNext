//! Copy and paste the settings of a key, button, knob, the wheel or a whole page,
//! through the Mac's own clipboard (as text, so it can also be kept or sent on).
//! A setting only goes back onto the same kind of control.

use super::*;
use serde::{Deserialize, Serialize};

/// What is on the clipboard: one setting with everything in it (several actions,
/// waits, the Fn action...).
#[derive(Serialize, Deserialize)]
#[serde(tag = "soort", content = "instelling")]
pub(super) enum Clip {
    Schermtoets(KeyBinding),
    RondeKnop(KeyBinding),
    VierkanteKnop(KeyBinding),
    Draaiknop(KnobBinding),
    Draaiwiel(KnobBinding),
    Pagina(Page),
}

/// The text form: marked as CTnext's, so other text on the clipboard is left alone.
#[derive(Serialize, Deserialize)]
struct Text {
    ctnext: u32,
    #[serde(flatten)]
    clip: Clip,
}

impl Clip {
    fn kind(&self) -> &'static str {
        match self {
            Clip::Schermtoets(_) => t!("a touch key"),
            Clip::RondeKnop(_) => t!("a round button"),
            Clip::VierkanteKnop(_) => t!("a square button"),
            Clip::Draaiknop(_) => t!("a knob"),
            Clip::Draaiwiel(_) => t!("the wheel"),
            Clip::Pagina(_) => t!("a page"),
        }
    }

    pub(super) fn to_text(&self) -> String {
        serde_json::to_string_pretty(&Text { ctnext: 1, clip: Clip::clone_of(self) }).unwrap_or_default()
    }

    fn clone_of(c: &Clip) -> Clip {
        // (Clip holds plain data; a JSON round trip copies it without deriving Clone everywhere)
        serde_json::from_value(serde_json::to_value(c).unwrap_or_default()).unwrap_or(Clip::Pagina(Page::empty("", [0, 0, 0])))
    }

    /// A CTnext setting from clipboard text; None for any other text (or one from
    /// a newer CTnext that this one can't read right).
    pub(super) fn from_text(text: &str) -> Option<Clip> {
        if text.len() as u64 > CLIPBOARD_MAX {
            return None;
        }
        let mut clip = serde_json::from_str::<Text>(text.trim()).ok().filter(|t| t.ctnext == 1)?.clip;
        // the same checks as for a file: 12 keys and 6 knobs, numbers within bounds
        match &mut clip {
            Clip::Pagina(p) => p.normalise(),
            Clip::Schermtoets(k) | Clip::RondeKnop(k) | Clip::VierkanteKnop(k) => k.normalise_states(),
            _ => {}
        }
        // pictures of earlier versions become Tabler icons
        let fix = |icon: &mut String| {
            if let Some(new) = crate::symbols::modernise(icon) {
                *icon = new;
            }
        };
        match &mut clip {
            Clip::Schermtoets(k) | Clip::RondeKnop(k) | Clip::VierkanteKnop(k) => {
                fix(&mut k.icon);
                k.other_states_mut().for_each(|s| fix(&mut s.icon));
            }
            Clip::Draaiknop(k) | Clip::Draaiwiel(k) => fix(&mut k.icon),
            Clip::Pagina(p) => {
                p.keys.iter_mut().for_each(|k| fix(&mut k.icon));
                p.keys.iter_mut().flat_map(KeyBinding::other_states_mut).for_each(|s| fix(&mut s.icon));
                p.knobs.iter_mut().for_each(|k| fix(&mut k.icon));
            }
        }
        Some(clip)
    }

    fn for_each_top(&mut self, place: &str, f: &mut crate::config::Visit) {
        match self {
            Clip::Schermtoets(k) | Clip::RondeKnop(k) | Clip::VierkanteKnop(k) => k.for_each_top(place, f),
            Clip::Draaiknop(k) | Clip::Draaiwiel(k) => k.for_each_top(place, f),
            Clip::Pagina(p) => p.for_each_top(place, f),
        }
    }
}

/// Where pasted settings go: fixed when the paste is asked for, so a page or profile
/// change meanwhile (from the console) can't send them elsewhere.
#[derive(Clone, PartialEq)]
pub(super) struct Dest {
    pub(super) profile: usize,
    pub(super) page: usize,
    pub(super) bank: usize,
    /// all profiles as they were (everything in them): when anything changed
    /// meanwhile, the same numbers may point elsewhere, so the paste is off
    layout: u64,
}

/// The place a question was asked for is still the one on screen, as it was: same
/// profile, page and knob page, and nothing changed.
pub(super) fn still_here(asked: &Dest, now: &Dest) -> bool {
    asked == now
}

/// A fingerprint of all profiles, everything in them: two pages with the same name
/// but other buttons, swapped, give another one.
fn layout_of(profiles: &[Profile]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    serde_json::to_vec(profiles).unwrap_or_default().hash(&mut h);
    h.finish()
}

/// Settings from outside (a file, the clipboard) on their way in.
pub(super) enum Incoming {
    Control(Dest, Control, Box<Clip>),
    /// a page to put after page `Dest::page`
    Page(Dest, Page),
    /// profiles from a file, where from, and the pictures they bring (stored only when taken)
    Profiles(Vec<Profile>, String, Vec<Vec<u8>>),
}

impl Incoming {
    fn for_each_top(&mut self, f: &mut crate::config::Visit) {
        match self {
            Incoming::Control(_, c, clip) => clip.for_each_top(&c.name(), f),
            Incoming::Page(_, p) => p.for_each_top(t!("Pasted page · "), f),
            Incoming::Profiles(list, _, _) => {
                for p in list {
                    let name = format!("{}: ", p.name);
                    p.for_each_top(&name, f)
                }
            }
        }
    }

    /// What it would start, with where and what exactly.
    pub(super) fn review(&mut self) -> Vec<crate::config::Finding> {
        crate::config::review(&mut |f| self.for_each_top(f))
    }

    fn drop_reviewed(&mut self) {
        crate::config::drop_reviewed(&mut |f| self.for_each_top(f));
    }
}

/// The Mac's clipboard.
fn clipboard_set(text: &str) -> Result<(), String> {
    use std::io::Write;
    let mut child = std::process::Command::new("pbcopy").stdin(std::process::Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    child.stdin.take().ok_or(t!("clipboard not reachable"))?.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    child.wait().map_err(|e| e.to_string())?;
    Ok(())
}

/// Most that is read from the clipboard: a CTnext setting is far smaller.
const CLIPBOARD_MAX: u64 = 5_000_000;

/// The clipboard's text, read no further than `CLIPBOARD_MAX`: anything larger is no
/// CTnext setting and is not taken in at all.
fn clipboard_get() -> String {
    use std::io::Read;
    let Ok(mut child) = std::process::Command::new("pbpaste").stdout(std::process::Stdio::piped()).spawn() else { return String::new() };
    let mut text = Vec::new();
    let read = child.stdout.take().map(|out| out.take(CLIPBOARD_MAX + 1).read_to_end(&mut text));
    if text.len() as u64 > CLIPBOARD_MAX {
        let _ = child.kill();
    }
    let _ = child.wait();
    if read.is_none_or(|r| r.is_err()) || text.len() as u64 > CLIPBOARD_MAX {
        return String::new();
    }
    String::from_utf8_lossy(&text).to_string()
}

impl CtnextApp {
    /// What a control holds now, as a clip.
    fn clip_of(&self, c: Control) -> Option<Clip> {
        let p = self.prof();
        Some(match c {
            Control::Key(i) => Clip::Schermtoets(p.pages.get(self.page)?.keys.get(i as usize)?.clone()),
            Control::Round(i) => Clip::RondeKnop(p.round.get(i as usize)?.clone()),
            Control::Square(i) => Clip::VierkanteKnop(p.square.get(i as usize)?.clone()),
            Control::Knob(i) => Clip::Draaiknop(p.knob_pages().get(self.knob_bank())?.knobs.get(i as usize)?.clone()),
            Control::Wheel => Clip::Draaiwiel(p.wheel.clone()),
            Control::Unknown(_) => return None,
        })
    }

    pub(super) fn copy_control(&mut self, c: Control) {
        let Some(clip) = self.clip_of(c) else { return };
        let text = clip.to_text();
        match clipboard_set(&text) {
            Ok(()) => {
                self.own_clip = Some(text);
                self.log(t!("{p0} copied", p0 = c.name()))
            }
            Err(e) => self.log(t!("Copying failed: {e}", e = e)),
        }
    }

    /// Pastes onto a control of the same kind; says so when the kinds differ.
    pub(super) fn paste_control(&mut self, c: Control, now: f64) {
        let text = clipboard_get();
        let Some(clip) = Clip::from_text(&text) else {
            self.log(t!("There is no CTnext setting on the clipboard"));
            return;
        };
        let dest = self.dest();
        self.receive_pasted(Incoming::Control(dest, c, Box::new(clip)), &text, now);
    }

    /// Here, now: the profile, page and knob page on screen.
    pub(super) fn dest(&self) -> Dest {
        Dest { profile: self.profile, page: self.page, bank: self.knob_bank(), layout: layout_of(&self.cfg.profiles) }
    }

    /// The place still there as it was? (Profiles and pages can be removed, added,
    /// renamed or moved meanwhile; then it is not pasted at all.)
    pub(super) fn dest_ok(&self, d: &Dest) -> bool {
        layout_of(&self.cfg.profiles) == d.layout && self.cfg.profiles.get(d.profile).is_some_and(|p| d.page < p.pages.len() && d.bank < p.knob_pages().len())
    }

    fn place_clip(&mut self, d: Dest, c: Control, clip: Clip, now: f64) {
        if !self.dest_ok(&d) {
            return self.log(t!("Not pasted: the profiles or pages changed meanwhile; paste it again"));
        }
        let (pi, page, bank) = (d.profile, d.page, d.bank);
        let p = &mut self.cfg.profiles[pi];
        let placed = match (c, clip) {
            (Control::Key(i), Clip::Schermtoets(k)) => p.pages.get_mut(page).and_then(|pg| pg.keys.get_mut(i as usize)).map(|t| *t = k).is_some(),
            (Control::Round(i), Clip::RondeKnop(k)) => p.round.get_mut(i as usize).map(|t| *t = k).is_some(),
            (Control::Square(i), Clip::VierkanteKnop(k)) => p.square.get_mut(i as usize).map(|t| *t = k).is_some(),
            (Control::Knob(i), Clip::Draaiknop(k)) => p.knob_pages_mut().get_mut(bank).and_then(|pg| pg.knobs.get_mut(i as usize)).map(|t| *t = k).is_some(),
            (Control::Wheel, Clip::Draaiwiel(k)) => {
                p.wheel = k;
                true
            }
            (_, clip) => {
                self.log(t!("The clipboard holds {p0}; it only fits the same kind, not {p1}.", p0 = clip.kind(), p1 = c.name().to_lowercase()));
                return;
            }
        };
        if placed {
            // links to pages this profile doesn't have do nothing
            self.cfg.profiles[pi].fix_links();
            self.changed(now);
            self.log(t!("Pasted onto {p0}", p0 = c.name().to_lowercase()));
        }
    }

    pub(super) fn copy_page(&mut self, i: usize) {
        let Some(page) = self.prof().pages.get(i).cloned() else { return };
        let name = page.name.clone();
        let text = Clip::Pagina(page).to_text();
        match clipboard_set(&text) {
            Ok(()) => {
                self.own_clip = Some(text);
                self.log(t!("Page \"{name}\" copied", name = name))
            }
            Err(e) => self.log(t!("Copying failed: {e}", e = e)),
        }
    }

    /// Pastes a copied page as a new page after page `after`.
    pub(super) fn paste_page(&mut self, after: usize, now: f64) {
        let text = clipboard_get();
        match Clip::from_text(&text) {
            Some(Clip::Pagina(page)) => {
                let mut dest = self.dest();
                dest.page = after;
                self.receive_pasted(Incoming::Page(dest, page), &text, now)
            }
            Some(other) => self.log(t!("The clipboard holds {p0}, not a page", p0 = other.kind())),
            None => self.log(t!("There is no CTnext page on the clipboard")),
        }
    }
}

impl CtnextApp {
    fn place_page(&mut self, d: Dest, page: Page, now: f64) {
        if !self.dest_ok(&d) {
            return self.log(t!("Not pasted: the profiles or pages changed meanwhile; paste it again"));
        }
        if self.cfg.profiles[d.profile].pages.len() >= crate::config::MAX_PAGES {
            return self.log(t!("Not pasted: a profile has at most {p0} pages", p0 = crate::config::MAX_PAGES));
        }
        let at = (d.page + 1).min(self.cfg.profiles[d.profile].pages.len());
        // pages after it move one up: keep the links to them right
        self.cfg.profiles[d.profile].insert_page(at, page);
        if self.profile == d.profile {
            self.set_page(at);
        }
        self.changed(now);
        self.log(t!("Page pasted"));
    }

    /// Where it goes, in words, for the question.
    fn dest_text(&self, incoming: &Incoming) -> String {
        let profile = |d: &Dest| self.cfg.profiles.get(d.profile).map(|p| p.name.clone()).unwrap_or_default();
        match incoming {
            Incoming::Control(d, c, _) => {
                let page = self
                    .cfg
                    .profiles
                    .get(d.profile)
                    .and_then(|p| match c {
                        Control::Key(_) => p.pages.get(d.page).map(|x| t!(", page {p0} ({p1})", p0 = d.page + 1, p1 = x.name)),
                        Control::Knob(_) => p.knob_pages().get(d.bank).map(|x| t!(", knob page {p0} ({p1})", p0 = d.bank + 1, p1 = x.name)),
                        _ => None,
                    })
                    .unwrap_or_default();
                t!("Goes onto: {p0} in profile \"{p1}\"{page}", p0 = c.name().to_lowercase(), p1 = profile(d), page = page)
            }
            Incoming::Page(d, _) => t!("Comes as a new page after page {p0} in profile \"{p1}\"", p0 = d.page + 1, p1 = profile(d)),
            Incoming::Profiles(list, from, _) => t!("{p0} profile(s) from {from}", p0 = list.len(), from = from),
        }
    }

    fn place(&mut self, incoming: Incoming, now: f64) {
        match incoming {
            Incoming::Control(d, c, clip) => self.place_clip(d, c, *clip, now),
            Incoming::Page(d, page) => self.place_page(d, page, now),
            Incoming::Profiles(list, from, pictures) => {
                // taken in: now its pictures are kept too (not before: a cancelled import leaves nothing)
                let lost = pictures.iter().filter(|b| crate::icons::store_picture(b).is_none()).count();
                if lost > 0 {
                    self.log(t!("{n} pictures could not be stored", n = lost));
                }
                self.add_profiles(list, &from, now)
            }
        }
    }

    /// What was pasted: your own copy, made in this CTnext and still unchanged on the
    /// clipboard, goes straight in (it is already in your settings); anything else is
    /// from outside.
    fn receive_pasted(&mut self, incoming: Incoming, text: &str, now: f64) {
        if !text.is_empty() && self.own_clip.as_deref() == Some(text) {
            self.place(incoming, now);
        } else {
            self.receive(incoming, now);
        }
    }

    /// Settings from outside: straight in, unless they start programs; then the
    /// person decides first (see `incoming_window`).
    pub(super) fn receive(&mut self, mut incoming: Incoming, now: f64) {
        if incoming.review().is_empty() {
            self.place(incoming, now);
        } else {
            self.incoming = Some(incoming);
        }
    }

    /// "Dit start programma's": keep those actions, leave them out, or stop (see `ask_outside`).
    pub(super) fn incoming_window(&mut self, now: f64) {
        let Some(mut incoming) = self.incoming.take() else { return };
        let found = incoming.review();
        let dest = self.dest_text(&incoming);
        let what = match incoming {
            Incoming::Control(..) => t!("This pasted setting"),
            Incoming::Page(..) => t!("This pasted page"),
            Incoming::Profiles(..) => t!("This profile"),
        };
        match ask_outside(what, &dest, &found) {
            Some(true) => self.place(incoming, now),
            Some(false) => {
                incoming.drop_reviewed();
                self.place(incoming, now);
            }
            None => self.log(t!("Nothing taken over")),
        }
    }
}

/// Asks about actions that start something in settings from outside CTnext: Some(true)
/// with them, Some(false) without them, None nothing at all. Asked in a window of macOS
/// itself; the safe answer is the first button. When not all of them fit in the window,
/// taking them is not offered: a yes would cover what was not shown.
pub(super) fn ask_outside(what: &str, dest: &str, found: &[crate::config::Finding]) -> Option<bool> {
    let n = found.len();
    let intro = if n == 1 {
        t!(
            "{what} comes from outside CTnext and contains 1 action that starts an app, command, script, link or Raycast command, or works through a plug-in.",
            what = what
        )
    } else {
        t!(
            "{what} comes from outside CTnext and contains {n} actions that start an app, command, script, link or Raycast command, or work through a plug-in.",
            what = what,
            n = n
        )
    };
    let mut text = format!(
        "{intro} {}\n\n{dest}\n",
        t!("Below is what really happens (names given by the maker say nothing). Only take them over if you know what they do.")
    );
    let (listing, whole) = crate::config::review_listing(found);
    text.push_str(&listing);
    text.push_str(&format!("\n{}", t!("Without: those buttons (and macros with such a step) then do nothing; the rest does come in.")));
    if !whole {
        text.push_str(&format!(
            "\n\n{}",
            t!("Not all of them fit in this window, so they cannot be taken over here. Take the rest without them, and set the ones you want yourself.")
        ));
    }
    let (without, with, cancel) = (t!("Without these actions").to_string(), t!("With these actions too").to_string(), t!("Cancel").to_string());
    let buttons = if whole {
        rfd::MessageButtons::YesNoCancelCustom(without.clone(), with.clone(), cancel)
    } else {
        rfd::MessageButtons::OkCancelCustom(without.clone(), cancel)
    };
    let answer = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title(t!("Actions that start something"))
        .set_description(text)
        .set_buttons(buttons)
        .show();
    match answer {
        rfd::MessageDialogResult::Custom(chosen) if whole && chosen == with => Some(true),
        rfd::MessageDialogResult::Custom(chosen) if chosen == without => Some(false),
        // Cancel, Esc, or anything unexpected: nothing comes in
        _ => None,
    }
}

/// What a control's right-click menu asks for.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum MenuDo {
    Copy,
    Paste,
    Delete,
}

/// The right-click menu of a control in the drawing (the wheel has no Delete).
pub(super) fn clip_menu(resp: &egui::Response, c: Control, request: &mut Option<(Control, MenuDo)>) {
    resp.context_menu(|ui| menu_items(ui, c, request));
}

/// Copy, Paste and Delete, for a control's right-click menu.
pub(super) fn menu_items(ui: &mut egui::Ui, c: Control, request: &mut Option<(Control, MenuDo)>) {
    if ui.button(t!("Copy   ⌘C")).clicked() {
        *request = Some((c, MenuDo::Copy));
        ui.close();
    }
    if ui.button(t!("Paste   ⌘V")).clicked() {
        *request = Some((c, MenuDo::Paste));
        ui.close();
    }
    if c != Control::Wheel && ui.button(t!("Delete   ⌫")).clicked() {
        *request = Some((c, MenuDo::Delete));
        ui.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Swap or overwrite?" is off when another page or profile is on screen meanwhile,
    /// also when nothing changed in the settings.
    #[test]
    fn a_question_is_off_on_another_page() {
        let layout = layout_of(&[Profile::general()]);
        let at = |profile, page, bank| Dest { profile, page, bank, layout };
        assert!(still_here(&at(0, 1, 0), &at(0, 1, 0)));
        assert!(!still_here(&at(0, 1, 0), &at(0, 2, 0)), "another page");
        assert!(!still_here(&at(0, 1, 0), &at(1, 1, 0)), "another profile");
        assert!(!still_here(&at(0, 1, 0), &at(0, 1, 1)), "another knob page");
        assert!(!still_here(&at(0, 1, 0), &Dest { layout: layout ^ 1, ..at(0, 1, 0) }), "settings changed");
    }

    #[test]
    fn settings_go_through_text_with_everything_in_them() {
        let mut k = KeyBinding { label: "Twee dingen".into(), ..Default::default() };
        k.action = Action::Sequence { steps: vec![Action::Shortcut { keys: "cmd+c".into() }, Action::Wait { ms: 300 }] };
        k.fn_action = Action::Mute;
        let text = Clip::Schermtoets(k).to_text();
        match Clip::from_text(&text) {
            Some(Clip::Schermtoets(back)) => {
                assert_eq!(back.label, "Twee dingen");
                assert!(matches!(back.action, Action::Sequence { ref steps } if steps.len() == 2));
                assert_eq!(back.fn_action, Action::Mute);
            }
            _ => panic!("not read back"),
        }
        assert!(Clip::from_text("gewone tekst").is_none());
        // a page without keys (made by hand) gets the console's 12 keys and 6 knobs
        match Clip::from_text(r#"{"ctnext": 1, "soort": "Pagina", "instelling": {"name": "Leeg", "keys": [], "knobs": []}}"#) {
            Some(Clip::Pagina(p)) => assert_eq!((p.keys.len(), p.knobs.len()), (12, 6)),
            _ => panic!("page not read"),
        }
        // two pages with the same name but other buttons, swapped: noticed
        let mut a = Profile::general();
        a.pages[1].name = a.pages[0].name.clone();
        let before = layout_of(std::slice::from_ref(&a));
        a.pages.swap(0, 1);
        assert_ne!(before, layout_of(std::slice::from_ref(&a)));
        // the layout fingerprint notices a removed page before the target, also with the same names
        let mut a = Profile::general();
        a.pages.push(Page::empty("Algemeen", [0, 0, 0]));
        let before = layout_of(std::slice::from_ref(&a));
        a.remove_page(0);
        a.pages.push(Page::empty("Nieuw", [0, 0, 0]));
        assert_ne!(before, layout_of(std::slice::from_ref(&a)));
        // from a newer CTnext: not taken
        assert!(Clip::from_text(r#"{"ctnext": 2, "soort": "Pagina", "instelling": {"name": "N", "keys": [], "knobs": []}}"#).is_none());
        assert!(Clip::from_text("{\"a\": 1}").is_none());
    }

    /// Damaged clipboard text is ignored or put right, never a crash (rule 18).
    #[test]
    fn damaged_clipboard_text_is_survived() {
        crate::util::hostile::must_finish("clipboard", || {
            let page = crate::config::Config::default().profiles[0].pages[0].clone();
            let good = serde_json::json!({ "ctnext": 1, "clip": { "Pagina": page } }).to_string();
            for bytes in crate::util::hostile::variants(good.as_bytes()) {
                if let Some(Clip::Pagina(p)) = Clip::from_text(&String::from_utf8_lossy(&bytes)) {
                    assert_eq!((p.keys.len(), p.knobs.len()), (12, 6));
                }
            }
        });
    }
}
