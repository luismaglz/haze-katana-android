//! The CLAP side: entry point, extensions and events.

use crate::engine::{Control, Core, Dsp, CHUNK};
use crate::params::{Def, Kind, BYPASS_ID, PRESET_ID, TABLE};
use clack_extensions::audio_ports::{
    AudioPortFlags, AudioPortInfo, AudioPortInfoWriter, AudioPortType, PluginAudioPorts,
    PluginAudioPortsImpl,
};
use clack_extensions::latency::{HostLatency, PluginLatency, PluginLatencyImpl};
use clack_extensions::params::{
    HostParams, ParamDisplayWriter, ParamInfo, ParamInfoFlags, ParamInfoWriter, ParamRescanFlags,
    PluginAudioProcessorParams, PluginMainThreadParams, PluginParams,
};
use clack_extensions::state::{HostState, PluginState, PluginStateImpl};
use clack_plugin::events::event_types::TransportFlags;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::plugin::features::{AUDIO_EFFECT, DISTORTION, STEREO};
use clack_plugin::prelude::*;
use clack_plugin::stream::{InputStream, OutputStream};
use std::cell::RefCell;
use std::ffi::CStr;
use std::io::{Read, Write};
use std::sync::atomic::Ordering;

pub const PLUGIN_ID: &str = "io.github.haze.engine";

pub struct Haze;
impl Plugin for Haze {
    type AudioProcessor<'a> = Processor<'a>;
    type Shared<'a> = Shared<'a>;
    type MainThread<'a> = Main<'a>;

    fn declare_extensions(builder: &mut PluginExtensions<Self>, _: Option<&Shared<'_>>) {
        builder
            .register::<PluginAudioPorts>()
            .register::<PluginParams>()
            .register::<PluginState>()
            .register::<PluginLatency>();
    }
}

impl DefaultPluginFactory for Haze {
    fn get_descriptor() -> PluginDescriptor {
        PluginDescriptor::new(PLUGIN_ID, "Haze")
            .with_vendor("Haze")
            .with_version(env!("CARGO_PKG_VERSION"))
            .with_description("Guitar amp and effects")
            .with_features([AUDIO_EFFECT, STEREO, DISTORTION])
    }

    fn new_shared(host: HostSharedHandle<'_>) -> Result<Shared<'_>, PluginError> {
        Ok(Shared {
            host,
            core: Core::new(),
        })
    }

    fn new_main_thread<'a>(
        host: HostMainThreadHandle<'a>,
        shared: &'a Shared<'a>,
    ) -> Result<Main<'a>, PluginError> {
        Ok(Main {
            host: RefCell::new(host),
            shared,
            control: RefCell::new(Control::new(&shared.core)),
        })
    }
}

clack_plugin::clack_export_entry!(SinglePluginEntry<Haze>);

pub struct Shared<'a> {
    host: HostSharedHandle<'a>,
    core: Core,
}

impl<'a> PluginShared<'a> for Shared<'a> {}

pub struct Main<'a> {
    host: RefCell<HostMainThreadHandle<'a>>,
    shared: &'a Shared<'a>,
    control: RefCell<Control>,
}

impl Main<'_> {
    /// What a preset change asks of the host. `restart`: the latency moved.
    fn changed(&self, picked: Option<bool>) {
        let Some(restart) = picked else {
            return;
        };
        if restart {
            self.shared.host.request_restart();
        }
        let host = self.host.borrow_mut();
        if let Some(p) = host.get_extension::<HostParams>() {
            p.rescan(&host, ParamRescanFlags::VALUES);
        }
        if let Some(s) = host.get_extension::<HostState>() {
            s.mark_dirty(&host);
        }
    }

    fn pick(&self, index: u32) {
        let picked = self.control.borrow_mut().pick(&self.shared.core, index);
        self.changed(picked);
    }
}

impl<'a> PluginMainThread<'a, Shared<'a>> for Main<'a> {
    fn on_main_thread(&self) {
        let picked = self.control.borrow_mut().service(&self.shared.core);
        self.changed(picked);
    }
}

