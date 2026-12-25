//! What the window shows and what its buttons do. Lives on the window's thread; the engine tells
//! it what happened, never the other way round in one call.

mod board;
mod options;
mod practice;
mod sound;
mod stagebook;

use crate::diary::{self, Diary};
use crate::draw::{self, KeyLook, Keyboard, Rgb, HIGH, LOW};
use crate::engine::{count_in, Cmd, Engine, Event, Place, Tone, Verdict};
use crate::lang::{self, fill, t};
use crate::lessons::{self, Lesson, Progress, Step, DRILL, OWN, POOR, TEMPO};
use crate::scenes::Book;
use crate::settings::{self, Settings};
use crate::songs;
use crate::sounds::{self, Layer, Shelf, Sound, KNOBS};
use crate::{disk, rhythm};
use crate::{
    Ask, Badge, BarCell, Beam, DayBar, Group, KeysWindow, Lang, Learn, Line, NoteRow, Options,
    ParamRow, Play, Practice, PresetCell, PresetRow, SceneRow, Scenes, SettingCard, SettingRow,
    SongCard, Songs, SoundSlot, Stage, StepRow, VoiceCell, VoiceRow,
};
use psr_core::voices::{self, Voice};
use psr_core::{Hand, Mode, Note, Part, Report, Setup, Trainer};
use slint::{ComponentHandle, Global, Image, Model, ModelRc, VecModel};
use std::cell::RefCell;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const RIGHT: Rgb = [255.0, 160.0, 66.0];
const LEFT: Rgb = [112.0, 148.0, 255.0];
const GREEN: Rgb = [64.0, 226.0, 128.0];
const RED: Rgb = [255.0, 70.0, 84.0];
const CREAM: Rgb = [255.0, 214.0, 150.0];
/// Pages of the window.
const PLAY: i32 = 0;
const SONGS: i32 = 1;
const LEARN: i32 = 2;
const SCENES: i32 = 4;
const PRACTICE: i32 = 5;
/// Notes are handed to the window this many seconds ahead, and again when half of it is used.
const AHEAD: f64 = 16.0;

const NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];
/// In Poland B is the black key and H the white one above it.
const NAMES_PL: [&str; 12] = [
    "C", "Cis", "D", "Dis", "E", "F", "Fis", "G", "Gis", "A", "B", "H",
];
const SOLFA: [&str; 12] = [
    "Do", "Di", "Re", "Ri", "Mi", "Fa", "Fi", "Sol", "Sil", "La", "Te", "Ti",
];

/// The Data List has no groups, so they come from the names; the first that fits wins.
const GROUPS: [(&str, &[&str]); 10] = [
    (
        "Electric pianos",
        &[
            "electric piano",
            "e.piano",
            "tines",
            "dx ",
            "cp80",
            "clavi",
            "wurli",
        ],
    ),
    ("Pianos", &["piano", "harpsi", "grand"]),
    (
        "Organs and accordions",
        &["organ", "accord", "bandoneon", "musette", "harmonica"],
    ),
    ("Basses", &["bass"]),
    (
        "Guitars and plucked",
        &[
            "guitar", "gtr", "banjo", "mandolin", "ukulele", "sitar", "harp", "koto", "shamisen",
        ],
    ),
    (
        "Strings and orchestra",
        &[
            "string", "violin", "viola", "cello", "orch", "fiddle", "pizz", "tremolo",
        ],
    ),
    (
        "Winds",
        &[
            "trump", "tromb", "sax", "flute", "clarinet", "oboe", "horn", "brass", "bassoon",
            "tuba", "piccolo", "recorder", "pan ", "whistle", "ocarina", "shaku",
        ],
    ),
    (
        "Voices and choirs",
        &["choir", "vox", "voice", "aah", "ooh", "gospel"],
    ),
    (
        "Synthesizers",
        &[
            "synth", "lead", "pad", "saw", "square", "sweep", "analog", "trance", "dance",
        ],
    ),
    (
        "Bells and percussion",
        &[
            "kit",
            "drum",
            "bell",
            "vibra",
            "marimba",
            "xylo",
            "glock",
            "celesta",
            "music box",
            "timpani",
            "sfx",
            "steel",
            "percussion",
        ],
    ),
];

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Nothing happens after the window is gone.
fn with(f: impl FnOnce(&mut App)) {
    APP.with(|a| {
        if let Some(a) = a.borrow_mut().as_mut() {
            f(a);
        }
    });
}

