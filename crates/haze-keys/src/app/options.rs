//! The Settings page, drawn from the table in `settings`.

use super::*;
use crate::settings::{Kind, ALL};

/// Voices of the app's hand, by number: grand piano, electric, organ, strings, music box.
const HANDS: [u16; 5] = [2, 17, 40, 108, 291];

impl App {
    pub(super) fn wire_options(&self, ui: &KeysWindow) {
        Options::get(ui).on_changed(|key, v| with(|a| a.set_option(&key, v)));
    }

    pub(super) fn tone(&self) -> Tone {
        let s = &self.settings;
        // the choice after the last voice: the player's own sound
        let hand = HANDS.get(s.get("hand") as usize);
        let voice = voices::all().iter().find(|v| Some(&v.number) == hand);
        let kind = |key: &str, first: u8| match s.get(key) {
            0 => None,
            n => Some(first + n as u8 - 1),
        };
        let volume = |key| (s.get(key) * 127 / 100) as u8;
        Tone {
            touch: s.get("touch") as u8,
            transpose: s.get("transpose") as i8,
            cents: s.get("tune") as i8,
            hand: voice
                .and_then(|v| v.address)
                .unwrap_or(Tone::default().hand),
            own_sound: hand.is_none(),
            hand_volume: volume("hand_volume"),
            drum_volume: volume("click_volume"),
            // XG: 1 hall, 2 room, 3 stage, 4 plate; 0x41 chorus, 0x42 celeste, 0x43 flanger
            reverb: kind("reverb", 1),
            chorus: kind("chorus", 0x41),
        }
    }

    pub(super) fn set_option(&mut self, key: &str, v: i32) {
        match key {
            "panic" => {
                self.end_replay();
                self.drumming = false;
                self.reset();
                self.send(Cmd::Panic);
                self.use_sound(None);
                self.show_band();
                return;
            }
            "folder" => {
                let dir = self.dir.join("songs");
                let _ = std::fs::create_dir_all(&dir);
                let open = if cfg!(target_os = "macos") {
                    "open"
                } else if cfg!(windows) {
                    "explorer"
                } else {
                    "xdg-open"
                };
                std::thread::spawn(move || {
                    // waited for, or it stays as a zombie
                    let _ = std::process::Command::new(open).arg(dir).status();
                });
                return;
            }
            "reset" => {
                // starting over must not leave the player with words they cannot read
                let lang = self.settings.get("lang");
                self.settings.reset();
                self.settings.set("lang", lang);
            }
            _ => {
                self.settings.set(key, v);
                // out of range from a stepper: kept at the end
                let v = self.settings.get(key);
                self.settings.set(key, v);
            }
        }
        disk::save(self.settings.path.as_deref(), &self.settings);
        if key == "lang" {
            return self.use_language();
        }
        self.send(Cmd::Tone(self.tone()));
        if ["phones", "phones_volume", "reset"].contains(&key) {
            self.listen_on_phones();
        }
        self.send_pedal();
        self.show_options();
        self.show_band();
        // names, hints and tempo of the lesson; a change of the rules starts the step again
        if ["loop", "trainer", "hold", "count", "click", "reset"].contains(&key) && self.begun {
            self.reset();
        }
        self.fill();
        self.show_state();
    }

    /// Everything Rust has put on the window is written again; the rest follows `Lang.lang`.
    fn use_language(&mut self) {
        let lang = self.settings.get("lang");
        lang::set(lang);
        let ui = self.ui();
        Lang::get(&ui).set_lang(lang);
        Options::get(&ui).set_cards(model(vec![]));
        Play::get(&ui).set_take_text("".into());
        self.show_options();
        self.show_list();
        self.show_sound();
        self.show_band();
        match self.page {
            SONGS => self.show_songs(),
            SCENES => self.show_scenes(),
            PRACTICE => self.show_practice(),
            _ => {}
        }
        self.notice("", false);
        self.reset();
    }

    pub(super) fn show_options(&self) {
        let row = |d: &settings::Def| {
            let value = self.settings.get(d.key);
            let (kind, names, step, action) = match d.kind {
                Kind::Switch => (0, vec![], 0, ""),
                Kind::Pick(names) => (1, names.iter().map(|n| t(n).into()).collect(), 0, ""),
                Kind::Range(_, _, step, _) => (2, vec![], step, ""),
                Kind::Button(text) => (3, vec![], 0, text),
            };
            SettingRow {
                key: d.key.into(),
                title: t(d.title).into(),
                note: t(d.note).into(),
                kind,
                names: model(names),
                value,
                step,
                shown: d.shown(value).into(),
                action: t(action).into(),
            }
        };
        let ui = self.ui();
        let o = Options::get(&ui);
        let old = o.get_cards();
        if old.row_count() > 0 {
            // the page stays where it was scrolled, a switch keeps its glide
            for card in old.iter() {
                for (i, r) in card.rows.iter().enumerate() {
                    let Some(d) = ALL.iter().find(|d| r.key == d.key) else {
                        continue;
                    };
                    let value = self.settings.get(d.key);
                    if r.value != value {
                        let shown = d.shown(value).into();
                        card.rows.set_row_data(i, SettingRow { value, shown, ..r });
                    }
                }
            }
            return;
        }
        let mut cards: Vec<SettingCard> = vec![];
        for d in ALL {
            if cards.last().is_none_or(|c| c.title != t(d.group)) {
                let rows = ALL.iter().filter(|o| o.group == d.group).map(row);
                cards.push(SettingCard {
                    title: t(d.group).into(),
                    rows: model(rows.collect()),
                });
            }
        }
        o.set_cards(model(cards));
    }
}
