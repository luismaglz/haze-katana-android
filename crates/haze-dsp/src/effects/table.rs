//! What each effect of `effects` is made of. A model's code is `FIRST` + its place in the table,
//! and presets store that code: add at the end, never reorder.
use super::*;
use Shape::*;

const fn drive(
    name: &'static str,
    hp: f32,
    peak: Band,
    gain: (f32, f32),
    shape: Shape,
    tone: Tone,
    eq: Band,
    out: f32,
) -> DriveSpec {
    DriveSpec {
        name,
        hp,
        peak,
        gain,
        shape,
        tone,
        eq,
        out,
        second: 0.0,
        octave: 0.0,
        gate: 0.0,
        clean: 0.0,
        bias: 0.0,
    }
}

impl DriveSpec {
    const fn second(mut self, db: f32) -> Self {
        self.second = db;
        self
    }
    const fn octave(mut self, amount: f32) -> Self {
        self.octave = amount;
        self
    }
    const fn gate(mut self, level: f32) -> Self {
        self.gate = level;
        self
    }
    const fn clean(mut self, amount: f32) -> Self {
        self.clean = amount;
        self
    }
    const fn bias(mut self, offset: f64) -> Self {
        self.bias = offset;
        self
    }
}

use Tone::{Blend, Cut, Shelf};

