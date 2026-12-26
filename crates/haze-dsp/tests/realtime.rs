//! Real-time guarantees and signal sanity of the chain.

use haze_dsp::chain::{Chain, Cmd};
use haze_dsp::conv::{builtin_cab, Convolver, IrSpectrum, MicPos, B};
use haze_dsp::practice::{LoopState, Looper};
use haze_dsp::{EqKey, LoopAction, Meters, Params, Studio, Transport, Tuner, P};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

/// Counts allocations, reallocations and frees made by the armed thread only.
struct Counting;
thread_local! {
    static ARMED: Cell<bool> = const { Cell::new(false) };
    static EVENTS: Cell<usize> = const { Cell::new(0) };
}

fn note() {
    // try_with: the allocator also runs during thread teardown
    let _ = ARMED.try_with(|a| {
        if a.get() {
            let _ = EVENTS.try_with(|e| e.set(e.get() + 1));
        }
    });
}

fn events() -> usize {
    EVENTS.with(|e| e.get())
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        note();
        System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        note();
        System.dealloc(p, l)
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        note();
        System.realloc(p, l, n)
    }
}

#[global_allocator]
static A: Counting = Counting;

fn everything_on(p: &Params) {
    for (k, v) in [
        (P::Source, 1.0),
        (P::DriveOn, 1.0),
        (P::CabOn, 1.0),
        (P::CompOn, 1.0),
        (P::Delay2On, 1.0),
        (P::Delay2Type, 6.0),
        (P::ModOn, 1.0),
        (P::DelayOn, 1.0),
        (P::ReverbOn, 1.0),
        (P::Limiter, 1.0),
        (P::AmpVoicing, 5.0),
        (P::AmpGain, 0.8),
        (P::RoomMix, 0.5),
    ] {
        p.set(k, v);
    }
    for slot in 0..haze_dsp::params::EQ_SLOTS {
        p.set_i(Params::eq(slot, EqKey::On), 1.0);
        p.set_i(Params::eq(slot, EqKey::Pre), (slot % 2) as f32);
        p.set_i(Params::eq(slot, EqKey::Kind), (slot == 2) as i32 as f32);
        p.set_i(Params::eq(slot, EqKey::V(0)), 80.0);
        p.set_i(Params::eq(slot, EqKey::V(4)), 4.0);
        p.set_i(Params::eq(slot, EqKey::V(9)), 8000.0);
    }
    for slot in 0..haze_dsp::params::FX_SLOTS {
        p.set_i(Params::fx(slot, EqKey::On), 1.0);
        p.set_i(Params::fx(slot, EqKey::Pre), (slot % 2) as f32);
        p.set_i(Params::fx(slot, EqKey::Kind), 2.0);
        for (k, v) in [7.0, 0.8, -12.0, 0.6, 1.0, 0.5, 20.0, 1.0, 0.0, 0.0]
            .into_iter()
            .enumerate()
        {
            p.set_i(Params::fx(slot, EqKey::V(k)), v);
        }
    }
    p.set(P::PitchMidi, 57.0);
    for k in [
        P::PcHarmOn,
        P::PcRhyOn,
        P::PcShimOn,
        P::PcFrzOn,
        P::PcLofiOn,
    ] {
        p.set(k, 1.0);
    }
    p.set(P::PcHarmV2, -3.0);
}

#[test]
fn process_never_allocates() {
    let fs = 48000.0;
    let params = Arc::new(Params::default());
    everything_on(&params);
    let (mut chain, mut h) = Chain::new(
        fs,
        params.clone(),
        Arc::new(Meters::default()),
        Some(rtrb::RingBuffer::new(4096).0),
    );
    let input = vec![0.1f32; 128];
    let mut l = vec![0f32; 128];
    let mut r = vec![0f32; 128];
    // IR swap prepared off the "audio thread", applied inside process
    let ir = Box::new(IrSpectrum::new(&builtin_cab(0, fs), "test"));
    h.cmds.push(Cmd::SetIr(3, ir)).ok().unwrap();
    // a built-in slot heard through a moved mic, and the room opened and closed below
    let moved = MicPos::at(80, 30).apply(&builtin_cab(2, fs), 5, fs);
    let moved = Box::new(IrSpectrum::new(&moved, "mic"));
    h.cmds.push(Cmd::SetIr(2, moved)).ok().unwrap();
    params.set(P::CabIr, 3.0);
    h.cmds
        .push(Cmd::SetLoopBuffer(vec![0f32; 4 * 48000].into_boxed_slice()))
        .ok()
        .unwrap();
    params.set(P::DrumOn, 1.0);
    ARMED.with(|a| a.set(true));
    for i in 0..400 {
        match i {
            100 => params.set(P::CabIr, 2.0),
            250 => params.set(P::RoomMix, 0.0),
            300 => params.set(P::RoomMix, 1.0),
            _ => {}
        }
        // record, overdub, undo, clear while armed
        match i {
            10 | 60 | 120 | 200 => {
                let _ = h.cmds.push(Cmd::Loop(LoopAction::Cycle));
            }
            150 => {
                let _ = h.cmds.push(Cmd::Loop(LoopAction::Undo));
            }
            300 => {
                let _ = h.cmds.push(Cmd::Loop(LoopAction::Clear));
            }
            _ => {}
        }
        params.set(P::DrumPattern, ((i / 13) % 8) as f32);
        params.set(P::TimeSig, ((i / 29) % 3) as f32);
        params.set(P::TrainerOn, ((i / 50) % 2) as f32);
        params.set(P::CabIr, ((i / 2) % 5) as f32);
        params.set(P::PitchMidi, if i < 200 { 57.0 } else { -1.0 });
        // walk every model / type while armed
        params.set(P::DriveModel, (i % 6) as f32);
        params.set(P::AmpVoicing, (i % haze_dsp::amps::AMPS.len()) as f32);
        params.set(P::ModType, ((i / 7) % 5) as f32);
        params.set(P::ReverbType, [1.0, 3.0, 4.0, 5.0, 6.0][(i / 11) % 5]);
        params.set(
            P::DelayType,
            [0.0, 1.0, 2.0, 6.0, 7.0, 8.0, 9.0, 10.0][(i / 17) % 8],
        );
        params.set(P::CompPre, ((i / 23) % 2) as f32);
        params.set_i(Params::fx(0, EqKey::Kind), (1 + (i / 13) % 8) as f32);
        params.set(P::PcRhyMode, ((i / 29) % 3) as f32);
        params.set(P::PcStopOn, ((i / 31) % 2) as f32);
        params.set(P::PcFrzOn, ((i / 37) % 2) as f32);
        params.set_i(Params::fx(1, EqKey::Kind), (1 + (i / 19) % 8) as f32);
        params.set_i(Params::eq(0, EqKey::V(1)), (i % 5) as f32);
        params.set_i(Params::eq(0, EqKey::Pre), ((i / 3) % 2) as f32);
        chain.process(&input, &mut l, &mut r);
    }
    ARMED.with(|a| a.set(false));
    assert_eq!(events(), 0, "allocator touched inside Chain::process");
    // the replaced IR came back for freeing on this side
    assert!(h.trash.pop().is_ok());
}

