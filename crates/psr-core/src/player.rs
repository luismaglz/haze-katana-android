//! Moves through a song: plays the app's part, waits for or scores the player's.
//!
//! There is no clock and no thread. The owner calls [`Player::advance`] with the real time that
//! passed, sleeps for [`Player::next_in`], and passes keys to [`Player::press`] after advancing
//! to the moment they came. While the song waits, `next_in` is None: nothing to wake up for.
//!
//! The rules of the wait mode are ported from Bach to Basics (see NOTICE).

use crate::hands::{Hand, TOGETHER};
use crate::score::{Report, Scorer, WINDOW};
use crate::song::Song;
use std::sync::Arc;

/// A key pressed up to this long before the song gets there still counts in the wait mode.
const EARLY: f64 = 0.15;
/// A right key pressed even earlier moves the song on to its note, over at most this many seconds:
/// someone who plays ahead of a slow tempo is not wrong. Not over a long solo of the app.
const CATCH_UP: f64 = 2.0;
/// A held note may be let go this early (seconds, or this part of its length).
const LET_GO: (f64, f64) = (0.15, 0.25);
/// Rounding of times.
const EPS: f64 = 1e-6;
const SPEED: (f64, f64) = (0.1, 2.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// the app plays everything
    Listen,
    /// the song stops at each note of the player until it is played
    Wait,
    /// the song goes on; the player is scored
    Along,
}

/// What the player plays; the app plays the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    One(Hand),
    Both,
}

/// Raises the tempo of a loop after a clean pass and lowers it after a bad one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trainer {
    pub step: f64,
    pub goal: f64,
}

impl Trainer {
    const CLEAN: u32 = 90;
    const BAD: u32 = 60;
    const SLOWEST: f64 = 0.3;

