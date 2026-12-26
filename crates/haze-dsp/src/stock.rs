//! The gear of the cabinet page that comes with the engine: cabinets, speakers, microphones.
//!
//! All of it is modelled from general shapes (box, cone size, breakup peaks, typical microphone
//! responses). None of it is a measurement of a particular product, and the names say what a
//! thing is like, not what it is a copy of.
//!
//! A stock cabinet plays wherever an impulse response file does: it has a name that no file has
//! (`haze:4x12 British 25.wav`), and [`crate::conv::load_wav`] designs it instead of reading it.

use crate::filters::Biquad;
use std::path::Path;

/// One correction: kind, Hz, Q (peaks only), dB.
#[derive(Clone, Copy)]
pub(crate) enum Tint {
    Low(f32, f32),
    Peak(f32, f32, f32),
    High(f32, f32),
}

impl Tint {
    pub(crate) fn filter(self, fs: f32) -> Biquad {
        let mut f = Biquad::new();
        match self {
            Tint::Low(hz, db) => f.low_shelf(hz, db, fs),
            Tint::Peak(hz, q, db) => f.peak(hz, q, db, fs),
            Tint::High(hz, db) => f.high_shelf(hz, db, fs),
        }
        f
    }
}

use Tint::{High, Low, Peak};

pub struct MicModel {
    pub name: &'static str,
    /// one line for the browser
    pub about: &'static str,
    /// strength of the proximity effect next to the usual dynamic mic
    pub(crate) proximity: f32,
    pub(crate) tint: &'static [Tint],
}

/// Microphones; 0 leaves the response as it was recorded.
pub const MICS: [MicModel; 24] = [
    MicModel {
        name: "As recorded",
        about: "The microphone of the impulse response itself",
        proximity: 1.0,
        tint: &[],
    },
    MicModel {
        name: "Dynamic Stage",
        about: "Mid forward, a peak near 5 kHz",
        proximity: 1.0,
        tint: &[Low(150.0, -1.5), Peak(5200.0, 1.1, 4.0), High(9000.0, -2.5)],
    },
    MicModel {
        name: "Dynamic Broadcast",
        about: "Full lows, smooth presence",
        proximity: 0.7,
        tint: &[
            Low(120.0, 2.0),
            Peak(400.0, 0.8, -1.5),
            Peak(4000.0, 0.8, 2.0),
            High(9000.0, -1.0),
        ],
    },
    MicModel {
        name: "Dynamic Flat Front",
        about: "Hangs over the cabinet, nasal and cutting",
        proximity: 0.8,
        tint: &[
            Low(180.0, -2.5),
            Peak(1200.0, 0.9, 1.5),
            Peak(3600.0, 1.2, 4.5),
            High(8000.0, -3.0),
        ],
    },
    MicModel {
        name: "Dynamic Hyper",
        about: "Even and polite, a tight pickup",
        proximity: 1.1,
        tint: &[
            Low(100.0, 1.0),
            Peak(2500.0, 0.7, -1.0),
            Peak(6500.0, 1.0, 2.0),
        ],
    },
    MicModel {
        name: "Dynamic Kick",
        about: "Bass cabinets: big lows, scooped mids",
        proximity: 1.2,
        tint: &[
            Low(90.0, 5.0),
            Peak(450.0, 0.7, -5.0),
            Peak(4200.0, 1.0, 4.0),
            High(9000.0, -6.0),
        ],
    },
    MicModel {
        name: "Condenser Large",
        about: "Open top, full body",
        proximity: 1.1,
        tint: &[Low(110.0, 1.5), Peak(3000.0, 0.7, -1.0), High(7000.0, 3.5)],
    },
    MicModel {
        name: "Condenser Tube",
        about: "Warm low mids, silky top",
        proximity: 1.2,
        tint: &[
            Peak(220.0, 0.7, 2.0),
            Peak(2800.0, 0.8, -1.5),
            High(6500.0, 2.0),
        ],
    },
    MicModel {
        name: "Condenser Bright",
        about: "Two humps at the top, crisp attack",
        proximity: 0.9,
        tint: &[Low(120.0, -0.5), Peak(4200.0, 1.0, 2.0), High(8000.0, 5.0)],
    },
    MicModel {
        name: "Condenser Small",
        about: "Fast and level, lean lows",
        proximity: 0.8,
        tint: &[Low(140.0, -2.0), High(9000.0, 2.5)],
    },
    MicModel {
        name: "Ribbon Classic",
        about: "Dark and round, tames fizz",
        proximity: 1.6,
        tint: &[Low(130.0, 2.5), Peak(1600.0, 0.6, 1.0), High(4000.0, -5.0)],
    },
    MicModel {
        name: "Ribbon Velvet",
        about: "A ribbon with more air",
        proximity: 1.4,
        tint: &[Low(150.0, 1.5), Peak(3000.0, 0.7, -1.0), High(5500.0, -2.5)],
    },
    MicModel {
        name: "Measurement",
        about: "Flat, no proximity effect",
        proximity: 0.0,
        tint: &[Peak(5000.0, 0.8, -1.0), High(8000.0, 1.0)],
    },
    MicModel {
        name: "Dynamic Snare",
        about: "A stage mic without its ball: closer, harder",
        proximity: 1.15,
        tint: &[
            Low(130.0, 1.0),
            Peak(800.0, 0.8, -1.0),
            Peak(4600.0, 0.9, 3.5),
            High(10000.0, 1.0),
        ],
    },
    MicModel {
        name: "Dynamic German",
        about: "Fat and fast, a lift at 2 kHz",
        proximity: 0.9,
        tint: &[
            Low(110.0, 3.0),
            Peak(600.0, 0.7, -2.0),
            Peak(2200.0, 0.9, 2.5),
            High(10000.0, -4.0),
        ],
    },
    MicModel {
        name: "Dynamic Bell",
        about: "A bump at every end, from the fifties",
        proximity: 0.9,
        tint: &[
            Low(180.0, -4.0),
            Peak(1000.0, 0.6, 2.5),
            Peak(2800.0, 1.4, -2.0),
            Peak(6000.0, 1.2, 3.0),
            High(9000.0, -6.0),
        ],
    },
    MicModel {
        name: "Condenser Vintage",
        about: "Forward mids, the sixties in a tube",
        proximity: 1.15,
        tint: &[
            Low(100.0, 1.0),
            Peak(1200.0, 0.6, 2.5),
            Peak(5000.0, 0.8, 2.0),
            High(11000.0, -2.0),
        ],
    },
    MicModel {
        name: "Condenser Multi",
        about: "Smooth and quiet, a wide dip at 1 kHz",
        proximity: 1.0,
        tint: &[Peak(1000.0, 0.5, -2.0), Peak(11000.0, 0.8, 3.0)],
    },
    MicModel {
        name: "Condenser FET",
        about: "Punchy lows, hard front",
        proximity: 1.05,
        tint: &[
            Low(85.0, 3.0),
            Peak(350.0, 0.9, -2.5),
            Peak(3200.0, 1.0, 3.0),
            High(8000.0, 1.0),
        ],
    },
    MicModel {
        name: "Condenser Pencil Dark",
        about: "Small and warm",
        proximity: 0.9,
        tint: &[
            Low(160.0, 3.0),
            Peak(1200.0, 0.7, -2.0),
            Peak(7500.0, 0.9, -3.0),
        ],
    },
    MicModel {
        name: "Ribbon Active",
        about: "A modern ribbon, tight and even",
        proximity: 1.3,
        tint: &[
            Low(110.0, 3.5),
            Peak(300.0, 0.8, -1.0),
            Peak(3500.0, 0.7, 1.0),
            High(7000.0, -3.5),
        ],
    },
    MicModel {
        name: "Ribbon Broadcast",
        about: "Huge, slow, buttery",
        proximity: 1.9,
        tint: &[Low(160.0, 4.5), Peak(900.0, 0.6, -1.0), High(3000.0, -7.0)],
    },
    MicModel {
        name: "Crystal Harp",
        about: "Lo-fi on purpose",
        proximity: 0.5,
        tint: &[
            Low(350.0, -10.0),
            Peak(1700.0, 0.8, 6.0),
            High(4000.0, -12.0),
        ],
    },
    MicModel {
        name: "Boundary Plate",
        about: "Lies on the floor, hears the room",
        proximity: 0.0,
        tint: &[
            Low(90.0, 2.0),
            Peak(700.0, 1.0, 2.0),
            Peak(1600.0, 1.4, -3.0),
            High(6000.0, 3.0),
        ],
    },
];

