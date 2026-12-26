//! Tone Match measured on the engine itself: a preset is brought to the sound of another one.

use haze_dsp::conv::{builtin_cab, level_by_band, CabShape, IrSpectrum};
use haze_dsp::tonematch::{fit, Listener, Spectrum, ToneMatch, BANDS, LIMIT_DB};
use haze_dsp::{Chain, Cmd, Meters, Params, P};
use std::sync::Arc;

const FS: f32 = 48000.0;

/// Ten seconds of the built-in DI riff through a voicing with cabinet `ir`, heard by a listener.
fn play(voicing: f32, gain: f32, ir: &[f32]) -> Vec<f32> {
    let p = Arc::new(Params::default());
    for (k, v) in [
        (P::Source, 1.0),
        (P::AmpVoicing, voicing),
        (P::AmpGain, gain),
        (P::CabOn, 1.0),
        (P::CabIr, 3.0),
    ] {
        p.set(k, v);
    }
    let (mut c, mut h) = Chain::new(FS, p, Arc::new(Meters::default()), None);
    let ear = Arc::new(Listener::new(FS));
    let spec = IrSpectrum::new(ir, "test");
    assert!(h.cmds.push(Cmd::SetIr(3, Box::new(spec))).is_ok());
    let silence = [0f32; 256];
    let (mut l, mut r) = ([0f32; 256], [0f32; 256]);
    for i in 0.. {
        // the first half second is the engine fading in
        if i == 94 {
            assert!(h.cmds.push(Cmd::Listen(Some(ear.clone()))).is_ok());
        }
        c.process(&silence, &mut l, &mut r);
        if ear.progress() >= 1.0 {
            break;
        }
    }
    ear.samples()
}

fn hear(x: &[f32]) -> Spectrum {
    Spectrum::measure(x, FS).unwrap()
}

fn rms_db(x: &[f32]) -> f32 {
    10.0 * (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).log10()
}

#[test]
fn a_preset_takes_on_the_balance_of_a_recording() {
    let (small, large) = (builtin_cab(0, FS), builtin_cab(2, FS));
    // the "recording": another amp, other gain, another cabinet, 9 dB louder
    let recording: Vec<f32> = play(5.0, 0.7, &large).iter().map(|v| v * 2.8).collect();
    let wanted = hear(&recording);
    let before = play(3.0, 0.4, &small);
    let own = hear(&before);
    let m = fit(&own, &wanted, None, "riff.wav");
    assert!(m.valid());
    let after = play(3.0, 0.4, &m.apply(&small, FS));
    let (was, now) = (own.distance(&wanted), hear(&after).distance(&wanted));
    println!("largest/mean difference: {was:.1?} dB before, {now:.1?} dB after");
    assert!(now.1 < 1.0 && now.1 < was.1 * 0.5, "{was:?} {now:?}");
    let level = rms_db(&after) - rms_db(&before);
    assert!(level.abs() < 1.5, "level moved by {level} dB");

    // a second round while the curve is heard keeps it and closes in
    let again = fit(&hear(&after), &wanted, Some(&m), "riff.wav");
    let third = hear(&play(3.0, 0.4, &again.apply(&small, FS))).distance(&wanted);
    println!("after a second round: {third:.1?} dB");
    assert!(third.1 <= now.1 + 0.1, "{now:?} {third:?}");
}

#[test]
fn the_same_sound_needs_no_curve() {
    let s = hear(&play(3.0, 0.4, &builtin_cab(1, FS)));
    assert_eq!(fit(&s, &s, None, "").bands, [0; BANDS]);
}

#[test]
fn silence_and_a_click_are_no_measurement() {
    let mut x = vec![0f32; 480_000];
    assert!(Spectrum::measure(&x, FS).is_err());
    x[2000] = 1.0;
    assert!(Spectrum::measure(&x, FS).is_err());
    assert!(Spectrum::measure(&[], FS).is_err());
}

