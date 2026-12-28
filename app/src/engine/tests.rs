use super::*;
use crate::config::{Config, FnTo, GHOST_RIM};

/// A finger that has been on the wheel screen for a moment (a real tap, no ghost).
fn age_touch(l: &mut Live) {
    if let Some(t) = l.wheel_touch.as_mut() {
        t.2 -= Duration::from_millis(100);
    }
}

#[test]
fn a_short_still_touch_on_the_rim_is_a_ghost_and_a_quick_real_tap_is_not() {
    let ms = Duration::from_millis;
    for (x, y, t) in [(46, 194, 11), (44, 195, 11), (164, 227, 10), (45, 195, 30), (51, 190, 11), (45, 195, 90)] {
        assert!(is_ghost(x, y, x, y, ms(t), GHOST_RIM), "{x},{y} {t} ms");
    }
    // real taps: in the middle, or on the rim but longer, or moving
    assert!(!is_ghost(120, 200, 120, 200, ms(60), GHOST_RIM));
    // quick real taps in the middle (on Tone Curve, 2 Dec): as short as a ghost
    for (x, y, t) in [(121, 63, 9), (121, 60, 32), (125, 72, 32), (120, 62, 11)] {
        assert!(!is_ghost(x, y, x, y, ms(t), GHOST_RIM), "{x},{y} {t} ms");
    }
    assert!(!is_ghost(45, 195, 45, 195, ms(150), GHOST_RIM));
    assert!(!is_ghost(45, 195, 60, 180, ms(80), GHOST_RIM));
    // a console whose made-up touches come further inside (28 Dec: 60,180 and 54,187,
    // 9 to 30 ms): taps with the standard rim, ghosts with a rim set nearer the middle;
    // a quick tap in the middle stays one
    for (x, y, t) in [(60, 180, 11), (54, 187, 30), (52, 189, 11)] {
        assert!(!is_ghost(x, y, x, y, ms(t), GHOST_RIM), "{x},{y} {t} ms");
        assert!(is_ghost(x, y, x, y, ms(t), 80), "{x},{y} {t} ms");
    }
    assert!(!is_ghost(121, 63, 121, 63, ms(9), 80));
}

#[test]
fn a_longer_touch_at_the_ghost_spot_is_a_ghost_too() {
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    let now = Instant::now();
    let ms = Duration::from_millis;
    // nothing seen there yet: a 126 ms still touch on the rim is a real tap
    assert!(!l.ghost_spot_near(45, 195, 45, 195, ms(126), now));
    l.remember_ghost(45, 195, now);
    // after ghosts there, the same touch (as seen on 22 Nov 12:39) is a ghost
    assert!(l.ghost_spot_near(46, 194, 46, 194, ms(126), now));
    // and one of 445 ms (seen on 14 Dec, counted as a tap then); but not a press longer
    // than a tap, a moving finger, another spot, or long after
    assert!(l.ghost_spot_near(45, 195, 45, 195, ms(445), now));
    assert!(!l.ghost_spot_near(45, 195, 45, 195, ms(800), now));
    assert!(!l.ghost_spot_near(45, 195, 70, 170, ms(126), now));
    assert!(!l.ghost_spot_near(120, 200, 120, 200, ms(126), now));
    assert!(!l.ghost_spot_near(45, 195, 45, 195, ms(126), now + Duration::from_secs(61)));
}

#[test]
fn ghost_touches_of_the_wheel_screen_are_ignored() {
    use crate::config::{KnobBinding, WheelLayout, WheelPage};
    let mut p = crate::config::Profile::general();
    let go = KnobBinding { press: Action::Shortcut { keys: "a".into() }, ..Default::default() };
    p.wheel_pages =
        vec![WheelPage { name: "K".into(), layout: WheelLayout::Halves, items: vec![go.clone(), go], turn: Default::default(), ..Default::default() }];
    p.wheel_default = Some(0);
    let mut l = Live::new(vec![p], 8, false, false);
    let mut fx = Fx::default();
    // ~10 ms: what the console reports on its own now and then
    handle_input(&mut l, InputEvent::WheelTouch { x: 46, y: 194, id: 0, ended: false }, &mut fx);
    handle_input(&mut l, InputEvent::WheelTouch { x: 46, y: 194, id: 0, ended: true }, &mut fx);
    assert!(fx.run().is_empty() && !fx.buzz);
    // the log says why it did nothing
    assert!(l.logs.iter().any(|m| m.contains("46,194")), "{:?}", l.logs);
    // a real tap
    handle_input(&mut l, InputEvent::WheelTouch { x: 120, y: 200, id: 1, ended: false }, &mut fx);
    age_touch(&mut l);
    handle_input(&mut l, InputEvent::WheelTouch { x: 120, y: 200, id: 1, ended: true }, &mut fx);
    assert_eq!(fx.run(), vec![Action::Shortcut { keys: "a".into() }]);
}

#[test]
fn the_first_tap_on_a_wheel_area_that_turns_chooses_it_and_the_next_does_its_press() {
    use crate::config::{KnobBinding, WheelLayout, WheelPage};
    let key = |k: &str| Action::Shortcut { keys: k.into() };
    let mut p = crate::config::Profile::general();
    let shuttle = KnobBinding { left: key("j"), right: key("l"), press: key("k"), ..Default::default() };
    let other = KnobBinding { left: key("left"), right: key("right"), ..Default::default() };
    p.wheel_pages = vec![WheelPage { name: "K".into(), layout: WheelLayout::Halves, items: vec![other, shuttle], ..Default::default() }];
    p.wheel_default = Some(0);
    let mut l = Live::new(vec![p], 8, false, false);
    let tap = |l: &mut Live, y: u16, id: u8| {
        let mut fx = Fx::default();
        handle_input(l, InputEvent::WheelTouch { x: 120, y, id, ended: false }, &mut fx);
        age_touch(l);
        handle_input(l, InputEvent::WheelTouch { x: 120, y, id, ended: true }, &mut fx);
        fx.run()
    };
    // the lower half: chosen by the first tap (nothing pressed), stopped by the second
    assert!(tap(&mut l, 200, 1).is_empty());
    let chosen = l.wheel_item;
    assert_eq!(tap(&mut l, 200, 2), vec![key("k")]);
    assert_eq!(l.wheel_item, chosen);
    // an area without a press: a second tap does nothing, as before
    assert!(tap(&mut l, 40, 3).is_empty());
    assert_ne!(l.wheel_item, chosen);
    assert!(tap(&mut l, 40, 4).is_empty());
}

#[test]
fn a_fixed_button_pressed_with_fn_does_its_fn_action_and_the_macs_fn_comes_back() {
    let mut p = crate::config::Profile::general();
    p.square[2].action = Action::Shortcut { keys: "cmd+z".into() };
    p.square[2].fn_action = Action::Shortcut { keys: "cmd+shift+z".into() };
    let mut l = Live::new(vec![p], 8, false, false);
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Pressed(Control::Square(5)), &mut fx);
    handle_input(&mut l, InputEvent::Pressed(Control::Square(2)), &mut fx);
    assert_eq!(fx.run(), vec![Action::Shortcut { keys: "cmd+shift+z".into() }]);
    // the Mac's Fn goes up for the Fn action and comes back after it
    handle_input(&mut l, InputEvent::Released(Control::Square(2)), &mut fx);
    assert_eq!(fx.mac_fn(), vec![true, false, true]);
    handle_input(&mut l, InputEvent::Released(Control::Square(5)), &mut fx);
    // without Fn: the normal action; a button without Fn action keeps the Mac's Fn
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Pressed(Control::Square(2)), &mut fx);
    assert_eq!(fx.run(), vec![Action::Shortcut { keys: "cmd+z".into() }]);
}

#[test]
fn a_hold_key_action_holds_the_key_while_the_button_is_down() {
    let mut p = crate::config::Profile::general();
    p.round[3].action = Action::HoldKey { key: "alt".into() };
    let mut l = Live::new(vec![p], 8, false, false);
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Pressed(Control::Round(3)), &mut fx);
    handle_input(&mut l, InputEvent::Released(Control::Round(3)), &mut fx);
    assert_eq!(fx.hold(), vec![("alt".to_string(), true), ("alt".to_string(), false)]);
    assert!(fx.run().is_empty());
}

#[test]
fn resting_on_the_wheel_screen_while_turning_is_no_tap() {
    use crate::config::{KnobBinding, WheelLayout, WheelPage};
    let mut p = crate::config::Profile::general();
    let lr = |d| Action::Lightroom { parameter: "Exposure2012".into(), direction: d };
    p.wheel_pages = vec![WheelPage {
        name: "L".into(),
        layout: WheelLayout::List,
        items: vec![KnobBinding { left: lr(-1), right: lr(1), ..Default::default() }; 3],
        turn: Default::default(),
        ..Default::default()
    }];
    p.wheel_default = Some(0);
    let mut l = Live::new(vec![p], 8, false, false);
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::WheelTouch { x: 120, y: 200, id: 0, ended: false }, &mut fx);
    handle_input(&mut l, InputEvent::Turned(Control::Wheel, 1), &mut fx);
    handle_input(&mut l, InputEvent::WheelTouch { x: 120, y: 200, id: 0, ended: true }, &mut fx);
    assert!(!fx.buzz);
    assert_eq!(l.wheel_item, Some(0));
}

/// On a list page a finger sliding over the wheel's screen goes through the sliders
/// a notch at a time, up for the next; it stops at the ends, and lifting it is no tap.
#[test]
fn a_finger_sliding_over_a_list_goes_through_its_sliders() {
    use crate::config::{KnobBinding, WheelLayout, WheelPage};
    let mut p = crate::config::Profile::general();
    let lr = |d| Action::Lightroom { parameter: "Exposure2012".into(), direction: d };
    p.wheel_pages = vec![WheelPage {
        name: "L".into(),
        layout: WheelLayout::List,
        items: vec![KnobBinding { left: lr(-1), right: lr(1), ..Default::default() }; 4],
        ..Default::default()
    }];
    p.wheel_default = Some(0);
    let mut l = Live::new(vec![p], 8, false, false);
    let touch = |l: &mut Live, y: u16, ended: bool| {
        let mut fx = Fx::default();
        handle_input(l, InputEvent::WheelTouch { x: 120, y, id: 0, ended }, &mut fx);
        fx.buzz
    };
    assert_eq!(l.wheel_item, Some(0));
    touch(&mut l, 200, false);
    // up, in small moves as the screen reports them
    let mut y = 200;
    let mut seen = vec![];
    while y > 40 {
        y -= 10;
        touch(&mut l, y, false);
        seen.push(l.wheel_item);
    }
    assert!(seen.windows(2).all(|w| w[1] >= w[0]), "{seen:?}");
    assert!(seen.contains(&Some(1)) && seen.contains(&Some(2)), "one at a time: {seen:?}");
    assert_eq!(l.wheel_item, Some(3), "stops at the last");
    // back down a little: the one before
    let at = l.wheel_item;
    for _ in 0..4 {
        y += 10;
        touch(&mut l, y, false);
    }
    assert!(l.wheel_item < at);
    let now = l.wheel_item;
    // lifting the finger after a slide is no tap (a tap low on the list would go on)
    touch(&mut l, y, true);
    assert_eq!(l.wheel_item, now);
    // a jump of the finger moves nothing
    touch(&mut l, 200, false);
    touch(&mut l, 40, false);
    assert_eq!(l.wheel_item, now);
}

/// In a Lightroom Classic profile the dot on the wheel's ring shows where the chosen
/// slider stands in Lightroom, not how far the wheel was turned.
#[test]
fn the_wheels_dot_shows_where_the_slider_stands() {
    use crate::config::{KnobBinding, WheelLayout, WheelPage};
    let mut p = crate::config::Profile::general();
    p.app = "Lightroom Classic".into();
    let lr = |d| Action::Lightroom { parameter: "Temperature".into(), direction: d };
    p.wheel_pages = vec![WheelPage {
        name: "Basic".into(),
        layout: WheelLayout::List,
        items: vec![KnobBinding { left: lr(-1), right: lr(1), ..Default::default() }],
        ..Default::default()
    }];
    let mut l = Live::new(vec![p], 8, false, false);
    l.show_wheel_page(Some(0));
    assert_eq!(l.wheel_slider().as_deref(), Some("Temperature"));
    let turned = l.ring_turn();
    let slider = |name: &str, at: f32, zero| Some(crate::lightroom::Slider { name: name.into(), at, zero });
    l.lr_slider = slider("Temperature", 0.0, None);
    let left = l.ring_turn();
    l.lr_slider = slider("Temperature", 1.0, None);
    let right = l.ring_turn();
    assert!(left < right, "{left} {right}");
    // marks for both ends and the 0, which lies between them
    l.lr_slider = slider("Temperature", 0.3, Some(0.25));
    let marks = l.ring_marks();
    assert_eq!(marks.len(), 3);
    assert!(marks[0] == left && marks[2] == right && left < marks[1] && marks[1] < l.ring_turn(), "{marks:?}");
    // the answer about another slider is not this one's: the wheel's own turn again
    l.lr_slider = slider("Tint", 1.0, None);
    assert_eq!(l.ring_turn(), turned);
    assert!(l.ring_marks().is_empty());
}

#[test]
fn helper_apps_keep_the_profile() {
    let mut safari = crate::config::Profile::general();
    safari.name = "Safari".into();
    safari.app = "Safari".into();
    let mut l = Live::new(vec![crate::config::Profile::general(), safari], 8, false, true);
    l.ignored_apps = crate::config::helper_apps();
    let app = |name: &str, path: &str| actions::FrontApp { name: name.into(), path: path.into(), ..Default::default() };
    assert!(l.follow_front(&app("Safari", "/Applications/Safari.app")));
    assert_eq!(l.profile, 1);
    // Raycast pops up: the Safari profile stays
    assert!(!l.follow_front(&app("Raycast", "/Applications/Raycast.app")));
    assert_eq!(l.profile, 1);
    // with the option off it switches as before
    l.ignored_apps.clear();
    assert!(l.follow_front(&app("Raycast", "/Applications/Raycast.app")));
    assert_eq!(l.profile, 0);
}

