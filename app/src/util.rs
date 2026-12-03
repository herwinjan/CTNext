//! Small helpers shared across CTnext.

use std::sync::{Mutex, MutexGuard};

/// Locks a mutex, and keeps going if another thread crashed while holding it.
///
/// A plain `lock().unwrap()` would then crash too, so one fault (say, in the
/// console thread) would take the whole app down. The data is simple settings
/// and state, so using it as the crashed thread left it is the better choice.
pub trait LockExt<T> {
    fn lk(&self) -> MutexGuard<'_, T>;
}

impl<T> LockExt<T> for Mutex<T> {
    fn lk(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// CTnext's log on disk: ~/Library/Logs/CTnext/ctnext.log (also visible in the
/// Console app). Kept to about 1 MB; the previous part is ctnext.log.1.
pub mod logfile {
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::Mutex;

    const MAX: u64 = 1_000_000;

    pub fn dir() -> PathBuf {
        dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")).join("Library/Logs/CTnext")
    }

    pub fn path() -> PathBuf {
        dir().join("ctnext.log")
    }

    /// "2026-11-21 14:03:07" in the Mac's own time zone.
    pub fn now() -> String {
        jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H:%M:%S").to_string()
    }

    /// Adds one line to the log. Never fails loudly: logging must not break CTnext.
    /// Off for a picture of the window (`--screenshot`): that copy must not write in
    /// the log of the CTnext you use.
    pub static OFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    pub fn write(line: &str) {
        // tests never write in the log of the CTnext you use
        if cfg!(test) || OFF.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        static LOCK: Mutex<()> = Mutex::new(());
        let _guard = LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let path = path();
        let _ = std::fs::create_dir_all(dir());
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX) {
            let _ = std::fs::rename(&path, dir().join("ctnext.log.1"));
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = writeln!(f, "{} {line}", now());
        }
    }

    /// A step that took long enough for the window to hang (≥ 150 ms): in the log, so a
    /// slow start can be traced afterwards.
    pub fn slow(what: &str, since: std::time::Instant) {
        let ms = since.elapsed().as_millis();
        if ms >= 150 {
            write(&t!("Slow: {what} took {ms} ms", what = what, ms = ms));
        }
    }

    /// Writes crashes to the log too, so they can be looked into afterwards.
    pub fn catch_panics() {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let thread = std::thread::current().name().unwrap_or("?").to_string();
            write(&format!("ERROR (crash in thread {thread}): {info}"));
            // nothing may stay held for the Mac (Fn, Alt, a mouse drag)
            crate::actions::release_all();
            previous(info);
        }));
    }
}

/// The time of day, the date and the moon, for the clock on the wheel and keys.
pub mod clock {
    use jiff::tz::{Offset, TimeZone};
    use jiff::{Timestamp, ZonedDateTime as Zoned};

