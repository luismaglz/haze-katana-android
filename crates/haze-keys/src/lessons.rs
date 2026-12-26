//! Songs cut into steps a beginner can take, and what has been learnt so far.

use crate::lang::t;
use crate::{diary, disk, songs};
use psr_core::{fingers, Hand, Mode, Note, Part, Report, Setup, Song};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Below this many percent a slower tempo is offered.
pub const POOR: u32 = 60;
/// Tempo in percent of the written one.
pub const TEMPO: (u32, u32) = (30, 120);
/// A bar below this many percent comes back the next day.
const WEAK: u32 = 85;
/// Bars learnt at once.
const CHUNK: usize = 4;
/// The group after the built-in ones.
pub const OWN: usize = songs::GROUPS.len();
/// The group of an exercise made to order; it is not among the songs.
pub const DRILL: usize = OWN + 1;
/// Removed songs go to this folder beside the others.
pub const BIN: &str = "trash";
/// A MIDI file bigger than this is not a song for the keys.
const BIGGEST: u64 = 8 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    /// bars, `to` included
    pub from: usize,
    pub to: usize,
    pub part: Part,
    /// the last step: the song from start to end
    pub whole: bool,
    /// one bar that went badly the last time
    pub review: bool,
}

pub struct Lesson {
    /// the key in the progress file
    pub id: String,
    pub title: String,
    pub author: String,
    /// 1..=5, 0: unknown (the player's own file)
    pub level: u8,
    /// index into [`songs::GROUPS`]; [`OWN`]: the player's file
    pub group: usize,
    pub song: Arc<Song>,
    pub steps: Vec<Step>,
    /// written down by a person: for every note with this key
    fixed: &'static [(Hand, u8, u8)],
    /// suggested, one for each note
    fingers: Vec<Option<u8>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Learnt {
    pub done: BTreeSet<usize>,
    /// best percent of each bar
    pub bars: BTreeMap<usize, u32>,
    /// percent of each bar the last time
    pub last: BTreeMap<usize, u32>,
    /// when that was, see [`crate::diary::today`]
    pub day: u32,
    /// tempo of each step, when changed
    pub tempo: BTreeMap<usize, u32>,
}

pub type Swapped = BTreeSet<(u32, u8)>;

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    songs: HashMap<String, Learnt>,
    /// notes given to the other hand: (thousandth of a second, key)
    hands: HashMap<String, Swapped>,
    pub last: Option<String>,
    #[serde(skip)]
    path: Option<PathBuf>,
}

impl Progress {
    pub fn load(path: PathBuf) -> Progress {
        let mut p: Progress = disk::load(&path);
        p.path = Some(path);
        p
    }

    pub fn save(&self) {
        disk::save(self.path.as_deref(), self);
    }

    pub fn of(&self, id: &str) -> Learnt {
        self.songs.get(id).cloned().unwrap_or_default()
    }

    /// `first`: when nothing was chosen for this step yet.
    pub fn tempo(&self, id: &str, step: usize, first: u32) -> u32 {
        let t = self.songs.get(id).and_then(|l| l.tempo.get(&step)).copied();
        t.unwrap_or(first).clamp(TEMPO.0, TEMPO.1)
    }

    pub fn set_tempo(&mut self, id: &str, step: usize, percent: u32) {
        let l = self.songs.entry(id.into()).or_default();
        l.tempo.insert(step, percent.clamp(TEMPO.0, TEMPO.1));
    }

    /// Give the notes the player chose to the other hand.
    pub fn arrange(&self, l: &mut Lesson) {
        if let Some(s) = self.hands.get(&l.id) {
            l.swap(s);
        }
    }

    /// Give one note of the lesson to the other hand. What was learnt stays with its step.
    pub fn swap(&mut self, l: &mut Lesson, note: usize) {
        let Some(n) = l.song.notes.get(note) else {
            return;
        };
        let mark = mark(n);
        let set = self.hands.entry(l.id.clone()).or_default();
        if !set.remove(&mark) {
            set.insert(mark);
        }
        let old = l.steps.clone();
        l.swap(&[mark].into());
        if let Some(k) = self.songs.get_mut(&l.id) {
            let now = |i: &usize| l.steps.iter().position(|s| old.get(*i) == Some(s));
            k.done = k.done.iter().filter_map(now).collect();
            let tempo = std::mem::take(&mut k.tempo);
            k.tempo = tempo
                .iter()
                .filter_map(|(i, t)| Some((now(i)?, *t)))
                .collect();
        }
    }

