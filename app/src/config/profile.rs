//! What a page and a profile can do: blocks of keys, the pages of knobs and the wheel, links between pages, and the profiles CTnext starts with.

use super::*;

/// The touch keys: 4 across, 3 down.
pub const KEY_COLUMNS: usize = 4;
pub const KEY_ROWS: usize = 3;

impl Page {
    /// The colour of the page (its first key's): for keys "in the page's colour".
    pub fn color(&self) -> [u8; 3] {
        self.keys.first().map(|k| k.color).unwrap_or([150, 90, 255])
    }

    /// The colour a key is drawn in.
    pub fn key_color(&self, k: &KeyBinding) -> [u8; 3] {
        if k.page_color { self.color() } else { k.color }
    }

    /// Per touch key: the key whose block it belongs to (itself when it is not covered).
    /// A block reaches right and down; where two would overlap, the first key wins.
    pub fn key_owners(&self) -> [usize; 12] {
        let mut owner: [usize; 12] = std::array::from_fn(|i| i);
        for k in 0..self.keys.len().min(12) {
            if owner[k] != k {
                continue;
            }
            let (w, h) = self.block_size(k);
            let (col, row) = (k % KEY_COLUMNS, k / KEY_COLUMNS);
            for r in row..row + h {
                for c in col..col + w {
                    let i = r * KEY_COLUMNS + c;
                    if i != k && owner[i] == i {
                        owner[i] = k;
                    }
                }
            }
        }
        owner
    }

    /// The keys in use that key `k` would hide if its block became `w` × `h`: shown now,
    /// under the block then (they stay in the settings, out of sight).
    pub fn hidden_by_block(&self, k: usize, w: u8, h: u8) -> Vec<usize> {
        let before = self.key_owners();
        let mut after = self.clone();
        let Some(key) = after.keys.get_mut(k) else { return Vec::new() };
        key.block.w = w;
        key.block.h = h;
        let after = after.key_owners();
        (0..12).filter(|&i| i != k && after[i] == k && before[i] == i && self.keys.get(i).is_some_and(|x| !x.is_empty())).collect()
    }

    /// The keys a block at `k` covers across and down (within the screen).
    pub fn block_size(&self, k: usize) -> (usize, usize) {
        let Some(b) = self.keys.get(k).map(|x| x.block) else { return (1, 1) };
        let (col, row) = (k % KEY_COLUMNS, k / KEY_COLUMNS);
        ((b.w.max(1) as usize).min(KEY_COLUMNS - col), (b.h.max(1) as usize).min(KEY_ROWS.saturating_sub(row).max(1)))
    }

    /// Exactly 12 keys and 6 knobs, as the console has.
    pub fn normalise(&mut self) {
        self.keys.resize_with(12, KeyBinding::default);
        self.knobs.resize_with(6, KnobBinding::default);
        self.keys.iter_mut().for_each(KeyBinding::normalise_states);
    }

    pub fn for_each_top(&mut self, place: &str, f: &mut Visit) {
        for (i, k) in self.keys.iter_mut().enumerate() {
            k.for_each_top(&t!("{place}key {p0}", place = place, p0 = i + 1), f);
        }
        for (i, k) in self.knobs.iter_mut().enumerate() {
            k.for_each_top(&t!("{place}knob {p0}", place = place, p0 = i + 1), f);
        }
    }

    pub fn empty(name: &str, color: [u8; 3]) -> Page {
        Page {
            name: name.into(),
            keys: (0..12).map(|_| key("", color, Action::None)).collect(),
            knobs: (0..6).map(|_| KnobBinding::default()).collect(),
            plugins: BTreeMap::new(),
            group: String::new(),
        }
    }
}

/// The page `delta` pages on from `current` among the pages of its group (see
/// `Page::group`), in the order of the list: `around` goes on at the other end, without
/// it the first and the last page are where it stops.
pub fn page_step(pages: &[Page], current: usize, delta: isize, around: bool) -> usize {
    step_in_group(&pages.iter().map(|p| p.group.as_str()).collect::<Vec<_>>(), current, delta, around)
}

/// The wheel's screens a swipe over the wheel's screen goes through from `current`
/// (None: the plain wheel), in order:
/// - a page of a group (an original profile's workspace): the pages of that group;
/// - in a profile whose wheel pages were made in CTnext itself: the plain wheel and then
///   every page without a group, as swiping goes through the key pages;
/// - otherwise none. The pages an import brought without a group (see
///   `Profile::wheel_pages_added`; Lightroom has some fifty) are reached through the
///   original's own buttons and selector pages: a row of all of them would be a maze.
pub fn wheel_row(profile: &Profile, current: Option<usize>) -> Vec<Option<usize>> {
    let pages = &profile.wheel_pages;
    let group = match current {
        Some(i) => match pages.get(i) {
            Some(p) => p.group.as_str(),
            None => return Vec::new(),
        },
        None => "",
    };
    if group.is_empty() && profile.wheel_pages_added {
        return Vec::new();
    }
    let plain = group.is_empty().then_some(None);
    plain.into_iter().chain(pages.iter().enumerate().filter(|(_, p)| p.group == group).map(|(i, _)| Some(i))).collect()
}

