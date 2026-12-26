//! The desk behind the cabinet and the tape deck, heard at the output of the whole chain.

mod common;

use common::*;
use haze_dsp::conv::{builtin_cab, IrSpectrum, MicPos};
use haze_dsp::desk::{Desk, Strip};
use haze_dsp::dual::{Branch, Settings};
use haze_dsp::rack::Rack;
use haze_dsp::{Chain, Cmd, Meters, Params, Route, Studio, Transport, P};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

struct Rig {
    chain: Chain,
    cmds: rtrb::Producer<Cmd>,
}

impl Rig {
    fn new(p: &Arc<Params>) -> Self {
        let (chain, h) = Chain::new(FS, p.clone(), Arc::new(Meters::default()), None);
        Self {
            chain,
            cmds: h.cmds,
        }
    }

    fn send(&mut self, c: Cmd) {
        assert!(self.cmds.push(c).is_ok());
    }

    fn play(&mut self, input: &[f32]) -> (Vec<f32>, Vec<f32>) {
        let (mut l, mut r) = (vec![0.0; input.len()], vec![0.0; input.len()]);
        for ((x, l), r) in input
            .chunks(128)
            .zip(l.chunks_mut(128))
            .zip(r.chunks_mut(128))
        {
            self.chain.process(x, l, r);
        }
        (l, r)
    }
}

fn params() -> Arc<Params> {
    let p = clean_params();
    p.set(P::CabOn, 1.0);
    p.set(P::AmpVoicing, 1.0);
    p
}

fn far_off(l: &[f32], r: &[f32]) -> f64 {
    let d: Vec<f32> = l.iter().zip(r).map(|(a, b)| a - b).collect();
    db(rms(&d)) - db(rms(l))
}

/// Two mics to opposite sides are a stereo guitar, in the fixed order, in an order of the user's
/// own, and for amp B.
#[test]
fn panned_mics_are_stereo_at_the_output() {
    let riff: Vec<f32> = haze_dsp::di::builtin_riff(FS)[..96000].to_vec();
    let mut desk = Desk::default();
    desk.mic1.pan = -100;
    desk.mic2.pan = 100;
    let b = || {
        let x = MicPos::at(90, 20).apply(&builtin_cab(1, FS), 5, FS);
        Box::new(IrSpectrum::new(&x, "2"))
    };
    for routed in [false, true] {
        let p = params();
        let mut rig = Rig::new(&p);
        if routed {
            let r = Rack::prepare_routed(FS, &[], Some(&Route::default()), &p);
            rig.send(Cmd::SetRack(r));
        }
        let (l, r) = rig.play(&riff);
        assert!(far_off(&l, &r) < -80.0, "mono without a desk");
        for slot in 0..5 {
            rig.send(Cmd::SetIrB(0, slot, b()));
        }
        rig.send(Cmd::SetDesk(0, Some(desk), true, 0));
        let (l, r) = rig.play(&riff);
        assert!(far_off(&l[24000..], &r[24000..]) > -12.0, "routed {routed}");
        // and back
        rig.send(Cmd::SetDesk(0, None, false, 0));
        let (l, r) = rig.play(&riff);
        assert!(far_off(&l[24000..], &r[24000..]) < -80.0);

        let branch = Branch::new(FS, Settings::default(), [false, true], None, None).with_desk(
            Some(desk),
            Some(*b()),
            0,
        );
        rig.send(Cmd::SetDual(Some(Box::new(branch))));
        let (l, r) = rig.play(&riff);
        assert!(far_off(&l[24000..], &r[24000..]) > -12.0, "amp B {routed}");
    }
}

/// The DI is the guitar itself at a level near the amp's, in time with the cabinet.
#[test]
fn the_di_channel_is_the_dry_guitar() {
    let riff: Vec<f32> = haze_dsp::di::builtin_riff(FS)[..96000].to_vec();
    let p = params();
    // the DI peaks past full scale here, like the amp does
    p.set(P::OutGainDb, -24.0);
    let mut rig = Rig::new(&p);
    let desk = Desk {
        di: Strip::at(0),
        ..Desk::default()
    };
    rig.send(Cmd::SetDesk(0, Some(desk), false, 5));
    let (l, _) = rig.play(&riff);
    // the chain may trim and filter the input a little: compare shapes, at the delay of
    // the cabinet and the limiter
    let late = haze_dsp::conv::B + haze_dsp::blocks::limiter_latency(FS);
    let (mut xy, mut xx, mut yy) = (0.0f64, 0.0f64, 0.0f64);
    for i in 24000..90000 {
        let (x, y) = (riff[i - late] as f64, l[i] as f64);
        xy += x * y;
        xx += x * x;
        yy += y * y;
    }
    let same = xy / (xx * yy).sqrt();
    assert!(same > 0.97, "correlation {same}");
}