#[rustfmt::skip]
pub static DRIVES: [DriveSpec; 38] = [
    // overdrives
    drive("Jade Drive", 650.0, (720.0, 0.9, 5.0), (8.0, 42.0), Asym(1.25), Cut(700.0, 5200.0), (1500.0, 0.8, 2.5), -6.8),
    drive("Moss Drive", 420.0, (600.0, 0.7, 4.0), (4.0, 36.0), Germ, Cut(900.0, 7500.0), (350.0, 0.9, 2.5), -2.2).clean(0.25),
    drive("Amber Drive", 90.0, (1300.0, 0.5, 3.0), (2.0, 34.0), Asym(0.75), Cut(1400.0, 9000.0), (420.0, 0.7, 2.0), -4.8).bias(0.2),
    drive("Plexi Box", 130.0, (1900.0, 0.6, 6.0), (10.0, 44.0), Tanh, Shelf(2200.0, 8.0), (650.0, 0.7, 3.5), -12.6).second(6.0),
    drive("Tweed Box", 55.0, (420.0, 0.6, 4.0), (6.0, 38.0), Asym(1.5), Shelf(1800.0, 7.0), (250.0, 0.8, 3.0), -7.1).bias(0.3),
    drive("Chime Box", 260.0, (2800.0, 0.6, 7.0), (6.0, 36.0), Asym(1.2), Shelf(3200.0, 6.0), (500.0, 0.8, -3.0), -7.2),
    drive("Brown Box", 180.0, (1500.0, 0.6, 7.0), (18.0, 52.0), Tanh, Shelf(2600.0, 7.0), (900.0, 0.6, 3.0), -14.0).second(9.0),
    drive("Glass Drive", 35.0, (3500.0, 0.5, 2.5), (0.0, 26.0), Rail, Shelf(2600.0, 9.0), (300.0, 0.7, -2.0), -5.9).clean(0.6),
    drive("Silk Drive", 110.0, (520.0, 0.5, 3.0), (3.0, 32.0), Germ, Cut(650.0, 4200.0), (1100.0, 0.6, -2.5), 2.2),
    drive("Twin Stage Drive", 300.0, (1050.0, 0.8, 5.0), (8.0, 34.0), Tanh, Cut(1000.0, 7000.0), (2300.0, 1.0, 3.0), -11.1).second(12.0),
    drive("Console", 30.0, (180.0, 0.6, 3.0), (4.0, 40.0), Hard(0.9), Shelf(5000.0, 9.0), (2500.0, 0.8, 4.5), -10.0),
    drive("Smoke Drive", 220.0, (850.0, 0.5, 7.5), (12.0, 46.0), Asym(1.8), Cut(600.0, 3800.0), (240.0, 0.8, -4.0), -5.3),
    drive("Bass Grit", 25.0, (900.0, 0.6, 5.0), (6.0, 40.0), Asym(0.6), Cut(800.0, 5500.0), (90.0, 0.7, 5.0), -9.1).clean(1.0),
    // distortions
    drive("Orange Box", 95.0, (700.0, 0.6, 6.0), (16.0, 50.0), Hard(0.6), Cut(900.0, 6500.0), (1600.0, 0.9, 4.0), -12.4),
    drive("Yellow Box", 210.0, (1000.0, 0.5, 2.0), (12.0, 48.0), Hard(0.4), Cut(1200.0, 4800.0), (3000.0, 1.0, -5.0), -9.0),
    drive("Rodent", 45.0, (1100.0, 0.7, 5.0), (14.0, 56.0), Hard(1.1), Cut(420.0, 11000.0), (380.0, 0.8, 4.0), -11.4).clean(0.1),
    drive("Eighties", 240.0, (1700.0, 0.8, 8.0), (18.0, 54.0), Tanh, Cut(1500.0, 7000.0), (1000.0, 1.2, 5.0), -12.7).second(4.0),
    drive("Modern Tight", 340.0, (1400.0, 0.7, 6.0), (22.0, 60.0), Hard(0.8), Shelf(3400.0, 8.0), (420.0, 0.9, -7.0), -11.2).second(6.0),
    drive("Doom Slab", 28.0, (140.0, 0.7, 6.0), (20.0, 56.0), Tanh, Cut(500.0, 3200.0), (700.0, 0.6, -6.0), -5.2).second(12.0),
    drive("Saw Blade", 120.0, (1250.0, 0.9, 12.0), (24.0, 58.0), Hard(0.5), Shelf(1400.0, 9.0), (980.0, 1.1, 10.0), -18.0).second(9.0),
    drive("Djent Edge", 520.0, (1650.0, 1.1, 9.0), (20.0, 56.0), Tanh, Cut(2500.0, 8500.0), (520.0, 1.0, -8.0), -10.8).second(8.0).gate(0.004),
    drive("Black Ice", 160.0, (2400.0, 0.7, 8.0), (16.0, 52.0), Cross(0.12), Cut(1800.0, 9000.0), (800.0, 0.8, -5.0), -9.4),
    drive("Scooped", 85.0, (3000.0, 0.8, 7.0), (22.0, 58.0), Tanh, Shelf(3800.0, 7.0), (750.0, 0.5, -13.0), -7.7).second(5.0),
    drive("Torn Cone", 380.0, (1200.0, 1.6, 9.0), (10.0, 44.0), Cross(0.3), Cut(700.0, 3000.0), (2100.0, 2.0, 7.0), -7.1),
    // fuzzes
    drive("Round Fuzz", 40.0, (250.0, 0.5, 4.0), (22.0, 58.0), Germ, Cut(700.0, 4500.0), (1400.0, 0.7, -3.0), -8.4).second(15.0),
    drive("Silicon", 70.0, (1500.0, 0.5, 4.0), (26.0, 62.0), Asym(2.2), Cut(1600.0, 9500.0), (500.0, 0.7, 2.0), -12.1).second(12.0),
    drive("Bender Fuzz", 150.0, (950.0, 0.6, 7.0), (24.0, 60.0), Asym(3.0), Cut(1300.0, 7500.0), (1900.0, 1.0, 5.0), -10.1).bias(0.35),
    drive("Octafuzz", 180.0, (800.0, 0.5, 4.0), (18.0, 52.0), Tanh, Blend(500.0, 1400.0), (1000.0, 0.6, -4.0), -4.2).octave(0.85),
    drive("Super Octave", 60.0, (1300.0, 0.6, 3.0), (16.0, 48.0), Hard(0.7), Blend(700.0, 1000.0), (1000.0, 0.7, -8.0), -3.5).octave(0.6).second(4.0),
    drive("Velcro", 260.0, (1500.0, 0.8, 8.0), (28.0, 56.0), Cross(0.5), Cut(900.0, 6000.0), (700.0, 0.9, -5.0), -8.2).gate(0.03),
    drive("Ram Pi Fuzz", 60.0, (400.0, 0.5, 3.0), (16.0, 48.0), Tanh, Blend(420.0, 1900.0), (650.0, 0.6, -5.0), -4.2).second(12.0),
    drive("Violet Pi Fuzz", 75.0, (550.0, 0.5, 4.0), (14.0, 48.0), Germ, Blend(800.0, 1200.0), (900.0, 0.8, 4.0), -6.4).second(12.0),
    drive("Wall Fuzz", 30.0, (100.0, 0.7, 5.0), (24.0, 50.0), Hard(0.35), Cut(1000.0, 5500.0), (330.0, 0.8, 4.0), -11.9).second(10.0),
    drive("Fold Fuzz", 90.0, (700.0, 0.6, 3.0), (14.0, 38.0), Fold, Cut(1200.0, 7000.0), (2600.0, 0.9, 3.0), -9.2),
    // boosts
    drive("Old Boost", 480.0, (2200.0, 0.6, 6.0), (4.0, 32.0), Germ, Shelf(2500.0, 6.0), (800.0, 0.7, 2.0), -6.4),
    drive("Tape Preamp", 45.0, (260.0, 0.5, 2.5), (0.0, 24.0), Asym(1.3), Shelf(1700.0, 7.0), (3200.0, 0.6, -2.5), -2.2),
    drive("Low Boost", 22.0, (110.0, 0.7, 7.0), (0.0, 20.0), Rail, Shelf(1000.0, 6.0), (400.0, 0.7, -3.0), -1.2),
    drive("Solo Boost", 200.0, (1400.0, 0.6, 8.0), (2.0, 26.0), Rail, Shelf(3500.0, 6.0), (3000.0, 0.9, 3.0), -8.2),
];

