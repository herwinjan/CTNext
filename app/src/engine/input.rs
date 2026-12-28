//! What the console reports: presses, turns and touches, and what each one sets in motion.

use super::*;

/// Whether a touch of the wheel screen is one the console made up: short and on the
/// outer rim (where the ring is, beyond the buttons) without moving. Seen: 10-30 ms,
/// standing still, 105-116 points from the centre. Only there: a quick real tap lasts
/// as briefly (seen: 9-43 ms in the middle, on 2 Dec), so shortness alone says nothing.
pub(super) fn is_ghost(sx: u16, sy: u16, x: u16, y: u16, held: Duration, rim: u16) -> bool {
    let still = sx.abs_diff(x) <= 3 && sy.abs_diff(y) <= 3;
    still && on_rim(sx, sy, rim) && held < WHEEL_RIM_TAP_MIN
}

/// On the wheel screen's outer rim, where the console's made-up touches come (seen
/// from 98 points from the centre on; the middles of a wheel page's areas are nearer).
/// `rim`: how far from the centre it begins (`Config::ghost_rim`).
fn on_rim(x: u16, y: u16, rim: u16) -> bool {
    ((x as f32 - 120.0).powi(2) + (y as f32 - 120.0).powi(2)).sqrt() > f32::from(rim)
}

/// A still touch this short on a spot where ghosts came in the last minute is a ghost
/// too (seen: 126 ms at the console's usual ghost spot; on 14 Dec three of 331 to 445 ms
/// there, which counted as taps). As long as a tap can be: such a touch is never one.
pub(super) const GHOST_SPOT_HELD: Duration = WHEEL_TAP;
pub(super) const GHOST_SPOT_MEMORY: Duration = Duration::from_secs(60);

/// A report this far from the last one (the larger of across and down) while a finger is
/// down is a second finger. Seen on 13 Dec, measured that way: two fingers 74 and 127
/// points apart; one finger swiped as fast as the owner could, steps of at most 42 points
/// (slowly: at most 12).
pub(super) const WHEEL_JUMP: u16 = 60;

/// Two fingers on the wheel screen. The console reports both with the same number (seen
/// on 13 Dec; three or four fingers: at most two), so lifting the second looked like the
/// first moving there: a swipe nobody made, or a tap in the wrong place. Returns true
/// when this report belongs to such a touch and does nothing; the touch ends when both
/// fingers lifted.
/// What a report on the wheel screen is part of.
enum Fingers {
    One,
    /// Two fingers: does nothing (yet).
    Two,
    /// Two fingers lifted after a short touch: a tap with two fingers.
    TwoTapped,
    /// A touch the console made up while a finger is down: left out.
    Ghost,
}

/// Two fingers down and up within this is a tap with two fingers.
pub(super) const TWO_FINGER_TAP: Duration = Duration::from_millis(800);

/// Just after a swipe went to another screen, the wheel screen takes no tap and no tap
/// with two fingers. Seen on 14 Dec (with "Advanced view"): right after a swipe, the
/// finger still on its way was reported as a new touch, and a contact low left with it
/// made a "tap with two fingers", which went back to the page's wheel: the swipe seemed
/// to go the wrong way. A tap meant for the new screen comes later than this.
pub(super) const AFTER_SWIPE: Duration = Duration::from_millis(700);

/// A finger went further than this (across or down) from where it was: it moved, and is
/// no part of a tap.
const TAP_STILL: u16 = 20;

fn moved(from: (u16, u16), to: (u16, u16)) -> bool {
    from.0.abs_diff(to.0).max(from.1.abs_diff(to.1)) > TAP_STILL
}

