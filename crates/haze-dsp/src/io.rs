//! What stands between the engine and the sound card: the reserve of captured samples, the ramp
//! when the sound starts and stops, and the last step to 16 bits. Nothing here allocates once
//! it is built.

use crate::params::Meters;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Samples on each side of the read position the resampler uses.
const HALF: usize = 16;
/// Kernels per sample; between two of them the coefficients are interpolated.
const PHASES: usize = 256;
/// Input below this (-54 dBFS) is nobody playing; the idle noise of a USB interface with a guitar
/// in it peaks around -61.
const QUIET: f32 = 2e-3;
/// Furthest the read speed strays from the card's: 0.1 %, under 2 cents.
const MAX_PULL: f64 = 1e-3;

/// Captured samples on their way to the output callback. It starts (and restarts after running
/// dry) only once `target` samples wait, so a late input costs one short gap instead of zeros
/// sprinkled into every following block.
///
/// Two sound cards never run at exactly the same speed: played out one to one, the reserve
/// empties or overflows every minute or so, and either is a click. Once the reserve has drifted
/// by half its size, the input is resampled by the few ppm that hold it in place. One card for
/// both directions stays put and its samples pass untouched.
///
/// The sound server takes a few seconds to settle a new stream, and eats or adds a good part of
/// the reserve on the way. While nobody plays, a step in the hum is not heard: the reserve is put
/// right at once instead of over the next half minute.
pub(crate) struct Jitter {
    ring: rtrb::Consumer<f32>,
    target: usize,
    primed: bool,
    /// false: no capture stream, the chain gets silence (DI player)
    live: bool,
    /// the last `HALF` samples played, then what is read this time
    buf: Vec<f32>,
    kernel: Vec<[f32; 2 * HALF]>,
    /// position between two samples, and the speed over 1
    frac: f64,
    pull: f64,
    following: bool,
    /// the reserve's low point in the current half second, and its deviation smoothed / summed
    low: usize,
    seen: usize,
    off: f64,
    sum: f64,
    /// the low point of the current tenth of a second, and whether the last block was quiet
    near: usize,
    near_seen: usize,
    quiet: bool,
    fs: f64,
    /// both edges of a gap: how far the way in and the way out have come, and from what level
    edge: f32,
    rise: f32,
    fall: f32,
    last: f32,
}

impl Jitter {
    pub fn new(ring: rtrb::Consumer<f32>, target: usize, live: bool, fs: f32) -> Self {
        let kernel = (0..=PHASES)
            .map(|p| {
                let t = p as f64 / PHASES as f64;
                let mut h: [f64; 2 * HALF] = std::array::from_fn(|i| {
                    let d = i as f64 - (HALF - 1) as f64 - t;
                    let sinc = if d.abs() < 1e-9 {
                        1.0
                    } else {
                        (PI * d).sin() / (PI * d)
                    };
                    // Blackman-Harris
                    let w = PI * (d / HALF as f64).clamp(-1.0, 1.0);
                    let win = 0.35875
                        + 0.48829 * w.cos()
                        + 0.14128 * (2.0 * w).cos()
                        + 0.01168 * (3.0 * w).cos();
                    sinc * win
                });
                let all: f64 = h.iter().sum();
                h.iter_mut().for_each(|x| *x /= all);
                h.map(|x| x as f32)
            })
            .collect();
        Jitter {
            buf: vec![0.0; ring.buffer().capacity() + HALF],
            ring,
            target,
            primed: false,
            live,
            kernel,
            frac: 0.0,
            pull: 0.0,
            following: false,
            low: usize::MAX,
            seen: 0,
            off: 0.0,
            sum: 0.0,
            near: usize::MAX,
            near_seen: 0,
            quiet: false,
            fs: fs as f64,
            edge: 1.0 / (0.003 * fs),
            rise: 0.0,
            fall: 0.0,
            last: 0.0,
        }
    }