    /// A moment in local time.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Local {
        pub year: i64,
        pub month: u32,
        pub day: u32,
        pub hour: u32,
        pub minute: u32,
        pub second: u32,
        /// 0 = Sunday
        pub weekday: u32,
        /// Seconds since 1970 (UTC), for the moon.
        pub unix: i64,
        /// Seconds east of UTC.
        pub offset: i64,
        /// In the Mac's own time zone (summer and winter time follow), not a fixed offset.
        pub mac_zone: bool,
    }

    fn from(t: &Zoned, mac_zone: bool) -> Local {
        // (months, days and so on are never below zero)
        let part = |v: i8| u32::from(v.unsigned_abs());
        Local {
            year: i64::from(t.year()),
            month: part(t.month()),
            day: part(t.day()),
            hour: part(t.hour()),
            minute: part(t.minute()),
            second: part(t.second()),
            weekday: part(t.weekday().to_sunday_zero_offset()),
            unix: t.timestamp().as_second(),
            offset: i64::from(t.offset().seconds()),
            mac_zone,
        }
    }

    /// The moment `unix` in a time zone; out of range: 1970.
    fn zoned(unix: i64, zone: TimeZone) -> Zoned {
        Timestamp::from_second(unix).unwrap_or(Timestamp::UNIX_EPOCH).to_zoned_datetime(zone)
    }

    impl Local {
        pub fn now() -> Local {
            from(&Zoned::now(), true)
        }

        /// A moment in the Mac's own time zone, with the summer or winter time of that day.
        pub fn local_at(unix: i64) -> Local {
            from(&zoned(unix, TimeZone::system()), true)
        }

        /// A moment at a fixed offset from UTC (seconds east); out of range: 1970.
        pub fn at(unix: i64, offset: i64) -> Local {
            let zone = i32::try_from(offset).ok().and_then(|s| Offset::from_seconds(s).ok()).map(TimeZone::fixed).unwrap_or(TimeZone::UTC);
            from(&zoned(unix, zone), false)
        }

        /// The same moment-kind as `self` (Mac zone or fixed offset), at another time.
        fn shifted(&self, unix: i64) -> Local {
            if self.mac_zone { Local::local_at(unix) } else { Local::at(unix, self.offset) }
        }

        fn date(&self) -> Option<jiff::civil::Date> {
            jiff::civil::Date::new(i16::try_from(self.year).ok()?, i8::try_from(self.month).ok()?, i8::try_from(self.day).ok()?).ok()
        }

        /// "14:03"
        pub fn time(&self) -> String {
            format!("{:02}:{:02}", self.hour, self.minute)
        }

        /// "Saturday 21 November" (in the chosen language)
        pub fn date_long(&self) -> String {
            t!("{weekday} {day} {month}", weekday = self.weekday_name(), day = self.day, month = crate::i18n::tr(MONTHS[month_index(self.month)]))
        }

        /// "Sat 21 Nov"
        pub fn date_short(&self) -> String {
            t!("{weekday} {day} {month}", weekday = crate::i18n::tr(WEEKDAYS_SHORT[self.weekday as usize % 7]), day = self.day, month = self.month_short())
        }

        pub fn weekday_name(&self) -> &'static str {
            crate::i18n::tr(WEEKDAYS[self.weekday as usize % 7])
        }

        pub fn month_short(&self) -> &'static str {
            crate::i18n::tr(MONTHS_SHORT[month_index(self.month)])
        }

        /// "14:03:07"
        pub fn time_with_seconds(&self) -> String {
            format!("{:02}:{:02}:{:02}", self.hour, self.minute, self.second)
        }

        /// The ISO week number (weeks start on Monday; week 1 holds the first Thursday).
        pub fn iso_week(&self) -> u32 {
            self.date().map(|d| u32::from(d.iso_week_date().week().unsigned_abs())).unwrap_or(1)
        }

        /// Days since 1970 of this local date (to count days between dates).
        pub fn day_number(&self) -> i64 {
            self.date().and_then(|d| d.to_zoned_datetime(TimeZone::UTC).ok()).map(|z| z.timestamp().as_second().div_euclid(86_400)).unwrap_or(0)
        }
    }

    /// 0..11 for month 1..12 (a bad month shows as January rather than ending the app).
    fn month_index(month: u32) -> usize {
        (month.clamp(1, 12) - 1) as usize
    }

    const WEEKDAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    const WEEKDAYS_SHORT: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    const MONTHS_SHORT: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

    /// Where the moon is in its cycle: 0 new moon, 0.25 first quarter, 0.5 full, 0.75 last quarter.
    pub fn moon_phase(unix: i64) -> f64 {
        // a known new moon: 6 January 2000, 18:14 UTC; one cycle is 29.530588853 days
        const NEW_MOON: f64 = 947_182_440.0;
        const CYCLE: f64 = 29.530_588_853 * 86_400.0;
        ((unix as f64 - NEW_MOON) / CYCLE).rem_euclid(1.0)
    }

    /// The next full or new moon, whichever comes first: ("Volle maan"/"Nieuwe maan",
    /// that moment in local time).
    pub fn next_full_or_new(now: &Local) -> (&'static str, Local) {
        const CYCLE: f64 = 29.530_588_853 * 86_400.0;
        let p = moon_phase(now.unix);
        let (name, to) = if p < 0.5 { (t!("Full moon"), 0.5 - p) } else { (t!("New moon"), 1.0 - p) };
        // in the zone of that day: a switch to summer or winter time in between moves the hour
        (name, now.shifted(now.unix + (to * CYCLE) as i64))
    }

    /// "Volle maan vandaag", "Volle maan morgen", "Volle maan over 3 dagen".
    pub fn moon_next_text(now: &Local) -> (String, String) {
        let (name, at) = next_full_or_new(now);
        let days = at.day_number() - now.day_number();
        let when = match days {
            0 => t!("{name} today", name = name),
            1 => t!("{name} tomorrow", name = name),
            n => t!("{name} in {n} days", name = name, n = n),
        };
        (when, at.date_short())
    }

    /// The same apart, for two lines on a key: ("Volle maan", "over 3 dagen").
    pub fn moon_next_lines(now: &Local) -> (String, String) {
        let (name, at) = next_full_or_new(now);
        let when = match at.day_number() - now.day_number() {
            0 => t!("today").to_string(),
            1 => t!("tomorrow").to_string(),
            n => t!("in {n} days", n = n),
        };
        (name.to_string(), when)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn local_dates_and_weekdays() {
            // 21 November 2026, 10:00 UTC = 11:00 in winter time, a Saturday
            let t = Local::at(1_795_255_200, 3600);
            assert_eq!((t.year, t.month, t.day, t.hour), (2026, 11, 21, 11));
            assert_eq!(t.weekday_name(), "Saturday");
            assert_eq!(t.date_short(), "Sat 21 Nov");
            assert_eq!(Local::at(0, 0).weekday_name(), "Thursday");
        }

        #[test]
        fn the_moon_phase_is_full_and_new_on_known_dates() {
            // full moon 24 November 2026 ~14:53 UTC; new moon 9 November 2026 ~07:02 UTC
            // the average cycle is used: up to about half a day off (0.02 of a cycle)
            assert!((moon_phase(1_795_532_000) - 0.5).abs() < 0.03);
            let new = moon_phase(1_794_207_700);
            assert!(!(0.03..=0.97).contains(&new));
        }

        #[test]
        fn next_full_or_new_moon() {
            // Saturday 21 November 2026, 12:30 in winter time: full moon on Tuesday 24 November
            let now = Local::at(1_795_259_400, 3600);
            assert_eq!(now.day_number(), 1_795_259_400 / 86_400);
            let (text, date) = moon_next_text(&now);
            assert_eq!(text, "Full moon in 3 days");
            assert_eq!(date, "Tue 24 Nov");
        }
    }
}

