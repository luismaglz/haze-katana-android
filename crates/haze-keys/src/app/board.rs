//! The Play page: the sound in layers, the lists, rhythm and recording.

use super::*;
use crate::engine::Turn;
use crate::looper::State;

const SLOTS: [&str; 3] = ["Main", "Dual", "Left hand"];
/// Own sounds are numbered after the ready ones.
const OWN_FROM: usize = 1000;
/// General places in the two lists: 0 is everything, 1 the player's own.
const MINE: usize = 1;
pub(super) const BPM: (i32, i32) = (40, 240);

fn rows<T: Clone + Default, R: Clone + 'static>(
    cells: Vec<T>,
    row: impl Fn(T, T, T) -> R,
) -> ModelRc<R> {
    let at = |c: &[T], i: usize| c.get(i).cloned().unwrap_or_default();
    model(
        cells
            .chunks(3)
            .map(|c| row(at(c, 0), at(c, 1), at(c, 2)))
            .collect(),
    )
}

/// A list being used must keep its rows, or a knob is lost in the middle of a turn.
pub(super) fn refill<T: Clone + PartialEq + 'static>(
    old: ModelRc<T>,
    new: Vec<T>,
    set: impl FnOnce(ModelRc<T>),
) {
    if old.row_count() != new.len() {
        return set(model(new));
    }
    for (i, n) in new.into_iter().enumerate() {
        if old.row_data(i).as_ref() != Some(&n) {
            old.set_row_data(i, n);
        }
    }
}

impl App {
    pub(super) fn wire_board(&self, ui: &KeysWindow) {
        let v = Play::get(ui);
        v.on_search(|t| {
            with(|a| {
                a.search = t.to_string();
                a.show_list();
            })
        });
        v.on_group_picked(|g| {
            with(|a| {
                a.group = g as usize;
                a.show_list();
            })
        });
        v.on_tab_picked(|t| {
            with(|a| {
                a.voices = t == 1;
                a.group = 0;
                a.show_list();
            })
        });
        v.on_voice_picked(|n| with(|a| a.pick_voice(n as u16)));
        v.on_star(|n| {
            with(|a| {
                let n = n as u16;
                if !a.shelf.stars.remove(&n) {
                    a.shelf.stars.insert(n);
                }
                a.keep_shelf();
                a.show_list();
            })
        });
        v.on_preset_picked(|i| {
            with(|a| {
                let i = i as usize;
                let s = match i.checked_sub(OWN_FROM) {
                    Some(i) => a.shelf.own.get(i).cloned(),
                    None => a.presets.get(i).map(|p| p.1.clone()),
                };
                if s.is_some() {
                    a.slot = 0;
                    a.use_sound(s);
                    a.taste();
                }
            })
        });
        v.on_preset_removed(|i| {
            with(|a| {
                let i = (i as usize).wrapping_sub(OWN_FROM);
                if i < a.shelf.own.len() {
                    a.shelf.own.remove(i);
                    a.keep_shelf();
                    a.show_list();
                }
            })
        });
        v.on_save(|name| with(|a| a.save_sound(name.trim())));
        v.on_panel_voice(|| with(|a| a.use_sound(None)));
        v.on_knob(|i, v| {
            with(|a| {
                let (slot, i) = (a.slot, i as usize % KNOBS.len());
                a.turn_knob(slot, i, |s| {
                    if let Some(l) = &mut s.layers[slot] {
                        l.knobs[i] = v.clamp(0, 127) as u8;
                    }
                });
            })
        });
        v.on_slot_picked(|i| with(|a| a.pick_slot(i as usize % 3)));
        v.on_slot_removed(|i| {
            with(|a| {
                a.slot = 0;
                a.change(|s| s.layers[(i as usize).clamp(1, 2)] = None);
            })
        });
        v.on_octave(|i, d| {
            with(|a| {
                a.change(|s| {
                    if let Some(l) = &mut s.layers[i as usize % 3] {
                        l.octave = (l.octave + d as i8).clamp(-2, 2);
                    }
                });
                a.taste();
            })
        });
        v.on_split(|d| {
            with(|a| {
                let to = |k: u8| (k as i32 + d).clamp(sounds::SPLITS.0 as i32, 84) as u8;
                a.change(|s| s.split = to(s.split));
            })
        });
        v.on_transpose(|d| {
            with(|a| {
                let t = a.settings.get("transpose") + d;
                a.set_option("transpose", t);
            })
        });
        v.on_rhythm_step(|d| {
            with(|a| {
                let n = rhythm::ALL.len() as i32;
                a.rhythm = (a.rhythm as i32 + d).rem_euclid(n) as usize;
                a.drum(a.drumming);
            })
        });
        v.on_bpm_step(|d| {
            with(|a| {
                a.bpm = (a.bpm + d).clamp(BPM.0, BPM.1);
                a.drum(a.drumming);
            })
        });
        v.on_rhythm_toggled(|| with(|a| a.drum(!a.drumming)));
        v.on_record(|| {
            with(|a| {
                a.end_replay();
                a.recording = !a.recording;
                if a.recording {
                    let path = lessons::free(&a.dir.join("songs")).ok();
                    a.tape(path.as_deref());
                    a.take_path = path;
                } else {
                    a.tape(None);
                }
                a.send(Cmd::Record(a.recording));
                a.show_band();
            })
        });
        v.on_keep_past(|| with(|a| a.send(Cmd::KeepPast)));
        v.on_loop_go(|| with(|a| a.send(Cmd::Loop(Turn::Go))));
        v.on_loop_stop(|| with(|a| a.send(Cmd::Loop(Turn::Stop))));
        v.on_loop_undo(|| with(|a| a.send(Cmd::Loop(Turn::Undo))));
        v.on_loop_clear(|| with(|a| a.send(Cmd::Loop(Turn::Clear))));
        v.on_undo(|| {
            with(|a| {
                if let Some(s) = a.before.pop() {
                    a.put_sound(s);
                }
            })
        });
        v.on_side_picked(|i| with(|a| a.pick_side(i as usize % 2)));
        v.on_replay(|| with(|a| a.replay()));
        v.on_learn_take(|| {
            with(|a| {
                if let Some(i) = a.take {
                    a.open(i);
                    a.go_to(LEARN);
                }
            })
        });
    }