    /// Fill `out` with input samples, or silence while (re)buffering.
    pub fn read(&mut self, out: &mut [f32], meters: &Meters) {
        if !self.live {
            out.fill(0.0);
            return;
        }
        let n = out.len();
        let avail = self.ring.slots();
        let end = self.frac + n as f64 * (1.0 + self.pull);
        let used = if self.following { end as usize } else { n };
        // the resampler looks ahead of what it uses up
        let need = used + if self.following { HALF + 1 } else { 0 };
        if avail < need || (!self.primed && avail < self.target + need) {
            if self.primed {
                self.primed = false;
                self.rise = 0.0;
                self.fall = 1.0;
                self.low = usize::MAX;
                self.seen = 0;
                (self.near, self.near_seen) = (usize::MAX, 0);
                meters.ring_underruns.fetch_add(1, Ordering::Relaxed);
            }
            out.fill(0.0);
            self.edges(out);
            return;
        }
        self.primed = true;
        // the reserve may hold up to 4x target before the surplus is dropped, blended over
        let surplus = avail.saturating_sub(used + self.target * 4) > 0;
        let (more, less) = self.level_out(n);
        let skip = if surplus {
            avail - need - self.target
        } else {
            less.min(avail - need)
        };
        let Ok(c) = self.ring.read_chunk(skip + need) else {
            out.fill(0.0);
            return;
        };
        let (a, b) = c.as_slices();
        self.buf[HALF..HALF + a.len()].copy_from_slice(a);
        self.buf[HALF + a.len()..HALF + a.len() + b.len()].copy_from_slice(b);
        // play the end of this block once more in the next one
        let back = more.min(used);
        c.commit(skip + used - back);
        self.play(out, skip);
        if surplus {
            meters.ring_skips.fetch_add(1, Ordering::Relaxed);
        }
        if self.following {
            self.frac = end - used as f64;
        }
        let next = skip + used - back;
        self.buf.copy_within(next..next + HALF, 0);
        self.quiet = out.iter().all(|x| x.abs() < QUIET);
        self.last = out.last().copied().unwrap_or(self.last);
        self.edges(out);
        let left = avail - next;
        self.near = self.near.min(left);
        self.follow(left, n);
    }

    /// Ten times a second while the input is quiet: samples to repeat or to leave out now, to
    /// bring a reserve that is far off back to `target`.
    fn level_out(&mut self, n: usize) -> (usize, usize) {
        self.near_seen += n;
        if self.near_seen < (0.1 * self.fs) as usize || self.near == usize::MAX {
            return (0, 0);
        }
        let low = std::mem::replace(&mut self.near, usize::MAX);
        self.near_seen = 0;
        let near = (self.target / 2 + 1..self.target * 2).contains(&low);
        if !self.quiet || (near && !self.following) {
            return (0, 0);
        }
        (self.low, self.seen, self.off) = (usize::MAX, 0, 0.0);
        // back to passing samples through; two cards drift for half a minute before they need more
        (self.following, self.frac, self.pull, self.sum) = (false, 0.0, 0.0, 0.0);
        (
            self.target.saturating_sub(low),
            low.saturating_sub(self.target),
        )
    }

    /// The block from the start of `buf`, gliding over to the one `skip` samples later.
    fn play(&self, out: &mut [f32], skip: usize) {
        let n = out.len();
        let blend = n.min(128) as f32;
        for (i, y) in out.iter_mut().enumerate() {
            *y = self.at(i, 0);
            if skip > 0 {
                let f = ((i + 1) as f32 / blend).min(1.0);
                *y += f * (self.at(i, skip) - *y);
            }
        }
    }

