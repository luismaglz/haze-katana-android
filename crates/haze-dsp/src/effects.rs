//! The larger half of the effects of the rack. A model is one row of `table`: filters, clipping,
//! heads, stages, ranges. The engines here play the rows.
//!
//! Model codes start at [`FIRST`]; the codes below are the effects the KATANA has too, and live
//! in `rack`, `blocks`, `fx` and `fxunit`. Everything is allocated in `new`.
use crate::blocks::DRIVE_MODELS;
use crate::filters::{db, flush, lncosh, Adaa, Biquad, DelayLine, Oversampler4, Smooth};
use crate::fx::{Comp, EqSlot, Tank, Verb, DELAY_TYPES, REVERB_TYPES};
use crate::fxunit::{FxUnit, Svf, Voice};
use crate::rack::{Control, Kind};
use std::f32::consts::{FRAC_1_SQRT_2, PI, TAU};

mod table;
use table::*;

pub const FIRST: i32 = 100;

type Band = (f32, f32, f32);

// ------------------------------------------------------------------ knobs

const fn knob(
    label: &'static str,
    unit: &'static str,
    min: i32,
    max: i32,
    initial: i32,
) -> Control {
    Control {
        label,
        unit,
        min,
        max,
        initial,
    }
}
const fn percent(label: &'static str, initial: i32) -> Control {
    knob(label, "%", 0, 100, initial)
}
const fn gain(label: &'static str) -> Control {
    knob(label, " dB", -12, 12, 0)
}
const fn hz(label: &'static str, min: i32, max: i32, initial: i32) -> Control {
    knob(label, " Hz", min, max, initial)
}
const OUTPUT: Control = gain("Output");
const RATE: Control = knob("Rate", " mHz", 50, 8000, 800);

/// The knobs of a model of this module.
pub(crate) fn controls(kind: Kind, model: i32) -> [Control; 3] {
    let i = (model - FIRST) as usize;
    match kind {
        Kind::Compressor if COMPS[i].pedal => [
            percent("Sustain", 50),
            percent("Attack", 50),
            percent("Level", 50),
        ],
        Kind::Compressor => [
            knob("Threshold", " dB", -60, 0, -18),
            knob("Ratio", ":1", 1, 20, 4),
            knob("Makeup", " dB", 0, 18, 3),
        ],
        Kind::Eq => EQS[i].knobs,
        Kind::Modulation => [
            RATE,
            percent("Depth", 55),
            percent(
                "Mix",
                match MOTIONS[i].motion {
                    Motion::Sweep(_) | Motion::Phase(_) => 50,
                    _ => 100,
                },
            ),
        ],
        Kind::Filter => match FILTERS[i].source {
            Source::Touch(..) => [
                percent("Sens", 50),
                percent("Peak", 45),
                percent("Mix", 100),
            ],
            Source::Fixed => [
                percent("Position", 55),
                percent("Peak", 45),
                percent("Mix", 100),
            ],
            _ => [
                knob("Rate", " mHz", 50, 8000, 900),
                percent("Depth", 80),
                percent("Mix", 100),
            ],
        },
        Kind::Pitch => PITCHES[i].knobs,
        Kind::Special => TRICKS[i].2,
        // these play the same three knobs whatever the model
        Kind::Drive | Kind::Delay | Kind::Reverb => kind.controls(kind.models()[0].0),
    }
}

