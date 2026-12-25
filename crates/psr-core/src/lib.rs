//! Haze Keys without a window, audio or ports: everything here runs and is tested without a
//! keyboard. Time comes in as arguments; nothing reads a clock.

pub mod chord;
pub mod fingers;
pub mod hands;
pub mod player;
pub mod score;
pub mod song;
pub mod voices;

pub use hands::Hand;
pub use player::{Mode, Out, Part, Player, Setup, Trainer};
pub use score::{Report, Scorer};
pub use song::{Note, Song};
