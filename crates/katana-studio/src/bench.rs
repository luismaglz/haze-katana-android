//! `haze bench [WxH]`: CPU cost of the software renderer for the interactions that repaint most,
//! measured offscreen with partial repaints (the same renderer and dirty-region logic the window
//! uses). Prints milliseconds per frame, so two builds can be compared on one machine.

use crate::snapshot::Offscreen;
use crate::MainWindow;
use slint::platform::software_renderer::{
    MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType,
};
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, Model, PhysicalSize};
use std::time::Instant;

struct Frame<'a> {
    buf: &'a mut Vec<PremultipliedRgbaColor>,
    w: usize,
}

impl Frame<'_> {
    fn draw(&mut self, window: &MinimalSoftwareWindow) {
        slint::platform::update_timers_and_animations();
        let (buf, w) = (&mut *self.buf, self.w);
        window.draw_if_needed(|r| {
            r.render(buf, w);
        });
    }
}

fn dump(frame: &Frame, tag: &str, w: u32, h: u32) {
    if let Ok(out) = std::env::var("HAZE_BENCH_PNG") {
        let rgba: Vec<u8> = frame
            .buf
            .iter()
            .flat_map(|p| [p.red, p.green, p.blue, 255])
            .collect();
        let _ = std::fs::write(
            format!("{out}-{tag}.png"),
            crate::snapshot::png(w, h, &rgba),
        );
    }
}

/// Memory of the process (PSS) once the decoded originals of src/photo.rs are gone.
fn memory(name: &str) {
    std::thread::sleep(std::time::Duration::from_millis(1600));
    slint::platform::update_timers_and_animations();
    let kb = std::fs::read_to_string("/proc/self/smaps_rollup")
        .ok()
        .and_then(|t| {
            let line = t.lines().find(|l| l.starts_with("Pss:"))?;
            line.split_whitespace().nth(1)?.parse::<f32>().ok()
        });
    if let Some(kb) = kb {
        println!("{name:<36} {:>5.1} MB", kb / 1024.0);
    }
}

