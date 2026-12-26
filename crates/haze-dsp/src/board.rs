//! The user's own order of the preset's effects and the rack blocks (PC engine only).
//!
//! Without a [`Route`] the chain runs its fixed order and nothing here is built. With one, a
//! [`Board`] holds a fresh processor for every block and runs them segment by segment around the
//! things that never move: the amps and their cabinets.
//!
//! ```text
//!   pre ─┬─ a1 ─ AMP A ─ loop   ─ CAB A ─ a2 ─┬─ main
//!        └─ b1 ─ AMP B ─ loop_b ─ CAB B ─ b2 ─┘
//! ```
//!
//! `pre`, `a1`, `b1`, `loop` and `loop_b` are mono: the amps and cabinets take one signal, so a
//! stereo effect in there is summed to mono behind the block. `a2`, `b2` and `main` are stereo
//! and every block runs both channels. Without a second amp the b segments are silent and a1 / a2
//! are simply part of the common line. Blocks behind an amp see about 20 dB more level than a
//! pedal does; the ones that care about it (gate, compressor, drives, envelope driven effects)
//! work on a scaled copy.
//!
//! Up to [`SPLITS`] splits may fork a segment into two paths that a small stereo mixer merges
//! again. A split belongs to one segment ([`Host`]) and runs at its end; several splits of one
//! segment run one after the other, each followed by what stands behind its mixer (`join`):
//!
//! ```text
//!   segment ─┬─ path A ─┬─ join ─┬─ path A ─┬─ join ─ (on)
//!            └─ path B ─┘        └─ path B ─┘
//! ```
//!
//! In a mono segment the paths are mono and the mixer sums them, so only their levels count; in
//! a stereo one they are stereo and each path has a pan (a balance) as well. Splits never nest,
//! and a path never runs across an amp or a cabinet: two amps side by side are the second amp.
//!
//! The board is built off the audio thread and swapped in with the rack (`Cmd::SetRack`), so
//! every change of order goes through the rack's crossfade. Values keep coming from `Params`;
//! the `Pre` flags in there only matter to the fixed order.
use crate::blocks::{Drive, Gate, Modulation, TRIM_MAKEUP};
use crate::chain::{POST_IN, POST_OUT, TAIL_END};
use crate::filters::{Fade, Smooth};
use crate::fx::{Comp, Echo, EqSlot, Verb};
use crate::fxunit::FxUnit;
use crate::params::{EqKey, Params, P};
use crate::rack::{Block, Stage};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Most second copies of preset blocks on one chain.
pub const TWINS: usize = 4;
/// Most splits on one chain.
pub const SPLITS: usize = 3;
/// Segments that are not part of a split.
const LINE: usize = 8;
const SEGS: usize = LINE + 3 * SPLITS;

/// A second copy of a preset block, with settings of its own: the block's processor reading a
/// private [`Params`]. The route names it by `id`, like a rack block; ids are shared with the
/// rack. The control side keeps the `Arc` and writes new values into it (atomics), so turning a
/// knob sends no command and builds nothing.
#[derive(Clone)]
pub struct Twin {
    pub id: u32,
    pub fx: Fx,
    pub params: Arc<Params>,
}

/// An effect block of the preset.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fx {
    Gate,
    Eq,
    Eq2,
    /// the MOD slot, whatever effect it holds
    Mod,
    /// the FX slot
    Fx,
    Booster,
    Delay,
    Delay2,
    Reverb,
}

impl Fx {
    pub const ALL: [Fx; 9] = [
        Fx::Gate,
        Fx::Eq,
        Fx::Eq2,
        Fx::Mod,
        Fx::Fx,
        Fx::Booster,
        Fx::Delay,
        Fx::Delay2,
        Fx::Reverb,
    ];
}

/// Anything that can be moved: a block of the preset or a rack block by its id.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Unit {
    Fx(Fx),
    Rack(u32),
}

/// Places around the amps, see the drawing at the top.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Seg {
    Pre,
    A1,
    Loop,
    A2,
    B1,
    /// between amp B and its cabinet
    LoopB,
    B2,
    Main,
    /// the two paths of split `n`
    PathA(u8),
    PathB(u8),
    /// behind the mixer of split `n`, before the line goes on
    Join(u8),
}

