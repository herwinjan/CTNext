use super::*;

/// Searching finds a bit of a name anywhere, in the label or the id, "_" or not.
#[test]
fn a_search_finds_part_of_a_name() {
    let keys: Vec<String> =
        ["Solar Power sensor.solar_power", "P1 Meter Power sensor.p1_meter_power", "Woonkamer light.woonkamer"].iter().map(|k| search_text(k)).collect();
    assert_eq!(search_lines(&keys, "p1_meter"), vec![1]);
    assert_eq!(search_lines(&keys, "meter power"), vec![1]);
    assert_eq!(search_lines(&keys, "POWER"), vec![0, 1]);
    assert_eq!(search_lines(&keys, "sensor.p1"), vec![1]);
    assert_eq!(search_lines(&keys, ""), vec![0, 1, 2]);
    assert!(search_lines(&keys, "keuken").is_empty());
}

/// A setting changed in the Action tab gives the action with that setting, and
/// only for the kind it belongs to.
#[test]
fn settings_change_the_action() {
    let set = |a: &Action, f: Field, text: &str, i: isize| changed_action(a, &f, text, i, false);
    assert_eq!(set(&Action::Shortcut { keys: "a".into() }, Field::Keys, " cmd+z ", -1), Some(Action::Shortcut { keys: "cmd+z".into() }));
    assert_eq!(set(&Action::Volume { step: 1 }, Field::Int(IntField::Step), "250", -1), Some(Action::Volume { step: 100 }));
    assert_eq!(set(&Action::Volume { step: 1 }, Field::Int(IntField::Step), "veel", -1), None);
    // a shortcut may be typed in the Mac's signs or in words; it is kept in words
    let keys = |text: &str| set(&Action::Shortcut { keys: "a".into() }, Field::Keys, text, -1);
    for kept in ["cmd+shift+z", "ctrl+alt+left", "f5", "cmd+space", "delete"] {
        let shown = crate::config::shortcut_signs(kept);
        assert_ne!(shown, kept, "{kept} is shown in signs");
        assert_eq!(keys(&shown), Some(Action::Shortcut { keys: kept.into() }), "{shown} reads back as {kept}");
    }
    assert_eq!(keys("⌘+shift+z"), Some(Action::Shortcut { keys: "cmd+shift+z".into() }));
    // a wait is typed in seconds, with a comma or a point; the longest wait is the limit
    let wait = |text| set(&Action::Wait { ms: 300 }, Field::Int(IntField::Ms), text, -1);
    assert_eq!(wait("0,5"), Some(Action::Wait { ms: 500 }));
    assert_eq!(wait("1.25"), Some(Action::Wait { ms: 1250 }));
    assert_eq!(wait("9999"), Some(Action::Wait { ms: crate::config::MAX_WAIT_MS }));
    assert_eq!(wait("-1"), None);
    assert_eq!(wait("veel"), None);
    assert_eq!(set(&Action::GotoPage { page: 0 }, Field::Choose(ChooseField::Page, vec!["0".into(), "1".into()]), "", 1), Some(Action::GotoPage { page: 1 }));
    let apps = vec!["/Applications/Safari.app".to_string()];
    assert_eq!(
        set(&Action::OpenApp { name: String::new(), front_only: false }, Field::App(apps.clone()), "Safari", 0),
        Some(Action::OpenApp { name: apps[0].clone(), front_only: false })
    );
    // a field of another kind: nothing
    assert_eq!(set(&Action::Text { text: "x".into() }, Field::Keys, "cmd+c", -1), None);
    // a long list: typed by its value (an id) or its label
    let p = Action::Plugin { plugin: "home-assistant".into(), action: "state".into(), params: Default::default(), page: None };
    let f = || Field::PluginParam("entity".into(), vec!["sensor.p1_meter_power".into()], vec!["P1 Meter Power · sensor.p1_meter_power".into()]);
    for typed in ["sensor.p1_meter_power", "P1 Meter Power · sensor.p1_meter_power"] {
        let Some(Action::Plugin { params, .. }) = set(&p, f(), typed, -1) else { panic!("{typed}") };
        assert_eq!(params["entity"], "sensor.p1_meter_power");
    }
    assert_eq!(set(&p, f(), "nothing like it", -1), None);
}

/// The steps of a macro: one more after an action, added, moved, removed; with one
/// step left it is that action again; a setting of a step changes only that step.
#[test]
fn a_macros_steps_are_added_moved_and_removed() {
    let one = Action::Shortcut { keys: "cmd+c".into() };
    let two = step_op(&one, StepOp::Then).unwrap();
    assert_eq!(two, Action::Sequence { steps: vec![one.clone(), Action::None] });
    let three = step_op(&two, StepOp::Add).unwrap();
    let Action::Sequence { steps } = &three else { panic!() };
    assert_eq!(steps.len(), 3);
    let moved = step_op(&two, StepOp::Down(0)).unwrap();
    assert_eq!(moved, Action::Sequence { steps: vec![Action::None, one.clone()] });
    assert!(step_op(&two, StepOp::Up(0)).is_none());
    assert_eq!(step_op(&two, StepOp::Remove(1)).unwrap(), one);
    let changed = with_step(&two, Some(1), Action::Wait { ms: 200 });
    assert_eq!(changed, Action::Sequence { steps: vec![one.clone(), Action::Wait { ms: 200 }] });
    assert_eq!(step_of(&changed, Some(1)), Some(&Action::Wait { ms: 200 }));
    assert_eq!(with_step(&one, None, Action::Mute), Action::Mute);
    // Lightroom: a command has no direction
    let lr = Action::Lightroom { parameter: "Exposure".into(), direction: 1 };
    let f = Field::LrDirection;
    assert_eq!(changed_action(&lr, &f, "", 0, false), Some(Action::Lightroom { parameter: "Exposure".into(), direction: -1 }));
}

#[test]
fn a_macro_in_a_macro_unfolds_into_its_steps_in_the_same_order() {
    let (a, b, c) = (Action::Shortcut { keys: "cmd+c".into() }, Action::Wait { ms: 100 }, Action::Mute);
    let outer = Action::Sequence { steps: vec![a.clone(), Action::Sequence { steps: vec![b.clone(), c.clone()] }, Action::NextPage] };
    let flat = step_op(&outer, StepOp::Unfold(1)).unwrap();
    assert_eq!(flat, Action::Sequence { steps: vec![a.clone(), b, c, Action::NextPage] });
    // a step that is no macro: nothing to unfold
    assert!(step_op(&flat, StepOp::Unfold(0)).is_none());
    // never longer than a macro may be
    let big = Action::Sequence { steps: vec![a.clone(), Action::Sequence { steps: vec![a.clone(); crate::config::MAX_STEPS] }] };
    let Some(Action::Sequence { steps }) = step_op(&big, StepOp::Unfold(1)) else { panic!() };
    assert_eq!(steps.len(), crate::config::MAX_STEPS);
}

/// A rounded rectangle smaller than its corner (a canvas cut to one pixel) gives a
/// coverage between 0 and 1, never a panic (clamp panics when its bounds cross).
#[test]
fn a_rectangle_smaller_than_its_corner_is_drawn_without_a_panic() {
    for (w, h) in [(1.0, 1.0), (0.0, 30.0), (30.0, 2.0)] {
        let a = draw::inside(0, 0, 0.0, 0.0, w, h, 10.0);
        assert!((0.0..=1.0).contains(&a), "{w}x{h}: {a}");
    }
}
