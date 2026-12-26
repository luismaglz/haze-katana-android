//! Insert chain: `pre` blocks run mono in front of the amp, the rest stereo between the
//! patch and the global stereo effects.
//! Build processors on the control thread. Live controls never rebuild a stage.
use crate::blocks::{Drive, Gate, Modulation};
use crate::board::{Board, PathMix, Route, Seg, Twin, TWINS};
use crate::effects::{self, Effect};
use crate::filters::{db, Biquad, DelayLine, Fade, Smooth};
use crate::fx::{Comp, Echo, EqSlot, Verb};
use crate::fxunit::FxUnit;
use crate::params::{Params, FX_SLOTS};
use serde::{Deserialize, Serialize};

pub const LIMIT: usize = 16;
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Delay,
    Drive,
    Compressor,
    Eq,
    Modulation,
    Reverb,
    /// wahs and vowels
    Filter,
    Pitch,
    /// gate, swell, slicer, ring modulator, bit crusher, stereo image
    Special,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Control {
    pub label: &'static str,
    pub unit: &'static str,
    pub min: i32,
    pub max: i32,
    pub initial: i32,
}

impl Kind {
    pub const ALL: [Kind; 9] = [
        Kind::Delay,
        Kind::Drive,
        Kind::Compressor,
        Kind::Eq,
        Kind::Modulation,
        Kind::Reverb,
        Kind::Filter,
        Kind::Pitch,
        Kind::Special,
    ];

    /// The three knobs of a model.
    pub fn controls(self, model: i32) -> [Control; 3] {
        if model >= effects::FIRST {
            return effects::controls(self, model);
        }
        let c = |label, unit, min, max, initial| Control {
            label,
            unit,
            min,
            max,
            initial,
        };
        let pct = |label, initial| c(label, "%", 0, 100, initial);
        let band = |label| c(label, " dB", -12, 12, 0);
        let out = c("Output", " dB", -12, 12, 0);
        match self {
            Self::Delay => [
                c("Time", " ms", 1, 2000, 375),
                c("Feedback", "%", 0, 95, 30),
                pct("Mix", 25),
            ],
            Self::Drive => [pct("Gain", 35), pct("Tone", 50), pct("Level", 45)],
            Self::Compressor => [
                c("Threshold", " dB", -60, 0, -18),
                c("Ratio", ":1", 1, 20, 4),
                c("Makeup", " dB", 0, 18, 3),
            ],
            Self::Eq => match model {
                1 => [
                    c("Frequency", " Hz", 40, 12000, 800),
                    c("Gain", " dB", -15, 15, 0),
                    c("Width", "%", 1, 100, 50),
                ],
                2 => [
                    c("Low cut", " Hz", 20, 1000, 80),
                    c("High cut", " Hz", 1000, 20000, 9000),
                    out,
                ],
                _ => [band("Bass"), band("Mid"), band("Treble")],
            },
            Self::Modulation => [
                c("Rate", " mHz", 50, 8000, 800),
                pct("Depth", 55),
                pct("Mix", 35),
            ],
            Self::Reverb => [
                c("Decay", " ms", 100, 10000, 1800),
                pct("Density", 65),
                pct("Mix", 20),
            ],
            Self::Filter => match model {
                0 => [pct("Sens", 50), pct("Peak", 45), pct("Mix", 100)],
                2 => [pct("Position", 55), pct("Peak", 45), pct("Mix", 100)],
                _ => [
                    c("Rate", " mHz", 50, 8000, 900),
                    pct("Depth", 80),
                    pct("Mix", 100),
                ],
            },
            Self::Pitch => match model {
                1 => [pct("Octave 1", 70), pct("Octave 2", 0), pct("Dry", 80)],
                2 => [
                    c("Detune", " ct", 1, 50, 12),
                    c("Delay", " ms", 0, 40, 8),
                    pct("Mix", 50),
                ],
                _ => [
                    c("Shift", " st", -24, 24, -12),
                    pct("Wet", 100),
                    pct("Dry", 0),
                ],
            },
            Self::Special => match model {
                0 => [
                    c("Threshold", " dB", -80, -20, -50),
                    c("Range", " dB", 0, 80, 60),
                    out,
                ],
                1 => [
                    pct("Sens", 60),
                    c("Rise", " ms", 50, 2000, 350),
                    pct("Level", 100),
                ],
                2 => [
                    c("Rate", " mHz", 500, 20000, 7000),
                    c("Pattern", "", 1, 20, 2),
                    pct("Mix", 100),
                ],
                3 => [
                    c("Rate", " mHz", 100, 12000, 5000),
                    pct("Depth", 35),
                    pct("Mix", 100),
                ],
                4 => [
                    c("Frequency", " Hz", 10, 3000, 220),
                    pct("Effect", 50),
                    pct("Dry", 70),
                ],
                5 => [
                    c("Bits", " bit", 2, 16, 8),
                    c("Rate", " Hz", 1000, 44100, 11025),
                    pct("Mix", 60),
                ],
                _ => [
                    c("Width", "%", 0, 200, 140),
                    c("Delay", " ms", 0, 30, 0),
                    c("Mono below", " Hz", 0, 400, 120),
                ],
            },
        }
    }

