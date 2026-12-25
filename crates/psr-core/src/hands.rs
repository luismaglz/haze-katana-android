//! Which hand plays each note. The pitch split is ported from Bach to Basics (see NOTICE).

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hand {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug)]
pub struct Key {
    pub start: f64,
    pub end: f64,
    pub key: u8,
}

/// Notes starting within this time are one chord.
pub const TOGETHER: f64 = 0.04;
/// Wider than this (in white keys) can't be played at once.
const WIDEST: f64 = 9.5;
/// Around here (D4) a note could go to either hand. Bach to Basics has G4, which gave the left hand
/// most of a melody near middle C.
const MIDDLE: f64 = 62.0;
/// How many ways to play so far are kept.
const STATES: usize = 40;

/// Centre of a key, in white keys. Only differences mean anything.
fn centre(key: u8) -> f64 {
    const IN_OCTAVE: [f64; 12] = [0.5, 1.0, 1.5, 2.0, 2.5, 3.5, 4.0, 4.5, 5.0, 5.5, 6.0, 6.5];
    (key / 12) as f64 * 7.0 + IN_OCTAVE[key as usize % 12]
}

/// `keys` lowest first.
fn span(keys: &[Key]) -> f64 {
    match (keys.first(), keys.last()) {
        (Some(a), Some(b)) => centre(b.key) - centre(a.key),
        _ => 0.0,
    }
}

/// Indexes of `keys` (sorted by start) by chord, lowest note first.
fn chords(keys: &[Key], of: impl Iterator<Item = usize>) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = vec![];
    for i in of {
        match out.last_mut() {
            Some(c) if keys[i].start - keys[c[0]].start <= TOGETHER => c.push(i),
            _ => out.push(vec![i]),
        }
    }
    for c in &mut out {
        c.sort_by_key(|i| keys[*i].key);
    }
    out
}

/// The hand a track name promises.
fn named(name: &str) -> Option<Hand> {
    let n = name.to_lowercase();
    let word = |w: &str| n.split(|c: char| !c.is_alphanumeric()).any(|x| x == w);
    let left = word("left") || word("lh") || word("lewa") || word("bass");
    let right = word("right") || word("rh") || word("prawa") || word("treble");
    match (left, right) {
        (true, false) => Some(Hand::Left),
        (false, true) => Some(Hand::Right),
        _ => None,
    }
}

/// The hand of every note. `keys` sorted by start; `part` is the part of each note, `names` the
/// track name of each part.
///
/// Two parts are two hands: by name, else the higher one is the right. Any other number, or a
/// part no hand could play, is split by pitch.
pub fn assign(keys: &[Key], part: &[usize], names: &[String]) -> Vec<Hand> {
    if let Some(hands) = by_part(keys, part, names) {
        let playable = |h: Hand| {
            let c = chords(keys, (0..keys.len()).filter(|i| hands[*i] == h));
            let wide = c.iter().filter(|c| wide(keys, c)).count();
            wide as f64 <= c.len() as f64 * 0.04
        };
        if playable(Hand::Left) && playable(Hand::Right) {
            return hands;
        }
    }
    // an exercise on one staff: one hand plays it, if it's all on its side
    let all = chords(keys, 0..keys.len());
    let narrow = |c: &Vec<usize>| centre(keys[c[c.len() - 1]].key) - centre(keys[c[0]].key) <= 7.0;
    if all.iter().all(narrow) {
        if keys.iter().all(|k| k.key >= 59) {
            return vec![Hand::Right; keys.len()];
        }
        if keys.iter().all(|k| k.key <= 60) {
            return vec![Hand::Left; keys.len()];
        }
    }
    by_pitch(keys, &all)
}

fn wide(keys: &[Key], chord: &[usize]) -> bool {
    centre(keys[chord[chord.len() - 1]].key) - centre(keys[chord[0]].key) > WIDEST
}

fn by_part(keys: &[Key], part: &[usize], names: &[String]) -> Option<Vec<Hand>> {
    let [a, b] = [0, 1];
    if names.len() != 2 {
        return None;
    }
    let mean = |p: usize| {
        let of = keys.iter().zip(part).filter(|(_, q)| **q == p);
        let (n, sum) = of.fold((0, 0), |(n, s), (k, _)| (n + 1, s + k.key as u32));
        sum as f64 / n.max(1) as f64
    };
    let a_is_right = match (named(&names[a]), named(&names[b])) {
        (Some(x), Some(y)) if x != y => x == Hand::Right,
        _ => mean(a) >= mean(b),
    };
    Some(
        part.iter()
            .map(|p| {
                if (*p == a) == a_is_right {
                    Hand::Right
                } else {
                    Hand::Left
                }
            })
            .collect(),
    )
}

struct Held {
    key: u8,
    end: f64,
    right: bool,
    since: f64,
}

struct State {
    cost: f64,
    /// where each hand is, as a MIDI number
    centre: [f64; 2],
    held: Vec<(usize, bool)>,
    /// last step in `steps`
    path: usize,
}

