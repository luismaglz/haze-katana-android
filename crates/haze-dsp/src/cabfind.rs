//! The cabinet half of Tone Match: which impulse response, alone or with a second one, and where
//! the microphones have to stand to come closest to a recording.
//!
//! What the preset played is divided by the response of the cabinet it was heard through. That
//! leaves the sound in front of the cabinet, and every other cabinet is a multiplication away, so
//! nothing has to be played again. The curve of `tonematch` then only covers what no cabinet does.
//! Effects behind the cabinet are taken to be linear, which a compressor there is not.

use crate::conv::{CabMix, CabShape, MicPos, MAX_IR};
use crate::tonematch::{band_range, fit, Power, Spectrum, ToneMatch, BANDS, FRAME};
use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};
use std::collections::HashMap;
use std::sync::Arc;

type C = Complex<f32>;

/// Single cabinets that are tried in pairs, the best ones of a large library.
const PAIRED: usize = 64;
/// dB a second microphone has to win to be worth it, and a moved one.
const SECOND_COSTS: f32 = 0.15;
const MOVE_COSTS: f32 = 0.05;
/// dB anything new has to win over the cabinet that is already there.
const CHANGE_COSTS: f32 = 0.2;
/// Two responses that start further apart than this are an echo, not two microphones (ms).
const APART_MS: f32 = 1.0;
/// Silence in front of a response is latency under the fingers (ms).
const LATE_MS: f32 = 5.0;

const POS: [i32; 7] = [0, 15, 30, 45, 60, 80, 100];
const DIST: [i32; 6] = [1, 2, 5, 10, 18, 30];
const DELAY: [i32; 7] = [0, 5, 10, 15, 20, 30, 50];

/// Samples before a response starts.
fn onset(ir: &[f32]) -> usize {
    let peak = ir.iter().fold(0f32, |m, v| m.max(v.abs()));
    ir.iter().position(|v| v.abs() > peak * 0.1).unwrap_or(0)
}

/// Whether `ir` (whole, not cut to `MAX_IR`) is a cabinet close to the microphone. Rooms, halls
/// and effects ring on; a cabinet has 25 dB less in everything after 60 ms.
pub fn is_cabinet(ir: &[f32], fs: f32) -> bool {
    let start = onset(ir);
    let energy = |x: &[f32]| x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>();
    let late = (start + (0.06 * fs) as usize).min(ir.len());
    let all = energy(ir);
    all > 0.0 && start as f32 <= LATE_MS * 1e-3 * fs && energy(&ir[late..]) < all * 0.003
}

/// A cabinet built from a list of responses.
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    /// mic A: index into the list
    pub a: usize,
    /// mic B: its mix, and its response (None: the same as A)
    pub b: Option<(CabMix, Option<usize>)>,
    pub mics: [MicPos; 2],
}

impl Setup {
    fn shape(&self, list: &[Vec<f32>], solo: u8, tone: Option<ToneMatch>) -> CabShape {
        CabShape {
            mics: self.mics,
            second: (self.b).map(|(mix, i)| (mix, i.map(|i| list[i].clone()))),
            solo,
            tone,
            desk: None,
        }
    }
}

/// What was playing while the preset was measured.
pub struct Now {
    pub setup: Setup,
    /// microphone that was listened to alone, as in `CabShape`
    pub solo: u8,
    pub tone: Option<ToneMatch>,
    /// the first response is a built-in cabinet: no file, so it cannot become mic B
    pub built_in: bool,
}

pub struct Found {
    /// equal to `Now::setup` when nothing beats it
    pub setup: Setup,
    pub tone: ToneMatch,
    /// mean difference to the recording, dB: as it was, and with the cabinet without the curve
    pub was: f32,
    pub cabinet: f32,
}

struct Search<'a> {
    fs: f32,
    fft: Arc<dyn RealToComplex<f32>>,
    /// bins `from..` of every spectrum here, those the bands cover
    from: usize,
    bands: [std::ops::Range<usize>; BANDS],
    /// power in front of the cabinet
    dry: Vec<f32>,
    wanted: &'a Spectrum,
    list: Vec<Vec<C>>,
    onset: Vec<usize>,
    built_in: bool,
    mics: HashMap<(i32, i32), Vec<C>>,
    cuts: Vec<C>,
}

