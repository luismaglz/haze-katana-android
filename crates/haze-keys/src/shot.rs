//! `haze-keys --png`: one frame with the renderer the window uses, for looking at the design.

use crate::lang::t;
use crate::{app, KeysWindow, Options, Stage};
use slint::platform::software_renderer::{
    MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType,
};
use slint::platform::{Platform, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, Global, PhysicalSize};
use std::rc::Rc;

struct Offscreen(Rc<MinimalSoftwareWindow>);

impl Platform for Offscreen {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    let out = args.first().ok_or(t("--png: no file name"))?;
    let value = |name: &str| {
        let i = args.iter().position(|a| a == name)?;
        args.get(i + 1).map(String::as_str)
    };
    let size = value("--size").unwrap_or("1360x860");
    let (w, h) = size
        .split_once('x')
        .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))
        .filter(|(w, h)| (1..=8000).contains(w) && (1..=8000).contains(h))
        .ok_or(t("--size: must look like 1360x860"))?;
    let page = value("--page").and_then(|p| p.parse().ok()).unwrap_or(2);
    let scale: f32 = value("--scale").and_then(|p| p.parse().ok()).unwrap_or(1.0);

    let bench = args.iter().any(|a| a == "--bench");
    let repaint = if bench {
        RepaintBufferType::ReusedBuffer
    } else {
        RepaintBufferType::NewBuffer
    };
    let window = MinimalSoftwareWindow::new(repaint);
    slint::platform::set_platform(Box::new(Offscreen(window.clone())))
        .map_err(|e| e.to_string())?;
    window.dispatch_event(WindowEvent::ScaleFactorChanged {
        scale_factor: scale,
    });
    window.set_size(PhysicalSize::new(w, h));
    let ui = KeysWindow::new().map_err(|e| e.to_string())?;
    // an empty folder: the picture must not depend on what was learnt here
    let dir = std::env::temp_dir().join(format!("haze-keys-shot-{}", std::process::id()));
    app::install(&ui, dir.clone());
    ui.invoke_page_picked(page);
    ui.show().map_err(|e| e.to_string())?;
    let mut buf = vec![PremultipliedRgbaColor::default(); (w * h) as usize];
    let mut frame = || {
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf, w as usize);
        });
    };
    // the first frames tell the app how big things are
    frame();
    frame();
    if value("--lang") == Some("pl") {
        Options::get(&ui).invoke_changed("lang".into(), 1);
    }
    app::scene(value("--scene").unwrap_or("start"));
    frame();
    // animations end within this
    std::thread::sleep(std::time::Duration::from_millis(250));
    frame();

    // `--bench`: what a moving song costs, frame by frame as the window paints it
    if bench {
        let stage = Stage::get(&ui);
        let from = stage.get_pos();
        let mut times: Vec<f64> = (1..=240)
            .map(|i| {
                stage.set_pos(from + i as f32 / 60.0);
                let t = std::time::Instant::now();
                slint::platform::update_timers_and_animations();
                window.draw_if_needed(|r| {
                    r.render(&mut buf, w as usize);
                });
                t.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        times.sort_by(f64::total_cmp);
        println!(
            "{w}x{h}: median {:.2} ms, p99 {:.2} ms",
            times[120], times[237]
        );
    }

    // changing the language writes the settings there
    let _ = std::fs::remove_dir_all(dir);

    let bytes: Vec<u8> = buf.iter().flat_map(|p| [p.red, p.green, p.blue]).collect();
    let file = std::fs::File::create(out).map_err(|e| format!("{out}: {e}"))?;
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    let mut w = e.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(&bytes).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lang, Learn, Play, Songs};
    use slint::Model;

    /// Presses everything the window offers, without a keyboard on the cable.
    #[test]
    fn every_button_does_something_sane() {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Offscreen(window.clone()))).unwrap();
        window.set_size(PhysicalSize::new(800, 600));
        let ui = KeysWindow::new().unwrap();
        let dir = std::env::temp_dir().join(format!("haze-keys-press-{}", std::process::id()));
        app::install(&ui, dir.clone());
        ui.show().unwrap();
        let mut buf = vec![PremultipliedRgbaColor::default(); 800 * 600];
        let mut frame = || {
            slint::platform::update_timers_and_animations();
            window.request_redraw();
            window.draw_if_needed(|r| {
                r.render(&mut buf, 800);
            });
        };
        for page in 0..4 {
            ui.invoke_page_picked(page);
            frame();
        }

        // sounds
        ui.invoke_page_picked(0);
        let p = Play::get(&ui);
        let presets = |p: &Play| -> Vec<_> {
            let cells = p
                .get_presets()
                .iter()
                .flat_map(|r| [r.a, r.b, r.c])
                .collect::<Vec<_>>();
            cells.into_iter().filter(|c| !c.name.is_empty()).collect()
        };
        let all = presets(&p);
        assert!(all.len() >= 70);
        for c in &all {
            p.invoke_preset_picked(c.index);
            assert!(p.get_own(), "{}", c.name);
            assert_eq!(p.get_title(), c.name);
        }
        p.invoke_tab_picked(1);
        for g in 0..p.get_groups().row_count() as i32 {
            p.invoke_group_picked(g);
            frame();
        }
        p.invoke_group_picked(0);
        p.invoke_search("strings".into());
        assert!(p.get_voices().row_count() > 0);
        p.invoke_star(108);
        p.invoke_voice_picked(2);
        // a second and a left layer, then their voices
        for (slot, voice) in [(1, 108), (2, 90)] {
            p.invoke_slot_picked(slot);
            p.invoke_voice_picked(voice);
            p.invoke_octave(slot, -1);
        }
        p.invoke_split(2);
        assert!((0..3).all(|i| p.get_slots().row_data(i).unwrap().used));
        for i in 0..8 {
            p.invoke_knob(i, 90);
        }
        frame();
        p.invoke_save("My sound".into());
        assert_eq!(p.get_title(), "My sound");
        p.invoke_tab_picked(0);
        let own = presets(&p).into_iter().find(|c| c.own).expect("saved");
        assert_eq!(own.name, "My sound");
        p.invoke_preset_removed(own.index);
        assert!(!presets(&p).iter().any(|c| c.own));
        p.invoke_slot_removed(2);
        p.invoke_slot_removed(1);
        assert!(!p.get_slots().row_data(1).unwrap().used);
        for d in [1, -1, -1] {
            p.invoke_rhythm_step(d);
            p.invoke_bpm_step(d * 5);
            p.invoke_transpose(d);
        }
        p.invoke_rhythm_toggled();
        assert!(p.get_drumming());
        p.invoke_rhythm_toggled();
        p.invoke_record();
        p.invoke_record();
        p.invoke_replay();
        p.invoke_learn_take();
        p.invoke_panel_voice();
        assert!(!p.get_own());

        // songs: every group, every card
        let s = Songs::get(&ui);
        ui.invoke_page_picked(1);
        for g in 0..s.get_groups().row_count() as i32 {
            s.invoke_group_picked(g);
            frame();
        }
        s.invoke_group_picked(0);
        let cards: Vec<_> = s.get_cards().iter().collect();
        assert!(cards.len() > 30);
        let l = Learn::get(&ui);
        for c in cards {
            s.invoke_open(c.index);
            for mode in 0..3 {
                l.invoke_mode_picked(mode);
                l.invoke_toggle();
                l.invoke_tempo(5);
                l.invoke_toggle();
            }
            l.invoke_step_picked(1);
            frame();
        }

        // settings: up, down, back to the start; "folder" would open a file manager
        let o = Options::get(&ui);
        let rows: Vec<_> = o
            .get_cards()
            .iter()
            .flat_map(|c| c.rows.iter().collect::<Vec<_>>())
            .collect();
        assert!(rows.len() > 20);
        for r in rows.iter().filter(|r| r.key != "folder") {
            for v in [r.value + r.step.max(1), 9999, -9999, r.value] {
                o.invoke_changed(r.key.clone(), v);
            }
        }
        o.invoke_changed("reset".into(), 1);

        // the other language, at once and without a restart; starting over keeps it
        o.invoke_changed("lang".into(), 1);
        assert_eq!(o.get_cards().row_data(0).unwrap().title, "Nauka");
        assert_eq!(p.get_title(), "Yamaha gra swoim brzmieniem");
        ui.invoke_page_picked(1);
        assert_eq!(s.get_cards().row_data(0).unwrap().title, "Oda do radości");
        frame();
        o.invoke_changed("reset".into(), 1);
        assert!(lang::polish());
        o.invoke_changed("lang".into(), 0);
        assert_eq!(o.get_cards().row_data(0).unwrap().title, "Learn");
        ui.invoke_page_picked(3);
        frame();
        app::shut_down();
        assert!(dir.join("settings.json").exists() && dir.join("sounds.json").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
