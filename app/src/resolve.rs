//! DaVinci Resolve's colour controls: which control, and where its number is.
//!
//! Resolve has no key for "contrast up" and its scripting only takes calls from outside
//! in the paid version. But its Color page shows macOS where every number of the
//! primaries stands (temperature, contrast, lift, gamma, gain…), and dragging sideways
//! over such a number changes it, as with the mouse. A dial does that drag
//! (`resolve_mac`). The numbers are told by their order, not by their names, which are
//! translated.

use crate::finalcut::Node;

/// The controls a dial can turn, in the order Resolve shows their numbers in "Primaries
/// - Color Wheels": (the control, its name).
pub const CONTROLS: &[(&str, &str)] = &[
    ("temp", "Temp"),
    ("tint", "Tint"),
    ("contrast", "Contrast"),
    ("pivot", "Pivot"),
    ("mid_detail", "Mid/Detail"),
    ("lift_y", "Lift: brightness"),
    ("lift_r", "Lift: red"),
    ("lift_g", "Lift: green"),
    ("lift_b", "Lift: blue"),
    ("gamma_y", "Gamma: brightness"),
    ("gamma_r", "Gamma: red"),
    ("gamma_g", "Gamma: green"),
    ("gamma_b", "Gamma: blue"),
    ("gain_y", "Gain: brightness"),
    ("gain_r", "Gain: red"),
    ("gain_g", "Gain: green"),
    ("gain_b", "Gain: blue"),
    ("offset_r", "Offset: red"),
    ("offset_g", "Offset: green"),
    ("offset_b", "Offset: blue"),
    ("color_boost", "Color Boost"),
    ("shadows", "Shadows"),
    ("highlights", "Highlights"),
    ("saturation", "Saturation"),
    ("hue", "Hue"),
    ("lum_mix", "Lum Mix"),
];

/// The most steps one turn makes, as for the other controls.
pub const MAX_STEP: i32 = 100;

/// How far the pointer is dragged over a number for one step of a dial, in points.
/// Resolve's numbers do not all move as fast under the mouse: measured with Resolve
/// 21, lift and gamma change by 0.0008 a point, gain by 0.002, temperature by 10. A
/// step of a dial is about a hundredth for the wheels and 10 for the temperature.
pub fn points_per_step(control: usize) -> f64 {
    match CONTROLS.get(control).map(|(c, _)| *c) {
        Some("temp") => 1.0,
        Some(c) if c.starts_with("lift_") || c.starts_with("gamma_") => 8.0,
        Some(c) if c.starts_with("gain_") => 5.0,
        _ => 2.0,
    }
}

/// Numbers whose tops are within this many points of each other stand in one row.
const ROW: f64 = 12.0;

/// The most parts of Resolve's window looked at, and how deep.
const MAX_NODES: usize = 3000;
const MAX_DEPTH: usize = 30;

/// Which of the numbers a control is (see `CONTROLS`). None for a name that is not one.
pub fn index(control: &str) -> Option<usize> {
    CONTROLS.iter().position(|(c, _)| *c == control)
}

/// How far to drag for a turn of `step` steps of a control, in points (to the right
/// is up).
pub fn drag_for(control: usize, step: i32) -> f64 {
    f64::from(step.clamp(-MAX_STEP, MAX_STEP)) * points_per_step(control)
}

/// A place on the screen (from the left, from the top).
type Point = (f64, f64);

/// What the Color page shows of the primaries: the numbers in Resolve's order, and for
/// each where its name stands on the screen (a double click there puts it back).
pub struct Primaries<N> {
    pub numbers: Vec<N>,
    pub names: Vec<Option<(f64, f64)>>,
}