    #[inline]
    fn at(&self, i: usize, skip: usize) -> f32 {
        if !self.following {
            return self.buf[HALF + skip + i];
        }
        let pos = self.frac + i as f64 * (1.0 + self.pull);
        let j = pos as usize;
        let t = (pos - j as f64) as f32 * PHASES as f32;
        let k = (t as usize).min(PHASES - 1);
        let t = t - k as f32;
        let x = &self.buf[skip + j + 1..skip + j + 1 + 2 * HALF];
        let (h0, h1) = (&self.kernel[k], &self.kernel[k + 1]);
        let mut y = 0.0;
        for ((x, a), b) in x.iter().zip(h0).zip(h1) {
            y += x * (a + t * (b - a));
        }
        y
    }

    /// Round off both edges of a gap: 3 ms each.
    fn edges(&mut self, out: &mut [f32]) {
        if self.primed && self.rise >= 1.0 && self.fall <= 0.0 {
            return;
        }
        for y in out {
            if self.primed {
                *y *= smooth(self.rise);
                self.rise = (self.rise + self.edge).min(1.0);
            }
            if self.fall > 0.0 {
                self.fall = (self.fall - self.edge).max(0.0);
                *y += self.last * smooth(self.fall) * (1.0 - smooth(self.rise));
            }
        }
    }

    /// Steer the read speed so that the reserve's low point stays at `target`.
    fn follow(&mut self, left: usize, n: usize) {
        self.low = self.low.min(left);
        self.seen += n;
        if self.seen < (0.5 * self.fs) as usize {
            return;
        }
        let t = self.target as f64;
        let off = (self.low as f64 - t).clamp(-2.0 * t, 2.0 * t);
        (self.low, self.seen) = (usize::MAX, 0);
        self.off += 0.5 * (off - self.off);
        if !self.following {
            // the input comes in whole periods of half the reserve, so the low point moves by
            // that much at once: it has to stay there for two seconds
            self.following = self.off.abs() > 0.45 * t;
            return;
        }
        // back in place within about 20 s, critically damped
        let limit = MAX_PULL * self.fs;
        self.sum = (self.sum + 0.5 * 0.0025 * self.off).clamp(-limit, limit);
        self.pull = (0.1 * self.off + self.sum).clamp(-limit, limit) / self.fs;
    }
}

#[inline]
fn smooth(x: f32) -> f32 {
    x * x * (3.0 - 2.0 * x)
}

/// Asks the output to fade out before its stream is closed.
#[derive(Default)]
pub(crate) struct Quit {
    pub ask: AtomicBool,
    pub done: AtomicBool,
}

/// Volume of the whole output as the engine starts and stops. The amp's bias, the filters and
/// the cabinet need a moment to settle: heard, that is a thump at about -45 dBFS in the
/// headphones each time the engine starts. Closing the stream in the middle of a note is a click.
pub(crate) struct Ramp {
    wait: usize,
    level: f32,
    up: f32,
    down: f32,
    quit: Arc<Quit>,
}

impl Ramp {
    pub fn new(fs: f32, quit: Arc<Quit>) -> Self {
        Ramp {
            wait: (0.1 * fs) as usize,
            level: 0.0,
            up: 1.0 / (0.03 * fs),
            down: 1.0 / (0.01 * fs),
            quit,
        }
    }

    pub fn apply(&mut self, l: &mut [f32], r: &mut [f32]) {
        let quit = self.quit.ask.load(Ordering::Relaxed);
        if self.level < 1.0 || quit {
            for (l, r) in l.iter_mut().zip(r) {
                if quit {
                    self.level = (self.level - self.down).max(0.0);
                } else if self.wait > 0 {
                    self.wait -= 1;
                } else {
                    self.level = (self.level + self.up).min(1.0);
                }
                let g = smooth(self.level);
                *l *= g;
                *r *= g;
            }
        }
        if quit && self.level <= 0.0 {
            self.quit.done.store(true, Ordering::Relaxed);
        }
    }
}

/// Rounds to 16 bits with triangular dither: a decaying note fades into a faint even hiss
/// (-93 dBFS) instead of breaking up into steps. Digital silence stays silent.
pub(crate) struct Dither(u32);

impl Dither {
    pub fn new() -> Self {
        Dither(0x9e37_79b9)
    }