impl PluginAudioPortsImpl for Main<'_> {
    fn count(&self, _is_input: bool) -> u32 {
        1
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut AudioPortInfoWriter) {
        if index == 0 {
            writer.set(&AudioPortInfo {
                id: ClapId::new(u32::from(!is_input)),
                name: if is_input { b"Guitar" } else { b"Out" },
                channel_count: 2,
                flags: AudioPortFlags::IS_MAIN,
                port_type: Some(AudioPortType::STEREO),
                in_place_pair: None,
            });
        }
    }
}

impl PluginLatencyImpl for Main<'_> {
    fn get(&self) -> u32 {
        self.control.borrow().latency
    }
}

impl PluginMainThreadParams for Main<'_> {
    fn count(&self) -> u32 {
        self.shared.core.count()
    }

    fn get_info(&self, index: u32, info: &mut ParamInfoWriter) {
        if let Some(d) = TABLE.get(index as usize) {
            let mut flags = ParamInfoFlags::IS_AUTOMATABLE;
            if d.stepped() {
                flags |= ParamInfoFlags::IS_STEPPED;
            }
            if matches!(d.kind, Kind::Steps(_)) {
                flags |= ParamInfoFlags::IS_ENUM;
            }
            info.set(&ParamInfo {
                id: ClapId::new(index),
                flags,
                cookie: Default::default(),
                name: d.name.as_bytes(),
                module: d.module.as_bytes(),
                min_value: d.min as f64,
                max_value: d.max as f64,
                default_value: Core::default_of(d),
            });
            return;
        }
        let id = self.shared.core.id_at(index);
        if id == Some(BYPASS_ID) {
            info.set(&ParamInfo {
                id: ClapId::new(BYPASS_ID),
                flags: ParamInfoFlags::IS_STEPPED
                    | ParamInfoFlags::IS_BYPASS
                    | ParamInfoFlags::IS_AUTOMATABLE,
                cookie: Default::default(),
                name: b"Bypass",
                module: b"",
                min_value: 0.0,
                max_value: 1.0,
                default_value: 0.0,
            });
        } else if id == Some(PRESET_ID) {
            info.set(&ParamInfo {
                id: ClapId::new(PRESET_ID),
                flags: ParamInfoFlags::IS_STEPPED | ParamInfoFlags::IS_ENUM,
                cookie: Default::default(),
                name: b"Library preset",
                module: b"Preset",
                min_value: 0.0,
                max_value: self.shared.core.tones.len() as f64,
                default_value: 0.0,
            });
        }
    }

    fn get_value(&self, id: ClapId) -> Option<f64> {
        self.shared.core.get(id.get())
    }

    fn value_to_text(
        &self,
        id: ClapId,
        value: f64,
        writer: &mut ParamDisplayWriter,
    ) -> std::fmt::Result {
        use std::fmt::Write;
        if id.get() == PRESET_ID {
            return writer.write_str(self.shared.core.preset_name(value));
        }
        if id.get() == BYPASS_ID {
            return writer.write_str(if value >= 0.5 { "On" } else { "Off" });
        }
        TABLE
            .get(id.get() as usize)
            .ok_or(std::fmt::Error)?
            .text(value, writer)
    }

    fn text_to_value(&self, id: ClapId, text: &CStr) -> Option<f64> {
        let text = text.to_str().ok()?;
        if id.get() == PRESET_ID {
            return self.shared.core.preset_named(text);
        }
        if id.get() == BYPASS_ID {
            return crate::params::switch_value(text);
        }
        TABLE
            .get(id.get() as usize)
            .and_then(|d: &Def| d.parse(text))
    }

    fn flush(&self, input: &InputEvents, _output: &mut OutputEvents) {
        for event in input {
            if let Some(CoreEventSpace::ParamValue(e)) = event.as_core_event() {
                match e.param_id().map(|i| i.get()) {
                    Some(PRESET_ID) => self.pick(self.shared.core.preset_index(e.value())),
                    Some(id) => self.shared.core.set(id, e.value()),
                    None => {}
                }
            }
        }
    }
}

impl PluginStateImpl for Main<'_> {
    fn save(&self, output: &mut OutputStream) -> Result<(), PluginError> {
        let bytes = self.control.borrow_mut().save(&self.shared.core)?;
        output.write_all(&bytes)?;
        Ok(())
    }

    fn load(&self, input: &mut InputStream) -> Result<(), PluginError> {
        let mut bytes = Vec::new();
        input.take(4 << 20).read_to_end(&mut bytes)?;
        let restart = self
            .control
            .borrow_mut()
            .restore(&self.shared.core, &bytes)
            .map_err(PluginError::Message)?;
        if restart {
            self.shared.host.request_restart();
        }
        let host = self.host.borrow_mut();
        if let Some(p) = host.get_extension::<HostParams>() {
            p.rescan(&host, ParamRescanFlags::VALUES);
        }
        Ok(())
    }
}