impl Seg {
    pub const ALL: [Seg; SEGS] = [
        Seg::Pre,
        Seg::A1,
        Seg::Loop,
        Seg::A2,
        Seg::B1,
        Seg::LoopB,
        Seg::B2,
        Seg::Main,
        Seg::PathA(0),
        Seg::PathB(0),
        Seg::Join(0),
        Seg::PathA(1),
        Seg::PathB(1),
        Seg::Join(1),
        Seg::PathA(2),
        Seg::PathB(2),
        Seg::Join(2),
    ];
    /// Position in [`Seg::ALL`].
    #[inline]
    fn index(self) -> usize {
        match self {
            Seg::Pre => 0,
            Seg::A1 => 1,
            Seg::Loop => 2,
            Seg::A2 => 3,
            Seg::B1 => 4,
            Seg::LoopB => 5,
            Seg::B2 => 6,
            Seg::Main => 7,
            Seg::PathA(n) => LINE + 3 * n as usize,
            Seg::PathB(n) => LINE + 3 * n as usize + 1,
            Seg::Join(n) => LINE + 3 * n as usize + 2,
        }
    }
    /// The split a segment is part of.
    pub fn fork(self) -> Option<usize> {
        match self {
            Seg::PathA(n) | Seg::PathB(n) | Seg::Join(n) => Some(n as usize),
            _ => None,
        }
    }
    /// Behind an amp: the signal is about 20 dB hotter than in front of it.
    pub fn hot(self) -> bool {
        matches!(self, Seg::Loop | Seg::A2 | Seg::LoopB | Seg::B2 | Seg::Main)
    }
    pub fn stereo(self) -> bool {
        matches!(self, Seg::A2 | Seg::B2 | Seg::Main)
    }
}

/// The segment a split forks, at its end.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Host {
    /// in front of the amps
    Pre,
    /// behind the amps and their mixer
    Main,
    A1,
    /// between amp A and its cabinet
    Loop,
    A2,
    B1,
    /// between amp B and its cabinet
    LoopB,
    B2,
}

impl Host {
    pub const ALL: [Host; 8] = [
        Host::Pre,
        Host::A1,
        Host::Loop,
        Host::A2,
        Host::B1,
        Host::LoopB,
        Host::B2,
        Host::Main,
    ];
    pub fn seg(self) -> Seg {
        match self {
            Host::Pre => Seg::Pre,
            Host::Main => Seg::Main,
            Host::A1 => Seg::A1,
            Host::Loop => Seg::Loop,
            Host::A2 => Seg::A2,
            Host::B1 => Seg::B1,
            Host::LoopB => Seg::LoopB,
            Host::B2 => Seg::B2,
        }
    }
    /// The host that is this segment; None for the segments of a split.
    pub fn of(seg: Seg) -> Option<Host> {
        Host::ALL.into_iter().find(|h| h.seg() == seg)
    }
}

/// The split's mixer: level of each path in dB and, behind the amps, its balance.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct PathMix {
    pub a_level: i32,
    pub b_level: i32,
    /// -100 (left) ..= 100 (right)
    pub a_pan: i32,
    pub b_pan: i32,
}

impl Default for PathMix {
    /// Two empty paths sum to unity.
    fn default() -> Self {
        Self {
            a_level: -6,
            b_level: -6,
            a_pan: 0,
            b_pan: 0,
        }
    }
}

impl PathMix {
    pub const LEVEL: (i32, i32) = (-24, 6);
    pub const PAN: (i32, i32) = (-100, 100);

    pub fn valid(&self) -> bool {
        let level = |v| (Self::LEVEL.0..=Self::LEVEL.1).contains(&v);
        let pan = |v| (Self::PAN.0..=Self::PAN.1).contains(&v);
        level(self.a_level) && level(self.b_level) && pan(self.a_pan) && pan(self.b_pan)
    }

    /// Gains of A left, A right, B left, B right.
    fn gains(&self) -> [f32; 4] {
        let side = |level: i32, pan: i32| {
            // exactly unity pairs at -6 dB
            let g = if level == -6 {
                0.5
            } else {
                crate::filters::db(level as f32)
            };
            let p = pan as f32 * 0.01;
            [g * (1.0 - p).min(1.0), g * (1.0 + p).min(1.0)]
        };
        let ([al, ar], [bl, br]) = (
            side(self.a_level, self.a_pan),
            side(self.b_level, self.b_pan),
        );
        [al, ar, bl, br]
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Split {
    pub at: Host,
    #[serde(default)]
    pub mix: PathMix,
}

/// One split with everything on it.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fork {
    pub at: Host,
    #[serde(default)]
    pub mix: PathMix,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path_a: Vec<Unit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path_b: Vec<Unit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub join: Vec<Unit>,
}

/// Which block runs where, in order.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Route {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pre: Vec<Unit>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub a1: Vec<Unit>,
    #[serde(rename = "loop", skip_serializing_if = "Vec::is_empty")]
    pub lp: Vec<Unit>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub a2: Vec<Unit>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub b1: Vec<Unit>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub loop_b: Vec<Unit>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub b2: Vec<Unit>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub main: Vec<Unit>,
    /// the first split, if there is one; the three segments below belong to it
    #[serde(skip_serializing_if = "Option::is_none")]
    pub split: Option<Split>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub path_a: Vec<Unit>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub path_b: Vec<Unit>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub join: Vec<Unit>,
    /// the second split and on
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<Fork>,
}