pub fn run(lib: katana_core::Library, w: u32, h: u32) {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    slint::platform::set_platform(Box::new(Offscreen(window.clone()))).expect("platform");
    window.set_size(PhysicalSize::new(w, h));
    let ui = MainWindow::new().expect("window");
    crate::app::App::install(&ui, lib);
    ui.show().unwrap();
    let mut buf = vec![PremultipliedRgbaColor::default(); (w * h) as usize];
    let mut frame = Frame {
        buf: &mut buf,
        w: w as usize,
    };
    // first frame: everything
    window.request_redraw();
    frame.draw(&window);

    let amp = ui
        .get_pedals()
        .iter()
        .position(|p| p.title.eq_ignore_ascii_case("Amp"))
        .unwrap_or(0) as i32;
    ui.invoke_pedal_clicked(amp);
    window.request_redraw();
    frame.draw(&window);

    let report = |frame: &mut Frame,
                  name: &str,
                  n: usize,
                  mut step: Box<dyn FnMut(usize)>,
                  window: &MinimalSoftwareWindow| {
        let t = Instant::now();
        for i in 0..n {
            step(i);
            frame.draw(window);
        }
        println!(
            "{name:<34} {:>7.2} ms/frame  ({n} frames)",
            t.elapsed().as_secs_f64() * 1000.0 / n as f64
        );
    };

    // 1. turn a knob on the amp: the pedal face and the inspector knob repaint
    {
        let u = ui.as_weak();
        report(
            &mut frame,
            "knob turn (amp, step)",
            300,
            Box::new(move |i| {
                u.upgrade()
                    .unwrap()
                    .invoke_pedal_knob_step(amp, 0, if i % 2 == 0 { 1 } else { -1 })
            }),
            &window,
        );
    }
    // 2. pointer sweep across the signal chain (hover states, help line)
    {
        let win = window.clone();
        let (fw, fh) = (w as f32, h as f32);
        report(
            &mut frame,
            "pointer sweep over the chain",
            400,
            Box::new(move |i| {
                let t = i as f32 / 399.0;
                let position = slint::LogicalPosition::new(
                    fw * (0.06 + 0.88 * t),
                    fh - 130.0 + 100.0 * (t * 9.0).sin(),
                );
                win.dispatch_event(WindowEvent::PointerMoved { position });
            }),
            &window,
        );
    }
    // 3. drag across the chain with the button down (a pedal being moved)
    {
        let win = window.clone();
        let (fw, fh) = (w as f32, h as f32);
        // the name of a pedal, above its footswitch: the chain ends above the footer
        let y = fh - 117.0;
        let before: Vec<String> = ui
            .get_pedals()
            .iter()
            .map(|p| p.title.to_string())
            .collect();
        dump(&frame, "pre", w, h);
        println!(
            "  movable: {:?}",
            ui.get_pedals()
                .iter()
                .map(|p| format!("{}={}", p.title, p.movable))
                .collect::<Vec<_>>()
        );
        win.dispatch_event(WindowEvent::PointerMoved {
            position: slint::LogicalPosition::new(fw * 0.34, y),
        });
        win.dispatch_event(WindowEvent::PointerPressed {
            position: slint::LogicalPosition::new(fw * 0.34, y),
            button: PointerEventButton::Left,
        });
        let win2 = window.clone();
        report(
            &mut frame,
            "drag a pedal along the chain",
            200,
            Box::new(move |i| {
                let position =
                    slint::LogicalPosition::new(fw * (0.345 - 0.115 * i as f32 / 199.0), y);
                win2.dispatch_event(WindowEvent::PointerMoved { position });
            }),
            &window,
        );
        dump(&frame, "mid", w, h);
        win.dispatch_event(WindowEvent::PointerReleased {
            position: slint::LogicalPosition::new(fw * 0.23, y),
            button: PointerEventButton::Left,
        });
        std::thread::sleep(std::time::Duration::from_millis(20));
        frame.draw(&window);
        let after: Vec<String> = ui
            .get_pedals()
            .iter()
            .map(|p| p.title.to_string())
            .collect();
        println!(
            "  (drag {}: chain order {})",
            if before != after {
                "engaged"
            } else {
                "NOT engaged"
            },
            if before != after {
                "changed"
            } else {
                "unchanged"
            }
        );
    }
    memory("memory before the Practice page");
    // 4. page changes: whole-window repaint
    {
        let u = ui.as_weak();
        report(
            &mut frame,
            "page switch (rig/library/practice)",
            90,
            Box::new(move |i| u.upgrade().unwrap().invoke_page_picked([0, 1, 6][i % 3])),
            &window,
        );
    }
    // Practice while everything runs: loop progress and three meters move each frame (30 Hz in the
    // app), the drum step every fourth
    for (tab, name) in [
        (0, "practice: Jam, all running"),
        (1, "practice: Drums, all running"),
        (2, "practice: Mixer, all running"),
    ] {
        ui.invoke_page_picked(6);
        ui.invoke_practice_tab_picked(tab);
        ui.set_audio_running(true);
        ui.set_drum_on(true);
        ui.set_loop_state(2);
        frame.draw(&window);
        let u = ui.as_weak();
        report(
            &mut frame,
            name,
            300,
            Box::new(move |i| {
                let ui = u.upgrade().unwrap();
                ui.set_loop_progress(i as f32 / 300.0);
                ui.set_drum_step((i / 4 % 16) as i32);
                let bus = ui.get_mix_bus();
                for k in 0..3 {
                    let mut r = bus.row_data(k).unwrap();
                    r.peak = 0.5 + 0.3 * ((i + k * 7) as f32 * 0.4).sin();
                    bus.set_row_data(k, r);
                }
            }),
            &window,
        );
        memory("  memory");
    }
    // HAZE_PC_MODE=1: every piece of the strip on the stage in turn. The pictures of src/photo.rs
    // are made here, so this is their cost and what they keep in memory
    if std::env::var_os("HAZE_PC_MODE").is_some() {
        ui.invoke_page_picked(0);
        let u = ui.as_weak();
        report(
            &mut frame,
            "PC mode: next gear on the stage",
            60,
            Box::new(move |i| {
                let ui = u.upgrade().unwrap();
                let slots = ui.get_chain_slots();
                if let Some(s) = slots.row_data(i % slots.row_count().max(1)) {
                    if s.kind < 6 {
                        ui.invoke_slot_clicked(s.kind, s.index, s.section);
                    }
                }
            }),
            &window,
        );
        if let Ok(s) = std::fs::read_to_string("/proc/self/status") {
            for l in s
                .lines()
                .filter(|l| l.starts_with("VmHWM") || l.starts_with("VmRSS"))
            {
                println!("{l}");
            }
        }
    }
}