/// The screen a swipe over the wheel's screen goes to from `current` (None: the plain
/// wheel): the next or previous one of its `wheel_row`, stopping at its ends. None when
/// there is no other.
pub fn wheel_step(profile: &Profile, current: Option<usize>, delta: isize) -> Option<Option<usize>> {
    let row = wheel_row(profile, current);
    let at = row.iter().position(|s| *s == current)? as isize;
    let to = (at + delta).clamp(0, row.len() as isize - 1);
    if to == at { None } else { row.get(to as usize).copied() }
}

/// `page_step` for anything that has groups: `groups` is the group of each, in order.
fn step_in_group(groups: &[&str], current: usize, delta: isize, around: bool) -> usize {
    let Some(group) = groups.get(current) else { return current.min(groups.len().saturating_sub(1)) };
    let members: Vec<usize> = groups.iter().enumerate().filter(|(_, g)| *g == group).map(|(i, _)| i).collect();
    let (at, count) = (members.iter().position(|i| *i == current).unwrap_or(0) as isize, members.len() as isize);
    let to = if around { (at + delta).rem_euclid(count) } else { (at + delta).clamp(0, count - 1) };
    members.get(to as usize).copied().unwrap_or(current)
}

impl Profile {
    /// Does any control of this profile use plug-in `id`?
    pub fn uses_plugin(&self, id: &str) -> bool {
        self.any_plugin(&mut |p| p == id)
    }

    /// The plug-ins this profile's controls use (also ones not installed now).
    pub fn plugins_used(&self) -> std::collections::BTreeSet<String> {
        let mut out = std::collections::BTreeSet::new();
        self.any_plugin(&mut |p| {
            if !p.is_empty() {
                out.insert(p.to_string());
            }
            false
        });
        out
    }

    /// Does `is` say yes to the plug-in of any control (also inside "Meerdere acties")?
    fn any_plugin(&self, is: &mut dyn FnMut(&str) -> bool) -> bool {
        fn has(a: &Action, is: &mut dyn FnMut(&str) -> bool) -> bool {
            match a {
                Action::Plugin { plugin, .. } => is(plugin),
                Action::Sequence { steps } => steps.iter().any(|s| has(s, is)),
                _ => false,
            }
        }
        fn key(k: &KeyBinding, is: &mut dyn FnMut(&str) -> bool) -> bool {
            has(&k.action, is) || has(&k.fn_action, is) || k.other_states().any(|s| has(&s.action, is))
        }
        fn knob(k: &KnobBinding, is: &mut dyn FnMut(&str) -> bool) -> bool {
            [&k.left, &k.right, &k.press, &k.fn_left, &k.fn_right, &k.fn_press].into_iter().any(|a| has(a, is))
        }
        self.pages.iter().chain(self.knob_pages.iter()).any(|p| p.keys.iter().any(|k| key(k, is)) || p.knobs.iter().any(|k| knob(k, is)))
            || self.round.iter().any(|k| key(k, is))
            || self.square.iter().any(|k| key(k, is))
            || knob(&self.wheel, is)
            || self.wheel_pages.iter().any(|w| w.items.iter().any(|k| knob(k, is)) || knob(&w.turn, is))
    }

    /// Every action in the profile, also inside "Meerdere acties".
    /// Every action with its place (see `Visit`); `place` goes in front (e.g. the profile name).
    pub fn for_each_top(&mut self, place: &str, f: &mut Visit) {
        for (i, page) in self.pages.iter_mut().enumerate() {
            let at = t!("{place}Page {p0} ({p1}) · ", place = place, p0 = i + 1, p1 = page.name);
            page.for_each_top(&at, f);
        }
        for (i, page) in self.knob_pages.iter_mut().enumerate() {
            let at = t!("{place}Knob page {p0} ({p1}) · ", place = place, p0 = i + 1, p1 = page.name);
            page.for_each_top(&at, f);
        }
        for (i, k) in self.round.iter_mut().enumerate() {
            k.for_each_top(&t!("{place}Round button {p0}", place = place, p0 = i + 1), f);
        }
        for (i, k) in self.square.iter_mut().enumerate() {
            k.for_each_top(&t!("{place}Square button {p0}", place = place, p0 = i + 1), f);
        }
        self.wheel.for_each_top(&t!("{place}Wheel", place = place), f);
        for (i, wp) in self.wheel_pages.iter_mut().enumerate() {
            for (j, it) in wp.items.iter_mut().enumerate() {
                it.for_each_top(&t!("{place}Wheel page {p0} ({p1}) · part {p2}", place = place, p0 = i + 1, p1 = wp.name, p2 = j + 1), f);
            }
            wp.turn.for_each_top(&t!("{place}Wheel page {p0} ({p1}) · turn", place = place, p0 = i + 1, p1 = wp.name), f);
        }
    }

    pub fn for_each_action_mut(&mut self, f: &mut dyn FnMut(&mut Action)) {
        self.for_each_top("", &mut |_, a| a.walk_mut(f));
    }