const fn echo(name: &'static str, lp: f32, hp: f32) -> EchoSpec {
    EchoSpec {
        name,
        lp,
        hp,
        sat: 0.0,
        wow: (0.5, 0.0),
        flutter: 0.0,
        heads: &[(1.0, 1.0, 0.0)],
        cross: false,
        spread: 1.0,
        smear: 0.0,
        shift: 0.0,
        crush: 0.0,
        sweep: 0.0,
        duck: 0.0,
        trem: 0.0,
        out: 0.0,
    }
}

#[rustfmt::skip]
pub static ECHOES: [EchoSpec; 14] = [
    EchoSpec { out: -0.0, sat: 2.0, wow: (0.8, 0.45), flutter: 0.05, heads: &[(0.33, 0.6, -0.5), (0.67, 0.6, 0.5), (1.0, 0.7, 0.0)], ..echo("Three Heads", 4800.0, 140.0) },
    EchoSpec { out: 0.6, sat: 1.2, wow: (1.4, 0.25), heads: &[(0.25, 0.5, -0.8), (0.5, 0.5, 0.4), (0.75, 0.5, -0.3), (1.0, 0.6, 0.8)], ..echo("Drum Echo", 6200.0, 90.0) },
    EchoSpec { out: 2.4, sat: 3.5, wow: (0.35, 0.9), flutter: 0.12, ..echo("Worn Tape", 2300.0, 260.0) },
    EchoSpec { out: 0.3, sat: 1.6, wow: (0.6, 1.2), ..echo("Bucket Chorus Echo", 3300.0, 70.0) },
    EchoSpec { out: 4.5, sat: 5.0, wow: (0.2, 0.15), ..echo("Oil Can Echo", 1500.0, 320.0) },
    EchoSpec { out: -0.1, heads: &[(1.0, 1.0, -0.9), (0.75, 0.75, 0.9)], ..echo("Dotted Pair", 11000.0, 60.0) },
    EchoSpec { out: 3.6, cross: true, sat: 1.4, wow: (0.5, 0.3), ..echo("Analog Ping Pong", 3000.0, 110.0) },
    EchoSpec { out: -0.6, smear: 0.62, spread: 1.03, ..echo("Cloud Echo", 7000.0, 120.0) },
    EchoSpec { out: -0.7, shift: 12.0, ..echo("Rising Echo", 8000.0, 150.0) },
    EchoSpec { out: -0.9, shift: -12.0, ..echo("Sinking Echo", 9000.0, 40.0) },
    EchoSpec { out: -1.1, crush: 6000.0, ..echo("Lo-Bit Echo", 9000.0, 100.0) },
    EchoSpec { out: -1.1, sweep: 0.35, ..echo("Sweep Echo", 12000.0, 60.0) },
    EchoSpec { out: 3.0, duck: 0.9, spread: 1.02, ..echo("Ducking Echo", 13000.0, 50.0) },
    EchoSpec { out: 0.5, trem: 5.0, spread: 1.01, ..echo("Trem Echo", 9500.0, 60.0) },
];