pub struct Speaker {
    pub name: &'static str,
    pub about: &'static str,
    pub(crate) tint: &'static [Tint],
}

/// Speakers; 0 leaves the one of the cabinet. The others colour what is there.
pub const SPEAKERS: [Speaker; 39] = [
    Speaker {
        name: "Original",
        about: "The speaker of the cabinet itself",
        tint: &[],
    },
    Speaker {
        name: "British 25",
        about: "Woody mids, early breakup",
        tint: &[
            Low(110.0, -1.0),
            Peak(1300.0, 0.8, 1.5),
            Peak(2600.0, 1.4, 2.0),
            High(4800.0, -2.0),
        ],
    },
    Speaker {
        name: "British 30",
        about: "Thicker low mids, darker",
        tint: &[
            Peak(350.0, 0.8, 2.0),
            Peak(2200.0, 1.2, 1.5),
            High(4200.0, -3.0),
        ],
    },
    Speaker {
        name: "British 65",
        about: "Flat and full for its age",
        tint: &[Low(120.0, 1.5), Peak(2800.0, 1.0, -1.0), High(5000.0, 1.0)],
    },
    Speaker {
        name: "British 75",
        about: "Scooped, sizzling top",
        tint: &[
            Low(110.0, 2.0),
            Peak(700.0, 0.7, -2.5),
            Peak(4000.0, 1.3, 3.0),
        ],
    },
    Speaker {
        name: "Vintage 60",
        about: "Upper mid bark that cuts a mix",
        tint: &[
            Peak(450.0, 0.9, -1.0),
            Peak(2300.0, 1.2, 3.5),
            Peak(4400.0, 1.6, 1.5),
        ],
    },
    Speaker {
        name: "Modern 100",
        about: "Tight lows, controlled top",
        tint: &[
            Low(90.0, 2.0),
            Peak(250.0, 1.0, -1.5),
            Peak(3200.0, 1.2, 1.5),
            High(5200.0, -1.5),
        ],
    },
    Speaker {
        name: "Alnico Blue",
        about: "Sweet chime near 3 kHz",
        tint: &[
            Low(120.0, -1.5),
            Peak(900.0, 0.8, 1.0),
            Peak(3100.0, 1.3, 3.0),
        ],
    },
    Speaker {
        name: "American Ceramic",
        about: "Glassy, wide and clean",
        tint: &[Low(100.0, 1.0), Peak(600.0, 0.7, -2.0), High(3800.0, 2.0)],
    },
    Speaker {
        name: "American Alnico",
        about: "Soft attack, rounded top",
        tint: &[
            Peak(300.0, 0.7, 1.5),
            Peak(2500.0, 0.8, -1.0),
            High(4500.0, -1.5),
        ],
    },
    Speaker {
        name: "Bass 10",
        about: "Growl without the guitar peak",
        tint: &[
            Low(80.0, 5.0),
            Peak(800.0, 0.8, 2.0),
            Peak(2800.0, 1.0, -3.0),
            High(4500.0, -4.0),
        ],
    },
    Speaker {
        name: "British 20",
        about: "Soft, papery, breaks up at once",
        tint: &[
            Low(120.0, -2.0),
            Peak(1050.0, 0.8, 2.5),
            Peak(2900.0, 1.2, 1.5),
            High(4500.0, -3.5),
        ],
    },
    Speaker {
        name: "British 25 Heavy",
        about: "A long cone voice, more low end",
        tint: &[
            Low(100.0, 1.5),
            Peak(1250.0, 0.8, 1.0),
            Peak(2400.0, 1.3, 2.5),
            High(4600.0, -3.0),
        ],
    },
    Speaker {
        name: "British 50",
        about: "Coarse upper mids, loud",
        tint: &[
            Low(140.0, -2.0),
            Peak(550.0, 0.8, 2.5),
            Peak(1600.0, 1.2, -2.0),
            Peak(3400.0, 1.1, 4.5),
        ],
    },
    Speaker {
        name: "British 80",
        about: "Flat lows, wiry edge",
        tint: &[
            Low(90.0, 1.0),
            Peak(900.0, 0.8, -2.0),
            Peak(3600.0, 1.5, 4.0),
            High(6000.0, -1.0),
        ],
    },
    Speaker {
        name: "British 100",
        about: "Stiff, stays clean",
        tint: &[
            Low(85.0, 1.0),
            Peak(1700.0, 0.7, -1.5),
            Peak(3800.0, 1.1, 2.0),
        ],
    },
    Speaker {
        name: "Alnico 50",
        about: "Sweet chime with weight and patience",
        tint: &[
            Low(100.0, 1.0),
            Peak(800.0, 0.7, 1.5),
            Peak(2700.0, 1.0, 2.0),
            High(5000.0, -1.0),
        ],
    },
    Speaker {
        name: "Alnico 35",
        about: "Round, no spikes",
        tint: &[
            Peak(250.0, 0.7, 1.5),
            Peak(1500.0, 0.7, 1.0),
            Peak(3300.0, 1.0, -2.0),
            High(4800.0, -2.5),
        ],
    },
    Speaker {
        name: "Alnico 90",
        about: "Hi-fi alnico, tight",
        tint: &[
            Low(95.0, 1.5),
            Peak(450.0, 0.8, -1.0),
            Peak(2100.0, 1.0, 1.5),
            Peak(5000.0, 1.2, 1.5),
        ],
    },
    Speaker {
        name: "American Sparkle",
        about: "Sparkle and rattle",
        tint: &[
            Low(130.0, -3.0),
            Peak(1900.0, 0.9, 2.0),
            Peak(4500.0, 1.1, 4.0),
        ],
    },
    Speaker {
        name: "American 12 Heavy",
        about: "Big magnet, solid lows",
        tint: &[
            Low(80.0, 3.0),
            Peak(400.0, 0.8, -2.5),
            Peak(2600.0, 0.9, 2.0),
            High(5200.0, -0.5),
        ],
    },
    Speaker {
        name: "American Steel",
        about: "Aluminium cap, glass top",
        tint: &[
            Low(85.0, 2.0),
            Peak(1000.0, 0.6, -3.0),
            Peak(3500.0, 0.9, 2.5),
            High(5000.0, 4.0),
        ],
    },
    Speaker {
        name: "American 10",
        about: "Quick, with a snap",
        tint: &[
            Low(140.0, -2.5),
            Peak(1100.0, 0.9, 1.0),
            Peak(2900.0, 1.2, 3.5),
            High(5500.0, 1.5),
        ],
    },
    Speaker {
        name: "American 15",
        about: "Wide and calm",
        tint: &[
            Low(75.0, 3.5),
            Peak(1300.0, 0.8, 1.0),
            Peak(3200.0, 0.9, -2.0),
            High(4200.0, -2.0),
        ],
    },
    Speaker {
        name: "Vintage 60 Worn",
        about: "Bark, broken in",
        tint: &[
            Low(130.0, 1.5),
            Peak(700.0, 0.8, -2.0),
            Peak(1700.0, 1.0, 3.0),
            High(3800.0, -4.5),
        ],
    },
    Speaker {
        name: "Smooth 65",
        about: "Swallows harshness",
        tint: &[
            Low(110.0, 2.0),
            Peak(1100.0, 0.7, 2.0),
            Peak(4200.0, 0.8, -5.0),
        ],
    },
    Speaker {
        name: "Vocal 50",
        about: "Vocal mids, polite top",
        tint: &[
            Peak(650.0, 0.9, 3.0),
            Peak(1500.0, 1.2, 1.5),
            Peak(2600.0, 1.3, -1.5),
            High(3900.0, -2.5),
        ],
    },
    Speaker {
        name: "Husky 50",
        about: "Husky, tall lows",
        tint: &[
            Low(95.0, 2.5),
            Peak(550.0, 0.9, -1.5),
            Peak(2500.0, 1.2, 2.5),
            Peak(4800.0, 1.4, -2.0),
        ],
    },
    Speaker {
        name: "Loud Clean 150",
        about: "Loud, clean, enormous",
        tint: &[
            Low(85.0, 5.0),
            Peak(1000.0, 0.6, -2.5),
            Peak(2200.0, 1.2, 2.0),
            High(5000.0, -1.0),
        ],
    },
    Speaker {
        name: "Modern 60 Tight",
        about: "Dry and percussive",
        tint: &[
            Low(110.0, -1.0),
            Peak(280.0, 1.1, -3.0),
            Peak(2700.0, 1.3, 3.0),
            High(6000.0, -2.0),
        ],
    },
    Speaker {
        name: "Modern 120",
        about: "For low tunings: nothing flaps",
        tint: &[
            Low(70.0, 2.0),
            Peak(220.0, 1.0, -2.5),
            Peak(1200.0, 0.8, 1.5),
            Peak(3900.0, 1.3, 2.5),
            High(6500.0, -3.0),
        ],
    },
    Speaker {
        name: "Neodymium Light",
        about: "Fast, thin, detailed",
        tint: &[
            Low(120.0, -1.5),
            Peak(420.0, 0.8, -1.5),
            Peak(3000.0, 0.8, 1.5),
            High(5500.0, 2.5),
        ],
    },
    Speaker {
        name: "Hemp Cone",
        about: "Smoky, no fizz",
        tint: &[
            Peak(420.0, 0.7, 2.0),
            Peak(2800.0, 0.9, -2.0),
            High(3600.0, -4.5),
        ],
    },
    Speaker {
        name: "Scooped Metal",
        about: "Two peaks and a hole",
        tint: &[
            Low(95.0, 3.5),
            Peak(850.0, 0.6, -5.0),
            Peak(3300.0, 1.3, 3.5),
            High(5500.0, 1.0),
        ],
    },
    Speaker {
        name: "Radio 6",
        about: "All honk",
        tint: &[Low(300.0, -9.0), Peak(1500.0, 0.9, 6.0), High(3500.0, -8.0)],
    },
    Speaker {
        name: "Full Range",
        about: "Nothing of its own, long top",
        tint: &[Peak(2500.0, 0.7, -3.0), High(4500.0, 6.0)],
    },
    Speaker {
        name: "Bass 12",
        about: "Warm notes, some string",
        tint: &[
            Low(75.0, 4.0),
            Peak(500.0, 0.9, 1.5),
            Peak(2000.0, 1.0, -2.0),
            High(4200.0, -3.0),
        ],
    },
    Speaker {
        name: "Bass 15",
        about: "Low, wide, sleepy",
        tint: &[
            Low(65.0, 6.0),
            Peak(350.0, 0.8, 1.0),
            Peak(1500.0, 0.8, -2.5),
            High(3000.0, -6.0),
        ],
    },
    Speaker {
        name: "Bass Horn",
        about: "Deep and clicky",
        tint: &[
            Low(75.0, 6.0),
            Peak(500.0, 0.6, -4.5),
            Peak(1600.0, 0.9, -2.0),
            Peak(4500.0, 1.0, 5.0),
        ],
    },
];