#[test]
fn the_curve_is_bounded_and_can_be_turned_down() {
    let ir = builtin_cab(1, FS);
    let mut m = ToneMatch {
        bands: std::array::from_fn(|i| if i % 2 == 0 { 120 } else { -120 }),
        amount: 100,
        name: String::new(),
    };
    assert!(m.valid());
    let x = m.apply(&ir, FS);
    assert!(x.iter().all(|v| v.is_finite()) && x.len() > ir.len());
    m.amount = 0;
    assert_eq!(m.apply(&ir, FS), ir);
    m.bands[3] = (LIMIT_DB * 10.0) as i16 + 1;
    assert!(!m.valid());
    // another rate gives the same curve: a mid band rises by what it says
    let flat = ToneMatch {
        bands: [60; BANDS],
        amount: 50,
        name: String::new(),
    };
    for fs in [44100.0, 96000.0] {
        let mut a = builtin_cab(1, fs);
        level_by_band(&mut a, fs);
        let b = CabShape {
            tone: Some(flat.clone()),
            ..Default::default()
        }
        .apply(&a, fs);
        let e = |x: &[f32]| x.iter().map(|v| v * v).sum::<f32>();
        let db = 10.0 * (e(&b) / e(&a)).log10();
        assert!((db - 3.0).abs() < 0.3, "{db} dB at {fs}");
    }
}

mod cabinets {
    use super::*;
    use haze_dsp::cabfind::{find, is_cabinet, Found, Now, Setup};
    use haze_dsp::conv::{CabMix, MicPos};
    use haze_dsp::tonematch::Power;

    /// Cabinets that differ: the built-in ones, and each with a dip of its own.
    fn library() -> Vec<Vec<f32>> {
        let mut all: Vec<Vec<f32>> = (0..3).map(|k| builtin_cab(k, FS)).collect();
        for k in 0..3 {
            let m = ToneMatch {
                bands: std::array::from_fn(|i| if i / 4 == k + 1 { -90 } else { 20 }),
                amount: 100,
                name: String::new(),
            };
            let mut x = m.apply(&all[k], FS);
            level_by_band(&mut x, FS);
            all.push(x);
        }
        all
    }

    fn now(a: usize) -> Now {
        Now {
            setup: Setup {
                a,
                b: None,
                mics: [MicPos::default(); 2],
            },
            solo: 0,
            tone: None,
            built_in: false,
        }
    }

    fn played(list: &[Vec<f32>], s: &Setup, tone: Option<ToneMatch>) -> Vec<f32> {
        let shape = CabShape {
            mics: s.mics,
            second: s.b.map(|(m, i)| (m, i.map(|i| list[i].clone()))),
            solo: 0,
            tone,
            desk: None,
        };
        shape.apply(&list[s.a], FS)
    }

    fn look(list: &[Vec<f32>], now: &Now, wanted: &[f32]) -> Found {
        let own = play(3.0, 0.4, &played(list, &now.setup, now.tone.clone()));
        let own = Power::measure(&own, FS).unwrap();
        find(&own, &hear(wanted), list, now, FS, "riff.wav")
    }

    #[test]
    fn the_cabinet_of_the_recording_is_found() {
        let list = library();
        for right in [0, 4, 5] {
            let recording = play(3.0, 0.4, &list[right]);
            let f = look(&list, &now(2), &recording);
            assert_eq!(f.setup, now(right).setup, "{right}");
            assert!(f.cabinet < 0.3 && f.was > 1.0, "{} {}", f.was, f.cabinet);
        }
        // the one that plays is the right one: it stays
        let f = look(&list, &now(2), &play(3.0, 0.4, &list[2]));
        assert_eq!(f.setup, now(2).setup);
    }