pub struct Processor<'a> {
    shared: &'a Shared<'a>,
    dsp: Dsp,
}

impl<'a> PluginAudioProcessor<'a, Shared<'a>, Main<'a>> for Processor<'a> {
    fn activate(
        _host: HostAudioProcessorHandle<'a>,
        main: &Main<'a>,
        shared: &'a Shared<'a>,
        config: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        let (dsp, latency, was) = {
            let mut c = main.control.borrow_mut();
            let was = c.latency;
            let dsp = c
                .activate(&shared.core, config.sample_rate)
                .map_err(PluginError::Message)?;
            (dsp, c.latency, was)
        };
        if latency != was {
            let host = main.host.borrow_mut();
            if let Some(l) = host.get_extension::<HostLatency>() {
                l.changed(&host);
            }
        }
        Ok(Processor { shared, dsp })
    }

    fn process(
        &mut self,
        process: Process,
        mut audio: Audio,
        events: Events,
    ) -> Result<ProcessStatus, PluginError> {
        // tempo-synced effects follow the host
        if let Some(t) = process.transport {
            if t.flags.contains(TransportFlags::HAS_TEMPO) {
                self.shared.core.tempo(t.tempo);
            }
        }
        let frames = audio.frames_count() as usize;
        let mut done = 0;
        for batch in events.input.batch() {
            for event in batch.events() {
                self.event(event);
            }
            let end = batch
                .next_batch_first_sample()
                .map_or(frames, |e| e.min(frames));
            while done < end {
                let n = (end - done).min(CHUNK);
                self.render(&mut audio, done, n);
                done += n;
            }
        }
        // a block without events has no batch
        while done < frames {
            let n = (frames - done).min(CHUNK);
            self.render(&mut audio, done, n);
            done += n;
        }
        Ok(ProcessStatus::Continue)
    }

    fn deactivate(self, main: &Main<'a>) {
        main.control.borrow_mut().deactivate();
    }
}

impl Processor<'_> {
    fn event(&mut self, event: &UnknownEvent) {
        let Some(CoreEventSpace::ParamValue(e)) = event.as_core_event() else {
            return;
        };
        let core = &self.shared.core;
        match e.param_id().map(|i| i.get()) {
            Some(PRESET_ID) => {
                core.wanted
                    .store(core.preset_index(e.value()), Ordering::Relaxed);
                self.shared.host.request_callback();
            }
            Some(id) => core.set(id, e.value()),
            None => {}
        }
    }

    /// Frames `at..at + n` of the host's buffers, `n <= CHUNK`.
    fn render(&mut self, audio: &mut Audio, at: usize, n: usize) {
        let mut count = 0;
        if let Some(port) = audio.input_port(0) {
            if let Ok(Some(channels)) = port.channels().map(|c| c.into_f32()) {
                count = channels.channel_count().min(2) as usize;
                for c in 0..count {
                    let to = self.dsp.input(c, n);
                    match channels.channel(c as u32).and_then(|x| x.get(at..at + n)) {
                        Some(x) => to.copy_from_slice(x),
                        None => to.fill(0.0),
                    }
                }
            }
        }
        let bypass = self.shared.core.bypass.load(Ordering::Relaxed);
        let (left, right) = self.dsp.run(n, count, bypass);
        let Some(mut port) = audio.output_port(0) else {
            return;
        };
        let Ok(channels) = port.channels() else {
            return;
        };
        let Some(mut channels) = channels.into_f32() else {
            return;
        };
        for (c, out) in channels.iter_mut().enumerate() {
            let src: &[f32] = if c == 0 { left } else { right };
            if let Some(out) = out.get_mut(at..at + n) {
                out.copy_from_slice(src);
            }
        }
    }
}

impl PluginAudioProcessorParams for Processor<'_> {
    fn flush(&mut self, input: &InputEvents, _output: &mut OutputEvents) {
        for event in input {
            self.event(event);
        }
    }
}