/// How many speakers a mic can stand at, whatever the cabinet has.
pub const CONES_COUNT: usize = CONES.len();
/// Two speakers off one line are never the same: what the one a mic stands at adds.
pub(crate) const CONES: [&[Tint]; 4] = [
    &[],
    &[
        Peak(720.0, 1.4, 0.8),
        Peak(1900.0, 1.8, -1.2),
        Peak(3400.0, 2.0, 1.5),
    ],
    &[
        Peak(560.0, 1.4, -0.9),
        Peak(2400.0, 1.8, 1.3),
        Peak(4100.0, 2.0, -1.6),
    ],
    &[
        Peak(900.0, 1.4, 0.7),
        Peak(1500.0, 1.8, 1.0),
        Peak(2900.0, 2.0, -1.8),
    ],
];

pub struct StockCab {
    pub name: &'static str,
    pub about: &'static str,
    /// where the lows begin (−3 dB) and how high the box resonance stands above it, dB
    low: (f32, f32),
    /// a closed box falls off at 12 dB per octave below that, an open one at 18
    open: bool,
    /// where the top ends (−6 dB) and how fast, dB per octave
    top: (f32, f32),
    /// (Hz, width in octaves, dB)
    bumps: &'static [(f32, f32, f32)],
}

const fn cab(
    name: &'static str,
    about: &'static str,
    low: (f32, f32),
    open: bool,
    top: (f32, f32),
    bumps: &'static [(f32, f32, f32)],
) -> StockCab {
    StockCab {
        name,
        about,
        low,
        open,
        top,
        bumps,
    }
}

