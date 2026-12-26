//! The recorder's takes on disk: `<library>/takes/track-N.wav` (left, right, DI) and the mixer
//! in `takes.json`. One worker thread does everything in order: a take can be hundreds of
//! megabytes.

use haze_dsp::recorder::TRACKS;
use haze_dsp::Studio;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;

const MIXER: &str = "takes.json";

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Channel {
    level: f32,
    pan: f32,
    mute: bool,
    /// the DI came from the DI player
    player: bool,
}

impl Default for Channel {
    fn default() -> Self {
        Channel {
            level: 1.0,
            pan: 0.0,
            mute: false,
            player: false,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Mixer {
    tracks: Vec<Channel>,
}

pub fn dir(root: &Path) -> PathBuf {
    root.join("takes")
}

fn file(dir: &Path, t: usize) -> PathBuf {
    dir.join(format!("track-{}.wav", t + 1))
}

/// Is there anything to load?
pub fn any(dir: &Path) -> bool {
    (0..TRACKS).any(|t| file(dir, t).is_file())
}

/// Write what changed. Every take is tried, the first error is returned.
pub fn save(studio: &Studio, dir: &Path) -> Result<(), String> {
    if studio.length() == 0 && !dir.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut first = Ok(());
    for t in 0..TRACKS {
        // a take recorded over meanwhile is saved when that recording stops
        if let Err(e) = studio.save(t, &file(dir, t)) {
            first = first.and(Err(format!("track {}: {e}", t + 1)));
        }
    }
    if first.is_ok() {
        first = save_mixer(studio, dir);
    }
    first
}

fn save_mixer(studio: &Studio, dir: &Path) -> Result<(), String> {
    let mixer = Mixer {
        tracks: (studio.tracks.iter())
            .map(|t| Channel {
                level: t.level.get(),
                pan: t.pan.get(),
                mute: t.mute.load(Relaxed),
                player: t.player.load(Relaxed),
            })
            .collect(),
    };
    let json = serde_json::to_vec_pretty(&mixer).map_err(|e| e.to_string())?;
    let (path, tmp) = (dir.join(MIXER), dir.join("takes.json.tmp"));
    std::fs::write(&tmp, json)
        .and_then(|()| std::fs::rename(&tmp, &path))
        .map_err(|e| e.to_string())
}

/// The takes of the last session and what could not be read. None: there are none. A file that
/// cannot be read is renamed, so that the next recording does not replace it.
pub fn load(dir: &Path) -> (Option<Studio>, Vec<String>) {
    let mut warnings = Vec::new();
    let mut studio: Option<Studio> = None;
    for t in 0..TRACKS {
        let path = file(dir, t);
        if !path.is_file() {
            continue;
        }
        let done = Studio::saved_rate(&path).and_then(|fs| {
            if !(8_000..=768_000).contains(&fs) {
                return Err(format!("sample rate {fs}"));
            }
            studio.get_or_insert_with(|| Studio::new(fs)).load(t, &path)
        });
        if let Err(e) = done {
            let aside = (1..)
                .map(|n| dir.join(format!("track-{}.unread-{n}.wav", t + 1)))
                .find(|p| !p.exists())
                .unwrap_or_else(|| path.with_extension("unread"));
            let kept = std::fs::rename(&path, &aside).map_or(path, |()| aside);
            warnings.push(format!("Track {}: {e}; kept as {}", t + 1, kept.display()));
        }
    }
    let studio = studio.filter(|x| x.length() > 0);
    if let Some(x) = &studio {
        let mixer: Mixer = std::fs::read(dir.join(MIXER))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        for (t, c) in x.tracks.iter().zip(mixer.tracks) {
            t.level.set(c.level.clamp(0.0, 4.0));
            t.pan.set(c.pan.clamp(-1.0, 1.0));
            t.mute.store(c.mute, Relaxed);
            t.player.store(c.player, Relaxed);
        }
        // Record right after the start must not replace a take: arm the first empty track
        let empty = (0..TRACKS).find(|&t| x.len(t) == 0);
        for (i, t) in x.tracks.iter().enumerate() {
            t.arm.store(Some(i) == empty, Relaxed);
        }
    }
    (studio, warnings)
}

/// Remove every take of the recorder (not files it set aside, nor anything else in there).
fn wipe(dir: &Path) {
    for t in 0..TRACKS {
        let _ = std::fs::remove_file(file(dir, t));
    }
    let _ = std::fs::remove_file(dir.join(MIXER));
}

pub enum Job {
    Load,
    Save(Arc<Studio>),
    Wipe,
}

pub enum Done {
    Loaded(Option<Arc<Studio>>, Vec<String>),
    Saved(Result<(), String>),
}

pub struct Worker {
    jobs: Sender<Job>,
    thread: JoinHandle<()>,
}

impl Worker {
    /// `done` is called on the worker's thread.
    pub fn start(dir: PathBuf, done: impl Fn(Done) + Send + 'static) -> Worker {
        let (jobs, inbox) = channel();
        let thread = std::thread::spawn(move || {
            for job in inbox {
                match job {
                    Job::Load => {
                        let (studio, warnings) = load(&dir);
                        done(Done::Loaded(studio.map(Arc::new), warnings));
                    }
                    Job::Save(x) => done(Done::Saved(save(&x, &dir))),
                    Job::Wipe => wipe(&dir),
                }
            }
        });
        Worker { jobs, thread }
    }

    pub fn send(&self, job: Job) {
        let _ = self.jobs.send(job);
    }

    /// Do what is queued, then end.
    pub fn finish(self) {
        drop(self.jobs);
        let _ = self.thread.join();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haze_dsp::{Chain, Cmd, Transport};

    /// Record `blocks` blocks of `x` on the armed tracks.
    fn record(studio: &Arc<Studio>, x: f32, blocks: usize) {
        let (mut chain, mut h) = Chain::new(
            studio.fs as f32,
            Default::default(),
            Default::default(),
            None,
        );
        assert!(h.cmds.push(Cmd::SetStudio(studio.clone())).is_ok());
        assert!(studio.set_transport(Transport::Record));
        let (inp, mut l, mut r) = ([x; 128], [0f32; 128], [0f32; 128]);
        for _ in 0..blocks {
            chain.process(&inp, &mut l, &mut r);
        }
        studio.set_transport(Transport::Stop);
        for _ in 0..16 {
            chain.process(&inp, &mut l, &mut r);
        }
        assert_eq!(studio.state(), Transport::Stop);
    }

    fn only(studio: &Studio, armed: usize) {
        for (i, t) in studio.tracks.iter().enumerate() {
            t.arm.store(i == armed, Relaxed);
        }
    }

    fn exported(studio: &Studio, dir: &Path) -> Vec<Vec<u8>> {
        let _ = std::fs::remove_dir_all(dir);
        let files = studio.export(dir).unwrap();
        files.iter().map(|f| std::fs::read(f).unwrap()).collect()
    }

    #[test]
    fn takes_come_back_after_a_restart() {
        let root = std::env::temp_dir().join(format!("haze-takes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = dir(&root);
        assert!(!any(&dir) && load(&dir).0.is_none());
        let a = Arc::new(Studio::new(44_100));
        save(&a, &dir).unwrap();
        assert!(!dir.exists(), "nothing recorded, nothing made");

        record(&a, 0.1, 40);
        only(&a, 7);
        record(&a, 0.2, 60);
        a.tracks[7].level.set(0.5);
        a.tracks[0].pan.set(-0.25);
        assert!(a.unsaved());
        save(&a, &dir).unwrap();
        assert!(!a.unsaved() && any(&dir));

        let (b, warnings) = load(&dir);
        let b = Arc::new(b.unwrap());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!((b.fs, b.len(0), b.len(7)), (44_100, a.len(0), a.len(7)));
        assert!(!b.unsaved());
        assert_eq!(
            (b.tracks[7].level.get(), b.tracks[0].pan.get()),
            (0.5, -0.25)
        );
        let armed: Vec<_> = (b.tracks.iter()).map(|t| t.arm.load(Relaxed)).collect();
        assert_eq!(armed.iter().position(|a| *a), Some(1), "an empty track");
        assert_eq!(armed.iter().filter(|a| **a).count(), 1);
        // sample for sample; the output gain comes with the next engine
        let out = root.join("export");
        let (x, y) = (exported(&a, &out), exported(&b, &out));
        assert_eq!(x.len(), 5);
        assert_eq!((&x[2], &x[4]), (&y[2], &y[4]), "DI");

        // an erased take takes its file along, the other one stays
        assert!(b.clear(0));
        save(&b, &dir).unwrap();
        let (c, _) = load(&dir);
        let c = c.unwrap();
        assert_eq!((c.len(0), c.len(7)), (0, a.len(7)));

        // a broken file is set aside and never replaced
        std::fs::write(file(&dir, 2), b"RIFF but not really").unwrap();
        let whole = std::fs::read(file(&dir, 7)).unwrap();
        std::fs::write(file(&dir, 3), &whole[..whole.len() / 2]).unwrap();
        let (d, warnings) = load(&dir);
        let d = d.unwrap();
        assert_eq!((d.len(2), d.len(3), d.len(7)), (0, 0, a.len(7)));
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(dir.join("track-3.unread-1.wav").exists() && !file(&dir, 2).exists());

        wipe(&dir);
        assert!(!any(&dir) && dir.join("track-3.unread-1.wav").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_failed_save_keeps_the_take_and_says_so() {
        let root = std::env::temp_dir().join(format!("haze-takes-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(dir(&root), b"a file where the folder goes").unwrap();
        let a = Arc::new(Studio::new(48_000));
        record(&a, 0.1, 20);
        assert!(save(&a, &dir(&root)).is_err());
        assert!(a.unsaved());
        std::fs::remove_file(dir(&root)).unwrap();
        save(&a, &dir(&root)).unwrap();
        assert!(!a.unsaved() && any(&dir(&root)));
        let _ = std::fs::remove_dir_all(&root);
    }
}
