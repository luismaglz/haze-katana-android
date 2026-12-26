//! The bass voicing and its cabinet: a low E keeps its fundamental, and the slot that presets
//! know as the user's IR still is.

use haze_dsp::blocks::{sag_of, Amp, VOICINGS};
use haze_dsp::conv::{
    builtin_cab, cab_of, Convolver, IrSpectrum, CABS, CAB_SLOTS, SLOTS, USER_SLOT,
};

const FS: f32 = 48000.0;
const BASS: i32 = 7;

/// Output level of a sine at `hz`, dB against its input, amp and cabinet of voicing `v`.
fn gain_db(v: i32, hz: f64, level: f64) -> f64 {
    let mut amp = Amp::new(FS);
    let ir = IrSpectrum::new(&builtin_cab(cab_of(v), FS), "test");
    let mut cab = Convolver::new(Box::new(ir));
    let (mut re, mut im) = (0.0, 0.0);
    let n = 96_000;
    for i in 0..n {
        let t = std::f64::consts::TAU * hz * i as f64 / FS as f64;
        let x = (level * t.sin()) as f32;
        let y = amp.tick(x, v, 0.4, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, sag_of(v));
        let y = cab.tick(y) as f64;
        assert!(y.is_finite());
        if i >= n / 2 {
            re += y * t.cos();
            im += y * t.sin();
        }
    }
    20.0 * (re.hypot(im) * 2.0 / (n / 2) as f64 / level).log10()
}

#[test]
fn a_low_e_keeps_its_fundamental() {
    assert_eq!(VOICINGS[BASS as usize], "Bass");
    let lows = |v| gain_db(v, 41.2, 0.01) - gain_db(v, 400.0, 0.01);
    let bass = lows(BASS);
    assert!(bass > -9.0, "41 Hz at {bass:.1} dB re 400 Hz");
    for v in 1..BASS {
        let other = lows(v);
        assert!(
            bass > other + 9.0,
            "{}: {other:.1} dB, bass {bass:.1} dB",
            VOICINGS[v as usize]
        );
    }
}

#[test]
fn stored_cabinet_numbers_keep_their_meaning() {
    assert_eq!(USER_SLOT, 3);
    assert_eq!(CAB_SLOTS[..3], [0, 1, 2]);
    assert_eq!(CABS.len(), CAB_SLOTS.len());
    assert!(CAB_SLOTS.iter().all(|s| *s < SLOTS && *s != USER_SLOT));
}
