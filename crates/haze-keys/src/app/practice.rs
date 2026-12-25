//! The Practice page: exercises made to order, notes by ear and from the staff, the diary.

use super::*;
use crate::{diary, drills};

/// Keys asked for: the first five, the white ones, all.
const RANGES: usize = 3;

pub(super) struct Quiz {
    /// 0 by ear, 1 from the staff
    kind: usize,
    range: usize,
    asked: Option<u8>,
    /// a wrong key was already pressed for this one
    missed: bool,
    right: u32,
    all: u32,
    /// answered, the next one comes by itself
    rest: slint::Timer,
    seed: u64,
}

impl Default for Quiz {
    fn default() -> Quiz {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        Quiz {
            kind: 0,
            range: 0,
            asked: None,
            missed: false,
            right: 0,
            all: 0,
            rest: slint::Timer::default(),
            seed: now.map_or(1, |d| d.as_nanos() as u64) | 1,
        }
    }
}

impl Quiz {
    /// Another key than the last one.
    fn next(&mut self) -> u8 {
        let keys: Vec<u8> = match (self.kind, self.range) {
            (_, 0) => vec![60, 62, 64, 65, 67],
            (0, r) => (60..=72)
                .filter(|k| r == 2 || !draw::is_black(*k))
                .collect(),
            // both staves with two lines more
            (_, r) => (40..=81)
                .filter(|k| r == 2 || !draw::is_black(*k))
                .collect(),
        };
        loop {
            // xorshift: nobody bets on it
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 7;
            self.seed ^= self.seed << 17;
            let k = keys[(self.seed >> 8) as usize % keys.len()];
            if Some(k) != self.asked {
                return k;
            }
        }
    }

    /// By ear any octave will do: the name is what counts.
    fn fits(&self, key: u8) -> bool {
        self.asked.is_some_and(|a| match self.kind {
            0 => a % 12 == key % 12,
            _ => a == key,
        })
    }
}

/// Steps of the staff above the middle C; a black key is written as the white one with a sharp.
pub(super) fn staff(key: u8) -> (i32, bool) {
    let white = [0, 0, 1, 1, 2, 3, 3, 4, 4, 5, 5, 6][key as usize % 12];
    ((key as i32 / 12 - 5) * 7 + white, draw::is_black(key))
}

impl App {
    pub(super) fn wire_practice(&self, ui: &KeysWindow) {
        let v = Practice::get(ui);
        v.on_drill_set(|kind, key, mode| {
            with(|a| {
                a.drill = (
                    kind.clamp(0, 3) as usize,
                    key.rem_euclid(12) as u8,
                    mode.clamp(0, 2) as usize,
                );
                a.show_practice();
            })
        });
        v.on_drill_started(|| with(|a| a.open_drill()));
        v.on_quiz_set(|kind, range| {
            with(|a| {
                a.end_quiz();
                a.quiz.kind = kind.clamp(0, 1) as usize;
                a.quiz.range = range.clamp(0, RANGES as i32 - 1) as usize;
                (a.quiz.right, a.quiz.all) = (0, 0);
                a.show_quiz("");
            })
        });
        v.on_quiz_toggled(|| {
            with(|a| {
                if a.quiz.asked.is_some() {
                    a.end_quiz();
                    a.show_quiz("");
                } else {
                    (a.quiz.right, a.quiz.all) = (0, 0);
                    a.ask();
                }
            })
        });
        v.on_quiz_again(|| with(|a| a.sound_question()));
        v.on_quiz_skipped(|| {
            with(|a| {
                let Some(k) = a.quiz.asked else { return };
                if !a.quiz.rest.running() {
                    a.quiz.all += 1;
                    a.answered(&fill("It was {}", &[note_name(k)]), k);
                }
            })
        });
    }

    fn open_drill(&mut self) {
        let (kind, key, mode) = self.drill;
        let mut l = Lesson::new(
            &format!("drill/{kind}/{key}/{mode}"),
            &self.drill_name(),
            "Exercise",
            0,
            drills::song(kind, key, mode),
        );
        l.group = DRILL;
        self.progress.arrange(&mut l);
        // one place is enough: the marks are in the progress file
        let i = match self.lessons.iter().position(|l| l.group == DRILL) {
            Some(i) => {
                self.lessons[i] = l;
                i
            }
            None => {
                self.lessons.push(l);
                self.lessons.len() - 1
            }
        };
        self.covers.clear();
        self.open(i);
        self.go_to(LEARN);
    }

    fn drill_name(&self) -> String {
        let (kind, key, mode) = self.drill;
        let mode = t(drills::MODES[mode]).to_lowercase();
        format!("{}, {} {mode}", t(drills::KINDS[kind]), note_name(key))
    }

    // ---- by ear and from the staff

    fn ask(&mut self) {
        let next = self.quiz.next();
        self.quiz.asked = Some(next);
        self.quiz.missed = false;
        self.held = [None; 128];
        self.show_keys();
        self.show_quiz(match self.quiz.kind {
            0 => t("First C, then the note to find"),
            _ => t("Play this note"),
        });
        self.sound_question();
    }