fn second_finger(live: &mut Live, x: u16, y: u16, ended: bool, now: Instant) -> Fingers {
    let near = |a: (u16, u16)| a.0.abs_diff(x).max(a.1.abs_diff(y)) <= WHEEL_JUMP;
    // (a touch whose end never came, older than 2 s, makes way: see wheel_touched)
    let down = live.wheel_touch.is_some_and(|(_, _, at, _)| now.duration_since(at) <= Duration::from_secs(2));
    // A report on the rim far from the finger that is down is one the console made up
    // (seen on 14 Dec: 45,195 to 51,191, coming and going during swipes, dozens in a few
    // seconds; the owner's swipes start 60 to 70 points from the middle, the rim is 98).
    // Left out, it is no second finger that undoes the swipe.
    if down && on_rim(x, y, live.ghost_rim) && live.wheel_last.is_some_and(|l| !near(l)) {
        if live.trace {
            live.logs.push(t!("Wheel screen: touch at {x},{y} left out (made up by the console while a finger is down)", x = x, y = y));
        }
        return Fingers::Ghost;
    }
    // The other way round: the made-up touch came first and is still "down" (where it
    // landed, on the rim) when a real finger lands far from it. The finger is the touch;
    // the made-up one's end is left out by the check above. (Taken for two fingers, the
    // swipe was lost, and lifted quickly it was a tap with two fingers: back to the
    // page's wheel.)
    let ghost_first = live.wheel_touch.is_some_and(|(sx, sy, _, _)| on_rim(sx, sy, live.ghost_rim) && live.wheel_last == Some((sx, sy)));
    if down && !ended && ghost_first && live.wheel_two.is_none() && live.wheel_last.is_some_and(|l| !near(l)) {
        if live.trace {
            live.logs.push(t!("Wheel screen: a finger at {x},{y} takes the place of a touch made up by the console", x = x, y = y));
        }
        live.wheel_touch = None;
        live.wheel_last = Some((x, y));
        return Fingers::One;
    }
    let last = live.wheel_last.replace((x, y));
    // (one whose second end never came: forgotten after a while)
    if live.wheel_two.is_some_and(|t| now.duration_since(t.at) > Duration::from_secs(5)) {
        live.wheel_two = None;
    }
    if let Some(mut two) = live.wheel_two {
        // which finger this is: the nearer one
        let dist = |a: (u16, u16)| u32::from(a.0.abs_diff(x)) + u32::from(a.1.abs_diff(y));
        let i = usize::from(!two.lifted && dist(two.fingers[1]) < dist(two.fingers[0]));
        // A finger that moved, also where it lifted: no tap with two fingers (one finger
        // drawing circles over the screen jumps far and looked like two that tapped).
        // After a lift, the finger still down is the first.
        if moved(two.landed[i], (x, y)) {
            two.tap = false;
        }
        if two.lifted {
            if ended {
                live.wheel_two = None;
                live.wheel_last = None;
                return if two.tap && now.duration_since(two.at) < TWO_FINGER_TAP { Fingers::TwoTapped } else { Fingers::Two };
            }
            if !near(two.fingers[0]) {
                // a finger elsewhere: the other one's end was not reported; a new touch
                live.wheel_two = None;
                return Fingers::One;
            }
            two.fingers[0] = (x, y);
        } else if ended {
            two.fingers = [two.fingers[1 - i], two.fingers[1 - i]];
            two.landed = [two.landed[1 - i], two.landed[1 - i]];
            two.lifted = true;
        } else {
            two.fingers[i] = (x, y);
        }
        live.wheel_two = Some(two);
        return Fingers::Two;
    }
    // A far jump onward in the way a moving finger was already going sideways is that
    // finger, swiping fast (seen on 14 Dec with "Advanced view": 87 points between two
    // reports, then lost as a second finger). A second finger comes anywhere, mostly
    // beside a still first one.
    let onward = last.zip(live.wheel_touch).is_some_and(|(first, (sx, sy, _, _))| {
        let (went, jump) = (i32::from(first.0) - i32::from(sx), i32::from(x) - i32::from(first.0));
        moved((sx, sy), first) && went.abs() > i32::from(TAP_STILL) && went.signum() == jump.signum() && jump.unsigned_abs() >= u32::from(first.1.abs_diff(y))
    });
    if !ended
        && down
        && !onward
        && let Some(first) = last.filter(|l| !near(*l))
    {
        // a tap with two fingers keeps both still: not when the first had moved already
        let still = live.wheel_touch.is_none_or(|(sx, sy, _, _)| !moved((sx, sy), first));
        live.wheel_two =
            Some(crate::engine::TwoFingers { at: now, fingers: [first, (x, y)], landed: [first, (x, y)], lifted: false, tap: still && !live.slid });
        if live.trace {
            live.logs.push(t!("Wheel screen: second finger at {x},{y} (the first at {fx},{fy})", x = x, y = y, fx = first.0, fy = first.1));
        }
        live.wheel_touch = None;
        live.wheel_slide = None;
        live.list_slide = None;
        live.slid = false;
        live.swiped = false;
        return Fingers::Two;
    }
    if ended {
        live.wheel_last = None;
    }
    Fingers::One
}

/// A touch on the wheel screen shorter than this counts as a tap.
pub(super) const WHEEL_TAP: std::time::Duration = std::time::Duration::from_millis(600);
/// ...but one standing still on the outer rim shorter than this is a ghost (see is_ghost).
pub(super) const WHEEL_RIM_TAP_MIN: std::time::Duration = std::time::Duration::from_millis(120);

/// A press of the Fn button shorter than this, on its own, counts as a tap.
pub(super) const FN_TAP: std::time::Duration = std::time::Duration::from_millis(500);

