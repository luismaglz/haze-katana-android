//! Pictures made here instead of shipped: the keyboard, sharp at any size, and the waves of the
//! Haze grille in the colour of each song.

use slint::{Rgb8Pixel, SharedPixelBuffer};

pub const LOW: u8 = 36;
pub const HIGH: u8 = 96;
const WHITES: f32 = 36.0;
/// Of the key's length.
const BLACK_LENGTH: f32 = 0.62;
const BLACK_WIDTH: f32 = 0.58;

pub type Rgb = [f32; 3];

pub fn is_black(key: u8) -> bool {
    matches!(key % 12, 1 | 3 | 6 | 8 | 10)
}

/// (left edge, width) as a part of the whole keyboard.
pub fn key_place(key: u8) -> (f32, f32) {
    let whites = |k: u8| (LOW..k).filter(|k| !is_black(*k)).count() as f32;
    let at = whites(key);
    if is_black(key) {
        // as on a real keyboard, the outer ones of each group lean outwards
        let lean = match key % 12 {
            1 | 6 => -0.09,
            3 | 10 => 0.09,
            _ => 0.0,
        };
        (
            (at - BLACK_WIDTH / 2.0 + lean) / WHITES,
            BLACK_WIDTH / WHITES,
        )
    } else {
        (at / WHITES, 1.0 / WHITES)
    }
}