#[test]
fn a_profile_that_stays_on_during_a_call_wins_over_the_app_in_front() {
    let mut teams = crate::config::Profile::general();
    teams.name = "Teams".into();
    teams.app = "bundle:com.microsoft.teams2|Microsoft Teams".into();
    let mut safari = crate::config::Profile::general();
    safari.name = "Safari".into();
    safari.app = "Safari".into();
    let mut l = Live::new(vec![crate::config::Profile::general(), teams, safari], 8, false, true);
    let app = |name: &str, bundle: &str| actions::FrontApp { name: name.into(), path: String::new(), bundle: bundle.into() };
    let safari_front = app("Safari", "com.apple.Safari");
    l.front = Some(safari_front.clone());
    assert!(l.follow_front(&safari_front));
    assert_eq!(l.profile, 2);
    // Teams' helper takes the microphone: without the setting nothing changes
    let call = vec![app("Microsoft Teams WebView", "com.microsoft.teams2.helper")];
    assert!(!l.calls_changed(call.clone()));
    assert_eq!(l.profile, 2);
    // with it, Teams comes and stays while Safari is in front
    l.profiles[1].in_call_first = true;
    l.calls_changed(Vec::new());
    assert!(l.calls_changed(call));
    assert_eq!(l.profile, 1);
    assert!(!l.follow_front(&safari_front));
    assert_eq!(l.profile, 1);
    // the call ends: back to the app in front
    assert!(l.calls_changed(Vec::new()));
    assert_eq!(l.profile, 2);
}

#[test]
fn keyboard_mode_held_and_locked() {
    let mut l = Live::new(vec![crate::config::Profile::general()], 8, false, false);
    let mut fx = Fx::default();
    // hold the keyboard button: 1 = Tab, 5 = Cmd held, Undo rests, lamps white
    handle_input(&mut l, InputEvent::Pressed(Control::Square(4)), &mut fx);
    assert!(l.keyboard_mode());
    assert_eq!(l.led_color(0), [255, 255, 255]);
    assert_eq!(l.square_color(2), [0, 0, 0]);
    handle_input(&mut l, InputEvent::Pressed(Control::Round(4)), &mut fx);
    handle_input(&mut l, InputEvent::Pressed(Control::Round(0)), &mut fx);
    assert_eq!(fx.hold(), vec![("cmd".to_string(), true)]);
    assert_eq!(fx.run(), vec![Action::Shortcut { keys: "tab".into() }]);
    handle_input(&mut l, InputEvent::Released(Control::Round(4)), &mut fx);
    assert_eq!(fx.hold().last(), Some(&("cmd".to_string(), false)));
    fx.ops.clear();
    handle_input(&mut l, InputEvent::Pressed(Control::Square(2)), &mut fx);
    assert!(fx.run().is_empty(), "Undo rests in keyboard mode");
    // A-D are the arrows
    handle_input(&mut l, InputEvent::Pressed(Control::Square(8)), &mut fx);
    assert_eq!(fx.run(), vec![Action::Shortcut { keys: "left".into() }]);
    assert_eq!(l.square_color(8), [255, 255, 255]);
    fx.ops.clear();
    handle_input(&mut l, InputEvent::Released(Control::Square(4)), &mut fx);
    assert!(!l.keyboard_mode());
    // Fn + keyboard button: stays on (red), a tap turns it off
    handle_input(&mut l, InputEvent::Pressed(Control::Square(5)), &mut fx);
    handle_input(&mut l, InputEvent::Pressed(Control::Square(4)), &mut fx);
    handle_input(&mut l, InputEvent::Released(Control::Square(4)), &mut fx);
    handle_input(&mut l, InputEvent::Released(Control::Square(5)), &mut fx);
    assert!(l.keyboard_locked);
    assert_eq!(l.square_color(4), [255, 40, 30]);
    handle_input(&mut l, InputEvent::Pressed(Control::Square(4)), &mut fx);
    handle_input(&mut l, InputEvent::Released(Control::Square(4)), &mut fx);
    assert!(!l.keyboard_mode());
    // normal mode: 1 goes to a page again
    fx.ops.clear();
    handle_input(&mut l, InputEvent::Pressed(Control::Round(1)), &mut fx);
    assert_eq!(l.page, 1);
}

#[test]
fn a_tapped_area_of_the_wheel_is_what_turning_changes_and_a_list_steps_by_taps() {
    use crate::config::{KnobBinding, WheelLayout, WheelPage};
    let lr = |p: &str, d| Action::Lightroom { parameter: p.into(), direction: d };
    let slider = |p: &str| KnobBinding { label: p.into(), left: lr(p, -1), right: lr(p, 1), press: lr(p, 0), ..Default::default() };
    let mut p = crate::config::Profile::general();
    p.wheel_pages = vec![
        WheelPage {
            name: "Lijst".into(),
            layout: WheelLayout::List,
            items: vec![slider("Exposure2012"), slider("Contrast2012")],
            turn: Default::default(),
            ..Default::default()
        },
        WheelPage {
            name: "Kruis".into(),
            layout: WheelLayout::Cross,
            items: vec![KnobBinding { label: "Naar lijst".into(), press: Action::GotoWheelPage { page: 0 }, ..Default::default() }, slider("Texture")],
            turn: KnobBinding { left: Action::Shortcut { keys: "left".into() }, right: Action::Shortcut { keys: "right".into() }, ..Default::default() },
            ..Default::default()
        },
    ];
    p.wheel_defaults.insert(1, 1);
    let mut l = Live::new(vec![p], 8, false, false);
    assert_eq!(l.wheel_page, None);
    l.set_page(1);
    assert_eq!(l.wheel_page, Some(1));
    let mut fx = Fx::default();
    // areas: turning does the page's own turn until an area is picked
    handle_input(&mut l, InputEvent::Turned(Control::Wheel, 1), &mut fx);
    assert_eq!(fx.run(), vec![Action::Shortcut { keys: "right".into() }]);
    // tap the right arm (a slider): turning now changes it
    handle_input(&mut l, InputEvent::WheelTouch { x: 190, y: 120, id: 0, ended: false }, &mut fx);
    age_touch(&mut l);
    handle_input(&mut l, InputEvent::WheelTouch { x: 190, y: 120, id: 0, ended: true }, &mut fx);
    fx.ops.clear();
    handle_input(&mut l, InputEvent::Turned(Control::Wheel, -1), &mut fx);
    assert_eq!(fx.run(), vec![lr("Texture", -1)]);
    // tap the top: go to the list page
    handle_input(&mut l, InputEvent::WheelTouch { x: 120, y: 40, id: 1, ended: false }, &mut fx);
    age_touch(&mut l);
    handle_input(&mut l, InputEvent::WheelTouch { x: 120, y: 40, id: 1, ended: true }, &mut fx);
    assert_eq!(l.wheel_page, Some(0));
    assert_eq!(l.wheel_item, Some(0));
    // list: tap the bottom for the next slider, turn it, press to reset
    handle_input(&mut l, InputEvent::WheelTouch { x: 120, y: 200, id: 2, ended: false }, &mut fx);
    // a moving finger is still one tap
    handle_input(&mut l, InputEvent::WheelTouch { x: 120, y: 210, id: 2, ended: false }, &mut fx);
    age_touch(&mut l);
    handle_input(&mut l, InputEvent::WheelTouch { x: 120, y: 210, id: 2, ended: true }, &mut fx);
    assert_eq!(l.wheel_item, Some(1));
    fx.ops.clear();
    handle_input(&mut l, InputEvent::Turned(Control::Wheel, 2), &mut fx);
    assert_eq!(fx.run(), vec![lr("Contrast2012", 1), lr("Contrast2012", 1)]);
    fx.ops.clear();
    handle_input(&mut l, InputEvent::Pressed(Control::Wheel), &mut fx);
    assert_eq!(fx.run(), vec![lr("Contrast2012", 0)]);
}

#[test]
fn a_macro_asked_for_in_the_same_round_as_a_loss_never_starts() {
    let _turn = crate::macros::test_lock();
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].round[0].action = Action::Sequence { steps: vec![Action::Shortcut { keys: "a".into() }] };
    l.profiles[0].round[3].action = Action::HoldKey { key: "shift".into() };
    let mut fx = Fx::default();
    // shift held and the macro button pressed, then the console is lost in the same round
    handle_input(&mut l, InputEvent::Pressed(Control::Round(3)), &mut fx);
    handle_input(&mut l, InputEvent::Pressed(Control::Round(0)), &mut fx);
    assert_eq!(fx.run().len(), 1);
    forget_input(&mut l, &mut fx);
    assert!(fx.run().is_empty(), "the macro must not start");
    assert_eq!(fx.hold().last(), Some(&("shift".to_string(), false)), "the release stays");
    // and an action asked for before a stop carries the old stop version
    let mut fx = Fx::default();
    fx.push_run(Action::Mute);
    crate::macros::stop_all();
    assert!(matches!(fx.ops[0], Op::Run(_, v, _, _) if v != crate::macros::stop_version()));
}

#[test]
fn a_lost_release_with_nothing_after_it_still_lets_go() {
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].round[3].action = Action::HoldKey { key: "shift".into() };
    let (link, _woken) = crate::device::Link::new();
    let mut fx = Fx::default();
    // shift goes down and is handled
    link.push_input(InputEvent::Pressed(Control::Round(3)));
    handle_taken(&mut l, link.take_input(MAX_BATCH), &mut fx);
    assert_eq!(fx.hold(), vec![("shift".to_string(), true)]);
    // the engine is busy: the queue fills up; its release is left out; then silence
    let mut wakes = 0;
    for _ in 0..crate::device::INPUT_CAP {
        if link.push_input(InputEvent::Turned(Control::Knob(0), 1)) {
            wakes += 1;
        }
    }
    if link.push_input(InputEvent::Released(Control::Round(3))) {
        wakes += 1;
    }
    // one wake-up was sent while it filled: that is enough for the engine to come
    assert_eq!(wakes, 1);
    let mut fx = Fx::default();
    handle_taken(&mut l, link.take_input(MAX_BATCH), &mut fx);
    assert_eq!(fx.hold(), vec![("shift".to_string(), false)]);
    assert!(l.holding.is_empty());
}

#[test]
fn a_down_reported_twice_is_let_go_by_one_release() {
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].round[3].action = Action::HoldKey { key: "shift".into() };
    l.profiles[0].square[5].action = Action::MacFn { page: None, to: FnTo::Both };
    let mut fx = Fx::default();
    for c in [Control::Round(3), Control::Square(5)] {
        handle_input(&mut l, InputEvent::Pressed(c), &mut fx);
        handle_input(&mut l, InputEvent::Pressed(c), &mut fx);
        handle_input(&mut l, InputEvent::Released(c), &mut fx);
    }
    // as many downs as ups reach the Mac
    let holds = fx.hold();
    assert_eq!(holds.iter().filter(|h| h.1).count(), holds.iter().filter(|h| !h.1).count(), "{holds:?}");
    let fns = fx.mac_fn();
    assert_eq!(fns.iter().filter(|d| **d).count(), fns.iter().filter(|d| !**d).count(), "{fns:?}");
    assert!(l.holding.is_empty() && l.fn_held_by.is_none());
}

/// Removing the profiles before the one shown moves it up in the list: it then shows
/// its own wheel page, not the one the removed profile had at that number.
#[test]
fn after_profiles_are_removed_the_wheel_shows_a_page_of_the_profile_shown() {
    let mut profiles = Config::default().profiles;
    let mut other = profiles[0].clone();
    other.name = "Other".into();
    other.wheel_pages = vec![crate::config::WheelPage::default(); 3];
    let mut shown = profiles[0].clone();
    shown.name = "Shown".into();
    shown.wheel_pages = vec![crate::config::WheelPage::default(); 3];
    profiles = vec![other.clone(), shown.clone()];
    let mut l = Live::new(profiles, 8, false, false);
    l.set_profile(0);
    l.show_wheel_page(Some(2));
    // "Other" removed while it was shown: the window shows "Shown", now first
    l.take_profiles(vec![shown.clone()], 0, 0);
    assert_eq!(l.prof().name, "Shown");
    assert_eq!(l.wheel_page, l.prof().default_wheel(0).filter(|p| *p < 3));
    // the same profile keeps the wheel page it is on
    l.show_wheel_page(Some(1));
    l.take_profiles(vec![shown], 0, 0);
    assert_eq!(l.wheel_page, Some(1));
}

#[test]
fn a_second_down_after_a_change_of_profile_lets_go_the_key_first_held() {
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].round[3].action = Action::HoldKey { key: "cmd".into() };
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Pressed(Control::Round(3)), &mut fx);
    // the profile in use changed: the same button now holds another key
    l.profiles[0].round[3].action = Action::HoldKey { key: "shift".into() };
    handle_input(&mut l, InputEvent::Pressed(Control::Round(3)), &mut fx);
    handle_input(&mut l, InputEvent::Released(Control::Round(3)), &mut fx);
    // every key that went down came up again
    let holds = fx.hold();
    for (key, _) in &holds {
        let downs = holds.iter().filter(|h| &h.0 == key && h.1).count();
        let ups = holds.iter().filter(|h| &h.0 == key && !h.1).count();
        assert_eq!(downs, ups, "{key}: {holds:?}");
    }
    assert!(l.holding.is_empty());
}

#[test]
fn input_left_out_never_leaves_a_key_held() {
    let _turn = crate::macros::test_lock();
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].round[3].action = Action::HoldKey { key: "shift".into() };
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Pressed(Control::Round(3)), &mut fx);
    handle_input(&mut l, InputEvent::Pressed(Control::Square(5)), &mut fx);
    assert!(fx.mac_fn().contains(&true));
    // its releases were among what was left out
    let mut fx = Fx::default();
    let stop = crate::macros::stop_version();
    forget_input(&mut l, &mut fx);
    assert_eq!(fx.hold(), vec![("shift".to_string(), false)]);
    assert_eq!(fx.mac_fn(), vec![false]);
    assert!(l.pressed.is_empty() && l.holding.is_empty() && l.fn_held_by.is_none());
    assert_ne!(crate::macros::stop_version(), stop);
}

