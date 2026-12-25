//! Drums to play along with: one bar each, repeated on the drum channel.

pub struct Rhythm {
    pub name: &'static str,
    pub beats: u8,
    /// drum key and its hits: `x` normal, `X` loud, `o` soft; the bar is cut evenly
    lines: &'static [(u8, &'static str)],
}

const KICK: u8 = 36;
const STICK: u8 = 37;
const SNARE: u8 = 38;
const HAT: u8 = 42;
const PEDAL: u8 = 44;
const OPEN: u8 = 46;
const RIDE: u8 = 51;
const HIGH: u8 = 76;
const LOW: u8 = 77;

#[rustfmt::skip]
pub const ALL: &[Rhythm] = &[
    Rhythm { name: "Metronome 4/4", beats: 4, lines: &[(HIGH, "X..."), (LOW, ".xxx")] },
    Rhythm { name: "Metronome 3/4", beats: 3, lines: &[(HIGH, "X.."), (LOW, ".xx")] },
    Rhythm { name: "Metronome 2/4", beats: 2, lines: &[(HIGH, "X."), (LOW, ".x")] },
    Rhythm { name: "Pop", beats: 4, lines: &[
        (KICK, "X.....x.x......."), (SNARE, "....X.......X..."), (HAT, "x.o.x.o.x.o.x.o.")] },
    Rhythm { name: "Rock", beats: 4, lines: &[
        (KICK, "X.......X.x....."), (SNARE, "....X.......X..."), (HAT, "X.x.X.x.X.x.X.x.")] },
    Rhythm { name: "Ballad", beats: 4, lines: &[
        (KICK, "X.........x....."), (STICK, "....x.......x..."), (HAT, "x.o.x.o.x.o.x.o.")] },
    Rhythm { name: "Disco", beats: 4, lines: &[
        (KICK, "X...X...X...X..."), (SNARE, "....x.......x..."), (OPEN, "..x...x...x...x.")] },
    Rhythm { name: "Swing", beats: 4, lines: &[
        (KICK, "o.....o....."), (PEDAL, "...x.....x.."), (RIDE, "x..x.ox..x.o")] },
    Rhythm { name: "Bossa nova", beats: 4, lines: &[
        (KICK, "X.....x.x.....x."), (STICK, "x..x..x...x..x.."), (HAT, "o.o.o.o.o.o.o.o.")] },
    Rhythm { name: "Reggae", beats: 4, lines: &[
        (KICK, "........X......."), (STICK, "........x......."), (HAT, "..x...x...x...x.")] },
    Rhythm { name: "Waltz", beats: 3, lines: &[
        (KICK, "X....."), (SNARE, "..o.o."), (HAT, "..x.x.")] },
    Rhythm { name: "March", beats: 2, lines: &[
        (KICK, "X...x..."), (SNARE, "..x...xx"), (HAT, "x.x.x.x.")] },
    Rhythm { name: "Polka", beats: 2, lines: &[
        (KICK, "X.x."), (SNARE, ".x.x"), (HAT, ".x.x")] },
];

impl Rhythm {
    /// Equal parts of the bar.
    pub fn steps(&self) -> usize {
        self.lines.iter().map(|l| l.1.len()).max().unwrap_or(1)
    }

    /// (key, velocity) due at a step.
    pub fn hits(&self, step: usize) -> impl Iterator<Item = (u8, u8)> + '_ {
        self.lines.iter().filter_map(move |(key, line)| {
            let v: u8 = match line.as_bytes().get(step)? {
                b'X' => 115,
                b'x' => 90,
                b'o' => 55,
                _ => return None,
            };
            // measured on the keyboard: at full strength the kit is 10 dB over one piano
            let kit = !matches!(*key, HIGH | LOW);
            Some((*key, if kit { (v as u16 * 3 / 5) as u8 } else { v }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_of_a_rhythm_are_equally_long_and_whole_beats() {
        for r in ALL {
            assert!(r.lines.iter().all(|l| l.1.len() == r.steps()), "{}", r.name);
            assert_eq!(r.steps() % r.beats as usize, 0, "{}", r.name);
            // reggae leaves the first step empty on purpose, the first beat never is
            let beat = r.steps() / r.beats as usize;
            let heard = (0..beat).any(|i| r.hits(i).count() > 0);
            assert!(heard, "{} starts with a silent beat", r.name);
        }
    }
}
