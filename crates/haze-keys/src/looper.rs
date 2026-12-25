//! Loops of what was played, as notes: they sound from the keyboard itself, each layer in the
//! sound it was played with. No clock of its own: the engine says what time it is.

use crate::engine::Voicing;

/// Channels nobody else uses: a layer takes as many as its sound has voices.
pub const CHANNELS: [u8; 6] = [3, 4, 5, 6, 7, 8];
/// Shorter is a slip of the finger.
const SHORTEST: f64 = 0.3;
/// Nobody loops for longer; a forgotten recording must end.
const LONGEST: f64 = 300.0;
/// Later than this is not a slow finger.
const LATE: f64 = 0.2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Empty,
    /// the first layer, which also sets the length
    First,
    Playing,
    /// one more layer over the others
    Over,
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    /// channel, note, velocity; 0 ends it
    Note(u8, u8, u8),
    Pedal(bool),
}

struct Layer {
    voices: Vec<Voicing>,
    channels: Vec<u8>,
    transpose: i8,
    /// (second of the loop, what), sorted
    events: Vec<(f64, What)>,
    /// (key, channel, note) whose key is still down
    held: Vec<(u8, u8, u8)>,
    /// when the last key went down
    last: f64,
}

#[derive(Default)]
pub struct Looper {
    pub state: State,
    layers: Vec<Layer>,
    length: f64,
    /// seconds since the first layer began, as last told
    now: f64,
    /// the button came this much after the end: what starts the next round is made up for
    late: f64,
}

impl Looper {
    pub fn layers(&self) -> usize {
        self.layers.len()
    }

    /// A new layer in this sound. False: no channels are left.
    pub fn record(&mut self, voices: Vec<Voicing>, transpose: i8) -> bool {
        let used = |c: &u8| self.layers.iter().any(|l| l.channels.contains(c));
        let free = CHANNELS.into_iter().filter(|c| !used(c));
        let channels: Vec<u8> = free.take(voices.len()).collect();
        if channels.len() < voices.len() || voices.is_empty() {
            return false;
        }
        if self.layers.is_empty() {
            (self.state, self.now) = (State::First, 0.0);
        } else {
            self.state = State::Over;
        }
        self.layers.push(Layer {
            voices,
            channels,
            transpose,
            events: vec![],
            held: vec![],
            last: 0.0,
        });
        true
    }

    /// What a new layer's channels must be told before its first note plays.
    pub fn sound(&self) -> Vec<(u8, Voicing)> {
        let l = self.layers.last();
        l.map_or(vec![], |l| {
            l.channels
                .iter()
                .copied()
                .zip(l.voices.iter().copied())
                .collect()
        })
    }

    /// The layer is played to its end. `bar`: the length of the first is rounded to whole bars.
    pub fn close(&mut self, bar: Option<f64>) {
        let first = self.state == State::First;
        if !first && self.state != State::Over {
            return;
        }
        if first {
            let bar = bar.filter(|b| *b > 0.0);
            self.length = bar.map_or(self.now, |b| (self.now / b).round().max(1.0) * b);
        }
        let at = self.at();
        if let Some(l) = self.layers.last_mut() {
            for (_, ch, note) in std::mem::take(&mut l.held) {
                l.events.push((at, What::Note(ch, note, 0)));
            }
            l.events.push((at, What::Pedal(false)));
            for e in &mut l.events {
                // played after the rounded end: the start of the next round
                e.0 = e.0.rem_euclid(self.length.max(SHORTEST));
            }
            l.events.sort_by(|a, b| a.0.total_cmp(&b.0));
            let late = self.now - self.length;
            // already going on by hand: nothing to make up for
            let played = l.last > self.length;
            if first && late > 0.0 && late <= LATE && !played {
                (self.now, self.late) = (self.length - 1e-6, late);
            }
            if !l.events.iter().any(|e| matches!(e.1, What::Note(.., 1..))) {
                self.layers.pop();
            }
        }
        self.state = match self.layers.is_empty() || self.length < SHORTEST {
            true => {
                self.layers.clear();
                State::Empty
            }
            false => State::Playing,
        };
    }

