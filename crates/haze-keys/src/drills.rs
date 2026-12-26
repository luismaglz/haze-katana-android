//! Exercises made to order: scales, arpeggios, chords with their inversions, cadences, in every
//! key. They are songs like the others, so everything that teaches a song teaches them too.

use crate::songs;
use psr_core::{Hand, Note, Song};

pub const KINDS: [&str; 4] = ["Scale", "Arpeggio", "Chords and inversions", "Cadence"];
pub const MODES: [&str; 3] = ["Major", "Minor", "Harmonic minor"];

const STEPS: [[u8; 7]; 3] = [
    [0, 2, 4, 5, 7, 9, 11],
    [0, 2, 3, 5, 7, 8, 10],
    [0, 2, 3, 5, 7, 8, 11],
];

/// `key`: 0 = C .. 11 = B.
pub fn song(kind: usize, key: u8, mode: usize) -> Song {
    let steps = &STEPS[mode % 3];
    // F# and above start below the middle C: the top must stay on the keyboard
    let root = if key > 5 { 48 + key } else { 60 + key };
    // a degree of the scale, any number of octaves up
    let at = |d: i32| root as i32 + 12 * d.div_euclid(7) + steps[d.rem_euclid(7) as usize] as i32;
    let mut notes = vec![];
    let mut put = |beat: f64, len: f64, key: i32, hand| {
        notes.push(Note {
            start: beat,
            end: beat + len * 0.95,
            key: key.clamp(0, 127) as u8,
            velocity: 80,
            hand,
        })
    };
    let there_and_back = |up: Vec<i32>| {
        let mut line = up.clone();
        line.extend(up.iter().rev().skip(1));
        line
    };
    match kind {
        0 | 1 => {
            let up: Vec<i32> = match kind {
                0 => (0..=14).map(at).collect(),
                _ => [0, 2, 4, 7, 9, 11, 14].map(at).to_vec(),
            };
            let line = there_and_back(up);
            for (i, k) in line.iter().enumerate() {
                // the last one is held
                let len = if i + 1 == line.len() { 2.0 } else { 0.5 };
                put(i as f64 * 0.5, len, *k, Hand::Right);
                put(i as f64 * 0.5, len, *k - 12, Hand::Left);
            }
        }
        2 => {
            for (i, turn) in there_and_back((0..4).collect()).into_iter().enumerate() {
                for d in 0..3 {
                    // the lowest key goes to the top
                    let d = d + turn;
                    let degree = [0, 2, 4][d as usize % 3] + 7 * (d / 3);
                    put(i as f64 * 2.0, 2.0, at(degree), Hand::Right);
                }
                put(i as f64 * 2.0, 2.0, at(0) - 12, Hand::Left);
            }
        }
        _ => {
            // I IV V I, with the shortest way between the chords
            for (i, (chord, bass)) in [
                ([0, 2, 4], 0),
                ([0, 3, 5], 3),
                ([-1, 1, 4], 4),
                ([0, 2, 4], 0),
            ]
            .into_iter()
            .enumerate()
            {
                let bar = i as f64 * 4.0;
                // the last one is held
                let len = if i == 3 { 4.0 } else { 2.0 };
                for beat in (0..4).step_by(len as usize) {
                    for d in chord {
                        put(bar + beat as f64, len, at(d), Hand::Right);
                    }
                }
                put(bar, 4.0, at(bass - 7), Hand::Left);
            }
        }
    }
    let bpm = 80.0;
    for n in &mut notes {
        n.start *= 60.0 / bpm;
        n.end *= 60.0 / bpm;
    }
    songs::song(KINDS[kind % 4], notes, 4, bpm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_exercise_fits_the_keyboard_and_its_key() {
        for kind in 0..KINDS.len() {
            for key in 0..12 {
                for (mode, steps) in STEPS.iter().enumerate() {
                    let s = song(kind, key, mode);
                    assert!(s.notes.len() >= 12);
                    for n in &s.notes {
                        // the 61 keys of the PSR-E473
                        assert!((36..=96).contains(&n.key), "{kind} {key}: {}", n.key);
                        assert!(steps.contains(&((n.key + 24 - key) % 12)));
                    }
                    let last = s.notes.iter().map(|n| n.start).fold(0.0, f64::max);
                    let end = s.notes.iter().filter(|n| n.start == last);
                    assert!(end.clone().any(|n| (n.key + 24 - key) % 12 == 0));
                    assert!(end.clone().any(|n| n.hand == Hand::Left));
                }
            }
        }
        let c: Vec<u8> = song(0, 0, 0).notes[..6].iter().map(|n| n.key).collect();
        assert_eq!(c, [48, 60, 50, 62, 52, 64]);
    }
}
