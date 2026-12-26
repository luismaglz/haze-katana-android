//! The user's own order of the blocks (`board.rs`).
mod common;

use common::*;
use haze_dsp::chain::{Chain, ChainHandles, Cmd};
use haze_dsp::dual::{Branch, Settings};
use haze_dsp::rack::{Block, Kind, Rack};
use haze_dsp::{
    di::builtin_riff, EqKey, Fork, Fx, Host, Meters, Params, PathMix, Route, Seg, Split, Twin,
    Unit, P, SPLITS,
};
use std::sync::Arc;

fn fork(at: Host) -> Fork {
    Fork {
        at,
        mix: PathMix::default(),
        path_a: Vec::new(),
        path_b: Vec::new(),
        join: Vec::new(),
    }
}

/// Both sides of a render with the second amp on from the start, A left and B right.
fn with_amps(p: &Arc<Params>, route: &Route, input: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let (mut c, mut h) = start(p);
    send(&mut h, &[], Some(route), p);
    let s = Settings {
        a_pan: -100,
        b_pan: 100,
        ..Default::default()
    };
    let branch = Branch::new(FS, s, [true; 2], None, None);
    assert!(h.cmds.push(Cmd::SetDual(Some(Box::new(branch)))).is_ok());
    let (l, r) = run(&mut c, input, |_| {});
    (l[4800..].to_vec(), r[4800..].to_vec())
}

/// The fixed order as a route: everything in front except the time effects.
fn usual() -> Route {
    Route {
        pre: [Fx::Gate, Fx::Mod, Fx::Fx, Fx::Booster]
            .map(Unit::Fx)
            .to_vec(),
        a2: [Fx::Eq, Fx::Eq2].map(Unit::Fx).to_vec(),
        main: [Fx::Delay, Fx::Delay2, Fx::Reverb].map(Unit::Fx).to_vec(),
        ..Default::default()
    }
}

fn start(p: &Arc<Params>) -> (Chain, ChainHandles) {
    Chain::new(FS, p.clone(), Arc::new(Meters::default()), None)
}

fn send(h: &mut ChainHandles, blocks: &[Block], route: Option<&Route>, p: &Params) {
    let rack = Rack::prepare_routed(FS, blocks, route, p);
    assert!(h.cmds.push(Cmd::SetRack(rack)).is_ok());
}

/// Render `input` with `route` in place from the start.
fn render(p: &Arc<Params>, blocks: &[Block], route: Option<&Route>, input: &[f32]) -> Vec<f32> {
    let (mut c, mut h) = start(p);
    if let Some(r) = route {
        send(&mut h, blocks, Some(r), p);
    } else {
        assert!(h.cmds.push(Cmd::SetRack(Rack::prepare(FS, blocks))).is_ok());
    }
    let (l, r) = run(&mut c, input, |_| {});
    l.into_iter().chain(r).collect()
}

fn pedals() -> Arc<Params> {
    let p = clean_params();
    for (k, v) in [
        (P::DriveOn, 1.0),
        (P::DriveModel, 1.0),
        (P::DriveAmt, 0.6),
        (P::DelayOn, 1.0),
        (P::DelayMs, 180.0),
        (P::ReverbOn, 1.0),
        (P::CabOn, 1.0),
        (P::OutGainDb, -18.0),
        (P::AmpVoicing, 2.0),
        (P::AmpGain, 0.4),
        (P::ModOn, 1.0),
        (P::ModPre, 1.0),
    ] {
        p.set(k, v);
    }
    p.set_i(Params::eq(0, EqKey::On), 1.0);
    p.set_i(Params::eq(0, EqKey::V(4)), 6.0);
    p
}

/// Level of the difference re the level of `a`, dB.
fn difference(a: &[f32], b: &[f32]) -> f64 {
    let d: Vec<f32> = a.iter().zip(b).map(|(a, b)| a - b).collect();
    db(rms(&d) / rms(a))
}