const fn space(name: &'static str, scale: f32, damp: f32, swing: f32, lfo: f32) -> SpaceSpec {
    SpaceSpec {
        name,
        tank: Tank {
            scale,
            damp,
            swing,
            lfo,
            diff: 0.0,
            chirp: false,
        },
        pre: 12.0,
        cut: (0.0, 0.0),
        shape: Tail::Plain,
        voice: (0.0, 0.0),
        grit: 0.0,
        trem: 0.0,
        out: 0.0,
    }
}

const fn chirp(mut s: SpaceSpec, diff: f32) -> SpaceSpec {
    s.tank.chirp = true;
    s.tank.diff = diff;
    s
}

#[rustfmt::skip]
pub static SPACES: [SpaceSpec; 14] = [
    SpaceSpec { out: 1.6, pre: 2.0, ..space("Closet", 0.22, 5200.0, 6.0, 0.7) },
    SpaceSpec { out: -0.8, pre: 6.0, cut: (120.0, 9000.0), ..space("Live Room", 0.42, 8200.0, 10.0, 0.5) },
    SpaceSpec { out: 0.1, pre: 18.0, cut: (180.0, 5500.0), ..space("Echo Chamber", 0.70, 5600.0, 9.0, 0.35) },
    SpaceSpec { out: 1.3, pre: 38.0, cut: (90.0, 0.0), ..space("Cathedral", 1.36, 3600.0, 24.0, 0.25) },
    SpaceSpec { out: 2.6, pre: 55.0, cut: (0.0, 3800.0), ..space("Stone Cave", 1.30, 2300.0, 14.0, 0.2) },
    SpaceSpec { out: -1.0, pre: 0.0, cut: (250.0, 0.0), ..space("Bright Plate", 0.95, 15000.0, 12.0, 0.6) },
    chirp(SpaceSpec { out: 1.4, pre: 0.0, cut: (220.0, 4200.0), grit: 2.5, ..space("Surf Tank", 0.33, 3300.0, 6.0, 0.8) }, 0.1),
    SpaceSpec { out: -4.2, shape: Tail::Gated, cut: (100.0, 0.0), ..space("Gated Room", 0.60, 9500.0, 10.0, 0.5) },
    SpaceSpec { out: -2.0, shape: Tail::Reverse, pre: 0.0, ..space("Backwards", 0.80, 7800.0, 14.0, 0.5) },
    SpaceSpec { out: 0.3, voice: (12.0, 0.9), pre: 25.0, cut: (200.0, 0.0), ..space("Shimmer", 1.25, 8500.0, 26.0, 0.45) },
    SpaceSpec { out: 2.4, voice: (-12.0, 0.8), pre: 25.0, cut: (0.0, 5000.0), ..space("Undertow", 1.20, 4200.0, 22.0, 0.3) },
    SpaceSpec { out: 2.2, voice: (7.0, 0.7), pre: 30.0, cut: (160.0, 7000.0), ..space("Fifth Halo", 1.15, 6800.0, 34.0, 0.7) },
    SpaceSpec { out: -0.2, shape: Tail::Duck, pre: 30.0, ..space("Ducking Hall", 1.10, 7000.0, 18.0, 0.4) },
    SpaceSpec { out: 2.8, trem: 4.5, pre: 8.0, ..space("Trem Spring", 0.50, 5000.0, 12.0, 0.9) },
];

const fn squash(
    name: &'static str,
    ratio: (f32, f32),
    attack: f32,
    release: f32,
    tone: f32,
) -> CompSpec {
    CompSpec {
        name,
        pedal: false,
        ratio,
        attack,
        release,
        tone,
        blend: 1.0,
        sat: 0.0,
        band: Range::All,
        out: 0.0,
    }
}

