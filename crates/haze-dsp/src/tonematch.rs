//! Tone Match: brings the long-term spectrum of a preset to that of a recording.
//!
//! The recording and a few seconds of the preset are measured in third octaves. Their difference
//! is a curve the preset keeps; it is folded into the cabinet's impulse response like the
//! microphones are, so playing with it costs the audio thread nothing. It sets the balance of
//! the spectrum. Gain, touch and effects stay what the preset makes them.

use crate::conv::{min_phase, MAX_IR};
use realfft::num_complex::Complex;
use realfft::RealFftPlanner;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU32, Ordering};

pub const BANDS: usize = 22;
/// Centre of the lowest band; the others follow in third octaves up to 10.2 kHz.
const FIRST_HZ: f32 = 80.0;
/// Furthest a band is moved, dB. More than that is another cabinet or another recording.
pub const LIMIT_DB: f32 = 12.0;
/// Seconds of the preset that are measured.
pub const LISTEN_SECONDS: usize = 10;
/// Seconds of sound, silence left out, that make a measurement.
const ENOUGH_SECONDS: f32 = 2.0;
pub(crate) const FRAME: usize = 8192;

pub fn band_hz(i: usize) -> f32 {
    FIRST_HZ * 2f32.powf(i as f32 / 3.0)
}

/// The curve of a preset.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToneMatch {
    /// tenths of a dB per band
    pub bands: [i16; BANDS],
    /// how much of it is heard, percent
    pub amount: i32,
    /// name of the recording
    pub name: String,
}

impl ToneMatch {
    pub const AMOUNT: (i32, i32) = (0, 100);

    pub fn valid(&self) -> bool {
        let limit = (LIMIT_DB * 10.0) as i16;
        self.bands.iter().all(|b| (-limit..=limit).contains(b))
            && (Self::AMOUNT.0..=Self::AMOUNT.1).contains(&self.amount)
    }

    /// The curve as it is heard, dB per band.
    pub fn curve(&self) -> [f32; BANDS] {
        self.bands
            .map(|b| b as f32 * 0.1 * self.amount as f32 * 0.01)
    }

    /// `ir` with the curve in it. Off the audio thread.
    pub fn apply(&self, ir: &[f32], fs: f32) -> Vec<f32> {
        let curve = self.curve();
        if ir.is_empty() || curve.iter().all(|d| d.abs() < 0.05) {
            return ir.to_vec();
        }
        let at = |hz: f32| {
            let x = ((hz / FIRST_HZ).max(1e-6).log2() * 3.0).clamp(0.0, (BANDS - 1) as f32);
            let i = (x as usize).min(BANDS - 2);
            (curve[i] + (curve[i + 1] - curve[i]) * (x - i as f32)) as f64
        };
        let filter = min_phase(at, fs, (4096.0 * fs / 48000.0) as usize);
        let len = (ir.len() + filter.len()).min(MAX_IR);
        let mut out = convolve(ir, &filter);
        out.truncate(len);
        // the end is cut where a longer response would go on: fade it
        let fade = (len / 8).max(1);
        for (i, v) in out[len - fade..].iter_mut().enumerate() {
            *v *= 1.0 - i as f32 / fade as f32;
        }
        out
    }
}

fn convolve(a: &[f32], b: &[f32]) -> Vec<f32> {
    let len = a.len() + b.len() - 1;
    let n = len.next_power_of_two();
    let mut planner = RealFftPlanner::<f32>::new();
    let (fwd, inv) = (planner.plan_fft_forward(n), planner.plan_fft_inverse(n));
    let spectrum = |x: &[f32]| {
        let mut t = vec![0f32; n];
        t[..x.len()].copy_from_slice(x);
        let mut s = vec![Complex::default(); n / 2 + 1];
        fwd.process(&mut t, &mut s).expect("fft");
        s
    };
    let mut s = spectrum(a);
    for (x, y) in s.iter_mut().zip(spectrum(b)) {
        *x *= y;
    }
    // products of real spectra: these two are real, up to rounding
    s[0].im = 0.0;
    s[n / 2].im = 0.0;
    let mut t = vec![0f32; n];
    inv.process(&mut s, &mut t).expect("ifft");
    t.truncate(len);
    t.iter_mut().for_each(|v| *v /= n as f32);
    t
}

/// FFT bins of a band.
pub(crate) fn band_range(i: usize, fs: f32) -> std::ops::Range<usize> {
    let hz = fs / FRAME as f32;
    let edge = 2f32.powf(1.0 / 6.0);
    let c = band_hz(i);
    let a = (c / edge / hz).round() as usize;
    let b = ((c * edge / hz).round() as usize).clamp(a + 1, FRAME / 2 + 1);
    a.min(b - 1)..b
}

/// Mean power of each FFT bin, over the parts that are not silent.
#[derive(Clone, Debug)]
pub struct Power {
    bins: Vec<f32>,
    spectrum: Spectrum,
}

impl Power {
    pub fn bins(&self) -> &[f32] {
        &self.bins
    }

    pub fn spectrum(&self) -> &Spectrum {
        &self.spectrum
    }

