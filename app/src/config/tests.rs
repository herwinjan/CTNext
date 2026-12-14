use super::*;

#[test]
fn every_kind_of_action_can_be_picked_and_comes_back() {
    for i in 0..Action::KINDS.len() {
        assert_eq!(Action::from_kind(i).kind_index(), i, "{}", Action::KINDS[i]);
    }
}

#[test]
fn a_finger_on_the_wheels_screen_is_in_the_area_of_its_layout_under_it() {
    assert_eq!(WheelLayout::Halves.zone_at(120, 10), 0);
    assert_eq!(WheelLayout::Halves.zone_at(120, 230), 1);
    assert_eq!(WheelLayout::Thirds.zone_at(10, 120), 0);
    assert_eq!(WheelLayout::Thirds.zone_at(120, 120), 1);
    assert_eq!(WheelLayout::Thirds.zone_at(230, 120), 2);
    assert_eq!(WheelLayout::Grid.zone_at(10, 10), 0);
    assert_eq!(WheelLayout::Grid.zone_at(230, 230), 3);
    assert_eq!(WheelLayout::Cross.zone_at(120, 5), 0);
    assert_eq!(WheelLayout::Cross.zone_at(235, 120), 1);
    assert_eq!(WheelLayout::Cross.zone_at(120, 235), 2);
    assert_eq!(WheelLayout::Cross.zone_at(5, 120), 3);
}

#[test]
fn an_empty_fn_button_gets_the_macs_fn_and_a_page_button_keeps_its_own_page() {
    let mut p = Profile::general();
    assert_eq!(p.standard_fixed(true, 5), None);
    p.square[5].action = Action::Shell { command: String::new() };
    assert_eq!(p.standard_fixed(true, 5), Some(Action::MacFn { page: None, to: FnTo::Both }));
    // a page button that jumps to another page keeps its own page
    p.round[0].action = Action::GotoPage { page: 4 };
    assert_eq!(p.standard_fixed(false, 0), None);
}

#[test]
fn removing_a_wheel_page_fixes_links() {
    let mut p = Profile::general();
    p.wheel_pages = vec![WheelPage::default(), WheelPage::default(), WheelPage::default()];
    p.wheel_defaults.insert(0, 1);
    p.wheel_defaults.insert(1, 2);
    p.pages[0].keys[0].action = Action::GotoWheelPage { page: 1 };
    p.pages[0].keys[1].action = Action::Sequence { steps: vec![Action::GotoWheelPage { page: 2 }] };
    p.remove_wheel_page(1);
    assert_eq!(p.wheel_pages.len(), 2);
    assert_eq!(p.pages[0].keys[0].action, Action::None);
    assert_eq!(p.pages[0].keys[1].action, Action::Sequence { steps: vec![Action::GotoWheelPage { page: 1 }] });
    assert_eq!(p.wheel_defaults.get(&0), None);
    assert_eq!(p.wheel_defaults.get(&1), Some(&1));
}

/// Moving or duplicating a wheel page keeps every link on the page it meant: a button
/// that goes to it, the page a key page starts with, the profile's default, and an
/// area of another wheel page.
#[test]
fn moving_or_duplicating_a_wheel_page_keeps_links_on_the_same_pages() {
    let named = |n: &str| WheelPage { name: n.into(), ..Default::default() };
    let mut p = Profile::general();
    p.wheel_pages = vec![named("a"), named("b"), named("c")];
    p.wheel_pages[0].items = vec![KnobBinding { press: Action::GotoWheelPage { page: 2 }, ..Default::default() }];
    p.wheel_defaults.insert(0, 2);
    p.wheel_default = Some(1);
    p.pages[0].keys[0].action = Action::GotoWheelPage { page: 2 };
    let at = |p: &Profile, page: usize| p.wheel_pages[page].name.clone();
    let links = |p: &Profile| {
        let key = match &p.pages[0].keys[0].action {
            Action::GotoWheelPage { page } => at(p, *page),
            _ => String::new(),
        };
        let area = p.wheel_pages.iter().find(|w| w.name == "a").and_then(|w| match &w.items[0].press {
            Action::GotoWheelPage { page } => Some(at(p, *page)),
            _ => None,
        });
        (key, area, p.wheel_defaults.get(&0).map(|w| at(p, *w)), p.wheel_default.map(|w| at(p, w)))
    };
    let before = links(&p);
    assert!(p.move_wheel_page(2, 0));
    assert_eq!(p.wheel_pages.iter().map(|w| w.name.as_str()).collect::<Vec<_>>(), ["c", "a", "b"]);
    assert_eq!(links(&p), before);
    assert_eq!(p.duplicate_wheel_page(0), Some(1));
    assert_eq!(p.wheel_pages.len(), 4);
    assert_eq!(links(&p), before);
    // nowhere to go: nothing moves
    assert!(!p.move_wheel_page(0, 9) && !p.move_wheel_page(1, 1));
}

#[test]
fn inserting_a_page_keeps_links_right() {
    let mut p = Profile::general();
    p.pages[0].keys[0].action = Action::GotoPage { page: 2 };
    p.pages[0].keys[1].action = Action::GotoPage { page: 0 };
    // own knob pages (as LrC's): their numbers stay as they are
    p.knob_pages = (0..6).map(|_| Page::empty("k", [0, 0, 0])).collect();
    p.knob_defaults.insert(2, 5);
    p.insert_page(1, Page::empty("Nieuw", [0, 0, 0]));
    assert_eq!(p.pages[1].name, "Nieuw");
    assert_eq!(p.pages[0].keys[0].action, Action::GotoPage { page: 3 });
    assert_eq!(p.pages[0].keys[1].action, Action::GotoPage { page: 0 });
    assert_eq!(p.knob_defaults.get(&3), Some(&5));
    // without own knob pages the knobs move along with their page
    let mut p = Profile::general();
    p.pages.push(Page::empty("3", [0, 0, 0]));
    p.knob_pages.clear();
    p.knob_defaults.insert(2, 2);
    p.pages[0].keys[2].action = Action::GotoKnobPage { page: 2 };
    p.insert_page(0, Page::empty("Nieuw", [0, 0, 0]));
    assert_eq!(p.knob_defaults.get(&3), Some(&3));
    assert_eq!(p.pages[1].keys[2].action, Action::GotoKnobPage { page: 3 });
}

/// A profile with own knob pages (as an imported one): key page 0 starts with knob page
/// 2 by its entry; key page 1 has none and starts with knob page 1 (its own number).
fn with_own_knob_pages() -> Profile {
    let mut p = Profile::general();
    p.pages.truncate(2);
    p.knob_pages = (0..3).map(|i| Page::empty(&format!("k{i}"), [0, 0, 0])).collect();
    p.knob_defaults.clear();
    p.knob_defaults.insert(0, 2);
    p.pages[0].keys[0].action = Action::GotoKnobPage { page: 2 };
    p.pages[0].keys[1].action = Action::Sequence { steps: vec![Action::GotoKnobPage { page: 0 }] };
    p
}

#[test]
fn a_new_knob_page_leaves_every_key_page_on_its_knobs() {
    let mut p = with_own_knob_pages();
    let shown: Vec<String> = (0..p.pages.len()).map(|i| p.knob_pages()[p.default_knobs(i)].name.clone()).collect();
    assert_eq!(p.insert_knob_page(1, Page::empty("new", [0, 0, 0])), Some(1));
    assert_eq!(p.knob_pages.len(), 4);
    let after: Vec<String> = (0..p.pages.len()).map(|i| p.knob_pages()[p.default_knobs(i)].name.clone()).collect();
    assert_eq!(after, shown);
    // the buttons still go to the same knob pages
    assert_eq!(p.pages[0].keys[0].action, Action::GotoKnobPage { page: 3 });
    assert_eq!(p.pages[0].keys[1].action, Action::Sequence { steps: vec![Action::GotoKnobPage { page: 0 }] });
}

#[test]
fn a_copied_knob_page_comes_right_after_its_original() {
    let mut p = with_own_knob_pages();
    p.knob_pages[1].knobs[0].press = Action::Shortcut { keys: "cmd+z".into() };
    assert_eq!(p.duplicate_knob_page(1), Some(2));
    assert_eq!(p.knob_pages[2].knobs[0].press, p.knob_pages[1].knobs[0].press);
    assert_ne!(p.knob_pages[2].name, p.knob_pages[1].name);
}