#[rustfmt::skip]
pub static COMPS: [CompSpec; 8] = [
    CompSpec { out: -0.2, sat: 1.5, ..squash("FET Smash", (2.5, 2.0), 0.15, 45.0, 3.5) },
    CompSpec { out: 0.4, sat: 0.8, ..squash("Vari Mu", (0.4, 1.0), 40.0, 900.0, -1.5) },
    CompSpec { out: -0.3, blend: 0.8, ..squash("Parallel", (4.0, 1.0), 0.3, 60.0, 2.5) },
    CompSpec { out: 10.9, pedal: true, ..squash("Squeeze", (0.0, 9.0), 6.0, 180.0, 3.0) },
    CompSpec { out: 14.0, pedal: true, ..squash("Sustainer", (0.0, 14.0), 3.0, 1100.0, -4.5) },
    CompSpec { out: 11.2, pedal: true, sat: 2.5, ..squash("Tube Level", (0.0, 3.5), 18.0, 420.0, 1.5) },
    CompSpec { out: -1.3, band: Range::Over(2600.0), ..squash("Harsh Tamer", (1.0, 1.0), 0.6, 70.0, 0.0) },
    CompSpec { out: -2.0, band: Range::Under(320.0), ..squash("Low Keeper", (2.0, 2.0), 5.0, 320.0, 0.0) },
];

/// The knobs become values of `fx::EqSlot`: low cut Hz, bass dB, peak (Hz, Q, dB), peak
/// (Hz, Q, dB), treble dB, high cut Hz, level dB.
#[rustfmt::skip]
pub static EQS: [EqSpec; 8] = [
    EqSpec { name: "Tilt EQ", knobs: [gain("Tilt"), gain("Focus"), OUTPUT],
        curve: |a, b, c| [0.0, -a, 700.0, 0.6, b, 2500.0, 1.0, 0.0, a, 0.0, c] },
    EqSpec { name: "Program EQ", knobs: [gain("Low Push"), gain("Low Dip"), gain("Air")],
        curve: |a, b, c| [0.0, a, 260.0, 0.9, -b.abs(), 10000.0, 0.5, c, 0.0, 0.0, 0.0] },
    EqSpec { name: "Mid Focus", knobs: [hz("Center", 250, 4000, 900), gain("Focus"), OUTPUT],
        curve: |a, b, c| [90.0, 0.0, a, 0.9, b, a * 3.0, 0.8, -0.4 * b, 0.0, 9000.0, c] },
    EqSpec { name: "Smile Curve", knobs: [percent("Smile", 40), hz("Dip", 300, 1500, 650), OUTPUT],
        curve: |a, b, c| [0.0, a * 0.09, b, 0.5, -a * 0.12, 2500.0, 1.0, 0.0, a * 0.07, 0.0, c] },
    EqSpec { name: "Bass Contour", knobs: [gain("Deep"), gain("Mud"), gain("Snap")],
        curve: |a, b, c| [28.0, a, 280.0, 1.1, b, 2400.0, 0.9, c, 0.0, 8000.0, 0.0] },
    EqSpec { name: "Air Band", knobs: [gain("Presence"), gain("Air"), hz("Low cut", 20, 400, 60)],
        curve: |a, b, c| [c.max(20.1), 0.0, 850.0, 0.8, 0.0, 3800.0, 0.8, a, b, 0.0, 0.0] },
    EqSpec { name: "Radio Band", knobs: [hz("Center", 400, 3000, 1300), percent("Narrow", 50), OUTPUT],
        curve: |a, b, c| [a * (0.3 + 0.006 * b), 0.0, a, 1.5, 0.08 * b, 2500.0, 1.0, 0.0, 0.0, a * (3.0 - 0.018 * b), c] },
    EqSpec { name: "Boom Fizz", knobs: [percent("Boom", 40), percent("Fizz", 40), OUTPUT],
        curve: |a, b, c| [20.1 + a * 0.6, 0.0, 170.0, 1.2, -a * 0.12, 5200.0, 1.3, -b * 0.13, 0.0, 16000.0 - b * 95.0, c] },
];

const fn sweep(base: f32, span: f32, shape: Lfo) -> Sweep {
    Sweep {
        base,
        span,
        feedback: 0.0,
        voices: 1,
        spread: 0.25,
        shape,
        dry: 1.0,
        lp: 18000.0,
    }
}