/// What the segments of a split that is not there hold.
static NONE: Vec<Unit> = Vec::new();

impl Route {
    pub fn seg(&self, s: Seg) -> &Vec<Unit> {
        match s {
            Seg::Pre => &self.pre,
            Seg::A1 => &self.a1,
            Seg::Loop => &self.lp,
            Seg::A2 => &self.a2,
            Seg::B1 => &self.b1,
            Seg::LoopB => &self.loop_b,
            Seg::B2 => &self.b2,
            Seg::Main => &self.main,
            Seg::PathA(0) => &self.path_a,
            Seg::PathB(0) => &self.path_b,
            Seg::Join(0) => &self.join,
            Seg::PathA(n) => self.more.get(n as usize - 1).map_or(&NONE, |f| &f.path_a),
            Seg::PathB(n) => self.more.get(n as usize - 1).map_or(&NONE, |f| &f.path_b),
            Seg::Join(n) => self.more.get(n as usize - 1).map_or(&NONE, |f| &f.join),
        }
    }

    /// Panics on a segment of the second or third split when that split is not there.
    pub fn seg_mut(&mut self, s: Seg) -> &mut Vec<Unit> {
        match s {
            Seg::Pre => &mut self.pre,
            Seg::A1 => &mut self.a1,
            Seg::Loop => &mut self.lp,
            Seg::A2 => &mut self.a2,
            Seg::B1 => &mut self.b1,
            Seg::LoopB => &mut self.loop_b,
            Seg::B2 => &mut self.b2,
            Seg::Main => &mut self.main,
            Seg::PathA(0) => &mut self.path_a,
            Seg::PathB(0) => &mut self.path_b,
            Seg::Join(0) => &mut self.join,
            Seg::PathA(n) => &mut self.more[n as usize - 1].path_a,
            Seg::PathB(n) => &mut self.more[n as usize - 1].path_b,
            Seg::Join(n) => &mut self.more[n as usize - 1].join,
        }
    }

    pub fn units(&self) -> impl Iterator<Item = (Seg, Unit)> + '_ {
        Seg::ALL
            .into_iter()
            .flat_map(move |s| self.seg(s).iter().map(move |u| (s, *u)))
    }

    pub fn find(&self, unit: Unit) -> Option<(Seg, usize)> {
        Seg::ALL
            .into_iter()
            .find_map(|s| Some((s, self.seg(s).iter().position(|u| *u == unit)?)))
    }

    /// Split `n`: where it forks and how it is mixed.
    pub fn split_of(&self, n: usize) -> Option<Split> {
        match n {
            0 => self.split,
            _ => self.more.get(n - 1).map(|f| Split {
                at: f.at,
                mix: f.mix,
            }),
        }
    }

    /// The splits with everything on them, in the order they run in a shared segment.
    pub fn forks(&self) -> Vec<Fork> {
        let first = self.split.map(|s| Fork {
            at: s.at,
            mix: s.mix,
            path_a: self.path_a.clone(),
            path_b: self.path_b.clone(),
            join: self.join.clone(),
        });
        first.into_iter().chain(self.more.iter().cloned()).collect()
    }

    pub fn set_forks(&mut self, forks: Vec<Fork>) {
        let mut forks = forks.into_iter();
        let first = forks.next();
        self.split = first.as_ref().map(|f| Split {
            at: f.at,
            mix: f.mix,
        });
        (self.path_a, self.path_b, self.join) =
            first.map_or_else(Default::default, |f| (f.path_a, f.path_b, f.join));
        self.more = forks.collect();
    }

    /// The segment whose level and width `s` has: a segment of a split is where its fork is.
    pub fn like(&self, s: Seg) -> Seg {
        let split = s.fork().and_then(|n| self.split_of(n));
        split.map_or(s, |split| split.at.seg())
    }

    /// Every block at most once, and nothing on a split that is not there.
    pub fn valid(&self) -> bool {
        let all: Vec<Unit> = self.units().map(|(_, u)| u).collect();
        let splits = match self.split {
            Some(s) => {
                s.mix.valid() && self.more.len() < SPLITS && self.more.iter().all(|f| f.mix.valid())
            }
            None => self.more.is_empty() && self.units().all(|(s, _)| s.fork().is_none()),
        };
        splits && (0..all.len()).all(|i| !all[..i].contains(&all[i]))
    }
}

