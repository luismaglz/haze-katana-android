//! The effect blocks. Each owns its state, preallocated in `new(fs)`; `process` never allocates.

use crate::amps::{amp, Clip, AMPS};
use crate::filters::{db, flush, lncosh, Adaa, Biquad, DelayLine, Oversampler4};
use crate::tonestack::ToneStack;
use std::f32::consts::{PI, TAU};

// ------------------------------------------------------------------ noise gate

/// Envelope gate with hysteresis (opens at threshold, closes 9 dB below) and smooth gain.
///
/// The threshold adapts to the interface: a noise-floor tracker (minimum of the envelope
/// over the last ~2 s) lifts it to floor + 16 dB, never above −35 dBFS. Patch thresholds
/// are written for the Katana's own quiet input; a cheap USB interface sits at −50 dBFS,
/// where a −65 dB gate never closes and the amp's gain turns the hiss into a buzz.
///
/// The floor falls at once but rises by at most 0.5 dB a second. Continuous playing has no
/// gaps, so the 2 s minimum is then the quiet part of the playing, not noise: followed
/// freely, it lifted the gate to −35 dBFS within seconds and shut a guitar peaking at −34
/// (a softer passage after a loud one went silent). Real noise that grows still gets there.
///
/// A patch threshold assumes the Katana's input, where a guitar peaks near −12 dBFS; it moves
/// down by however much quieter this interface hears the guitar (`peak`, up to 30 dB).
#[derive(Clone)]
pub struct Gate {
    env: f32,
    gain: f32,
    open: bool,
    att: f32,
    rel_env: f32,
    rel_gain: f32,
    hold: u32,
    hold_max: u32,
    /// minimum envelope of each of the last finished blocks (MAX = not measured yet)
    mins: [f32; FLOOR_BLOCKS],
    cur_min: f32,
    count: u32,
    block_len: u32,
    slot: usize,
    /// samples left in the start-up hold: the gate stays shut while the hum notches settle
    /// (τ ≈ 80 ms, unfiltered hum would open it) and the envelope rises from 0
    warm: u32,
    /// rate-limited noise floor (MAX = not measured yet)
    floor: f32,
    /// playing level: instant peak of the envelope, released over ~20 s
    peak: f32,
    peak_rel: f32,
}

const FLOOR_BLOCKS: usize = 4;
/// most the floor may rise per half-second block: +0.25 dB (0.5 dB/s)
const FLOOR_RISE: f32 = 1.029;
/// how far above the noise floor the gate opens, and the most the floor may lift it to
/// (the envelope of plain hiss swings ~13 dB min to max, plus 6 dB of hysteresis)
const FLOOR_MARGIN: f32 = 6.3; // +16 dB
const FLOOR_CAP: f32 = 0.0178; // −35 dBFS
/// where a guitar peaks on the Katana's input, the level patch thresholds are written for
const KATANA_PEAK: f32 = 0.25; // −12 dBFS
/// close at a third of the open level: decaying notes ring 9 dB under the threshold
const CLOSE_RATIO: f32 = 0.35;

impl Gate {
    pub fn new(fs: f32) -> Self {
        let k = |ms: f32| 1.0 - (-1.0 / (ms * 0.001 * fs)).exp();
        Gate {
            env: 0.0,
            gain: 0.0,
            open: false,
            att: k(0.5),
            rel_env: k(30.0),
            rel_gain: k(120.0),
            hold: 0,
            hold_max: (0.04 * fs) as u32,
            mins: [f32::MAX; FLOOR_BLOCKS],
            cur_min: f32::MAX,
            count: 0,
            block_len: (0.5 * fs) as u32,
            slot: 0,
            warm: (0.25 * fs) as u32,
            floor: f32::MAX,
            peak: 0.0,
            peak_rel: 1.0 - (-1.0 / (20.0 * fs)).exp(),
        }
    }

    /// This gate for another place in the chain, without the start-up hold (it would mute the
    /// guitar for a quarter of a second). `learned`: the signal there has the same level, so the
    /// noise floor and playing level still apply.
    pub(crate) fn moved(&self, learned: bool) -> Gate {
        let mut g = self.clone();
        g.warm = 0;
        if !learned {
            g.mins = [f32::MAX; FLOOR_BLOCKS];
            g.cur_min = f32::MAX;
            g.count = 0;
            g.floor = f32::MAX;
            g.peak = 0.0;
        }
        g
    }

    /// Noise floor: smallest envelope seen over the last FLOOR_BLOCKS half-second blocks,
    /// rising no faster than FLOOR_RISE per block. Unknown (MAX) until the first block
    /// completes: the gate then sits at the cap.
    #[inline]
    fn floor(&self) -> f32 {
        self.floor
    }

    #[inline]
    pub fn tick(&mut self, x: f32, thresh_db: f32) -> f32 {
        let a = x.abs();
        self.env += (a - self.env) * if a > self.env { self.att } else { self.rel_env };
        if self.warm > 0 {
            self.warm -= 1;
            return 0.0;
        }
        self.cur_min = self.cur_min.min(self.env);
        self.peak = if self.env > self.peak {
            self.env
        } else {
            self.peak - self.peak * self.peak_rel
        };
        self.count += 1;
        if self.count >= self.block_len {
            self.mins[self.slot] = self.cur_min;
            self.slot = (self.slot + 1) % FLOOR_BLOCKS;
            let m = self.mins.iter().fold(f32::MAX, |a, m| a.min(*m));
            self.floor = if self.floor == f32::MAX {
                m
            } else {
                m.min(self.floor * FLOOR_RISE)
            };
            self.cur_min = f32::MAX;
            self.count = 0;
        }
        self.apply(x, thresh_db)
    }

