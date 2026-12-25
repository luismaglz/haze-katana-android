//! Playing in time: which keys matched which notes. Ported from Bach to Basics (see NOTICE) and
//! extended with timing and a score per bar.
//!
//! A note is correct when its key goes down within [`WINDOW`] of its start, before or after. A
//! note nobody played is missed; a key that matches nothing is wrong. Notes of the hand the app
//! plays are followed but not scored, so playing along with them costs nothing.

use crate::hands::Hand;
use std::collections::BTreeMap;

/// Seconds of real time, whatever the tempo.
pub const WINDOW: f64 = 0.3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub correct: u32,
    pub missed: u32,
    pub wrong: u32,
}

impl Tally {
    /// 0..=100; None when there was nothing to play.
    pub fn percent(self) -> Option<u32> {
        let all = self.correct + self.missed + self.wrong;
        (all > 0).then(|| (self.correct as f64 / all as f64 * 100.0).round() as u32)
    }
}

/// One pass through a song or a section.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub total: Tally,
    /// wrong keys belong to no hand, so they are only in `total` and `bars`
    pub left: Tally,
    pub right: Tally,
    pub bars: BTreeMap<usize, Tally>,
    /// seconds off the beat of every correct note, late is positive
    offsets: Vec<f64>,
}

impl Report {
    fn each(&mut self, hand: Hand, bar: usize, f: impl Fn(&mut Tally)) {
        f(&mut self.total);
        f(match hand {
            Hand::Left => &mut self.left,
            Hand::Right => &mut self.right,
        });
        f(self.bars.entry(bar).or_default());
    }

    pub(crate) fn hit(&mut self, hand: Hand, bar: usize, offset: Option<f64>) {
        self.each(hand, bar, |t| t.correct += 1);
        self.offsets.extend(offset);
    }

    pub(crate) fn miss(&mut self, hand: Hand, bar: usize) {
        self.each(hand, bar, |t| t.missed += 1);
    }

    pub(crate) fn wrong(&mut self, bar: usize) {
        self.total.wrong += 1;
        self.bars.entry(bar).or_default().wrong += 1;
    }

    /// Mean distance from the beat in seconds: positive drags, negative rushes.
    pub fn drift(&self) -> Option<f64> {
        let n = self.offsets.len();
        (n > 0).then(|| self.offsets.iter().sum::<f64>() / n as f64)
    }

    /// How uneven the playing is: standard deviation around [`Report::drift`], in seconds.
    pub fn unevenness(&self) -> Option<f64> {
        let mean = self.drift()?;
        let sum: f64 = self.offsets.iter().map(|o| (o - mean).powi(2)).sum();
        Some((sum / self.offsets.len() as f64).sqrt())
    }

    /// Up to `n` bars most worth repeating, worst first. Clean bars are never in it.
    pub fn weakest(&self, n: usize) -> Vec<usize> {
        let mut bars: Vec<(u32, u32, usize)> = self
            .bars
            .iter()
            .filter(|(_, t)| t.missed + t.wrong > 0)
            .map(|(b, t)| (t.percent().unwrap_or(0), u32::MAX - t.missed - t.wrong, *b))
            .collect();
        bars.sort();
        bars.into_iter().take(n).map(|b| b.2).collect()
    }
}

struct Expected {
    key: u8,
    hand: Hand,
    bar: usize,
    at: f64,
    hit: bool,
    scored: bool,
}

struct Press {
    key: u8,
    bar: usize,
    at: f64,
}

/// All times are seconds of real time and may not go backwards.
#[derive(Default)]
pub struct Scorer {
    expected: Vec<Expected>,
    /// keys that came before their note, or are wrong
    unmatched: Vec<Press>,
    report: Report,
}

impl Scorer {
    /// A note of the song is due at `at`.
    pub fn note(&mut self, key: u8, hand: Hand, bar: usize, at: f64, scored: bool) {
        let mut e = Expected {
            key,
            hand,
            bar,
            at,
            hit: false,
            scored,
        };
        let early = |p: &Press| p.key == key && (at - p.at).abs() <= WINDOW;
        if let Some(i) = self.unmatched.iter().position(early) {
            let p = self.unmatched.remove(i);
            Self::hit(&mut self.report, &mut e, p.at);
        }
        self.expected.push(e);
    }

    /// The player pressed a key.
    pub fn press(&mut self, key: u8, bar: usize, at: f64) {
        self.advance(at);
        let off = |e: &Expected| (at - e.at).abs();
        let best = self
            .expected
            .iter_mut()
            .filter(|e| !e.hit && e.key == key && off(e) <= WINDOW)
            .min_by(|a, b| off(a).total_cmp(&off(b)));
        match best {
            Some(e) => Self::hit(&mut self.report, e, at),
            None => self.unmatched.push(Press { key, bar, at }),
        }
    }

    fn hit(report: &mut Report, e: &mut Expected, at: f64) {
        e.hit = true;
        if e.scored {
            report.hit(e.hand, e.bar, Some(at - e.at));
        }
    }