    /// The bar that went worst the last time, when it is worth another try.
    pub fn weakest(&self, id: &str) -> Option<usize> {
        let l = self.songs.get(id)?;
        let bars = l.last.iter().filter(|(_, p)| **p < WEAK);
        bars.min_by_key(|(_, p)| **p).map(|(b, _)| *b)
    }

    /// Returns whether the step is learnt with this pass: at least `good` percent.
    pub fn pass(&mut self, id: &str, step: Option<usize>, r: &Report, good: u32) -> bool {
        let l = self.songs.entry(id.into()).or_default();
        for (bar, t) in &r.bars {
            if let Some(p) = t.percent() {
                let best = l.bars.entry(*bar).or_default();
                *best = p.max(*best);
                l.last.insert(*bar, p);
            }
        }
        let good = r.total.percent().is_some_and(|p| p >= good);
        l.day = diary::today();
        if let Some(step) = step.filter(|_| good) {
            l.done.insert(step);
        }
        good
    }
}

/// How a note is found again when the file is read the next time.
fn mark(n: &Note) -> (u32, u8) {
    ((n.start * 1000.0).round() as u32, n.key)
}

impl Lesson {
    pub fn new(id: &str, title: &str, author: &str, level: u8, song: Song) -> Lesson {
        Lesson {
            id: id.into(),
            title: title.into(),
            author: author.into(),
            level,
            group: OWN,
            steps: steps(&song),
            fixed: &[],
            fingers: fingers::suggest(&song.notes),
            song: Arc::new(song),
        }
    }

    /// A file of the player keeps its own name.
    pub fn title(&self) -> &str {
        if self.group == OWN {
            &self.title
        } else {
            t(&self.title)
        }
    }

    pub fn setup(&self, step: usize, mode: Mode, percent: u32) -> Setup {
        let s = self.steps[step];
        Setup {
            mode,
            part: s.part,
            speed: percent as f64 / 100.0,
            section: Some(self.song.section(s.from, s.to)),
            ..Setup::default()
        }
    }

    fn swap(&mut self, which: &Swapped) {
        let song = Arc::make_mut(&mut self.song);
        for n in song.notes.iter_mut().filter(|n| which.contains(&mark(n))) {
            n.hand = match n.hand {
                Hand::Left => Hand::Right,
                Hand::Right => Hand::Left,
            };
        }
        self.steps = steps(song);
        self.fingers = fingers::suggest(&song.notes);
    }

    /// Put the bar that went badly after the other steps, instead of the one there was.
    pub fn review(&mut self, bar: Option<usize>) {
        self.steps.retain(|s| !s.review);
        self.steps.extend(bar.map(|b| Step {
            from: b,
            to: b,
            part: Part::Both,
            whole: false,
            review: true,
        }));
    }

    /// Steps to be learnt.
    pub fn count(&self) -> usize {
        self.steps.iter().filter(|s| !s.review).count()
    }

    pub fn finger(&self, n: &Note) -> Option<u8> {
        let f = self.fixed.iter().find(|f| (f.0, f.1) == (n.hand, n.key));
        if let Some(f) = f {
            return Some(f.2);
        }
        let notes = &self.song.notes;
        let i = notes.partition_point(|o| (o.start, o.key) < (n.start, n.key));
        self.fingers.get(i).copied().flatten()
    }

    /// Beats a minute at the written tempo where `step` starts.
    pub fn bpm(&self, step: usize) -> f64 {
        60.0 / self.song.beat(self.steps[step].from).max(0.01)
    }

    pub fn first_open(&self, l: &Learnt) -> usize {
        let all = self.count();
        (0..all).find(|i| !l.done.contains(i)).unwrap_or(all - 1)
    }
}

