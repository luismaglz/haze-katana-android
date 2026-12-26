//! The photographed gear of PC mode. `crates/katana-art/blender` renders bodies, amps, cabinets,
//! rooms and controls with Cycles into `assets/photo`; this module cuts them to the size on the
//! screen, paints bodies in the colours of the gear table and hands them to the interface as
//! bitmaps (`Photo` in ui/photo.slint).
//!
//! Nothing here runs per frame: a picture is made when a binding of the interface asks for a size
//! or a colour it did not have. Slint keeps what is on screen, a small cache keeps what was there
//! a moment ago, and the decoded originals are dropped once no new picture was needed for a while.
use crate::{CabFront, GearArt, GearLook, MainWindow, Photo};
use slint::{ComponentHandle, Image, Rgb8Pixel, Rgba8Pixel, SharedPixelBuffer, Timer};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

macro_rules! assets {
    ($($name:literal),* $(,)?) => {
        fn asset(name: &str) -> &'static [u8] {
            match name {
                $($name => include_bytes!(concat!("../assets/photo/", $name)),)*
                _ => unreachable!("no picture {name}"),
            }
        }
        #[cfg(test)]
        const ASSETS: &[&str] = &[$($name),*];
    };
}
assets!(
    "badge-brass.png",
    "badge-steel.png",
    "box-a.png",
    "box.jpg",
    "cab-1-mask.png",
    "cab-1x10-tweed-a.png",
    "cab-1x10-tweed.jpg",
    "cab-1x12-bass-compact-a.png",
    "cab-1x12-bass-compact.jpg",
    "cab-1x12-black-panel-a.png",
    "cab-1x12-black-panel.jpg",
    "cab-1x10-bass-cube-a.png",
    "cab-1x10-bass-cube.jpg",
    "cab-1x10-black-panel-a.png",
    "cab-1x10-black-panel.jpg",
    "cab-1x10-closed-practice-a.png",
    "cab-1x10-closed-practice.jpg",
    "cab-1x10-delta-a.png",
    "cab-1x10-delta.jpg",
    "cab-1x10-lunchbox-a.png",
    "cab-1x10-lunchbox.jpg",
    "cab-1x12-acoustic-wide-a.png",
    "cab-1x12-acoustic-wide.jpg",
    "cab-1x12-alnico-warm-a.png",
    "cab-1x12-alnico-warm.jpg",
    "cab-1x12-bass-studio-a.png",
    "cab-1x12-bass-studio.jpg",
    "cab-1x12-blonde-a.png",
    "cab-1x12-blonde.jpg",
    "cab-1x12-british-25-a.png",
    "cab-1x12-british-25.jpg",
    "cab-1x12-british-30-a.png",
    "cab-1x12-british-30.jpg",
    "cab-1x12-brown-panel-a.png",
    "cab-1x12-brown-panel.jpg",
    "cab-1x12-chime-a.png",
    "cab-1x12-chime.jpg",
    "cab-1x12-citrus-a.png",
    "cab-1x12-citrus.jpg",
    "cab-1x12-front-port-lead-a.png",
    "cab-1x12-front-port-lead.jpg",
    "cab-1x12-jazz-box-a.png",
    "cab-1x12-jazz-box.jpg",
    "cab-1x12-metal-cube-a.png",
    "cab-1x12-metal-cube.jpg",
    "cab-1x12-oval-back-a.png",
    "cab-1x12-oval-back.jpg",
    "cab-1x12-silver-panel-a.png",
    "cab-1x12-silver-panel.jpg",
    "cab-1x12-vintage-60-a.png",
    "cab-1x12-vintage-60.jpg",
    "cab-1x15-bass-folded-a.png",
    "cab-1x15-bass-folded.jpg",
    "cab-1x15-bass-horn-a.png",
    "cab-1x15-bass-horn.jpg",
    "cab-1x15-blonde-a.png",
    "cab-1x15-blonde.jpg",
    "cab-1x15-steel-a.png",
    "cab-1x15-steel.jpg",
    "cab-1x6-travel-a.png",
    "cab-1x6-travel.jpg",
    "cab-1x8-field-radio-a.png",
    "cab-1x8-field-radio.jpg",
    "cab-1x8-tweed-a.png",
    "cab-1x8-tweed.jpg",
    "cab-2x10-bass-light-a.png",
    "cab-2x10-bass-light.jpg",
    "cab-2x10-brown-panel-a.png",
    "cab-2x10-brown-panel.jpg",
    "cab-2x10-citrus-a.png",
    "cab-2x10-citrus.jpg",
    "cab-2x10-closed-modern-a.png",
    "cab-2x10-closed-modern.jpg",
    "cab-2x10-surf-a.png",
    "cab-2x10-surf.jpg",
    "cab-2x12-bass-a.png",
    "cab-2x12-bass.jpg",
    "cab-2x12-black-panel-a.png",
    "cab-2x12-black-panel.jpg",
    "cab-2x12-blonde-a.png",
    "cab-2x12-blonde.jpg",
    "cab-2x12-boutique-wide-a.png",
    "cab-2x12-boutique-wide.jpg",
    "cab-2x12-british-30-open-a.png",
    "cab-2x12-british-30-open.jpg",
    "cab-2x12-british-65-a.png",
    "cab-2x12-british-65.jpg",
    "cab-2x12-british-75-a.png",
    "cab-2x12-british-75.jpg",
    "cab-2x12-brown-panel-a.png",
    "cab-2x12-brown-panel.jpg",
    "cab-2x12-chime-closed-a.png",
    "cab-2x12-chime-closed.jpg",
    "cab-2x12-german-modern-a.png",
    "cab-2x12-german-modern.jpg",
    "cab-2x12-metal-tight-a.png",
    "cab-2x12-metal-tight.jpg",
    "cab-2x12-oversize-modern-a.png",
    "cab-2x12-oversize-modern.jpg",
    "cab-2x12-swamp-a.png",
    "cab-2x12-swamp.jpg",
    "cab-2x12-tweed-a.png",
    "cab-2x12-tweed.jpg",
    "cab-2x12-vertical-a.png",
    "cab-2x12-vertical.jpg",
    "cab-2x12-vintage-60-a.png",
    "cab-2x12-vintage-60.jpg",
    "cab-2x15-bass-a.png",
    "cab-2x15-bass.jpg",
    "cab-2x15-steel-a.png",
    "cab-2x15-steel.jpg",
    "cab-2x15-surf-a.png",
    "cab-2x15-surf.jpg",
    "cab-3x10-blonde-a.png",
    "cab-3x10-blonde.jpg",
    "cab-3x10-tweed-a.png",
    "cab-3x10-tweed.jpg",
    "cab-4x10-bass-tube-a.png",
    "cab-4x10-bass-tube.jpg",
    "cab-4x10-blonde-a.png",
    "cab-4x10-blonde.jpg",
    "cab-4x10-silver-panel-a.png",
    "cab-4x10-silver-panel.jpg",
    "cab-4x10-vintage-60-a.png",
    "cab-4x10-vintage-60.jpg",
    "cab-4x12-alnico-a.png",
    "cab-4x12-alnico.jpg",
    "cab-4x12-black-panel-a.png",
    "cab-4x12-black-panel.jpg",
    "cab-4x12-boutique-straight-a.png",
    "cab-4x12-boutique-straight.jpg",
    "cab-4x12-british-100-a.png",
    "cab-4x12-british-100.jpg",
    "cab-4x12-british-20-a.png",
    "cab-4x12-british-20.jpg",
    "cab-4x12-british-25-tall-a.png",
    "cab-4x12-british-25-tall.jpg",
    "cab-4x12-british-50-a.png",
    "cab-4x12-british-50.jpg",
    "cab-4x12-brown-sound-a.png",
    "cab-4x12-brown-sound.jpg",
    "cab-4x12-compact-a.png",
    "cab-4x12-compact.jpg",
    "cab-4x12-doom-a.png",
    "cab-4x12-doom.jpg",
    "cab-4x12-low-tuned-a.png",
    "cab-4x12-low-tuned.jpg",
    "cab-4x12-mixed-25-and-30-a.png",
    "cab-4x12-mixed-25-and-30.jpg",
    "cab-4x12-mixed-60-and-75-a.png",
    "cab-4x12-mixed-60-and-75.jpg",
    "cab-4x12-nu-metal-a.png",
    "cab-4x12-nu-metal.jpg",
    "cab-4x12-purple-stage-a.png",
    "cab-4x12-purple-stage.jpg",
    "cab-4x12-silver-stack-a.png",
    "cab-4x12-silver-stack.jpg",
    "cab-4x12-swedish-buzz-a.png",
    "cab-4x12-swedish-buzz.jpg",
    "cab-4x12-transistor-a.png",
    "cab-4x12-transistor.jpg",
    "cab-4x8-bass-a.png",
    "cab-4x8-bass.jpg",
    "cab-6x10-bass-a.png",
    "cab-6x10-bass.jpg",
    "cab-6x10-twang-a.png",
    "cab-6x10-twang.jpg",
    "cab-8x12-tall-stack-a.png",
    "cab-8x12-tall-stack.jpg",
    "cab-1x12-boutique-a.png",
    "cab-1x12-boutique.jpg",
    "cab-1x12-british-combo-a.png",
    "cab-1x12-british-combo.jpg",
    "cab-1x12-closed-modern-a.png",
    "cab-1x12-closed-modern.jpg",
    "cab-1x12-ported-fusion-a.png",
    "cab-1x12-ported-fusion.jpg",
    "cab-1x12-tweed-a.png",
    "cab-1x12-tweed.jpg",
    "cab-1x15-bass-a.png",
    "cab-1x15-bass.jpg",
    "cab-1x15-vintage-a.png",
    "cab-1x15-vintage.jpg",
    "cab-1x18-bass-a.png",
    "cab-1x18-bass.jpg",
    "cab-1x6-lo-fi-a.png",
    "cab-1x6-lo-fi.jpg",
    "cab-1x8-practice-a.png",
    "cab-1x8-practice.jpg",
    "cab-2-mask.png",
    "cab-2x10-bass-a.png",
    "cab-2x10-bass.jpg",
    "cab-2x10-black-panel-a.png",
    "cab-2x10-black-panel.jpg",
    "cab-2x10-tweed-a.png",
    "cab-2x10-tweed.jpg",
    "cab-2x12-british-25-open-a.png",
    "cab-2x12-british-25-open.jpg",
    "cab-2x12-citrus-closed-a.png",
    "cab-2x12-citrus-closed.jpg",
    "cab-2x12-closed-british-a.png",
    "cab-2x12-closed-british.jpg",
    "cab-2x12-jazz-clean-a.png",
    "cab-2x12-jazz-clean.jpg",
    "cab-2x12-open-chime-a.png",
    "cab-2x12-open-chime.jpg",
    "cab-2x12-silver-panel-a.png",
    "cab-2x12-silver-panel.jpg",
    "cab-2x12-slanted-boutique-a.png",
    "cab-2x12-slanted-boutique.jpg",
    "cab-4-mask.png",
    "cab-4a-mask.png",
    "cab-4x10-bass-a.png",
    "cab-4x10-bass-horn-a.png",
    "cab-4x10-bass-horn.jpg",
    "cab-4x10-bass.jpg",
    "cab-4x10-black-panel-a.png",
    "cab-4x10-black-panel.jpg",
    "cab-4x10-closed-british-a.png",
    "cab-4x10-closed-british.jpg",
    "cab-4x10-tweed-a.png",
    "cab-4x10-tweed.jpg",
    "cab-4x12-british-25-a.png",
    "cab-4x12-british-25.jpg",
    "cab-4x12-british-30-a.png",
    "cab-4x12-british-30.jpg",
    "cab-4x12-british-65-a.png",
    "cab-4x12-british-65.jpg",
    "cab-4x12-british-75-a.png",
    "cab-4x12-british-75.jpg",
    "cab-4x12-chime-closed-a.png",
    "cab-4x12-chime-closed.jpg",
    "cab-4x12-citrus-a.png",
    "cab-4x12-citrus.jpg",
    "cab-4x12-german-modern-a.png",
    "cab-4x12-german-modern.jpg",
    "cab-4x12-metal-tight-a.png",
    "cab-4x12-metal-tight.jpg",
    "cab-4x12-open-back-a.png",
    "cab-4x12-open-back.jpg",
    "cab-4x12-oversize-modern-a.png",
    "cab-4x12-oversize-modern.jpg",
    "cab-4x12-slanted-boutique-a.png",
    "cab-4x12-slanted-boutique.jpg",
    "cab-4x12-vintage-60-a.png",
    "cab-4x12-vintage-60.jpg",
    "cab-8x10-bass-modern-a.png",
    "cab-8x10-bass-modern.jpg",
    "cab-8x10-bass-vintage-a.png",
    "cab-8x10-bass-vintage.jpg",
    "cab-british-1.jpg",
    "cab-british-2.jpg",
    "cab-british-4.jpg",
    "cab-british-4a.jpg",
    "cab-fender-1.jpg",
    "cab-fender-2.jpg",
    "cab-fender-4.jpg",
    "cab-mesa-1.jpg",
    "cab-mesa-2.jpg",
    "cab-mesa-4.jpg",
    "cab-orange-1.jpg",
    "cab-orange-2.jpg",
    "cab-orange-4.jpg",
    "cab-plain-1.jpg",
    "cab-plain-2.jpg",
    "cab-plain-4.jpg",
    "cab-vox-1.jpg",
    "cab-vox-2.jpg",
    "cable-l.png",
    "cable-r.png",
    "case-a.png",
    "case.jpg",
    "cassette.png",
    "cast-a.png",
    "cast.jpg",
    "cheek.png",
    "club-lamps.jpg",
    "club.jpg",
    "combo-a.png",
    "driver.jpg",
    "fader-h.png",
    "fader.png",
    "floor-lamps.jpg",
    "floor.jpg",
    "foot-down.png",
    "foot-up.png",
    "handle.png",
    "haze-box-a.png",
    "haze-box.jpg",
    "haze-deck.jpg",
    "haze-glass.jpg",
    "head-a.png",
    "head-acoustic.jpg",
    "head-bass.jpg",
    "head-brown.jpg",
    "head-capture.jpg",
    "head-clean.jpg",
    "head-crunch.jpg",
    "head-haze.jpg",
    "head-lead.jpg",
    "head-modern.jpg",
    "head-pushed.jpg",
    "knob-black.pak",
    "knob-cream.pak",
    "knob-gold.pak",
    "knob-silver.pak",
    "lamp-blue.png",
    "lamp-green.png",
    "lamp-off.png",
    "lamp-red.png",
    "lamp-yellow.png",
    "mic.png",
    "pad-light.png",
    "pad.png",
    "panel-a.png",
    "panel.jpg",
    "room.jpg",
    "rubber.png",
    "screw.png",
    "script.png",
    "slide-off.png",
    "slide-on.png",
    "socket.png",
    "stack-acoustic.jpg",
    "stack-bass.jpg",
    "stack-brown.jpg",
    "stack-capture.jpg",
    "stack-clean.jpg",
    "stack-crunch.jpg",
    "stack-lead.jpg",
    "stack-modern.jpg",
    "stack-pushed.jpg",
    "stomp-down.png",
    "stomp-up.png",
    "strip.jpg",
    "waves.jpg",
    "head-acoustic-piezo-cure.jpg",
    "head-acoustic-stage.jpg",
    "head-acoustic-valve.jpg",
    "head-bass-black-panel.jpg",
    "head-bass-british-hundred.jpg",
    "head-bass-california.jpg",
    "head-bass-citrus.jpg",
    "head-bass-clear-stage.jpg",
    "head-bass-featherweight.jpg",
    "head-bass-flip-top.jpg",
    "head-bass-fridge-blue.jpg",
    "head-bass-fridge-hundreds.jpg",
    "head-bass-grind-transistor.jpg",
    "head-bass-slap-transistor.jpg",
    "head-bass-studio-valve.jpg",
    "head-bass-tweed.jpg",
    "head-black-panel-eighty-five.jpg",
    "head-black-panel-forty.jpg",
    "head-black-panel-twelve.jpg",
    "head-black-panel-twenty-two.jpg",
    "head-block-letter-lead.jpg",
    "head-block-letter-rhythm.jpg",
    "head-block-letter-third.jpg",
    "head-blonde-forty.jpg",
    "head-boutique-class-a.jpg",
    "head-boutique-clean.jpg",
    "head-boutique-harbour.jpg",
    "head-boutique-rocket.jpg",
    "head-boutique-singing-lead.jpg",
    "head-boutique-thirty-eight.jpg",
    "head-british-blues-combo.jpg",
    "head-british-eighteen.jpg",
    "head-british-eighties-channel.jpg",
    "head-british-fifty.jpg",
    "head-british-forty-five.jpg",
    "head-british-hundred-linked.jpg",
    "head-british-hundred-treble.jpg",
    "head-british-hundred.jpg",
    "head-british-master-fifty.jpg",
    "head-british-master-hundred.jpg",
    "head-british-nineties.jpg",
    "head-british-silver-anniversary.jpg",
    "head-british-triple-channel.jpg",
    "head-british-twenty.jpg",
    "head-british-valve-state.jpg",
    "head-brown-panel-eighteen.jpg",
    "head-brown-panel-forty.jpg",
    "head-california-clean.jpg",
    "head-california-crooner.jpg",
    "head-california-four-lead.jpg",
    "head-california-one-lead.jpg",
    "head-california-twenty-five.jpg",
    "head-california-two-lead.jpg",
    "head-chime-fifteen.jpg",
    "head-chime-fifty.jpg",
    "head-chime-hundred.jpg",
    "head-chime-ten.jpg",
    "head-chime-thirty-treble.jpg",
    "head-chime-thirty.jpg",
    "head-chorus-transistor.jpg",
    "head-citrus-cascade.jpg",
    "head-citrus-eighty.jpg",
    "head-citrus-hundred-twenty.jpg",
    "head-citrus-thirty.jpg",
    "head-citrus-tiny.jpg",
    "head-clear-stage-fifty.jpg",
    "head-clear-stage-hundred.jpg",
    "head-delta-catalogue.jpg",
    "head-eastern-valve.jpg",
    "head-festival-hundred-twenty.jpg",
    "head-filter-sixty.jpg",
    "head-fusion-hundred.jpg",
    "head-fuzzed-stack.jpg",
    "head-german-blue.jpg",
    "head-german-inferno.jpg",
    "head-german-red.jpg",
    "head-german-wild.jpg",
    "head-germanium-combo.jpg",
    "head-jazz-transistor.jpg",
    "head-liquid-lead.jpg",
    "head-midlands-hundred.jpg",
    "head-modded-british-cascade.jpg",
    "head-modded-british-hot.jpg",
    "head-modded-british.jpg",
    "head-nordic-saw.jpg",
    "head-octal-jazz.jpg",
    "head-pocket-transistor.jpg",
    "head-precision-chug.jpg",
    "head-precision-lead.jpg",
    "head-purple-two-hundred.jpg",
    "head-radio-valve.jpg",
    "head-rectified-orange.jpg",
    "head-rectified-red.jpg",
    "head-rectified-stage.jpg",
    "head-red-stripe-lead.jpg",
    "head-silver-panel-hundred.jpg",
    "head-snake-fifty.jpg",
    "head-snake-hundred.jpg",
    "head-steel-hundred.jpg",
    "head-student-reverb.jpg",
    "head-surf-tower.jpg",
    "head-swamp-tremor.jpg",
    "head-tape-preamp.jpg",
    "head-tar-valve.jpg",
    "head-transistor-cube.jpg",
    "head-transistor-groove.jpg",
    "head-transistor-stack.jpg",
    "head-transistor-texas.jpg",
    "head-tweed-eighty.jpg",
    "head-tweed-fifteen.jpg",
    "head-tweed-five.jpg",
    "head-tweed-forty.jpg",
    "head-velvet-blue.jpg",
    "head-velvet-clean.jpg",
    "head-velvet-crusher.jpg",
    "head-velvet-red.jpg",
    "head-village-hall-pa.jpg",
    "stack-bass-black-panel.jpg",
    "stack-bass-british-hundred.jpg",
    "stack-bass-california.jpg",
    "stack-bass-citrus.jpg",
    "stack-bass-clear-stage.jpg",
    "stack-bass-featherweight.jpg",
    "stack-bass-flip-top.jpg",
    "stack-bass-fridge-blue.jpg",
    "stack-bass-fridge-hundreds.jpg",
    "stack-bass-grind-transistor.jpg",
    "stack-bass-slap-transistor.jpg",
    "stack-bass-studio-valve.jpg",
    "stack-bass-tweed.jpg",
    "stack-block-letter-lead.jpg",
    "stack-block-letter-rhythm.jpg",
    "stack-block-letter-third.jpg",
    "stack-blonde-forty.jpg",
    "stack-boutique-clean.jpg",
    "stack-boutique-harbour.jpg",
    "stack-boutique-rocket.jpg",
    "stack-boutique-singing-lead.jpg",
    "stack-british-eighties-channel.jpg",
    "stack-british-fifty.jpg",
    "stack-british-forty-five.jpg",
    "stack-british-hundred-linked.jpg",
    "stack-british-hundred-treble.jpg",
    "stack-british-hundred.jpg",
    "stack-british-master-fifty.jpg",
    "stack-british-master-hundred.jpg",
    "stack-british-nineties.jpg",
    "stack-british-silver-anniversary.jpg",
    "stack-british-triple-channel.jpg",
    "stack-british-twenty.jpg",
    "stack-california-four-lead.jpg",
    "stack-california-twenty-five.jpg",
    "stack-california-two-lead.jpg",
    "stack-chime-fifty.jpg",
    "stack-chime-hundred.jpg",
    "stack-chime-thirty-treble.jpg",
    "stack-citrus-cascade.jpg",
    "stack-citrus-eighty.jpg",
    "stack-citrus-hundred-twenty.jpg",
    "stack-citrus-thirty.jpg",
    "stack-citrus-tiny.jpg",
    "stack-clear-stage-fifty.jpg",
    "stack-clear-stage-hundred.jpg",
    "stack-eastern-valve.jpg",
    "stack-festival-hundred-twenty.jpg",
    "stack-fusion-hundred.jpg",
    "stack-fuzzed-stack.jpg",
    "stack-german-blue.jpg",
    "stack-german-inferno.jpg",
    "stack-german-red.jpg",
    "stack-german-wild.jpg",
    "stack-liquid-lead.jpg",
    "stack-midlands-hundred.jpg",
    "stack-modded-british-cascade.jpg",
    "stack-modded-british-hot.jpg",
    "stack-modded-british.jpg",
    "stack-nordic-saw.jpg",
    "stack-precision-chug.jpg",
    "stack-precision-lead.jpg",
    "stack-purple-two-hundred.jpg",
    "stack-rectified-orange.jpg",
    "stack-rectified-red.jpg",
    "stack-rectified-stage.jpg",
    "stack-red-stripe-lead.jpg",
    "stack-snake-fifty.jpg",
    "stack-snake-hundred.jpg",
    "stack-surf-tower.jpg",
    "stack-tape-preamp.jpg",
    "stack-tar-valve.jpg",
    "stack-transistor-groove.jpg",
    "stack-transistor-stack.jpg",
    "stack-transistor-texas.jpg",
    "stack-velvet-blue.jpg",
    "stack-velvet-clean.jpg",
    "stack-velvet-crusher.jpg",
    "stack-velvet-red.jpg",
    "stack-village-hall-pa.jpg",
);

