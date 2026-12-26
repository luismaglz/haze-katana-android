//! The songs that come with the app, as text: `C4:1` is middle C for one beat, `r` a rest. The
//! left hand comes from chord names. All tunes are in the public domain.

use psr_core::{Hand, Note, Song};

/// How the left hand plays a chord.
#[derive(Clone, Copy)]
pub enum Left {
    /// one long note
    Root,
    /// two long notes
    Fifth,
    /// low, high, high
    Waltz,
    /// one note at a time
    Broken,
    /// not chords but notes, like the right hand
    Notes,
}

pub struct Tune {
    pub id: &'static str,
    pub title: &'static str,
    pub author: &'static str,
    /// index into [`GROUPS`]
    pub group: usize,
    pub level: u8,
    pub beats: u8,
    pub bpm: f64,
    pub right: String,
    pub how: Left,
    pub left: String,
}

pub const GROUPS: [&str; 5] = ["Beginner", "Carols", "Well known", "Classical", "Exercises"];
const START: usize = 0;
const XMAS: usize = 1;
const KNOWN: usize = 2;
const CLASSIC: usize = 3;
const DRILL: usize = 4;

/// A MIDI key from a name like `F#4` or `Bb3`.
fn key(name: &str) -> Option<u8> {
    let mut c = name.chars();
    let base = match c.next()? {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest = c.as_str();
    let (shift, octave) = match rest.as_bytes().first()? {
        b'#' => (1, &rest[1..]),
        b'b' => (-1, &rest[1..]),
        _ => (0, rest),
    };
    let octave: i32 = octave.parse().ok()?;
    u8::try_from((octave + 1) * 12 + base + shift).ok()
}

fn words(text: &str) -> impl Iterator<Item = (&str, f64)> {
    text.split_whitespace().filter(|w| *w != "|").map(|w| {
        let (name, len) = w.split_once(':').unwrap_or((w, "1"));
        (name, len.parse().unwrap_or_else(|_| panic!("beats: {w}")))
    })
}

/// Lowest key of the chord and the keys above it, in half tones.
fn chord(name: &str) -> (u8, [u8; 3]) {
    let (name, seventh) = match name.strip_suffix('7') {
        Some(n) => (n, true),
        None => (name, false),
    };
    let (name, minor) = match name.strip_suffix('m') {
        Some(n) => (n, true),
        None => (name, false),
    };
    let root = key(&format!("{name}3")).unwrap_or_else(|| panic!("chord: {name}"));
    // G2 to Fis3: clear of the melody
    let root = if root > 54 { root - 12 } else { root };
    let third = if minor { 3 } else { 4 };
    (root, [0, third, if seventh { 10 } else { 7 }])
}

impl Tune {
    pub fn song(&self) -> Song {
        let beat = 60.0 / self.bpm;
        let mut notes = vec![];
        let mut put = |at: f64, len: f64, key: u8, hand| {
            notes.push(Note {
                start: at * beat,
                // a gap, so that a repeated key is heard twice
                end: (at + len * 0.95) * beat,
                key,
                velocity: if hand == Hand::Right { 84 } else { 64 },
                hand,
            })
        };
        let mut line = |text: &str, hand| {
            let mut at = 0.0;
            for (names, len) in words(text) {
                for n in names.split('+').filter(|n| *n != "r") {
                    let k = key(n).unwrap_or_else(|| panic!("{}: {n}", self.title));
                    put(at, len, k, hand);
                }
                at += len;
            }
        };
        line(&self.right, Hand::Right);
        if let Left::Notes = self.how {
            line(&self.left, Hand::Left);
        } else {
            let mut at = 0.0;
            for (name, len) in words(&self.left) {
                if name != "r" {
                    let (root, up) = chord(name);
                    let mut left = |at, len, k| put(at, len, k, Hand::Left);
                    match self.how {
                        Left::Root => left(at, len, root),
                        Left::Fifth => {
                            left(at, len, root);
                            left(at, len, root + up[2]);
                        }
                        Left::Waltz => {
                            left(at, 1.0, root);
                            for b in 1..len as usize {
                                left(at + b as f64, 1.0, root + up[1]);
                                left(at + b as f64, 1.0, root + up[2]);
                            }
                        }
                        Left::Broken => {
                            for b in 0..len as usize {
                                left(at + b as f64, 1.0, root + up[[0, 2, 1, 2][b % 4]]);
                            }
                        }
                        Left::Notes => {}
                    }
                }
                at += len;
            }
        }
        song(self.title, notes, self.beats, self.bpm)
    }

    /// Beats of the right and of the left hand.
    #[cfg(test)]
    fn lengths(&self) -> (f64, f64) {
        let sum = |t: &str| words(t).map(|w| w.1).sum::<f64>();
        (sum(&self.right), sum(&self.left))
    }
}

pub fn song(title: &str, mut notes: Vec<Note>, beats: u8, bpm: f64) -> Song {
    notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.key.cmp(&b.key)));
    let length = notes.iter().fold(0.0, |m: f64, n| m.max(n.end));
    let bar = beats as f64 * 60.0 / bpm;
    let count = (length / bar - 0.01).ceil().max(1.0) as usize;
    Song {
        title: title.into(),
        notes,
        bars: (0..count).map(|b| b as f64 * bar).collect(),
        beats: vec![beats; count],
        length: count as f64 * bar,
    }
}

