//! Sounds of the app: up to three voices of the keyboard at once. Main and dual play together,
//! the left one has the keys below the split.

use crate::engine::{Patch, Voicing};
use psr_core::voices::{self, Voice};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::PathBuf;

/// (name, controller, General MIDI's value)
pub const KNOBS: [(&str, u8, u8); 8] = [
    ("Volume", 7, 100),
    ("Balance", 10, 64),
    ("Filter", 74, 64),
    ("Resonance", 71, 64),
    ("Attack", 73, 64),
    ("Release", 72, 64),
    ("Reverb", 91, 40),
    ("Chorus", 93, 0),
];
const VOLUME: usize = 0;
const REVERB: usize = 6;
/// First key of the right side when a left voice is added: C in the middle.
const SPLIT: u8 = 60;
pub const SPLITS: (u8, u8) = (41, 84);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    /// the number on the keyboard's display
    pub voice: u16,
    pub knobs: [u8; KNOBS.len()],
    pub octave: i8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sound {
    pub name: String,
    /// main, dual, left
    pub layers: [Option<Layer>; 3],
    pub split: u8,
}

impl Layer {
    pub fn new(voice: u16) -> Layer {
        Layer {
            voice,
            knobs: KNOBS.map(|k| k.2),
            octave: 0,
        }
    }

    pub fn voice(&self) -> Option<&'static Voice> {
        voices::all().iter().find(|v| v.number == self.voice)
    }
}

impl Sound {
    pub fn new(voice: u16) -> Sound {
        Sound {
            name: String::new(),
            layers: [Some(Layer::new(voice)), None, None],
            split: SPLIT,
        }
    }

    /// What the engine needs. None: the main voice is not one a computer can choose.
    pub fn patch(&self) -> Option<Patch> {
        let split = self.split.clamp(SPLITS.0, SPLITS.1);
        let left = self.layers[2].is_some();
        let voicing = |slot: usize| {
            let l = self.layers[slot]?;
            Some(Voicing {
                slot,
                address: l.voice()?.address?,
                controls: std::array::from_fn(|i| (KNOBS[i].1, l.knobs[i].min(127))),
                shift: l.octave.clamp(-3, 3) * 12,
                low: if slot < 2 && left { split } else { 0 },
                high: if slot == 2 { split - 1 } else { 127 },
            })
        };
        voicing(0)?;
        Some(Patch {
            voices: (0..3).filter_map(voicing).collect(),
        })
    }

    /// "Stereo Grand Piano + Strings"
    pub fn text(&self) -> String {
        let name = |i: usize| self.layers[i].and_then(|l| l.voice()).map(|v| v.name);
        let mut out = name(0).unwrap_or("?").to_string();
        if let Some(d) = name(1) {
            out += &format!(" + {d}");
        }
        if let Some(l) = name(2) {
            out = format!("{l} | {out}");
        }
        out
    }
}

pub const GROUPS: [&str; 10] = [
    "Pianos",
    "Dual",
    "Split",
    "Organs",
    "Orchestra",
    "Christmas",
    "The 80s",
    "Atmospheric",
    "World",
    "Electronic",
];

/// voice, volume, octave
type L = (u16, u8, i8);
const NO: L = (0, 0, 0);

