//! Every amp of the table plays, is its own amp, and is as loud as the others.

mod common;
use common::*;
use haze_dsp::amps::AMPS;
use haze_dsp::blocks::Amp;
use haze_dsp::filters::Biquad;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Runs `f` for every amp on a few threads.
fn each<T: Send>(f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= AMPS.len() {
                    break;
                }
                let r = f(i);
                done.lock().unwrap().push((i, r));
            });
        }
    });
    let mut all = done.into_inner().unwrap();
    all.sort_by_key(|(i, _)| *i);
    all.into_iter().map(|(_, r)| r).collect()
}

fn play(v: usize, x: &[f32], gain: f32, master: f32) -> Vec<f32> {
    let mut a = Amp::new(FS);
    let sag = AMPS[v].sag();
    x.iter()
        .map(|x| a.tick(*x, v as i32, gain, 0.5, 0.5, 0.5, 0.5, 0.5, master, sag))
        .collect()
}

/// Level in bands two thirds of an octave wide from 60 Hz to 8 kHz, dB.
fn bands(y: &[f32]) -> Vec<f32> {
    (0..11)
        .map(|i| {
            let hz = 60.0 * 2f32.powf(i as f32 * 0.7);
            let (mut a, mut b) = (Biquad::new(), Biquad::new());
            a.highpass(hz / 1.26, 0.707, FS);
            b.lowpass(hz * 1.26, 0.707, FS);
            let out: Vec<f32> = y.iter().map(|s| b.tick(a.tick(*s))).collect();
            db(rms(&out)) as f32
        })
        .collect()
}

/// How an amp answers the riff at full and at a tenth of its level: the balance of its bands, and
/// how much quieter it gets.
fn print(v: usize, riff: &[f32]) -> Vec<f32> {
    let gain = 0.5;
    let soft: Vec<f32> = riff.iter().map(|x| x * 0.1).collect();
    let (loud, soft) = (play(v, riff, gain, 0.5), play(v, &soft, gain, 0.5));
    let mut out = Vec::new();
    let mut levels = Vec::new();
    for y in [loud, soft] {
        let b = bands(&y);
        let mean = b.iter().sum::<f32>() / b.len() as f32;
        levels.push(mean);
        out.extend(b.iter().map(|x| x - mean));
    }
    out.push(levels[0] - levels[1]);
    out
}

#[test]
fn no_two_amps_sound_the_same() {
    let riff = haze_dsp::di::builtin_riff(FS);
    let prints = each(|v| print(v, &riff[..96000]));
    let mut close = Vec::new();
    for i in 0..prints.len() {
        for k in 0..i {
            let d = prints[i]
                .iter()
                .zip(&prints[k])
                .map(|(a, b)| (a - b).powi(2));
            let d = (d.sum::<f32>() / prints[i].len() as f32).sqrt();
            close.push((d, AMPS[k].name, AMPS[i].name));
        }
    }
    close.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (d, a, b) in close.iter().take_while(|c| c.0 < 0.6) {
        println!("{d:.2} {a} / {b}");
    }
    assert!(close[0].0 > 0.5, "{:.2?}", close[0]);
}

#[test]
fn every_amp_plays_clean_of_dc_and_at_the_common_level() {
    let riff = haze_dsp::di::builtin_riff(FS);
    let riff = &riff[..96000];
    let hush = vec![0.0; 96000];
    each(|v| {
        let a = &AMPS[v];
        let (gain, master) = a.starter();
        let y = play(v, riff, gain, master);
        let level = db(rms(&y));
        println!("{:<28} {level:6.1} dB", a.name);
        assert!((-16.0..0.0).contains(&level), "{}: {level:.1} dB", a.name);
        let y = play(v, riff, 1.0, 1.0);
        assert!(y.iter().all(|s| s.is_finite()), "{}", a.name);
        let top = db(peak(&y));
        assert!(top < 18.0, "{}: {top:.1} dB with all up", a.name);
        let mean = y.iter().map(|s| *s as f64).sum::<f64>() / y.len() as f64;
        assert!(db(mean.abs() / rms(&y)) < -30.0, "{}: DC", a.name);
        // the bias leaves nothing behind once a fresh amp has settled
        let still = db(peak(&play(v, &hush, 1.0, 1.0)[72000..]));
        assert!(still < -80.0, "{}: {still:.1} dB at rest", a.name);
    });
}

#[test]
fn names_are_unique_and_cabinets_exist() {
    for (i, a) in AMPS.iter().enumerate() {
        assert!(!a.name.is_empty() && !a.about.is_empty());
        assert!(AMPS[..i].iter().all(|b| b.name != a.name), "{}", a.name);
        assert!(
            haze_dsp::stock::CABINETS.iter().any(|c| c.name == a.cab),
            "{}: {}",
            a.name,
            a.cab
        );
    }
}
