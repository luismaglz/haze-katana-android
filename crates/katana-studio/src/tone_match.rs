//! Tone Match in PC mode: measures a recording, listens to the preset for ten seconds and keeps
//! the curve between the two in the preset (`haze_dsp::tonematch`), after choosing the cabinet
//! that comes closest by itself (`haze_dsp::cabfind`).
use super::rack_ui::{reference, Cab, Rig};
use super::{s, App};
use haze_dsp::cabfind::{find, is_cabinet, Now, Setup};
use haze_dsp::conv::{builtin_cab, level_by_band, load_wav, MAX_IR};
use haze_dsp::tonematch::{fit, Listener, Power, Spectrum, ToneMatch, LISTEN_SECONDS};
use haze_dsp::{Cmd, P};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Longest part of a recording that is read.
const MAX_SECONDS: usize = 300;
/// Longest part of an impulse response that is read to tell a cabinet from a room.
const IR_SECONDS: f32 = 2.0;

/// A match under way.
pub(super) struct Listening {
    wanted: Spectrum,
    name: String,
    /// the preset it was started for
    tone: String,
    ear: Arc<Listener>,
}

/// A file and what a preset calls it.
type File = (PathBuf, String);

/// Everything the search needs, taken from the app at once.
struct Job {
    /// the response that plays, before the microphones, and its file
    a: Vec<f32>,
    built_in: bool,
    playing: Option<File>,
    b: Option<File>,
    library: Vec<File>,
    solo: u8,
    rig: Rig,
    pin: Option<String>,
    tone: Option<String>,
    search: bool,
    own: Power,
    wanted: Spectrum,
    name: String,
    fs: f32,
}

struct Done {
    tone: Option<String>,
    old: Rig,
    old_pin: Option<String>,
    rig: Rig,
    pin: Option<String>,
    text: String,
}

impl Job {
    fn run(self) -> Done {
        let (fs, rig) = (self.fs, &self.rig);
        let mut next = rig.clone();
        let mut done = Done {
            tone: self.tone,
            old: rig.clone(),
            old_pin: self.pin.clone(),
            rig: Rig::default(),
            pin: self.pin,
            text: String::new(),
        };
        if !self.search {
            let own = self.own.spectrum();
            next.tone_match = Some(fit(own, &self.wanted, rig.tone_match.as_ref(), &self.name));
            let off = own.distance(&self.wanted).1;
            done.text = format!(
                "Matched to {}: it was {off:.1} dB off on average. Match again to refine",
                self.name
            );
            done.rig = next;
            return done;
        }
        let mut list = vec![self.a];
        // what a preset calls each of them; a built-in cabinet has no name
        let mut names = vec![self.playing.as_ref().map(|f| f.1.clone())];
        // mic B plays whatever file it has, cabinet or not
        let b = self.b.as_ref().and_then(|f| {
            if names[0].as_ref() == Some(&f.1) {
                return Some(0);
            }
            let mut x = load_wav(&f.0, fs, Some(MAX_IR)).ok()?;
            level_by_band(&mut x, fs);
            list.push(x);
            names.push(Some(f.1.clone()));
            Some(1)
        });
        for (path, name) in self.library {
            if names.iter().flatten().any(|n| *n == name) {
                continue;
            }
            let Ok(mut x) = load_wav(&path, fs, Some((fs * IR_SECONDS) as usize)) else {
                continue;
            };
            if is_cabinet(&x, fs) {
                x.truncate(MAX_IR);
                level_by_band(&mut x, fs);
                list.push(x);
                names.push(Some(name));
            }
        }
        let now = Now {
            setup: Setup {
                a: 0,
                // a file that cannot be read is not heard either
                b: (rig.cab.as_ref())
                    .filter(|c| c.ir.is_empty() || b.is_some())
                    .map(|c| (c.mix, b)),
                mics: [rig.mics.a, rig.mics.b],
            },
            solo: self.solo,
            tone: rig.tone_match.clone(),
            built_in: self.built_in,
        };
        let found = find(&self.own, &self.wanted, &list, &now, fs, &self.name);
        next.tone_match = Some(found.tone);
        let label = |i: usize| {
            (names[i].as_ref()).map_or("the built-in one".into(), |n| {
                crate::irlib::label(Path::new(n))
            })
        };
        let cabinet = if found.setup == now.setup {
            "the cabinet stays".to_string()
        } else {
            let new = &found.setup;
            if names[new.a].is_some() {
                done.pin.clone_from(&names[new.a]);
            }
            [next.mics.a, next.mics.b] = new.mics;
            next.cab = new.b.map(|(mix, i)| Cab {
                ir: i.and_then(|i| names[i].clone()).unwrap_or_default(),
                mix,
            });
            match new.b {
                Some((_, Some(b))) => format!("cabinet {} with {}", label(new.a), label(b)),
                Some((_, None)) => format!("cabinet {} with two mics", label(new.a)),
                None => format!("cabinet {}", label(new.a)),
            }
        };
        done.text = format!(
            "Matched to {}: {cabinet}, out of {}. It was {:.1} dB off, {:.1} dB before the curve",
            self.name,
            list.len(),
            found.was,
            found.cabinet
        );
        done.rig = next;
        done
    }
}