pub const CABINETS: [StockCab; 121] = [
    cab(
        "1x6 Lo-Fi",
        "A radio on a kitchen shelf",
        (230.0, 3.0),
        true,
        (3400.0, 24.0),
        &[(1100.0, 0.7, 5.0), (2100.0, 0.4, 3.0)],
    ),
    cab(
        "1x6 Travel",
        "A paperback with a strap",
        (260.0, 4.0),
        false,
        (3900.0, 22.0),
        &[(1400.0, 0.6, 6.0), (3000.0, 0.35, 2.5)],
    ),
    cab(
        "1x8 Practice",
        "A small combo: all mids",
        (150.0, 2.0),
        true,
        (4200.0, 26.0),
        &[(900.0, 0.8, 4.0), (2400.0, 0.5, 4.0)],
    ),
    cab(
        "1x8 Tweed",
        "Student combo, honk and hair",
        (165.0, 2.5),
        true,
        (3900.0, 24.0),
        &[(650.0, 0.8, 3.0), (1700.0, 0.5, 4.5)],
    ),
    cab(
        "1x8 Field Radio",
        "Tin box, telephone mids",
        (300.0, 1.0),
        false,
        (3000.0, 30.0),
        &[(1500.0, 0.45, 8.0), (700.0, 0.4, -3.0)],
    ),
    cab(
        "1x10 Tweed",
        "Raw and barky",
        (120.0, 2.0),
        true,
        (4600.0, 28.0),
        &[(500.0, 0.9, 2.0), (2200.0, 0.6, 4.0), (3400.0, 0.3, 2.0)],
    ),
    cab(
        "1x10 Black Panel",
        "Small room, big sparkle",
        (112.0, 2.0),
        true,
        (5200.0, 27.0),
        &[(600.0, 0.8, -2.5), (2600.0, 0.5, 4.5), (4300.0, 0.3, 2.0)],
    ),
    cab(
        "1x10 Closed Practice",
        "Tight little box",
        (125.0, 4.0),
        false,
        (4400.0, 32.0),
        &[(380.0, 0.6, -2.0), (1500.0, 0.5, 3.0), (2900.0, 0.35, 3.5)],
    ),
    cab(
        "1x10 Lunchbox",
        "Upper mids in a tin",
        (135.0, 3.0),
        false,
        (4900.0, 30.0),
        &[(800.0, 0.6, 2.0), (2100.0, 0.4, 5.5), (3900.0, 0.25, 2.5)],
    ),
    cab(
        "1x10 Delta",
        "Saggy cone, torn edge",
        (104.0, 1.0),
        true,
        (3600.0, 20.0),
        &[(330.0, 0.8, 2.5), (1150.0, 0.5, 4.0), (2700.0, 0.35, 3.0)],
    ),
    cab(
        "1x12 Tweed",
        "Warm, breaks up early",
        (96.0, 2.0),
        true,
        (4400.0, 27.0),
        &[(420.0, 0.8, 2.0), (1700.0, 0.6, 2.5), (2900.0, 0.4, 2.5)],
    ),
    cab(
        "1x12 Black Panel",
        "Open and scooped",
        (88.0, 2.0),
        true,
        (5000.0, 30.0),
        &[(550.0, 0.9, -3.5), (2700.0, 0.6, 4.0), (4000.0, 0.3, 2.0)],
    ),
    cab(
        "1x12 British Combo",
        "Throaty, upper mids up front",
        (98.0, 2.5),
        true,
        (4800.0, 31.0),
        &[(520.0, 0.6, -1.0), (1500.0, 0.6, 2.5), (2700.0, 0.4, 4.0)],
    ),
    cab(
        "1x12 Closed Modern",
        "Compact and tight",
        (78.0, 3.0),
        false,
        (4900.0, 34.0),
        &[(300.0, 0.6, -1.5), (2300.0, 0.5, 4.0), (3700.0, 0.3, 2.0)],
    ),
    cab(
        "1x12 Boutique",
        "Even, warm low mids",
        (85.0, 2.0),
        false,
        (4700.0, 30.0),
        &[(350.0, 0.7, 1.5), (1800.0, 0.7, 2.0), (3000.0, 0.4, 3.0)],
    ),
    cab(
        "1x12 Ported Fusion",
        "Round lows, singing lead",
        (68.0, 3.5),
        false,
        (4400.0, 32.0),
        &[(320.0, 0.7, 1.0), (1200.0, 0.6, 1.5), (2500.0, 0.45, 3.0)],
    ),
    cab(
        "1x12 Blonde",
        "Bright skin, soft heart",
        (92.0, 1.5),
        true,
        (5400.0, 28.0),
        &[(450.0, 0.7, -1.0), (1900.0, 0.6, 1.5), (3500.0, 0.4, 4.0)],
    ),
    cab(
        "1x12 Brown Panel",
        "Chewy mids, round top",
        (90.0, 2.5),
        true,
        (4500.0, 28.0),
        &[(650.0, 0.8, 2.0), (2000.0, 0.6, 3.0)],
    ),
    cab(
        "1x12 Silver Panel",
        "Seventies clean, stiff",
        (84.0, 1.5),
        true,
        (5700.0, 31.0),
        &[
            (500.0, 0.9, -4.5),
            (1500.0, 0.5, 1.0),
            (3200.0, 0.5, 4.0),
            (4900.0, 0.3, 2.0),
        ],
    ),
    cab(
        "1x12 Chime",
        "One bell instead of two",
        (100.0, 1.5),
        true,
        (5400.0, 29.0),
        &[(400.0, 0.6, -2.0), (1200.0, 0.5, 1.5), (3300.0, 0.35, 7.0)],
    ),
    cab(
        "1x12 Citrus",
        "Fat and furry",
        (82.0, 4.0),
        false,
        (4100.0, 33.0),
        &[(440.0, 0.6, 3.5), (1300.0, 0.6, 1.0), (2300.0, 0.4, 3.0)],
    ),
    cab(
        "1x12 British 25",
        "One woody cone, open back",
        (104.0, 2.0),
        true,
        (4500.0, 30.0),
        &[(700.0, 0.6, 1.5), (1350.0, 0.5, 2.5), (2550.0, 0.35, 5.0)],
    ),
    cab(
        "1x12 British 30",
        "Dark and creamy",
        (86.0, 3.5),
        false,
        (4000.0, 31.0),
        &[(330.0, 0.6, 2.5), (1700.0, 0.5, 2.0), (2600.0, 0.35, 3.5)],
    ),
    cab(
        "1x12 Vintage 60",
        "A sharp elbow at 2 kHz",
        (88.0, 3.0),
        false,
        (5100.0, 35.0),
        &[(420.0, 0.6, -2.0), (2050.0, 0.35, 6.5), (4400.0, 0.25, 3.0)],
    ),
    cab(
        "1x12 Alnico Warm",
        "Compresses like a sponge",
        (94.0, 2.0),
        true,
        (4800.0, 27.0),
        &[(300.0, 0.6, 1.5), (1000.0, 0.6, 2.0), (3000.0, 0.45, 4.0)],
    ),
    cab(
        "1x12 Jazz Box",
        "Closed, plain, never harsh",
        (66.0, 2.0),
        false,
        (3400.0, 24.0),
        &[(200.0, 0.7, 2.0), (900.0, 0.7, 1.0), (2200.0, 0.5, -2.0)],
    ),
    cab(
        "1x12 Metal Cube",
        "Forty litres of chug",
        (90.0, 5.0),
        false,
        (4900.0, 40.0),
        &[
            (240.0, 0.5, -3.5),
            (750.0, 0.6, -3.0),
            (1500.0, 0.4, 2.0),
            (2700.0, 0.35, 6.0),
            (4100.0, 0.25, 2.5),
        ],
    ),
    cab(
        "1x12 Front Port Lead",
        "Studio trick for solos",
        (58.0, 4.5),
        false,
        (4600.0, 34.0),
        &[(180.0, 0.5, -1.5), (850.0, 0.6, 2.0), (2700.0, 0.4, 4.0)],
    ),
    cab(
        "1x12 Acoustic Wide",
        "Full range, for piezo and jazz",
        (58.0, 1.0),
        false,
        (6300.0, 44.0),
        &[(1000.0, 1.0, -1.0), (3000.0, 0.8, -0.5), (6000.0, 0.4, 1.5)],
    ),
    cab(
        "1x12 Oval Back",
        "Between open and closed",
        (76.0, 3.0),
        false,
        (5000.0, 29.0),
        &[(520.0, 0.7, -1.5), (1450.0, 0.5, 2.5), (3400.0, 0.4, 3.0)],
    ),
    cab(
        "1x15 Vintage",
        "Big and dark",
        (62.0, 2.0),
        true,
        (3800.0, 26.0),
        &[(250.0, 0.8, 1.5), (1500.0, 0.7, 2.0), (2600.0, 0.4, 2.0)],
    ),
    cab(
        "1x15 Blonde",
        "Wide open low end",
        (70.0, 1.5),
        true,
        (4300.0, 25.0),
        &[(420.0, 0.7, -1.5), (1750.0, 0.6, 2.0), (3100.0, 0.35, 3.5)],
    ),
    cab(
        "1x15 Steel",
        "Clean slide, no breakup",
        (56.0, 1.0),
        false,
        (5100.0, 32.0),
        &[
            (260.0, 0.5, 1.5),
            (900.0, 0.7, -4.0),
            (2300.0, 0.5, 3.5),
            (4600.0, 0.35, 2.0),
        ],
    ),
    cab(
        "2x10 Tweed",
        "Snappy, lively mids",
        (105.0, 2.0),
        true,
        (4900.0, 28.0),
        &[(650.0, 0.8, 1.5), (2400.0, 0.5, 4.0), (3800.0, 0.3, 3.0)],
    ),
    cab(
        "2x10 Black Panel",
        "Quick and glassy",
        (100.0, 2.0),
        true,
        (5300.0, 29.0),
        &[(600.0, 0.8, -3.0), (2900.0, 0.5, 4.0), (4500.0, 0.3, 2.5)],
    ),
    cab(
        "2x10 Brown Panel",
        "Swampy, lively",
        (98.0, 2.5),
        true,
        (4500.0, 27.0),
        &[(480.0, 0.7, 2.0), (1500.0, 0.5, 1.5), (2700.0, 0.4, 3.5)],
    ),
    cab(
        "2x10 Surf",
        "Drip needs a stiff cone",
        (94.0, 1.0),
        true,
        (6000.0, 30.0),
        &[(400.0, 0.7, -2.5), (1800.0, 0.5, 2.0), (3700.0, 0.35, 5.0)],
    ),
    cab(
        "2x10 Closed Modern",
        "Short, dry punch",
        (98.0, 4.0),
        false,
        (4700.0, 36.0),
        &[(300.0, 0.6, -2.0), (1100.0, 0.5, 1.5), (2750.0, 0.35, 5.0)],
    ),
    cab(
        "2x10 Citrus",
        "Low mids on a diet",
        (96.0, 3.0),
        false,
        (4300.0, 31.0),
        &[(520.0, 0.6, 3.0), (1700.0, 0.5, 2.0), (3300.0, 0.3, 3.0)],
    ),
    cab(
        "2x12 Open Chime",
        "Bell-like top",
        (90.0, 2.0),
        true,
        (5200.0, 30.0),
        &[(450.0, 0.7, -1.5), (3100.0, 0.45, 6.0), (1500.0, 0.5, 1.5)],
    ),
    cab(
        "2x12 Silver Panel",
        "Clean and wide",
        (82.0, 2.0),
        true,
        (5400.0, 30.0),
        &[(600.0, 0.9, -4.0), (2600.0, 0.6, 3.5), (4300.0, 0.3, 2.5)],
    ),
    cab(
        "2x12 Jazz Clean",
        "Flat, hi-fi, never breaks up",
        (74.0, 1.5),
        true,
        (6000.0, 30.0),
        &[(500.0, 0.8, -2.0), (3400.0, 0.6, 2.0), (4900.0, 0.3, 2.0)],
    ),
    cab(
        "2x12 British 25 Open",
        "Woody and airy",
        (94.0, 2.0),
        true,
        (4600.0, 30.0),
        &[(650.0, 0.7, 1.0), (1400.0, 0.5, 2.0), (2700.0, 0.4, 4.0)],
    ),
    cab(
        "2x12 Closed British",
        "A half stack in half the size",
        (80.0, 3.0),
        false,
        (4800.0, 34.0),
        &[(500.0, 0.7, -2.0), (2500.0, 0.5, 5.0), (4000.0, 0.25, 2.0)],
    ),
    cab(
        "2x12 Citrus Closed",
        "Thick mids, deep box",
        (74.0, 4.0),
        false,
        (4500.0, 34.0),
        &[
            (480.0, 0.6, 2.5),
            (1100.0, 0.5, -1.0),
            (2150.0, 0.5, 3.5),
            (3400.0, 0.3, 2.0),
        ],
    ),
    cab(
        "2x12 Slanted Boutique",
        "Smooth lead voice",
        (76.0, 2.5),
        false,
        (4500.0, 32.0),
        &[
            (600.0, 0.6, 2.0),
            (1200.0, 0.4, -1.5),
            (2100.0, 0.45, 4.0),
            (3500.0, 0.35, 2.0),
        ],
    ),
    cab(
        "2x12 Tweed",
        "Loud, loose, golden",
        (84.0, 2.5),
        true,
        (4300.0, 25.0),
        &[(360.0, 0.7, 2.0), (1300.0, 0.6, 2.5), (2700.0, 0.4, 3.0)],
    ),
    cab(
        "2x12 Blonde",
        "Early sixties stage",
        (78.0, 2.0),
        false,
        (5300.0, 29.0),
        &[(560.0, 0.8, -2.0), (2100.0, 0.5, 2.5), (3700.0, 0.35, 4.0)],
    ),
    cab(
        "2x12 Brown Panel",
        "Smooth, harmonically rich",
        (80.0, 2.5),
        true,
        (4700.0, 28.0),
        &[(700.0, 0.8, 1.0), (1900.0, 0.5, 2.5), (3000.0, 0.35, 2.0)],
    ),
    cab(
        "2x12 Black Panel",
        "The clean everyone knows",
        (80.0, 2.5),
        true,
        (5600.0, 31.0),
        &[(480.0, 0.8, -4.0), (2850.0, 0.45, 5.0), (4700.0, 0.3, 3.0)],
    ),
    cab(
        "2x12 British 30 Open",
        "Creamy but airy",
        (86.0, 2.5),
        true,
        (4300.0, 29.0),
        &[(350.0, 0.6, 1.5), (1550.0, 0.5, 2.0), (2350.0, 0.4, 4.5)],
    ),
    cab(
        "2x12 British 65",
        "Heavy, but opens up",
        (74.0, 3.5),
        false,
        (5100.0, 32.0),
        &[(620.0, 0.7, -2.5), (2000.0, 0.5, 3.0), (3700.0, 0.3, 3.5)],
    ),
    cab(
        "2x12 British 75",
        "Hollow mids, sharp teeth",
        (76.0, 4.0),
        false,
        (5300.0, 35.0),
        &[(650.0, 0.7, -5.0), (3000.0, 0.35, 4.5), (4500.0, 0.25, 5.0)],
    ),
    cab(
        "2x12 Vintage 60",
        "Studio workhorse",
        (80.0, 3.5),
        false,
        (5000.0, 35.0),
        &[
            (470.0, 0.6, -1.5),
            (1150.0, 0.4, 1.5),
            (2250.0, 0.4, 5.5),
            (4100.0, 0.25, 2.0),
        ],
    ),
    cab(
        "2x12 Oversize Modern",
        "Half the wall, all the lows",
        (66.0, 5.0),
        false,
        (4500.0, 37.0),
        &[
            (320.0, 0.6, -3.5),
            (1000.0, 0.5, 1.0),
            (2500.0, 0.4, 4.5),
            (3900.0, 0.3, 2.5),
        ],
    ),
    cab(
        "2x12 German Modern",
        "Dry and quick",
        (82.0, 4.5),
        false,
        (5200.0, 40.0),
        &[(230.0, 0.5, -2.5), (1500.0, 0.4, 2.0), (3250.0, 0.3, 6.0)],
    ),
    cab(
        "2x12 Vertical",
        "Tall box, direct at the ear",
        (84.0, 2.5),
        false,
        (4700.0, 31.0),
        &[(600.0, 0.6, 2.0), (1800.0, 0.4, -1.5), (2900.0, 0.35, 5.0)],
    ),
    cab(
        "2x12 Boutique Wide",
        "Expensive and polite",
        (70.0, 2.0),
        false,
        (5200.0, 29.0),
        &[
            (300.0, 0.7, 1.0),
            (1100.0, 0.6, 1.0),
            (2500.0, 0.5, 2.0),
            (4000.0, 0.35, 2.0),
        ],
    ),
    cab(
        "2x12 Chime Closed",
        "Jangle, focused",
        (86.0, 3.0),
        false,
        (5400.0, 33.0),
        &[
            (560.0, 0.6, -2.5),
            (1300.0, 0.4, 3.0),
            (2900.0, 0.35, 6.0),
            (4400.0, 0.25, 2.0),
        ],
    ),
    cab(
        "2x12 Swamp",
        "Two old cones that disagree",
        (82.0, 1.0),
        true,
        (3900.0, 22.0),
        &[
            (300.0, 0.7, 2.5),
            (900.0, 0.4, -2.0),
            (1450.0, 0.4, 3.5),
            (2900.0, 0.35, 3.5),
        ],
    ),
    cab(
        "2x12 Metal Tight",
        "Palm mutes in a small car",
        (94.0, 4.5),
        false,
        (4900.0, 40.0),
        &[
            (270.0, 0.5, -3.0),
            (800.0, 0.6, -2.0),
            (2350.0, 0.35, 6.0),
            (4000.0, 0.25, 3.0),
        ],
    ),
    cab(
        "2x15 Surf",
        "A wave with a tweed shadow",
        (58.0, 2.0),
        false,
        (4800.0, 27.0),
        &[(380.0, 0.7, -2.0), (1700.0, 0.5, 1.5), (3500.0, 0.35, 4.5)],
    ),
    cab(
        "2x15 Steel",
        "Acres of clean",
        (52.0, 1.5),
        false,
        (4600.0, 25.0),
        &[(500.0, 0.8, -3.5), (2100.0, 0.6, 3.0)],
    ),
    cab(
        "3x10 Tweed",
        "Three small cones, one roar",
        (88.0, 2.0),
        true,
        (5000.0, 27.0),
        &[(580.0, 0.8, 2.0), (2050.0, 0.45, 2.0), (3200.0, 0.35, 4.0)],
    ),
    cab(
        "3x10 Blonde",
        "Rich, slightly strange",
        (90.0, 1.5),
        true,
        (5500.0, 28.0),
        &[
            (420.0, 0.6, -2.5),
            (900.0, 0.4, 1.5),
            (1500.0, 0.4, -1.0),
            (2300.0, 0.4, 2.5),
            (4000.0, 0.35, 4.0),
        ],
    ),
    cab(
        "4x10 Tweed",
        "Punch with sparkle",
        (84.0, 2.0),
        true,
        (5100.0, 28.0),
        &[(700.0, 0.8, 1.0), (2500.0, 0.5, 4.0), (4000.0, 0.3, 3.0)],
    ),
    cab(
        "4x10 Black Panel",
        "Tight lows, wide top",
        (80.0, 2.0),
        true,
        (5400.0, 29.0),
        &[(500.0, 0.8, -3.0), (2800.0, 0.5, 3.5), (4300.0, 0.3, 3.0)],
    ),
    cab(
        "4x10 Closed British",
        "Fast and focused",
        (92.0, 2.5),
        false,
        (4900.0, 32.0),
        &[(450.0, 0.6, -1.0), (2100.0, 0.5, 4.0), (3500.0, 0.3, 2.5)],
    ),
    cab(
        "4x10 Blonde",
        "Sixties punch, creamier",
        (82.0, 1.5),
        false,
        (4900.0, 28.0),
        &[(620.0, 0.7, 1.5), (1700.0, 0.5, 2.0), (3600.0, 0.35, 3.5)],
    ),
    cab(
        "4x10 Silver Panel",
        "Hard, bright, loud",
        (78.0, 1.5),
        true,
        (5900.0, 31.0),
        &[
            (330.0, 0.7, -3.0),
            (850.0, 0.5, -3.5),
            (1500.0, 0.4, 3.0),
            (3700.0, 0.35, 6.0),
            (5200.0, 0.3, 1.5),
        ],
    ),
    cab(
        "4x10 Vintage 60",
        "Quick bark",
        (96.0, 3.0),
        false,
        (5000.0, 35.0),
        &[
            (400.0, 0.6, -2.0),
            (1000.0, 0.4, 1.5),
            (2450.0, 0.35, 6.0),
            (4300.0, 0.25, 2.5),
        ],
    ),
    cab(
        "4x12 Chime Closed",
        "Jangle with a chest",
        (80.0, 3.0),
        false,
        (5100.0, 32.0),
        &[(420.0, 0.7, -1.0), (1700.0, 0.5, 1.5), (3200.0, 0.4, 5.0)],
    ),
    cab(
        "4x12 British 25",
        "Classic rock: woody mids",
        (84.0, 3.0),
        false,
        (4700.0, 34.0),
        &[
            (450.0, 0.7, -1.0),
            (1300.0, 0.6, 2.0),
            (2600.0, 0.4, 5.0),
            (3900.0, 0.25, 1.5),
        ],
    ),
    cab(
        "4x12 British 30",
        "Thick and dark",
        (78.0, 3.5),
        false,
        (4300.0, 32.0),
        &[(350.0, 0.6, 1.5), (1600.0, 0.6, 2.0), (2500.0, 0.4, 4.0)],
    ),
    cab(
        "4x12 British 65",
        "Seventies: open and heavy",
        (72.0, 3.5),
        false,
        (4900.0, 32.0),
        &[(600.0, 0.8, -2.0), (2200.0, 0.6, 3.5), (3800.0, 0.3, 2.5)],
    ),
    cab(
        "4x12 British 75",
        "Eighties: scooped, sizzling",
        (74.0, 4.0),
        false,
        (5200.0, 34.0),
        &[(700.0, 0.8, -4.0), (2800.0, 0.4, 4.0), (4200.0, 0.3, 5.0)],
    ),
    cab(
        "4x12 Citrus",
        "A wall of low mids",
        (72.0, 4.5),
        false,
        (4500.0, 35.0),
        &[(380.0, 0.6, 2.5), (1500.0, 0.6, 1.0), (2400.0, 0.4, 4.0)],
    ),
    cab(
        "4x12 Vintage 60",
        "Cuts any mix",
        (78.0, 3.5),
        false,
        (4900.0, 36.0),
        &[(500.0, 0.7, -2.5), (2300.0, 0.45, 6.0), (4200.0, 0.25, 3.0)],
    ),
    cab(
        "4x12 Slanted Boutique",
        "Sweet, vocal, polished",
        (74.0, 3.0),
        false,
        (4600.0, 33.0),
        &[(330.0, 0.6, 1.0), (1400.0, 0.7, 2.0), (2700.0, 0.45, 3.0)],
    ),
    cab(
        "4x12 Oversize Modern",
        "Huge lows, tight top",
        (62.0, 5.0),
        false,
        (4600.0, 38.0),
        &[(400.0, 0.7, -2.5), (2100.0, 0.45, 5.0), (3400.0, 0.3, 3.0)],
    ),
    cab(
        "4x12 Metal Tight",
        "Fast palm mutes",
        (86.0, 4.0),
        false,
        (4700.0, 40.0),
        &[
            (280.0, 0.6, -2.5),
            (900.0, 0.6, -1.0),
            (2500.0, 0.4, 6.0),
            (3800.0, 0.25, 3.0),
        ],
    ),
    cab(
        "4x12 German Modern",
        "Dry, precise, hard edge",
        (76.0, 4.5),
        false,
        (5000.0, 40.0),
        &[
            (240.0, 0.5, -2.0),
            (650.0, 0.6, -2.0),
            (1700.0, 0.5, 2.0),
            (3100.0, 0.35, 5.5),
        ],
    ),
    cab(
        "4x12 Open Back",
        "Loose and wide",
        (92.0, 2.0),
        true,
        (5000.0, 30.0),
        &[(500.0, 0.8, -1.5), (2600.0, 0.5, 4.0), (3700.0, 0.3, 2.0)],
    ),
    cab(
        "4x12 British 20",
        "Early sixties: soft, singing",
        (88.0, 2.5),
        false,
        (4200.0, 28.0),
        &[(420.0, 0.7, 1.5), (1150.0, 0.6, 2.5), (2400.0, 0.4, 3.5)],
    ),
    cab(
        "4x12 British 25 Tall",
        "More box under the woody cone",
        (66.0, 4.0),
        false,
        (4600.0, 33.0),
        &[(380.0, 0.6, -2.0), (1200.0, 0.5, 2.0), (2700.0, 0.35, 5.5)],
    ),
    cab(
        "4x12 British 50",
        "Rough and raw",
        (80.0, 3.0),
        false,
        (5400.0, 30.0),
        &[
            (560.0, 0.6, 1.0),
            (1450.0, 0.5, -1.5),
            (2900.0, 0.4, 5.0),
            (4600.0, 0.3, 3.0),
        ],
    ),
    cab(
        "4x12 British 100",
        "High power, stays put",
        (68.0, 4.0),
        false,
        (5500.0, 34.0),
        &[(450.0, 0.7, -2.0), (1700.0, 0.6, 1.5), (3600.0, 0.35, 4.0)],
    ),
    cab(
        "4x12 Purple Stage",
        "Loud festival, warm night",
        (76.0, 3.0),
        false,
        (4500.0, 30.0),
        &[(500.0, 0.6, 2.0), (1500.0, 0.5, 2.5), (3300.0, 0.35, 3.5)],
    ),
    cab(
        "4x12 Mixed 25 and 30",
        "Bite of one, body of the other",
        (80.0, 3.5),
        false,
        (4500.0, 33.0),
        &[
            (370.0, 0.5, 0.5),
            (1500.0, 0.5, 3.0),
            (2100.0, 0.3, -1.0),
            (2650.0, 0.3, 5.5),
        ],
    ),
    cab(
        "4x12 Mixed 60 and 75",
        "Bark with a hole behind it",
        (76.0, 4.0),
        false,
        (5200.0, 36.0),
        &[
            (600.0, 0.6, -3.5),
            (1250.0, 0.35, 1.0),
            (2350.0, 0.35, 5.0),
            (3300.0, 0.25, -1.0),
            (4300.0, 0.25, 4.5),
        ],
    ),
    cab(
        "4x12 Brown Sound",
        "Hot, chewy, Californian",
        (82.0, 3.5),
        false,
        (4800.0, 31.0),
        &[
            (480.0, 0.6, 1.5),
            (900.0, 0.4, -1.5),
            (1750.0, 0.45, 3.5),
            (2900.0, 0.35, 3.0),
        ],
    ),
    cab(
        "4x12 Boutique Straight",
        "Dense and even",
        (70.0, 3.0),
        false,
        (4900.0, 32.0),
        &[
            (350.0, 0.6, 1.5),
            (800.0, 0.5, -1.0),
            (1900.0, 0.5, 2.5),
            (3100.0, 0.35, 2.5),
        ],
    ),
    cab(
        "4x12 Swedish Buzz",
        "A chainsaw, politely boxed",
        (92.0, 3.0),
        false,
        (5700.0, 42.0),
        &[
            (400.0, 0.6, -3.0),
            (1000.0, 0.5, 2.5),
            (3300.0, 0.35, 7.0),
            (5000.0, 0.25, 3.0),
        ],
    ),
    cab(
        "4x12 Nu Metal",
        "Low, wide, hollow",
        (60.0, 6.0),
        false,
        (4300.0, 37.0),
        &[(520.0, 0.7, -5.0), (1800.0, 0.45, 3.0), (2900.0, 0.3, 4.5)],
    ),
    cab(
        "4x12 Low Tuned",
        "Eight strings, no mud",
        (98.0, 3.5),
        false,
        (5100.0, 42.0),
        &[
            (210.0, 0.5, -3.0),
            (480.0, 0.5, -2.0),
            (1300.0, 0.5, 2.5),
            (2800.0, 0.3, 5.0),
            (4400.0, 0.2, 3.0),
        ],
    ),
    cab(
        "4x12 Black Panel",
        "Clean with shoulders",
        (70.0, 2.5),
        false,
        (5500.0, 30.0),
        &[
            (520.0, 0.8, -3.5),
            (1350.0, 0.5, 1.0),
            (3050.0, 0.45, 4.0),
            (4600.0, 0.3, 2.0),
        ],
    ),
    cab(
        "4x12 Silver Stack",
        "Stiff and enormous",
        (64.0, 2.5),
        false,
        (5800.0, 32.0),
        &[(700.0, 0.7, -3.0), (2300.0, 0.5, 2.5), (3900.0, 0.35, 4.0)],
    ),
    cab(
        "4x12 Transistor",
        "Cold, flat, unbothered",
        (72.0, 2.0),
        false,
        (5900.0, 38.0),
        &[(900.0, 0.7, -2.5), (2700.0, 0.4, 2.0), (4600.0, 0.35, 4.5)],
    ),
    cab(
        "4x12 Doom",
        "Tar",
        (56.0, 5.0),
        false,
        (3300.0, 28.0),
        &[
            (240.0, 0.6, 3.0),
            (700.0, 0.5, -1.5),
            (1300.0, 0.5, 2.5),
            (2200.0, 0.35, 2.5),
        ],
    ),
    cab(
        "4x12 Alnico",
        "Vintage power, slow bloom",
        (80.0, 2.5),
        false,
        (5000.0, 29.0),
        &[
            (330.0, 0.6, 1.0),
            (1050.0, 0.5, 2.5),
            (2150.0, 0.4, -1.0),
            (3300.0, 0.35, 5.0),
        ],
    ),
    cab(
        "4x12 Compact",
        "Four cones in a tight coat",
        (100.0, 4.5),
        false,
        (4700.0, 35.0),
        &[
            (340.0, 0.5, 1.5),
            (750.0, 0.4, -2.0),
            (2000.0, 0.4, 4.0),
            (3300.0, 0.3, 3.5),
        ],
    ),
    cab(
        "6x10 Twang",
        "Country with muscles",
        (76.0, 1.5),
        false,
        (5700.0, 29.0),
        &[
            (520.0, 0.7, -2.5),
            (1600.0, 0.45, 2.0),
            (2900.0, 0.35, 3.0),
            (4300.0, 0.3, 4.0),
        ],
    ),
    cab(
        "8x12 Tall Stack",
        "Two storeys of push",
        (64.0, 4.5),
        false,
        (4400.0, 31.0),
        &[
            (280.0, 0.6, 1.0),
            (550.0, 0.5, -2.0),
            (1400.0, 0.5, 2.0),
            (2500.0, 0.35, 5.0),
        ],
    ),
    cab(
        "1x10 Bass Cube",
        "For the bus",
        (78.0, 3.5),
        false,
        (4400.0, 24.0),
        &[(300.0, 0.6, -1.0), (1100.0, 0.6, 3.0), (2600.0, 0.4, 2.0)],
    ),
    cab(
        "1x12 Bass Compact",
        "Small box, clear notes",
        (62.0, 2.5),
        false,
        (4600.0, 24.0),
        &[(220.0, 0.7, 1.5), (900.0, 0.7, 1.5), (2700.0, 0.5, 2.0)],
    ),
    cab(
        "1x12 Bass Studio",
        "Warm, short, easy to mix",
        (54.0, 1.5),
        false,
        (3500.0, 22.0),
        &[(180.0, 0.6, 2.0), (600.0, 0.6, -1.5), (1400.0, 0.6, 2.0)],
    ),
    cab(
        "1x15 Bass",
        "Round, deep, old",
        (46.0, 2.0),
        false,
        (3000.0, 24.0),
        &[(250.0, 0.8, 1.0), (900.0, 0.8, 2.0)],
    ),
    cab(
        "1x15 Bass Horn",
        "Thump below, click above",
        (44.0, 2.5),
        false,
        (5200.0, 25.0),
        &[(300.0, 0.7, -2.0), (850.0, 0.6, 1.0), (3400.0, 0.4, 4.0)],
    ),
    cab(
        "1x15 Bass Folded",
        "Reggae arrives before you do",
        (40.0, 5.0),
        false,
        (2300.0, 20.0),
        &[(95.0, 0.6, 3.0), (500.0, 0.6, -2.0), (1200.0, 0.6, 1.5)],
    ),
    cab(
        "1x18 Bass",
        "Felt more than heard",
        (34.0, 3.0),
        false,
        (1900.0, 20.0),
        &[(120.0, 0.8, 1.5), (700.0, 0.8, 1.0)],
    ),
    cab(
        "2x10 Bass",
        "Quick, with a growl",
        (58.0, 2.0),
        false,
        (4200.0, 24.0),
        &[(400.0, 0.7, -1.5), (1000.0, 0.7, 3.0), (2400.0, 0.5, 2.0)],
    ),
    cab(
        "2x10 Bass Light",
        "Modern, open, one hand",
        (46.0, 1.5),
        false,
        (5400.0, 26.0),
        &[
            (250.0, 0.6, -1.0),
            (700.0, 0.6, -2.0),
            (1900.0, 0.5, 2.5),
            (4000.0, 0.4, 3.0),
        ],
    ),
    cab(
        "2x12 Bass",
        "Guitar amp, bass job",
        (56.0, 3.0),
        false,
        (4300.0, 25.0),
        &[(280.0, 0.6, 1.5), (750.0, 0.5, 2.5), (2100.0, 0.5, 3.0)],
    ),
    cab(
        "2x15 Bass",
        "Slow, wide, warm",
        (38.0, 3.0),
        false,
        (2700.0, 22.0),
        &[(160.0, 0.7, 2.0), (650.0, 0.6, -1.0), (1500.0, 0.5, 2.5)],
    ),
    cab(
        "4x8 Bass",
        "Eight inches of growl",
        (66.0, 2.5),
        false,
        (5100.0, 25.0),
        &[(420.0, 0.6, -1.5), (1400.0, 0.5, 4.5), (3200.0, 0.4, 2.5)],
    ),
    cab(
        "4x10 Bass",
        "Punch and clarity",
        (50.0, 2.5),
        false,
        (4800.0, 24.0),
        &[(350.0, 0.7, -2.0), (1200.0, 0.7, 3.0), (3000.0, 0.5, 2.5)],
    ),
    cab(
        "4x10 Bass Horn",
        "Slap and pick attack",
        (48.0, 2.0),
        false,
        (5300.0, 26.0),
        &[(400.0, 0.8, -3.0), (1300.0, 0.6, 2.0), (3900.0, 0.5, 3.5)],
    ),
    cab(
        "4x10 Bass Tube",
        "Old iron, warm clank",
        (52.0, 3.0),
        false,
        (3700.0, 25.0),
        &[(260.0, 0.6, 1.5), (900.0, 0.5, 3.5), (2300.0, 0.4, 3.0)],
    ),
    cab(
        "6x10 Bass",
        "Most of a fridge",
        (50.0, 3.0),
        false,
        (4300.0, 25.0),
        &[(380.0, 0.6, -2.5), (950.0, 0.5, 3.0), (2500.0, 0.45, 4.0)],
    ),
    cab(
        "8x10 Bass Vintage",
        "The fridge, driven",
        (54.0, 3.0),
        false,
        (3900.0, 26.0),
        &[(450.0, 0.7, -2.0), (800.0, 0.6, 3.0), (1900.0, 0.6, 3.5)],
    ),
    cab(
        "8x10 Bass Modern",
        "A wall with an edge",
        (48.0, 3.5),
        false,
        (5000.0, 26.0),
        &[(320.0, 0.6, -2.0), (1100.0, 0.6, 3.0), (3000.0, 0.5, 3.0)],
    ),
];

