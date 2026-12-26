//! The mixer behind a cabinet: both microphones, the room, the bus of those three, and the dry
//! guitar beside them, each with level, balance, polarity, mute and a meter.
//!
//! A preset without a desk plays its cabinet the way it always did: one response with both mics
//! folded into it. With one, the two mics are convolved apart (they share nothing but the amp)
//! and mixed here, so a fader needs no new response. The result is stereo and goes on as a
//! middle and a side.
//!
//! Everything is allocated in `new`; `tick` and `set` never allocate.

use crate::conv::Cabinet;
use crate::dual::DI_GAIN;
use crate::filters::{flush, DelayLine, Fade, Smooth};
use serde::{Deserialize, Serialize};

/// One channel of the desk.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Strip {
    /// dB; the bottom of the range is silence
    pub level: i32,
    /// -100 (left) ..= 100 (right)
    pub pan: i32,
    pub mute: bool,
    pub invert: bool,
}

impl Default for Strip {
    fn default() -> Self {
        Self::at(0)
    }
}

impl Strip {
    pub const LEVEL: (i32, i32) = (-60, 12);
    pub const PAN: (i32, i32) = (-100, 100);

    pub const fn at(level: i32) -> Self {
        Self {
            level,
            pan: 0,
            mute: false,
            invert: false,
        }
    }

    fn valid(&self) -> bool {
        (Self::LEVEL.0..=Self::LEVEL.1).contains(&self.level)
            && (Self::PAN.0..=Self::PAN.1).contains(&self.pan)
    }

    /// Gains left and right. Centred, both sides are at the level: panning turns one down.
    fn gains(&self, heard: bool) -> [f32; 2] {
        if !heard || self.mute || self.level <= Self::LEVEL.0 {
            return [0.0; 2];
        }
        let g = 10f32.powf(self.level as f32 / 20.0) * if self.invert { -1.0 } else { 1.0 };
        let p = self.pan as f32 * 0.01;
        [g * (1.0 - p).min(1.0), g * (1.0 + p).min(1.0)]
    }
}

/// The desk of one cabinet, as a preset stores it.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Desk {
    pub mic1: Strip,
    pub mic2: Strip,
    /// its balance is not used, it has a width
    pub room: Strip,
    /// both mics and the room together
    pub bus: Strip,
    /// the guitar as the amp gets it, past the amp and the bus
    pub di: Strip,
    /// index into [`ROOMS`]
    pub room_kind: i32,
    /// percent
    pub room_size: i32,
    /// percent: 0 mono, 100 as wide as the room is
    pub room_width: i32,
}

impl Default for Desk {
    fn default() -> Self {
        Self {
            mic1: Strip::at(0),
            mic2: Strip::at(0),
            room: Strip::at(Strip::LEVEL.0),
            bus: Strip::at(0),
            di: Strip::at(Strip::LEVEL.0),
            room_kind: 0,
            room_size: 40,
            room_width: 100,
        }
    }
}

/// Channels in the order of the desk; what [`Console::set`] calls `solo` counts from 1.
pub const CHANNELS: [&str; 5] = ["MIC 1", "MIC 2", "ROOM", "BUS", "DI"];

impl Desk {
    pub fn valid(&self) -> bool {
        self.strips().iter().all(Strip::valid)
            && (0..ROOMS.len() as i32).contains(&self.room_kind)
            && (0..=100).contains(&self.room_size)
            && (0..=100).contains(&self.room_width)
    }

    pub fn strips(&self) -> [Strip; 5] {
        [self.mic1, self.mic2, self.room, self.bus, self.di]
    }

    pub fn strip_mut(&mut self, i: usize) -> Option<&mut Strip> {
        match i {
            0 => Some(&mut self.mic1),
            1 => Some(&mut self.mic2),
            2 => Some(&mut self.room),
            3 => Some(&mut self.bus),
            4 => Some(&mut self.di),
            _ => None,
        }
    }

    /// Whether channel `i` is heard while `solo` (0: none) is on. The bus solo is everything but
    /// the DI; the bus itself always passes what a solo leaves in it.
    fn heard(i: usize, solo: u8) -> bool {
        match (i, solo) {
            (_, 0) | (3, 1..=4) | (0..=2, 4) => true,
            (i, s) => i + 1 == s as usize,
        }
    }
}