impl Search<'_> {
    fn response(&self, ir: &[f32]) -> Vec<C> {
        let mut x = vec![0f32; FRAME];
        let n = ir.len().min(FRAME);
        x[..n].copy_from_slice(&ir[..n]);
        let mut out = self.fft.make_output_vec();
        self.fft.process(&mut x, &mut out).expect("fft");
        out[self.from..self.bands[BANDS - 1].end].to_vec()
    }

    /// Level per band behind a cabinet of response `h`, as power.
    fn behind(&self, h: impl Fn(usize) -> f32) -> [f32; BANDS] {
        std::array::from_fn(|i| {
            let r = &self.bands[i];
            (r.start - self.from..r.end - self.from)
                .map(|k| self.dry[k] * h(k))
                .sum()
        })
    }

    /// Distance to the recording in dB RMS, the levels set equal.
    fn score(&self, power: &[f32; BANDS]) -> f32 {
        let d: [f32; BANDS] =
            std::array::from_fn(|i| 10.0 * (power[i] + 1e-20).log10() - self.wanted.bands()[i]);
        let mean = d.iter().sum::<f32>() / BANDS as f32;
        (d.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / BANDS as f32).sqrt()
    }

    fn pairs_with(&self, a: usize, b: usize) -> bool {
        let apart = self.onset[a].abs_diff(self.onset[b]) as f32;
        a != b && !(b == 0 && self.built_in) && apart <= APART_MS * 1e-3 * self.fs
    }

    fn mic(&mut self, m: MicPos) {
        if !self.mics.contains_key(&(m.pos, m.dist)) {
            let h = self.response(&m.apply(&[1.0], m.dist, self.fs));
            self.mics.insert((m.pos, m.dist), h);
        }
    }

    fn power(&mut self, s: &Setup) -> [f32; BANDS] {
        self.mic(s.mics[0]);
        self.mic(s.mics[1]);
        let mic = |m: MicPos| &self.mics[&(m.pos, m.dist)];
        let (ha, ma) = (&self.list[s.a], mic(s.mics[0]));
        let Some((mix, b)) = &s.b else {
            return self.behind(|k| (ha[k] * ma[k]).norm_sqr());
        };
        let (hb, mb) = (&self.list[b.unwrap_or(s.a)], mic(s.mics[1]));
        let gain = |db: i32| 10f32.powf(db as f32 / 20.0);
        let (ga, gb) = (
            gain(mix.a),
            gain(mix.b) * if mix.invert { -1.0 } else { 1.0 },
        );
        // how much later B arrives than A
        let late = (s.mics[1].dist - s.mics[0].dist) as f32 / 34_300.0 + mix.delay as f32 * 1e-5;
        let turn = -std::f32::consts::TAU * late * self.fs / FRAME as f32;
        self.behind(|k| {
            let phase = C::from_polar(gb, turn * (k + self.from) as f32);
            ((ha[k] * ma[k] * ga + hb[k] * mb[k] * phase) * self.cuts[k]).norm_sqr()
        })
    }

    fn cost(&mut self, s: &Setup) -> f32 {
        let home = MicPos::default();
        let used = if s.b.is_some() { 2 } else { 1 };
        let moved = s.mics[..used].iter().filter(|m| **m != home).count() as f32;
        let second = if s.b.is_some() { SECOND_COSTS } else { 0.0 };
        let p = self.power(s);
        self.score(&p) + moved * MOVE_COSTS + second
    }

    /// Move one control at a time for as long as that helps.
    fn settle(&mut self, mut s: Setup) -> (f32, Setup) {
        let mut best = self.cost(&s);
        for _ in 0..6 {
            let before = best;
            let mut tries: Vec<Box<dyn Fn(&mut Setup)>> = Vec::new();
            for m in 0..if s.b.is_some() { 2 } else { 1 } {
                for v in POS {
                    tries.push(Box::new(move |s| s.mics[m].pos = v));
                }
                for v in DIST {
                    tries.push(Box::new(move |s| s.mics[m].dist = v));
                }
            }
            if s.b.is_some() {
                for r in -12..=12 {
                    tries.push(Box::new(move |s| {
                        if let Some((m, _)) = &mut s.b {
                            (m.a, m.b) = levels(r);
                        }
                    }));
                }
                for v in DELAY {
                    tries.push(Box::new(move |s| {
                        if let Some((m, _)) = &mut s.b {
                            m.delay = v;
                        }
                    }));
                }
                tries.push(Box::new(|s| {
                    if let Some((m, _)) = &mut s.b {
                        m.invert = !m.invert;
                    }
                }));
            }
            for t in tries {
                let mut next = s.clone();
                t(&mut next);
                let c = self.cost(&next);
                if c < best - 1e-4 {
                    (best, s) = (c, next);
                }
            }
            if best > before - 0.01 {
                break;
            }
        }
        (best, s)
    }
}

/// Levels of the two mics with B `r` dB over A.
fn levels(r: i32) -> (i32, i32) {
    let a = -6 - r.max(0);
    (a, a + r)
}

