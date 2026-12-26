//! What the amps of the engine look like next to their pictures (blender/amps.py and heads.py):
//! which are combos, and the panel that knobs and lettering have to suit.

use haze_dsp::amps::AMPS;

/// The amplifier of AMP mode among the amps of PC mode, whatever its type.
pub(crate) const HAZE: i32 = 1000;

/// The first eight have finishes of their own in blender/amps.py: combo, brass name plate, light
/// panel, knobs (as `Photo.knob` numbers them) and the colour their panel is known by.
const FIRST: [(bool, bool, bool, i32, u32); 8] = [
    (true, true, false, 2, 0x6e4426),
    (true, false, false, 0, 0x8c9092),
    (true, true, true, 1, 0xb48a4a),
    (false, false, true, 3, 0xddc79a),
    (false, false, false, 0, 0x4a4d52),
    (false, true, false, 0, 0x5a3020),
    (false, false, false, 0, 0x5a616b),
    (false, false, false, 0, 0x7d8f86),
];

/// The others: name in the engine, combo, brass name plate (on tweed and wood), panel. The same as in heads.py.
#[rustfmt::skip]
const REST: [(&str, bool, bool, u32); AMPS.len() - FIRST.len()] = [
    ("Tweed Five", true, true, 0xB4A48A),
    ("Tweed Fifteen", true, true, 0xC8BCA4),
    ("Tweed Forty", true, true, 0xD8D0BC),
    ("Tweed Eighty", true, true, 0xBDB094),
    ("Blonde Forty", false, false, 0x5A3A26),
    ("Brown Panel Eighteen", true, false, 0x4A3320),
    ("Brown Panel Forty", true, false, 0x3E2A1A),
    ("Black Panel Twelve", true, false, 0x0C0D0F),
    ("Black Panel Twenty-Two", true, false, 0x14161A),
    ("Black Panel Forty", true, false, 0x101216),
    ("Black Panel Eighty-Five", true, false, 0x1A1C20),
    ("Silver Panel Hundred", true, false, 0xC0C4C8),
    ("Steel Hundred", true, false, 0xB4B8BC),
    ("Surf Tower", false, false, 0x6E5138),
    ("Student Reverb", true, false, 0x9AA2A8),
    ("Delta Catalogue", true, false, 0xC4BCA8),
    ("Swamp Tremor", true, false, 0x2A1614),
    ("Filter Sixty", true, false, 0x1C2A22),
    ("Octal Jazz", true, false, 0x3A2A1C),
    ("Jazz Transistor", true, false, 0x26282C),
    ("Chorus Transistor", true, false, 0xA8ACB0),
    ("Boutique Clean", false, true, 0xD9C9A0),
    ("Boutique Singing Lead", false, true, 0x2A1A10),
    ("Boutique Rocket", false, false, 0xE0D4B4),
    ("Boutique Harbour", false, false, 0xE6DCC0),
    ("Boutique Class A", true, true, 0xEFE4C8),
    ("Boutique Thirty-Eight", true, true, 0xB48A4A),
    ("Chime Ten", true, false, 0x6A2A22),
    ("Chime Fifteen", true, false, 0x5A1E1A),
    ("Chime Thirty", true, false, 0x7A2420),
    ("Chime Thirty Treble", false, false, 0x8A2A22),
    ("Chime Fifty", false, false, 0x3A3E42),
    ("Chime Hundred", false, false, 0x4A1614),
    ("British Eighteen", true, false, 0xC9A85A),
    ("British Twenty", false, false, 0xD8BE86),
    ("British Blues Combo", true, false, 0xCDB070),
    ("British Forty-Five", false, false, 0xD2B47A),
    ("British Fifty", false, false, 0xDDC79A),
    ("British Hundred", false, false, 0xE6D2A2),
    ("British Hundred Treble", false, false, 0xE2CC96),
    ("British Hundred Linked", false, false, 0xD8C08C),
    ("British Master Fifty", false, false, 0xC8A44E),
    ("British Master Hundred", false, false, 0xBE9A44),
    ("British Eighties Channel", false, false, 0x2E3034),
    ("British Silver Anniversary", false, false, 0xD8D8D6),
    ("British Nineties", false, false, 0xB48C3C),
    ("British Triple Channel", false, false, 0xC8A050),
    ("British Valve State", true, false, 0x1E2024),
    ("Modded British", false, false, 0xA8863C),
    ("Modded British Hot", false, false, 0x17181A),
    ("Modded British Cascade", false, false, 0x1C1D20),
    ("Clear Stage Fifty", false, false, 0x1B1C1F),
    ("Clear Stage Hundred", false, false, 0x26282C),
    ("Festival Hundred Twenty", false, false, 0xB8B8B4),
    ("Purple Two Hundred", false, false, 0xCDB478),
    ("Citrus Tiny", false, false, 0xF2EFE8),
    ("Citrus Thirty", false, false, 0xF4EFE2),
    ("Citrus Eighty", false, false, 0xEFE8D8),
    ("Citrus Hundred Twenty", false, false, 0xF6F1E4),
    ("Citrus Cascade", false, false, 0x1C1C1E),
    ("Midlands Hundred", false, false, 0xA09A8C),
    ("Tar Valve", false, false, 0x1A1C16),
    ("California One Lead", true, true, 0x141416),
    ("California Two Lead", false, false, 0x101114),
    ("California Four Lead", false, false, 0x0E0F12),
    ("California Clean", true, false, 0x16181C),
    ("California Crooner", true, false, 0xC4C8CC),
    ("California Twenty-Five", false, false, 0x1A1C20),
    ("Rectified Orange", false, false, 0x8A8E94),
    ("Rectified Red", false, false, 0x5E6268),
    ("Rectified Stage", false, false, 0x9CA0A6),
    ("Snake Hundred", false, false, 0x17181A),
    ("Snake Fifty", false, false, 0x8C2A2A),
    ("Block Letter Rhythm", false, false, 0x2A2C30),
    ("Block Letter Lead", false, false, 0x3A3D42),
    ("Block Letter Third", false, false, 0x8E1A1C),
    ("Red Stripe Lead", false, false, 0x141518),
    ("German Blue", false, false, 0x3A3E46),
    ("German Red", false, false, 0x1E2126),
    ("German Inferno", false, false, 0x22252A),
    ("German Wild", false, false, 0xC4C8CE),
    ("Velvet Clean", false, false, 0x24262C),
    ("Velvet Blue", false, false, 0x2A4A86),
    ("Velvet Red", false, false, 0x7E1E22),
    ("Velvet Crusher", false, false, 0x101114),
    ("Transistor Texas", false, false, 0xB8BCC2),
    ("Transistor Groove", false, false, 0x6A1A1C),
    ("Transistor Stack", false, false, 0xC8CCD0),
    ("Transistor Cube", true, false, 0x17181B),
    ("Pocket Transistor", true, false, 0x26282C),
    ("Germanium Combo", true, false, 0xB8B094),
    ("Nordic Saw", false, false, 0x1A1B1E),
    ("Precision Chug", false, false, 0x14171C),
    ("Precision Lead", false, false, 0x2A2E34),
    ("Eastern Valve", false, false, 0x8E8A78),
    ("Fusion Hundred", false, false, 0xC8CCD0),
    ("Liquid Lead", false, true, 0x2A1A10),
    ("Fuzzed Stack", false, false, 0x7A6A4E),
    ("Radio Valve", true, false, 0xE6DCC0),
    ("Village Hall PA", false, false, 0x9AA49A),
    ("Tape Preamp", false, true, 0xC4C0B4),
    ("Bass Flip Top", false, false, 0xC8CED2),
    ("Bass Fridge Hundreds", false, false, 0x9AA0A4),
    ("Bass Fridge Blue", false, false, 0x6E8EA6),
    ("Bass Tweed", false, true, 0xBDB094),
    ("Bass Black Panel", false, false, 0x0E0F12),
    ("Bass British Hundred", false, false, 0xDDC79A),
    ("Bass Citrus", false, false, 0xF2EDE0),
    ("Bass Clear Stage", false, false, 0x26282C),
    ("Bass Slap Transistor", false, false, 0x5A6068),
    ("Bass Grind Transistor", false, false, 0x1A1C1F),
    ("Bass Featherweight", false, false, 0x2E7A9A),
    ("Bass California", false, false, 0x121316),
    ("Bass Studio Valve", false, false, 0x8A8E92),
    ("Acoustic Stage", true, true, 0x3A2A1C),
    ("Acoustic Valve", true, true, 0xC8A870),
    ("Acoustic Piezo Cure", true, true, 0x2E3234),
];

