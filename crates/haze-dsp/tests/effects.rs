//! Every effect of the rack plays, is its own effect, and is as loud as its neighbours.

mod common;
use common::*;
use haze_dsp::filters::Biquad;
use haze_dsp::rack::{Block, Kind, Rack};
use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// The rack behind the amp runs this far above the guitar.
const BUS: f32 = 10.0;

fn all() -> Vec<(Kind, i32, &'static str)> {
    let of = |k: Kind| k.models().iter().map(move |m| (k, m.0, m.1));
    Kind::ALL.into_iter().flat_map(of).collect()
}

/// Runs `f` for every effect on a few threads.
fn each<T: Send>(f: impl Fn(Kind, i32, &str) -> T + Sync) -> Vec<T> {
    let list = all();
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(&(kind, model, name)) = list.get(i) else {
                    break;
                };
                let r = f(kind, model, name);
                done.lock().unwrap().push((i, r));
            });
        }
    });
    let mut all = done.into_inner().unwrap();
    all.sort_by_key(|(i, _)| *i);
    all.into_iter().map(|(_, r)| r).collect()
}

fn block(kind: Kind, model: i32) -> Block {
    let mut b = Block::new(1, kind);
    b.set_model(model);
    b
}

/// Knobs at these parts of their way.
fn turned(kind: Kind, model: i32, at: [f32; 3]) -> Block {
    let mut b = block(kind, model);
    for (i, c) in kind.controls(model).iter().enumerate() {
        b.values[i] = c.min + ((c.max - c.min) as f32 * at[i]) as i32;
    }
    b
}

fn play(b: Block, x: &[f32]) -> [Vec<f32>; 2] {
    let mut rack = Rack::prepare(FS, &[b]);
    let (mut l, mut r) = (Vec::with_capacity(x.len()), Vec::with_capacity(x.len()));
    for s in x {
        let y = rack.tick(s * BUS, s * BUS);
        l.push(y.0 / BUS);
        r.push(y.1 / BUS);
    }
    [l, r]
}

/// Bands an octave wide from 80 Hz to 10 kHz over time, dB, in frames of 40 ms.
fn picture(y: &[f32]) -> Vec<f32> {
    let mut out = Vec::new();
    for i in 0..8 {
        let hz = 80.0 * 2f32.powi(i);
        let (mut a, mut b) = (Biquad::new(), Biquad::new());
        a.highpass(hz / 1.41, 0.707, FS);
        b.lowpass(hz * 1.41, 0.707, FS);
        let band: Vec<f32> = y.iter().map(|s| b.tick(a.tick(*s))).collect();
        out.extend(band.chunks(1920).map(|c| db(rms(c) + 1e-4) as f32));
    }
    out
}

/// What a listener could tell effects apart by: how the riff moves in time and tone on both
/// sides, the knobs where they start and where the effect works hard.
fn print(kind: Kind, model: i32, riff: &[f32]) -> Vec<f32> {
    let mut out = Vec::new();
    for b in [block(kind, model), turned(kind, model, [0.25, 0.75, 1.0])] {
        let sides = play(b, riff);
        let p = sides.map(|y| picture(&y));
        let mean = p.iter().flatten().sum::<f32>() / (2 * p[0].len()) as f32;
        out.extend(p.iter().flatten().map(|v| v - mean));
    }
    out
}

#[test]
fn no_two_effects_sound_the_same() {
    let riff = haze_dsp::di::builtin_riff(FS);
    let prints = each(|k, m, _| print(k, m, &riff[..115_200]));
    let names = all();
    let mut close = Vec::new();
    for i in 0..prints.len() {
        for k in 0..i {
            // the KATANA's own types are as close as they are there
            if names[i].1 < 100 && names[k].1 < 100 {
                continue;
            }
            let d = prints[i]
                .iter()
                .zip(&prints[k])
                .map(|(a, b)| (a - b).powi(2));
            let d = (d.sum::<f32>() / prints[i].len() as f32).sqrt();
            close.push((d, names[k].2, names[i].2));
        }
    }
    close.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (d, a, b) in close.iter().take(12) {
        println!("{d:.2} {a} / {b}");
    }
    assert!(close[0].0 > 0.5, "{:.2?}", close[0]);
}

