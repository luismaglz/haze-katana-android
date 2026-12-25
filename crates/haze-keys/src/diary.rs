//! How much was played on which day. Stays on this computer.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// A pause longer than this is not practice.
const PAUSE: f64 = 15.0;
/// Days on the chart.
pub const SHOWN: u32 = 14;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Day {
    pub seconds: f64,
    pub notes: u32,
    /// steps of lessons and exercises
    pub passed: u32,
    /// notes found by ear or read
    pub found: u32,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Diary {
    /// by days since 1970, local time
    days: BTreeMap<u32, Day>,
    #[serde(skip)]
    pub path: Option<PathBuf>,
    #[serde(skip)]
    last: Option<f64>,
}

/// Seconds since 1970 as the clock on the wall shows them.
fn wall() -> f64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.map_or(0.0, |d| d.as_secs_f64());
    #[cfg(unix)]
    let shift = {
        let t = now as libc::time_t;
        // SAFETY: both pointers are to values on this stack.
        unsafe {
            let mut tm = std::mem::zeroed::<libc::tm>();
            if libc::localtime_r(&t, &mut tm).is_null() {
                0.0
            } else {
                tm.tm_gmtoff as f64
            }
        }
    };
    #[cfg(not(unix))]
    let shift = 0.0;
    now + shift
}

pub fn today() -> u32 {
    (wall() / 86_400.0) as u32
}

/// 0 = Monday. The first of January 1970 was a Thursday.
pub fn weekday(day: u32) -> usize {
    (day as usize + 3) % 7
}

impl Diary {
    pub fn day(&self, day: u32) -> Day {
        self.days.get(&day).copied().unwrap_or_default()
    }

    pub fn now(&mut self) -> &mut Day {
        self.days.entry(today()).or_default()
    }

    /// For pictures: a fortnight of somebody else.
    pub fn sample(&mut self, today: u32) {
        for (i, m) in [12, 25, 0, 18, 30, 8, 0, 0, 22, 15, 35, 20, 28, 17]
            .iter()
            .enumerate()
        {
            let d = self.days.entry(today + 1 + i as u32 - SHOWN).or_default();
            (d.seconds, d.notes, d.passed, d.found) = (*m as f64 * 60.0, *m, 3, 21);
        }
    }

    /// A key went down.
    pub fn note(&mut self) {
        self.note_at(wall());
    }

    fn note_at(&mut self, now: f64) {
        let gap = self.last.replace(now).map_or(0.0, |l| now - l);
        let d = self.days.entry((now / 86_400.0) as u32).or_default();
        d.notes += 1;
        if (0.0..=PAUSE).contains(&gap) {
            d.seconds += gap;
        }
    }

    /// Days in a row up to `today`; today itself may still be empty.
    pub fn streak(&self, today: u32) -> u32 {
        let played = |d: u32| self.day(d).notes > 0;
        let from = if played(today) { 0 } else { 1 };
        (from..=today).take_while(|i| played(today - i)).count() as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pauses_are_not_practice_and_days_in_a_row_count() {
        let mut d = Diary::default();
        let day = 86_400.0 * 100.0;
        for t in [0.0, 1.0, 3.0, 500.0, 501.0] {
            d.note_at(day + t);
        }
        assert_eq!((d.day(100).seconds, d.day(100).notes), (4.0, 5));
        d.note_at(day + 86_400.0);
        assert_eq!((d.streak(101), d.streak(102), d.streak(103)), (2, 2, 0));
        assert_eq!(weekday(0), 3);
        assert!(today() > 20_000);
    }
}