    /// Level that opens the gate now (linear), and the envelope: for tests and meters.
    pub fn state(&self, thresh_db: f32) -> (f32, f32) {
        (self.open_level(thresh_db), self.env)
    }

    #[inline]
    fn open_level(&self, thresh_db: f32) -> f32 {
        // patch threshold, moved down as far as this interface hears the guitar quieter than
        // the Katana would (nothing played yet: the full 30 dB)
        let shift = (self.peak / KATANA_PEAK).clamp(0.0316, 1.0);
        (db(thresh_db) * shift).max((self.floor() * FLOOR_MARGIN).min(FLOOR_CAP))
    }

    #[inline]
    fn apply(&mut self, x: f32, thresh_db: f32) -> f32 {
        let open_t = self.open_level(thresh_db);
        if self.env > open_t {
            self.open = true;
            self.hold = self.hold_max;
        } else if self.env < open_t * CLOSE_RATIO {
            if self.hold > 0 {
                self.hold -= 1;
            } else {
                self.open = false;
            }
        }
        let target = if self.open { 1.0 } else { 0.0 };
        self.gain += (target - self.gain) * if self.open { 0.2 } else { self.rel_gain };
        x * self.gain
    }
}

// ------------------------------------------------------------------ hum filter

/// Mains hum remover: narrow notches on the mains frequency and its first harmonics.
/// A ground loop between the PC's USB and powered speakers (or single-coil pickups) puts
/// 50/60 Hz on the guitar input at −30 dBFS, far above any gate threshold; the amp's gain
/// then turns it into a constant buzz. Notches are ~4 Hz wide above the fundamental, so the
/// guitar's own notes lose at most a dB or two on a fundamental that sits right next to one.
///
/// The notches run in f64: their poles sit ~2.6e-4 inside the unit circle, where f32
/// coefficients and state leave a residue of about −80 dBFS on −32 dBFS of hum. The auto-trim
/// lifts that by up to 20 dB to just under the gate's opening level, and the libm rounding
/// of each platform then decided whether the gate stayed shut (Linux) or chattered on the
/// buzz (macOS). In f64 the residue is gone; five notches cost a few extra cycles per sample.
pub struct HumFilter {
    fs: f32,
    hz: f32,
    notch: [Notch64; 5],
}

/// Biquad notch in f64 (transposed direct form II), only for the hum filter.
#[derive(Clone, Copy, Default)]
struct Notch64 {
    b0: f64,
    b1: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Notch64 {
    fn set(&mut self, f: f64, q: f64, fs: f64) {
        let w = std::f64::consts::TAU * (f / fs).clamp(1e-5, 0.49);
        let (c, s) = (w.cos(), w.sin());
        let al = s / (2.0 * q);
        let a0 = 1.0 + al;
        self.b0 = 1.0 / a0;
        self.b1 = -2.0 * c / a0;
        self.a1 = -2.0 * c / a0;
        self.a2 = (1.0 - al) / a0;
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline]
    fn tick(&mut self, x: f64) -> f64 {
        // b2 == b0 for a notch
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b0 * x - self.a2 * y;
        y
    }
}

impl HumFilter {
    pub fn new(fs: f32) -> Self {
        HumFilter {
            fs,
            hz: 0.0,
            notch: [Notch64::default(); 5],
        }
    }

    /// `hz`: mains frequency (50 / 60), 0 = bypass. Coefficients rebuild only on change.
    #[inline]
    pub fn tick(&mut self, x: f32, hz: f32) -> f32 {
        if hz <= 0.0 {
            return x;
        }
        if hz != self.hz {
            self.hz = hz;
            for (k, n) in self.notch.iter_mut().enumerate() {
                let f = hz * (k + 1) as f32;
                // fundamental a bit wider: mains drifts ±0.2 Hz and it carries most energy
                let q = if k == 0 { 8.0 } else { f / 4.0 };
                n.set(f as f64, q as f64, self.fs as f64);
            }
        }
        let mut y = x as f64;
        for n in self.notch.iter_mut() {
            y = n.tick(y);
        }
        flush(y as f32)
    }
}

// ------------------------------------------------------------------ input leveller

/// Peak the leveller brings the guitar to ahead of the gate. The amp models are voiced for the
/// built-in DI riff's −6 dBFS; the last 3 dB (`TRIM_MAKEUP`) come after the gate, so idle
/// residue (hum the notches leave, hiss) stays under the gate's −35 dBFS cap.
const TRIM_TARGET: f32 = 0.35;
/// gain after the gate up to the voiced level: without it a guitar reached the linear clean
/// voicings 3 dB quieter than the riff they were levelled on
pub const TRIM_MAKEUP: f32 = 0.5 / TRIM_TARGET;
/// at most +30 dB: past that it is hiss, not a guitar
const TRIM_MAX: f32 = 31.6;
/// below this the input is not playing
const TRIM_FLOOR: f32 = 0.003;
/// the interface's noise may come up to −50 dBFS RMS at most: the gate's adaptive floor
/// still closes on it there
const TRIM_NOISE: f32 = 0.00316;

/// Input calibration, not a compressor: follows the loudest playing of the last minutes
/// (instant up, −20 dB over ~5 min of playing down) and sets one slow gain from it, so the guitar
/// reaches the amp at the level the models were voiced for whatever the interface gain.
/// Picking dynamics pass untouched. The gain is also capped by the measured noise floor
/// (quietest 50 ms, creeping up 6 dB a minute), so a noisy interface is not made noisier
/// than the gate can handle: there the guitar only comes up as far as the hiss allows.
pub struct Trim {
    peak: f32,
    rel: f32,
    gain: f32,
    up: f32,
    down: f32,
    blk: usize,
    blk_n: usize,
    blk_sum: f32,
    floor: f32,
    floor_rise: f32,
}

impl Trim {
    pub fn new(fs: f32) -> Self {
        Trim {
            peak: 0.0,
            // −20 dB in 300 s
            rel: 0.1f32.powf(1.0 / (300.0 * fs)),
            gain: 1.0,
            up: 1.0 / (2.0 * fs),
            down: 1.0 / (0.05 * fs),
            blk: (0.05 * fs) as usize,
            blk_n: 0,
            blk_sum: 0.0,
            floor: f32::MAX,
            // +6 dB a minute, per 50 ms block
            floor_rise: 10f32.powf(6.0 / 20.0 / 1200.0),
        }
    }