    /// Settle everything whose window has closed.
    pub fn advance(&mut self, now: f64) {
        let report = &mut self.report;
        self.unmatched.retain(|p| {
            let open = now - p.at <= WINDOW;
            if !open {
                report.wrong(p.bar);
            }
            open
        });
        self.expected.retain(|e| {
            let open = now - e.at <= WINDOW;
            if !open && !e.hit && e.scored {
                report.miss(e.hand, e.bar);
            }
            open
        });
    }

    /// End of a pass. A key pressed just now may be early for the next pass, so it is kept;
    /// `f64::INFINITY` settles everything.
    pub fn finish(&mut self, now: f64) -> Report {
        self.advance(now);
        for e in self.expected.drain(..) {
            if !e.hit && e.scored {
                self.report.miss(e.hand, e.bar);
            }
        }
        std::mem::take(&mut self.report)
    }

    /// The pass so far.
    pub fn report(&self) -> &Report {
        &self.report
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Hand::{Left as L, Right as R};

    fn t(correct: u32, missed: u32, wrong: u32) -> Tally {
        Tally {
            correct,
            missed,
            wrong,
        }
    }

    /// (key, at) of right-hand notes and of presses, in order of time.
    fn run(notes: &[(u8, f64)], presses: &[(u8, f64)]) -> Tally {
        let mut s = Scorer::default();
        let mut all: Vec<_> = notes.iter().map(|n| (n.1, false, n.0)).collect();
        all.extend(presses.iter().map(|p| (p.1, true, p.0)));
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (at, press, key) in all {
            s.advance(at);
            if press {
                s.press(key, 0, at)
            } else {
                s.note(key, R, 0, at, true)
            }
        }
        s.finish(f64::INFINITY).total
    }

    #[test]
    fn a_key_within_the_window_counts_before_and_after() {
        assert_eq!(run(&[(60, 1.0)], &[(60, 1.2)]), t(1, 0, 0));
        assert_eq!(run(&[(60, 1.0)], &[(60, 0.9)]), t(1, 0, 0));
    }

    #[test]
    fn outside_the_window_it_is_wrong_and_the_note_missed() {
        assert_eq!(run(&[(60, 1.0)], &[(60, 0.5)]), t(0, 1, 1));
        assert_eq!(run(&[(60, 1.0)], &[(60, 1.4)]), t(0, 1, 1));
        assert_eq!(run(&[(60, 1.0)], &[(61, 1.0)]), t(0, 1, 1));
    }

    #[test]
    fn a_note_is_hit_once() {
        assert_eq!(run(&[(60, 1.0)], &[(60, 1.0), (60, 1.05)]), t(1, 0, 1));
    }

    #[test]
    fn a_repeated_key_goes_to_the_closest_note() {
        let n = [(60, 1.0), (60, 1.2)];
        assert_eq!(run(&n, &[(60, 1.19), (60, 1.21)]), t(2, 0, 0));
    }

    #[test]
    fn a_chord_is_scored_note_by_note() {
        let c = [(60, 1.0), (64, 1.0), (67, 1.0)];
        let r = run(&c, &[(60, 1.01), (64, 1.02)]);
        assert_eq!((r, r.percent()), (t(2, 1, 0), Some(67)));
    }

    #[test]
    fn playing_along_with_the_other_hand_is_free() {
        let mut s = Scorer::default();
        s.note(72, R, 0, 1.0, true);
        s.note(48, L, 0, 1.0, false);
        s.press(72, 0, 1.0);
        s.press(48, 0, 1.0);
        let r = s.finish(f64::INFINITY);
        assert_eq!(
            (r.total, r.left, r.right),
            (t(1, 0, 0), t(0, 0, 0), t(1, 0, 0))
        );
    }

    #[test]
    fn nothing_played_has_no_percent() {
        assert_eq!(Report::default().total.percent(), None);
        assert_eq!(Report::default().drift(), None);
    }

    #[test]
    fn timing_tells_dragging_from_unevenness() {
        let mut s = Scorer::default();
        for i in 0..4 {
            let at = i as f64;
            s.note(60, R, 0, at, true);
            s.press(60, 0, at + if i % 2 == 0 { 0.05 } else { 0.15 });
        }
        let r = s.finish(f64::INFINITY);
        assert!((r.drift().unwrap() - 0.1).abs() < 1e-9);
        assert!((r.unevenness().unwrap() - 0.05).abs() < 1e-9);
    }

    #[test]
    fn the_weakest_bars_come_first_and_clean_ones_never() {
        let mut r = Report::default();
        r.hit(R, 0, None);
        r.hit(R, 1, None);
        r.miss(R, 1);
        r.miss(R, 2);
        r.wrong(3);
        r.miss(L, 3);
        assert_eq!(r.weakest(9), [3, 2, 1]);
        assert_eq!(r.weakest(1), [3]);
    }

    #[test]
    fn a_key_just_before_the_next_pass_belongs_to_it() {
        let mut s = Scorer::default();
        s.press(60, 0, 9.9);
        assert_eq!(s.finish(10.0).total, t(0, 0, 0));
        s.note(60, R, 0, 10.0, true);
        assert_eq!(s.finish(f64::INFINITY).total, t(1, 0, 0));
    }
}