type Name = (i32, &'static str);

/// The models of a kind: the ones it has elsewhere, then the rows of a table.
macro_rules! models {
    ($name:ident, $old:expr, $table:ident, $row:ident => $label:expr) => {
        pub(crate) static $name: [Name; $old.len() + $table.len()] = {
            let old = $old;
            let mut all = [(0, ""); $old.len() + $table.len()];
            let mut i = 0;
            while i < all.len() {
                all[i] = if i < old.len() {
                    old[i]
                } else {
                    let $row = &$table[i - old.len()];
                    (FIRST + (i - old.len()) as i32, $label)
                };
                i += 1;
            }
            all
        };
    };
}

const DRIVE_CODES: [Name; DRIVE_MODELS.len()] = {
    let mut all = [(0, ""); DRIVE_MODELS.len()];
    let mut i = 0;
    while i < all.len() {
        all[i] = (i as i32, DRIVE_MODELS[i]);
        i += 1;
    }
    all
};
const COMP_CODES: [Name; 4] = [
    (0, "Compressor"),
    (1, "Limiter"),
    (2, "Opto Leveler"),
    (3, "Bus Glue"),
];
const EQ_CODES: [Name; 3] = [(0, "3-band EQ"), (1, "Parametric EQ"), (2, "Cut Filters")];
const MOD_CODES: [Name; 5] = [
    (0, "Chorus"),
    (1, "Flanger"),
    (2, "Phaser"),
    (3, "Tremolo"),
    (4, "Rotary"),
];
const FILTER_CODES: [Name; 4] = [
    (0, "Touch Wah"),
    (1, "Auto Wah"),
    (2, "Fixed Wah"),
    (3, "Vowel Filter"),
];
const PITCH_CODES: [Name; 3] = [(0, "Pitch Shifter"), (1, "Octaver"), (2, "Detune")];
const SPECIAL_CODES: [Name; 7] = [
    (0, "Noise Gate"),
    (1, "Swell"),
    (2, "Slicer"),
    (3, "Vibrato"),
    (4, "Ring Modulator"),
    (5, "Bit Crusher"),
    (6, "Stereo Image"),
];

models!(ALL_DRIVES, DRIVE_CODES, DRIVES, r => r.name);
models!(ALL_DELAYS, DELAY_TYPES, ECHOES, r => r.name);
models!(ALL_REVERBS, REVERB_TYPES, SPACES, r => r.name);
models!(ALL_COMPS, COMP_CODES, COMPS, r => r.name);
models!(ALL_EQS, EQ_CODES, EQS, r => r.name);
models!(ALL_MODULATIONS, MOD_CODES, MOTIONS, r => r.name);
models!(ALL_FILTERS, FILTER_CODES, FILTERS, r => r.name);
models!(ALL_PITCHES, PITCH_CODES, PITCHES, r => r.name);
models!(ALL_SPECIALS, SPECIAL_CODES, TRICKS, r => r.0);

// ------------------------------------------------------------------ movement

#[derive(Clone, Copy, PartialEq)]
enum Lfo {
    Sine,
    Triangle,
    /// rising, with a quick way back
    Ramp,
    /// a square with rounded edges
    Square,
    /// a lamp and a photocell: quick up, slow down
    Lamp,
    /// two sines that never line up
    Double,
    /// a new random place every turn, gliding there
    Random,
    /// the same, jumping there
    Hold,
}

/// Evenly spread in −1..1, the same for the same `n`.
fn dice(n: u32) -> f32 {
    let mut h = n.wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
    h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    (h & 0xffff) as f32 / 32767.5 - 1.0
}

/// Turns since the start, whole and part.
#[derive(Clone, Copy, Default)]
struct Clock {
    turn: u32,
    part: f32,
}

impl Clock {
    #[inline]
    fn next(&mut self, hz: f32, fs: f32) {
        self.part += hz / fs;
        if self.part >= 1.0 {
            self.part = self.part.fract();
            self.turn = self.turn.wrapping_add(1);
        }
    }

    /// −1..1, `ahead` turns later than the clock.
    #[inline]
    fn wave(&self, shape: Lfo, ahead: f32) -> f32 {
        let at = self.part + ahead;
        let (turn, p) = (self.turn.wrapping_add(at as u32), at.fract());
        match shape {
            Lfo::Sine => (p * TAU).sin(),
            Lfo::Triangle => 1.0 - 4.0 * (p - 0.5).abs(),
            Lfo::Ramp => {
                if p < 0.94 {
                    p * (2.0 / 0.94) - 1.0
                } else {
                    1.0 - (p - 0.94) * (2.0 / 0.06)
                }
            }
            Lfo::Square => ((p * TAU).sin() * 9.0).clamp(-1.0, 1.0),
            Lfo::Lamp => {
                let s = 0.5 + 0.5 * ((p + 0.08 * (p * TAU).sin()) * TAU).sin();
                2.0 * s * s * s.sqrt() - 1.0
            }
            Lfo::Double => {
                // 0.38 of a turn per turn: continuous over whole turns
                let slow = ((turn % 50) as f32 + p) * 0.38;
                0.6 * (p * TAU).sin() + 0.4 * (slow * TAU).sin()
            }
            Lfo::Random => {
                let (a, b) = (dice(turn), dice(turn.wrapping_add(1)));
                a + (b - a) * (0.5 - 0.5 * (p * PI).cos())
            }
            Lfo::Hold => dice(turn),
        }
    }
}

/// Follows the level: up in `attack`, down in `release` ms.
#[derive(Clone, Copy, Default)]
struct Follow {
    v: f32,
    up: f32,
    down: f32,
}

impl Follow {
    fn new(attack: f32, release: f32, fs: f32) -> Self {
        let k = |ms: f32| 1.0 - (-1000.0 / (ms * fs)).exp();
        Self {
            v: 0.0,
            up: k(attack),
            down: k(release),
        }
    }
    #[inline]
    fn next(&mut self, x: f32) -> f32 {
        let a = x.abs();
        self.v = flush(self.v + (a - self.v) * if a > self.v { self.up } else { self.down });
        self.v
    }
}

/// tanh-like, exact at 0; ±1 from ±3 on.
#[inline]
fn soft(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

/// Clips at 1/`k` and leaves small signals alone.
#[inline]
fn warm(x: f32, k: f32) -> f32 {
    if k > 0.0 {
        soft(x * k) / k
    } else {
        x
    }
}

// ------------------------------------------------------------------ drives

#[derive(Clone, Copy)]
enum Shape {
    Tanh,
    /// bends early, never quite flat
    Germ,
    /// straight up to a hard ceiling
    Hard(f64),
    /// the lower half bends this much sooner
    Asym(f64),
    /// clean up to ±3
    Rail,
    /// folds back over itself
    Fold,
    /// a dead zone around zero, as a starved transistor has
    Cross(f64),
}

impl Shape {
    #[inline]
    fn at(self, x: f64) -> f64 {
        match self {
            Shape::Tanh => x.tanh(),
            Shape::Germ => x / (1.0 + x.abs()),
            Shape::Hard(k) => x.clamp(-k, k) / k,
            Shape::Asym(k) if x < 0.0 => (x * k).tanh() / k,
            Shape::Asym(_) => x.tanh(),
            Shape::Rail => (x / 3.0).tanh() * 3.0,
            Shape::Fold => x.sin(),
            Shape::Cross(d) => ((x.abs() - d).max(0.0)).tanh().copysign(x),
        }
    }

    /// Antiderivative of `at`, for `Adaa`.
    #[inline]
    fn area(self, x: f64) -> f64 {
        let a = x.abs();
        match self {
            Shape::Tanh => lncosh(x),
            Shape::Germ => a - a.ln_1p(),
            Shape::Hard(k) if a <= k => 0.5 * x * x / k,
            Shape::Hard(k) => a - 0.5 * k,
            Shape::Asym(k) if x < 0.0 => lncosh(x * k) / (k * k),
            Shape::Asym(_) => lncosh(x),
            Shape::Rail => lncosh(x / 3.0) * 9.0,
            Shape::Fold => -x.cos(),
            Shape::Cross(d) => lncosh((a - d).max(0.0)),
        }
    }
}

/// What the tone knob does.
#[derive(Clone, Copy)]
enum Tone {
    /// a low-pass between these, Hz
    Cut(f32, f32),
    /// a shelf from here, ± dB
    Shelf(f32, f32),
    /// from a low-pass at the first to a high-pass at the second, Hz
    Blend(f32, f32),
}

struct DriveSpec {
    name: &'static str,
    /// in front of the clipping: low cut Hz, a peak (Hz, Q, dB)
    hp: f32,
    peak: Band,
    /// dB with the gain knob at 0 and at 100
    gain: (f32, f32),
    shape: Shape,
    /// gain into a second, soft stage, dB; 0 none
    second: f32,
    /// how much of the signal is folded to its octave
    octave: f32,
    /// input level under which the notes choke
    gate: f32,
    /// the guitar mixed back in
    clean: f32,
    /// off centre: even harmonics
    bias: f64,
    tone: Tone,
    eq: Band,
    out: f32,
}

struct Pedal {
    spec: &'static DriveSpec,
    fs: f32,
    os: Oversampler4,
    adaa: [Adaa; 3],
    pre: [Biquad; 2],
    post: [Biquad; 3],
    dc: Biquad,
    level: Follow,
    open: f32,
    /// offset of the folded signal
    lean: f32,
    tone: f32,
    n: u32,
}

impl Pedal {
    fn new(fs: f32, spec: &'static DriveSpec) -> Self {
        let mut p = Self {
            spec,
            fs,
            os: Oversampler4::new(fs),
            adaa: [Adaa::default(); 3],
            pre: [Biquad::new(); 2],
            post: [Biquad::new(); 3],
            dc: Biquad::new(),
            level: Follow::new(1.0, 60.0, fs),
            open: 0.0,
            lean: 0.0,
            tone: -1.0,
            n: 0,
        };
        p.pre[0].highpass(spec.hp, FRAC_1_SQRT_2, fs);
        p.pre[1].peak(spec.peak.0, spec.peak.1, spec.peak.2, fs);
        p.post[2].peak(spec.eq.0, spec.eq.1, spec.eq.2, fs);
        p.dc.highpass(20.0, FRAC_1_SQRT_2, fs);
        p
    }

    fn voice(&mut self, tone: f32) {
        if (tone - self.tone).abs() < 1e-3 {
            return;
        }
        self.tone = tone;
        let [a, b, _] = &mut self.post;
        match self.spec.tone {
            Tone::Cut(lo, hi) => a.lowpass(lo * (hi / lo).powf(tone), 0.65, self.fs),
            Tone::Shelf(at, gain) => {
                a.high_shelf(at, (tone - 0.5) * 2.0 * gain, self.fs);
                b.lowpass(8500.0, 0.6, self.fs);
            }
            Tone::Blend(lo, hi) => {
                a.lowpass(lo, 0.5, self.fs);
                b.highpass(hi, 0.5, self.fs);
            }
        }
    }

    #[inline]
    fn tick(&mut self, x: f32, amount: f32, tone: f32, level: f32) -> f32 {
        let s = self.spec;
        if self.n % 16 == 0 {
            self.voice(tone);
        }
        self.n = self.n.wrapping_add(1);
        let u = self.pre[0].tick(x);
        let u = self.pre[1].tick(u) * db(s.gain.0 + (s.gain.1 - s.gain.0) * amount);
        let [a0, a1, a2] = &mut self.adaa;
        let (lean, lean_k) = (&mut self.lean, TAU * 120.0 / (4.0 * self.fs));
        let rest = s.shape.at(s.bias);
        let second = if s.second > 0.0 { db(s.second) } else { 0.0 };
        let mut y = self.os.process(u, |u| {
            let u = if s.octave > 0.0 {
                let up = a0.process(u, f64::abs, |x| 0.5 * x * x.abs());
                let v = u + s.octave * (up - u);
                // folding leaves an offset; a capacitor takes it off before the clipping
                *lean += (v - *lean) * lean_k;
                v - *lean
            } else {
                u
            };
            let v = a1.process(
                u,
                |x| s.shape.at(x + s.bias) - rest,
                |x| s.shape.area(x + s.bias) - rest * x,
            );
            if second > 0.0 {
                a2.process(v * second, f64::tanh, lncosh)
            } else {
                v
            }
        });
        if s.gate > 0.0 {
            let want = (self.level.next(x) > s.gate) as i32 as f32;
            self.open += (want - self.open) * if want > self.open { 0.02 } else { 0.0015 };
            y *= self.open;
        }
        y = match s.tone {
            Tone::Cut(..) => self.post[0].tick(y),
            Tone::Shelf(..) => {
                let y = self.post[0].tick(y);
                self.post[1].tick(y)
            }
            Tone::Blend(..) => {
                let (low, high) = (self.post[0].tick(y), self.post[1].tick(y));
                (low * (1.0 - tone) + high * tone) * 1.4
            }
        };
        y = self.post[2].tick(y) + x * s.clean * 3.0;
        flush(self.dc.tick(y) * db(-12.0 + level * 24.0 + s.out))
    }
}

// ------------------------------------------------------------------ delays

struct EchoSpec {
    name: &'static str,
    /// what every pass loses, Hz
    lp: f32,
    hp: f32,
    /// tape or bucket saturation
    sat: f32,
    /// slow drift: Hz, ms
    wow: (f32, f32),
    /// fast drift at 7 Hz, ms
    flutter: f32,
    /// where the line is heard: part of the time, gain, −1 left .. 1 right
    heads: &'static [(f32, f32, f32)],
    /// the repeats change sides
    cross: bool,
    /// time of the right side over the left
    spread: f32,
    /// diffusion per pass
    smear: f32,
    /// semitones per pass
    shift: f32,
    /// sample rate of the memory, Hz; 0 clean
    crush: f32,
    /// a filter moving over the repeats, Hz
    sweep: f32,
    /// how far the repeats step back while one plays
    duck: f32,
    /// tremolo on the repeats, Hz
    trem: f32,
    out: f32,
}

struct Repeats {
    spec: &'static EchoSpec,
    fs: f32,
    lines: [DelayLine; 2],
    time: Smooth,
    primed: bool,
    lp: [Biquad; 2],
    hp: [Biquad; 2],
    smear: [[DelayLine; 2]; 2],
    smear_len: [usize; 2],
    voices: [Voice; 2],
    hold: [f32; 2],
    hold_at: f32,
    svf: [Svf; 2],
    slow: Clock,
    fast: Clock,
    /// of `sweep` or `trem`
    motion: Clock,
    level: Follow,
    n: u32,
}

impl Repeats {
    fn new(fs: f32, spec: &'static EchoSpec) -> Self {
        let smear_len = [0.0131, 0.0293].map(|s: f32| (s * fs) as usize);
        let mut e = Self {
            spec,
            fs,
            lines: std::array::from_fn(|_| DelayLine::new((2.2 * fs) as usize)),
            time: Smooth::new(0.0, 120.0, fs),
            primed: false,
            lp: [Biquad::new(); 2],
            hp: [Biquad::new(); 2],
            smear: std::array::from_fn(|_| smear_len.map(|n| DelayLine::new(n + 4))),
            smear_len,
            voices: [Voice::default(); 2],
            hold: [0.0; 2],
            hold_at: 0.0,
            svf: [Svf::default(); 2],
            slow: Clock::default(),
            fast: Clock::default(),
            motion: Clock::default(),
            level: Follow::new(4.0, 260.0, fs),
            n: 0,
        };
        for i in 0..2 {
            e.lp[i].lowpass(spec.lp.min(0.45 * fs), 0.6, fs);
            e.hp[i].highpass(spec.hp, 0.6, fs);
        }
        e
    }

    fn reset(&mut self) {
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.smear.iter_mut().flatten().for_each(DelayLine::clear);
        let filters = self.lp.iter_mut().chain(&mut self.hp);
        filters.for_each(Biquad::reset);
        self.svf = [Svf::default(); 2];
        self.hold = [0.0; 2];
        self.level.v = 0.0;
    }

    /// The repeats alone. `down`: from the level of `l` and `r` to that of a guitar.
    #[inline]
    fn tick(&mut self, l: f32, r: f32, ms: f32, fb: f32, down: f32) -> (f32, f32) {
        let (s, fs) = (self.spec, self.fs);
        let want = ms.clamp(1.0, 2000.0) * 0.001 * fs;
        if !self.primed {
            self.primed = true;
            self.time.v = want;
        }
        let n = self.time.next(want);
        self.slow.next(s.wow.0, fs);
        self.fast.next(7.0, fs);
        self.motion.next(s.sweep.max(s.trem), fs);
        let drift = (s.wow.1 * (1.0 + self.slow.wave(Lfo::Double, 0.0))
            + s.flutter * (1.0 + self.fast.wave(Lfo::Sine, 0.0)))
            * 0.001
            * fs;
        let (mut wl, mut wr) = (0.0, 0.0);
        for &(at, gain, pan) in s.heads {
            let a = self.lines[0].read(n * at + drift);
            let b = self.lines[1].read(n * at * s.spread + drift);
            wl += a * gain * (1.0 - pan).min(1.0);
            wr += b * gain * (1.0 + pan).min(1.0);
        }
        let back = if s.shift != 0.0 {
            let ratio = 2f32.powf(s.shift / 12.0);
            let [a, b] = &mut self.voices;
            let win = 0.05 * fs;
            [
                a.tick(&self.lines[0], ratio, win, n),
                b.tick(&self.lines[1], ratio, win, n),
            ]
        } else {
            [
                self.lines[0].read(n + drift),
                self.lines[1].read(n * s.spread + drift),
            ]
        };
        let fb = fb.clamp(0.0, 1.0) * 0.98;
        let input = if s.cross {
            [(l + r) * 0.5 + back[1] * fb, back[0] * fb]
        } else {
            [l + back[0] * fb, r + back[1] * fb]
        };
        let fresh = if s.crush > 0.0 {
            self.hold_at += s.crush / fs;
            let fresh = self.hold_at >= 1.0;
            self.hold_at = self.hold_at.fract();
            fresh
        } else {
            false
        };
        for (i, x) in input.into_iter().enumerate() {
            let mut y = self.lp[i].tick(self.hp[i].tick(x));
            if s.smear > 0.0 {
                for (line, len) in self.smear[i].iter_mut().zip(self.smear_len) {
                    let old = line.tap(len - 1);
                    let v = y + old * s.smear;
                    line.push(flush(v));
                    y = old - v * s.smear;
                }
            }
            if s.crush > 0.0 {
                if fresh {
                    // 8 bits of a converter that clips where the guitar peaks
                    self.hold[i] = (y * down * 128.0).round() / (128.0 * down);
                }
                y = self.hold[i];
            }
            let y = if s.sat > 0.0 {
                warm(y * down, s.sat) / down
            } else {
                y
            };
            self.lines[i].push(flush(y));
        }
        if s.sweep > 0.0 {
            if self.n % 16 == 0 {
                for (i, f) in self.svf.iter_mut().enumerate() {
                    let at = 0.5 + 0.5 * self.motion.wave(Lfo::Sine, i as f32 * 0.25);
                    f.set(300.0 * 12f32.powf(at), 2.5, fs);
                }
            }
            let (a, b) = (self.svf[0].tick(wl), self.svf[1].tick(wr));
            wl = a.0 * 0.8 + a.1 * 0.8;
            wr = b.0 * 0.8 + b.1 * 0.8;
        }
        let mut g = db(s.out);
        if s.duck > 0.0 {
            let loud = self.level.next((l + r) * 0.5 * down);
            g *= 1.0 - s.duck * (loud * 5.0).min(1.0);
        }
        if s.trem > 0.0 {
            g *= 0.6 + 0.4 * self.motion.wave(Lfo::Sine, 0.0);
        }
        self.n = self.n.wrapping_add(1);
        (wl * g, wr * g)
    }
}

// ------------------------------------------------------------------ reverbs

#[derive(Clone, Copy, PartialEq)]
enum Tail {
    Plain,
    /// full until the decay time is over, then gone
    Gated,
    /// grows over the decay time, then gone
    Reverse,
    /// steps back while one plays
    Duck,
}

struct SpaceSpec {
    name: &'static str,
    tank: Tank,
    /// ms before the first echo
    pre: f32,
    /// low and high cut, Hz; 0 none
    cut: (f32, f32),
    shape: Tail,
    /// semitones and amount of a second voice sent into the tail
    voice: (f32, f32),
    grit: f32,
    /// tremolo on the tail, Hz
    trem: f32,
    out: f32,
}

struct Hollow {
    spec: &'static SpaceSpec,
    fs: f32,
    verb: Verb,
    line: DelayLine,
    voice: Voice,
    clock: Clock,
    quick: Follow,
    slow: Follow,
    /// samples since the last note began
    since: f32,
    gain: f32,
}

impl Hollow {
    fn new(fs: f32, spec: &'static SpaceSpec) -> Self {
        Self {
            spec,
            fs,
            verb: Verb::new(fs),
            line: DelayLine::new((0.12 * fs) as usize),
            voice: Voice::default(),
            clock: Clock::default(),
            quick: Follow::new(1.0, 30.0, fs),
            slow: Follow::new(40.0, 120.0, fs),
            since: f32::MAX,
            gain: 0.0,
        }
    }

    fn reset(&mut self) {
        self.verb.reset();
        self.line.clear();
        self.quick.v = 0.0;
        self.slow.v = 0.0;
        self.since = f32::MAX;
        self.gain = 0.0;
    }

    fn set(&mut self, decay: f32, density: f32) {
        let s = self.spec;
        let decay = match s.shape {
            // the shape ends the tail, the room only has to last that long
            Tail::Gated | Tail::Reverse => (decay * 2.5).max(1.5),
            _ => decay,
        };
        self.verb
            .set_tank(&s.tank, decay, density, s.cut.0, s.cut.1);
    }

    #[inline]
    fn tick(&mut self, l: f32, r: f32, decay: f32, down: f32) -> (f32, f32) {
        let (s, fs) = (self.spec, self.fs);
        let mid = (l + r) * 0.5;
        let (mut x, mut y) = (l, r);
        if s.voice.1 > 0.0 {
            self.line.push(mid);
            let ratio = 2f32.powf(s.voice.0 / 12.0);
            let v = self.voice.tick(&self.line, ratio, 0.05 * fs, 0.0) * s.voice.1;
            x = x * 0.5 + v;
            y = y * 0.5 + v;
        }
        let (mut a, mut b) = self.verb.tick(x, y, s.pre, 1.0, 0.0);
        if s.grit > 0.0 {
            a = warm(a * down, s.grit) / down;
            b = warm(b * down, s.grit) / down;
        }
        let mut g = db(s.out);
        if s.shape != Tail::Plain {
            let (quick, slow) = (self.quick.next(mid * down), self.slow.next(mid * down));
            let length = decay * fs;
            self.since += 1.0;
            // a swell runs to its end before the next note starts another
            let rest = if s.shape == Tail::Reverse {
                length
            } else {
                0.08 * fs
            };
            if quick > 0.003 && quick > slow * 1.6 && self.since > rest {
                self.since = 0.0;
            }
            let at = self.since / length;
            let want = match s.shape {
                Tail::Gated => (at < 1.0) as i32 as f32,
                Tail::Reverse if at < 1.0 => 1.6 * at * at,
                Tail::Reverse => 0.0,
                _ => 1.0 - 0.6 * (slow * 5.0).min(1.0),
            };
            self.gain += (want - self.gain) * (90.0 / fs);
            g *= self.gain;
        }
        if s.trem > 0.0 {
            self.clock.next(s.trem, fs);
            g *= 0.62 + 0.38 * self.clock.wave(Lfo::Sine, 0.0);
        }
        (a * g, b * g)
    }
}

// ------------------------------------------------------------------ compressors

#[derive(Clone, Copy)]
enum Range {
    All,
    Under(f32),
    Over(f32),
}

struct CompSpec {
    name: &'static str,
    /// Sustain, Attack and Level instead of Threshold, Ratio and Makeup
    pedal: bool,
    /// times the knob, plus
    ratio: (f32, f32),
    attack: f32,
    release: f32,
    /// high shelf, dB
    tone: f32,
    /// how much of the sound is squeezed
    blend: f32,
    sat: f32,
    /// what it listens to and turns down
    band: Range,
    out: f32,
}

struct Squash {
    spec: &'static CompSpec,
    comp: [Comp; 2],
    split: [Biquad; 2],
    level: f32,
    glide: Smooth,
}

impl Squash {
    fn new(fs: f32, spec: &'static CompSpec) -> Self {
        let mut split = [Biquad::new(); 2];
        if let Range::Under(f) | Range::Over(f) = spec.band {
            split
                .iter_mut()
                .for_each(|b| b.lowpass(f, FRAC_1_SQRT_2, fs));
        }
        Self {
            spec,
            comp: std::array::from_fn(|_| Comp::new(fs)),
            split,
            level: 1.0,
            glide: Smooth::new(f32::NAN, 20.0, fs),
        }
    }

    fn set(&mut self, a: f32, b: f32, c: f32) {
        let s = self.spec;
        let (threshold, ratio, attack, level) = if s.pedal {
            let threshold = -14.0 - 0.36 * a;
            let made = -threshold * (1.0 - 1.0 / s.ratio.1) * 0.5;
            let attack = s.attack * 5f32.powf((b - 50.0) * 0.02);
            (
                threshold,
                s.ratio.1,
                attack,
                made - 10.0 + 0.24 * (c - 50.0),
            )
        } else {
            (a, b * s.ratio.0 + s.ratio.1, s.attack, c)
        };
        for comp in &mut self.comp {
            comp.set(threshold, ratio, attack, s.release, 0.0, s.tone);
        }
        self.level = db(level + s.out);
        if self.glide.v.is_nan() {
            self.glide.v = self.level;
        }
    }

    #[inline]
    fn tick(&mut self, l: f32, r: f32) -> (f32, f32) {
        let s = self.spec;
        let g = self.glide.next(self.level);
        let mut one = |i: usize, x: f32| {
            let y = match s.band {
                Range::All => self.comp[i].tick(x),
                Range::Under(_) => {
                    let low = self.split[i].tick(x);
                    x - low + self.comp[i].tick(low)
                }
                Range::Over(_) => {
                    let low = self.split[i].tick(x);
                    low + self.comp[i].tick(x - low)
                }
            };
            (x + s.blend * (warm(y, s.sat) - x)) * g
        };
        (one(0, l), one(1, r))
    }
}

// ------------------------------------------------------------------ equalizers, pitch

struct EqSpec {
    name: &'static str,
    knobs: [Control; 3],
    curve: fn(f32, f32, f32) -> [f32; 11],
}

struct PitchSpec {
    name: &'static str,
    knobs: [Control; 3],
    /// knobs over 100
    voices: fn(f32, f32, f32) -> [f32; 10],
}

// ------------------------------------------------------------------ modulation

struct MotionSpec {
    name: &'static str,
    motion: Motion,
    out: f32,
}

#[derive(Clone, Copy)]
enum Motion {
    Sweep(Sweep),
    Phase(Phase),
    Trem(Trem),
    Rotor(Rotor),
}

/// Chorus and flanger: a short delay that keeps changing.
#[derive(Clone, Copy)]
struct Sweep {
    /// shortest time and how much is added, ms
    base: f32,
    span: f32,
    feedback: f32,
    voices: u8,
    /// turns between the sides
    spread: f32,
    shape: Lfo,
    /// how much of the guitar stays at a full mix's half
    dry: f32,
    lp: f32,
}

#[derive(Clone, Copy)]
struct Phase {
    stages: usize,
    low: f32,
    high: f32,
    feedback: f32,
    spread: f32,
    /// from one stage's frequency to the next but one
    stagger: f32,
    shape: Lfo,
}

#[derive(Clone, Copy)]
struct Trem {
    shape: Lfo,
    /// lows and highs take turns around here, Hz; 0 together
    split: f32,
    pan: bool,
}

#[derive(Clone, Copy)]
struct Rotor {
    /// horn above, drum below, Hz
    split: f32,
    /// speed of the drum over that of the horn
    drum: f32,
    /// ms
    doppler: f32,
    swing: f32,
}

const STAGES: usize = 10;

struct Mover {
    spec: &'static MotionSpec,
    fs: f32,
    clock: Clock,
    drum: Clock,
    lines: [DelayLine; 2],
    back: [f32; 2],
    lp: [Biquad; 2],
    a: [[f32; STAGES]; 2],
    z: [[f32; STAGES]; 2],
    n: u32,
}

impl Mover {
    fn new(fs: f32, spec: &'static MotionSpec) -> Self {
        let mut lp = [Biquad::new(); 2];
        for f in &mut lp {
            match spec.motion {
                Motion::Sweep(s) => f.lowpass(s.lp.min(0.45 * fs), 0.6, fs),
                Motion::Trem(t) if t.split > 0.0 => f.lowpass(t.split, 0.5, fs),
                Motion::Rotor(r) => f.lowpass(r.split, 0.5, fs),
                _ => {}
            }
        }
        Self {
            spec,
            fs,
            clock: Clock::default(),
            drum: Clock::default(),
            lines: std::array::from_fn(|_| DelayLine::new((0.05 * fs) as usize)),
            back: [0.0; 2],
            lp,
            a: [[0.0; STAGES]; 2],
            z: [[0.0; STAGES]; 2],
            n: 0,
        }
    }

    fn reset(&mut self) {
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.lp.iter_mut().for_each(Biquad::reset);
        self.back = [0.0; 2];
        self.z = [[0.0; STAGES]; 2];
    }

    #[inline]
    fn tick(&mut self, l: f32, r: f32, rate: f32, depth: f32, mix: f32) -> (f32, f32) {
        let fs = self.fs;
        self.clock.next(rate, fs);
        let x = [l, r];
        let mut y = [0.0; 2];
        match self.spec.motion {
            Motion::Sweep(s) => {
                let voices = s.voices as usize;
                for i in 0..2 {
                    self.lines[i].push(flush(x[i] + self.back[i] * s.feedback));
                    let mut wet = 0.0;
                    for v in 0..voices {
                        let ahead = i as f32 * s.spread + v as f32 / voices as f32;
                        let at = 0.5 + 0.5 * self.clock.wave(s.shape, ahead);
                        let ms = s.base + v as f32 * 2.3 + s.span * depth * at;
                        wet += self.lines[i].read(ms * 0.001 * fs);
                    }
                    wet = self.lp[i].tick(wet / (voices as f32).sqrt());
                    self.back[i] = wet;
                    let dry = (1.0 - mix) * s.dry;
                    let n = 1.0 / (dry * dry + mix * mix).sqrt().max(0.5);
                    y[i] = (x[i] * dry + wet * mix) * n;
                }
            }
            Motion::Phase(p) => {
                if self.n % 8 == 0 {
                    for i in 0..2 {
                        let at = 0.5 + 0.5 * self.clock.wave(p.shape, i as f32 * p.spread);
                        let f = p.low * (p.high / p.low).powf(depth * at);
                        for k in 0..p.stages {
                            // pairs of stages sit apart, the whole centred on `f`
                            let place = (k / 2) as f32 - 0.25 * (p.stages - 2) as f32;
                            let f = (f * p.stagger.powf(place)).clamp(20.0, 0.4 * fs);
                            let t = (PI * f / fs).tan();
                            self.a[i][k] = (t - 1.0) / (t + 1.0);
                        }
                    }
                }
                for i in 0..2 {
                    let mut v = x[i] + self.back[i] * p.feedback;
                    for (a, z) in self.a[i].iter().zip(&mut self.z[i]).take(p.stages) {
                        let out = a * v + *z;
                        *z = flush(v - a * out);
                        v = out;
                    }
                    self.back[i] = v;
                    let n = 1.0 / ((1.0 - mix) * (1.0 - mix) + mix * mix).sqrt();
                    y[i] = (x[i] * (1.0 - mix) + v * mix) * n;
                }
            }
            Motion::Trem(t) => {
                for i in 0..2 {
                    let side = if t.pan { i as f32 * 0.5 } else { 0.0 };
                    let gain = |ahead| 1.0 - depth * (0.5 - 0.5 * self.clock.wave(t.shape, ahead));
                    let wet = if t.split > 0.0 {
                        let low = self.lp[i].tick(x[i]);
                        low * gain(0.0) + (x[i] - low) * gain(0.5)
                    } else {
                        x[i] * gain(side)
                    };
                    // half the swing back: about the level without it
                    let wet = wet * (1.0 + 0.45 * depth);
                    y[i] = x[i] + mix * (wet - x[i]);
                }
            }
            Motion::Rotor(s) => {
                self.drum.next(rate * s.drum, fs);
                let mid = (l + r) * 0.5;
                let low = self.lp[0].tick(mid);
                self.lines[0].push(mid - low);
                self.lines[1].push(low);
                let mut wet = [0.0; 2];
                for (line, clock, doppler, swing) in [
                    (&self.lines[0], &self.clock, s.doppler, s.swing),
                    (&self.lines[1], &self.drum, s.doppler * 0.4, s.swing * 0.6),
                ] {
                    let w = clock.wave(Lfo::Sine, 0.0);
                    let v = line.read((0.3 + doppler * depth * (0.5 + 0.5 * w)) * 0.001 * fs);
                    for (i, out) in wet.iter_mut().enumerate() {
                        // two microphones a quarter turn apart
                        let near = clock.wave(Lfo::Sine, 0.25 + 0.25 * i as f32);
                        *out += v * (1.0 - swing * depth * (0.5 - 0.5 * near));
                    }
                }
                for i in 0..2 {
                    y[i] = x[i] + mix * (wet[i] * (1.0 + 0.4 * s.swing * depth) - x[i]);
                }
            }
        }
        self.n = self.n.wrapping_add(1);
        let g = db(self.spec.out);
        (y[0] * g, y[1] * g)
    }
}

// ------------------------------------------------------------------ filters

#[derive(Clone, Copy)]
enum Mode {
    Low,
    Band,
    High,
    Notch,
}

#[derive(Clone, Copy)]
enum Source {
    /// the playing: attack and release, ms
    Touch(f32, f32),
    Wave(Lfo),
    /// a pattern of eight
    Steps,
    /// the first knob
    Fixed,
}

struct FilterSpec {
    name: &'static str,
    mode: Mode,
    /// Hz
    low: f32,
    high: f32,
    /// resonance with the knob at 0 and at 100
    q: (f32, f32),
    source: Source,
    /// playing harder closes it
    down: bool,
    /// dB into a soft clip in front of the filter
    drive: f32,
    out: f32,
}

/// Places of the step filter, 0..1.
const PATTERN: [f32; 8] = [0.15, 0.7, 0.4, 0.95, 0.25, 0.55, 0.85, 0.35];

struct Sweeper {
    spec: &'static FilterSpec,
    fs: f32,
    svf: [Svf; 2],
    level: Follow,
    clock: Clock,
    at: f32,
    n: u32,
}

impl Sweeper {
    fn new(fs: f32, spec: &'static FilterSpec) -> Self {
        let level = match spec.source {
            Source::Touch(up, down) => Follow::new(up, down, fs),
            _ => Follow::default(),
        };
        Self {
            spec,
            fs,
            svf: [Svf::default(); 2],
            level,
            clock: Clock::default(),
            at: f32::NAN,
            n: 0,
        }
    }

    fn reset(&mut self) {
        self.svf = [Svf::default(); 2];
        self.level.v = 0.0;
    }

    #[inline]
    fn tick(&mut self, l: f32, r: f32, a: f32, b: f32, mix: f32, down: f32) -> (f32, f32) {
        let (s, fs) = (self.spec, self.fs);
        let middle = |w: f32| 0.5 + 0.5 * w * b;
        let want = match s.source {
            Source::Touch(..) => {
                let v = self.level.next((l + r) * 0.5 * down) * (1.0 + 45.0 * a * a) * 1.4;
                v.min(1.0)
            }
            Source::Wave(shape) => {
                self.clock.next(a * 0.1, fs);
                middle(self.clock.wave(shape, 0.0))
            }
            Source::Steps => {
                self.clock.next(a * 0.1, fs);
                middle(2.0 * PATTERN[(self.clock.turn % 8) as usize] - 1.0)
            }
            Source::Fixed => a,
        };
        if self.at.is_nan() {
            self.at = want;
        }
        // 4 ms: a jump of the frequency would click
        self.at += (want - self.at) * (250.0 / fs);
        if self.n % 8 == 0 {
            let at = if s.down { 1.0 - self.at } else { self.at };
            let peak = match s.source {
                Source::Touch(..) | Source::Fixed => b,
                _ => 0.6,
            };
            let q = s.q.0 + (s.q.1 - s.q.0) * peak;
            for f in &mut self.svf {
                f.set(s.low * (s.high / s.low).powf(at), q, fs);
            }
        }
        self.n = self.n.wrapping_add(1);
        let g = db(s.out);
        let drive = db(s.drive);
        let mut one = |i: usize, x: f32| {
            let u = if s.drive > 0.0 {
                soft(x * down * drive * 2.0) / (down * drive.sqrt() * 2.0)
            } else {
                x
            };
            let (low, band) = self.svf[i].tick(u);
            let y = match s.mode {
                Mode::Low => low,
                Mode::Band => band * 1.8 + low * 0.1,
                Mode::High => u - low - band,
                Mode::Notch => u - band,
            };
            x + mix * (y * g - x)
        };
        (one(0, l), one(1, r))
    }
}

// ------------------------------------------------------------------ the rest

#[derive(Clone, Copy, PartialEq)]
enum Trick {
    /// adds overtones above a frequency
    Exciter,
    /// plays a slice again and again
    Stutter,
    /// a tape machine past its best
    Cassette,
}

struct Odd {
    trick: Trick,
    fs: f32,
    lines: [DelayLine; 2],
    os: [Oversampler4; 2],
    adaa: [Adaa; 2],
    f: [[Biquad; 2]; 2],
    slow: Clock,
    fast: Clock,
    at: f32,
    gain: f32,
}

impl Odd {
    fn new(fs: f32, trick: Trick) -> Self {
        let long = if trick == Trick::Stutter { 4.6 } else { 0.05 };
        Self {
            trick,
            fs,
            lines: std::array::from_fn(|_| DelayLine::new((long * fs) as usize)),
            os: std::array::from_fn(|_| Oversampler4::new(fs)),
            adaa: [Adaa::default(); 2],
            f: [[Biquad::new(); 2]; 2],
            slow: Clock::default(),
            fast: Clock::default(),
            at: 0.0,
            gain: 1.0,
        }
    }

    fn reset(&mut self) {
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.f.iter_mut().flatten().for_each(Biquad::reset);
        self.at = 0.0;
    }

    fn set(&mut self, a: f32, b: f32) {
        let fs = self.fs;
        for [first, second] in &mut self.f {
            match self.trick {
                Trick::Exciter => {
                    first.highpass(a, FRAC_1_SQRT_2, fs);
                    second.highpass(a, FRAC_1_SQRT_2, fs);
                }
                Trick::Cassette => {
                    first.lowpass(1800.0 * 6f32.powf(b * 0.01), 0.6, fs);
                    second.highpass(60.0 + a, 0.6, fs);
                }
                Trick::Stutter => {}
            }
        }
    }

    #[inline]
    fn tick(&mut self, l: f32, r: f32, a: f32, b: f32, mix: f32, down: f32) -> (f32, f32) {
        let fs = self.fs;
        let x = [l, r];
        let mut y = x;
        match self.trick {
            Trick::Exciter => {
                let k = 2.0 + b * 0.2;
                for i in 0..2 {
                    let high = self.f[i][0].tick(x[i] * down);
                    let adaa = &mut self.adaa[i];
                    let rich = self.os[i].process(high * k, |u| {
                        adaa.process(u, |x| Shape::Asym(2.5).at(x), |x| Shape::Asym(2.5).area(x))
                    });
                    y[i] = x[i] + mix * 0.5 * self.f[i][1].tick(rich) / down;
                }
                return (y[0], y[1]);
            }
            Trick::Stutter => {
                // one slice as it is played, then again `b` times
                let slice = (a * 0.001 * fs).max(64.0);
                let turns = b.round() + 1.0;
                self.at += 1.0;
                if self.at >= slice * turns {
                    self.at = 0.0;
                }
                let (turn, place) = ((self.at / slice).floor(), self.at % slice);
                let edge = 0.002 * fs;
                let g = (place / edge).min((slice - place) / edge).clamp(0.0, 1.0);
                for i in 0..2 {
                    self.lines[i].push(x[i]);
                    y[i] = self.lines[i].read(turn * slice) * g;
                }
            }
            Trick::Cassette => {
                let wear = a * 0.01;
                self.slow.next(0.7, fs);
                self.fast.next(9.0, fs);
                let ms = 1.0
                    + wear * 2.2 * (1.0 + self.slow.wave(Lfo::Random, 0.0))
                    + wear * 0.08 * (1.0 + self.fast.wave(Lfo::Sine, 0.0));
                // now and then the tape loses contact
                let lost = self.fast.wave(Lfo::Hold, 0.0) > 0.86;
                let want = if lost { 1.0 - 0.75 * wear } else { 1.0 };
                self.gain += (want - self.gain) * (120.0 / fs);
                for i in 0..2 {
                    self.lines[i].push(x[i]);
                    let v = self.lines[i].read(ms * 0.001 * fs);
                    let v = self.f[i][0].tick(v);
                    let v = self.f[i][1].tick(v);
                    y[i] = warm(v * down, 2.0 + 3.0 * wear) / down * self.gain * 1.2;
                }
            }
        }
        (l + mix * (y[0] - l), r + mix * (y[1] - r))
    }
}

// ------------------------------------------------------------------ one of them

enum Engine {
    Drive([Pedal; 2]),
    Echo(Repeats),
    Space(Hollow),
    Comp(Squash),
    Eq(&'static EqSpec, [EqSlot; 2]),
    Motion(Mover),
    Filter(Sweeper),
    Pitch(&'static PitchSpec, [FxUnit; 2], [f32; 10]),
    Trick(Odd),
}

/// A model of this module, stereo.
pub(crate) struct Effect(Engine);

impl Effect {
    /// `model` is one of `kind.models()`, from [`FIRST`] on.
    pub(crate) fn new(fs: f32, kind: Kind, model: i32) -> Self {
        let i = (model - FIRST) as usize;
        Self(match kind {
            Kind::Drive => Engine::Drive(std::array::from_fn(|_| Pedal::new(fs, &DRIVES[i]))),
            Kind::Delay => Engine::Echo(Repeats::new(fs, &ECHOES[i])),
            Kind::Reverb => Engine::Space(Hollow::new(fs, &SPACES[i])),
            Kind::Compressor => Engine::Comp(Squash::new(fs, &COMPS[i])),
            Kind::Eq => Engine::Eq(&EQS[i], std::array::from_fn(|_| EqSlot::new(fs))),
            Kind::Modulation => Engine::Motion(Mover::new(fs, &MOTIONS[i])),
            Kind::Filter => Engine::Filter(Sweeper::new(fs, &FILTERS[i])),
            Kind::Pitch => {
                let pair = std::array::from_fn(|_| FxUnit::new(fs));
                Engine::Pitch(&PITCHES[i], pair, [0.0; 10])
            }
            Kind::Special => Engine::Trick(Odd::new(fs, TRICKS[i].1)),
        })
    }

    /// New knob values.
    pub(crate) fn set(&mut self, a: f32, b: f32, c: f32) {
        match &mut self.0 {
            Engine::Space(v) => v.set(a * 0.001, b * 0.01),
            Engine::Comp(v) => v.set(a, b, c),
            Engine::Eq(spec, pair) => {
                let v = (spec.curve)(a, b, c);
                pair.iter_mut().for_each(|eq| eq.set(0, &v));
            }
            Engine::Pitch(spec, _, v) => *v = (spec.voices)(a * 0.01, b * 0.01, c * 0.01),
            Engine::Trick(v) => v.set(a, b),
            _ => {}
        }
    }

    pub(crate) fn reset(&mut self) {
        match &mut self.0 {
            Engine::Echo(v) => v.reset(),
            Engine::Space(v) => v.reset(),
            Engine::Motion(v) => v.reset(),
            Engine::Filter(v) => v.reset(),
            Engine::Pitch(_, pair, _) => pair.iter_mut().for_each(FxUnit::reset),
            Engine::Trick(v) => v.reset(),
            _ => {}
        }
    }

    /// Whether `tick` returns only what is added to the sound: a tail outlives the switch.
    pub(crate) fn rings(&self) -> bool {
        matches!(self.0, Engine::Echo(_) | Engine::Space(_))
    }

    /// `knobs` glide, `set` are where they stand. `down` brings the signal to the level of a
    /// guitar.
    #[inline]
    pub(crate) fn tick(
        &mut self,
        l: f32,
        r: f32,
        knobs: [f32; 3],
        set: [i32; 3],
        down: f32,
    ) -> (f32, f32) {
        let [a, b, c] = knobs;
        let (y, z, up) = (b * 0.01, c * 0.01, 1.0 / down);
        match &mut self.0 {
            Engine::Drive([p, q]) => (
                p.tick(l * down, a * 0.01, y, z) * up,
                q.tick(r * down, a * 0.01, y, z) * up,
            ),
            Engine::Echo(e) => {
                let (p, q) = e.tick(l, r, set[0] as f32, y, down);
                (p * z, q * z)
            }
            Engine::Space(e) => {
                let (p, q) = e.tick(l, r, a * 0.001, down);
                (p * z, q * z)
            }
            Engine::Comp(e) => {
                let (p, q) = e.tick(l * down, r * down);
                (p * up, q * up)
            }
            Engine::Eq(_, [p, q]) => (p.tick(l), q.tick(r)),
            Engine::Motion(e) => e.tick(l, r, a * 0.001, y, z),
            Engine::Filter(e) => e.tick(l, r, a * 0.01, y, z, down),
            Engine::Pitch(_, [p, q], v) => (
                p.tick(l * down, 2, v, -1.0) * up,
                q.tick(r * down, 2, v, -1.0) * up,
            ),
            Engine::Trick(e) => e.tick(l, r, a, b, z, down),
        }
    }
}