/// Room around a body for its shadow (bodies.py).
const MARGIN: usize = 72;
/// Rows of an amp picture above its front: the top, seen from slightly above.
const CROWN: usize = 44;
/// Decoded originals are dropped this long after the last new picture.
const IDLE: Duration = Duration::from_millis(1500);
/// Finished pictures that are kept, in bytes: at least this, and three backdrops. Bindings ask
/// again whenever something they depend on was set, so what is on the screen has to fit. It is
/// shared with the screen; only what left it costs memory.
const KEEP: usize = 5 << 20;
/// Decoded originals that wait for the next picture, in bytes.
const ORIGINALS: usize = 12 << 20;

/// Interleaved 8 bit picture: 1 grey, 3 RGB, 4 premultiplied RGBA.
#[derive(Clone, PartialEq, Debug)]
struct Pic {
    w: usize,
    h: usize,
    n: usize,
    px: Vec<u8>,
}

impl Pic {
    fn new(w: usize, h: usize, n: usize) -> Self {
        Pic {
            w,
            h,
            n,
            px: vec![0; w * h * n],
        }
    }

    fn at(&self, x: usize, y: usize) -> &[u8] {
        let o = (y * self.w + x) * self.n;
        &self.px[o..o + self.n]
    }

    fn image(self) -> Image {
        let (w, h) = (self.w as u32, self.h as u32);
        if self.n == 3 {
            Image::from_rgb8(SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(
                &self.px, w, h,
            ))
        } else {
            Image::from_rgba8_premultiplied(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                &self.px, w, h,
            ))
        }
    }

    /// Resized with a triangle filter as wide as the reduction, so that cloth and hairlines do not
    /// turn into moire.
    fn scaled(&self, w: usize, h: usize) -> Pic {
        let (w, h) = (w.max(1), h.max(1));
        if (w, h) == (self.w, self.h) {
            return self.clone();
        }
        let n = self.n;
        let across = weights(self.w, w);
        // Lines of the source that are resized already; only those under the filter are kept, a
        // whole backdrop of them would take tens of megabytes.
        let mut lines: VecDeque<Vec<f32>> = VecDeque::new();
        let mut first = 0;
        let mut out = Pic::new(w, h, n);
        let mut sum = vec![0f32; w * n];
        for ((from, ws), o) in weights(self.h, h)
            .iter()
            .zip(out.px.chunks_exact_mut(w * n))
        {
            let mut spare = Vec::new();
            while first < *from && !lines.is_empty() {
                spare = lines.pop_front().unwrap();
                first += 1;
            }
            first = first.max(*from);
            while lines.len() < ws.len() {
                let y = first + lines.len();
                let row = &self.px[y * self.w * n..(y + 1) * self.w * n];
                let mut line = std::mem::take(&mut spare);
                line.clear();
                line.resize(w * n, 0.0);
                for ((from, ws), o) in across.iter().zip(line.chunks_exact_mut(n)) {
                    for (k, src) in ws.iter().zip(row[from * n..].chunks_exact(n)) {
                        for (o, s) in o.iter_mut().zip(src) {
                            *o += k * *s as f32;
                        }
                    }
                }
                lines.push_back(line);
            }
            sum.fill(0.0);
            for (k, src) in ws.iter().zip(&lines) {
                for (l, s) in sum.iter_mut().zip(src) {
                    *l += k * s;
                }
            }
            for (o, l) in o.iter_mut().zip(&sum) {
                *o = (l + 0.5) as u8;
            }
        }
        out
    }

    /// `over` laid on this RGBA picture with its upper left corner at (x, y), parts may hang out.
    fn stamp(&mut self, over: &Pic, x: i32, y: i32) {
        for sy in 0..over.h as i32 {
            let ty = y + sy;
            if ty < 0 || ty >= self.h as i32 {
                continue;
            }
            for sx in 0..over.w as i32 {
                let tx = x + sx;
                if tx < 0 || tx >= self.w as i32 {
                    continue;
                }
                let s = over.at(sx as usize, sy as usize);
                let a = 255 - s[3] as u32;
                let o = (ty as usize * self.w + tx as usize) * 4;
                for (d, s) in self.px[o..o + 4].iter_mut().zip(s) {
                    *d = (*s as u32 + (*d as u32 * a + 127) / 255).min(255) as u8;
                }
            }
        }
    }

    /// The part from (x, y) of the given size.
    fn part(&self, x: usize, y: usize, w: usize, h: usize) -> Pic {
        let mut out = Pic::new(w, h, self.n);
        for (j, row) in out.px.chunks_exact_mut(w * self.n).enumerate() {
            let o = ((y + j) * self.w + x) * self.n;
            row.copy_from_slice(&self.px[o..o + w * self.n]);
        }
        out
    }

    /// Resampled along both axes with [`Axis`] maps.
    fn cut(&self, xs: &[At], ys: &[At]) -> Pic {
        let mut out = Pic::new(xs.len(), ys.len(), self.n);
        let mut o = 0;
        for y in ys {
            for x in xs {
                for c in 0..self.n {
                    out.px[o] = self.mix(x, y, c);
                    o += 1;
                }
            }
        }
        out
    }

    fn mix(&self, x: &At, y: &At, c: usize) -> u8 {
        let p = |x: u32, y: u32| self.px[(y as usize * self.w + x as usize) * self.n + c] as u32;
        if x.t == 0 && y.t == 0 {
            return p(x.a, y.a) as u8;
        }
        let row = |y: u32| p(x.a, y) * (256 - x.t) + p(x.b, y) * x.t;
        ((row(y.a) * (256 - y.t) + row(y.b) * y.t + 32768) >> 16) as u8
    }
}