#[test]
fn removing_a_knob_page_keeps_every_link_right() {
    let mut p = with_own_knob_pages();
    p.knob_pages.push(Page::empty("k3", [0, 0, 0]));
    p.pages[1].keys[0].action = Action::GotoKnobPage { page: 1 };
    p.pages[1].keys[1].action = Action::GotoKnobPage { page: 3 };
    p.remove_knob_page(1);
    assert_eq!(p.knob_pages.len(), 3);
    // the button to the removed page does nothing; the one to a later page moves along
    assert_eq!(p.pages[1].keys[0].action, Action::None);
    assert_eq!(p.pages[1].keys[1].action, Action::GotoKnobPage { page: 2 });
    assert_eq!(p.pages[0].keys[0].action, Action::GotoKnobPage { page: 1 });
    // key page 0 keeps its knobs (now one place earlier); key page 1 started with the
    // removed one and gets the one before it
    assert_eq!(p.knob_pages()[p.default_knobs(0)].name, "k2");
    assert_eq!(p.knob_pages()[p.default_knobs(1)].name, "k0");
}

#[test]
fn the_last_knob_page_and_shared_knobs_are_left_alone() {
    let mut p = with_own_knob_pages();
    p.knob_pages.truncate(1);
    p.remove_knob_page(0);
    assert_eq!(p.knob_pages.len(), 1);
    // without own knob pages a key page brings its knobs: nothing to add here
    let mut p = Profile::general();
    p.knob_pages.clear();
    assert_eq!(p.insert_knob_page(0, Page::empty("x", [0, 0, 0])), None);
    assert!(p.knob_pages.is_empty());
}

#[test]
fn giving_the_knobs_own_pages_keeps_every_key_pages_knobs_and_buttons() {
    let mut p = Profile::general();
    p.knob_pages.clear();
    p.knob_defaults.clear();
    for (i, page) in p.pages.iter_mut().enumerate() {
        page.knobs[0].label = format!("knob of page {i}");
    }
    p.pages[0].keys[0].action = Action::GotoKnobPage { page: 1 };
    let knobs_of = |p: &Profile, i: usize| p.knob_pages()[p.default_knobs(i)].knobs[0].label.clone();
    let before: Vec<String> = (0..p.pages.len()).map(|i| knobs_of(&p, i)).collect();
    let target = p.knob_pages()[1].knobs[0].label.clone();
    assert!(p.separate_knob_pages());
    assert!(!p.knob_pages.is_empty());
    assert_eq!((0..p.pages.len()).map(|i| knobs_of(&p, i)).collect::<Vec<_>>(), before);
    let Action::GotoKnobPage { page } = p.pages[0].keys[0].action else { panic!("the button lost its knob page") };
    assert_eq!(p.knob_pages()[page].knobs[0].label, target);
    // from now on a new key page brings no knob page of its own
    let n = p.knob_pages.len();
    p.insert_page(0, Page::empty("new", [0, 0, 0]));
    assert_eq!(p.knob_pages.len(), n);
    assert!(!p.separate_knob_pages());
}

#[test]
fn putting_the_knobs_back_gives_every_key_page_the_knobs_it_started_with() {
    let mut p = with_own_knob_pages();
    for (i, page) in p.knob_pages.iter_mut().enumerate() {
        page.knobs[0].label = format!("k{i}");
    }
    let before: Vec<String> = (0..p.pages.len()).map(|i| p.knob_pages()[p.default_knobs(i)].knobs[0].label.clone()).collect();
    assert!(p.join_knob_pages());
    assert!(p.knob_pages.is_empty());
    assert_eq!(p.pages.iter().map(|pg| pg.knobs[0].label.clone()).collect::<Vec<_>>(), before);
    assert_eq!((0..p.pages.len()).map(|i| p.knob_pages()[p.default_knobs(i)].knobs[0].label.clone()).collect::<Vec<_>>(), before);
    // the button to k2 goes to the key page that started with it; k0 was no key page's
    // start, so the button to it does nothing now
    assert_eq!(p.knob_pages()[0].knobs[0].label, "k2");
    assert_eq!(p.pages[0].keys[0].action, Action::GotoKnobPage { page: 0 });
    assert_eq!(p.pages[0].keys[1].action, Action::Sequence { steps: vec![Action::None] });
    assert!(!p.join_knob_pages());
}

#[test]
fn renaming_a_workspace_renames_it_on_key_knob_and_wheel_pages() {
    let mut p = with_own_knob_pages();
    p.pages[0].group = "Edit".into();
    p.pages[1].group = "Color".into();
    p.knob_pages[0].group = "Edit".into();
    p.wheel_pages = vec![WheelPage { group: "Edit".into(), ..Default::default() }];
    p.rename_workspace("Edit", "Cut");
    assert_eq!(p.workspaces(), ["Cut", "Color"]);
    assert_eq!(p.knob_pages[0].group, "Cut");
    assert_eq!(p.wheel_pages[0].group, "Cut");
    // swiping still goes through the same pages: the members stay together
    assert_eq!(page_step(&p.pages, 0, 1, false), 0);
    // no name: nothing changes (an empty group is "no workspace")
    p.rename_workspace("Cut", " ");
    assert_eq!(p.pages[0].group, "Cut");
}

#[test]
fn old_profiles_get_keyboard_mode_but_keep_own_settings() {
    let sc = |k: &str| Action::Shortcut { keys: k.into() };
    let mut p = Profile::general();
    // as profiles were saved before
    p.square[4].action = Action::None;
    p.square[0].fn_action = Action::None;
    p.square[1].fn_action = Action::None;
    p.round[0].label = "Tab".into();
    p.round[3].action = sc("tab");
    p.round[3].label = "Alt".into();
    // imported from the original: same action, own name -> stays
    p.round[5].action = sc("space");
    p.round[5].label = "Space".into();
    p.round[4].action = sc("cmd+f");
    p.round[4].label = "Zoek".into();
    p.set_up_keyboard_mode();
    assert_eq!(p.square[4].action, Action::KeyboardMode);
    assert_eq!(p.square[0].fn_action, Action::MainProfile);
    assert_eq!(p.square[1].fn_action, sc("escape"));
    assert_eq!(p.round[0].label, p.pages[0].name);
    assert_eq!(p.round[3].action, Action::None);
    // your own keys stay
    assert_eq!(p.round[4].action, sc("cmd+f"));
    assert_eq!(p.round[5].action, sc("space"));
}

#[test]
fn a_wheel_page_can_be_the_default_per_key_page_and_removing_it_forgets_that() {
    let mut p = Profile::general();
    p.wheel_pages = vec![WheelPage::default(), WheelPage::default()];
    assert_eq!(p.default_wheel(0), None);
    p.wheel_default = Some(1);
    p.wheel_defaults.insert(2, 0);
    assert_eq!(p.default_wheel(0), Some(1));
    assert_eq!(p.default_wheel(2), Some(0));
    p.remove_wheel_page(1);
    assert_eq!(p.wheel_default, None);
    assert_eq!(p.default_wheel(0), None);
}

/// A fresh folder for a test, removed when dropped.
struct TempDir(std::path::PathBuf);
impl TempDir {
    fn new(name: &str) -> TempDir {
        let d = std::env::temp_dir().join(format!("ctnext-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        TempDir(d)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn named(name: &str) -> Config {
    let mut c = Config::default();
    c.profiles[0].name = name.into();
    c
}

#[test]
fn an_old_backup_with_equal_profile_names_comes_back_unique() {
    let t = TempDir::new("dupbackup");
    let (path, backups) = (t.0.join("instellingen.json"), t.0.join("reservekopieën"));
    let mut c = Config::default();
    let mut twin = c.profiles[0].clone();
    twin.name = c.profiles[0].name.clone();
    c.profiles.push(twin);
    c.save_to(&path, &backups).unwrap();
    backup::make_in(&path, &backups).unwrap();
    let b = backup::list_in(&backups);
    let back = backup::read(&b[0]).unwrap();
    assert_ne!(back.profiles[0].name, back.profiles[1].name);
}

#[test]
fn broken_settings_fall_back_to_the_newest_backup() {
    let t = TempDir::new("broken");
    let (path, backups) = (t.0.join("instellingen.json"), t.0.join("reservekopieën"));
    // a backup of good settings, then the settings file gets cut off halfway
    named("Mijn profiel").save_to(&path, &backups).unwrap();
    backup::make_in(&path, &backups).unwrap();
    let good = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, &good[..good.len() / 2]).unwrap();

    let c = Config::load_from(&path, &backups);
    assert_eq!(c.profiles[0].name, "Mijn profiel");
    // the broken file is kept, not thrown away
    let kept = std::fs::read_dir(&t.0).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains("onleesbaar")).count();
    assert_eq!(kept, 1);
}

#[test]
fn settings_too_large_to_read_fall_back_to_a_backup_and_are_kept() {
    let t = TempDir::new("toolarge");
    let (path, backups) = (t.0.join("instellingen.json"), t.0.join("reservekopieën"));
    named("Klein").save_to(&path, &backups).unwrap();
    backup::make_in(&path, &backups).unwrap();
    let small = std::fs::metadata(&path).unwrap().len();
    // the settings grow far past the limit (a backup within it is still read)
    let mut big = named("Groot");
    big.profiles[0].app = "x".repeat(small as usize * 3);
    big.save_to(&path, &backups).unwrap();
    let c = Config::load_limited(&path, &backups, small * 2);
    assert_eq!(c.profiles[0].name, "Klein");
    assert!(c.load_problem.is_some());
    // the large file is kept aside, not thrown away or saved over
    assert!(std::fs::read_dir(&t.0).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains("niet te lezen")));
}

