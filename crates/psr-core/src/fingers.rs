//! Suggests a finger for every note: 1 the thumb, 5 the little finger. The cheapest way through
//! the whole piece for each hand, by what is awkward: stretches, hops of one finger, crossings
//! other than over or under the thumb, the thumb on a black key.

use crate::hands::{Hand, TOGETHER};
use crate::song::Note;

/// Half tones two fingers span at ease: from the thumb's side, by (lower, higher finger) - 1.
const SPAN: [[(i32, i32); 5]; 5] = [
    [(0, 0), (1, 5), (2, 7), (4, 9), (5, 12)],
    [(0, 0), (0, 0), (1, 3), (2, 5), (4, 8)],
    [(0, 0), (0, 0), (0, 0), (1, 3), (2, 6)],
    [(0, 0), (0, 0), (0, 0), (0, 0), (1, 3)],
    [(0, 0); 5],
];
/// A pause this long lets the hand move freely.
const PAUSE: f64 = 0.6;

/// Keys pressed at once by one hand, from the thumb's side, and where they are in the song.
struct Grip {
    at: f64,
    end: f64,
    keys: Vec<(i32, usize)>,
}

fn black(key: i32) -> bool {
    matches!(key.rem_euclid(12), 1 | 3 | 6 | 8 | 10)
}

fn stretch(low: u8, high: u8, d: i32) -> f64 {
    let (a, b) = SPAN[low as usize - 1][high as usize - 1];
    ((a - d).max(d - b).max(0) as f64 * 1.5).min(9.0)
}

/// From finger `f` to `g`, `d` half tones away from the thumb.
fn step(f: u8, g: u8, d: i32) -> f64 {
    if d == 0 {
        return if f == g { 0.0 } else { 2.0 };
    }
    if f == g {
        return 5.0 + d.abs() as f64 * 0.3;
    }
    if (g > f) == (d > 0) {
        return stretch(f.min(g), f.max(g), d.abs());
    }
    let far = (d.abs() - 1) as f64;
    match (f, g) {
        // the thumb goes under, or another finger over it
        (2..=4, 1) | (1, 2..=4) => 2.0 + far * 0.6,
        _ => 11.0 + far * 0.3,
    }
}

/// How the fingers sit on one grip.
fn hold(grip: &Grip, fingers: &[u8], mirror: bool) -> f64 {
    let key = |k: i32| if mirror { -k } else { k };
    let mut cost = 0.0;
    for (&(k, _), f) in grip.keys.iter().zip(fingers) {
        cost += match (f, black(key(k))) {
            (1, true) => 1.2,
            (5, true) => 0.5,
            (4, _) => 0.3,
            (5, _) => 0.2,
            _ => 0.0,
        };
    }
    for (k, f) in grip.keys.windows(2).zip(fingers.windows(2)) {
        cost += stretch(f[0], f[1], k[1].0 - k[0].0);
    }
    cost
}

/// Every way to put `n` fingers down in order.
fn ways(n: usize) -> Vec<Vec<u8>> {
    (0u8..32)
        .filter(|m| m.count_ones() as usize == n)
        .map(|m| (1..=5).filter(|f| m & 1 << (f - 1) != 0).collect())
        .collect()
}

