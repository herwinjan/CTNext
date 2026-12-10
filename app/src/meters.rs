//! What the meter keys show: the Mac's processor and graphics load, its memory in use
//! (with the memory pressure) and its battery (charging or not, plugged in or not).
//! Read when a meter is drawn, at most once a second (the battery every 20 seconds).

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A reading for a meter: its value ("12%"), a line about it ("charging · plugged in",
/// "" for none), how full its bar is (0..1) and, when it says more than the value, how
/// bad it is (0 fine, 1 watch it, 2 bad) for the colour of the bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub text: String,
    pub detail: String,
    pub fraction: f32,
    pub severity: Option<u8>,
}

/// The battery as macOS says it.
#[derive(Clone, Debug, PartialEq)]
pub struct Battery {
    pub percent: u8,
    /// On the power adapter.
    pub plugged: bool,
    pub state: Charge,
    /// "3:52" (hours:minutes), when macOS has an estimate.
    pub remaining: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Charge {
    Charging,
    Discharging,
    Full,
    /// On the adapter, but not charging (macOS holds it at a level, say).
    NotCharging,
}

#[derive(Default)]
struct State {
    system: Option<sysinfo::System>,
    cpu: Option<(Instant, f32)>,
    gpu: Option<(Instant, Option<f32>)>,
    memory: Option<(Instant, f32)>,
    pressure: Option<(Instant, Option<u8>)>,
    battery: Option<(Instant, Option<Battery>)>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// How long a reading is used again before it is read anew.
const FRESH: Duration = Duration::from_millis(900);
const BATTERY_FRESH: Duration = Duration::from_secs(20);

/// A value read at most every `fresh`, kept in `slot`.
fn cached<T: Clone>(slot: &mut Option<(Instant, T)>, fresh: Duration, read: impl FnOnce() -> T) -> T {
    let now = Instant::now();
    if let Some((at, v)) = slot
        && now.saturating_duration_since(*at) < fresh
    {
        return v.clone();
    }
    let v = read();
    *slot = Some((now, v.clone()));
    v
}

fn percent(f: f32) -> String {
    format!("{:.0}%", f * 100.0)
}

/// What meter `what` ("cpu", "gpu", "memory", "battery") shows now. None: the Mac has
/// none to give (no battery; a graphics chip that does not say its load).
pub fn reading(what: &str) -> Option<Reading> {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let s = guard.get_or_insert_with(State::default);
    match what {
        "cpu" => {
            // (macOS refused to be asked: no readings, the key says so)
            if s.system.is_none() {
                s.system = Some(sysinfo::System::new().ok()?);
            }
            let sys = s.system.as_mut()?;
            let load = cached(&mut s.cpu, FRESH, || {
                // (the load since the last look: the first look says little, the next ones do)
                sys.refresh_cpu_usage();
                (sys.global_cpu_usage() / 100.0).clamp(0.0, 1.0)
            });
            Some(Reading { text: percent(load), detail: String::new(), fraction: load, severity: None })
        }
        "gpu" => {
            let load = cached(&mut s.gpu, FRESH, gpu_now)?;
            Some(Reading { text: percent(load), detail: String::new(), fraction: load, severity: None })
        }
        "memory" => {
            if s.system.is_none() {
                s.system = Some(sysinfo::System::new().ok()?);
            }
            let sys = s.system.as_mut()?;
            let used = cached(&mut s.memory, FRESH, || {
                sys.refresh_memory();
                let total = sys.total_memory();
                if total == 0 { 0.0 } else { (sys.used_memory() as f64 / total as f64).clamp(0.0, 1.0) as f32 }
            });
            let level = cached(&mut s.pressure, FRESH, pressure_now);
            let (detail, severity) = match level {
                Some(2) => (t!("pressure: warning").to_string(), Some(1)),
                Some(4) => (t!("pressure: critical").to_string(), Some(2)),
                Some(_) => (t!("pressure: normal").to_string(), Some(0)),
                None => (String::new(), None),
            };
            Some(Reading { text: percent(used), detail, fraction: used, severity })
        }
        "battery" => {
            let b = cached(&mut s.battery, BATTERY_FRESH, battery_now)?;
            Some(battery_reading(&b))
        }
        _ => None,
    }
}

/// A meter's name on its key ("processor").
pub fn name(what: &str) -> &'static str {
    match what {
        "cpu" => t!("processor"),
        "gpu" => t!("graphics"),
        "memory" => t!("memory"),
        "battery" => t!("battery"),
        _ => "",
    }
}

/// The battery as macOS says it now (read at most every 20 seconds); None without one.
pub fn battery() -> Option<Battery> {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let s = guard.get_or_insert_with(State::default);
    cached(&mut s.battery, BATTERY_FRESH, battery_now)
}

/// The battery as a meter: its charge, then what it does and where its power comes from.
pub fn battery_reading(b: &Battery) -> Reading {
    let state = match b.state {
        Charge::Charging => t!("charging"),
        Charge::Discharging => t!("discharging"),
        Charge::Full => t!("full"),
        Charge::NotCharging => t!("not charging"),
    };
    let detail = match (&b.remaining, b.plugged) {
        (Some(left), false) => format!("{state} · {left}"),
        (_, true) => format!("{state} · {}", t!("plugged in")),
        (None, false) => state.to_string(),
    };
    let fraction = f32::from(b.percent) / 100.0;
    // (on the adapter nothing is wrong; on the battery: low is a warning, very low bad)
    let severity = if b.plugged {
        0
    } else if b.percent <= 10 {
        2
    } else if b.percent <= 25 {
        1
    } else {
        0
    };
    let text = if b.state == Charge::Charging { format!("{}% ⚡", b.percent) } else { format!("{}%", b.percent) };
    Reading { text, detail, fraction, severity: Some(severity) }
}

/// The battery from `pmset -g batt` (part of macOS). None on a Mac without a battery.
fn battery_now() -> Option<Battery> {
    let out = std::process::Command::new("pmset").args(["-g", "batt"]).output().ok()?;
    battery_of(&String::from_utf8_lossy(&out.stdout))
}

/// "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=…) 85%; discharging; 4:12
/// remaining" → 85%, not plugged in, discharging, 4:12 left.
pub fn battery_of(text: &str) -> Option<Battery> {
    let plugged = text.lines().next().is_some_and(|l| l.contains("'AC Power'"));
    let line = text.lines().find(|l| l.contains("InternalBattery"))?;
    let at = line.find('%')?;
    let digits: String = line[..at].chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
    let percent: u8 = digits.parse().ok().filter(|p: &u8| *p <= 100)?;
    let parts: Vec<String> = line[at + 1..].split(';').map(|p| p.trim().to_lowercase()).collect();
    let state_word = parts.get(1).map(String::as_str).unwrap_or("");
    let state = if state_word.starts_with("discharging") {
        Charge::Discharging
    } else if state_word.starts_with("charging") || state_word.starts_with("finishing charge") {
        Charge::Charging
    } else if state_word.starts_with("charged") {
        Charge::Full
    } else if plugged {
        Charge::NotCharging
    } else {
        Charge::Discharging
    };
    let remaining = parts
        .get(2)
        .and_then(|p| p.split_whitespace().next())
        .filter(|t| t.contains(':') && t.chars().all(|c| c.is_ascii_digit() || c == ':') && *t != "0:00")
        .map(String::from);
    Some(Battery { percent, plugged, state, remaining })
}

/// The memory pressure macOS reports (1 normal, 2 warning, 4 critical).
fn pressure_now() -> Option<u8> {
    let out = std::process::Command::new("sysctl").args(["-n", "kern.memorystatus_vm_pressure_level"]).output().ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

/// The graphics chip's load from `ioreg` (part of macOS): its "Device Utilization %".
fn gpu_now() -> Option<f32> {
    let out = std::process::Command::new("ioreg").args(["-r", "-d", "1", "-w", "0", "-c", "IOAccelerator"]).output().ok()?;
    gpu_of(&String::from_utf8_lossy(&out.stdout))
}

/// `"Device Utilization %"=14` → 0.14; the busiest chip when there are more.
pub fn gpu_of(text: &str) -> Option<f32> {
    const KEY: &str = "\"Device Utilization %\"=";
    text.match_indices(KEY)
        .filter_map(|(i, _)| {
            let rest = &text[i + KEY.len()..];
            let digits: String = rest.chars().take_while(char::is_ascii_digit).take(3).collect();
            digits.parse::<u32>().ok().filter(|v| *v <= 100)
        })
        .max()
        .map(|v| v as f32 / 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The battery line of macOS gives the charge, what the battery does and whether it
    /// is on the adapter; a Mac without a battery, or a damaged line, gives none.
    #[test]
    fn the_battery_is_read_from_what_macos_says() {
        let on_battery = "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=4653155)\t85%; discharging; 4:12 remaining present: true\n";
        let b = battery_of(on_battery).unwrap();
        assert_eq!((b.percent, b.plugged, b.state, b.remaining.as_deref()), (85, false, Charge::Discharging, Some("4:12")));
        let charging = "Now drawing from 'AC Power'\n -InternalBattery-0 (id=4653155)\t7%; charging; 1:02 remaining present: true\n";
        let b = battery_of(charging).unwrap();
        assert_eq!((b.percent, b.plugged, b.state), (7, true, Charge::Charging));
        let held = "Now drawing from 'AC Power'\n -InternalBattery-0 (id=1)\t80%; AC attached; not charging present: true\n";
        assert_eq!(battery_of(held).unwrap().state, Charge::NotCharging);
        let full = "Now drawing from 'AC Power'\n -InternalBattery-0 (id=1)\t100%; charged; 0:00 remaining present: true\n";
        let b = battery_of(full).unwrap();
        assert_eq!((b.state, b.remaining), (Charge::Full, None));
        let no_estimate = "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=1)\t50%; discharging; (no estimate) present: true\n";
        assert_eq!(battery_of(no_estimate).unwrap().remaining, None);
        assert_eq!(battery_of("Now drawing from 'AC Power'\n"), None, "a Mac without a battery");
        assert_eq!(battery_of(" -InternalBattery-0 (id=1)\t250%; charging"), None);
        assert_eq!(battery_of(" -InternalBattery-0 (id=1)\t%; charging"), None);
        assert!(battery_of(" -InternalBattery-0 (id=1)\t50%").is_some(), "cut off after the charge");
    }

    /// Low on the battery is a warning, very low bad; on the adapter nothing is wrong.
    #[test]
    fn a_low_battery_is_shown_as_such_only_off_the_adapter() {
        let b = |percent, plugged| Battery { percent, plugged, state: Charge::Discharging, remaining: None };
        assert_eq!(battery_reading(&b(80, false)).severity, Some(0));
        assert_eq!(battery_reading(&b(20, false)).severity, Some(1));
        assert_eq!(battery_reading(&b(5, false)).severity, Some(2));
        assert_eq!(battery_reading(&b(5, true)).severity, Some(0));
    }

    /// The graphics load is the busiest chip's; damaged or missing numbers give none.
    #[test]
    fn the_graphics_load_is_read_from_ioreg() {
        assert_eq!(gpu_of("\"Renderer Utilization %\"=13,\"Device Utilization %\"=14,"), Some(0.14));
        assert_eq!(gpu_of("\"Device Utilization %\"=3 x \"Device Utilization %\"=40"), Some(0.40));
        assert_eq!(gpu_of("\"Device Utilization %\"=999"), None);
        assert_eq!(gpu_of("\"Device Utilization %\"="), None);
        assert_eq!(gpu_of(""), None);
    }
}