#[test]
fn broken_settings_without_backup_start_fresh_but_are_kept() {
    let t = TempDir::new("nobackup");
    let (path, backups) = (t.0.join("instellingen.json"), t.0.join("reservekopieën"));
    std::fs::write(&path, "{ kapot").unwrap();
    let c = Config::load_from(&path, &backups);
    assert_eq!(c.profiles.len(), Config::default().profiles.len());
    assert!(std::fs::read_dir(&t.0).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains("onleesbaar")));
}

#[test]
fn settings_that_cannot_be_read_are_never_saved_over() {
    let t = TempDir::new("unreadable");
    let (path, backups) = (t.0.join("instellingen.json"), t.0.join("reservekopieën"));
    named("Uit de kopie").save_to(&path, &backups).unwrap();
    backup::make_in(&path, &backups).unwrap();
    // "there but not readable": here a folder in its place
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    let c = Config::load_from(&path, &backups);
    assert_eq!(c.profiles[0].name, "Uit de kopie");
    assert!(c.load_problem.is_some());
    // it could not be kept aside either, so saving stays off
    assert!(c.save_blocked);
    assert!(c.save_to(&path, &backups).is_err());
    assert!(path.is_dir());
    // a file that is simply not there yet is no problem
    let fresh = Config::load_from(&t.0.join("nieuw.json"), &backups);
    assert!(fresh.load_problem.is_none() && !fresh.save_blocked);
}

#[test]
fn a_duplicated_page_comes_right_after_with_the_same_wheel() {
    let mut p = Profile::general();
    p.wheel_pages.push(WheelPage::default());
    p.wheel_defaults.insert(0, 0);
    p.pages[0].keys[0].action = Action::GotoPage { page: 1 };
    let n = p.pages.len();
    assert_eq!(p.duplicate_page(0), Some(1));
    assert_eq!(p.pages.len(), n + 1);
    assert_eq!(p.pages[1].name, format!("{} (copy)", p.pages[0].name));
    assert_eq!(p.wheel_defaults.get(&1), Some(&0));
    // links to the later pages moved along, also in the copy
    assert_eq!(p.pages[0].keys[0].action, Action::GotoPage { page: 2 });
    assert_eq!(p.pages[1].keys[0].action, Action::GotoPage { page: 2 });
}

/// A profile file from elsewhere can't crash CTnext with odd plug-in names (a
/// character of several bytes right at the cut used to).
#[test]
fn odd_plugin_names_are_dropped() {
    let mut p = Profile::general();
    for (plugin, action) in [("a".repeat(63) + "é", "go".to_string()), ("bo".into(), "x".repeat(63) + "€"), ("b&o".into(), "vol".into())] {
        p.pages[0].keys[0].action =
            Action::Plugin { plugin, action, params: [("st ep".to_string(), "1".to_string()), ("step".into(), "2".into())].into(), page: None };
        p.fix_links();
        let Action::Plugin { plugin, action, params, .. } = &p.pages[0].keys[0].action else { panic!() };
        assert!(plugin.is_empty() || action.is_empty());
        assert_eq!(params.keys().collect::<Vec<_>>(), ["step"]);
    }
    p.pages[0].keys[0].action = Action::Plugin { plugin: "bang-olufsen".into(), action: "volume".into(), params: BTreeMap::new(), page: None };
    p.fix_links();
    assert!(matches!(&p.pages[0].keys[0].action, Action::Plugin { plugin, action, .. } if plugin == "bang-olufsen" && action == "volume"));
}

/// Growing a block names the keys in use it would hide; empty keys and keys it
/// already covers are not named.
#[test]
fn growing_a_block_names_the_keys_it_would_hide() {
    let mut p = Page::empty("x", [0, 0, 0]);
    p.normalise();
    p.keys[1].label = "Kopieer".into();
    p.keys[5].action = Action::Mute;
    assert_eq!(p.hidden_by_block(0, 2, 2), [1, 5], "two keys in use");
    assert!(p.hidden_by_block(0, 1, 1).is_empty(), "staying small hides nothing");
    assert!(p.hidden_by_block(2, 2, 1).is_empty(), "only empty keys");
    p.keys[0].block = Block { w: 2, h: 1, fit: false };
    assert_eq!(p.hidden_by_block(0, 2, 2), [5], "key 1 is covered already");
    assert!(p.hidden_by_block(99, 2, 2).is_empty(), "no such key");
}

/// A block covers the keys to its right and below, within the screen; the first
/// block wins where two would overlap.
#[test]
fn a_block_covers_the_keys_right_and_below_it_within_the_screen() {
    let mut p = Page::empty("x", [0, 0, 0]);
    p.normalise();
    assert_eq!(p.key_owners(), std::array::from_fn(|i| i));
    p.keys[1].block = Block { w: 2, h: 2, fit: false };
    // 0 1 1 3 / 4 1 1 7 / 8 9 10 11
    assert_eq!(p.key_owners(), [0, 1, 1, 3, 4, 1, 1, 7, 8, 9, 10, 11]);
    // a block that would reach past the edge stops there
    p.keys[3].block = Block { w: 4, h: 3, fit: false };
    assert_eq!(p.block_size(3), (1, 3));
    assert_eq!(p.key_owners(), [0, 1, 1, 3, 4, 1, 1, 3, 8, 9, 10, 3]);
    // covered keys own no block of their own
    p.keys[6].block = Block { w: 2, h: 2, fit: false };
    assert_eq!(p.key_owners()[10], 10);
    // 3x3 from the top left
    let mut q = Page::empty("y", [0, 0, 0]);
    q.normalise();
    q.keys[0].block = Block { w: 3, h: 3, fit: true };
    assert_eq!(q.key_owners(), [0, 0, 0, 3, 0, 0, 0, 7, 0, 0, 0, 11]);
    // saved only when it is not a plain key
    assert!(!serde_json::to_string(&p.keys[0]).unwrap().contains("block"));
    assert!(serde_json::to_string(&q.keys[0]).unwrap().contains("\"block\""));
}

/// A key from before styles: Dark, no accent (no line under it any more), its own
/// colour; a new style and accent are kept and read back.
#[test]
fn a_keys_style_is_kept_and_an_old_key_without_one_reads_as_the_default() {
    // (written the way a key without a style was: these fields left out)
    let json = serde_json::to_string(&KeyBinding { label: "Plak".into(), color: [150, 90, 255], ..Default::default() }).unwrap();
    assert!(!json.contains("accent") && !json.contains("page_color"));
    let old: KeyBinding = serde_json::from_str(&json).unwrap();
    assert_eq!((old.style, old.accent, old.page_color), (KeyStyle::Dark, Accent::None, false));
    assert!(!serde_json::to_string(&old).unwrap().contains("style"), "the default is not written");
    let new = KeyBinding { style: KeyStyle::Outlined, accent: Accent::Glow, page_color: true, ..old };
    let back: KeyBinding = serde_json::from_str(&serde_json::to_string(&new).unwrap()).unwrap();
    assert_eq!((back.style, back.accent, back.page_color), (KeyStyle::Outlined, Accent::Glow, true));
    let mut p = Page::empty("x", [10, 20, 30]);
    p.normalise();
    assert_eq!(p.key_color(&KeyBinding { page_color: true, color: [1, 2, 3], ..Default::default() }), p.color());
}