pub struct RoomKind {
    pub name: &'static str,
    pub about: &'static str,
    /// first reflections: spread of their times, and level
    first: (f32, f32),
    /// seconds to −60 dB at middle size
    decay: f32,
    /// level of the tail
    tail: f32,
    /// what the walls leave of the top, Hz
    top: f32,
}

const fn room(
    name: &'static str,
    about: &'static str,
    first: (f32, f32),
    decay: f32,
    tail: f32,
    top: f32,
) -> RoomKind {
    RoomKind {
        name,
        about,
        first,
        decay,
        tail,
        top,
    }
}

pub const ROOMS: [RoomKind; 16] = [
    room(
        "Studio A",
        "Wood floor, treated walls",
        (1.0, 1.0),
        0.45,
        0.35,
        5500.0,
    ),
    room(
        "Studio B",
        "Smaller and drier",
        (0.7, 1.0),
        0.28,
        0.25,
        4500.0,
    ),
    room(
        "Vocal Booth",
        "Close walls, no tail",
        (0.35, 1.1),
        0.12,
        0.15,
        3200.0,
    ),
    room(
        "Drum Room",
        "Live, bright, dense",
        (1.2, 1.0),
        0.8,
        0.6,
        7500.0,
    ),
    room(
        "Garage",
        "Hard concrete slap",
        (0.9, 1.3),
        0.6,
        0.45,
        8500.0,
    ),
    room(
        "Stone Chamber",
        "Long and glassy",
        (1.1, 0.7),
        1.7,
        0.8,
        7000.0,
    ),
    room(
        "Club",
        "Low stage, soft crowd",
        (1.5, 0.9),
        0.9,
        0.45,
        3800.0,
    ),
    room(
        "Concert Hall",
        "Far walls, slow bloom",
        (2.2, 0.6),
        2.3,
        0.75,
        5000.0,
    ),
    room("Warehouse", "Huge and empty", (2.6, 0.8), 3.0, 0.7, 6000.0),
    room(
        "Bedroom",
        "Bed, books, curtains",
        (0.45, 0.9),
        0.18,
        0.2,
        2600.0,
    ),
    room(
        "Tiled Bathroom",
        "Every wall answers",
        (0.5, 1.4),
        1.1,
        0.55,
        11000.0,
    ),
    room(
        "Stairwell",
        "Tall, fluttering, bright",
        (0.8, 1.2),
        1.9,
        0.7,
        9000.0,
    ),
    room(
        "Church",
        "Stone and patience",
        (2.4, 0.62),
        3.6,
        1.0,
        3400.0,
    ),
    room(
        "Parking Deck",
        "Low ceiling, no end",
        (1.8, 1.2),
        2.6,
        0.6,
        4200.0,
    ),
    room(
        "Control Room",
        "Dead behind the desk",
        (0.6, 0.6),
        0.14,
        0.12,
        6500.0,
    ),
    room("Barn", "Wood, hay, wind", (1.6, 1.0), 0.7, 0.3, 2900.0),
];

const FIRST: [[f32; 6]; 2] = [
    [5.3, 9.1, 13.7, 19.9, 27.1, 35.3],
    [6.1, 10.3, 15.1, 21.7, 29.3, 38.9],
];
const FIRST_GAIN: [f32; 6] = [0.5, 0.42, -0.36, 0.3, -0.25, 0.2];
/// Lengths of the tail's lines at middle size, ms.
const LINES: [f32; 8] = [19.1, 23.3, 27.7, 31.9, 36.1, 41.9, 46.7, 52.3];
const LONGEST: f32 = 2.6;

/// How much a size of 0..100 % stretches a room.
fn stretch(size: i32) -> f32 {
    0.55 + 0.9 * size as f32 * 0.01
}

/// Room microphones: first reflections and a tail out of eight lines that feed each other.
struct RoomMics {
    fs: f32,
    /// kind and size that play, and the ones asked for
    now: (i32, i32),
    next: (i32, i32),
    input: DelayLine,
    taps: [[usize; 6]; 2],
    lines: Vec<DelayLine>,
    len: [usize; 8],
    keep: [f32; 8],
    lp: [f32; 8],
    first_lp: [f32; 2],
    damp: f32,
    first: f32,
    tail: f32,
    /// down while the walls are moved
    duck: Fade,
}