struct App {
    ui: slint::Weak<KeysWindow>,
    engine: Option<Engine>,
    dir: PathBuf,
    progress: Progress,
    lessons: Vec<Lesson>,
    covers: Vec<Image>,
    /// in pixels: the big picture, a cover
    cover_size: [u32; 4],
    lesson: usize,
    step: usize,
    mode: Mode,
    /// tempo in percent when only listening: the tempo of practice is another matter
    listen: u32,
    /// the engine has this step, playing or paused
    begun: bool,
    playing: bool,
    result: bool,
    passed: bool,
    place: Place,
    waiting: Vec<u8>,
    report: Report,
    /// keys held by the player, by the app
    held: [Option<Verdict>; 128],
    auto: [Option<Hand>; 128],
    keyboard: Keyboard,
    mouse: Option<u8>,
    clock: slint::Timer,
    /// notes given to the window reach this second of the song
    filled: f64,
    page: i32,
    /// the voice last chosen on the panel
    panel: Option<&'static Voice>,
    /// None: the keyboard plays its own sound
    sound: Option<Sound>,
    /// the layer the knobs and the voice list are for
    slot: usize,
    presets: Vec<(usize, Sound)>,
    shelf: Shelf,
    /// voices, not ready sounds, are listed
    voices: bool,
    group: usize,
    search: String,
    settings: Settings,
    rhythm: usize,
    bpm: i32,
    drumming: bool,
    recording: bool,
    /// the last recording among the lessons
    take: Option<usize>,
    replaying: bool,
    song_group: usize,
    /// where the notes and the sound being recorded go
    take_path: Option<PathBuf>,
    /// how hard the right keys of this pass were struck
    force: Vec<u8>,
    /// a click on a note gives it to the other hand
    fixing: bool,
    phones: sound::Phones,
    diary: Diary,
    book: Book,
    /// the scene that plays
    scene: Option<usize>,
    /// kind, key, mode of the exercise
    drill: (usize, u8, usize),
    quiz: practice::Quiz,
    /// sounds before each change
    before: Vec<Option<Sound>>,
    /// this knob of this layer is being turned: one change, however long it takes
    turning: Option<(usize, usize)>,
    /// the two sounds being compared, and which one plays
    pair: [Option<Option<Sound>>; 2],
    side: usize,
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

fn colour(c: Rgb) -> slint::Color {
    slint::Color::from_rgb_u8(c[0] as u8, c[1] as u8, c[2] as u8)
}

fn hand_colour(h: Hand) -> Rgb {
    match h {
        Hand::Right => RIGHT,
        Hand::Left => LEFT,
    }
}

fn verdict_colour(v: Verdict) -> Rgb {
    match v {
        Verdict::None => CREAM,
        Verdict::Good => GREEN,
        Verdict::Bad => RED,
    }
}

fn hue_of(id: &str) -> f32 {
    match id {
        "silent" => 232.0,
        "lulaj" => 262.0,
        "ode" => 26.0,
        "john" => 158.0,
        "star" => 218.0,
        "minuet" => 338.0,
        _ => (id.bytes().fold(7u32, |h, b| h.wrapping_mul(31) + b as u32) % 360) as f32,
    }
}

fn part_name(p: Part) -> &'static str {
    t(match p {
        Part::One(Hand::Right) => "Right hand",
        Part::One(Hand::Left) => "Left hand",
        Part::Both => "Both hands",
    })
}

fn bars_name(from: usize, to: usize) -> String {
    if from == to {
        fill("Bar {}", &[&(from + 1).to_string()])
    } else {
        fill(
            "Bars {}–{}",
            &[&(from + 1).to_string(), &(to + 1).to_string()],
        )
    }
}

/// A note without its octave.
fn note_name(key: u8) -> &'static str {
    let names = if lang::polish() { NAMES_PL } else { NAMES };
    names[key as usize % 12]
}

fn step_name(s: &Step) -> String {
    if s.whole {
        return t("Whole song, both hands").into();
    }
    let part = part_name(s.part).to_lowercase();
    format!("{}, {part}", bars_name(s.from, s.to))
}

fn group_of(v: &Voice) -> usize {
    let n = v.name.to_lowercase();
    let hit = GROUPS
        .iter()
        .position(|(_, w)| w.iter().any(|w| n.contains(w)));
    hit.unwrap_or(GROUPS.len())
}

pub fn install(ui: &KeysWindow, dir: PathBuf) {
    let progress = Progress::load(dir.join("progress.json"));
    let mut lessons = lessons::built_in();
    lessons.extend(lessons::own(&dir.join("songs")));
    let settings: Settings = {
        let path = dir.join("settings.json");
        let mut s: Settings = disk::load(&path);
        s.path = Some(path);
        s
    };
    lang::set(settings.get("lang"));
    let words = Lang::get(ui);
    words.on_find(|text, _| t(&text).into());
    words.set_lang(settings.get("lang"));
    let shelf: Shelf = {
        let path = dir.join("sounds.json");
        let mut s: Shelf = disk::load(&path);
        s.path = Some(path);
        s
    };
    for l in &mut lessons {
        progress.arrange(l);
    }
    let diary: Diary = {
        let path = dir.join("diary.json");
        let mut d: Diary = disk::load(&path);
        d.path = Some(path);
        d
    };
    let book: Book = {
        let path = dir.join("scenes.json");
        let mut b: Book = disk::load(&path);
        b.path = Some(path);
        b
    };
    let first = lessons.iter().position(|l| l.id == "ode");
    let lesson = progress.last.as_ref();
    let lesson = lesson.and_then(|id| lessons.iter().position(|l| l.id == *id));
    let mut app = App {
        ui: ui.as_weak(),
        engine: None,
        dir,
        progress,
        lessons,
        covers: vec![],
        cover_size: [0; 4],
        lesson: 0,
        step: 0,
        mode: Mode::Wait,
        listen: 100,
        begun: false,
        playing: false,
        result: false,
        passed: false,
        place: Place {
            pos: 0.0,
            speed: 1.0,
            moving: false,
            at: Instant::now(),
        },
        waiting: vec![],
        report: Report::default(),
        held: [None; 128],
        auto: [None; 128],
        keyboard: Keyboard::new(1, 1, 1.0),
        mouse: None,
        clock: slint::Timer::default(),
        filled: 0.0,
        page: LEARN,
        panel: None,
        sound: shelf.last.clone().filter(|_| settings.on("restore")),
        slot: 0,
        presets: sounds::presets(),
        shelf,
        voices: false,
        group: 0,
        search: String::new(),
        settings,
        rhythm: 0,
        bpm: 100,
        drumming: false,
        recording: false,
        take: None,
        replaying: false,
        song_group: 0,
        take_path: None,
        force: vec![],
        fixing: false,
        phones: sound::Phones::default(),
        diary,
        book,
        scene: None,
        drill: (0, 0, 0),
        quiz: practice::Quiz::default(),
        before: vec![],
        turning: None,
        pair: [None, None],
        side: 0,
    };
    app.wire(ui);
    app.wire_board(ui);
    app.wire_options(ui);
    app.wire_sound(ui);
    app.wire_scenes(ui);
    app.wire_practice(ui);
    app.open(lesson.or(first).unwrap_or(0));
    app.show_list();
    app.show_sound();
    app.show_band();
    app.show_options();
    app.listen_on_phones();
    app.go_to(app.settings.get("start"));
    APP.with(|a| *a.borrow_mut() = Some(app));
}