#[test]
fn every_block_stays_finite() {
    let fs = 48000.0;
    for model in 0..9 {
        for voicing in 0..8 {
            let p = Arc::new(Params::default());
            everything_on(&p);
            p.set(P::DriveModel, model as f32);
            p.set(P::AmpVoicing, voicing as f32);
            p.set(P::ModType, (model % 5) as f32);
            p.set_i(
                Params::fx(0, EqKey::Kind),
                (1 + (model + voicing) % 8) as f32,
            );
            p.set(P::ReverbType, [1.0, 3.0, 4.0, 5.0, 6.0][voicing % 5]);
            p.set(
                P::DelayType,
                [0.0, 1.0, 6.0, 7.0, 8.0, 9.0, 10.0][(model + voicing) % 7],
            );
            let out = haze_dsp::render_offline(p, fs, 1.5);
            assert!(out.iter().all(|x| x.is_finite() && x.abs() <= 1.0));
            let rms = (out.iter().map(|x| x * x).sum::<f32>() / out.len() as f32).sqrt();
            assert!(
                rms > 0.005,
                "model {model} voicing {voicing}: silent (rms {rms})"
            );
        }
    }
}

#[test]
fn convolver_reproduces_ir() {
    let fs = 48000.0;
    let ir = builtin_cab(2, fs);
    let mut c = Convolver::new(Box::new(IrSpectrum::new(&ir, "x")));
    let mut out = vec![];
    for i in 0..(ir.len() + 2 * B) {
        out.push(c.tick(if i == 0 { 1.0 } else { 0.0 }));
    }
    let err = ir
        .iter()
        .zip(&out[B..])
        .map(|(a, b)| (a - b).abs())
        .fold(0f32, f32::max);
    assert!(err < 1e-4, "max error {err}");
}

#[test]
fn tuner_finds_open_a_string() {
    let fs = 48000.0;
    let mut t = Tuner::new(fs);
    for i in 0..(fs as usize / 4) {
        let s = (i as f32 * 110.0 / fs * std::f32::consts::TAU).sin() * 0.3;
        t.push(s + 0.3 * (2.0 * i as f32 * 110.0 / fs * std::f32::consts::TAU).sin());
    }
    let p = t.estimate().expect("pitch");
    assert_eq!(p.note, "A");
    assert_eq!(p.octave, 2);
    assert!(p.cents.abs() < 3.0, "{p:?}");
}

#[test]
fn realtime_factor() {
    let fs = 48000.0;
    let p = Arc::new(Params::default());
    everything_on(&p);
    let t = std::time::Instant::now();
    let _ = haze_dsp::render_offline(p, fs, 10.0);
    let el = t.elapsed().as_secs_f32();
    eprintln!(
        "10 s of audio, full chain, rendered in {el:.3} s ({:.1}% of one core)",
        el / 10.0 * 100.0
    );
}

#[test]
fn allocation_counter_is_live() {
    // guards the zero-allocation test against a dead counter
    let before = events();
    ARMED.with(|a| a.set(true));
    let v: Vec<u8> = std::hint::black_box(Vec::with_capacity(64));
    drop(v);
    ARMED.with(|a| a.set(false));
    assert!(events() >= before + 2);
}

