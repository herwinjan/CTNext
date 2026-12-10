//! The last values of what keys show (a plug-in's number, the Mac's processor), for the
//! small graphs on keys. A plug-in can hand over what it knows from before (Home
//! Assistant keeps a history); otherwise the values are kept from when the key shows.
//! Kept in memory only, at most a day, bounded in series and points.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

/// How far back values are kept (a little over the longest graph).
pub const KEEP_SECS: i64 = 25 * 3600;
/// Values per series at most (with the merging below a day needs about 1800).
const MAX_POINTS: usize = 3000;
/// Series at most (what all keys of all pages can show).
const MAX_SERIES: usize = 256;
/// A value the same as the last one is kept again only after this long.
const SAME_AGAIN_SECS: i64 = 60;
/// Values of the last hour are merged per this many seconds (a meter that changes every
/// second keeps one value per 10 s: the average)...
const RECENT_BUCKET: i64 = 10;
const RECENT_SECS: i64 = 3600;
/// ...and older ones per minute, when the series grows past `MERGE_AT`.
const OLD_BUCKET: i64 = 60;
const MERGE_AT: usize = 2000;

/// One thing measured over time: (unix seconds, value, how many values it is the average
/// of), oldest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
    points: VecDeque<(i64, f64, u32)>,
}

impl Series {
    /// A new value now.
    pub fn add(&mut self, at: i64, value: f64) {
        if !value.is_finite() {
            return;
        }
        if let Some(last) = self.points.back_mut() {
            // (a clock set back: what comes now is newest all the same)
            if at < last.0 {
                self.points.clear();
            } else if last.1 == value && at - last.0 < SAME_AGAIN_SECS {
                return;
            } else if at.div_euclid(RECENT_BUCKET) == last.0.div_euclid(RECENT_BUCKET) {
                // the same 10 seconds: their average
                let n = f64::from(last.2);
                last.1 = (last.1 * n + value) / (n + 1.0);
                last.2 = last.2.saturating_add(1);
                return;
            }
        }
        self.points.push_back((at, value, 1));
        if self.points.len() > MERGE_AT {
            self.merge_old(at);
        }
        self.trim(at);
    }

    /// Values older than an hour merged per minute (weighed by how many each is).
    fn merge_old(&mut self, now: i64) {
        let cut = now - RECENT_SECS;
        let mut out: VecDeque<(i64, f64, u32)> = VecDeque::with_capacity(self.points.len());
        for p in self.points.drain(..) {
            if p.0 < cut
                && let Some(last) = out.back_mut()
                && last.0.div_euclid(OLD_BUCKET) == p.0.div_euclid(OLD_BUCKET)
            {
                let (a, b) = (f64::from(last.2), f64::from(p.2));
                last.1 = (last.1 * a + p.1 * b) / (a + b);
                last.2 = last.2.saturating_add(p.2);
                continue;
            }
            out.push_back(p);
        }
        self.points = out;
    }

    /// Values from before (a plug-in's history): put in their place, the ones known
    /// here for the same time stay.
    pub fn add_past(&mut self, past: &[(i64, f64)], now: i64) {
        let from = self.points.front().map(|p| p.0).unwrap_or(i64::MAX);
        let mut older: Vec<(i64, f64)> = past.iter().copied().filter(|(t, v)| v.is_finite() && *t < from && *t <= now && now - *t <= KEEP_SECS).collect();
        older.sort_by_key(|p| p.0);
        older.dedup_by_key(|p| p.0);
        // (too many: the newest of them)
        let room = MAX_POINTS.saturating_sub(self.points.len());
        let skip = older.len().saturating_sub(room);
        for (t, v) in older.into_iter().skip(skip).rev() {
            self.points.push_front((t, v, 1));
        }
        self.trim(now);
    }

    fn trim(&mut self, now: i64) {
        while self.points.front().is_some_and(|p| now - p.0 > KEEP_SECS) || self.points.len() > MAX_POINTS {
            self.points.pop_front();
        }
    }

    /// The graph over the last `span` seconds up to `now` in `n` columns: per column the
    /// average of its values, or the last value before it while nothing changed. None
    /// before the first value known.
    pub fn columns(&self, now: i64, span: i64, n: usize) -> Vec<Option<f64>> {
        let n = n.clamp(1, 1000);
        let span = span.max(1);
        let start = now - span;
        let mut out = Vec::with_capacity(n);
        let mut before: Option<f64> = self.points.iter().take_while(|p| p.0 < start).last().map(|p| p.1);
        let mut i = self.points.partition_point(|p| p.0 < start);
        for c in 0..n {
            let end = start + span * (c as i64 + 1) / n as i64;
            // (the last column takes what came this very second too)
            let last = c + 1 == n;
            let (mut sum, mut count) = (0.0, 0u32);
            while let Some(&(t, v, _)) = self.points.get(i)
                && (t < end || (last && t <= end))
            {
                sum += v;
                count += 1;
                i += 1;
            }
            if count > 0 {
                let avg = sum / f64::from(count);
                out.push(Some(avg));
                // (what follows carries on from its last value)
                before = self.points.get(i - 1).map(|p| p.1);
            } else {
                out.push(before);
            }
        }
        out
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.points.len()
    }
}

