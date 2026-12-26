//! Amp voicing report: how each electric voicing answers the hand of the player. Prints
//! distortion and level against pick strength, tonal balance, low-end tightness and touch,
//! and with a folder writes one loudness-matched WAV per voicing for listening tests.
//! `cargo run --release -p haze-dsp --example voicing [folder]`

use haze_dsp::blocks::{Amp, VOICINGS};
use haze_dsp::conv::{builtin_cab, Convolver, IrSpectrum};
use haze_dsp::filters::Biquad;

const FS: f32 = 48000.0;
/// Starter knobs (gain, master, sag) of voicings 1..=7, as in `examples/levels.rs`.
const KNOBS: [(f32, f32, f32); 7] = [
    (0.30, 0.55, 0.25),
    (0.35, 0.52, 0.25),
    (0.50, 0.55, 0.45),
    (0.75, 0.50, 0.45),
    (0.80, 0.50, 0.45),
    (0.85, 0.50, 0.45),
    (0.40, 0.55, 0.25),
];

fn db(x: f64) -> f64 {
    20.0 * x.max(1e-12).log10()
}

fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

/// Amplitude of `f` in `x` (Hann window, exact frequency).
fn tone(x: &[f32], f: f64) -> f64 {
    let n = x.len() as f64;
    let (mut re, mut im) = (0.0, 0.0);
    for (i, s) in x.iter().enumerate() {
        let t = i as f64;
        let w = 1.0 - (std::f64::consts::TAU * t / n).cos();
        let a = std::f64::consts::TAU * f * t / FS as f64;
        re += *s as f64 * w * a.cos();
        im += *s as f64 * w * a.sin();
    }
    2.0 * (re * re + im * im).sqrt() / n
}

fn amp(v: i32, k: (f32, f32, f32), x: impl Iterator<Item = f32>) -> Vec<f32> {
    let mut a = Amp::new(FS);
    x.map(|s| a.tick(s, v, k.0, 0.5, 0.5, 0.5, 0.5, 0.5, k.1, k.2))
        .collect()
}

fn cab(v: i32, x: &[f32]) -> Vec<f32> {
    let kind = haze_dsp::conv::cab_of(v);
    let mut c = Convolver::new(Box::new(IrSpectrum::new(&builtin_cab(kind, FS), "report")));
    x.iter().map(|s| c.tick(*s)).collect()
}

fn sines(f: &[f64], a: f64, secs: f64) -> impl Iterator<Item = f32> + '_ {
    (0..(secs * FS as f64) as usize).map(move |i| {
        let t = std::f64::consts::TAU * i as f64 / FS as f64;
        (f.iter().map(|f| (f * t).sin()).sum::<f64>() * a) as f32
    })
}

/// Plucked string (Karplus–Strong), `mute` = palm muting.
fn pluck(out: &mut [f32], at: f32, hz: f32, vel: f32, mute: bool, seed: &mut u32) {
    let n = (FS / hz).round() as usize;
    let mut line: Vec<f32> = (0..n)
        .map(|_| {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 17;
            *seed ^= *seed << 5;
            (*seed as f32 / u32::MAX as f32 * 2.0 - 1.0) * vel
        })
        .collect();
    let (soft, decay) = if mute { (4, 0.93) } else { (1, 0.997) };
    for _ in 0..soft {
        for i in 1..n {
            line[i] = 0.6 * line[i] + 0.4 * line[i - 1];
        }
    }
    let start = ((at * FS) as usize).min(out.len());
    for (t, o) in out[start..].iter_mut().enumerate() {
        let (a, b) = (line[t % n], line[(t + 1) % n]);
        *o += a;
        line[t % n] = (a + b) * 0.5 * decay;
    }
}

/// Pickup and cable, peak at the DI riff's level.
fn di(mut x: Vec<f32>) -> Vec<f32> {
    let (mut hp, mut lp) = (Biquad::new(), Biquad::new());
    hp.highpass(70.0, 0.7, FS);
    lp.lowpass(5500.0, 0.8, FS);
    x.iter_mut().for_each(|s| *s = lp.tick(hp.tick(*s)));
    let peak = x.iter().fold(1e-6f32, |m, s| m.max(s.abs()));
    x.iter_mut().for_each(|s| *s *= 0.5 / peak);
    x
}

