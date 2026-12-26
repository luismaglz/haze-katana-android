//! The keyboard in the headphones of the computer, and its sound in a file beside the notes.
//! The sound card is not touched until one of the two is asked for.

use super::*;
use crate::audio::{self, Audio};
use std::path::Path;

#[derive(Default)]
pub(super) struct Phones {
    audio: Option<Audio>,
    linked: bool,
    /// what was told about the volume is told once
    told: bool,
}

impl App {
    pub(super) fn wire_sound(&self, ui: &KeysWindow) {
        ui.on_phones_toggled(|| {
            with(|a| {
                let on = !a.settings.on("phones");
                a.set_option("phones", on as i32);
            })
        });
        ui.on_notice_closed(|| with(|a| a.notice("", false)));
    }

    /// One line under the header, until it is closed or has a newer one.
    pub(super) fn notice(&self, text: &str, bad: bool) {
        let ui = self.ui();
        ui.set_notice(text.into());
        ui.set_notice_bad(bad);
    }

    fn audio(&mut self) -> Option<&Audio> {
        // pictures and tests have no engine, and no sound card either
        self.engine.as_ref()?;
        Some(self.phones.audio.get_or_insert_with(|| {
            Audio::start(|e| {
                let _ = slint::invoke_from_event_loop(move || with(|a| a.heard(e)));
            })
        }))
    }

    /// Make the headphones follow the settings and the cable.
    pub(super) fn listen_on_phones(&mut self) {
        let wanted = self.settings.on("phones");
        self.ui().set_phones(wanted);
        let on = wanted && self.phones.linked;
        if !on {
            self.ui().set_phones_text("".into());
        }
        if !on && self.phones.audio.is_none() {
            return;
        }
        let volume = self.settings.get("phones_volume") as f32 / 100.0;
        if let Some(a) = self.audio() {
            a.send(audio::Cmd::Volume(volume));
            a.send(audio::Cmd::Listen(on));
        }
    }

    pub(super) fn link_changed(&mut self, linked: bool) {
        self.phones.linked = linked;
        self.listen_on_phones();
    }

    pub(super) fn heard(&mut self, e: audio::Event) {
        use audio::Event::*;
        let ui = self.ui();
        match e {
            Listening(ms) => {
                ui.set_phones_text(format!("{ms:.0} ms").into());
                if !std::mem::replace(&mut self.phones.told, true) {
                    self.notice(
                        t("You hear the Yamaha on the computer. Turn its own VOLUME down to zero"),
                        false,
                    );
                } else if ui.get_notice_bad() {
                    self.notice("", false);
                }
            }
            Silent => ui.set_phones_text("".into()),
            Failed(why) => {
                ui.set_phones_text("!".into());
                self.notice(t(why), true);
            }
            Recorded(path, lost) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let text = if lost > 0 {
                    fill("Sound saved with gaps: {}", &[&name])
                } else {
                    fill("Sound saved: {}", &[&name])
                };
                Play::get(&ui).set_take_text(text.into());
            }
            RecordFailed(why) => {
                self.notice(&fill("The sound was not recorded: {}", &[t(&why)]), true)
            }
        }
    }

    /// Start or finish the file beside the notes.
    pub(super) fn tape(&mut self, midi: Option<&Path>) {
        let path = midi.map(|m| m.with_extension("wav"));
        if path.is_some() && !self.settings.on("record_sound") {
            return;
        }
        if path.is_none() && self.phones.audio.is_none() {
            return;
        }
        if let Some(a) = self.audio() {
            a.send(audio::Cmd::Record(path));
        }
    }
}
