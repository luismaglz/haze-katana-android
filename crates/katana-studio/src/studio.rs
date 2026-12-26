//! Recorder and MIDI learn of PC mode: the glue between `ui/page-studio.slint`,
//! `haze_dsp::recorder` and the controller ports.

use super::{export_dir, s, with_app, App};
use crate::midi_map::{Do, Map, Source, Target};
use crate::takes::{self, Done, Job, Worker};
use crate::{MainWindow, Midi, MidiRow, Rec, RecTrack};
use haze_dsp::recorder::{MAX_SECONDS, TRACKS};
use haze_dsp::{Fx, Studio, Transport, P};
use katana_midi::Controllers;
use slint::{ComponentHandle, Model, VecModel};
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};

/// Messages from the MIDI threads waiting for the UI thread.
static INBOX: Mutex<Vec<(Source, u8)>> = Mutex::new(Vec::new());

/// The takes of the last session: read when the recorder is first used, not at the start.
#[derive(Clone, Copy, Default, PartialEq)]
enum Disk {
    #[default]
    Untouched,
    Loading,
    Ready,
}

#[derive(Default)]
pub(super) struct StudioUi {
    /// created by the first engine start; outlives engine restarts
    studio: Option<Arc<Studio>>,
    /// the running engine plays this studio
    attached: bool,
    exporting: bool,
    disk: Disk,
    /// what was pressed while the takes were loading
    then: Option<Transport>,
    saving: bool,
    /// the last save failed; no new try before the next recording
    save_failed: bool,
    /// closing now would lose audio
    at_risk: bool,
    worker: Option<Worker>,
    peaks: [f32; TRACKS],
    rows: Option<Rc<VecModel<RecTrack>>>,
    controllers: Option<Controllers>,
    map: Map,
    loaded: bool,
    learning: Option<Target>,
    /// targets of the MIDI page, by row id
    listed: Vec<Target>,
    /// frames since the bar of the rig page was looked after
    idle: u8,
}

/// Playback speed of a fader position 0..1, an octave of time: 1 in the middle.
fn speed_of(v: f32) -> f32 {
    let v = if (v - 0.5).abs() < 0.02 { 0.5 } else { v };
    (2f32.powf(v.clamp(0.0, 1.0) * 2.0 - 1.0) * 100.0).round() * 0.01
}

/// "012.3.4": bar, beat and sixteenth at `bpm` quarters a minute. `sig` as in `P::TimeSig`: a
/// beat of 6/8 is an eighth.
fn bars(frames: usize, fs: u32, bpm: f32, sig: i32) -> String {
    let quarters = frames as f32 / fs.max(1) as f32 * bpm / 60.0;
    let (beats, per_quarter) = [(4, 1.0), (3, 1.0), (6, 2.0)][sig.clamp(0, 2) as usize];
    let beat = quarters * per_quarter;
    let sixteenths = 4.0 / per_quarter;
    format!(
        "{:03}.{}.{}",
        beat as usize / beats + 1,
        beat as usize % beats + 1,
        (beat.fract() * sixteenths) as usize + 1
    )
}

/// Fader position 0..1 and gain: squared law, 0 dB at two thirds, +7 dB at the top.
fn gain_of(v: f32) -> f32 {
    (v.clamp(0.0, 1.0) * 1.5).powi(2)
}

fn level_of(g: f32) -> f32 {
    g.max(0.0).sqrt() / 1.5
}

fn db_text(g: f32) -> String {
    if g <= 1e-4 {
        "−∞".into()
    } else {
        format!("{:+.1} dB", 20.0 * g.log10()).replace('-', "−")
    }
}