/// (group, name, main, dual, left, reverb)
#[rustfmt::skip]
const PRESETS: &[(usize, &str, L, L, L, u8)] = &[
    (0, "Concert hall", (1, 100, 0), NO, NO, 60),
    (0, "Warm evening", (365, 105, 0), NO, NO, 70),
    (0, "Bright pop", (4, 100, 0), NO, NO, 35),
    (0, "Corner bar", (8, 100, 0), NO, NO, 30),
    (0, "Electric with tremolo", (16, 100, 0), NO, NO, 40),
    (0, "Harpsichord at court", (6, 100, 0), NO, NO, 60),
    (1, "Piano and strings", (2, 100, 0), (108, 64, 0), NO, 55),
    (1, "Piano and choir", (2, 100, 0), (558, 62, 0), NO, 65),
    (1, "Ballad", (2, 95, 0), (17, 74, 0), NO, 55),
    (1, "Piano and warm pad", (2, 100, 0), (661, 60, 0), NO, 60),
    (1, "Piano in octaves", (2, 95, 0), (4, 70, 1), NO, 45),
    (1, "Piano with bells", (2, 95, 0), (290, 66, 1), NO, 55),
    (1, "Electric and pad", (17, 100, 0), (663, 62, 0), NO, 55),
    (1, "Digital and strings", (23, 100, 0), (107, 60, 0), NO, 55),
    (1, "Guitar and strings", (72, 100, 0), (111, 58, 0), NO, 55),
    (1, "Flute and harp", (178, 95, 0), (125, 80, 0), NO, 60),
    (1, "Violin and cello", (121, 90, 0), (122, 85, -1), NO, 60),
    (1, "Strings and horn", (108, 95, 0), (154, 72, 0), NO, 60),
    (2, "Double bass and piano", (2, 100, 0), NO, (90, 100, 0), 40),
    (2, "Bass and electric", (17, 100, 0), NO, (89, 95, 0), 40),
    (2, "Vibraphone and double bass", (282, 100, 0), NO, (90, 100, 0), 50),
    (2, "Organ with bass", (40, 95, 0), NO, (427, 95, 0), 45),
    (2, "Strings and flute", (178, 100, 0), NO, (108, 75, 0), 60),
    (2, "Strings and trumpet", (148, 95, 0), NO, (108, 78, 0), 60),
    (2, "Electric and saxophone", (157, 100, 0), NO, (17, 80, 0), 50),
    (2, "Bass and guitar", (74, 100, 0), NO, (89, 95, 0), 40),
    (2, "Organ and choir", (218, 100, 0), NO, (55, 72, 0), 80),
    (2, "Village fair", (57, 100, 0), NO, (156, 95, 0), 35),
    (2, "Full band", (2, 95, 0), (108, 62, 0), (90, 100, 0), 50),
    (2, "Evening club", (17, 95, 0), (282, 68, 1), (90, 100, 0), 50),
    (3, "Church", (55, 90, 0), NO, NO, 95),
    (3, "Cathedral", (443, 90, 0), (565, 60, 0), NO, 110),
    (3, "Gospel", (35, 95, 0), NO, NO, 50),
    (3, "Rock organ", (31, 90, 0), NO, NO, 35),
    (3, "Jazz with rotary speaker", (41, 95, 0), NO, NO, 35),
    (3, "Reed organ", (446, 100, 0), NO, NO, 50),
    (4, "Full orchestra", (541, 95, 0), (108, 75, 0), NO, 75),
    (4, "Fanfare", (129, 95, 0), (154, 75, 0), NO, 65),
    (4, "Chamber strings", (109, 100, 0), NO, NO, 65),
    (4, "Pizzicato and harp", (117, 100, 0), (125, 78, 0), NO, 60),
    (4, "Timpani and marcato", (110, 100, 0), NO, (293, 95, 0), 70),
    (4, "Woodwinds", (173, 100, 0), NO, NO, 60),
    (5, "Bells and strings", (707, 90, 0), (108, 66, 0), NO, 75),
    (5, "Music box", (291, 105, 0), NO, NO, 70),
    (5, "Pastorale", (175, 95, 0), (125, 78, 0), NO, 70),
    (5, "Winter night", (290, 95, 0), (661, 70, 0), NO, 80),
    (5, "Carol in church", (55, 85, 0), (558, 78, 0), NO, 105),
    (5, "Sleigh ride", (2, 95, 0), (707, 62, 1), (90, 95, 0), 55),
    (6, "Slow hit", (388, 100, 0), (540, 64, 0), NO, 65),
    (6, "Synth brass", (145, 95, 0), (594, 70, 0), NO, 45),
    (6, "Neon lights", (227, 95, 0), (671, 65, 0), NO, 65),
    (6, "Fanfares and bass", (591, 95, 0), NO, (102, 95, 0), 45),
    (6, "CP80 piano", (10, 100, 0), (229, 58, 0), NO, 50),
    (7, "Cosmos", (660, 95, 0), (237, 68, 0), NO, 90),
    (7, "Rain", (688, 90, 0), (2, 78, 0), NO, 85),
    (7, "Glacier", (677, 95, 0), (696, 66, 0), NO, 95),
    (7, "Harp and voices", (125, 100, 0), (562, 66, 0), NO, 80),
    (7, "Sky", (233, 100, 0), NO, NO, 85),
    (8, "Classical guitar", (73, 105, 0), NO, NO, 50),
    (8, "Paris", (57, 100, 0), NO, NO, 40),
    (8, "Buenos Aires", (59, 100, 0), (121, 62, 0), NO, 50),
    (8, "Scotland", (247, 85, 0), NO, NO, 45),
    (8, "Japan", (279, 100, 0), (620, 64, 0), NO, 65),
    (8, "India", (262, 100, 0), NO, (252, 85, 0), 60),
    (8, "Caribbean", (288, 100, 0), NO, (89, 95, 0), 40),
    (8, "Africa", (257, 105, 0), (412, 78, 0), NO, 45),
    (9, "Club", (186, 85, 0), NO, (104, 95, 0), 40),
    (9, "Trance", (189, 80, 0), (228, 72, 0), NO, 65),
    (9, "Acid bass", (509, 100, 0), NO, NO, 20),
    (9, "Calm waves", (659, 95, 0), (682, 68, 0), NO, 90),
    (9, "Eight bits", (197, 80, 0), NO, (513, 90, 0), 20),
];