    /// Why a profile from outside is too big to take in, if it is (checked before
    /// anything is filled in, so a file can't make CTnext build something huge).
    pub fn too_big(&self) -> Option<String> {
        let counts = [(t!("pages"), self.pages.len()), (t!("knob pages"), self.knob_pages.len()), (t!("wheel pages"), self.wheel_pages.len())];
        if let Some((what, n)) = counts.iter().find(|(_, n)| *n > MAX_PAGES) {
            return Some(t!("profile \"{p0}\" has {n} {what} (at most {MAX_PAGES})", p0 = self.name, n = n, what = what, MAX_PAGES = MAX_PAGES));
        }
        if self.wheel_pages.iter().any(|w| w.items.len() > MAX_WHEEL_ITEMS) {
            return Some(t!("profile \"{p0}\" has a wheel page with more than {MAX_WHEEL_ITEMS} parts", p0 = self.name, MAX_WHEEL_ITEMS = MAX_WHEEL_ITEMS));
        }
        None
    }

    /// Keys and dials of a Final Cut profile that still have the stand-in symbol of their
    /// command get the one drawn for it since (see `symbols::renew`).
    pub fn renew_symbols(&mut self) {
        let fix = |label: &str, icon: &mut String| {
            if let Some(new) = crate::symbols::renew(label, icon) {
                *icon = new;
            }
        };
        for page in self.pages.iter_mut().chain(self.knob_pages.iter_mut()) {
            page.keys.iter_mut().for_each(|k| fix(&k.label, &mut k.icon));
            page.knobs.iter_mut().for_each(|k| fix(&k.label, &mut k.icon));
        }
        self.round.iter_mut().chain(self.square.iter_mut()).for_each(|k| fix(&k.label, &mut k.icon));
        for wp in &mut self.wheel_pages {
            wp.items.iter_mut().for_each(|k| fix(&k.label, &mut k.icon));
        }
    }

    /// Pictures of earlier versions (Logitech's, Apple's) become Tabler icons.
    pub fn modernise_icons(&mut self) {
        let fix = |icon: &mut String| {
            if let Some(new) = crate::symbols::modernise(icon) {
                *icon = new;
            }
        };
        for page in self.pages.iter_mut().chain(self.knob_pages.iter_mut()) {
            page.keys.iter_mut().for_each(|k| fix(&mut k.icon));
            page.keys.iter_mut().flat_map(KeyBinding::other_states_mut).for_each(|s| fix(&mut s.icon));
            page.knobs.iter_mut().for_each(|k| fix(&mut k.icon));
        }
        self.round.iter_mut().chain(self.square.iter_mut()).for_each(|k| fix(&mut k.icon));
        fix(&mut self.wheel.icon);
        for wp in &mut self.wheel_pages {
            wp.items.iter_mut().for_each(|k| fix(&mut k.icon));
            fix(&mut wp.turn.icon);
        }
    }

    /// Links to pages that are not there do nothing; numbers stay within bounds.
    pub fn fix_links(&mut self) {
        let pages = self.pages.len();
        let knob_pages = self.knob_pages().len();
        let wheel_pages = self.wheel_pages.len();
        self.for_each_top("", &mut |_, a| a.cap_depth(0));
        self.for_each_action_mut(&mut |a| {
            let gone = match a {
                Action::GotoPage { page } | Action::HoldPage { page } => *page >= pages,
                // (the Fn button stays the Fn button, without its page)
                Action::MacFn { page, .. } => {
                    if page.is_some_and(|p| p >= pages) {
                        *page = None;
                    }
                    false
                }
                Action::GotoKnobPage { page } => *page >= knob_pages,
                Action::GotoWheelPage { page } => *page >= wheel_pages,
                _ => false,
            };
            if gone {
                *a = Action::None;
            }
            a.keep_in_bounds();
        });
        self.lightroom_page = self.lightroom_page.min(pages.saturating_sub(1));
        self.knob_defaults.retain(|p, k| *p < pages && *k < knob_pages);
        self.wheel_defaults.retain(|p, w| *p < pages && *w < wheel_pages);
        if self.wheel_default.is_some_and(|w| w >= wheel_pages) {
            self.wheel_default = None;
        }
    }

    /// Removes a wheel page; buttons that went to it do nothing now, links to
    /// later pages move along.
    pub fn remove_wheel_page(&mut self, index: usize) {
        if index >= self.wheel_pages.len() {
            return;
        }
        self.wheel_pages.remove(index);
        self.wheel_defaults =
            std::mem::take(&mut self.wheel_defaults).into_iter().filter(|(_, w)| *w != index).map(|(p, w)| (p, if w > index { w - 1 } else { w })).collect();
        self.wheel_default = match self.wheel_default {
            Some(w) if w == index => None,
            Some(w) if w > index => Some(w - 1),
            other => other,
        };
        self.for_each_action_mut(&mut |a| {
            if let Action::GotoWheelPage { page } = a {
                if *page == index {
                    *a = Action::None;
                } else if *page > index {
                    *page -= 1;
                }
            }
        });
    }

    /// Links to wheel pages (buttons and wheel areas that go to one, the page each key
    /// page starts with, the profile's default) follow `map` from old place to new.
    fn remap_wheel_pages(&mut self, map: &dyn Fn(usize) -> usize) {
        self.wheel_defaults = std::mem::take(&mut self.wheel_defaults).into_iter().map(|(p, w)| (p, map(w))).collect();
        self.wheel_default = self.wheel_default.map(map);
        self.for_each_action_mut(&mut |a| {
            if let Action::GotoWheelPage { page } = a {
                *page = map(*page);
            }
        });
    }

