//! `haze --png out.png [--tab N]`: render one frame offscreen with the same software
//! renderer the window uses. Visual regression proof without touching the desktop.

use crate::MainWindow;
use slint::platform::software_renderer::{
    MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType,
};
use slint::platform::{Platform, WindowAdapter};
use slint::ComponentHandle;
use slint::Model as _;
use slint::PhysicalSize;
use std::rc::Rc;

pub(crate) struct Offscreen(pub(crate) Rc<MinimalSoftwareWindow>);

impl Platform for Offscreen {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
}

pub fn render(
    lib: katana_core::Library,
    out: &str,
    tab: i32,
    hover: Option<(f32, f32)>,
    w: u32,
    h: u32,
) {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Offscreen(window.clone()))).expect("platform");
    window.set_size(PhysicalSize::new(w, h));
    let ui = MainWindow::new().expect("window");
    ui.set_app_version(env!("CARGO_PKG_VERSION").into());
    crate::app::App::install(&ui, lib);
    if std::env::var_os("HAZE_FAKE_AMP").is_some() {
        // layout check of the connected state (channel bar) without an amp
        let names = ["PANEL", "A1", "A2", "A3", "A4", "B1", "B2", "B3", "B4"];
        let v: Vec<crate::Slot> = names
            .iter()
            .enumerate()
            .map(|(i, l)| crate::Slot {
                index: i as i32,
                label: (*l).into(),
                name: format!("Channel {l}").into(),
                current: i == 0,
            })
            .collect();
        ui.set_slots(slint::ModelRc::new(slint::VecModel::from(v)));
        ui.set_connected(true);
    }
    if tab >= 0 {
        ui.invoke_pedal_clicked(tab); // open the inspector of pedal #tab
                                      // HAZE_SECTION=n: its n-th tab (Amp: Amp, Cabinet, Solo FX, Contour, Global)
        if let Some(sec) = std::env::var("HAZE_SECTION")
            .ok()
            .and_then(|v| v.parse().ok())
        {
            ui.invoke_insp_section_picked(sec);
        }
    }
    // HAZE_PAGE=1|2: Library / Setlists tab; HAZE_PICKER=1: quick preset picker window
    if let Some(p) = std::env::var("HAZE_PAGE").ok().and_then(|v| v.parse().ok()) {
        ui.invoke_page_picked(p);
    }
    // HAZE_GEAR="rack cab dual": PC mode with a rack of four, a second mic and a second amp;
    // effects, amps or cabs: that tab of the gear browser; split, presplit, paths, copy, seat:
    // the new ways of the chain; cab2: a second mic for cabinet B; series: the line forks twice;
    // inner: a split between each amp and its cabinet, the rack on its paths
    if let Ok(v) = std::env::var("HAZE_GEAR") {
        for what in v.split_whitespace() {
            match what {
                // "amp=n": that amp of the PC engine
                w if w.starts_with("amp=") => {
                    if let Ok(n) = w[4..].parse() {
                        ui.invoke_dsp_voicing_picked(n);
                    }
                }
                // "fx=kind:model": that effect at the end of the chain, `KINDS` counts the kinds
                w if w.starts_with("fx=") => {
                    let mut n = w[3..].split(':').filter_map(|n| n.parse().ok());
                    if let (Some(index), Some(model)) = (n.next(), n.next()) {
                        let new = crate::DragItem {
                            kind: 10,
                            index,
                            model,
                            ..Default::default()
                        };
                        let none = crate::DragItem {
                            kind: -1,
                            ..Default::default()
                        };
                        ui.invoke_chain_place(new, none, 0);
                    }
                }
                // "find=text": the gear browser searching for it
                w if w.starts_with("find=") => {
                    ui.set_gear_query(w[5..].into());
                    ui.invoke_gear_search(w[5..].into(), false);
                }
                "cab" => ui.invoke_cab_action("add".into(), 0),
                "effects" | "amps" | "cabs" => {
                    ui.set_gear_tab((what == "amps") as i32 + 2 * (what == "cabs") as i32);
                    ui.set_show_gear(true);
                }
                "dual" => ui.invoke_dual_action("add".into(), 0),
                // "split" / "presplit": the chain forks at the end of one side of the amp,
                // "paths": with the first two rack effects on its paths
                "split" | "presplit" => {
                    let new = crate::DragItem {
                        kind: 15,
                        ..Default::default()
                    };
                    let none = crate::DragItem {
                        kind: -1,
                        ..Default::default()
                    };
                    ui.invoke_chain_place(new, none, (what == "presplit") as i32);
                }
                "paths" => {
                    for (row, index) in [(1, 0), (2, 1)] {
                        let slots = ui.get_chain_slots();
                        let fork = slots.iter().find(|s| s.kind == 8);
                        let rack = slots.iter().find(|s| s.kind == 1 && s.index == index);
                        if let (Some(fork), Some(rack)) = (fork, rack) {
                            let item = crate::DragItem {
                                kind: 1,
                                index,
                                ..Default::default()
                            };
                            let x = fork.x + fork.w + 0.4 + rack.w / 2.0;
                            ui.invoke_chain_drop(item, x, row, true);
                        }
                    }
                }
                "cab2" => ui.invoke_cab_action("2:add".into(), 0),
                "series" => {
                    let new = crate::DragItem {
                        kind: 15,
                        ..Default::default()
                    };
                    for side in [1, 0] {
                        ui.invoke_chain_place(new.clone(), new.clone(), side);
                    }
                }
                "inner" => {
                    for (cab, row) in [(3, 1), (5, 2)] {
                        let slots = ui.get_chain_slots();
                        if let Some(c) = slots.iter().find(|s| s.kind == cab) {
                            let new = crate::DragItem {
                                kind: 15,
                                ..Default::default()
                            };
                            ui.invoke_chain_drop(new, c.x, row, true);
                        }
                    }
                    for (row, index) in [(3, 0), (6, 1)] {
                        let slots = ui.get_chain_slots();
                        let split = if row < 5 { 0 } else { 1 };
                        let fork = slots.iter().find(|s| s.kind == 8 && s.index == split);
                        let rack = slots.iter().find(|s| s.kind == 1 && s.index == index);
                        if let (Some(fork), Some(rack)) = (fork, rack) {
                            let item = crate::DragItem {
                                kind: 1,
                                index,
                                ..Default::default()
                            };
                            let x = fork.x + fork.w + 0.4 + rack.w / 2.0;
                            ui.invoke_chain_drop(item, x, row, true);
                        }
                    }
                }
                // the cabinet two effects further on, the amp one
                "seat" => {
                    for (kind, times) in [(3, 2), (2, 1)] {
                        let item = crate::DragItem {
                            kind,
                            ..Default::default()
                        };
                        for _ in 0..times {
                            ui.invoke_slot_action("later".into(), item.clone());
                        }
                    }
                }
                "copy" => {
                    let slot = ui.get_chain_slots().iter().find(|s| s.katana);
                    if let Some(s) = slot {
                        let item = crate::DragItem {
                            kind: s.kind,
                            index: s.index,
                            section: s.section,
                            model: 0,
                        };
                        ui.invoke_slot_action("copy".into(), item);
                    }
                }
                _ => (0..4).for_each(|k| ui.invoke_rack_action("add".into(), 0, [1, 4, 0, 5][k])),
            }
        }
    }
    // HAZE_STAGE=kind[,index]: gear on the PC mode stage (ChainSlot.kind)
    if let Ok(v) = std::env::var("HAZE_STAGE") {
        let mut n = v.split(',').filter_map(|x| x.parse().ok());
        let kind = n.next().unwrap_or(0);
        // without an index the first piece of that kind: the place of the amp depends on the preset
        let first = ui.get_chain_slots().iter().find(|s| s.kind == kind);
        let index = n.next().or(first.map(|s| s.index)).unwrap_or(0);
        ui.invoke_slot_clicked(kind, index, 0);
    }
    // HAZE_FAKE_TUNER=1: tuner page with a reading (A string 3.4 cents flat, low E tuned)
    if std::env::var_os("HAZE_FAKE_TUNER").is_some() {
        ui.set_audio_running(true);
        ui.set_tuner_active(true);
        ui.set_tuner_note("A".into());
        ui.set_tuner_octave(2);
        ui.set_tuner_needle(-3.4);
        ui.set_tuner_hz(109.78);
        ui.set_tuner_target("A2".into());
        ui.set_tuner_target_hz(110.0);
        ui.set_tuner_strobe(0.3);
        let v: Vec<crate::TunerString> = ["E", "A", "D", "G", "B", "E"]
            .iter()
            .enumerate()
            .map(|(i, n)| crate::TunerString {
                note: (*n).into(),
                active: i == 1,
                tuned: i == 0,
            })
            .collect();
        ui.set_tuner_strings(slint::ModelRc::new(slint::VecModel::from(v)));
    }
    // HAZE_FAKE_NECK=1 (with HAZE_PAGE=7): A minor pentatonic, A2 ringing 3 cents flat
    if std::env::var_os("HAZE_FAKE_NECK").is_some() {
        ui.set_audio_running(true);
        ui.invoke_neck_key_picked(9);
        ui.set_tuner_active(true);
        ui.set_tuner_note("A".into());
        ui.set_tuner_octave(2);
        ui.set_tuner_cents(-3.4);
        crate::app::fake_neck_note(45);
    }
    // HAZE_FAKE_PRACTICE=1: drums running on the user groove, a loop playing, meters lit
    if std::env::var_os("HAZE_FAKE_PRACTICE").is_some() {
        use slint::Model;
        ui.set_audio_running(true);
        ui.invoke_user_slot_picked(0);
        ui.set_drum_on(true);
        ui.set_drum_step(6);
        ui.set_loop_state(2);
        ui.set_loop_progress(0.42);
        ui.set_loop_time("8.0 s".into());
        let bus = ui.get_mix_bus();
        for (i, p) in [0.82f32, 0.66, 0.74].into_iter().enumerate() {
            if let Some(mut r) = bus.row_data(i) {
                r.peak = p;
                bus.set_row_data(i, r);
            }
        }
    }
    // HAZE_FAKE_STUDIO=1 (with HAZE_PAGE=8): a second track recording over a first take
    if std::env::var_os("HAZE_FAKE_STUDIO").is_some() {
        use slint::Model;
        let rec = ui.global::<crate::Rec>();
        rec.set_ready(true);
        rec.set_status("".into());
        rec.set_transport(2);
        rec.set_time("0:21.4".into());
        rec.set_playhead(0.46);
        let rows = rec.get_tracks();
        for (i, (fill, peak, length)) in [(0.82, 0.0, "0:38.1"), (0.46, 0.7, "0:21.4")]
            .into_iter()
            .enumerate()
        {
            if let Some(mut r) = rows.row_data(i) {
                (r.fill, r.peak, r.length) = (fill, peak, length.into());
                r.arm = i == 1;
                rows.set_row_data(i, r);
            }
        }
    }
    // HAZE_PRACTICE_TAB=n: Practice page tab (0 Jam, 1 Drums, 2 Mixer, 3 Sound)
    if let Some(t) = std::env::var("HAZE_PRACTICE_TAB")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        ui.invoke_practice_tab_picked(t);
    }
    if std::env::var_os("HAZE_PICKER").is_some() {
        ui.set_show_picker(true);
    }
    // HAZE_LIVE=n: stage view, n songs stepped in (0 = nothing selected yet)
    if let Some(n) = std::env::var("HAZE_LIVE")
        .ok()
        .and_then(|v| v.parse::<i32>().ok())
    {
        ui.set_live_open(true);
        for _ in 0..n {
            ui.invoke_tone_step(1);
        }
    }
    // HAZE_SCALE=125: interface size (same event the settings dispatch)
    if let Some(z) = std::env::var("HAZE_SCALE")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
    {
        ui.window()
            .dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged {
                scale_factor: z / 100.0,
            });
    }
    // HAZE_IR_LIB=1: IR library window, =2: its Amps tab
    if let Ok(v) = std::env::var("HAZE_IR_LIB") {
        ui.set_ir_lib_tab(if v == "2" { 1 } else { 0 });
        ui.invoke_ir_library();
    }
    if std::env::var_os("HAZE_T3K_KEY").is_some() {
        ui.invoke_t3k_key_request();
    }
    if std::env::var_os("HAZE_KEYS").is_some() {
        ui.set_show_keys(true);
    }
    // HAZE_ADD=i: "add to setlist" dialog for visible tone #i
    if let Some(i) = std::env::var("HAZE_ADD").ok().and_then(|v| v.parse().ok()) {
        ui.set_add_tone(i);
    }
    ui.show().unwrap();
    if let Some((x, y)) = hover {
        // first frame so the item tree has geometry, then move the pointer over it
        slint::platform::update_timers_and_animations();
        window.draw_if_needed(|_| {});
        window.dispatch_event(slint::platform::WindowEvent::PointerMoved {
            position: slint::LogicalPosition::new(x, y),
        });
    }
    // HAZE_CLICK=x,y: one left click (logical px) after the first frame, e.g. to open a menu
    if let Some((x, y)) = std::env::var("HAZE_CLICK").ok().and_then(|v| {
        let (x, y) = v.split_once(',')?;
        Some((x.parse::<f32>().ok()?, y.parse::<f32>().ok()?))
    }) {
        use slint::platform::{PointerEventButton, WindowEvent};
        slint::platform::update_timers_and_animations();
        window.draw_if_needed(|_| {});
        let position = slint::LogicalPosition::new(x, y);
        window.dispatch_event(WindowEvent::PointerMoved { position });
        window.dispatch_event(WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        });
    }
    // HAZE_DRAG=x1,y1,x2,y2: press, move in steps and hold there; with ",drop" let go.
    // HAZE_MENU=x,y: a right click
    let numbers = |key: &str| -> Vec<f32> {
        let v = std::env::var(key).unwrap_or_default();
        v.split(',').filter_map(|x| x.trim().parse().ok()).collect()
    };
    let drag = numbers("HAZE_DRAG");
    let menu = numbers("HAZE_MENU");
    if drag.len() == 4 || menu.len() == 2 {
        use slint::platform::{PointerEventButton, WindowEvent};
        let at = slint::LogicalPosition::new;
        slint::platform::update_timers_and_animations();
        window.draw_if_needed(|_| {});
        if let [x, y] = menu[..] {
            let (position, button) = (at(x, y), PointerEventButton::Right);
            window.dispatch_event(WindowEvent::PointerMoved { position });
            window.dispatch_event(WindowEvent::PointerPressed { position, button });
            window.dispatch_event(WindowEvent::PointerReleased { position, button });
        }
        if let [x1, y1, x2, y2] = drag[..] {
            let button = PointerEventButton::Left;
            let position = at(x1, y1);
            window.dispatch_event(WindowEvent::PointerMoved { position });
            window.dispatch_event(WindowEvent::PointerPressed { position, button });
            for i in 1..=8 {
                let t = i as f32 / 8.0;
                let position = at(x1 + (x2 - x1) * t, y1 + (y2 - y1) * t);
                window.dispatch_event(WindowEvent::PointerMoved { position });
            }
            if std::env::var("HAZE_DRAG").is_ok_and(|v| v.ends_with("drop")) {
                let position = at(x2, y2);
                window.dispatch_event(WindowEvent::PointerReleased { position, button });
            }
        }
    }
    let mut buf = vec![PremultipliedRgbaColor::default(); (w * h) as usize];
    for _ in 0..4 {
        std::thread::sleep(std::time::Duration::from_millis(80)); // let the drawer animation settle
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf, w as usize);
        });
    }
    let rgba: Vec<u8> = buf
        .iter()
        .flat_map(|p| [p.red, p.green, p.blue, 255])
        .collect();
    std::fs::write(out, png(w, h, &rgba)).expect("write png");
    let lit = rgba
        .chunks(4)
        .filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 60)
        .count();
    println!("{out}: {w}x{h}, non-background pixels: {lit}");
}

/// Minimal PNG encoder (stored deflate blocks) — avoids an image crate dependency.
pub(crate) fn png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    fn crc(data: &[u8]) -> u32 {
        let mut c = 0xffff_ffffu32;
        for &b in data {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xedb8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
        }
        !c
    }
    fn chunk(out: &mut Vec<u8>, ty: &[u8], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut c = ty.to_vec();
        c.extend_from_slice(data);
        out.extend_from_slice(&c);
        out.extend_from_slice(&crc(&c).to_be_bytes());
    }
    let mut raw = Vec::with_capacity(rgba.len() + h as usize);
    for row in rgba.chunks(w as usize * 4) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (i, b) in blocks.iter().enumerate() {
        z.push((i == blocks.len() - 1) as u8);
        z.extend_from_slice(&(b.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(b.len() as u16)).to_le_bytes());
        z.extend_from_slice(b);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut ihdr = vec![];
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}