#[test]
fn looper_record_overdub_undo() {
    let mut lp = Looper::new();
    let _ = lp.set_buffer(vec![0f32; 4 * 10_000].into_boxed_slice());
    lp.action(LoopAction::Cycle); // REC
    for _ in 0..5000 {
        lp.tick(0.25, -0.25);
    }
    lp.action(LoopAction::Cycle); // PLAY
    assert_eq!(lp.state, LoopState::Playing);
    assert_eq!(lp.len, 5000);
    let (l, r) = lp.tick(0.0, 0.0);
    assert!((l - 0.25).abs() < 1e-6 && (r + 0.25).abs() < 1e-6);
    // finish the pass, then overdub one full pass of 0.5
    for _ in 1..5000 {
        lp.tick(0.0, 0.0);
    }
    lp.action(LoopAction::Cycle); // DUB
    for _ in 0..5000 {
        lp.tick(0.5, 0.5);
    }
    lp.action(LoopAction::Cycle); // PLAY
    let (l, _) = lp.tick(0.0, 0.0);
    assert!((l - 0.75).abs() < 1e-3, "base + layer, got {l}");
    lp.action(LoopAction::Undo);
    let (l, _) = lp.tick(0.0, 0.0);
    assert!((l - 0.25).abs() < 1e-6, "undo drops the layer, got {l}");
    lp.action(LoopAction::Clear);
    assert_eq!(lp.tick(0.3, 0.3), (0.0, 0.0));
    assert_eq!(lp.state, LoopState::Empty);
}

#[test]
fn drums_keep_tempo() {
    // 120 BPM metronome: clicks every 0.5 s
    let fs = 48000.0;
    let mut d = haze_dsp::practice::Drums::new(fs);
    let mut onsets = vec![];
    let mut prev = 0f32;
    for i in 0..(fs as usize * 2) {
        let y = d.tick(120.0, 0, 0).0.abs();
        if y > 0.05 && prev <= 0.05 && onsets.last().is_none_or(|&o: &usize| i - o > 2000) {
            onsets.push(i);
        }
        prev = y;
    }
    assert_eq!(onsets.len(), 4, "{onsets:?}");
    for w in onsets.windows(2) {
        assert!((w[1] - w[0]).abs_diff(24000) < 50, "{onsets:?}");
    }
}

/// Run `input` through a fresh chain (interface source), mono out (left channel).
fn run_input(p: Arc<Params>, input: &[f32]) -> Vec<f32> {
    p.set(P::Source, 0.0);
    let (mut chain, _h) = Chain::new(48000.0, p, Arc::new(Meters::default()), None);
    let mut out = vec![0f32; input.len()];
    let mut r = vec![0f32; 128];
    for (i, o) in input.chunks(128).zip(out.chunks_mut(128)) {
        chain.process(i, o, &mut r[..i.len()]);
    }
    out
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
}

/// Ground-loop hum measured on a real USB guitar interface: 50 Hz at −32 dBFS plus odd
/// harmonics. Through a crunch amp it used to come out as a constant buzz; the hum notch
/// has to bring it under the gate so the idle output is silent.
#[test]
fn mains_hum_does_not_reach_the_output() {
    let fs = 48000.0;
    let hum: Vec<f32> = (0..(fs as usize * 2))
        .map(|n| {
            let t = n as f32 / fs;
            let w = std::f32::consts::TAU * 50.0 * t;
            0.025 * w.sin() + 0.0025 * (3.0 * w).sin() + 0.0014 * (5.0 * w).sin()
        })
        .collect();
    let p = Arc::new(Params::default());
    p.set(P::AmpVoicing, 3.0);
    p.set(P::AmpGain, 0.7);
    let on = run_input(p.clone(), &hum);
    p.set(P::HumHz, 0.0);
    let off = run_input(p, &hum);
    let tail = fs as usize..;
    let (on, off) = (rms(&on[tail.clone()]), rms(&off[tail]));
    eprintln!(
        "idle hum out: filter off {:.1} dBFS, on {:.1} dBFS",
        20.0 * off.log10(),
        20.0 * (on + 1e-9).log10()
    );
    assert!(
        off > 0.01,
        "without the filter the hum is audible (sanity): {off}"
    );
    assert!(
        on < off * 0.01,
        "hum filter must cut the idle buzz by 40 dB: {on} vs {off}"
    );
}

/// Low E (82.4 Hz) sits between the 50 and 100 Hz notches: it must pass nearly untouched.
#[test]
fn hum_filter_keeps_guitar_notes() {
    let fs = 48000.0;
    let note: Vec<f32> = (0..fs as usize)
        .map(|n| 0.3 * (std::f32::consts::TAU * 82.4 * n as f32 / fs).sin())
        .collect();
    let mut f = haze_dsp::blocks::HumFilter::new(fs);
    let y: Vec<f32> = note.iter().map(|x| f.tick(*x, 50.0)).collect();
    let loss = 20.0 * (rms(&y[24000..]) / rms(&note[24000..])).log10();
    assert!(loss > -1.0, "E2 loses {loss:.2} dB");
}

/// Engine start must not blast: the output gain starts where the settings are, not at 0 dB.
#[test]
fn engine_start_has_no_blast() {
    let fs = 48000.0;
    let p = Arc::new(Params::default());
    p.set(P::OutGainDb, -40.0);
    p.set(P::Source, 1.0);
    let (mut chain, _h) = Chain::new(fs, p, Arc::new(Meters::default()), None);
    let mut peak_first = 0f32;
    let mut peak_steady = 0f32;
    let (mut l, mut r) = (vec![0f32; 128], vec![0f32; 128]);
    let silence = vec![0f32; 128];
    for blk in 0..(fs as usize * 4 / 128) {
        chain.process(&silence, &mut l, &mut r);
        let pk = l.iter().chain(r.iter()).fold(0f32, |a, x| a.max(x.abs()));
        if blk < 100 {
            peak_first = peak_first.max(pk);
        } else {
            peak_steady = peak_steady.max(pk);
        }
    }
    assert!(
        peak_first <= peak_steady * 1.5 + 1e-4,
        "start-up peak {peak_first} vs steady {peak_steady}"
    );
}