/// For every pixel of the result the first source pixel and the weights of a run from there.
fn weights(from: usize, to: usize) -> Vec<(usize, Vec<f32>)> {
    let ratio = from as f32 / to as f32;
    let reach = ratio.max(1.0);
    (0..to)
        .map(|i| {
            let c = (i as f32 + 0.5) * ratio - 0.5;
            let a = (c - reach).ceil().max(0.0) as usize;
            let b = ((c + reach).floor() as usize).min(from - 1);
            let mut w: Vec<f32> = (a..=b.max(a))
                .map(|x| (1.0 - (x as f32 - c).abs() / reach).max(0.0))
                .collect();
            let sum: f32 = w.iter().sum();
            if sum > 0.0 {
                w.iter_mut().for_each(|v| *v /= sum);
            } else {
                let even = 1.0 / w.len() as f32;
                w.fill(even);
            }
            (a, w)
        })
        .collect()
}

/// Where one pixel of a cut picture comes from: `a` and `b` mixed, `t` of 256 parts of `b`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct At {
    a: u32,
    b: u32,
    t: u32,
}

/// Fits `len` source pixels starting at `from` into `want`. Shorter: a strip is taken out at
/// `cut` (a share of the length) and the two sides fade into each other over `soft` pixels.
/// Longer: `ends` pixels stay as they are and the middle is stretched.
fn axis(from: usize, len: usize, want: usize, cut: f32, soft: usize, ends: usize) -> Vec<At> {
    let from = from as u32;
    if want <= len {
        let gone = len - want;
        let at = (want as f32 * cut) as i32;
        let soft = (soft as i32).min(at).min(want as i32 - at).max(1);
        (0..want as i32)
            .map(|x| {
                let t = ((x - at + soft) * 256 / (2 * soft)).clamp(0, 256) as u32;
                let a = from + x as u32;
                let b = a + gone as u32;
                match t {
                    _ if gone == 0 => At { a, b: a, t: 0 },
                    0 => At { a, b: a, t: 0 },
                    256 => At { a: b, b, t: 0 },
                    t => At { a, b, t },
                }
            })
            .collect()
    } else {
        let ends = ends.min(len / 2 - 1);
        let k = (len - 2 * ends - 1) as f32 / (want - 2 * ends - 1) as f32;
        (0..want)
            .map(|x| {
                if x < ends {
                    let a = from + x as u32;
                    At { a, b: a, t: 0 }
                } else if x >= want - ends {
                    let a = from + (x - (want - len)) as u32;
                    At { a, b: a, t: 0 }
                } else {
                    let p = ends as f32 + (x - ends) as f32 * k;
                    let a = p as u32;
                    At {
                        a: from + a,
                        b: from + (a + 1).min(len as u32 - 1),
                        t: ((p - a as f32) * 256.0) as u32,
                    }
                }
            })
            .collect()
    }
}

/// How wide the two halves of an amp fade into each other. Weave, bars and slots repeat every
/// 40 px: when whole repeats are taken out they cover each other, and a wide fade hides that the
/// light of the halves differs.
fn seam(len: usize, want: usize) -> usize {
    if len.saturating_sub(want).is_multiple_of(40) {
        200
    } else {
        8
    }
}

fn decode_jpg(bytes: &[u8]) -> Pic {
    let mut d = zune_jpeg::JpegDecoder::new(std::io::Cursor::new(bytes));
    let px = d.decode().expect("jpeg");
    let i = d.info().expect("jpeg header");
    let (w, h) = (i.width as usize, i.height as usize);
    Pic {
        w,
        h,
        n: px.len() / (w * h),
        px,
    }
}

/// Name of the picture of a stock cabinet (blender/cabs.py), none for the cabinet of a family.
fn stock_picture(look: &GearLook) -> Option<String> {
    let i = usize::try_from(look.art - crate::app::STOCK_CAB).ok()?;
    let name = haze_dsp::stock::CABINETS.get(i)?.name.to_lowercase();
    let words = name.split(|c: char| !c.is_ascii_alphanumeric());
    Some(format!("cab-{}", words.collect::<Vec<_>>().join("-")))
}

/// Front of a cabinet in px: its picture without the room around it and the top.
fn front(look: &GearLook) -> CabFront {
    let (w, h) = match (stock_picture(look), look.shape) {
        (Some(name), _) => {
            let bytes = asset(&format!("{name}.jpg"));
            let mut d = zune_jpeg::JpegDecoder::new(std::io::Cursor::new(bytes));
            d.decode_headers().expect("jpeg header");
            let i = d.info().expect("jpeg header");
            (i.width as i32 - 48, i.height as i32 - 48 - 40)
        }
        (None, 1) => (640, 568),
        (None, 2) => (768, 512),
        _ => (680, 660),
    };
    CabFront { w, h }
}

/// The front of a stock cabinet and the bytes of its picture.
#[cfg(test)]
pub(crate) fn stock_front(look: &GearLook) -> (CabFront, &'static [u8]) {
    let name = stock_picture(look).expect("a stock cabinet");
    asset(&format!("{name}-a.png"));
    (front(look), asset(&format!("{name}.jpg")))
}

/// PNG to grey, RGB or premultiplied RGBA.
fn decode_png(bytes: &[u8]) -> Pic {
    let mut r = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .expect("png");
    let mut px = vec![0; r.output_buffer_size().expect("png size")];
    let i = r.next_frame(&mut px).expect("png data");
    px.truncate(i.buffer_size());
    let n = i.color_type.samples();
    if n == 4 {
        for p in px.as_chunks_mut::<4>().0 {
            let a = p[3] as u32;
            for c in &mut p[..3] {
                *c = ((*c as u32 * a + 127) / 255) as u8;
            }
        }
    }
    Pic {
        w: i.width as usize,
        h: i.height as usize,
        n,
        px,
    }
}

fn with_alpha(rgb: &Pic, alpha: &Pic) -> Pic {
    let mut out = Pic::new(rgb.w, rgb.h, 4);
    for ((o, c), a) in out
        .px
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(rgb.px.as_chunks::<3>().0)
        .zip(&alpha.px)
    {
        for (o, c) in o.iter_mut().zip(c) {
            *o = ((*c as u32 * *a as u32 + 127) / 255) as u8;
        }
        o[3] = *a;
    }
    out
}

type Lin = [f32; 3];

fn lin(c: slint::Color) -> Lin {
    let f = |v: u8| (v as f32 / 255.0).powf(2.2);
    [f(c.red()), f(c.green()), f(c.blue())]
}

fn blend(a: Lin, b: Lin, t: f32) -> Lin {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// Linear light to a screen value: a straight line that bends over near white.
struct Tone(Vec<u8>);

impl Tone {
    const TOP: f32 = 2.5;
    fn new() -> Self {
        Tone(
            (0..4096)
                .map(|i| {
                    let v = i as f32 / 4095.0 * Self::TOP;
                    // more steps in the shadows: the index is the square root
                    let v = v * v / Self::TOP;
                    let v = if v < 0.7 {
                        v
                    } else {
                        0.7 + 0.3 * (1.0 - (-(v - 0.7) / 0.3).exp())
                    };
                    (v.powf(1.0 / 2.2) * 255.0 + 0.5) as u8
                })
                .collect(),
        )
    }

    fn get(&self, v: f32) -> u8 {
        let i = (v.max(0.0) / Self::TOP).sqrt() * 4095.0;
        self.0[(i as usize).min(4095)]
    }
}

/// A body whose colours are free: layers of light above each other in a grey picture, square
/// roots with 1.0 at half scale, the gloss last at full scale; beside it silhouette and shadow.
struct Layers<'a> {
    light: &'a Pic,
    shape: &'a Pic,
    count: usize,
    /// exposure
    gain: f32,
}

impl Layers<'_> {
    /// `paint(x, y, layer)` is the colour under the light of that layer.
    fn paint(
        &self,
        tone: &Tone,
        xs: &[At],
        ys: &[At],
        paint: impl Fn(usize, usize, usize) -> Lin,
    ) -> Pic {
        let h = self.light.h / self.count;
        let down = |y: &At, i: usize| At {
            a: y.a + (i * h) as u32,
            b: y.b + (i * h) as u32,
            t: y.t,
        };
        let square = |v: u8| (v as f32 / 255.0).powi(2);
        let mut out = Pic::new(xs.len(), ys.len(), 4);
        let mut px = out.px.as_chunks_mut::<4>().0.iter_mut();
        for (j, y) in ys.iter().enumerate() {
            let rows: Vec<At> = (0..self.count).map(|i| down(y, i)).collect();
            let shadow = down(y, 1);
            for (i, x) in xs.iter().enumerate() {
                let o = px.next().unwrap();
                let cover = self.shape.mix(x, y, 0) as u32;
                let shade = self.shape.mix(x, &shadow, 0) as u32;
                if cover > 0 {
                    let gloss = square(self.light.mix(x, &rows[self.count - 1], 0));
                    let mut c = [gloss; 3];
                    for (l, row) in rows[..self.count - 1].iter().enumerate() {
                        let d = 2.0 * square(self.light.mix(x, row, 0));
                        if d > 0.0005 {
                            let p = paint(i, j, l);
                            for (c, p) in c.iter_mut().zip(p) {
                                *c += d * p;
                            }
                        }
                    }
                    // the lamps of the studio are a little warm
                    for ((o, c), warm) in o.iter_mut().zip(c).zip([1.03, 1.0, 0.95]) {
                        *o = ((tone.get(c * warm * self.gain) as u32 * cover + 127) / 255) as u8;
                    }
                }
                o[3] = (cover + (255 - cover) * shade / 255) as u8;
            }
        }
        out
    }
}

/// 1 inside, 0 outside, soft over one pixel. `d` is the distance, negative inside.
fn inside(d: f32) -> f32 {
    (0.5 - d).clamp(0.0, 1.0)
}