/// Damaged copies of good input, for the hostile-input tests (AGENTS.md, rule 18): every
/// reader must answer them with an error or a cleaned-up value, never a crash or a hang.
#[cfg(test)]
pub mod hostile {
    /// Cut off at 48 places, 48 bytes changed (to 0xFF, 0, a digit, a brace, a quote),
    /// numbers made absurd, and deep nesting and a very long string added.
    pub fn variants(good: &[u8]) -> Vec<Vec<u8>> {
        let n = good.len().max(1);
        let mut out: Vec<Vec<u8>> = (0..48).map(|i| good[..i * good.len() / 48].to_vec()).collect();
        for i in 0..48 {
            let at = (i * 7919) % n;
            for b in [0xFF, 0x00, b'9', b'{', b'"'] {
                let mut v = good.to_vec();
                if let Some(x) = v.get_mut(at) {
                    *x = b;
                }
                out.push(v);
            }
        }
        let text = String::from_utf8_lossy(good);
        for huge in ["1e309", "-1", "18446744073709551616", "-9223372036854775809", "0.5"] {
            out.push(replace_numbers(&text, huge).into_bytes());
        }
        out.push(format!("{}{}", "[".repeat(100_000), text).into_bytes());
        out.push(text.replacen('"', &format!("\"{}", "x".repeat(1_000_000)), 1).into_bytes());
        out
    }

    fn replace_numbers(text: &str, with: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut in_number = false;
        for c in text.chars() {
            if c.is_ascii_digit() {
                if !in_number {
                    out.push_str(with);
                }
                in_number = true;
            } else {
                in_number = false;
                out.push(c);
            }
        }
        out
    }

    /// Runs `f`; a hang (over 20 s) fails the test as surely as a panic.
    pub fn must_finish(name: &str, f: impl FnOnce() + Send + 'static) {
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            f();
            let _ = tx.send(());
        });
        match rx.recv_timeout(std::time::Duration::from_secs(20)) {
            Ok(()) => {}
            Err(_) if worker.is_finished() => {
                if let Err(e) = worker.join() {
                    std::panic::resume_unwind(e);
                }
            }
            Err(_) => panic!("{name}: hangs on damaged input"),
        }
    }
}