/// Everything the MOD or FX slot can turn into, with its own bypass fades.
struct Multi {
    slot: usize,
    unit: [FxUnit; 2],
    modu: [Modulation; 2],
    comp: [Comp; 2],
    eq: [EqSlot; 2],
    /// unit, modulation, compressor, equalizer
    fade: [Fade; 4],
    on: [bool; 4],
    /// modulation depth and mix
    knobs: [Smooth; 2],
    kind: i32,
    v: [f32; 10],
    modulation: (i32, f32, f32, f32),
}

struct Repeat {
    echo: Echo,
    fade: Fade,
    on: bool,
    /// mix, direct
    knobs: [Smooth; 2],
    second: bool,
    /// ms, feedback, mix, direct, rate, depth
    v: [f32; 6],
    ring: usize,
    peak: f32,
}

struct Space {
    verb: Verb,
    fade: Fade,
    on: bool,
    knobs: [Smooth; 2],
    /// pre-delay ms, mix, direct
    v: [f32; 3],
    ring: usize,
    peak: f32,
}

enum Proc {
    Gate {
        gate: [Gate; 2],
        fade: Fade,
        on: bool,
        thresh: f32,
        makeup: f32,
    },
    Eq {
        slot: usize,
        eq: [EqSlot; 2],
        fade: Fade,
        on: bool,
    },
    Multi(Box<Multi>),
    Drive {
        drive: Box<[Drive; 2]>,
        fade: Fade,
        on: bool,
        knobs: [Smooth; 3],
        model: i32,
        v: [f32; 3],
    },
    Repeat(Box<Repeat>),
    Space(Box<Space>),
    Rack(Box<Stage>),
    Twin(Arc<Params>, Box<Proc>),
}

const DLY: [[P; 10]; 2] = [
    [
        P::DelayOn,
        P::DelayType,
        P::DelayHiCut,
        P::DelayMs,
        P::DelayFeedback,
        P::DelayMix,
        P::DelayDirect,
        P::DelayModRate,
        P::DelayModDepth,
        P::DelayMs,
    ],
    [
        P::Delay2On,
        P::Delay2Type,
        P::Delay2HiCut,
        P::Delay2Ms,
        P::Delay2Feedback,
        P::Delay2Mix,
        P::Delay2Direct,
        P::Delay2ModRate,
        P::Delay2ModDepth,
        P::Delay2Ms,
    ],
];

/// Whether slot `s` (0 MOD, 1 FX) runs its unit, the modulation, the compressor and the EQ.
fn multi_on(p: &Params, s: usize) -> [bool; 4] {
    let owner = |k: P| p.get(k) as usize == s;
    [
        p.get_i(Params::fx(s, EqKey::On)) >= 0.5,
        p.on(P::ModOn) && owner(P::ModSlot),
        p.on(P::CompOn) && owner(P::CompSlot),
        p.get_i(Params::eq(2, EqKey::On)) >= 0.5 && owner(P::FxEqSlot),
    ]
}

