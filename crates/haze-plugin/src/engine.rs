//! What CLAP and VST3 share: the parameters, the loaded preset, the engine and its state file.
//! Only the wrappers know which plugin API the host speaks.
//!
//! [`Core`] is safe from any thread, [`Control`] belongs to the host's main thread and [`Dsp`]
//! to the audio thread.

use crate::params::{Def, BYPASS_ID, PRESET_ID, TABLE};
use crate::preset::{self, Global, Sound, Tone};
use haze_dsp::chain::ChainHandles;
use haze_dsp::{Chain, Cmd, Meters, Params, Tuner, P};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Longest stretch handed to the engine at once; longer host blocks are split.
pub const CHUNK: usize = 1024;
pub const NONE: u32 = u32::MAX;
/// Latency announced before the engine first runs: the cabinet convolver's block and the
/// limiter's look-ahead at 48 kHz.
pub fn first_latency() -> u32 {
    (haze_dsp::conv::B + haze_dsp::blocks::limiter_latency(48_000.0)) as u32
}

pub struct Core {
    pub params: Arc<Params>,
    root: PathBuf,
    /// library tones as they were when the plugin was created
    pub tones: Vec<(String, PathBuf)>,
    /// preset picked on the audio thread, to be loaded on the main one
    pub wanted: AtomicU32,
    /// value of the preset parameter: 0 = none, else index into `tones` + 1
    pub shown: AtomicU32,
    /// the host's bypass: the input goes through untouched, as late as the engine is
    pub bypass: AtomicBool,
}

impl Core {
    pub fn new() -> Self {
        Self::at(preset::library_root())
    }

    /// The instance over the library at `root`.
    pub fn at(root: PathBuf) -> Self {
        let params = Arc::new(Params::default());
        preset::settings(&root, &params);
        Core {
            params,
            tones: preset::library_tones(&root),
            root,
            wanted: AtomicU32::new(NONE),
            shown: AtomicU32::new(0),
            bypass: AtomicBool::new(false),
        }
    }

    /// A parameter change from the host, on either thread. No allocation.
    pub fn set(&self, id: u32, value: f64) {
        if id == BYPASS_ID {
            self.bypass.store(value >= 0.5, Ordering::Relaxed);
        } else if let Some(d) = TABLE.get(id as usize) {
            self.params.set(d.p, d.clamp(value));
        }
    }

    /// Parameters the host sees: the table, the library preset when there are presets, bypass.
    pub fn count(&self) -> u32 {
        TABLE.len() as u32 + u32::from(!self.tones.is_empty()) + 1
    }

    /// Id of the parameter at `index` of the host's list.
    pub fn id_at(&self, index: u32) -> Option<u32> {
        let extra = index.checked_sub(TABLE.len() as u32);
        match extra {
            None => Some(index),
            Some(0) if !self.tones.is_empty() => Some(PRESET_ID),
            Some(_) => (index + 1 == self.count()).then_some(BYPASS_ID),
        }
    }

    /// Value of a parameter in its own units.
    pub fn get(&self, id: u32) -> Option<f64> {
        Some(match id {
            PRESET_ID => self.shown.load(Ordering::Relaxed) as f64,
            BYPASS_ID => f64::from(self.bypass.load(Ordering::Relaxed)),
            _ => self.params.get(TABLE.get(id as usize)?.p) as f64,
        })
    }

    pub fn preset_index(&self, value: f64) -> u32 {
        (value.round().max(0.0) as u32).min(self.tones.len() as u32)
    }

    pub fn preset_name(&self, value: f64) -> &str {
        let i = self.preset_index(value) as usize;
        i.checked_sub(1).map_or("-", |i| self.tones[i].0.as_str())
    }

    pub fn preset_named(&self, name: &str) -> Option<f64> {
        let i = self.tones.iter().position(|(n, _)| n == name);
        i.map(|i| (i + 1) as f64)
    }

    /// The tempo of the host, for the synced effects. No allocation.
    pub fn tempo(&self, bpm: f64) {
        if bpm.is_finite() && bpm > 0.0 {
            self.params.set(P::Bpm, bpm.clamp(20.0, 400.0) as f32);
        }
    }

    /// Value of an engine parameter at start.
    pub fn default_of(d: &Def) -> f64 {
        Params::default().get(d.p) as f64
    }
}

#[derive(Default)]
struct EngineSide {
    handles: Option<ChainHandles>,
    fs: f32,
    /// waiting for room in the command ring
    queue: VecDeque<Cmd>,
    routed: bool,
    shaped: bool,
}