/// Start the engine: from here on the keyboard is ours.
pub fn connect() {
    let engine = Engine::start(|e| {
        let _ = slint::invoke_from_event_loop(move || with(|a| a.happened(e)));
    });
    with(|a| {
        a.engine = Some(engine);
        a.send(Cmd::Tone(a.tone()));
        a.send_sound();
    });
}

pub fn shut_down() {
    // taken out first: dropping the engine waits for its last words
    if let Some(mut a) = APP.with(|a| a.borrow_mut().take()) {
        a.progress.save();
        a.keep_shelf();
        disk::save(a.diary.path.as_deref(), &a.diary);
        drop(a);
    }
}

pub fn add_file(path: PathBuf) {
    with(|a| match lessons::add(&a.dir.join("songs"), &path) {
        Ok(mut l) => {
            a.progress.arrange(&mut l);
            a.lessons.push(l);
            a.covers.clear();
            a.open(a.lessons.len() - 1);
            a.go_to(LEARN);
        }
        Err(e) => {
            a.go_to(SONGS);
            a.note(t(&e));
        }
    });
}

/// Ask for a file with the desktop's own window, without holding up ours.
fn choose_file() {
    std::thread::spawn(|| {
        let ask = |program: &str, args: &[&str]| {
            let out = std::process::Command::new(program).args(args).output();
            out.ok().map(|o| {
                let path = String::from_utf8_lossy(&o.stdout).trim().to_string();
                (!path.is_empty()).then(|| PathBuf::from(path))
            })
        };
        let filter = "--file-filter=MIDI | *.mid *.midi *.MID";
        let got = if cfg!(windows) {
            let script = "Add-Type -AssemblyName System.Windows.Forms; \
                [Console]::OutputEncoding = [Text.Encoding]::UTF8; \
                $d = New-Object System.Windows.Forms.OpenFileDialog; \
                $d.Filter = 'MIDI|*.mid;*.midi'; \
                if ($d.ShowDialog() -eq 'OK') { $d.FileName }";
            let hidden = ["-NoProfile", "-WindowStyle", "Hidden", "-STA", "-Command"];
            ask("powershell", &[&hidden[..], &[script]].concat())
        } else if cfg!(target_os = "macos") {
            let script =
                "POSIX path of (choose file of type {\"mid\", \"midi\", \"public.midi-audio\"})";
            ask("osascript", &["-e", script])
        } else {
            ask("kdialog", &["--getopenfilename", "~", "*.mid *.midi"])
                .or_else(|| ask("zenity", &["--file-selection", filter]))
        };
        let _ = slint::invoke_from_event_loop(move || match got {
            Some(Some(path)) => add_file(path),
            // closed without choosing
            Some(None) => {}
            None => with(|a| {
                let dir = a.dir.join("songs");
                a.note(&fill(
                    "Copy .mid files to {}",
                    &[&dir.display().to_string()],
                ));
            }),
        });
    });
}

impl App {
    fn ui(&self) -> KeysWindow {
        // the window outlives APP: `shut_down` runs before it is dropped
        self.ui.upgrade().expect("window")
    }

    fn send(&self, c: Cmd) {
        if let Some(e) = &self.engine {
            e.send(c);
        }
    }

    fn wire(&self, ui: &KeysWindow) {
        ui.on_page_picked(|p| with(|a| a.go_to(p)));
        let s = Stage::get(ui);
        s.on_sized(|w, h| {
            // told while the window lays itself out, maybe from inside one of our own calls
            slint::Timer::single_shot(Duration::ZERO, move || with(|a| a.resize(w, h)));
        });
        s.on_down(|x, y| with(|a| a.mouse_down(x, y)));
        s.on_up(|| with(|a| a.mouse_up()));
        s.on_scrolled(|d| with(|a| a.scroll(d as f64)));
        s.on_touched(|x, at| with(|a| a.swap_hand(x, at as f64)));
        let l = Learn::get(ui);
        l.on_toggle(|| with(|a| a.toggle()));
        l.on_tempo(|d| with(|a| a.change_tempo(d)));
        l.on_mode_picked(|m| {
            with(|a| {
                a.mode = [Mode::Wait, Mode::Along, Mode::Listen][m.clamp(0, 2) as usize];
                a.reset();
            })
        });
        l.on_step_picked(|i| with(|a| a.pick_step(i as usize)));
        l.on_bar_picked(|b| with(|a| a.pick_bar(b as usize)));
        l.on_go_on(|| with(|a| a.go_on()));
        l.on_again(|| with(|a| a.start()));
        l.on_fix(|| {
            with(|a| {
                let on = !a.fixing;
                a.reset();
                a.fixing = on;
                a.show_state();
            })
        });
        let s = Songs::get(ui);
        s.on_open(|i| {
            with(|a| {
                a.open(i as usize);
                a.go_to(LEARN);
            })
        });
        s.on_add(choose_file);
        s.on_group_picked(|g| {
            with(|a| {
                a.song_group = g as usize;
                a.show_songs();
            })
        });
        s.on_remove(|i| with(|a| a.remove_song(i as usize)));
        s.on_sized(|w, h, cw, ch| {
            let size = [w, h, cw, ch];
            slint::Timer::single_shot(Duration::ZERO, move || with(|a| a.size_covers(size)));
        });
    }

    fn note(&self, text: &str) {
        Songs::get(&self.ui()).set_note(text.into());
    }

    fn go_to(&mut self, page: i32) {
        self.page = page;
        if page != LEARN && self.playing {
            self.toggle();
        }
        if page != PLAY {
            self.end_replay();
        }
        if page != PRACTICE {
            self.end_quiz();
        }
        match page {
            SONGS => {
                self.note("");
                self.show_songs();
            }
            SCENES => self.show_scenes(),
            PRACTICE => self.show_practice(),
            _ => {}
        }
        self.send_pedal();
        self.ui().set_page(page);
        self.show_keys();
        self.tick();
    }

    // ---- the keyboard on the screen