impl Proc {
    fn new(fs: f32, fx: Fx, p: &Params) -> Self {
        let on = |k: P| Fade::new(fs, p.on(k));
        let knob = |k: P| Smooth::new(p.get(k), 20.0, fs);
        match fx {
            Fx::Gate => Proc::Gate {
                gate: std::array::from_fn(|_| Gate::new(fs)),
                fade: on(P::GateOn),
                on: false,
                thresh: 0.0,
                makeup: 1.0,
            },
            Fx::Eq | Fx::Eq2 => {
                let slot = (fx == Fx::Eq2) as usize;
                Proc::Eq {
                    slot,
                    eq: std::array::from_fn(|_| EqSlot::new(fs)),
                    fade: Fade::new(fs, p.get_i(Params::eq(slot, EqKey::On)) >= 0.5),
                    on: false,
                }
            }
            Fx::Mod | Fx::Fx => {
                let slot = (fx == Fx::Fx) as usize;
                Proc::Multi(Box::new(Multi {
                    slot,
                    unit: std::array::from_fn(|_| FxUnit::new(fs)),
                    modu: std::array::from_fn(|_| Modulation::new(fs)),
                    comp: std::array::from_fn(|_| Comp::new(fs)),
                    eq: std::array::from_fn(|_| EqSlot::new(fs)),
                    fade: multi_on(p, slot).map(|v| Fade::new(fs, v)),
                    on: [false; 4],
                    knobs: [knob(P::ModDepth), knob(P::ModMix)],
                    kind: 0,
                    v: [0.0; 10],
                    modulation: (0, 1.0, 0.5, 0.5),
                }))
            }
            Fx::Booster => Proc::Drive {
                drive: Box::new(std::array::from_fn(|_| Drive::new(fs))),
                fade: on(P::DriveOn),
                on: false,
                knobs: [knob(P::DriveAmt), knob(P::DriveTone), knob(P::DriveLevel)],
                model: 0,
                v: [0.5; 3],
            },
            Fx::Delay | Fx::Delay2 => {
                let second = fx == Fx::Delay2;
                let k = DLY[second as usize];
                Proc::Repeat(Box::new(Repeat {
                    echo: Echo::new(fs),
                    fade: on(k[0]),
                    on: false,
                    knobs: [knob(k[5]), knob(k[6])],
                    second,
                    v: [0.0; 6],
                    ring: 0,
                    peak: 0.0,
                }))
            }
            Fx::Reverb => Proc::Space(Box::new(Space {
                verb: Verb::new(fs),
                fade: on(P::ReverbOn),
                on: false,
                knobs: [knob(P::ReverbMix), knob(P::ReverbDirect)],
                v: [0.0; 3],
                ring: 0,
                peak: 0.0,
            })),
        }
    }

    /// Read this buffer's settings.
    fn prepare(&mut self, p: &Params, lift: f32) {
        match self {
            Proc::Twin(own, inner) => inner.prepare(own, lift),
            Proc::Gate {
                on, thresh, makeup, ..
            } => {
                *on = p.on(P::GateOn);
                *thresh = p.get(P::GateThreshDb);
                *makeup = lift;
            }
            Proc::Eq { slot, eq, on, fade } => {
                *on = p.get_i(Params::eq(*slot, EqKey::On)) >= 0.5;
                if fade.live(*on) {
                    set_eq(eq, *slot, p);
                }
            }
            Proc::Multi(m) => {
                m.on = multi_on(p, m.slot);
                if m.fade[0].live(m.on[0]) {
                    m.kind = p.get_i(Params::fx(m.slot, EqKey::Kind)) as i32;
                    m.v = std::array::from_fn(|k| p.get_i(Params::fx(m.slot, EqKey::V(k))));
                }
                // a slot that lost the shared settings to the other one fades out on its last ones
                if m.on[1] {
                    m.modulation = (
                        p.get(P::ModType) as i32,
                        p.get(P::ModRate),
                        p.get(P::ModDepth),
                        p.get(P::ModMix),
                    );
                    if m.fade[1].v == 0.0 {
                        m.knobs[0].v = m.modulation.2;
                        m.knobs[1].v = m.modulation.3;
                    }
                }
                if m.on[2] {
                    for c in &mut m.comp {
                        c.set(
                            p.get(P::CompThreshDb),
                            p.get(P::CompRatio),
                            p.get(P::CompAttackMs),
                            p.get(P::CompReleaseMs),
                            p.get(P::CompMakeupDb),
                            p.get(P::CompToneDb),
                        );
                    }
                }
                if m.on[3] {
                    set_eq(&mut m.eq, 2, p);
                }
            }
            Proc::Drive {
                on,
                knobs,
                model,
                v,
                fade,
                ..
            } => {
                *on = p.on(P::DriveOn);
                *model = p.get(P::DriveModel) as i32;
                *v = [
                    p.get(P::DriveAmt),
                    p.get(P::DriveTone),
                    p.get(P::DriveLevel),
                ];
                if !fade.live(*on) {
                    for (k, v) in knobs.iter_mut().zip(*v) {
                        k.v = v;
                    }
                }
            }
            Proc::Repeat(d) => {
                let k = DLY[d.second as usize];
                d.on = p.on(k[0]);
                d.echo.set(p.get(k[1]) as i32, p.get(k[2]));
                d.v = std::array::from_fn(|i| p.get(k[3 + i]));
                if !d.on && d.ring == 0 && d.fade.v == 0.0 {
                    d.knobs[0].v = d.v[2];
                    d.knobs[1].v = d.v[3];
                }
                d.peak = 0.0;
            }
            Proc::Space(r) => {
                r.on = p.on(P::ReverbOn);
                r.v = [
                    p.get(P::ReverbPreMs),
                    p.get(P::ReverbMix),
                    p.get(P::ReverbDirect),
                ];
                if r.on || r.ring > 0 || r.fade.v > 0.0 {
                    r.verb.set(
                        p.get(P::ReverbType) as i32,
                        p.get(P::ReverbTime),
                        p.get(P::ReverbDensity),
                        p.get(P::ReverbLowCut),
                        p.get(P::ReverbHighCut),
                    );
                } else {
                    r.knobs[0].v = r.v[1];
                    r.knobs[1].v = r.v[2];
                }
                r.peak = 0.0;
            }
            Proc::Rack(_) => {}
        }
    }