pub(super) fn handle_input(live: &mut Live, ev: InputEvent, fx: &mut Fx) {
    fx.at(live);
    let now = Instant::now();
    match ev {
        InputEvent::Pressed(c) => pressed(live, c, now, fx),
        InputEvent::Released(c) => released(live, c, now, fx),
        InputEvent::Turned(c, delta) => turned(live, c, delta, now, fx),
        InputEvent::Touch { x, y, id, ended } => touched(live, x, y, id, ended, now, fx),
        InputEvent::WheelTouch { x, y, ended, .. } => wheel_touched(live, x, y, ended, now, fx),
        InputEvent::Reply { command, data, .. } => match command {
            protocol::cmd::SERIAL => {
                let s = String::from_utf8_lossy(&data).trim_matches(char::from(0)).trim().to_string();
                live.logs.push(format!("Serienummer: {s}"));
                live.serial = Some(s);
            }
            protocol::cmd::VERSION => {
                let v = data.chunks(3).filter(|c| c.len() == 3).map(|c| format!("{}.{}.{}", c[0], c[1], c[2])).collect::<Vec<_>>().join(" / ");
                live.logs.push(format!("Firmware: {v}"));
                live.version = Some(v);
            }
            _ => {}
        },
    }
}

/// A button, knob or the wheel went down.
pub(super) fn pressed(live: &mut Live, c: Control, now: Instant, fx: &mut Fx) {
    live.used(c);
    live.pressed.insert(c);
    if live.fn_held_by.is_some() || live.mac_fn_by.is_some() {
        // Fn is used together with something else: not a tap
        live.fn_combined = true;
    }
    live.flash.insert(c, now);
    // keyboard mode: 1-8 are the keys printed on them; Undo, Save, A-E rest
    if live.keyboard_mode() {
        match c {
            Control::Round(i) => {
                let a = keyboard_key(i);
                if let Action::HoldKey { key } = &a {
                    // (a second "down" without an "up" between: held once, let go once;
                    // the key first held is the one let go, see below)
                    if let std::collections::hash_map::Entry::Vacant(e) = live.holding.entry(c) {
                        e.insert(key.clone());
                        fx.push_hold((key.clone(), true));
                    }
                } else {
                    apply(live, a, fx);
                }
                return;
            }
            Control::Square(i) if dark_in_keyboard_mode(i) => return,
            Control::Square(i) if keyboard_arrow(i).is_some() => {
                if let Some(a) = keyboard_arrow(i) {
                    apply(live, a, fx);
                }
                return;
            }
            _ => {}
        }
    }
    let own = match c {
        Control::Square(i) => live.prof().square[i as usize].action.clone(),
        _ => Action::None,
    };
    if own == Action::KeyboardMode {
        if live.fn_held_by.is_some() {
            // Fn + keyboard button: keyboard mode stays on
            live.keyboard_locked = true;
            live.keyboard_held = None;
            live.fn_combined = true;
        } else if live.keyboard_locked {
            live.keyboard_locked = false;
        } else {
            live.keyboard_held = Some(c);
        }
        fx.all = true;
        return;
    }
    // with a console Fn button held, a button's own Fn action wins (a knob's only when
    // no Fn page is shown: on that page it does what it does there)
    let fn_action = match c {
        Control::Round(i) => live.prof().round[i as usize].fn_action.clone(),
        Control::Square(i) => live.prof().square[i as usize].fn_action.clone(),
        Control::Knob(_) if !live.peeking_with_fn() => live.knob_binding(c).fn_press,
        _ => Action::None,
    };
    if live.fn_held_by.is_some_and(|f| f != c) && fn_action != Action::None {
        // the Mac must not see Fn with this action
        if live.mac_fn_by.is_some() {
            fx.push_mac_fn(false);
        }
        live.fn_action_by = Some(c);
        apply(live, fn_action, fx);
        return;
    }
    let action = match c {
        Control::Round(i) => live.prof().round[i as usize].action.clone(),
        Control::Square(i) => live.prof().square[i as usize].action.clone(),
        Control::Wheel | Control::Knob(_) => live.knob_binding(c).press,
        Control::Unknown(id) => {
            live.logs.push(t!("Unknown button pressed: {id}", id = format!("0x{id:02x}")));
            Action::None
        }
        Control::Key(_) => Action::None,
    };
    if let Control::Knob(i) = c {
        fx.strips[(i >= 3) as usize] = true;
    }
    if c == Control::Wheel && live.crop.as_ref().is_some_and(|m| wheel_titles(&m.tool).is_some()) {
        if let Some(cw) = &mut live.crop {
            cw.half = 1 - cw.half;
        }
        fx.wheel = true;
        return;
    }
    // on a wheel page, pressing the wheel resets the chosen slider of a list,
    // or does the page's own press
    if c == Control::Wheel
        && live.crop.is_none()
        && let Some(wp) = live.cur_wheel_page().cloned()
    {
        let list_item = live.wheel_item.filter(|_| wp.layout == crate::config::WheelLayout::List).and_then(|i| wp.items.get(i));
        let press = list_item.map(|b| b.press.clone()).unwrap_or_else(|| wp.turn.press.clone());
        fx.wheel = true;
        apply(live, press, fx);
        return;
    }
    if let Action::HoldKey { key } = &action {
        // held for as long as the button is held. The console may report "down" twice
        // without an "up" between: the Mac counts holders, so a second "down" would
        // need a second "up" that never comes, and the key would stay down. The key first
        // held stays the one remembered: after a change of profile the same button may hold
        // another key, and replacing it would let go a key never held and keep the first down.
        if let std::collections::hash_map::Entry::Vacant(e) = live.holding.entry(c) {
            e.insert(key.clone());
            fx.push_hold((key.clone(), true));
        }
        return;
    }
    if let Action::MacFn { page, to } = action {
        // (the same for Fn: one "down" per button)
        if live.fn_held_by == Some(c) || live.mac_fn_by == Some(c) {
            return;
        }
        // held for as long as the button is held
        if to.mac() {
            live.mac_fn_by = Some(c);
            live.fn_down_at = Some(now);
            live.fn_combined = false;
            fx.push_mac_fn(true);
        }
        if to.console() {
            live.fn_held_by = Some(c);
            // its page meanwhile (the Fn page), else knobs with an Fn action show it
            if let Some(page) = page {
                live.start_peek(c, page);
            }
        }
        fx.all = true;
        return;
    }
    // a page for as long as a round or square button is held
    if let Action::HoldPage { page } = action {
        if matches!(c, Control::Round(_) | Control::Square(_)) {
            fx.all |= live.start_peek(c, page);
        }
        return;
    }
    apply(live, action, fx);
}