    pub fn gain(&self) -> f32 {
        self.gain
    }

    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let a = x.abs();
        // the reference only sinks while the guitar plays (within 20 dB of it): silence
        // between songs never winds the gain up for the next attack to blast through
        if a > self.peak {
            self.peak = a;
        } else if a > self.peak * 0.1 {
            self.peak = (self.peak * self.rel).max(TRIM_FLOOR);
        }
        self.blk_sum += x * x;
        self.blk_n += 1;
        if self.blk_n >= self.blk {
            let rms = (self.blk_sum / self.blk_n as f32).sqrt();
            self.floor = if self.floor == f32::MAX {
                rms
            } else {
                rms.min(self.floor * self.floor_rise)
            };
            self.blk_n = 0;
            self.blk_sum = 0.0;
        }
        let max = if self.floor == f32::MAX {
            1.0
        } else {
            (TRIM_NOISE / self.floor.max(1e-7)).clamp(1.0, TRIM_MAX)
        };
        let want = if self.peak > TRIM_FLOOR {
            (TRIM_TARGET / self.peak).clamp(1.0, max)
        } else {
            self.gain.min(max)
        };
        // rises over seconds, falls in 50 ms when a harder note arrives
        let k = if want > self.gain { self.up } else { self.down };
        self.gain += (want - self.gain) * k;
        x * self.gain
    }
}

// ------------------------------------------------------------------ drive pedals

pub const DRIVE_MODELS: [&str; 9] = [
    "T-Scream",
    "Klon",
    "Blues Driver",
    "RAT",
    "Muff",
    "Metal Zone",
    "Clean boost",
    "Mid boost",
    "Treble boost",
];

/// Overdrive / distortion / fuzz: pre-emphasis, 4x oversampled waveshaper, tone, level.
pub struct Drive {
    fs: f32,
    os: Oversampler4,
    pre: Biquad,
    pre2: Biquad,
    post: Biquad,
    post2: Biquad,
    dc: Biquad,
    /// anti-aliasing state of the shaper (two for the Muff's cascaded stages)
    adaa: [Adaa; 2],
    model: i32,
    tone: f32,
    /// samples since the filters were last checked against the knobs
    cfg_n: u32,
}

impl Drive {
    pub fn new(fs: f32) -> Self {
        let mut d = Drive {
            fs,
            os: Oversampler4::new(fs),
            pre: Biquad::new(),
            pre2: Biquad::new(),
            post: Biquad::new(),
            post2: Biquad::new(),
            dc: Biquad::new(),
            adaa: [Adaa::default(); 2],
            model: -1,
            tone: -1.0,
            cfg_n: 0,
        };
        d.dc.highpass(20.0, 0.707, fs);
        d
    }

    fn configure(&mut self, model: i32, tone: f32) {
        if model == self.model && (tone - self.tone).abs() < 1e-3 {
            return;
        }
        self.model = model;
        self.tone = tone;
        let fs = self.fs;
        let tf = 800.0 * 10f32.powf(tone * 1.1); // 800 Hz .. ~10 kHz
        match model {
            // T-Scream: bass cut before clipping, mid hump
            0 => {
                self.pre.highpass(720.0, 0.707, fs);
                self.pre2.peak(900.0, 0.8, 6.0, fs);
                self.post.lowpass(tf.min(6000.0), 0.707, fs);
                self.post2.peak(1200.0, 0.7, 2.0, fs);
            }
            // Klon: wide-band, clean blend handled in shaper mix
            1 => {
                self.pre.highpass(160.0, 0.707, fs);
                self.pre2.peak(1000.0, 0.5, 3.0, fs);
                self.post.lowpass(tf, 0.707, fs);
                self.post2.high_shelf(3000.0, (tone - 0.5) * 8.0, fs);
            }
            // Blues Driver: transparent, slight low cut
            2 => {
                self.pre.highpass(120.0, 0.707, fs);
                self.pre2.peak(700.0, 0.6, 2.0, fs);
                self.post.lowpass(tf, 0.6, fs);
                self.post2.high_shelf(2500.0, (tone - 0.5) * 10.0, fs);
            }
            // RAT: hard clip, "filter" knob is a variable low-pass
            3 => {
                self.pre.highpass(60.0, 0.707, fs);
                self.pre2.peak(1800.0, 0.7, 4.0, fs);
                self.post.lowpass(475.0 + tone * 9000.0, 0.707, fs);
                self.post2.peak(200.0, 0.7, 0.0, fs);
            }
            // Muff: scooped mids
            4 => {
                self.pre.highpass(80.0, 0.707, fs);
                self.pre2.peak(300.0, 0.6, 3.0, fs);
                self.post.lowpass(tf.min(5000.0), 0.5, fs);
                self.post2.peak(800.0, 0.5, -9.0, fs);
            }
            // clean boost: flat, a touch of low cut
            6 => {
                self.pre.highpass(40.0, 0.707, fs);
                self.pre2.peak(1000.0, 0.7, 0.0, fs);
                self.post.lowpass(tf.max(6000.0), 0.6, fs);
                self.post2.high_shelf(3000.0, (tone - 0.5) * 8.0, fs);
            }
            // mid boost: lows off, a broad hump at 800 Hz (tightens a high-gain amp)
            7 => {
                self.pre.highpass(160.0, 0.707, fs);
                self.pre2.peak(800.0, 0.6, 9.0, fs);
                self.post.lowpass(tf.max(5000.0), 0.6, fs);
                self.post2.high_shelf(3000.0, (tone - 0.5) * 6.0, fs);
            }
            // treble booster: everything under ~1 kHz rolled off
            8 => {
                self.pre.highpass(600.0, 0.6, fs);
                self.pre2.peak(3200.0, 0.7, 4.0, fs);
                self.post.lowpass(tf.max(7000.0), 0.6, fs);
                self.post2.high_shelf(2500.0, (tone - 0.5) * 6.0, fs);
            }
            // Metal Zone: tight bass, aggressive upper mids
            _ => {
                self.pre.highpass(150.0, 0.707, fs);
                self.pre2.peak(2200.0, 1.0, 9.0, fs);
                self.post.lowpass(tf.max(4000.0), 0.707, fs);
                self.post2.peak(600.0, 0.8, -4.0, fs);
            }
        }
    }