#[test]
fn a_held_modifier_and_a_key_in_one_batch_keep_their_order() {
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].round[3].action = Action::HoldKey { key: "shift".into() };
    l.profiles[0].pages[0].keys[0].action = Action::Shortcut { keys: "a".into() };
    let mut fx = Fx::default();
    for ev in [
        InputEvent::Pressed(Control::Round(3)),
        InputEvent::Touch { x: 100, y: 40, id: 1, ended: false },
        InputEvent::Touch { x: 100, y: 40, id: 1, ended: true },
        InputEvent::Released(Control::Round(3)),
    ] {
        handle_input(&mut l, ev, &mut fx);
    }
    let order: Vec<String> = fx
        .ops
        .iter()
        .map(|o| match o {
            Op::Hold(k, d) => format!("{k} {}", if *d { "neer" } else { "op" }),
            Op::Run(a, _, _, _) => a.describe(),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(order, ["shift neer", "Key a", "shift op"]);
}

#[test]
fn a_knobs_hint_says_its_keys_short_and_what_pressing_does() {
    let sc = |k: &str| Action::Shortcut { keys: k.into() };
    let k = KnobBinding { left: sc("cmd+-"), right: sc("cmd+="), press: sc("cmd+0"), ..Default::default() };
    assert_eq!(knob_hint(&k), "Cmd -/=\n● Cmd+0");
    let k = KnobBinding { left: sc("left"), right: sc("right"), press: Action::Mute, ..Default::default() };
    assert_eq!(knob_hint(&k), "←/→\n● mute");
    // a slider with reset; a long Raycast name says nothing extra
    let lr = |d| Action::Lightroom { parameter: "Exposure2012".into(), direction: d };
    assert_eq!(knob_hint(&KnobBinding { left: lr(-1), right: lr(1), press: lr(0), ..Default::default() }), "● reset");
    assert_eq!(
        knob_hint(&KnobBinding { press: Action::RaycastScript { path: "/x".into(), title: "Theatre afspelen/pauze".into() }, ..Default::default() }),
        ""
    );
}

#[test]
fn a_knobs_own_text_replaces_the_hint_also_with_hints_off() {
    let mut k = KnobBinding { press: Action::Shortcut { keys: "shift+z".into() }, ..Default::default() };
    let automatic = knob_text(&k, true);
    assert!(!automatic.is_empty());
    assert_eq!(knob_text(&k, false), "");
    k.hint = " Fit ".into();
    assert_eq!(knob_text(&k, true), "Fit");
    assert_eq!(knob_text(&k, false), "Fit");
    // only spaces: as if empty
    k.hint = "  ".into();
    assert_eq!(knob_text(&k, true), automatic);
}

#[test]
fn a_tap_goes_to_the_next_wheel_page_when_set() {
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    for n in 0..3 {
        l.profiles[0].wheel_pages.push(crate::config::WheelPage { name: format!("W{n}"), tap_next: n != 1, ..Default::default() });
    }
    l.profiles[0].wheel_pages[2].ring = [255, 0, 0];
    l.show_wheel_page(Some(0));
    let mut fx = Fx::default();
    let tap = |l: &mut Live, fx: &mut Fx| {
        handle_input(l, InputEvent::WheelTouch { x: 120, y: 120, id: 0, ended: false }, fx);
        age_touch(l);
        handle_input(l, InputEvent::WheelTouch { x: 120, y: 120, id: 0, ended: true }, fx);
    };
    tap(&mut l, &mut fx);
    assert_eq!(l.wheel_page, Some(1));
    // page 2 is not set to it: a tap stays on the page
    tap(&mut l, &mut fx);
    assert_eq!(l.wheel_page, Some(1));
    // the last one goes round to the first
    l.show_wheel_page(Some(2));
    tap(&mut l, &mut fx);
    assert_eq!(l.wheel_page, Some(0));
}

#[test]
fn a_slide_over_a_colour_wheel_pushes_its_colour_and_a_tap_or_a_jump_does_not() {
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].wheel_pages.push(crate::config::WheelPage {
        layout: crate::config::WheelLayout::Colour,
        colour_wheel: 2,
        tap_next: true,
        ..Default::default()
    });
    l.profiles[0].wheel_pages.push(crate::config::WheelPage::default());
    l.show_wheel_page(Some(0));
    let touch = |l: &mut Live, x: u16, y: u16, ended: bool| {
        let mut fx = Fx::default();
        handle_input(l, InputEvent::WheelTouch { x, y, id: 0, ended }, &mut fx);
        fx.run()
    };
    let pushes = |actions: &[Action], way: &str| -> i32 {
        actions
            .iter()
            .map(|a| if let Action::FinalCut { control, step } = a { if *control == format!("midtones_push_{way}") { *step } else { 0 } } else { 0 })
            .sum()
    };
    // the finger lands (nothing yet), slides right and up, and lifts
    assert!(touch(&mut l, 100, 120, false).is_empty());
    let slid = [touch(&mut l, 110, 120, false), touch(&mut l, 121, 100, false)].concat();
    assert!(pushes(&slid, "x") > 0 && pushes(&slid, "y") > 0, "{slid:?}");
    assert!(slid.iter().all(|a| matches!(a, Action::FinalCut { .. })));
    age_touch(&mut l);
    assert!(touch(&mut l, 121, 100, true).is_empty());
    // the slide was no tap: the page is still the colour wheel
    assert_eq!(l.wheel_page, Some(0));
    // back to the left gives the same steps back, however the finger's path is cut up
    touch(&mut l, 121, 100, false);
    let back: Vec<Action> = (0..21).rev().flat_map(|x| touch(&mut l, 100 + x, 100, false)).collect();
    assert_eq!(pushes(&back, "x"), -pushes(&slid, "x"));
    touch(&mut l, 100, 100, true);
    // a place far from the last one is not a slide
    touch(&mut l, 30, 30, false);
    assert!(touch(&mut l, 200, 200, false).is_empty());
    touch(&mut l, 200, 200, true);
    // a finger that only taps moves nothing, and goes on to the next page as on any page
    touch(&mut l, 120, 120, false);
    age_touch(&mut l);
    assert!(touch(&mut l, 120, 120, true).is_empty());
    assert_eq!(l.wheel_page, Some(1));
    // on another page a slide pushes nothing
    touch(&mut l, 100, 120, false);
    assert!(touch(&mut l, 130, 120, false).is_empty());
}

#[test]
fn a_macro_whose_profile_switched_before_it_began_does_nothing() {
    let _turn = crate::macros::test_lock();
    // pressed in profile 1; by the time the runner begins, profile 0 is on
    let live = Arc::new(Mutex::new(Live::new(Config::default().profiles, 8, false, false)));
    let (me, sent) = mpsc::channel();
    let notes = actions::FrontApp { name: "Notes".into(), path: String::new(), ..Default::default() };
    let mut w = MacroWorld::new(live.clone(), me, false, crate::macros::stop_version(), Some(notes), 1);
    // a console step after the wait: had it run, it would have been sent to the console
    let not_run = [Action::Wait { ms: 10 }, Action::GotoPage { page: 1 }];
    assert_eq!(crate::macros::run(&not_run, &mut w), crate::macros::End::Cancelled);
    assert!(sent.try_recv().is_err(), "no step may run");
    let command = actions::shell_seen::commands(&["tied"]).remove(0);
    let ran = actions::shell_seen::watch(std::slice::from_ref(&command));
    let steps = [Action::Wait { ms: 10 }, Action::Shell { command: command.clone() }];
    // in its own profile it goes
    let (me, _rx) = mpsc::channel();
    let mut w = MacroWorld::new(live, me, false, crate::macros::stop_version(), None, 0);
    assert_eq!(crate::macros::run(&steps, &mut w), crate::macros::End::Done);
    assert_eq!(actions::shell_seen::next(&ran), Some(command));
}

/// "Open app" with an app that isn't there (a real failing `open`): the macro stops
/// before the next step.
#[test]
fn a_macro_stops_when_open_app_really_fails() {
    let _turn = crate::macros::test_lock();
    let live = Arc::new(Mutex::new(Live::new(Config::default().profiles, 8, false, false)));
    let (me, sent) = mpsc::channel();
    let mut w = MacroWorld::new(live, me, false, crate::macros::stop_version(), None, 0);
    // the step after it is a console step: had it run, it would have been sent
    let steps = [Action::OpenApp { name: "CTnext test app that does not exist 7f3a".into(), front_only: false }, Action::GotoPage { page: 1 }];
    assert_eq!(crate::macros::run(&steps, &mut w), crate::macros::End::OpenFailed);
    assert!(sent.try_recv().is_err(), "the step after a failed Open app ran");
}

#[test]
fn a_macro_asked_for_while_the_front_app_is_unknown_has_no_app_for_its_keys() {
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].round[0].action = Action::Sequence { steps: vec![Action::Shortcut { keys: "a".into() }] };
    let mut fx = Fx::default();
    front_changed(&mut l, Some(actions::FrontApp { name: "Notes".into(), path: String::new(), ..Default::default() }), &mut fx);
    // then macOS can't say which app is in front
    front_changed(&mut l, None, &mut fx);
    handle_input(&mut l, InputEvent::Pressed(Control::Round(0)), &mut fx);
    assert!(matches!(fx.ops.last(), Some(Op::Run(Action::Sequence { .. }, _, None, _))), "no start app: its keys won't go anywhere");
}

#[test]
fn an_action_is_checked_against_the_profile_it_was_asked_in() {
    let lr_app = "Adobe Lightroom Classic";
    let lr = |f: &str| actions::FrontApp { name: f.into(), path: String::new(), ..Default::default() };
    let slider = Action::Lightroom { parameter: "Exposure2012".into(), direction: 1 };
    let key = Action::Shortcut { keys: "a".into() };
    // pressed in the Lightroom profile, Lightroom still in front: goes, as Lightroom control
    assert_eq!(lightroom_gate(lr_app, Some(&lr(lr_app)), &slider), Some(true));
    // pressed in another profile, Lightroom now in front: an ordinary key still goes
    assert_eq!(lightroom_gate("", Some(&lr(lr_app)), &key), Some(false));
    // a Lightroom action asked for in another profile never goes
    assert_eq!(lightroom_gate("", Some(&lr(lr_app)), &slider), None);
    // Lightroom profile, but Lightroom no longer in front: not sent elsewhere
    assert_eq!(lightroom_gate(lr_app, Some(&lr("Finder")), &key), None);
    // and the profile is the one of the press, also when the switch is handled in the same round
    let mut profiles = Config::default().profiles;
    let mut lrp = Profile::general();
    lrp.name = "LrC".into();
    lrp.app = lr_app.into();
    lrp.round[0].action = slider.clone();
    profiles.push(lrp);
    let mut l = Live::new(profiles, 8, false, true);
    l.set_profile(1);
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Pressed(Control::Round(0)), &mut fx);
    front_changed(&mut l, Some(lr("Finder")), &mut fx);
    assert_eq!(l.profile, 0);
    assert!(matches!(fx.ops.last(), Some(Op::Run(a, _, _, 1)) if *a == slider));
}

/// A plug-in key takes its page's settings (which device) along: a page change
/// handled before it runs doesn't give it another page's.
#[test]
fn a_plugin_action_keeps_the_page_it_was_pressed_on() {
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    let dev = |d: &str| BTreeMap::from([("bo".to_string(), BTreeMap::from([("device".to_string(), d.to_string())]))]);
    l.profiles[0].pages[0].plugins = dev("theatre");
    l.profiles[0].pages[1].plugins = dev("premiere");
    l.profiles[0].pages[0].keys[0].action = Action::Plugin { plugin: "bo".into(), action: "mute".into(), params: BTreeMap::new(), page: None };
    l.profiles[0].pages[0].keys[1].action = Action::GotoPage { page: 1 };
    let mut fx = Fx::default();
    // key 0, then key 1 (touches on the key screen), in one round
    for (id, x) in [(1, 100), (2, 190)] {
        for ended in [false, true] {
            handle_input(&mut l, InputEvent::Touch { x, y: 40, id, ended }, &mut fx);
        }
    }
    assert_eq!(l.page, 1);
    let run = fx.run();
    assert!(matches!(&run[..], [Action::Plugin { page: Some(p), .. }] if p["device"] == "theatre"), "{run:?}");
}

/// A block: a touch on a key under it does the block's action, and each key shows its
/// own part of the one picture.
#[test]
fn a_block_acts_and_shows_as_one() {
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    let page = &mut l.profiles[0].pages[0];
    page.keys[0] = crate::config::KeyBinding {
        label: "Groot".into(),
        color: [200, 60, 60],
        action: Action::Shortcut { keys: "a".into() },
        block: crate::config::Block { w: 2, h: 1, fit: false },
        ..Default::default()
    };
    page.keys[1].action = Action::Shortcut { keys: "b".into() };
    let mut fx = Fx::default();
    // a touch on key 1 (under the block)
    for ended in [false, true] {
        handle_input(&mut l, InputEvent::Touch { x: 190, y: 40, id: 1, ended }, &mut fx);
    }
    assert_eq!(fx.run(), vec![Action::Shortcut { keys: "a".into() }]);
    // both keys are drawn again, and show different halves of one picture
    assert_eq!(l.with_blocks(&BTreeSet::from([0])), BTreeSet::from([0, 1]));
    let r = Renderer::new();
    let (a, b) = (l.key_canvas(&r, 0), l.key_canvas(&r, 1));
    assert_eq!((a.w, a.h, b.w, b.h), (90, 90, 90, 90));
    assert_ne!(a.rgba, b.rgba);
    let lit = |c: &Canvas| c.rgba.chunks(4).filter(|p| p[0] > 20).count();
    assert!(lit(&a) > 1000 && lit(&b) > 1000, "both parts of the block are drawn");
    // the key under it is not watched for a plug-in of its own
    l.profiles[0].pages[0].keys[1].action = Action::Plugin { plugin: "bo".into(), action: "mute".into(), params: BTreeMap::new(), page: None };
    assert!(l.plugin_watch().is_empty());
}

/// A key with an action but no name or picture shows what it does: it does not look
/// like an empty key.
#[test]
fn a_key_with_an_action_but_no_name_shows_what_it_does() {
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    let r = Renderer::new();
    let key = &mut l.profiles[0].pages[0].keys[0];
    *key = crate::config::KeyBinding { color: [30, 200, 140], ..Default::default() };
    let empty = l.key_canvas(&r, 0);
    l.profiles[0].pages[0].keys[0].action = Action::Lightroom { parameter: "Exposure2012".into(), direction: 1 };
    let unnamed = l.key_canvas(&r, 0);
    assert_ne!(empty.rgba, unnamed.rgba);
}