/// A button, knob or the wheel was let go.
pub(super) fn released(live: &mut Live, c: Control, now: Instant, fx: &mut Fx) {
    live.pressed.remove(&c);
    if live.keyboard_held == Some(c) {
        live.keyboard_held = None;
        fx.all = true;
    }
    if let Some(key) = live.holding.remove(&c) {
        fx.push_hold((key, false));
    }
    if live.fn_action_by == Some(c) {
        live.fn_action_by = None;
        // Fn still held: give it back to the Mac
        if live.mac_fn_by.is_some() {
            fx.push_mac_fn(true);
        }
    }
    // a page shown while this button was held: the one before comes back
    fx.all |= live.end_peek(c);
    if live.fn_held_by == Some(c) {
        live.fn_held_by = None;
        // (and their own action again once it is let go)
        fx.all = true;
    }
    if live.mac_fn_by == Some(c) {
        live.mac_fn_by = None;
        fx.push_mac_fn(false);
        fx.all = true;
        // a short press on its own, like tapping the Globe/Fn key
        let short = live.fn_down_at.take().is_some_and(|t| now.duration_since(t) < FN_TAP);
        if short && !live.fn_combined {
            fx.ops.push(Op::FnTap);
        }
    }
    if let Control::Knob(i) = c {
        fx.strips[(i >= 3) as usize] = true;
    }
}

