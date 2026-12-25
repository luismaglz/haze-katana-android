//! The name of a chord from the keys held down.

/// Half tones above the root, and what is written after its name. The first that fits best wins.
const KINDS: &[(&[u8], &str)] = &[
    (&[0, 4, 7], ""),
    (&[0, 3, 7], "m"),
    (&[0, 4, 7, 10], "7"),
    (&[0, 4, 7, 11], "maj7"),
    (&[0, 3, 7, 10], "m7"),
    (&[0, 3, 7, 11], "m(maj7)"),
    (&[0, 4, 7, 9], "6"),
    (&[0, 3, 7, 9], "m6"),
    (&[0, 3, 6], "dim"),
    (&[0, 3, 6, 9], "dim7"),
    (&[0, 3, 6, 10], "m7b5"),
    (&[0, 4, 8], "aug"),
    (&[0, 5, 7], "sus4"),
    (&[0, 2, 7], "sus2"),
    (&[0, 5, 7, 10], "7sus4"),
    (&[0, 2, 4, 7], "add9"),
    (&[0, 2, 3, 7], "m(add9)"),
    (&[0, 2, 4, 7, 10], "9"),
    (&[0, 2, 4, 7, 11], "maj9"),
    (&[0, 2, 3, 7, 10], "m9"),
    // without the fifth, as they are often played
    (&[0, 4, 10], "7"),
    (&[0, 4, 11], "maj7"),
    (&[0, 3, 10], "m7"),
    (&[0, 7], "5"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    /// 0 = C .. 11 = B
    pub root: u8,
    pub kind: &'static str,
    /// the lowest key
    pub bass: u8,
}

/// None: a single key, or nothing with a common name.
pub fn chord(keys: &[u8]) -> Option<Chord> {
    let bass = keys.iter().min()? % 12;
    let held = keys.iter().fold(0u16, |m, k| m | 1 << (k % 12));
    let of = |root: u8, kind: &[u8]| kind.iter().fold(0u16, |m, k| m | 1 << ((root + k) % 12));
    // the bass is the root more often than not: C6 rather than Am7/C
    (0..12)
        .map(|i| (bass + i) % 12)
        .flat_map(|root| KINDS.iter().enumerate().map(move |(i, k)| (root, i, k)))
        .filter(|(root, _, k)| of(*root, k.0) == held)
        .min_by_key(|(root, i, _)| (*root != bass, *i))
        .map(|(root, _, k)| Chord {
            root,
            kind: k.1,
            bass,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(keys: &[u8]) -> String {
        const N: [&str; 12] = [
            "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
        ];
        chord(keys).map_or("-".into(), |c| {
            let bass = match c.bass == c.root {
                true => String::new(),
                false => format!("/{}", N[c.bass as usize]),
            };
            format!("{}{}{bass}", N[c.root as usize], c.kind)
        })
    }

    #[test]
    fn chords_have_their_usual_names() {
        for (keys, want) in [
            (&[60, 64, 67][..], "C"),
            (&[48, 60, 64, 67, 72], "C"),
            (&[64, 67, 72], "C/E"),
            (&[57, 60, 64], "Am"),
            (&[55, 59, 62, 65], "G7"),
            (&[59, 62, 65, 67], "G7/B"),
            (&[57, 60, 64, 67], "Am7"),
            (&[60, 64, 67, 69], "C6"),
            (&[59, 62, 65], "Bdim"),
            (&[50, 55, 57], "Dsus4"),
            (&[48, 58, 64], "C7"),
            (&[48, 55], "C5"),
            (&[60, 72], "-"),
            (&[60, 61, 62], "-"),
            (&[], "-"),
        ] {
            assert_eq!(name(keys), want, "{keys:?}");
        }
    }
}