#[test]
fn no_route_renders_bit_for_bit_like_the_fixed_order() {
    let riff = &builtin_riff(FS)[..96000];
    let blocks = [
        Block {
            pre: true,
            ..Block::new(1, Kind::Drive)
        },
        Block::new(2, Kind::Delay),
    ];
    let p = pedals();
    let plain = render(&p, &blocks, None, riff);
    // routes sent and withdrawn before the chain first runs a sample leave no trace either
    let (mut c, mut h) = start(&p);
    send(&mut h, &blocks, None, &p);
    let (l, r) = run(&mut c, riff, |_| {});
    let again: Vec<f32> = l.into_iter().chain(r).collect();
    assert!(plain
        .iter()
        .zip(&again)
        .all(|(a, b)| a.to_bits() == b.to_bits()));
}

#[test]
fn the_usual_order_as_a_route_sounds_like_the_fixed_one() {
    // the new order fades in while nothing plays yet
    let mut riff = vec![0.0; 4800];
    riff.extend(&builtin_riff(FS)[..96000]);
    let riff = &riff;
    let p = pedals();
    let block = Block {
        pre: true,
        ..Block::new(7, Kind::Compressor)
    };
    let fixed = render(&p, &[block], None, riff);
    let mut route = usual();
    route.pre.push(Unit::Rack(7));
    let routed = render(&p, &[block], Some(&route), riff);
    let d = difference(&fixed, &routed);
    println!("difference {d:.1} dB");
    assert!(d < -60.0, "{d}");
}

#[test]
fn moving_a_block_changes_the_sound() {
    let riff = &builtin_riff(FS)[..96000];
    let p = pedals();
    let base = render(&p, &[], Some(&usual()), riff);
    for (unit, to) in [
        (Fx::Delay, Seg::Pre),
        (Fx::Reverb, Seg::Pre),
        (Fx::Reverb, Seg::Loop),
        (Fx::Booster, Seg::Main),
        (Fx::Booster, Seg::Loop),
        (Fx::Mod, Seg::Main),
        (Fx::Eq, Seg::Pre),
    ] {
        let mut route = usual();
        let (s, i) = route.find(Unit::Fx(unit)).unwrap();
        let u = route.seg_mut(s).remove(i);
        route.seg_mut(to).push(u);
        assert!(route.valid());
        let moved = render(&p, &[], Some(&route), riff);
        assert!(moved.iter().all(|v| v.is_finite()));
        let (d, level) = (difference(&base, &moved), db(rms(&moved) / rms(&base)));
        println!("{unit:?} to {to:?}: difference {d:.1} dB, level {level:+.1} dB");
        assert!(d > -30.0, "{unit:?} to {to:?}: {d}");
        assert!(level.abs() < 12.0, "{unit:?} to {to:?}: {level}");
    }
}

/// Every reorder while playing: the 4 kHz high-passed output around the swap, over the same
/// measure in steady state before and after.
#[test]
fn reordering_does_not_click() {
    let x = sine(196.0, 0.1, 48000 * 3);
    let drive = Block::new(1, Kind::Drive);
    let mut moved = usual();
    moved.pre = [Fx::Booster, Fx::Gate, Fx::Fx, Fx::Mod, Fx::Reverb]
        .map(Unit::Fx)
        .to_vec();
    moved.lp = vec![Unit::Fx(Fx::Eq)];
    moved.a2 = vec![Unit::Rack(1)];
    moved.main = [Fx::Delay2, Fx::Delay].map(Unit::Fx).to_vec();
    let mut usual_rack = usual();
    usual_rack.main.push(Unit::Rack(1));
    for (name, from, to) in [
        ("fixed to route", None, Some(&moved)),
        ("fixed to usual", None, Some(&usual_rack)),
        ("route to fixed", Some(&moved), None),
        ("route to route", Some(&usual_rack), Some(&moved)),
    ] {
        for gate in [0.0, 1.0] {
            let p = clean_params();
            p.set(P::GateOn, gate);
            p.set(P::DriveOn, 1.0);
            p.set(P::DriveAmt, 0.1);
            p.set_i(Params::eq(0, EqKey::On), 1.0);
            p.set_i(Params::eq(0, EqKey::V(4)), 3.0);
            let (mut c, mut h) = start(&p);
            send(&mut h, &[drive], from, &p);
            let at = 72000 / BLOCK;
            let (l, _) = run(&mut c, &x, |b| {
                if b == at {
                    send(&mut h, &[drive], to, &p);
                }
            });
            let t = at * BLOCK;
            let hp = highpass(&l, 4000.0);
            let burst = db(peak(&hp[t - 64..t + 2400]) / peak(&l));
            let steady =
                db(peak(&hp[t - 14400..t - 2400]).max(peak(&hp[t + 7200..t + 19200])) / peak(&l));
            // the gate must not close, and no gap may open, while blocks are rebuilt
            let quiet = l[t - 480..t + 9600]
                .chunks(480)
                .map(|w| db(rms(w) / rms(&l[t - 9600..t])))
                .fold(0.0, f64::min);
            println!("{name}, gate {gate}: {burst:.1} (steady {steady:.1}), lowest {quiet:.1} dB");
            assert!(burst < (steady + 3.0).max(-65.0), "{name}: {burst}");
            assert!(quiet > -12.0, "{name}: {quiet}");
        }
    }
}