    #[inline]
    pub fn tick(&mut self, x: f32, model: i32, amt: f32, tone: f32, level: f32) -> f32 {
        // a moving (smoothed) tone knob redesigns every 16 samples, a model change at once
        self.cfg_n = self.cfg_n.wrapping_add(1);
        if model != self.model || self.cfg_n % 16 == 0 {
            self.configure(model, tone);
        }
        let g = match model {
            0 => db(6.0 + amt * 34.0),
            1 => db(amt * 30.0),
            2 => db(3.0 + amt * 34.0),
            3 => db(10.0 + amt * 44.0),
            4 => db(18.0 + amt * 40.0),
            6..=8 => db(amt * 24.0),
            _ => db(20.0 + amt * 42.0),
        };
        let pre = self.pre2.tick(self.pre.tick(x)) * g;
        let [a0, a1] = &mut self.adaa;
        // each curve as (f, F): the shaper and its antiderivative, for `Adaa`
        let y = self.os.process(pre, |u| match model {
            // soft symmetric diode pair
            0 => a0.process(u, f64::tanh, lncosh),
            // germanium-ish soft clip
            1 => a0.process(u, |u| u / (1.0 + u.abs()), |u| u.abs() - u.abs().ln_1p()),
            // asymmetric soft clip
            2 => a0.process(
                u,
                |u| {
                    if u > 0.0 {
                        u.tanh()
                    } else {
                        (u * 0.8).tanh() * 1.1
                    }
                },
                |u| {
                    if u > 0.0 {
                        lncosh(u)
                    } else {
                        lncosh(u * 0.8) * (1.1 / 0.8)
                    }
                },
            ),
            // op-amp into hard silicon clip
            3 => a0.process(
                u,
                |u| u.clamp(-0.7, 0.7) * 1.3,
                |u| {
                    1.3 * if u.abs() <= 0.7 {
                        0.5 * u * u
                    } else {
                        0.7 * u.abs() - 0.245
                    }
                },
            ),
            // two cascaded fuzz stages
            4 => {
                let v = a0.process(u, |u| (u * 2.0).tanh() * 3.0, |u| lncosh(u * 2.0) * 1.5);
                a1.process(v, f64::tanh, lncosh)
            }
            // op-amp boost: clean until the rails, ±3
            6..=8 => a0.process(
                u,
                |u| (u * 0.33).tanh() * 3.0,
                |u| lncosh(u * 0.33) * (3.0 / 0.33),
            ),
            _ => a0.process(
                u,
                |u| (u * 1.5).clamp(-1.0, 1.0).tanh() * 1.2,
                |u| {
                    let a = u.abs() * 1.5;
                    if a <= 1.0 {
                        lncosh(a) * (1.2 / 1.5)
                    } else {
                        lncosh(1.0) * (1.2 / 1.5) + 1.2 * 1f64.tanh() * (a - 1.0) / 1.5
                    }
                },
            ),
        });
        let y = self.post2.tick(self.post.tick(y));
        let y = if model == 1 {
            y * 0.7 + x * (1.0 - amt) * 1.2
        } else {
            y
        };
        // per-model trim: at drive / level noon every overdrive / distortion comes out ~10 dB
        // over its input (K-weighted, DI riff; they spread from +4 to +16 dB). The boosts keep
        // their own gain: their DRIVE knob is the boost
        const TRIM_DB: [f32; 9] = [-4.8, 6.0, -1.2, -6.0, 0.4, -5.3, 0.0, 0.0, 0.0];
        let trim = db(TRIM_DB[model.clamp(0, 8) as usize]);
        flush(self.dc.tick(y) * db(-12.0 + level * 24.0) * 0.6 * trim)
    }
}

// ------------------------------------------------------------------ amp

/// Names of [`AMPS`], in their order.
pub const VOICINGS: [&str; AMPS.len()] = {
    let mut names = [""; AMPS.len()];
    let mut i = 0;
    while i < names.len() {
        names[i] = AMPS[i].name;
        i += 1;
    }
    names
};