#[rustfmt::skip]
pub static MOTIONS: [MotionSpec; 18] = [
    MotionSpec { name: "Blue Ensemble", out: 0.1, motion: Motion::Sweep(Sweep { spread: 0.5, lp: 7000.0, ..sweep(5.0, 4.5, Lfo::Triangle) }) },
    MotionSpec { name: "Tri Chorus", out: -0.2, motion: Motion::Sweep(Sweep { voices: 3, spread: 0.17, ..sweep(9.0, 5.0, Lfo::Sine) }) },
    MotionSpec { name: "Strings", out: 0.4, motion: Motion::Sweep(Sweep { voices: 3, dry: 0.15, spread: 0.33, lp: 6500.0, ..sweep(6.0, 7.0, Lfo::Double) }) },
    MotionSpec { name: "Drift", out: 0.1, motion: Motion::Sweep(Sweep { spread: 0.4, lp: 9000.0, ..sweep(14.0, 9.0, Lfo::Random) }) },
    MotionSpec { name: "Doubler", out: 0.1, motion: Motion::Sweep(Sweep { voices: 2, spread: 0.5, ..sweep(24.0, 8.0, Lfo::Random) }) },
    MotionSpec { name: "Jet Flanger", out: -2.3, motion: Motion::Sweep(Sweep { feedback: 0.78, ..sweep(0.4, 7.0, Lfo::Triangle) }) },
    MotionSpec { name: "Hollow", out: -1.7, motion: Motion::Sweep(Sweep { feedback: -0.7, spread: 0.12, ..sweep(0.8, 4.5, Lfo::Sine) }) },
    MotionSpec { name: "Tape Flanger", out: 0.3, motion: Motion::Sweep(Sweep { feedback: 0.15, spread: 0.0, lp: 10000.0, ..sweep(0.1, 2.2, Lfo::Double) }) },
    MotionSpec { name: "Four Stage", out: -0.4, motion: Motion::Phase(Phase { stages: 4, low: 180.0, high: 1600.0, feedback: 0.0, spread: 0.0, stagger: 1.0, shape: Lfo::Triangle }) },
    MotionSpec { name: "Ten Stage", out: -0.5, motion: Motion::Phase(Phase { stages: 10, low: 250.0, high: 4200.0, feedback: 0.55, spread: 0.25, stagger: 1.0, shape: Lfo::Sine }) },
    MotionSpec { name: "Lamp Vibe", out: -1.0, motion: Motion::Phase(Phase { stages: 4, low: 130.0, high: 1100.0, feedback: 0.1, spread: 0.08, stagger: 3.2, shape: Lfo::Lamp }) },
    MotionSpec { name: "Barber", out: -1.1, motion: Motion::Phase(Phase { stages: 6, low: 160.0, high: 3500.0, feedback: 0.65, spread: 0.5, stagger: 1.6, shape: Lfo::Ramp }) },
    MotionSpec { name: "Opto Trem", out: 1.6, motion: Motion::Trem(Trem { shape: Lfo::Lamp, split: 0.0, pan: false }) },
    MotionSpec { name: "Harmonic Tremolo", out: 0.5, motion: Motion::Trem(Trem { shape: Lfo::Sine, split: 700.0, pan: false }) },
    MotionSpec { name: "Chopper", out: 0.2, motion: Motion::Trem(Trem { shape: Lfo::Square, split: 0.0, pan: false }) },
    MotionSpec { name: "Auto Pan", out: 0.6, motion: Motion::Trem(Trem { shape: Lfo::Sine, split: 0.0, pan: true }) },
    MotionSpec { name: "Twin Rotor", out: -1.0, motion: Motion::Rotor(Rotor { split: 800.0, drum: 0.82, doppler: 0.9, swing: 0.55 }) },
    MotionSpec { name: "Baffle", out: -0.2, motion: Motion::Rotor(Rotor { split: 200.0, drum: 0.5, doppler: 1.8, swing: 0.3 }) },
];

const fn filter(
    name: &'static str,
    mode: Mode,
    low: f32,
    high: f32,
    q: (f32, f32),
    source: Source,
) -> FilterSpec {
    FilterSpec {
        name,
        mode,
        low,
        high,
        q,
        source,
        down: false,
        drive: 0.0,
        out: 0.0,
    }
}