/// The best cabinet out of `list` and the curve on top of it. Off the audio thread.
/// `own` was measured while `now` played; `list` holds levelled responses at `fs`.
pub fn find(
    own: &Power,
    wanted: &Spectrum,
    list: &[Vec<f32>],
    now: &Now,
    fs: f32,
    name: &str,
) -> Found {
    let bands = std::array::from_fn(|i| band_range(i, fs));
    let from = bands[0].start;
    let mut s = Search {
        fs,
        fft: RealFftPlanner::<f32>::new().plan_fft_forward(FRAME),
        from,
        bands,
        dry: Vec::new(),
        wanted,
        list: Vec::new(),
        onset: list.iter().map(|x| onset(x)).collect(),
        built_in: now.built_in,
        mics: HashMap::new(),
        cuts: Vec::new(),
    };
    debug_assert!(FRAME >= MAX_IR);
    // what was heard, without the cabinet it was heard through
    let shape = (now.setup).shape(list, now.solo, now.tone.clone());
    let heard = s.response(&shape.apply(&list[now.setup.a], fs));
    let loudest = heard.iter().fold(0f32, |m, h| m.max(h.norm_sqr()));
    s.dry = (heard.iter().zip(&own.bins()[from..]))
        .map(|(h, p)| p / h.norm_sqr().max(loudest * 1e-6).max(1e-20))
        .collect();
    s.list = list.iter().map(|x| s.response(x)).collect();
    // the cuts of the mix stay where the player put them
    let cuts = now.setup.b.map_or_else(CabMix::default, |(m, _)| m);
    let only_cuts = CabMix { a: 0, b: 0, ..cuts };
    s.cuts = s.response(&only_cuts.blend(&[1.0], &[0.0], 1, fs));

    let home = [MicPos::default(); 2];
    let single = |a| Setup {
        a,
        b: None,
        mics: home,
    };
    let mut singles: Vec<(f32, usize)> = (0..list.len())
        .map(|a| (s.cost(&single(a)), a))
        .filter(|x| x.0.is_finite())
        .collect();
    singles.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut starts: Vec<Setup> = singles.iter().take(8).map(|x| single(x.1)).collect();
    // one cabinet with two mics on it
    starts.extend(singles.iter().take(3).map(|x| Setup {
        a: x.1,
        b: Some((
            CabMix {
                delay: 0,
                invert: false,
                ..cuts
            },
            None,
        )),
        mics: [MicPos::default(), MicPos::at(80, 10)],
    }));
    // two cabinets: the bands of a blend follow from those of its parts and their product
    let short: Vec<usize> = singles.iter().take(PAIRED).map(|x| x.1).collect();
    let mut pairs: Vec<(f32, Setup)> = Vec::new();
    for (n, &a) in short.iter().enumerate() {
        for &b in &short[n + 1..] {
            let (a, b) = if s.pairs_with(a, b) { (a, b) } else { (b, a) };
            if !s.pairs_with(a, b) {
                continue;
            }
            let (ha, hb) = (&s.list[a], &s.list[b]);
            let cut = |k: usize| s.cuts[k].norm_sqr();
            let aa = s.behind(|k| ha[k].norm_sqr() * cut(k));
            let bb = s.behind(|k| hb[k].norm_sqr() * cut(k));
            let ab = s.behind(|k| 2.0 * (ha[k] * hb[k].conj()).re * cut(k));
            let mut best = (f32::MAX, 0, false);
            for r in (-12..=12).step_by(3) {
                for invert in [false, true] {
                    let g = 10f32.powf(r as f32 / 20.0);
                    let x = if invert { -g } else { g };
                    let p = std::array::from_fn(|i| aa[i] + g * g * bb[i] + x * ab[i]);
                    let c = s.score(&p);
                    if c < best.0 {
                        best = (c, r, invert);
                    }
                }
            }
            let (la, lb) = levels(best.1);
            let mix = CabMix {
                a: la,
                b: lb,
                invert: best.2,
                delay: 0,
                ..cuts
            };
            pairs.push((
                best.0,
                Setup {
                    a,
                    b: Some((mix, Some(b))),
                    mics: home,
                },
            ));
        }
    }
    pairs.sort_by(|x, y| x.0.total_cmp(&y.0));
    starts.extend(pairs.into_iter().take(10).map(|x| x.1));

    // the cabinet that is there, without its curve
    let bare = now.setup.shape(list, 0, None);
    let stay = s.response(&bare.apply(&list[now.setup.a], fs));
    let stay = s.behind(|k| stay[k].norm_sqr());
    let mut best = (s.score(&stay) - CHANGE_COSTS, now.setup.clone());
    for start in starts {
        let next = s.settle(start);
        if next.0 < best.0 {
            best = next;
        }
    }
    let mut setup = best.1;

    let mut power = stay;
    if setup != now.setup {
        let total = |p: &[f32; BANDS]| p.iter().sum::<f32>().max(1e-20);
        let apply = |setup: &Setup| {
            // measured on the response as it will be played
            let ir = setup.shape(list, 0, None).apply(&list[setup.a], fs);
            let h = s.response(&ir);
            s.behind(|k| h[k].norm_sqr())
        };
        power = apply(&setup);
        // as loud as it was
        if let Some((m, _)) = &mut setup.b {
            let was = own.spectrum().bands().map(|d| 10f32.powf(d * 0.1));
            let up = (10.0 * (total(&was) / total(&power)).log10()).round() as i32;
            let (lo, hi) = CabMix::LEVEL;
            let up = up.clamp(lo - m.a.min(m.b), hi - m.a.max(m.b));
            m.a += up;
            m.b += up;
            power = apply(&setup);
        }
    }
    let cabinet = Spectrum::from_power(&power);
    Found {
        setup,
        tone: fit(&cabinet, wanted, None, name),
        was: own.spectrum().distance(wanted).1,
        cabinet: cabinet.distance(wanted).1,
    }
}