    fn next(self, speed: f64, report: &Report) -> f64 {
        match report.total.percent() {
            Some(p) if p >= Self::CLEAN => (speed + self.step).min(self.goal.max(speed)),
            Some(p) if p < Self::BAD => (speed - self.step).max(Self::SLOWEST.min(speed)),
            _ => speed,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    pub mode: Mode,
    pub part: Part,
    /// 1.0 is the written tempo
    pub speed: f64,
    /// seconds of the song, see [`Song::section`]; None: all of it
    pub section: Option<(f64, f64)>,
    pub looping: bool,
    /// the wait mode also asks for notes that should still be held
    pub hold: bool,
    pub trainer: Option<Trainer>,
}

impl Default for Setup {
    fn default() -> Self {
        Setup {
            mode: Mode::Listen,
            part: Part::Both,
            speed: 1.0,
            section: None,
            looping: false,
            hold: false,
            trainer: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Out {
    /// the app's own notes, to be sent to the keyboard
    On {
        key: u8,
        velocity: u8,
        hand: Hand,
    },
    Off {
        key: u8,
        hand: Hand,
    },
    /// stopped until [`Player::waiting`] is empty
    Waiting,
    /// a pass is over (not in [`Mode::Listen`])
    Pass(Report),
    Finished,
}

struct Sounding {
    key: u8,
    hand: Hand,
    end: f64,
}

#[derive(Clone, Copy)]
struct Target {
    key: u8,
    /// None: a note let go too early, asked for again but not scored again
    score: Option<(Hand, usize)>,
}

pub struct Player {
    song: Arc<Song>,
    setup: Setup,
    from: f64,
    to: f64,
    /// seconds of the song
    pos: f64,
    /// seconds of real time since the player was made
    clock: f64,
    /// first note not started yet
    next: usize,
    sounding: Vec<Sounding>,
    waiting: Vec<Target>,
    /// keys pressed while the song was moving in the wait mode, and when
    early: Vec<(u8, f64)>,
    down: [bool; 128],
    pedal: bool,
    /// the player's notes that should still be held
    holds: Vec<usize>,
    scorer: Scorer,
    report: Report,
    /// after the last note: time left for late keys
    tail: Option<f64>,
    finished: bool,
}

impl Player {
    pub fn new(song: Arc<Song>, setup: Setup) -> Player {
        let (from, to) = setup.section.unwrap_or((0.0, song.length));
        let from = from.max(0.0);
        let mut p = Player {
            setup: Setup {
                speed: setup.speed.clamp(SPEED.0, SPEED.1),
                ..setup
            },
            from,
            // never empty: a loop of nothing would never end
            to: to.max(from + 0.1),
            pos: 0.0,
            clock: 0.0,
            next: 0,
            sounding: vec![],
            waiting: vec![],
            early: vec![],
            down: [false; 128],
            pedal: false,
            holds: vec![],
            scorer: Scorer::default(),
            report: Report::default(),
            tail: None,
            finished: false,
            song,
        };
        p.rewind(from);
        p
    }

    /// Seconds of the song.
    pub fn position(&self) -> f64 {
        self.pos
    }

    pub fn speed(&self) -> f64 {
        self.setup.speed
    }

    pub fn set_speed(&mut self, speed: f64) {
        self.setup.speed = speed.clamp(SPEED.0, SPEED.1);
    }

    pub fn finished(&self) -> bool {
        self.finished
    }

    /// Keys the song waits for.
    pub fn waiting(&self) -> impl Iterator<Item = u8> + '_ {
        self.waiting.iter().map(|t| t.key)
    }

    /// The pass so far.
    pub fn report(&self) -> &Report {
        match self.setup.mode {
            Mode::Along => self.scorer.report(),
            _ => &self.report,
        }
    }

    /// Go to `pos` seconds of the song and start a new pass.
    pub fn seek(&mut self, pos: f64, out: &mut Vec<Out>) {
        self.release_all(out);
        self.scorer = Scorer::default();
        self.report = Report::default();
        self.early.clear();
        self.rewind(pos.clamp(self.from, self.to));
    }

    /// Real seconds until something happens by itself; None: nothing will.
    pub fn next_in(&self) -> Option<f64> {
        if self.finished || !self.waiting.is_empty() {
            return None;
        }
        let song = (self.next_event() - self.pos) / self.setup.speed;
        Some(self.tail.unwrap_or(song))
    }

    /// `dt` real seconds passed.
    pub fn advance(&mut self, dt: f64, out: &mut Vec<Out>) {
        let mut left = dt.max(0.0);
        loop {
            if self.finished || !self.waiting.is_empty() {
                return self.tick(left);
            }
            if let Some(tail) = self.tail {
                if left < tail {
                    self.tail = Some(tail - left);
                    return self.tick(left);
                }
                left -= tail;
                self.tick(tail);
                self.tail = None;
                self.end_pass(out);
                continue;
            }
            let at = self.next_event();
            let need = (at - self.pos) / self.setup.speed;
            if left < need {
                self.pos += left * self.setup.speed;
                return self.tick(left);
            }
            left -= need;
            self.pos = at;
            self.tick(need);
            self.release_due(out);
            if self.group_end() > self.next {
                self.onset(out);
            } else if self.pos >= self.to - EPS {
                self.release_all(out);
                if self.setup.mode == Mode::Along {
                    self.tail = Some(WINDOW);
                } else {
                    self.end_pass(out);
                }
            }
        }
    }

    /// The player pressed a key.
    pub fn press(&mut self, key: u8, out: &mut Vec<Out>) {
        let key = key & 0x7F;
        self.down[key as usize] = true;
        if self.finished {
            return;
        }
        let bar = self.song.bar_at(self.pos);
        match self.setup.mode {
            Mode::Listen => {}
            Mode::Along => self.scorer.press(key, bar, self.clock),
            Mode::Wait if self.waiting.is_empty() => {
                let again = |i: &usize| self.song.notes[*i].key == key;
                if !self.app_plays(key) && !self.holds.iter().any(again) {
                    self.press_early(key, out);
                }
            }
            Mode::Wait => match self.waiting.iter().position(|t| t.key == key) {
                Some(i) => {
                    if let Some((hand, bar)) = self.waiting.remove(i).score {
                        self.report.hit(hand, bar, None);
                    }
                    if self.waiting.is_empty() {
                        self.start_group(out);
                    }
                }
                None if self.app_plays(key) => {}
                None => self.report.wrong(bar),
            },
        }
    }

    fn press_early(&mut self, key: u8, out: &mut Vec<Out>) {
        let rest = &self.song.notes[self.next..];
        let due = rest.iter().find(|n| self.mine(n.hand)).map(|n| n.start);
        let due = due.filter(|t| *t < self.to - EPS);
        let far = due.map_or(f64::MAX, |t| (t - self.pos) / self.setup.speed);
        let until = due.unwrap_or(0.0) + TOGETHER;
        let wanted: Vec<u8> = rest
            .iter()
            .take_while(|n| n.start < until)
            .filter(|n| self.mine(n.hand))
            .map(|n| n.key)
            .collect();
        let known = |k: u8| self.early.iter().any(|(e, _)| *e == k);
        if far > CATCH_UP || !wanted.contains(&key) || known(key) {
            return self.early.push((key, self.clock));
        }
        // no deadline: it stays until its chord comes
        self.early.push((key, f64::INFINITY));
        if wanted
            .iter()
            .all(|k| self.early.iter().any(|(e, _)| e == k))
        {
            self.advance(far, out);
        }
    }

    pub fn release(&mut self, key: u8) {
        self.down[(key & 0x7F) as usize] = false;
    }

    pub fn pedal(&mut self, down: bool) {
        self.pedal = down;
    }

    /// Silence the app's notes, for a pause.
    pub fn release_all(&mut self, out: &mut Vec<Out>) {
        for s in self.sounding.drain(..) {
            out.push(Out::Off {
                key: s.key,
                hand: s.hand,
            });
        }
    }

    fn mine(&self, hand: Hand) -> bool {
        self.setup.mode != Mode::Listen
            && match self.setup.part {
                Part::Both => true,
                Part::One(h) => h == hand,
            }
    }

    /// The app plays this key now, or is about to when the wait is over.
    fn app_plays(&self, key: u8) -> bool {
        let group = &self.song.notes[self.next..self.group_end()];
        self.sounding.iter().any(|s| s.key == key)
            || group.iter().any(|n| n.key == key && !self.mine(n.hand))
    }

    fn rewind(&mut self, pos: f64) {
        self.pos = pos;
        self.next = self.song.notes.partition_point(|n| n.start < pos - EPS);
        self.waiting.clear();
        self.holds.clear();
        self.tail = None;
        self.finished = false;
    }

    fn tick(&mut self, dt: f64) {
        self.clock += dt;
        if self.setup.mode == Mode::Along {
            self.scorer.advance(self.clock);
        }
        let bar = self.song.bar_at(self.pos);
        let (clock, report) = (self.clock, &mut self.report);
        self.early.retain(|(_, at)| {
            let open = clock - at <= EARLY + EPS;
            if !open {
                report.wrong(bar);
            }
            open
        });
    }

    fn next_event(&self) -> f64 {
        let note = self.song.notes.get(self.next).map_or(self.to, |n| n.start);
        let off = self.sounding.iter().map(|s| s.end);
        off.fold(note.min(self.to), f64::min).max(self.pos)
    }

    /// End (exclusive) of the chord due now; `self.next` if none is.
    fn group_end(&self) -> usize {
        let notes = &self.song.notes[self.next..];
        match notes.first() {
            Some(n) if n.start <= self.pos + EPS && n.start < self.to - EPS => {
                let until = (n.start + TOGETHER).min(self.to - EPS);
                self.next + notes.partition_point(|n| n.start < until)
            }
            _ => self.next,
        }
    }

    fn release_due(&mut self, out: &mut Vec<Out>) {
        let pos = self.pos;
        self.sounding.retain(|s| {
            let on = s.end > pos + EPS;
            if !on {
                out.push(Out::Off {
                    key: s.key,
                    hand: s.hand,
                });
            }
            on
        });
    }

    fn onset(&mut self, out: &mut Vec<Out>) {
        if self.setup.mode == Mode::Wait {
            self.find_targets();
            if !self.waiting.is_empty() {
                return out.push(Out::Waiting);
            }
        }
        self.start_group(out);
    }

    fn find_targets(&mut self) {
        let song = self.song.clone();
        if self.setup.hold {
            let pos = self.pos;
            self.holds.retain(|i| {
                let n = &song.notes[*i];
                n.end - pos > LET_GO.0.max((n.end - n.start) * LET_GO.1)
            });
            for i in &self.holds {
                let key = song.notes[*i].key;
                if !self.down[key as usize] && !self.pedal {
                    self.waiting.push(Target { key, score: None });
                }
            }
        }
        for i in self.next..self.group_end() {
            let n = &song.notes[i];
            if !self.mine(n.hand) {
                continue;
            }
            if self.setup.hold {
                self.holds.push(i);
            }
            let score = (n.hand, song.bar_at(n.start));
            if let Some(e) = self.early.iter().position(|(k, _)| *k == n.key) {
                self.early.remove(e);
                self.report.hit(score.0, score.1, None);
            } else if let Some(t) = self.waiting.iter_mut().find(|t| t.key == n.key) {
                // one key, wanted twice
                t.score = Some(score);
            } else {
                self.waiting.push(Target {
                    key: n.key,
                    score: Some(score),
                });
            }
        }
    }

    fn start_group(&mut self, out: &mut Vec<Out>) {
        let song = self.song.clone();
        let end = self.group_end();
        for n in &song.notes[self.next..end] {
            let mine = self.mine(n.hand);
            if self.setup.mode == Mode::Along {
                let at = self.clock + (n.start - self.pos) / self.setup.speed;
                self.scorer
                    .note(n.key, n.hand, song.bar_at(n.start), at, mine);
            }
            if mine {
                continue;
            }
            // the same key again: end the first, or its note-off would cut the second
            if let Some(i) = self.sounding.iter().position(|s| s.key == n.key) {
                let s = self.sounding.remove(i);
                out.push(Out::Off {
                    key: s.key,
                    hand: s.hand,
                });
            }
            out.push(Out::On {
                key: n.key,
                velocity: n.velocity,
                hand: n.hand,
            });
            self.sounding.push(Sounding {
                key: n.key,
                hand: n.hand,
                end: n.end,
            });
        }
        self.next = end;
    }

    fn end_pass(&mut self, out: &mut Vec<Out>) {
        let report = match self.setup.mode {
            Mode::Along => self.scorer.finish(self.clock),
            _ => std::mem::take(&mut self.report),
        };
        if self.setup.looping {
            if let Some(t) = self.setup.trainer {
                self.set_speed(t.next(self.setup.speed, &report));
            }
            self.rewind(self.from);
        } else {
            self.finished = true;
        }
        if self.setup.mode != Mode::Listen {
            out.push(Out::Pass(report));
        }
        if self.finished {
            out.push(Out::Finished);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::Note;
    use Hand::{Left as L, Right as R};

    fn n(key: u8, start: f64, len: f64, hand: Hand) -> Note {
        Note {
            start,
            end: start + len,
            key,
            velocity: 80,
            hand,
        }
    }

    fn song(notes: Vec<Note>) -> Arc<Song> {
        let length = notes.iter().fold(0.0, |m: f64, n| m.max(n.end));
        Arc::new(Song {
            title: String::new(),
            bars: (0..=length as usize).map(|b| b as f64).collect(),
            beats: vec![4; length as usize + 1],
            notes,
            length,
        })
    }

    fn player(notes: Vec<Note>, mode: Mode, part: Part) -> Player {
        let setup = Setup {
            mode,
            part,
            ..Setup::default()
        };
        Player::new(song(notes), setup)
    }

    fn go(p: &mut Player, dt: f64) -> Vec<Out> {
        let mut out = vec![];
        p.advance(dt, &mut out);
        out
    }

    fn hit(p: &mut Player, key: u8) -> Vec<Out> {
        let mut out = vec![];
        p.press(key, &mut out);
        out
    }

    fn waits(p: &Player) -> Vec<u8> {
        p.waiting().collect()
    }

    fn ons(out: &[Out]) -> Vec<u8> {
        out.iter()
            .filter_map(|o| match o {
                Out::On { key, .. } => Some(*key),
                _ => None,
            })
            .collect()
    }

    fn pass(out: &[Out]) -> Option<&Report> {
        out.iter().find_map(|o| match o {
            Out::Pass(r) => Some(r),
            _ => None,
        })
    }

    #[test]
    fn listening_plays_every_note_and_ends_it() {
        let mut p = player(
            vec![n(60, 0.0, 0.5, R), n(48, 0.0, 1.0, L)],
            Mode::Listen,
            Part::Both,
        );
        assert_eq!(ons(&go(&mut p, 0.0)), [60, 48]);
        assert!((p.next_in().unwrap() - 0.5).abs() < 1e-9);
        assert_eq!(go(&mut p, 0.6), [Out::Off { key: 60, hand: R }]);
        assert_eq!(
            go(&mut p, 9.0),
            [Out::Off { key: 48, hand: L }, Out::Finished]
        );
        assert_eq!(p.next_in(), None);
    }

    #[test]
    fn waits_at_each_note_until_it_is_played() {
        let mut p = player(
            vec![n(60, 0.0, 0.5, R), n(62, 1.0, 0.5, R)],
            Mode::Wait,
            Part::Both,
        );
        assert_eq!(go(&mut p, 5.0), [Out::Waiting]);
        assert_eq!(
            (waits(&p), p.position(), p.next_in()),
            (vec![60], 0.0, None)
        );
        hit(&mut p, 61);
        assert_eq!(waits(&p), [60]);
        hit(&mut p, 60);
        assert!(waits(&p).is_empty());
        go(&mut p, 5.0);
        assert_eq!((waits(&p), p.position()), (vec![62], 1.0));
        hit(&mut p, 62);
        let r = go(&mut p, 5.0);
        let t = pass(&r).unwrap().total;
        assert_eq!((t.correct, t.missed, t.wrong), (2, 0, 1));
        assert_eq!(r.last(), Some(&Out::Finished));
    }

    #[test]
    fn a_chord_needs_every_note_even_if_it_is_slightly_spread() {
        let c = vec![n(60, 0.0, 1.0, R), n(64, 0.01, 1.0, R), n(67, 0.03, 1.0, R)];
        let mut p = player(c, Mode::Wait, Part::Both);
        go(&mut p, 0.1);
        hit(&mut p, 67);
        hit(&mut p, 60);
        assert_eq!(waits(&p), [64]);
        hit(&mut p, 64);
        assert!(waits(&p).is_empty());
        assert!(!go(&mut p, 0.5).contains(&Out::Waiting));
    }

    #[test]
    fn a_key_slightly_early_counts_and_much_too_early_is_wrong() {
        for (at, correct, wrong) in [(2.9, 1, 0), (2.0, 1, 0), (0.5, 0, 1)] {
            let mut p = player(vec![n(60, 3.0, 1.0, R)], Mode::Wait, Part::Both);
            go(&mut p, at);
            hit(&mut p, 60);
            let left = 3.0 - p.position();
            go(&mut p, left);
            let t = p.report().total;
            assert_eq!((t.correct, t.wrong), (correct, wrong), "{at}");
            assert_eq!(waits(&p).is_empty(), correct == 1);
        }
    }

    #[test]
    fn one_press_does_not_play_a_quickly_repeated_note_twice() {
        let mut p = player(
            vec![n(60, 0.0, 0.05, R), n(60, 0.1, 0.05, R)],
            Mode::Wait,
            Part::Both,
        );
        go(&mut p, 0.0);
        hit(&mut p, 60);
        go(&mut p, 0.1);
        assert_eq!(waits(&p), [60]);
    }

    #[test]
    fn the_app_plays_the_other_hand_once_the_wait_is_over() {
        let mut p = player(
            vec![n(48, 0.0, 1.0, L), n(72, 0.0, 1.0, R)],
            Mode::Wait,
            Part::One(R),
        );
        assert!(ons(&go(&mut p, 1.0)).is_empty());
        // the left hand's key is not awaited, but not a mistake either
        hit(&mut p, 48);
        assert_eq!((waits(&p), p.report().total.wrong), (vec![72], 0));
        assert_eq!(ons(&hit(&mut p, 72)), [48]);
    }

    fn held() -> Player {
        let notes = vec![
            n(48, 0.0, 2.0, L),
            n(52, 0.0, 2.0, L),
            n(72, 0.0, 0.5, R),
            n(74, 1.0, 0.5, R),
        ];
        let setup = Setup {
            mode: Mode::Wait,
            hold: true,
            ..Setup::default()
        };
        let mut p = Player::new(song(notes), setup);
        go(&mut p, 0.0);
        [48, 52, 72].iter().for_each(|k| drop(hit(&mut p, *k)));
        p.release(72);
        p
    }

    #[test]
    fn a_note_let_go_too_early_is_asked_for_again() {
        let mut p = held();
        p.release(48);
        go(&mut p, 1.0);
        assert_eq!(waits(&p), [48, 74]);
        hit(&mut p, 74);
        hit(&mut p, 48);
        assert!(waits(&p).is_empty());
        // asked for twice, scored once
        assert_eq!(p.report().total.correct, 4);
    }

    #[test]
    fn the_pedal_holds_notes_too() {
        let mut p = held();
        p.pedal(true);
        p.release(48);
        p.release(52);
        go(&mut p, 1.0);
        assert_eq!(waits(&p), [74]);
    }

    #[test]
    fn a_note_about_to_end_may_be_let_go() {
        let setup = Setup {
            mode: Mode::Wait,
            hold: true,
            ..Setup::default()
        };
        let mut p = Player::new(song(vec![n(72, 0.0, 1.0, R), n(74, 0.85, 0.5, R)]), setup);
        go(&mut p, 0.0);
        hit(&mut p, 72);
        p.release(72);
        go(&mut p, 0.85);
        assert_eq!(waits(&p), [74]);
    }

    #[test]
    fn playing_along_is_scored_and_late_on_the_last_note_still_counts() {
        let notes = vec![n(60, 0.0, 0.5, R), n(48, 0.0, 0.5, L), n(62, 0.5, 0.1, R)];
        let mut p = player(notes, Mode::Along, Part::One(R));
        assert_eq!(ons(&go(&mut p, 0.05)), [48]);
        hit(&mut p, 60);
        go(&mut p, 0.7);
        assert!(!p.finished());
        hit(&mut p, 62);
        let out = go(&mut p, 1.0);
        let r = pass(&out).unwrap();
        assert_eq!((r.total.correct, r.total.missed, r.total.wrong), (2, 0, 0));
        assert_eq!(r.left.correct, 0);
        assert!((r.drift().unwrap() - 0.15).abs() < 1e-6);
    }

    #[test]
    fn slower_speed_stretches_the_song_but_not_the_window() {
        let setup = Setup {
            mode: Mode::Along,
            speed: 0.5,
            ..Setup::default()
        };
        let mut p = Player::new(song(vec![n(60, 1.0, 1.0, R)]), setup);
        assert!((p.next_in().unwrap() - 2.0).abs() < 1e-9);
        go(&mut p, 2.25);
        hit(&mut p, 60);
        assert_eq!(p.report().total.correct, 1);
    }

    #[test]
    fn a_loop_repeats_its_section_and_the_trainer_moves_the_tempo() {
        let setup = Setup {
            mode: Mode::Along,
            speed: 0.5,
            section: Some((1.0, 2.0)),
            looping: true,
            trainer: Some(Trainer {
                step: 0.1,
                goal: 0.55,
            }),
            ..Setup::default()
        };
        let notes = vec![n(60, 0.0, 0.5, R), n(62, 1.0, 0.5, R), n(64, 2.0, 0.5, R)];
        let mut p = Player::new(song(notes), setup);
        go(&mut p, 0.0);
        hit(&mut p, 62);
        let out = go(&mut p, 2.4);
        assert_eq!(pass(&out).unwrap().total.percent(), Some(100));
        assert_eq!(p.speed(), 0.55);
        assert!((1.0..1.1).contains(&p.position()));
        // nobody plays: slower, and it goes on
        let out = go(&mut p, 2.4);
        assert_eq!(pass(&out).unwrap().total.missed, 1);
        assert!((p.speed() - 0.45).abs() < 1e-9);
        assert!(!p.finished());
    }

    #[test]
    fn small_and_large_steps_give_the_same_notes() {
        let notes: Vec<_> = (0..40)
            .map(|i| n(40 + (i * 7 % 30) as u8, i as f64 * 0.13, 0.3, R))
            .collect();
        let run = |dt: f64| {
            let mut p = player(notes.clone(), Mode::Listen, Part::Both);
            let mut out = vec![];
            while !p.finished() {
                p.advance(dt, &mut out);
            }
            out
        };
        let whole = run(100.0);
        assert_eq!(run(0.003), whole);
        assert_eq!(run(0.016), whole);
        let count = |on: bool| {
            whole
                .iter()
                .filter(|o| matches!((o, on), (Out::On { .. }, true) | (Out::Off { .. }, false)))
                .count()
        };
        assert_eq!((count(true), count(false)), (40, 40));
    }

    #[test]
    fn seeking_silences_and_starts_over() {
        let mut p = player(
            vec![n(60, 0.0, 5.0, R), n(62, 3.0, 1.0, R)],
            Mode::Listen,
            Part::Both,
        );
        go(&mut p, 1.0);
        let mut out = vec![];
        p.seek(3.0, &mut out);
        assert_eq!(out, [Out::Off { key: 60, hand: R }]);
        assert_eq!(ons(&go(&mut p, 0.0)), [62]);
    }

    #[test]
    fn playing_ahead_of_the_song_moves_it_on() {
        let notes = vec![n(60, 0.0, 0.5, R), n(48, 0.5, 0.5, L), n(62, 1.0, 0.5, R)];
        let mut p = player(notes, Mode::Wait, Part::One(R));
        go(&mut p, 0.0);
        hit(&mut p, 60);
        go(&mut p, 0.1);
        // the app's note on the way is not lost
        assert_eq!(ons(&hit(&mut p, 62)), [48]);
        assert!((p.position() - 1.0).abs() < 1e-6);
        let out = go(&mut p, 1.0);
        let r = pass(&out).unwrap().total;
        assert_eq!((r.correct, r.wrong), (2, 0));
    }

    #[test]
    fn half_a_chord_played_ahead_waits_for_the_other_half() {
        let notes = vec![n(60, 0.0, 0.5, R), n(62, 1.0, 0.5, R), n(65, 1.0, 0.5, R)];
        let mut p = player(notes, Mode::Wait, Part::One(R));
        go(&mut p, 0.0);
        hit(&mut p, 60);
        hit(&mut p, 62);
        go(&mut p, 0.9);
        assert_eq!(p.report().total.wrong, 0);
        go(&mut p, 0.5);
        assert_eq!(waits(&p), [65]);
    }

    #[test]
    fn a_key_far_ahead_or_not_in_the_song_is_still_wrong() {
        let notes = vec![n(60, 0.0, 0.5, R), n(62, 5.0, 0.5, R)];
        let mut p = player(notes, Mode::Wait, Part::One(R));
        go(&mut p, 0.0);
        hit(&mut p, 60);
        hit(&mut p, 62);
        go(&mut p, 0.3);
        hit(&mut p, 61);
        go(&mut p, 0.3);
        assert_eq!(p.report().total.wrong, 2);
    }
}