static STORE: Mutex<Option<HashMap<String, Series>>> = Mutex::new(None);

/// Now, in unix seconds (0 when the clock is before 1970).
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn with<T>(f: impl FnOnce(&mut HashMap<String, Series>) -> T) -> T {
    let mut guard = STORE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(HashMap::new))
}

/// The series for `key`, made when there is room for one more.
fn series<'a>(all: &'a mut HashMap<String, Series>, key: &str) -> Option<&'a mut Series> {
    if !all.contains_key(key) {
        if all.len() >= MAX_SERIES {
            // (the one that changed longest ago makes room)
            let oldest = all.iter().min_by_key(|(_, s)| s.points.back().map(|p| p.0).unwrap_or(0)).map(|(k, _)| k.clone())?;
            all.remove(&oldest);
        }
        all.insert(key.to_string(), Series::default());
    }
    all.get_mut(key)
}

/// A value of `key` now.
pub fn add(key: &str, value: f64) {
    let at = now();
    with(|all| {
        if let Some(s) = series(all, key) {
            s.add(at, value);
        }
    });
}

/// Values of `key` from before (unix seconds, value).
pub fn add_past(key: &str, past: &[(i64, f64)]) {
    let at = now();
    with(|all| {
        if let Some(s) = series(all, key) {
            s.add_past(past, at);
        }
    });
}

/// The graph of `key` over the last `span` seconds in `n` columns (empty: nothing known).
pub fn columns(key: &str, span: i64, n: usize) -> Vec<Option<f64>> {
    let at = now();
    with(|all| all.get(key).map(|s| s.columns(at, span, n)).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_graph_carries_the_last_value_on_and_is_empty_before_the_first() {
        let mut s = Series::default();
        s.add(1000, 10.0);
        s.add(1010, 30.0);
        // 4 columns over 1000..1040 (now 1040, span 40)
        let c = s.columns(1040, 40, 4);
        assert_eq!(c.len(), 4);
        assert_eq!(c[0], Some(10.0), "only the first value in it");
        assert_eq!(c[1], Some(30.0));
        assert_eq!(c[2], Some(30.0), "nothing new: the last value goes on");
        assert_eq!(c[3], Some(30.0));
        // before the first value: nothing known
        let c = s.columns(1040, 80, 4);
        assert_eq!(c[0], None);
        assert!(c[2].is_some());
        // a value that came this very second is in the last column
        s.add(1040, 50.0);
        assert_eq!(s.columns(1040, 40, 4)[3], Some(50.0));
        // two values in one column: their average
        let mut s = Series::default();
        s.add(0, 10.0);
        s.add(1, 20.0);
        assert_eq!(s.columns(10, 10, 1), vec![Some(15.0)]);
    }

    #[test]
    fn a_value_every_second_for_a_day_stays_a_day_in_a_bounded_series() {
        let mut s = Series::default();
        let day = 24 * 3600;
        for t in 0..day {
            s.add(t, (t % 97) as f64);
        }
        assert!(s.len() <= MERGE_AT + 1, "merged: {} values", s.len());
        let graph = s.columns(day, day, 74);
        assert!(graph[0].is_some(), "the start of the day is still there");
        // the last minutes in detail (per 10 s), the average of what came
        let recent = s.columns(day, 60, 6);
        assert!(recent.iter().all(Option::is_some));
    }

    #[test]
    fn a_value_from_before_goes_in_its_place_and_the_kept_ones_stay_bounded() {
        let mut s = Series::default();
        s.add(5000, 1.0);
        // from a plug-in: older values, out of order, one newer than known (left out),
        // one not a number
        s.add_past(&[(4000, 3.0), (3000, 2.0), (6000, 9.0), (3500, f64::NAN)], 5000);
        // (the last column: 4000's 3.0 and now's 1.0)
        assert_eq!(s.columns(5000, 2000, 2), vec![Some(2.0), Some(2.0)]);
        assert_eq!(s.columns(5000, 3000, 3)[0], None, "the 6000 from the future is left out, nothing before 3000");
        // far too many from before: only as many as are kept
        let mut s = Series::default();
        let many: Vec<(i64, f64)> = (0..100_000).map(|i| (i, i as f64)).collect();
        s.add_past(&many, 100_000);
        assert!(s.len() <= MAX_POINTS);
        // the same value again within the minute is not kept twice; a changed one is
        let mut s = Series::default();
        s.add(0, 5.0);
        s.add(10, 5.0);
        s.add(20, 6.0);
        assert_eq!(s.len(), 2);
        // older than a day: gone
        s.add(KEEP_SECS + 100, 7.0);
        assert_eq!(s.len(), 1);
    }
}