    #[inline]
    fn rand(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32
    }

    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        if x == 0.0 {
            return 0.0;
        }
        let d = self.rand() - self.rand();
        (x * 32768.0 + d).round().clamp(-32768.0, 32767.0) / 32768.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48000.0;

    fn sine(i: f64) -> f32 {
        0.5 * (2.0 * PI * 440.0 * i / FS as f64).sin() as f32
    }

    /// `seconds` of a sine captured by a card running `ppm` fast, in periods of 128, played in
    /// blocks of 128. `stall`: blocks during which the capture delivers nothing / everything.
    fn play(seconds: usize, ppm: f64, stall: std::ops::Range<usize>) -> (Vec<f32>, Meters, Jitter) {
        let (mut tx, rx) = rtrb::RingBuffer::new(8192);
        let mut j = Jitter::new(rx, 256, true, FS);
        let m = Meters::default();
        let mut out = vec![0.0; seconds * 48000 / 128 * 128];
        let (mut due, mut sent) = (0.0f64, 0usize);
        for (b, o) in out.chunks_mut(128).enumerate() {
            due += 128.0 * (1.0 + ppm * 1e-6);
            while !stall.contains(&b) && due >= (sent + 128) as f64 {
                for _ in 0..128 {
                    // the note itself does not change: a fast card takes more samples of it
                    let _ = tx.push(sine(sent as f64 / (1.0 + ppm * 1e-6)));
                    sent += 1;
                }
            }
            j.read(o, &m);
        }
        (out, m, j)
    }

    /// Largest departure from a 440 Hz sine in the bend of the waveform: a click stands out,
    /// a slow change of phase does not.
    fn roughness(x: &[f32]) -> f32 {
        let c = 2.0 * (2.0 * std::f32::consts::PI * 440.0 / FS).cos();
        x.windows(3)
            .map(|w| (w[0] + w[2] - c * w[1]).abs())
            .fold(0.0, f32::max)
    }

    fn count(m: &Meters) -> (u32, u32) {
        let get = |a: &std::sync::atomic::AtomicU32| a.load(Ordering::Relaxed);
        (get(&m.ring_underruns), get(&m.ring_skips))
    }

    #[test]
    fn one_card_passes_bit_for_bit() {
        let (out, m, j) = play(120, 0.0, 0..0);
        assert_eq!(count(&m), (0, 0));
        assert!(!j.following);
        let from = out.iter().position(|x| *x != 0.0).unwrap();
        let late = (0..2000)
            .find(|d| (0..64).all(|i| out[48000 + i] == sine((48000 + i - d) as f64)))
            .expect("not the input");
        assert!(from < 2000);
        assert!((48000..out.len()).all(|i| out[i] == sine((i - late) as f64)));
    }

    #[test]
    fn two_cards_drift_without_a_gap() {
        // quartz is within 100 ppm; one to one, 100 ppm ran dry or skipped every minute or two
        for ppm in [-200.0, -50.0, 50.0, 200.0] {
            let (out, m, j) = play(600, ppm, 0..0);
            assert_eq!(count(&m), (0, 0), "{ppm} ppm");
            // whole periods make the reserve a coarse ruler: the speed wanders around the
            // right one, by far less than a cent
            assert!(j.following && (j.pull * 1e6 - ppm).abs() < 300.0, "{ppm}");
            let r = roughness(&out[4800..]);
            assert!(r < 2e-4, "{ppm} ppm: roughness {r}");
        }
    }

    #[test]
    fn the_resampler_is_clean_up_to_the_top_of_a_guitar_and_beyond() {
        let (_, rx) = rtrb::RingBuffer::new(8192);
        let mut j = Jitter::new(rx, 256, true, FS);
        j.following = true;
        j.pull = 1e-4;
        for f in [100.0, 5000.0, 15000.0] {
            let w = 2.0 * PI * f / FS as f64;
            for (k, x) in j.buf.iter_mut().enumerate() {
                *x = (w * k as f64).sin() as f32;
            }
            for i in 0..4000 {
                let pos = HALF as f64 + i as f64 * 1.0001;
                let e = (j.at(i, 0) as f64 - (w * pos).sin()).abs();
                assert!(e < 3e-4, "{f} Hz: error {e}");
            }
        }
    }