/// A returning fixed order must not replay what its delays held when it was last heard.
#[test]
fn the_fixed_order_comes_back_with_clean_delays() {
    let p = clean_params();
    p.set(P::DelayOn, 1.0);
    p.set(P::DelayMs, 400.0);
    p.set(P::DelayFeedback, 0.9);
    p.set(P::ReverbOn, 1.0);
    let (mut c, mut h) = start(&p);
    let mut x = sine(300.0, 0.2, 48000);
    x.extend(vec![0.0; 48000 * 2]);
    let empty = Route::default();
    let (l, _) = run(&mut c, &x, |b| match b * BLOCK / 48000 {
        1 if b == 48000usize.div_ceil(BLOCK) => send(&mut h, &[], Some(&empty), &p),
        2 if b == 96000usize.div_ceil(BLOCK) => send(&mut h, &[], None, &p),
        _ => {}
    });
    let after = peak(&l[96000 + 2 * BLOCK..]);
    assert!(peak(&l[..48000]) > 0.01);
    assert!(after < 1e-4, "{after}");
}

#[test]
fn every_block_plays_in_every_segment() {
    let riff = &builtin_riff(FS)[..36000];
    let p = pedals();
    p.set(P::GateOn, 1.0);
    p.set(P::Delay2On, 1.0);
    p.set(P::CompOn, 1.0);
    p.set(P::CompSlot, 1.0);
    p.set_i(Params::eq(1, EqKey::On), 1.0);
    for unit in Fx::ALL.map(Unit::Fx).into_iter().chain([Unit::Rack(3)]) {
        for seg in Seg::ALL {
            let mut route = Route::default();
            let n = seg.fork().map_or(0, |n| n + 1);
            route.set_forks(vec![fork(Host::Main); n]);
            route.seg_mut(seg).push(unit);
            assert!(route.valid());
            let (mut c, mut h) = start(&p);
            let block = Block::new(3, Kind::Compressor);
            send(&mut h, &[block], Some(&route), &p);
            let branch = Branch::new(FS, Settings::default(), [true; 2], None, None);
            assert!(h.cmds.push(Cmd::SetDual(Some(Box::new(branch)))).is_ok());
            let (l, r) = run(&mut c, riff, |_| {});
            let level = rms(&l[24000..]).min(rms(&r[24000..]));
            assert!(
                l.iter().chain(&r).all(|v| v.is_finite()) && level > 1e-4,
                "{unit:?} in {seg:?}: {level}"
            );
        }
    }
}

