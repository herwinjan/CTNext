//! Ready-made profiles for apps (Photoshop, DxO PhotoLab, Final Cut Pro, browsers).
//! Each starts from the general profile (same round and square buttons) with its own
//! pages; everything can be changed afterwards.

use crate::config::{Action, KeyBinding, KnobBinding, PALETTE, Page, Profile};

fn sc(k: &str) -> Action {
    Action::Shortcut { keys: k.into() }
}

fn key(label: &str, color: [u8; 3], keys: &str) -> KeyBinding {
    KeyBinding { label: label.into(), color, action: sc(keys), ..Default::default() }
}

fn knob(label: &str, left: Action, right: Action, press: Action) -> KnobBinding {
    KnobBinding { label: label.into(), left, right, press, ..Default::default() }
}

fn keys_knob(label: &str, left: &str, right: &str, press: &str) -> KnobBinding {
    let press = if press.is_empty() { Action::None } else { sc(press) };
    knob(label, sc(left), sc(right), press)
}

fn page(name: &str, color: [u8; 3], keys: &[(&str, &str)], knobs: Vec<KnobBinding>) -> Page {
    let mut p = Page::empty(name, color);
    for (i, (label, k)) in keys.iter().enumerate().take(12) {
        p.keys[i] = key(label, color, k);
    }
    for (i, k) in knobs.into_iter().enumerate().take(6) {
        p.knobs[i] = k;
    }
    p
}

fn based_on_general(name: &str, app: &str, pages: Vec<Page>, wheel: KnobBinding) -> Profile {
    let mut p = Profile::general();
    p.name = name.into();
    p.app = app.into();
    p.pages = pages;
    p.wheel = wheel;
    p.normalise();
    p
}

fn helder() -> KnobBinding {
    knob(t!("Bright"), Action::Brightness { step: -1 }, Action::Brightness { step: 1 }, Action::None)
}

fn scroll() -> KnobBinding {
    knob(t!("Scroll"), Action::Scroll { dx: 0, dy: 3 }, Action::Scroll { dx: 0, dy: -3 }, Action::None)
}

pub fn photoshop() -> Profile {
    let tools = PALETTE[1];
    let edit = PALETTE[0];
    let knobs = || {
        vec![
            keys_knob(t!("Brush"), "[", "]", ""),
            keys_knob(t!("Hardness"), "shift+[", "shift+]", ""),
            keys_knob(t!("Zoom"), "cmd+-", "cmd+=", "cmd+0"),
            keys_knob(t!("Layer"), "alt+[", "alt+]", ""),
            keys_knob(t!("History"), "cmd+z", "cmd+shift+z", ""),
            helder(),
        ]
    };
    based_on_general(
        "Photoshop",
        "bundle:com.adobe.Photoshop|Adobe Photoshop",
        vec![
            page(
                t!("Photoshop · Tools"),
                tools,
                &[
                    (t!("Move"), "v"),
                    (t!("Marquee"), "m"),
                    ("Lasso", "l"),
                    (t!("Quick selection"), "w"),
                    (t!("Crop"), "c"),
                    (t!("Eyedropper"), "i"),
                    (t!("Healing brush"), "j"),
                    (t!("Brush"), "b"),
                    (t!("Clone stamp"), "s"),
                    (t!("Eraser"), "e"),
                    (t!("Gradient"), "g"),
                    (t!("Type"), "t"),
                ],
                knobs(),
            ),
            page(
                t!("Photoshop · Edit"),
                edit,
                &[
                    (t!("New layer"), "cmd+shift+n"),
                    (t!("Duplicate layer"), "cmd+j"),
                    (t!("Merge down"), "cmd+e"),
                    (t!("Free trans-form"), "cmd+t"),
                    (t!("Deselect"), "cmd+d"),
                    (t!("Invert selection"), "cmd+shift+i"),
                    (t!("Fill"), "shift+delete"),
                    (t!("Swap colors"), "x"),
                    (t!("Default colors"), "d"),
                    (t!("Quick mask"), "q"),
                    (t!("Screen mode"), "f"),
                    (t!("Save"), "cmd+s"),
                ],
                knobs(),
            ),
        ],
        keys_knob(t!("Zoom"), "cmd+-", "cmd+=", "cmd+0"),
    )
}