    // ---- the sound

    pub(super) fn use_sound(&mut self, s: Option<Sound>) {
        // a voice of the panel only has nothing a computer could choose
        let s = s.filter(|s| s.patch().is_some());
        if s != self.sound {
            self.remember();
        }
        self.put_sound(s);
    }

    /// The sound itself, nothing to take back.
    fn put_sound(&mut self, s: Option<Sound>) {
        self.turning = None;
        self.sound = s;
        let has = |l: &Sound| l.layers[self.slot].is_some();
        if !self.sound.as_ref().is_some_and(has) {
            self.slot = 0;
        }
        self.send_sound();
        self.show_sound();
        self.show_list();
    }

    fn remember(&mut self) {
        self.before.push(self.sound.clone());
        if self.before.len() > 100 {
            self.before.remove(0);
        }
    }

    /// Two sounds side by side: a click goes to the other, both can be changed.
    fn pick_side(&mut self, i: usize) {
        if i == self.side {
            return;
        }
        self.pair[self.side] = Some(self.sound.clone());
        self.side = i;
        // the first time there is nothing to compare with yet: it starts as a copy
        let s = self.pair[i].take().unwrap_or_else(|| self.sound.clone());
        self.use_sound(s);
        self.show_sound();
        self.taste();
    }

    fn turn_knob(&mut self, slot: usize, i: usize, f: impl FnOnce(&mut Sound)) {
        if self.sound.is_some() && self.turning != Some((slot, i)) {
            self.remember();
            self.turning = Some((slot, i));
        }
        self.apply(f);
    }