/// Supply sag that suits a voicing: the high gain ones give way more.
pub fn sag_of(voicing: i32) -> f32 {
    amp(voicing).sag()
}

/// Preamp (1–2 oversampled triode-like stages), the voicing's passive TMB tone stack
/// (see `tonestack`), power amp with sag compression, presence and resonance shelving. The
/// acoustic voicings keep gentle shelving EQ. What the voicings are made of: `amps`.
pub struct Amp {
    fs: f32,
    os1: Oversampler4,
    os2: Oversampler4,
    /// the power stage clips hard at high master: oversampled like the preamp
    os3: Oversampler4,
    hp_in: Biquad,
    voice: Biquad,
    /// coupling between the preamp stages
    couple: Biquad,
    inter: Biquad,
    /// rectified drive of the first stage: its grid bias follows
    grid_env: f32,
    /// output of both stages at rest (their bias offset)
    rest: (f32, f32),
    grid_a: f32,
    grid_r: f32,
    bass: Biquad,
    mid: Biquad,
    treble: Biquad,
    contour: Biquad,
    stack: ToneStack,
    /// voicing whose noon level `makeup` was measured for
    stack_v: i32,
    makeup: f64,
    presence: Biquad,
    resonance: Biquad,
    dc: Biquad,
    /// anti-aliasing state of the two preamp stages and the power stage
    adaa: [Adaa; 3],
    sag_env: f32,
    sag_k: f32,
    key: [f32; 7],
    cfg_n: u32,
    /// clean leveller: peak envelope of the input, smoothed gain, counter for the gain update
    lev_env: f32,
    lev_gain: f32,
    lev_want: f32,
    lev_a: f32,
    lev_r: f32,
    lev_k: f32,
    lev_n: u32,
}

/// Clean leveller threshold (input peak, dBFS). The low-gain voicings are linear, so a guitar
/// played 6 dB softer came out 6 dB down while the saturated ones barely moved; 2:1 above the
/// threshold (`AmpModel::level_ratio`) halves that, like a clean amp pushed at volume.
const LEV_T: f32 = -26.0;

impl Amp {
    pub fn new(fs: f32) -> Self {
        let mut a = Amp {
            fs,
            os1: Oversampler4::new(fs),
            os2: Oversampler4::new(fs),
            os3: Oversampler4::new(fs),
            hp_in: Biquad::new(),
            voice: Biquad::new(),
            couple: Biquad::new(),
            inter: Biquad::new(),
            grid_env: 0.0,
            rest: (0.0, 0.0),
            grid_a: 1.0 - (-1.0 / (0.005 * fs)).exp(),
            grid_r: 1.0 - (-1.0 / (0.06 * fs)).exp(),
            bass: Biquad::new(),
            mid: Biquad::new(),
            treble: Biquad::new(),
            contour: Biquad::new(),
            stack: ToneStack::default(),
            stack_v: -1,
            makeup: 1.0,
            presence: Biquad::new(),
            resonance: Biquad::new(),
            dc: Biquad::new(),
            adaa: [Adaa::default(); 3],
            sag_env: 0.0,
            sag_k: 1.0 - (-1.0 / (0.08 * fs)).exp(),
            key: [-1.0; 7],
            cfg_n: 0,
            lev_env: 0.0,
            lev_gain: 1.0,
            lev_want: 1.0,
            lev_a: 1.0 - (-1.0 / (0.003 * fs)).exp(),
            lev_r: 1.0 - (-1.0 / (0.25 * fs)).exp(),
            lev_k: 1.0 - (-1.0 / (0.004 * fs)).exp(),
            lev_n: 0,
        };
        a.dc.highpass(15.0, 0.707, fs);
        a
    }