/// Distance to a rounded rectangle from (x0, y0) to (x1, y1).
fn rounded(x: f32, y: f32, b: [f32; 4], r: f32) -> f32 {
    let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let qx = (x - cx).abs() - (b[2] - b[0]) / 2.0 + r;
    let qy = (y - cy).abs() - (b[3] - b[1]) / 2.0 + r;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

/// The two colours of a body and how they lie on it.
#[derive(Clone, Copy)]
struct Paint {
    hue: Lin,
    trim: Lin,
    pat: i32,
    w: f32,
    h: f32,
    /// the part with the footswitch: its height, or its width when it is on the right
    foot: f32,
    side: bool,
    /// thickness of stripes and frames against the ones of the stage
    pen: f32,
    /// darker ends of rack panels, their width
    ears: f32,
}

/// Where the interface has a graphic on the left and the switch on the right, a corner in the
/// second colour lies on the left.
const SASH: f32 = 180.0;

impl Paint {
    fn at(&self, x: f32, y: f32) -> Lin {
        let (w, h, p) = (self.w, self.h, self.pen);
        let edge = if self.side {
            w - self.foot
        } else {
            h - self.foot
        };
        let along = if self.side { x } else { y };
        let k = match self.pat {
            1 => inside(along - edge),
            2 => {
                // a corner in the second colour
                let (sw, sh) = if self.ears > 0.0 {
                    (SASH * p, h * 0.45)
                } else if self.side {
                    (self.foot, h * 0.3)
                } else {
                    (w * 0.46, self.foot)
                };
                let x = if self.ears > 0.0 {
                    w + self.ears - x
                } else {
                    x
                };
                let (u, v) = ((x - (w - sw)) / sw, (y - (h - sh)) / sh);
                inside((1.0 - u - v) * sw.min(sh) * 0.7)
            }
            3 => {
                // beside the ears of a rack panel
                let x = if self.ears > 0.0 {
                    x - self.ears + 31.0 * p
                } else {
                    x
                };
                let a = (x - 39.5 * p).abs() - 4.5 * p;
                let b = (x - 50.0 * p).abs() - 2.0 * p;
                inside(a.min(b))
            }
            4 => {
                let d = rounded(x, y, [7.5 * p, 7.5 * p, w - 7.5 * p, h - 7.5 * p], 15.0 * p);
                inside(d.abs() - 1.5 * p)
            }
            _ => 0.0,
        };
        let mut c = blend(self.hue, self.trim, k);
        if self.pat == 1 {
            // paint edge
            let groove = inside((along - edge).abs() - 0.6 * p);
            c = blend(c, [0.0; 3], 0.5 * groove);
        }
        if self.ears > 0.0 {
            let d = x.min(w - x) - self.ears;
            c = blend(c, c.map(|v| v * 0.62), inside(d));
        }
        c
    }
}

fn combo(voice: i32) -> bool {
    crate::amp_look::look(voice).combo
}

/// Everything a finished picture depends on.
#[derive(Clone, PartialEq, Debug)]
struct Key {
    what: &'static str,
    n: [i32; 8],
    look: Option<GearLook>,
}

#[derive(Default)]
struct Store {
    originals: Vec<(String, Rc<Pic>)>,
    done: VecDeque<(Key, Image, usize)>,
    tone: Option<Rc<Tone>>,
    /// size of the backdrop on the screen
    backdrop: usize,
    idle: Timer,
}

impl Store {
    fn tone(&mut self) -> Rc<Tone> {
        self.tone
            .get_or_insert_with(|| Rc::new(Tone::new()))
            .clone()
    }

    /// A decoded original.
    fn pic(&mut self, name: &str) -> Rc<Pic> {
        if let Some((_, p)) = self.originals.iter().find(|(n, _)| n == name) {
            return p.clone();
        }
        let bytes = asset(name);
        let p = Rc::new(if name.ends_with(".jpg") {
            decode_jpg(bytes)
        } else {
            decode_png(bytes)
        });
        self.originals.push((name.into(), p.clone()));
        p
    }

    /// Drops the backdrops, which are large and serve one picture, and the oldest of the rest.
    fn forget(&mut self) {
        self.originals.retain(|(_, p)| p.px.len() < 5 << 20);
        let mut sum: usize = self.originals.iter().map(|(_, p)| p.px.len()).sum();
        while sum > ORIGINALS {
            sum -= self.originals.remove(0).1.px.len();
        }
    }

    fn knob(&mut self, finish: &str, frame: usize) -> Rc<Pic> {
        let name = format!("knob-{finish}.pak");
        let id = format!("{name}/{frame}");
        if let Some((_, p)) = self.originals.iter().find(|(n, _)| *n == id) {
            return p.clone();
        }
        let b = asset(&name);
        let word = |i: usize| u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap()) as usize;
        let count = word(0);
        let k = 2 * frame.min(count - 1);
        let start = 4 + 8 * count + (0..k).map(|i| word(i + 1)).sum::<usize>();
        let (rgb, alpha) = (word(k + 1), word(k + 2));
        let rgb_bytes = &b[start..start + rgb];
        let alpha_bytes = &b[start + rgb..start + rgb + alpha];
        let p = Rc::new(with_alpha(&decode_jpg(rgb_bytes), &decode_png(alpha_bytes)));
        // a turn of a knob visits many positions: the last few are enough
        let held = self
            .originals
            .iter()
            .filter(|(n, _)| n.starts_with("knob"))
            .count();
        if held > 8 {
            let i = self
                .originals
                .iter()
                .position(|(n, _)| n.starts_with("knob"));
            self.originals.remove(i.unwrap());
        }
        self.originals.push((id, p.clone()));
        p
    }

    fn layers(&mut self, name: &str) -> (Rc<Pic>, Rc<Pic>) {
        (
            self.pic(&format!("{name}.jpg")),
            self.pic(&format!("{name}-a.png")),
        )
    }

    /// Painted enclosure of `w` x `h` px with `m` px around it, [`MARGIN`] at most.
    fn body(&mut self, base: &str, w: usize, h: usize, m: usize, p: Paint) -> Pic {
        let (light, shape) = self.layers(base);
        let l = Layers {
            light: &light,
            shape: &shape,
            count: 2,
            gain: 0.68,
        };
        let sh = light.h / 2;
        let xs = axis(0, light.w, w + 2 * MARGIN, 0.55, w / 6, MARGIN + 60);
        let ys = axis(
            0,
            sh,
            h + 2 * MARGIN,
            0.62,
            h / 6,
            MARGIN + 60.min(sh / 2 - MARGIN - 2),
        );
        let cut = MARGIN - m;
        let (xs, ys) = (&xs[cut..xs.len() - cut], &ys[cut..ys.len() - cut]);
        l.paint(&self.tone(), xs, ys, |x, y, _| {
            p.at(x as f32 - m as f32 + 0.5, y as f32 - m as f32 + 0.5)
        })
    }

    /// The front measures `w` x `h`; [`CROWN`] rows of the top stand above it.
    fn head(&mut self, voice: i32, w: usize, h: usize, panel: usize) -> Pic {
        let rgb = self.pic(&format!("head-{}.jpg", crate::amp_look::picture(voice)));
        let mask = self.pic(if combo(voice) {
            "combo-a.png"
        } else {
            "head-a.png"
        });
        // frame, upper opening, rail, lower opening, frame
        let grille = h.saturating_sub(panel + 40).max(1);
        let zones = if combo(voice) {
            [(241, panel, 0.5), (340, grille, 0.92)]
        } else {
            [(260, grille, 0.8), (241, panel, 0.5)]
        };
        let xs = axis(0, rgb.w, w, 0.5, seam(rgb.w, w), 80);
        let front = CROWN + 16;
        let mut ys = axis(0, front, front, 0.5, 1, 1);
        ys.extend(axis(front, zones[0].0, zones[0].1, zones[0].2, 6, 30));
        ys.extend(axis(front + zones[0].0, 8, 8, 0.5, 1, 1));
        ys.extend(axis(
            front + 8 + zones[0].0,
            zones[1].0,
            zones[1].1,
            zones[1].2,
            6,
            30,
        ));
        ys.extend(axis(rgb.h - 16, 16, 16, 0.5, 1, 1));
        with_alpha(&rgb.cut(&xs, &ys), &mask.cut(&xs, &ys))
    }

    /// Cabinet with 24 px around it: a stock one, or one of 1, 2 or 4 speakers in the looks of its
    /// family, as gear_look.rs numbers them.
    fn cab(&mut self, look: &GearLook) -> Pic {
        if let Some(name) = stock_picture(look) {
            return with_alpha(
                &self.pic(&format!("{name}.jpg")),
                &self.pic(&format!("{name}-a.png")),
            );
        }
        const FAMILY: [&str; 6] = ["british", "orange", "vox", "fender", "mesa", "plain"];
        let size = match (look.shape, look.pat) {
            (1, _) => "1",
            (2, _) => "2",
            (_, 1) => "4a",
            _ => "4",
        };
        let family = FAMILY[look.art.clamp(0, 5) as usize];
        with_alpha(
            &self.pic(&format!("cab-{family}-{size}.jpg")),
            &self.pic(&format!("cab-{size}-mask.png")),
        )
    }

    fn icon(&mut self, kind: i32, l: &GearLook, w: usize, h: usize) -> Pic {
        let amp = kind == 2 || kind == 4;
        if kind == 3 || kind == 5 {
            let c = self.cab(l);
            // a cabinet keeps its proportions, stands on the lower edge and has its shadow in the
            // room around it
            let k =
                ((w as f32 * 0.85) / (c.w - 48) as f32).min(h as f32 * 0.85 / (c.h - 48) as f32);
            let c = c.scaled((c.w as f32 * k) as usize, (c.h as f32 * k) as usize);
            let mut out = Pic::new(w, h, 4);
            let y = h as f32 - 24.0 * k - 0.075 * h as f32;
            out.stamp(
                &c,
                (w as i32 - c.w as i32) / 2,
                (y - (c.h as f32 - 48.0 * k) - 24.0 * k) as i32,
            );
            return out;
        }
        if kind >= 8 {
            // splitter box
            let look = GearLook {
                hue: slint::Color::from_rgb_u8(0x30, 0x2c, 0x29),
                ..Default::default()
            };
            let (w3, h3, m) = (120, 210, 27);
            let p = Paint {
                hue: lin(look.hue),
                trim: lin(look.hue),
                pat: 0,
                w: 120.0,
                h: 210.0,
                foot: 1.0,
                side: false,
                pen: 1.0,
                ears: 0.0,
            };
            let b = self.body("box", w3, h3, m, p);
            return b.scaled(w, h);
        }
        if amp {
            return self.amp_icon(l.shape).scaled(w, h);
        }
        self.pedal_icon(l).scaled(w, h)
    }

    /// 140 x 90 units and 8 above for the handle, at 840 px.
    fn amp_icon(&mut self, voice: i32) -> Pic {
        const Z: f32 = 6.0;
        let (w, h, panel) = (840usize, 540usize, 146usize);
        let head = self.head(voice, w, h, panel);
        let top = (8.0 * Z) as usize;
        let mut out = Pic::new(w, h + top, 4);
        let handle = self.pic("handle.png");
        out.stamp(&head, 0, (top - CROWN) as i32);
        out.stamp(&handle.scaled(228, 66), 306, top as i32 - 59);
        let y0 = top + if combo(voice) { 16 } else { h - 16 - panel };
        let knobs = match voice {
            0 => 4,
            1 => 6,
            2 | 7 => 5,
            3 | 4 => 6,
            5 | 6 => 7,
            // the others in turn, so that neighbours in a list differ
            8.. if voice != crate::amp_look::HAZE => 4 + voice as usize % 4,
            _ => 3,
        };
        let size = 120;
        let look = crate::amp_look::look(voice);
        let finish = ["silver", "black", "cream", "gold"][look.finish as usize];
        for i in 0..knobs {
            let k = self.knob(finish, [38, 55, 45, 62, 30, 50, 42][i]);
            let x = 16.0 + 808.0 * (0.05 + 0.82 * (i as f32 + 0.5) / knobs as f32);
            out.stamp(
                &k.scaled(size, size),
                x as i32 - size as i32 / 2,
                (y0 + panel / 2) as i32 - size as i32 / 2,
            );
        }
        let lamp = self.pic("lamp-red.png");
        out.stamp(&lamp.scaled(58, 58), 742, (y0 + panel / 2) as i32 - 29);
        out
    }

    /// A pedal or rack unit as `GearIcon` lays it out, at three times its size. Name, graphic and
    /// lamp are the interface's.
    fn pedal_icon(&mut self, l: &GearLook) -> Pic {
        const Z: f32 = 3.0;
        let (uw, uh) = icon_units(l.shape);
        let (w, h) = ((uw * Z) as usize, (uh * Z) as usize);
        let z = |v: f32| (v * Z) as i32;
        let half = if l.shape == 2 && l.knobs > 6 {
            0.42
        } else {
            0.53
        };
        let mut p = Paint {
            hue: lin(l.hue),
            trim: lin(l.trim),
            pat: l.pat,
            w: w as f32,
            h: h as f32,
            foot: h as f32 * half,
            side: false,
            pen: 0.42 * Z / 1.9,
            ears: 0.0,
        };
        let base = match l.shape {
            0 | 4 | 5 => "cast",
            6 | 8 => {
                p.ears = 9.0 * Z;
                "panel"
            }
            _ => "box",
        };
        // 9 units of shadow around the body
        let m = z(9.0) as usize;
        let mut out = self.body(base, w, h, m, p);
        if l.shape == 4 {
            disc(&mut out, m, w);
        }
        let at = |v: f32| z(v) + m as i32;
        let knob = |s: &mut Self, out: &mut Pic, x: f32, y: f32, d: f32, i: usize| {
            let k = s.knob(
                if l.shape >= 6 { "silver" } else { "black" },
                [45, 62, 30, 52, 38, 70, 25, 58][i % 8],
            );
            let px = (d * Z / 0.70) as usize;
            out.stamp(
                &k.scaled(px, px),
                at(x) - px as i32 / 2,
                at(y) - px as i32 / 2,
            );
        };
        let foot = |s: &mut Self, out: &mut Pic, x: f32, y: f32| {
            let f = s.pic("foot-up.png");
            let px = (32.0 * Z) as usize;
            out.stamp(
                &f.scaled(px, px),
                at(x) - px as i32 / 2,
                at(y) - px as i32 / 2,
            );
        };
        let n = l.knobs;
        match l.shape {
            0..=4 => {
                let (n, per, x0, dw, y) = match l.shape {
                    2 => (n.max(1), 6, 3.0, uw - 6.0, 6.0),
                    3 => (n.clamp(1, 2), 4, 3.0, uw - 6.0, 6.0),
                    4 => (n.max(2), 4, 14.0, uw - 28.0, uh * 0.12),
                    _ => (n.max(1), 4, 3.0, uw - 6.0, if n > 4 { 3.0 } else { 6.0 }),
                };
                for (i, (x, y, d)) in dials(n, 0, per, x0, dw, y).into_iter().enumerate() {
                    knob(self, &mut out, x, y, d, i);
                }
                match l.shape {
                    2 => {
                        foot(self, &mut out, uw * 0.2, uh * 0.80);
                        foot(self, &mut out, uw * 0.8, uh * 0.80);
                    }
                    3 => foot(self, &mut out, uw / 2.0, uh * 0.855),
                    4 => foot(self, &mut out, uw / 2.0, uh * 0.82),
                    _ => foot(self, &mut out, uw / 2.0, uh * 0.845),
                }
            }
            5 => {
                let r = self.pic("rubber.png");
                let (rw, rh) = (z(uw - 12.0) as usize, z(uh * 0.70) as usize);
                // ribs run across the treadle
                let xs = axis(0, r.w, rw * 2, 0.5, 6, 40);
                let ys = axis(0, r.h, rh * 2, 0.5, 6, 40);
                out.stamp(&r.cut(&xs, &ys).scaled(rw, rh), at(6.0), at(6.0));
                let b = [
                    at(uw * 0.11) as f32,
                    at(6.0 + uh * 0.23) as f32,
                    at(uw * 0.89) as f32,
                    at(6.0 + uh * 0.47) as f32,
                ];
                fill(&mut out, b, 8.0, [0.012; 3], 1.0);
            }
            6 => {
                for (i, (x, y, d)) in dials(n.clamp(1, 6), 0, 4, uw * 0.44, uw * 0.44, uh * 0.46)
                    .into_iter()
                    .enumerate()
                {
                    knob(self, &mut out, x, y, d, i);
                }
            }
            8 => {
                screen(
                    &mut out,
                    [at(13.0), at(6.0), at(13.0 + uw * 0.46), at(6.0 + uh * 0.50)],
                );
                for (i, (x, y, d)) in dials(n.clamp(1, 6), 1, 3, uw * 0.58, uw * 0.33, 7.0)
                    .into_iter()
                    .enumerate()
                {
                    knob(self, &mut out, x, y, d, i);
                }
            }
            7 => {
                let c = self.pic("cheek.png");
                let ch = z(uh - 1.0) as usize;
                let ys = axis(0, c.h, (ch * 2).min(c.h), 0.5, 20, 40);
                let xs = axis(0, c.w, c.w, 0.5, 1, 1);
                let c = c.cut(&xs, &ys).scaled(z(9.0) as usize, ch);
                out.stamp(&c, at(0.5), at(0.5));
                out.stamp(&c, at(uw - 9.5), at(0.5));
                screen(
                    &mut out,
                    [at(13.0), at(7.0), at(uw - 13.0), at(7.0 + uh * 0.42)],
                );
                for (i, (x, y, d)) in dials(n.clamp(1, 6), 1, 6, 13.0, uw - 26.0, uh * 0.55)
                    .into_iter()
                    .enumerate()
                {
                    knob(self, &mut out, x, y, d, i);
                }
            }
            _ => {
                screen(
                    &mut out,
                    [at(6.0), at(7.0), at(uw - 6.0), at(7.0 + uh * 0.44)],
                );
                let trim = lin(l.trim);
                for i in 0..7 {
                    let x = 6.0 + (uw - 12.0) * (i as f32 + 0.5) / 7.0;
                    let y =
                        7.0 + uh * 0.44 * (0.5 + 0.34 * ((i * 58 + 20) as f32).to_radians().sin());
                    let r = |x0: f32, y0: f32, x1: f32, y1: f32| {
                        [at(x0) as f32, at(y0) as f32, at(x1) as f32, at(y1) as f32]
                    };
                    fill(
                        &mut out,
                        r(x - 1.0, 10.0, x + 1.0, 4.0 + uh * 0.44),
                        2.0,
                        [0.0; 3],
                        0.9,
                    );
                    fill(
                        &mut out,
                        r(x - 4.5, y - 2.0, x + 4.5, y + 5.0),
                        3.0,
                        [0.0; 3],
                        0.45,
                    );
                    // cap: lit from above
                    fill(
                        &mut out,
                        r(x - 4.5, y - 3.0, x + 4.5, y + 3.0),
                        3.0,
                        trim.map(|v| v * 0.45),
                        1.0,
                    );
                    fill(
                        &mut out,
                        r(x - 4.0, y - 2.7, x + 4.0, y + 0.6),
                        2.0,
                        trim,
                        1.0,
                    );
                    fill(
                        &mut out,
                        r(x - 4.0, y - 0.4, x + 4.0, y + 0.4),
                        0.0,
                        [0.02; 3],
                        0.8,
                    );
                }
                foot(self, &mut out, uw / 2.0, uh * 0.845);
            }
        }
        for (x, y) in if matches!(l.shape, 6 | 8) {
            vec![
                (4.5, 6.5),
                (4.5, uh - 6.5),
                (uw - 4.5, 6.5),
                (uw - 4.5, uh - 6.5),
            ]
        } else {
            vec![]
        } {
            let s = self.pic("screw.png");
            let px = z(7.0) as usize;
            out.stamp(
                &s.scaled(px, px),
                at(x) - px as i32 / 2,
                at(y) - px as i32 / 2,
            );
        }
        out
    }

    fn part(&mut self, name: &str, w: usize, h: usize, s: f32) -> Pic {
        // lengths of the originals per unit of the interface
        let q = |v: f32| (v / s).round().max(1.0) as usize;
        match name {
            "badge-brass" | "badge-steel" => {
                let p = self.pic(&format!("{name}.png"));
                // 48 px high plate with 12 px around it
                let k = 72.0 / h as f32;
                let xs = axis(0, p.w, (w as f32 * k) as usize, 0.5, 30, 60);
                let ys = axis(0, p.h, p.h, 0.5, 1, 1);
                p.cut(&xs, &ys).scaled(w, h)
            }
            "case" => {
                let (rgb, a) = (self.pic("case.jpg"), self.pic("case-a.png"));
                let xs = axis(0, rgb.w, q(w as f32), 0.5, 40, 120);
                let ys = axis(0, rgb.h, q(h as f32), 0.5, 2, 120);
                with_alpha(&rgb.cut(&xs, &ys), &a.cut(&xs, &ys)).scaled(w, h)
            }
            "cheek" | "cheek-r" => {
                let p = self.pic("cheek.png");
                let ys = axis(0, p.h, q(2.0 * h as f32), 0.5, 40, 60);
                let mut xs = axis(0, p.w, p.w, 0.5, 1, 1);
                if name == "cheek-r" {
                    xs.reverse();
                }
                p.cut(&xs, &ys).scaled(w, h)
            }
            "rubber" => {
                let p = self.pic("rubber.png");
                let xs = axis(0, p.w, q(w as f32), 0.5, 20, 60);
                let ys = axis(0, p.h, q(h as f32), 0.5, 2, 60);
                p.cut(&xs, &ys).scaled(w, h)
            }
            "driver" => self.pic("driver.jpg").scaled(w, h),
            "mic" => {
                // the picture keeps its shape; the stand below it goes on to the floor
                let p = self.pic("mic.png");
                let mh = w * p.h / p.w;
                let p = p.scaled(w, mh);
                let ys: Vec<At> = (0..h.max(1))
                    .map(|y| y.min(mh - 1) as u32)
                    .map(|a| At { a, b: a, t: 0 })
                    .collect();
                p.cut(&axis(0, w, w, 0.5, 1, 1), &ys)
            }
            // soft shadow on the floor under something heavy
            "ground" => {
                let mut p = Pic::new(w, h, 4);
                for (i, o) in p.px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let x = ((i % w) as f32 + 0.5) / w as f32 * 2.0 - 1.0;
                    let y = ((i / w) as f32 + 0.5) / h as f32 * 2.0 - 1.0;
                    // flat inside, falling off over the height of the picture
                    let e = h as f32 / w as f32;
                    let dx = ((x.abs() - 1.0 + e) / e).max(0.0);
                    let d = (1.0 - dx.hypot(y)).max(0.0);
                    o[3] = (215.0 * d * d * (3.0 - 2.0 * d)) as u8;
                }
                p
            }
            "cable-l" | "cable-r" => {
                let p = self.pic(&format!("{name}.png"));
                // the plug keeps its shape on a wide stage
                let xs = axis(0, p.w, q(w as f32).max(p.w), 0.5, 1, 300);
                let ys = axis(0, p.h, p.h, 0.5, 1, 1);
                p.cut(&xs, &ys).scaled(w, h)
            }
            "strip" => {
                let p = self.pic("strip.jpg");
                let xs = axis(0, p.w, q(w as f32), 0.5, 80, 200);
                let ys = axis(0, p.h, q(h as f32), 0.5, 30, 60);
                p.cut(&xs, &ys).scaled(w, h)
            }
            _ => self.pic(&format!("{name}.png")).scaled(w, h),
        }
    }

    /// The backdrop fills the stage; what does not fit is cut off at the top and the sides.
    /// `up`: how much of the cut goes off the top.
    fn room(&mut self, name: &str, w: usize, h: usize, up: f32) -> Pic {
        let p = self.pic(name);
        let k = (p.w as f32 / w as f32).min(p.h as f32 / h as f32);
        let (cw, ch) = (
            ((w as f32 * k) as usize).clamp(1, p.w),
            ((h as f32 * k) as usize).clamp(1, p.h),
        );
        p.part((p.w - cw) / 2, ((p.h - ch) as f32 * up) as usize, cw, ch)
            .scaled(w, h)
    }

    /// The club of AMP mode with its lamps in `hue`. The light is laid over the house (screen), so
    /// the interface gets one opaque picture.
    fn club(&mut self, hue: slint::Color, w: usize, h: usize) -> Pic {
        let mut p = self.room("club.jpg", w, h, 0.3);
        let lamps = self.room("club-lamps.jpg", w, h, 0.3);
        for (o, l) in p.px.chunks_exact_mut(3).zip(lamps.px.chunks_exact(lamps.n)) {
            screened(o, glow(hue, l[0]));
        }
        p
    }

    /// The boards under a pedal of AMP mode, `light` of its colour on them.
    fn boards(&mut self, hue: slint::Color, w: usize, h: usize) -> Pic {
        let mut p = self.room("floor.jpg", w, h, 0.6);
        let lamps = self.room("floor-lamps.jpg", w, h, 0.6);
        for (o, l) in p.px.chunks_exact_mut(3).zip(lamps.px.chunks_exact(lamps.n)) {
            screened(o, glow(hue, (l[0] as f32 * 0.42) as u8));
        }
        p
    }

    /// Box of a pedal of AMP mode with its deck and its pane, in pixels of the originals, with
    /// `m` px around it. All pedals of the strip have the same one.
    fn haze_box(
        &mut self,
        w: usize,
        h: usize,
        m: usize,
        deck: Option<Area>,
        glass: Option<Area>,
    ) -> Rc<Pic> {
        let id = format!("haze {w} {h} {m} {deck:?} {glass:?}");
        if let Some((_, p)) = self.originals.iter().find(|(n, _)| *n == id) {
            return p.clone();
        }
        let (rgb, shape) = (self.pic("haze-box.jpg"), self.pic("haze-box-a.png"));
        let cut = MARGIN - m;
        let ends = MARGIN + 60;
        let xs = axis(0, rgb.w, w + 2 * MARGIN, 0.55, w / 6, ends);
        let ys = axis(0, rgb.h, h + 2 * MARGIN, 0.62, h / 6, ends);
        let (xs, ys) = (&xs[cut..xs.len() - cut], &ys[cut..ys.len() - cut]);
        let mut out = Pic::new(xs.len(), ys.len(), 4);
        let mut px = out.px.as_chunks_mut::<4>().0.iter_mut();
        for (j, y) in ys.iter().enumerate() {
            let below = At {
                a: y.a + rgb.h as u32,
                b: y.b + rgb.h as u32,
                t: y.t,
            };
            for (i, x) in xs.iter().enumerate() {
                let o = px.next().unwrap();
                let cover = shape.mix(x, y, 0) as u32;
                // with little room around it the shadow ends sooner
                let edge = i.min(j).min(xs.len() - 1 - i).min(ys.len() - 1 - j);
                let shade = shape.mix(x, &below, 0) as u32 * edge.min(m) as u32 / m as u32;
                for (c, o) in o[..3].iter_mut().enumerate() {
                    *o = ((rgb.mix(x, y, c) as u32 * cover + 127) / 255) as u8;
                }
                o[3] = (cover + (255 - cover) * shade / 255) as u8;
            }
        }
        for (name, a) in [("haze-deck.jpg", deck), ("haze-glass.jpg", glass)] {
            let Some(a) = a else { continue };
            let p = self.pic(name);
            let (iw, ih) = (a.w + 2 * RIM, a.h + 2 * RIM);
            let xs = axis(0, p.w, iw, 0.5, iw / 6, 60);
            let ys = axis(0, p.h, ih, 0.5, ih / 6, 60.min(ih / 3));
            for (y, sy) in ys.iter().enumerate() {
                for (x, sx) in xs.iter().enumerate() {
                    let edge = x.min(y).min(iw - 1 - x).min(ih - 1 - y) as u32;
                    // the coat around the opening goes over into the one of the box
                    let k = (edge * 256 / (RIM as u32 - 4)).min(256);
                    let o = ((m + a.y + y - RIM) * out.w + m + a.x + x - RIM) * 4;
                    for c in 0..3 {
                        let d = &mut out.px[o + c];
                        *d = ((*d as u32 * (256 - k) + p.mix(sx, sy, c) as u32 * k) >> 8) as u8;
                    }
                }
            }
        }
        let out = Rc::new(out);
        self.originals.push((id, out.clone()));
        out
    }

    /// Opening of a Practice unit by itself: brushed deck or smoked pane of `w` x `h` with [`RIM`]
    /// px around it, which goes over into the coat of the box under it.
    fn inset(&mut self, glass: bool, w: usize, h: usize) -> Pic {
        let p = self.pic(if glass {
            "haze-glass.jpg"
        } else {
            "haze-deck.jpg"
        });
        let (iw, ih) = (w + 2 * RIM, h + 2 * RIM);
        let xs = axis(0, p.w, iw, 0.5, iw / 6, 60.min(iw / 3));
        let ys = axis(0, p.h, ih, 0.5, ih / 6, 60.min(ih / 3));
        let mut out = Pic::new(iw, ih, 4);
        for (i, o) in out.px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (i % iw, i / iw);
            let edge = x.min(y).min(iw - 1 - x).min(ih - 1 - y);
            // colours are premultiplied
            let k = (edge * 256 / (RIM - 4)).min(255) as u32;
            for (c, o) in o[..3].iter_mut().enumerate() {
                *o = (p.mix(&xs[x], &ys[y], c) as u32 * k / 255) as u8;
            }
            o[3] = k as u8;
        }
        out
    }

    /// Rubber key with [`KEY_RIM`] px of shadow around it, lit from inside in `hue` as bright as
    /// `level` (0..=100).
    fn pad(&mut self, hue: slint::Color, level: u32, w: usize, h: usize) -> Pic {
        let p = self.pic("pad.png");
        let (iw, ih) = (w + 2 * KEY_RIM, h + 2 * KEY_RIM);
        let xs = axis(0, p.w, iw, 0.5, iw / 6, 70.min(iw / 3));
        let ys = axis(0, p.h, ih, 0.5, ih / 6, 60.min(ih / 3));
        let mut out = p.cut(&xs, &ys);
        if level == 0 {
            return out;
        }
        let light = self.pic("pad-light.png").cut(&xs, &ys);
        let n = light.n;
        for (o, l) in out
            .px
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(light.px.chunks_exact(n))
        {
            let v = l[0] as u32 * level / 100;
            let c = glow(hue, v as u8);
            // the light comes through the rubber: it takes the place of its grey
            for o in &mut o[..3] {
                *o = (*o as u32 * (255 - v * 3 / 4) / 255) as u8;
            }
            screened(&mut o[..3], c);
            // the halo beside the key is light without a body
            o[3] = o[3].max(c[0]).max(c[1]).max(c[2]);
        }
        out
    }

    /// The amplifier of AMP mode as it stands among its pedals, `w` x `h` px.
    fn mini_amp(&mut self, hue: slint::Color, w: usize, h: usize, panel: usize) -> Pic {
        const Z: usize = 3;
        let (w3, h3, p3) = (w * Z, h * Z, panel * Z);
        let head = self.head(crate::amp_look::HAZE, w3, h3, p3);
        let mut out = head.part(0, CROWN, w3, h3);
        let (x, y) = (22, 16 + p3 + 14);
        let (gw, gh) = (w3 - 2 * x, h3 - 22 - y);
        let lines = self.waves(hue, gw * 2, gh).part(gw, 0, gw, gh);
        out.stamp(&lines, x as i32, y as i32);
        let script = self.pic("script.png");
        let sw = gw * 9 / 10;
        let sh = sw * script.h / script.w;
        out.stamp(
            &script.scaled(sw, sh),
            (x + (gw - sw) / 2) as i32,
            y as i32 + (gh as i32 - sh as i32) / 2,
        );
        out.scaled(w, h)
    }

    /// Luminous lines on the cloth of the amplifier of AMP mode.
    fn waves(&mut self, hue: slint::Color, w: usize, h: usize) -> Pic {
        // on a low grille the lines are cut before they get flat
        let m = self.pic("waves.jpg");
        let tall = h.max(m.h * w * 11 / (m.w * 20));
        let m = m.scaled(w, tall).part(0, (tall - h) / 2, w, h);
        let mut p = Pic::new(w, h, 4);
        for (o, v) in p.px.chunks_exact_mut(4).zip(m.px.chunks_exact(m.n)) {
            let c = glow(hue, v[0]);
            o[..3].copy_from_slice(&c);
            o[3] = v[0].max(c[0]).max(c[1]).max(c[2]);
        }
        p
    }
}

