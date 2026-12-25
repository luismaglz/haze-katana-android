//! The MIDI connection to the keyboard.

use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;

/// USB name of the PSR-E473 (0499:1710).
const PORT: &str = "Digital Keyboard";
/// What the app plays of a song: main, dual, left.
pub const SONG: [u8; 3] = [14, 11, 10];
/// The player's keys, when the app chooses the sound: main, dual, left.
pub const SLOTS: [u8; 3] = [15, 13, 12];
/// General MIDI drums: the count-in.
pub const DRUMS: u8 = 9;

/// The keyboard is silent under the player's fingers and hears its own keys back from us. Must be
/// undone however the program ends, or the keyboard stays mute.
static MUTED: AtomicBool = AtomicBool::new(false);

pub struct Link {
    pub name: String,
    out: MidiOutputConnection,
    _in: MidiInputConnection<()>,
    started: Instant,
    /// milliseconds from `started` to the last message, active sensing included
    heard: Arc<AtomicU64>,
}

impl Link {
    /// None: no keyboard.
    pub fn open(on_midi: impl Fn(Vec<u8>) + Send + 'static) -> Option<Link> {
        let mut input = MidiInput::new("haze-keys").ok()?;
        input.ignore(Ignore::None);
        let port = input.ports().into_iter().find(|p| {
            input
                .port_name(p)
                .is_ok_and(|n| n.to_lowercase().contains(&PORT.to_lowercase()))
        })?;
        let name = input.port_name(&port).ok()?;
        let output = MidiOutput::new("haze-keys").ok()?;
        let started = Instant::now();
        let heard = Arc::new(AtomicU64::new(0));
        let beat = heard.clone();
        let conn = input
            .connect(
                &port,
                "haze-keys-in",
                move |_, m, _| {
                    beat.store(started.elapsed().as_millis() as u64, Relaxed);
                    // clock and active sensing, 50 a second: they must not wake the engine
                    if m.first().is_some_and(|b| *b < 0xF0) {
                        on_midi(m.to_vec());
                    }
                },
                (),
            )
            .ok()?;
        let mut link = Link {
            name,
            out: open_out(output)?,
            _in: conn,
            started,
            heard,
        };
        // a run that was killed may have left it mute
        link.local_control(true);
        Some(link)
    }

    /// The keyboard sends active sensing 5 times a second: silence means it is off or unplugged.
    pub fn alive(&self) -> bool {
        self.started.elapsed().as_millis() as u64 <= self.heard.load(Relaxed) + 1500
    }

    pub fn send(&mut self, m: &[u8]) {
        // a lost keyboard is noticed by `alive`
        let _ = self.out.send(m);
    }

    /// Local Control (CC 122) on every channel.
    pub fn local_control(&mut self, on: bool) {
        MUTED.store(!on, Relaxed);
        local_control(&mut self.out, on);
        if !on {
            // measured: a note sent right behind this is swallowed, 10 ms later it sounds
            std::thread::sleep(Duration::from_millis(30));
        }
    }
}

fn open_out(o: MidiOutput) -> Option<MidiOutputConnection> {
    let port = o.ports().into_iter().find(|p| {
        o.port_name(p)
            .is_ok_and(|n| n.to_lowercase().contains(&PORT.to_lowercase()))
    })?;
    o.connect(&port, "haze-keys-out").ok()
}

fn local_control(out: &mut MidiOutputConnection, on: bool) {
    for ch in 0..16 {
        let _ = out.send(&[0xB0 | ch, 122, if on { 127 } else { 0 }]);
    }
}

/// Give the keyboard its own sound back without the engine: after a panic, or when it hangs.
pub fn unmute() {
    if MUTED.swap(false, Relaxed) {
        if let Some(mut out) = MidiOutput::new("haze-keys").ok().and_then(open_out) {
            for ch in SLOTS.into_iter().chain(SONG).chain(crate::looper::CHANNELS) {
                let _ = out.send(&[0xB0 | ch, 123, 0]);
            }
            local_control(&mut out, true);
        }
    }
}