    /// Moves a wheel page to another place (the order a swipe goes through them); links
    /// to wheel pages keep pointing at the same pages.
    pub fn move_wheel_page(&mut self, from: usize, to: usize) -> bool {
        let n = self.wheel_pages.len();
        if from >= n || to >= n || from == to {
            return false;
        }
        let page = self.wheel_pages.remove(from);
        self.wheel_pages.insert(to, page);
        self.remap_wheel_pages(&|i| moved_index(i, from, to));
        true
    }

    /// A copy of wheel page `index`, right after it; gives back where it is. None at
    /// the most wheel pages there can be.
    pub fn duplicate_wheel_page(&mut self, index: usize) -> Option<usize> {
        if self.wheel_pages.len() >= MAX_PAGES {
            return None;
        }
        let mut copy = self.wheel_pages.get(index)?.clone();
        copy.name = t!("{p0} (copy)", p0 = copy.name);
        self.remap_wheel_pages(&|i| if i > index { i + 1 } else { i });
        self.wheel_pages.insert(index + 1, copy);
        Some(index + 1)
    }

    /// Puts a page in at `index`; links to the pages after it move along.
    pub fn insert_page(&mut self, index: usize, page: Page) {
        let index = index.min(self.pages.len());
        let shift = |p: usize| if p >= index { p + 1 } else { p };
        let shared_knobs = self.knob_pages.is_empty();
        self.for_each_action_mut(&mut |a| match a {
            Action::GotoPage { page } | Action::HoldPage { page } | Action::MacFn { page: Some(page), .. } => *page = shift(*page),
            Action::GotoKnobPage { page } if shared_knobs => *page = shift(*page),
            _ => {}
        });
        self.lightroom_page = shift(self.lightroom_page);
        self.knob_defaults = std::mem::take(&mut self.knob_defaults).into_iter().map(|(k, v)| (shift(k), if shared_knobs { shift(v) } else { v })).collect();
        self.wheel_defaults = std::mem::take(&mut self.wheel_defaults).into_iter().map(|(k, w)| (shift(k), w)).collect();
        let mut page = page;
        page.normalise();
        self.pages.insert(index, page);
        self.fix_links();
    }

    /// Puts a copy of page `index` right after it ("… (kopie)"), with the same knob and
    /// wheel page; returns where the copy is.
    pub fn duplicate_page(&mut self, index: usize) -> Option<usize> {
        if index >= self.pages.len() || self.pages.len() >= MAX_PAGES {
            return None;
        }
        // first make room (links to later pages move along), then copy the original
        // as it is now, so the copy's links are right too
        self.insert_page(index + 1, Page::empty("", [0, 0, 0]));
        let knobs = self.knob_defaults.get(&index).copied();
        let wheel = self.wheel_defaults.get(&index).copied();
        let mut copy = self.pages[index].clone();
        copy.name = t!("{p0} (copy)", p0 = copy.name);
        self.pages[index + 1] = copy;
        if let Some(k) = knobs {
            self.knob_defaults.insert(index + 1, k);
        }
        if let Some(w) = wheel {
            self.wheel_defaults.insert(index + 1, w);
        }
        Some(index + 1)
    }

    /// Removes a page; buttons that went to it do nothing now, links to later pages
    /// move along (also in Fn actions, "Meerdere acties" and wheel pages).
    pub fn remove_page(&mut self, index: usize) {
        if self.pages.len() <= 1 || index >= self.pages.len() {
            return;
        }
        // without own knob pages the knobs are the pages' own: those links move too
        let shared_knobs = self.knob_pages.is_empty();
        self.pages.remove(index);
        let remap = |page: usize| if page > index { page - 1 } else { page };
        self.for_each_action_mut(&mut |a| match a {
            Action::GotoPage { page } | Action::GotoKnobPage { page } if *page == index && (shared_knobs || matches!(a, Action::GotoPage { .. })) => {
                *a = Action::None
            }
            Action::HoldPage { page } if *page == index => *a = Action::None,
            Action::MacFn { page, .. } if *page == Some(index) => *page = None,
            Action::GotoPage { page } | Action::HoldPage { page } | Action::MacFn { page: Some(page), .. } => *page = remap(*page),
            Action::GotoKnobPage { page } if shared_knobs => *page = remap(*page),
            _ => {}
        });
        self.lightroom_page = remap(self.lightroom_page).min(self.pages.len() - 1);
        self.knob_defaults = std::mem::take(&mut self.knob_defaults)
            .into_iter()
            .filter(|(k, v)| *k != index && !(shared_knobs && *v == index))
            .map(|(k, v)| (remap(k), if shared_knobs { remap(v) } else { v }))
            .collect();
        self.wheel_defaults = std::mem::take(&mut self.wheel_defaults).into_iter().filter(|(k, _)| *k != index).map(|(k, w)| (remap(k), w)).collect();
    }
    /// Moves a page to another place; links to pages (buttons, the knob and wheel
    /// pages it starts with) keep pointing at the same pages.
    pub fn move_page(&mut self, from: usize, to: usize) -> bool {
        let n = self.pages.len();
        if from >= n || to >= n || from == to {
            return false;
        }
        let shared_knobs = self.knob_pages.is_empty();
        let page = self.pages.remove(from);
        self.pages.insert(to, page);
        let map = |i: usize| moved_index(i, from, to);
        self.for_each_action_mut(&mut |a| match a {
            Action::GotoPage { page } | Action::HoldPage { page } | Action::MacFn { page: Some(page), .. } => *page = map(*page),
            Action::GotoKnobPage { page } if shared_knobs => *page = map(*page),
            _ => {}
        });
        self.lightroom_page = map(self.lightroom_page);
        self.knob_defaults = std::mem::take(&mut self.knob_defaults).into_iter().map(|(k, v)| (map(k), if shared_knobs { map(v) } else { v })).collect();
        self.wheel_defaults = std::mem::take(&mut self.wheel_defaults).into_iter().map(|(k, w)| (map(k), w)).collect();
        true
    }