/// The primaries: the one group of the window that has exactly as many texts that are
/// a number as there are controls. With the colour bars or the log wheels showing, or
/// on another page, there is no such group.
pub fn find_primaries<N: Node>(root: N) -> Option<Primaries<N>> {
    fn walk<N: Node>(node: N, depth: usize, seen: &mut usize) -> Option<Primaries<N>> {
        *seen += 1;
        if depth > MAX_DEPTH || *seen > MAX_NODES {
            return None;
        }
        let role = node.role();
        // (the menus are most of what Resolve shows, and hold none of this)
        if role == "AXMenuBar" || role == "AXMenu" {
            return None;
        }
        let mut children = node.children();
        children.truncate(500);
        if role == "AXGroup" {
            let is_number = |c: &N| c.role() == "AXStaticText" && c.text().is_some_and(|t| t.len() <= 20 && crate::finalcut::number(&t).is_some());
            let is_name = |c: &N| c.role() == "AXStaticText" && c.text().is_some_and(|t| !t.trim().is_empty() && crate::finalcut::number(&t).is_none());
            let (mut numbers, mut names, mut name) = (Vec::new(), Vec::new(), None);
            for (i, child) in children.iter().enumerate() {
                if is_name(child) {
                    name = child.position();
                } else if is_number(child) {
                    numbers.push(i);
                    names.push(name);
                }
            }
            if numbers.len() == CONTROLS.len() {
                // In the order they stand on the screen, row by row from the left: the
                // order Resolve lists them in is another one (a wheel's four numbers
                // come brightness, blue, green, red), and may change.
                let mut placed: Vec<(usize, Point, Option<Point>)> = Vec::new();
                for (i, name) in numbers.into_iter().zip(names) {
                    placed.push((i, children.get(i)?.position().filter(|(x, y)| x.is_finite() && y.is_finite())?, name));
                }
                placed.sort_by(|a, b| {
                    let (row_a, row_b) = ((a.1.1 / ROW).round(), (b.1.1 / ROW).round());
                    row_a.total_cmp(&row_b).then(a.1.0.total_cmp(&b.1.0))
                });
                let mut parts: Vec<Option<N>> = children.into_iter().map(Some).collect();
                let numbers: Vec<N> = placed.iter().filter_map(|(i, _, _)| parts.get_mut(*i).and_then(Option::take)).collect();
                let names = placed.into_iter().map(|(_, _, name)| name).collect();
                return (numbers.len() == CONTROLS.len()).then_some(Primaries { numbers, names });
            }
        }
        children.into_iter().find_map(|c| walk(c, depth + 1, seen))
    }
    walk(root, 0, &mut 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone)]
    struct Fake(&'static str, String, Vec<Fake>);

    impl Node for Fake {
        fn role(&self) -> String {
            self.0.to_string()
        }
        fn children(&self) -> Vec<Fake> {
            self.2.clone()
        }
        fn text(&self) -> Option<String> {
            (!self.1.is_empty()).then(|| self.1.clone())
        }
        /// A number "k.5" stands in row k / 5, the higher k the further left: the
        /// other way round than the order of the list. A name stands where its length says.
        fn position(&self) -> Option<(f64, f64)> {
            match self.1.strip_suffix(".5").and_then(|k| k.parse::<f64>().ok()) {
                Some(k) => Some((1000.0 - k * 10.0, (k / 5.0).floor() * 100.0 + (k % 2.0))),
                None => Some((self.1.len() as f64, 7.0)),
            }
        }
    }

    fn text(value: &str) -> Fake {
        Fake("AXStaticText", value.into(), Vec::new())
    }

    /// A group as Resolve has it: names, numbers and other parts mixed.
    fn primaries(numbers: usize) -> Fake {
        let mut parts = vec![Fake("AXButton", String::new(), Vec::new()), text("Temp")];
        for i in 0..numbers {
            parts.push(text(&format!("{i}.5")));
            parts.push(text(""));
            if i % 4 == 0 {
                parts.push(text("Lift"));
            }
        }
        Fake("AXGroup", String::new(), parts)
    }

    #[test]
    fn the_numbers_of_the_primaries_are_found_in_their_order_whatever_they_are_called() {
        let window = Fake(
            "AXWindow",
            String::new(),
            vec![Fake("AXGroup", String::new(), vec![text("1.0"), text("2.0")]), Fake("AXSplitGroup", String::new(), vec![primaries(CONTROLS.len())])],
        );
        let found = find_primaries(window).unwrap();
        assert_eq!((found.numbers.len(), found.names.len()), (CONTROLS.len(), CONTROLS.len()));
        // every control is one of them, and they are the numbers, first to last
        // by where they stand, not by their place in the list: the first row holds the
        // first five of the list, the leftmost of them is the fifth
        let texts: Vec<&str> = found.numbers.iter().map(|n| n.1.as_str()).collect();
        assert_eq!(texts[..5], ["4.5", "3.5", "2.5", "1.5", "0.5"]);
        assert_eq!(texts[5], "9.5");
        assert!(CONTROLS.iter().all(|(c, _)| index(c).is_some_and(|i| i < found.numbers.len())));
        assert_eq!(index("nothing"), None);
        // each number keeps the name that stood before it in the list: "Temp" for the
        // very first of the list (now fifth), "Lift" for the ones after it
        assert_eq!(found.names[4], Some(("Temp".len() as f64, 7.0)));
        assert_eq!(found.names[3], Some(("Lift".len() as f64, 7.0)));
    }

    #[test]
    fn another_view_of_the_colour_page_or_a_strange_window_gives_none() {
        // one number more or fewer (the colour bars, the log wheels), a menu, nothing
        for other in [primaries(CONTROLS.len() - 1), primaries(CONTROLS.len() + 1), Fake("AXMenuBar", String::new(), vec![primaries(CONTROLS.len())])] {
            assert!(find_primaries(Fake("AXWindow", String::new(), vec![other])).is_none());
        }
        assert!(find_primaries(text("1.0")).is_none());
        // a window without an end is given up on
        struct Endless;
        impl Node for Endless {
            fn role(&self) -> String {
                "AXGroup".into()
            }
            fn children(&self) -> Vec<Endless> {
                vec![Endless, Endless]
            }
        }
        assert!(find_primaries(Endless).is_none());
    }

    #[test]
    fn a_turn_drags_to_the_right_for_up_and_never_further_than_the_most() {
        for control in 0..CONTROLS.len() + 3 {
            assert!(drag_for(control, 1) > 0.0 && drag_for(control, -1) < 0.0 && drag_for(control, 0) == 0.0);
            assert_eq!(drag_for(control, 3), 3.0 * drag_for(control, 1));
            assert_eq!(drag_for(control, i32::MAX), drag_for(control, MAX_STEP));
            assert_eq!(drag_for(control, i32::MIN), drag_for(control, -MAX_STEP));
        }
        // the slow numbers get a longer drag for a step than the fast one
        assert!(drag_for(index("lift_y").unwrap(), 1) > drag_for(index("contrast").unwrap(), 1));
        assert!(drag_for(index("contrast").unwrap(), 1) > drag_for(index("temp").unwrap(), 1));
    }
}