    fn resize(&mut self, w: f32, h: f32) {
        let scale = self.ui().window().scale_factor();
        let size = ((w * scale).round() as u32, (h * scale).round() as u32);
        if size.0 < 2 || size.1 < 2 || size.0 > 16_000 || self.keyboard.size() == size {
            return;
        }
        self.keyboard = Keyboard::new(size.0, size.1, scale);
        self.show_keys();
        Stage::get(&self.ui()).set_keys(self.keyboard.image());
    }

    fn mouse_down(&mut self, x: f32, y: f32) {
        let key = draw::key_at(x, y);
        if key == self.mouse {
            return;
        }
        self.mouse_up();
        if let Some(k) = key {
            self.mouse = key;
            self.send(Cmd::Press(k));
        }
    }

    fn mouse_up(&mut self) {
        if let Some(k) = self.mouse.take() {
            self.send(Cmd::Release(k));
        }
    }

    /// The notes to play now, or next.
    fn due(&self) -> Vec<&Note> {
        let notes = &self.lessons[self.lesson].song.notes;
        if self.mode == Mode::Listen || self.result {
            return vec![];
        }
        let (from, to) = self.section();
        let pos = self.now().max(from);
        let from = notes.partition_point(|n| n.start < pos - 0.05);
        let mut next = notes[from..]
            .iter()
            .filter(|n| self.mine(n.hand) && n.start < to - 1e-6);
        let Some(first) = next.next() else {
            return vec![];
        };
        let chord = next.take_while(|n| n.start - first.start <= 0.04);
        std::iter::once(first)
            .chain(chord)
            // a chord half played: only what is missing
            .filter(|n| self.waiting.is_empty() || self.waiting.contains(&n.key))
            .collect()
    }