    #[allow(clippy::too_many_arguments)]
    fn configure(&mut self, v: i32, bass: f32, mid: f32, treble: f32, pres: f32, res: f32) {
        let key = [v as f32, bass, mid, treble, pres, res, 0.0];
        if key
            .iter()
            .zip(self.key.iter())
            .all(|(a, b)| (a - b).abs() < 1e-3)
        {
            return;
        }
        self.key = key;
        let fs = self.fs;
        let model = amp(v);
        let voice = &model.voice;
        self.rest = match model.clip {
            Clip::Tube => (voice.bias.tanh(), (0.5 * voice.bias).tanh()),
            c => (
                c.shape(voice.bias as f64) as f32,
                c.shape(0.5 * voice.bias as f64) as f32,
            ),
        };
        self.hp_in.highpass(voice.hp, 0.707, fs);
        let (vf, vq, vdb) = voice.peak;
        self.voice.peak(vf, vq, vdb, fs);
        if voice.g2.is_some() {
            self.couple.highpass(voice.inter.0, 0.707, fs);
        }
        if voice.inter.1 > 0.0 {
            self.inter.lowpass(voice.inter.1, 0.707, fs);
        }
        self.bass.low_shelf(120.0, (bass - 0.5) * 24.0, fs);
        self.mid.peak(500.0, 0.7, (mid - 0.5) * 20.0, fs);
        let (f, q, gain) = voice.contour;
        self.contour.peak(f, q, gain, fs);
        self.treble.high_shelf(2800.0, (treble - 0.5) * 24.0, fs);
        if let Some(parts) = model.stack {
            if self.stack_v != v {
                // the passive stack loses 10–20 dB; bring its noon setting back to unity over
                // the guitar's core range so switching voicings keeps the level
                let mut noon = ToneStack::default();
                noon.design(&parts, 0.5, 0.5, 0.5, fs);
                let bands = [110.0, 250.0, 500.0, 1000.0, 2000.0, 3500.0];
                let mean_db = bands
                    .iter()
                    .map(|&f| 20.0 * noon.gain_at(f, fs).log10())
                    .sum::<f64>()
                    / bands.len() as f64;
                self.makeup = 10f64.powf(-mean_db / 20.0);
                self.stack_v = v;
                self.stack.reset();
            }
            self.stack.design(&parts, treble, bass, mid, fs);
            self.stack.makeup = self.makeup;
        }
        self.presence
            .high_shelf(4500.0, (pres - 0.5) * 16.0 + voice.high, fs);
        self.resonance
            .peak(95.0, 1.2, (res - 0.5) * 14.0 + voice.low, fs);
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub fn tick(
        &mut self,
        x: f32,
        v: i32,
        gain: f32,
        bass: f32,
        mid: f32,
        treble: f32,
        pres: f32,
        res: f32,
        master: f32,
        sag: f32,
    ) -> f32 {
        // tone knobs arrive smoothed per sample: redesign every 16 samples while they move (the
        // tone stack fit costs a few µs), a voicing change at once
        self.cfg_n = self.cfg_n.wrapping_add(1);
        if v as f32 != self.key[0] || self.cfg_n % 16 == 0 {
            self.configure(v, bass, mid, treble, pres, res);
        }
        let model = amp(v);
        let (voice, clip) = (&model.voice, model.clip);
        let knob = |(lo, hi): (f32, f32)| db(lo + (hi - lo) * gain);
        let x = self.level(x, model.level_ratio());
        let u = self.voice.tick(self.hp_in.tick(x)) * knob(voice.g1);
        // triode: soft clip around a grid bias that grid current pushes further off centre
        // the harder the stage is driven. The offset leaves through the coupling capacitors
        let d = u.abs() - self.grid_env;
        self.grid_env = flush(self.grid_env + d * if d > 0.0 { self.grid_a } else { self.grid_r });
        // added inside the oversampler, which would ring on it when a fresh amp starts
        let b1 = (voice.bias + voice.shift * self.grid_env) as f64;
        let b2 = 0.5 * voice.bias as f64;
        let [a1, a2, a3] = &mut self.adaa;
        // the resting offset is taken off here: a fresh amp must not thump
        let shape = |a: &mut Adaa, s: f32, b: f64| {
            a.process((s as f64 + b) as f32, |x| clip.shape(x), |x| clip.area(x))
        };
        let mut y = self.os1.process(u, |s| shape(a1, s, b1)) - self.rest.0;
        if let Some(g2) = voice.g2 {
            let s2 = self.inter.tick(self.couple.tick(y)) * knob(g2);
            y = self.os2.process(s2 * 1.2, |s| shape(a2, s, b2)) - self.rest.1;
        } else if voice.inter.1 > 0.0 {
            y = self.inter.tick(y);
        }
        // tone stack
        y = if model.stack.is_some() {
            self.stack.tick(y)
        } else {
            self.treble.tick(self.mid.tick(self.bass.tick(y)))
        };
        if voice.contour.2 != 0.0 || model.stack.is_some() {
            y = self.contour.tick(y);
        }
        // power amp with supply sag
        self.sag_env += (y.abs() - self.sag_env) * self.sag_k;
        let sag_gain = 1.0 / (1.0 + sag * self.sag_env * 3.0);
        let p = y * db(-6.0 + master * 22.0 + model.power) * sag_gain;
        let p = self
            .os3
            .process(p * 0.9, |s| a3.process(s, f64::tanh, lncosh));
        let p = self.resonance.tick(self.presence.tick(p));
        flush(self.dc.tick(p) * 0.7 * db(voice.out))
    }
}

impl Amp {
    /// Clean leveller: soft-knee (6 dB) gain reduction above `LEV_T`, the gain recomputed
    /// every 8 samples and glided over 4 ms. Unity below the knee: soft picking is untouched.
    #[inline]
    fn level(&mut self, x: f32, ratio: f32) -> f32 {
        if ratio <= 1.0 {
            self.lev_env = 0.0;
            self.lev_gain = 1.0;
            return x;
        }
        let a = x.abs();
        self.lev_env += (a - self.lev_env)
            * if a > self.lev_env {
                self.lev_a
            } else {
                self.lev_r
            };
        self.lev_env = flush(self.lev_env);
        if self.lev_n % 8 == 0 {
            let over = 20.0 * (self.lev_env + 1e-9).log10() - LEV_T;
            let slope = 1.0 - 1.0 / ratio;
            let red = if over <= -3.0 {
                0.0
            } else if over >= 3.0 {
                over * slope
            } else {
                slope * (over + 3.0) * (over + 3.0) / 12.0
            };
            self.lev_want = db(-red);
        }
        self.lev_n = self.lev_n.wrapping_add(1);
        self.lev_gain += (self.lev_want - self.lev_gain) * self.lev_k;
        x * self.lev_gain
    }
}

// ------------------------------------------------------------------ modulation

pub const MOD_TYPES: [&str; 5] = ["Chorus", "Flanger", "Phaser", "Tremolo", "Rotary"];

/// Mono in, stereo out: chorus / flanger (modulated delay), phaser (6 allpasses),
/// tremolo (amplitude), rotary (doppler + panning).
pub struct Modulation {
    fs: f32,
    phase: f32,
    dl: DelayLine,
    fb: f32,
    ap_l: [Biquad; 6],
    ap_r: [Biquad; 6],
    ph_fb_l: f32,
    ph_fb_r: f32,
    ap_tick: u32,
}

impl Modulation {
    pub fn new(fs: f32) -> Self {
        Modulation {
            fs,
            phase: 0.0,
            dl: DelayLine::new((0.05 * fs) as usize),
            fb: 0.0,
            ap_l: [Biquad::new(); 6],
            ap_r: [Biquad::new(); 6],
            ph_fb_l: 0.0,
            ph_fb_r: 0.0,
            ap_tick: 0,
        }
    }