/// Light laid over a picture.
fn screened(o: &mut [u8], light: [u8; 3]) {
    for (o, c) in o.iter_mut().zip(light) {
        *o = 255 - ((255 - *o as u32) * (255 - c as u32) / 255) as u8;
    }
}

/// Px of the box around the opening in the pictures of deck and pane (pedals.py).
const RIM: usize = 12;
/// Px of shadow around a key (practice.py).
const KEY_RIM: usize = 10;
/// Px of shadow around a unit of the Practice page.
const UNIT: usize = 20;
/// Px of shadow around a pedal of the strip of AMP mode.
const MINI: usize = 10;

/// Px a unit shows of its box at every side; what is behind its openings is not kept.
const BAND: usize = UNIT + 40;

/// One side of the box of a unit: 0 top, 1 bottom, 2 left, 3 right, the last two between the others.
/// It fades out inwards, over the colour of the coat (`Unit` in ui/practice-gear.slint).
fn edge(b: &Pic, side: i32) -> Pic {
    const FADE: usize = 24;
    let tall = b.h - 2 * BAND;
    let (x0, y0, w, h) = match side {
        0 => (0, 0, b.w, BAND),
        1 => (0, b.h - BAND, b.w, BAND),
        2 => (0, BAND, BAND, tall),
        _ => (b.w - BAND, BAND, BAND, tall),
    };
    let mut p = b.part(x0, y0, w, h);
    for (i, o) in p.px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (x0 + i % w, y0 + i / w);
        let from_edge = x.min(y).min(b.w - 1 - x).min(b.h - 1 - y);
        let k = (BAND.saturating_sub(from_edge) * 256 / FADE).min(256) as u32;
        if k < 256 {
            for c in o {
                *c = ((*c as u32 * k) >> 8) as u8;
            }
        }
    }
    p
}