/// What the project file holds. A library tone file is accepted in its place.
#[derive(Serialize, Deserialize)]
struct State {
    haze_plugin: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    preset: Option<Tone>,
    /// engine parameter name → value: the preset as the user has turned it since
    params: BTreeMap<String, f32>,
    // what follows used to be read from the app's settings each time a project was opened, so
    // the app could change how an old project sounds; missing in states from before
    /// PC effects and the guitar fader
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pc: Option<BTreeMap<String, f32>>,
    /// capture and cabinet IR for presets that pin none, by file name in the library
    #[serde(default, skip_serializing_if = "Option::is_none")]
    global: Option<Global>,
    /// concert pitch, Hz
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reference: Option<f32>,
    #[serde(default)]
    bypass: bool,
}

fn warn(warnings: &[String]) {
    for w in warnings {
        eprintln!("haze: {w}");
    }
}

/// The main thread's side of one instance.
pub struct Control {
    engine: EngineSide,
    /// the loaded preset, saved with the project
    tone: Option<Tone>,
    sound: Sound,
    global: Global,
    reference: f32,
    /// what the plugin reports to the host
    pub latency: u32,
}

impl Control {
    pub fn new(core: &Core) -> Self {
        let global = preset::global_assets(&core.root);
        Control {
            engine: EngineSide::default(),
            tone: None,
            sound: preset::global_sound(&core.root, &core.params, &global),
            global,
            reference: preset::reference(&core.root),
            latency: first_latency(),
        }
    }

    /// Drop what the engine handed back and feed it what is waiting.
    pub fn flush(&mut self) {
        let e = &mut self.engine;
        let Some(h) = e.handles.as_mut() else {
            return;
        };
        while h.trash.pop().is_ok() {}
        while h.cmds.slots() > 0 {
            let Some(c) = e.queue.pop_front() else { break };
            let _ = h.cmds.push(c);
        }
    }

    /// Build the sound for the running engine, if there is one. True when the latency moved:
    /// the host has to restart the plugin, and the next activate announces it.
    fn send_sound(&mut self, core: &Core) -> bool {
        let e = &mut self.engine;
        if e.handles.is_none() {
            return false;
        }
        let built = preset::build(
            &self.sound,
            e.fs,
            &core.params,
            &mut e.routed,
            &mut e.shaped,
        );
        warn(&built.warnings);
        // a newer preset replaces whatever did not fit yet
        e.queue = built.cmds.into();
        self.flush();
        built.latency != self.latency
    }

    fn load(&mut self, core: &Core, tone: Tone) -> Result<bool, String> {
        let sound = preset::apply(&tone, &core.params, &core.root, &self.global)?;
        warn(&sound.warnings);
        let index = core.tones.iter().position(|(n, _)| *n == tone.name);
        core.shown
            .store(index.map_or(0, |i| i as u32 + 1), Ordering::Relaxed);
        self.sound = sound;
        self.tone = Some(tone);
        Ok(self.send_sound(core))
    }

    /// The host picked another value of the preset parameter. `Some` when values moved, holding
    /// whether the latency did too.
    pub fn pick(&mut self, core: &Core, index: u32) -> Option<bool> {
        // hosts repeat values when they restore automation: keep the user's edits
        if index == 0 || index == core.shown.load(Ordering::Relaxed) {
            return None;
        }
        let (_, path) = core.tones.get(index as usize - 1)?;
        match preset::read_tone(path).and_then(|t| self.load(core, t)) {
            Ok(restart) => {
                // two tones may share a name: show the one that was picked
                core.shown.store(index, Ordering::Relaxed);
                Some(restart)
            }
            Err(e) => {
                warn(&[format!("{}: {e}", path.display())]);
                None
            }
        }
    }

    /// A preset the audio thread asked for, and the engine's queue.
    pub fn service(&mut self, core: &Core) -> Option<bool> {
        let index = core.wanted.swap(NONE, Ordering::Relaxed);
        let picked = (index != NONE).then(|| self.pick(core, index)).flatten();
        self.flush();
        picked
    }

