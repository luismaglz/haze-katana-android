//! Raw MIDI to readable text. No ports, no clock: everything here is testable without a keyboard.

use std::collections::BTreeMap;

pub fn hex(b: &[u8]) -> String {
    b.iter()
        .map(|x| format!("{x:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Scientific pitch, 60 = C4. Yamaha prints the same key as C3.
pub fn note_name(n: u8) -> String {
    const N: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!("{}{}", N[n as usize % 12], n as i32 / 12 - 1)
}

fn cc_name(n: u8) -> &'static str {
    match n {
        0 => "bank MSB",
        1 => "modulation",
        5 => "portamento time",
        6 => "data entry MSB",
        7 => "volume",
        10 => "pan",
        11 => "expression",
        32 => "bank LSB",
        38 => "data entry LSB",
        64 => "sustain",
        65 => "portamento",
        66 => "sostenuto",
        67 => "soft pedal",
        71 => "resonance",
        72 => "release",
        73 => "attack",
        74 => "cutoff",
        84 => "portamento control",
        91 => "reverb send",
        93 => "chorus send",
        94 => "variation send",
        96 => "data increment",
        97 => "data decrement",
        98 => "NRPN LSB",
        99 => "NRPN MSB",
        100 => "RPN LSB",
        101 => "RPN MSB",
        120 => "all sound off",
        121 => "reset controllers",
        123 => "all notes off",
        _ => "?",
    }
}

/// Clock and active sensing: many per second, noise unless asked for.
pub fn is_noise(m: &[u8]) -> bool {
    matches!(m.first(), Some(0xF8 | 0xFE))
}

/// Remembers the bank select of every channel, so a program change prints as a full voice
/// address, and counts what arrived.
#[derive(Default)]
pub struct Decoder {
    bank: [(Option<u8>, Option<u8>); 16],
    counts: BTreeMap<String, usize>,
}

impl Decoder {
    pub fn read(&mut self, m: &[u8]) -> String {
        let (kind, text) = self.parse(m);
        *self.counts.entry(kind).or_default() += 1;
        text
    }

    /// `(message kind, how many)`, by kind.
    pub fn summary(&self) -> impl Iterator<Item = (&str, usize)> {
        self.counts.iter().map(|(k, n)| (k.as_str(), *n))
    }

    fn parse(&mut self, m: &[u8]) -> (String, String) {
        let Some(&status) = m.first() else {
            return ("empty".into(), "empty message".into());
        };
        if status >= 0xF0 {
            let kind = match status {
                0xF0 => "SysEx",
                0xF1 => "MTC quarter frame",
                0xF2 => "song position",
                0xF3 => "song select",
                0xF8 => "clock",
                0xFA => "start",
                0xFB => "continue",
                0xFC => "stop",
                0xFE => "active sensing",
                0xFF => "reset",
                _ => "system ?",
            };
            return (kind.into(), kind.into());
        }
        let ch = (status & 0x0F) as usize;
        let on = |kind: &str| format!("{kind} ch {}", ch + 1);
        match (status & 0xF0, m) {
            (0x90, [_, n, v]) if *v > 0 => (
                on("note"),
                format!("ch {:<2} note on  {:<4} vel {v}", ch + 1, note_name(*n)),
            ),
            (0x80 | 0x90, [_, n, v]) => (
                on("note off"),
                format!("ch {:<2} note off {:<4} vel {v}", ch + 1, note_name(*n)),
            ),
            (0xA0, [_, n, v]) => (
                on("key pressure"),
                format!("ch {:<2} key pressure {} {v}", ch + 1, note_name(*n)),
            ),
            (0xB0, [_, c, v]) => {
                match c {
                    0 => self.bank[ch].0 = Some(*v),
                    32 => self.bank[ch].1 = Some(*v),
                    _ => {}
                }
                (
                    on(&format!("CC {c} {}", cc_name(*c))),
                    format!("ch {:<2} CC {c} ({}) = {v}", ch + 1, cc_name(*c)),
                )
            }
            (0xC0, [_, p]) => {
                let show = |b: Option<u8>| b.map_or("?".into(), |b| b.to_string());
                let (msb, lsb) = self.bank[ch];
                (
                    on("program"),
                    format!(
                        "ch {:<2} program {} (sent as {p}), bank {}/{}",
                        ch + 1,
                        p + 1,
                        show(msb),
                        show(lsb)
                    ),
                )
            }
            (0xD0, [_, v]) => (
                on("channel pressure"),
                format!("ch {:<2} channel pressure {v}", ch + 1),
            ),
            (0xE0, [_, l, h]) => (
                on("pitch bend"),
                format!(
                    "ch {:<2} pitch bend {:+}",
                    ch + 1,
                    ((*h as i32) << 7 | *l as i32) - 8192
                ),
            ),
            _ => ("malformed".into(), "malformed message".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_change_carries_the_bank_of_its_own_channel() {
        let mut d = Decoder::default();
        d.read(&[0xB0, 0, 8]);
        d.read(&[0xB0, 32, 112]);
        assert_eq!(
            d.read(&[0xC0, 4]),
            "ch 1  program 5 (sent as 4), bank 8/112"
        );
        assert_eq!(d.read(&[0xC1, 4]), "ch 2  program 5 (sent as 4), bank ?/?");
    }

    #[test]
    fn note_on_with_velocity_zero_is_a_note_off() {
        let mut d = Decoder::default();
        assert_eq!(d.read(&[0x90, 60, 0]), "ch 1  note off C4   vel 0");
        assert_eq!(d.read(&[0x9F, 61, 9]), "ch 16 note on  C#4  vel 9");
    }

    #[test]
    fn pitch_bend_is_centred_on_zero() {
        let mut d = Decoder::default();
        assert_eq!(d.read(&[0xE0, 0, 0x40]), "ch 1  pitch bend +0");
        assert_eq!(d.read(&[0xE0, 0x7F, 0x7F]), "ch 1  pitch bend +8191");
        assert_eq!(d.read(&[0xE0, 0, 0]), "ch 1  pitch bend -8192");
    }

    #[test]
    fn broken_messages_do_not_panic() {
        let mut d = Decoder::default();
        for m in [&[][..], &[0x90], &[0xB0, 1], &[0x10, 2, 3], &[0xF4]] {
            d.read(m);
        }
    }

    #[test]
    fn the_summary_counts_by_kind() {
        let mut d = Decoder::default();
        d.read(&[0xFE]);
        d.read(&[0xFE]);
        d.read(&[0xB0, 7, 1]);
        assert_eq!(
            d.summary().collect::<Vec<_>>(),
            [("CC 7 volume ch 1", 1), ("active sensing", 2)]
        );
    }
}
