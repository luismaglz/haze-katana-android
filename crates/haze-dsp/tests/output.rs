//! What reaches the headphones: the end of the chain, from the output volume to the last sample
//! before the sound card. The card side (gaps, clock drift, start and stop, 16 bits) is tested
//! next to its code in `src/io.rs`.

mod common;

use common::*;
use haze_dsp::amps::AMPS;
use haze_dsp::blocks::{limiter_latency, Limiter};
use haze_dsp::{Params, P};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// Level between the samples: 8x windowed-sinc interpolation around everything loud.
fn true_peak(x: &[f32]) -> f64 {
    let mut best = peak(x);
    let near = best * 0.7;
    for i in 16..x.len().saturating_sub(16) {
        if (x[i].abs() as f64) < near && (x[i + 1].abs() as f64) < near {
            continue;
        }
        for k in 1..8 {
            let mut y = 0.0;
            for j in -15i32..=16 {
                let d = std::f64::consts::PI * (k as f64 / 8.0 - j as f64);
                y += x[(i as i32 + j) as usize] as f64 * d.sin() / d
                    * (0.5 + 0.5 * (d / 17.0).cos());
            }
            best = best.max(y.abs());
        }
    }
    best
}

fn limit(x: &[f32]) -> Vec<f32> {
    let mut l = Limiter::new(FS);
    x.iter().map(|x| l.tick(*x, *x, true).0).collect()
}

#[test]
fn limiter_stops_loud_picks_without_a_click() {
    // a 196 Hz note swelling over the ceiling within 5 ms: the instant attack left a burst
    // above 4 kHz at -43 / -38 dB
    for (top, most) in [(1.5f32, -68.0), (2.5, -64.0)] {
        let x: Vec<f32> = sine(196.0, 1.0, 48000)
            .iter()
            .enumerate()
            .map(|(i, x)| {
                let t = i.saturating_sub(24000) as f32 / 240.0;
                x * (top - (top - 0.3) * (-t).exp())
            })
            .collect();
        let y = limit(&x);
        let burst = db(peak(&highpass(&y, 4000.0)[23900..26000]) / peak(&y));
        assert!(burst < most, "up to {top}: {burst:.1} dB");
    }
}

#[test]
fn limiter_holds_the_level_between_samples() {
    // 12 kHz with its peaks between the samples: 3 dB over what the samples show
    let x: Vec<f32> = (0..48000)
        .map(|i| 1.5 * (std::f32::consts::PI * (0.5 * (i % 4) as f32 + 0.25)).sin())
        .collect();
    let y = limit(&x);
    let tp = db(true_peak(&y[4800..43200]));
    assert!((-1.3..-0.8).contains(&tp), "12 kHz: {tp:.2} dBTP");
    // hiss with the top octave rolled off, as any cabinet or tone control does
    let x: Vec<f32> = noise(96000, 6.0, 3)
        .windows(3)
        .map(|w| 0.25 * w[0] + 0.5 * w[1] + 0.25 * w[2])
        .collect();
    let tp = db(true_peak(&limit(&x)));
    assert!(tp < -0.8, "noise: {tp:.2} dBTP");
}

#[test]
fn limiter_leaves_everything_below_the_ceiling_alone() {
    for fs in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        let late = limiter_latency(fs);
        assert!(late as f32 / fs < 0.0013);
        let mut lim = Limiter::new(fs);
        let x = sine(997.0, 0.88, 20000);
        for (i, v) in x.iter().enumerate() {
            let (l, r) = lim.tick(*v, -0.5 * v, i % 7000 < 5000);
            let want = if i < late { 0.0 } else { x[i - late] };
            assert_eq!((l, r), (want, -0.5 * want), "{fs} Hz, sample {i}");
        }
        // one bad sample does not stay
        lim.tick(f32::NAN, f32::INFINITY, true);
        assert!((0..2 * late).all(|_| lim.tick(0.1, 0.1, true).0.is_finite()));
    }
}

#[test]
fn every_amp_reaches_the_card_level_centred_and_unclipped() {
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get().div_ceil(2)) {
            s.spawn(|| loop {
                let v = next.fetch_add(1, Ordering::Relaxed);
                let Some(amp) = AMPS.get(v) else { break };
                let (gain, master) = amp.starter();
                let render = |out: f32, limiter: f32| {
                    let p = Arc::new(Params::default());
                    p.set(P::AmpVoicing, v as f32);
                    p.set(P::AmpGain, gain);
                    p.set(P::AmpMaster, master);
                    let cab = haze_dsp::conv::CAB_SLOTS[haze_dsp::conv::cab_of(v as i32)];
                    p.set(P::CabIr, cab as f32);
                    p.set(P::AmpSag, haze_dsp::blocks::sag_of(v as i32));
                    p.set(P::Limiter, limiter);
                    p.set(P::OutGainDb, out);
                    let y = haze_dsp::render_offline(p, FS, 3.0);
                    let side =
                        |k: usize| -> Vec<f32> { y.iter().skip(k).step_by(2).copied().collect() };
                    (side(0), side(1))
                };
                // the app's output knob at 0 dB
                let (l, r) = render(-18.0, 0.0);
                let name = amp.name;
                let level = db(rms(&l));
                assert!((-22.0..-14.0).contains(&level), "{name}: {level:.1} dBFS");
                let tp = db(true_peak(&l));
                assert!(tp < -1.0, "{name}: {tp:.2} dBTP with room to spare");
                assert_eq!(l, r, "{name}: off centre");
                let dc = l.iter().map(|x| *x as f64).sum::<f64>().abs() / l.len() as f64;
                assert!(db(dc / rms(&l)) < -55.0, "{name}: DC");
                // and 18 dB louder, into the limiter
                let tp = db(true_peak(&render(0.0, 1.0).0));
                assert!(tp < -0.8, "{name}: {tp:.2} dBTP");
            });
        }
    });
}

#[test]
fn output_controls_do_not_click() {
    for (name, start, key, to) in [
        ("mute", 0.0, P::Mute, 1.0),
        ("volume", 0.0, P::OutGainDb, -18.0),
        ("limiter on", 12.0, P::Limiter, 1.0),
    ] {
        let p = clean_params();
        p.set(P::OutGainDb, start);
        if key != P::Limiter {
            p.set(P::Limiter, 1.0);
        }
        let mut c = chain(&p);
        // 12 dB up, the sine stays under full scale: only the switch itself is heard
        let (l, _) = run(&mut c, &sine(196.0, 0.05, 72000), |b| {
            if b == 48000 / BLOCK {
                p.set(key, to);
            }
        });
        let burst = db(peak(&highpass(&l, 4000.0)[47900..50000]) / peak(&l));
        assert!(burst < -70.0, "{name}: {burst:.1} dB");
    }
}