/// Palm-muted eighths on E5, then an open power chord.
fn chugs() -> Vec<f32> {
    let mut x = vec![0.0; (4.0 * FS) as usize];
    let mut seed = 0x51ce_b00c;
    for k in 0..12 {
        for hz in [82.4, 123.5] {
            pluck(&mut x, 0.2 * k as f32, hz, 1.0, true, &mut seed);
        }
    }
    for hz in [82.4, 123.5, 164.8] {
        pluck(&mut x, 2.4, hz, 0.8, false, &mut seed);
    }
    di(x)
}

/// A lead line, then the same line picked at a third of the strength.
fn line() -> Vec<f32> {
    let mut x = vec![0.0; (4.8 * FS) as usize];
    let mut seed = 0x1eaf_1e55;
    for (half, vel) in [(0.0, 1.0), (2.4, 0.33)] {
        for (k, hz) in [220.0, 261.6, 293.7, 329.6, 392.0, 440.0]
            .iter()
            .enumerate()
        {
            pluck(&mut x, half + 0.3 * k as f32, *hz, vel, false, &mut seed);
        }
    }
    di(x)
}

/// K-weighted level, dB.
fn loud(x: &[f32]) -> f64 {
    let (mut hs, mut hp) = (Biquad::new(), Biquad::new());
    hs.high_shelf(1681.0, 4.0, FS);
    hp.highpass(38.0, 0.5, FS);
    let y: Vec<f32> = x.iter().map(|s| hp.tick(hs.tick(*s))).collect();
    db(rms(&y)) - 0.691
}

/// Level of the band `lo..hi` against the whole signal, dB.
fn band(x: &[f32], lo: f32, hi: f32) -> f64 {
    let mut f: Vec<Biquad> = Vec::new();
    for q in [0.541, 1.307] {
        let (mut a, mut b) = (Biquad::new(), Biquad::new());
        a.highpass(lo, q, FS);
        b.lowpass(hi, q, FS);
        f.extend([a, b]);
    }
    let y: Vec<f32> = x
        .iter()
        .map(|s| f.iter_mut().fold(*s, |s, b| b.tick(s)))
        .collect();
    db(rms(&y)) - db(rms(x))
}

