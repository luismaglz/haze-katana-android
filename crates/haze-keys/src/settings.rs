//! What can be set, in one table: the window draws it, the file keeps it. The words are English,
//! `lang` has the Polish ones.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub enum Kind {
    Switch,
    /// the value is the index
    Pick(&'static [&'static str]),
    /// from, to, step, unit
    Range(i32, i32, i32, &'static str),
    /// does something at once; the text of its button
    Button(&'static str),
}

pub struct Def {
    pub key: &'static str,
    pub group: &'static str,
    pub title: &'static str,
    pub note: &'static str,
    pub kind: Kind,
    pub init: i32,
}

pub const GOOD: [u32; 4] = [70, 80, 90, 100];
pub const VIEWS: [f64; 3] = [4.0, 7.0, 12.0];

const fn d(
    group: &'static str,
    key: &'static str,
    title: &'static str,
    note: &'static str,
    kind: Kind,
    init: i32,
) -> Def {
    Def {
        key,
        group,
        title,
        note,
        kind,
        init,
    }
}

use Kind::*;
const LEARN: &str = "Learn";
const SONG: &str = "Playing with the app";
const KEYS: &str = "Keys and tuning";
const APP: &str = "App";
const HEAR: &str = "Sound on the computer";

#[rustfmt::skip]
pub const ALL: &[Def] = &[
    d(LEARN, "names", "Note names", "On the falling notes and in the hint", Pick(&["C D E", "Do Re Mi", "Hidden"]), 0),
    d(LEARN, "hints", "Light up the next key", "Turn off to play from memory", Switch, 1),
    d(LEARN, "fingers", "Show fingers", "A suggestion; a teacher may know better", Switch, 1),
    d(LEARN, "good", "Step passed from", "", Pick(&["70%", "80%", "90%", "100%"]), 2),
    d(LEARN, "first", "Tempo of a new step", "Percent of the song's tempo", Range(30, 100, 10, "%"), 60),
    d(LEARN, "loop", "Loop the step", "No result window after each pass", Switch, 0),
    d(LEARN, "trainer", "Change the tempo for me", "5% faster after a clean pass, slower after a weak one", Switch, 0),
    d(LEARN, "hold", "Watch long notes", "Wait for me: a note must be held to its end", Switch, 0),
    d(LEARN, "view", "Notes shown ahead", "", Pick(&["Few", "Some", "Many"]), 1),
    d(SONG, "count", "Count-in", "Before the start in the In tempo mode", Pick(&["None", "1 bar", "2 bars"]), 1),
    d(SONG, "click", "Metronome in songs", "", Switch, 0),
    d(SONG, "hand", "Voice", "Of what the app plays. Your sound: the one chosen on Play", Pick(&["Piano", "E-piano", "Organ", "Strings", "Music box", "Your sound"]), 5),
    d(SONG, "hand_volume", "App volume", "", Range(0, 100, 5, "%"), 80),
    d(SONG, "click_volume", "Rhythm and metronome volume", "", Range(0, 100, 5, "%"), 80),
    d(KEYS, "touch", "Touch", "Light: loud with little force", Pick(&["Light", "Normal", "Heavy", "Fixed"]), 1),
    d(KEYS, "transpose", "Transpose", "Semitones", Range(-12, 12, 1, ""), 0),
    d(KEYS, "tune", "Tuning", "Pitch of the note A", Range(-50, 50, 5, "Hz"), 0),
    d(KEYS, "reverb", "Reverb type", "On the Yamaha too", Pick(&["No change", "Hall", "Room", "Stage", "Plate"]), 0),
    d(KEYS, "chorus", "Chorus type", "On the Yamaha too", Pick(&["No change", "Chorus", "Celeste", "Flanger"]), 0),
    d(KEYS, "pedal_next", "Pedal calls the next scene", "Only on the Scenes page; there it does not hold notes", Switch, 0),
    d(APP, "lang", "Language", "", Pick(&["English", "Polski"]), 0),
    d(APP, "start", "Show at startup", "", Pick(&["Play", "Songs", "Learn"]), 2),
    d(APP, "taste", "Play a chord after choosing a sound", "", Switch, 1),
    d(APP, "restore", "Remember the last sound", "Brings it back at startup", Switch, 0),
    d(APP, "panic", "Sound stuck?", "Silences all notes and gives the Yamaha its own sound back", Button("Silence all"), 0),
    d(APP, "folder", "Your songs and recordings", "MIDI files on disk", Button("Open folder"), 0),
    d(APP, "reset", "Default settings", "Progress, own sets and the language stay", Button("Restore"), 0),
    d(HEAR, "phones", "The Yamaha in the headphones", "Through the computer; turn the Yamaha's VOLUME down to zero", Switch, 0),
    d(HEAR, "phones_volume", "Volume on the computer", "", Range(0, 200, 10, "%"), 100),
    d(HEAR, "record_sound", "Record the sound too", "A WAV file beside the notes", Switch, 0),
];

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    values: BTreeMap<String, i32>,
    #[serde(skip)]
    pub path: Option<PathBuf>,
}

impl Def {
    fn fit(&self, v: i32) -> i32 {
        match self.kind {
            Switch => v.clamp(0, 1),
            Pick(names) => v.clamp(0, names.len() as i32 - 1),
            Range(from, to, ..) => v.clamp(from, to),
            Button(_) => 0,
        }
    }

    pub fn shown(&self, v: i32) -> String {
        match self.kind {
            // the A above middle C, moved by hundredths of a half tone
            Range(.., "Hz") => format!("{:.1} Hz", 440.0 * 2f64.powf(v as f64 / 1200.0)),
            Range(from, .., unit) if from < 0 && v > 0 => format!("+{v}{unit}"),
            Range(.., unit) => format!("{v}{unit}"),
            _ => String::new(),
        }
    }
}

impl Settings {
    pub fn get(&self, key: &str) -> i32 {
        let def = ALL.iter().find(|d| d.key == key).expect("a known setting");
        def.fit(self.values.get(key).copied().unwrap_or(def.init))
    }

    pub fn on(&self, key: &str) -> bool {
        self.get(key) != 0
    }

    pub fn set(&mut self, key: &str, v: i32) {
        self.values.insert(key.into(), v);
    }

    pub fn reset(&mut self) {
        self.values.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_from_a_file_stay_in_range() {
        let s: Settings = serde_json::from_str(
            r#"{"values":{"good":99,"transpose":-40,"gone":7,"hints":0},"other":1}"#,
        )
        .unwrap();
        assert_eq!((s.get("good"), s.get("transpose")), (3, -12));
        assert!(!s.on("hints"));
        for d in ALL {
            assert_eq!(d.fit(d.init), d.init, "{}", d.key);
        }
    }

    #[test]
    fn tuning_is_shown_in_hertz() {
        let d = ALL.iter().find(|d| d.key == "tune").unwrap();
        assert_eq!(
            (d.shown(0), d.shown(50)),
            ("440.0 Hz".into(), "452.9 Hz".into())
        );
    }
}
