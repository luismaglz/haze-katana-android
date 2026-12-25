//! A standard MIDI file as a list of notes in seconds, each with a hand.

use crate::hands::{self, Hand};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};
use std::collections::{BTreeMap, HashMap};

/// General MIDI drums: not something to play on the keys.
const DRUMS: u8 = 9;
/// A file made of nothing but broken time signatures must not fill the memory.
const MAX_BARS: usize = 10_000;
/// Zero-length notes exist in real files; they still have to be seen and played.
const SHORTEST: f64 = 0.05;

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    /// seconds at the written tempo
    pub start: f64,
    pub end: f64,
    /// MIDI number, 60 = middle C
    pub key: u8,
    pub velocity: u8,
    pub hand: Hand,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub title: String,
    /// by start, then by key
    pub notes: Vec<Note>,
    /// start of every bar in seconds; never empty, first at 0
    pub bars: Vec<f64>,
    /// beats in each bar
    pub beats: Vec<u8>,
    /// end of the last note
    pub length: f64,
}

/// Tick to seconds.
struct Clock {
    /// (tick, seconds, seconds per tick) of every tempo change
    map: Vec<(u64, f64, f64)>,
}

impl Clock {
    fn new(timing: Timing, mut tempos: Vec<(u64, u32)>) -> Result<Clock, String> {
        let ppq = match timing {
            Timing::Metrical(p) if p.as_int() > 0 => p.as_int() as f64,
            Timing::Timecode(fps, sub) if sub > 0 => {
                let map = vec![(0, 0.0, 1.0 / (fps.as_f32() as f64 * sub as f64))];
                return Ok(Clock { map });
            }
            _ => return Err("the MIDI file has no time division".into()),
        };
        tempos.sort_by_key(|t| t.0);
        let per_tick = |us: u32| us.max(1) as f64 / 1e6 / ppq;
        // 120 BPM until the file says otherwise
        let mut map = vec![(0, 0.0, per_tick(500_000))];
        for (tick, us) in tempos {
            let (t0, s0, k) = map[map.len() - 1];
            let at = s0 + (tick - t0) as f64 * k;
            if tick == t0 {
                map.pop();
            }
            map.push((tick, at, per_tick(us)));
        }
        Ok(Clock { map })
    }

    fn at(&self, tick: u64) -> f64 {
        let i = self.map.partition_point(|m| m.0 <= tick).max(1) - 1;
        let (t0, s0, k) = self.map[i];
        s0 + (tick - t0) as f64 * k
    }
}

struct Raw {
    on: u64,
    off: u64,
    key: u8,
    velocity: u8,
    part: usize,
}