pub fn dxo_photolab() -> Profile {
    let c = PALETTE[3];
    based_on_general(
        "DxO PhotoLab",
        "bundle:com.dxo.PhotoLab|DxO PhotoLab",
        vec![page(
            "DxO PhotoLab",
            c,
            &[
                (t!("Previous photo"), "left"),
                (t!("Next photo"), "right"),
                (t!("Before / after"), "d"),
                (t!("Zoom to fit"), "cmd+0"),
                (t!("1 star"), "1"),
                (t!("2 stars"), "2"),
                (t!("3 stars"), "3"),
                (t!("4 stars"), "4"),
                (t!("5 stars"), "5"),
                (t!("No stars"), "0"),
                (t!("Copy corrections"), "cmd+c"),
                (t!("Paste corrections"), "cmd+v"),
            ],
            vec![
                keys_knob(t!("Photo"), "left", "right", ""),
                keys_knob(t!("Zoom"), "cmd+-", "cmd+=", "cmd+0"),
                scroll(),
                keys_knob(t!("Undo"), "cmd+z", "cmd+shift+z", ""),
                knob(t!("Volume"), Action::Volume { step: -2 }, Action::Volume { step: 2 }, Action::Mute),
                helder(),
            ],
        )],
        keys_knob(t!("Photo"), "left", "right", ""),
    )
}

pub fn final_cut_pro() -> Profile {
    let edit = PALETTE[4];
    let mark = PALETTE[5];
    let knobs = || {
        vec![
            keys_knob(t!("Frame"), "left", "right", "space"),
            keys_knob(t!("Edit"), "up", "down", ""),
            keys_knob(t!("Timeline"), "cmd+-", "cmd+=", "shift+z"),
            keys_knob(t!("Volume"), "ctrl+-", "ctrl+=", ""),
            knob(t!("Sideways"), Action::Scroll { dx: 3, dy: 0 }, Action::Scroll { dx: -3, dy: 0 }, Action::None),
            helder(),
        ]
    };
    based_on_general(
        "Final Cut Pro",
        "bundle:com.apple.FinalCut|Final Cut Pro",
        vec![
            page(
                t!("Final Cut · Edit"),
                edit,
                &[
                    (t!("Play"), "space"),
                    (t!("Reverse (J)"), "j"),
                    (t!("Stop (K)"), "k"),
                    (t!("Forward (L)"), "l"),
                    (t!("In point"), "i"),
                    (t!("Out point"), "o"),
                    (t!("Blade"), "cmd+b"),
                    (t!("Delete"), "delete"),
                    (t!("Append (E)"), "e"),
                    (t!("Insert (W)"), "w"),
                    (t!("Connect (Q)"), "q"),
                    (t!("Over-write (D)"), "d"),
                ],
                knobs(),
            ),
            page(
                t!("Final Cut · Tools"),
                mark,
                &[
                    (t!("Select"), "a"),
                    (t!("Trim"), "t"),
                    (t!("Blade tool"), "b"),
                    (t!("Marker"), "m"),
                    (t!("Magnet"), "n"),
                    (t!("Skimming"), "s"),
                    (t!("Fit"), "shift+z"),
                    (t!("Render"), "ctrl+r"),
                    (t!("Full screen"), "cmd+shift+f"),
                    (t!("Export"), "cmd+e"),
                    (t!("Undo"), "cmd+z"),
                    (t!("Redo"), "cmd+shift+z"),
                ],
                knobs(),
            ),
        ],
        keys_knob(t!("Jog"), "left", "right", "space"),
    )
}

fn browser(name: &str, app: &str, downloads: &str) -> Profile {
    let c = PALETTE[6];
    based_on_general(
        name,
        app,
        vec![page(
            name,
            c,
            &[
                (t!("Back"), "cmd+["),
                (t!("Forward"), "cmd+]"),
                (t!("Reload"), "cmd+r"),
                (t!("Address bar"), "cmd+l"),
                (t!("New tab"), "cmd+t"),
                (t!("Close tab"), "cmd+w"),
                (t!("Reopen tab"), "cmd+shift+t"),
                (t!("New window"), "cmd+n"),
                (t!("Find"), "cmd+f"),
                (t!("Bookmark"), "cmd+d"),
                (t!("Downloads"), downloads),
                (t!("Full screen"), "ctrl+cmd+f"),
            ],
            vec![
                scroll(),
                keys_knob(t!("Tab"), "ctrl+shift+tab", "ctrl+tab", ""),
                keys_knob(t!("Zoom"), "cmd+-", "cmd+=", "cmd+0"),
                knob(t!("Sideways"), Action::Scroll { dx: 3, dy: 0 }, Action::Scroll { dx: -3, dy: 0 }, Action::None),
                knob(t!("Volume"), Action::Volume { step: -2 }, Action::Volume { step: 2 }, Action::Mute),
                helder(),
            ],
        )],
        knob(t!("Scroll"), Action::Scroll { dx: 0, dy: 3 }, Action::Scroll { dx: 0, dy: -3 }, Action::None),
    )
}