    /// The workspaces (groups) of the key pages, each once, in the order of the pages;
    /// without the pages that have none.
    pub fn workspaces(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for p in &self.pages {
            if !p.group.is_empty() && !out.contains(&p.group) {
                out.push(p.group.clone());
            }
        }
        out
    }

    /// Gives workspace `old` another name, on its key, knob and wheel pages alike (an
    /// original's workspace holds all three). A name already in use joins the two.
    pub fn rename_workspace(&mut self, old: &str, new: &str) {
        let new = new.trim();
        if old.is_empty() || new.is_empty() {
            return;
        }
        for g in self.pages.iter_mut().chain(self.knob_pages.iter_mut()).map(|p| &mut p.group).chain(self.wheel_pages.iter_mut().map(|w| &mut w.group)) {
            if g == old {
                *g = new.to_string();
            }
        }
    }

    /// Before the own knob pages change in number: every key page keeps the knob page
    /// it starts with now. (Without an entry a key page starts with the knob page of its
    /// own number, cut off at the last; more or fewer knob pages would move that.)
    fn pin_knob_defaults(&mut self) {
        for p in 0..self.pages.len() {
            let k = self.default_knobs(p);
            self.knob_defaults.entry(p).or_insert(k);
        }
    }

    /// Puts a knob page in at `index` among the profile's own knob pages; links to the
    /// knob pages after it move along. Gives back where it is; None when the knobs
    /// belong to the key pages (no own knob pages: a new key page brings its knobs) or
    /// there are MAX_PAGES already.
    pub fn insert_knob_page(&mut self, index: usize, page: Page) -> Option<usize> {
        if self.knob_pages.is_empty() || self.knob_pages.len() >= MAX_PAGES {
            return None;
        }
        self.pin_knob_defaults();
        let index = index.min(self.knob_pages.len());
        let shift = |p: usize| if p >= index { p + 1 } else { p };
        self.for_each_action_mut(&mut |a| {
            if let Action::GotoKnobPage { page } = a {
                *page = shift(*page);
            }
        });
        self.knob_defaults = std::mem::take(&mut self.knob_defaults).into_iter().map(|(k, v)| (k, shift(v))).collect();
        let mut page = page;
        page.normalise();
        self.knob_pages.insert(index, page);
        Some(index)
    }

    /// Puts a copy of own knob page `index` right after it ("… (copy)"); returns where.
    pub fn duplicate_knob_page(&mut self, index: usize) -> Option<usize> {
        let mut copy = self.knob_pages.get(index)?.clone();
        copy.name = t!("{p0} (copy)", p0 = copy.name);
        self.insert_knob_page(index + 1, copy)
    }

    /// Removes own knob page `index` (never the last one); buttons that went to it do
    /// nothing now, key pages that started with it start with the one before it, links
    /// to later knob pages move along.
    pub fn remove_knob_page(&mut self, index: usize) {
        if self.knob_pages.len() <= 1 || index >= self.knob_pages.len() {
            return;
        }
        self.pin_knob_defaults();
        self.knob_pages.remove(index);
        self.for_each_action_mut(&mut |a| {
            if let Action::GotoKnobPage { page } = a {
                if *page == index {
                    *a = Action::None;
                } else if *page > index {
                    *page -= 1;
                }
            }
        });
        self.knob_defaults = std::mem::take(&mut self.knob_defaults).into_iter().map(|(k, v)| (k, if v >= index { v.saturating_sub(1) } else { v })).collect();
    }

    /// Gives the knobs pages of their own: one per key page, a copy of that page with
    /// its knobs, so every key page starts with the knobs it had and every button that
    /// went to a knob page goes to the same knobs. False when they have them already.
    pub fn separate_knob_pages(&mut self) -> bool {
        if !self.knob_pages.is_empty() {
            return false;
        }
        // (knob page i is key page i, as it was: knob_defaults and links stay valid)
        self.knob_pages = self.pages.clone();
        // (a knob page's keys are never shown or pressed: no second copy of every action)
        for page in &mut self.knob_pages {
            page.keys = Page::empty("", [0, 0, 0]).keys;
        }
        true
    }