    /// Keep the delay line filled while the block is off: switched on, the chorus / flanger
    /// then reads the last few ms of playing, not a stale buffer that jumps in after the fade.
    #[inline]
    pub fn feed(&mut self, x: f32) {
        self.dl.push(x);
        self.fb = 0.0;
    }

    #[inline]
    pub fn tick(&mut self, x: f32, ty: i32, rate: f32, depth: f32, mix: f32) -> (f32, f32) {
        let fs = self.fs;
        self.phase = (self.phase + rate / fs).fract();
        // Phaser and tremolo do not read the line. Keep it current when
        // switching directly to chorus, flanger or rotary.
        if matches!(ty, 2 | 3) {
            self.feed(x);
        }
        let sl = (self.phase * TAU).sin();
        let sr = ((self.phase + 0.25) * TAU).sin();
        match ty {
            0 | 1 => {
                let (base, span, fbk) = if ty == 0 {
                    (0.012, 0.006, 0.0)
                } else {
                    (0.0015, 0.0035, 0.55)
                };
                self.dl.push(x + self.fb * fbk);
                let dlf = (base + span * depth * (0.5 + 0.5 * sl)) * fs;
                let drf = (base + span * depth * (0.5 + 0.5 * sr)) * fs;
                let wl = self.dl.read(dlf);
                let wr = self.dl.read(drf);
                self.fb = flush(wl);
                // chorus keeps the dry on top; the flanger mixes equal parts at 0.5 so its comb
                // notches go all the way down. Both normalised to the power of the dry signal
                let dry = if ty == 0 { 1.0 - mix * 0.5 } else { 1.0 - mix };
                let n = 1.0 / (dry * dry + mix * mix).sqrt().max(0.5);
                ((x * dry + wl * mix) * n, (x * dry + wr * mix) * n)
            }
            2 => {
                // retune the allpasses every 16 samples: sweep 200 Hz .. 2.2 kHz
                if self.ap_tick % 16 == 0 {
                    let fl = 200.0 * 11f32.powf(depth * (0.5 + 0.5 * sl));
                    let fr = 200.0 * 11f32.powf(depth * (0.5 + 0.5 * sr));
                    for (a, b) in self.ap_l.iter_mut().zip(self.ap_r.iter_mut()) {
                        a.allpass(fl, 0.7, fs);
                        b.allpass(fr, 0.7, fs);
                    }
                }
                self.ap_tick = self.ap_tick.wrapping_add(1);
                let mut l = x + self.ph_fb_l * 0.4;
                let mut r = x + self.ph_fb_r * 0.4;
                for (a, b) in self.ap_l.iter_mut().zip(self.ap_r.iter_mut()) {
                    l = a.tick(l);
                    r = b.tick(r);
                }
                self.ph_fb_l = flush(l);
                self.ph_fb_r = flush(r);
                // equal parts at 0.5: the notches cancel fully (dry 0.75 left them at −12 dB)
                let n = 1.0 / ((1.0 - mix) * (1.0 - mix) + mix * mix).sqrt();
                (
                    (x * (1.0 - mix) + l * mix) * n,
                    (x * (1.0 - mix) + r * mix) * n,
                )
            }
            3 => {
                // gain swings 1 − depth .. 1; scaled back to the dry signal's power
                let h = depth * 0.5;
                let g = (1.0 - h + h * sl) / ((1.0 - h) * (1.0 - h) + h * h * 0.5).sqrt();
                (x * g, x * g)
            }
            _ => {
                // rotary horn: doppler from a short modulated delay, opposite-phase panning
                self.dl.push(x);
                let w = self.dl.read((0.0008 + 0.0006 * depth * sl) * fs);
                // a horn has no dry path: dry + a 0.8 ms copy combed out 625 Hz and lost 6 dB.
                // Equal-power pan keeps the level while the horn swings (`mix` unused)
                let _ = mix;
                let pan = (0.5 + 0.5 * sl * depth) * PI * 0.5;
                let am = 1.0 - 0.3 * depth * (0.5 - 0.5 * sr);
                let y = w * am * std::f32::consts::SQRT_2;
                (y * pan.cos(), y * pan.sin())
            }
        }
    }
}

// ------------------------------------------------------------------ master limiter

/// Samples on each side of a point that the true-peak interpolation looks at.
const TP_HALF: usize = 6;

/// Delay of the master limiter in samples at `fs`: 1 ms to turn down before a peak arrives,
/// plus the reach of the true-peak interpolation.
pub fn limiter_latency(fs: f32) -> usize {
    look_ahead(fs) + TP_HALF
}

fn look_ahead(fs: f32) -> usize {
    ((0.001 * fs) as usize).max(8)
}

/// Mean of the last `len` values.
struct Average {
    ring: Vec<f32>,
    at: usize,
    sum: f64,
}

impl Average {
    fn new(len: usize) -> Self {
        Average {
            ring: vec![1.0; len],
            at: 0,
            sum: len as f64,
        }
    }
    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        self.sum += x as f64 - self.ring[self.at] as f64;
        self.ring[self.at] = x;
        self.at = (self.at + 1) % self.ring.len();
        (self.sum / self.ring.len() as f64) as f32
    }
}

/// Smallest of the last `len` values (a monotonic queue in a fixed ring).
struct Lowest {
    ring: Vec<(f32, u32)>,
    head: usize,
    count: usize,
    now: u32,
}