    /// Name of a key the way the player reads it; empty when hidden.
    fn name(&self, key: u8) -> &'static str {
        match self.settings.get("names") {
            0 => note_name(key),
            1 => SOLFA[key as usize % 12],
            _ => "",
        }
    }

    /// The finger for a note; empty when there is none to show.
    fn finger(&self, n: &Note) -> String {
        let show = self.settings.on("fingers");
        let f = self.lessons[self.lesson].finger(n).filter(|_| show);
        f.map_or(String::new(), |f| f.to_string())
    }

    fn mine(&self, h: Hand) -> bool {
        self.mode != Mode::Listen
            && match self.lessons[self.lesson].steps[self.step].part {
                Part::Both => true,
                Part::One(p) => p == h,
            }
    }

    fn show_keys(&mut self) {
        let mut looks = [KeyLook::default(); 128];
        let mut beams = vec![];
        let mut badges = vec![];
        if self.page == LEARN && self.settings.on("hints") {
            for n in self.due() {
                looks[n.key as usize & 127].glow = Some((hand_colour(n.hand), 0.62));
                let (x, w) = draw::key_place(n.key.clamp(LOW, HIGH));
                badges.push(Badge {
                    x,
                    w,
                    black: draw::is_black(n.key),
                    text: match self.finger(n) {
                        f if f.is_empty() => self.name(n.key).chars().take(1).collect(),
                        f => f,
                    }
                    .into(),
                    right: n.hand == Hand::Right,
                });
            }
        }
        for key in LOW..=HIGH {
            let i = key as usize;
            let c = match (self.held[i], self.auto[i]) {
                (Some(v), _) => verdict_colour(v),
                (None, Some(h)) => hand_colour(h),
                _ => continue,
            };
            looks[i] = KeyLook {
                down: true,
                glow: Some((c, 0.92)),
            };
            let (x, w) = draw::key_place(key);
            beams.push(Beam {
                x,
                w,
                tint: colour(c),
                power: 1.0,
            });
            badges.retain(|b: &Badge| b.x != x);
        }
        let ui = self.ui();
        let s = Stage::get(&ui);
        if self.keyboard.show(&looks) {
            s.set_keys(self.keyboard.image());
        }
        s.set_beams(model(beams));
        s.set_badges(model(badges));
    }

    // ---- the lesson

    fn section(&self) -> (f64, f64) {
        let l = &self.lessons[self.lesson];
        let s = l.steps[self.step];
        l.song.section(s.from, s.to)
    }

    fn percent(&self) -> u32 {
        if self.mode == Mode::Listen {
            return self.listen;
        }
        let first = self.settings.get("first") as u32;
        self.progress
            .tempo(&self.lessons[self.lesson].id, self.step, first)
    }

    /// Where the song is now, in its own seconds.
    fn now(&self) -> f64 {
        let run = if self.place.moving {
            self.place.at.elapsed().as_secs_f64() * self.place.speed
        } else {
            0.0
        };
        (self.place.pos + run).min(self.section().1)
    }

    fn open(&mut self, i: usize) {
        self.lesson = i.min(self.lessons.len() - 1);
        let id = self.lessons[self.lesson].id.clone();
        let learnt = self.progress.of(&id);
        // yesterday's weakest bar comes first
        let bars = self.lessons[self.lesson].song.bars.len();
        let weak = self.progress.weakest(&id);
        let weak = weak.filter(|b| *b < bars && learnt.day < diary::today());
        let l = &mut self.lessons[self.lesson];
        l.review(weak);
        self.step = match weak {
            Some(_) => l.steps.len() - 1,
            None => l.first_open(&learnt),
        };
        if l.group != DRILL {
            self.progress.last = Some(id);
        }
        let l = &self.lessons[self.lesson];
        let back = draw::waves(1100, 440, hue_of(&l.id), self.lesson as u32 + 3, 0.34);
        Stage::get(&self.ui()).set_backdrop(back);
        self.reset();
    }

    fn pick_step(&mut self, i: usize) {
        if i < self.lessons[self.lesson].steps.len() {
            self.step = i;
            self.reset();
        }
    }

    /// The step with this bar and, if it can be, the same hand.
    fn pick_bar(&mut self, bar: usize) {
        let steps = &self.lessons[self.lesson].steps;
        let part = steps[self.step].part;
        let mut has = (0..steps.len())
            .filter(|i| !steps[*i].whole && !steps[*i].review)
            .filter(|i| (steps[*i].from..=steps[*i].to).contains(&bar))
            .peekable();
        let first = has.peek().copied();
        if let Some(i) = has.find(|i| steps[*i].part == part).or(first) {
            self.pick_step(i);
        }
    }

    /// Back to the start of the step, not playing.
    fn reset(&mut self) {
        self.send(Cmd::Stop);
        (self.begun, self.playing, self.result) = (false, false, false);
        self.fixing = false;
        self.force.clear();
        self.auto = [None; 128];
        self.waiting.clear();
        self.report = Report::default();
        self.place = Place {
            pos: self.section().0,
            speed: 1.0,
            moving: false,
            at: Instant::now(),
        };
        self.show_step();
        self.fill();
        self.show_state();
        self.tick();
    }

    fn start(&mut self) {
        self.end_replay();
        if self.drumming {
            self.drum(false);
        }
        self.reset();
        let l = &self.lessons[self.lesson];
        let beats = l.song.beats.get(l.steps[self.step].from).copied();
        self.begun = true;
        self.playing = true;
        self.send(Cmd::Start {
            song: l.song.clone(),
            setup: Setup {
                looping: self.looping(),
                hold: self.settings.on("hold"),
                trainer: self.settings.on("trainer").then_some(Trainer {
                    step: 0.05,
                    goal: 1.0,
                }),
                ..l.setup(self.step, self.mode, self.percent())
            },
            count: count_in(
                self.mode,
                beats.unwrap_or(4),
                self.settings.get("count") as u8,
            ),
            click: self.settings.on("click"),
        });
        self.show_state();
    }

    fn looping(&self) -> bool {
        self.settings.on("loop")
    }

    fn good(&self) -> u32 {
        settings::GOOD[self.settings.get("good") as usize]
    }

    fn toggle(&mut self) {
        if self.result {
            return self.go_on();
        }
        if !self.begun {
            return self.start();
        }
        self.playing = !self.playing;
        self.send(if self.playing {
            Cmd::Resume
        } else {
            Cmd::Pause
        });
        self.show_state();
    }

    fn change_tempo(&mut self, d: i32) {
        let p = (self.percent() as i32 + d).clamp(TEMPO.0 as i32, TEMPO.1 as i32) as u32;
        if self.mode == Mode::Listen {
            self.listen = p;
        } else {
            let id = self.lessons[self.lesson].id.clone();
            self.progress.set_tempo(&id, self.step, p);
        }
        self.send(Cmd::Speed(p as f64 / 100.0));
        self.show_state();
    }

    /// The main button of the result.
    fn go_on(&mut self) {
        if !self.result {
            return;
        }
        let score = self.report.total.percent().unwrap_or(0);
        if self.passed {
            if let Some(next) = self.next_step() {
                self.step = next;
            } else {
                self.change_tempo(10);
            }
        } else if score < POOR {
            self.change_tempo(-10);
        }
        self.start();
    }

    /// None: this was the last one.
    fn next_step(&self) -> Option<usize> {
        let l = &self.lessons[self.lesson];
        if l.steps[self.step].review {
            return Some(l.first_open(&self.progress.of(&l.id)));
        }
        Some(self.step + 1).filter(|i| *i < l.count())
    }

    /// What a percent does not say: early or late, how evenly, how loud.
    fn facts(&self, r: &Report) -> Vec<slint::SharedString> {
        let mut out = vec![];
        let ms = |s: f64| (s * 1000.0).round() as i32;
        // in the other modes the song waits, so there is no beat to be late for
        if let Some(d) = r.drift().filter(|_| self.mode == Mode::Along) {
            out.push(match ms(d) {
                d if d > 15 => fill("Late by {} ms on average", &[&d.to_string()]),
                d if d < -15 => fill("Early by {} ms on average", &[&(-d).to_string()]),
                _ => t("Right on the beat").into(),
            });
            let u = ms(r.unevenness().unwrap_or(0.0));
            out.push(fill("Evenness: ±{} ms", &[&u.to_string()]));
        }
        let (low, high) = (self.force.iter().min(), self.force.iter().max());
        if let (Some(low), Some(high), true) = (low, high, self.force.len() > 3) {
            out.push(fill(
                "Force of the keys: {}–{} of 127",
                &[&low.to_string(), &high.to_string()],
            ));
        }
        out.iter().map(|f| f.as_str().into()).collect()
    }

    fn finished(&mut self, r: Report) {
        let l = &self.lessons[self.lesson];
        let id = l.id.clone();
        let step = Some(self.step).filter(|i| !l.steps[*i].review);
        self.passed = self.progress.pass(&id, step, &r, self.good());
        self.diary.now().passed += self.passed as u32;
        disk::save(self.diary.path.as_deref(), &self.diary);
        if self.looping() {
            // the song goes on by itself; only the marks change
            self.progress.save();
            self.report = Report::default();
            self.show_step();
            return self.show_state();
        }
        self.progress.save();
        let score = r.total.percent().unwrap_or(0);
        let mut text = match r.weakest(1).first() {
            Some(b) => fill("Most mistakes in bar {}.", &[&(b + 1).to_string()]),
            None => t("Not a single mistake.").to_string(),
        };
        text += " ";
        let mut next = "Try again";
        if self.passed {
            match self.next_step().map(|i| l.steps[i]) {
                Some(s) if s.whole => {
                    text += t("Now the whole song.");
                    next = "Whole song";
                }
                Some(s) => {
                    let part = part_name(s.part).to_lowercase();
                    let bars = bars_name(s.from, s.to).to_lowercase();
                    text += &fill("Now {}, {}.", &[&bars, &part]);
                    next = "Next";
                }
                None => {
                    text += t("That was the last step of this song.");
                    next = "Play it faster";
                }
            }
        } else if score < POOR {
            text += t("Take it easy, slow down a little.");
            next = "Slower";
        } else {
            text += &fill("You need {}% to pass.", &[&self.good().to_string()]);
        }
        let facts = self.facts(&r);
        self.report = r;
        (self.begun, self.playing, self.result) = (false, false, true);
        self.place.moving = false;
        self.auto = [None; 128];
        let ui = self.ui();
        let v = Learn::get(&ui);
        v.set_passed(self.passed);
        v.set_score(score as f32 / 100.0);
        v.set_verdict(text.into());
        v.set_facts(model(facts));
        v.set_next(t(next).into());
        self.show_step();
        self.show_state();
        self.tick();
    }

    fn happened(&mut self, e: Event) {
        match e {
            Event::Link(name) => {
                let known = name.map_or("", |_| "Yamaha PSR-E473");
                self.ui().set_device(known.into());
                if known.is_empty() {
                    self.held = [None; 128];
                    self.panel = None;
                    self.show_sound();
                    self.show_keys();
                }
                self.link_changed(!known.is_empty());
            }
            Event::Key {
                key,
                on,
                velocity,
                verdict,
            } => {
                let answer = if on { self.answer(key) } else { None };
                if on {
                    self.diary.note();
                    if self.begun && verdict == Verdict::Good {
                        self.force.push(velocity);
                    }
                }
                self.held[key as usize & 127] = on.then_some(answer.unwrap_or(verdict));
                self.show_keys();
                self.show_chord();
            }
            Event::App { key, on, hand } => {
                // events of a step left behind
                if self.begun || self.replaying {
                    self.auto[key as usize & 127] = on.then_some(hand);
                    self.show_keys();
                }
            }
            Event::Place(p) => {
                if self.begun {
                    let faster = self.place.speed != p.speed;
                    self.place = p;
                    if faster && self.looping() && self.settings.on("trainer") {
                        let id = self.lessons[self.lesson].id.clone();
                        let now = (p.speed * 100.0).round() as u32;
                        self.progress.set_tempo(&id, self.step, now);
                    }
                    if self.now() + 0.5 < self.filled - AHEAD {
                        // a loop went back to its start
                        self.fill();
                    }
                    self.tick();
                    self.show_state();
                }
            }
            Event::State(waiting, report) => {
                if self.begun {
                    self.waiting = waiting;
                    self.report = report;
                    self.show_state();
                }
            }
            Event::Pass(r) => {
                if self.begun {
                    self.finished(r);
                }
            }
            Event::Finished => {
                if self.begun && self.mode == Mode::Listen {
                    self.reset();
                }
                self.end_replay();
            }
            Event::PanelVoice(address) => {
                // a voice picked on the panel is the one the player wants to hear
                self.panel = voices::at(address);
                self.use_sound(None);
            }
            Event::Take(notes) | Event::Past(notes) => self.keep_take(notes),
            Event::Knob(controller, value) => self.panel_knob(controller, value),
            Event::Pedal => {
                if self.page == SCENES {
                    self.turn_scene(1);
                }
            }
            Event::Loop(state, layers) => self.show_loop(state, layers),
            Event::LoopFull => Play::get(&self.ui())
                .set_take_text(t("The looper has no room for another layer").into()),
        }
    }

    /// Turn the wheel over the falling notes: look ahead while nothing plays.
    fn scroll(&mut self, seconds: f64) {
        if self.begun || self.result {
            return;
        }
        let (from, to) = self.section();
        self.place.pos = (self.place.pos + seconds).clamp(from, to);
        self.fill();
        self.tick();
        self.show_state();
    }

    /// The note at this place, `at` seconds above the keys, goes to the other hand.
    fn swap_hand(&mut self, x: f32, at: f64) {
        if !self.fixing {
            return;
        }
        let when = self.now() + at;
        let notes = &self.lessons[self.lesson].song.notes;
        let hit = |n: &Note| {
            let (a, w) = draw::key_place(n.key);
            (LOW..=HIGH).contains(&n.key)
                && (a..a + w).contains(&x)
                && when >= n.start - 0.03
                && when <= n.end.max(n.start + 0.12)
        };
        // a black key lies over the white ones
        let hits = (0..notes.len()).filter(|i| hit(&notes[*i]));
        let Some(i) = hits.max_by_key(|i| draw::is_black(notes[*i].key)) else {
            return;
        };
        let step = self.lessons[self.lesson].steps[self.step];
        self.progress.swap(&mut self.lessons[self.lesson], i);
        let steps = &self.lessons[self.lesson].steps;
        // a hand may have got its first note here, or lost its last one
        let near = |s: &Step| (s.from, s.whole) == (step.from, step.whole);
        let same = steps.iter().position(|s| *s == step);
        self.step = same
            .or_else(|| steps.iter().rposition(near))
            .unwrap_or_default();
        self.progress.save();
        self.show_step();
        self.fill();
        self.show_state();
    }

    /// Hand the window the notes around the present; a long song has thousands.
    fn fill(&mut self) {
        let l = &self.lessons[self.lesson];
        let (from, to) = self.section();
        let now = self.now();
        let step = l.steps[self.step];
        let beat = l.song.beat(step.from);
        let view = settings::VIEWS[self.settings.get("view") as usize] * beat;
        self.filled = now + AHEAD.max(view * 2.0);
        let near = |a: f64, b: f64| b > now - view && a < self.filled;
        let notes: Vec<NoteRow> = l
            .song
            .notes
            .iter()
            .filter(|n| n.start >= from - 1e-6 && n.start < to - 1e-6 && near(n.start, n.end))
            .filter(|n| (LOW..=HIGH).contains(&n.key))
            .map(|n| {
                let (x, w) = draw::key_place(n.key);
                NoteRow {
                    x,
                    w,
                    start: (n.start - from) as f32,
                    len: (n.end - n.start) as f32,
                    right: n.hand == Hand::Right,
                    mine: self.mode == Mode::Listen || self.mine(n.hand),
                    label: self.name(n.key).into(),
                }
            })
            .collect();
        let mut lines = vec![];
        for bar in step.from..=step.to {
            let (at, beats) = (l.song.bars[bar], l.song.beats[bar].max(1));
            for b in 0..beats {
                let at = at + b as f64 * l.song.beat(bar);
                if near(at, at) {
                    lines.push(Line {
                        at: (at - from) as f32,
                        bar: if b == 0 { bar as i32 + 1 } else { 0 },
                    });
                }
            }
        }
        let ui = self.ui();
        let s = Stage::get(&ui);
        s.set_view(view as f32);
        s.set_notes(model(notes));
        s.set_lines(model(lines));
    }

    /// Move the notes. Runs by the clock only while the song moves and is on the screen.
    fn tick(&mut self) {
        let l = &self.lessons[self.lesson];
        let from = self.section().0;
        let now = self.now();
        let ui = self.ui();
        Stage::get(&ui).set_pos((now - from) as f32);
        let bar = l.song.bar_at(now.max(from)).min(l.steps[self.step].to);
        let v = Learn::get(&ui);
        if v.get_bar() != bar as i32 {
            v.set_bar(bar as i32);
        }
        let beats = l.song.beats[bar].max(1) as i32;
        let beat = ((now - l.song.bars[bar]) / l.song.beat(bar) + 1e-6).floor() as i32;
        let beat = if self.begun {
            beat.rem_euclid(beats)
        } else {
            -1
        };
        if v.get_beat() != beat {
            v.set_beat(beat);
        }
        if self.filled < now + AHEAD / 2.0 && self.filled < self.section().1 {
            self.fill();
        }
        let run = self.place.moving && self.page == LEARN;
        if !run {
            self.clock.stop();
        } else if !self.clock.running() {
            let each = Duration::from_millis(16);
            self.clock
                .start(slint::TimerMode::Repeated, each, || with(|a| a.tick()));
        }
    }

    fn show_step(&mut self) {
        let l = &self.lessons[self.lesson];
        let learnt = self.progress.of(&l.id);
        let step = l.steps[self.step];
        let mut last = usize::MAX;
        let steps: Vec<StepRow> = l
            .steps
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let head = if s.review {
                    t("Weakest the last time").to_string()
                } else if s.whole {
                    t("To finish").to_string()
                } else if s.from != last {
                    bars_name(s.from, s.to)
                } else {
                    String::new()
                };
                last = s.from;
                StepRow {
                    head: head.into(),
                    title: if s.review {
                        bars_name(s.from, s.to).into()
                    } else if s.whole {
                        t("Whole song").into()
                    } else {
                        part_name(s.part).into()
                    },
                    note: "".into(),
                    done: learnt.done.contains(&i),
                    number: i as i32 + 1,
                }
            })
            .collect();
        let bars: Vec<BarCell> = (0..l.song.bars.len())
            .map(|b| BarCell {
                percent: learnt.bars.get(&b).map_or(-1, |p| *p as i32),
                inside: (step.from..=step.to).contains(&b),
            })
            .collect();
        let ui = self.ui();
        let v = Learn::get(&ui);
        v.set_song(l.title().into());
        v.set_author(t(&l.author).into());
        v.set_title(step_name(&step).into());
        // the same rows again would throw the list back to its top
        let old = v.get_steps();
        if old.row_count() == steps.len() {
            for (i, s) in steps.into_iter().enumerate() {
                if old.row_data(i).as_ref() != Some(&s) {
                    old.set_row_data(i, s);
                }
            }
        } else {
            v.set_steps(model(steps));
        }
        v.set_bars(model(bars));
        v.set_step(self.step as i32);
    }

    fn show_state(&mut self) {
        let l = &self.lessons[self.lesson];
        let mut due = self.due();
        if !self.settings.on("hints") {
            due.clear();
        }
        let asks: Vec<Ask> = due
            .iter()
            .map(|n| Ask {
                name: self.name(n.key).into(),
                finger: self.finger(n).into(),
                right: n.hand == Hand::Right,
            })
            .collect();
        let say = match (self.mode, self.playing) {
            _ if self.result => "End of the step",
            _ if self.fixing => "Click a note to give it to the other hand",
            (Mode::Listen, true) => "Listen and watch the keys",
            (Mode::Listen, false) => "Press Start to listen",
            (_, false) if self.begun => "Paused, next",
            (_, false) if due.is_empty() => "Press Start",
            (_, false) => "You start with",
            (_, true) if due.is_empty() => "Playing from memory",
            (Mode::Wait, true) => "Press",
            (Mode::Along, true) => "Now",
        };
        let bpm = l.bpm(self.step) * self.percent() as f64 / 100.0;
        let clean = self.report.total.percent();
        let beats = l.song.beats[l.steps[self.step].from] as i32;
        let ui = self.ui();
        let v = Learn::get(&ui);
        v.set_asks(model(asks));
        v.set_say(t(say).into());
        v.set_bpm(bpm.round() as i32);
        v.set_beats(beats);
        v.set_playing(self.playing);
        v.set_result(self.result);
        v.set_fixing(self.fixing);
        Stage::get(&ui).set_fixing(self.fixing);
        v.set_mode(match self.mode {
            Mode::Wait => 0,
            Mode::Along => 1,
            Mode::Listen => 2,
        });
        v.set_clean(clean.map_or(-1.0, |p| p as f32 / 100.0));
        self.show_keys();
    }

    // ---- songs

    /// Pictures are drawn for the pixels they fill: scaled fine lines shimmer.
    fn size_covers(&mut self, size: [f32; 4]) {
        let scale = self.ui().window().scale_factor();
        let size = size.map(|v| (v * scale).round().clamp(0.0, 8000.0) as u32);
        if size != self.cover_size && size.iter().all(|v| *v > 0) {
            self.cover_size = size;
            self.covers.clear();
            self.show_songs();
        }
    }

    fn show_songs(&mut self) {
        let [w, h, cw, ch] = self.cover_size;
        if self.covers.len() != self.lessons.len() && cw > 0 {
            let pic = |(i, l): (usize, &Lesson)| draw::waves(cw, ch, hue_of(&l.id), i as u32, 1.0);
            self.covers = self.lessons.iter().enumerate().map(pic).collect();
        }
        let level = [
            "Your own",
            "Beginner",
            "Easy",
            "Medium",
            "Hard",
            "Very hard",
        ];
        let shown = |l: &Lesson| {
            l.group != DRILL && (self.song_group == 0 || l.group + 1 == self.song_group)
        };
        let all = self.lessons.iter().enumerate();
        let cards = all.filter(|(_, l)| shown(l)).map(|(i, l)| {
            let s = l.song.length.round() as u32;
            SongCard {
                index: i as i32,
                own: l.group == OWN,
                title: l.title().into(),
                author: t(&l.author).into(),
                level: l.level as i32,
                level_text: t(level[l.level.min(5) as usize]).into(),
                length: format!("{}:{:02}", s / 60, s % 60).into(),
                done: self.progress.of(&l.id).done.len() as i32,
                total: l.count() as i32,
                cover: self.covers.get(i).cloned().unwrap_or_default(),
                chosen: i == self.lesson,
            }
        });
        let ui = self.ui();
        let v = Songs::get(&ui);
        v.set_cards(model(cards.collect()));
        v.set_group(self.song_group as i32);
        let names = std::iter::once("All").chain(songs::GROUPS).chain(["Own"]);
        v.set_groups(model(names.map(|n| t(n).into()).collect()));
        let l = &self.lessons[self.lesson];
        let learnt = self.progress.of(&l.id);
        let next = l.steps[l.first_open(&learnt)];
        v.set_title(l.title().into());
        v.set_step(step_name(&next).into());
        v.set_done(learnt.done.len() as f32 / l.count() as f32);
        v.set_current(self.lesson as i32);
        if w > 0 {
            v.set_wide(draw::waves(
                w,
                h,
                hue_of(&l.id),
                self.lesson as u32 + 3,
                1.0,
            ));
        }
    }

    /// To the bin folder, never deleted.
    fn remove_song(&mut self, i: usize) {
        let Some(l) = self.lessons.get(i).filter(|l| l.group == OWN) else {
            return;
        };
        let dir = self.dir.join("songs");
        if let Err(e) = lessons::discard(&dir, &l.id) {
            return self.note(t(&e));
        }
        let gone = self.lessons.remove(i);
        self.covers.clear();
        self.take = None;
        if self.lesson == i {
            self.open(0);
        } else if self.lesson > i {
            self.lesson -= 1;
        }
        self.show_band();
        self.show_songs();
        let bin = dir.join(lessons::BIN);
        let bin = bin.display().to_string();
        self.note(&fill("{} is now in {}", &[&gone.title, &bin]));
    }
}