    pub fn models(self) -> &'static [(i32, &'static str)] {
        match self {
            Self::Delay => &effects::ALL_DELAYS,
            Self::Drive => &effects::ALL_DRIVES,
            Self::Compressor => &effects::ALL_COMPS,
            Self::Eq => &effects::ALL_EQS,
            Self::Modulation => &effects::ALL_MODULATIONS,
            Self::Reverb => &effects::ALL_REVERBS,
            Self::Filter => &effects::ALL_FILTERS,
            Self::Pitch => &effects::ALL_PITCHES,
            Self::Special => &effects::ALL_SPECIALS,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Block {
    pub id: u32,
    pub enabled: bool,
    pub kind: Kind,
    pub model: i32,
    pub values: [i32; 3],
    /// in front of the amp instead of after the patch
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pre: bool,
}

impl Block {
    pub fn new(id: u32, kind: Kind) -> Self {
        Self {
            id,
            enabled: true,
            kind,
            model: kind.models()[0].0,
            values: kind.controls(kind.models()[0].0).map(|c| c.initial),
            pre: false,
        }
    }

    /// Another model of the same kind. Knobs that mean the same keep their place.
    pub fn set_model(&mut self, model: i32) {
        let (old, new) = (self.kind.controls(self.model), self.kind.controls(model));
        for (v, (old, new)) in self.values.iter_mut().zip(old.into_iter().zip(new)) {
            if old != new {
                *v = new.initial;
            }
        }
        self.model = model;
    }
    pub fn valid(&self) -> bool {
        self.id > 0
            && self.kind.models().iter().any(|m| m.0 == self.model)
            && self
                .kind
                .controls(self.model)
                .iter()
                .zip(self.values)
                .all(|(c, v)| (c.min..=c.max).contains(&v))
    }
}

enum Processor {
    Delay(Box<Echo>),
    Drive(Box<[Drive; 2]>),
    Compressor([Comp; 2]),
    Eq(Box<[EqSlot; 2]>),
    Modulation(Box<[Modulation; 2]>),
    Reverb(Box<Verb>),
    /// effect units, with the values they read
    Unit(Box<[FxUnit; 2]>, i32, [f32; 10]),
    Gate(Box<[Gate; 2]>),
    Crush(Crush),
    Image(Box<Image>),
    /// a model from the table in `effects`
    Effect(Box<Effect>),
}

/// Fewer bits at a lower rate.
#[derive(Default)]
struct Crush {
    phase: f32,
    hold: [f32; 2],
}

/// Width of the stereo picture: the side louder or gone, one side late, the lows in the middle.
struct Image {
    late: DelayLine,
    low: [Biquad; 2],
    delay: Smooth,
}

pub(crate) struct Stage {
    config: Block,
    processor: Processor,
    fs: f32,
    fade: Fade,
    knobs: [Smooth; 3],
}

impl Stage {
    pub(crate) fn new(fs: f32, config: Block) -> Self {
        let processor = match config.kind {
            kind if config.model >= effects::FIRST => {
                Processor::Effect(Box::new(Effect::new(fs, kind, config.model)))
            }
            Kind::Delay => Processor::Delay(Box::new(Echo::new(fs))),
            Kind::Drive => Processor::Drive(Box::new(std::array::from_fn(|_| Drive::new(fs)))),
            Kind::Compressor => Processor::Compressor(std::array::from_fn(|_| Comp::new(fs))),
            Kind::Eq => Processor::Eq(Box::new(std::array::from_fn(|_| EqSlot::new(fs)))),
            Kind::Modulation => {
                Processor::Modulation(Box::new(std::array::from_fn(|_| Modulation::new(fs))))
            }
            Kind::Reverb => Processor::Reverb(Box::new(Verb::new(fs))),
            Kind::Filter | Kind::Pitch => Self::unit(fs),
            Kind::Special => match config.model {
                0 => Processor::Gate(Box::new(std::array::from_fn(|_| Gate::new(fs)))),
                5 => Processor::Crush(Crush::default()),
                6 => Processor::Image(Box::new(Image {
                    late: DelayLine::new((0.032 * fs) as usize),
                    low: [Biquad::new(); 2],
                    delay: Smooth::new(0.0, 60.0, fs),
                })),
                _ => Self::unit(fs),
            },
        };
        let mut stage = Self {
            config,
            processor,
            fs,
            fade: Fade::new(fs, config.enabled),
            knobs: config.values.map(|v| Smooth::new(v as f32, 20.0, fs)),
        };
        stage.configure(config);
        stage
    }

    fn unit(fs: f32) -> Processor {
        let pair = Box::new(std::array::from_fn(|_| FxUnit::new(fs)));
        Processor::Unit(pair, 0, [0.0; 10])
    }

    fn configure(&mut self, config: Block) {
        self.config = config;
        let [a, b, c] = config.values.map(|v| v as f32);
        match &mut self.processor {
            Processor::Delay(e) => e.set(config.model, 0.0),
            Processor::Compressor(pair) => {
                // attack and release make the character: a brick wall, a lamp, a mix bus
                let (ratio, attack, release) = match config.model {
                    1 => (b.max(1.0) * 5.0, 0.5, 60.0),
                    2 => (b, 25.0, 600.0),
                    3 => (b, 30.0, 250.0),
                    _ => (b, 10.0, 150.0),
                };
                for comp in pair {
                    comp.set(a, ratio, attack, release, c, 0.0);
                }
            }
            Processor::Eq(pair) => {
                let v = match config.model {
                    // Q 5 at a width of 1 %, 0.3 at 100 %
                    1 => [
                        0.0,
                        0.0,
                        a,
                        5.0 * 0.06f32.powf(c * 0.01),
                        b,
                        2500.0,
                        1.0,
                        0.0,
                        0.0,
                        0.0,
                        0.0,
                    ],
                    2 => [
                        a.max(20.1),
                        0.0,
                        850.0,
                        0.8,
                        0.0,
                        2500.0,
                        1.0,
                        0.0,
                        0.0,
                        b,
                        c,
                    ],
                    _ => [0.0, a, 850.0, 0.8, b, 2500.0, 1.0, 0.0, c, 0.0, 0.0],
                };
                for eq in pair.iter_mut() {
                    eq.set(0, &v);
                }
            }
            Processor::Reverb(v) => v.set(config.model, a * 0.001, b * 0.01, 0.0, 0.0),
            Processor::Unit(_, kind, v) => {
                (*kind, *v) = unit_values(config.kind, config.model, a, b, c)
            }
            Processor::Image(i) => {
                let fs = self.fs;
                i.low
                    .iter_mut()
                    .for_each(|f| f.highpass(c.max(5.0), std::f32::consts::FRAC_1_SQRT_2, fs));
            }
            Processor::Effect(e) => e.set(a, b, c),
            _ => {}
        }
    }

    /// Take over new values. A change of kind, model or side needs a new stage.
    pub(crate) fn edit(&mut self, value: Block) {
        if value.valid()
            && value.id == self.config.id
            && value.kind == self.config.kind
            && value.model == self.config.model
        {
            self.configure(Block {
                pre: self.config.pre,
                ..value
            });
        }
    }

    pub(crate) fn reset(&mut self) {
        match &mut self.processor {
            Processor::Delay(e) => e.reset(),
            Processor::Reverb(v) => v.reset(),
            Processor::Unit(pair, ..) => pair.iter_mut().for_each(FxUnit::reset),
            Processor::Image(i) => {
                i.late.clear();
                i.low.iter_mut().for_each(Biquad::reset);
            }
            Processor::Effect(e) => e.reset(),
            _ => {}
        }
    }

    pub(crate) fn tick(&mut self, l: f32, r: f32) -> (f32, f32) {
        let cfg = self.config;
        // Pedal processors expect instrument level. That is what arrives in front of the amp;
        // the post-amp bus runs about 20 dB above it.
        let (down, up) = if cfg.pre { (1.0, 1.0) } else { (0.1, 10.0) };
        let f = self.fade.next(cfg.enabled);
        let [a, b, c] = std::array::from_fn(|i| self.knobs[i].next(cfg.values[i] as f32));
        let (x, y) = match &mut self.processor {
            Processor::Effect(e) if e.rings() => {
                let (x, y) = e.tick(l * f, r * f, [a, b, c], cfg.values, down);
                return (l + x * f, r + y * f);
            }
            Processor::Effect(e) => e.tick(l, r, [a, b, c], cfg.values, down),
            Processor::Delay(e) => {
                let (x, y) = e.tick(
                    l * f,
                    r * f,
                    cfg.values[0] as f32,
                    b * 0.01,
                    c * 0.01,
                    0.0,
                    1.0,
                    0.5,
                );
                return (l + x * f, r + y * f);
            }
            Processor::Reverb(v) => {
                let (x, y) = v.tick(l * f, r * f, 12.0, c * 0.01, 0.0);
                return (l + x * f, r + y * f);
            }
            Processor::Drive(pair) => {
                let run = |d: &mut Drive, x| {
                    d.tick(x * down, cfg.model, a * 0.01, b * 0.01, c * 0.01) * up
                };
                (run(&mut pair[0], l), run(&mut pair[1], r))
            }
            Processor::Compressor(pair) => {
                (pair[0].tick(l * down) * up, pair[1].tick(r * down) * up)
            }
            Processor::Eq(pair) => (pair[0].tick(l), pair[1].tick(r)),
            Processor::Modulation(pair) => {
                let x = pair[0].tick(l, cfg.model, a * 0.001, b * 0.01, c * 0.01).0;
                let y = pair[1].tick(r, cfg.model, a * 0.001, b * 0.01, c * 0.01).1;
                // Tremolo and rotary supply a fully wet output.
                if matches!(cfg.model, 3 | 4) {
                    return (l + f * c * 0.01 * (x - l), r + f * c * 0.01 * (y - r));
                }
                (x, y)
            }
            Processor::Unit(pair, kind, v) => {
                let mut run = |i: usize, x: f32| pair[i].tick(x * down, *kind, v, -1.0) * up;
                (run(0, l), run(1, r))
            }
            Processor::Gate(pair) => {
                let floor = db(-b);
                let g = db(c);
                let mut run = |i: usize, x: f32| {
                    let open = pair[i].tick(x * down, a) * up;
                    (open + floor * (x - open)) * g
                };
                (run(0, l), run(1, r))
            }
            Processor::Crush(s) => {
                s.phase += b / self.fs;
                if s.phase >= 1.0 {
                    s.phase = s.phase.fract();
                    // full scale of the converter is the level the bus runs at
                    let steps = 2f32.powf(a - 1.0);
                    s.hold = [l, r].map(|x| (x * down * steps).round() / steps * up);
                }
                let mix = c * 0.01;
                (l + mix * (s.hold[0] - l), r + mix * (s.hold[1] - r))
            }
            Processor::Image(i) => {
                let mut side = 0.5 * (l - r) * a * 0.01;
                if cfg.values[2] > 0 {
                    let once = i.low[0].tick(side);
                    side = i.low[1].tick(once);
                }
                let mid = 0.5 * (l + r);
                i.late.push(mid - side);
                let late = i.delay.next(b * 0.001 * self.fs);
                (mid + side, i.late.read(late))
            }
        };
        (l + f * (x - l), r + f * (y - r))
    }
}

/// What an effect unit (`fxunit::FX_KINDS`) plays for a model of the rack, and its values.
fn unit_values(kind: Kind, model: i32, a: f32, b: f32, c: f32) -> (i32, [f32; 10]) {
    let (x, y, z) = (a * 0.01, b * 0.01, c * 0.01);
    match (kind, model) {
        (Kind::Filter, 0) => (1, [0.0, 0.0, y, x, 1.0, 0.0, z, 1.0 - z, 0.0, 1.0]),
        (Kind::Filter, 1) => (1, [1.0, 0.5, 0.4, a * 0.001, y, 0.0, z, 1.0 - z, 0.0, 1.0]),
        (Kind::Filter, 2) => (1, [2.0, x, y, 0.0, 0.0, 0.0, z, 1.0 - z, 0.0, 1.0]),
        // a to o and back
        (Kind::Filter, _) => (6, [0.0, 3.0, a * 0.001, y, 1.0, 0.5, 0.5, 1.0, 0.0, 0.0]),
        (Kind::Pitch, 1) => (2, [-12.0, x, -24.0, y, z, 0.0, 0.0, 0.0, 0.0, 0.0]),
        (Kind::Pitch, 2) => (
            2,
            [
                x,
                0.5 * z,
                -x,
                0.5 * z,
                1.0 - 0.5 * z,
                0.0,
                b,
                0.0,
                0.0,
                0.0,
            ],
        ),
        (Kind::Pitch, _) => (2, [a, y, 0.0, 0.0, z, 0.0, 0.0, 0.0, 0.0, 0.0]),
        (_, 1) => (3, [x, b * 0.001, z, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        (_, 2) => (
            7,
            [b - 1.0, a * 0.001, z, 1.0 - z, 0.6, 0.0, 0.0, 0.0, 0.0, 0.0],
        ),
        (_, 3) => (4, [a * 0.001, y, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        _ => (5, [a, 0.0, y, z, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    }
}

/// Clean processors for the fixed order, for the moment it takes over from a board: what is in
/// its delay lines then is as old as the last time it played.
pub(crate) struct Fresh {
    pub delay: Echo,
    pub delay2: Echo,
    pub reverb: Verb,
    pub units: [FxUnit; FX_SLOTS],
    pub modu: Modulation,
    pub drive: Drive,
    pub comp: Comp,
}

#[derive(Default)]
pub struct Rack {
    stages: Vec<Stage>,
    /// the user's own order: plays the preset's effects as well, instead of the chain
    pub(crate) board: Option<Board>,
    pub(crate) fresh: Option<Box<Fresh>>,
}

impl Rack {
    /// The rack behind (or in front of) the fixed order.
    pub fn prepare(fs: f32, blocks: &[Block]) -> Self {
        assert!(blocks.len() <= LIMIT && blocks.iter().all(Block::valid));
        Self {
            stages: blocks.iter().map(|&b| Stage::new(fs, b)).collect(),
            board: None,
            fresh: None,
        }
    }

    /// `route`: run the preset's effects and the rack blocks in this order instead of the fixed
    /// one. `None` goes back to the fixed order after a route.
    pub fn prepare_routed(fs: f32, blocks: &[Block], route: Option<&Route>, p: &Params) -> Self {
        Self::prepare_twinned(fs, blocks, &[], route, p)
    }

    /// [`Self::prepare_routed`] with second copies of preset blocks; only a route can play them.
    pub fn prepare_twinned(
        fs: f32,
        blocks: &[Block],
        twins: &[Twin],
        route: Option<&Route>,
        p: &Params,
    ) -> Self {
        let Some(route) = route else {
            return Self {
                fresh: Some(Box::new(Fresh {
                    delay: Echo::new(fs),
                    delay2: Echo::new(fs),
                    reverb: Verb::new(fs),
                    units: std::array::from_fn(|_| FxUnit::new(fs)),
                    modu: Modulation::new(fs),
                    drive: Drive::new(fs),
                    comp: Comp::new(fs),
                })),
                ..Self::prepare(fs, blocks)
            };
        };
        assert!(blocks.len() <= LIMIT && blocks.iter().all(Block::valid) && route.valid());
        assert!(twins.len() <= TWINS);
        Self {
            stages: Vec::new(),
            board: Some(Board::new(fs, route, blocks, twins, p)),
            fresh: None,
        }
    }

    pub(crate) fn mix(&mut self, n: usize, mix: PathMix) {
        if let Some(b) = &mut self.board {
            b.mix(n, mix);
        }
    }

    pub(crate) fn edit(&mut self, value: Block) {
        if let Some(b) = &mut self.board {
            b.edit(value);
        } else if let Some(s) = self.stages.iter_mut().find(|s| s.config.id == value.id) {
            if value.pre == s.config.pre {
                s.edit(value);
            }
        }
    }

    /// What this order feeds amps A and B. `raw`: the guitar; `legacy`: the same behind the
    /// preset's pedals in the fixed order.
    #[inline]
    pub(crate) fn front(&mut self, legacy: f32, raw: f32, dual: bool, midi: f32) -> (f32, f32) {
        let Some(b) = &mut self.board else {
            let x = self.tick_pre(legacy);
            return (x, x);
        };
        let x = b.mono(Seg::Pre, raw, midi);
        let y = if dual { b.mono(Seg::B1, x, midi) } else { x };
        (b.mono(Seg::A1, x, midi), y)
    }

    /// Between amp A and its cabinet.
    #[inline]
    pub(crate) fn between(&mut self, x: f32, midi: f32) -> f32 {
        match &mut self.board {
            Some(b) => b.mono(Seg::Loop, x, midi),
            None => x,
        }
    }

    /// Between amp B and its cabinet.
    #[inline]
    pub(crate) fn between_b(&mut self, x: f32, midi: f32) -> f32 {
        match &mut self.board {
            Some(b) => b.mono(Seg::LoopB, x, midi),
            None => x,
        }
    }

    pub(crate) fn has_loop_b(&self) -> bool {
        self.board.as_ref().is_some_and(Board::has_loop_b)
    }

    /// A stereo segment on `x`; the fixed order has nothing there and passes `legacy` on.
    #[inline]
    pub(crate) fn wide(
        &mut self,
        seg: Seg,
        legacy: (f32, f32),
        x: (f32, f32),
        midi: f32,
    ) -> (f32, f32) {
        match &mut self.board {
            Some(b) => b.stereo(seg, x.0, x.1, midi),
            None => legacy,
        }
    }

    pub(crate) fn gate(&self) -> Option<(&Gate, bool)> {
        self.board.as_ref()?.gate()
    }

    /// The blocks in front of the (mono) amp.
    pub(crate) fn tick_pre(&mut self, mut x: f32) -> f32 {
        for s in self.stages.iter_mut().filter(|s| s.config.pre) {
            let (l, r) = s.tick(x, x);
            x = 0.5 * (l + r);
        }
        x
    }

    /// The blocks behind the amp.
    pub fn tick(&mut self, mut l: f32, mut r: f32) -> (f32, f32) {
        for s in self.stages.iter_mut().filter(|s| !s.config.pre) {
            (l, r) = s.tick(l, r);
        }
        (l, r)
    }

    /// The end of the line: a board's last segment on `merged`, or the rack behind the fixed
    /// order's delays and reverb (`l`, `r`).
    #[inline]
    pub(crate) fn finish(&mut self, l: f32, r: f32, merged: (f32, f32), midi: f32) -> (f32, f32) {
        match &mut self.board {
            Some(b) => b.stereo(Seg::Main, merged.0, merged.1, midi),
            None => self.tick(l, r),
        }
    }

    pub(crate) fn reset(&mut self) {
        self.stages.iter_mut().for_each(Stage::reset);
        if let Some(b) = &mut self.board {
            b.reset();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn two_delays_have_independent_repeats_and_feed_each_other() {
        let delay = |id, ms| Block {
            values: [ms, 0, 100],
            ..Block::new(id, Kind::Delay)
        };
        let mut rack = Rack::prepare(48000.0, &[delay(1, 50), delay(2, 80)]);
        let mut output = vec![0.0; 7000];
        for (i, y) in output.iter_mut().enumerate() {
            let (left, right) = rack.tick(if i == 0 { 1.0 } else { 0.0 }, 0.0);
            *y = left;
            assert_eq!(right, 0.0);
        }
        for ms in [50, 80, 130] {
            let offset = ms * 48;
            assert!(
                output[offset - 2..offset + 12]
                    .iter()
                    .any(|x| x.abs() > 0.1),
                "missing echo at {ms} ms"
            );
        }
        assert!(output[1..2398].iter().all(|v| *v == 0.0));
    }

    #[test]
    fn a_pre_block_runs_only_in_front_of_the_amp() {
        let drive = Block {
            pre: true,
            ..Block::new(1, Kind::Drive)
        };
        let mut rack = Rack::prepare(48000.0, &[drive]);
        let mut delta = 0.0;
        for i in 0..4000 {
            let x = 0.1 * (i as f32 * 0.111).sin();
            assert_eq!(rack.tick(x, x), (x, x));
            delta += (rack.tick_pre(x) - x).abs();
        }
        assert!(delta / 4000.0 > 0.001);
    }

    #[test]
    fn every_model_is_finite_and_bypasses_both_channels() {
        for kind in Kind::ALL {
            for &(model, name) in kind.models() {
                let mut block = Block::new(1, kind);
                block.set_model(model);
                assert!(block.valid(), "{name}");
                let mut rack = Rack::prepare(48000.0, &[block]);
                for i in 0..6000 {
                    if i == 1000 {
                        block.values = kind.controls(model).map(|c| c.max);
                        rack.edit(block);
                    }
                    if i == 5000 {
                        block.enabled = false;
                        rack.edit(block);
                    }
                    let (l, r) = ((i as f32 * 0.071).sin(), (i as f32 * 0.03).cos());
                    let (a, b) = rack.tick(l, r);
                    assert!(a.is_finite() && b.is_finite(), "{name}");
                    if i > 5500 {
                        assert_eq!((a, b), (l, r), "{name}");
                    }
                }
            }
        }
    }

    #[test]
    fn eq_before_drive_and_after_drive_sound_different() {
        let eq = Block {
            values: [0, 12, 0],
            ..Block::new(1, Kind::Eq)
        };
        let drive = Block::new(2, Kind::Drive);
        let mut pre = Rack::prepare(48000.0, &[eq, drive]);
        let mut post = Rack::prepare(48000.0, &[drive, eq]);
        let mut delta = 0.0;
        for i in 0..8000 {
            let input = (i as f32 * 0.111).sin();
            let a = pre.tick(input, 0.0);
            let b = post.tick(input, 0.0);
            assert_eq!(a.1, 0.0);
            assert_eq!(b.1, 0.0);
            delta += (a.0 - b.0).abs();
        }
        assert!(delta / 8000.0 > 0.01);
    }

    /// Plays `x(i)` on both sides through one block, returns the left and right of the last half.
    fn through(block: Block, x: impl Fn(usize) -> (f32, f32)) -> Vec<(f32, f32)> {
        let mut rack = Rack::prepare(48000.0, &[block]);
        let out = (0..96000).map(|i| {
            let (l, r) = x(i);
            rack.tick(l, r)
        });
        out.skip(48000).collect()
    }

    fn model(kind: Kind, model: i32, values: [i32; 3]) -> Block {
        let mut b = Block::new(1, kind);
        b.set_model(model);
        b.values = values;
        assert!(b.valid());
        b
    }

    fn tone(hz: f32) -> impl Fn(usize) -> (f32, f32) {
        move |i| {
            let x = (i as f32 * hz * std::f32::consts::TAU / 48000.0).sin();
            (x, x)
        }
    }

    /// How much of `hz` is in the left side.
    fn level(x: &[(f32, f32)], hz: f32) -> f32 {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, v) in x.iter().enumerate() {
            let p = i as f32 * hz * std::f32::consts::TAU / 48000.0;
            re += v.0 * p.cos();
            im += v.0 * p.sin();
        }
        2.0 * (re * re + im * im).sqrt() / x.len() as f32
    }

    #[test]
    fn the_octaver_adds_the_octave_below() {
        let out = through(model(Kind::Pitch, 1, [100, 0, 0]), tone(440.0));
        assert!(level(&out, 220.0) > 0.5, "{}", level(&out, 220.0));
        assert!(level(&out, 440.0) < 0.1);
    }

    #[test]
    fn the_parametric_eq_moves_its_own_band() {
        let block = model(Kind::Eq, 1, [1000, 12, 30]);
        let gain = |hz| level(&through(block, tone(hz)), hz);
        assert!((gain(1000.0) - 3.98).abs() < 0.1, "{}", gain(1000.0));
        assert!((gain(100.0) - 1.0).abs() < 0.1);
        let cut = model(Kind::Eq, 2, [200, 5000, 0]);
        let gain = |hz| level(&through(cut, tone(hz)), hz);
        assert!(gain(60.0) < 0.05 && gain(12000.0) < 0.1 && gain(1000.0) > 0.9);
    }

    #[test]
    fn the_gate_closes_on_noise_and_the_image_folds_to_mono() {
        let quiet = |i: usize| {
            let x = 0.01 * (i as f32 * 0.37).sin();
            (x, x)
        };
        let out = through(model(Kind::Special, 0, [-40, 60, 0]), quiet);
        assert!(out[40000..].iter().all(|v| v.0.abs() < 0.001));
        let wide = |i: usize| ((i as f32 * 0.1).sin(), (i as f32 * 0.13).sin());
        let out = through(model(Kind::Special, 6, [0, 0, 0]), wide);
        assert!(out[1000..].iter().all(|v| (v.0 - v.1).abs() < 1e-3));
    }

    #[test]
    fn a_new_model_keeps_the_knobs_that_mean_the_same() {
        let mut b = model(Kind::Compressor, 0, [-30, 8, 2]);
        b.set_model(2);
        assert_eq!(b.values, [-30, 8, 2]);
        let mut b = model(Kind::Eq, 0, [3, 4, 5]);
        b.set_model(1);
        assert_eq!(b.values, [800, 0, 50]);
        assert!(b.valid());
    }
}