/// One entry for each note; None where one hand has more keys than fingers.
pub fn suggest(notes: &[Note]) -> Vec<Option<u8>> {
    let mut out = vec![None; notes.len()];
    let ways: Vec<Vec<Vec<u8>>> = (0..=5).map(ways).collect();
    for hand in [Hand::Right, Hand::Left] {
        let mirror = hand == Hand::Left;
        let mut grips: Vec<Grip> = vec![];
        for (i, n) in notes.iter().enumerate().filter(|(_, n)| n.hand == hand) {
            // away from the thumb is up for the right hand and down for the left
            let key = if mirror {
                -(n.key as i32)
            } else {
                n.key as i32
            };
            match grips.last_mut() {
                Some(g) if n.start - g.at <= TOGETHER => {
                    g.keys.push((key, i));
                    g.end = g.end.max(n.end);
                }
                _ => grips.push(Grip {
                    at: n.start,
                    end: n.end,
                    keys: vec![(key, i)],
                }),
            }
        }
        for g in &mut grips {
            g.keys.sort();
            g.keys.dedup_by_key(|k| k.0);
        }
        // a grip nobody can hold cuts the piece in two
        for run in grips.split(|g| g.keys.len() > 5) {
            let mut table: Vec<Vec<(f64, usize)>> = vec![];
            for (i, g) in run.iter().enumerate() {
                let row = ways[g.keys.len()].iter().map(|w| {
                    let own = hold(g, w, mirror);
                    let Some(last) = i.checked_sub(1) else {
                        return (own, 0);
                    };
                    let before = &run[last];
                    let ease = if g.at - before.end > PAUSE { 0.2 } else { 1.0 };
                    let from = ways[before.keys.len()].iter().zip(&table[last]);
                    let best = from.enumerate().map(|(j, (v, (cost, _)))| {
                        let ends = [
                            step(v[0], w[0], g.keys[0].0 - before.keys[0].0),
                            step(
                                v[v.len() - 1],
                                w[w.len() - 1],
                                g.keys[w.len() - 1].0 - before.keys[v.len() - 1].0,
                            ),
                        ];
                        (cost + ease * (ends[0] + ends[1]) / 2.0, j)
                    });
                    let best = best.min_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((0.0, 0));
                    (best.0 + own, best.1)
                });
                let row = row.collect();
                table.push(row);
            }
            let Some(end) = table.last() else { continue };
            let last = (0..end.len()).min_by(|a, b| end[*a].0.total_cmp(&end[*b].0));
            let mut way = last.unwrap_or(0);
            for (g, row) in run.iter().zip(&table).rev() {
                for ((_, i), f) in g.keys.iter().zip(&ways[g.keys.len()][way]) {
                    out[*i] = Some(*f);
                }
                way = row[way].1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(keys: &[u8], hand: Hand) -> Vec<Note> {
        let note = |(i, k): (usize, &u8)| Note {
            start: i as f64 * 0.25,
            end: i as f64 * 0.25 + 0.24,
            key: *k,
            velocity: 80,
            hand,
        };
        keys.iter().enumerate().map(note).collect()
    }

    fn fingers(keys: &[u8], hand: Hand) -> String {
        let f = suggest(&line(keys, hand));
        f.iter().map(|f| f.unwrap().to_string()).collect()
    }

    #[test]
    fn five_keys_are_five_fingers() {
        assert_eq!(fingers(&[60, 62, 64, 65, 67], Hand::Right), "12345");
        assert_eq!(fingers(&[48, 50, 52, 53, 55], Hand::Left), "54321");
    }

    #[test]
    fn a_scale_turns_over_the_thumb_as_in_the_books() {
        let up = [60, 62, 64, 65, 67, 69, 71, 72, 74, 76, 77, 79, 81, 83, 84];
        assert_eq!(fingers(&up, Hand::Right), "123123412312345");
        let down: Vec<u8> = up.iter().rev().map(|k| k - 12).collect();
        // the left hand going down is the same movement
        assert_eq!(fingers(&down, Hand::Left).len(), 15);
        assert!(fingers(&down, Hand::Left).starts_with('1'));
    }

    #[test]
    fn chords_are_held_in_order_and_too_many_keys_are_left_out() {
        let mut n = line(&[60, 64, 67], Hand::Right);
        n.iter_mut().for_each(|n| n.start = 0.0);
        let f: Vec<u8> = suggest(&n).into_iter().flatten().collect();
        assert_eq!((f[0], f.len()), (1, 3));
        assert!(f.windows(2).all(|w| w[0] < w[1]));
        let mut n = line(&[48, 50, 52, 53, 55, 57], Hand::Left);
        n.iter_mut().for_each(|n| n.start = 0.0);
        assert!(suggest(&n).iter().all(Option::is_none));
        assert!(suggest(&[]).is_empty());
    }
}