    /// The question by ear: C to compare with, then the note.
    fn sound_question(&mut self) {
        let Some(k) = self.quiz.asked.filter(|_| self.quiz.kind == 0) else {
            return;
        };
        let note = |start, end, key| Note {
            start,
            end,
            key,
            velocity: 84,
            hand: Hand::Right,
        };
        let notes = vec![note(0.0, 0.7, 60), note(0.8, 2.0, k)];
        self.send(Cmd::Start {
            song: std::sync::Arc::new(songs::song("", notes, 4, 100.0)),
            setup: Setup::default(),
            count: 0,
            click: false,
        });
    }

    /// The answer is shown for a moment, then the next question.
    fn answered(&mut self, say: &str, key: u8) {
        self.held[key as usize & 127] = Some(Verdict::Good);
        self.show_keys();
        self.show_quiz(say);
        self.quiz.rest.start(
            slint::TimerMode::SingleShot,
            Duration::from_millis(1100),
            || {
                with(|a| {
                    if a.page == PRACTICE && a.quiz.asked.is_some() {
                        a.ask();
                    }
                })
            },
        );
    }

    /// A key went down while a question waits. Returns its colour.
    pub(super) fn answer(&mut self, key: u8) -> Option<Verdict> {
        if self.page != PRACTICE || self.quiz.asked.is_none() || self.quiz.rest.running() {
            return None;
        }
        if !self.quiz.fits(key) {
            // only the first try counts
            self.quiz.missed = true;
            self.show_quiz(&fill("That was {}, try again", &[note_name(key)]));
            return Some(Verdict::Bad);
        }
        self.quiz.all += 1;
        self.quiz.right += !self.quiz.missed as u32;
        self.diary.now().found += 1;
        self.answered(&fill("Yes, {}", &[note_name(key)]), key);
        self.show_diary();
        Some(Verdict::Good)
    }

    /// For pictures: always the same question.
    pub(super) fn quiz_scene(&mut self) {
        (self.quiz.kind, self.quiz.range) = (1, 2);
        self.quiz.asked = Some(66);
        (self.quiz.right, self.quiz.all) = (7, 9);
        self.show_quiz(t("Play this note"));
    }

    pub(super) fn end_quiz(&mut self) {
        self.quiz.rest.stop();
        if self.quiz.asked.take().is_some() {
            self.send(Cmd::Stop);
            self.held = [None; 128];
            self.show_quiz("");
        }
    }

    fn show_quiz(&self, say: &str) {
        let ui = self.ui();
        let v = Practice::get(&ui);
        let q = &self.quiz;
        v.set_quiz(q.kind as i32);
        v.set_range(q.range as i32);
        v.set_asking(q.asked.is_some());
        v.set_say(say.into());
        v.set_score(match q.all {
            0 => "".into(),
            n => format!("{} / {n}", q.right).into(),
        });
        let (at, sharp) = q.asked.map_or((0, false), staff);
        v.set_staff(at);
        v.set_sharp(sharp);
    }

    // ---- everything else on the page

    pub(super) fn show_practice(&self) {
        let ui = self.ui();
        let v = Practice::get(&ui);
        let (kind, key, mode) = self.drill;
        v.set_kinds(model(drills::KINDS.map(|n| t(n).into()).to_vec()));
        v.set_modes(model(drills::MODES.map(|n| t(n).into()).to_vec()));
        v.set_keys(model((0..12).map(|k| note_name(k).into()).collect()));
        v.set_kind(kind as i32);
        v.set_key(key as i32);
        v.set_mode(mode as i32);
        v.set_drill(self.drill_name().into());
        self.show_quiz("");
        self.show_diary();
    }

    fn show_diary(&self) {
        let ui = self.ui();
        let v = Practice::get(&ui);
        let today = diary::today();
        let minutes = |s: f64| (s / 60.0).round() as i32;
        let days = (today + 1 - diary::SHOWN..=today).map(|d| (d, self.diary.day(d)));
        let days: Vec<_> = days.collect();
        // a quarter of an hour fills the chart when every day is shorter
        let top = days.iter().fold(900.0, |m: f64, d| m.max(d.1.seconds));
        let names = if lang::polish() {
            ["pn", "wt", "śr", "cz", "pt", "so", "nd"]
        } else {
            ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
        };
        let bars = days.iter().map(|(d, day)| DayBar {
            name: names[diary::weekday(*d)].into(),
            minutes: minutes(day.seconds),
            part: (day.seconds / top) as f32,
        });
        v.set_days(model(bars.collect()));
        let now = self.diary.day(today);
        v.set_minutes(minutes(now.seconds));
        v.set_streak(self.diary.streak(today) as i32);
        v.set_passed(now.passed as i32);
        v.set_found(now.found as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn questions_fit_their_range_and_the_staff() {
        assert_eq!((staff(60), staff(61)), ((0, false), (0, true)));
        assert_eq!((staff(81).0, staff(40).0, staff(59).0), (12, -12, -1));
        let mut q = Quiz::default();
        for kind in 0..2 {
            for range in 0..RANGES {
                (q.kind, q.range) = (kind, range);
                for _ in 0..300 {
                    let k = q.next();
                    assert_ne!(Some(k), q.asked);
                    assert!(range == 2 || !draw::is_black(k));
                    assert!((draw::LOW..=draw::HIGH).contains(&k));
                    q.asked = Some(k);
                    assert!(q.fits(k) && !q.fits(k + 1));
                    assert_eq!(q.fits(k + 12), kind == 0);
                }
            }
        }
    }
}