impl Lowest {
    fn new(len: usize) -> Self {
        Lowest {
            ring: vec![(1.0, 0); len],
            head: 0,
            count: 0,
            now: 0,
        }
    }
    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        let len = self.ring.len();
        self.now = self.now.wrapping_add(1);
        if self.count > 0 && self.now.wrapping_sub(self.ring[self.head].1) >= len as u32 {
            self.head = (self.head + 1) % len;
            self.count -= 1;
        }
        while self.count > 0 && self.ring[(self.head + self.count - 1) % len].0 >= x {
            self.count -= 1;
        }
        self.ring[(self.head + self.count) % len] = (x, self.now);
        self.count += 1;
        self.ring[self.head].0
    }
}

/// Look-ahead true-peak limiter: ceiling -1 dBTP, 12 ms hold, 80 ms release. The gain is
/// already down when a peak arrives, along a smooth 1 ms curve: an instant attack bends the
/// waveform and clicks on every loud pick. The level is read between the samples too (4x),
/// because that is what the converter behind the headphones plays. Below the ceiling the
/// signal passes bit for bit, `limiter_latency` samples late.
pub struct Limiter {
    /// the signal waiting for its gain
    ring: Vec<(f32, f32)>,
    at: usize,
    /// last samples per side, written twice so that a window is always contiguous
    recent: [[f32; 4 * TP_HALF]; 2],
    recent_at: usize,
    /// samples left in which the window still holds something loud
    loud: usize,
    taps: [[f32; 2 * TP_HALF]; 3],
    hold: usize,
    hold_samples: usize,
    gain: f32,
    rel: f32,
    lowest: Lowest,
    smooth: [Average; 2],
}

impl Limiter {
    pub const CEILING: f32 = 0.891;

    pub fn new(fs: f32) -> Self {
        let n = look_ahead(fs);
        // two averages of about half the look-ahead: together exactly n + 1 samples long
        let a = n / 2 + 1;
        let taps = std::array::from_fn(|k| {
            let t = (k + 1) as f32 * 0.25;
            let mut h: [f32; 2 * TP_HALF] = std::array::from_fn(|i| {
                let d = PI * (i as f32 - (TP_HALF - 1) as f32 - t);
                d.sin() / d * (0.5 + 0.5 * (d / (TP_HALF as f32 + 0.5)).cos())
            });
            let sum: f32 = h.iter().sum();
            h.iter_mut().for_each(|x| *x /= sum);
            h
        });
        Limiter {
            ring: vec![(0.0, 0.0); limiter_latency(fs)],
            at: 0,
            recent: [[0.0; 4 * TP_HALF]; 2],
            recent_at: 0,
            loud: 0,
            taps,
            hold: 0,
            hold_samples: (0.012 * fs) as usize,
            gain: 1.0,
            rel: 1.0 - (-1.0 / (0.08 * fs)).exp(),
            lowest: Lowest::new(n + 1),
            smooth: [Average::new(a), Average::new(n + 2 - a)],
        }
    }

    /// Highest level around the sample `TP_HALF` ago: itself and the three points up to the next.
    #[inline]
    fn peak(&mut self, l: f32, r: f32) -> f32 {
        const W: usize = 2 * TP_HALF;
        let k = self.recent_at;
        for (side, x) in self.recent.iter_mut().zip([l, r]) {
            side[k] = x;
            side[k + W] = x;
        }
        self.recent_at = (k + 1) % W;
        // an inter-sample peak at twice the samples around it does not happen in practice:
        // quiet passages skip the interpolation
        if l.abs().max(r.abs()) > 0.5 * Self::CEILING {
            self.loud = W;
        }
        let quiet = self.loud == 0;
        self.loud = self.loud.saturating_sub(1);
        let mut peak = 0f32;
        for side in &self.recent {
            let w = &side[k + 1..k + 1 + W];
            peak = peak.max(w[TP_HALF - 1].abs());
            if quiet {
                continue;
            }
            for h in &self.taps {
                let y: f32 = w.iter().zip(h).map(|(x, h)| x * h).sum();
                peak = peak.max(y.abs());
            }
        }
        peak
    }

    /// One frame in, the one from `limiter_latency` ago out. Switched off it only delays, so
    /// the switch neither clicks nor moves the sound in time.
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, on: bool) -> (f32, f32) {
        let (l, r) = if l.is_finite() && r.is_finite() {
            (l, r)
        } else {
            (0.0, 0.0)
        };
        let peak = self.peak(l, r);
        let level = if on { peak * self.gain } else { 0.0 };
        // Bridge successive half-cycles of low notes. Releasing between peaks
        // amplitude-modulates both channels, even for a steady sine.
        if level >= Self::CEILING * 0.9999 {
            self.hold = self.hold_samples;
            if level > Self::CEILING {
                self.gain = Self::CEILING / peak;
            }
        } else if self.hold > 0 {
            self.hold -= 1;
        } else {
            self.gain += (1.0 - self.gain) * self.rel;
            if on && peak * self.gain > Self::CEILING {
                self.gain = Self::CEILING / peak;
                self.hold = self.hold_samples;
            }
        }
        // the lowest gain of the look-ahead, averaged over the same span, is never above what
        // the sample leaving now needs
        let mut g = self.lowest.tick(self.gain);
        for s in &mut self.smooth {
            g = s.tick(g);
        }
        let (l, r) = std::mem::replace(&mut self.ring[self.at], (l, r));
        self.at = (self.at + 1) % self.ring.len();
        (l * g, r * g)
    }
}