/// A plug-in action in an item of a wheel page (or on the wheel itself) is watched, so
/// its value shows on the wheel's screen.
#[test]
fn a_plug_in_value_on_the_wheel_is_watched_and_shown_under_its_name() {
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    let ha = Action::Plugin { plugin: "home-assistant".into(), action: "state".into(), params: BTreeMap::new(), page: None };
    let item = KnobBinding { label: "Solar".into(), press: ha.clone(), ..Default::default() };
    l.profiles[0].wheel_pages = vec![crate::config::WheelPage {
        name: "Thuis".into(),
        layout: crate::config::WheelLayout::Grid,
        items: vec![KnobBinding::default(), item],
        ..Default::default()
    }];
    l.show_wheel_page(Some(0));
    let ids: Vec<String> = l.plugin_watch().into_iter().map(|w| w.id).collect();
    assert!(ids.contains(&"w1".to_string()), "{ids:?}");
    // the wheel without a page: its own turn
    l.show_wheel_page(None);
    l.profiles[0].wheel.right = ha;
    let ids: Vec<String> = l.plugin_watch().into_iter().map(|w| w.id).collect();
    assert!(ids.contains(&"wheel".to_string()), "{ids:?}");
    // a value goes under the name in its zone
    let r = Renderer::new();
    let wp = l.profiles[0].wheel_pages[0].clone();
    let with = wheel_page_canvas(&r, &wp, None, 0.0, &["".into(), "212 W".into()]);
    let without = wheel_page_canvas(&r, &wp, None, 0.0, &[]);
    assert_ne!(with.rgba, without.rgba);
}

#[test]
fn a_profile_button_goes_to_that_profile_and_back_returns() {
    let mut profiles = Config::default().profiles;
    let mut other = Profile::general();
    other.name = "Foto".into();
    profiles.push(other);
    let mut l = Live::new(profiles, 8, false, false);
    l.profiles[0].round[0].action = Action::GotoProfile { name: "Foto".into() };
    l.profiles[0].round[0].color = [200, 100, 0];
    l.profiles[1].round[0].action = Action::Back;
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Pressed(Control::Round(1)), &mut fx);
    handle_input(&mut l, InputEvent::Released(Control::Round(1)), &mut fx);
    assert_eq!(l.page, 1);
    // the lamp of another profile's button is half as bright
    assert_eq!(l.led_color(0), render::darken([200, 100, 0], 0.5));
    handle_input(&mut l, InputEvent::Pressed(Control::Round(0)), &mut fx);
    handle_input(&mut l, InputEvent::Released(Control::Round(0)), &mut fx);
    assert_eq!(l.prof().name, "Foto");
    // "Terug": the profile and page it came from
    handle_input(&mut l, InputEvent::Pressed(Control::Round(0)), &mut fx);
    handle_input(&mut l, InputEvent::Released(Control::Round(0)), &mut fx);
    assert_eq!((l.profile, l.page), (0, 1));
    // renaming the profile keeps the button working
    crate::config::rename_profile(&mut l.profiles, 1, "Fotografie");
    assert_eq!(l.profiles[0].round[0].action, Action::GotoProfile { name: "Fotografie".into() });
}

#[test]
fn a_macro_goes_whole_to_one_runner() {
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    let raycast = Action::RaycastScript { path: "/tmp/theatre.sh".into(), title: "Theatre".into() };
    let pause = Action::Media { command: "pause".into() };
    let steps = vec![raycast, Action::Wait { ms: 200 }, pause, Action::GotoPage { page: 2 }, Action::Mute];
    l.profiles[0].round[0].action = Action::Sequence { steps: steps.clone() };
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Pressed(Control::Round(0)), &mut fx);
    // the page turns only when the runner gets there, after the wait (see macros.rs)
    assert_eq!(l.page, 0);
    assert_eq!(fx.run(), vec![Action::Sequence { steps }]);
    // a real button gives no buzz (as the original); only touches do
    assert!(!fx.buzz);
    let saved: Action = serde_json::from_str(&serde_json::to_string(&l.profiles[0].round[0].action).unwrap()).unwrap();
    assert_eq!(saved, l.profiles[0].round[0].action);
}

#[test]
fn fn_button_holds_the_mac_fn_key_until_released() {
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    assert_eq!(l.profiles[0].square[5].action, Action::MacFn { page: None, to: FnTo::Both });
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Pressed(Control::Square(5)), &mut fx);
    // A ▲ has no Fn action of its own: the Mac's Fn stays down (Fn+up = Page Up)
    handle_input(&mut l, InputEvent::Pressed(Control::Square(6)), &mut fx);
    handle_input(&mut l, InputEvent::Released(Control::Square(6)), &mut fx);
    assert_eq!(fx.mac_fn(), vec![true]);
    handle_input(&mut l, InputEvent::Released(Control::Square(5)), &mut fx);
    assert_eq!(fx.mac_fn(), vec![true, false]);
    assert!(fx.run().iter().all(|a| !matches!(a, Action::MacFn { .. })));
    assert!(!fx.fn_tap(), "used together with another button: no tap");
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Pressed(Control::Square(10)), &mut fx);
    handle_input(&mut l, InputEvent::Released(Control::Square(10)), &mut fx);
    assert!(fx.fn_tap(), "a short press on its own is a tap");
}

#[test]
fn empty_fn_buttons_are_linked_to_the_mac_fn_key_once() {
    let mut p = crate::config::Profile::general();
    p.mac_fn_linked = false;
    p.square[5].action = Action::None;
    p.square[10].action = Action::None;
    p.square[10].label = "Eigen".into();
    p.normalise();
    assert_eq!(p.square[5].action, Action::MacFn { page: None, to: FnTo::Both });
    assert_eq!(p.square[10].action, Action::None);
    // a later choice for "niets" stays
    p.square[5].action = Action::None;
    p.normalise();
    assert_eq!(p.square[5].action, Action::None);
}

#[test]
fn only_touches_buzz_not_the_real_buttons() {
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].round[0].action = Action::Volume { step: 1 };
    l.pages_key_action_for_test(0, Action::Volume { step: 1 });
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Pressed(Control::Round(0)), &mut fx);
    assert!(!fx.buzz, "a real button: no buzz, as the original");
    // a touch key with an action buzzes
    handle_input(&mut l, InputEvent::Touch { x: 100, y: 40, id: 0, ended: false }, &mut fx);
    handle_input(&mut l, InputEvent::Touch { x: 100, y: 40, id: 0, ended: true }, &mut fx);
    assert!(fx.buzz);
}

#[test]
fn crop_tool_switches_pages_and_wheel_then_returns() {
    let mut p = crate::config::Profile::general();
    p.app = "Lightroom Classic".into();
    let mut crop = Page::empty("Crop Overlay · Crop Main Page", [0, 0, 0]);
    crop.keys[0].label = "Herstel".into();
    p.pages.push(crop);
    let crop_page = p.pages.len() - 1;
    let mut l = Live::new(vec![p], 8, false, false);
    l.set_page(1);
    let state = |tool: &str, angle| crate::lightroom::LrState { tool: tool.into(), angle, ..Default::default() };
    assert!(l.follow_lightroom(&state("crop", Some(1.5))));
    assert_eq!(l.page, crop_page);
    assert!(!l.follow_lightroom(&state("crop", Some(1.5))));
    assert!(l.follow_lightroom(&state("crop", Some(2.0))));

    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Turned(Control::Wheel, 1), &mut fx);
    assert_eq!(fx.run(), vec![Action::Lightroom { parameter: "CropRotate".into(), direction: 1 }]);
    handle_input(&mut l, InputEvent::WheelTouch { x: 120, y: 200, id: 0, ended: false }, &mut fx);
    // a tap counts when the finger lifts
    assert!(!fx.buzz);
    age_touch(&mut l);
    handle_input(&mut l, InputEvent::WheelTouch { x: 120, y: 200, id: 0, ended: true }, &mut fx);
    assert!(fx.buzz);
    fx.ops.clear();
    handle_input(&mut l, InputEvent::Turned(Control::Wheel, -3), &mut fx);
    assert_eq!(fx.run().len(), 3);
    assert!(fx.run().iter().all(|a| *a == Action::Lightroom { parameter: "CropSize".into(), direction: -2 }));
    handle_input(&mut l, InputEvent::Pressed(Control::Wheel), &mut fx);
    assert_eq!(l.crop.as_ref().unwrap().half, 0);

    assert!(l.follow_lightroom(&state("loupe", None)));
    assert!(l.crop.is_none());
    assert_eq!(l.page, 1);
}

#[test]
fn masking_brings_mask_pages_and_brush_wheel() {
    let mut p = crate::config::Profile::general();
    p.app = "Lightroom Classic".into();
    p.pages.push(Page::empty("Masking · Masking", [0, 0, 0]));
    p.pages.push(Page::empty("Crop Overlay · Crop Main Page", [0, 0, 0]));
    let mut l = Live::new(vec![p], 8, false, false);
    l.set_page(2);
    let state = |tool: &str| crate::lightroom::LrState { tool: tool.into(), angle: None, ..Default::default() };
    assert!(l.follow_lightroom(&state("masking")));
    assert_eq!(l.page, 3);
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Turned(Control::Wheel, 1), &mut fx);
    assert_eq!(fx.run(), vec![Action::Shortcut { keys: "shift+]".into() }]);
    handle_input(&mut l, InputEvent::Pressed(Control::Wheel), &mut fx);
    fx.ops.clear();
    handle_input(&mut l, InputEvent::Turned(Control::Wheel, -2), &mut fx);
    assert_eq!(fx.run(), vec![Action::Shortcut { keys: "[".into() }; 2]);
    // Straight from masking to crop, then back to the photo: the first page returns.
    assert!(l.follow_lightroom(&state("crop")));
    assert_eq!(l.page, 4);
    assert!(l.follow_lightroom(&state("loupe")));
    assert_eq!(l.page, 2);
    // Tools without their own wheel still bring their pages, the wheel stays.
    assert!(l.follow_lightroom(&state("dust")));
    fx.ops.clear();
    handle_input(&mut l, InputEvent::Turned(Control::Wheel, 1), &mut fx);
    assert!(fx.run().iter().all(|a| !matches!(a, Action::Lightroom { .. })));
}

#[test]
fn a_swipe_over_the_wheels_screen_goes_to_the_next_wheel_page_of_the_workspace() {
    use crate::config::{WheelPage, wheel_step};
    let page = |name: &str, group: &str| WheelPage { name: name.into(), group: group.into(), ..Default::default() };
    let pages = [page("jog", "Edit"), page("colour", "Color"), page("nav", "Edit"), page("own", "")];
    let mut imported = crate::config::Profile::empty();
    imported.wheel_pages = pages.to_vec();
    imported.wheel_pages_added = true;
    let step = |p: &crate::config::Profile, from: Option<usize>, delta: isize| wheel_step(p, from, delta);
    // next and previous inside the group, stopping at its ends
    assert_eq!((step(&imported, Some(0), 1), step(&imported, Some(2), -1)), (Some(Some(2)), Some(Some(0))));
    assert_eq!((step(&imported, Some(2), 1), step(&imported, Some(0), -1), step(&imported, Some(1), 1)), (None, None, None));
    // in an imported profile, a page without a group, the plain wheel and a page that
    // is not there go nowhere
    assert_eq!((step(&imported, Some(3), 1), step(&imported, None, 1), step(&imported, Some(9), 1)), (None, None, None));

    // on the console: a finger from right to left over the wheel's screen
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].wheel_pages = pages.to_vec();
    l.show_wheel_page(Some(0));
    let mut fx = Fx::default();
    let slide = |l: &mut Live, fx: &mut Fx, from: (u16, u16), to: (u16, u16)| {
        handle_input(l, InputEvent::WheelTouch { x: from.0, y: from.1, id: 0, ended: false }, fx);
        age_touch(l);
        handle_input(l, InputEvent::WheelTouch { x: to.0, y: to.1, id: 0, ended: true }, fx);
    };
    slide(&mut l, &mut fx, (200, 120), (80, 125));
    assert_eq!(l.wheel_page, Some(2));
    // back again the other way; a short move is no swipe, and neither is one up or down
    slide(&mut l, &mut fx, (80, 120), (200, 120));
    assert_eq!(l.wheel_page, Some(0));
    for to in [(170u16, 120u16), (200, 220)] {
        slide(&mut l, &mut fx, (200, 120), to);
        assert_eq!(l.wheel_page, Some(0), "{to:?}");
    }
}

/// In a profile made in CTnext itself, a swipe over the wheel's screen goes from the
/// plain wheel through the wheel pages without a group, in their order, as a swipe
/// goes through the key pages; it stops at both ends. Imported pages of a workspace
/// stay among themselves.
#[test]
fn a_swipe_goes_from_the_plain_wheel_through_the_wheel_pages_made_in_ctnext() {
    use crate::config::WheelPage;
    let page = |name: &str, group: &str| WheelPage { name: name.into(), group: group.into(), ..Default::default() };
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].wheel_pages = vec![page("clock", ""), page("jog", "Edit"), page("halves", "")];
    l.show_wheel_page(None);
    let mut fx = Fx::default();
    let swipe = |l: &mut Live, fx: &mut Fx, left: bool| {
        let (from, to) = if left { (200, 80) } else { (80, 200) };
        handle_input(l, InputEvent::WheelTouch { x: from, y: 120, id: 0, ended: false }, fx);
        age_touch(l);
        handle_input(l, InputEvent::WheelTouch { x: to, y: 120, id: 0, ended: true }, fx);
        l.wheel_page
    };
    // to the left: the next screen, past the page of a workspace
    assert_eq!(swipe(&mut l, &mut fx, true), Some(0));
    assert_eq!(swipe(&mut l, &mut fx, true), Some(2));
    assert_eq!(swipe(&mut l, &mut fx, true), Some(2), "stops at the last");
    // back to the right, to the plain wheel, and no further
    assert_eq!(swipe(&mut l, &mut fx, false), Some(0));
    assert_eq!(swipe(&mut l, &mut fx, false), None);
    assert_eq!(swipe(&mut l, &mut fx, false), None, "stops at the plain wheel");
}

