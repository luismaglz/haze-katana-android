//! The Haze PC engine as a CLAP and VST3 effect: guitar in, stereo out, host's generic UI.
//! One library file exports both.
//!
//! The audio thread only touches `haze_dsp::Chain`, atomics and preallocated buffers. Presets
//! are read and built on the main thread and reach the engine over its wait-free command ring.

// `panel.rs` of the app imports `slint::Color`; the plugin does not link Slint
extern crate self as slint;

mod clap;
mod engine;
#[path = "../../katana-studio/src/eqcurve.rs"]
#[allow(dead_code, clippy::all)]
mod eqcurve;
#[path = "../../katana-studio/src/panel.rs"]
#[allow(dead_code, clippy::all)]
mod panel;
pub mod params;
mod preset;
#[cfg(test)]
mod tests;
pub mod vst3;

#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Color(pub [u8; 4]);

impl Color {
    #[doc(hidden)]
    pub const fn from_argb_u8(a: u8, r: u8, g: u8, b: u8) -> Self {
        Color([a, r, g, b])
    }
}

pub use clap::{Haze, PLUGIN_ID};