/// A rectangle on a pedal, from its upper left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

/// The colour of a block as a lamp behind glass gives it: full brightness, more colour, a grey
/// one a cold white.
fn neon(c: slint::Color) -> slint::Color {
    let h = c.to_hsva();
    if h.saturation < 0.17 {
        return slint::Color::from_rgb_u8(0xcf, 0xe2, 0xf2);
    }
    slint::Color::from_hsva(h.hue, (h.saturation * 1.45).clamp(0.5, 0.84), 1.0, 1.0)
}

/// A graphic of `GearArt` (48 x 24 units) as line segments.
fn segments(path: &str, x: f32, y: f32, unit: f32) -> Vec<[f32; 4]> {
    let Ok(path) = kurbo::BezPath::from_svg(path) else {
        return Vec::new();
    };
    let to = |p: kurbo::Point| {
        (
            x + (p.x as f32 - 24.0) * unit,
            y + (p.y as f32 - 12.0) * unit,
        )
    };
    let (mut out, mut at, mut start) = (Vec::new(), (0.0, 0.0), (0.0, 0.0));
    kurbo::flatten(&path, 0.12 / unit.max(1.0) as f64, |e| {
        let next = match e {
            kurbo::PathEl::MoveTo(p) => {
                (at, start) = (to(p), to(p));
                return;
            }
            kurbo::PathEl::LineTo(p) => to(p),
            _ => start,
        };
        out.push([at.0, at.1, next.0, next.1]);
        at = next;
    });
    out
}