fn clock(frames: usize, fs: u32) -> String {
    let tenths = frames * 10 / fs.max(1) as usize;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

impl App {
    /// Hand the takes to a freshly started engine.
    pub(super) fn studio_attach(&mut self) {
        let Some(e) = self.engine.as_mut() else {
            return;
        };
        let fs = e.info.rate;
        let st = &mut self.studio;
        // takes of another sample rate are kept, not played: the status line says so
        if st
            .studio
            .as_ref()
            .is_none_or(|x| x.fs != fs && x.length() == 0)
        {
            st.studio = Some(Arc::new(Studio::new(fs)));
        }
        let Some(studio) = st.studio.clone().filter(|x| x.fs == fs) else {
            st.attached = false;
            return;
        };
        studio.halt();
        let latency = e.info.latency_ms / 1000.0 * fs as f32;
        studio.latency.store(latency.round() as u32, Relaxed);
        st.attached = e.send(haze_dsp::Cmd::SetStudio(studio));
        self.studio_frame();
    }

    pub(super) fn studio_detach(&mut self) {
        self.studio.attached = false;
        self.studio.peaks = [0.0; TRACKS];
        if let Some(x) = &self.studio.studio {
            x.halt();
        }
        self.studio_frame();
    }

    /// Meter timer and every recorder action. Properties are only written when they change, so
    /// a stopped transport repaints nothing.
    pub(super) fn studio_frame(&mut self) {
        let ui = self.ui();
        let rec = ui.global::<Rec>();
        self.takes_save();
        if ui.get_page() == 8 {
            self.takes_load();
        }
        let st = &mut self.studio;
        let ready = st.attached && st.disk != Disk::Loading;
        let x = st.studio.as_deref();
        let transport = x.map_or(0, |x| x.state() as i32);
        if rec.get_transport() != transport {
            rec.set_transport(transport);
        }
        // the rig page has the transport in its bar, without the levels of the tracks
        let page = ui.get_page() == 8;
        if !page && (ui.get_page() != 0 || self.hw) {
            return;
        }
        let status = if ready {
            String::new()
        } else if st.disk == Disk::Loading {
            "Loading the takes of the last session…".into()
        } else if let Some(x) = x.filter(|x| x.length() > 0 && self.engine.is_some()) {
            format!(
                "These takes were recorded at {} Hz: set the engine back to it, or export and clear them.",
                x.fs
            )
        } else {
            "The recorder needs the PC engine.".into()
        };
        let fs = x.map_or(48000, |x| x.fs);
        let (pos, longest) = x.map_or((0, 0), |x| (x.position(), x.length()));
        // one ruler for every lane, at least 30 s wide
        let scale = longest.max(pos).max(30 * fs as usize) as f32;
        rec.set_ready(ready);
        rec.set_status(s(status));
        rec.set_exporting(st.exporting);
        rec.set_overdub(x.is_some_and(|x| x.overdub.load(Relaxed)));
        rec.set_time(s(clock(pos, fs)));
        rec.set_total(s(clock(MAX_SECONDS * fs as usize, fs)));
        rec.set_playhead(pos as f32 / scale);
        let (bpm, sig) = (self.dsp.get(P::Bpm), self.dsp.get(P::TimeSig) as i32);
        rec.set_bars(s(bars(pos, fs, bpm, sig)));
        let speed = x.map_or(1.0, |x| x.speed.get());
        rec.set_speed(speed);
        rec.set_speed_at((speed.log2() + 1.0) * 0.5);
        rec.set_pitch(x.map_or(0, |x| x.pitch.get() as i32));
        rec.set_looped(x.is_some_and(|x| x.looped.load(Relaxed)));
        let (from, to) = x.map_or((0, 0), |x| x.loop_range());
        rec.set_loop_from(from as f32 / scale);
        rec.set_loop_to(to as f32 / scale);
        let rows = st.rows.get_or_insert_with(|| {
            let m = Rc::new(VecModel::from(vec![RecTrack::default(); TRACKS]));
            rec.set_tracks(m.clone().into());
            m
        });
        for t in 0..TRACKS {
            let mut row = RecTrack {
                name: s(format!("Track {}", t + 1)),
                level: level_of(1.0),
                level_text: s(db_text(1.0)),
                arm: t == 0,
                length: s("empty"),
                ..Default::default()
            };
            if let Some(x) = x {
                let tr = &x.tracks[t];
                let len = x.len(t);
                let new = if page { x.take_peak(t) } else { 0.0 };
                let old = st.peaks[t];
                st.peaks[t] = if new > old {
                    new
                } else if old < 0.005 {
                    0.0
                } else {
                    old * 0.82
                };
                row.level = level_of(tr.level.get());
                row.level_text = s(db_text(tr.level.get()));
                row.pan = tr.pan.get();
                row.mute = tr.mute.load(Relaxed);
                row.solo = tr.solo.load(Relaxed);
                row.arm = tr.arm.load(Relaxed);
                row.reamp = x.reamp() == Some(t);
                row.fill = len as f32 / scale;
                row.peak = st.peaks[t];
                if len > 0 {
                    row.length = s(clock(len, fs));
                }
            }
            if rows.row_data(t).as_ref() != Some(&row) {
                rows.set_row_data(t, row);
            }
        }
    }

    pub(super) fn recorder_transport(&mut self, t: Transport) {
        self.takes_load();
        if self.studio.disk == Disk::Loading {
            self.studio.then = Some(t);
            return;
        }
        let Some(x) = self.studio.studio.clone().filter(|_| self.studio.attached) else {
            return self.toast("The recorder needs the PC engine", true);
        };
        if t == Transport::Record && self.studio.exporting {
            return self.toast("Wait for the export to finish", true);
        }
        if !x.set_transport(t) {
            self.toast("Arm a track first", true);
        } else if t == Transport::Record {
            self.studio.save_failed = false;
        }
        self.studio_frame();
    }

    /// Closing now would lose audio: a take could not be saved, or an export is not through.
    pub(crate) fn takes_at_risk(&self) -> bool {
        self.studio.exporting || self.studio.at_risk
    }

    fn takes_job(&mut self, job: Job) {
        let dir = takes::dir(self.lib.root());
        let w = self.studio.worker.get_or_insert_with(|| {
            Worker::start(dir, |done| {
                let _ = slint::invoke_from_event_loop(move || with_app(|a| a.takes_done(done)));
            })
        });
        w.send(job);
    }

    fn takes_load(&mut self) {
        if self.studio.disk != Disk::Untouched {
            return;
        }
        if takes::any(&takes::dir(self.lib.root())) {
            self.studio.disk = Disk::Loading;
            self.takes_job(Job::Load);
        } else {
            self.studio.disk = Disk::Ready;
        }
    }

    /// Save what was recorded, as soon as the transport stands still.
    fn takes_save(&mut self) {
        let st = &self.studio;
        if st.disk != Disk::Ready || st.saving || st.save_failed {
            return;
        }
        let still = |x: &&Arc<Studio>| {
            x.state() == Transport::Stop && x.wanted() == Transport::Stop && x.unsaved()
        };
        if let Some(x) = st.studio.as_ref().filter(still).cloned() {
            self.studio.saving = true;
            self.takes_job(Job::Save(x));
        }
    }

    fn takes_done(&mut self, done: Done) {
        match done {
            Done::Loaded(studio, warnings) => {
                self.studio.disk = Disk::Ready;
                if let Some(x) = studio {
                    self.studio.studio = Some(x);
                    self.studio.attached = false;
                    self.studio_attach();
                }
                if !warnings.is_empty() {
                    self.toast(warnings.join("\n"), true);
                }
                if let Some(t) = self.studio.then.take() {
                    self.recorder_transport(t);
                }
            }
            Done::Saved(result) => {
                self.studio.saving = false;
                self.studio.save_failed = result.is_err();
                self.studio.at_risk = result.is_err();
                if let Err(e) = result {
                    self.toast(format!("The takes were not saved: {e}"), true);
                }
            }
        }
        self.studio_frame();
    }

    /// The app ends and the engine is gone: wait until everything is on disk.
    pub(crate) fn takes_finish(&mut self) {
        if let Some(x) = self.studio.studio.clone() {
            x.halt();
            // also without a new take: the mixer may have moved
            if self.studio.disk == Disk::Ready && x.length() > 0 {
                self.takes_job(Job::Save(x));
            }
        }
        if let Some(w) = self.studio.worker.take() {
            w.finish();
        }
    }

    pub(super) fn export_takes(&mut self) {
        self.recorder_export();
    }

    #[cfg(test)]
    pub(crate) fn studio_for_test(&mut self, studio: Arc<Studio>) {
        self.studio.studio = Some(studio);
        self.studio.attached = true;
        self.studio.disk = Disk::Ready;
        self.recorder_transport(Transport::Record);
    }

    #[cfg(test)]
    pub(crate) fn takes_saved_for_test(&mut self, result: Result<(), String>) {
        self.takes_done(Done::Saved(result));
    }

    pub(super) fn recorder_space(&mut self) {
        let playing = (self.studio.studio.as_ref()).is_some_and(|x| x.wanted() != Transport::Stop);
        self.recorder_transport(if playing {
            Transport::Stop
        } else {
            Transport::Play
        });
    }

    fn recorder_rewind(&mut self) {
        if let Some(x) = &self.studio.studio {
            x.rewind();
        }
        self.studio_frame();
    }

    /// From the meter timer. On the rig page nothing can change by itself while the transport
    /// stands: a look twice a second is enough.
    pub(super) fn studio_tick(&mut self) {
        let still = (self.studio.studio.as_ref())
            .is_none_or(|x| x.state() == Transport::Stop && x.wanted() == Transport::Stop);
        self.studio.idle += 1;
        if self.ui().get_page() != 0 || !still || self.studio.idle >= 15 {
            self.studio.idle = 0;
            self.studio_frame();
        }
    }

    /// A sound file onto a track. Reading and resampling a song takes a moment: not here.
    fn recorder_import(&mut self, t: i32, path: &str) {
        let path = path.trim().trim_matches(|c| c == '\'' || c == '"');
        let path = std::path::PathBuf::from(path);
        let x = (self.studio.studio.clone())
            .filter(|_| self.studio.attached && self.studio.disk == Disk::Ready);
        let Some(x) = x else {
            return self.toast("The recorder is not ready yet", true);
        };
        if x.wanted() != Transport::Stop || self.studio.exporting {
            return self.toast("Stop the recorder first", true);
        }
        let t = (t.max(0) as usize).min(TRACKS - 1);
        if x.len(t) > 0 {
            return self.toast(
                format!("Track {} holds a take: clear it first", t + 1),
                true,
            );
        }
        std::thread::spawn(move || {
            let done = x.import(t, &path);
            let _ = slint::invoke_from_event_loop(move || {
                with_app(|a| {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    match done {
                        Ok(()) => a.toast(format!("{name} is on track {}", t + 1), false),
                        Err(e) => a.toast(format!("{name}: {e}"), true),
                    }
                    a.studio_frame();
                })
            });
        });
    }

    fn recorder_mark(&mut self, what: i32) {
        self.with_studio(|x| {
            let (from, to) = x.loop_range();
            let at = x.position();
            match what {
                0 => x.set_loop_range(at, if to > at { to } else { 0 }),
                1 => x.set_loop_range(if from < at { from } else { 0 }, at),
                _ => x.set_loop_range(0, 0),
            }
            x.looped.store(true, Relaxed);
        });
    }

    fn with_studio(&mut self, f: impl FnOnce(&Studio)) {
        if let Some(x) = &self.studio.studio {
            f(x);
        }
        self.studio_frame();
    }

    fn recorder_clear(&mut self, t: i32) {
        if self.studio.exporting || self.studio.disk != Disk::Ready {
            return;
        }
        self.studio.save_failed = false;
        if t >= 0 {
            return self.with_studio(|x| {
                x.clear((t as usize).min(TRACKS - 1));
            });
        }
        // every take: a new studio, which also frees the memory
        if (self.studio.studio.as_ref()).is_some_and(|x| x.wanted() != Transport::Stop) {
            return;
        }
        self.studio.studio = None;
        self.studio.attached = false;
        self.studio.at_risk = false;
        self.takes_job(Job::Wipe);
        self.studio_attach();
        self.studio_frame();
    }

    fn recorder_export(&mut self) {
        let Some(x) = self.studio.studio.clone().filter(|x| x.length() > 0) else {
            return self.toast("Nothing recorded yet", true);
        };
        if self.studio.exporting {
            return;
        }
        let base = export_dir();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let dir = (0..)
            .map(|n| match n {
                0 => base.join(format!("session-{stamp}")),
                n => base.join(format!("session-{stamp}-{n}")),
            })
            .find(|p| !p.exists())
            .unwrap_or_else(|| base.join(format!("session-{stamp}")));
        self.studio.exporting = true;
        self.studio_frame();
        // hundreds of megabytes: not on the UI thread
        std::thread::spawn(move || {
            let done = x.export(&dir).map(|f| (f.len(), dir));
            let _ = slint::invoke_from_event_loop(move || {
                with_app(|a| {
                    a.studio.exporting = false;
                    a.studio_frame();
                    match done {
                        Ok((n, dir)) => {
                            a.studio.at_risk = false;
                            a.toast(format!("Saved {n} files to {}", dir.display()), false)
                        }
                        Err(e) => a.toast(format!("Export failed: {e}"), true),
                    }
                })
            });
        });
    }

    // ------------------------------------------------------------------ MIDI learn

    /// Open (or re-open after a hotplug) the controller ports; HARDWARE mode has none.
    pub(super) fn midi_ports(&mut self) {
        if !self.studio.loaded {
            self.studio.loaded = true;
            self.studio.map = Map::load(self.lib.root());
        }
        self.studio.controllers = None;
        if !self.hw && std::env::var_os("KATANA_NO_DEVICE").is_none() {
            self.studio.controllers = Some(Controllers::open(|m| {
                let Some(msg) = Source::parse(m) else { return };
                let Ok(mut q) = INBOX.lock() else { return };
                q.push(msg);
                // one wake-up per burst: an expression pedal sends hundreds a second
                if q.len() == 1 {
                    let _ = slint::invoke_from_event_loop(drain);
                }
            }));
        }
        self.show_midi();
    }

    fn targets(&self) -> Vec<(&'static str, Target, String)> {
        let mut v: Vec<(&'static str, Target, String)> = vec![
            ("PRESETS", Target::PresetNext, "Next preset".into()),
            ("PRESETS", Target::PresetPrev, "Previous preset".into()),
            ("PRESETS", Target::Tap, "Tap tempo".into()),
        ];
        for (fx, name) in [
            (Fx::Gate, "Noise gate"),
            (Fx::Booster, "Booster"),
            (Fx::Mod, "Mod"),
            (Fx::Fx, "FX"),
            (Fx::Eq, "EQ"),
            (Fx::Eq2, "EQ 2"),
            (Fx::Delay, "Delay"),
            (Fx::Delay2, "Delay 2"),
            (Fx::Reverb, "Reverb"),
        ] {
            v.push(("BLOCK ON / OFF", Target::Bypass(fx), name.into()));
        }
        // the rack blocks of the preset on screen, and whatever is bound to an empty place
        for i in 0..haze_dsp::rack::LIMIT as u8 {
            let block = self.rack.rig.blocks.get(i as usize);
            let name = block.map_or("empty here", super::rack_ui::model_name);
            let mut add = |t: Target, what: &str| {
                if block.is_some() || self.studio.map.get(t).is_some() {
                    v.push(("RACK", t, format!("Rack {} ({name}): {what}", i + 1)));
                }
            };
            add(Target::RackOn(i), "on / off");
            for k in 0..3u8 {
                let label = block.map_or("control", |b| b.kind.controls(b.model)[k as usize].label);
                if !label.is_empty() {
                    add(Target::RackValue(i, k), label);
                }
            }
        }
        for c in 0..16u8 {
            if let Some(name) = crate::pcfx::title(c as usize) {
                v.push(("PC FX ON / OFF", Target::PcFx(c), name.into()));
            }
        }
        v.extend([
            ("LEVELS", Target::Level(0), "Guitar level".into()),
            ("LEVELS", Target::Level(1), "Looper level".into()),
            ("LEVELS", Target::Level(2), "Drum level".into()),
            ("TRANSPORT", Target::Play, "Recorder: play / stop".into()),
            (
                "TRANSPORT",
                Target::Record,
                "Recorder: record / punch out".into(),
            ),
            ("TRANSPORT", Target::Rewind, "Recorder: rewind".into()),
            (
                "TRANSPORT",
                Target::LoopCycle,
                "Looper: record / play / dub".into(),
            ),
            ("TRANSPORT", Target::LoopStop, "Looper: stop".into()),
            ("TRANSPORT", Target::Drums, "Drums on / off".into()),
        ]);
        v
    }

    pub(super) fn show_midi(&mut self) {
        let ui = self.ui();
        if ui.get_page() != 9 {
            return;
        }
        let midi = ui.global::<Midi>();
        let targets = self.targets();
        let mut last = "";
        let rows: Vec<MidiRow> = targets
            .iter()
            .enumerate()
            .map(|(id, (section, t, name))| {
                let head = if std::mem::replace(&mut last, section) == *section {
                    ""
                } else {
                    section
                };
                let b = self.studio.map.get(*t);
                MidiRow {
                    id: id as i32,
                    section: s(head),
                    name: s(name),
                    binding: s(b.map_or("not assigned".into(), |b| b.source.text())),
                    bound: b.is_some(),
                    learning: self.studio.learning == Some(*t),
                    mode: s(b
                        .filter(|b| t.switch() && !b.source.program)
                        .map_or("", |b| if b.follow { "Follow" } else { "Press" })),
                }
            })
            .collect();
        self.studio.listed = targets.into_iter().map(|t| t.1).collect();
        midi.set_rows(Rc::new(VecModel::from(rows)).into());
        let ports = self.studio.controllers.as_ref().map(|c| c.ports.join(", "));
        midi.set_status(s(match ports.as_deref() {
            None => "Controllers are listened to in PC mode.".into(),
            Some("") => "No MIDI controller found. Plug one in: it is picked up by itself.".into(),
            Some(p) => format!("Listening to {p}"),
        }));
    }

    fn save_midi(&mut self) {
        if let Err(e) = self.studio.map.save(self.lib.root()) {
            self.toast(format!("midi.conf: {e}"), true);
        }
        self.show_midi();
    }

    fn midi_row(&mut self, id: i32, op: &str) {
        let Some(&t) = self.studio.listed.get(id as usize) else {
            return;
        };
        match op {
            "learn" => {
                self.studio.learning = (self.studio.learning != Some(t)).then_some(t);
                return self.show_midi();
            }
            "remove" => self.studio.map.remove(t),
            _ => self.studio.map.toggle_follow(t),
        }
        self.save_midi();
    }

    /// One message of a controller. Returns a preset step for the caller to make once the app
    /// is free again (it goes through the UI callback).
    pub(super) fn midi_message(&mut self, source: Source, value: u8) -> Option<i32> {
        if self.hw {
            return None;
        }
        if let Some(t) = self.studio.learning {
            // the release of a switch teaches nothing
            if value > 0 {
                self.studio.map.bind(source, t);
                self.studio.learning = None;
                self.save_midi();
            }
            return None;
        }
        let (target, what) = self.studio.map.receive(source, value)?;
        // `now`: the state a switch is in; returns the one it should go to
        let want = |now: bool| match what {
            Do::Switch(on) => on,
            _ => !now,
        };
        match target {
            Target::PresetNext => return Some(1),
            Target::PresetPrev => return Some(-1),
            Target::Tap => self.tap(),
            Target::Bypass(fx) if self.sel.is_some() => {
                let on = match what {
                    Do::Switch(on) => Some(on),
                    _ => None,
                };
                self.bypass_part(fx, on);
            }
            Target::RackOn(i) => {
                if let Some(b) = self.rack.rig.blocks.get(i as usize) {
                    if want(b.enabled) != b.enabled {
                        self.rack_action("bypass", i as i32, 0);
                    }
                }
            }
            Target::RackValue(i, k) => {
                let block = self.rack.rig.blocks.get(i as usize);
                if let (Some(b), Do::Value(v)) = (block, what) {
                    let c = b.kind.controls(b.model)[k as usize];
                    let x = c.min + (v as i32 * (c.max - c.min) + 63) / 127;
                    let op = ["a", "b", "c"][k as usize];
                    self.rack_action(op, i as i32, x);
                }
            }
            Target::PcFx(c) => {
                let c = c as usize;
                let now = crate::pcfx::is_on(&self.dsp, c);
                if want(now) != now {
                    if crate::pcfx::toggle(&self.dsp, c) {
                        crate::pcfx::save(self.lib.root(), &self.dsp);
                    }
                    if self.ui().get_page() == 5 {
                        self.show_pcfx();
                    }
                }
            }
            Target::Level(c) => {
                if let Do::Value(v) = what {
                    let pos = (v as i32 * 100 + 63) / 127;
                    self.practice(|p| p.mix[c as usize] = pos);
                }
            }
            Target::Play => self.recorder_space(),
            Target::Record => {
                let on =
                    (self.studio.studio.as_ref()).is_some_and(|x| x.wanted() == Transport::Record);
                self.recorder_transport(if on {
                    Transport::Play
                } else {
                    Transport::Record
                });
            }
            Target::Rewind => self.recorder_rewind(),
            Target::LoopCycle => self.loop_action(0),
            Target::LoopStop => self.loop_action(1),
            Target::Drums => {
                let now = self.dsp.on(P::DrumOn);
                let on = want(now);
                self.dsp.set(P::DrumOn, on as i32 as f32);
                self.ui().set_drum_on(on);
            }
            Target::Bypass(_) => {}
        }
        None
    }
}

/// Take what the MIDI threads left, on the UI thread. A swept pedal only counts where it is now.
fn drain() {
    let mut batch = match INBOX.lock() {
        Ok(mut q) => std::mem::take(&mut *q),
        Err(_) => return,
    };
    // of consecutive values of one controller above or below the middle, the last one
    batch.dedup_by(|new, old| {
        let same = new.0 == old.0 && !new.0.program && (new.1 >= 64) == (old.1 >= 64);
        if same {
            old.1 = new.1;
        }
        same
    });
    for (source, value) in batch {
        let mut step = None;
        with_app(|a| step = a.midi_message(source, value).map(|d| (d, a.ui())));
        if let Some((d, ui)) = step {
            ui.invoke_tone_step(d);
        }
    }
}

/// A controller message as if a port had delivered it (UI tests).
#[cfg(test)]
pub(crate) fn midi_in(m: &[u8]) {
    INBOX.lock().unwrap().extend(Source::parse(m));
    drain();
}

pub(super) fn wire(ui: &MainWindow) {
    let rec = ui.global::<Rec>();
    rec.on_set_transport(|t| {
        with_app(|a| {
            a.recorder_transport(match t {
                1 => Transport::Play,
                2 => Transport::Record,
                _ => Transport::Stop,
            })
        })
    });
    rec.on_set_speed(|v| with_app(|a| a.with_studio(|x| x.speed.set(speed_of(v)))));
    rec.on_set_pitch(|v| with_app(|a| a.with_studio(|x| x.pitch.set(v.clamp(-12, 12) as f32))));
    rec.on_set_looped(|on| with_app(|a| a.with_studio(|x| x.looped.store(on, Relaxed))));
    rec.on_mark(|what| with_app(|a| a.recorder_mark(what)));
    rec.on_seek(|v| {
        with_app(|a| {
            a.with_studio(|x| {
                let ruler = x.length().max(x.position()).max(30 * x.fs as usize) as f32;
                x.seek((v.clamp(0.0, 1.0) * ruler) as usize);
            })
        })
    });
    rec.on_import(|t, path| with_app(|a| a.recorder_import(t, &path)));
    rec.on_rewind(|| with_app(|a| a.recorder_rewind()));
    rec.on_set_overdub(|on| with_app(|a| a.with_studio(|x| x.overdub.store(on, Relaxed))));
    rec.on_export(|| with_app(|a| a.recorder_export()));
    rec.on_clear(|t| with_app(|a| a.recorder_clear(t)));
    rec.on_set_level(|t, v| {
        with_app(|a| a.with_studio(|x| x.tracks[t as usize % TRACKS].level.set(gain_of(v))))
    });
    rec.on_set_pan(|t, v| {
        with_app(|a| {
            // the middle is easy to hit again
            let v = if v.abs() < 0.04 { 0.0 } else { v };
            a.with_studio(|x| x.tracks[t as usize % TRACKS].pan.set(v))
        })
    });
    rec.on_toggle(|t, what| {
        with_app(|a| {
            a.with_studio(|x| {
                let i = t as usize % TRACKS;
                let tr = &x.tracks[i];
                match what.as_str() {
                    "arm" => {
                        tr.arm.fetch_xor(true, Relaxed);
                        // a track armed during a take needs its memory now
                        if tr.arm.load(Relaxed) && x.wanted() == Transport::Record {
                            x.allocate(i);
                        }
                    }
                    "mute" => {
                        tr.mute.fetch_xor(true, Relaxed);
                    }
                    "solo" => {
                        tr.solo.fetch_xor(true, Relaxed);
                    }
                    _ => {
                        x.set_reamp((x.reamp() != Some(i)).then_some(i));
                    }
                }
            })
        })
    });
    let midi = ui.global::<Midi>();
    midi.on_learn(|id| with_app(|a| a.midi_row(id, "learn")));
    midi.on_remove(|id| with_app(|a| a.midi_row(id, "remove")));
    midi.on_mode(|id| with_app(|a| a.midi_row(id, "mode")));
    midi.on_rescan(|| with_app(|a| a.midi_ports()));
}

#[cfg(test)]
mod transport_tests {
    use super::*;

    #[test]
    fn bars_beats_and_speed() {
        // 120 a minute: a quarter is half a second
        assert_eq!(bars(0, 48_000, 120.0, 0), "001.1.1");
        assert_eq!(bars(48_000 * 2, 48_000, 120.0, 0), "002.1.1");
        assert_eq!(bars(48_000 * 2, 48_000, 120.0, 1), "002.2.1");
        assert_eq!(bars(36_000, 48_000, 120.0, 0), "001.2.3");
        // an eighth of 6/8 is a quarter of a second
        assert_eq!(bars(48_000, 48_000, 120.0, 2), "001.5.1");
        assert_eq!([0.0, 0.5, 0.51, 1.0].map(speed_of), [0.5, 1.0, 1.0, 2.0]);
    }
}