/// A knob or the wheel was turned.
pub(super) fn turned(live: &mut Live, c: Control, delta: i8, now: Instant, fx: &mut Fx) {
    live.used(c);
    if live.fn_held_by.is_some() || live.mac_fn_by.is_some() {
        live.fn_combined = true;
    }
    if c == Control::Wheel
        && let Some(t) = live.wheel_touch.as_mut()
    {
        t.3 = true;
    }
    let b = live.knob_binding(c);
    let idx = match c {
        Control::Wheel => 6,
        Control::Knob(i) => i as usize,
        _ => return,
    };
    live.knob_rot[idx] += delta as f32;
    live.flash.insert(c, now);
    // Faster turns take bigger steps, as the original's 0.05 / 0.1 degree.
    let tool_wheel = live.crop.as_ref().filter(|_| c == Control::Wheel).and_then(|m| wheel_half(&m.tool, m.half, delta > 0, delta.unsigned_abs() >= 2));
    if let Some(action) = tool_wheel {
        for _ in 0..delta.unsigned_abs().min(10) {
            fx.push_run(action.clone());
        }
        fx.wheel = true;
        return;
    }
    // on a wheel page: the chosen slider or area, else the page's own turn
    let b = match live.cur_wheel_page().filter(|_| c == Control::Wheel && live.crop.is_none()) {
        Some(wp) => live.wheel_item.and_then(|i| wp.items.get(i)).filter(|it| it.left != Action::None || it.right != Action::None).unwrap_or(&wp.turn).clone(),
        None => b,
    };
    let action = if delta > 0 { b.right.clone() } else { b.left.clone() };
    // a knob with Fn held: its own Fn turn (the Mac must not see Fn with it)
    let fn_turn = if delta > 0 { b.fn_right.clone() } else { b.fn_left.clone() };
    if matches!(c, Control::Knob(_)) && live.fn_held_by.is_some() && !live.peeking_with_fn() && fn_turn != Action::None {
        let mac = live.mac_fn_by.is_some();
        if mac {
            fx.push_mac_fn(false);
        }
        for _ in 0..delta.unsigned_abs().min(10) {
            apply(live, fn_turn.clone(), fx);
        }
        if mac {
            fx.push_mac_fn(true);
        }
        if let Control::Knob(i) = c {
            fx.strips[(i >= 3) as usize] = true;
        }
        return;
    }
    let once = matches!(action, Action::NextPage | Action::PrevPage);
    let times = if once { 1 } else { delta.unsigned_abs().min(10) };
    if !matches!(action, Action::Brightness { .. }) && live.wheel_page.is_none() {
        let label = if b.label.is_empty() { c.name() } else { b.label.clone() };
        live.wheel_note = (label, action.describe());
        live.wheel_icon = (b.icon.clone(), b.icon_tint);
    }
    // on the Fn page: what the knob does there, without the Mac seeing Fn
    let fn_page = live.peeking_with_fn() && live.mac_fn_by.is_some();
    if fn_page {
        fx.push_mac_fn(false);
    }
    for _ in 0..times {
        apply(live, action.clone(), fx);
    }
    if fn_page {
        fx.push_mac_fn(true);
    }
    fx.wheel = true;
}

/// A finger on the main screen (touch keys and strips).
pub(super) fn touched(live: &mut Live, x: u16, y: u16, id: u8, ended: bool, now: Instant, fx: &mut Fx) {
    if ended {
        if let Some((sx, sy, profile, page)) = live.touches.remove(&id) {
            let dx = x as f32 - sx as f32;
            let dy = y as f32 - sy as f32;
            if profile != live.profile || page != live.page {
                live.touch_began.remove(&id);
                return;
            }
            if dx.abs().max(dy.abs()) >= 30.0 {
                fx.all |= live.swipe(dx, dy);
            } else if (60..420).contains(&sx) && sy < 270 {
                // a key under a block is part of the block
                let k = live.cur_page().key_owners()[(sy / 90) as usize * 4 + ((sx - 60) / 90) as usize];
                live.flash.insert(Control::Key(k as u8), now);
                live.used(Control::Key(k as u8));
                fx.keys.insert(k);
                // on the Fn page: the key does what it does there, without the Mac seeing Fn
                if live.peeking_with_fn() {
                    live.fn_combined = true;
                }
                let fn_page = live.peeking_with_fn() && live.mac_fn_by.is_some();
                if fn_page {
                    fx.push_mac_fn(false);
                }
                let a = live.press_key(k);
                let held = live.touch_began.get(&id).map(|b| now.saturating_duration_since(*b));
                live.log_tap(k, &a, held, id, now);
                fx.buzz |= a != Action::None;
                if a == Action::Timer {
                    // (the stopwatch of this key: a tap or a hold, see `Stopwatch::press`)
                    live.press_timer(k, held.unwrap_or_default(), now);
                } else {
                    apply(live, a, fx);
                }
                if fn_page {
                    fx.push_mac_fn(true);
                }
            }
        }
        live.touch_began.remove(&id);
    } else if x < 480 && y < 270 {
        live.touches.entry(id).or_insert((x, y, live.profile, live.page));
        live.touch_began.entry(id).or_insert(now);
    }
}