/// A cheap USB interface as measured: hum plus hiss at −52 dBFS. The patch gate threshold
/// (−62 dB) sits under that; the adaptive floor must close the gate between notes and still
/// let a plucked note through.
#[test]
fn noisy_interface_gate_closes_between_notes() {
    let fs = 48000.0;
    let mut seed = 0x1234_5678u32;
    let mut noise = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed as f32 / u32::MAX as f32 - 0.5) * 2.0
    };
    let n = fs as usize * 4;
    let pluck_at = fs as usize * 3;
    let input: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / fs;
            let hum = 0.025 * (std::f32::consts::TAU * 50.0 * t).sin();
            let hiss = 0.0035 * noise();
            let note = if i >= pluck_at {
                let tt = (i - pluck_at) as f32 / fs;
                0.1 * (-tt * 3.0).exp() * (std::f32::consts::TAU * 110.0 * tt).sin()
            } else {
                0.0
            };
            hum + hiss + note
        })
        .collect();
    let p = Arc::new(Params::default());
    p.set(P::AmpVoicing, 4.0);
    p.set(P::AmpGain, 0.8);
    p.set(P::GateThreshDb, -62.0);
    let out = run_input(p, &input);
    let idle = rms(&out[..pluck_at]);
    let played = rms(&out[pluck_at..pluck_at + fs as usize / 4]);
    eprintln!(
        "idle {:.1} dBFS, note {:.1} dBFS",
        20.0 * (idle + 1e-9).log10(),
        20.0 * played.log10()
    );
    assert!(idle < 1e-4, "idle output must be silent: {idle}");
    assert!(played > 0.05, "the note must come through: {played}");
}

/// Every reverb type has to die out once the input stops. The patch below is a real one
/// (from the PC engine's debug log): Shimmer used to feed its pitch-shifted tail into all
/// eight FDN lines on top of the unitary mix, a loop gain of ~1.7; the output grew 60 dB a
/// second, squealed, then overflowed to inf.
#[test]
fn reverb_tails_decay_for_every_type() {
    let fs = 48000.0;
    for ty in [1, 3, 4, 5, 6] {
        let p = Arc::new(Params::default());
        for (k, v) in [
            // a fixed input level: the leveller would change it while the test measures
            (P::InputAuto, 0.0),
            (P::GateOn, 0.0),
            (P::AmpVoicing, 2.0),
            (P::AmpGain, 0.525),
            (P::AmpBass, 0.47),
            (P::AmpMid, 0.7),
            (P::AmpTreble, 0.3),
            (P::AmpPresence, 0.58),
            (P::AmpMaster, 0.55),
            (P::AmpSag, 0.25),
            (P::CabIr, 1.0),
            (P::DriveOn, 1.0),
            (P::DriveModel, 1.0),
            (P::DriveAmt, 1.0),
            (P::DelayOn, 1.0),
            (P::DelayMs, 400.0),
            (P::DelayFeedback, 0.288),
            (P::DelayMix, 0.32),
            (P::DelayType, 1.0),
            (P::ReverbOn, 1.0),
            (P::ReverbType, ty as f32),
            (P::ReverbTime, 7.4),
            (P::ReverbMix, 0.423),
            (P::Delay2On, 1.0),
            (P::Delay2Type, 6.0),
            (P::Delay2Feedback, 0.53),
            (P::Delay2Mix, 0.66),
        ] {
            p.set(k, v);
        }
        // 2 s of loud strumming-like noise bursts, then 20 s of silence
        let mut seed = 0x9e37_79b9u32;
        let input: Vec<f32> = (0..(fs as usize * 22))
            .map(|i| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                if i < fs as usize * 2 {
                    0.3 * (seed as f32 / u32::MAX as f32 - 0.5)
                } else {
                    0.0
                }
            })
            .collect();
        let out = run_input(p, &input);
        assert!(
            out.iter().all(|x| x.is_finite()),
            "type {ty}: non-finite output"
        );
        let s = fs as usize;
        let during = rms(&out[s..2 * s]);
        let early = rms(&out[2 * s..3 * s]);
        let late = rms(&out[20 * s..22 * s]);
        // a runaway saturates the limiter (and the NaN guard would later wipe it): the tail
        // has to be quieter than the playing that fed it
        // (a runaway sits at or above the playing level; a healthy 7.4 s tail with two
        // feedback delays on top measures −6 dB here, since cubic delay reads stopped
        // darkening every repeat: 0.6 = −4.4 dB keeps a margin both ways)
        assert!(
            early < during * 0.6,
            "type {ty}: tail louder than the input ({early} vs {during})"
        );
        eprintln!(
            "reverb {ty}: 1 s after the input {:.1} dBFS, 18 s after {:.1} dBFS",
            20.0 * (early + 1e-12).log10(),
            20.0 * (late + 1e-12).log10()
        );
        assert!(
            late < early * 0.01,
            "type {ty}: tail must decay by 40 dB ({early} → {late})"
        );
    }
}