const PREFIX: &str = "haze:";

/// The file name that stands for stock cabinet `i` in presets and lists.
pub fn file_name(i: usize) -> String {
    format!("{PREFIX}{}.wav", CABINETS[i].name)
}

/// The stock cabinet a path stands for.
pub fn of(path: &Path) -> Option<usize> {
    let name = path.file_name()?.to_str()?.strip_prefix(PREFIX)?;
    let name = name.strip_suffix(".wav")?;
    CABINETS.iter().position(|c| c.name == name)
}

/// A response that [`crate::conv::load_wav`] can give: a file, or a stock cabinet.
pub fn available(path: &Path) -> bool {
    path.is_file() || of(path).is_some()
}

impl StockCab {
    /// Magnitude at `hz`, dB, before the level is set.
    pub(crate) fn db(&self, hz: f32) -> f32 {
        let order = if self.open { 6.0 } else { 4.0 };
        let below = (self.low.0 / hz).powf(order);
        let mut y = -10.0 * (1.0 + below).log10();
        let bell = |at: f32, width: f32, db: f32| {
            let x = (hz / at).log2() / width;
            db * (-0.5 * x * x).exp()
        };
        y += bell(self.low.0 * 1.35, 0.4, self.low.1);
        for &(at, width, db) in self.bumps {
            y += bell(at, width, db);
        }
        // 20·log10(2) = 6 dB down at the corner, then towards the slope
        let steep = self.top.1 / 6.02;
        y -= 20.0 * (1.0 + (hz / self.top.0).powf(steep)).log10();
        // cone breakup: irregular from 1 kHz up, different for every cabinet
        let seed = self.low.0 * 0.37 + self.top.0 * 0.011;
        let grow = ((hz - 900.0) / 3500.0).clamp(0.0, 1.0);
        let oct = hz.log2();
        y += 1.3 * grow * (oct * 5.1 + seed).sin() + 0.8 * grow * (oct * 11.3 + seed * 1.7).sin();
        y.max(-70.0)
    }
}