/// A finger on the wheel screen.
/// A colour wheel page: the finger slid from where it was to (x, y) on the wheel's screen.
/// The colour of Final Cut's wheel is pushed the same way, one step for every two
/// pixels. A finger that only rests or taps moves nothing, and a jump (the screen now
/// and then reports a place nobody touched) is no slide.
fn colour_slide(live: &mut Live, x: u16, y: u16, ended: bool, fx: &mut Fx) -> bool {
    let wheel = live.cur_wheel_page().filter(|w| w.layout == crate::config::WheelLayout::Colour && live.crop.is_none()).map(|w| w.colour_wheel.min(3) as usize);
    let (Some(wheel), false) = (wheel, ended) else {
        live.wheel_slide = None;
        return false;
    };
    let Some((from_x, from_y)) = live.wheel_slide.replace((x, y)) else { return false };
    let (dx, dy) = (i32::from(x) - i32::from(from_x), i32::from(y) - i32::from(from_y));
    if dx.abs().max(dy.abs()) > SLIDE_JUMP {
        return false;
    }
    let (right, up) = (dx / 2, -dy / 2);
    // (what is left of an odd pixel is kept for the next move)
    live.wheel_slide = Some(((i32::from(x) - dx % 2) as u16, (i32::from(y) - dy % 2) as u16));
    let name = ["global", "shadows", "midtones", "highlights"][wheel];
    for (steps, way) in [(right, "x"), (up, "y")] {
        if steps != 0 {
            apply(live, Action::FinalCut { control: format!("{name}_push_{way}"), step: steps }, fx);
        }
    }
    right != 0 || up != 0
}

/// How far a finger slides up or down over a list on the wheel's screen for the next
/// slider (the screen is 240 pixels high: a slide over it goes through about eight).
const LIST_NOTCH: i32 = 28;

/// A list page: a finger sliding up or down goes through the sliders, one per notch, as
/// with a scroll wheel (up brings the next one, as if the list moves with the finger).
/// It stops at the first and the last. A jump of the finger is no slide.
fn list_slide(live: &mut Live, y: u16, ended: bool, fx: &mut Fx) -> bool {
    let n = live.cur_wheel_page().filter(|w| w.layout == crate::config::WheelLayout::List && live.crop.is_none()).map(|w| w.items.len());
    let (Some(n), false) = (n.filter(|n| *n > 1), ended) else {
        live.list_slide = None;
        return false;
    };
    let y = i32::from(y);
    let (anchor, last) = live.list_slide.unwrap_or((y, y));
    // (a jump: start again from here)
    let anchor = if (y - last).abs() > SLIDE_JUMP { y } else { anchor };
    let notches = (anchor - y) / LIST_NOTCH;
    live.list_slide = Some((anchor - notches * LIST_NOTCH, y));
    if notches == 0 {
        return false;
    }
    let i = live.wheel_item.unwrap_or(0) as i32;
    let to = (i + notches).clamp(0, n as i32 - 1);
    if to != i + notches {
        // past the end the finger moves nothing: back again moves at once
        live.list_slide = Some((y, y));
    }
    let to = to as usize;
    if Some(to) != live.wheel_item {
        live.wheel_item = Some(to);
        fx.wheel = true;
        fx.buzz = true;
    }
    true
}

/// How far a finger goes sideways over the wheel's screen (240 pixels wide) for a swipe.
/// Measured on 14 Dec (`--probe`, the owner swiping as usual): a swipe goes 70 to 94
/// points from the first report to the last; a quick flick only 51 (43 ms, two
/// reports, seen with "Advanced view"). A tap stays within `TAP_STILL`.
const WHEEL_SWIPE: i32 = 40;

/// Which way a finger that went from (sx, sy) to (x, y) swiped, if it did: far
/// sideways, further than twice as far up or down. To the left is the next page, as
/// on the keys.
fn sideways(sx: u16, sy: u16, x: u16, y: u16) -> Option<isize> {
    let (dx, dy) = (i32::from(x) - i32::from(sx), i32::from(y) - i32::from(sy));
    (dx.abs() >= WHEEL_SWIPE && dx.abs() > 2 * dy.abs()).then_some(if dx < 0 { 1 } else { -1 })
}

/// The furthest a finger gets between two reports of the wheel's screen, in pixels.
const SLIDE_JUMP: i32 = 60;

