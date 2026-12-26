//! Haze Keys: learn and play the Yamaha PSR-E473 from the computer.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod audio;
mod diary;
mod disk;
mod draw;
mod drills;
mod engine;
mod lang;
mod lessons;
mod link;
mod looper;
mod rhythm;
mod scenes;
mod settings;
mod shot;
mod songs;
mod sounds;

slint::include_modules!();

use slint::ComponentHandle;
use std::path::PathBuf;

const HELP: &str = "\
Haze Keys: lessons and sounds for the Yamaha PSR-E473

  haze-keys                 open the window
  haze-keys SONG.mid        add a song and open the window
  haze-keys --png FILE      save a picture of the window, without keyboard or window
      --page 0..5           Play, Songs, Learn, Settings, Scenes, Practice
      --scene NAME          start, wait, play, wrong, pass, fail, voice, voices,
                            loop, scenes, staff, hands
      --lang en|pl          language of the picture
      --size 1360x860  --scale 1.0";

const HELP_PL: &str = "\
Haze Keys: nauka i brzmienia dla Yamahy PSR-E473

  haze-keys                 otwórz okno
  haze-keys UTWÓR.mid       dodaj utwór i otwórz okno
  haze-keys --png PLIK      zapisz obraz okna, bez klawiszy i bez okna
      --page 0..5           Graj, Utwory, Nauka, Ustawienia, Sceny, Ćwiczenia
      --scene NAZWA         start, wait, play, wrong, pass, fail, voice, voices,
                            loop, scenes, staff, hands
      --lang en|pl          język obrazu
      --size 1360x860  --scale 1.0";

fn help() -> &'static str {
    if lang::polish() {
        HELP_PL
    } else {
        HELP
    }
}

fn data_dir() -> PathBuf {
    let var = |n: &str| {
        std::env::var_os(n)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if let Some(d) = var("HAZE_KEYS_DATA") {
        return d;
    }
    let base = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local/share")))
    };
    base.unwrap_or_else(|| PathBuf::from(".")).join("haze-keys")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let chosen: settings::Settings = disk::load(&data_dir().join("settings.json"));
    lang::set(chosen.get("lang"));
    match args.first().map(String::as_str) {
        Some("--help" | "-h") => return println!("{}", help()),
        Some("--png") => {
            if let Err(e) = shot::run(&args[1..]) {
                eprintln!("{e}");
                std::process::exit(1);
            }
            return;
        }
        Some(a) if a.starts_with('-') => {
            eprintln!("{}\n\n{}", lang::fill("unknown option {}", &[a]), help());
            std::process::exit(2);
        }
        _ => {}
    }

    // however the program ends, the keyboard gets its own sound back
    #[cfg(unix)]
    on_signals();
    let shown = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        shown(p);
        link::unmute();
    }));

    let ui = match KeysWindow::new() {
        Ok(ui) => ui,
        Err(e) => {
            let e = e.to_string();
            eprintln!("{}", lang::fill("cannot open the window: {}", &[&e]));
            std::process::exit(1);
        }
    };
    // Wayland app_id: matches haze-keys.desktop, which holds the icon. The window must exist
    // first, or the call is dropped.
    if let Err(e) = slint::set_xdg_app_id("haze-keys") {
        eprintln!("app_id: {e}");
    }
    app::install(&ui, data_dir());
    app::connect();
    if let Some(file) = args.first() {
        app::add_file(PathBuf::from(file));
    }
    let result = ui.run();
    app::shut_down();
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

/// Close the window properly on Ctrl+C, on a logout and on `kill`.
#[cfg(unix)]
fn on_signals() {
    // SAFETY: plain libc calls on a set that lives on this stack; the mask is set before any
    // other thread exists, so every thread inherits it and only `sigwait` takes the signals.
    let set = unsafe {
        let mut set = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        for s in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
            libc::sigaddset(&mut set, s);
        }
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
        set
    };
    std::thread::spawn(move || {
        let mut got = 0;
        // SAFETY: `set` was filled above and `got` is ours.
        unsafe { libc::sigwait(&set, &mut got) };
        let _ = slint::quit_event_loop();
        // the window may hang; the keyboard must not stay mute because of it
        std::thread::sleep(std::time::Duration::from_secs(2));
        link::unmute();
        std::process::exit(128 + got);
    });
}