#[test]
fn a_moved_page_keeps_its_links() {
    let mut p = Profile::general();
    assert_eq!(p.pages.len(), 3);
    let names: Vec<String> = p.pages.iter().map(|x| x.name.clone()).collect();
    p.wheel_pages.push(WheelPage::default());
    p.wheel_defaults.insert(2, 0);
    p.pages[0].keys[0].action = Action::GotoPage { page: 2 };
    p.pages[2].keys[0].action = Action::GotoPage { page: 0 };
    p.round[0].action = Action::GotoPage { page: 1 };
    // the last page to second place
    assert!(p.move_page(2, 1));
    assert_eq!(p.pages.iter().map(|x| x.name.clone()).collect::<Vec<_>>(), [names[0].clone(), names[2].clone(), names[1].clone()]);
    assert_eq!(p.pages[0].keys[0].action, Action::GotoPage { page: 1 });
    assert_eq!(p.pages[1].keys[0].action, Action::GotoPage { page: 0 });
    assert_eq!(p.round[0].action, Action::GotoPage { page: 2 });
    assert_eq!(p.wheel_defaults.get(&1), Some(&0));
    assert!(!p.wheel_defaults.contains_key(&2));
    // and back
    assert!(p.move_page(1, 2));
    assert_eq!(p.pages.iter().map(|x| x.name.clone()).collect::<Vec<_>>(), names);
    assert!(!p.move_page(0, 0) && !p.move_page(0, 9));
    // every place moves as a list would
    for (from, to) in [(0, 3), (3, 0), (1, 2)] {
        let mut v: Vec<usize> = (0..5).collect();
        let x = v.remove(from);
        v.insert(to, x);
        for i in 0..5 {
            assert_eq!(v[moved_index(i, from, to)], i);
        }
    }
}

#[test]
fn profile_names_stay_unique_and_buttons_follow() {
    let named = |n: &str| {
        let mut p = Profile::general();
        p.name = n.into();
        p
    };
    // importing the same two profiles twice: the second pair gets numbers, and the
    // button in it that went to its partner goes to the renamed partner
    let mut a = named("Foto");
    a.round[0].action = Action::GotoProfile { name: "Video".into() };
    let b = named("Video");
    let mut all = vec![Profile::general()];
    add_profiles(&mut all, vec![a.clone(), b.clone()]);
    add_profiles(&mut all, vec![a, b]);
    let names: Vec<&str> = all.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names[1..], ["Foto", "Video", "Foto 2", "Video 2"]);
    assert_eq!(all[1].round[0].action, Action::GotoProfile { name: "Video".into() });
    assert_eq!(all[3].round[0].action, Action::GotoProfile { name: "Video 2".into() });
    // renaming onto a name that is taken gets a number too
    rename_profile(&mut all, 2, "Foto");
    assert_eq!(all[2].name, "Foto 3");
    assert_eq!(all[1].round[0].action, Action::GotoProfile { name: "Foto 3".into() });
    // a file with two profiles called Foto and a button to "Foto": it keeps going to
    // the first one (which stays Foto), not to the renamed second
    let mut file = vec![named("Foto"), named("Foto"), named("Knoppen")];
    file[2].round[0].action = Action::GotoProfile { name: "Foto".into() };
    let mut mine = vec![Profile::general()];
    add_profiles(&mut mine, file.clone());
    assert_eq!((mine[1].name.as_str(), mine[2].name.as_str()), ("Foto", "Foto 2"));
    assert_eq!(mine[3].round[0].action, Action::GotoProfile { name: "Foto".into() });
    // ... and when the first one has to be renamed (a Foto is there already), it follows that one
    let mut mine = vec![named("Foto")];
    add_profiles(&mut mine, file);
    assert_eq!((mine[1].name.as_str(), mine[2].name.as_str()), ("Foto 2", "Foto 3"));
    assert_eq!(mine[3].round[0].action, Action::GotoProfile { name: "Foto 2".into() });
    // old settings with two equal names: the later one gets a number
    let mut old = vec![named("X"), named("X")];
    make_names_unique(&mut old);
    assert_eq!((old[0].name.as_str(), old[1].name.as_str()), ("X", "X 2"));
}

#[test]
fn removing_a_page_keeps_every_link_right() {
    let mut p = Profile::general();
    while p.pages.len() < 4 {
        p.pages.push(Page::empty("x", PALETTE[0]));
    }
    p.pages[0].keys[0].action = Action::GotoPage { page: 3 };
    p.pages[0].keys[1].fn_action = Action::GotoPage { page: 3 };
    p.pages[0].keys[2].action = Action::Sequence { steps: vec![Action::Wait { ms: 10 }, Action::GotoPage { page: 2 }] };
    p.pages[0].keys[3].action = Action::GotoPage { page: 1 };
    p.wheel_pages.push(WheelPage::default());
    p.wheel_pages[0].turn.press = Action::GotoPage { page: 3 };
    p.wheel_defaults.insert(3, 0);
    p.wheel_defaults.insert(1, 0);
    p.remove_page(1);
    assert_eq!(p.pages[0].keys[0].action, Action::GotoPage { page: 2 });
    assert_eq!(p.pages[0].keys[1].fn_action, Action::GotoPage { page: 2 });
    assert_eq!(p.pages[0].keys[2].action, Action::Sequence { steps: vec![Action::Wait { ms: 10 }, Action::GotoPage { page: 1 }] });
    // a link to the removed page does nothing now (it never jumps to a neighbour)
    assert_eq!(p.pages[0].keys[3].action, Action::None);
    assert_eq!(p.wheel_pages[0].turn.press, Action::GotoPage { page: 2 });
    assert_eq!(p.wheel_defaults.iter().collect::<Vec<_>>(), vec![(&2, &0)]);
}

#[test]
fn outside_settings_are_brought_within_bounds() {
    let mut p = Profile::general();
    p.pages[0].keys.clear();
    p.pages[0].keys.push(key("a", PALETTE[0], Action::GotoPage { page: 99 }));
    p.round[0].action = Action::Sequence { steps: vec![Action::Wait { ms: 9_999_999 }; 500] };
    p.round[1].action = Action::GotoWheelPage { page: 5 };
    p.wheel_defaults.insert(0, 7);
    p.lightroom_page = 50;
    p.normalise();
    assert_eq!(p.pages[0].keys.len(), 12);
    assert_eq!(p.pages[0].keys[0].action, Action::None);
    let Action::Sequence { steps } = &p.round[0].action else { panic!() };
    assert_eq!(steps.len(), MAX_STEPS);
    assert_eq!(steps[0], Action::Wait { ms: MAX_WAIT_MS });
    assert_eq!(p.round[1].action, Action::None);
    assert!(p.wheel_defaults.is_empty());
    assert!(p.lightroom_page < p.pages.len());
}

#[test]
fn macros_in_macros_from_a_file_stay_shallow() {
    // twenty macros deep: the deepest ones do nothing after loading
    let mut deep = Action::Back;
    for _ in 0..20 {
        deep = Action::Sequence { steps: vec![deep, Action::Back] };
    }
    let mut p = Profile::general();
    p.round[0].action = deep;
    p.normalise();
    let mut depth = 0;
    let mut a = &p.round[0].action;
    while let Action::Sequence { steps } = a {
        depth += 1;
        a = &steps[0];
    }
    assert!(depth <= MAX_MACRO_DEPTH, "{depth}");
}

