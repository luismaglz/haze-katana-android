//! MIDI controllers (footswitches, pedals, pads) for PC mode: every input port except the amp's
//! own, whose traffic belongs to the editor (the device actor).

#[cfg(not(target_os = "android"))]
use midir::{Ignore, MidiInput, MidiInputConnection};

/// Open connections; dropping them closes the ports.
pub struct Controllers {
    pub ports: Vec<String>,
    #[cfg(not(target_os = "android"))]
    _open: Vec<MidiInputConnection<()>>,
}

#[cfg(any(not(target_os = "android"), test))]
fn wanted(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    // ALSA's loopback and our own ports would feed us our own messages
    !["katana", "midi through"].iter().any(|x| n.contains(x))
}

impl Controllers {
    /// `receive` runs on the MIDI thread, one complete message at a time.
    #[cfg(not(target_os = "android"))]
    pub fn open(receive: impl Fn(&[u8]) + Clone + Send + 'static) -> Controllers {
        let client = || {
            let mut c = MidiInput::new("haze-control").ok()?;
            c.ignore(Ignore::All);
            Some(c)
        };
        let mut out = Controllers {
            ports: Vec::new(),
            _open: Vec::new(),
        };
        let Some(scan) = client() else { return out };
        for port in scan.ports() {
            let Ok(name) = scan.port_name(&port) else {
                continue;
            };
            let Some(c) = client().filter(|_| wanted(&name)) else {
                continue;
            };
            let f = receive.clone();
            if let Ok(conn) = c.connect(&port, "haze-control-in", move |_, m, _| f(m), ()) {
                out.ports.push(name);
                out._open.push(conn);
            }
        }
        out
    }

    #[cfg(target_os = "android")]
    pub fn open(_receive: impl Fn(&[u8]) + Clone + Send + 'static) -> Controllers {
        Controllers { ports: Vec::new() }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_amp_and_the_loopback_are_left_alone() {
        assert!(!super::wanted("KATANA:KATANA KATANA CTRL 20:2"));
        assert!(!super::wanted("Midi Through:Midi Through Port-0 14:0"));
        assert!(super::wanted("FCB1010:FCB1010 MIDI 1 24:0"));
    }
}