impl App {
    /// `start` with the path of a recording, `amount` in percent, `off`, `cancel`, `cab` (choose the
    /// cabinet as well, or not).
    pub(super) fn tone_match_action(&mut self, op: &str, text: &str) {
        match op {
            "start" => self.tone_match_start(text),
            "cancel" => {
                self.tone_match_end();
                self.refresh_tone_match();
            }
            "cab" => {
                self.match_cab = !self.match_cab;
                self.refresh_tone_match();
            }
            "amount" | "off" if !self.hw && self.rack_editable() => {
                let mut next = self.rack.rig.clone();
                if op == "off" {
                    next.tone_match = None;
                } else if let (Some(m), Ok(v)) = (&mut next.tone_match, text.parse::<f32>()) {
                    m.amount = (v.round() as i32).clamp(ToneMatch::AMOUNT.0, ToneMatch::AMOUNT.1);
                }
                self.put_rig(next, op == "amount");
            }
            _ => {}
        }
    }

    fn rack_editable(&self) -> bool {
        self.sel.is_some() && !self.rack.unsupported()
    }

    fn tone_match_start(&mut self, path: &str) {
        let Some(tone) = self.sel.clone().filter(|_| self.rack_editable()) else {
            return;
        };
        let Some(fs) = self.engine.as_ref().map(|e| e.fs()) else {
            return self.toast("Start the PC engine first", true);
        };
        if self.dsp.get(P::CabOn) < 0.5 {
            return self.toast("Tone Match works on the cabinet: switch it on first", true);
        }
        let path = path.trim().trim_matches(|c| c == '\'' || c == '"');
        let path = Path::new(path);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let wanted = haze_dsp::conv::load_wav(path, fs, Some(fs as usize * MAX_SECONDS))
            .and_then(|x| Spectrum::measure(&x, fs).map_err(String::from));
        let wanted = match wanted {
            Ok(w) => w,
            Err(e) => return self.toast(format!("{name}: {e}"), true),
        };
        // what is heard has to be the preset itself
        self.audition_end();
        let ear = Arc::new(Listener::new(fs));
        let sent = (self.engine.as_mut()).is_some_and(|e| e.send(Cmd::Listen(Some(ear.clone()))));
        if !sent {
            return self.toast("Engine busy, try again", true);
        }
        self.listening = Some(Listening {
            wanted,
            name,
            tone,
            ear,
        });
        self.toast(
            format!("Listening for {LISTEN_SECONDS} s: play the same part, or let the DI play"),
            false,
        );
        self.refresh_tone_match();
    }

    /// Let go of the engine's side.
    pub(super) fn tone_match_end(&mut self) -> Option<Listening> {
        let l = self.listening.take()?;
        if let Some(e) = self.engine.as_mut() {
            // refused by a full queue: the memory stays with the engine until the next match
            e.send(Cmd::Listen(None));
        }
        Some(l)
    }

    /// Meter timer. The progress is shown in tenths, so nothing repaints in between.
    pub(super) fn tone_match_frame(&mut self) {
        let Some(l) = &self.listening else {
            return;
        };
        if self.sel.as_ref() != Some(&l.tone) || !self.rack_editable() {
            self.tone_match_end();
            self.toast("Tone Match stopped: another preset", true);
            return self.refresh_tone_match();
        }
        if l.ear.progress() < 1.0 {
            return self.refresh_tone_match();
        }
        let Some(fs) = self.engine.as_ref().map(|e| e.fs()) else {
            return;
        };
        if let Some(l) = self.tone_match_end() {
            self.tone_match_take(&l.ear.samples(), fs, &l.wanted, &l.name);
        }
        self.refresh_tone_match();
    }

