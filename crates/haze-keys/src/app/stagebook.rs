//! The Scenes page: the sounds of an evening in their order, in letters to be read from afar.

use super::*;
use crate::scenes::Scene;

impl App {
    pub(super) fn wire_scenes(&self, ui: &KeysWindow) {
        let v = Scenes::get(ui);
        v.on_picked(|i| with(|a| a.call_scene(i as usize)));
        v.on_turn(|d| with(|a| a.turn_scene(d)));
        v.on_add(|| {
            with(|a| {
                let s = a.scene_now();
                let at = a.scene.map_or(a.book.list().scenes.len(), |i| i + 1);
                a.change_book(|l| l.scenes.insert(at.min(l.scenes.len()), s));
                a.scene = Some(at);
                a.show_scenes();
            })
        });
        v.on_replace(|| {
            with(|a| {
                let Some(i) = a.scene else { return };
                let new = a.scene_now();
                a.change_book(|l| {
                    if let Some(s) = l.scenes.get_mut(i) {
                        let old = std::mem::replace(s, new);
                        (s.name, s.note) = (old.name, old.note);
                    }
                });
            })
        });
        v.on_remove(|| {
            with(|a| {
                let Some(i) = a.scene else { return };
                a.scene = None;
                a.change_book(|l| {
                    if i < l.scenes.len() {
                        l.scenes.remove(i);
                    }
                });
            })
        });
        v.on_move(|d| {
            with(|a| {
                let Some(i) = a.scene else { return };
                let to = i as i32 + d;
                if (0..a.book.list().scenes.len() as i32).contains(&to) {
                    a.scene = Some(to as usize);
                    a.change_book(|l| l.scenes.swap(i, to as usize));
                }
            })
        });
        v.on_named(|name, note| {
            with(|a| {
                let Some(i) = a.scene else { return };
                a.change_book(|l| {
                    if let Some(s) = l.scenes.get_mut(i) {
                        s.name = name.trim().chars().take(80).collect();
                        s.note = note.trim().chars().take(400).collect();
                    }
                });
            })
        });
        v.on_list_picked(|i| {
            with(|a| {
                a.book.list = i as usize;
                a.scene = None;
                a.keep_book();
            })
        });
        v.on_list_added(|name| {
            with(|a| {
                let n = a.book.lists.len() + 1;
                let name = match name.trim() {
                    "" => fill("Concert {}", &[&n.to_string()]),
                    n => n.chars().take(60).collect(),
                };
                a.book.add_list(name);
                a.scene = None;
                a.keep_book();
            })
        });
        v.on_list_removed(|| {
            with(|a| {
                a.book.remove_list();
                a.scene = None;
                a.keep_book();
            })
        });
        v.on_undo(|| {
            with(|a| {
                a.book.undo();
                a.scene = None;
                a.keep_book();
            })
        });
    }

    fn change_book(&mut self, f: impl FnOnce(&mut crate::scenes::List)) {
        self.book.change(f);
        self.keep_book();
    }

    fn keep_book(&mut self) {
        disk::save(self.book.path.as_deref(), &self.book);
        self.show_scenes();
    }

    /// What plays now, as a scene.
    fn scene_now(&self) -> Scene {
        let name = match &self.sound {
            None => t("Yamaha panel").into(),
            Some(s) if s.name.is_empty() => s.text(),
            Some(s) => self.set_name(s).into(),
        };
        Scene {
            name,
            sound: self.sound.clone(),
            rhythm: rhythm::ALL[self.rhythm].name.into(),
            drums: self.drumming,
            bpm: self.bpm,
            transpose: self.settings.get("transpose"),
            note: String::new(),
        }
    }

    fn call_scene(&mut self, i: usize) {
        let Some(s) = self.book.list().scenes.get(i).cloned() else {
            return;
        };
        self.scene = Some(i);
        self.slot = 0;
        self.use_sound(s.sound);
        if self.settings.get("transpose") != s.transpose {
            self.set_option("transpose", s.transpose);
        }
        self.bpm = s.bpm.clamp(board::BPM.0, board::BPM.1);
        let known = rhythm::ALL.iter().position(|r| r.name == s.rhythm);
        self.rhythm = known.unwrap_or(self.rhythm);
        self.drum(s.drums);
        self.show_scenes();
    }

    pub(super) fn turn_scene(&mut self, d: i32) {
        let count = self.book.list().scenes.len() as i32;
        let to = self.scene.map_or(0, |i| i as i32 + d);
        // stays at the end: the first sound again in the last song would be a surprise
        if (0..count).contains(&to) {
            self.call_scene(to as usize);
        }
    }

    pub(super) fn show_scenes(&self) {
        let ui = self.ui();
        let v = Scenes::get(&ui);
        let list = self.book.list();
        let about = |s: &Scene| {
            let sound = s.sound.as_ref().map_or(t("Yamaha panel").into(), |s| {
                if s.name.is_empty() {
                    s.text()
                } else {
                    self.set_name(s).to_string()
                }
            });
            let mut out = format!("{sound}  ·  {} BPM", s.bpm);
            if s.drums {
                out += &format!("  ·  {}", t(&s.rhythm));
            }
            if s.transpose != 0 {
                out += &format!("  ·  {:+}", s.transpose);
            }
            out
        };
        let rows = list.scenes.iter().map(|s| SceneRow {
            name: s.name.as_str().into(),
            about: about(s).into(),
            note: s.note.as_str().into(),
        });
        board::refill(v.get_scenes(), rows.collect(), |m| v.set_scenes(m));
        let names = self.book.lists.iter().map(|l| l.name.as_str().into());
        v.set_lists(model(names.collect()));
        v.set_list(self.book.list as i32);
        v.set_scene(self.scene.map_or(-1, |i| i as i32));
        v.set_can_undo(self.book.can_undo());
    }

    /// The pedal turns pages on this page only.
    pub(super) fn send_pedal(&self) {
        let on = self.page == SCENES && self.settings.on("pedal_next");
        self.send(Cmd::PedalNext(on));
    }
}