/// A swipe counts while the finger moves, once far enough: a second contact the console
/// reports near its end does not undo it, and lifting adds no second step. The reports
/// are those of the console on 14 Dec (`--probe`), a swipe to the left with a contact
/// low left before the finger lifted.
#[test]
fn a_swipe_counts_while_the_finger_moves_and_a_late_second_contact_does_not_undo_it() {
    use crate::config::WheelPage;
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].wheel_pages = (0..3).map(|n| WheelPage { name: format!("W{n}"), ..Default::default() }).collect();
    l.show_wheel_page(Some(0));
    let mut fx = Fx::default();
    let mut report = |l: &mut Live, x: u16, y: u16, ended: bool| {
        handle_input(l, InputEvent::WheelTouch { x, y, id: 0, ended }, &mut fx);
        age_touch(l);
    };
    for (x, y) in [(163, 117), (145, 121), (133, 121), (115, 119), (100, 119)] {
        report(&mut l, x, y, false);
    }
    assert_eq!(l.wheel_page, Some(1), "on its way, before lifting");
    report(&mut l, 90, 118, false);
    report(&mut l, 53, 171, false);
    report(&mut l, 90, 118, true);
    report(&mut l, 53, 171, true);
    assert_eq!(l.wheel_page, Some(1), "one step, kept");
    // a short swipe as measured (70 points) counts too
    for (x, y) in [(56, 110), (66, 110), (84, 112), (108, 113), (126, 114)] {
        report(&mut l, x, y, false);
    }
    report(&mut l, 126, 114, true);
    assert_eq!(l.wheel_page, Some(0));
}

/// What undid swipes on the console (14 Dec, `--probe`): a contact far from the finger
/// just before it lifts made a quick "tap with two fingers", whose default goes back to
/// the page's own wheel; and the console's made-up touch at its usual spot, coming and
/// going while the finger moves, made a second finger. After a swipe a second contact
/// is no tap, and a made-up touch at a known spot is left out.
#[test]
fn a_contact_at_the_end_of_a_swipe_or_a_made_up_touch_meanwhile_does_not_undo_it() {
    use crate::config::WheelPage;
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].wheel_pages = (0..3).map(|n| WheelPage { name: format!("W{n}"), ..Default::default() }).collect();
    l.show_wheel_page(Some(0));
    let mut fx = Fx::default();
    let mut report = |l: &mut Live, x: u16, y: u16, ended: bool| {
        handle_input(l, InputEvent::WheelTouch { x, y, id: 0, ended }, &mut fx);
        age_touch(l);
    };
    // a swipe to the left, then a contact low left, both lifted at once
    for (x, y) in [(184, 98), (154, 101), (130, 101), (111, 102), (98, 102), (90, 102)] {
        report(&mut l, x, y, false);
    }
    report(&mut l, 47, 180, false);
    report(&mut l, 90, 102, true);
    report(&mut l, 47, 180, true);
    assert_eq!(l.wheel_page, Some(1), "not back to the plain wheel");
    // the console's made-up touch, seen once on its own...
    handle_input(&mut l, InputEvent::WheelTouch { x: 45, y: 195, id: 0, ended: false }, &mut Fx::default());
    handle_input(&mut l, InputEvent::WheelTouch { x: 45, y: 195, id: 0, ended: true }, &mut Fx::default());
    // ...and again while a finger swipes to the left
    for (x, y, ended) in [(177, 112, false), (45, 195, false), (45, 195, true), (160, 114, false), (140, 116, false), (110, 118, false), (110, 118, true)] {
        report(&mut l, x, y, ended);
    }
    assert_eq!(l.wheel_page, Some(2));
}

/// The console's made-up touch that came first, still "down" when the real finger
/// lands, does not make the swipe a touch of two fingers (which lost it, and lifted
/// quickly went back to the page's wheel).
#[test]
fn a_made_up_touch_that_came_first_does_not_turn_a_swipe_into_two_fingers() {
    use crate::config::WheelPage;
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].wheel_pages = (0..3).map(|n| WheelPage { name: format!("W{n}"), ..Default::default() }).collect();
    l.show_wheel_page(Some(1));
    let mut fx = Fx::default();
    // seen once on its own, so its spot is known
    handle_input(&mut l, InputEvent::WheelTouch { x: 45, y: 195, id: 0, ended: false }, &mut fx);
    handle_input(&mut l, InputEvent::WheelTouch { x: 45, y: 195, id: 0, ended: true }, &mut fx);
    // again, and before its end the finger lands and swipes to the left
    let mut report = |l: &mut Live, x: u16, y: u16, ended: bool| {
        handle_input(l, InputEvent::WheelTouch { x, y, id: 0, ended }, &mut fx);
        age_touch(l);
    };
    report(&mut l, 45, 195, false);
    for (x, y, ended) in [(180, 110, false), (45, 195, true), (160, 111, false), (130, 112, false), (110, 112, false), (110, 112, true)] {
        report(&mut l, x, y, ended);
    }
    assert_eq!(l.wheel_page, Some(2));
}

/// The finger that swiped to a list page and keeps moving (a little up or down, as
/// swipes do) does not slide through the new page's list.
#[test]
fn the_rest_of_a_swipe_does_not_slide_through_the_new_pages_list() {
    use crate::config::{KnobBinding, WheelLayout, WheelPage};
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    let list = WheelPage { layout: WheelLayout::List, items: vec![KnobBinding::default(); 5], ..Default::default() };
    l.profiles[0].wheel_pages = vec![WheelPage::default(), list];
    l.show_wheel_page(Some(0));
    let mut fx = Fx::default();
    let mut report = |l: &mut Live, x: u16, y: u16, ended: bool| {
        handle_input(l, InputEvent::WheelTouch { x, y, id: 0, ended }, &mut fx);
        age_touch(l);
    };
    for (x, y) in [(180, 140), (150, 136), (115, 130), (100, 110), (90, 90), (85, 70)] {
        report(&mut l, x, y, false);
    }
    report(&mut l, 85, 70, true);
    assert_eq!((l.wheel_page, l.wheel_item), (Some(1), Some(0)));
    // the next touch slides through it again
    for y in [150u16, 120, 90] {
        report(&mut l, 120, y, false);
    }
    report(&mut l, 120, 90, true);
    assert_eq!(l.wheel_item, Some(2));
}

/// Made-up touches on the rim count as such also at a spot not seen before (the
/// console's spot wanders: 45,195 to 51,191), and a finger that moved before a second
/// contact came makes no tap with two fingers (which goes back to the page's wheel).
/// Reports as the console sent them on 14 Dec (`--probe`).
#[test]
fn made_up_touches_at_a_new_spot_and_a_contact_after_moving_do_not_undo_a_swipe() {
    use crate::config::WheelPage;
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].wheel_pages = (0..3).map(|n| WheelPage { name: format!("W{n}"), ..Default::default() }).collect();
    l.show_wheel_page(Some(0));
    let mut fx = Fx::default();
    let mut report = |l: &mut Live, x: u16, y: u16, ended: bool| {
        handle_input(l, InputEvent::WheelTouch { x, y, id: 0, ended }, &mut fx);
        age_touch(l);
    };
    // a swipe to the left with made-up touches near its start, none seen before
    let swipe = [
        (177, 112, false),
        (50, 192, false),
        (50, 192, true),
        (51, 191, false),
        (175, 113, false),
        (51, 191, true),
        (163, 117, false),
        (145, 121, false),
        (133, 121, false),
        (115, 119, false),
        (100, 119, false),
        (90, 118, false),
        (90, 118, true),
    ];
    for (x, y, ended) in swipe {
        report(&mut l, x, y, ended);
    }
    assert_eq!(l.wheel_page, Some(1));
    // a finger on its way, then a second contact, both lifted at once: not home
    // (moved 31 points: more than a tap, less than a swipe; the contact below it)
    for (x, y, ended) in [(54, 113, false), (72, 119, false), (85, 122, false), (95, 190, false), (85, 122, true), (95, 190, true)] {
        report(&mut l, x, y, ended);
    }
    assert_eq!(l.wheel_page, Some(1), "not back to the plain wheel");
}

/// Seen on 14 Dec with "Advanced view": right after a swipe the swiping finger came
/// back as a new touch, with a contact low left; lifted together that was a "tap with
/// two fingers", back to the page's wheel. Just after a swipe there is no such tap,
/// and no tap of one finger either (on a "tap: next page" page it would go on).
#[test]
fn just_after_a_swipe_no_tap_and_no_tap_with_two_fingers_undoes_it() {
    use crate::config::WheelPage;
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].wheel_pages = (0..3).map(|n| WheelPage { name: format!("W{n}"), tap_next: true, ..Default::default() }).collect();
    l.show_wheel_page(Some(0));
    let mut fx = Fx::default();
    let mut report = |l: &mut Live, x: u16, y: u16, ended: bool| {
        handle_input(l, InputEvent::WheelTouch { x, y, id: 0, ended }, &mut fx);
        age_touch(l);
    };
    // the swipe, its finger lifting, and coming back with a second contact
    for (x, y, ended) in
        [(220, 128, false), (190, 129, false), (152, 129, false), (152, 129, true), (152, 129, false), (64, 179, false), (152, 129, true), (64, 179, true)]
    {
        report(&mut l, x, y, ended);
    }
    assert_eq!(l.wheel_page, Some(1), "not back to the plain wheel");
    // a short still touch right after: no tap to the next page
    report(&mut l, 150, 130, false);
    report(&mut l, 150, 130, true);
    assert_eq!(l.wheel_page, Some(1));
}

/// A quick flick (seen on 14 Dec: 147,143 to 96,137 in 43 ms, only two reports) is a
/// swipe, not a tap where the finger landed.
#[test]
fn a_quick_short_flick_is_a_swipe_and_no_tap() {
    use crate::config::WheelPage;
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].wheel_pages = (0..3).map(|n| WheelPage { name: format!("W{n}"), tap_next: true, ..Default::default() }).collect();
    l.show_wheel_page(Some(1));
    let mut fx = Fx::default();
    // the other way round, to the previous screen (a tap would go on to the next one)
    handle_input(&mut l, InputEvent::WheelTouch { x: 96, y: 137, id: 0, ended: false }, &mut fx);
    handle_input(&mut l, InputEvent::WheelTouch { x: 147, y: 143, id: 0, ended: true }, &mut fx);
    assert_eq!(l.wheel_page, Some(0));
}

/// A fast swipe jumps further between two reports than a second finger lands from the
/// first (seen on 14 Dec: 162,153 to 75,169); onward in the way the finger was going,
/// it is still that finger. A second finger beside a still one stays a second finger.
#[test]
fn a_fast_swipe_that_jumps_far_is_one_finger_and_a_still_ones_neighbour_is_two() {
    use crate::config::WheelPage;
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].wheel_pages = (0..3).map(|n| WheelPage { name: format!("W{n}"), ..Default::default() }).collect();
    l.show_wheel_page(Some(1));
    let mut fx = Fx::default();
    let mut report = |l: &mut Live, x: u16, y: u16, ended: bool| {
        handle_input(l, InputEvent::WheelTouch { x, y, id: 0, ended }, &mut fx);
        age_touch(l);
    };
    // (the first steps stay below a swipe, the jump would make one)
    for (x, y, ended) in [(195, 151, false), (170, 152, false), (162, 153, false)] {
        report(&mut l, x, y, ended);
    }
    assert_eq!(l.wheel_page, Some(1));
    report(&mut l, 75, 169, false);
    report(&mut l, 75, 169, true);
    assert_eq!(l.wheel_page, Some(2), "swiped");
    // two fingers, as on the console on 13 Dec: no swipe
    for (x, y, ended) in [(145, 126, false), (71, 98, false), (71, 98, true), (145, 126, true)] {
        report(&mut l, x, y, ended);
    }
    assert_eq!(l.wheel_page, Some(2));
}

/// One finger drawing circles over the screen jumps far and lifts elsewhere: no tap
/// with two fingers (seen on 14 Dec, which went back to the page's wheel). A finger that
/// lifted away from where it landed made no tap.
#[test]
fn a_finger_that_lifts_away_from_where_it_landed_makes_no_tap_with_two_fingers() {
    use crate::config::WheelPage;
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].wheel_pages = (0..3).map(|n| WheelPage { name: format!("W{n}"), ..Default::default() }).collect();
    l.show_wheel_page(Some(1));
    let mut fx = Fx::default();
    for (x, y, ended) in [(146, 160, false), (72, 176, false), (100, 190, true), (146, 160, true)] {
        handle_input(&mut l, InputEvent::WheelTouch { x, y, id: 0, ended }, &mut fx);
    }
    assert_eq!(l.wheel_page, Some(1), "not back to the plain wheel");
    // two fingers that stay still still tap (back to the page's wheel)
    for (x, y, ended) in [(145, 126, false), (71, 98, false), (71, 98, true), (145, 126, true)] {
        handle_input(&mut l, InputEvent::WheelTouch { x, y, id: 0, ended }, &mut fx);
    }
    assert_eq!(l.wheel_page, None);
}

/// The wheel's screen shows which screen of how many it is whenever a swipe can go on:
/// also on the plain wheel, and without "tap: next page".
#[test]
fn the_wheel_shows_its_place_in_the_row_also_on_the_plain_wheel() {
    let r = Renderer::new();
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.show_wheel_page(None);
    let alone = l.wheel_canvas(&r);
    l.profiles[0].wheel_pages.push(crate::config::WheelPage::default());
    let with_page = l.wheel_canvas(&r);
    // the dots' row, low in the middle of the screen
    let band = |c: &Canvas| c.crop(90, 184, 60, 12).rgba;
    assert_ne!(band(&alone), band(&with_page));
}