pub fn chrome() -> Profile {
    browser("Chrome", "bundle:com.google.Chrome|Google Chrome", "cmd+shift+j")
}

pub fn safari() -> Profile {
    browser("Safari", "bundle:com.apple.Safari|Safari", "cmd+alt+l")
}

/// Microsoft Teams (the new one). It stays on the console during a call, also with
/// another app in front: each key brings Teams forward for its shortcut (Teams'
/// keys work only there), and the ones for the call itself (microphone … admit)
/// bring back the app you were in. Keys from Microsoft's list of Teams shortcuts
/// for the Mac (December 2026), plus screen sharing (cmd+shift+e: not in that list,
/// but in most others; the owner chose to have it). Background blur has no known
/// key and is left out. No zoom dial: it would zoom whichever app is in front.
pub fn teams() -> Profile {
    let meet = PALETTE[3];
    let chat = PALETTE[2];
    let knobs = || vec![scroll(), knob(t!("Volume"), Action::Volume { step: -2 }, Action::Volume { step: 2 }, Action::Mute), helder()];
    // Teams forward, its key, and (for the first `back` keys) back to where you were
    let in_teams = |mut p: Page, back: usize| {
        for (i, k) in p.keys.iter_mut().enumerate() {
            let Action::Shortcut { .. } = &k.action else { continue };
            let mut steps = vec![Action::OpenApp { name: "Microsoft Teams".into(), front_only: true }, k.action.clone()];
            if i < back {
                steps.push(Action::BackToApp);
            }
            k.action = Action::Sequence { steps };
        }
        p
    };
    // one symbol per key, in the order of the keys above (empty: none)
    let pictured = |mut p: Page, icons: &[&str]| {
        for (k, icon) in p.keys.iter_mut().zip(icons) {
            if !icon.is_empty() {
                k.icon = format!("tabler:{icon}");
                k.icon_tint = true;
            }
        }
        p
    };
    let mut p = based_on_general(
        "Teams",
        "bundle:com.microsoft.teams2|Microsoft Teams",
        vec![
            pictured(
                in_teams(
                    page(
                        t!("Teams · Meeting"),
                        meet,
                        &[
                            (t!("Microphone"), "cmd+shift+m"),
                            (t!("Camera"), "cmd+shift+o"),
                            (t!("Raise hand"), "cmd+shift+k"),
                            (t!("Leave call"), "cmd+shift+h"),
                            (t!("Answer with video"), "cmd+shift+v"),
                            (t!("Answer with sound"), "cmd+shift+a"),
                            (t!("Decline"), "cmd+shift+d"),
                            (t!("Admit from lobby"), "cmd+shift+y"),
                            (t!("Share screen"), "cmd+shift+e"),
                            (t!("Video call"), "cmd+shift+s"),
                            (t!("Audio call"), "cmd+alt+s"),
                            (t!("Search"), "cmd+e"),
                        ],
                        knobs(),
                    ),
                    8,
                ),
                &[
                    "microphone",
                    "video",
                    "hand-stop",
                    "phone-off",
                    "phone-incoming",
                    "phone-call",
                    "phone-x",
                    "user-check",
                    "screen-share",
                    "video-plus",
                    "phone-outgoing",
                    "search",
                ],
            ),
            pictured(
                in_teams(
                    page(
                        t!("Teams · Chat"),
                        chat,
                        &[
                            (t!("New chat"), "cmd+n"),
                            (t!("Search"), "cmd+e"),
                            (t!("Chat list"), "cmd+l"),
                            (t!("Unread"), "cmd+alt+u"),
                            (t!("Settings"), "cmd+,"),
                            (t!("Shortcuts"), "cmd+."),
                        ],
                        knobs(),
                    ),
                    0,
                ),
                &["message-plus", "search", "messages", "bell", "settings", "keyboard"],
            ),
        ],
        scroll(),
    );
    p.in_call_first = true;
    p
}