    /// A knob of the panel turns the same one here, in every layer.
    pub(super) fn panel_knob(&mut self, controller: u8, value: u8) {
        let Some(i) = KNOBS.iter().position(|k| k.1 == controller) else {
            return;
        };
        self.turn_knob(3, i, |s| {
            for l in s.layers.iter_mut().flatten() {
                l.knobs[i] = value.min(127);
            }
        });
    }

    fn change(&mut self, f: impl FnOnce(&mut Sound)) {
        if self.sound.is_some() {
            self.remember();
            self.turning = None;
            self.apply(f);
        }
    }

    fn apply(&mut self, f: impl FnOnce(&mut Sound)) {
        if let Some(s) = &mut self.sound {
            f(s);
            self.send_sound();
            self.show_sound();
        }
    }

    pub(super) fn send_sound(&self) {
        let patch = self.sound.as_ref().and_then(Sound::patch);
        self.send(Cmd::Sound(patch));
    }

    fn taste(&self) {
        if self.settings.on("taste") && self.sound.is_some() {
            self.send(Cmd::Taste);
        }
    }

    /// What plays now, or would: the panel's voice when it is known.
    fn base(&self) -> Sound {
        let panel = self.panel.filter(|v| v.address.is_some());
        let new = || Sound::new(panel.map_or(2, |v| v.number));
        self.sound.clone().unwrap_or_else(new)
    }

    fn pick_voice(&mut self, number: u16) {
        let mut s = self.base();
        let old = s.layers[self.slot];
        s.layers[self.slot] = Some(Layer {
            voice: number,
            ..old.unwrap_or_else(|| Layer::new(number))
        });
        s.name.clear();
        self.use_sound(Some(s));
        self.taste();
    }

    /// Choose a layer; an empty one gets a voice that goes with most others.
    fn pick_slot(&mut self, i: usize) {
        let mut s = self.base();
        if s.layers[i].is_none() {
            let mut l = Layer::new(if i == 1 { 108 } else { 90 });
            l.knobs[0] = if i == 1 { 66 } else { 100 };
            s.layers[i] = Some(l);
            s.name.clear();
        }
        self.slot = i;
        self.use_sound(Some(s));
        self.taste();
    }