/// Only side B hears what is in front of amp B, and stereo effects stay stereo behind it.
#[test]
fn the_two_amp_lines_are_separate() {
    let riff = &builtin_riff(FS)[..48000];
    let p = pedals();
    let sides = |route: &Route| {
        let (mut c, mut h) = start(&p);
        send(&mut h, &[], Some(route), &p);
        let s = Settings {
            a_pan: -100,
            b_pan: 100,
            ..Default::default()
        };
        let branch = Branch::new(FS, s, [true; 2], None, None);
        assert!(h.cmds.push(Cmd::SetDual(Some(Box::new(branch)))).is_ok());
        // past the fade in of the second amp, where A still plays in the middle
        let (l, r) = run(&mut c, riff, |_| {});
        (l[4800..].to_vec(), r[4800..].to_vec())
    };
    let bare = sides(&Route::default());
    let b1 = sides(&Route {
        b1: vec![Unit::Fx(Fx::Booster)],
        ..Default::default()
    });
    let b2 = sides(&Route {
        b2: vec![Unit::Fx(Fx::Reverb)],
        ..Default::default()
    });
    let a1 = sides(&Route {
        a1: vec![Unit::Fx(Fx::Booster)],
        ..Default::default()
    });
    assert!(bare.0 == b1.0, "b1");
    assert!(bare.0 == b2.0, "b2");
    assert!(bare.1 == a1.1, "a1");
    assert!(difference(&bare.1, &b1.1) > -30.0);
    assert!(difference(&bare.1, &b2.1) > -40.0);
    assert!(difference(&bare.0, &a1.0) > -30.0);
}