fn main() {
    let riff = haze_dsp::di::builtin_riff(FS);
    let (chugs, line) = (chugs(), line());
    let levels = [-6.0, -12.0, -18.0, -24.0, -30.0, -40.0];

    println!("## 220 Hz sine: THD % (H2 / H3 dB re H1), then output dB, by input peak dBFS");
    println!("{:<13}{}", "", levels.map(|l| format!("{l:>19}")).concat());
    for v in 1..=7 {
        let (mut thd, mut out) = (String::new(), String::new());
        for l in levels {
            let a = 10f64.powf(l / 20.0);
            let y = amp(v, KNOBS[v as usize - 1], sines(&[220.0], a, 1.5));
            let y = &y[24000..];
            let h: Vec<f64> = (1..=20).map(|k| tone(y, 220.0 * k as f64)).collect();
            let t = h[1..].iter().map(|x| x * x).sum::<f64>().sqrt() / h[0];
            thd += &format!(
                "{:>7.1} ({:>4.0}/{:>4.0})",
                100.0 * t,
                db(h[1] / h[0]),
                db(h[2] / h[0])
            );
            out += &format!("{:>19.1}", db(rms(y)));
        }
        println!("{:<13}{thd}\n{:<13}{out}", VOICINGS[v as usize], "  output");
    }

    println!("\n## gain knob 0 / 25 / 50 / 75 / 100: THD % at -12 dBFS, 220 Hz");
    for v in 1..=7 {
        let k = KNOBS[v as usize - 1];
        let mut row = String::new();
        for g in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let y = amp(v, (g, k.1, k.2), sines(&[220.0], 0.25, 1.5));
            let y = &y[24000..];
            let h: Vec<f64> = (1..=20).map(|k| tone(y, 220.0 * k as f64)).collect();
            let t = h[1..].iter().map(|x| x * x).sum::<f64>().sqrt() / h[0];
            row += &format!("{:>8.1}", 100.0 * t);
        }
        println!("{:<13}{row}", VOICINGS[v as usize]);
    }

    println!("\n## small-signal response (-80 dBFS), dB re 500 Hz, amp only; then gain at 500 Hz");
    let freqs = [60.0, 100.0, 200.0, 400.0, 800.0, 1600.0, 3200.0, 6000.0];
    println!("{:<13}{}", "", freqs.map(|f| format!("{f:>7}")).concat());
    for v in 1..=7 {
        let k = KNOBS[v as usize - 1];
        let g = |f: f64| {
            let y = amp(v, k, sines(&[f], 1e-4, 1.0));
            db(tone(&y[24000..], f) / 1e-4)
        };
        let g0 = g(500.0);
        let row: String = freqs.map(|f| format!("{:>7.1}", g(f) - g0)).concat();
        println!("{:<13}{row}   {g0:>6.1}", VOICINGS[v as usize]);
    }

    println!("\n## E5 power chord 82.4 + 123.6 Hz: 41 Hz difference tone, dB re the output");
    for v in 1..=7 {
        let k = KNOBS[v as usize - 1];
        let y = amp(v, k, sines(&[82.4, 123.6], 0.15, 2.0));
        let y = &y[48000..];
        println!(
            "{:<13}{:>7.1}   82 Hz {:>6.1}   rest {:>6.1}",
            VOICINGS[v as usize],
            db(tone(y, 41.2) / rms(y)),
            db(tone(y, 82.4) / rms(y)),
            band(y, 300.0, 5000.0),
        );
    }

    println!("\n## phrases through the cabinet: loudness; bands dB re whole (<120, 120-400, 400-1k, 1-2.5k, 2.5-5k, >5k)");
    for (name, x) in [("riff", &riff), ("chugs", &chugs), ("line", &line)] {
        for v in 1..=7 {
            let y = cab(v, &amp(v, KNOBS[v as usize - 1], x.iter().copied()));
            let b: String = [
                (20.0, 120.0),
                (120.0, 400.0),
                (400.0, 1000.0),
                (1000.0, 2500.0),
                (2500.0, 5000.0),
                (5000.0, 15000.0),
            ]
            .map(|(a, b)| format!("{:>7.1}", band(&y, a, b)))
            .concat();
            let peak = y.iter().fold(0f32, |m, s| m.max(s.abs())) as f64;
            println!(
                "{name:<6}{:<13}{:>7.1}  crest {:>5.1}  {b}",
                VOICINGS[v as usize],
                loud(&y),
                db(peak) - db(rms(&y))
            );
        }
    }

    println!("\n## touch: loudness lost when the riff is played 6 / 12 / 20 dB softer");
    for v in 1..=7 {
        let at = |d: f32| {
            let g = 10f32.powf(d / 20.0);
            loud(&cab(
                v,
                &amp(v, KNOBS[v as usize - 1], riff.iter().map(|s| s * g)),
            ))
        };
        let l0 = at(0.0);
        println!(
            "{:<13}{}",
            VOICINGS[v as usize],
            [-6.0, -12.0, -20.0]
                .map(|d| format!("{:>7.1}", at(d) - l0))
                .concat()
        );
    }

    if let Some(dir) = std::env::args().nth(1) {
        std::fs::create_dir_all(&dir).expect("folder");
        let gap = vec![0f32; (0.4 * FS) as usize];
        let x = [&riff[..], &gap, &chugs, &gap, &line, &gap].concat();
        for v in 1..=7 {
            let y = cab(v, &amp(v, KNOBS[v as usize - 1], x.iter().copied()));
            let g = 10f64.powf((-20.0 - loud(&y)) / 20.0) as f32;
            let st: Vec<f32> = y.iter().flat_map(|s| [s * g, s * g]).collect();
            let peak = st.iter().fold(0f32, |m, s| m.max(s.abs()));
            let file = format!(
                "{dir}/{v}-{}.wav",
                VOICINGS[v as usize].to_lowercase().replace(' ', "-")
            );
            haze_dsp::write_wav(std::path::Path::new(&file), FS as u32, &st).expect("wav");
            println!("{file}  peak {:.1} dBFS", db(peak as f64));
        }
    }
}
