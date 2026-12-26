//! Room ambience behind the cabinet: a few stereo early reflections of the guitar signal.
//! A modelled effect, not a measured room. Fixed memory, no feedback, no allocation while
//! processing; at amount 0 the signal passes through untouched.

use crate::filters::Smooth;

/// Reflection times in ms at size factor 1, and their gains; left and right differ for width.
const TAPS: [[f32; 6]; 2] = [
    [7.1, 11.9, 17.3, 23.9, 31.7, 41.3],
    [8.3, 13.1, 19.7, 26.9, 35.9, 44.9],
];
const GAINS: [f32; 6] = [0.5, 0.42, 0.36, -0.3, 0.25, -0.2];

/// Stretch of the reflection times for a size of 0..1.
fn stretch(size: f32) -> f32 {
    0.4 + 1.2 * size.clamp(0.0, 1.0)
}

pub struct Room {
    buf: Vec<f32>,
    pos: usize,
    mix: Smooth,
    size: Smooth,
    lp: [f32; 2],
    per_ms: f32,
    damp: f32,
}

impl Room {
    pub fn new(fs: f32, mix: f32, size: f32) -> Self {
        let longest = TAPS[1][5] * stretch(1.0) * 0.001 * fs;
        Self {
            buf: vec![0.0; (longest as usize + 2).next_power_of_two()],
            pos: 0,
            mix: Smooth::new(mix, 20.0, fs),
            size: Smooth::new(size, 100.0, fs),
            lp: [0.0; 2],
            per_ms: 0.001 * fs,
            // air and walls take the top off: one pole at about 4.5 kHz
            damp: 1.0 - (-std::f32::consts::TAU * 4500.0 / fs).exp(),
        }
    }

    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, mix: f32, size: f32) -> (f32, f32) {
        let mask = self.buf.len() - 1;
        self.pos = (self.pos + 1) & mask;
        let x = (l + r) * 0.5;
        self.buf[self.pos] = if x.is_finite() { x } else { 0.0 };
        let amount = self.mix.next(mix.clamp(0.0, 1.0));
        let size = self.size.next(size);
        if mix <= 0.0 && amount < 1e-4 {
            self.mix.v = 0.0;
            self.lp = [0.0; 2];
            return (l, r);
        }
        let k = stretch(size) * self.per_ms;
        let wet: [f32; 2] = std::array::from_fn(|side| {
            let mut sum = 0.0;
            for (ms, g) in TAPS[side].iter().zip(GAINS) {
                let d = ms * k;
                let (i, f) = (d as usize, d.fract());
                let a = self.buf[self.pos.wrapping_sub(i) & mask];
                let b = self.buf[self.pos.wrapping_sub(i + 1) & mask];
                sum += g * (a + (b - a) * f);
            }
            self.lp[side] += (sum - self.lp[side]) * self.damp;
            self.lp[side]
        });
        (l + amount * wet[0], r + amount * wet[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_is_untouched_and_on_is_stereo() {
        let mut room = Room::new(48000.0, 0.0, 0.4);
        for i in 0..100 {
            let x = (i as f32 * 0.3).sin();
            assert_eq!(room.tick(x, -x * 0.5, 0.0, 0.4), (x, -x * 0.5));
        }
        let mut room = Room::new(48000.0, 1.0, 0.4);
        let out: Vec<(f32, f32)> = (0..4800)
            .map(|i| {
                let x = if i == 0 { 1.0 } else { 0.0 };
                room.tick(x, x, 1.0, 0.4)
            })
            .collect();
        assert!(out[200..].iter().any(|(l, r)| l != r && l.abs() > 0.01));
        assert!(out[4000..].iter().all(|(l, r)| l.abs() + r.abs() < 1e-4));
    }
}