/// Two fingers on the wheel screen: the console gives both the same number, so the
/// second lifting is no swipe of the first and no tap of one finger. A quick tap with
/// two fingers does the wheel page's two-finger action (by default: back to the page's
/// own wheel); held long, nothing. After both lifted, a swipe works again.
#[test]
fn two_fingers_on_the_wheel_screen_tap_their_own_action_and_never_swipe() {
    use crate::config::WheelPage;
    let page = |name: &str| WheelPage { name: name.into(), group: "Edit".into(), ..Default::default() };
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].wheel_pages = vec![page("jog"), page("nav")];
    l.profiles[0].wheel_pages[1].two_fingers = Action::Shortcut { keys: "cmd+z".into() };
    let mut fx = Fx::default();
    let touch = |l: &mut Live, fx: &mut Fx, x: u16, y: u16, ended: bool| {
        handle_input(l, InputEvent::WheelTouch { x, y, id: 0, ended }, fx);
        age_touch(l);
    };
    // as seen on the console: down, down elsewhere, up of the second, up of the first
    let two = |l: &mut Live, fx: &mut Fx| {
        touch(l, fx, 145, 126, false);
        touch(l, fx, 71, 98, false);
        touch(l, fx, 71, 98, true);
        touch(l, fx, 145, 126, true);
    };
    // on "jog" (two fingers unset): back to the page's own wheel, the plain one here
    l.show_wheel_page(Some(0));
    two(&mut l, &mut fx);
    assert_eq!(l.wheel_page, l.prof().default_wheel(l.page), "home, not a swipe to \"nav\"");
    assert!(fx.run().is_empty(), "no tap of one finger");
    // on "nav": its own action
    l.show_wheel_page(Some(1));
    let mut fx = Fx::default();
    two(&mut l, &mut fx);
    assert_eq!(fx.run(), vec![Action::Shortcut { keys: "cmd+z".into() }]);
    assert_eq!(l.wheel_page, Some(1));
    // held long: nothing
    let mut fx = Fx::default();
    touch(&mut l, &mut fx, 145, 126, false);
    touch(&mut l, &mut fx, 71, 98, false);
    if let Some(t) = l.wheel_two.as_mut() {
        t.at -= Duration::from_secs(2);
    }
    touch(&mut l, &mut fx, 71, 98, true);
    touch(&mut l, &mut fx, 145, 126, true);
    assert!(fx.run().is_empty());
    // one finger again: a swipe goes back to "jog"
    touch(&mut l, &mut fx, 80, 120, false);
    touch(&mut l, &mut fx, 200, 125, true);
    assert_eq!(l.wheel_page, Some(0));
}

/// A list opened by tapping an area of a selector wheel page: a swipe sideways goes
/// back to the selector (it has no group to swipe through).
#[test]
fn a_swipe_goes_back_to_the_wheel_page_that_opened_this_one() {
    use crate::config::{KnobBinding, WheelLayout, WheelPage};
    let open = |page| KnobBinding { press: Action::GotoWheelPage { page }, ..Default::default() };
    let selector = WheelPage { name: "Tools".into(), layout: WheelLayout::Cross, items: vec![open(1), open(1), open(1), open(1)], ..Default::default() };
    let list = WheelPage { name: "Tone Curve".into(), layout: WheelLayout::List, items: vec![KnobBinding::default(); 3], ..Default::default() };
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].wheel_pages = vec![selector, list];
    l.show_wheel_page(Some(0));
    let mut fx = Fx::default();
    let touch = |l: &mut Live, fx: &mut Fx, from: (u16, u16), to: (u16, u16)| {
        handle_input(l, InputEvent::WheelTouch { x: from.0, y: from.1, id: 0, ended: false }, fx);
        age_touch(l);
        handle_input(l, InputEvent::WheelTouch { x: to.0, y: to.1, id: 0, ended: true }, fx);
    };
    // the top area of the selector
    touch(&mut l, &mut fx, (120, 50), (120, 50));
    assert_eq!(l.wheel_page, Some(1));
    touch(&mut l, &mut fx, (200, 120), (80, 125));
    assert_eq!(l.wheel_page, Some(0));
    // shown from a key (not from a selector), a swipe has nowhere to go back to
    l.show_wheel_page(Some(1));
    touch(&mut l, &mut fx, (200, 120), (80, 125));
    assert_eq!(l.wheel_page, Some(1));
}

#[test]
fn swiping_and_next_page_stay_among_the_pages_of_one_group() {
    use crate::config::{Page, page_step};
    let page = |name: &str, group: &str| Page { group: group.into(), ..Page::empty(name, [0; 3]) };
    let pages = [page("home", "Home"), page("a", "Edit"), page("b", "Edit"), page("colour", "Colour"), page("c", "Edit"), page("own", "")];
    let names = |from: usize, delta: isize, around: bool| pages[page_step(&pages, from, delta, around)].name.clone();
    // a swipe stops at the first and the last page of the group, also when a page of
    // another group lies in between
    assert_eq!((names(1, 1, false), names(2, 1, false), names(4, 1, false)), ("b".into(), "c".into(), "c".into()));
    assert_eq!((names(4, -1, false), names(1, -1, false)), ("b".into(), "a".into()));
    // next page goes round inside the group
    assert_eq!((names(4, 1, true), names(1, -1, true)), ("a".into(), "c".into()));
    // a group of one page stays where it is, and so does a page that is not there
    assert_eq!((names(0, 1, true), names(3, -1, false), names(5, 1, true)), ("home".into(), "colour".into(), "own".into()));
    assert_eq!(page_step(&pages, 99, 1, true), pages.len() - 1);
    assert_eq!(page_step(&[], 0, 1, true), 0);
    // pages without a group are one group: every profile made here pages as before
    let plain = [page("1", ""), page("2", ""), page("3", "")];
    assert_eq!((page_step(&plain, 2, 1, true), page_step(&plain, 2, 1, false), page_step(&plain, 0, 2, false)), (0, 2, 2));
}

#[test]
fn the_windows_arrows_leave_a_page_that_is_alone_in_its_group() {
    use crate::config::Page;
    let page = |name: &str, group: &str| Page { group: group.into(), ..Page::empty(name, [0; 3]) };
    let mut profiles = Config::default().profiles;
    profiles[0].pages = vec![page("home", "Home"), page("a", "Edit"), page("b", "Edit")];
    let mut l = Live::new(profiles, 8, false, false);
    // a swipe on the console stays in the group of one
    assert!(!l.swipe(-80.0, 0.0));
    assert_eq!(l.page, 0);
    // the arrows walk the whole list and stop at its ends
    assert!(l.step(false, 1, true));
    assert_eq!(l.page, 1);
    assert!(l.step(false, -1, true));
    assert!(!l.step(false, -1, true));
    assert_eq!(l.page, 0);
    assert!(l.step(true, 1, true) && l.step(true, 1, true));
    assert!(!l.step(true, 1, true));
    assert_eq!(l.knob_page, 2);
}

#[test]
fn swipes_navigate_independent_banks_and_respect_edges() {
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    assert!(l.swipe(-80.0, 2.0));
    assert_eq!((l.page, l.knob_page), (1, 0));
    assert!(l.swipe(1.0, -80.0));
    assert_eq!((l.page, l.knob_page), (1, 1));
    assert!(l.swipe(80.0, 0.0));
    assert_eq!((l.page, l.knob_page), (0, 1));
    assert!(l.swipe(0.0, 80.0));
    assert_eq!((l.page, l.knob_page), (0, 0));
    assert!(!l.swipe(80.0, 0.0));
    assert!(!l.swipe(0.0, 80.0));
    assert!(!l.swipe(-10.0, -10.0));
}

#[test]
fn touch_swipe_never_executes_key_and_tap_waits_for_release() {
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    l.profiles[0].pages[0].keys[0].action = Action::Volume { step: 1 };
    let mut fx = Fx::default();
    for (x, ended) in [(100, false), (95, false), (98, true)] {
        handle_input(&mut l, InputEvent::Touch { x, y: 40, id: 1, ended }, &mut fx);
        assert_eq!(fx.run().len(), usize::from(ended));
    }
    fx.ops.clear();
    for (x, ended) in [(100, false), (65, false), (30, true)] {
        handle_input(&mut l, InputEvent::Touch { x, y: 40, id: 1, ended }, &mut fx);
    }
    assert!(fx.run().is_empty());
    assert_eq!(l.page, 1);
    for (y, ended) in [(180, false), (80, true)] {
        handle_input(&mut l, InputEvent::Touch { x: 440, y, id: 2, ended }, &mut fx);
    }
    assert_eq!(l.knob_page, 1);
    assert!(fx.run().is_empty());
}

#[test]
fn original_lightroom_banks_navigate_and_execute_independently() {
    let mut p = crate::config::Profile::general();
    p.app = "Lightroom Classic".into();
    let first = crate::lightroom::prepare(&mut p).unwrap();
    let mut live = Live::new(vec![p], 8, false, false);
    assert_eq!(live.page, first);
    let bank = live.knob_page;
    live.swipe(-60.0, 0.0);
    assert_eq!(live.knob_page, bank);
    let key_page = live.page;
    live.swipe(0.0, -60.0);
    assert_eq!(live.page, key_page);
    assert_ne!(live.knob_page, bank);
    let mut fx = Fx::default();
    apply(&mut live, Action::GotoKnobPage { page: bank }, &mut fx);
    assert!(fx.all);
    assert_eq!(live.page, key_page);
    assert_eq!(live.knob_page().knobs[0].right, Action::Lightroom { parameter: "Temperature".into(), direction: 1 });
    live.set_page(first + 2);
    assert_eq!(live.knob_page, live.prof().default_knobs(first + 2));
}

/// A press made in profile A, with the switch to profile B reported after it but
/// handled first, still does what A says.
#[test]
fn a_press_before_a_profile_switch_belongs_to_the_old_profile() {
    let _turn = crate::macros::test_lock();
    let ab = actions::shell_seen::commands(&["a", "b"]);
    let ran = actions::shell_seen::watch(&ab);
    let mut cfg = Config::default();
    cfg.profiles[0].round[0].action = Action::Shell { command: ab[0].clone() };
    let mut other = Profile::general();
    other.name = "B".into();
    other.app = "Some App".into();
    other.round[0].action = Action::Shell { command: ab[1].clone() };
    cfg.profiles.push(other);
    let live = Arc::new(Mutex::new(Live::new(cfg.profiles.clone(), 8, false, true)));
    let (ui_tx, _ui_rx) = mpsc::channel();
    let engine = Engine::start(live.clone(), ui_tx, || {});
    let (link, _woken) = crate::device::Link::new();
    engine.send(EngineIn::Attach(link.clone()));
    // the press comes in (the engine is not woken for it: no wait needed to keep the
    // order), then the switch; the worker takes the switch message first
    link.push_input(InputEvent::Pressed(Control::Round(0)));
    engine.send(EngineIn::FrontApp(Some(actions::FrontApp { name: "Some App".into(), path: String::new(), ..Default::default() }), Instant::now()));
    // (one press runs one command: whichever came, it is the answer)
    assert_eq!(actions::shell_seen::next(&ran).as_ref(), Some(&ab[0]), "the press must do what the old profile says");
    assert_eq!(live.lk().profile, 1, "and the switch still happens");
}

/// Knob turns are carried out by the worker alone, with no window at all.
#[test]
fn worker_runs_knob_actions_without_window() {
    let _turn = crate::macros::test_lock();
    let command = actions::shell_seen::commands(&["knob"]).remove(0);
    let ran = actions::shell_seen::watch(std::slice::from_ref(&command));
    let mut cfg = Config::default();
    cfg.profiles[0].pages[0].knobs[1].right = Action::Shell { command: command.clone() };
    let live = Arc::new(Mutex::new(Live::new(cfg.profiles.clone(), 8, false, false)));
    let (ui_tx, _ui_rx) = mpsc::channel();
    let engine = Engine::start(live.clone(), ui_tx, || {});
    // the way the reader hands input over: the link's bounded queue, then a wake-up
    let (link, _woken) = crate::device::Link::new();
    engine.send(EngineIn::Attach(link.clone()));
    link.push_input(InputEvent::Turned(Control::Knob(1), 1));
    link.push_input(InputEvent::Pressed(Control::Round(1)));
    engine.send(EngineIn::Dev(DeviceMsg::InputReady));
    assert_eq!(actions::shell_seen::next(&ran), Some(command), "knob action did not run");
    // round button 2 goes to page 2 (taken in the same round as the turn, before it ran)
    assert_eq!(live.lk().page, 1);
}

#[test]
fn play_and_pause_follow_the_state() {
    let f = crate::plugins::Face { icon: Some("tabler:player-pause".into()), ..Default::default() };
    // none of its own, or the play symbol: the plug-in's, for what a press does
    assert_eq!(super::state_icon("", false, &f), ("tabler:player-pause", true));
    assert_eq!(super::state_icon("tabler:player-play", true, &f), ("tabler:player-pause", true));
    // a picture chosen on purpose stays
    assert_eq!(super::state_icon("tabler:music", true, &f), ("tabler:music", true));
    // no state known: its own
    assert_eq!(super::state_icon("tabler:player-play", true, &Default::default()), ("tabler:player-play", true));
}

#[test]
fn a_tone_colours_the_key_until_the_plugin_cant_reach_its_thing() {
    use crate::plugins::{Face, Tone};
    let own = [90, 90, 90];
    let plain = super::face_color(own, &Face::default(), false);
    let tones: Vec<[u8; 3]> =
        [Tone::Good, Tone::Alert, Tone::Busy].into_iter().map(|t| super::face_color(own, &Face { tone: Some(t), ..Default::default() }, false)).collect();
    assert!(tones.iter().all(|t| *t != plain), "a tone takes the place of the key's own colour");
    assert!(tones[0] != tones[1] && tones[1] != tones[2] && tones[0] != tones[2]);
    // a problem: the last tone says nothing any more
    let lost = |tone| super::face_color(own, &Face { tone, problem: Some("gone".into()), ..Default::default() }, false);
    assert_eq!(lost(Some(Tone::Alert)), lost(None));
    assert_ne!(lost(None), plain, "dimmed");
}

#[test]
fn taps_on_keys_are_logged_with_their_timing() {
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    let mut fx = Fx::default();
    for (id, ended) in [(1, false), (1, true), (2, false), (2, true)] {
        handle_input(&mut l, InputEvent::Touch { x: 100, y: 40, id, ended }, &mut fx);
    }
    let taps: Vec<&String> = l.logs.iter().filter(|t| t.starts_with("Tap key 1 ")).collect();
    assert_eq!(taps.len(), 2, "{:?}", l.logs);
    // the second says how soon it came: a double tap shows itself
    assert!(taps[1].contains("ms after the previous tap"), "{}", taps[1]);
    assert!(l.touch_began.is_empty());
}