    #[test]
    fn a_blend_beats_the_curve_alone_and_plays_as_predicted() {
        let list = library();
        let mix = CabMix {
            a: -8,
            b: -3,
            ..Default::default()
        };
        let blend = Setup {
            a: 1,
            b: Some((mix, Some(3))),
            mics: [MicPos::at(60, 5), MicPos::at(30, 10)],
        };
        // another amp and other gain than the preset has
        let recording = play(5.0, 0.6, &played(&list, &blend, None));
        let wanted = hear(&recording);
        let start = now(0);
        let before = play(3.0, 0.4, &list[0]);
        let old = fit(&hear(&before), &wanted, None, "");
        let old = hear(&play(3.0, 0.4, &old.apply(&list[0], FS))).distance(&wanted);
        let f = look(&list, &start, &recording);
        let bare = hear(&play(3.0, 0.4, &played(&list, &f.setup, None))).distance(&wanted);
        let after = play(3.0, 0.4, &played(&list, &f.setup, Some(f.tone.clone())));
        let new = hear(&after).distance(&wanted);
        println!(
            "was {:.2}, curve alone {:.2}, cabinet alone {:.2} (predicted {:.2}), both {:.2}: {:?}",
            f.was, old.1, bare.1, f.cabinet, new.1, f.setup
        );
        assert!((bare.1 - f.cabinet).abs() < 0.2, "the prediction is off");
        assert!(new.1 <= old.1 + 0.05 && f.cabinet < f.was);
        let level = rms_db(&after) - rms_db(&before);
        assert!(level.abs() < 2.0, "level moved by {level} dB");
    }

    #[test]
    fn a_built_in_cabinet_never_becomes_mic_b_and_echoes_do_not_pair() {
        let mut list = library();
        list.truncate(2);
        // the second one starts 20 ms late
        list[1].splice(0..0, vec![0.0; 960]);
        let mut n = now(0);
        n.built_in = true;
        let recording = play(5.0, 0.6, &library()[4]);
        let f = look(&list, &n, &recording);
        assert!(f.setup.b.is_none_or(|(_, i)| i.is_none()), "{:?}", f.setup);
        assert!(!is_cabinet(&list[1], FS), "it adds 20 ms of latency");
        assert!(is_cabinet(&list[0], FS));
        let room: Vec<f32> = (0..48000)
            .map(|i| (i as f32 * 12.9898).sin() * (-(i as f32) / 9000.0).exp())
            .collect();
        assert!(!is_cabinet(&room, FS) && !is_cabinet(&[0.0; 64], FS));
    }

    /// `HAZE_IRS=<folder> cargo test -p haze-dsp --release --test tonematch real -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn a_real_library() {
        let dir = std::env::var("HAZE_IRS").expect("HAZE_IRS");
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "wav"))
            .collect();
        files.sort();
        let t = std::time::Instant::now();
        let mut names = vec![];
        let mut list = vec![];
        for f in &files {
            let mut x = haze_dsp::conv::load_wav(f, FS, Some(96_000)).unwrap();
            if is_cabinet(&x, FS) {
                x.truncate(8192);
                level_by_band(&mut x, FS);
                names.push(f.file_stem().unwrap().to_string_lossy().into_owned());
                list.push(x);
            }
        }
        println!(
            "{} of {} are cabinets, {:?}",
            list.len(),
            files.len(),
            t.elapsed()
        );
        // each one in turn is the unknown cabinet of a recording made with another amp
        let (mut a, mut b, mut c, mut same) = (0.0, 0.0, 0.0, 0);
        for right in 0..list.len() {
            let wanted = hear(&play(5.0, 0.6, &list[right]));
            let start = (right + 1) % list.len();
            let own = Power::measure(&play(3.0, 0.4, &list[start]), FS).unwrap();
            let old = fit(own.spectrum(), &wanted, None, "").apply(&list[start], FS);
            let old = hear(&play(3.0, 0.4, &old)).distance(&wanted).1;
            let t = std::time::Instant::now();
            let f = find(&own, &wanted, &list, &now(start), FS, "");
            let took = t.elapsed();
            let new = played(&list, &f.setup, Some(f.tone.clone()));
            let new = hear(&play(3.0, 0.4, &new)).distance(&wanted).1;
            println!(
                "{:.2} dB, curve {old:.2}, cabinet {:.2}, both {new:.2}, {took:?}\n   {}\n   {} + {:?}",
                f.was,
                f.cabinet,
                names[right],
                names[f.setup.a],
                f.setup.b.map(|(_, i)| i.map(|i| &names[i]))
            );
            a += f.was;
            b += old;
            c += new;
            same += (f.setup.a == right || f.setup.b.is_some_and(|x| x.1 == Some(right))) as i32;
        }
        let n = list.len() as f32;
        println!(
            "mean {:.2}, curve {:.2}, both {:.2}, right one used {same}",
            a / n,
            b / n,
            c / n
        );
    }
}
