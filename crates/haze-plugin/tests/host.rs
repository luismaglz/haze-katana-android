//! A small CLAP host against the plugin: in process (to count allocations on the audio
//! thread) and against the built library file.

use clack_extensions::audio_ports::{AudioPortInfoBuffer, PluginAudioPorts};
use clack_extensions::latency::PluginLatency;
use clack_extensions::params::{ParamInfoBuffer, ParamInfoFlags, PluginParams};
use clack_extensions::state::PluginState;
use clack_host::events::event_types::ParamValueEvent;
use clack_host::prelude::*;
use clack_plugin::entry::SinglePluginEntry;
use haze_plugin::params::{BYPASS_ID, PRESET_ID, TABLE};
use haze_plugin::{Haze, PLUGIN_ID};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};

mod common;
use common::{library, peak, plugin_file, HEAP_CALLS, WATCH};

#[derive(Default)]
struct HostShared {
    callback: AtomicBool,
}
impl<'a> SharedHandler<'a> for HostShared {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {
        self.callback.store(true, Ordering::SeqCst);
    }
}
struct Host;
impl HostHandlers for Host {
    type Shared<'a> = HostShared;
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

fn entry() -> PluginEntry {
    PluginEntry::load_from_clack::<SinglePluginEntry<Haze>>(c"/haze.clap").unwrap()
}

fn instance(entry: &PluginEntry) -> PluginInstance<Host> {
    library();
    let info = HostInfo::new("test", "test", "https://example.com", "1").unwrap();
    let id = std::ffi::CString::new(PLUGIN_ID).unwrap();
    PluginInstance::new(|_| HostShared::default(), |_| (), entry, &id, &info).unwrap()
}

fn value(p: &mut PluginInstance<Host>, id: u32) -> f64 {
    let handle = p.plugin_handle();
    let params: PluginParams = handle.get_extension().unwrap();
    params.get_value(&handle, ClapId::new(id)).unwrap()
}

fn id_of(name: &str) -> u32 {
    TABLE.iter().position(|d| d.name == name).unwrap() as u32
}

fn save(p: &mut PluginInstance<Host>) -> Vec<u8> {
    let handle = p.plugin_handle();
    let state: PluginState = handle.get_extension().unwrap();
    let mut out = Vec::new();
    state.save(&handle, &mut out).unwrap();
    out
}

fn load(p: &mut PluginInstance<Host>, bytes: &[u8]) -> bool {
    let handle = p.plugin_handle();
    let state: PluginState = handle.get_extension().unwrap();
    state
        .load(&handle, &mut std::io::Cursor::new(bytes))
        .is_ok()
}

fn event(id: u32, v: f64, time: u32) -> ParamValueEvent {
    ParamValueEvent::new(time, ClapId::new(id), Pckn::match_all(), v)
}

/// The input of `run`: a string plucked four times a second.
fn pluck(n: usize, fs: f64) -> f32 {
    let t = n as f64 / fs;
    (0.3 * (-(t % 0.25) * 8.0).exp() * (t * 196.0 * std::f64::consts::TAU).sin()) as f32
}

/// Run `blocks` blocks of a plucked-string-like signal; returns the left output. Panics if the
/// audio thread touches the heap or the output is not finite stereo.
fn run(
    p: &mut PluginInstance<Host>,
    fs: f64,
    block: usize,
    blocks: usize,
    events: &[ParamValueEvent],
) -> Vec<f32> {
    let config = PluginAudioConfiguration {
        sample_rate: fs,
        min_frames_count: 1,
        max_frames_count: block as u32,
    };
    let stopped = p.activate(|_, _| (), config).unwrap();
    let mut out_all = Vec::new();
    let stopped = std::thread::scope(|s| {
        s.spawn(|| {
            let mut audio = stopped.start_processing().unwrap();
            let mut inputs = [vec![0f32; block], vec![0f32; block]];
            let mut outputs = [vec![0f32; block], vec![0f32; block]];
            let mut in_ports = AudioPorts::with_capacity(2, 1);
            let mut out_ports = AudioPorts::with_capacity(2, 1);
            let mut events_out = EventBuffer::with_capacity(16);
            let mut n = 0usize;
            for i in 0..blocks {
                for k in 0..block {
                    let x = pluck(n, fs);
                    inputs[0][k] = x;
                    inputs[1][k] = x;
                    n += 1;
                }
                let input = in_ports.with_input_buffers([AudioPortBuffer {
                    latency: 0,
                    channels: AudioPortBufferType::f32_input_only(
                        inputs.iter_mut().map(InputChannel::variable),
                    ),
                }]);
                let mut output = out_ports.with_output_buffers([AudioPortBuffer {
                    latency: 0,
                    channels: AudioPortBufferType::f32_output_only(
                        outputs.iter_mut().map(|b| b.as_mut_slice()),
                    ),
                }]);
                let ev: &[ParamValueEvent] = if i == 0 { events } else { &[] };
                let ev = InputEvents::from_buffer(&ev);
                let mut ev_out = OutputEvents::from_buffer(&mut events_out);
                WATCH.with(|w| w.set(true));
                let r = audio.process(&input, &mut output, &ev, &mut ev_out, None, None);
                WATCH.with(|w| w.set(false));
                r.unwrap();
                assert!(outputs.iter().flatten().all(|x| x.is_finite()));
                out_all.extend_from_slice(&outputs[0]);
            }
            assert_eq!(HEAP_CALLS.with(Cell::get), 0, "heap use in process()");
            audio.stop_processing()
        })
        .join()
        .unwrap()
    });
    p.deactivate(stopped);
    out_all
}

#[test]
fn describes_itself() {
    let entry = entry();
    let mut p = instance(&entry);
    let handle = p.plugin_handle();
    let ports: PluginAudioPorts = handle.get_extension().unwrap();
    let mut buf = AudioPortInfoBuffer::new();
    for input in [true, false] {
        assert_eq!(ports.count(&handle, input), 1);
        assert_eq!(
            ports
                .get(&handle, 0, input, &mut buf)
                .unwrap()
                .channel_count,
            2
        );
    }
    let params: PluginParams = handle.get_extension().unwrap();
    // and the preset and the bypass
    assert_eq!(params.count(&handle), TABLE.len() as u32 + 2);
    let mut buf = ParamInfoBuffer::new();
    for i in 0..params.count(&handle) {
        let info = params.get_info(&handle, i, &mut buf).unwrap();
        assert!(info.min_value <= info.default_value && info.default_value <= info.max_value);
    }
    let mut text = [0u8; 64];
    let shown = params
        .value_to_text(&handle, ClapId::new(PRESET_ID), 1.0, &mut text)
        .unwrap();
    assert_eq!(shown, b"Plugin Test");
    let latency: PluginLatency = handle.get_extension().unwrap();
    assert_eq!(
        latency.get(&handle) as usize,
        haze_dsp::conv::B + haze_dsp::blocks::limiter_latency(48_000.0)
    );
}

#[test]
fn plays_at_any_rate_and_block_size_without_heap_use() {
    let entry = entry();
    for fs in [22_050.0, 44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        for block in [1, 17, 64, 1024, 5000] {
            let mut p = instance(&entry);
            // a second: the gate holds shut for the first quarter while the engine starts
            let blocks = fs as usize / block + 1;
            let gain = id_of("Gain");
            let events = [
                event(gain, 0.8, 0),
                event(id_of("Reverb on"), 1.0, (block / 2) as u32),
            ];
            let out = run(&mut p, fs, block, blocks, &events);
            let top = peak(&out);
            assert!(top > 0.001 && top < 1.5, "{fs} / {block}: peak {top}");
            assert_eq!(value(&mut p, gain), 0.8f32 as f64);
        }
    }
}

#[test]
fn the_hosts_bypass_is_the_delayed_input() {
    let entry = entry();
    let mut p = instance(&entry);
    let mut buf = ParamInfoBuffer::new();
    let late = {
        let handle = p.plugin_handle();
        let params: PluginParams = handle.get_extension().unwrap();
        let flagged = (0..params.count(&handle))
            .filter(|i| {
                let info = params.get_info(&handle, *i, &mut buf).unwrap();
                let bypass = info.flags.contains(ParamInfoFlags::IS_BYPASS);
                assert_eq!(bypass, info.id == ClapId::new(BYPASS_ID));
                bypass
            })
            .count();
        assert_eq!(flagged, 1);
        let latency: PluginLatency = handle.get_extension().unwrap();
        latency.get(&handle) as usize
    };
    let fs = 48_000.0;
    let out = run(&mut p, fs, 256, 40, &[event(BYPASS_ID, 1.0, 0)]);
    assert_eq!(value(&mut p, BYPASS_ID), 1.0);
    // past the 10 ms fade
    for (n, y) in out.iter().enumerate().skip(1024) {
        assert_eq!(*y, pluck(n - late, fs), "sample {n}");
    }
    let mut q = instance(&entry);
    assert!(load(&mut q, &save(&mut p)));
    assert_eq!(value(&mut q, BYPASS_ID), 1.0);
}

#[test]
fn library_preset_and_state_round_trip() {
    let entry = entry();
    let mut p = instance(&entry);
    // picked from the audio thread: loads on the main thread's callback
    run(&mut p, 48_000.0, 256, 4, &[event(PRESET_ID, 1.0, 10)]);
    assert!(p.access_shared_handler(|h| h.callback.load(Ordering::SeqCst)));
    p.call_on_main_thread_callback();
    assert_eq!(value(&mut p, PRESET_ID), 1.0);
    let from_preset = run(&mut p, 48_000.0, 256, 400, &[]);
    assert!(peak(&from_preset) > 0.001);

    let gain = id_of("Gain");
    run(&mut p, 48_000.0, 256, 1, &[event(gain, 0.9, 0)]);
    let saved = save(&mut p);
    let json: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(json["preset"]["name"], "Plugin Test");
    assert_eq!(json["preset"]["studio"]["version"], 2);

    let mut q = instance(&entry);
    assert!(load(&mut q, &saved));
    for (i, d) in TABLE.iter().enumerate() {
        assert_eq!(
            value(&mut q, i as u32),
            value(&mut p, i as u32),
            "{}",
            d.name
        );
    }
    assert_eq!(value(&mut q, PRESET_ID), 1.0);
    // the same preset again from automation keeps the user's gain
    run(&mut q, 48_000.0, 256, 1, &[event(PRESET_ID, 1.0, 0)]);
    q.call_on_main_thread_callback();
    assert_eq!(value(&mut q, gain), 0.9f32 as f64);
    assert_eq!(save(&mut q), saved);

    // a tone file of the library is accepted as state
    let mut r = instance(&entry);
    assert!(load(&mut r, &library().tone));
    let out = run(&mut r, 48_000.0, 256, 400, &[]);
    assert_eq!(out, from_preset, "tone file and preset parameter differ");
    // and its rack delay is heard
    let mut bare: serde_json::Value = serde_json::from_slice(&library().tone).unwrap();
    bare.as_object_mut().unwrap().remove("studio");
    let mut s = instance(&entry);
    assert!(load(&mut s, &serde_json::to_vec(&bare).unwrap()));
    assert!(run(&mut s, 48_000.0, 256, 400, &[]) != out);

    assert!(!load(&mut r, b"not a state"));
    assert!(!load(&mut r, br#"{"haze_plugin":2,"params":{}}"#));
    assert!(load(
        &mut r,
        br#"{"haze_plugin":1,"params":{"AmpGain":7.0}}"#
    ));
    assert_eq!(value(&mut r, gain), 1.0);
}

/// The library file the DAW loads: `HAZE_PLUGIN` or the one built next to this test.
#[test]
fn built_library_loads() {
    library();
    let path = plugin_file();
    // SAFETY: our own plugin
    let entry = unsafe { PluginEntry::load(&path) }.unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let mut p = instance(&entry);
    assert!(load(&mut p, &library().tone));
    let out = run(&mut p, 48_000.0, 128, 200, &[]);
    assert!(peak(&out) > 0.001);
}

/// `HAZE_PLUGIN=…/libhaze_plugin.so cargo test --release -p haze-plugin -- --ignored --nocapture`
#[test]
#[ignore = "measurement, prints CPU and memory"]
fn cost() {
    library();
    let rss = || {
        let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let l = s.lines().find(|l| l.starts_with("VmRSS"));
        l.and_then(|l| l.split_whitespace().nth(1)?.parse::<i64>().ok())
            .unwrap_or(0)
    };
    let path = plugin_file();
    let before = rss();
    // SAFETY: our own plugin
    let entry = unsafe { PluginEntry::load(&path) }.unwrap();
    let mut p = instance(&entry);
    assert!(load(&mut p, &library().tone));
    for (fs, block) in [(48_000.0, 64), (48_000.0, 512), (96_000.0, 128)] {
        let seconds = 20;
        let blocks = seconds * fs as usize / block;
        let start = std::time::Instant::now();
        run(&mut p, fs, block, blocks, &[]);
        let load = start.elapsed().as_secs_f64() / seconds as f64;
        println!("{fs} Hz / {block}: {:.2} % of one core", 100.0 * load);
    }
    let config = PluginAudioConfiguration {
        sample_rate: 48_000.0,
        min_frames_count: 1,
        max_frames_count: 512,
    };
    let stopped = p.activate(|_, _| (), config).unwrap();
    println!("RSS added by one active instance: {} KiB", rss() - before);
    p.deactivate(stopped);
}
