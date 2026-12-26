//! How a piece of PC gear looks: format of its enclosure, colours, faceplate graphic. One table
//! for the signal strip, the stage and the gear browser, so a model is the same thing everywhere.
//! The drawings are Haze's own; they hint at what an effect does, not at a product.
use super::ink_for;
use crate::GearLook;
use slint::Color;

#[path = "gear_look/effects.rs"]
mod effects;

/// Formats of `GearIcon` and the stage (ui/gear-icon.slint).
pub(super) const COMPACT: i32 = 0;
const BOX: i32 = 1;
const WIDE: i32 = 2;
const MINI: i32 = 3;
const DISC: i32 = 4;
const TREADLE: i32 = 5;
const RACK: i32 = 6;
const TAPE: i32 = 7;
const SCREEN: i32 = 8;
const SLIDERS: i32 = 9;

/// Width on the strip in units: the picture's width over that of a compact pedal, with some air.
pub(super) fn width(shape: i32) -> f32 {
    match shape {
        WIDE => 1.5,
        MINI => 0.76,
        DISC => 1.32,
        TREADLE => 0.98,
        RACK => 1.52,
        TAPE => 1.6,
        SCREEN => 1.52,
        SLIDERS => 1.28,
        BOX => 1.08,
        _ => 1.0,
    }
}

// faceplate graphics (`GearArt.path`)
const SINE: i32 = 1;
const CLIP: i32 = 2;
const BOLT: i32 = 3;
const RAYS: i32 = 4;
const PEAKS: i32 = 5;
const FLAME: i32 = 6;
const RIPPLE: i32 = 7;
const REELS: i32 = 8;
const COIL: i32 = 9;
const ARCHES: i32 = 10;
const PLATE: i32 = 11;
pub(super) const CURVE: i32 = 12;
const SPIRAL: i32 = 13;
const SQUARE: i32 = 14;
const MOUTH: i32 = 15;
pub(super) const CHEVRON: i32 = 16;
const DOTS: i32 = 17;
const ROTOR: i32 = 18;
const SQUASH: i32 = 19;
const STAR: i32 = 20;
const REVERSE: i32 = 21;
const SWELL: i32 = 22;
const STEPS: i32 = 23;
const GUITAR: i32 = 24;
const WAH: i32 = 25;
const ROOM: i32 = 26;
const TWIN: i32 = 27;
const GATE: i32 = 28;
const UP: i32 = 29;

// how the second colour lies on the body
const PLAIN: i32 = 0;
/// upper half
const TOP: i32 = 1;
const SASH: i32 = 2;
/// two racing stripes
const STRIPES: i32 = 3;
/// a frame around the face
const FRAME: i32 = 4;

/// `kind` tells apart what several effects share a name for: "Modulate" is a delay and a reverb.
pub(super) fn look(kind: Family, name: &str, knobs: usize) -> GearLook {
    let name = name.to_uppercase();
    let row = effects::row(&name).unwrap_or_else(|| match (kind, name.as_str()) {
        (Family::Drive, n) => drive(n),
        (Family::Delay, n) => match n {
            "DIGITAL" => (SCREEN, 0x2f5d8c, 0xbfe3ff, PLAIN, DOTS),
            "PAN" => (WIDE, 0x3f9c8c, 0xe8f5df, SASH, TWIN),
            "STEREO" => (SCREEN, 0x4b7f59, 0xd9f2c4, FRAME, TWIN),
            "REVERSE" => (COMPACT, 0x7a5fb0, 0xf0d9ff, TOP, REVERSE),
            "ANALOG" => (BOX, 0x8c2f3c, 0xf3d9b0, PLAIN, DOTS),
            "TAPE ECHO" => (TAPE, 0x3f5b46, 0xe7d3a1, PLAIN, REELS),
            "MODULATE" => (WIDE, 0x4c6fb8, 0xffd38a, TOP, SINE),
            "SDE-3000" => (SCREEN, 0x23262b, 0xff7a3c, STRIPES, DOTS),
            _ => (BOX, 0x3c7f73, 0xf0ead8, PLAIN, DOTS),
        },
        (Family::Reverb, n) => match n {
            "ROOM" => (COMPACT, 0xb9b2a2, 0x54483a, TOP, ROOM),
            "HALL" => (SCREEN, 0x3a4468, 0xe9d8a6, PLAIN, ARCHES),
            "PLATE" => (RACK, 0xa9adb3, 0x2c3a4c, PLAIN, PLATE),
            "SPRING" => (TAPE, 0xc8a46a, 0x3b2a1c, PLAIN, COIL),
            "MODULATE" => (WIDE, 0x4c4f8f, 0x9fe6e0, SASH, RIPPLE),
            _ => (WIDE, 0x4f7f8f, 0xf0ead8, PLAIN, ARCHES),
        },
        (Family::Other, n) => other(n),
    });
    let (shape, hue, trim, pat, art) = row;
    let rgb = |v: u32| Color::from_rgb_u8((v >> 16) as u8, (v >> 8) as u8, v as u8);
    GearLook {
        shape,
        hue: rgb(hue),
        trim: rgb(trim),
        // the name is printed on the second colour where that covers the upper half
        ink: ink_for(rgb(if pat == TOP { trim } else { hue })),
        print: ink_for(rgb(hue)),
        pat,
        art,
        knobs: knobs.min(8) as i32,
    }
}