    /// Count down the tail of a delay or reverb that was switched off (see `Chain::process`).
    fn finish(&mut self, fs: f32, frames: usize) {
        let (ring, on, peak, seconds) = match self {
            Proc::Twin(_, inner) => return inner.finish(fs, frames),
            Proc::Repeat(d) => (&mut d.ring, d.on, d.peak, 4.1),
            Proc::Space(r) => (&mut r.ring, r.on, r.peak, 0.8),
            _ => return,
        };
        *ring = if on || peak > TAIL_END {
            (seconds * fs) as usize
        } else {
            ring.saturating_sub(frames)
        };
    }

    fn reset(&mut self) {
        match self {
            Proc::Multi(m) => m.unit.iter_mut().for_each(FxUnit::reset),
            Proc::Repeat(d) => d.echo.reset(),
            Proc::Space(r) => r.verb.reset(),
            Proc::Rack(s) => s.reset(),
            Proc::Twin(_, inner) => inner.reset(),
            _ => {}
        }
    }

    /// One sample. In a mono segment `l == r` on the way in and only the left side counts on the
    /// way out, except for the wide effects, whose sides are summed.
    #[inline]
    fn tick(&mut self, l: f32, r: f32, seg: Seg, midi: f32) -> (f32, f32) {
        let stereo = seg.stereo();
        let (down, up) = if seg.hot() {
            (POST_IN, POST_OUT)
        } else {
            (1.0, 1.0)
        };
        // both channels of a block that is mono inside
        macro_rules! pair {
            ($x:ident, $i:ident => $e:expr) => {{
                let a = {
                    let ($x, $i) = (l, 0usize);
                    $e
                };
                if stereo {
                    let b = {
                        let ($x, $i) = (r, 1usize);
                        $e
                    };
                    (a, b)
                } else {
                    (a, a)
                }
            }};
        }
        let sum = |(a, b): (f32, f32)| {
            if stereo {
                (a, b)
            } else {
                let m = 0.5 * (a + b);
                (m, m)
            }
        };
        match self {
            Proc::Gate {
                gate,
                fade,
                on,
                thresh,
                makeup,
            } => {
                if !fade.live(*on) {
                    return (l, r);
                }
                fade.next(*on);
                // the threshold is set for the bare guitar, before the input trim's makeup
                let (down, up) = (down / *makeup, up * *makeup);
                pair!(x, i => fade.mix(x, gate[i].tick(x * down, *thresh) * up))
            }
            Proc::Eq { eq, fade, on, .. } => {
                if !fade.live(*on) {
                    return (l, r);
                }
                let f = fade.next(*on);
                pair!(x, i => x + f * f * (eq[i].tick(x) - x))
            }
            Proc::Multi(m) => {
                let Multi {
                    unit,
                    modu,
                    comp,
                    eq,
                    fade,
                    on,
                    knobs,
                    kind,
                    v,
                    modulation,
                    ..
                } = &mut **m;
                let (mut l, mut r) = (l, r);
                macro_rules! both {
                    ($x:ident, $i:ident => $e:expr) => {{
                        l = {
                            let ($x, $i) = (l, 0usize);
                            $e
                        };
                        r = if stereo {
                            let ($x, $i) = (r, 1usize);
                            $e
                        } else {
                            l
                        };
                    }};
                }
                if fade[2].live(on[2]) {
                    fade[2].next(on[2]);
                    both!(x, i => fade[2].mix(x, comp[i].tick(x * down) * up));
                }
                if fade[3].live(on[3]) {
                    let f = fade[3].next(on[3]);
                    both!(x, i => x + f * f * (eq[i].tick(x) - x));
                }
                if fade[0].live(on[0]) && *kind > 0 {
                    fade[0].next(on[0]);
                    both!(x, i => fade[0].mix(x, unit[i].tick(x * down, *kind, v, midi) * up));
                } else {
                    unit[0].feed(l * down);
                    if stereo {
                        unit[1].feed(r * down);
                    }
                }
                if fade[1].live(on[1]) {
                    let f = fade[1].next(on[1]);
                    let (ty, rate, d, x) = *modulation;
                    let (d, x) = (knobs[0].next(d), knobs[1].next(x));
                    // the left channel's left side and the right channel's right side
                    let a = modu[0].tick(l, ty, rate, d, x).0;
                    l += (a - l) * f;
                    if stereo {
                        let b = modu[1].tick(r, ty, rate, d, x).1;
                        r += (b - r) * f;
                    } else {
                        r = l;
                    }
                } else {
                    modu[0].feed(l);
                    if stereo {
                        modu[1].feed(r);
                    }
                }
                (l, r)
            }
            Proc::Drive {
                drive,
                fade,
                on,
                knobs,
                model,
                v,
            } => {
                if !fade.live(*on) {
                    return (l, r);
                }
                fade.next(*on);
                let [a, t, g]: [f32; 3] = std::array::from_fn(|i| knobs[i].next(v[i]));
                pair!(x, i => fade.mix(x, drive[i].tick(x * down, *model, a, t, g) * up))
            }
            Proc::Repeat(d) => {
                if !(d.on || d.ring > 0 || d.fade.v > 0.0) {
                    return (l, r);
                }
                let f = d.fade.next(d.on);
                let [ms, fb, wet, dir, rate, depth] = d.v;
                let (wet, dir) = (d.knobs[0].next(wet), d.knobs[1].next(dir));
                let (a, b) = d.echo.tick(l * f, r * f, ms, fb, wet, 0.0, rate, depth);
                d.peak = d.peak.max(a.abs()).max(b.abs());
                let g = 1.0 + (dir - 1.0) * f;
                sum((l * g + a, r * g + b))
            }
            Proc::Space(s) => {
                if !(s.on || s.ring > 0 || s.fade.v > 0.0) {
                    return (l, r);
                }
                let f = s.fade.next(s.on);
                let [pre, wet, dir] = s.v;
                let (wet, dir) = (s.knobs[0].next(wet), s.knobs[1].next(dir));
                let (a, b) = s.verb.tick(l * f, r * f, pre, wet, 0.0);
                s.peak = s.peak.max(a.abs()).max(b.abs());
                let g = 1.0 + (dir - 1.0) * f;
                sum((l * g + a, r * g + b))
            }
            Proc::Rack(s) => sum(s.tick(l, r)),
            Proc::Twin(_, inner) => inner.tick(l, r, seg, midi),
        }
    }
}