    /// From `x`, what the preset just played, to the recording: which cabinet and which curve.
    /// The library is read and searched on a worker thread.
    fn tone_match_take(&mut self, x: &[f32], fs: f32, wanted: &Spectrum, name: &str) {
        let Some(job) = self.tone_match_job(x, fs, wanted, name) else {
            return;
        };
        let worker = std::thread::Builder::new().name("haze-match".into());
        let started = worker.spawn(move || {
            let done = job.run();
            let _ = slint::invoke_from_event_loop(move || {
                super::with_app(|a| a.tone_match_put(done));
            });
        });
        if started.is_err() {
            self.toast("Tone Match could not start", true);
        }
    }

    /// The same without the worker thread.
    #[cfg(test)]
    pub(crate) fn tone_match_now(&mut self, x: &[f32], fs: f32, wanted: &Spectrum, name: &str) {
        if let Some(job) = self.tone_match_job(x, fs, wanted, name) {
            self.tone_match_put(job.run());
        }
    }

    /// The built-in cabinet the preset's amp has.
    pub(crate) fn built_in_response(&self, fs: f32) -> Vec<f32> {
        let slot = self.dsp.get(P::CabIr) as usize;
        let kind = haze_dsp::conv::CAB_SLOTS.iter().position(|s| *s == slot);
        builtin_cab(kind.unwrap_or(2), fs)
    }

    fn tone_match_job(&mut self, x: &[f32], fs: f32, wanted: &Spectrum, name: &str) -> Option<Job> {
        let own = match Power::measure(x, fs) {
            Ok(own) => own,
            Err(e) => {
                self.toast(format!("Your playing was {e}. Play or start the DI"), true);
                return None;
            }
        };
        let rig = self.rack.rig.clone();
        let dir = crate::irlib::dir(self.lib.root());
        let file = |path: &Path, name: String| (path.to_path_buf(), name);
        let a = (self.cab_a.as_ref())
            .filter(|_| self.user_ir)
            .map(|a| a.1.clone());
        let playing = (self.current_asset[1].as_ref())
            .filter(|_| a.is_some())
            .map(|p| file(p, reference(p, &dir)));
        let b = (rig.cab.as_ref())
            .filter(|c| !c.ir.is_empty())
            .map(|c| file(&dir.join(&c.ir), c.ir.clone()));
        // two amps are heard through two cabinets: no telling which of them is off. And on a desk
        // the balance of the mics is the user's
        let search = self.match_cab && rig.dual.is_none() && rig.desk.is_none();
        let library = if search {
            crate::irlib::list(self.lib.root())
        } else {
            Vec::new()
        };
        Some(Job {
            built_in: a.is_none(),
            a: a.unwrap_or_else(|| self.built_in_response(fs)),
            playing,
            b,
            library: (library.iter())
                .map(|p| file(p, reference(p, &dir)))
                .collect(),
            solo: self.cab_solo,
            tone: self.sel.clone(),
            pin: self.rack.assets[1].clone(),
            search,
            own,
            wanted: wanted.clone(),
            name: name.into(),
            fs,
            rig,
        })
    }

    /// Put what was found into the preset, if that is still as it was measured.
    fn tone_match_put(&mut self, done: Done) {
        if self.sel != done.tone
            || self.rack.rig != done.old
            || self.rack.assets[1] != done.old_pin
            || !self.rack_editable()
        {
            return self.toast("Tone Match stopped: the preset was changed", true);
        }
        self.put_match(done.rig, done.pin);
        self.toast(done.text, false);
        self.refresh_tone_match();
    }

    pub(super) fn refresh_tone_match(&self) {
        let ui = self.ui();
        let m = self.rack.rig.tone_match.as_ref();
        ui.set_match_name(s(m.map_or("", |m| m.name.as_str())));
        ui.set_match_on(m.is_some());
        ui.set_match_cab(self.match_cab);
        ui.set_match_amount(m.map_or(0, |m| m.amount));
        let progress = (self.listening.as_ref()).map_or(-1, |l| (l.ear.progress() * 10.0) as i32);
        ui.set_match_progress(progress * 10);
    }
}