/// All templates, for "+ Nieuw".
/// Lightroom Classic without anything from elsewhere: the starter pages (light,
/// colour, library), wheel pages with the main sliders, and the photo on the plain
/// wheel. Everything goes through CTnext's own Lightroom bridge; crop and masking get
/// their own wheel by themselves.
fn lightroom() -> Profile {
    use crate::config::{WheelLayout, WheelPage};
    let mut p = Profile::general();
    p.name = "Lightroom Classic".into();
    // every version of Lightroom Classic (com.adobe.LightroomClassicCC7, …)
    p.app = "bundle:com.adobe.LightroomClassic|Lightroom Classic".into();
    p.pages.clear();
    p.own_layout = true;
    crate::lightroom::prepare_starter(&mut p);
    let slider = |id: &str| {
        let label = crate::lightroom::PARAMETERS.iter().find(|(p, _)| *p == id).map(|(_, l)| crate::i18n::tr(l)).unwrap_or(id);
        let lr = |d| Action::Lightroom { parameter: id.into(), direction: d };
        KnobBinding { label: label.into(), left: lr(-1), right: lr(1), press: lr(0), ..Default::default() }
    };
    let list = |name: &str, ids: &[&str]| WheelPage {
        name: name.into(),
        layout: WheelLayout::List,
        items: ids.iter().map(|i| slider(i)).collect(),
        ..Default::default()
    };
    p.wheel_pages = vec![
        list(t!("Light"), &["Exposure2012", "Contrast2012", "Highlights2012", "Shadows2012", "Whites2012", "Blacks2012"]),
        list(t!("Color"), &["Temperature", "Tint", "Vibrance", "Saturation"]),
        list(t!("Detail"), &["Texture", "Clarity2012", "Dehaze", "Sharpness", "LuminanceSmoothing", "PostCropVignetteAmount"]),
    ];
    // the light page brings the light sliders, the colour page the colour ones
    let first = p.lightroom_page;
    p.wheel_defaults.insert(first, 0);
    p.wheel_defaults.insert(first + 1, 1);
    // round button 4: the detail sliders
    p.round[3] = KeyBinding { label: t!("Detail").into(), color: PALETTE[1], action: Action::GotoWheelPage { page: 2 }, ..Default::default() };
    // the plain wheel (e.g. in the library): previous / next photo
    p.wheel = keys_knob(t!("Photo"), "left", "right", "");
    p.normalise();
    p
}

#[cfg(test)]
mod lightroom_template {
    #[test]
    fn the_lightroom_template_is_complete_and_stays_ours() {
        let mut p = super::lightroom();
        assert!(crate::lightroom::is_classic(&p.app) && p.own_layout);
        assert_eq!(p.pages.len(), 3);
        assert_eq!(p.wheel_pages.len(), 3);
        assert_eq!(p.default_wheel(p.lightroom_page), Some(0));
        assert_eq!(p.default_wheel(p.lightroom_page + 1), Some(1));
        assert_eq!(p.round[3].action, crate::config::Action::GotoWheelPage { page: 2 });
        // every slider is one the Lightroom bridge knows
        for w in &p.wheel_pages {
            for it in &w.items {
                let crate::config::Action::Lightroom { parameter, .. } = &it.right else { panic!("{}", it.label) };
                assert!(crate::lightroom::PARAMETERS.iter().any(|(id, _)| id == parameter), "{parameter}");
            }
        }
        // an imported original (the tests have one) never goes into it
        let before = serde_json::to_string(&p).unwrap();
        crate::lightroom::prepare(&mut p);
        assert_eq!(serde_json::to_string(&p).unwrap(), before);
    }
}

pub fn all() -> Vec<Profile> {
    vec![lightroom(), photoshop(), dxo_photolab(), final_cut_pro(), chrome(), safari(), teams()]
}

#[cfg(test)]
mod tests {
    #[test]
    fn templates_are_complete_and_their_keys_exist() {
        for p in super::all() {
            assert!(!p.pages.is_empty(), "{}", p.name);
            for page in &p.pages {
                assert_eq!(page.keys.len(), 12);
                assert_eq!(page.knobs.len(), 6);
                for k in &page.keys {
                    // a symbol that is not there would leave the key blank
                    if let Some(name) = k.icon.strip_prefix("tabler:") {
                        assert!(crate::symbols::svg(name).is_some(), "{}: {name}", p.name);
                    }
                    for a in crate::macros::flatten(std::slice::from_ref(&k.action)) {
                        if let crate::config::Action::Shortcut { keys } = &a {
                            let (_, key) = crate::actions::parse_shortcut(keys);
                            assert!(crate::actions::key_known(&key), "{}: {keys}", p.name);
                        }
                    }
                }
            }
        }
    }
}