/// Measured on the user's interface: input 1 carries only steady hum (−27 dBFS), the guitar
/// arrives on input 2 at −41 dBFS and rings out. The picker must move to input 2, and must
/// stay on input 1 when the guitar is there (hum included) and input 2 is silent.
#[test]
fn input_channel_follows_the_guitar() {
    use haze_dsp::engine::ChannelPick;
    let fs = 48000.0;
    let hum = |i: usize| 0.045 * (std::f32::consts::TAU * 50.0 * i as f32 / fs).sin();
    let pluck = |i: usize| {
        // a note every 2 s, −41 dBFS peak, 1.5 s decay
        let t = (i % (2 * fs as usize)) as f32 / fs;
        0.009 * (-t * 3.0).exp() * (std::f32::consts::TAU * 196.0 * t).sin()
    };
    let run = |a: &dyn Fn(usize) -> f32, b: &dyn Fn(usize) -> f32| {
        let mut p = ChannelPick::new(fs);
        let mut ch = 0;
        for blk in 0..(fs as usize * 6 / 256) {
            ch = p.update((blk * 256..blk * 256 + 256).map(|i| (a(i), b(i))));
        }
        ch
    };
    assert_eq!(
        run(&hum, &pluck),
        1,
        "guitar on input 2 next to a humming input 1"
    );
    assert_eq!(
        run(&|i| hum(i) + 4.0 * pluck(i), &|_| 0.0),
        0,
        "guitar (with hum) on input 1, input 2 silent"
    );
    assert_eq!(run(&|_| 0.0, &|_| 0.0), 0, "silence: stay on input 1");
    // seen live: guitar at −22 dBFS on input 1 over −27 dBFS hum, input 2 silent (−76) but
    // catching −30 dB of crosstalk from it
    let noise = |i: usize| 1.5e-4 * ((i as f32 * 12.9898).sin() * 43758.547).fract();
    assert_eq!(
        run(&|i| hum(i) + 4.0 * pluck(i), &|i| noise(i)
            + 0.03 * 4.0 * pluck(i)),
        0,
        "crosstalk on input 2 must not win"
    );
}

#[test]
fn studio_swaps_and_edits_do_not_allocate_or_free_on_audio_thread() {
    use haze_dsp::rack::{Block, Kind, Rack};
    let (mut chain, mut h) = Chain::new(
        48000.0,
        Arc::new(Params::default()),
        Arc::new(Meters::default()),
        None,
    );
    let mut blocks = [
        Block::new(1, Kind::Delay),
        Block::new(2, Kind::Reverb),
        Block::new(3, Kind::Eq),
        Block {
            pre: true,
            ..Block::new(4, Kind::Drive)
        },
    ];
    for ms in [50, 80, 120] {
        blocks[0].values[0] = ms;
        assert!(h
            .cmds
            .push(Cmd::SetRack(Rack::prepare(48000.0, &blocks)))
            .is_ok());
        blocks[1].values[2] = 50;
        assert!(h.cmds.push(Cmd::EditRackBlock(blocks[1])).is_ok());
    }
    for voicing in [-1, 3] {
        let settings = haze_dsp::dual::Settings {
            voicing,
            ..Default::default()
        };
        let branch = haze_dsp::dual::Branch::new(48000.0, settings, [true; 2], None, None);
        assert!(h.cmds.push(Cmd::SetDual(Some(Box::new(branch)))).is_ok());
        assert!(h.cmds.push(Cmd::EditDual(settings, [true, false])).is_ok());
        let shape = haze_dsp::conv::CabShape {
            mics: [haze_dsp::conv::MicPos::at(70, 20); 2],
            ..Default::default()
        };
        // the clean DI has no cabinet: the response comes straight back
        let ir = haze_dsp::dual::Branch::response(48000.0, &settings, true, None, &shape)
            .unwrap()
            .0;
        assert!(h.cmds.push(Cmd::SetDualIr(Box::new(ir))).is_ok());
    }
    assert!(h.cmds.push(Cmd::SetDual(None)).is_ok());
    let mut left = [0.0; 128];
    let mut right = [0.0; 128];
    let before = events();
    ARMED.with(|a| a.set(true));
    for _ in 0..64 {
        chain.process(&[0.01; 128], &mut left, &mut right);
    }
    ARMED.with(|a| a.set(false));
    assert_eq!(events(), before);
    // three racks, the replaced branch, the removed one and two cabinet responses
    assert_eq!(std::iter::from_fn(|| h.trash.pop().ok()).count(), 7);
}

/// Every effect of the rack, on, turned and off, at the sample rates of common interfaces.
#[test]
fn rack_effects_do_not_allocate_on_audio_thread() {
    use haze_dsp::rack::{Block, Kind, Rack};
    for fs in [44100.0, 96000.0] {
        for kind in Kind::ALL {
            for &(model, name) in kind.models() {
                let mut block = Block::new(1, kind);
                block.set_model(model);
                let mut rack = Rack::prepare(fs, &[block]);
                let before = events();
                ARMED.with(|a| a.set(true));
                let mut top = 0f32;
                for i in 0..8000 {
                    let x = (i as f32 * 0.03).sin();
                    let (l, r) = rack.tick(x, -x);
                    top = top.max(l.abs()).max(r.abs());
                }
                ARMED.with(|a| a.set(false));
                assert_eq!(events(), before, "{name} at {fs}");
                assert!(top.is_finite() && top < 60.0, "{name} at {fs}: {top}");
            }
        }
    }
}