fn steps(song: &Song) -> Vec<Step> {
    let last = song
        .notes
        .iter()
        .map(|n| song.bar_at(n.start))
        .max()
        .unwrap_or(0);
    let mut out = vec![];
    for from in (0..=last).step_by(CHUNK) {
        let to = (from + CHUNK - 1).min(last);
        let has = |h: Hand| {
            let mut n = song.notes.iter();
            n.any(|n| n.hand == h && (from..=to).contains(&song.bar_at(n.start)))
        };
        let (r, l) = (has(Hand::Right), has(Hand::Left));
        let mut add = |part| {
            out.push(Step {
                from,
                to,
                part,
                whole: false,
                review: false,
            })
        };
        if r {
            add(Part::One(Hand::Right));
        }
        if l {
            add(Part::One(Hand::Left));
        }
        if r && l {
            add(Part::Both);
        }
    }
    if out.iter().any(|s| s.from > 0) || out.is_empty() {
        out.push(Step {
            from: 0,
            to: last,
            part: Part::Both,
            whole: true,
            review: false,
        });
    }
    out
}

/// The songs that come with the app.
pub fn built_in() -> Vec<Lesson> {
    use Hand::{Left as L, Right as R};
    let ode = "E4 E4 F4 G4 | G4 F4 E4 D4 | C4 C4 D4 E4 | ";
    let ode = songs::Tune {
        id: "ode",
        title: "Ode to Joy",
        author: "Ludwig van Beethoven",
        group: 0,
        level: 1,
        beats: 4,
        bpm: 100.0,
        right: format!("{ode} E4:1.5 D4:.5 D4:2 | {ode} D4:1.5 C4:.5 C4:2"),
        how: songs::Left::Notes,
        left: "C3:4 G3:4 C3:4 G3:4 C3:4 G3:4 C3:4 C3:4".into(),
    };
    let lesson = |t: &songs::Tune| Lesson {
        group: t.group,
        ..Lesson::new(t.id, t.title, t.author, t.level, t.song())
    };
    let mut out = vec![Lesson {
        // five keys, five fingers, the hand never moves
        fixed: &[
            (R, 60, 1),
            (R, 62, 2),
            (R, 64, 3),
            (R, 65, 4),
            (R, 67, 5),
            (L, 48, 5),
            (L, 55, 1),
        ],
        ..lesson(&ode)
    }];
    out.extend(songs::all().iter().map(lesson));
    let bpm = 100.0;
    let beat = 60.0 / bpm;
    let minuet = include_str!("../../psr-core/tests/data/minuet.txt")
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| {
            let v: Vec<&str> = l.split(' ').collect();
            let hand = if v[3] == "L" { L } else { R };
            Note {
                start: v[0].parse::<f64>().expect("start") * beat,
                end: v[1].parse::<f64>().expect("end") * beat,
                key: v[2].parse().expect("key"),
                velocity: if hand == R { 82 } else { 64 },
                hand,
            }
        })
        .collect();
    out.push(Lesson {
        group: 3,
        ..Lesson::new(
            "minuet",
            "Minuet in G major",
            "Christian Petzold",
            4,
            songs::song("Minuet in G major", minuet, 3, bpm),
        )
    });
    // stable: the ode stays the first of all
    out.sort_by_key(|l| (l.group, l.level));
    out
}

pub fn read(path: &Path) -> Result<Lesson, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > BIGGEST {
        return Err("the file is too big for a MIDI song".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let song = Song::from_midi(&bytes, &name)?;
    let id = path.file_name().unwrap_or_default().to_string_lossy();
    // the title inside is often "untitled" or the name of a program
    Ok(Lesson::new(
        &format!("midi/{id}"),
        &name.replace('_', " "),
        "Your file",
        0,
        song,
    ))
}

/// The player's own songs, by name.
pub fn own(dir: &Path) -> Vec<Lesson> {
    let Ok(files) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut paths: Vec<PathBuf> = files.flatten().map(|f| f.path()).collect();
    paths.sort();
    let midi = |p: &PathBuf| {
        p.extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("mid") || x.eq_ignore_ascii_case("midi"))
    };
    let read = |p: &PathBuf| read(p).map_err(|e| eprintln!("{}: {e}", p.display())).ok();
    paths.iter().filter(|p| midi(p)).filter_map(read).collect()
}