/// Whatever bytes the console sends, framing, decoding and handling them never
/// panics (rule 18: the console's frames are hostile input too).
#[test]
fn damaged_console_bytes_are_survived() {
    crate::util::hostile::must_finish("console input", || {
        let good: Vec<u8> = [
            &[0x82u8, 0x05, 0x05, 0x00, 0x00, 0x07, 0x00][..],                   // round button 1 down
            &[0x82, 0x05, 0x05, 0x01, 0x00, 0x01, 0xff],                         // knob turned
            &[0x82, 0x09, 0x09, 0x4d, 0x00, 0x00, 0x00, 0x64, 0x00, 0x28, 0x01], // touch
            &[0x82, 0x09, 0x09, 0x6d, 0x00, 0x00, 0x00, 0x64, 0x00, 0x28, 0x01], // touch ended
            &[0x82, 0x09, 0x09, 0x52, 0x00, 0x00, 0x00, 0x78, 0x00, 0x78, 0x02], // wheel touch
        ]
        .concat();
        let mut l = Live::new(Config::default().profiles, 8, false, false);
        for bytes in crate::util::hostile::variants(&good) {
            let mut parser = protocol::FrameParser::default();
            let mut fx = Fx::default();
            for payload in parser.push(&bytes) {
                if let Some(ev) = protocol::decode(&payload) {
                    handle_input(&mut l, ev, &mut fx);
                }
            }
        }
        // every coordinate and id, also far outside the screens
        let mut fx = Fx::default();
        for (x, y) in [(0, 0), (59, 269), (60, 270), (419, 0), (420, 269), (u16::MAX, u16::MAX), (480, 0)] {
            for ended in [false, true] {
                handle_input(&mut l, InputEvent::Touch { x, y, id: 255, ended }, &mut fx);
                handle_input(&mut l, InputEvent::WheelTouch { x, y, id: 0, ended }, &mut fx);
            }
        }
    });
}

/// The "connection closed" of an older connection, arriving after a newer one was
/// attached, leaves the newer one in use (its input still runs actions).
#[test]
fn late_news_of_an_old_connection_keeps_the_new_one() {
    let _turn = crate::macros::test_lock();
    let command = actions::shell_seen::commands(&["late"]).remove(0);
    let ran = actions::shell_seen::watch(std::slice::from_ref(&command));
    let mut cfg = Config::default();
    cfg.profiles[0].pages[0].knobs[1].right = Action::Shell { command: command.clone() };
    let live = Arc::new(Mutex::new(Live::new(cfg.profiles.clone(), 8, false, false)));
    let (ui_tx, _ui_rx) = mpsc::channel();
    let engine = Engine::start(live.clone(), ui_tx, || {});
    let (old, _w1) = crate::device::Link::new();
    let (new, _w2) = crate::device::Link::new();
    engine.send(EngineIn::Attach(old.clone()));
    engine.send(EngineIn::Attach(new.clone()));
    engine.send(EngineIn::Dev(DeviceMsg::Disconnected { why: "closed".into(), busy: false, link: old.id() }));
    new.push_input(InputEvent::Turned(Control::Knob(1), 1));
    engine.send(EngineIn::Dev(DeviceMsg::InputReady));
    assert_eq!(actions::shell_seen::next(&ran), Some(command), "the new connection was dropped");
}

/// A macro that switches the profile itself goes on in the new profile.
#[test]
fn a_macro_goes_on_after_its_own_profile_switch() {
    let _turn = crate::macros::test_lock();
    let command = actions::shell_seen::commands(&["own-switch"]).remove(0);
    let ran = actions::shell_seen::watch(std::slice::from_ref(&command));
    let mut cfg = Config::default();
    let mut other = Profile::general();
    other.name = "B".into();
    cfg.profiles.push(other);
    let live = Arc::new(Mutex::new(Live::new(cfg.profiles.clone(), 8, false, false)));
    let (ui_tx, _ui_rx) = mpsc::channel();
    let engine = Engine::start(live.clone(), ui_tx, || {});
    let mut w = MacroWorld::new(live.clone(), engine.tx.clone(), false, crate::macros::stop_version(), None, 0);
    let steps = [Action::GotoProfile { name: "B".into() }, Action::Shell { command: command.clone() }];
    assert_eq!(crate::macros::run(&steps, &mut w), crate::macros::End::Done);
    assert_eq!(live.lk().profile, 1);
    assert_eq!(actions::shell_seen::next(&ran), Some(command), "the step after the switch did not run");
}

/// Keyboard mode locked on, then a profile without a keyboard button: it goes off
/// (nothing there could unlock it); with one, it stays.
#[test]
fn a_locked_keyboard_mode_goes_off_where_nothing_can_unlock_it() {
    let mut cfg = Config::default();
    let mut without = Profile::general();
    without.name = "Zonder".into();
    for k in &mut without.square {
        if k.action == Action::KeyboardMode {
            k.action = Action::None;
        }
    }
    cfg.profiles.push(without);
    let mut l = Live::new(cfg.profiles, 8, false, false);
    let with_button = l.profiles[0].square.iter().any(|k| k.action == Action::KeyboardMode);
    l.keyboard_locked = true;
    assert!(l.set_profile(1));
    assert!(!l.keyboard_locked, "stuck in keyboard mode");
    l.keyboard_locked = true;
    assert!(l.set_profile(0));
    assert_eq!(l.keyboard_locked, with_button);
}

/// A macro switches A → B; right after that, before it goes on, something else
/// switches to C. The macro must see that as "another profile" and stop: it belongs to
/// the profile its own step made, not to whatever is on when it looks.
#[test]
fn a_macro_stops_when_someone_else_switches_right_after_its_own_switch() {
    let _turn = crate::macros::test_lock();
    let mut cfg = Config::default();
    for name in ["B", "C"] {
        let mut p = Profile::general();
        p.name = name.into();
        cfg.profiles.push(p);
    }
    let live = Arc::new(Mutex::new(Live::new(cfg.profiles, 8, false, false)));
    let (me, steps_in) = mpsc::channel::<EngineIn>();
    // the console worker, as it answers: the macro's switch to B, and at once C by someone else
    let worker_live = live.clone();
    let worker = std::thread::spawn(move || {
        let mut answered = 0;
        while let Ok(EngineIn::Step { done, .. }) = steps_in.recv_timeout(Duration::from_secs(2)) {
            answered += 1;
            let mut l = worker_live.lk();
            l.set_profile(1);
            let made = l.profile;
            l.set_profile(2);
            let _ = done.send(Some(made));
        }
        answered
    });
    let mut w = MacroWorld::new(live.clone(), me, false, crate::macros::stop_version(), None, 0);
    let steps = [Action::GotoProfile { name: "B".into() }, Action::GotoPage { page: 1 }];
    assert_eq!(crate::macros::run(&steps, &mut w), crate::macros::End::Cancelled);
    drop(w);
    assert_eq!(worker.join().unwrap_or(0), 1, "the step after the switch ran in someone else's profile");
}

/// A Live is the CT's upper half: everything on its one screen, and nothing sent for a
/// wheel or square buttons it does not have.
#[test]
fn a_live_gets_one_screen_and_nothing_for_a_wheel_or_square_buttons() {
    let sent = |l: &Live| {
        let (link, _woken) = crate::device::Link::new();
        let mut shown = Shown::default();
        draw_whole_page(&link, l, &Renderer::new(), &mut shown);
        send_lamps(&link, l, &mut shown);
        link.waiting()
    };
    let mut l = Live::new(vec![Profile::general()], 8, false, false);
    let (screens, lamps) = sent(&l);
    assert!(screens.contains(&protocol::DISPLAY_WHEEL.id), "a CT has the wheel's screen");
    assert!(lamps.iter().any(|id| matches!(Control::from_button_id(*id), Control::Square(_))), "and lamps in its square buttons");

    l.model = protocol::Model::Live;
    l.combined = true;
    let (screens, lamps) = sent(&l);
    assert!(!screens.is_empty() && screens.iter().all(|id| *id == protocol::DISPLAY_MAIN.id), "{screens:?}");
    assert_eq!(lamps.len(), 8);
    assert!(lamps.iter().all(|id| matches!(Control::from_button_id(*id), Control::Round(_))), "{lamps:?}");
}

/// The numbers the consoles give over USB (a specification: the devices' own).
#[test]
fn a_console_is_told_apart_by_its_usb_numbers() {
    use protocol::Model;
    assert_eq!(Model::from_usb(0x2ec2, 0x0003), Some(Model::Ct));
    assert_eq!(Model::from_usb(0x2ec2, 0x0004), Some(Model::Live));
    assert_eq!(Model::from_usb(0x1532, 0x0d06), Some(Model::Live), "the Live sold as Razer Stream Controller");
    // another product of that other maker is no console (a mouse, a keyboard)
    assert_eq!(Model::from_usb(0x1532, 0x0001), None);
    assert_eq!(Model::from_usb(0x05ac, 0x0004), None);
    assert!(Model::Ct.has(Control::Wheel) && !Model::Live.has(Control::Wheel) && !Model::Live.has(Control::Square(0)));
    assert!(Model::Live.has(Control::Knob(5)) && Model::Live.has(Control::Round(7)) && Model::Live.has(Control::Key(11)));
}

#[test]
fn a_key_with_two_states_switches_with_each_press() {
    let mut p = crate::config::Profile::general();
    let mute = Action::Shortcut { keys: "cmd+m".into() };
    let unmute = Action::Shortcut { keys: "cmd+u".into() };
    p.pages[0].keys[3].label = "Mute".into();
    p.pages[0].keys[3].action = mute.clone();
    p.pages[0].keys[3].second = Some(crate::config::KeyState { label: "Unmute".into(), action: unmute.clone(), ..Default::default() });
    let mut l = Live::new(vec![p], 8, false, false);
    assert_eq!(l.key_shown(3).label, "Mute");
    assert_eq!(l.press_key(3), mute);
    assert_eq!(l.key_shown(3).label, "Unmute");
    assert_eq!(l.press_key(3), unmute);
    assert_eq!(l.key_shown(3).label, "Mute");
    // each state has its own colour: the second's shows while it is the one shown
    l.profiles[0].pages[0].keys[3].color = [200, 0, 0];
    if let Some(s) = l.profiles[0].pages[0].keys[3].second.as_mut() {
        s.look = Some(crate::config::StateLook { color: [0, 0, 200], ..Default::default() });
    }
    l.press_key(3);
    assert_eq!(l.key_shown(3).color, [0, 0, 200]);
    l.press_key(3);
    assert_eq!(l.key_shown(3).color, [200, 0, 0]);
    // a key with one state stays as it is
    let before = l.key_shown(0).label;
    l.press_key(0);
    assert_eq!(l.key_shown(0).label, before);
}

#[test]
fn a_key_with_three_states_goes_through_each_in_turn_and_starts_over() {
    use crate::config::KeyState;
    let mut p = crate::config::Profile::general();
    let act = |k: &str| Action::Shortcut { keys: k.into() };
    let k = &mut p.pages[0].keys[3];
    (k.label, k.action) = ("One".into(), act("1"));
    k.second = Some(KeyState { label: "Two".into(), action: act("2"), ..Default::default() });
    k.more = vec![KeyState { label: "Three".into(), action: act("3"), ..Default::default() }];
    let mut l = Live::new(vec![p.clone()], 8, false, false);
    let mut seen = Vec::new();
    for _ in 0..4 {
        let shown = l.key_shown(3).label;
        seen.push((shown, l.press_key(3)));
    }
    let want = [("One", "1"), ("Two", "2"), ("Three", "3"), ("One", "1")].map(|(n, a)| (n.to_string(), act(a)));
    assert_eq!(seen, want);
    // a layout change (a page added) starts it at its first state again
    l.press_key(3);
    assert_eq!(l.key_shown(3).label, "Three");
    let mut changed = p.clone();
    changed.pages.push(Page::empty("new", [0, 0, 0]));
    l.take_profiles(vec![changed], 0, 0);
    assert_eq!(l.key_shown(3).label, "One");
    // a state removed while it is shown: the key does not point past its states
    l.press_key(3);
    l.press_key(3);
    assert_eq!(l.key_shown(3).label, "Three");
    let mut fewer = l.profiles.clone();
    fewer[0].pages[0].keys[3].more.clear();
    l.take_profiles(fewer, 0, 0);
    assert_eq!(l.key_shown(3).label, "One");
    assert_eq!(l.press_key(3), act("1"));
}

#[test]
fn coming_back_to_a_profile_shows_the_page_it_was_left_on() {
    let mut a = crate::config::Profile::general();
    a.pages.push(Page::empty("third", [0, 0, 0]));
    let mut b = crate::config::Profile::general();
    b.name = "B".into();
    let mut l = Live::new(vec![a, b], 8, false, false);
    l.set_page(2);
    assert_eq!(l.page, 2);
    l.set_profile(1);
    assert_eq!(l.page, 0, "another profile starts on its own first page");
    l.set_page(1);
    l.set_profile(0);
    assert_eq!(l.page, 2, "back where it was");
    l.set_profile(1);
    assert_eq!(l.page, 1);
    // a page that is no longer there: the profile's start again
    l.profiles[0].pages.truncate(2);
    l.set_profile(0);
    assert_eq!(l.page, 0);
}

#[test]
fn a_plugin_that_only_writes_lines_cannot_grow_the_log_without_end() {
    let mut l = Live::new(Config::default().profiles, 8, false, false);
    for i in 0..100_000 {
        l.add_log(format!("line {i}"));
    }
    assert!(l.logs.len() < 1000, "{}", l.logs.len());
    assert_eq!(l.logs.last().map(String::as_str), Some("line 99999"));
}

/// Safari quit, CTnext (or a helper) comes to the front: the console leaves the Safari
/// profile for the one for all apps. While Safari runs, or on a profile for all apps,
/// it stays where it is.
#[test]
fn closing_the_app_of_the_profile_goes_back_to_the_one_for_all_apps() {
    let mut general = Profile::general();
    general.name = "General".into();
    let mut safari = Profile::general();
    safari.name = "Safari".into();
    safari.app = "Safari".into();
    let profiles = [safari, general];
    assert_eq!(after_closed_app(&profiles, 0, |_| false), Some(1), "Safari closed");
    assert_eq!(after_closed_app(&profiles, 0, |_| true), None, "Safari still runs");
    assert_eq!(after_closed_app(&profiles, 1, |_| false), None, "already the one for all apps");
    assert_eq!(after_closed_app(&profiles[..1], 0, |_| false), None, "nowhere to go");
}