/// The sounds that come with the app, each with its group.
pub fn presets() -> Vec<(usize, Sound)> {
    let layer = |(voice, volume, octave): L, reverb| {
        let mut l = Layer::new(voice);
        l.knobs[VOLUME] = volume;
        l.knobs[REVERB] = reverb;
        l.octave = octave;
        (voice > 0).then_some(l)
    };
    PRESETS
        .iter()
        .map(|&(group, name, main, dual, left, reverb)| {
            let sound = Sound {
                name: name.into(),
                layers: [
                    layer(main, reverb),
                    layer(dual, reverb),
                    // a wet bass is mud
                    layer(left, reverb / 2),
                ],
                split: SPLIT,
            };
            (group, sound)
        })
        .collect()
}

/// What the player keeps: own sounds, favourite voices, the last sound.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Shelf {
    pub own: Vec<Sound>,
    pub stars: BTreeSet<u16>,
    pub last: Option<Sound>,
    #[serde(skip)]
    pub path: Option<PathBuf>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_uses_voices_a_computer_can_choose() {
        for (group, s) in presets() {
            assert!(group < GROUPS.len(), "{}", s.name);
            let layers = s.layers.iter().flatten().count();
            let patch = s.patch().unwrap_or_else(|| panic!("{}", s.name));
            assert_eq!(patch.voices.len(), layers, "{}", s.name);
            assert_eq!(
                group == 1,
                layers == 2 && s.layers[1].is_some() && group == 1
            );
            if group == 2 {
                assert!(s.layers[2].is_some(), "{} is not split", s.name);
            }
        }
    }

    #[test]
    fn a_split_leaves_no_key_silent_or_doubled() {
        let mut s = Sound::new(2);
        s.layers[2] = Some(Layer::new(90));
        for split in [0, 41, 60, 84, 127] {
            s.split = split;
            let p = s.patch().unwrap();
            for key in 0..128 {
                let n = p.voices.iter().filter(|v| (v.low..=v.high).contains(&key));
                assert_eq!(n.count(), 1, "split {split}, key {key}");
            }
        }
    }

    #[test]
    fn a_voice_of_the_panel_only_makes_no_patch() {
        // 3: Octave Piano
        assert!(Sound::new(3).patch().is_none());
        assert!(Sound::new(9999).patch().is_none());
    }
}