fn tape(hz: f32, seconds: f32) -> (Arc<Studio>, tempdir::Dir) {
    let dir = tempdir::Dir::new();
    let path = dir.0.join("tone.wav");
    let mut w = hound::WavWriter::create(
        &path,
        hound::WavSpec {
            channels: 1,
            sample_rate: 44100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for i in 0..(seconds * 44100.0) as usize {
        let x = (i as f32 * hz * std::f32::consts::TAU / 44100.0).sin() * 0.3;
        w.write_sample((x * 32767.0) as i16).unwrap();
    }
    w.finalize().unwrap();
    let studio = Arc::new(Studio::new(48000));
    studio.import(0, &path).unwrap();
    (studio, dir)
}

mod tempdir {
    pub struct Dir(pub std::path::PathBuf);
    impl Dir {
        pub fn new() -> Self {
            use std::sync::atomic::{AtomicU32, Ordering};
            static N: AtomicU32 = AtomicU32::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            let d = std::env::temp_dir().join(format!("haze-deck-{}-{n}", std::process::id()));
            std::fs::create_dir_all(&d).unwrap();
            Self(d)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

/// Zero crossings per second of the middle of what was heard.
fn pitch_of(x: &[f32]) -> f32 {
    let mid = &x[x.len() / 4..x.len() * 3 / 4];
    let ups = mid.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
    ups as f32 * FS / mid.len() as f32
}

#[test]
fn speed_and_pitch_change_one_without_the_other() {
    let (studio, _dir) = tape(440.0, 2.0);
    assert!((studio.length() as f32 - 96000.0).abs() < 4.0);
    for (speed, pitch, seconds, hz) in [
        (1.0, 0.0, 2.0, 440.0),
        (0.5, 0.0, 4.0, 440.0),
        (2.0, 0.0, 1.0, 440.0),
        (1.0, 12.0, 2.0, 880.0),
        (0.75, -5.0, 2.667, 329.6),
    ] {
        let mut rig = Rig::new(&params());
        rig.send(Cmd::SetStudio(studio.clone()));
        studio.rewind();
        studio.speed.set(speed);
        studio.pitch.set(pitch);
        studio.set_transport(Transport::Play);
        let (l, _) = rig.play(&vec![0.0; 5 * 48000]);
        let end = l.iter().rposition(|v| v.abs() > 0.01).unwrap();
        let took = end as f32 / FS;
        assert!((took - seconds).abs() < 0.06, "{speed}x lasted {took} s");
        let got = pitch_of(&l[..end]);
        assert!((got / hz - 1.0).abs() < 0.01, "{speed}x {pitch}: {got} Hz");
        assert_eq!(studio.wanted(), Transport::Stop);
        // the grains line up: no holes in a steady tone
        let mid = &l[end / 4..end * 3 / 4];
        let levels: Vec<f64> = mid.chunks(960).map(rms).collect();
        let (lo, hi) = levels[..levels.len() - 1]
            .iter()
            .fold((f64::MAX, 0f64), |(a, b), v| (a.min(*v), b.max(*v)));
        assert!(hi / lo < 1.5, "{speed}x {pitch}: {lo} to {hi}");
    }
}

#[test]
fn a_loop_goes_round_between_its_marks() {
    let (studio, _dir) = tape(440.0, 2.0);
    let mut rig = Rig::new(&params());
    rig.send(Cmd::SetStudio(studio.clone()));
    studio.set_loop_range(24000, 48000);
    studio.looped.store(true, Relaxed);
    studio.set_transport(Transport::Play);
    let (l, _) = rig.play(&vec![0.0; 6 * 48000]);
    assert_eq!(studio.wanted(), Transport::Play);
    assert!((24000..=48000).contains(&studio.position()));
    assert!(rms(&l[5 * 48000..]) > 0.01);
    // marks that make no sense loop the whole tape
    studio.set_loop_range(48000, 100);
    assert_eq!(studio.loop_range(), (0, studio.length()));
    studio.seek(1000);
    rig.play(&vec![0.0; 1280]);
    assert!((1000..4000).contains(&studio.position()));
}
