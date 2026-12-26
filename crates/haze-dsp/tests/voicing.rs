//! The amp voicings answer the player's hand and differ from each other
//! (`examples/voicing.rs` prints the full report).

mod common;
use common::*;
use haze_dsp::blocks::Amp;

/// H2 and H3 against the fundamental, and the output level, dB: 220 Hz at `level` dBFS peak.
fn voice(v: i32, gain: f32, level: f64) -> [f64; 3] {
    let mut a = Amp::new(FS);
    let y: Vec<f32> = sine(220.0, 10f32.powf(level as f32 / 20.0), 72000)
        .into_iter()
        .map(|x| a.tick(x, v, gain, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.45))
        .skip(24000)
        .collect();
    // 48000 samples: every harmonic falls on a whole number of cycles
    let h = |k: f64| {
        let (re, im) = y.iter().enumerate().fold((0.0, 0.0), |(re, im), (i, s)| {
            let p = std::f64::consts::TAU * 220.0 * k * i as f64 / FS as f64;
            (re + *s as f64 * p.cos(), im + *s as f64 * p.sin())
        });
        (re * re + im * im).sqrt()
    };
    let h1 = h(1.0);
    [db(h(2.0) / h1), db(h(3.0) / h1), db(rms(&y))]
}

#[test]
fn driven_voicings_clean_up_when_played_softer() {
    // H3 at -40 dBFS against -6: the high-gain voicings used to stay square (within 1 dB)
    for (v, gain, drop) in [(3, 0.5, 20.0), (4, 0.75, 8.0), (5, 0.8, 3.0)] {
        let d = voice(v, gain, -6.0)[1] - voice(v, gain, -40.0)[1];
        assert!(d > drop, "voicing {v}: H3 falls only {d:.1} dB");
    }
}

#[test]
fn driven_voicings_keep_even_harmonics_at_full_drive() {
    for (v, gain) in [(3, 0.5), (4, 0.75), (5, 0.8)] {
        let h2 = voice(v, gain, -6.0)[0];
        assert!((-30.0..-12.0).contains(&h2), "voicing {v}: H2 {h2:.1} dB");
    }
}

#[test]
fn less_gain_from_modern_to_clean() {
    // compression of a 34 dB drop in input: the higher the gain, the less of it is heard
    let drop = |v, g| voice(v, g, -6.0)[2] - voice(v, g, -40.0)[2];
    let d = [(1, 0.3), (3, 0.5), (4, 0.75), (5, 0.8)].map(|(v, g)| drop(v, g));
    assert!(d.windows(2).all(|w| w[0] > w[1]), "{d:.1?}");
}