/// Bach's prelude: each bar is five keys, broken the same way twice.
fn prelude() -> (String, String) {
    let bars = "C4 E4 G4 C5 E5|C4 D4 A4 D5 F5|B3 D4 G4 D5 F5|C4 E4 G4 C5 E5|C4 E4 A4 E5 A5|\
        C4 D4 F#4 A4 D5|B3 D4 G4 D5 G5|B3 C4 E4 G4 C5|A3 C4 E4 G4 C5|D3 A3 D4 F#4 C5|\
        G3 B3 D4 G4 B4|G3 Bb3 E4 G4 C#5|F3 A3 D4 A4 D5|F3 Ab3 D4 F4 B4|E3 G3 C4 G4 C5|\
        E3 F3 A3 C4 F4|D3 F3 A3 C4 F4|G2 D3 G3 B3 F4|C3 E3 G3 C4 E4|C3 G3 Bb3 C4 E4|\
        F2 F3 A3 C4 E4|F#2 C3 A3 C4 Eb4|Ab2 F3 B3 C4 D4|G2 F3 G3 B3 D4|G2 E3 G3 C4 E4|\
        G2 D3 G3 C4 F4|G2 D3 G3 B3 F4|G2 Eb3 A3 C4 F#4|G2 E3 G3 C4 G4|G2 D3 G3 C4 F4|\
        G2 D3 G3 B3 F4|C2 C3 G3 Bb3 E4";
    let (mut right, mut left) = (String::new(), String::new());
    for bar in bars.split('|') {
        let k: Vec<&str> = bar.split_whitespace().collect();
        let (a, b, c, d, e) = (k[0], k[1], k[2], k[3], k[4]);
        for _ in 0..2 {
            right += &format!("r:0.5 {c}:.25 {d}:.25 {e}:.25 {c}:.25 {d}:.25 {e}:.25 ");
            left += &format!("{a}:.25 {b}:1.75 ");
        }
    }
    right += "r:0.5 F3:.25 A3:.25 C4:.25 F4:.25 C4:.25 A3:.25 C4:.25 A3:.25 F3:.25 A3:.25 \
        F3:.25 D3:.25 F3:.25 D3:.25 ";
    left += "C2:.25 C3:3.75 ";
    right += "r:0.5 G4:.25 B4:.25 D5:.25 F5:.25 D5:.25 B4:.25 D5:.25 B4:.25 G4:.25 B4:.25 \
        D4:.25 F4:.25 E4:.25 D4:.25 E4+G4+C5:4";
    left += "C2:.25 B2:3.75 C2+C3:4";
    (right, left)
}

/// The same figure from each step of the C major scale, up from `octave`.
fn climb(figure: &[usize], len: f64, octave: usize, starts: impl Iterator<Item = usize>) -> String {
    let mut out = String::new();
    for s in starts {
        for f in figure {
            let n = s + f;
            let name = ["C", "D", "E", "F", "G", "A", "B"][n % 7];
            out += &format!("{name}{}:{len} ", octave + n / 7);
        }
    }
    out
}