    /// Puts the knobs back with the key pages: every key page takes the knobs of the
    /// knob page it starts with now; a button that went to a knob page goes to the
    /// first key page that started with it, or does nothing when none did (that knob
    /// page is gone). False when the knobs were with the key pages already.
    pub fn join_knob_pages(&mut self) -> bool {
        if self.knob_pages.is_empty() {
            return false;
        }
        let starts: Vec<usize> = (0..self.pages.len()).map(|p| self.default_knobs(p)).collect();
        for (page, &k) in self.pages.iter_mut().zip(&starts) {
            if let Some(from) = self.knob_pages.get(k) {
                page.knobs = from.knobs.clone();
                // (a knob's plug-in action reads its page's settings: keep those it had)
                for (plugin, settings) in &from.plugins {
                    page.plugins.entry(plugin.clone()).or_insert_with(|| settings.clone());
                }
            }
        }
        self.for_each_action_mut(&mut |a| {
            if let Action::GotoKnobPage { page } = a {
                match starts.iter().position(|k| k == page) {
                    Some(p) => *page = p,
                    None => *a = Action::None,
                }
            }
        });
        self.knob_pages.clear();
        self.knob_defaults.clear();
        true
    }

    pub fn knob_pages(&self) -> &[Page] {
        if self.knob_pages.is_empty() { &self.pages } else { &self.knob_pages }
    }
    pub fn knob_pages_mut(&mut self) -> &mut Vec<Page> {
        if self.knob_pages.is_empty() { &mut self.pages } else { &mut self.knob_pages }
    }
    /// The wheel page a key page starts with, if any.
    pub fn default_wheel(&self, page: usize) -> Option<usize> {
        self.wheel_defaults.get(&page).copied().or(self.wheel_default).filter(|w| *w < self.wheel_pages.len())
    }
    pub fn default_knobs(&self, page: usize) -> usize {
        self.knob_defaults.get(&page).copied().unwrap_or(page).min(self.knob_pages().len() - 1)
    }
    /// Human-readable inventory for rebuilding a profile from visible evidence.
    pub fn assignment_summary(&self) -> String {
        use std::fmt::Write;
        let mut out = t!("Profile: {p0}\nFor app: {p1}\n", p0 = self.name, p1 = if self.app.is_empty() { t!("All apps") } else { &self.app });
        for (i, page) in self.pages.iter().enumerate() {
            let _ = writeln!(out, "{}", t!("\nPage {p0}: {p1}", p0 = i + 1, p1 = page.name));
            for (k, key) in page.keys.iter().enumerate() {
                let _ = writeln!(out, "{}", t!("  Key {p0} · {p1}: {p2}", p0 = k + 1, p1 = key.label, p2 = key.action.describe()));
            }
            let knobs = &self.knob_pages()[self.default_knobs(i)].knobs;
            for (k, knob) in knobs.iter().enumerate() {
                let _ = writeln!(
                    out,
                    "{}",
                    t!(
                        "  Knob {p0} · {p1}\n    Left: {p2} | Right: {p3} | Press: {p4}",
                        p0 = k + 1,
                        p1 = knob.label,
                        p2 = knob.left.describe(),
                        p3 = knob.right.describe(),
                        p4 = knob.press.describe()
                    )
                );
            }
        }
        let _ = writeln!(
            out,
            "{}",
            t!("\nWheel · {p0}\n  Left: {p1} | Right: {p2}", p0 = self.wheel.label, p1 = self.wheel.left.describe(), p2 = self.wheel.right.describe())
        );
        for (group, keys) in [(t!("Round button"), &self.round), (t!("Square button"), &self.square)] {
            for (i, key) in keys.iter().enumerate() {
                let _ = writeln!(out, "{} {} · {}: {}", group, i + 1, key.label, key.action.describe());
            }
        }
        out
    }
    pub fn general() -> Profile {
        let purple = PALETTE[0];
        let blue = PALETTE[1];
        let green = PALETTE[2];
        let page1 = Page {
            group: String::new(),
            name: t!("General").into(),
            keys: vec![
                key(t!("Copy"), purple, sc("cmd+c")),
                key(t!("Paste"), purple, sc("cmd+v")),
                key(t!("Cut"), purple, sc("cmd+x")),
                key(t!("Select all"), purple, sc("cmd+a")),
                key(t!("Find"), purple, sc("cmd+f")),
                key(t!("New tab"), purple, sc("cmd+t")),
                key(t!("Close"), purple, sc("cmd+w")),
                key(t!("Redo"), purple, sc("cmd+shift+z")),
                key("Spotlight", purple, sc("cmd+space")),
                key(t!("Screen-shot"), purple, sc("cmd+shift+4")),
                key("Mission Control", purple, sc("ctrl+up")),
                key(t!("Next"), purple, Action::NextPage),
            ],
            knobs: vec![
                knob("Volume", Action::Volume { step: -2 }, Action::Volume { step: 2 }, Action::Mute),
                knob(t!("Scroll"), Action::Scroll { dx: 0, dy: 2 }, Action::Scroll { dx: 0, dy: -2 }, Action::None),
                knob(t!("Sideways"), Action::Scroll { dx: 2, dy: 0 }, Action::Scroll { dx: -2, dy: 0 }, Action::None),
                knob(t!("Zoom"), sc("cmd+-"), sc("cmd+="), sc("cmd+0")),
                knob(t!("Tab"), sc("ctrl+shift+tab"), sc("ctrl+tab"), Action::None),
                knob(t!("Bright"), Action::Brightness { step: -1 }, Action::Brightness { step: 1 }, Action::None),
            ],
            plugins: BTreeMap::new(),
        };
        let page2 = Page {
            group: String::new(),
            name: t!("Apps").into(),
            keys: vec![
                key("Finder", blue, Action::OpenApp { name: "Finder".into(), front_only: false }),
                key("Safari", blue, Action::OpenApp { name: "Safari".into(), front_only: false }),
                key("Mail", blue, Action::OpenApp { name: "Mail".into(), front_only: false }),
                key(t!("Calendar"), blue, Action::OpenApp { name: "Calendar".into(), front_only: false }),
                key(t!("Music"), blue, Action::OpenApp { name: "Music".into(), front_only: false }),
                key(t!("Photos"), blue, Action::OpenApp { name: "Photos".into(), front_only: false }),
                key(t!("Notes"), blue, Action::OpenApp { name: "Notes".into(), front_only: false }),
                key("Terminal", blue, Action::OpenApp { name: "Terminal".into(), front_only: false }),
                key("", blue, Action::None),
                key("", blue, Action::None),
                key(t!("Previous"), blue, Action::PrevPage),
                key(t!("Next"), blue, Action::NextPage),
            ],
            knobs: page1.knobs.clone(),
            plugins: BTreeMap::new(),
        };
        let mut page3 = Page::empty(t!("Media"), green);
        page3.keys[0] = key("Play", green, sc("space"));
        page3.keys[1] = key(t!("Mute"), green, Action::Mute);
        page3.keys[2] = key(t!("Vol -"), green, Action::Volume { step: -6 });
        page3.keys[3] = key(t!("Vol +"), green, Action::Volume { step: 6 });
        page3.keys[10] = key(t!("Previous"), green, Action::PrevPage);
        page3.keys[11] = key(t!("First"), green, Action::GotoPage { page: 0 });
        // a picture on every key of the basic profile (Tabler icons, drawn in white)
        let mut pages = [page1, page2, page3];
        let icons: [&[&str]; 3] = [
            &["copy", "clipboard", "cut", "select-all", "search", "plus", "x", "arrow-forward-up", "command", "camera", "layout-grid", "arrow-right"],
            &["folder", "compass", "mail", "calendar", "music", "photo", "pencil", "terminal", "", "", "arrow-left", "arrow-right"],
            &["player-play", "volume-off", "volume-2", "volume", "", "", "", "", "", "", "arrow-left", "home"],
        ];
        for (page, names) in pages.iter_mut().zip(icons) {
            for (k, name) in page.keys.iter_mut().zip(names) {
                if !name.is_empty() && crate::symbols::svg(name).is_some() {
                    k.icon = format!("tabler:{name}");
                    k.icon_tint = true;
                }
            }
        }
        let [page1, page2, mut page3] = pages;
        page3.knobs = page1.knobs.clone();

        // 1-3 choose the pages, 4-8 are free (and dark); in keyboard mode all eight are
        // the keys printed under them
        let round_labels = [t!("General"), t!("Apps"), t!("Media"), "", "", "", "", ""];
        let round_actions = [
            Action::GotoPage { page: 0 },
            Action::GotoPage { page: 1 },
            Action::GotoPage { page: 2 },
            Action::None,
            Action::None,
            Action::None,
            Action::None,
            Action::None,
        ];
        let round = round_labels.iter().zip(round_actions).enumerate().map(|(i, (l, a))| key(l, PALETTE[i % PALETTE.len()], a)).collect();
        let mut square = vec![
            key("Home", [255, 255, 255], Action::GotoPage { page: 0 }),
            key("Enter", [255, 255, 255], sc("return")),
            key("Undo", [255, 255, 255], sc("cmd+z")),
            key("Save", [255, 255, 255], sc("cmd+s")),
            key(t!("Keys"), [255, 255, 255], Action::KeyboardMode),
            key("Fn", FN_BLUE, Action::MacFn { page: None, to: FnTo::Both }),
            key("A ▲", [255, 255, 255], sc("up")),
            key("B ▼", [255, 255, 255], sc("down")),
            key("C ←", [255, 255, 255], sc("left")),
            key("D →", [255, 255, 255], sc("right")),
            key("Fn", FN_BLUE, Action::MacFn { page: None, to: FnTo::Both }),
            key("E", [255, 255, 255], sc("escape")),
        ];
        // as the original: Fn+Home = main profile, Fn+Enter = Escape
        square[0].fn_action = Action::MainProfile;
        square[1].fn_action = sc("escape");
        Profile {
            original_layout: false,
            own_layout: false,
            knob_pages: Vec::new(),
            knob_defaults: BTreeMap::new(),
            lightroom_prepared: false,
            lightroom_navigation_fixed: false,
            lightroom_page: 0,
            mac_fn_linked: true,
            quick_develop_set: true,
            wheel_pages: Vec::new(),
            wheel_defaults: BTreeMap::new(),
            wheel_default: None,
            wheel_labels: 0,
            fixed_imported: false,
            wheel_pages_added: false,
            icons_added: false,
            in_call_first: false,
            hold_keys_imported: false,
            workspace_modules_imported: false,
            name: t!("General").into(),
            app: String::new(),
            pages: vec![page1, page2, page3],
            wheel: knob(t!("Scroll"), Action::Scroll { dx: 0, dy: 3 }, Action::Scroll { dx: 0, dy: -3 }, Action::NextPage),
            round,
            square,
        }
    }

