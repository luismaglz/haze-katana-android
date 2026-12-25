//! The sending tests. Only messages from the MIDI standard: no guessed Yamaha SysEx.
//! Each test plays a note, changes one thing, plays the same note, then puts back the General
//! MIDI default (the value from before the test cannot be read over MIDI).

pub struct Test {
    pub name: &'static str,
    /// what to listen for
    pub expect: &'static str,
    /// messages between the two notes, channel 0
    change: &'static [&'static [u8]],
    restore: &'static [&'static [u8]],
}

pub const TESTS: &[Test] = &[
    Test {
        name: "note",
        expect: "dwie takie same nuty",
        change: &[],
        restore: &[],
    },
    Test {
        name: "program",
        expect: "druga nuta innym brzmieniem (GM 20, organy)",
        change: &[&[0xB0, 0, 0], &[0xB0, 32, 0], &[0xC0, 19]],
        restore: &[&[0xB0, 0, 0], &[0xB0, 32, 0], &[0xC0, 0]],
    },
    Test {
        name: "volume",
        expect: "druga nuta dużo ciszej",
        change: &[&[0xB0, 7, 25]],
        restore: &[&[0xB0, 7, 100]],
    },
    Test {
        name: "expression",
        expect: "druga nuta dużo ciszej",
        change: &[&[0xB0, 11, 30]],
        restore: &[&[0xB0, 11, 127]],
    },
    Test {
        name: "pan",
        expect: "druga nuta tylko z lewej",
        change: &[&[0xB0, 10, 0]],
        restore: &[&[0xB0, 10, 64]],
    },
    Test {
        name: "sustain",
        expect: "druga nuta wybrzmiewa po puszczeniu",
        change: &[&[0xB0, 64, 127]],
        restore: &[&[0xB0, 64, 0]],
    },
    Test {
        name: "reverb",
        expect: "druga nuta z dużym pogłosem",
        change: &[&[0xB0, 91, 127]],
        restore: &[&[0xB0, 91, 40]],
    },
    Test {
        name: "chorus",
        expect: "druga nuta z chorusem",
        change: &[&[0xB0, 93, 127]],
        restore: &[&[0xB0, 93, 0]],
    },
    Test {
        name: "cutoff",
        expect: "druga nuta ciemniejsza",
        change: &[&[0xB0, 74, 0]],
        restore: &[&[0xB0, 74, 64]],
    },
    Test {
        name: "attack",
        expect: "druga nuta narasta powoli",
        change: &[&[0xB0, 73, 110]],
        restore: &[&[0xB0, 73, 64]],
    },
    Test {
        name: "release",
        expect: "druga nuta gaśnie powoli po puszczeniu",
        change: &[&[0xB0, 72, 110]],
        restore: &[&[0xB0, 72, 64]],
    },
    Test {
        name: "tune",
        expect: "druga nuta wyżej o pół tonu (RPN 1)",
        change: &[&[0xB0, 101, 0], &[0xB0, 100, 1], &[0xB0, 6, 127]],
        restore: &[&[0xB0, 101, 0], &[0xB0, 100, 1], &[0xB0, 6, 64]],
    },
    Test {
        name: "bend",
        expect: "druga nuta wyżej",
        change: &[&[0xE0, 0x7F, 0x7F]],
        restore: &[&[0xE0, 0, 0x40]],
    },
];

#[derive(Debug, PartialEq)]
pub enum Step {
    Send(Vec<u8>),
    WaitMs(u64),
}

fn note(out: &mut Vec<Step>, ch: u8) {
    out.push(Step::Send(vec![0x90 | ch, 60, 80]));
    out.push(Step::WaitMs(700));
    out.push(Step::Send(vec![0x80 | ch, 60, 64]));
    out.push(Step::WaitMs(900));
}

impl Test {
    pub fn find(name: &str) -> Option<&'static Test> {
        TESTS.iter().find(|t| t.name == name)
    }

    /// The whole test on channel `ch` (0..=15).
    pub fn steps(&self, ch: u8) -> Vec<Step> {
        let mut out = vec![];
        let put = |out: &mut Vec<Step>, msgs: &[&[u8]]| {
            for m in msgs {
                let mut m = m.to_vec();
                m[0] |= ch;
                out.push(Step::Send(m));
            }
        };
        note(&mut out, ch);
        put(&mut out, self.change);
        out.push(Step::WaitMs(50));
        note(&mut out, ch);
        put(&mut out, self.restore);
        out
    }
}

/// Silence every channel: for a note left hanging by an interrupted test.
pub fn silence() -> Vec<Vec<u8>> {
    (0..16)
        .flat_map(|ch| [vec![0xB0 | ch, 64, 0], vec![0xB0 | ch, 123, 0]])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_test_stays_on_its_channel_and_sends_whole_channel_messages() {
        for t in TESTS {
            for ch in [0, 15] {
                for s in t.steps(ch) {
                    let Step::Send(m) = s else { continue };
                    assert!((0x80..0xF0).contains(&m[0]), "{}: {m:?}", t.name);
                    assert_eq!(m[0] & 0x0F, ch, "{}", t.name);
                    let len = if m[0] & 0xF0 == 0xC0 { 2 } else { 3 };
                    assert_eq!(m.len(), len, "{}", t.name);
                    assert!(m[1..].iter().all(|b| *b < 0x80), "{}", t.name);
                }
            }
        }
    }

    #[test]
    fn every_change_is_put_back() {
        for t in TESTS {
            let key = |m: &&[u8]| {
                let cc = m[0] == 0xB0;
                (m[0], cc.then(|| m[1]))
            };
            let a: Vec<_> = t.change.iter().map(key).collect();
            let b: Vec<_> = t.restore.iter().map(key).collect();
            assert_eq!(a, b, "{}", t.name);
        }
    }

    #[test]
    fn every_note_is_released() {
        for t in TESTS {
            let n = |st: u8| {
                t.steps(3)
                    .iter()
                    .filter(|s| matches!(s, Step::Send(m) if m[0] == st))
                    .count()
            };
            assert_eq!((n(0x93), n(0x83)), (2, 2), "{}", t.name);
        }
    }
}
