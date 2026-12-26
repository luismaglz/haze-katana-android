//! Fingerprints of the fixed order. The numbers depend on the CPU's FFT kernels, so they are
//! printed instead of asserted: run this file against two versions of the crate on one machine
//! and compare (`cargo test -p haze-dsp --test order_print -- --ignored --nocapture`).
mod common;

use common::*;
use haze_dsp::chain::{Chain, Cmd};
use haze_dsp::dual::{Branch, Settings};
use haze_dsp::rack::{Block, Kind, Rack};
use haze_dsp::{di::builtin_riff, EqKey, Meters, Params, P};
use std::sync::Arc;

#[test]
#[ignore]
fn fixed_order_fingerprints() {
    let riff = builtin_riff(FS);
    for scene in 0..12usize {
        let p = Arc::new(Params::default());
        let bit = |n: usize| (scene >> n & 1) as f32;
        for (k, v) in [
            (P::Source, bit(1)),
            (P::DriveOn, 1.0),
            (P::DriveModel, (scene % 6) as f32),
            (P::CompOn, 1.0),
            (P::CompPre, bit(0)),
            (P::ModOn, 1.0),
            (P::ModPre, bit(1)),
            (P::ModType, (scene % 5) as f32),
            (P::DelayOn, 1.0),
            (P::Delay2On, bit(2)),
            (P::Delay2Type, 6.0),
            (P::ReverbOn, 1.0),
            (P::AmpVoicing, (scene % 7) as f32),
            (P::PcHarmOn, bit(2)),
        ] {
            p.set(k, v);
        }
        for s in 0..3 {
            p.set_i(Params::eq(s, EqKey::On), 1.0);
            p.set_i(Params::eq(s, EqKey::Pre), bit(s % 2));
            p.set_i(Params::eq(s, EqKey::V(4)), 4.0);
        }
        for s in 0..2 {
            p.set_i(Params::fx(s, EqKey::On), 1.0);
            p.set_i(Params::fx(s, EqKey::Pre), bit(s));
            p.set_i(Params::fx(s, EqKey::Kind), (1 + (scene + s) % 8) as f32);
            for (k, v) in [7.0, 0.8, -12.0, 0.6, 1.0, 0.5, 20.0, 1.0, 0.0, 0.0]
                .into_iter()
                .enumerate()
            {
                p.set_i(Params::fx(s, EqKey::V(k)), v);
            }
        }
        let (mut c, mut h) = Chain::new(FS, p.clone(), Arc::new(Meters::default()), None);
        let mut hash = 0xcbf29ce484222325u64;
        let mut energy = 0f64;
        let (mut l, mut r) = (vec![0f32; 256], vec![0f32; 256]);
        for (i, x) in riff[..96000].chunks_exact(256).enumerate() {
            if i == 60 && scene % 3 > 0 {
                let blocks = [
                    Block {
                        pre: true,
                        ..Block::new(1, Kind::Drive)
                    },
                    Block::new(2, Kind::Modulation),
                    Block::new(3, Kind::Delay),
                    Block::new(4, Kind::Compressor),
                ];
                let _ = h.cmds.push(Cmd::SetRack(Rack::prepare(FS, &blocks)));
            }
            if i == 90 && scene % 2 > 0 {
                let b = Branch::new(FS, Settings::default(), [true; 2], None, None);
                let _ = h.cmds.push(Cmd::SetDual(Some(Box::new(b))));
            }
            match i {
                120 => p.set(P::DriveOn, 0.0),
                150 => p.set(P::ModOn, 0.0),
                180 => p.set(P::DelayOn, 0.0),
                210 => p.set(P::ReverbOn, 0.0),
                240 => p.set(P::DriveOn, 1.0),
                270 => p.set(P::CompPre, 1.0 - bit(0)),
                300 => p.set_i(Params::eq(0, EqKey::Pre), 1.0 - bit(0)),
                _ => {}
            }
            c.process(x, &mut l, &mut r);
            for v in l.iter().chain(&r) {
                hash = (hash ^ v.to_bits() as u64).wrapping_mul(0x100000001b3);
                energy += (*v as f64).powi(2);
            }
        }
        println!("scene {scene:2}: {hash:016x} energy {energy:.3}");
    }
}

/// The same for orders of the user's own: split, second amp, blocks on every place, and a
/// second amp swapped while the order plays.
#[test]
#[ignore]
fn routed_order_fingerprints() {
    use haze_dsp::{Fx, Host, PathMix, Route, Split, Unit};
    let riff = builtin_riff(FS);
    for scene in 0..8usize {
        let p = Arc::new(Params::default());
        for (k, v) in [
            (P::DriveOn, 1.0),
            (P::ModOn, 1.0),
            (P::ModPre, 1.0),
            (P::DelayOn, 1.0),
            (P::ReverbOn, 1.0),
            (P::CabOn, 1.0),
            (P::AmpVoicing, (scene % 7) as f32),
        ] {
            p.set(k, v);
        }
        let mut route = Route {
            pre: vec![Unit::Fx(Fx::Gate), Unit::Fx(Fx::Booster)],
            a1: vec![Unit::Rack(1)],
            lp: vec![Unit::Fx(Fx::Mod)],
            a2: vec![Unit::Rack(2)],
            b1: vec![Unit::Rack(3)],
            b2: vec![Unit::Rack(4)],
            main: vec![Unit::Fx(Fx::Delay), Unit::Fx(Fx::Reverb)],
            ..Default::default()
        };
        if scene % 3 > 0 {
            route.split = Some(Split {
                at: if scene % 3 == 1 {
                    Host::Pre
                } else {
                    Host::Main
                },
                mix: PathMix::default(),
            });
            route.path_a = vec![Unit::Rack(5)];
            route.path_b = vec![Unit::Rack(6)];
            route.join = vec![Unit::Rack(7)];
        }
        let kinds = [Kind::Drive, Kind::Compressor, Kind::Eq, Kind::Modulation];
        let blocks: Vec<Block> = (1..8)
            .map(|i| Block::new(i, kinds[i as usize % 4]))
            .collect();
        let (mut c, mut h) = Chain::new(FS, p.clone(), Arc::new(Meters::default()), None);
        let mut hash = 0xcbf29ce484222325u64;
        let (mut l, mut r) = (vec![0f32; 256], vec![0f32; 256]);
        for (i, x) in riff[..96000].chunks_exact(256).enumerate() {
            if i == 0 || i == 200 {
                let rack = Rack::prepare_routed(FS, &blocks, Some(&route), &p);
                let _ = h.cmds.push(Cmd::SetRack(rack));
            }
            if i == 0 && scene % 2 > 0 || i == 90 || i == 150 {
                let s = Settings {
                    voicing: (i % 5) as i32,
                    ..Default::default()
                };
                let b = Branch::new(FS, s, [true; 2], None, None);
                let _ = h.cmds.push(Cmd::SetDual(Some(Box::new(b))));
            }
            c.process(x, &mut l, &mut r);
            for v in l.iter().chain(&r) {
                hash = (hash ^ v.to_bits() as u64).wrapping_mul(0x100000001b3);
            }
        }
        println!("routed {scene}: {hash:016x}");
    }
}