    pub fn stop(&mut self) {
        if self.state != State::Empty {
            self.state = State::Stopped;
        }
    }

    pub fn resume(&mut self) {
        if self.state == State::Stopped {
            (self.state, self.now) = (State::Playing, 0.0);
        }
    }

    /// Take the last layer away. Returns the channels to silence.
    pub fn undo(&mut self) -> Vec<u8> {
        let gone = self.layers.pop().map_or(vec![], |l| l.channels);
        if self.layers.is_empty() {
            self.state = State::Empty;
        } else if self.state == State::Over {
            self.state = State::Playing;
        }
        gone
    }

    fn at(&self) -> f64 {
        match self.state {
            State::First | State::Empty => self.now,
            _ => self.now.rem_euclid(self.length.max(SHORTEST)),
        }
    }

    pub fn turns(&self) -> bool {
        matches!(self.state, State::Playing | State::Over)
    }

    /// Seconds until something is due. None: nothing to wake up for.
    pub fn next_in(&self) -> Option<f64> {
        if self.state == State::First {
            return Some(LONGEST - self.now);
        }
        if !self.turns() {
            return None;
        }
        if self.late > 0.0 {
            return Some(0.0);
        }
        let at = self.at();
        let open = self.layers.len() - (self.state == State::Over) as usize;
        let due = self.layers[..open].iter().filter_map(|l| {
            let i = l.events.partition_point(|e| e.0 <= at);
            let next = l.events.get(i).map(|e| e.0 - at);
            next.or(l.events.first().map(|e| e.0 - at + self.length))
        });
        due.min_by(f64::total_cmp)
    }

    /// Time went on; returns what sounds now.
    pub fn advance(&mut self, dt: f64) -> Vec<[u8; 3]> {
        if self.state == State::First {
            self.now += dt;
            return vec![];
        }
        if !self.turns() {
            return vec![];
        }
        let from = self.at();
        let dt = dt + std::mem::take(&mut self.late);
        self.now += dt;
        // after a long sleep of the computer: one round, not a burst of them
        let to = from + dt.min(self.length - 1e-9);
        let open = self.layers.len() - (self.state == State::Over) as usize;
        let mut due: Vec<(f64, [u8; 3])> = vec![];
        for l in &self.layers[..open] {
            for (t, what) in &l.events {
                for t in [*t, t + self.length] {
                    if t <= from || t > to {
                        continue;
                    }
                    match *what {
                        What::Note(ch, note, 0) => due.push((t, [0x80 | ch, note, 0])),
                        What::Note(ch, note, v) => due.push((t, [0x90 | ch, note, v])),
                        What::Pedal(on) => {
                            let v = if on { 127 } else { 0 };
                            due.extend(l.channels.iter().map(|ch| (t, [0xB0 | ch, 64, v])));
                        }
                    }
                }
            }
        }
        due.sort_by(|a, b| a.0.total_cmp(&b.0));
        due.into_iter().map(|d| d.1).collect()
    }

    pub fn full(&self) -> bool {
        self.state == State::First && self.now >= LONGEST
    }

    fn open(&mut self) -> Option<&mut Layer> {
        let on = matches!(self.state, State::First | State::Over);
        self.layers.last_mut().filter(|_| on)
    }

    pub fn press(&mut self, key: u8, velocity: u8) {
        let at = self.at();
        let Some(l) = self.open() else { return };
        l.last = at;
        for (v, ch) in l.voices.iter().zip(&l.channels) {
            let note = key as i32 + v.shift as i32 + l.transpose as i32;
            if (v.low..=v.high).contains(&key) && (0..128).contains(&note) {
                l.events
                    .push((at, What::Note(*ch, note as u8, velocity.max(1))));
                l.held.push((key, *ch, note as u8));
            }
        }
    }