fn distance2(x: f32, y: f32, s: &[f32; 4]) -> f32 {
    let (dx, dy) = (s[2] - s[0], s[3] - s[1]);
    let l = dx * dx + dy * dy;
    let t = if l > 0.0 {
        (((x - s[0]) * dx + (y - s[1]) * dy) / l).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (ex, ey) = (x - s[0] - t * dx, y - s[1] - t * dy);
    ex * ex + ey * ey
}

/// The graphic behind the pane: a bright tube, and lines at even distances around it that get
/// weaker outwards. `unit` px is a unit of the graphic; `hue` is None while the pedal is off,
/// then the lines are only just there.
fn light_up(
    p: &mut Pic,
    pane: [f32; 4],
    segs: &[[f32; 4]],
    mid: (f32, f32),
    unit: f32,
    hue: Option<slint::Color>,
) {
    const TILE: usize = 8;
    if segs.is_empty() {
        return;
    }
    let tube = (unit * 0.62).max(0.85);
    let pitch = unit * 3.1;
    let thin = (unit * 0.16).max(0.55);
    let (x0, x1) = (pane[0].max(0.0) as usize, (pane[2] as usize).min(p.w));
    let (y0, y1) = (pane[1].max(0.0) as usize, (pane[3] as usize).min(p.h));
    let mut near = Vec::new();
    for ty in (y0..y1).step_by(TILE) {
        for tx in (x0..x1).step_by(TILE) {
            // only the segments that can be the nearest one somewhere in this tile
            let (cx, cy) = (tx as f32 + 4.0, ty as f32 + 4.0);
            let d: Vec<f32> = segs.iter().map(|s| distance2(cx, cy, s).sqrt()).collect();
            let least = d.iter().copied().fold(f32::MAX, f32::min);
            near.clear();
            near.extend(
                segs.iter()
                    .zip(&d)
                    .filter(|(_, d)| **d <= least + 11.4)
                    .map(|(s, _)| *s),
            );
            for y in ty..(ty + TILE).min(y1) {
                for x in tx..(tx + TILE).min(x1) {
                    let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                    let d = near
                        .iter()
                        .map(|s| distance2(fx, fy, s))
                        .fold(f32::MAX, f32::min)
                        .sqrt();
                    let core = (-(d / tube).powi(2)).exp();
                    let ring = (d / pitch).round();
                    let off = d - ring * pitch;
                    let sweep =
                        0.62 + 0.38 * ((fy - mid.1).atan2(fx - mid.0) * 2.0 + ring * 0.42).sin();
                    let lines = if ring > 0.0 {
                        (-(off / thin).powi(2)).exp() * 0.62 * sweep * (-d / (unit * 21.0)).exp()
                    } else {
                        0.0
                    };
                    let halo = 0.34 * (-d / (unit * 3.4)).exp() + 0.13 * (-d / (unit * 17.0)).exp();
                    // the tube ends behind the frame
                    let rim = (fx - pane[0])
                        .min(pane[2] - fx)
                        .min(fy - pane[1])
                        .min(pane[3] - fy);
                    let rim = (rim / 5.0).clamp(0.0, 1.0);
                    let o = (y * p.w + x) * 4;
                    let c = match hue {
                        Some(hue) => {
                            glow(hue, ((core.max(lines) * rim + halo).min(1.0) * 255.0) as u8)
                        }
                        None => {
                            let v = (core * 0.20 + lines * 0.13) * rim * 255.0;
                            [v as u8, (v * 0.96) as u8, (v * 0.88) as u8]
                        }
                    };
                    screened(&mut p.px[o..o + 3], c);
                }
            }
        }
    }
}

/// Coloured light of brightness `v`: the brightest part burns out towards white.
fn glow(hue: slint::Color, v: u8) -> [u8; 3] {
    // the middle tones carry the colour, so they are lifted a little
    let v = (v as f32 / 255.0).powf(0.8);
    let burn = ((v - 0.6) / 0.4).max(0.0) * 0.55;
    [hue.red(), hue.green(), hue.blue()].map(|c| {
        let c = c as f32;
        ((c + (255.0 - c) * burn) * v).round() as u8
    })
}

/// Size of a pedal of the signal strip in units (`GearIcon` in ui/gear-icon.slint).
fn icon_units(shape: i32) -> (f32, f32) {
    match shape {
        0 => (72.0, 102.0),
        1 => (78.0, 94.0),
        2 => (112.0, 92.0),
        3 => (52.0, 98.0),
        4 => (96.0, 96.0),
        5 => (68.0, 108.0),
        6 => (114.0, 52.0),
        7 => (120.0, 80.0),
        8 => (114.0, 74.0),
        _ => (94.0, 98.0),
    }
}

/// Centres and diameters of `n` knobs in one or two rows.
fn dials(n: i32, size: i32, per_row: i32, x0: f32, w: f32, y: f32) -> Vec<(f32, f32, f32)> {
    let two = n > per_row;
    let size = if two { (size + 1).min(2) } else { size };
    let (line, pitch) = [(18.0, 20.0), (14.0, 15.0), (10.0, 11.0)][size as usize];
    let pitch = f32::min(pitch, w / n.min(per_row).max(1) as f32);
    let first = if two { (n + 1) / 2 } else { n };
    (0..n)
        .map(|i| {
            let (row, i, count) = if i < first {
                (0.0, i, first)
            } else {
                (1.0, i - first, n - first)
            };
            (
                x0 + (w - count as f32 * pitch) / 2.0 + (i as f32 + 0.5) * pitch,
                y + (row + 0.5) * line,
                line * 0.86,
            )
        })
        .collect()
}

/// Flat colour in a rounded rectangle, for the small parts of an icon.
fn fill(p: &mut Pic, b: [f32; 4], r: f32, c: Lin, a: f32) {
    let c = c.map(|v| v.powf(1.0 / 2.2) * 255.0);
    let (x0, x1) = (b[0].max(0.0) as usize, (b[2].ceil() as usize + 1).min(p.w));
    let (y0, y1) = (b[1].max(0.0) as usize, (b[3].ceil() as usize + 1).min(p.h));
    for y in y0..y1 {
        for x in x0..x1 {
            let k = a * inside(rounded(x as f32 + 0.5, y as f32 + 0.5, b, r));
            let o = (y * p.w + x) * 4;
            for (d, c) in p.px[o..o + 3].iter_mut().zip(c) {
                *d = (*d as f32 * (1.0 - k) + c * k + 0.5) as u8;
            }
            p.px[o + 3] = (p.px[o + 3] as f32 * (1.0 - k) + 255.0 * k + 0.5) as u8;
        }
    }
}

/// Dark glass in a bevel, with the reflection of a window.
fn screen(p: &mut Pic, b: [i32; 4]) {
    let f = b.map(|v| v as f32);
    fill(
        p,
        [f[0] - 3.0, f[1] - 3.0, f[2] + 3.0, f[3] + 3.0],
        7.0,
        [0.006; 3],
        0.9,
    );
    fill(
        p,
        [f[0] - 2.0, f[3] + 1.0, f[2] + 2.0, f[3] + 3.0],
        1.0,
        [0.55; 3],
        0.45,
    );
    for y in b[1].max(0)..b[3].min(p.h as i32) {
        for x in b[0].max(0)..b[2].min(p.w as i32) {
            let (u, v) = (
                (x - b[0]) as f32 / (b[2] - b[0]) as f32,
                (y - b[1]) as f32 / (b[3] - b[1]) as f32,
            );
            let glare = if u + v * 0.55 < 0.62 {
                1.0 - v * 0.6
            } else {
                0.35
            };
            let k = rounded(x as f32 + 0.5, y as f32 + 0.5, f, 5.0);
            if k > 0.0 {
                continue;
            }
            let o = (y as usize * p.w + x as usize) * 4;
            for (d, c) in p.px[o..o + 3].iter_mut().zip([13.0, 19.0, 20.0]) {
                *d = (c + 16.0 * glare) as u8;
            }
            p.px[o + 3] = 255;
        }
    }
}

/// Turns the square body with `m` px around it into a round one: its edge bends the light, and
/// a round shadow replaces the square one.
fn disc(p: &mut Pic, m: usize, d: usize) {
    let (c, r) = (m as f32 + d as f32 / 2.0, d as f32 / 2.0);
    for y in 0..p.h {
        for x in 0..p.w {
            let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let q = dx.hypot(dy);
            let k = inside(q - r);
            let far = (dx - 5.0).hypot(dy - 8.0) - r;
            let shade = (1.0 - (far + 6.0) / 22.0).clamp(0.0, 1.0).powi(2) * 0.8;
            // rim, 14 px wide: bright towards the light at the upper left
            let t = ((q - r + 14.0) / 14.0).clamp(0.0, 1.0);
            let toward = -(dx * 0.55 + dy * 0.83) / q.max(1.0);
            let lit = 1.0
                + t * t
                    * if toward > 0.0 {
                        0.75 * toward
                    } else {
                        0.62 * toward
                    };
            let o = (y * p.w + x) * 4;
            for v in &mut p.px[o..o + 3] {
                *v = ((*v as f32 * lit).min(255.0) * k) as u8;
            }
            let a = k + (1.0 - k) * shade;
            p.px[o + 3] = (a * 255.0) as u8;
        }
    }
}

thread_local!(static STORE: RefCell<Store> = RefCell::default());

/// The finished picture for `key`, made with `make` if it is not at hand.
fn get(key: Key, make: impl FnOnce(&mut Store) -> Pic) -> Image {
    STORE.with_borrow_mut(|s| {
        if let Some(i) = s.done.iter().position(|(k, ..)| *k == key) {
            let hit = s.done.remove(i).unwrap();
            let image = hit.1.clone();
            s.done.push_back(hit);
            return image;
        }
        let backdrop = matches!(key.what, "room" | "club" | "boards");
        let pic = make(s);
        s.forget();
        let bytes = pic.px.len();
        let image = pic.image();
        s.done.push_back((key, image.clone(), bytes));
        if backdrop {
            s.backdrop = bytes;
        }
        let keep = KEEP + 3 * s.backdrop;
        let mut sum: usize = s.done.iter().map(|d| d.2).sum();
        while sum > keep && s.done.len() > 1 {
            sum -= s.done.pop_front().unwrap().2;
        }
        s.idle.start(slint::TimerMode::SingleShot, IDLE, || {
            STORE.with_borrow_mut(|s| s.originals = Vec::new());
            // give the pages of the big originals back to the system
            #[cfg(all(target_os = "linux", target_env = "gnu"))]
            // SAFETY: no arguments that could be wrong; it only releases free memory
            unsafe {
                libc::malloc_trim(0);
            }
        });
        image
    })
}

fn px(v: f32, s: f32) -> usize {
    ((v * s).round().max(1.0) as usize).min(8192)
}

pub(crate) fn install(ui: &MainWindow) {
    let amps = ui.global::<crate::AmpArt>();
    amps.set_count(haze_dsp::amps::AMPS.len() as i32);
    amps.on_look(crate::amp_look::look);
    let g = ui.global::<Photo>();
    let key = |what, n: [i32; 8]| Key {
        what,
        n,
        look: None,
    };
    g.on_room(move |down, w, h, s| {
        let (w, h) = (px(w, s), px(h, s));
        get(
            key("room", [down as i32, w as i32, h as i32, 0, 0, 0, 0, 0]),
            |p| p.room(if down { "floor.jpg" } else { "room.jpg" }, w, h, 0.6),
        )
    });
    g.on_club(move |hue, w, h, s| {
        let (w, h) = (px(w, s), px(h, s));
        let n = [
            w as i32,
            h as i32,
            hue.as_argb_encoded() as i32,
            0,
            0,
            0,
            0,
            0,
        ];
        get(key("club", n), |p| p.club(hue, w, h))
    });
    g.on_boards(move |hue, w, h, s| {
        let (w, h) = (px(w, s), px(h, s));
        let hue = neon(hue);
        let n = [
            w as i32,
            h as i32,
            hue.as_argb_encoded() as i32,
            0,
            0,
            0,
            0,
            0,
        ];
        get(key("boards", n), |p| p.boards(hue, w, h))
    });
    let art = {
        let ui = ui.as_weak();
        move |i: i32| match ui.upgrade() {
            Some(ui) => ui.global::<GearArt>().invoke_path(i),
            None => Default::default(),
        }
    };
    let path = art.clone();
    g.on_haze_pedal(move |look, on, w, h, deck, side, x, y, size, s| {
        let (w, h, deck) = (px(w, 1.0), px(h, 1.0), px(deck, 1.0));
        let n = [
            w as i32,
            h as i32,
            deck as i32 * 2 + side as i32,
            x as i32,
            y as i32,
            size as i32 * 2 + on as i32,
            (s * 100.0) as i32,
            0,
        ];
        let look = GearLook {
            hue: look.hue,
            art: look.art,
            ..Default::default()
        };
        let key = Key {
            what: "pedal",
            n,
            look: Some(look.clone()),
        };
        get(key, |p| {
            const PAD: usize = 15;
            // between deck and pane
            const BAR: usize = 13;
            let inner = (w - 2 * PAD, h - 2 * PAD);
            let whole = deck + PAD >= if side { w } else { h };
            let a = |x, y, w, h| Area { x, y, w, h };
            let (top, glass) = match (whole, side) {
                (true, _) => (a(PAD, PAD, inner.0, inner.1), None),
                (_, true) => (
                    a(PAD, PAD, deck - PAD, inner.1),
                    Some(a(deck + BAR, PAD, w - PAD - deck - BAR, inner.1)),
                ),
                _ => (
                    a(PAD, PAD, inner.0, deck - PAD),
                    Some(a(PAD, deck + BAR, inner.0, h - PAD - deck - BAR)),
                ),
            };
            let b = p.haze_box(w, h, MARGIN, Some(top), glass);
            let mut b = b.scaled(px(b.w as f32, s), px(b.h as f32, s));
            if let (Some(g), true) = (glass, size > 0.0) {
                let at = |v: f32| (v + MARGIN as f32) * s;
                let unit = size / 48.0 * s;
                let (x, y) = (at(x), at(y));
                let pane = [
                    at(g.x as f32 + 3.0),
                    at(g.y as f32 + 3.0),
                    at((g.x + g.w) as f32 - 3.0),
                    at((g.y + g.h) as f32 - 3.0),
                ];
                let segs = segments(&path(look.art), x, y, unit);
                light_up(
                    &mut b,
                    pane,
                    &segs,
                    (x, y),
                    unit,
                    on.then(|| neon(look.hue)),
                );
            }
            b
        })
    });
    g.on_haze_mini(move |i, hue, on, w, h, s| {
        let (w, h) = (px(w, 1.0), px(h, 1.0));
        let n = [
            w as i32,
            h as i32,
            i,
            hue.as_argb_encoded() as i32,
            on as i32,
            (s * 100.0) as i32,
            0,
            0,
        ];
        get(key("mini", n), |p| {
            const Z: usize = 3;
            let a = |x: usize, y: usize, w: usize, h: usize| Area {
                x: x * Z,
                y: y * Z,
                w: w * Z,
                h: h * Z,
            };
            // lengths of `PedalView`: deck with the knobs, below it the pane
            let deck = a(5, 5, w - 10, 48);
            let glass = a(5, 57, w - 10, h - 62);
            let b = p.haze_box(w * Z, h * Z, MINI * Z, Some(deck), Some(glass));
            let mut b = b.scaled(px((w + 2 * MINI) as f32, s), px((h + 2 * MINI) as f32, s));
            let at = |v: f32| (v + MINI as f32) * s;
            let unit = 46.0 / 48.0 * s;
            let (x, y) = (at(w as f32 / 2.0), at(105.0));
            let pane = [at(6.0), at(58.0), at(w as f32 - 6.0), at(h as f32 - 6.0)];
            let segs = segments(&art(i), x, y, unit);
            light_up(&mut b, pane, &segs, (x, y), unit, on.then(|| neon(hue)));
            b
        })
    });
    g.on_unit(move |side, w, h, s| {
        // room for both ends, also before the layout has given it a size
        let (w, h) = (px(w, 1.0).max(84), px(h, 1.0).max(84));
        let n = [w as i32, h as i32, (s * 100.0) as i32, side, 0, 0, 0, 0];
        get(key("unit", n), |p| {
            let b = p.haze_box(w, h, UNIT, None, None);
            let b = edge(&b, side);
            b.scaled(px(b.w as f32, s), px(b.h as f32, s))
        })
    });
    g.on_inset(move |glass, w, h, s| {
        let (w, h) = (px(w, 1.0), px(h, 1.0));
        let n = [
            glass as i32,
            w as i32,
            h as i32,
            (s * 100.0) as i32,
            0,
            0,
            0,
            0,
        ];
        get(key("inset", n), |p| {
            let b = p.inset(glass, w, h);
            b.scaled(px(b.w as f32, s), px(b.h as f32, s))
        })
    });
    g.on_pad(move |hue, level, w, h, s| {
        let (w, h) = (px(w, 1.0), px(h, 1.0));
        let level = (level.clamp(0.0, 1.0) * 100.0).round() as i32;
        let hue = neon(hue);
        // a dark key is the same whatever its colour
        let ink = if level == 0 {
            0
        } else {
            hue.as_argb_encoded() as i32
        };
        let n = [w as i32, h as i32, level, ink, (s * 100.0) as i32, 0, 0, 0];
        get(key("pad", n), |p| {
            let b = p.pad(hue, level as u32, w, h);
            b.scaled(px(b.w as f32, s), px(b.h as f32, s))
        })
    });
    g.on_mini_amp(move |hue, w, h, panel, s| {
        let (w, h, panel) = (px(w, s), px(h, s), px(panel, s));
        let n = [
            w as i32,
            h as i32,
            panel as i32,
            hue.as_argb_encoded() as i32,
            0,
            0,
            0,
            0,
        ];
        get(key("mini-amp", n), |p| p.mini_amp(hue, w, h, panel))
    });
    g.on_waves(move |hue, w, h, s| {
        let (w, h) = (px(w, s), px(h, s));
        let n = [
            w as i32,
            h as i32,
            hue.as_argb_encoded() as i32,
            0,
            0,
            0,
            0,
            0,
        ];
        get(key("waves", n), |p| p.waves(hue, w, h))
    });
    g.on_body(move |look, plate, w, h, foot, side, s| {
        let n = [
            plate,
            px(w, s) as i32,
            px(h, s) as i32,
            foot as i32,
            side as i32,
            (s * 100.0) as i32,
            0,
            0,
        ];
        let look = GearLook {
            ink: Default::default(),
            print: Default::default(),
            art: 0,
            knobs: 0,
            ..look
        };
        get(
            Key {
                what: "body",
                n,
                look: Some(look.clone()),
            },
            |p| {
                let mut paint = Paint {
                    hue: lin(look.hue),
                    trim: lin(look.trim),
                    pat: look.pat,
                    w,
                    h,
                    foot,
                    side,
                    pen: 1.0,
                    ears: 0.0,
                };
                let base = match (plate, look.shape) {
                    // console plates and rack panels
                    (1, _) => {
                        (paint.hue, paint.pat) = ([0.030, 0.027, 0.025], 0);
                        "box"
                    }
                    (2, _) => {
                        paint.ears = 38.0;
                        // the name stands on the second colour, at the left
                        if paint.pat == 1 {
                            (paint.side, paint.foot) = (true, w - 276.0);
                        }
                        "panel"
                    }
                    (_, 0 | 4 | 5) => "cast",
                    (_, 6 | 8) => {
                        paint.ears = 36.0;
                        "panel"
                    }
                    _ => "box",
                };
                let b = p.body(base, w.round() as usize, h.round() as usize, MARGIN, paint);
                let (bw, bh) = (b.w as f32, b.h as f32);
                b.scaled(px(bw, s), px(bh, s))
            },
        )
    });
    g.on_head(move |voice, w, h, panel, s| {
        let n = [
            voice,
            w as i32,
            h as i32,
            panel as i32,
            (s * 100.0) as i32,
            0,
            0,
            0,
        ];
        get(key("head", n), |p| {
            p.head(voice, px(w, 1.0), px(h, 1.0), px(panel, 1.0))
                .scaled(px(w, s), px(h + CROWN as f32, s))
        })
    });
    g.on_stack(move |voice, w, h, s| {
        let n = [voice, w as i32, h as i32, (s * 100.0) as i32, 0, 0, 0, 0];
        get(key("stack", n), |p| {
            let c = p.pic(&format!("stack-{}.jpg", crate::amp_look::picture(voice)));
            let xs = axis(0, c.w, px(w, 1.0), 0.5, seam(c.w, px(w, 1.0)), 80);
            let want = px(h, 1.0);
            // the lower edge is out of the picture
            let ys: Vec<At> = (0..want)
                .map(|y| {
                    (if y < c.h {
                        y
                    } else {
                        c.h - 40 + (y - c.h) % 40
                    }) as u32
                })
                .map(|a| At { a, b: a, t: 0 })
                .collect();
            c.cut(&xs, &ys).scaled(px(w, s), px(h, s))
        })
    });
    g.on_front(|look| front(&look));
    g.on_cab(move |look, w, h, s| {
        let (w, h) = (px(w, s), px(h, s));
        let n = [look.art, look.shape, look.pat, w as i32, h as i32, 0, 0, 0];
        get(key("cab", n), |p| {
            let c = p.cab(&look);
            c.part(24, 24, c.w - 48, c.h - 48).scaled(w, h)
        })
    });
    g.on_knob(move |finish, t, size, s| {
        let d = px(size, s);
        let frame = (t.clamp(0.0, 1.0) * 90.0).round() as i32;
        get(key("knob", [finish, frame, d as i32, 0, 0, 0, 0, 0]), |p| {
            let name = ["silver", "black", "cream", "gold"][finish.clamp(0, 3) as usize];
            p.knob(name, frame as usize).scaled(d, d)
        })
    });
    g.on_icon(move |kind, look, w, h, s| {
        let (w, h) = (px(w, s), px(h, s));
        // the art of a cabinet is its family, its pattern the slant
        let cab = kind == 3 || kind == 5;
        let mut look = GearLook {
            ink: Default::default(),
            print: Default::default(),
            art: if cab { look.art } else { 0 },
            ..look
        };
        if kind > 1 && !cab {
            look = GearLook {
                knobs: 0,
                pat: 0,
                ..look
            };
        }
        let kind = if kind == 1 { 0 } else { kind };
        get(
            Key {
                what: "icon",
                n: [kind, w as i32, h as i32, 0, 0, 0, 0, 0],
                look: Some(look.clone()),
            },
            |p| p.icon(kind, &look, w, h),
        )
    });
    g.on_part(move |name, w, h, s| {
        const NAMES: [&str; 28] = [
            "badge-brass",
            "badge-steel",
            "cable-l",
            "cable-r",
            "case",
            "cassette",
            "cheek",
            "cheek-r",
            "driver",
            "fader",
            "fader-h",
            "foot-down",
            "foot-up",
            "ground",
            "handle",
            "lamp-blue",
            "lamp-green",
            "lamp-off",
            "lamp-red",
            "lamp-yellow",
            "mic",
            "rubber",
            "screw",
            "script",
            "slide-off",
            "slide-on",
            "stomp-down",
            "stomp-up",
        ];
        let Some(what) = NAMES
            .into_iter()
            .chain(["socket", "strip"])
            .find(|n| name == *n)
        else {
            return Image::default();
        };
        let (w, h) = (px(w, s), px(h, s));
        get(
            key(
                what,
                [w as i32, h as i32, (s * 100.0) as i32, 0, 0, 0, 0, 0],
            ),
            |p| p.part(what, w, h, s),
        )
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_decodes() {
        let mut s = Store::default();
        for name in ASSETS {
            if let Some(finish) = name
                .strip_prefix("knob-")
                .and_then(|n| n.strip_suffix(".pak"))
            {
                for f in [0, 45, 90] {
                    let k = s.knob(finish, f);
                    assert_eq!((k.w, k.h, k.n), (128, 128, 4), "{name}");
                }
                continue;
            }
            let p = s.pic(name);
            assert!(
                p.w > 30 && p.h > 30 && p.px.len() == p.w * p.h * p.n,
                "{name}"
            );
        }
    }

    #[test]
    fn axes_keep_their_ends() {
        for want in [60, 99, 100, 140, 333] {
            let a = axis(10, 100, want, 0.5, 8, 20);
            assert_eq!(a.len(), want);
            assert_eq!((a[0].a, a[want - 1].a), (10, 109), "{want}");
            assert!(a.iter().all(|p| p.a >= 10 && p.b <= 109), "{want}");
        }
    }

    #[test]
    fn scaling_keeps_a_flat_colour() {
        let mut p = Pic::new(37, 23, 3);
        p.px.fill(77);
        for (w, h) in [(37, 23), (9, 5), (80, 61), (1, 1)] {
            let q = p.scaled(w, h);
            assert_eq!((q.w, q.h), (w, h));
            assert!(q.px.iter().all(|v| v.abs_diff(77) <= 1), "{w}x{h}");
        }
    }

    #[test]
    fn a_body_wears_its_colours() {
        let red = slint::Color::from_rgb_u8(200, 30, 30);
        let blue = slint::Color::from_rgb_u8(30, 30, 200);
        let mut s = Store::default();
        for base in ["cast", "box", "panel"] {
            let p = Paint {
                hue: lin(red),
                trim: lin(blue),
                pat: 1,
                w: 400.0,
                h: 300.0,
                foot: 150.0,
                side: false,
                pen: 1.0,
                ears: 0.0,
            };
            let b = s.body(base, 400, 300, MARGIN, p);
            assert_eq!((b.w, b.h), (400 + 2 * MARGIN, 300 + 2 * MARGIN));
            let top = b.at(MARGIN + 250, MARGIN + 100);
            let foot = b.at(MARGIN + 250, MARGIN + 220);
            assert!(
                top[2] > top[0] && foot[0] > foot[2],
                "{base} {top:?} {foot:?}"
            );
            assert_eq!((top[3], b.at(0, 0)[3]), (255, 0), "{base}");
        }
    }

    #[test]
    fn the_club_takes_the_colour_of_the_amp_type() {
        let mut s = Store::default();
        let mean = |p: &Pic, c: usize| -> f64 {
            let v = p.px.iter().skip(c).step_by(p.n);
            v.map(|v| *v as f64).sum::<f64>() / (p.w * p.h) as f64
        };
        let (red, blue) = (
            slint::Color::from_rgb_u8(255, 60, 40),
            slint::Color::from_rgb_u8(60, 90, 255),
        );
        for (w, h) in [(1600, 640), (1280, 330), (2560, 1080)] {
            let (r, b) = (s.club(red, w, h), s.club(blue, w, h));
            assert_eq!((r.w, r.h, r.n), (w, h, 3));
            assert!(mean(&r, 0) > mean(&r, 2) * 1.3 && mean(&b, 2) > mean(&b, 0) * 1.3);
        }
        for h in [60, 220, 340] {
            let p = s.waves(red, 1208, h);
            assert_eq!((p.w, p.h, p.n), (1208, h, 4));
            assert!(p.px.chunks(4).all(|c| c[..3].iter().all(|v| *v <= c[3])));
        }
    }

    #[test]
    fn a_pedal_glows_in_its_colour_only_while_it_is_on() {
        let green = neon(slint::Color::from_rgb_u8(0x41, 0x6c, 0x58));
        assert!(green.green() == 255 && green.red() < 140);
        // a grey block has no colour that could be strengthened
        let grey = neon(slint::Color::from_rgb_u8(0x5d, 0x61, 0x66));
        assert!(grey.red() > 200);
        let segs = segments("M4 19 H15 V5 H33 V19 H44", 100.0, 50.0, 2.0);
        assert_eq!(segs.len(), 5);
        assert_eq!(segs[0], [60.0, 64.0, 82.0, 64.0]);
        let sum = |hue| {
            let mut p = Pic::new(200, 100, 4);
            light_up(
                &mut p,
                [0.0, 0.0, 200.0, 100.0],
                &segs,
                (100.0, 50.0),
                2.0,
                hue,
            );
            let c = |c: usize| {
                p.px.iter()
                    .skip(c)
                    .step_by(4)
                    .map(|v| *v as u64)
                    .sum::<u64>()
            };
            (c(0), c(1))
        };
        let (on, off) = (sum(Some(green)), sum(None));
        assert!(on.1 > on.0 * 3 / 2 && on.1 > off.1 * 10, "{on:?} {off:?}");
    }

    /// Every layout of the stage and of the strip: deck and pane lie inside the box.
    #[test]
    fn pedals_have_their_size() {
        let mut s = Store::default();
        for (w, h) in [(330, 300), (410, 560), (1360, 560), (1240, 240)] {
            let deck = Area {
                x: 15,
                y: 15,
                w: w - 30,
                h: 110,
            };
            let glass = Area {
                x: 15,
                y: 138,
                w: w - 30,
                h: h - 153,
            };
            let p = s.haze_box(w, h, MARGIN, Some(deck), Some(glass));
            assert_eq!((p.w, p.h, p.n), (w + 2 * MARGIN, h + 2 * MARGIN, 4));
            assert_eq!(p.at(p.w / 2, p.h / 2)[3], 255);
            assert_eq!(p.at(0, 0)[3], 0);
        }
        for w in [72, 96, 128] {
            let p = s.mini_amp(slint::Color::from_rgb_u8(255, 140, 60), w, 160, 74);
            assert_eq!((p.w, p.h, p.n), (w, 160, 4));
        }
    }

    /// Units, openings and keys of the Practice page, down to the cells of the drum grid.
    #[test]
    fn practice_gear_has_its_size() {
        let mut s = Store::default();
        let hue = slint::Color::from_rgb_u8(255, 140, 60);
        for (w, h) in [(380, 620), (1560, 92), (1560, 800)] {
            let p = s.haze_box(w, h, UNIT, None, None);
            assert_eq!((p.w, p.h, p.n), (w + 2 * UNIT, h + 2 * UNIT, 4));
            let sides = [0, 1, 2, 3].map(|i| edge(&p, i));
            assert_eq!((sides[0].w, sides[1].h), (p.w, BAND));
            assert_eq!(2 * BAND + sides[2].h, p.h);
            assert_eq!((sides[3].w, sides[3].h), (BAND, sides[2].h));
        }
        for (w, h) in [(20, 20), (60, 300), (500, 60), (1500, 700)] {
            for glass in [false, true] {
                let p = s.inset(glass, w, h);
                assert_eq!((p.w, p.h, p.n), (w + 2 * RIM, h + 2 * RIM, 4));
                assert_eq!((p.at(0, 0)[3], p.at(p.w / 2, p.h / 2)[3]), (0, 255));
            }
        }
        for (w, h) in [(14, 14), (40, 34), (120, 60), (900, 200)] {
            let dark = s.pad(hue, 0, w, h);
            let lit = s.pad(hue, 100, w, h);
            assert_eq!((dark.w, dark.h, dark.n), (w + 20, h + 20, 4));
            let sum = |p: &Pic| p.px.iter().map(|v| *v as usize).sum::<usize>();
            assert!(sum(&lit) > sum(&dark), "{w} x {h}");
        }
    }

    #[test]
    fn every_amp_has_its_pictures() {
        for voice in (-1..haze_dsp::amps::AMPS.len() as i32).chain([crate::amp_look::HAZE]) {
            let name = crate::amp_look::picture(voice);
            let head = format!("head-{name}.jpg");
            assert!(ASSETS.contains(&head.as_str()), "{head}");
            // the combo of AMP mode stands on the floor too, but every other one may get a cabinet
            let stack = format!("stack-{name}.jpg");
            assert!(combo(voice) || ASSETS.contains(&stack.as_str()), "{stack}");
        }
    }

    #[test]
    fn icons_have_their_size() {
        let mut s = Store::default();
        for shape in 0..10 {
            let l = GearLook {
                shape,
                knobs: 7,
                pat: shape % 5,
                ..Default::default()
            };
            let i = s.icon(0, &l, 90, 120);
            assert_eq!((i.w, i.h, i.n), (90, 120, 4));
        }
        for voice in -1..9 {
            let l = GearLook {
                shape: voice,
                ..Default::default()
            };
            assert_eq!(s.icon(2, &l, 140, 96).w, 140);
        }
    }
}