pub(super) fn wheel_touched(live: &mut Live, x: u16, y: u16, ended: bool, now: Instant, fx: &mut Fx) {
    match second_finger(live, x, y, ended, now) {
        Fingers::One => {}
        Fingers::Two | Fingers::Ghost => return,
        Fingers::TwoTapped => {
            if live.swipe_at.is_some_and(|at| now.duration_since(at) < AFTER_SWIPE) {
                if live.trace {
                    live.logs.push(t!("Wheel screen: tap with two fingers right after a swipe, left out").to_string());
                }
                return;
            }
            if live.trace {
                live.logs.push(t!("Wheel screen: tap with two fingers").to_string());
            }
            // what the wheel page does with a tap of two fingers (by default: back to
            // the page's own wheel)
            if let Some(a) = live.cur_wheel_page().map(|w| w.two_fingers.clone()).filter(|a| *a != Action::None) {
                fx.buzz = true;
                fx.wheel = true;
                apply(live, a, fx);
            }
            return;
        }
    }
    // The rest of a touch that swiped to another screen does nothing there: the finger
    // still moving would slide through the new page's list or push its colour wheel.
    // (A touch whose end never came, older than 2 s, makes way, as below.)
    if live.swiped && live.wheel_touch.is_some_and(|(_, _, at, _)| now.duration_since(at) <= Duration::from_secs(2)) {
        if ended {
            if live.trace {
                live.logs.push(t!("Wheel screen: finger lifted at {x},{y} after its swipe", x = x, y = y));
            }
            live.wheel_touch = None;
            live.wheel_last = None;
            live.swiped = false;
            live.slid = false;
        }
        return;
    }
    live.swiped = false;
    // a slide over a colour wheel is no tap (as a turn of the wheel is none)
    if colour_slide(live, x, y, ended, fx)
        && let Some(touch) = live.wheel_touch.as_mut()
    {
        touch.3 = true;
        live.slid = true;
    }
    // a slide through a list is no tap either
    if list_slide(live, y, ended, fx)
        && let Some(touch) = live.wheel_touch.as_mut()
    {
        touch.3 = true;
        live.slid = true;
    }
    // A tap counts when the finger lifts after a short touch without turning:
    // a finger resting on the screen while turning the wheel is no tap.
    let mut swiped = None;
    let tap = if ended {
        let touch = live.wheel_touch.take();
        // (a swipe the moving finger did not make yet: its only far report was its last,
        // without the wheel being turned)
        if let Some((sx, sy, _, false)) = touch {
            swiped = sideways(sx, sy, x, y);
        }
        // with "Advanced view": every touch of the wheel screen in the log, to find touches nobody made
        // The console's wheel screen now and then reports a "touch" of about 10 ms
        // at the same spot near its edge while nobody touches it: a real tap is longer.
        let ghost = touch.is_some_and(|(sx, sy, at, _)| {
            let held = now.duration_since(at);
            is_ghost(sx, sy, x, y, held, live.ghost_rim) || (on_rim(sx, sy, live.ghost_rim) && live.ghost_spot_near(sx, sy, x, y, held, now))
        });
        if ghost && let Some((sx, sy, _, _)) = touch {
            live.remember_ghost(sx, sy, now);
        }
        if live.trace
            && let Some((sx, sy, at, turned)) = touch
        {
            live.logs.push(t!(
                "Wheel screen touched: {sx},{sy} → {x},{y}, {p0} ms{p1}{p2}",
                sx = sx,
                sy = sy,
                x = x,
                y = y,
                p0 = now.duration_since(at).as_millis(),
                p1 = if turned { t!(", while turning") } else { "" },
                p2 = if ghost { t!(" (ghost tap, ignored)") } else { "" }
            ));
        }
        if ghost {
            swiped = None;
        }
        // A touch that lifted without being a tap, a swipe or a slide: say why, so a tap
        // that "did nothing" can be told apart (also without "Advanced view").
        if !live.trace
            && swiped.is_none()
            && let Some((sx, sy, at, turned)) = touch
        {
            let held = now.duration_since(at);
            let why = if ghost {
                Some(t!("too short or on the rim, taken for one the console made up"))
            } else if turned && !live.slid {
                Some(t!("the wheel turned meanwhile"))
            } else if held >= WHEEL_TAP {
                Some(t!("held too long"))
            } else {
                None
            };
            if let Some(why) = why {
                live.logs.push(t!("Wheel screen touch not taken as a tap ({why}): {sx},{sy}, {p0} ms", why = why, sx = sx, sy = sy, p0 = held.as_millis()));
            }
        }
        live.slid = false;
        // (a touch that began just after a swipe is the swiping finger reported anew,
        // not a tap on the new screen: see AFTER_SWIPE)
        let after_swipe = touch.is_some_and(|(_, _, at, _)| live.swipe_at.is_some_and(|s| at.saturating_duration_since(s) < AFTER_SWIPE));
        if after_swipe && live.trace {
            live.logs.push(t!("Wheel screen: touch right after a swipe, no tap").to_string());
        }
        touch
            .filter(|(sx, sy, at, turned)| {
                swiped.is_none() && !turned && !ghost && !after_swipe && !moved((*sx, *sy), (x, y)) && now.duration_since(*at) < WHEEL_TAP
            })
            .map(|(x, y, _, _)| (x, y))
    } else {
        // a touch whose end never came (older than 2 s) makes way for this one
        if live.wheel_touch.is_some_and(|(_, _, at, _)| now.duration_since(at) > Duration::from_secs(2)) {
            live.wheel_touch = None;
        }
        let touch = live.wheel_touch.get_or_insert((x, y, now, false));
        // A swipe counts as soon as the finger went far enough, not when it lifts: it
        // answers at once, and a second contact the console reports near the end (seen on
        // 14 Dec: low left, while the finger was still down) can no longer undo it. The
        // touch is then used up: no tap and no second swipe when it lifts.
        if let (sx, sy, _, false) = *touch
            && let Some(way) = sideways(sx, sy, x, y)
        {
            touch.3 = true;
            live.slid = true;
            swiped = Some(way);
        }
        None
    };
    // A swipe sideways over the wheel's screen goes to the next or previous screen of
    // its row (see `config::wheel_row`). Not on a colour wheel, where a slide pushes the
    // colour, and not while cropping.
    // A page opened from another wheel page (by tapping its area) and in no group:
    // a swipe either way goes back to that page.
    let back = live.wheel_back.filter(|_| live.cur_wheel_page().is_some_and(|p| p.group.is_empty())).map(Some);
    let to = swiped.filter(|_| live.crop.is_none()).and_then(|delta| back.or_else(|| crate::config::wheel_step(live.prof(), live.wheel_page, delta)));
    if live.trace
        && let Some(delta) = swiped
    {
        let way = if delta > 0 { t!("left") } else { t!("right") };
        let line = match to {
            Some(Some(i)) => t!("Wheel screen: swipe {way}, to wheel page {p0}", way = way, p0 = i + 1),
            Some(None) => t!("Wheel screen: swipe {way}, to the plain wheel", way = way),
            None => t!("Wheel screen: swipe {way}, no screen further that way", way = way),
        };
        live.logs.push(line);
    }
    if let Some(to) = to {
        live.show_wheel_page(to);
        // (the finger still down: the rest of its touch does nothing, see above)
        live.swiped = !ended && live.wheel_touch.is_some();
        live.swipe_at = Some(now);
        fx.wheel = true;
        fx.buzz = true;
        return;
    }
    // a page set to "tap: next page" goes on to the next wheel page
    // (through the wheel pages of the row a swipe goes through, round at its end; not to
    // the plain wheel, where a tap could not go on; outside a row, round all the pages)
    let next = tap.and(live.wheel_page).filter(|_| live.crop.is_none() && live.cur_wheel_page().is_some_and(|w| w.tap_next));
    if let Some(i) = next {
        let pages: Vec<usize> = crate::config::wheel_row(live.prof(), Some(i)).into_iter().flatten().collect();
        let to = match pages.iter().position(|p| *p == i).filter(|_| pages.len() > 1) {
            Some(at) => pages.get((at + 1) % pages.len()).copied(),
            None => Some((i + 1) % live.prof().wheel_pages.len()),
        };
        live.show_wheel_page(to);
        fx.wheel = true;
        fx.buzz = true;
    } else if let Some((x, y)) = tap
        && live.crop.is_none()
        && let Some(wp) = live.cur_wheel_page().cloned()
    {
        let zone = wp.layout.zone_at(x, y);
        // only a tap that does something gives a buzz
        let mut did = false;
        if wp.layout == crate::config::WheelLayout::List {
            let n = wp.items.len();
            if n > 1 {
                let i = live.wheel_item.unwrap_or(0);
                live.wheel_item = Some(if zone == 0 { (i + n - 1) % n } else { (i + 1) % n });
                did = true;
            }
        } else if let Some(item) = wp.items.get(zone) {
            if item.left != Action::None || item.right != Action::None {
                // the first tap chooses the area for the wheel; a tap on the area that
                // is chosen already does what it has for a press (stop, play)
                if live.wheel_item == Some(zone) && item.press != Action::None {
                    apply(live, item.press.clone(), fx);
                    did = true;
                } else {
                    did = live.wheel_item != Some(zone);
                    live.wheel_item = Some(zone);
                }
            } else if item.press != Action::None {
                let from = live.wheel_page;
                apply(live, item.press.clone(), fx);
                // another wheel page opened from this one: a swipe leads back
                if matches!(item.press, Action::GotoWheelPage { .. }) && live.wheel_page != from {
                    live.wheel_back = from;
                }
                did = true;
            }
        }
        if did {
            fx.wheel = true;
            fx.buzz = true;
            live.logs.push(t!("Buzz: tap on the wheel screen ({p0})", p0 = wp.name));
        }
    }
    if let Some((_, y)) = tap {
        live.flash.insert(Control::Wheel, now);
        if let Some(cw) = live.crop.as_mut().filter(|m| wheel_titles(&m.tool).is_some()) {
            let half = usize::from(y >= 120);
            if cw.half != half {
                cw.half = half;
                fx.wheel = true;
                fx.buzz = true;
            }
        }
    }
}