fn set_eq(eq: &mut [EqSlot; 2], slot: usize, p: &Params) {
    let v = std::array::from_fn(|k| p.get_i(Params::eq(slot, EqKey::V(k))));
    let kind = p.get_i(Params::eq(slot, EqKey::Kind)) as i32;
    for e in eq {
        e.set(kind, &v);
    }
}

/// The processors of a [`Route`].
pub struct Board {
    fs: f32,
    segs: [Vec<Proc>; SEGS],
    /// where each split forks, and the four gains of its mixer
    splits: [Option<Forked>; SPLITS],
}

struct Forked {
    host: Seg,
    knobs: [Smooth; 4],
    want: [f32; 4],
}

impl Board {
    /// Off the audio thread. Blocks of `route` that are not in `rack` are skipped; the other way
    /// round, a rack block the route does not name is not played.
    pub fn new(fs: f32, route: &Route, rack: &[Block], twins: &[Twin], p: &Params) -> Self {
        let segs = Seg::ALL.map(|seg| {
            let s = route.like(seg);
            route
                .seg(seg)
                .iter()
                .filter_map(|u| match u {
                    Unit::Fx(fx) => Some(Proc::new(fs, *fx, p)),
                    Unit::Rack(id) => match rack.iter().find(|b| b.id == *id) {
                        Some(b) => {
                            // the block's own flag says how hot its signal is
                            let b = Block {
                                pre: !s.hot(),
                                ..*b
                            };
                            Some(Proc::Rack(Box::new(Stage::new(fs, b))))
                        }
                        None => twins.iter().find(|t| t.id == *id).map(|t| {
                            let own = Proc::new(fs, t.fx, &t.params);
                            Proc::Twin(t.params.clone(), Box::new(own))
                        }),
                    },
                })
                .collect()
        });
        let splits = std::array::from_fn(|n| {
            route.split_of(n).map(|s| {
                let want = s.mix.gains();
                Forked {
                    host: s.at.seg(),
                    knobs: want.map(|x| Smooth::new(x, 20.0, fs)),
                    want,
                }
            })
        });
        Self { fs, segs, splits }
    }