    /// Ready sets are translated; a name the player typed is not.
    pub(super) fn set_name<'a>(&self, s: &'a Sound) -> &'a str {
        if self.shelf.own.iter().any(|o| o.name == s.name) {
            return &s.name;
        }
        t(&s.name)
    }

    fn save_sound(&mut self, name: &str) {
        let Some(s) = &mut self.sound else { return };
        s.name = match name {
            "" => s.text(),
            n => n.chars().take(60).collect(),
        };
        let s = s.clone();
        // the same name again: the newer one stays
        self.shelf.own.retain(|o| o.name != s.name);
        self.shelf.own.push(s);
        self.keep_shelf();
        (self.voices, self.group) = (false, MINE);
        self.search.clear();
        Play::get(&self.ui()).set_query("".into());
        self.show_sound();
        self.show_list();
    }

    pub(super) fn keep_shelf(&mut self) {
        self.shelf.last = self.sound.clone();
        disk::save(self.shelf.path.as_deref(), &self.shelf);
    }

    pub(super) fn show_sound(&self) {
        let ui = self.ui();
        let p = Play::get(&ui);
        let own = self.sound.is_some();
        let s = self.base();
        let slots = (0..3).map(|i| {
            let l = s.layers[i];
            let v = l.and_then(|l| l.voice());
            let panel = !own && i == 0;
            SoundSlot {
                label: t(SLOTS[i]).into(),
                used: l.is_some(),
                name: match v {
                    _ if panel => self.panel.map_or(t("Panel voice"), |v| v.name),
                    Some(v) => v.name,
                    None if i == 1 => t("Add a second voice"),
                    None => t("Split the keyboard"),
                }
                .into(),
                number: match v {
                    Some(v) if !panel || self.panel.is_some() => format!("{:03}", v.number),
                    _ => String::new(),
                }
                .into(),
                octave: match l.map_or(0, |l| l.octave) {
                    0 => fill("oct. {}", &["0"]).into(),
                    o => fill("oct. {}", &[&format!("{o:+}")]).into(),
                },
                split: fill("to {}", &[note_name(s.split + 11)]).into(),
            }
        });
        refill(p.get_slots(), slots.collect(), |m| p.set_slots(m));
        p.set_slot(self.slot as i32);
        p.set_own(own);
        p.set_can_undo(!self.before.is_empty());
        p.set_side(self.side as i32);
        p.set_title(match &self.sound {
            None => t("Yamaha plays its own voice").into(),
            Some(s) if s.name.is_empty() => t("New set").into(),
            Some(s) => self.set_name(s).into(),
        });
        p.set_chosen(match &self.sound {
            Some(s) => s.layers[self.slot].map_or(-1, |l| l.voice as i32),
            None => -1,
        });
        let split = own && s.layers[2].is_some();
        let place = split.then(|| draw::key_place(s.split.clamp(LOW, HIGH)).0);
        Stage::get(&ui).set_split(place.unwrap_or(-1.0));
        let values = s.layers[self.slot].map_or(KNOBS.map(|k| k.2), |l| l.knobs);
        let knobs = KNOBS.iter().zip(values).map(|((name, _, init), value)| {
            let value = value as i32;
            // these three go both ways from the middle
            let display = match *name {
                "Volume" | "Reverb" | "Chorus" => format!("{}%", (value * 100 + 63) / 127),
                "Balance" if value < 64 => format!("L{}", 64 - value),
                "Balance" if value > 64 => fill("R{}", &[&(value - 64).to_string()]),
                _ if value == 64 => "0".into(),
                _ => format!("{:+}", value - 64),
            };
            ParamRow {
                name: t(name).into(),
                value,
                saved: value,
                init: *init as i32,
                max: 127,
                display: display.into(),
                ..ParamRow::default()
            }
        });
        refill(p.get_knobs(), knobs.collect(), |m| p.set_knobs(m));
    }

    // ---- the lists

    pub(super) fn show_list(&self) {
        let ui = self.ui();
        let p = Play::get(&ui);
        let names: Vec<&str> = if self.voices {
            let all = ["All", "Favourites"].into_iter();
            all.chain(GROUPS.iter().map(|g| g.0))
                .chain(["Other"])
                .collect()
        } else {
            let all = ["All", "Mine"].into_iter();
            all.chain(sounds::GROUPS).collect()
        };
        let groups = names.iter().map(|n| Group {
            name: t(n).into(),
            count: 0,
        });
        refill(p.get_groups(), groups.collect(), |m| p.set_groups(m));
        p.set_group(self.group as i32);
        p.set_tab(self.voices as i32);
        let (count, all, none) = if self.voices {
            self.show_voices(&p)
        } else {
            self.show_presets(&p)
        };
        p.set_found(match count {
            0 => t(none).into(),
            n => fill("{} of {}", &[&n.to_string(), &all.to_string()]).into(),
        });
    }

    fn show_voices(&self, p: &Play) -> (usize, usize, &'static str) {
        let cells: Vec<VoiceCell> = voices::search(&self.search)
            .filter(|v| match self.group {
                0 => true,
                MINE => self.shelf.stars.contains(&v.number),
                g => group_of(v) + 2 == g,
            })
            .map(|v| VoiceCell {
                number: v.number as i32,
                name: v.name.into(),
                panel: v.address.is_none(),
                star: self.shelf.stars.contains(&v.number),
            })
            .collect();
        let none = match self.group {
            MINE => "Click the star next to a voice",
            _ => "No such voice",
        };
        let count = cells.len();
        p.set_voices(rows(cells, |a, b, c| VoiceRow { a, b, c }));
        (count, voices::all().len(), none)
    }

    fn show_presets(&self, p: &Play) -> (usize, usize, &'static str) {
        let words = self.search.to_lowercase();
        let own = self.shelf.own.iter().enumerate();
        let own = own.map(|(i, s)| (i + OWN_FROM, MINE, s));
        let ready = self.presets.iter().enumerate();
        let ready = ready.map(|(i, (g, s))| (i, g + 2, s));
        let cells: Vec<PresetCell> = own
            .chain(ready)
            .filter(|(_, g, _)| self.group == 0 || self.group == *g)
            .filter(|(_, _, s)| {
                let text = format!("{} {}", self.set_name(s), s.text()).to_lowercase();
                words.split_whitespace().all(|w| text.contains(w))
            })
            .map(|(i, _, s)| PresetCell {
                index: i as i32,
                name: self.set_name(s).into(),
                about: s.text().into(),
                own: i >= OWN_FROM,
                chosen: self.sound.as_ref().is_some_and(|n| n.name == s.name),
            })
            .collect();
        let none = match self.group {
            MINE => "Set up a sound and click Save set",
            _ => "No such set",
        };
        let count = cells.len();
        p.set_presets(rows(cells, |a, b, c| PresetRow { a, b, c }));
        (count, self.presets.len() + self.shelf.own.len(), none)
    }

    // ---- rhythm and recording

    pub(super) fn drum(&mut self, on: bool) {
        self.drumming = on;
        let what = (self.rhythm, self.bpm as f64);
        self.send(Cmd::Rhythm(on.then_some(what)));
        self.show_band();
    }

    pub(super) fn keep_take(&mut self, notes: Vec<Note>) {
        self.recording = false;
        let path = self.take_path.take();
        let ui = self.ui();
        let p = Play::get(&ui);
        if notes.is_empty() {
            p.set_take_text(t("Nothing was played").into());
            return self.show_band();
        }
        let beats = rhythm::ALL[self.rhythm].beats;
        let path = path.map_or_else(|| lessons::free(&self.dir.join("songs")), Ok);
        match path.and_then(|p| lessons::keep(&p, &notes, beats, self.bpm as f64)) {
            Ok(l) => {
                p.set_take_text(l.title.as_str().into());
                self.lessons.push(l);
                self.covers.clear();
                self.take = Some(self.lessons.len() - 1);
            }
            Err(e) => p.set_take_text(t(&e).into()),
        }
        self.show_band();
    }

    fn replay(&mut self) {
        if self.replaying {
            return self.end_replay();
        }
        let Some(l) = self.take.and_then(|i| self.lessons.get(i)) else {
            return;
        };
        let song = l.song.clone();
        self.reset();
        self.replaying = true;
        self.send(Cmd::Start {
            song,
            setup: Setup::default(),
            count: 0,
            click: false,
        });
        self.show_band();
    }

    pub(super) fn end_replay(&mut self) {
        if std::mem::take(&mut self.replaying) {
            self.send(Cmd::Stop);
            self.auto = [None; 128];
            self.show_keys();
            self.show_band();
        }
    }

    pub(super) fn show_loop(&self, state: State, layers: usize) {
        let ui = self.ui();
        let p = Play::get(&ui);
        p.set_loop_state(state as i32);
        p.set_loop_layers(layers as i32);
    }

    /// The name of what is held down.
    pub(super) fn show_chord(&self) {
        let ui = self.ui();
        let p = Play::get(&ui);
        let held = (0..128u8).filter(|k| self.held[*k as usize].is_some());
        let keys: Vec<u8> = held.collect();
        let name = psr_core::chord::chord(&keys).map_or(String::new(), |c| {
            let mut name = format!("{}{}", note_name(c.root), c.kind);
            if c.bass != c.root {
                name += &format!("/{}", note_name(c.bass));
            }
            name
        });
        if p.get_chord() != name.as_str() {
            p.set_chord(name.into());
        }
    }

    pub(super) fn show_band(&self) {
        let ui = self.ui();
        let p = Play::get(&ui);
        p.set_rhythm(t(rhythm::ALL[self.rhythm].name).into());
        p.set_bpm(self.bpm);
        p.set_drumming(self.drumming);
        p.set_recording(self.recording);
        p.set_replaying(self.replaying);
        p.set_has_take(self.take.is_some());
        let t = self.settings.get("transpose");
        p.set_transposition(match t {
            0 => "0".into(),
            t => format!("{t:+}").into(),
        });
    }
}