    /// A profile to start from nothing: one page whose keys and knobs do nothing. The
    /// round and square buttons keep their standard work (the first round one goes to
    /// the page, Home, Fn, keyboard mode), or the console could not be used with it.
    pub fn empty() -> Profile {
        let mut p = Profile::general();
        let page = Page::empty(&t!("Page {p0}", p0 = 1), PALETTE[0]);
        // (the round buttons of the general profile go to its three pages: gone here)
        for (i, k) in p.round.iter_mut().enumerate() {
            k.label = if i == 0 { page.name.clone() } else { String::new() };
            k.action = if i == 0 { Action::GotoPage { page: 0 } } else { Action::None };
        }
        p.pages = vec![page];
        p.app = String::new();
        p.normalise();
        p
    }

    /// Once, for profiles made before keyboard mode: the keyboard button, Fn+Home and
    /// Fn+Enter as on the original console, and the old example keys on 1-8 cleared
    /// (1-3 keep choosing pages, named after them). Your own settings stay.
    pub fn set_up_keyboard_mode(&mut self) {
        let sc = |k: &str| Action::Shortcut { keys: k.into() };
        if self.square[4].action == Action::None {
            self.square[4].action = Action::KeyboardMode;
            self.square[4].label = t!("Keys").into();
        }
        if self.square[0].fn_action == Action::None {
            self.square[0].fn_action = Action::MainProfile;
        }
        if self.square[1].fn_action == Action::None && self.square[1].action == sc("return") {
            self.square[1].fn_action = sc("escape");
        }
        // only the old examples themselves (same action and the same name), never your own
        let old = [("Alt", sc("tab")), ("Cmd", sc("cmd+tab")), ("Spatie", sc("space")), ("Wis", sc("forwarddelete")), ("Backspace", sc("delete"))];
        for (i, (label, a)) in old.iter().enumerate() {
            let k = &mut self.round[3 + i];
            if k.action == *a && k.label == *label {
                k.action = Action::None;
                k.label.clear();
            }
        }
        let old_labels = ["Tab", "Shift", "Ctrl"];
        for i in 0..3 {
            if let Action::GotoPage { page } = self.round[i].action {
                if page >= self.pages.len() {
                    // a page this profile doesn't have
                    self.round[i].action = Action::None;
                    self.round[i].label.clear();
                } else if self.round[i].label == old_labels[i] {
                    self.round[i].label = self.pages[page].name.clone();
                }
            }
        }
    }