/// Blocks dragged to new places while playing, with everything on and two amps.
#[test]
fn reordering_does_not_allocate_or_free_on_audio_thread() {
    use haze_dsp::rack::{Block, Kind, Rack};
    use haze_dsp::{Fx, Route, Seg, Unit};
    let params = Arc::new(Params::default());
    everything_on(&params);
    params.set(P::ModSlot, 1.0);
    let (mut chain, mut h) = Chain::new(48000.0, params.clone(), Arc::new(Meters::default()), None);
    let blocks = [Block::new(1, Kind::Delay), Block::new(2, Kind::Drive)];
    let units: Vec<Unit> = Fx::ALL
        .map(Unit::Fx)
        .into_iter()
        .chain([Unit::Rack(1), Unit::Rack(2)])
        .collect();
    let settings = haze_dsp::dual::Settings::default();
    let branch = haze_dsp::dual::Branch::new(48000.0, settings, [true; 2], None, None);
    assert!(h.cmds.push(Cmd::SetDual(Some(Box::new(branch)))).is_ok());
    let (mut left, mut right) = ([0.0; 128], [0.0; 128]);
    let mut swaps = 0;
    for round in 0..12 {
        // every unit visits every segment; each fourth swap goes through the fixed order
        let mut route = Route::default();
        let host = |n: usize| haze_dsp::Host::ALL[(round + 3 * n) % 8];
        route.set_forks(
            (0..haze_dsp::SPLITS)
                .map(|n| haze_dsp::Fork {
                    at: host(n),
                    mix: Default::default(),
                    path_a: Vec::new(),
                    path_b: Vec::new(),
                    join: Vec::new(),
                })
                .collect(),
        );
        for (i, u) in units.iter().enumerate() {
            route
                .seg_mut(Seg::ALL[(i + round * 3) % Seg::ALL.len()])
                .push(*u);
        }
        if round % 2 == 0 {
            // the second amp is swapped under whatever stands between it and its cabinet
            let b = haze_dsp::dual::Branch::new(48000.0, settings, [true; 2], None, None);
            assert!(h.cmds.push(Cmd::SetDual(Some(Box::new(b)))).is_ok());
            swaps += 1;
        }
        let route = (round % 4 != 3).then_some(&route);
        let rack = Rack::prepare_routed(48000.0, &blocks, route, &params);
        assert!(h.cmds.push(Cmd::SetRack(rack)).is_ok());
        let edit = Block {
            values: [90, 40, 50],
            ..blocks[0]
        };
        assert!(h.cmds.push(Cmd::EditRackBlock(edit)).is_ok());
        swaps += 1;
        let mix = haze_dsp::PathMix {
            a_level: -3,
            a_pan: -60,
            ..Default::default()
        };
        for n in 0..haze_dsp::SPLITS {
            assert!(h.cmds.push(Cmd::EditSplit(n, mix)).is_ok());
        }
        let before = events();
        ARMED.with(|a| a.set(true));
        for i in 0..16 {
            params.set(P::DelayOn, (i / 8 % 2) as f32);
            params.set(P::ModSlot, (i / 5 % 2) as f32);
            params.set(P::DriveModel, (i % 6) as f32);
            chain.process(&[0.01; 128], &mut left, &mut right);
        }
        ARMED.with(|a| a.set(false));
        assert_eq!(events(), before, "allocator touched in round {round}");
        assert!(left.iter().chain(&right).all(|x| x.is_finite()));
        // the outgoing order comes back to be freed on this side
        while h.trash.pop().is_ok() {
            swaps -= 1;
        }
    }
    assert_eq!(swaps, 0);
}

/// Second copies of preset blocks, edited while they play: nothing is built or freed.
#[test]
fn second_copies_of_blocks_do_not_allocate_on_the_audio_thread() {
    use haze_dsp::rack::Rack;
    use haze_dsp::{Fx, Route, Twin, Unit, TWINS};
    let params = Arc::new(Params::default());
    everything_on(&params);
    let (mut chain, mut h) = Chain::new(48000.0, params.clone(), Arc::new(Meters::default()), None);
    let (mut left, mut right) = ([0.0; 128], [0.0; 128]);
    let mut back = 0;
    for round in 0..Fx::ALL.len() {
        let twins: Vec<Twin> = (0..TWINS)
            .map(|k| {
                let own = Arc::new(Params::default());
                own.copy_from(&params);
                Twin {
                    id: k as u32 + 1,
                    fx: Fx::ALL[(round + k) % Fx::ALL.len()],
                    params: own,
                }
            })
            .collect();
        let route = Route {
            pre: vec![Unit::Rack(1), Unit::Rack(2)],
            main: vec![Unit::Rack(3), Unit::Rack(4)],
            ..Default::default()
        };
        let rack = Rack::prepare_twinned(48000.0, &[], &twins, Some(&route), &params);
        assert!(h.cmds.push(Cmd::SetRack(rack)).is_ok());
        back += 1;
        let before = events();
        ARMED.with(|a| a.set(true));
        for i in 0..32 {
            for t in &twins {
                t.params.set(P::DelayOn, (i / 8 % 2) as f32);
                t.params.set(P::DelayMs, 100.0 + i as f32);
                t.params.set(P::DriveModel, (i % 6) as f32);
                t.params.set(P::ModType, (i % 5) as f32);
            }
            chain.process(&[0.01; 128], &mut left, &mut right);
        }
        ARMED.with(|a| a.set(false));
        assert_eq!(events(), before, "allocator touched in round {round}");
        assert!(left.iter().chain(&right).all(|x| x.is_finite()));
        while h.trash.pop().is_ok() {
            back -= 1;
        }
    }
    assert_eq!(back, 0);
}