    pub fn measure(x: &[f32], fs: f32) -> Result<Power, &'static str> {
        const QUIET: &str = "too short or too quiet to measure";
        let hop = FRAME / 2;
        let power = |f: &[f32]| f.iter().map(|v| v * v).sum::<f32>() / f.len() as f32;
        let frames: Vec<(&[f32], f32)> = (0..)
            .map(|i| i * hop)
            .take_while(|i| i + FRAME <= x.len())
            .map(|i| (&x[i..i + FRAME], power(&x[i..i + FRAME])))
            .collect();
        let loudest = frames.iter().fold(0f32, |m, f| m.max(f.1));
        // -60 dBFS is noise; 30 dB under the loudest is a gap between notes
        let gate = (loudest * 1e-3).max(1e-6);
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FRAME);
        let window: Vec<f32> = (0..FRAME)
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FRAME as f32).cos())
            .collect();
        let mut sum = vec![0f64; FRAME / 2 + 1];
        let mut spec = vec![Complex::default(); FRAME / 2 + 1];
        let mut buf = vec![0f32; FRAME];
        let mut used = 0;
        for (f, _) in frames.iter().filter(|f| f.1 > gate) {
            for ((b, v), w) in buf.iter_mut().zip(*f).zip(&window) {
                *b = v * w;
            }
            fft.process(&mut buf, &mut spec).expect("fft");
            for (s, c) in sum.iter_mut().zip(&spec) {
                *s += c.norm_sqr() as f64;
            }
            used += 1;
        }
        if ((used * hop) as f32) < ENOUGH_SECONDS * fs {
            return Err(QUIET);
        }
        let spectrum = Spectrum(std::array::from_fn(|i| {
            let e = sum[band_range(i, fs)].iter().sum::<f64>() / used as f64;
            (10.0 * (e + 1e-12).log10()) as f32
        }));
        let bins = sum.iter().map(|s| (s / used as f64) as f32).collect();
        Ok(Power { bins, spectrum })
    }
}

/// Mean level of each band in dB, over the parts that are not silent.
#[derive(Clone, Debug)]
pub struct Spectrum([f32; BANDS]);

impl Spectrum {
    pub fn measure(x: &[f32], fs: f32) -> Result<Spectrum, &'static str> {
        Power::measure(x, fs).map(|p| p.spectrum)
    }

    pub(crate) fn from_power(p: &[f32; BANDS]) -> Spectrum {
        Spectrum(p.map(|v| 10.0 * (v + 1e-12).log10()))
    }

    /// dB per band
    pub fn bands(&self) -> &[f32; BANDS] {
        &self.0
    }

    /// Largest and mean difference of shape, their levels set equal, dB.
    pub fn distance(&self, other: &Spectrum) -> (f32, f32) {
        let d: Vec<f32> = self.0.iter().zip(other.0).map(|(a, b)| a - b).collect();
        let mean = d.iter().sum::<f32>() / BANDS as f32;
        let off = d.iter().map(|v| (v - mean).abs());
        (
            off.clone().fold(0.0, f32::max),
            off.sum::<f32>() / BANDS as f32,
        )
    }
}

/// The curve that brings `own`, measured while `now` was heard, to `wanted`.
pub fn fit(own: &Spectrum, wanted: &Spectrum, now: Option<&ToneMatch>, name: &str) -> ToneMatch {
    let heard = now.map_or([0.0; BANDS], ToneMatch::curve);
    let mut d: [f32; BANDS] = std::array::from_fn(|i| wanted.0[i] - own.0[i]);
    // the levels differ by how loud the recording was made, which is no part of the tone
    let mut sorted = d;
    sorted.sort_by(f32::total_cmp);
    let middle = (sorted[BANDS / 2 - 1] + sorted[BANDS / 2]) * 0.5;
    d.iter_mut().for_each(|v| *v -= middle);
    // single notes make single bands stick out: follow the shape, not them
    let smooth: [f32; BANDS] = std::array::from_fn(|i| {
        let (a, b) = (d[i.saturating_sub(1)], d[(i + 1).min(BANDS - 1)]);
        0.25 * a + 0.5 * d[i] + 0.25 * b
    });
    let total: [f32; BANDS] = std::array::from_fn(|i| smooth[i] + heard[i]);
    // as loud as before without the curve
    let power = |curve: &dyn Fn(usize) -> f32| -> f32 {
        (0..BANDS)
            .map(|i| 10f32.powf((own.0[i] - heard[i] + curve(i)) * 0.1))
            .sum()
    };
    let limit = |v: f32| v.clamp(-LIMIT_DB, LIMIT_DB);
    let mut shift = 0.0;
    for _ in 0..4 {
        shift -= 10.0 * (power(&|i| limit(total[i] + shift)) / power(&|_| 0.0)).log10();
    }
    ToneMatch {
        bands: total.map(|v| (limit(v + shift) * 10.0).round() as i16),
        amount: 100,
        name: name.into(),
    }
}

/// Memory the audio thread fills with what the preset plays: once, then it is left alone.
pub struct Listener {
    buf: Box<[AtomicU32]>,
    at: AtomicU32,
}

impl Listener {
    pub fn new(fs: f32) -> Self {
        let n = fs as usize * LISTEN_SECONDS;
        Listener {
            buf: (0..n).map(|_| AtomicU32::new(0)).collect(),
            at: AtomicU32::new(0),
        }
    }

    /// Audio thread, the only writer.
    #[inline]
    pub(crate) fn push(&self, x: f32) {
        let i = self.at.load(Ordering::Relaxed);
        if let Some(b) = self.buf.get(i as usize) {
            b.store(x.to_bits(), Ordering::Relaxed);
            self.at.store(i + 1, Ordering::Release);
        }
    }

    /// 0 to 1
    pub fn progress(&self) -> f32 {
        self.at.load(Ordering::Acquire) as f32 / self.buf.len().max(1) as f32
    }

    pub fn samples(&self) -> Vec<f32> {
        let n = self.at.load(Ordering::Acquire) as usize;
        self.buf[..n]
            .iter()
            .map(|b| f32::from_bits(b.load(Ordering::Relaxed)))
            .collect()
    }
}