pub fn all() -> Vec<Tune> {
    use Left::*;
    #[allow(clippy::too_many_arguments)]
    fn t(
        id: &'static str,
        title: &'static str,
        author: &'static str,
        group: usize,
        level: u8,
        (beats, bpm): (u8, f64),
        right: &str,
        (how, left): (Left, &str),
    ) -> Tune {
        Tune {
            id,
            title,
            author,
            group,
            level,
            beats,
            bpm,
            right: right.into(),
            how,
            left: left.into(),
        }
    }
    let folk = "traditional";

    let john = "C4 D4 E4 C4 | C4 D4 E4 C4 | E4 F4 G4:2 | E4 F4 G4:2 | \
        G4:.5 A4:.5 G4:.5 F4:.5 E4 C4 | G4:.5 A4:.5 G4:.5 F4:.5 E4 C4 | C4 G3 C4:2 | C4 G3 C4:2";
    let a = "C4 C4 G4 G4 | A4 A4 G4:2 | F4 F4 E4 E4 | D4 D4 C4:2 | ";
    let b = "G4 G4 F4 F4 | E4 E4 D4:2 | ";
    let low = "C3:4 F3:2 C3:2 F3:2 C3:2 G2:2 C3:2 ";
    let cat = "G4 E4 E4 | F4 D4 D4 | C4 E4 G4 | G4 E4 E4 | F4 D4 D4 | C4 E4 C4 ";
    let jingle = "E4 E4 E4:2 | E4 E4 E4:2 | E4 G4 C4:1.5 D4:.5 | E4:4 | \
        F4 F4 F4:1.5 F4:.5 | F4 E4 E4 E4:.5 E4:.5 | ";
    let lulaj = "E4 E4:.5 D4:.5 E4 | F4 F4 E4 | D4 G4:1.5 F4:.5 | F4 E4:2 ";
    let deck = "G4:1.5 F4:.5 E4 D4 | C4 D4 E4 C4 | ";
    let deck1 = "D4:.5 E4:.5 F4:.5 D4:.5 E4:1.5 D4:.5 | C4 B3 C4:2 | ";
    let tree = "G4:.75 G4:.25 G4 A4 | B4:.75 B4:.25 B4:1.5 B4:.5 | A4:.5 B4:.5 C5 F#4 | ";
    let donald = "C5 C5 C5 G4 | A4 A4 G4:2 | E5 E5 D5 D5 | ";
    let theme = "E5:2 A4:.5 B4:.5 C5:.5 D5:.5 | E5:1.5 C5:.5 E5:1.5 C5:.5 | \
        E5:1.5 A4:.5 C5:.5 A4:.5 F4:.5 C5:.5 | ";
    let largo = "E4:1.5 G4:.5 G4:2 | E4:1.5 D4:.5 C4:2 | D4:1.5 E4:.5 G4:1.5 E4:.5 | D4:4 | \
        E4:1.5 G4:.5 G4:2 | E4:1.5 D4:.5 C4:2 | D4:1.5 E4:.5 D4:1.5 C4:.5 | C4:4 | ";
    let largo1 = "A4:1.5 C5:.5 C5:2 | B4 G4 A4:2 | A4:1.5 C5:.5 B4 G4 | A4:4 | ";
    let green = "C5:2 D5 | E5:1.5 F5:.5 E5 | D5:2 B4 | G4:1.5 A4:.5 B4 | ";
    let green1 = "G5:3 | G5:1.5 F#5:.5 E5 | D5:2 B4 | G4:1.5 A4:.5 B4 | ";
    let green2 = "C5:1.5 B4:.5 A4 | G#4:1.5 F#4:.5 G#4 | A4:3 | A4:3 ";
    let green3 = "C5:2 A4 | A4:1.5 G#4:.5 A4 | B4:2 G#4 | ";
    let august = "G4:1.5 A4:.5 G4:.5 F4:.5 | E4 C4 C4 | D4 G3 G3 | ";
    let (bach_r, bach_l) = prelude();
    let up = |o| climb(&[0, 1, 2, 3, 4, 5, 6, 7], 1.0, o, std::iter::once(0));
    let down = |o: usize| {
        let mut w: Vec<String> = up(o).split_whitespace().map(String::from).collect();
        w.reverse();
        w.join(" ")
    };
    let five = |o| climb(&[0, 1, 2, 3, 4, 3, 2, 1], 1.0, o, std::iter::once(0));
    let hanon = |o| climb(&[0, 2, 3, 4, 5, 4, 3, 2], 0.5, o, 0..8) + &format!("C{}:4", o + 1);

    vec![
        t("john", "Frère Jacques", folk, START, 1, (4, 100.0), john,
            (Root, "C:4 C:4 C:4 C:4 C:4 C:4 C:4 C:4")),
        t("mary", "Mary Had a Little Lamb", "Lowell Mason", START, 1, (4, 100.0),
            "E4 D4 C4 D4 | E4 E4 E4:2 | D4 D4 D4:2 | E4 G4 G4:2 | \
             E4 D4 C4 D4 | E4 E4 E4 E4 | D4 D4 E4 D4 | C4:4",
            (Root, "C:4 C:4 G:4 C:4 C:4 C:4 G:4 C:4")),
        t("cat", "The Kitten on the Fence", folk, START, 1, (3, 110.0), &format!("{cat} | {cat}"),
            (Root, "C:3 G:3 C:3 C:3 G:3 C:3 C:3 G:3 C:3 C:3 G:3 C:3")),
        t("star", "Twinkle, Twinkle, Little Star", "French tune", START, 2, (4, 100.0),
            &format!("{a}{b}{b}{a}"),
            (Notes, &format!("{low} C3:2 F3:2 C3:2 G2:2 C3:2 F3:2 C3:2 G2:2 {low}"))),
        t("bridge", "London Bridge", folk, START, 1, (4, 110.0),
            "G4:1.5 A4:.5 G4 F4 | E4 F4 G4:2 | D4 E4 F4:2 | E4 F4 G4:2 | \
             G4:1.5 A4:.5 G4 F4 | E4 F4 G4:2 | D4:2 G4:2 | E4 C4:3",
            (Root, "C:4 C:4 G:4 C:4 C:4 C:4 G:4 C:4")),
        t("donald", "Old MacDonald Had a Farm", folk, START, 2, (4, 120.0),
            &format!("{donald} C5:3 G4 | {donald} C5:3 G4:.5 G4:.5 | C5 C5 C5 G4:.5 G4:.5 | \
             C5 C5 C5:2 | C5:.5 C5:.5 C5 C5:.5 C5:.5 C5 | C5:.5 C5:.5 C5:.5 C5:.5 C5 C5 | \
             {donald} C5:4"),
            (Root, "C:4 F:2 C:2 C:2 G:2 C:4 C:4 F:2 C:2 C:2 G:2 C:4 C:4 C:4 C:4 C:4 \
             C:4 F:2 C:2 C:2 G:2 C:4")),
        t("lulaj", "Lulajże, Jezuniu", "Polish carol", XMAS, 2, (3, 84.0),
            &format!("E4 E4:.5 D4:.5 E4 | F4 F4 E4 | D4 D4 E4:.5 F4:.5 | A4 G4:2 | {lulaj} | \
             G4 G4 C5:.5 B4:.5 | A4 A4:.5 G4:.5 A4:.5 G4:.5 | F4 F4 A4 | A4 G4:2 | {lulaj} | \
             G4 G4 C5:.5 B4:.5 | A4 A4:.5 G4:.5 A4:.5 G4:.5 | F4 F4 A4 | A4 G4:2 | {lulaj}"),
            (Waltz, "C:3 F:3 G:3 C:3 C:3 F:3 G:3 C:3 C:3 F:3 F:3 C:3 C:3 F:3 G:3 C:3 \
             C:3 F:3 F:3 C:3 C:3 F:3 G:3 C:3")),
        t("wsrod", "Wśród nocnej ciszy", "Polish carol", XMAS, 3, (4, 110.0),
            "r D5 C5:2 | B4 C5:.5 B4:.5 A4:2 | r D5 E5:2 | D5 C5 B4:2 | \
             r D5 C5:2 | B4 C5:.5 B4:.5 A4:2 | r D5 E5:2 | D5 C5 B4:2 | \
             B4 D5:3 | E5:2 D5:2 | B4 D5 B4 D5 | E5 D5:.5 C5:.5 D5 C5 | \
             B4:3 C5 | D5 C5 B4 A4 | B4:3 C5 | D5:.5 C5:.5 B4:.5 A4:.5 G4:2 | G4:4",
            (Fifth, "D:4 G:2 D:2 C:4 G:4 D:4 G:2 D:2 C:4 G:4 G:4 C:2 G:2 G:4 C:2 D:2 \
             G:4 D:4 G:4 D:2 G:2 G:4")),
        t("silent", "Silent Night", "Franz Xaver Gruber", XMAS, 2, (3, 84.0),
            "G4:1.5 A4:.5 G4 | E4:3 | G4:1.5 A4:.5 G4 | E4:3 | D5:2 D5 | B4:3 | C5:2 C5 | G4:3 | \
             A4:2 A4 | C5:1.5 B4:.5 A4 | G4:1.5 A4:.5 G4 | E4:3 | \
             A4:2 A4 | C5:1.5 B4:.5 A4 | G4:1.5 A4:.5 G4 | E4:3 | \
             D5:2 D5 | F5:1.5 D5:.5 B4 | C5:3 | E5:3 | \
             C5:1.5 G4:.5 E4 | G4:1.5 F4:.5 D4 | C4:3 | C4:3",
            (Waltz, "C:3 C:3 C:3 C:3 G:3 G:3 C:3 C:3 F:3 F:3 C:3 C:3 F:3 F:3 C:3 C:3 \
             G:3 G:3 C:3 C:3 C:3 G:3 C:3 C:3")),
        t("jingle", "Jingle Bells", "James Lord Pierpont", XMAS, 2, (4, 130.0),
            &format!("{jingle} E4 D4 D4 E4 | D4:2 G4:2 | {jingle} G4 G4 F4 D4 | C4:4"),
            (Fifth, "C:4 C:4 C:4 C:4 F:4 C:4 D:4 G:4 C:4 C:4 C:4 C:4 F:4 C:4 G:4 C:4")),
        t("wish", "We Wish You a Merry Christmas", "English tune", XMAS, 3, (3, 130.0),
            "r:2 G4 | C5 C5:.5 D5:.5 C5:.5 B4:.5 | A4 A4 A4 | D5 D5:.5 E5:.5 D5:.5 C5:.5 | \
             B4 G4 G4 | E5 E5:.5 F5:.5 E5:.5 D5:.5 | C5 A4 G4:.5 G4:.5 | A4 D5 B4 | C5:2 G4 | \
             C5 C5 C5 | B4:2 B4 | C5 B4 A4 | G4:2 D5 | E5 D5 C5 | G5 G4 G4:.5 G4:.5 | \
             A4 D5 B4 | C5:3",
            (Waltz, "r:3 C:3 F:3 D:3 G:3 E:3 Am:3 G:3 C:3 C:3 G:3 Am:3 G:3 C:3 C:3 G:3 C:3")),
        t("joy", "Joy to the World", "Lowell Mason", XMAS, 3, (4, 100.0),
            "C5:2 B4:1.5 A4:.5 | G4:3 F4 | E4:2 D4:2 | C4:3 G4 | A4:3 A4 | B4:3 B4 | C5:3 C5 | \
             C5 B4 A4 G4 | G4:1.5 F4:.5 E4 C5 | C5 B4 A4 G4 | G4:1.5 F4:.5 E4 E4 | \
             E4 E4 E4 E4:.5 F4:.5 | G4:3 F4:.5 E4:.5 | D4 D4 D4 D4:.5 E4:.5 | F4:3 E4:.5 D4:.5 | \
             C4 C5:2 A4 | G4:1.5 F4:.5 E4 F4 | E4:2 D4:2 | C4:4",
            (Root, "C:4 C:4 C:2 G:2 C:4 F:4 G:4 C:4 C:4 C:4 C:4 C:4 C:4 C:4 G:4 G:4 \
             C:2 F:2 C:4 C:2 G:2 C:4")),
        t("tree", "O Tannenbaum", "German tune", XMAS, 3, (3, 100.0),
            &format!("r:2.5 D4:.5 | {tree} A4 G4 r:.5 D4:.5 | {tree} A4 G4 r:.5 D5:.5 | \
             D5:.5 B4:.5 E5:1.5 D5:.5 | D5:.5 C5:.5 C5:1.5 C5:.5 | C5:.5 A4:.5 D5:1.5 C5:.5 | \
             C5:.5 B4:.5 B4 r:.5 D4:.5 | {tree} A4 G4:2"),
            (Waltz, "r:3 G:3 G:3 D:3 G:3 G:3 G:3 D:3 G:3 C:3 D:3 D:3 G:3 G:3 G:3 D:3 G:3")),
        t("deck", "Deck the Halls", "Welsh tune", XMAS, 3, (4, 130.0),
            &format!("{deck}{deck1}{deck}{deck1} D4:1.5 E4:.5 F4 D4 | E4:1.5 F4:.5 G4 D4 | \
             E4:.5 F#4:.5 G4 A4:.5 B4:.5 C5 | B4 A4 G4:2 | {deck} \
             A4:.5 A4:.5 A4:.5 A4:.5 G4:1.5 F4:.5 | E4 D4 C4:2"),
            (Root, "C:4 C:4 G:4 G:2 C:2 C:4 C:4 G:4 G:2 C:2 G:4 C:4 G:4 D:2 G:2 \
             C:4 C:4 F:2 C:2 G:2 C:2")),
        t("adeste", "Adeste fideles", "Latin hymn", XMAS, 3, (4, 110.0),
            "r:3 C5 | C5:2 G4 C5 | D5:2 G4:2 | E5 D5 E5 F5 | E5:2 D5 C5 | C5:2 B4 A4 | \
             B4 C5 D5 E5 | B4:2 A4:1.5 G4:.5 | G4:4 | G5:2 F5 E5 | F5:2 E5:2 | D5 E5 C5 D5 | \
             B4:1.5 A4:.5 G4 C5 | C5 B4 C5 D5 | C5:2 G4 E5 | E5 D5 E5 F5 | E5:2 D5 E5 | \
             F5 E5 D5 C5 | B4:2 C5 F5 | E5:2 D5:1.5 C5:.5 | C5:4",
            (Root, "r:4 C:4 G:4 C:4 C:4 F:4 G:4 D:4 G:4 C:4 F:2 C:2 G:4 G:4 G:4 C:4 C:4 C:4 \
             F:4 G:4 C:2 G:2 C:4")),
        t("birthday", "Happy Birthday", "Patty and Mildred Hill", KNOWN, 2, (3, 100.0),
            "r:2 G4:.75 G4:.25 | A4 G4 C5 | B4:2 G4:.75 G4:.25 | A4 G4 D5 | C5:2 G4:.75 G4:.25 | \
             G5 E5 C5 | B4 A4 F5:.75 F5:.25 | E5 C5 D5 | C5:3",
            (Waltz, "r:3 C:3 G:3 G:3 C:3 C:3 F:3 G:3 C:3")),
        t("saints", "When the Saints", "spiritual", KNOWN, 2, (4, 140.0),
            "r C4 E4 F4 | G4:4 | r C4 E4 F4 | G4:4 | r C4 E4 F4 | G4:2 E4:2 | C4:2 E4:2 | D4:4 | \
             r E4 E4 D4 | C4:3 C4 | E4:2 G4 G4 | F4:4 | r:2 E4 F4 | G4:2 E4:2 | C4:2 D4:2 | C4:4",
            (Fifth, "r:4 C:4 C:4 C:4 C:4 C:4 C:4 G:4 G:4 C:4 C:4 F:4 F:4 C:4 G:4 C:4")),
        t("grace", "Amazing Grace", folk, KNOWN, 2, (3, 80.0),
            "r:2 G4 | C5:2 E5:.5 C5:.5 | E5:2 D5 | C5:2 A4 | G4:2 G4 | C5:2 E5:.5 C5:.5 | \
             E5:2 D5 | G5:5 E5 | G5:2 E5:.5 C5:.5 | E5:2 D5 | C5:2 A4 | G4:2 G4 | \
             C5:2 E5:.5 C5:.5 | E5:2 D5 | C5:3",
            (Waltz, "r:3 C:3 C:3 F:3 C:3 C:3 C:3 G:3 G:3 C:3 C:3 F:3 C:3 C:3 G:3 C:3")),
        t("yankee", "Yankee Doodle", folk, KNOWN, 2, (4, 140.0),
            "C5 C5 D5 E5 | C5 E5 D5 G4 | C5 C5 D5 E5 | C5:2 B4:2 | C5 C5 D5 E5 | F5 E5 D5 C5 | \
             B4 G4 A4 B4 | C5:2 C5:2 | A4:1.5 B4:.5 A4 G4 | A4 B4 C5:2 | G4:1.5 A4:.5 G4 F4 | \
             E4:2 G4:2 | A4:1.5 B4:.5 A4 G4 | A4 B4 C5 A4 | G4 C5 B4 D5 | C5:2 C5:2",
            (Root, "C:4 C:2 G:2 C:4 C:2 G:2 C:4 F:4 G:4 C:4 F:4 F:4 C:4 C:4 F:4 F:4 G:4 C:4")),
        t("auld", "Auld Lang Syne", "Scottish tune", KNOWN, 3, (4, 100.0),
            "r:3 G4 | C5:1.5 C5:.5 C5 E5 | D5:1.5 C5:.5 D5 E5 | C5:1.5 C5:.5 E5 G5 | A5:3 A5 | \
             G5:1.5 E5:.5 E5 C5 | D5:1.5 C5:.5 D5 E5 | C5:1.5 A4:.5 A4 G4 | C5:3 A5 | \
             G5:1.5 E5:.5 E5 C5 | D5:1.5 C5:.5 D5 A5 | G5:1.5 E5:.5 E5 G5 | A5:3 A5 | \
             G5:1.5 E5:.5 E5 C5 | D5:1.5 C5:.5 D5 E5 | C5:1.5 A4:.5 A4 G4 | C5:4",
            (Fifth, "r:4 C:4 G:4 C:4 F:4 C:4 G:4 F:4 C:4 C:4 G:4 C:4 F:4 C:4 G:4 F:4 C:4")),
        t("august", "Oh du lieber Augustin", "Viennese tune", KNOWN, 2, (3, 150.0),
            &format!("{august} E4 C4 C4 | {august} C4:3 | D4 G3 G3 | E4 C4 C4 | D4 G3 G3 | \
             E4 C4 C4 | {august} C4:3"),
            (Root, "C:3 C:3 G:3 C:3 C:3 C:3 G:3 C:3 G:3 C:3 G:3 C:3 C:3 C:3 G:3 C:3")),
        t("green", "Greensleeves", "English tune", KNOWN, 3, (3, 110.0),
            &format!("r:2 A4 | {green} {green3} E4:2 A4 | {green} {green2} | \
             {green1} {green3} E4:3 | {green1} {green2}"),
            (Waltz, "r:3 Am:3 Am:3 G:3 G:3 Am:3 Am:3 E:3 E:3 Am:3 Am:3 G:3 G:3 Am:3 E:3 Am:3 \
             Am:3 C:3 C:3 G:3 G:3 Am:3 Am:3 E:3 E:3 C:3 C:3 G:3 G:3 Am:3 E:3 Am:3 Am:3")),
        t("brahms", "Lullaby", "Johannes Brahms", CLASSIC, 3, (3, 80.0),
            "r:2 E4:.5 E4:.5 | G4:2 E4:.5 E4:.5 | G4:2 E4:.5 G4:.5 | C5 B4:1.5 A4:.5 | \
             A4 G4 D4:.5 E4:.5 | F4 D4 D4:.5 E4:.5 | F4:2 D4:.5 F4:.5 | B4:.5 A4:.5 G4 B4 | \
             C5:2 C4:.5 C4:.5 | C5:2 A4:.5 F4:.5 | G4:2 E4:.5 C4:.5 | F4 G4 A4 | \
             G4:2 C4:.5 C4:.5 | C5:2 A4:.5 F4:.5 | G4:2 E4:.5 C4:.5 | F4 E4 D4 | C4:3",
            (Waltz, "r:3 C:3 C:3 C:3 C:3 G:3 G:3 G:3 C:3 F:3 C:3 G:3 C:3 F:3 C:3 G:3 C:3")),
        t("elise", "Für Elise, theme", "Ludwig van Beethoven", CLASSIC, 4, (3, 130.0),
            "r:2 E5:.5 D#5:.5 | E5:.5 D#5:.5 E5:.5 B4:.5 D5:.5 C5:.5 | A4 r:.5 C4:.5 E4:.5 A4:.5 | \
             B4 r:.5 E4:.5 G#4:.5 B4:.5 | C5 r:.5 E4:.5 E5:.5 D#5:.5 | \
             E5:.5 D#5:.5 E5:.5 B4:.5 D5:.5 C5:.5 | A4 r:.5 C4:.5 E4:.5 A4:.5 | \
             B4 r:.5 E4:.5 C5:.5 B4:.5 | A4:2 E5:.5 D#5:.5 | \
             E5:.5 D#5:.5 E5:.5 B4:.5 D5:.5 C5:.5 | A4 r:.5 C4:.5 E4:.5 A4:.5 | \
             B4 r:.5 E4:.5 G#4:.5 B4:.5 | C5 r:.5 E4:.5 E5:.5 D#5:.5 | \
             E5:.5 D#5:.5 E5:.5 B4:.5 D5:.5 C5:.5 | A4 r:.5 C4:.5 E4:.5 A4:.5 | \
             B4 r:.5 E4:.5 C5:.5 B4:.5 | A4:3",
            (Notes, "r:3 r:3 A2:.5 E3:.5 A3:.5 r:1.5 E2:.5 E3:.5 G#3:.5 r:1.5 \
             A2:.5 E3:.5 A3:.5 r:1.5 r:3 A2:.5 E3:.5 A3:.5 r:1.5 E2:.5 E3:.5 G#3:.5 r:1.5 \
             A2:.5 E3:.5 A3:.5 r:1.5 r:3 A2:.5 E3:.5 A3:.5 r:1.5 E2:.5 E3:.5 G#3:.5 r:1.5 \
             A2:.5 E3:.5 A3:.5 r:1.5 r:3 A2:.5 E3:.5 A3:.5 r:1.5 E2:.5 E3:.5 G#3:.5 r:1.5 \
             A2:.5 E3:.5 A3:2")),
        t("canon", "Canon in D major, simplified", "Johann Pachelbel", CLASSIC, 3, (4, 80.0),
            "E5:2 D5:2 | C5:2 B4:2 | A4:2 G4:2 | A4:2 B4:2 | C5:2 B4:2 | A4:2 G4:2 | F4:2 E4:2 | \
             F4:2 D4:2 | E5 C5 D5 B4 | C5 A4 B4 G4 | A4 F4 G4 E4 | A4 F4 B4 D5 | C5:4",
            (Fifth, "C:2 G:2 Am:2 Em:2 F:2 C:2 F:2 G:2 C:2 G:2 Am:2 Em:2 F:2 C:2 F:2 G:2 \
             C:2 G:2 Am:2 Em:2 F:2 C:2 F:2 G:2 C:4")),
        t("prelude", "Prelude in C major", "Johann Sebastian Bach", CLASSIC, 5, (4, 66.0),
            &bach_r, (Notes, &bach_l)),
        t("swan", "Swan Lake, theme", "Pyotr Tchaikovsky", CLASSIC, 3, (4, 84.0),
            &format!("{theme} A4:2 r:.5 D5:.5 C5:.5 B4:.5 | {theme} A4:4"),
            (Broken, "Am:4 Am:4 F:4 Am:4 Am:4 Am:4 F:4 Am:4")),
        t("largo", "From the New World, Largo", "Antonín Dvořák", CLASSIC, 2, (4, 66.0),
            &format!("{largo}{largo1}{largo1}{largo}"),
            (Fifth, "C:4 C:4 G:4 G:4 C:4 C:4 G:4 C:4 Am:4 Em:2 Am:2 Am:2 Em:2 Am:4 \
             Am:4 Em:2 Am:2 Am:2 Em:2 Am:4 C:4 C:4 G:4 G:4 C:4 C:4 G:4 C:4")),
        t("morning", "Morning Mood", "Edvard Grieg", CLASSIC, 2, (3, 110.0),
            "G5 E5 D5 | C5 D5 E5 | G5 E5 D5 | C5 D5:.5 E5:.5 D5:.5 E5:.5 | \
             G5 E5 G5 | A5 E5 A5 | G5 E5 D5 | C5:3",
            (Fifth, "C:3 C:3 C:3 C:3 Em:3 Am:3 C:3 C:3")),
        t("five", "Five fingers", "exercise", DRILL, 1, (4, 100.0),
            &format!("{0}{0} C4:4", five(4)),
            (Notes, &format!("{0}{0} C3:4", five(3)))),
        t("scale", "C major scale", "exercise", DRILL, 2, (4, 100.0),
            &format!("{} {} {} {}", up(4), down(4), up(4), down(4)),
            (Notes, &format!("{} {} {} {}", up(3), down(3), up(3), down(3)))),
        t("chords", "Chords C, F, G", "exercise", DRILL, 2, (4, 80.0),
            "C4+E4+G4:2 C4+E4+G4:2 | C4+F4+A4:2 C4+F4+A4:2 | B3+D4+G4:2 B3+D4+G4:2 | C4+E4+G4:4 | \
             C4+E4+G4:2 C4+F4+A4:2 | C4+E4+G4:2 B3+D4+G4:2 | C4+E4+A4:2 B3+D4+G4:2 | C4+E4+G4:4",
            (Root, "C:4 F:4 G:4 C:4 C:2 F:2 C:2 G:2 Am:2 G:2 C:4")),
        t("hanon", "Hanon no. 1, going up", "Charles-Louis Hanon", DRILL, 3, (4, 80.0),
            &hanon(4), (Notes, &hanon(3))),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_keys() {
        assert_eq!(key("C4"), Some(60));
        assert_eq!((key("F#2"), key("Bb3")), (Some(42), Some(58)));
        assert_eq!((key("H4"), key("r")), (None, None));
        assert_eq!(chord("Am"), (45, [0, 3, 7]));
        assert_eq!(chord("G7"), (43, [0, 4, 10]));
    }

    /// A slip in the text shows as a hand that ends elsewhere, or a note across a bar line.
    #[test]
    fn both_hands_fill_the_same_whole_bars() {
        for t in all() {
            let (r, l) = t.lengths();
            assert!((r - l).abs() < 1e-6, "{}: right {r}, left {l}", t.title);
            assert!(
                (r / t.beats as f64).fract() < 1e-6,
                "{}: {r} beats",
                t.title
            );
            let mut at = 0.0;
            for bar in t.right.split('|').filter(|_| t.right.contains('|')) {
                at += words(bar).map(|w| w.1).sum::<f64>();
                let off = (at / t.beats as f64).fract();
                assert!(off < 1e-6, "{}: bar line inside a bar: {bar}", t.title);
            }
        }
    }
}