/// Room off and the mics at home must not change a single bit of the output, whatever the
/// room size says, also with the default-spot response loaded into the cabinet slot.
#[test]
fn default_mics_and_no_room_change_nothing() {
    let fs = 48000.0;
    let run = |size: f32, reload: bool| {
        let params = Arc::new(Params::default());
        everything_on(&params);
        params.set(P::Source, 0.0);
        params.set(P::RoomMix, 0.0);
        params.set(P::RoomSize, size);
        params.set(P::CabIr, 2.0);
        let (mut chain, mut h) = Chain::new(fs, params, Arc::new(Meters::default()), None);
        if reload {
            let ir = MicPos::default().apply(&builtin_cab(2, fs), 5, fs);
            let ir = Box::new(IrSpectrum::new(&ir, "home"));
            h.cmds.push(Cmd::SetIr(2, ir)).ok().unwrap();
        }
        let mut out = Vec::new();
        for block in 0..300 {
            let input: Vec<f32> = (0..128)
                .map(|i| (((block * 128 + i) as f32) * 0.031).sin() * 0.3)
                .collect();
            let (mut l, mut r) = (vec![0f32; 128], vec![0f32; 128]);
            chain.process(&input, &mut l, &mut r);
            out.extend(l.iter().chain(&r).map(|v| v.to_bits()));
        }
        out
    };
    let plain = run(0.4, false);
    assert!(plain.iter().any(|v| *v != 0));
    // the swap crossfades over 15 ms from the same response: rounding only shows there
    assert!(run(1.0, false) == plain);
    assert!(run(0.4, true)[plain.len() / 2..] == plain[plain.len() / 2..]);
}

fn studio_chain(p: Arc<Params>) -> (Chain, haze_dsp::chain::ChainHandles, Arc<Studio>) {
    let (chain, mut h) = Chain::new(48000.0, p, Arc::new(Meters::default()), None);
    let studio = Arc::new(Studio::new(48000));
    assert!(h.cmds.push(Cmd::SetStudio(studio.clone())).is_ok());
    (chain, h, studio)
}

/// Feed `blocks` blocks of a 220 Hz tone, return the left output.
fn roll(chain: &mut Chain, blocks: usize) -> Vec<f32> {
    let mut out = Vec::new();
    let (mut l, mut r) = ([0f32; 128], [0f32; 128]);
    for b in 0..blocks {
        let inp: [f32; 128] = std::array::from_fn(|i| 0.2 * ((b * 128 + i) as f32 * 0.0288).sin());
        chain.process(&inp, &mut l, &mut r);
        out.extend_from_slice(&l);
    }
    out
}

#[test]
fn recorder_never_allocates_on_the_audio_thread() {
    let p = Arc::new(Params::default());
    everything_on(&p);
    p.set(P::Source, 0.0);
    let (mut chain, _h, studio) = studio_chain(p);
    let (mut l, mut r) = ([0f32; 128], [0f32; 128]);
    let inp = [0.1f32; 128];
    chain.process(&inp, &mut l, &mut r);
    studio.tracks[1].arm.store(true, Relaxed);
    assert!(studio.set_transport(Transport::Record));
    let armed = |chain: &mut Chain, l: &mut [f32], r: &mut [f32]| {
        ARMED.with(|a| a.set(true));
        for _ in 0..200 {
            chain.process(&inp, l, r);
        }
        ARMED.with(|a| a.set(false));
    };
    let before = events();
    armed(&mut chain, &mut l, &mut r); // record two tracks
    studio.set_transport(Transport::Stop);
    armed(&mut chain, &mut l, &mut r);
    studio.rewind();
    studio.overdub.store(true, Relaxed);
    studio.set_transport(Transport::Record);
    armed(&mut chain, &mut l, &mut r); // overdub past the end of the take
    studio.set_transport(Transport::Stop);
    armed(&mut chain, &mut l, &mut r);
    assert!(studio.set_reamp(Some(0)));
    studio.rewind();
    studio.set_transport(Transport::Record);
    armed(&mut chain, &mut l, &mut r); // re-amp
    assert_eq!(events() - before, 0);
    assert!(studio.length() > 0);
}