fn rgb(c: u32) -> [u8; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

/// Dark lettering reads better on it.
fn light(c: u32) -> bool {
    let [r, g, b] = rgb(c).map(|v| v as u32);
    30 * r + 59 * g + 11 * b > 11_500
}

/// Silver on dark panels, black on pale ones, gold on golden ones.
fn knobs(c: u32) -> i32 {
    let [r, _, b] = rgb(c).map(|v| v as i32);
    match light(c) {
        true if r - b > 60 => 3,
        true => 1,
        false => 0,
    }
}

/// The amp of a PC voicing, [`HAZE`], or a capture for everything else.
pub(crate) fn look(voice: i32) -> crate::AmpLook {
    let make = |name: &str, combo, brass, pale, finish, c| {
        let [r, g, b] = rgb(c);
        crate::AmpLook {
            name: name.into(),
            combo,
            brass,
            pale,
            finish,
            hue: slint::Color::from_rgb_u8(r, g, b),
        }
    };
    let at = usize::try_from(voice).ok();
    match at.and_then(|i| Some((i, AMPS.get(i)?.name))) {
        Some((i, name)) if i < FIRST.len() => {
            let (combo, brass, pale, finish, hue) = FIRST[i];
            // "Metal" would not fit the narrow plates
            let name = name.split(' ').next().unwrap_or(name);
            make(name, combo, brass, pale, finish, hue)
        }
        Some((i, name)) => {
            let (_, combo, brass, panel) = REST[i - FIRST.len()];
            make(name, combo, brass, light(panel), knobs(panel), panel)
        }
        None if voice == HAZE => make("Haze", true, false, false, 0, 0x5a616b),
        None => make("", false, false, false, 1, 0x5a616b),
    }
}

/// How the pictures of an amp are named: `head-` and `stack-` in front.
pub(crate) fn picture(voice: i32) -> String {
    if voice == HAZE {
        return "haze".into();
    }
    let model = usize::try_from(voice).ok().and_then(|i| AMPS.get(i));
    let Some(model) = model else {
        return "capture".into();
    };
    let name = model.name.to_lowercase();
    if (voice as usize) < FIRST.len() {
        return name.split(' ').next().unwrap_or_default().into();
    }
    let words = name.split(|c: char| !c.is_ascii_alphanumeric());
    words.collect::<Vec<_>>().join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_looks_follow_the_order_of_the_engine() {
        for (row, amp) in REST.iter().zip(&AMPS[FIRST.len()..]) {
            assert_eq!(row.0, amp.name);
        }
    }
}