impl RoomMics {
    fn new(fs: f32) -> Self {
        let ms = 0.001 * fs * stretch(100);
        let mut r = Self {
            fs,
            now: (0, 40),
            next: (0, 40),
            input: DelayLine::new((FIRST[1][5] * LONGEST * ms) as usize + 4),
            taps: [[0; 6]; 2],
            lines: LINES
                .map(|l| DelayLine::new((l * LONGEST.sqrt() * ms) as usize + 4))
                .into(),
            len: [1; 8],
            keep: [0.0; 8],
            lp: [0.0; 8],
            first_lp: [0.0; 2],
            damp: 0.0,
            first: 0.0,
            tail: 0.0,
            duck: Fade::new(fs, true),
        };
        r.build();
        r
    }

    fn build(&mut self) {
        let (kind, size) = self.now;
        let k = &ROOMS[kind as usize];
        let ms = 0.001 * self.fs * stretch(size);
        self.taps = FIRST.map(|side| side.map(|t| (t * k.first.0 * ms) as usize));
        let decay = k.decay * stretch(size) * self.fs;
        for (i, l) in LINES.iter().enumerate() {
            self.len[i] = ((l * k.first.0.sqrt() * ms) as usize).max(1);
            self.keep[i] = 10f32.powf(-3.0 * self.len[i] as f32 / decay);
        }
        self.damp = 1.0 - (-std::f32::consts::TAU * k.top / self.fs).exp();
        self.first = k.first.1;
        // a long tail adds up to more: keep the rooms about as loud as each other
        self.tail = k.tail * (0.5 / k.decay).sqrt().min(1.2);
    }

    fn clear(&mut self) {
        self.input.clear();
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.lp = [0.0; 8];
        self.first_lp = [0.0; 2];
    }

    #[inline]
    fn tick(&mut self, x: f32) -> [f32; 2] {
        let moving = self.now != self.next;
        let duck = self.duck.next(!moving);
        if moving && duck == 0.0 {
            self.now = self.next;
            self.build();
            self.clear();
        }
        self.input.push(if x.is_finite() { x } else { 0.0 });
        let first: [f32; 2] = std::array::from_fn(|side| {
            let taps = self.taps[side].iter().zip(FIRST_GAIN);
            let sum: f32 = taps.map(|(&t, g)| g * self.input.tap(t)).sum();
            let lp = &mut self.first_lp[side];
            *lp = flush(*lp + (sum - *lp) * self.damp);
            *lp * self.first
        });
        let feed = 0.5 * (first[0] + first[1]);
        let mut out = [0.0; 8];
        for i in 0..8 {
            let y = self.lines[i].tap(self.len[i] - 1);
            self.lp[i] = flush(self.lp[i] + (y - self.lp[i]) * self.damp);
            out[i] = self.lp[i] * self.keep[i];
        }
        let all = out.iter().sum::<f32>() * 0.25;
        for (i, line) in self.lines.iter_mut().enumerate() {
            // every other line gets the sound upside down: the tail starts without a thump
            let into = if i % 2 == 0 { feed } else { -feed };
            line.push(into + out[i] - all);
        }
        let l = out[0] + out[2] - out[4] + out[6];
        let r = out[1] - out[3] + out[5] + out[7];
        [
            duck * (first[0] + self.tail * l),
            duck * (first[1] + self.tail * r),
        ]
    }
}

/// Indices of [`Console::peaks`]: both mics, the room and the bus left and right, the DI.
pub const PEAKS: usize = 7;

/// The audio side of one desk.
pub(crate) struct Console {
    desk: Desk,
    solo: u8,
    want: bool,
    /// mic 2 is there
    second: bool,
    fade: Fade,
    pub(crate) b: Cabinet,
    room: RoomMics,
    di: DelayLine,
    /// left and right of every channel
    gains: [[Smooth; 2]; 5],
    width: Smooth,
    pub(crate) peaks: [f32; PEAKS],
}