    pub fn release(&mut self, key: u8) {
        let at = self.at();
        let Some(l) = self.open() else { return };
        let events = &mut l.events;
        l.held.retain(|(k, ch, note)| {
            if *k == key {
                events.push((at, What::Note(*ch, *note, 0)));
            }
            *k != key
        });
    }

    pub fn pedal(&mut self, on: bool) {
        let at = self.at();
        if let Some(l) = self.open() {
            l.events.push((at, What::Pedal(on)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voices(n: u16) -> Vec<Voicing> {
        let mut s = crate::sounds::Sound::new(2);
        for i in 1..n as usize {
            s.layers[i] = Some(crate::sounds::Layer::new(108));
        }
        s.patch().unwrap().voices
    }

    #[test]
    fn a_loop_comes_round_on_whole_bars() {
        let mut l = Looper::default();
        assert!(l.record(voices(1), 2));
        l.advance(0.1);
        l.press(60, 80);
        l.advance(0.4);
        l.release(60);
        l.advance(1.6);
        // 2.1 s with bars of 2 s
        l.close(Some(2.0));
        assert_eq!((l.state, l.length), (State::Playing, 2.0));
        let mut on = vec![];
        assert_eq!(l.next_in(), Some(0.0));
        for i in 0..390 {
            let out = l.advance(0.01);
            on.extend(out.iter().filter(|m| m[0] == 0x93).map(|m| (i, m[1], m[2])));
        }
        // at 0.1 of each round; the first one is made up for at once
        assert_eq!(on[0].0, 0);
        assert_eq!(on.len(), 2, "{on:?}");
        assert!(on.iter().all(|n| (n.1, n.2) == (62, 80)));
        assert!((197..=201).contains(&(on[1].0 - on[0].0)), "{on:?}");
    }

    #[test]
    fn a_layer_over_another_waits_for_the_next_round_and_can_be_taken_back() {
        let mut l = Looper::default();
        l.record(voices(1), 0);
        l.press(60, 80);
        l.advance(1.0);
        l.release(60);
        l.close(None);
        assert!(l.record(voices(3), 0));
        assert_eq!(l.sound().iter().map(|s| s.0).collect::<Vec<_>>(), [4, 5, 6]);
        l.advance(0.5);
        l.press(72, 70);
        assert!(l.advance(0.1).iter().all(|m| m[0] & 15 == 3));
        l.close(None);
        assert!(l.advance(1.0).iter().any(|m| m[0] == 0x94 && m[1] == 72));
        // two channels are left
        assert!(!l.record(voices(3), 0));
        assert_eq!(l.undo(), [4, 5, 6]);
        assert_eq!((l.layers(), l.state), (1, State::Playing));
        l.undo();
        assert_eq!(l.state, State::Empty);
        assert_eq!(l.next_in(), None);
    }

    #[test]
    fn every_note_that_starts_also_ends() {
        let mut l = Looper::default();
        l.record(voices(2), 0);
        l.advance(0.2);
        l.press(60, 80);
        l.press(64, 80);
        l.advance(0.5);
        l.release(60);
        l.close(None);
        let mut down = std::collections::BTreeSet::new();
        for _ in 0..300 {
            let wait = l.next_in().unwrap();
            for m in l.advance(wait + 1e-6) {
                match m[0] & 0xF0 {
                    0x90 => assert!(down.insert((m[0] & 15, m[1]))),
                    0x80 => drop(down.remove(&(m[0] & 15, m[1]))),
                    _ => {}
                }
            }
            assert!(down.len() <= 4);
        }
        // nothing played is no loop
        let mut l = Looper::default();
        l.record(voices(1), 0);
        l.advance(3.0);
        l.close(None);
        assert_eq!(l.state, State::Empty);
    }
}