/// (cost, hand positions, state it comes from, notes taken by the left hand)
type Way = (f64, [f64; 2], usize, usize);

/// Every chord is cut in two, with little jumping, no crossing and no chord too wide for a hand.
fn by_pitch(keys: &[Key], chords: &[Vec<usize>]) -> Vec<Hand> {
    const START: usize = usize::MAX;
    // (how many of the chord's lowest notes the left hand takes, step before)
    let mut steps: Vec<(usize, usize)> = vec![];
    let mut states = vec![State {
        cost: 0.0,
        centre: [45.0, 74.0],
        held: vec![],
        path: START,
    }];
    for chord in chords {
        let t = keys[chord[0]].start;
        let notes: Vec<Key> = chord.iter().map(|i| keys[*i]).collect();
        // the best way to reach each pair of hand positions
        let mut next: HashMap<(i32, i32), Way> = HashMap::new();
        for (from, s) in states.iter().enumerate() {
            let held: Vec<Held> = s
                .held
                .iter()
                .map(|(i, right)| Held {
                    key: keys[*i].key,
                    end: keys[*i].end,
                    right: *right,
                    since: keys[*i].start,
                })
                .filter(|h| h.end > t + 0.05)
                .collect();
            for left in 0..=notes.len() {
                let (low, high) = notes.split_at(left);
                let (cost, centre) = step_cost(s, &held, low, high, t);
                let at = (centre[0].round() as i32, centre[1].round() as i32);
                if next.get(&at).is_none_or(|n| cost < n.0) {
                    next.insert(at, (cost, centre, from, left));
                }
            }
        }
        let mut best: Vec<_> = next.into_iter().collect();
        // the position breaks ties: the order of a HashMap is random, the result must not be
        best.sort_by(|(p, a), (q, b)| a.0.total_cmp(&b.0).then(p.cmp(q)));
        best.truncate(STATES);
        states = best
            .into_iter()
            .map(|(_, (cost, centre, from, left))| {
                let s = &states[from];
                let still = s.held.iter().filter(|(i, _)| keys[*i].end > t + 0.05);
                let now = chord.iter().enumerate().map(|(j, i)| (*i, j >= left));
                steps.push((left, s.path));
                State {
                    cost,
                    centre,
                    held: still.copied().chain(now).collect(),
                    path: steps.len() - 1,
                }
            })
            .collect();
    }
    let mut out = vec![Hand::Right; keys.len()];
    let mut at = states[0].path;
    for chord in chords.iter().rev() {
        let (left, before) = steps[at];
        chord[..left].iter().for_each(|i| out[*i] = Hand::Left);
        at = before;
    }
    out
}