impl Console {
    /// `b`: the cabinet as mic 2 hears it.
    pub(crate) fn new(fs: f32, b: Cabinet) -> Self {
        Self {
            desk: Desk::default(),
            solo: 0,
            want: false,
            second: false,
            fade: Fade::new(fs, false),
            b,
            room: RoomMics::new(fs),
            di: DelayLine::new(crate::dual::MAX_ALIGN),
            gains: [[Smooth::new(0.0, 15.0, fs); 2]; 5],
            width: Smooth::new(1.0, 20.0, fs),
            peaks: [0.0; PEAKS],
        }
    }

    /// `None`: the cabinet plays as it is, with whatever its response has folded in.
    pub(crate) fn set(&mut self, desk: Option<Desk>, second: bool, solo: u8) {
        self.want = desk.is_some_and(|d| d.valid());
        let Some(desk) = desk.filter(Desk::valid) else {
            return;
        };
        self.desk = desk;
        self.second = second;
        self.solo = solo;
        self.room.next = (desk.room_kind, desk.room_size);
        if self.fade.v == 0.0 {
            // what the lines hold is as old as the last time they played
            self.b.restart();
            self.room.now = self.room.next;
            self.room.build();
            self.room.clear();
            self.di.clear();
            let t = self.targets();
            for (g, t) in self.gains.iter_mut().zip(t) {
                g[0].v = t[0];
                g[1].v = t[1];
            }
            self.width.v = desk.room_width as f32 * 0.01;
        }
    }

    fn targets(&self) -> [[f32; 2]; 5] {
        let strips = self.desk.strips();
        std::array::from_fn(|i| {
            let there = i != 1 || self.second;
            // the room has no balance
            let strip = Strip {
                pan: if i == 2 { 0 } else { strips[i].pan },
                ..strips[i]
            };
            strip.gains(there && Desk::heard(i, self.solo))
        })
    }

    pub(crate) fn live(&self) -> bool {
        self.fade.live(self.want)
    }

    /// Once per buffer: which response of mic 2 belongs to the cabinet that plays.
    pub(crate) fn begin(&mut self, slot: usize) {
        if self.live() {
            self.b.select(slot, self.second);
        }
        self.peaks = [0.0; PEAKS];
    }

    /// The guitar in front of the amp.
    #[inline]
    pub(crate) fn dry(&mut self, x: f32) {
        if self.live() {
            self.di.push(x);
        }
    }