/// The response of stock cabinet `i`, at the level of the built-in ones.
pub fn response(i: usize, fs: f32) -> Vec<f32> {
    let c = &CABINETS[i];
    let len = ((3072.0 * fs / 48000.0) as usize).min(crate::conv::MAX_IR);
    let mut x = crate::conv::min_phase(|hz| c.db(hz.max(5.0)) as f64, fs, len);
    crate::conv::level_by_band(&mut x, fs);
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_cabinets_have_names_of_their_own_and_load_like_files() {
        for (i, c) in CABINETS.iter().enumerate() {
            let path = Path::new("/lib/irs").join(file_name(i));
            assert_eq!(of(&path), Some(i), "{}", c.name);
            assert!(available(&path));
            let x = crate::conv::load_wav(&path, 48000.0, Some(8192)).unwrap();
            assert!(x.len() > 1000 && x.iter().all(|v| v.is_finite()));
            let peak = x.iter().fold(0f32, |m, v| m.max(v.abs()));
            let tail = x[x.len() - 8..].iter().fold(0f32, |m, v| m.max(v.abs()));
            assert!(tail < peak * 1e-3, "{}: tail {tail} of {peak}", c.name);
        }
        assert_eq!(of(Path::new("/lib/irs/4x12 British 25.wav")), None);
        assert_eq!(of(Path::new("/lib/irs/haze:unknown.wav")), None);
    }

    #[test]
    fn guitar_cabinets_cut_the_fizz_and_bass_ones_keep_the_lows() {
        for c in &CABINETS {
            assert!(c.db(9000.0) < c.db(1000.0) - 15.0, "{}", c.name);
        }
        let named = |n: &str| CABINETS.iter().find(|c| c.name == n).unwrap();
        let low = |n: &str| named(n).db(50.0) - named(n).db(1000.0);
        assert!(low("1x18 Bass") > low("4x12 British 25") + 6.0);
    }

    /// Root mean square difference of two curves in dB, the level taken out.
    fn apart(a: &[f32], b: &[f32]) -> f32 {
        let d: Vec<f32> = a.iter().zip(b).map(|(a, b)| a - b).collect();
        let mean = d.iter().sum::<f32>() / d.len() as f32;
        (d.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / d.len() as f32).sqrt()
    }

    /// What a player hears of a curve: 70 Hz to 6 kHz, 24 points per octave.
    fn heard(db: impl Fn(f32) -> f32) -> Vec<f32> {
        (0..=154)
            .map(|i| db(70.0 * 2f32.powf(i as f32 / 24.0)))
            .collect()
    }

    fn assert_apart(what: &str, all: &[(&str, Vec<f32>)], least: f32) {
        let mut close = Vec::new();
        for (i, (a, x)) in all.iter().enumerate() {
            for (b, y) in &all[i + 1..] {
                assert_ne!(a, b, "two {what}s share a name");
                let d = apart(x, y);
                if d < least {
                    close.push(format!("{a} and {b}: {d:.2} dB"));
                }
            }
        }
        assert!(close.is_empty(), "{what}s too close: {close:#?}");
    }

    #[test]
    fn no_two_cabinets_speakers_or_microphones_sound_the_same() {
        let cabs: Vec<_> = CABINETS
            .iter()
            .map(|c| (c.name, heard(|hz| c.db(hz))))
            .collect();
        assert_apart("cabinet", &cabs, 0.6);
        let curve = |tint: &[Tint]| {
            let f: Vec<Biquad> = tint.iter().map(|t| t.filter(48000.0)).collect();
            heard(|hz| f.iter().map(|f| f.db_at(hz, 48000.0)).sum())
        };
        let speakers: Vec<_> = SPEAKERS.iter().map(|s| (s.name, curve(s.tint))).collect();
        assert_apart("speaker", &speakers, 0.5);
        let mics: Vec<_> = MICS.iter().map(|m| (m.name, curve(m.tint))).collect();
        // good microphones are close to flat, and so to each other; proximity differs as well
        assert_apart("microphone", &mics, 0.25);
    }
}