    #[test]
    fn gaps_and_skips_have_no_hard_edges() {
        let hard = 0.1; // half of a full step of this sine
        let (out, m, _) = play(4, 0.0, 700..720);
        assert_eq!(count(&m).0, 1);
        assert!(roughness(&out) < hard, "gap {}", roughness(&out));
        // the capture catches up at once
        assert!(count(&m).1 >= 1, "nothing skipped");
        assert!(out[out.len() - 4800..].iter().any(|x| x.abs() > 0.49));
    }

    #[test]
    fn a_pause_puts_the_reserve_right_at_once() {
        // a sound server that takes 1 % too much or too little for the first two seconds
        for ppm in [-10_000.0, 10_000.0] {
            let (mut tx, rx) = rtrb::RingBuffer::new(8192);
            let mut j = Jitter::new(rx, 256, true, FS);
            let m = Meters::default();
            let (mut due, mut sent) = (0.0f64, 0);
            let mut o = [0.0; 64];
            for b in 0..15_000 {
                due += 64.0 * (1.0 + if b < 1500 { ppm * 1e-6 } else { 0.0 });
                while due >= (sent + 128) as f64 {
                    for k in 0..128 {
                        let hum = 5e-4 * ((sent + k) as f32 * 0.0065).sin();
                        let _ = tx.push(hum);
                    }
                    sent += 128;
                }
                j.read(&mut o, &m);
                assert!(o.iter().all(|x| x.abs() < 6e-4));
            }
            assert_eq!(count(&m), (0, 0), "{ppm}");
            assert!(!j.following, "{ppm}");
            let left = j.ring.slots();
            assert!((100..700).contains(&left), "{ppm}: {left} left");
        }
    }

    #[test]
    fn starts_after_settling_and_fades_out_when_asked() {
        let quit = Arc::new(Quit::default());
        let mut ramp = Ramp::new(FS, quit.clone());
        let mut run = |n: usize| {
            let (mut l, mut r) = (vec![1.0f32; n], vec![1.0f32; n]);
            ramp.apply(&mut l, &mut r);
            assert_eq!(l, r);
            l
        };
        let up = run(9600);
        assert!(up[..4800].iter().all(|x| *x == 0.0));
        assert!(up.windows(2).all(|w| w[1] >= w[0] && w[1] - w[0] < 0.002));
        assert!(run(256).iter().all(|x| *x == 1.0));
        quit.ask.store(true, Ordering::Relaxed);
        let down = run(600);
        assert!(down.windows(2).all(|w| w[0] >= w[1] && w[0] - w[1] < 0.005));
        assert_eq!(*down.last().unwrap(), 0.0);
        assert!(quit.done.load(Ordering::Relaxed));
    }

    #[test]
    fn a_quiet_note_survives_16_bits() {
        // 0.4 of the smallest step: plain rounding leaves nothing of it
        let mut d = Dither::new();
        let (mut hit, mut n) = (0.0f64, 0);
        for i in 0..480_000 {
            let s = (2.0 * PI * 440.0 * i as f64 / FS as f64).sin();
            let y = d.tick((s * 0.4 / 32768.0) as f32) as f64 * 32768.0;
            assert_eq!(y, y.round());
            hit += y * s;
            n += 1;
        }
        let amp = 2.0 * hit / n as f64;
        assert!((amp - 0.4).abs() < 0.02, "{amp}");
        assert_eq!(d.tick(0.0), 0.0);
        assert!(d.tick(1.0) < 1.0 && d.tick(-1.0) >= -1.0);
    }
}