/// `HAZE_DRIVE=1 haze`: drives the real window (the backend and compositor the user runs) with
/// synthetic pointer events: 2 s idle, then a pedal drag along the chain at 60 steps/s, then a
/// knob turn series. Prints process CPU time (utime+stime from /proc) and RSS for each phase,
/// so the live cost can be compared across builds, then quits.
pub fn drive_live(ui: &MainWindow) -> slint::Timer {
    fn cpu_s() -> f64 {
        let s = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
        let rest = s.rsplit_once(')').map_or("", |x| x.1);
        let f: Vec<&str> = rest.split_whitespace().collect();
        let t = |i: usize| f.get(i).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
        (t(11) + t(12)) / 100.0
    }
    fn rss_mb() -> f64 {
        std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("VmRSS"))
                    .and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok())
            })
            .unwrap_or(0.0)
            / 1024.0
    }
    let weak = ui.as_weak();
    let mut frame = 0u32;
    let x0: f32 = std::env::var("HAZE_DRIVE_X")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.337);
    let mut before: Vec<String> = Vec::new();
    let mut mark = (std::time::Instant::now(), cpu_s());
    let timer = slint::Timer::default();
    let phase = |name: &str, mark: &mut (Instant, f64)| {
        let wall = mark.0.elapsed().as_secs_f64();
        let cpu = cpu_s() - mark.1;
        println!(
            "{name:<22} wall {wall:5.2} s  cpu {cpu:5.2} s  = {:5.1} %  rss {:.1} MB",
            100.0 * cpu / wall.max(1e-6),
            rss_mb()
        );
        *mark = (Instant::now(), cpu_s());
    };
    timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(16),
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let win = ui.window();
            let sz = win.size().to_logical(win.scale_factor());
            let (fw, fh) = (sz.width, sz.height);
            let y = fh * 0.29;
            let at = |x: f32| slint::LogicalPosition::new(fw * x, y);
            frame += 1;
            match frame {
                1 => {
                    let amp = ui
                        .get_pedals()
                        .iter()
                        .position(|p| p.title.eq_ignore_ascii_case("Amp"))
                        .unwrap_or(0) as i32;
                    ui.invoke_pedal_clicked(amp);
                    mark = (Instant::now(), cpu_s());
                }
                120 => {
                    phase("idle (2 s)", &mut mark);
                    before = ui
                        .get_pedals()
                        .iter()
                        .map(|p| p.title.to_string())
                        .collect();
                    println!(
                        "window {fw:.0}x{fh:.0} logical, scale {}",
                        win.scale_factor()
                    );
                    win.dispatch_event(WindowEvent::PointerMoved { position: at(x0) });
                    win.dispatch_event(WindowEvent::PointerPressed {
                        position: at(x0),
                        button: PointerEventButton::Left,
                    });
                }
                121..=320 => {
                    win.dispatch_event(WindowEvent::PointerMoved {
                        position: at(x0 + 0.005 - 0.115 * (frame - 121) as f32 / 199.0),
                    });
                }
                321 => {
                    phase("drag a pedal (200 st)", &mut mark);
                    win.dispatch_event(WindowEvent::PointerReleased {
                        position: at(x0 - 0.11),
                        button: PointerEventButton::Left,
                    });
                }
                322 => {
                    let after: Vec<String> = ui
                        .get_pedals()
                        .iter()
                        .map(|p| p.title.to_string())
                        .collect();
                    println!(
                        "  drag {}",
                        if after != before {
                            "engaged, chain order changed"
                        } else {
                            "NOT engaged"
                        }
                    );
                }
                323..=620 => {
                    let amp = ui
                        .get_pedals()
                        .iter()
                        .position(|p| p.title.eq_ignore_ascii_case("Amp"))
                        .unwrap_or(0) as i32;
                    ui.invoke_pedal_knob_step(amp, 0, if frame % 2 == 0 { 1 } else { -1 });
                }
                621 => {
                    phase("knob turn (300 st)", &mut mark);
                    let _ = slint::quit_event_loop();
                }
                _ => {}
            }
        },
    );
    timer
}
