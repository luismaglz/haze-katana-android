//! The 820 voices of the PSR-E473, from Yamaha's Data List.

use std::sync::OnceLock;

const TABLE: &str = include_str!("../../../docs/psr-e473/voices.tsv");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Address {
    pub msb: u8,
    pub lsb: u8,
    /// as sent, from 0
    pub program: u8,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Voice {
    /// the number on the keyboard's display
    pub number: u16,
    pub name: &'static str,
    /// None: only the panel can select it (Dual, Harmony, Arpeggio)
    pub address: Option<Address>,
}

/// Every voice, by number.
pub fn all() -> &'static [Voice] {
    static ALL: OnceLock<Vec<Voice>> = OnceLock::new();
    ALL.get_or_init(|| TABLE.lines().skip(1).filter_map(parse).collect())
}

fn parse(line: &'static str) -> Option<Voice> {
    let mut f = line.split('\t');
    let number = f.next()?.parse().ok()?;
    let (msb, lsb, program) = (f.next()?, f.next()?, f.next()?);
    let address = match (msb.parse(), lsb.parse(), program.parse::<u8>()) {
        (Ok(msb), Ok(lsb), Ok(p)) => Some(Address {
            msb,
            lsb,
            program: p.checked_sub(1)?,
        }),
        _ => None,
    };
    let name = f.next()?;
    Some(Voice {
        number,
        name,
        address,
    })
}

/// The voice the keyboard reported.
pub fn at(address: Address) -> Option<&'static Voice> {
    all().iter().find(|v| v.address == Some(address))
}

/// Voices whose name has every word of `text`, or whose number is `text`.
pub fn search(text: &str) -> impl Iterator<Item = &'static Voice> {
    let text = text.to_lowercase();
    let number = text.trim().parse::<u16>().ok();
    all().iter().filter(move |v| {
        let name = v.name.to_lowercase();
        number == Some(v.number) || text.split_whitespace().all(|w| name.contains(w))
    })
}

impl Address {
    /// The three messages that select the voice on channel `ch` (0..=15).
    pub fn select(self, ch: u8) -> [Vec<u8>; 3] {
        let ch = ch & 0x0F;
        [
            vec![0xB0 | ch, 0, self.msb],
            vec![0xB0 | ch, 32, self.lsb],
            vec![0xC0 | ch, self.program],
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_whole() {
        let v = all();
        assert_eq!(v.len(), 820);
        assert!(v.iter().zip(1..).all(|(v, n)| v.number == n));
        assert_eq!(v.iter().filter(|v| v.address.is_none()).count(), 80);
        assert!(v.iter().all(|v| !v.name.is_empty()));
        let ok = |a: Address| a.msb < 128 && a.lsb < 128 && a.program < 128;
        assert!(v.iter().filter_map(|v| v.address).all(ok));
    }

    /// `C0 01` after bank 0/112 came from the panel of a real keyboard.
    #[test]
    fn a_reported_voice_is_found_and_selected_the_same_way() {
        let a = Address {
            msb: 0,
            lsb: 112,
            program: 1,
        };
        assert_eq!(at(a).unwrap().name, "Bright Piano");
        assert_eq!(
            a.select(15),
            [vec![0xBF, 0, 0], vec![0xBF, 32, 112], vec![0xCF, 1]]
        );
    }

    #[test]
    fn search_takes_words_in_any_order_and_numbers() {
        assert!(search("piano grand").any(|v| v.name == "Stereo Grand Piano"));
        assert_eq!(search("98").next().unwrap().name, "Dark Core Bass");
        assert_eq!(search("nosuchvoice").count(), 0);
    }
}