    /// `amp`: what the cabinet gets, `a`: what mic 1 hears of it, `late`: samples between the
    /// guitar in front of the amp and `a`. Returns the middle and the side.
    #[inline]
    pub(crate) fn tick(&mut self, amp: f32, a: f32, late: f32) -> (f32, f32) {
        if !self.live() {
            return (a, 0.0);
        }
        let f = self.fade.next(self.want);
        let b = self.b.tick(amp);
        let t = self.targets();
        let g: [[f32; 2]; 5] =
            std::array::from_fn(|i| std::array::from_fn(|s| self.gains[i][s].next(t[i][s])));
        let room = if t[2][0] != 0.0 || g[2][0].abs() > 1e-5 {
            let [l, r] = self.room.tick(a);
            let width = self.width.next(self.desk.room_width as f32 * 0.01);
            let (m, s) = (0.5 * (l + r), 0.5 * (l - r) * width);
            [m + s, m - s]
        } else {
            [0.0; 2]
        };
        let di = self.di.read(late) * DI_GAIN;
        let mut out = [0.0; 2];
        for s in 0..2 {
            let (one, two, far) = (a * g[0][s], b * g[1][s], room[s] * g[2][s]);
            let bus = (one + two + far) * g[3][s];
            let dry = di * g[4][s];
            out[s] = bus + dry;
            for (p, v) in [(0, one), (1, two), (2 + s, far), (4 + s, bus), (6, dry)] {
                self.peaks[p] = self.peaks[p].max(v.abs());
            }
        }
        let (mid, side) = (0.5 * (out[0] + out[1]), 0.5 * (out[0] - out[1]));
        (a + f * (mid - a), f * side)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conv::{builtin_cab, IrSpectrum, B};

    const FS: f32 = 48000.0;

    fn console() -> Console {
        let ir = Box::new(IrSpectrum::new(&builtin_cab(2, FS), "B"));
        Console::new(FS, Cabinet::single(FS, ir))
    }

    /// Plays noise through both mics; returns left and right.
    fn play(c: &mut Console, n: usize) -> (Vec<f32>, Vec<f32>) {
        let mut a = Cabinet::single(FS, Box::new(IrSpectrum::new(&builtin_cab(2, FS), "A")));
        let mut seed = 1u32;
        let (mut l, mut r) = (Vec::new(), Vec::new());
        for i in 0..n {
            if i % 128 == 0 {
                c.begin(0);
            }
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let x = (seed >> 16) as f32 / 65536.0 - 0.5;
            c.dry(x);
            let y = a.tick(x);
            let (m, s) = c.tick(x, y, B as f32);
            l.push(m + s);
            r.push(m - s);
        }
        (l, r)
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn a_desk_at_rest_is_mic_1_alone() {
        let mut plain = console();
        let (a, _) = play(&mut plain, 9600);
        let mut c = console();
        c.set(Some(Desk::default()), false, 0);
        let (l, r) = play(&mut c, 9600);
        for i in 2000..9600 {
            assert!((l[i] - a[i]).abs() < 1e-5 && (r[i] - a[i]).abs() < 1e-5);
        }
    }

    #[test]
    fn two_equal_mics_cancel_when_one_is_flipped() {
        let mut desk = Desk::default();
        desk.mic2.invert = true;
        let mut c = console();
        c.set(Some(desk), true, 0);
        let (l, _) = play(&mut c, 9600);
        assert!(rms(&l[4800..]) < 1e-4, "{}", rms(&l[4800..]));
        // soloed, each of them is there again
        for solo in [1, 2] {
            c.set(Some(desk), true, solo);
            assert!(rms(&play(&mut c, 9600).0[4800..]) > 0.05);
        }
    }

    #[test]
    fn panning_moves_a_mic_and_mute_silences_it() {
        let mut desk = Desk::default();
        desk.mic1.pan = -100;
        let mut c = console();
        c.set(Some(desk), false, 0);
        let (l, r) = play(&mut c, 9600);
        assert!(rms(&l[4800..]) > 0.05 && rms(&r[4800..]) < 1e-4);
        desk.mic1.mute = true;
        c.set(Some(desk), false, 0);
        assert!(rms(&play(&mut c, 9600).0[7200..]) < 1e-4);
    }

    #[test]
    fn every_room_rings_out_and_sits_near_the_others_in_level() {
        for (kind, k) in ROOMS.iter().enumerate() {
            for size in [0, 100] {
                let mut room = RoomMics::new(FS);
                room.next = (kind as i32, size);
                room.now = room.next;
                room.build();
                let mut seed = 7u32;
                let mut out = Vec::new();
                for i in 0..(FS as usize * 9) {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    let x = if i < 48000 {
                        (seed >> 16) as f32 / 65536.0 - 0.5
                    } else {
                        0.0
                    };
                    let [l, r] = room.tick(x);
                    assert!(l.is_finite() && r.is_finite());
                    out.push(l);
                }
                let loud = rms(&out[24000..48000]);
                assert!((0.08..0.6).contains(&loud), "{} {size}: {loud}", k.name);
                assert!(rms(&out[out.len() - 4800..]) < 1e-4, "{} rings on", k.name);
            }
        }
    }

    #[test]
    fn the_room_is_stereo_until_its_width_is_closed() {
        let mut desk = Desk::default();
        desk.room.level = 0;
        desk.mic1.mute = true;
        for (width, wide) in [(100, true), (0, false)] {
            desk.room_width = width;
            let mut c = console();
            c.set(Some(desk), false, 0);
            let (l, r) = play(&mut c, 9600);
            let diff: Vec<f32> = l.iter().zip(&r).map(|(a, b)| a - b).collect();
            assert_eq!(rms(&diff[4800..]) > 0.01, wide);
        }
    }

    #[test]
    fn a_stored_desk_needs_only_what_differs() {
        let d: Desk = serde_json::from_str(r#"{"mic1":{"pan":-40}}"#).unwrap();
        assert_eq!(d.mic1.pan, -40);
        assert_eq!(d.di, Desk::default().di);
        assert!(d.valid());
        assert!(!Desk { room_kind: 99, ..d }.valid());
    }
}