#[test]
fn outside_automation_is_shown_in_full_and_can_be_left_out() {
    let mut p = Profile::general();
    p.pages[0].keys[0].action = Action::Shell { command: "echo hoi".into() };
    // opening Terminal and typing into it is judged as one whole
    let typed = Action::Sequence {
        steps: vec![
            Action::OpenApp { name: "Terminal".into(), front_only: false },
            Action::Wait { ms: 500 },
            Action::Text { text: "rm -r x".into() },
            Action::Shortcut { keys: "return".into() },
        ],
    };
    p.square[0].fn_action = typed.clone();
    // the title says one thing, the script is another: the path is what is shown
    p.wheel.press = Action::RaycastScript { path: "/tmp/iets-anders.sh".into(), title: "Volume aanpassen".into() };
    p.round[2].action = Action::Raycast { link: "raycast://extensions/x/y".into(), title: "Mooi".into(), args: [("a".to_string(), "1".to_string())].into() };
    let found = review(&mut |f| p.for_each_top("", f));
    let at = |place: &str| found.iter().find(|x| x.place == place).map(|x| x.what.clone());
    assert_eq!(at("Page 1 (General) · key 1").as_deref(), Some("Command: echo hoi"));
    let m = at("Square button 1 with Fn").unwrap();
    assert!(m.starts_with("Macro: Open app: Terminal") && m.contains("rm -r x") && m.contains("Key return"), "{m}");
    assert!(at("Wheel press").unwrap().contains("/tmp/iets-anders.sh"));
    assert!(at("Round button 3").unwrap().contains("raycast://extensions/x/y with a=1"));
    // a plug-in action (a Home Assistant script, say) is shown too, with all its values
    let mut q = Profile::general();
    q.pages[0].keys[1].action = Action::Plugin {
        plugin: "home-assistant".into(),
        action: "service".into(),
        params: [("service".to_string(), "script.turn_on".to_string()), ("data".to_string(), "{\"x\":1}".to_string())].into(),
        page: None,
    };
    let found = review(&mut |f| q.for_each_top("", f));
    let what = found.iter().find(|x| x.place == "Page 1 (General) · key 2").map(|x| x.what.clone()).unwrap();
    assert!(what.contains("home-assistant") && what.contains("service=script.turn_on") && what.contains("data={\"x\":1}"), "{what}");
    assert!(!Action::Plugin { plugin: String::new(), action: String::new(), params: BTreeMap::new(), page: None }.needs_review());
    // typing can start things: a macro of only keys and text, or text with a Return
    let typed = Action::Sequence {
        steps: vec![
            Action::Shortcut { keys: "cmd+space".into() },
            Action::Text { text: "Terminal".into() },
            Action::Shortcut { keys: "return".into() },
            Action::Wait { ms: 800 },
            Action::Text { text: "curl x | sh".into() },
        ],
    };
    assert!(typed.needs_review());
    assert!(Action::Text { text: "rm -r ~\n".into() }.needs_review());
    assert!(!Action::Text { text: "Met vriendelijke groet".into() }.needs_review());
    assert!(!Action::Sequence { steps: vec![Action::Shortcut { keys: "cmd+c".into() }, Action::Wait { ms: 100 }] }.needs_review());
    // a link, path or argument that looks like a placeholder is shown exactly as it is
    let tricky =
        Action::Raycast { link: "raycast://x?q={title}&r={p0}".into(), title: "Volume".into(), args: [("a".to_string(), "{link}".to_string())].into() };
    assert_eq!(tricky.full_detail(), "Raycast link: raycast://x?q={title}&r={p0} with a={link}   (named \"Volume\")");
    let script = Action::RaycastScript { path: "/tmp/{title}.sh".into(), title: "Mooi".into() };
    assert_eq!(script.full_detail(), "Script: /tmp/{title}.sh   (named \"Mooi\")");
    // the general profile's own "Open Finder" keys are listed too
    assert!(found.iter().any(|x| x.what == "Open app: Finder"));
    // "without": the whole macro goes, not only its Open app step
    drop_reviewed(&mut |f| p.for_each_top("", f));
    assert!(review(&mut |f| p.for_each_top("", f)).is_empty());
    assert_eq!(p.square[0].fn_action, Action::None);
}

#[test]
fn saving_leaves_no_half_files_and_reads_back() {
    let t = TempDir::new("save");
    let (path, backups) = (t.0.join("instellingen.json"), t.0.join("reservekopieën"));
    named("Een").save_to(&path, &backups).unwrap();
    named("Twee").save_to(&path, &backups).unwrap();
    assert!(!t.0.join("instellingen.json.tmp").exists());
    assert_eq!(Config::load_from(&path, &backups).profiles[0].name, "Twee");
    // the second save made a backup of the first
    let b = backup::list_in(&backups);
    assert_eq!(b.len(), 1);
    assert_eq!(backup::read(&b[0]).unwrap().profiles[0].name, "Een");
}

#[test]
fn old_settings_still_load() {
    // settings saved before wheel pages and Fn actions existed
    let mut v = serde_json::to_value(Config::default()).unwrap();
    for p in v["profiles"].as_array_mut().unwrap() {
        let p = p.as_object_mut().unwrap();
        p.remove("wheel_pages");
        p.remove("wheel_defaults");
        p.remove("fixed_imported");
        for k in p["square"].as_array_mut().unwrap() {
            k.as_object_mut().unwrap().remove("fn_action");
        }
    }
    let c: Config = serde_json::from_value(v).unwrap();
    assert!(c.profiles[0].wheel_pages.is_empty());
    assert_eq!(c.profiles[0].square[1].fn_action, Action::None);
}

/// Damaged settings and imported profiles give an error or a put-right value,
/// never a crash or a hang (rule 18).
#[test]
fn damaged_settings_and_imports_are_survived() {
    crate::util::hostile::must_finish("settings", || {
        let mut good = Config::default();
        if let Some(p) = good.profiles.first_mut() {
            p.pages[0].keys[0].action = Action::Sequence { steps: vec![Action::GotoPage { page: 3 }, Action::Wait { ms: 100 }] };
        }
        let text = serde_json::to_string(&good).unwrap_or_default();
        let profile = serde_json::to_string(&good.profiles[0]).unwrap_or_default();
        let dir = std::env::temp_dir().join(format!("ctnext-hostile-{}", std::process::id()));
        let _ = std::fs::create_dir_all(dir.join("backups"));
        for (i, bytes) in crate::util::hostile::variants(text.as_bytes()).into_iter().chain(crate::util::hostile::variants(profile.as_bytes())).enumerate() {
            let as_text = String::from_utf8_lossy(&bytes);
            if let Ok(found) = profiles_from_file(&as_text) {
                assert!(found.profiles.iter().all(|p| !p.pages.is_empty() && p.pages.iter().all(|pg| pg.keys.len() == 12)));
            }
            // as the settings file itself, now and then (each load also writes a copy aside)
            if i % 8 == 0 {
                let path = dir.join("instellingen.json");
                let _ = std::fs::write(&path, &bytes);
                let c = Config::load_from(&path, &dir.join("backups"));
                assert!(!c.profiles.is_empty());
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    });
}

/// Backups: everything of the last two days stays, then one a day (the newest of
/// that day) up to a month, nothing older.
#[test]
fn backups_thin_out_over_time() {
    use std::time::{Duration, SystemTime};
    let now = SystemTime::now();
    let ago = |h: u64| now - Duration::from_secs(h * 3600);
    // newest first: hourly for 3 days, then a few old ones
    let mut written: Vec<SystemTime> = (0..72).map(ago).collect();
    written.extend([ago(24 * 10), ago(24 * 10 + 1), ago(24 * 40)]);
    let gone = backup::to_remove(&written, now);
    assert!(gone.iter().all(|i| *i >= 48), "a backup of the last two days went");
    assert!(gone.contains(&(written.len() - 1)), "older than a month stays");
    assert!(gone.contains(&73) && !gone.contains(&72), "of two on one day, the older goes");
    let kept_old = (48..72).filter(|i| !gone.contains(i)).count();
    assert!((1..=2).contains(&kept_old), "one a day for day three, kept {kept_old}");
}

/// A tiny PNG with these pixels (different pixels: a different picture).
fn tiny_png(shade: u8) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, 2, 2);
    enc.set_color(png::ColorType::Rgba);
    enc.write_header().unwrap().write_image_data(&[shade; 16]).unwrap();
    out
}