    /// What a fixed round (`square` false) or square button does out of the box, for
    /// "Standaard terugzetten". None when there is nothing to put back: a page button
    /// that still jumps to a page keeps its own page (app profiles move them).
    pub fn standard_fixed(&self, square: bool, i: usize) -> Option<Action> {
        let g = Profile::general();
        let (std, now) = if square { (&g.square, &self.square) } else { (&g.round, &self.round) };
        let std = std.get(i)?.action.clone();
        let now = &now.get(i)?.action;
        let both_pages = matches!(std, Action::GotoPage { .. }) && matches!(now, Action::GotoPage { .. });
        (std != *now && !both_pages).then_some(std)
    }

    pub fn normalise(&mut self) {
        if self.pages.is_empty() {
            self.pages.push(Page::empty(t!("Page 1"), PALETTE[0]));
        }
        for p in self.pages.iter_mut().chain(self.knob_pages.iter_mut()) {
            p.normalise();
        }
        self.round.resize_with(8, KeyBinding::default);
        self.square.resize_with(12, KeyBinding::default);
        self.round.iter_mut().chain(self.square.iter_mut()).for_each(KeyBinding::normalise_states);
        self.fix_links();
        self.modernise_icons();
        // stand-in symbols of Final Cut commands: our own drawings now
        if self.app.contains("com.apple.FinalCut") || self.app.contains("Final Cut") {
            self.renew_symbols();
        }
        // (and a Lightroom profile's, with the way each dial turns)
        crate::lrc_layout::relink(self);
        // an imported Premiere Pro profile named the app as the original file did, which
        // no Premiere of today is called: it never came forward
        if let Some(app) = crate::original_import::premiere_by_name(&self.app) {
            self.app = app.into();
        }
        // amber keys of an earlier import whose command CTnext knows now: taken over
        // (amber means nobody gave it anything else)
        // (only for a press, as at import: a click or a mute on every tick of a dial would be
        // something else entirely)
        crate::original_import::relink_with(self, &mut |command, direction| {
            direction.is_none().then(|| crate::original_import::context_free(command)).flatten()
        });
        if !self.mac_fn_linked {
            // once: empty Fn buttons become the Mac's own Fn key
            self.mac_fn_linked = true;
            for i in [5, 10] {
                let k = &mut self.square[i];
                if k.action == Action::None && k.label.trim().eq_ignore_ascii_case("fn") {
                    k.action = Action::MacFn { page: None, to: FnTo::Both };
                }
            }
        }
    }
}