    /// New settings of the mixer of split `n`.
    pub(crate) fn mix(&mut self, n: usize, mix: PathMix) {
        if let (Some(Some(split)), true) = (self.splits.get_mut(n), mix.valid()) {
            split.want = mix.gains();
        }
    }

    /// `seg` as a split sees it: its own segments run like the one the line forks in.
    fn like(&self, seg: Seg) -> Seg {
        let split = seg.fork().and_then(|n| self.splits[n].as_ref());
        split.map_or(seg, |s| s.host)
    }

    /// Whether anything stands between amp B and its cabinet.
    pub(crate) fn has_loop_b(&self) -> bool {
        !self.segs[Seg::LoopB.index()].is_empty()
            || self.splits.iter().flatten().any(|s| s.host == Seg::LoopB)
    }

    /// `lift`: gain the chain adds behind the gate's normal place (`TRIM_MAKEUP` or 1).
    pub(crate) fn prepare(&mut self, p: &Params, lift: bool) {
        let lift = if lift { TRIM_MAKEUP } else { 1.0 };
        for b in self.segs.iter_mut().flatten() {
            b.prepare(p, lift);
        }
    }

    pub(crate) fn finish(&mut self, frames: usize) {
        for b in self.segs.iter_mut().flatten() {
            b.finish(self.fs, frames);
        }
    }

    pub(crate) fn edit(&mut self, value: Block) {
        for b in self.segs.iter_mut().flatten() {
            if let Proc::Rack(s) = b {
                s.edit(value);
            }
        }
    }

    /// The gate and whether it sits behind an amp.
    pub(crate) fn gate(&self) -> Option<(&Gate, bool)> {
        Seg::ALL.into_iter().find_map(|s| {
            self.segs[s.index()].iter().find_map(|b| match b {
                Proc::Gate { gate, .. } => Some((&gate[0], self.like(s).hot())),
                _ => None,
            })
        })
    }

    /// Go on with the gate that was playing until now; `hot`: it sat behind an amp.
    pub(crate) fn adopt_gate(&mut self, old: &Gate, hot: bool) {
        for s in Seg::ALL {
            let here = self.like(s).hot();
            for b in &mut self.segs[s.index()] {
                if let Proc::Gate { gate, .. } = b {
                    *gate = std::array::from_fn(|_| old.moved(here == hot));
                }
            }
        }
    }

    pub(crate) fn reset(&mut self) {
        self.segs.iter_mut().flatten().for_each(Proc::reset);
    }

    #[inline]
    pub(crate) fn mono(&mut self, seg: Seg, x: f32, midi: f32) -> f32 {
        let mut x = x;
        for b in &mut self.segs[seg.index()] {
            x = b.tick(x, x, seg, midi).0;
        }
        for n in 0..SPLITS {
            if self.forks(n, seg) {
                x = self.fork(n, x, x, seg, midi).0;
            }
        }
        x
    }

    #[inline]
    pub(crate) fn stereo(&mut self, seg: Seg, mut l: f32, mut r: f32, midi: f32) -> (f32, f32) {
        for b in &mut self.segs[seg.index()] {
            (l, r) = b.tick(l, r, seg, midi);
        }
        for n in 0..SPLITS {
            if self.forks(n, seg) {
                (l, r) = self.fork(n, l, r, seg, midi);
            }
        }
        (l, r)
    }

    #[inline]
    fn forks(&self, n: usize, seg: Seg) -> bool {
        matches!(&self.splits[n], Some(s) if s.host == seg)
    }

    /// The two paths of split `n`, their mixer and what follows it.
    fn fork(&mut self, n: usize, l: f32, r: f32, host: Seg, midi: f32) -> (f32, f32) {
        let at = LINE + 3 * n;
        let (mut a, mut b) = ((l, r), (l, r));
        for p in &mut self.segs[at] {
            a = p.tick(a.0, a.1, host, midi);
        }
        for p in &mut self.segs[at + 1] {
            b = p.tick(b.0, b.1, host, midi);
        }
        let Some(split) = &mut self.splits[n] else {
            return (l, r);
        };
        let [al, ar, bl, br]: [f32; 4] =
            std::array::from_fn(|i| split.knobs[i].next(split.want[i]));
        let (mut l, mut r) = if host.stereo() {
            (al * a.0 + bl * b.0, ar * a.1 + br * b.1)
        } else {
            // mono: the pans stay out of it
            let m = al.max(ar) * a.0 + bl.max(br) * b.0;
            (m, m)
        };
        for p in &mut self.segs[at + 2] {
            (l, r) = p.tick(l, r, host, midi);
        }
        (l, r)
    }
}