#[test]
fn the_route_survives_json_and_rejects_duplicates() {
    let mut route = usual();
    route.lp.push(Unit::Rack(12));
    let text = serde_json::to_string(&route).unwrap();
    assert!(text.contains(r#""loop":[12]"#), "{text}");
    assert!(
        text.contains(r#""main":["delay","delay2","reverb"]"#),
        "{text}"
    );
    assert_eq!(serde_json::from_str::<Route>(&text).unwrap(), route);
    assert!(route.valid());
    route.pre.push(Unit::Rack(12));
    assert!(!route.valid());
    assert!(serde_json::from_str::<Route>(r#"{"pre":["warp"]}"#).is_err());
    assert!(serde_json::from_str::<Route>(r#"{"nowhere":[]}"#).is_err());
}

/// A second delay of the preset has settings of its own, live through the `Arc` it was built on.
#[test]
fn a_second_copy_of_a_block_has_its_own_settings() {
    let riff = &builtin_riff(FS)[..96000];
    let p = pedals();
    let own = |ms: f32| {
        let t = Arc::new(Params::default());
        t.copy_from(&p);
        t.set(P::DelayMs, ms);
        t
    };
    let mut route = usual();
    route.main.push(Unit::Rack(9));
    let render = |twins: &[Twin], route: &Route, turn: Option<&Arc<Params>>| {
        let (mut c, mut h) = start(&p);
        let rack = Rack::prepare_twinned(FS, &[], twins, Some(route), &p);
        assert!(h.cmds.push(Cmd::SetRack(rack)).is_ok());
        let (l, r) = run(&mut c, riff, |b| {
            if let (100, Some(t)) = (b, turn) {
                t.set(P::DelayOn, 0.0);
            }
        });
        l.into_iter().chain(r).collect::<Vec<f32>>()
    };
    let twin = |params: &Arc<Params>| Twin {
        id: 9,
        fx: Fx::Delay,
        params: params.clone(),
    };
    let one = render(&[], &usual(), None);
    let (short, long) = (own(90.0), own(310.0));
    let a = render(&[twin(&short)], &route, None);
    let b = render(&[twin(&long)], &route, None);
    assert!(a.iter().chain(&b).all(|v| v.is_finite()));
    assert!(difference(&one, &a) > -30.0, "the copy is heard");
    assert!(difference(&a, &b) > -30.0, "its time is its own");
    assert_eq!(p.get(P::DelayMs), 180.0);
    let switched = render(&[twin(&short)], &route, Some(&short));
    assert!(
        switched[..25000] == a[..25000] && switched != a,
        "a live edit"
    );
    // without the copy nothing changes: bit for bit
    assert!(render(&[], &usual(), None) == one);
}

/// The split: empty paths change nothing, a block on one path is mixed with the dry signal, the
/// pans part the paths behind the amp and do nothing in front of it.
#[test]
fn a_split_runs_two_paths_and_mixes_them() {
    let riff = &builtin_riff(FS)[..72000];
    let p = pedals();
    let render = |route: &Route, mix: Option<PathMix>| {
        let (mut c, mut h) = start(&p);
        send(&mut h, &[], Some(route), &p);
        if let Some(m) = mix {
            assert!(h.cmds.push(Cmd::EditSplit(0, m)).is_ok());
        }
        let (l, r) = run(&mut c, riff, |_| {});
        (l, r)
    };
    let forked = |at: Host, a: &[Fx], b: &[Fx], mix: PathMix| {
        let mut route = usual();
        for u in a.iter().chain(b) {
            let (s, i) = route.find(Unit::Fx(*u)).unwrap();
            route.seg_mut(s).remove(i);
        }
        route.split = Some(Split { at, mix });
        route.path_a = a.iter().map(|f| Unit::Fx(*f)).collect();
        route.path_b = b.iter().map(|f| Unit::Fx(*f)).collect();
        assert!(route.valid());
        route
    };
    let plain = render(&usual(), None);
    let even = PathMix::default();
    for at in [Host::Pre, Host::Main] {
        let empty = render(&forked(at, &[], &[], even), None);
        assert!(empty == plain, "{at:?}: empty paths are unity");
        let one = render(&forked(at, &[Fx::Booster], &[], even), None);
        assert!(difference(&plain.0, &one.0) > -30.0, "{at:?}");
        assert!(one.0.iter().chain(&one.1).all(|v| v.is_finite()));
        // a live edit of the mixer is heard without a new board
        let only_b = PathMix {
            a_level: -24,
            b_level: 0,
            ..even
        };
        let edited = render(&forked(at, &[Fx::Booster], &[], even), Some(only_b));
        assert!(difference(&one.0, &edited.0) > -30.0, "{at:?}: edit");
    }
    let apart = PathMix {
        a_pan: -100,
        b_pan: 100,
        ..even
    };
    let front = render(&forked(Host::Pre, &[Fx::Booster], &[], apart), None);
    assert!(
        front == render(&forked(Host::Pre, &[Fx::Booster], &[], even), None),
        "no pan in front of the amp"
    );
    // the booster left, the dry signal right
    let mut route = forked(Host::Main, &[Fx::Booster], &[Fx::Delay], apart);
    let (l, r) = render(&route, None);
    assert!(difference(&l, &r) > -30.0);
    route.path_b.clear();
    let (l2, r2) = render(&route, None);
    assert!(l2 == l && r2 != r, "path B is on the right alone");
}

/// Between amp B and its cabinet: only B hears it, and it is not the place behind the cabinet.
#[test]
fn a_block_stands_between_amp_b_and_its_cabinet() {
    let riff = &builtin_riff(FS)[..48000];
    let p = pedals();
    let bare = with_amps(&p, &Route::default(), riff);
    let one = |seg: Seg| {
        let mut r = Route::default();
        r.seg_mut(seg).push(Unit::Fx(Fx::Booster));
        with_amps(&p, &r, riff)
    };
    let (front, between, behind) = (one(Seg::B1), one(Seg::LoopB), one(Seg::B2));
    assert!(bare.0 == between.0, "amp A does not hear it");
    for (name, other) in [("bare", &bare), ("front", &front), ("behind", &behind)] {
        let d = difference(&between.1, &other.1);
        assert!(d > -30.0, "{name}: {d}");
    }
}

/// The second amp changes voice while blocks stand between it and its cabinet: no burst.
#[test]
fn swapping_amp_b_around_its_loop_does_not_click() {
    let x = sine(196.0, 0.1, 48000 * 2);
    let p = clean_params();
    p.set(P::DriveOn, 1.0);
    p.set(P::DriveAmt, 0.1);
    let route = Route {
        loop_b: vec![Unit::Fx(Fx::Booster)],
        ..Default::default()
    };
    let (mut c, mut h) = start(&p);
    send(&mut h, &[], Some(&route), &p);
    let branch = |volume| {
        let s = Settings {
            volume,
            ..Default::default()
        };
        Some(Box::new(Branch::new(FS, s, [true; 2], None, None)))
    };
    assert!(h.cmds.push(Cmd::SetDual(branch(50))).is_ok());
    let at = 48000 / BLOCK;
    let (l, _) = run(&mut c, &x, |b| {
        if b == at {
            assert!(h.cmds.push(Cmd::SetDual(branch(45))).is_ok());
        }
    });
    let t = at * BLOCK;
    let hp = highpass(&l, 4000.0);
    let burst = db(peak(&hp[t - 64..t + 2400]) / peak(&l));
    let steady = db(peak(&hp[t - 14400..t - 2400]).max(peak(&hp[t + 7200..t + 19200])) / peak(&l));
    println!("burst {burst:.1} dB, steady {steady:.1} dB");
    // the fresh amp's supply sags in over ~100 ms: a little brighter meanwhile, not a click.
    // The steady tone alone is no yardstick, a cleaner one has next to nothing up there
    assert!(burst < (steady + 6.0).max(-45.0), "{burst} {steady}");
}

/// Empty splits on every segment, three at a time, are unity to the bit.
#[test]
fn empty_splits_change_nothing_wherever_they_are() {
    let riff = &builtin_riff(FS)[..36000];
    let p = pedals();
    let plain = with_amps(&p, &usual(), riff);
    for hosts in Host::ALL.windows(SPLITS) {
        let mut route = usual();
        route.set_forks(hosts.iter().map(|h| fork(*h)).collect());
        assert!(route.valid());
        assert!(with_amps(&p, &route, riff) == plain, "{hosts:?}");
    }
}

/// Splits in series: each does its own part, and each has its own mixer.
#[test]
fn splits_run_one_after_the_other() {
    let riff = &builtin_riff(FS)[..72000];
    let p = pedals();
    let route = |n: usize| {
        let mut r = usual();
        r.main.clear();
        r.pre.retain(|u| *u != Unit::Fx(Fx::Booster));
        let fx = [Fx::Delay, Fx::Reverb, Fx::Booster];
        let forks = (0..n).map(|i| Fork {
            path_a: vec![Unit::Fx(fx[i])],
            ..fork(Host::Main)
        });
        r.set_forks(forks.collect());
        assert!(r.valid());
        r
    };
    let render = |route: &Route, edit: Option<usize>| {
        let (mut c, mut h) = start(&p);
        send(&mut h, &[], Some(route), &p);
        if let Some(n) = edit {
            let only_a = PathMix {
                a_level: 0,
                b_level: -24,
                ..Default::default()
            };
            assert!(h.cmds.push(Cmd::EditSplit(n, only_a)).is_ok());
        }
        run(&mut c, riff, |_| {}).0
    };
    let (one, two, three) = (
        render(&route(1), None),
        render(&route(2), None),
        render(&route(3), None),
    );
    assert!(difference(&one, &two) > -30.0 && difference(&two, &three) > -30.0);
    for n in 0..3 {
        let d = difference(&three, &render(&route(3), Some(n)));
        assert!(d > -30.0, "mixer {n}: {d}");
    }
    // a split between amp and cabinet is another sound than the same one behind it
    let at = |host| {
        let mut r = usual();
        let (s, i) = r.find(Unit::Fx(Fx::Booster)).unwrap();
        r.seg_mut(s).remove(i);
        r.set_forks(vec![Fork {
            path_a: vec![Unit::Fx(Fx::Booster)],
            ..fork(host)
        }]);
        render(&r, None)
    };
    assert!(difference(&at(Host::Loop), &at(Host::Main)) > -30.0);
}

#[test]
fn splits_are_optional_in_json_and_limited() {
    let old = r#"{"pre":["gate"],"split":{"at":"main"},"path_a":["delay"]}"#;
    let route: Route = serde_json::from_str(old).unwrap();
    assert!(route.valid() && route.more.is_empty() && route.loop_b.is_empty());
    let again = serde_json::to_string(&route).unwrap();
    assert!(
        !again.contains("more") && !again.contains("loop_b"),
        "{again}"
    );
    let mut route = route;
    route.loop_b.push(Unit::Rack(1));
    route.more = vec![Fork {
        path_b: vec![Unit::Rack(2)],
        ..fork(Host::LoopB)
    }];
    let text = serde_json::to_string(&route).unwrap();
    assert!(text.contains(r#""at":"loop_b""#), "{text}");
    assert_eq!(serde_json::from_str::<Route>(&text).unwrap(), route);
    assert_eq!(route.like(Seg::PathB(1)), Seg::LoopB);
    assert!(route.valid());
    route.more = vec![fork(Host::Main); SPLITS];
    assert!(!route.valid(), "one too many");
    route.more.truncate(1);
    route.split = None;
    assert!(!route.valid(), "a second split without a first");
}