/// The key under a point; `x` and `y` from 0 to 1.
pub fn key_at(x: f32, y: f32) -> Option<u8> {
    if !(0.0..1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
        return None;
    }
    let on = |k: &u8| {
        let (a, w) = key_place(*k);
        (a..a + w).contains(&x)
    };
    let black = (LOW..=HIGH).find(|k| is_black(*k) && y < BLACK_LENGTH && on(k));
    black.or_else(|| (LOW..=HIGH).find(|k| !is_black(*k) && on(k)))
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn times(a: Rgb, k: f32) -> Rgb {
    a.map(|v| v * k)
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn put(c: Rgb) -> Rgb8Pixel {
    let v = c.map(|v| v.clamp(0.0, 255.0) as u8);
    Rgb8Pixel::new(v[0], v[1], v[2])
}

/// Distance to a box with rounded lower corners, negative inside.
fn boxed(x: f32, y: f32, (x0, x1): (f32, f32), (y0, y1): (f32, f32), r: f32) -> f32 {
    let dx = (x0 - x).max(x - x1);
    let dy = (y0 - y).max(y - y1);
    let (cx, cy) = ((x0 + r - x).max(x - (x1 - r)), y - (y1 - r));
    if cx > 0.0 && cy > 0.0 {
        return cx.hypot(cy) - r;
    }
    dx.max(dy)
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct KeyLook {
    pub down: bool,
    /// colour and strength
    pub glow: Option<(Rgb, f32)>,
}

/// The keyboard's picture. Only the keys that changed are drawn again.
pub struct Keyboard {
    buf: SharedPixelBuffer<Rgb8Pixel>,
    scale: f32,
    looks: [KeyLook; 128],
}

impl Keyboard {
    pub fn new(width: u32, height: u32, scale: f32) -> Keyboard {
        let mut k = Keyboard {
            buf: SharedPixelBuffer::new(width.max(1), height.max(1)),
            scale,
            looks: [KeyLook::default(); 128],
        };
        k.paint(0, width.max(1));
        k
    }

    pub fn size(&self) -> (u32, u32) {
        (self.buf.width(), self.buf.height())
    }

    pub fn image(&self) -> slint::Image {
        slint::Image::from_rgb8(self.buf.clone())
    }

    /// Returns whether anything changed.
    pub fn show(&mut self, looks: &[KeyLook; 128]) -> bool {
        let w = self.buf.width() as f32;
        let one = w / WHITES;
        let changed: Vec<u8> = (LOW..=HIGH)
            .filter(|k| looks[*k as usize] != self.looks[*k as usize])
            .collect();
        self.looks = *looks;
        for k in &changed {
            let (x, kw) = key_place(*k);
            // shadows reach the neighbours
            let from = (x * w - one).max(0.0) as u32;
            let to = ((x + kw) * w + one).min(w).ceil() as u32;
            self.paint(from, to);
        }
        !changed.is_empty()
    }

    fn paint(&mut self, from: u32, to: u32) {
        let (w, h) = self.size();
        let one = w as f32 / WHITES;
        let whites: Vec<u8> = (LOW..=HIGH).filter(|k| !is_black(*k)).collect();
        let look = self.looks;
        let s = self.scale;
        let pixels = self.buf.make_mut_slice();
        for x in from..to.min(w) {
            let fx = x as f32 + 0.5;
            let i = ((fx / one) as usize).min(whites.len() - 1);
            let white = whites[i];
            // the black keys that can touch or shade this column
            let near: Vec<(u8, f32, f32)> = (white.saturating_sub(2)..=white + 2)
                .filter(|k| is_black(*k) && (LOW..=HIGH).contains(k))
                .map(|k| {
                    let (a, kw) = key_place(k);
                    (k, a * w as f32, (a + kw) * w as f32)
                })
                .collect();
            for y in 0..h {
                let fy = y as f32 + 0.5;
                let x0 = i as f32 * one;
                let mut c = white_key(fx - x0, fy, one, h as f32, s, look[white as usize]);
                for (k, a, b) in &near {
                    let l = look[*k as usize];
                    let len = h as f32 * BLACK_LENGTH;
                    // the shadow falls to the lower right; shorter when the key is down
                    let reach = if l.down { 0.35 } else { 1.0 };
                    let off = 5.0 * s * reach;
                    let d = boxed(fx, fy, (a + off, b + off), (-20.0, len + off), 3.0 * s);
                    c = times(c, 1.0 - 0.55 * smooth(7.0 * s * reach + 1.0, -5.0 * s, d));
                    let d = boxed(fx, fy, (*a, *b), (-20.0, len), 3.5 * s);
                    let cover = (0.5 - d).clamp(0.0, 1.0);
                    if cover > 0.0 {
                        c = mix(c, black_key(fx - a, fy, b - a, len, s, l), cover);
                    }
                }
                // the case above throws a shadow on the keys
                c = times(c, 0.35 + 0.65 * smooth(0.0, 16.0 * s, fy));
                pixels[(y * w + x) as usize] = put(c);
            }
        }
    }
}

fn white_key(x: f32, y: f32, w: f32, h: f32, s: f32, l: KeyLook) -> Rgb {
    let gap = 0.8 * s;
    let inside = (x - gap).min(w - gap - x);
    let front = h * if l.down { 0.035 } else { 0.085 };
    let edge = h - front;
    let v = y / edge;
    let mut c = mix([226.0, 219.0, 206.0], [250.0, 246.0, 238.0], v);
    // light from the upper left: one side bright, the other in shade
    c = mix(
        c,
        [255.0, 254.0, 250.0],
        0.8 * smooth(3.5 * s, 0.5 * s, x - gap),
    );
    c = times(c, 1.0 - 0.16 * smooth(5.0 * s, 0.0, w - gap - x));
    if l.down {
        // sunk between its neighbours
        c = times(
            c,
            0.93 - 0.3 * smooth(6.0 * s, 0.0, x) - 0.2 * smooth(5.0 * s, 0.0, w - x),
        );
    }
    if y > edge {
        // the front face
        let t = (y - edge) / front.max(1.0);
        c = mix([206.0, 197.0, 181.0], [128.0, 119.0, 104.0], t);
    } else {
        // the rounded edge catches the light
        c = mix(
            c,
            [255.0, 255.0, 252.0],
            0.9 * smooth(2.6 * s, 0.4 * s, edge - y),
        );
    }
    if let Some((g, k)) = l.glow {
        let reach = 0.42 + 0.58 * smooth(0.0, 1.0, v);
        let lit = [0, 1, 2].map(|i| c[i] * (0.12 + 0.88 * g[i] / 255.0) + g[i] * 0.06);
        c = mix(c, lit, k * reach);
    }
    mix([14.0, 12.0, 10.0], c, (inside + 0.5).clamp(0.0, 1.0))
}

fn black_key(x: f32, y: f32, w: f32, len: f32, s: f32, l: KeyLook) -> Rgb {
    let slope = len * if l.down { 0.07 } else { 0.13 };
    let side = w * 0.13;
    let top = len - slope;
    let v = y / top;
    // the top is a little hollow: brighter towards the player
    let mut c = mix([34.0, 33.0, 34.0], [62.0, 60.0, 60.0], v * v);
    let u = x / w;
    c = times(c, 1.12 - 0.35 * u);
    if x < side {
        c = mix([96.0, 93.0, 92.0], c, smooth(0.3 * side, side, x));
        c = times(c, 0.55 + 0.45 * smooth(0.0, 0.4 * side, x));
    } else if x > w - side {
        c = mix(c, [9.0, 8.0, 9.0], smooth(0.0, side * 0.6, x - (w - side)));
    }
    if y > top {
        let t = (y - top) / slope.max(1.0);
        c = mix([74.0, 72.0, 72.0], [16.0, 15.0, 16.0], t);
    } else {
        c = mix(
            c,
            [150.0, 146.0, 143.0],
            0.75 * smooth(2.4 * s, 0.3 * s, top - y),
        );
    }
    if let Some((g, k)) = l.glow {
        let lit = [0, 1, 2].map(|i| c[i] * 0.4 + g[i] * g[i] / 255.0 * (0.5 + 0.35 * v.min(1.0)));
        c = mix(c, lit, k);
    }
    c
}

fn hue(h: f32, light: f32) -> Rgb {
    let f = |n: f32| {
        let k = (n + h / 30.0) % 12.0;
        let a = 0.92 * light.min(1.0 - light);
        255.0 * (light - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0))
    };
    [f(0.0), f(8.0), f(4.0)]
}

/// Fine glowing lines over a dark ground, like the ones on the Haze grille. `dim` 0..=1.
pub fn waves(w: u32, h: u32, colour: f32, seed: u32, dim: f32) -> slint::Image {
    let mut buf = SharedPixelBuffer::<Rgb8Pixel>::new(w.max(1), h.max(1));
    let (wf, hf) = (w as f32, h as f32);
    let ground = |y: f32| {
        let t = y / hf;
        mix(
            times(hue(colour, 0.16), 0.55),
            times(hue(colour, 0.1), 0.35),
            t,
        )
    };
    let mut light = vec![[0f32; 3]; (w * h) as usize];
    let r = |i: u32| {
        let mut x = (seed * 97 + i).wrapping_mul(2_654_435_761);
        x ^= x >> 15;
        (x % 1000) as f32 / 1000.0
    };
    const LINES: u32 = 26;
    for i in 0..LINES {
        let t = i as f32 / (LINES - 1) as f32;
        let c = hue(
            (colour + 18.0 * (t - 0.4)).rem_euclid(360.0),
            0.5 + 0.16 * (1.0 - t),
        );
        for x in 0..w {
            let u = x as f32 / wf;
            // the bundle pinches and spreads along the way
            let spread = 0.1 + 0.34 * (0.5 + 0.5 * (u * (3.0 + 2.0 * r(1)) + 6.3 * r(2)).sin());
            let a = (u * (5.0 + 3.0 * r(3)) + 6.3 * r(4)).sin() * 0.16;
            let b = (u * (11.0 + 4.0 * r(5)) + 6.3 * r(6) + t * 1.6).sin() * 0.055;
            let y = hf * (0.58 + a + b + (t - 0.5) * spread);
            let fade = smooth(0.0, 0.25, u + 0.12) * (0.35 + 0.65 * smooth(0.0, 0.7, u));
            let k = fade * (0.9 - 0.55 * t);
            let reach = 9.0 * hf / 200.0 + 2.0;
            for py in ((y - reach).max(0.0) as u32)..((y + reach).clamp(0.0, hf) as u32) {
                let d = (py as f32 + 0.5 - y).abs();
                let core = (1.25 - d).clamp(0.0, 1.0);
                let halo = 0.13 * (1.0 - d / reach).max(0.0).powi(2);
                let p = &mut light[(py * w + x) as usize];
                for j in 0..3 {
                    p[j] += c[j] * k * (core * 0.8 + halo);
                }
            }
        }
    }
    let pixels = buf.make_mut_slice();
    for y in 0..h {
        let g = ground(y as f32);
        for x in 0..w {
            let i = (y * w + x) as usize;
            // soft shoulder instead of clipping where lines cross
            let l = light[i].map(|v| 255.0 * (1.0 - (-v / 210.0).exp()));
            pixels[i] = put([0, 1, 2].map(|j| (g[j] + l[j]) * dim));
        }
    }
    slint::Image::from_rgb8(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_found_where_it_is_drawn() {
        for k in LOW..=HIGH {
            let (x, w) = key_place(k);
            let y = if is_black(k) { 0.3 } else { 0.9 };
            assert_eq!(key_at(x + w / 2.0, y), Some(k));
        }
        assert_eq!(key_at(1.0, 0.5), None);
        assert_eq!(key_at(-0.1, 0.5), None);
        let (x, w) = key_place(HIGH);
        assert!((x + w - 1.0).abs() < 1e-5);
    }

    /// Drawing only the changed keys must give the same picture as drawing all of them.
    #[test]
    fn a_partial_repaint_leaves_no_traces() {
        let mut looks = [KeyLook::default(); 128];
        let mut k = Keyboard::new(1000, 150, 1.0);
        let clean = k.buf.clone();
        for key in [36, 61, 64, 96] {
            looks[key] = KeyLook {
                down: true,
                glow: Some(([255.0, 150.0, 60.0], 1.0)),
            };
        }
        assert!(k.show(&looks));
        assert!(k.buf.as_bytes() != clean.as_bytes());
        let mut whole = Keyboard::new(1000, 150, 1.0);
        whole.looks = looks;
        whole.paint(0, 1000);
        assert!(k.buf.as_bytes() == whole.buf.as_bytes());
        assert!(k.show(&[KeyLook::default(); 128]));
        assert!(k.buf.as_bytes() == clean.as_bytes());
        assert!(!k.show(&[KeyLook::default(); 128]));
    }
}