/// A made-up moment, for pictures of the window.
pub fn scene(name: &str) {
    with(|a| {
        let place = |pos: f64| Place {
            pos,
            speed: 1.0,
            moving: false,
            at: Instant::now(),
        };
        a.happened(Event::Link(Some(String::new())));
        let note = |key, on, verdict| Event::Key {
            key,
            on,
            velocity: 80,
            verdict,
        };
        let mut r = Report::default();
        r.total.correct = 14;
        match name {
            "wait" | "wrong" => {
                a.start();
                a.happened(Event::Place(place(1.2)));
                r.total.correct = 2;
                if name == "wrong" {
                    r.total.wrong = 1;
                    a.happened(note(66, true, Verdict::Bad));
                }
                a.happened(Event::State(vec![65], r));
            }
            "play" => {
                let i = a.lessons.iter().position(|l| l.id == "minuet");
                a.open(i.unwrap_or(0));
                a.step = 2;
                a.start();
                a.happened(Event::Place(place(2.7)));
                a.happened(Event::State(vec![], r));
                a.happened(note(74, true, Verdict::Good));
                a.happened(note(67, true, Verdict::Good));
                a.happened(Event::App {
                    key: 57,
                    on: true,
                    hand: Hand::Left,
                });
            }
            "pass" | "fail" => {
                a.start();
                r.total.wrong = if name == "pass" { 1 } else { 12 };
                a.happened(Event::Pass(r));
            }
            "voice" => {
                let all = a.presets.iter().map(|p| &p.1);
                let whole = all.clone().find(|s| s.layers.iter().all(Option::is_some));
                let whole = whole.cloned();
                a.use_sound(whole);
                a.happened(note(60, true, Verdict::None));
                a.happened(note(63, true, Verdict::None));
                a.happened(note(67, true, Verdict::None));
            }
            "loop" => {
                a.use_sound(Some(Sound::new(2)));
                a.show_loop(crate::looper::State::Playing, 2);
                a.heard(crate::audio::Event::Listening(14.9));
                a.ui().set_phones(true);
                for key in [59, 64, 68] {
                    a.happened(note(key, true, Verdict::None));
                }
            }
            "scenes" => {
                let some: Vec<_> = a.presets.iter().step_by(9).take(5).cloned().collect();
                let words = [
                    "Dziś są twoje urodziny",
                    "Ave Maria",
                    "Tango",
                    "Polka",
                    "Koniec",
                ];
                a.book.change(|l| {
                    l.name = "Wesele".into();
                    for (i, (_, s)) in some.into_iter().enumerate() {
                        l.scenes.push(crate::scenes::Scene {
                            name: words[i].into(),
                            sound: Some(s),
                            rhythm: "Waltz".into(),
                            drums: i % 2 == 0,
                            bpm: 96 + 8 * i as i32,
                            transpose: i as i32 - 1,
                            note: "Styl 112, tonacja G. Drugi raz ciszej.".into(),
                        });
                    }
                });
                a.go_to(SCENES);
                a.turn_scene(1);
                a.turn_scene(1);
            }
            "staff" => {
                let today = diary::today();
                a.diary.sample(today);
                a.go_to(PRACTICE);
                a.quiz_scene();
            }
            "hands" => {
                a.fixing = true;
                a.show_state();
            }
            "voices" => {
                a.use_sound(Some(Sound::new(2)));
                a.voices = true;
                a.show_list();
            }
            _ => {}
        }
    });
}