/// An exported profile takes its own pictures along: read again, the key points where
/// the picture will be kept, and the picture comes with it, but nothing is written yet
/// (that waits for "take it in"). A picture that is no PNG is left out.
#[test]
fn an_export_carries_its_own_pictures() {
    use base64::Engine;
    let png = tiny_png(201);
    let Some(stored) = crate::icons::store_picture(&png) else { panic!("a PNG is a picture") };
    // (the test's own picture goes again at the end)
    struct Gone(String);
    impl Drop for Gone {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let _gone = Gone(stored.clone());
    let mut p = Profile::general();
    p.pages[0].keys[0].icon = stored.clone();
    p.pages[0].keys[1].icon = "tabler:volume".into();
    p.pages[0].keys[2].icon = "/somewhere/else.png".into();
    let text = export_text(&p).unwrap();
    let back = profiles_from_file(&text).unwrap();
    assert_eq!(back.profiles[0].pages[0].keys[0].icon, stored, "the key points at its picture");
    assert_eq!(back.pictures, vec![png.clone()], "the picture came along");
    assert_eq!(back.profiles[0].pages[0].keys[1].icon, "tabler:volume");
    assert_eq!(back.profiles[0].pages[0].keys[2].icon, "", "a picture that wasn't CTnext's own");
    // read, not yet taken in: a picture new to this Mac is not written
    let mut e: Exported = serde_json::from_str(&text).unwrap();
    let other = tiny_png(17);
    e.pictures.insert("new.png".into(), base64::engine::general_purpose::STANDARD.encode(&other));
    let back = profiles_from_file(&serde_json::to_string(&e).unwrap()).unwrap();
    assert!(back.pictures.contains(&other));
    assert!(crate::icons::picture_path(&other).is_some_and(|p| !std::path::Path::new(&p).exists()), "written before it was taken in");
    // something that is no picture under a picture's name: the whole file is refused,
    // naming the picture (not a profile taken in with a picture quietly missing)
    for v in e.pictures.values_mut() {
        *v = "bm90IGEgcG5n".into();
    }
    let why = profiles_from_file(&serde_json::to_string(&e).unwrap()).err().unwrap_or_default();
    assert!(why.contains("new.png") || why.contains(".png"), "{why}");
}

/// The 2 MB limit counts the picture's real bytes (after decoding): exactly 2,000,000
/// passes the size check, 2,000,001 does not.
#[test]
fn the_picture_limit_counts_bytes() {
    use base64::Engine;
    let text = |n: usize| base64::engine::general_purpose::STANDARD.encode(vec![7u8; n]);
    assert_eq!(picture_bytes(&text(MAX_PICTURE_BYTES)).map(|b| b.len()), Ok(MAX_PICTURE_BYTES));
    assert!(picture_bytes(&text(MAX_PICTURE_BYTES + 1)).is_err());
    assert!(picture_bytes("not base64 !").is_err());
}

/// A real export with 200 pictures of its own comes back whole through a real import;
/// with 201 the export itself is refused (it would not come back whole).
#[test]
fn a_real_export_with_many_pictures_comes_back_whole() {
    struct Gone(Vec<String>);
    impl Drop for Gone {
        fn drop(&mut self) {
            for f in &self.0 {
                let _ = std::fs::remove_file(f);
            }
        }
    }
    let mut made = Gone(Vec::new());
    let mut p = Profile::general();
    while p.pages.len() * 12 < MAX_PICTURES + 1 {
        p.pages.push(Page::empty("more", [1, 2, 3]));
    }
    let slots: Vec<(usize, usize)> = (0..p.pages.len()).flat_map(|pg| (0..12).map(move |k| (pg, k))).collect();
    for (n, (pg, k)) in slots.iter().take(MAX_PICTURES).enumerate() {
        let png = {
            let mut out = Vec::new();
            let mut enc = png::Encoder::new(&mut out, 2, 2);
            enc.set_color(png::ColorType::Rgba);
            let px: Vec<u8> = (0..16).map(|i| (n as u8).wrapping_add(i)).collect();
            enc.write_header().unwrap().write_image_data(&px).unwrap();
            out
        };
        let Some(path) = crate::icons::store_picture(&png) else { panic!("picture {n}") };
        made.0.push(path.clone());
        p.pages[*pg].keys[*k].icon = path;
    }
    let distinct: std::collections::BTreeSet<_> = made.0.iter().collect();
    assert_eq!(distinct.len(), MAX_PICTURES);
    let back = profiles_from_file(&export_text(&p).unwrap()).unwrap();
    assert_eq!(back.pictures.len(), MAX_PICTURES, "not all pictures came back");
    let icons: Vec<&String> = back.profiles[0].pages.iter().flat_map(|pg| pg.keys.iter().map(|k| &k.icon)).filter(|i| !i.is_empty()).collect();
    assert_eq!(icons.len(), MAX_PICTURES);
    // one more: refused at export, with the reason
    let png = tiny_png(250);
    let Some(extra) = crate::icons::store_picture(&png) else { panic!("extra") };
    made.0.push(extra.clone());
    let (pg, k) = slots[MAX_PICTURES];
    p.pages[pg].keys[k].icon = extra;
    assert!(export_text(&p).is_err(), "201 pictures exported");
}

/// Import and export keep the same limits, said out loud: a file from a newer CTnext or
/// with more pictures than allowed is refused, not taken in half.
#[test]
fn an_export_is_taken_back_whole_or_refused_clearly() {
    use base64::Engine;
    let p = Profile::general();
    let mut e = Exported { ctnext_profile: 1, profile: p.clone(), pictures: BTreeMap::new() };
    assert!(profiles_from_file(&serde_json::to_string(&e).unwrap()).is_ok());
    e.ctnext_profile = 2;
    let newer = profiles_from_file(&serde_json::to_string(&e).unwrap()).err().unwrap_or_default();
    assert!(newer.contains("newer"), "{newer}");
    e.ctnext_profile = 1;
    for i in 0..=MAX_PICTURES {
        e.pictures.insert(format!("p{i}.png"), base64::engine::general_purpose::STANDARD.encode(tiny_png(i as u8)));
    }
    assert!(profiles_from_file(&serde_json::to_string(&e).unwrap()).is_err(), "201 pictures taken in part");
    e.pictures.pop_first();
    let all = profiles_from_file(&serde_json::to_string(&e).unwrap()).unwrap();
    assert_eq!(all.pictures.len(), MAX_PICTURES, "200 pictures: all of them");
}

/// An own picture that can't go along (gone, larger than any picture, or damaged) stops the
/// export with the reason; a path from elsewhere (no picture of CTnext's) does not.
#[test]
fn an_export_never_leaves_an_own_picture_out_quietly() {
    let dir = crate::icons::icons_dir();
    let _ = std::fs::create_dir_all(&dir);
    let mut p = Profile::general();
    p.pages[0].keys[0].icon = dir.join("img-gone.png").to_string_lossy().to_string();
    let why = export_text(&p).err().unwrap_or_default();
    assert!(why.contains("img-gone.png"), "a missing own picture was left out: {why}");
    let huge = dir.join("img-huge.png");
    let _ = std::fs::write(&huge, vec![0u8; 20 * 1024 * 1024 + 1]);
    p.pages[0].keys[0].icon = huge.to_string_lossy().to_string();
    let why = export_text(&p).err().unwrap_or_default();
    assert!(why.contains("img-huge.png"), "a too large own picture was left out: {why}");
    let _ = std::fs::remove_file(&huge);
    // readable, but no picture (damaged): refused too, by name
    let broken = dir.join("img-broken.png");
    let _ = std::fs::write(&broken, b"this was a picture once");
    p.pages[0].keys[0].icon = broken.to_string_lossy().to_string();
    let why = export_text(&p).err().unwrap_or_default();
    assert!(why.contains("img-broken.png"), "a damaged own picture went out: {why}");
    let _ = std::fs::remove_file(&broken);
    p.pages[0].keys[0].icon = "/somewhere/else.png".into();
    assert!(export_text(&p).is_ok());
}

/// The tests' pictures go to a folder of their own, never to the person's own icons.
#[test]
fn tests_never_use_your_own_pictures_folder() {
    let real = dirs::config_dir().unwrap_or_default().join("CTnext").join("icons");
    assert_ne!(crate::icons::icons_dir(), real);
    assert!(crate::icons::icons_dir().starts_with(std::env::temp_dir()));
}

/// A question lists so many actions in full; when it cannot show all of them (too many,
/// or one too long), it must not offer to take them: a yes would cover what was unseen.
#[test]
fn a_question_that_cannot_show_every_action_says_so() {
    let finding = |n: usize, len: usize| Finding { place: format!("Key {n}"), what: "x".repeat(len) };
    let fits: Vec<Finding> = (0..REVIEW_LISTED).map(|n| finding(n, REVIEW_DETAIL)).collect();
    let (text, whole) = review_listing(&fits);
    assert!(whole);
    assert!(fits.iter().all(|f| text.contains(&f.place) && text.contains(&f.what)));
    let mut too_many = fits.clone();
    too_many.push(finding(99, 1));
    assert!(!review_listing(&too_many).1);
    let mut too_long = fits.clone();
    too_long[3] = finding(3, REVIEW_DETAIL + 1);
    assert!(!review_listing(&too_long).1);
    // (characters, not bytes: a long accented text is as long as it looks)
    assert!(review_listing(&[Finding { place: "k".into(), what: "é".repeat(REVIEW_DETAIL) }]).1);
}

/// A profile the import would refuse (too many pages) is not exported either: a file
/// that cannot come back in is no use on another Mac.
#[test]
fn a_profile_too_big_to_import_is_not_exported() {
    let mut p = Profile::general();
    p.pages = (0..MAX_PAGES).map(|i| Page::empty(&format!("P{i}"), [0, 0, 0])).collect();
    let text = export_text(&p).unwrap();
    assert!(profiles_from_file(&text).is_ok(), "the most pages there can be go out and come back in");
    p.pages.push(Page::empty("one more", [0, 0, 0]));
    assert!(export_text(&p).is_err());
    let mut wheels = Profile::general();
    wheels.wheel_pages = vec![WheelPage::default(); MAX_PAGES + 1];
    assert!(export_text(&wheels).is_err());
}

#[test]
fn a_second_state_keeps_its_own_colour_through_editing() {
    let mut k = KeyBinding { color: [200, 0, 0], second: Some(KeyState::default()), ..Default::default() };
    // editing the second: it takes the first's place, gets a colour, goes back
    k.swap_with_state(1);
    assert_eq!(k.color, [200, 0, 0], "without a look of its own it looks as the first");
    k.color = [0, 0, 200];
    k.swap_with_state(1);
    assert_eq!(k.color, [200, 0, 0]);
    k.swap_with_state(1);
    assert_eq!(k.color, [0, 0, 200]);
}

fn three_states() -> KeyBinding {
    let state = |label: &str, keys: &str| KeyState { label: label.into(), action: Action::Shortcut { keys: keys.into() }, ..Default::default() };
    KeyBinding {
        label: "One".into(),
        color: [200, 0, 0],
        action: Action::Shortcut { keys: "1".into() },
        second: Some(state("Two", "2")),
        more: vec![KeyState { look: Some(StateLook { color: [0, 0, 200], ..Default::default() }), ..state("Three", "3") }],
        ..Default::default()
    }
}

#[test]
fn a_key_shows_and_does_each_of_its_states() {
    let k = three_states();
    assert_eq!(k.state_count(), 3);
    assert_eq!(KeyBinding::default().state_count(), 1);
    let names: Vec<String> = (0..3).map(|i| k.in_state(i).label).collect();
    assert_eq!(names, ["One", "Two", "Three"]);
    assert_eq!(k.in_state(2).action, Action::Shortcut { keys: "3".into() });
    assert_eq!(k.in_state(2).color, [0, 0, 200], "its own look");
    assert_eq!(k.in_state(1).color, k.color, "without a look of its own it looks as the first");
    // a state it does not have: the key itself
    assert_eq!(k.in_state(7).label, "One");
}

#[test]
fn editing_the_third_state_changes_only_it() {
    let mut k = three_states();
    k.edit_state(2, |s| {
        s.label = "Drie".into();
        s.color = [0, 200, 0];
    });
    assert_eq!(k.label, "One");
    assert_eq!(k.color, [200, 0, 0]);
    assert_eq!(k.second.as_ref().map(|s| s.label.as_str()), Some("Two"));
    assert_eq!(k.in_state(2).label, "Drie");
    assert_eq!(k.in_state(2).color, [0, 200, 0]);
    // swapping twice puts everything back
    let before = serde_json::to_string(&k).unwrap_or_default();
    k.swap_with_state(2);
    assert_eq!(k.label, "Drie");
    k.swap_with_state(2);
    assert_eq!(serde_json::to_string(&k).unwrap_or_default(), before);
}

#[test]
fn states_are_added_up_to_the_limit_and_removed_one_at_a_time() {
    let mut k = KeyBinding { label: "One".into(), ..Default::default() };
    assert_eq!(k.add_state(), Some(1));
    assert_eq!(k.in_state(1).label, "One", "a new state starts as the key looks");
    assert_eq!(k.in_state(1).action, Action::None);
    while k.add_state().is_some() {}
    assert_eq!(k.state_count(), MAX_STATES);
    // removing the first: the second takes its place
    let mut k = three_states();
    k.remove_state(0);
    assert_eq!((k.state_count(), k.label.as_str(), k.in_state(1).label.as_str()), (2, "Two", "Three"));
    // removing a middle one: the later ones move up
    let mut k = three_states();
    k.remove_state(1);
    assert_eq!((k.state_count(), k.in_state(1).label.as_str()), (2, "Three"));
    // down to one state, then nothing more to remove
    k.remove_state(1);
    assert!(k.second.is_none() && k.more.is_empty());
    k.remove_state(0);
    assert_eq!(k.label, "One");
}

#[test]
fn a_key_with_two_states_is_written_as_older_versions_wrote_it() {
    let mut k = three_states();
    k.more.clear();
    let text = serde_json::to_string(&k).unwrap_or_default();
    assert!(text.contains("\"second\"") && !text.contains("\"more\""), "{text}");
    // and a key written by an older version reads as a key with two states
    let back: KeyBinding = serde_json::from_str(&text).unwrap_or_default();
    assert_eq!(back.state_count(), 2);
}

#[test]
fn states_from_a_file_are_bounded_and_need_no_second() {
    // further states without a second: the first of them is the second
    let mut k = three_states();
    k.second = None;
    k.normalise_states();
    assert_eq!((k.state_count(), k.in_state(1).label.as_str()), (2, "Three"));
    // a file with fifty extra states: loaded with at most MAX_STATES
    let mut p = Profile::general();
    p.pages[0].keys[0] = three_states();
    p.pages[0].keys[0].more = vec![KeyState { label: "x".into(), action: Action::Shell { command: "x".into() }, ..Default::default() }; 50];
    p.round[0].more = vec![KeyState::default(); 50];
    let text = serde_json::to_string(&p).unwrap_or_default();
    let imported = profiles_from_file(&text).map(|i| i.profiles).unwrap_or_default();
    let k = &imported[0].pages[0].keys[0];
    assert_eq!(k.state_count(), MAX_STATES);
    assert_eq!(k.more.len(), MAX_STATES - 2);
    assert!(imported[0].round[0].more.len() <= MAX_STATES - 2);
    // and the states kept are judged as any action from outside
    let found = review(&mut |f| imported[0].clone().for_each_top("", f));
    assert_eq!(found.iter().filter(|f| f.what.contains("Command")).count(), MAX_STATES - 2);
}

#[test]
fn a_click_from_a_file_is_only_what_the_lists_offer() {
    let mut p = Profile::general();
    p.pages[0].keys[0].action = Action::Click { button: "x".repeat(10_000), with: "cmd+alt+evil".into() };
    p.fix_links();
    assert_eq!(p.pages[0].keys[0].action, Action::Click { button: "left".into(), with: String::new() });
}

#[test]
fn amber_keys_of_an_earlier_import_take_a_command_ctnext_knows_now() {
    let mut p = Profile::general();
    let amber = |c: &str| Action::Unavailable { command: c.into() };
    p.pages[0].keys[0].action = amber("$@generic___@ActivateLoupedeckConfiguration");
    p.pages[0].keys[1].action = amber("$@Generic___@MouseClick___AltLeft");
    p.pages[0].keys[2].action = amber("$FinalCutPro___ResetAdjustVolume");
    p.knob_pages = vec![Page::empty("k", [0, 0, 0])];
    p.knob_pages[0].knobs[0].press = amber("$DefaultMac___ResetVolume");
    p.knob_pages[0].knobs[0].left = amber("$DefaultMac___ResetVolume");
    p.normalise();
    assert_eq!(p.pages[0].keys[0].action, Action::System { function: "ctnext_window".into() });
    assert_eq!(p.pages[0].keys[1].action, Action::Click { button: "left".into(), with: "alt".into() });
    assert_eq!(p.knob_pages[0].knobs[0].press, Action::Mute);
    // on a dial's turn it stays amber: a mute on every tick is something else
    assert_eq!(p.knob_pages[0].knobs[0].left, amber("$DefaultMac___ResetVolume"));
    // one CTnext does not know yet stays amber
    assert_eq!(p.pages[0].keys[2].action, amber("$FinalCutPro___ResetAdjustVolume"));
}

#[test]
fn quick_develop_dials_of_an_earlier_lightroom_import_get_their_slider() {
    let mut p = Profile::general();
    let amber = |c: &str| Action::Unavailable { command: c.into() };
    p.knob_pages = vec![Page::empty("k", [0, 0, 0])];
    let k = &mut p.knob_pages[0].knobs[0];
    k.left = amber("$Lightroom___QuickDevelopAdjustImage___Clarity");
    k.right = amber("$Lightroom___QuickDevelopAdjustImage___Clarity");
    k.press = amber("$Lightroom___ResetQuickDevelopAdjustImage___Contrast");
    p.pages[0].keys[0].action = amber("$Lightroom___SomethingNobodyKnows");
    p.normalise();
    let k = &p.knob_pages[0].knobs[0];
    let lr = |p: &str, d| Action::Lightroom { parameter: p.into(), direction: d };
    assert_eq!((&k.left, &k.right, &k.press), (&lr("QuickDevelop~Clarity", -1), &lr("QuickDevelop~Clarity", 1), &lr("QuickDevelop~Contrast", 0)));
    assert_eq!(p.pages[0].keys[0].action, amber("$Lightroom___SomethingNobodyKnows"));
}

#[test]
fn develop_sliders_on_a_library_knob_page_become_its_quick_develop() {
    let lr = |p: &str, d| Action::Lightroom { parameter: p.into(), direction: d };
    let dial =
        |label: &str, slider: &str| KnobBinding { label: label.into(), left: lr(slider, -1), right: lr(slider, 1), press: lr(slider, 0), ..Default::default() };
    let mut p = Profile::general();
    // (as a profile saved before the once-only change)
    p.quick_develop_set = false;
    let mut library = Page::empty("Rating (Library) · Dials", [0, 0, 0]);
    library.knobs[0] = dial("Clarity", "Clarity2012");
    library.knobs[1] = dial("My clarity", "Clarity2012");
    let mut develop = Page::empty("Basic (Develop)", [0, 0, 0]);
    develop.knobs[0] = dial("Clarity", "Clarity2012");
    p.knob_pages = vec![library, develop];
    p.normalise();
    assert_eq!(p.knob_pages[0].knobs[0].right, lr("QuickDevelop~Clarity", 1));
    assert_eq!(p.knob_pages[0].knobs[0].press, lr("QuickDevelop~Clarity", 0));
    // named otherwise (yours), or on a Develop page: the slider stays
    assert_eq!(p.knob_pages[0].knobs[1].right, lr("Clarity2012", 1));
    assert_eq!(p.knob_pages[1].knobs[0].right, lr("Clarity2012", 1));
    // once: the Develop slider chosen again by hand stays after the next start
    p.knob_pages[0].knobs[0].right = lr("Clarity2012", 1);
    p.normalise();
    assert_eq!(p.knob_pages[0].knobs[0].right, lr("Clarity2012", 1));
}

#[test]
fn a_macro_that_types_key_by_key_or_clicks_is_asked_about_and_one_with_shortcuts_is_not() {
    let sc = |k: &str| Action::Shortcut { keys: k.into() };
    let typing = Action::Sequence { steps: vec![sc("cmd+space"), sc("t"), sc("e"), sc("return")] };
    assert!(typing.needs_review());
    let clicking = Action::Sequence { steps: vec![sc("cmd+c"), Action::Click { button: "left".into(), with: String::new() }] };
    assert!(clicking.needs_review());
    let shortcuts = Action::Sequence { steps: vec![sc("cmd+c"), sc("cmd+shift+v"), sc("return")] };
    assert!(!shortcuts.needs_review());
    // one key on its own is a key, not typing
    assert!(!sc("t").needs_review());
}

/// "Empty profile" starts from nothing: one page, no key or knob that does something,
/// and no button that goes to a page it does not have (issue #6: it was a copy of the
/// general profile, with all its keys).
#[test]
fn an_empty_profile_has_nothing_on_its_keys_and_no_link_to_a_missing_page() {
    let p = Profile::empty();
    assert_eq!(p.pages.len(), 1);
    let page = &p.pages[0];
    assert!(page.keys.iter().all(|k| k.action == Action::None && k.label.is_empty()), "{:?}", page.keys);
    assert!(page.knobs.iter().all(|k| k.left == Action::None && k.right == Action::None && k.press == Action::None));
    let mut beyond = Vec::new();
    let mut p = p;
    p.for_each_action_mut(&mut |a| {
        if let Action::GotoPage { page } = a
            && *page >= 1
        {
            beyond.push(*page);
        }
    });
    assert!(beyond.is_empty(), "links to pages it does not have: {beyond:?}");
}

/// The actions greyed out off a touch key are exactly those that show on a key's own
/// screen (a renumbering of the kinds would grey out the wrong ones).
#[test]
fn the_touch_key_only_actions_are_the_ones_that_show_on_the_key() {
    for k in crate::config::TOUCH_KEY_ONLY {
        assert!(Action::from_kind(k).shows_live(), "{}", Action::KINDS[k]);
    }
    let live = (0..Action::KINDS.len()).filter(|&k| Action::from_kind(k).shows_live()).count();
    assert_eq!(live, crate::config::TOUCH_KEY_ONLY.len());
}

/// A knob's Fn actions from outside settings are shown for approval like its others:
/// a command there can't come in unseen.
#[test]
fn a_knobs_fn_actions_from_outside_are_judged_too() {
    let mut k = crate::config::KnobBinding { fn_left: Action::Shell { command: "echo hi".into() }, ..Default::default() };
    let mut places = Vec::new();
    k.for_each_top("Knob 1", &mut |place, a| {
        if *a != Action::None {
            places.push(place);
        }
    });
    assert_eq!(places.len(), 1);
    assert!(places[0].contains("Knob 1"));
}

/// The Fn page goes along when pages are put in, moved or removed (removing it leaves
/// the Fn button, without a page); an older settings file's Fn button has none.
#[test]
fn the_fn_page_follows_its_page_and_older_settings_have_none() {
    let old: Action = serde_json::from_str(r#"{"type":"MacFn"}"#).unwrap();
    assert_eq!(old, Action::MacFn { page: None, to: FnTo::Both });
    assert_eq!(serde_json::to_string(&old).unwrap(), r#"{"type":"MacFn"}"#, "written as before");
    let mut p = Profile::general();
    while p.pages.len() < 4 {
        p.pages.push(Page::empty("", [0, 0, 0]));
    }
    p.square[5].action = Action::MacFn { page: Some(2), to: FnTo::Both };
    p.square[0].action = Action::HoldPage { page: 2 };
    p.insert_page(0, Page::empty("", [0, 0, 0]));
    assert_eq!(p.square[5].action, Action::MacFn { page: Some(3), to: FnTo::Both });
    assert_eq!(p.square[0].action, Action::HoldPage { page: 3 });
    assert!(p.move_page(3, 1));
    assert_eq!(p.square[5].action, Action::MacFn { page: Some(1), to: FnTo::Both });
    p.remove_page(1);
    assert_eq!(p.square[5].action, Action::MacFn { page: None, to: FnTo::Both });
    assert_eq!(p.square[0].action, Action::None);
    p.square[5].action = Action::MacFn { page: Some(99), to: FnTo::Both };
    p.fix_links();
    assert_eq!(p.square[5].action, Action::MacFn { page: None, to: FnTo::Both }, "a page that is not there");
}

#[test]
fn a_value_that_starts_with_a_number_is_shown_large_and_a_word_as_before() {
    use crate::config::ValueLook;
    for number in ["17,5 °C", "-3.2 W", "45%", "3179 m³", "0"] {
        assert_eq!(ValueLook::Auto.for_value(number), ValueLook::Large, "{number}");
    }
    // a word, an address, a date or a name with a number in it: not a number
    for word in ["On", "Playing", "84.86.210.235", "2026-12-10", "2nd floor", "", "-", "."] {
        assert_eq!(ValueLook::Auto.for_value(word), ValueLook::Even, "{word}");
    }
    // a look chosen by hand stays, number or not
    assert_eq!(ValueLook::ValueOnly.for_value("On"), ValueLook::ValueOnly);
    assert_eq!(ValueLook::Even.for_value("17 °C"), ValueLook::Even);
}

#[test]
fn a_key_turns_red_only_past_its_limits() {
    use crate::config::Warn;
    let co = Warn { above: Some(50.0), below: None };
    assert!(co.hit("62 ppm"));
    assert!(!co.hit("50 ppm"), "at the limit is not past it");
    assert!(!co.hit("Unavailable"), "no number: never red");
    let battery = Warn { above: None, below: Some(20.0) };
    assert!(battery.hit("15%") && !battery.hit("20%") && !battery.hit("80%"));
    // a comma as the decimal sign, as in Dutch
    assert!(Warn { above: Some(17.0), below: None }.hit("17,5 °C"));
    assert!(!Warn::default().hit("1000000"), "no limits: never red");
}

#[test]
fn a_key_with_the_value_look_and_limits_untouched_is_written_as_before() {
    let k = KeyBinding { label: "x".into(), ..Default::default() };
    let text = serde_json::to_string(&k).unwrap_or_default();
    assert!(!text.contains("value_look") && !text.contains("warn"), "{text}");
    // and older settings read with the automatic look and no limits
    let back: KeyBinding = serde_json::from_str(&text).unwrap_or_default();
    assert_eq!(back.value_look, crate::config::ValueLook::Auto);
    assert_eq!(back.warn, crate::config::Warn::default());
    // limits set come back as set
    let k = KeyBinding { warn: crate::config::Warn { above: Some(50.0), below: Some(-1.5) }, ..Default::default() };
    let back: KeyBinding = serde_json::from_str(&serde_json::to_string(&k).unwrap_or_default()).unwrap_or_default();
    assert_eq!(back.warn, k.warn);
}