fn step_cost(s: &State, held: &[Held], low: &[Key], high: &[Key], t: f64) -> (f64, [f64; 2]) {
    let mut cost = s.cost;
    let mut at = s.centre;
    for (side, mine) in [low, high].into_iter().enumerate() {
        let (Some(first), Some(last)) = (mine.first(), mine.last()) else {
            continue;
        };
        let right = side == 1;
        cost += match span(mine) {
            w if w > 9.0 => 60.0,
            w if w > 7.2 => 6.0,
            _ => 0.0,
        };
        let mid = (first.key as f64 + last.key as f64) / 2.0;
        cost += (mid - s.centre[side]).abs() * 0.03;
        at[side] = mid;
        for n in mine {
            let over = n.key as f64 - MIDDLE;
            cost += (if right { -over } else { over }).max(0.0) * 0.22;
            for h in held {
                let crossed = if right { n.key < h.key } else { n.key > h.key };
                if h.right != right && t - h.since < 6.0 && crossed {
                    cost += 5.0;
                }
            }
        }
    }
    if let (Some(a), Some(b)) = (low.last(), high.first()) {
        // two hands need some room
        if centre(b.key) - centre(a.key) < 3.0 {
            cost += 0.8;
        }
    }
    (cost, at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Hand::{Left as L, Right as R};

    fn keys(at: &[(f64, &[u8])]) -> Vec<Key> {
        at.iter()
            .flat_map(|(t, ks)| {
                ks.iter().map(|k| Key {
                    start: *t,
                    end: *t + 0.9,
                    key: *k,
                })
            })
            .collect()
    }

    fn one_part(k: &[Key]) -> Vec<Hand> {
        assign(k, &vec![0; k.len()], &[String::new()])
    }

    #[test]
    fn two_tracks_are_two_hands_whichever_comes_first() {
        let k = keys(&[(0.0, &[40, 72]), (1.0, &[43, 74])]);
        let none = [String::new(), String::new()];
        assert_eq!(assign(&k, &[0, 1, 0, 1], &none), [L, R, L, R]);
        assert_eq!(assign(&k, &[1, 0, 1, 0], &none), [L, R, L, R]);
    }

    #[test]
    fn names_beat_pitch() {
        // the left hand crosses over and plays higher
        let k = keys(&[(0.0, &[60, 79])]);
        let names = ["Piano right".to_string(), "Piano LEFT".to_string()];
        assert_eq!(assign(&k, &[0, 1], &names), [R, L]);
        // "leftover" is not a hand
        assert_eq!(named("Leftover pad"), None);
    }

    #[test]
    fn a_part_too_wide_for_a_hand_is_split_by_pitch() {
        let c: &[u8] = &[36, 43, 64, 72];
        let k = keys(&[(0.0, c), (1.0, c), (2.0, c)]);
        assert_eq!(one_part(&k)[..4], [L, L, R, R]);
        // two parts, but both hands' notes sit in the first
        let h = assign(
            &k,
            &[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0],
            &[String::new(), String::new()],
        );
        assert_eq!(h[..4], [L, L, R, R]);
    }

    #[test]
    fn an_exercise_on_one_staff_is_for_one_hand() {
        let up: Vec<_> = [64u8, 67, 70, 74, 67].iter().map(|k| [*k]).collect();
        let at: Vec<(f64, &[u8])> = up
            .iter()
            .enumerate()
            .map(|(i, k)| (i as f64, &k[..]))
            .collect();
        assert_eq!(one_part(&keys(&at)), [R; 5]);
        assert_eq!(one_part(&keys(&[(0.0, &[36]), (1.0, &[48])])), [L, L]);
    }

    #[test]
    fn a_melody_over_a_bass_in_one_track_is_told_apart() {
        let k = keys(&[
            (0.0, &[41, 72]),
            (0.5, &[76]),
            (1.0, &[48, 77]),
            (1.5, &[74]),
            (2.0, &[43, 71]),
        ]);
        assert_eq!(one_part(&k), [L, R, R, L, R, R, L, R]);
    }

    /// Pieces whose hands are known, as one part. (left hand's keys, right hand's keys) per beat.
    fn accuracy(style: usize, seed: u32) -> f64 {
        let mut x = seed.wrapping_mul(2_654_435_761) | 1;
        let mut dice = |n: usize| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as usize % n
        };
        const SCALE: [u8; 15] = [60, 62, 64, 65, 67, 69, 71, 72, 74, 76, 77, 79, 81, 83, 84];
        let mut notes: Vec<(Key, Hand)> = vec![];
        let mut add = |start: f64, len: f64, key: u8, hand| {
            let end = start + len;
            notes.push((Key { start, end, key }, hand));
        };
        let mut at = 5;
        for beat in 0..200 {
            let t = beat as f64 * 0.5;
            let root = [36, 41, 43, 45][dice(4)];
            match style {
                // held chords, an octave wide
                0 | 3 if beat % 2 == 0 => [0, 7, 12].iter().for_each(|i| add(t, 0.94, root + i, L)),
                // broken chords
                1 => [0, 7]
                    .iter()
                    .enumerate()
                    .for_each(|(j, i)| add(t + j as f64 * 0.25, 0.24, root + 7 + i, L)),
                // bass note and close chord
                2 if beat % 2 == 0 => add(t, 0.45, root, L),
                2 => [12, 16, 19].iter().for_each(|i| add(t, 0.4, root + i, L)),
                _ => {}
            }
            for half in 0..2 {
                at = (at + dice(5)).clamp(2, 14 + 2) - 2;
                let s = t + half as f64 * 0.25;
                add(s, 0.23, SCALE[at], R);
                // melody in thirds
                if style == 3 && at + 2 < SCALE.len() {
                    add(s, 0.23, SCALE[at + 2], R);
                }
            }
        }
        notes.sort_by(|a, b| a.0.start.total_cmp(&b.0.start).then(a.0.key.cmp(&b.0.key)));
        let keys: Vec<Key> = notes.iter().map(|n| n.0).collect();
        let got = one_part(&keys);
        let right = got.iter().zip(&notes).filter(|(g, n)| **g == n.1).count();
        right as f64 / notes.len() as f64
    }

    #[test]
    fn a_real_minuet_is_split_like_its_two_staves() {
        let notes: Vec<(Key, Hand)> = include_str!("../tests/data/minuet.txt")
            .lines()
            .filter(|l| !l.starts_with('#'))
            .map(|l| {
                let v: Vec<&str> = l.split(' ').collect();
                let time = |i: usize| v[i].parse::<f64>().unwrap() * 0.6;
                let key = Key {
                    start: time(0),
                    end: time(1),
                    key: v[2].parse().unwrap(),
                };
                (key, if v[3] == "L" { L } else { R })
            })
            .collect();
        let keys: Vec<Key> = notes.iter().map(|n| n.0).collect();
        let got = one_part(&keys);
        let right = got.iter().zip(&notes).filter(|(g, n)| **g == n.1).count();
        assert_eq!(notes.len(), 203);
        assert!(right >= 192, "{right} of 203");
    }

    /// Not 100%: where the left hand's chord and the melody share keys, pitch can't tell them apart.
    #[test]
    fn known_pieces_are_split_the_way_they_were_written() {
        let mean = |style| (1..=20).map(|s| accuracy(style, s)).sum::<f64>() / 20.0;
        let got: Vec<f64> = (0..4).map(mean).collect();
        assert!(got.iter().all(|a| *a > 0.9), "{got:.3?}");
    }
}