/// A stopwatch key: a tap starts it, the next tap pauses it with the time kept, a tap
/// after that goes on from there, and holding the key sets it back to zero.
#[test]
fn a_stopwatch_starts_pauses_goes_on_and_is_reset_by_a_hold() {
    let t0 = Instant::now();
    let tap = Duration::from_millis(100);
    let mut w = Stopwatch::default();
    assert_eq!(w.text(t0), "0:00");
    w.press(tap, t0);
    assert_eq!(w.text(t0 + Duration::from_secs(65)), "1:05", "running");
    w.press(tap, t0 + Duration::from_secs(65));
    assert_eq!(w.text(t0 + Duration::from_secs(500)), "1:05", "paused: the time stays");
    w.press(tap, t0 + Duration::from_secs(500));
    assert_eq!(w.text(t0 + Duration::from_secs(500 + 3600)), "1:01:05", "on from where it was");
    w.press(TIMER_RESET_HOLD, t0 + Duration::from_secs(5000));
    assert_eq!(w, Stopwatch::default(), "a hold: zero, stopped");
}

/// A knob that shows a meter of the Mac beside it: its side screen is drawn again on
/// the meters' tick (every two seconds), the other side screen not.
#[test]
fn a_meter_beside_a_knob_redraws_its_side_screen_on_the_meters_tick() {
    let mut p = crate::config::Profile::general();
    for page in &mut p.pages {
        for k in &mut page.keys {
            k.action = Action::None;
        }
    }
    p.pages[0].knobs[4].press = Action::Info { what: "memory".into() };
    let l = Live::new(vec![p], 8, false, false);
    assert_eq!(l.info_strips(), [false, true]);
    assert_eq!(l.clock_tick(), Some(Duration::from_secs(2)));
}

/// A page with sound output keys is looked at every two seconds, so their light follows
/// the output in use (also when it is switched in Sound settings).
#[test]
fn sound_output_keys_follow_the_output_in_use() {
    let mut p = crate::config::Profile::general();
    for page in &mut p.pages {
        for k in &mut page.keys {
            k.action = Action::None;
        }
    }
    p.pages[0].keys[3].action = Action::AudioOutput { device: "AirPods".into() };
    let l = Live::new(vec![p], 8, false, false);
    assert_eq!(l.clock_tick(), Some(Duration::from_secs(2)));
    assert!(l.info_keys().contains(&3));
}

/// With a console Fn button held (and no Fn page), a knob turns with its Fn turn and a
/// touch key does its own action; without Fn the knob does its own.
#[test]
fn with_fn_held_a_knob_does_its_fn_turn() {
    let sc = |k: &str| Action::Shortcut { keys: k.into() };
    let mut p = crate::config::Profile::general();
    p.pages[0].keys[0].action = sc("a");
    p.pages[0].knobs[0].left = sc("l");
    p.pages[0].knobs[0].fn_left = sc("fl");
    let fn_button = Control::Square(5);
    assert_eq!(p.square[5].action, Action::MacFn { page: None, to: FnTo::Both }, "the general profile's Fn button");
    let mut l = Live::new(vec![p], 8, false, false);
    let turn = |l: &mut Live| {
        let mut fx = Fx::default();
        handle_input(l, InputEvent::Turned(Control::Knob(0), -1), &mut fx);
        fx.run()
    };
    assert_eq!(turn(&mut l), vec![sc("l")]);
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Pressed(fn_button), &mut fx);
    assert_eq!(turn(&mut l), vec![sc("fl")]);
    assert_eq!(tap(&mut l, 0), vec![sc("a")], "a touch key: its own action");
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Released(fn_button), &mut fx);
    assert_eq!(turn(&mut l), vec![sc("l")]);
}

/// Taps touch key `k` (top row) and gives what it set in motion.
fn tap(l: &mut Live, k: u16) -> Vec<Action> {
    let mut fx = Fx::default();
    let x = 100 + 90 * k;
    handle_input(l, InputEvent::Touch { x, y: 40, id: 1, ended: false }, &mut fx);
    handle_input(l, InputEvent::Touch { x, y: 40, id: 1, ended: true }, &mut fx);
    fx.run()
}

/// A profile with a fourth page whose first key and knob do "p4"/"k4".
fn with_fn_page() -> crate::config::Profile {
    let sc = |k: &str| Action::Shortcut { keys: k.into() };
    let mut p = crate::config::Profile::general();
    while p.pages.len() < 4 {
        p.pages.push(crate::config::Page::empty("", [0, 0, 0]));
    }
    p.pages[0].keys[0].action = sc("p1");
    p.pages[3].keys[0].action = sc("p4");
    p.pages[3].knobs[0].left = sc("k4");
    p.pages[0].knobs[0].fn_left = sc("fn-turn");
    p.square[5].action = Action::MacFn { page: Some(3), to: FnTo::Both };
    p
}

/// Holding a Fn button with a page shows that page: its keys and knobs do what they do
/// there (not their Fn actions) without the Mac seeing Fn; let go, the page before is
/// back. A short press alone is still a tap of Fn.
#[test]
fn holding_fn_shows_the_fn_page_and_letting_go_goes_back() {
    let sc = |k: &str| Action::Shortcut { keys: k.into() };
    let mut l = Live::new(vec![with_fn_page()], 8, false, false);
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Pressed(Control::Square(5)), &mut fx);
    assert!(fx.all, "drawn anew");
    assert_eq!(l.page, 3);
    assert_eq!(l.back, vec![], "no step for Back");
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Touch { x: 100, y: 40, id: 1, ended: false }, &mut fx);
    handle_input(&mut l, InputEvent::Touch { x: 100, y: 40, id: 1, ended: true }, &mut fx);
    assert_eq!(fx.run(), vec![sc("p4")]);
    assert_eq!(fx.mac_fn(), vec![false, true], "Fn let go for the key, then held again");
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Turned(Control::Knob(0), -1), &mut fx);
    assert_eq!(fx.run(), vec![sc("k4")], "the page's knob, not the Fn turn");
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Released(Control::Square(5)), &mut fx);
    assert!(fx.all);
    assert_eq!(l.page, 0);
    assert!(!fx.fn_tap(), "used together with a key: no tap");
    assert_eq!(tap(&mut l, 0), vec![sc("p1")]);
}

/// An Fn button for the console only shows its Fn page and gives the knobs their Fn
/// actions, but the Mac never sees Fn: not held, not let go, not tapped.
#[test]
fn an_fn_button_for_the_console_only_never_gives_the_mac_fn() {
    let sc = |k: &str| Action::Shortcut { keys: k.into() };
    let mut p = with_fn_page();
    p.square[5].action = Action::MacFn { page: Some(3), to: FnTo::Console };
    p.square[10].action = Action::MacFn { page: None, to: FnTo::Console };
    let mut l = Live::new(vec![p], 8, false, false);
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Pressed(Control::Square(5)), &mut fx);
    assert_eq!(l.page, 3, "its page");
    handle_input(&mut l, InputEvent::Touch { x: 100, y: 40, id: 1, ended: false }, &mut fx);
    handle_input(&mut l, InputEvent::Touch { x: 100, y: 40, id: 1, ended: true }, &mut fx);
    handle_input(&mut l, InputEvent::Released(Control::Square(5)), &mut fx);
    assert_eq!(fx.run(), vec![sc("p4")]);
    assert_eq!(l.page, 0, "back");
    // without a page: a knob's Fn turn, and a short press alone is no tap of the Mac's Fn
    handle_input(&mut l, InputEvent::Pressed(Control::Square(10)), &mut fx);
    let mut turn = Fx::default();
    handle_input(&mut l, InputEvent::Turned(Control::Knob(0), -1), &mut turn);
    assert_eq!(turn.run(), vec![sc("fn-turn")]);
    handle_input(&mut l, InputEvent::Released(Control::Square(10)), &mut fx);
    handle_input(&mut l, InputEvent::Pressed(Control::Square(10)), &mut fx);
    handle_input(&mut l, InputEvent::Released(Control::Square(10)), &mut fx);
    assert_eq!(fx.mac_fn(), Vec::<bool>::new(), "the Mac saw no Fn");
    assert_eq!(turn.mac_fn(), Vec::<bool>::new());
    assert!(!fx.fn_tap());
}

/// An Fn button for the Mac only holds the Mac's Fn (a short press taps it) and leaves
/// the console as it is: no Fn page, and knobs do their own turn, not their Fn turn.
#[test]
fn an_fn_button_for_the_mac_only_leaves_the_console_as_it_is() {
    let sc = |k: &str| Action::Shortcut { keys: k.into() };
    let mut p = with_fn_page();
    p.pages[0].knobs[0].left = sc("k1");
    p.square[5].action = Action::MacFn { page: Some(3), to: FnTo::Mac };
    let mut l = Live::new(vec![p], 8, false, false);
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Pressed(Control::Square(5)), &mut fx);
    assert_eq!(l.page, 0, "no Fn page");
    assert_eq!(fx.mac_fn(), vec![true]);
    let mut turn = Fx::default();
    handle_input(&mut l, InputEvent::Turned(Control::Knob(0), -1), &mut turn);
    assert_eq!(turn.run(), vec![sc("k1")], "the knob's own turn");
    assert_eq!(turn.mac_fn(), Vec::<bool>::new(), "the Mac keeps Fn held");
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Released(Control::Square(5)), &mut fx);
    assert_eq!(fx.mac_fn(), vec![false]);
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Pressed(Control::Square(5)), &mut fx);
    handle_input(&mut l, InputEvent::Released(Control::Square(5)), &mut fx);
    assert!(fx.fn_tap(), "a short press alone taps the Mac's Fn");
}

/// "Show a page while held" on a square button shows that page until it is let go; the
/// profile switching meanwhile is not undone by letting go.
#[test]
fn a_page_shown_while_a_button_is_held_goes_back_only_within_its_profile() {
    let mut p = with_fn_page();
    p.square[0].action = Action::HoldPage { page: 2 };
    let other = crate::config::Profile { name: "Other".into(), ..crate::config::Profile::general() };
    let mut l = Live::new(vec![p, other], 8, false, false);
    let mut fx = Fx::default();
    handle_input(&mut l, InputEvent::Pressed(Control::Square(0)), &mut fx);
    assert_eq!(l.page, 2);
    handle_input(&mut l, InputEvent::Released(Control::Square(0)), &mut fx);
    assert_eq!(l.page, 0);
    // held while another app comes to the front
    handle_input(&mut l, InputEvent::Pressed(Control::Square(0)), &mut fx);
    assert!(l.set_profile(1));
    assert_eq!(l.page, 0);
    handle_input(&mut l, InputEvent::Released(Control::Square(0)), &mut fx);
    assert_eq!((l.profile, l.page), (1, 0), "stays in the new profile");
    assert!(l.set_profile(0));
    assert_eq!(l.page, 0, "the first profile was left on its own page, not the one held");
}

#[test]
fn a_started_console_gets_everything_once_more_and_then_its_wheel_every_minute() {
    let t0 = Instant::now();
    let mut r = Refresh::default();
    // no console yet: nothing to wake up for
    assert_eq!(r.next(), None);
    r.started(t0);
    assert_eq!(r.due(t0), (false, false), "not right away: the first pictures are still on their way");
    let all_at = r.next().unwrap_or(t0);
    assert!(all_at > t0);
    assert_eq!(r.due(all_at), (true, false), "everything once more, a moment after the start");
    // after that only the wheel, again and again
    let wheel_at = r.next().unwrap_or(t0);
    assert!(wheel_at > all_at);
    assert_eq!(r.due(wheel_at), (false, true));
    let again = r.next().unwrap_or(t0);
    assert!(again > wheel_at, "the wheel comes back later once more");
    assert_eq!(r.due(again), (false, true));
    // the console gone: nothing more
    r.stop();
    assert_eq!(r.next(), None);
    assert_eq!(r.due(again + Refresh::WHEEL_EVERY * 2), (false, false));
}

#[test]
fn graphs_on_other_pages_and_profiles_are_kept_up_to_date_each_once() {
    use crate::config::{Page, ValueLook};
    let graph = |entity: &str| KeyBinding {
        action: Action::Plugin {
            plugin: "home-assistant".into(),
            action: "state".into(),
            params: BTreeMap::from([("entity".into(), entity.into())]),
            page: None,
        },
        value_look: ValueLook::Graph,
        ..Default::default()
    };
    let mut profiles = Config::default().profiles;
    // the second page of the first profile: two graphs of the same meter and one of another,
    // a plain value (no graph) and a meter of the Mac
    let mut page = Page::empty("Graphs", [0, 0, 0]);
    page.keys[0] = graph("sensor.power");
    page.keys[1] = graph("sensor.power");
    page.keys[2] = graph("sensor.co");
    page.keys[3] = KeyBinding { value_look: ValueLook::Large, ..graph("sensor.temp") };
    page.keys[4] = KeyBinding { action: Action::Info { what: "cpu".into() }, value_look: ValueLook::Graph, ..Default::default() };
    profiles[0].pages.push(page);
    let l = Live::new(profiles, 8, false, false);
    let elsewhere = l.graph_watches(&[]);
    let entities: Vec<&str> = elsewhere.iter().map(|w| w.params["entity"].as_str()).collect();
    assert_eq!(entities, ["sensor.power", "sensor.co"], "each measured once; no graph, not kept");
    // already measured by what is shown: not twice
    assert_eq!(l.graph_watches(&elsewhere[..1]).len(), 1);
    // the same ids each time, so a plug-in keeps following them
    assert_eq!(l.graph_watches(&[])[0].id, elsewhere[0].id);
    assert!(l.graph_meters().contains("cpu"));
}

#[test]
fn what_a_premiere_setting_became_shows_on_the_wheel_but_not_over_a_wheel_page() {
    let mut l = Live::new(vec![crate::config::Profile::general()], 8, false, true);
    let mut fx = Fx::default();
    let done = || crate::premiere_link::Note::Done { control: "motionScale".into(), value: "103".into(), ms: 0 };
    worker::premiere_note(&mut l, done(), &mut fx);
    assert_eq!(l.wheel_note.1, "103");
    assert!(fx.wheel);
    l.wheel_note = Default::default();
    l.wheel_page = Some(0);
    worker::premiere_note(&mut l, done(), &mut fx);
    assert_eq!(l.wheel_note.1, "");
}
