//! What the plugin makes of a preset and of the app's global settings, heard through its own
//! engine side. Each test has a library of its own in a temp dir.

use crate::engine::{Control, Core, CHUNK};
use crate::panel::Panel;
use haze_dsp::P;
use katana_core::chain::Node;
use katana_core::patch::Patch;
use katana_core::Model;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

const FS: f64 = 48_000.0;

struct Lib(PathBuf);

impl Lib {
    fn new(name: &str) -> Lib {
        let dir = std::env::temp_dir().join(format!("haze-plugin-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for sub in ["irs", "nam", "tones"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        Lib(dir)
    }

    fn write(&self, path: &str, data: impl AsRef<[u8]>) {
        std::fs::write(self.0.join(path), data).unwrap();
    }

    /// A short decaying burst as a 16 bit mono wav.
    fn ir(&self, name: &str, period: usize) {
        let samples: Vec<i16> = (0..512)
            .map(|i| {
                let x = if i % period < period / 2 { 1.0 } else { -0.4 };
                (x * 20_000.0 * (-(i as f64) / 60.0).exp()) as i16
            })
            .collect();
        let data: Vec<u8> = samples.iter().flat_map(|x| x.to_le_bytes()).collect();
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + data.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend([1u16, 1].map(u16::to_le_bytes).concat());
        wav.extend(48_000u32.to_le_bytes());
        wav.extend(96_000u32.to_le_bytes());
        wav.extend([2u16, 16].map(u16::to_le_bytes).concat());
        wav.extend(b"data");
        wav.extend((data.len() as u32).to_le_bytes());
        wav.extend(data);
        self.write(&format!("irs/{name}"), wav);
    }

    fn capture(&self, name: &str) {
        self.write(&format!("nam/{name}"), haze_dsp::nam::synth_wavenet(4, 7));
    }

    fn control(&self) -> (Core, Control) {
        let core = Core::at(self.0.clone());
        let control = Control::new(&core);
        (core, control)
    }

    /// The preset (or none) restored into a new instance and played for a second and a half.
    fn play(&self, tone: Option<&Value>) -> Heard {
        let (core, mut control) = self.control();
        if let Some(t) = tone {
            let bytes = serde_json::to_vec(t).unwrap();
            control.restore(&core, &bytes).unwrap();
        }
        play(&core, &mut control)
    }
}

impl Drop for Lib {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(PartialEq)]
struct Heard {
    left: Vec<f32>,
    right: Vec<f32>,
    latency: u32,
    nam: bool,
    cab_ir: f32,
}

fn play(core: &Core, control: &mut Control) -> Heard {
    let mut dsp = control.activate(core, FS).unwrap();
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let mut n = 0usize;
    while n < (FS * 1.5) as usize {
        for x in dsp.input(0, CHUNK) {
            let t = n as f64 / FS;
            *x = (0.3 * (-(t % 0.25) * 8.0).exp() * (t * 196.0 * std::f64::consts::TAU).sin())
                as f32;
            n += 1;
        }
        let (l, r) = dsp.run(CHUNK, 1, core.bypass.load(Ordering::Relaxed));
        left.extend_from_slice(l);
        right.extend_from_slice(r);
    }
    assert!(left.iter().chain(&right).all(|x| x.is_finite()));
    assert!(left.iter().any(|x| x.abs() > 0.001), "silent");
    drop(dsp);
    control.deactivate();
    Heard {
        left,
        right,
        latency: control.latency,
        nam: core.params.on(P::NamOn),
        cab_ir: core.params.get(P::CabIr),
    }
}

fn hex(patch: &Patch) -> Value {
    let blocks = patch.iter_blocks().map(|(k, b)| {
        let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
        (k.to_string(), Value::from(hex))
    });
    Value::Object(blocks.collect())
}

fn tone(patch: &Patch, studio: Value) -> Value {
    json!({"name": "t", "model": Model::Mk2, "blocks": hex(patch), "studio": studio})
}

fn order(main: Value, extra: Value) -> Value {
    let mut o = json!({"pre": [], "a1": [], "loop": [], "a2": [], "b1": [], "b2": [], "main": []});
    o["main"] = main;
    for (k, v) in extra.as_object().unwrap() {
        o[k.as_str()] = v.clone();
    }
    o
}

fn plain() -> Patch {
    Patch::new(Model::Mk2)
}

#[test]
fn a_second_copy_of_a_block_is_heard() {
    let lib = Lib::new("twins");
    let patch = plain();
    let mut wet = patch.clone();
    let sw = Panel::for_model(Model::Mk2).node(Node::Delay).sw.unwrap();
    wet.set(sw, 1);
    let order = order(json!(["delay", 2]), json!({}));
    let without = tone(&patch, json!({"version": 2, "blocks": [], "order": order}));
    let with = tone(
        &patch,
        json!({"version": 2, "blocks": [], "order": order,
               "twins": [{"id": 2, "of": "delay", "blocks": hex(&wet)}]}),
    );
    // without the copy the order names a block that is not there: give it a plain one
    let without = {
        let mut t = without;
        t["studio"]["order"]["main"] = json!(["delay"]);
        t
    };
    assert!(lib.play(Some(&with)) != lib.play(Some(&without)));
}

#[test]
fn split_paths_and_their_mixer_reach_the_output() {
    let lib = Lib::new("split");
    let doc = |a_pan: i32, b_pan: i32| {
        let split = json!({"at": "main",
            "mix": {"a_level": -6, "b_level": -6, "a_pan": a_pan, "b_pan": b_pan}});
        let order = order(json!([]), json!({"split": split, "path_a": [1]}));
        tone(
            &plain(),
            json!({"version": 2, "order": order,
                   "blocks": [{"id": 1, "kind": "delay", "model": 0, "enabled": true,
                               "values": [120, 40, 100]}]}),
        )
    };
    let centre = lib.play(Some(&doc(0, 0)));
    assert!(centre.left == centre.right);
    let wide = lib.play(Some(&doc(-100, 100)));
    assert!(
        wide.left != wide.right,
        "the echo of path A should lean left"
    );
}

#[test]
fn mics_of_a_preset_change_the_sound() {
    let lib = Lib::new("mics");
    lib.ir("b.wav", 24);
    let usual = tone(&plain(), json!({"version": 2, "blocks": []}));
    let usual = lib.play(Some(&usual));
    let moved = tone(
        &plain(),
        json!({"version": 2, "blocks": [], "mics": {"a": {"pos": 90, "dist": 20}}}),
    );
    let moved = lib.play(Some(&moved));
    assert!(moved != usual);
    let two = tone(
        &plain(),
        json!({"version": 2, "blocks": [], "mics": {"a": {"pos": 90, "dist": 20}},
               "cab": {"ir": "b.wav",
                       "mix": {"a": 0, "b": 0, "invert": false, "delay": 0, "hp": 0, "lp": 20000}}}),
    );
    assert!(lib.play(Some(&two)) != moved);
}

#[test]
fn the_global_capture_and_ir_apply_unless_the_preset_pins_its_own() {
    let lib = Lib::new("global");
    lib.ir("global.wav", 16);
    lib.ir("pinned.wav", 50);
    lib.capture("amp.nam");
    let free = tone(&plain(), json!({"version": 2, "blocks": []}));
    let pinned = tone(
        &plain(),
        json!({"version": 2, "blocks": [], "ir": "pinned.wav"}),
    );
    let gone = tone(
        &plain(),
        json!({"version": 2, "blocks": [], "ir": "gone.wav"}),
    );

    let stock = lib.play(Some(&free));
    assert!(!stock.nam && stock.cab_ir != 3.0);

    lib.write("practice.conf", "ir=global.wav\nnam=amp.nam\n");
    let global = lib.play(Some(&free));
    assert!(global.nam && global.cab_ir == 3.0);
    assert!(global.left != stock.left);
    // with no preset at all
    let none = lib.play(None);
    assert!(none.nam && none.cab_ir == 3.0);

    let own = lib.play(Some(&pinned));
    assert!(own.nam && own.cab_ir == 3.0 && own.left != global.left);
    // a pinned file that is gone does not fall back to the global one, as in the app
    let missing = lib.play(Some(&gone));
    assert!(missing.cab_ir != 3.0);

    // a TONE3000 note that says the capture has its cabinet: no second one, no latency of it
    let limiter = haze_dsp::blocks::limiter_latency(48_000.0) as u32;
    assert_eq!(global.latency, haze_dsp::conv::B as u32 + limiter);
    lib.write(
        "nam/amp.t3k.json",
        r#"{"title":"x","creator":"y","gear":"full-rig"}"#,
    );
    let rig = lib.play(Some(&free));
    assert_eq!(rig.latency, limiter);
    assert!(rig.left != global.left);
}

#[test]
fn pc_effects_and_the_guitar_fader_come_from_the_apps_files() {
    let lib = Lib::new("pcfx");
    let free = tone(&plain(), json!({"version": 2, "blocks": []}));
    let dry = lib.play(Some(&free));
    lib.write("pcfx.conf", "PcLofiOn=1\nPcLofiBits=4\nMute=1\n");
    assert!(lib.play(Some(&free)) != dry);
    let (core, _) = lib.control();
    assert!(core.params.on(P::PcLofiOn));
    assert!(!core.params.on(P::Mute), "not a PC effect");

    lib.write("pcfx.conf", "");
    lib.write("practice.conf", "bpm=133\nmix=35,71,71\n");
    let (core, _) = lib.control();
    assert_eq!(core.params.get(P::Bpm), 133.0);
    assert!(core.params.get(P::GuitarLevel) < 0.3);
    let quiet = lib.play(Some(&free));
    let peak = |h: &Heard| h.left.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    assert!(peak(&quiet) < peak(&dry) * 0.6);
}

#[test]
fn a_project_keeps_its_sound_when_the_app_changes() {
    let lib = Lib::new("project");
    lib.ir("then.wav", 16);
    lib.ir("now.wav", 50);
    lib.capture("amp.nam");
    lib.write("pcfx.conf", "PcLofiOn=1\nPcLofiBits=5\n");
    lib.write("practice.conf", "ir=then.wav\nnam=amp.nam\nmix=50,71,71\n");
    lib.write("tuner.conf", "ref=432\n");
    let (core, mut control) = lib.control();
    let free = tone(&plain(), json!({"version": 2, "blocks": [], "voicing": 7}));
    let bytes = serde_json::to_vec(&free).unwrap();
    control.restore(&core, &bytes).unwrap();
    assert_eq!(core.params.get(P::AmpVoicing), 7.0, "PC amp of the preset");
    let project = control.save(&core).unwrap();
    let before = play(&core, &mut control);

    lib.write("pcfx.conf", "");
    lib.write("practice.conf", "ir=now.wav\n");
    lib.write("tuner.conf", "ref=440\n");
    let (core, mut control) = lib.control();
    assert!(play(&core, &mut control) != before);
    control.restore(&core, &project).unwrap();
    assert!(play(&core, &mut control) == before);
    // saved again it is the same project
    assert_eq!(control.save(&core).unwrap(), project);

    // a state from before these were kept follows the app
    let mut old: Value = serde_json::from_slice(&project).unwrap();
    for k in ["pc", "global", "reference", "bypass"] {
        old.as_object_mut().unwrap().remove(k);
    }
    let (core, mut control) = lib.control();
    let old = serde_json::to_vec(&old).unwrap();
    control.restore(&core, &old).unwrap();
    assert!(!core.params.on(P::PcLofiOn) && !core.params.on(P::NamOn));

    // a name that leads out of the library is not followed
    let mut bad: Value = serde_json::from_slice(&project).unwrap();
    bad["global"] = json!([null, "../irs/now.wav"]);
    let bad = serde_json::to_vec(&bad).unwrap();
    control.restore(&core, &bad).unwrap();
    assert!(core.params.get(P::CabIr) != 3.0);
}

#[test]
fn bypass_is_the_input_and_nothing_else() {
    let lib = Lib::new("bypass");
    let (core, mut control) = lib.control();
    core.bypass.store(true, Ordering::Relaxed);
    let project = control.save(&core).unwrap();
    let (core, mut control) = lib.control();
    control.restore(&core, &project).unwrap();
    assert!(core.bypass.load(Ordering::Relaxed), "kept by the project");

    let mut dsp = control.activate(&core, FS).unwrap();
    let late = control.latency as usize;
    assert!(late > 0);
    let x = |c: usize, i: usize| ((i * (3 + c)) as f32 * 0.01).sin() * 0.3;
    let mut out: [Vec<f32>; 2] = Default::default();
    // blocks that do not divide the delay
    for block in 0..40 {
        for c in 0..2 {
            let input = dsp.input(c, 333);
            for (i, s) in input.iter_mut().enumerate() {
                *s = x(c, block * 333 + i);
            }
        }
        // off for a while in the middle
        let (l, r) = dsp.run(333, 2, !(10..20).contains(&block));
        out[0].extend_from_slice(l);
        out[1].extend_from_slice(r);
    }
    let same =
        |from: usize, to: usize| (from..to).all(|i| (0..2).all(|c| out[c][i] == x(c, i - late)));
    assert!(same(late, 3330), "stereo input, sample for sample");
    assert!(!same(5000, 6000), "the engine plays in between");
    // 10 ms of fade behind the switch
    assert!(same(20 * 333 + 481, out[0].len()));
    let jump = |v: &[f32]| v.windows(2).fold(0f32, |m, w| m.max((w[1] - w[0]).abs()));
    let steady = jump(&out[0][3600..6400]).max(jump(&out[0][..3300]));
    assert!(jump(&out[0][3300..3900]) < steady * 2.0 + 0.02, "no click");
}

#[test]
fn the_library_is_only_read() {
    let lib = Lib::new("readonly");
    lib.write("practice.conf", "bpm=90\n");
    let list = |d: &Path| {
        let mut v: Vec<_> = std::fs::read_dir(d)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        v.sort();
        v
    };
    let before = list(&lib.0);
    lib.play(None);
    assert_eq!(list(&lib.0), before);
}

#[test]
fn the_pitch_effects_hear_the_note() {
    let lib = Lib::new("pitch");
    lib.write("pcfx.conf", "PcHarmOn=1\n");
    let (core, mut control) = lib.control();
    let mut dsp = control.activate(&core, FS).unwrap();
    let mut n = 0usize;
    let start = std::time::Instant::now();
    // at the pace of the interface, as the tuner's thread expects
    while core.params.get(P::PitchMidi) < 0.0 && start.elapsed().as_secs() < 10 {
        for x in dsp.input(0, CHUNK) {
            *x = (0.2 * (n as f64 / FS * 196.0 * std::f64::consts::TAU).sin()) as f32;
            n += 1;
        }
        dsp.run(CHUNK, 1, core.bypass.load(Ordering::Relaxed));
        std::thread::sleep(std::time::Duration::from_secs_f64(CHUNK as f64 / FS));
    }
    let midi = core.params.get(P::PitchMidi);
    assert!((midi - 55.0).abs() < 0.3, "G3 heard as {midi}");
}