impl Song {
    /// Read a .mid file. `name` is the title if the file has none.
    pub fn from_midi(bytes: &[u8], name: &str) -> Result<Song, String> {
        // midly 0.5.3 negates this byte; -128 overflows, which panics in debug builds
        let header = bytes.windows(4).position(|w| w == b"MThd");
        if header.and_then(|h| bytes.get(h + 12)) == Some(&0x80) {
            return Err("the MIDI file has a damaged header".into());
        }
        let smf = Smf::parse(bytes).map_err(|e| format!("to nie jest plik MIDI: {e}"))?;
        let mut tempos = vec![];
        let mut signatures = vec![];
        let mut title = None;
        // one part per track and channel: the unit that can be a hand
        let mut parts: BTreeMap<(usize, u8), usize> = BTreeMap::new();
        let mut names: Vec<String> = vec![];
        let mut raw: Vec<Raw> = vec![];
        let mut last = 0;
        for (t, track) in smf.tracks.iter().enumerate() {
            let mut tick = 0u64;
            let mut track_name = String::new();
            let mut open: HashMap<(u8, u8), usize> = HashMap::new();
            for ev in track {
                tick += ev.delta.as_int() as u64;
                match ev.kind {
                    TrackEventKind::Meta(MetaMessage::Tempo(us)) => {
                        tempos.push((tick, us.as_int()))
                    }
                    TrackEventKind::Meta(MetaMessage::TimeSignature(n, d, _, _)) => {
                        signatures.push((tick, n, d))
                    }
                    TrackEventKind::Meta(MetaMessage::TrackName(n)) => {
                        track_name = String::from_utf8_lossy(n).trim().to_string();
                        if t == 0 && !track_name.is_empty() {
                            title.get_or_insert(track_name.clone());
                        }
                    }
                    TrackEventKind::Midi { channel, message } => {
                        let ch = channel.as_int();
                        let (key, velocity) = match message {
                            MidiMessage::NoteOn { key, vel } => (key.as_int(), vel.as_int()),
                            MidiMessage::NoteOff { key, .. } => (key.as_int(), 0),
                            _ => continue,
                        };
                        if ch == DRUMS {
                            continue;
                        }
                        // a second note-on of a sounding key ends the first
                        if let Some(i) = open.remove(&(ch, key)) {
                            raw[i].off = tick;
                        }
                        if velocity > 0 {
                            let n = parts.len();
                            let part = *parts.entry((t, ch)).or_insert(n);
                            open.insert((ch, key), raw.len());
                            raw.push(Raw {
                                on: tick,
                                off: tick,
                                key,
                                velocity,
                                part,
                            });
                        }
                    }
                    _ => {}
                }
            }
            // keys the file never released
            for i in open.into_values() {
                raw[i].off = tick;
            }
            names.resize(parts.len(), track_name);
            last = last.max(tick);
        }
        if raw.is_empty() {
            return Err("there are no notes to play in the file".into());
        }

        let clock = Clock::new(smf.header.timing, tempos)?;
        raw.sort_by_key(|r| (r.on, r.key));
        let keys: Vec<hands::Key> = raw
            .iter()
            .map(|r| {
                let start = clock.at(r.on);
                hands::Key {
                    start,
                    end: clock.at(r.off).max(start + SHORTEST),
                    key: r.key,
                }
            })
            .collect();
        let part: Vec<usize> = raw.iter().map(|r| r.part).collect();
        let hands = hands::assign(&keys, &part, &names);
        let notes: Vec<Note> = keys
            .iter()
            .zip(&raw)
            .zip(hands)
            .map(|((k, r), hand)| Note {
                start: k.start,
                end: k.end,
                key: k.key,
                velocity: r.velocity,
                hand,
            })
            .collect();
        let length = notes.iter().fold(0.0, |m: f64, n| m.max(n.end));
        let (bars, beats) = match smf.header.timing {
            Timing::Metrical(p) => bars(p.as_int() as u64, signatures, last)
                .into_iter()
                .map(|(t, n)| (clock.at(t), n))
                .unzip(),
            // no beats in such a file
            Timing::Timecode(..) => (vec![0.0], vec![4]),
        };
        Ok(Song {
            title: title.unwrap_or_else(|| name.to_string()),
            notes,
            bars,
            beats,
            length,
        })
    }

    /// A one-track MIDI file of these notes.
    pub fn to_midi(notes: &[Note], beats: u8, bpm: f64) -> Vec<u8> {
        const PPQ: u16 = 480;
        let bpm = bpm.clamp(10.0, 600.0);
        let tick = |t: f64| (t.max(0.0) * bpm / 60.0 * PPQ as f64).round() as u32;
        // `false` sorts first: a key is let go before it is pressed again
        let mut keys: Vec<(u32, bool, u8, u8)> = vec![];
        for n in notes {
            let on = tick(n.start);
            keys.push((on, true, n.key & 127, n.velocity.clamp(1, 127)));
            keys.push((tick(n.end).max(on + 1), false, n.key & 127, 0));
        }
        keys.sort();
        let meta = |m| TrackEvent {
            delta: 0.into(),
            kind: TrackEventKind::Meta(m),
        };
        let beat = (60_000_000.0 / bpm) as u32;
        let mut track = vec![
            meta(MetaMessage::Tempo(beat.into())),
            meta(MetaMessage::TimeSignature(beats.max(1), 2, 24, 8)),
        ];
        let mut last = 0;
        for (at, on, key, vel) in keys {
            let (key, vel) = (key.into(), vel.into());
            let message = if on {
                MidiMessage::NoteOn { key, vel }
            } else {
                MidiMessage::NoteOff { key, vel }
            };
            track.push(TrackEvent {
                delta: (at - last).into(),
                kind: TrackEventKind::Midi {
                    channel: 0.into(),
                    message,
                },
            });
            last = at;
        }
        track.push(meta(MetaMessage::EndOfTrack));
        let mut out = vec![];
        Smf {
            header: Header::new(Format::SingleTrack, Timing::Metrical(PPQ.into())),
            tracks: vec![track],
        }
        .write_std(&mut out)
        .expect("memory takes everything");
        out
    }

