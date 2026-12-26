mod common;

use common::{clean_params, run, BLOCK};
use haze_dsp::di::builtin_riff;
use haze_dsp::dual::{Branch, Settings};
use haze_dsp::{Chain, Cmd, Meters, Params, P};
use std::sync::Arc;

const FS: f32 = 48000.0;

/// The DI riff through the default patch without its effects, with an optional second branch.
fn render(branch: Option<Settings>) -> (Vec<f32>, Vec<f32>) {
    render_metered(branch, &Arc::new(Meters::default()))
}

fn render_metered(branch: Option<Settings>, meters: &Arc<Meters>) -> (Vec<f32>, Vec<f32>) {
    let p = Arc::new(Params::default());
    p.set(P::Source, 1.0);
    for off in [
        P::DelayOn,
        P::Delay2On,
        P::ReverbOn,
        P::ModOn,
        P::CompOn,
        P::DriveOn,
    ] {
        p.set(off, 0.0);
    }
    for (knob, v) in [
        (P::AmpGain, 0.5),
        (P::AmpBass, 0.5),
        (P::AmpMid, 0.5),
        (P::AmpTreble, 0.5),
        (P::AmpPresence, 0.5),
        (P::AmpResonance, 0.5),
        (P::AmpMaster, 0.5),
        (P::AmpVoicing, 3.0),
        (P::AmpSag, 0.45),
        (P::CabOn, 1.0),
        (P::CabIr, 2.0),
    ] {
        p.set(knob, v);
    }
    let (mut chain, mut h) = Chain::new(FS, p, meters.clone(), None);
    if let Some(s) = branch {
        let b = Branch::new(FS, s, [true; 2], None, None);
        assert!(h.cmds.push(Cmd::SetDual(Some(Box::new(b)))).is_ok());
    }
    let (mut left, mut right) = (vec![], vec![]);
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    for _ in 0..400 {
        chain.process(&[0.0; 128], &mut l, &mut r);
        left.extend_from_slice(&l);
        right.extend_from_slice(&r);
    }
    // past the engine fade-in and the branch crossfade
    (left.split_off(9600), right.split_off(9600))
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
}

#[test]
fn identical_branches_cancel_when_one_is_inverted() {
    let centre = Settings {
        a_level: -6,
        b_level: -6,
        a_pan: 0,
        b_pan: 0,
        ..Default::default()
    };
    let loud = rms(&render(Some(centre)).0);
    let null = rms(&render(Some(Settings {
        invert: true,
        ..centre
    }))
    .0);
    assert!(loud > 0.01, "{loud}");
    assert!(null < loud * 0.001, "{null} against {loud}");
}

#[test]
fn hard_panned_branches_stay_on_their_side() {
    let hard = Settings {
        a_level: 0,
        a_pan: -100,
        b_pan: 100,
        voicing: -1,
        ..Default::default()
    };
    let alone = render(None);
    let both = render(Some(hard));
    let delta: Vec<f32> = alone.0.iter().zip(&both.0).map(|(a, b)| a - b).collect();
    assert!(rms(&delta) < rms(&alone.0) * 0.001, "left is A alone");
    let other: Vec<f32> = both.0.iter().zip(&both.1).map(|(a, b)| a - b).collect();
    assert!(rms(&other) > rms(&alone.0) * 0.1, "right is B");
}

#[test]
fn both_branch_meters_move() {
    let meters = Arc::new(Meters::default());
    render_metered(Some(Settings::default()), &meters);
    assert!(Meters::take_peak(&meters.a_peak) > 0.01);
    assert!(Meters::take_peak(&meters.b_peak) > 0.01);
}

/// Amp B's cabinet has mics of its own: a moved mic changes side B only, and a swap of the
/// response while playing neither clicks nor touches side A.
#[test]
fn the_mics_of_cabinet_b_change_side_b_only() {
    use haze_dsp::conv::{CabMix, CabShape, MicPos};
    let riff = &builtin_riff(FS)[..48000];
    let p = clean_params();
    p.set(P::CabOn, 1.0);
    let settings = Settings {
        a_pan: -100,
        b_pan: 100,
        ..Default::default()
    };
    let moved = CabShape {
        mics: [MicPos::at(90, 30), MicPos::default()],
        ..Default::default()
    };
    let two = CabShape {
        second: Some((CabMix::default(), None)),
        mics: [MicPos::default(), MicPos::at(80, 20)],
        ..Default::default()
    };
    let render = |shape: &CabShape, later: Option<&CabShape>| {
        let (mut c, mut h) = Chain::new(FS, p.clone(), Arc::new(Meters::default()), None);
        let b = Branch::shaped(FS, settings, [true; 2], None, None, shape);
        assert!(h.cmds.push(Cmd::SetDual(Some(Box::new(b)))).is_ok());
        run(&mut c, riff, |i| {
            if let (100, Some(s)) = (i, later) {
                let ir = Branch::response(FS, &settings, false, None, s).unwrap().0;
                assert!(h.cmds.push(Cmd::SetDualIr(Box::new(ir))).is_ok());
            }
        })
    };
    let plain = render(&CabShape::default(), None);
    for shape in [&moved, &two] {
        let other = render(shape, None);
        assert_eq!(other.0, plain.0, "amp A keeps its mics");
        let d: Vec<f32> = other.1.iter().zip(&plain.1).map(|(a, b)| a - b).collect();
        assert!(rms(&d) > 0.03 * rms(&plain.1), "B's mics are heard");
        let live = render(&CabShape::default(), Some(shape));
        assert_eq!(live.0, plain.0);
        assert_eq!(live.1[..100 * BLOCK], plain.1[..100 * BLOCK]);
        assert!(
            live.1[40000..]
                .iter()
                .zip(&other.1[40000..])
                .all(|(a, b)| (a - b).abs() < 1e-4),
            "the live swap ends where a fresh branch is"
        );
    }
}