    pub fn save(&mut self, core: &Core) -> Result<Vec<u8>, serde_json::Error> {
        self.flush();
        let value = |p: P| (format!("{p:?}"), core.params.get(p));
        serde_json::to_vec(&State {
            haze_plugin: 1,
            preset: self.tone.clone(),
            params: TABLE.iter().map(|d| value(d.p)).collect(),
            pc: Some(preset::kept().map(value).collect()),
            global: Some(self.global.clone()),
            reference: Some(self.reference),
            bypass: core.bypass.load(Ordering::Relaxed),
        })
    }

    /// Returns whether the latency moved.
    pub fn restore(&mut self, core: &Core, bytes: &[u8]) -> Result<bool, &'static str> {
        // a preset the audio thread still waits for is older than this state
        core.wanted.store(NONE, Ordering::Relaxed);
        let json: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| "bad state")?;
        if json.get("haze_plugin").is_none() {
            let tone: Tone = serde_json::from_value(json).map_err(|_| "bad state")?;
            return self.load(core, tone).map_err(|_| "bad preset");
        }
        let state: State = serde_json::from_value(json).map_err(|_| "bad state")?;
        if state.haze_plugin != 1 {
            return Err("state from a newer Haze");
        }
        if let Some(global) = state.global {
            // names only: a project from elsewhere must not reach outside the library
            let inside = |n: &String| {
                let mut parts = std::path::Path::new(n).components();
                parts.all(|c| matches!(c, std::path::Component::Normal(_)))
            };
            self.global = global.map(|n| n.filter(inside));
        }
        if let Some(a4) = state.reference.filter(|x| (430.0..=450.0).contains(x)) {
            self.reference = a4;
        }
        core.bypass.store(state.bypass, Ordering::Relaxed);
        let restart = match state.preset {
            Some(tone) => self.load(core, tone).map_err(|_| "bad preset")?,
            None => {
                // takes the previous preset's blocks and files out
                self.sound = preset::global_sound(&core.root, &core.params, &self.global);
                warn(&self.sound.warnings);
                self.tone = None;
                core.shown.store(0, Ordering::Relaxed);
                self.send_sound(core)
            }
        };
        // which of the two files the library really has
        let (nam, stock) = (core.params.on(P::NamOn), core.params.get(P::CabIr));
        for d in TABLE {
            if let Some(v) = state.params.get(&format!("{:?}", d.p)) {
                core.params.set(d.p, d.clamp(*v as f64));
            }
        }
        if let Some(pc) = state.pc {
            for p in preset::kept() {
                let value = pc.get(&format!("{p:?}")).copied();
                if let Some(v) = value.filter(|v| v.is_finite()) {
                    core.params.set(p, v);
                }
            }
        }
        // a switch the project saved does not point at a file that is gone
        if !nam {
            core.params.set(P::NamOn, 0.0);
        }
        if stock != 3.0 && core.params.get(P::CabIr) == 3.0 {
            core.params.set(P::CabIr, stock);
        }
        Ok(restart)
    }

    /// A new engine at `fs`. `self.latency` holds what it really adds.
    pub fn activate(&mut self, core: &Core, fs: f64) -> Result<Dsp, &'static str> {
        let fs = fs as f32;
        if !(8_000.0..=768_000.0).contains(&fs) {
            return Err("unsupported sample rate");
        }
        let (tx, rx) = rtrb::RingBuffer::new(fs as usize / 2);
        let (chain, handles) = Chain::new(
            fs,
            core.params.clone(),
            Arc::new(Meters::default()),
            Some(tx),
        );
        let pitch = PitchThread::start(rx, fs, self.reference, core.params.clone());
        let (mut routed, mut shaped) = (false, false);
        // the preset's values are in already, and the user may have turned them since
        let built = preset::build(&self.sound, fs, &core.params, &mut routed, &mut shaped);
        warn(&built.warnings);
        self.latency = built.latency;
        self.engine = EngineSide {
            handles: Some(handles),
            fs,
            queue: built.cmds.into(),
            routed,
            shaped,
        };
        self.flush();
        Ok(Dsp {
            chain,
            input: [vec![0.0; CHUNK], vec![0.0; CHUNK]],
            mono: vec![0.0; CHUNK],
            left: vec![0.0; CHUNK],
            right: vec![0.0; CHUNK],
            dry: Dry::new(
                self.latency as usize,
                fs,
                core.bypass.load(Ordering::Relaxed),
            ),
            _pitch: pitch,
        })
    }

    pub fn deactivate(&mut self) {
        self.engine = EngineSide::default();
    }
}

/// The tuner of the pitch-aware effects. As in the app it runs beside the audio thread, 15 times
/// a second; a render faster than realtime hears it late.
struct PitchThread(Option<JoinHandle<()>>);