#[test]
fn recorder_records_plays_reamps_and_exports() {
    let p = Arc::new(Params::default());
    p.set(P::Source, 0.0);
    p.set(P::InputAuto, 0.0);
    let (mut chain, _h, studio) = studio_chain(p);
    roll(&mut chain, 200);
    assert_eq!(studio.length(), 0, "nothing is recorded while stopped");
    assert!(studio.set_transport(Transport::Record));
    let wet = roll(&mut chain, 100);
    studio.set_transport(Transport::Stop);
    roll(&mut chain, 4);
    assert_eq!(studio.state(), Transport::Stop);
    let len = studio.len(0);
    assert_eq!(len, 100 * 128);
    let at = studio.position();
    roll(&mut chain, 4);
    assert_eq!(studio.position(), at, "stopped: the playhead stays");

    // export: the take and its DI
    let dir = std::env::temp_dir().join(format!("haze-studio-{}", std::process::id()));
    let files = studio.export(&dir).unwrap();
    assert_eq!(files.len(), 3);
    let read = |n: &str| -> Vec<f32> {
        let mut w = hound::WavReader::open(dir.join(n)).unwrap();
        w.samples::<f32>().map(Result::unwrap).collect()
    };
    let di = read("track-1-di.wav");
    assert_eq!(di.len(), len);
    assert!(
        (di[300] - 0.2 * (300f32 * 0.0288).sin()).abs() < 1e-6,
        "the DI is the raw input"
    );
    let stem = read("track-1.wav");
    assert_eq!(stem.len(), 2 * len);
    // the stem is as loud as what came out of the speakers (before the limiter)
    let k = 2 * 9000;
    let heard = wet[9000 + haze_dsp::blocks::limiter_latency(48000.0)];
    assert!((stem[k] - heard).abs() < 0.05, "{} {heard}", stem[k]);
    assert_eq!(read("mix.wav"), stem);

    // playback without a guitar: the take is heard, and the transport stops at its end
    let silence = [0f32; 128];
    let (mut l, mut r) = ([0f32; 128], [0f32; 128]);
    let play = |chain: &mut Chain, l: &mut [f32; 128], r: &mut [f32; 128]| {
        let mut peak = 0f32;
        for _ in 0..50 {
            chain.process(&silence, l, r);
            peak = l.iter().fold(peak, |m, x| m.max(x.abs()));
        }
        peak
    };
    play(&mut chain, &mut l, &mut r);
    play(&mut chain, &mut l, &mut r);
    let quiet = play(&mut chain, &mut l, &mut r);
    studio.set_transport(Transport::Play);
    assert!(play(&mut chain, &mut l, &mut r) > quiet + 0.01);
    studio.tracks[0].mute.store(true, Relaxed);
    play(&mut chain, &mut l, &mut r);
    // the end of the take, then 5 ms of fade out
    play(&mut chain, &mut l, &mut r);
    assert_eq!(studio.state(), Transport::Stop);
    assert_eq!(studio.wanted(), Transport::Stop);
    studio.tracks[0].mute.store(false, Relaxed);

    // re-amp through another sound: the wet changes, the DI stays
    assert!(studio.set_reamp(Some(0)));
    studio.rewind();
    assert!(studio.set_transport(Transport::Record));
    play(&mut chain, &mut l, &mut r);
    roll(&mut chain, 60);
    studio.set_transport(Transport::Stop);
    roll(&mut chain, 4);
    studio.export(&dir).unwrap();
    assert_eq!(read("track-1-di.wav")[..len], di[..]);
    assert!(read("track-1.wav")[..2 * len] != stem[..]);

    assert!(studio.clear(0));
    assert_eq!(studio.length(), 0);
    assert!(studio.export(&dir).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

/// Both desks with every channel up, their mics moved and soloed, and the tape at another speed.
#[test]
fn the_desk_and_the_varispeed_do_not_allocate_or_free_on_audio_thread() {
    use haze_dsp::desk::{Desk, Strip};
    use haze_dsp::dual::{Branch, Settings};
    let fs = 48000.0;
    let meters = Arc::new(Meters::default());
    let params = Arc::new(Params::default());
    // the gate holds the first quarter of a second
    params.set(P::GateOn, 0.0);
    let (mut chain, mut h) = Chain::new(fs, params, meters.clone(), None);
    let branch = Branch::new(fs, Settings::default(), [true; 2], None, None);
    let studio = Arc::new(Studio::new(48000));
    studio.set_transport(Transport::Record);
    h.cmds.push(Cmd::SetStudio(studio.clone())).ok().unwrap();
    let dual = Cmd::SetDual(Some(Box::new(branch)));
    h.cmds.push(dual).ok().unwrap();
    let mut desk = Desk {
        room: Strip::at(-3),
        di: Strip::at(-6),
        room_kind: 5,
        ..Desk::default()
    };
    desk.mic1.pan = -60;
    let ir = || {
        let x = MicPos::at(70, 12).apply(&builtin_cab(2, fs), 5, fs);
        Box::new(IrSpectrum::new(&x, "2"))
    };
    for which in 0..2 {
        h.cmds.push(Cmd::SetIrB(which, 0, ir())).ok().unwrap();
        let on = Cmd::SetDesk(which, Some(desk), true, 0);
        h.cmds.push(on).ok().unwrap();
    }
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    let x: Vec<f32> = (0..128).map(|i| 0.2 * (i as f32 * 0.2).sin()).collect();
    let before = events();
    for round in 0..120 {
        match round {
            40 => {
                studio.set_transport(Transport::Play);
                studio.speed.set(0.6);
                studio.pitch.set(3.0);
                studio.looped.store(true, Relaxed);
            }
            60 => {
                desk.room_kind = 7;
                desk.mic1.mute = true;
                let next = Cmd::SetDesk(0, Some(desk), true, 3);
                h.cmds.push(next).ok().unwrap();
            }
            90 => h.cmds.push(Cmd::SetDesk(1, None, false, 0)).ok().unwrap(),
            _ => {}
        }
        ARMED.with(|a| a.set(true));
        chain.process(&x, &mut l, &mut r);
        ARMED.with(|a| a.set(false));
        assert!(l.iter().chain(&r).all(|v| v.is_finite()));
    }
    assert_eq!(events(), before);
    for bank in &meters.desk {
        assert!(Meters::take_peak(&bank[0]) > 0.0 && Meters::take_peak(&bank[6]) > 0.0);
    }
}