/// Families of cabinets as `GearLook::art` numbers them; src/photo.rs has a picture of each.
const BRITISH: i32 = 0;
const ORANGE: i32 = 1;
const VOX: i32 = 2;
const FENDER: i32 = 3;
const MESA: i32 = 4;
const PLAIN_CAB: i32 = 5;
/// From here on `GearLook::art` is a stock cabinet of the engine, each with a picture of its own.
pub(crate) const STOCK_CAB: i32 = 100;

/// The looks of a stock cabinet; `shape` is how many speakers a microphone can choose from.
fn stock_look(name: &str) -> Option<GearLook> {
    let i = haze_dsp::stock::CABINETS
        .iter()
        .position(|c| c.name == name)?;
    Some(GearLook {
        shape: match name.as_bytes()[0] {
            b'1' => 1,
            b'2' => 2,
            _ => 4,
        },
        art: STOCK_CAB + i as i32,
        ..Default::default()
    })
}

/// A cabinet from the name of its impulse response: `shape` is the number of speakers, `art` the
/// family, `pat` 1 a slanted front. A name that tells no maker gets the plain cabinet rather than
/// the looks of a wrong one.
pub(super) fn cabinet(name: &str) -> GearLook {
    if let Some(own) = stock_look(name) {
        return own;
    }
    let n = name.to_uppercase();
    let has = |k: &[&str]| k.iter().any(|w| n.contains(w));
    // numbers count as whole words: "1122" is no 112
    let words: Vec<&str> = n
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let word = |k: &[&str]| words.iter().any(|w| k.contains(w));
    let family = if has(&["ORANGE", "PPC412", "PPC212", "PPC112"]) {
        ORANGE
    } else if has(&["MARSH", "JCM", "JTM", "PLEXI", "BRITISH"])
        || word(&["1960", "1960A", "1960B", "1936"])
    {
        BRITISH
    } else if has(&["MESA", "BOOGIE", "RECTIFIER", "RECTO", "OVERSIZE"]) {
        MESA
    } else if has(&["ALNICO_BLUE", "ALNICO BLUE", "OPEN CHIME"]) || word(&["VOX", "AC30", "AC15"]) {
        VOX
    } else if has(&[
        "FENDER",
        "BASSMAN",
        "PRINCETON",
        "BLACK PANEL",
        "SILVER PANEL",
    ]) || word(&["TWIN", "DELUXE", "TWEED", "BLACKFACE"])
    {
        FENDER
    } else {
        PLAIN_CAB
    };
    let size = |inches: &str| {
        ["8", "10", "12", "15", "18"].iter().any(|d| {
            has(&[&format!("{inches}X{d}")])
                || word(&[&format!("{inches}{d}"), &format!("PPC{inches}{d}")])
        })
    };
    let shape = if size("1") {
        1
    } else if size("2") {
        2
    } else if size("4") {
        4
    } else if word(&["DELUXE", "PRINCETON", "AC15"]) {
        1
    } else if family == VOX || family == FENDER || word(&["1936"]) {
        2
    } else {
        4
    };
    let straight = has(&["4X12B", "412B", "1960B", "STRAIGHT"]);
    cab_look(family, shape, !straight)
}

/// The cabinet a voicing is pictured with; -1 is a capture.
pub(super) fn built_in_cabinet(voice: i32) -> GearLook {
    let model = usize::try_from(voice).ok();
    match model.and_then(|i| haze_dsp::amps::AMPS.get(i)) {
        Some(a) => stock_look(a.cab).expect("a stock cabinet"),
        None => cab_look(PLAIN_CAB, 4, true),
    }
}

