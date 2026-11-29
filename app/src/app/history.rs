//! Undo and redo for the profiles (⌘Z / ⇧⌘Z).

use crate::config::Profile;

/// All profiles at one moment, as compact JSON: a big Lightroom profile takes
/// several megabytes as Rust data but a few hundred kilobytes like this.
type Snapshot = Vec<u8>;

fn snapshot(profiles: &[Profile]) -> Snapshot {
    serde_json::to_vec(profiles).unwrap_or_default()
}

fn restore(s: &[u8]) -> Option<Vec<Profile>> {
    serde_json::from_slice(s).ok().filter(|p: &Vec<Profile>| !p.is_empty())
}

/// Earlier versions of the profiles, for undo and redo. Changes made within a
/// second of each other (typing a label) count as one step.
#[derive(Default)]
pub(super) struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// The profiles once the last change had settled: the "before" of the next one.
    stable: Option<Snapshot>,
    /// A change is going on (the last edit was less than `GROUP` ago).
    busy: bool,
    last_edit: f64,
}

impl History {
    const GROUP: f64 = 1.0;
    const KEEP: usize = 100;

    /// Called after every change; the profiles already hold it.
    pub(super) fn edited(&mut self, now: f64) {
        if !self.busy
            && let Some(before) = self.stable.clone()
        {
            self.undo.push(before);
            if self.undo.len() > Self::KEEP {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
        self.busy = true;
        self.last_edit = now;
    }

    /// Called every frame: a change that has settled becomes the new "before".
    pub(super) fn settle(&mut self, profiles: &[Profile], now: f64) {
        if self.stable.is_none() || (self.busy && now - self.last_edit > Self::GROUP) {
            self.stable = Some(snapshot(profiles));
            self.busy = false;
        }
    }

    pub(super) fn undo(&mut self, current: &[Profile]) -> Option<Vec<Profile>> {
        let back = self.undo.pop()?;
        self.redo.push(snapshot(current));
        self.stable = Some(back.clone());
        self.busy = false;
        restore(&back)
    }

    pub(super) fn redo(&mut self, current: &[Profile]) -> Option<Vec<Profile>> {
        let next = self.redo.pop()?;
        self.undo.push(snapshot(current));
        self.stable = Some(next.clone());
        self.busy = false;
        restore(&next)
    }

    pub(super) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub(super) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn named(n: &str) -> Vec<Profile> {
        let mut p = Profile::general();
        p.name = n.into();
        vec![p]
    }

    #[test]
    pub(super) fn undo_redo_and_grouping() {
        let mut h = History::default();
        h.settle(&named("a"), 0.0);
        // typing "ab", "abc" quickly is one step
        h.edited(1.0);
        h.edited(1.5);
        h.settle(&named("abc"), 3.0);
        h.edited(5.0);
        h.settle(&named("x"), 7.0);
        assert_eq!(h.undo(&named("x")).unwrap()[0].name, "abc");
        assert_eq!(h.undo(&named("abc")).unwrap()[0].name, "a");
        assert!(h.undo(&named("a")).is_none());
        assert_eq!(h.redo(&named("a")).unwrap()[0].name, "abc");
        // a new change clears redo
        h.edited(10.0);
        assert!(!h.can_redo());
        assert!(h.can_undo());
    }
}