impl PitchThread {
    fn start(mut rx: rtrb::Consumer<f32>, fs: f32, a4: f32, params: Arc<Params>) -> Self {
        let run = move || {
            let mut tuner = Tuner::new(fs);
            tuner.set_reference(a4);
            let mut last = Instant::now();
            // the engine owns the other end: gone with it
            while !rx.is_abandoned() {
                while let Ok(x) = rx.pop() {
                    tuner.push(x);
                }
                if last.elapsed() >= Duration::from_millis(66) {
                    last = Instant::now();
                    let pitched = params.on(P::PcHarmOn)
                        || (0..haze_dsp::params::FX_SLOTS)
                            .any(|s| params.get_i(Params::fx(s, haze_dsp::EqKey::On)) >= 0.5);
                    let midi = pitched.then(|| tuner.estimate()).flatten();
                    params.set(P::PitchMidi, midi.map_or(-1.0, |p| p.midi_f));
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let thread = std::thread::Builder::new().name("haze-pitch".into());
        PitchThread(thread.spawn(run).ok())
    }
}

impl Drop for PitchThread {
    fn drop(&mut self) {
        if let Some(t) = self.0.take() {
            let _ = t.join();
        }
    }
}

/// What bypass plays: the input, as late as the host was told the plugin is, so that switching
/// does not move the track in time.
struct Dry {
    ring: Vec<[f32; 2]>,
    at: usize,
    /// share of it in the output, and its step per sample
    mix: f32,
    step: f32,
}

impl Dry {
    fn new(latency: usize, fs: f32, on: bool) -> Self {
        Dry {
            ring: vec![[0.0; 2]; latency + 1],
            at: 0,
            mix: if on { 1.0 } else { 0.0 },
            step: 1.0 / (0.01 * fs),
        }
    }

    /// One frame in, the one from `latency` frames ago out.
    #[inline]
    fn delay(&mut self, x: [f32; 2]) -> [f32; 2] {
        self.ring[self.at] = x;
        self.at = (self.at + 1) % self.ring.len();
        self.ring[self.at]
    }
}

/// The audio thread's side. No allocation, lock or file access once built.
pub struct Dsp {
    // dropped before the thread, which waits for this end of the ring to go
    chain: Chain,
    input: [Vec<f32>; 2],
    mono: Vec<f32>,
    left: Vec<f32>,
    right: Vec<f32>,
    dry: Dry,
    _pitch: PitchThread,
}

impl Dsp {
    /// Channel `c` (0 or 1) of the next `n <= CHUNK` input frames, for the wrapper to fill.
    pub fn input(&mut self, c: usize, n: usize) -> &mut [f32] {
        &mut self.input[c][..n]
    }

    /// Left and right of the `n` frames written to [`Dsp::input`], of which the host gave
    /// `channels` (0 to 2). A guitar is mono: the engine hears the mean of a stereo track.
    pub fn run(&mut self, n: usize, channels: usize, bypass: bool) -> (&[f32], &[f32]) {
        for x in self.input.iter_mut().skip(channels) {
            x[..n].fill(0.0);
        }
        // a NaN from another plugin would stay in the delay lines for ever
        for x in self.input.iter_mut().flat_map(|x| &mut x[..n]) {
            if !x.is_finite() {
                *x = 0.0;
            }
        }
        let [a, b] = &self.input;
        let share = 1.0 / channels.max(1) as f32;
        for ((m, a), b) in self.mono[..n].iter_mut().zip(a).zip(b) {
            *m = (a + b) * share;
        }
        let (left, right) = (&mut self.left[..n], &mut self.right[..n]);
        // the engine plays on under a bypass: its delays are where they would be when it ends
        self.chain.process(&self.mono[..n], left, right);
        let dry = &mut self.dry;
        for i in 0..n {
            let x = [a[i], if channels == 1 { a[i] } else { b[i] }];
            let [l, r] = dry.delay(x);
            dry.mix = if bypass {
                (dry.mix + dry.step).min(1.0)
            } else {
                (dry.mix - dry.step).max(0.0)
            };
            if dry.mix > 0.0 {
                left[i] += (l - left[i]) * dry.mix;
                right[i] += (r - right[i]) * dry.mix;
            }
            // exactly the input, not nearly
            if dry.mix >= 1.0 {
                (left[i], right[i]) = (l, r);
            }
        }
        (left, right)
    }
}