fn cab_look(family: i32, shape: i32, slanted: bool) -> GearLook {
    // no 4x12 of this family: the plain one has the right number of speakers
    let family = if family == VOX && shape == 4 {
        PLAIN_CAB
    } else {
        family
    };
    GearLook {
        shape,
        art: family,
        pat: (slanted && family == BRITISH && shape == 4) as i32,
        ..Default::default()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Family {
    Drive,
    Delay,
    Reverb,
    Other,
}

type Row = (i32, u32, u32, i32, i32);

fn drive(name: &str) -> Row {
    match name {
        "T-SCREAM" => (COMPACT, 0x5fa463, 0xf2efd8, PLAIN, SINE),
        "KLON" | "CENTA OD" => (WIDE, 0xc49a45, 0x5a2f22, PLAIN, RAYS),
        "BLUES DRIVER" | "BLUES DRIVE" => (COMPACT, 0x2f62b3, 0xe8edf5, TOP, SINE),
        "RAT" => (BOX, 0x26262a, 0xe9e6de, FRAME, PEAKS),
        "MUFF" | "MUFF FUZZ" => (WIDE, 0xbdbab2, 0xb52a2f, STRIPES, SQUARE),
        "METAL ZONE" => (COMPACT, 0x3b4048, 0xf08a2c, SASH, BOLT),
        "CLEAN BOOST" | "CLEAN BST" => (MINI, 0xe3ded0, 0x2c7fa8, PLAIN, UP),
        "MID BOOST" | "MID BST" => (MINI, 0xd9782d, 0xfff0cf, FRAME, UP),
        "TREBLE BOOST" | "TREBLE BST" => (MINI, 0x7d8b96, 0xf7e08a, STRIPES, UP),
        "CRUNCH OD" => (BOX, 0xa84b2a, 0xf6cf8b, TOP, CLIP),
        "NATURAL OD" => (BOX, 0x8a9a5b, 0xf3ecd2, SASH, SINE),
        "WARM OD" => (COMPACT, 0xc9803e, 0x5b2413, TOP, FLAME),
        "FAT DS" => (BOX, 0x6a2c4b, 0xf1b8a0, PLAIN, SQUARE),
        "METAL DS" => (COMPACT, 0x8f959c, 0x1f2329, STRIPES, BOLT),
        "OCT FUZZ" => (DISC, 0x6d4aa0, 0xf2d75f, PLAIN, SPIRAL),
        "OVERDRIVE" => (COMPACT, 0xe2be3c, 0x3a2c10, PLAIN, CLIP),
        "TURBO OD" => (COMPACT, 0xd8c26a, 0xa52b22, SASH, CHEVRON),
        "DISTORTION" => (COMPACT, 0xe06a26, 0x2a1408, PLAIN, SQUARE),
        "GUV DS" => (BOX, 0x1f2124, 0xd9b25c, TOP, CLIP),
        "DST+" => (MINI, 0xe5cf4a, 0x1f1c14, PLAIN, SQUARE),
        "'60S FUZZ" => (DISC, 0xb8322f, 0xf5e9d2, PLAIN, RIPPLE),
        "HM-2" => (COMPACT, 0x2b2622, 0xe2702a, FRAME, FLAME),
        "METAL CORE" => (BOX, 0x4a1518, 0xd6d9dd, SASH, PEAKS),
        _ => (COMPACT, 0xc9613c, 0xf6e6cf, PLAIN, CLIP),
    }
}

fn other(name: &str) -> Row {
    match name {
        "COMPRESSOR" | "COMP" => (COMPACT, 0x4f7fc0, 0xe6f0fb, PLAIN, SQUASH),
        "LIMITER" => (RACK, 0x5a6068, 0x9fd0ff, PLAIN, SQUASH),
        "OPTO LEVELER" => (RACK, 0xb9b4a6, 0x2c2a26, TOP, SQUASH),
        "BUS GLUE" => (RACK, 0x2f3a4a, 0xffb35c, SASH, SQUASH),
        "CUT FILTERS" => (WIDE, 0x56707a, 0xf0e2b8, FRAME, CURVE),
        "TOUCH WAH" => (COMPACT, 0xcf8f2b, 0x2c1a0c, PLAIN, WAH),
        "FIXED WAH" => (TREADLE, 0x4a5a2e, 0xf0e2b8, PLAIN, WAH),
        "VOWEL FILTER" => (BOX, 0xb8555f, 0xffe9d0, PLAIN, MOUTH),
        "OCTAVER" => (BOX, 0x5a4790, 0xf2d95c, PLAIN, TWIN),
        "DETUNE" => (WIDE, 0x5f93b0, 0xf6e3a4, FRAME, RIPPLE),
        "SWELL" => (MINI, 0x73834f, 0xf3e9c6, PLAIN, SWELL),
        "RING MODULATOR" => (DISC, 0x2d7a68, 0xf5efc8, FRAME, STAR),
        "BIT CRUSHER" => (SCREEN, 0x3b3f2c, 0xb7f06a, PLAIN, SQUARE),
        "STEREO IMAGE" => (RACK, 0x3f6f74, 0xf0ead8, PLAIN, TWIN),
        "NOISE SUPPRESSOR" | "NOISE GATE" => (MINI, 0xd7d9dc, 0x33373d, PLAIN, GATE),
        "3-BAND EQ" => (RACK, 0xd2ab4e, 0x2b2114, PLAIN, CURVE),
        "EQ" | "EQUALIZER" => (SLIDERS, 0x2e6e78, 0xf3efe0, PLAIN, 0),
        "EQ 2" => (SLIDERS, 0x7a4a68, 0xf3efe0, PLAIN, 0),
        "GRAPHIC EQ" | "GEQ" => (SLIDERS, 0xb8bcc0, 0x26292e, PLAIN, 0),
        "PARAMETRIC EQ" | "PARAMETRIC" | "PEQ" => (RACK, 0x35506b, 0xffc56e, STRIPES, CURVE),
        "CHORUS" => (COMPACT, 0x69b7dc, 0x16456b, TOP, RIPPLE),
        "FLANGER" => (BOX, 0x7b55b5, 0xd9c8f7, SASH, SINE),
        "PHASER" => (COMPACT, 0x4ea45f, 0xe6f7d3, SASH, SPIRAL),
        "PHASER 90E" => (BOX, 0xe08a2e, 0x1d1a17, STRIPES, SPIRAL),
        "FLNGR 117E" => (WIDE, 0x9da3a9, 0x9c2230, STRIPES, SINE),
        "TREMOLO" => (BOX, 0x2f8f86, 0xf6e4bd, PLAIN, STEPS),
        "ROTARY" => (TAPE, 0x7a4526, 0xe9c88f, PLAIN, ROTOR),
        "UNI-V" => (WIDE, 0x3a3f45, 0xc9e27a, TOP, SPIRAL),
        "DC-30" => (WIDE, 0xdcd3bd, 0x3f6f9e, SASH, RIPPLE),
        "VIBRATO" => (COMPACT, 0x4356a5, 0xf5c0d6, FRAME, SINE),
        "RING MOD" => (DISC, 0x2f7f6d, 0xf5efc8, PLAIN, STAR),
        "SLICER" => (WIDE, 0x20242c, 0x43d1c8, PLAIN, STEPS),
        "T.WAH" => (COMPACT, 0xd8a531, 0x47240f, TOP, WAH),
        "AUTO WAH" => (COMPACT, 0xb64f86, 0xffe3bd, SASH, WAH),
        "PEDAL WAH" => (TREADLE, 0x2a2b2e, 0xd8d3c6, PLAIN, WAH),
        "WAH 95E" => (TREADLE, 0x8f2a22, 0xf2e2c0, PLAIN, WAH),
        "PEDAL BEND" => (TREADLE, 0x2f5f9f, 0xf3d25a, PLAIN, UP),
        "OCTAVE" => (BOX, 0x5d4a8a, 0xf2d95c, PLAIN, TWIN),
        "HEAVY OCTAVE" | "HEAVY OCT" => (BOX, 0x34271f, 0xe59a3a, SASH, TWIN),
        "PITCH SHIFTER" | "PITCH SHIFT" => (SCREEN, 0x8a3548, 0xffd9a0, PLAIN, UP),
        "HARMONIST" => (WIDE, 0x3d6ea8, 0xf6e3a4, TOP, TWIN),
        "SLOW GEAR" => (MINI, 0x6f7f4f, 0xf3e9c6, PLAIN, SWELL),
        "HUMANIZER" => (BOX, 0xc7626a, 0xfff0d9, PLAIN, MOUTH),
        "AC.GUITAR SIM" | "AC.GTR SIM" => (BOX, 0xc79a5c, 0x4a2a14, FRAME, GUITAR),
        "AC.PROCESSOR" | "AC.PROCESS" => (RACK, 0x9a6b3c, 0xfbe8c4, PLAIN, GUITAR),
        "GUITAR SIM" => (BOX, 0x5f8a94, 0xf6ead0, TOP, GUITAR),
        "WAVE SYNTH" => (WIDE, 0x2f2f45, 0xff6fae, STRIPES, SQUARE),
        "SEND / RETURN" | "FX LOOP" => (MINI, 0x6a655c, 0xf1e6cf, PLAIN, 0),
        _ => (COMPACT, 0x7f7a72, 0xf1e6cf, PLAIN, SINE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cabinet_looks_like_the_one_in_the_name() {
        for (name, want) in [
            (
                "'83 Marshall JCM800 G12-65 4x12A - XR IR PACK - TF 83 MARSH 800 4X12A 65 57 3",
                (BRITISH, 4, 1),
            ),
            ("Marshall 1960B V30", (BRITISH, 4, 0)),
            ("Marshall 1936", (BRITISH, 2, 0)),
            (
                "Orange V30 4x12 - TF ORANGE 4X12 V30 BETA 57 2",
                (ORANGE, 4, 0),
            ),
            ("PPC112 V30", (ORANGE, 1, 0)),
            (
                "Vox Alnico Blue 2X12 - VOX_ALNICO_BLUE_E906_mid_cone_LL",
                (VOX, 2, 0),
            ),
            (
                "1980 Mesa Boogie EVM12L & ALTEC 1x12 Full Stack - XR",
                (MESA, 1, 0),
            ),
            ("Twin Reverb SM57", (FENDER, 2, 0)),
            ("Deluxe Reverb", (FENDER, 1, 0)),
            (
                "1200 seat modern concert hall - Concertgebouw BC FAR",
                (PLAIN_CAB, 4, 0),
            ),
            ("Vox 4x12", (PLAIN_CAB, 4, 0)),
            ("Room 1122", (PLAIN_CAB, 4, 0)),
        ] {
            let l = cabinet(name);
            assert_eq!((l.art, l.shape, l.pat), want, "{name}");
        }
    }

    #[test]
    fn every_stock_cabinet_has_a_picture_of_its_own() {
        let mut fronts = std::collections::HashSet::new();
        for (i, c) in haze_dsp::stock::CABINETS.iter().enumerate() {
            let l = cabinet(c.name);
            assert_eq!(l.art, STOCK_CAB + i as i32, "{}", c.name);
            let (front, picture) = crate::photo::stock_front(&l);
            assert!(front.w > 400 && front.h > 300, "{}", c.name);
            assert!(fronts.insert(picture), "{} looks like another one", c.name);
        }
        for voice in 0..8 {
            assert!(built_in_cabinet(voice).art >= STOCK_CAB, "voice {voice}");
        }
    }

    use haze_dsp::rack::Kind;

    fn family(kind: Kind) -> Family {
        match kind {
            Kind::Drive => Family::Drive,
            Kind::Delay => Family::Delay,
            Kind::Reverb => Family::Reverb,
            _ => Family::Other,
        }
    }

    #[test]
    fn every_new_effect_has_a_row() {
        let new = Kind::ALL.iter().flat_map(|k| k.models());
        let new: Vec<_> = new
            .filter(|m| m.0 >= haze_dsp::effects::FIRST)
            .map(|m| m.1.to_uppercase())
            .collect();
        for name in &new {
            assert!(effects::row(name).is_some(), "{name}");
        }
        assert_eq!(new.len(), effects::NAMES);
    }

    #[test]
    fn no_two_effects_of_the_rack_look_alike() {
        let mut seen: Vec<(String, GearLook)> = Vec::new();
        for kind in Kind::ALL {
            for (_, name) in kind.models() {
                let l = look(family(kind), name, 3);
                for (other, o) in &seen {
                    assert_ne!(l.hue, o.hue, "{name} and {other}");
                    assert_ne!(
                        (l.shape, l.art, l.pat),
                        (o.shape, o.art, o.pat),
                        "{name} and {other}"
                    );
                }
                seen.push((format!("{kind:?} {name}"), l));
            }
        }
    }
}