#[test]
fn every_effect_is_finite_clean_of_dc_and_near_the_common_level() {
    let riff = haze_dsp::di::builtin_riff(FS);
    let riff = &riff[..96000];
    let dry = db(rms(riff));
    let mut hush = riff[..24000].to_vec();
    hush.resize(24000 + 14 * 48000, 0.0);
    each(|kind, model, name| {
        let [l, r] = play(block(kind, model), riff);
        let level = pdb((rms(&l).powi(2) + rms(&r).powi(2)) / 2.0) - dry;
        println!("{:<22} {level:6.1} dB", name);
        let want = if kind == Kind::Drive {
            2.0..15.0
        } else {
            -9.0..7.0
        };
        assert!(want.contains(&level), "{name}: {level:.1} dB");
        for at in [0.0, 0.75, 1.0] {
            let [l, r] = play(turned(kind, model, [at; 3]), riff);
            assert!(l.iter().chain(&r).all(|s| s.is_finite()), "{name}");
            let top = db(peak(&l).max(peak(&r)) / peak(riff));
            assert!(top < 36.0, "{name}: {top:.1} dB at {at}");
            let mean = l.iter().map(|s| *s as f64).sum::<f64>() / l.len() as f64;
            assert!(db(mean.abs() / rms(riff)) < -30.0, "{name}: DC at {at}");
        }
        // what rings after the guitar dies away
        let mut b = block(kind, model);
        if matches!(kind, Kind::Delay | Kind::Reverb) {
            b.values[2] = 100;
        }
        let [l, _] = play(b, &hush);
        let still = db(peak(&l[l.len() - 24000..]) / peak(riff));
        assert!(still < -60.0, "{name}: {still:.1} dB after 14 s");
    });
}

#[test]
fn names_are_unique_and_codes_stay_put() {
    let mut names = HashSet::new();
    for (kind, model, name) in all() {
        // "Modulate" is a delay and a reverb of the KATANA
        assert!(names.insert(name) || name == "Modulate", "{name}");
        assert!(turned(kind, model, [0.5; 3]).valid() && block(kind, model).valid());
    }
    assert!(all().len() >= 160, "{}", all().len());
    // presets store the codes
    for (kind, model, name) in [
        (Kind::Drive, 0, "T-Scream"),
        (Kind::Drive, 100, "Jade Drive"),
        (Kind::Drive, 137, "Solo Boost"),
        (Kind::Delay, 113, "Trem Echo"),
        (Kind::Reverb, 113, "Trem Spring"),
        (Kind::Compressor, 107, "Low Keeper"),
        (Kind::Eq, 107, "Boom Fizz"),
        (Kind::Modulation, 117, "Baffle"),
        (Kind::Filter, 108, "Bass Wah"),
        (Kind::Pitch, 106, "Faller"),
        (Kind::Special, 102, "Cassette"),
    ] {
        assert!(kind.models().contains(&(model, name)), "{name}");
    }
}

#[test]
fn drives_do_not_alias() {
    let done = each(|kind, model, name| {
        if kind != Kind::Drive || model < 100 {
            return None;
        }
        let mut b = block(kind, model);
        b.values = [80, 50, 50];
        let worst = [1013.0, 3109.0].map(|hz| {
            let y = play(b, &sine(hz, 0.5, 12000 + 65536));
            inharmonic_db(&y[0][12000..], hz, 6.0)
        });
        Some((worst, name.to_string()))
    });
    for (db, name) in done.into_iter().flatten() {
        println!("alias {name:<20} {:6.1} {:6.1}", db[0], db[1]);
        assert!(db[0] < -40.0 && db[1] < -30.0, "{name}: {db:.1?}");
    }
}