/// Copy a file in among the player's songs. Never replaces one.
pub fn add(dir: &Path, file: &Path) -> Result<Lesson, String> {
    read(file)?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let name = file.file_name().ok_or("this is not a file")?;
    let to = dir.join(name);
    if to.exists() {
        return Err("a song with this name is already here".into());
    }
    std::fs::copy(file, &to).map_err(|e| e.to_string())?;
    read(&to)
}

/// The first free name for a recording among the player's songs; its sound has the same one.
pub fn free(dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = (1..)
        .map(|i| dir.join(format!("{} {i}.mid", t("Recording"))))
        .find(|p| !p.exists() && !p.with_extension("wav").exists());
    Ok(path.ok_or("no free name left")?)
}

/// Keep a recording in this file.
pub fn keep(path: &Path, notes: &[Note], beats: u8, bpm: f64) -> Result<Lesson, String> {
    let bytes = Song::to_midi(notes, beats, bpm);
    std::fs::write(path, bytes).map_err(|e| e.to_string())?;
    read(path)
}

/// Move one of the player's songs to the [`BIN`] folder beside it.
pub fn discard(dir: &Path, id: &str) -> Result<(), String> {
    let name = id
        .strip_prefix("midi/")
        .ok_or("this is not your own song")?;
    let bin = dir.join(BIN);
    std::fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
    let to = (0..)
        .map(|i| match i {
            0 => bin.join(name),
            _ => bin.join(format!("{i} {name}")),
        })
        .find(|p| !p.exists())
        .ok_or("no free name left")?;
    // the sound goes with its notes
    let sound = dir.join(name).with_extension("wav");
    if sound.exists() {
        let _ = std::fs::rename(sound, to.with_extension("wav"));
    }
    std::fs::rename(dir.join(name), to).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use psr_core::{Out, Player};

    /// Someone who plays every note right gets through every step of every song.
    #[test]
    fn every_step_can_be_learnt() {
        for l in built_in() {
            let mut progress = Progress::default();
            for i in 0..l.steps.len() {
                let mut p = Player::new(l.song.clone(), l.setup(i, Mode::Wait, 60));
                let mut out = vec![];
                for _ in 0..100_000 {
                    p.advance(0.05, &mut out);
                    for k in p.waiting().collect::<Vec<_>>() {
                        p.press(k, &mut out);
                        p.release(k);
                    }
                    if p.finished() {
                        break;
                    }
                }
                let pass = out.iter().find_map(|o| match o {
                    Out::Pass(r) => Some(r),
                    _ => None,
                });
                let r = pass.unwrap_or_else(|| panic!("{} {i}: never ends", l.title));
                assert_eq!(r.total.percent(), Some(100), "{} {i}", l.title);
                assert!(progress.pass(&l.id, Some(i), r, 90));
            }
            let learnt = progress.of(&l.id);
            assert_eq!(learnt.done.len(), l.steps.len());
            assert_eq!(learnt.bars.len(), l.song.bars.len(), "{}", l.title);
        }
    }

    #[test]
    fn hands_of_a_song_are_equally_long() {
        for l in built_in() {
            let end = |h| {
                let n = l.song.notes.iter().filter(|n| n.hand == h);
                n.map(|n| l.song.bar_at(n.start)).max()
            };
            assert_eq!(end(Hand::Left), end(Hand::Right), "{}", l.title);
            let keys = l.song.notes.iter().all(|n| (36..=96).contains(&n.key));
            assert!(keys, "{}: outside the 61 keys", l.title);
        }
    }

    #[test]
    fn a_recording_is_kept_beside_the_others_and_can_be_thrown_away() {
        let dir = std::env::temp_dir().join(format!("haze-keys-rec-{}", std::process::id()));
        let songs = built_in();
        let ode = songs.iter().find(|l| l.id == "ode").unwrap();
        let notes = &ode.song.notes;
        let a = keep(&free(&dir).unwrap(), notes, 4, 100.0).unwrap();
        // the sound of another one is already there
        std::fs::write(dir.join("Recording 2.wav"), "").unwrap();
        assert!(free(&dir).unwrap().ends_with("Recording 3.mid"));
        std::fs::remove_file(dir.join("Recording 2.wav")).unwrap();
        std::fs::write(dir.join("Recording 1.wav"), "").unwrap();
        let b = keep(&free(&dir).unwrap(), notes, 4, 100.0).unwrap();
        assert_eq!(
            (a.title.as_str(), b.title.as_str()),
            ("Recording 1", "Recording 2")
        );
        assert_eq!(a.song.notes.len(), notes.len());
        assert_eq!(a.song.bars.len(), 8);
        discard(&dir, &a.id).unwrap();
        assert_eq!(own(&dir).len(), 1);
        assert!(dir.join("trash/Recording 1.mid").exists());
        assert!(dir.join("trash/Recording 1.wav").exists());
        assert!(discard(&dir, "ode").is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_note_changes_hands_and_what_was_learnt_stays_with_its_step() {
        let ode = || built_in().into_iter().find(|l| l.id == "ode").unwrap();
        let mut l = ode();
        let mut p = Progress::default();
        // right 1-4, left 1-4, both 1-4, right 5-8 ...
        assert_eq!(l.steps[4].part, Part::One(Hand::Left));
        let k = p.songs.entry("ode".into()).or_default();
        k.done = [0, 3].into();
        k.tempo.insert(3, 90);
        // the only two notes of the left hand in the first four bars... all of them
        let first: Vec<usize> = (0..l.song.notes.len())
            .filter(|i| l.song.notes[*i].hand == Hand::Left)
            .filter(|i| l.song.bar_at(l.song.notes[*i].start) < 4)
            .collect();
        for i in &first {
            p.swap(&mut l, *i);
        }
        assert_eq!(l.steps[1].from, 4, "nothing is left for the left hand");
        let now = p.of("ode");
        assert_eq!(now.done, [0, 1].into());
        assert_eq!(p.tempo("ode", 1, 50), 90);
        // the same after a restart
        let mut again = ode();
        p.arrange(&mut again);
        assert_eq!(again.steps, l.steps);
        // and back
        p.swap(&mut l, first[0]);
        assert_eq!(l.steps[1].part, Part::One(Hand::Left));
    }

    #[test]
    fn the_weakest_bar_comes_back_until_it_goes_well() {
        let mut l = built_in().remove(0);
        let mut p = Progress::default();
        let mut r = Report::default();
        for (bar, wrong) in [(0, 0), (1, 5), (2, 2)] {
            let t = r.bars.entry(bar).or_default();
            (t.correct, t.wrong) = (5, wrong);
        }
        r.total.correct = 5;
        p.pass(&l.id, Some(0), &r, 90);
        assert_eq!(p.weakest(&l.id), Some(1));
        let steps = l.count();
        l.review(Some(1));
        l.review(Some(1));
        assert_eq!((l.count(), l.steps.len()), (steps, steps + 1));
        r.bars.get_mut(&1).unwrap().wrong = 0;
        p.pass(&l.id, None, &r, 90);
        assert_eq!(p.weakest(&l.id), Some(2));
        assert_eq!(p.of(&l.id).done, [0].into());
    }

    #[test]
    fn progress_survives_a_restart_and_a_damaged_file_is_kept() {
        let dir = std::env::temp_dir().join(format!("haze-keys-test-{}", std::process::id()));
        let file = dir.join("progress.json");
        let mut p = Progress::load(file.clone());
        p.set_tempo("ode", 2, 500);
        p.last = Some("ode".into());
        p.save();
        let q = Progress::load(file.clone());
        assert_eq!((q.tempo("ode", 2, 60), q.tempo("ode", 0, 50)), (120, 50));
        assert_eq!(q.last.as_deref(), Some("ode"));
        std::fs::write(&file, "{oops").unwrap();
        assert!(Progress::load(file.clone()).last.is_none());
        assert!(file.with_extension("json.bad").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