#[rustfmt::skip]
pub static FILTERS: [FilterSpec; 9] = [
    FilterSpec { out: -4.1, ..filter("Funk Touch", Mode::Low, 180.0, 3200.0, (1.5, 9.0), Source::Touch(3.0, 160.0)) },
    FilterSpec { out: 4.5, down: true, ..filter("Down Touch", Mode::Low, 220.0, 5200.0, (1.2, 8.0), Source::Touch(2.0, 300.0)) },
    FilterSpec { out: -9.0, drive: 9.0, ..filter("Acid Touch", Mode::Low, 120.0, 4200.0, (3.0, 14.0), Source::Touch(1.0, 90.0)) },
    FilterSpec { out: -3.6, ..filter("Thin Touch", Mode::High, 120.0, 1800.0, (1.0, 6.0), Source::Touch(6.0, 220.0)) },
    FilterSpec { out: -4.2, ..filter("Low Pass Sweep", Mode::Low, 160.0, 5000.0, (1.0, 8.0), Source::Wave(Lfo::Triangle)) },
    FilterSpec { out: 5.0, ..filter("Notch Sweep", Mode::Notch, 300.0, 3000.0, (0.3, 0.3), Source::Wave(Lfo::Sine)) },
    FilterSpec { out: 2.9, ..filter("Step Filter", Mode::Band, 260.0, 3400.0, (3.0, 3.0), Source::Steps) },
    FilterSpec { out: -3.6, ..filter("Random", Mode::Low, 240.0, 4200.0, (5.0, 5.0), Source::Wave(Lfo::Hold)) },
    FilterSpec { out: 5.9, ..filter("Bass Wah", Mode::Band, 120.0, 1100.0, (1.5, 9.0), Source::Fixed) },
];

/// The knobs become values of the pitch unit (`fxunit::FX_KINDS`).
#[rustfmt::skip]
pub static PITCHES: [PitchSpec; 7] = [
    PitchSpec { name: "Octave Up", knobs: [percent("Octave", 70), percent("Two Up", 0), percent("Dry", 80)],
        voices: |a, b, c| [12.0, a, 24.0, b, c, 0.0, 0.0, 0.0, 0.0, 0.0] },
    PitchSpec { name: "Power Fifth", knobs: [percent("Fifth", 60), percent("Octave", 40), percent("Dry", 90)],
        voices: |a, b, c| [7.0, a, 12.0, b, c, 0.0, 0.0, 0.0, 0.0, 0.0] },
    PitchSpec { name: "Low Fourth", knobs: [percent("Fourth", 70), percent("Octave", 30), percent("Dry", 80)],
        voices: |a, b, c| [-5.0, a, -12.0, b, c, 0.0, 0.0, 0.0, 0.0, 0.0] },
    PitchSpec { name: "Twelve String", knobs: [percent("Octave", 45), percent("Unison", 45), percent("Dry", 90)],
        voices: |a, b, c| [12.05, a, 0.09, b, c, 0.0, 9.0, 0.0, 0.0, 0.0] },
    PitchSpec { name: "Drop Tuner", knobs: [DROP, percent("Wet", 100), percent("Dry", 0)],
        voices: |a, b, c| [a * -100.0, b, 0.0, 0.0, c, 0.0, 0.0, 0.0, 0.0, 0.0] },
    PitchSpec { name: "Climber", knobs: [percent("Climb", 60), CASCADE, percent("Mix", 40)],
        voices: |a, b, c| [12.0, c, 0.0, 0.0, 1.0 - 0.4 * c, a * 0.8, b * 100.0, 0.0, 0.0, 0.0] },
    PitchSpec { name: "Faller", knobs: [percent("Fall", 60), CASCADE, percent("Mix", 40)],
        voices: |a, b, c| [-2.0, c, 0.0, 0.0, 1.0 - 0.4 * c, a * 0.8, b * 100.0, 0.0, 0.0, 0.0] },
];

const DROP: Control = knob("Down", " st", 1, 12, 2);
const CASCADE: Control = knob("Step", " ms", 10, 300, 140);

pub static TRICKS: [(&str, Trick, [Control; 3]); 3] = [
    (
        "Exciter",
        Trick::Exciter,
        [
            hz("Tune", 800, 6000, 2500),
            percent("Amount", 50),
            percent("Mix", 40),
        ],
    ),
    (
        "Stutter",
        Trick::Stutter,
        [
            knob("Time", " ms", 30, 500, 120),
            knob("Repeats", "", 1, 8, 3),
            percent("Mix", 100),
        ],
    ),
    (
        "Cassette",
        Trick::Cassette,
        [
            percent("Wear", 40),
            percent("Tone", 50),
            percent("Mix", 100),
        ],
    ),
];
