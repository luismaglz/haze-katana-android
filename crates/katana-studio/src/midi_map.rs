//! MIDI learn of PC mode: which controller message moves what, and `midi.conf`.

use haze_dsp::{rack::LIMIT, Fx};
use std::path::Path;

/// A controller message that can be bound: control change or program change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    pub program: bool,
    /// 0..15
    pub channel: u8,
    pub number: u8,
}

impl Source {
    /// The source and value (127 for a program change) of a message; None: not bindable.
    pub fn parse(m: &[u8]) -> Option<(Source, u8)> {
        let (program, value) = match (m.first()? & 0xF0, m.len()) {
            (0xB0, 3..) => (false, m[2] & 0x7F),
            (0xC0, 2..) => (true, 127),
            _ => return None,
        };
        let source = Source {
            program,
            channel: m[0] & 0x0F,
            number: m[1] & 0x7F,
        };
        Some((source, value))
    }

    pub fn text(self) -> String {
        let kind = if self.program { "PC" } else { "CC" };
        format!("{kind} {} · ch {}", self.number, self.channel + 1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    PresetNext,
    PresetPrev,
    Tap,
    Bypass(Fx),
    /// rack block by its place in the rack: switch, and controls 0..3
    RackOn(u8),
    RackValue(u8, u8),
    /// card of the PC FX page
    PcFx(u8),
    /// practice mixer channel: 0 guitar, 1 looper, 2 drums
    Level(u8),
    Play,
    Record,
    Rewind,
    LoopCycle,
    LoopStop,
    Drums,
}

const FX: [(Fx, &str); 9] = [
    (Fx::Gate, "gate"),
    (Fx::Booster, "booster"),
    (Fx::Mod, "mod"),
    (Fx::Fx, "fx"),
    (Fx::Eq, "eq"),
    (Fx::Eq2, "eq2"),
    (Fx::Delay, "delay"),
    (Fx::Delay2, "delay2"),
    (Fx::Reverb, "reverb"),
];

impl Target {
    /// Name in `midi.conf`.
    pub fn key(self) -> String {
        match self {
            Target::PresetNext => "preset-next".into(),
            Target::PresetPrev => "preset-prev".into(),
            Target::Tap => "tap".into(),
            Target::Bypass(f) => {
                let name = FX.iter().find(|x| x.0 == f).map_or("", |x| x.1);
                format!("bypass:{name}")
            }
            Target::RackOn(i) => format!("rack:{i}:on"),
            Target::RackValue(i, k) => format!("rack:{i}:{k}"),
            Target::PcFx(c) => format!("pcfx:{c}"),
            Target::Level(c) => format!("level:{c}"),
            Target::Play => "rec:play".into(),
            Target::Record => "rec:record".into(),
            Target::Rewind => "rec:rewind".into(),
            Target::LoopCycle => "loop:cycle".into(),
            Target::LoopStop => "loop:stop".into(),
            Target::Drums => "drums".into(),
        }
    }

    pub fn from_key(key: &str) -> Option<Target> {
        let mut p = key.split(':');
        let (head, a, b) = (p.next()?, p.next(), p.next());
        let n = |x: Option<&str>, max: u8| x?.parse::<u8>().ok().filter(|v| *v < max);
        Some(match (head, a) {
            ("preset-next", _) => Target::PresetNext,
            ("preset-prev", _) => Target::PresetPrev,
            ("tap", _) => Target::Tap,
            ("bypass", Some(a)) => Target::Bypass(FX.iter().find(|x| x.1 == a)?.0),
            ("rack", _) if b == Some("on") => Target::RackOn(n(a, LIMIT as u8)?),
            ("rack", _) => Target::RackValue(n(a, LIMIT as u8)?, n(b, 3)?),
            ("pcfx", _) => Target::PcFx(n(a, 16)?),
            ("level", _) => Target::Level(n(a, 3)?),
            ("rec", Some("play")) => Target::Play,
            ("rec", Some("record")) => Target::Record,
            ("rec", Some("rewind")) => Target::Rewind,
            ("loop", Some("cycle")) => Target::LoopCycle,
            ("loop", Some("stop")) => Target::LoopStop,
            ("drums", _) => Target::Drums,
            _ => return None,
        })
    }

    /// Takes the whole 0..127 of a controller.
    pub fn continuous(self) -> bool {
        matches!(self, Target::RackValue(..) | Target::Level(_))
    }

    /// Has an on/off state a CC can follow.
    pub fn switch(self) -> bool {
        matches!(
            self,
            Target::Bypass(_) | Target::RackOn(_) | Target::PcFx(_) | Target::Drums
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub source: Source,
    pub target: Target,
    /// on/off targets: on while the CC is 64 or more, instead of toggling on a press
    pub follow: bool,
    /// last CC value, to tell a press from a held pedal
    last: u8,
}

/// What a message asks of a binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    /// run or toggle
    Press,
    Switch(bool),
    Value(u8),
}

#[derive(Default)]
pub struct Map {
    pub bindings: Vec<Binding>,
}

impl Map {
    pub fn get(&self, target: Target) -> Option<&Binding> {
        self.bindings.iter().find(|b| b.target == target)
    }

    /// One source moves one target and a target listens to one source.
    pub fn bind(&mut self, source: Source, target: Target) {
        self.bindings
            .retain(|b| b.source != source && b.target != target);
        self.bindings.push(Binding {
            source,
            target,
            follow: false,
            // the press that taught it is not also a command
            last: 127,
        });
    }

    pub fn remove(&mut self, target: Target) {
        self.bindings.retain(|b| b.target != target);
    }

    pub fn toggle_follow(&mut self, target: Target) {
        if let Some(b) = self.bindings.iter_mut().find(|b| b.target == target) {
            b.follow = !b.follow;
        }
    }

    pub fn receive(&mut self, source: Source, value: u8) -> Option<(Target, Do)> {
        let b = self.bindings.iter_mut().find(|b| b.source == source)?;
        let last = std::mem::replace(&mut b.last, value);
        let what = if b.target.continuous() {
            Do::Value(value)
        } else if source.program {
            Do::Press
        } else if b.follow && b.target.switch() {
            Do::Switch(value >= 64)
        // a press is a rising edge; switches that only ever send 127 press every time
        } else if value >= 64 && (last < 64 || value == 127 && last == 127) {
            Do::Press
        } else {
            return None;
        };
        Some((b.target, what))
    }

    pub fn load(root: &Path) -> Map {
        let text = std::fs::read_to_string(root.join("midi.conf")).unwrap_or_default();
        let mut map = Map::default();
        for line in text.lines() {
            let w: Vec<&str> = line.split_whitespace().collect();
            let [kind, channel, number, target, mode] = w[..] else {
                continue;
            };
            let (Ok(channel @ 1..=16), Ok(number @ 0..=127), Some(target)) = (
                channel.parse::<u8>(),
                number.parse::<u8>(),
                Target::from_key(target),
            ) else {
                continue;
            };
            if kind != "cc" && kind != "pc" {
                continue;
            }
            let source = Source {
                program: kind == "pc",
                channel: channel - 1,
                number,
            };
            map.bind(source, target);
            if mode == "follow" {
                map.toggle_follow(target);
            }
        }
        // nothing was pressed yet in this run
        map.bindings.iter_mut().for_each(|b| b.last = 0);
        map
    }

    pub fn save(&self, root: &Path) -> std::io::Result<()> {
        let text: String = self
            .bindings
            .iter()
            .map(|b| {
                format!(
                    "{} {} {} {} {}\n",
                    if b.source.program { "pc" } else { "cc" },
                    b.source.channel + 1,
                    b.source.number,
                    b.target.key(),
                    if b.follow { "follow" } else { "press" },
                )
            })
            .collect();
        std::fs::write(root.join("midi.conf"), text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learn_press_follow_and_save() {
        let (cc, v) = Source::parse(&[0xB0, 80, 127]).unwrap();
        assert_eq!(v, 127);
        assert_eq!(Source::parse(&[0x90, 60, 100]), None);
        let mut m = Map::default();
        m.bind(cc, Target::Bypass(Fx::Delay));
        // momentary switch: release does nothing, the next press toggles
        assert_eq!(m.receive(cc, 0), None);
        assert_eq!(
            m.receive(cc, 127),
            Some((Target::Bypass(Fx::Delay), Do::Press))
        );
        assert_eq!(m.receive(cc, 0), None);
        // an expression pedal resting high does not repeat
        assert!(m.receive(cc, 90).is_some());
        assert_eq!(m.receive(cc, 91), None);
        m.toggle_follow(Target::Bypass(Fx::Delay));
        assert_eq!(m.receive(cc, 0).unwrap().1, Do::Switch(false));

        // the same source moves to the new target; a target has one source
        m.bind(cc, Target::RackValue(1, 2));
        assert!(m.get(Target::Bypass(Fx::Delay)).is_none());
        assert_eq!(m.receive(cc, 5).unwrap().1, Do::Value(5));
        let (pc, _) = Source::parse(&[0xC3, 7]).unwrap();
        m.bind(pc, Target::PresetNext);
        assert_eq!(m.receive(pc, 127).unwrap().1, Do::Press);
        assert_eq!(m.receive(pc, 127).unwrap().1, Do::Press);

        let dir = tempfile::tempdir().unwrap();
        m.save(dir.path()).unwrap();
        let back = Map::load(dir.path());
        assert_eq!(back.bindings.len(), 2);
        assert_eq!(back.get(Target::PresetNext).unwrap().source, pc);
        m.remove(Target::PresetNext);
        m.save(dir.path()).unwrap();
        assert_eq!(Map::load(dir.path()).bindings.len(), 1);
    }

    #[test]
    fn keys_round_trip() {
        let all = [
            Target::PresetNext,
            Target::PresetPrev,
            Target::Tap,
            Target::Bypass(Fx::Eq2),
            Target::RackOn(7),
            Target::RackValue(0, 2),
            Target::PcFx(5),
            Target::Level(2),
            Target::Play,
            Target::Record,
            Target::Rewind,
            Target::LoopCycle,
            Target::LoopStop,
            Target::Drums,
        ];
        for t in all {
            assert_eq!(Target::from_key(&t.key()), Some(t), "{}", t.key());
        }
        assert_eq!(Target::from_key("rack:16:on"), None);
    }
}