    /// The bar (from 0) sounding at `t` seconds.
    pub fn bar_at(&self, t: f64) -> usize {
        // a hair of tolerance: the same tick can round either way
        self.bars.partition_point(|b| *b <= t + 1e-6).max(1) - 1
    }

    /// Seconds from one beat to the next in `bar`, at the written tempo.
    pub fn beat(&self, bar: usize) -> f64 {
        let bar = bar.min(self.bars.len() - 1);
        let beats = self.beats.get(bar).map_or(4, |b| *b).max(1) as f64;
        match self.bars.get(bar + 1) {
            Some(end) => (end - self.bars[bar]) / beats,
            // the last bar may be cut short; the one before it is whole
            None if bar > 0 => self.beat(bar - 1),
            None => 0.5,
        }
    }

    /// From the start of bar `from` to the end of bar `to`, in seconds.
    pub fn section(&self, from: usize, to: usize) -> (f64, f64) {
        let last = self.bars.len() - 1;
        let (from, to) = (from.min(last), to.min(last).max(from.min(last)));
        let end = self.bars.get(to + 1).copied().unwrap_or(self.length);
        (self.bars[from], end.max(self.bars[from]))
    }
}

fn bars(ppq: u64, mut signatures: Vec<(u64, u8, u8)>, last: u64) -> Vec<(u64, u8)> {
    signatures.sort_by_key(|s| s.0);
    let length = |n: u8, d: u8| {
        let n = if n == 0 { 4 } else { n as u64 };
        ((ppq * 4 * n) >> d.min(6)).max(1)
    };
    let mut out: Vec<(u64, u8)> = vec![];
    let mut bar = length(4, 2);
    let mut beats = 4;
    let mut at = 0;
    let mut next = signatures.into_iter().peekable();
    while out.len() < MAX_BARS {
        while let Some((_, n, d)) = next.next_if(|s| s.0 <= at) {
            bar = length(n, d);
            beats = n.max(1);
        }
        out.push((at, beats));
        at += bar;
        // a new signature always starts a bar
        if let Some(s) = next.peek() {
            at = at.min(s.0);
        }
        if at >= last {
            break;
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use midly::num::{u15, u24, u28, u4, u7};
    use midly::{Format, Header, TrackEvent};

    type Ev = (u32, TrackEventKind<'static>);

    pub fn on(ch: u8, key: u8, vel: u8) -> TrackEventKind<'static> {
        TrackEventKind::Midi {
            channel: u4::new(ch),
            message: MidiMessage::NoteOn {
                key: u7::new(key),
                vel: u7::new(vel),
            },
        }
    }

    fn meta(m: MetaMessage<'static>) -> TrackEventKind<'static> {
        TrackEventKind::Meta(m)
    }

    /// Events at absolute ticks, 480 per quarter.
    pub fn file(tracks: Vec<Vec<Ev>>) -> Vec<u8> {
        let mut smf = Smf::new(Header::new(
            Format::Parallel,
            Timing::Metrical(u15::new(480)),
        ));
        for t in tracks {
            let mut at = 0;
            let mut out: Vec<TrackEvent> = vec![];
            for (tick, kind) in t {
                out.push(TrackEvent {
                    delta: u28::new(tick - at),
                    kind,
                });
                at = tick;
            }
            out.push(TrackEvent {
                delta: u28::new(0),
                kind: meta(MetaMessage::EndOfTrack),
            });
            smf.tracks.push(out);
        }
        let mut b = vec![];
        smf.write(&mut b).unwrap();
        b
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} != {b}");
    }

    #[test]
    fn times_follow_the_tempo_changes() {
        // 120 BPM for two beats, then 60 BPM; the tempo sits in a track of its own
        let b = file(vec![
            vec![(960, meta(MetaMessage::Tempo(u24::new(1_000_000))))],
            vec![
                (0, on(0, 60, 80)),
                (480, on(0, 60, 0)),
                (1440, on(0, 62, 80)),
                (1920, on(0, 62, 0)),
            ],
        ]);
        let s = Song::from_midi(&b, "x").unwrap();
        near(s.notes[0].end, 0.5);
        near(s.notes[1].start, 2.0);
        near(s.length, 3.0);
        assert_eq!(s.title, "x");
    }

    #[test]
    fn a_written_file_reads_back_the_same() {
        let note = |start, end, key, velocity| Note {
            start,
            end,
            key,
            velocity,
            hand: Hand::Right,
        };
        // the second note is the same key again, at the moment the first ends
        let notes = [
            note(0.0, 0.5, 60, 80),
            note(0.5, 2.5, 60, 33),
            note(0.5, 1.0, 72, 127),
        ];
        let s = Song::from_midi(&Song::to_midi(&notes, 3, 90.0), "x").unwrap();
        assert_eq!(s.notes.len(), 3);
        for (a, b) in s.notes.iter().zip(&notes) {
            assert!(
                (a.start - b.start).abs() < 2e-3 && (a.end - b.end).abs() < 2e-3,
                "{a:?}"
            );
            assert_eq!((a.key, a.velocity), (b.key, b.velocity));
        }
        // three quarters at 90 BPM: two seconds a bar
        assert!((s.bars[1] - s.bars[0] - 2.0).abs() < 1e-3);
    }

    #[test]
    fn a_tempo_at_the_start_replaces_the_default() {
        let b = file(vec![vec![
            (0, meta(MetaMessage::Tempo(u24::new(1_000_000)))),
            (0, on(0, 60, 80)),
            (480, on(0, 60, 0)),
        ]]);
        near(Song::from_midi(&b, "").unwrap().notes[0].end, 1.0);
    }

    #[test]
    fn bars_follow_the_time_signatures() {
        // one bar of 4/4, then 3/4
        let b = file(vec![vec![
            (0, on(0, 60, 80)),
            (100, on(0, 60, 0)),
            (1920, meta(MetaMessage::TimeSignature(3, 2, 24, 8))),
            (5000, on(0, 60, 80)),
            (5100, on(0, 60, 0)),
        ]]);
        let s = Song::from_midi(&b, "").unwrap();
        let want = [0.0, 2.0, 3.5, 5.0];
        assert_eq!(s.bars.len(), want.len());
        s.bars.iter().zip(want).for_each(|(a, b)| near(*a, b));
        assert_eq!(s.bar_at(1.99), 0);
        assert_eq!(s.bar_at(2.0), 1);
        assert_eq!(s.bar_at(99.0), 3);
        assert_eq!(s.section(1, 2), (2.0, 5.0));
        assert_eq!(s.section(3, 99).1, s.length);
    }

    #[test]
    fn repeated_unreleased_and_empty_notes_all_get_a_length() {
        let b = file(vec![vec![
            (0, on(0, 60, 80)),
            (480, on(0, 60, 80)),
            (960, on(0, 64, 80)),
            (960, on(0, 64, 0)),
            (1440, on(0, 61, 0)),
        ]]);
        let s = Song::from_midi(&b, "").unwrap();
        near(s.notes[0].end, 0.5);
        near(s.notes[1].end, 1.5);
        near(s.notes[2].end - s.notes[2].start, SHORTEST);
    }

    #[test]
    fn drums_are_left_out_and_a_file_without_notes_is_an_error() {
        let b = file(vec![vec![(0, on(9, 36, 80)), (10, on(9, 36, 0))]]);
        assert!(Song::from_midi(&b, "").is_err());
        assert!(Song::from_midi(b"", "").is_err());
        assert!(Song::from_midi(b"RIFF not midi", "").is_err());
    }

    #[test]
    fn damaged_files_never_panic() {
        let good = file(vec![
            vec![
                (0, meta(MetaMessage::TimeSignature(4, 2, 24, 8))),
                (10, meta(MetaMessage::Tempo(u24::new(400_000)))),
            ],
            vec![(0, on(0, 60, 80)), (480, on(0, 60, 0)), (500, on(1, 40, 9))],
        ]);
        let mut seed = 1u32;
        for _ in 0..20_000 {
            let mut b = good.clone();
            for _ in 0..3 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let i = (seed >> 8) as usize % b.len();
                b[i] = (seed >> 24) as u8;
            }
            if let Ok(s) = Song::from_midi(&b, "") {
                assert!(s.notes.iter().all(|n| n.end > n.start && n.start >= 0.0));
                assert!(s.bars.windows(2).all(|w| w[0] <= w[1]));
            }
        }
    }
}
