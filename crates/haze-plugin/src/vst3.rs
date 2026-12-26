//! The VST3 side of the same plugin: one object that is both component and edit controller.
//!
//! The host's main thread calls everything here but `process`, which touches only atomics, the
//! engine and the host's buffers. A preset picked by automation alone (no controller call) is
//! loaded at the next call the main thread makes: VST3 gives the processor no way to ask for one.

// the SDK's constants are `u32` on some platforms and `i32` on others
#![allow(clippy::unnecessary_cast)]

use crate::engine::{Control, Core, Dsp, CHUNK};
use crate::params::{switch_value, Def, Kind, BYPASS_ID, PRESET_ID, TABLE};
use std::cell::UnsafeCell;
use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use vst3::Steinberg::Vst::*;
use vst3::Steinberg::*;
use vst3::{uid, Class, ComPtr, ComRef, ComWrapper};

/// Class id, saved in DAW projects: never change.
pub const CID: TUID = uid(0x48617A65, 0x6E67696E, 0x9C1D4B7E, 0x2F5A8031);

const NAME: &str = "Haze";
const VENDOR: &str = "Haze";

fn text8(src: &str, dst: &mut [c_char]) {
    dst.fill(0);
    let room = dst.len() - 1;
    for (d, s) in dst.iter_mut().take(room).zip(src.bytes()) {
        *d = s as c_char;
    }
}

fn text16(src: &str, dst: &mut [TChar]) {
    dst.fill(0);
    let room = dst.len() - 1;
    for (d, s) in dst.iter_mut().take(room).zip(src.encode_utf16()) {
        *d = s as TChar;
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn param(id: u32) -> Option<&'static Def> {
    TABLE.get(id as usize)
}

/// Number of steps of a parameter, 0 when it is continuous.
fn steps(core: &Core, id: u32) -> i32 {
    if id == PRESET_ID {
        return core.tones.len() as i32;
    }
    if id == BYPASS_ID {
        return 1;
    }
    param(id).map_or(0, |d| {
        if d.stepped() {
            (d.max - d.min) as i32
        } else {
            0
        }
    })
}

fn range(core: &Core, id: u32) -> (f64, f64) {
    if id == PRESET_ID {
        return (0.0, core.tones.len() as f64);
    }
    param(id).map_or((0.0, 1.0), |d| (d.min as f64, d.max as f64))
}

fn plain(core: &Core, id: u32, normalized: f64) -> f64 {
    let (min, max) = range(core, id);
    let x = if normalized.is_finite() {
        normalized.clamp(0.0, 1.0)
    } else {
        0.0
    };
    match steps(core, id) {
        0 => min + x * (max - min),
        n => min + (x * (n + 1) as f64).floor().min(n as f64),
    }
}

fn normalized(core: &Core, id: u32, plain: f64) -> f64 {
    let (min, max) = range(core, id);
    if max <= min {
        return 0.0;
    }
    ((plain - min) / (max - min)).clamp(0.0, 1.0)
}

struct Plugin {
    core: Core,
    control: Mutex<Control>,
    /// only `process` and `setActive` touch it, and a host never runs the two at once
    dsp: UnsafeCell<Option<Dsp>>,
    handler: Mutex<Option<ComPtr<IComponentHandler>>>,
    sample_rate: AtomicU64,
    input: AtomicU64,
}

impl Plugin {
    fn new() -> Self {
        let core = Core::new();
        let control = Mutex::new(Control::new(&core));
        Plugin {
            core,
            control,
            dsp: UnsafeCell::new(None),
            handler: Mutex::default(),
            sample_rate: AtomicU64::new(48_000f64.to_bits()),
            input: AtomicU64::new(SpeakerArr::kStereo),
        }
    }

    fn restart(&self, flags: i32) {
        // unlocked before the call: the host may call straight back
        let handler = lock(&self.handler).clone();
        if let Some(h) = handler {
            unsafe { h.restartComponent(flags) };
        }
    }

    /// What a preset change asks of the host. `latency`: it moved.
    fn changed(&self, picked: Option<bool>) {
        let Some(latency) = picked else {
            return;
        };
        let mut flags = RestartFlags_::kParamValuesChanged as i32;
        if latency {
            flags |= RestartFlags_::kLatencyChanged as i32;
        }
        self.restart(flags);
    }

    fn service(&self) {
        let picked = lock(&self.control).service(&self.core);
        self.changed(picked);
    }

    /// The last point of every queue, at the start of the block.
    unsafe fn changes(&self, changes: *mut IParameterChanges) {
        let Some(changes) = ComRef::from_raw(changes) else {
            return;
        };
        for i in 0..changes.getParameterCount() {
            let Some(queue) = ComRef::from_raw(changes.getParameterData(i)) else {
                continue;
            };
            let id = queue.getParameterId();
            let (mut offset, mut value) = (0, 0.0);
            let last = queue.getPointCount() - 1;
            if last < 0 || queue.getPoint(last, &mut offset, &mut value) != kResultOk {
                continue;
            }
            let value = plain(&self.core, id, value);
            if id == PRESET_ID {
                let index = self.core.preset_index(value);
                self.core.wanted.store(index, Ordering::Relaxed);
            } else {
                self.core.set(id, value);
            }
        }
    }
}

impl Class for Plugin {
    type Interfaces = (
        IComponent,
        IAudioProcessor,
        IEditController,
        IProcessContextRequirements,
    );
}

impl IPluginBaseTrait for Plugin {
    unsafe fn initialize(&self, _context: *mut FUnknown) -> tresult {
        kResultOk
    }

    unsafe fn terminate(&self) -> tresult {
        *lock(&self.handler) = None;
        kResultOk
    }
}

impl IComponentTrait for Plugin {
    unsafe fn getControllerClassId(&self, _class_id: *mut TUID) -> tresult {
        // the component is the controller
        kNotImplemented
    }

    unsafe fn setIoMode(&self, _mode: IoMode) -> tresult {
        kResultOk
    }

    unsafe fn getBusCount(&self, media: MediaType, _dir: BusDirection) -> int32 {
        i32::from(media == MediaTypes_::kAudio as MediaType)
    }

    unsafe fn getBusInfo(
        &self,
        media: MediaType,
        dir: BusDirection,
        index: int32,
        bus: *mut BusInfo,
    ) -> tresult {
        if media != MediaTypes_::kAudio as MediaType || index != 0 || bus.is_null() {
            return kInvalidArgument;
        }
        let input = dir == BusDirections_::kInput as BusDirection;
        let bus = &mut *bus;
        bus.mediaType = media;
        bus.direction = dir;
        bus.channelCount = 2;
        if input && self.input.load(Ordering::Relaxed) == SpeakerArr::kMono {
            bus.channelCount = 1;
        }
        text16(if input { "Guitar" } else { "Out" }, &mut bus.name);
        bus.busType = BusTypes_::kMain as BusType;
        bus.flags = BusInfo_::BusFlags_::kDefaultActive as u32;
        kResultOk
    }

    unsafe fn getRoutingInfo(&self, _in: *mut RoutingInfo, _out: *mut RoutingInfo) -> tresult {
        kNotImplemented
    }

    unsafe fn activateBus(
        &self,
        _media: MediaType,
        _dir: BusDirection,
        _index: int32,
        _state: TBool,
    ) -> tresult {
        kResultOk
    }

    unsafe fn setActive(&self, state: TBool) -> tresult {
        if state == 0 {
            // SAFETY: the host does not process while it switches the plugin off
            *self.dsp.get() = None;
            lock(&self.control).deactivate();
            return kResultOk;
        }
        self.service();
        let fs = f64::from_bits(self.sample_rate.load(Ordering::Relaxed));
        let dsp = lock(&self.control).activate(&self.core, fs);
        match dsp {
            Ok(dsp) => {
                // SAFETY: nor while it switches it on
                *self.dsp.get() = Some(dsp);
                kResultOk
            }
            Err(e) => {
                eprintln!("haze: {e}");
                kResultFalse
            }
        }
    }

    unsafe fn setState(&self, state: *mut IBStream) -> tresult {
        let Some(stream) = ComRef::from_raw(state) else {
            return kInvalidArgument;
        };
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 4096];
        while bytes.len() < 4 << 20 {
            let mut n = 0;
            let r = stream.read(chunk.as_mut_ptr().cast(), chunk.len() as i32, &mut n);
            if r != kResultOk || n <= 0 {
                break;
            }
            bytes.extend_from_slice(&chunk[..(n as usize).min(chunk.len())]);
        }
        let restored = lock(&self.control).restore(&self.core, &bytes);
        match restored {
            Ok(latency) => {
                self.changed(Some(latency));
                kResultOk
            }
            Err(e) => {
                eprintln!("haze: {e}");
                kResultFalse
            }
        }
    }

    unsafe fn getState(&self, state: *mut IBStream) -> tresult {
        let Some(stream) = ComRef::from_raw(state) else {
            return kInvalidArgument;
        };
        self.service();
        let saved = lock(&self.control).save(&self.core);
        let Ok(mut bytes) = saved else {
            return kResultFalse;
        };
        let mut done = 0;
        while done < bytes.len() {
            let mut n = 0;
            let rest = &mut bytes[done..];
            let r = stream.write(rest.as_mut_ptr().cast(), rest.len() as i32, &mut n);
            if r != kResultOk || n <= 0 {
                return kResultFalse;
            }
            done += n as usize;
        }
        kResultOk
    }
}

impl IAudioProcessorTrait for Plugin {
    unsafe fn setBusArrangements(
        &self,
        inputs: *mut SpeakerArrangement,
        num_ins: int32,
        outputs: *mut SpeakerArrangement,
        num_outs: int32,
    ) -> tresult {
        if num_ins != 1 || num_outs != 1 || inputs.is_null() || outputs.is_null() {
            return kResultFalse;
        }
        // a guitar track may be mono
        if ![SpeakerArr::kMono, SpeakerArr::kStereo].contains(&*inputs)
            || *outputs != SpeakerArr::kStereo
        {
            return kResultFalse;
        }
        self.input.store(*inputs, Ordering::Relaxed);
        kResultTrue
    }

    unsafe fn getBusArrangement(
        &self,
        dir: BusDirection,
        index: int32,
        arr: *mut SpeakerArrangement,
    ) -> tresult {
        if index != 0 || arr.is_null() {
            return kInvalidArgument;
        }
        *arr = if dir == BusDirections_::kInput as BusDirection {
            self.input.load(Ordering::Relaxed)
        } else {
            SpeakerArr::kStereo
        };
        kResultOk
    }

    unsafe fn canProcessSampleSize(&self, size: int32) -> tresult {
        if size == SymbolicSampleSizes_::kSample32 as i32 {
            kResultOk
        } else {
            kResultFalse
        }
    }

    unsafe fn getLatencySamples(&self) -> uint32 {
        lock(&self.control).latency
    }

    unsafe fn setupProcessing(&self, setup: *mut ProcessSetup) -> tresult {
        if setup.is_null() || (*setup).symbolicSampleSize != SymbolicSampleSizes_::kSample32 as i32
        {
            return kResultFalse;
        }
        self.sample_rate
            .store((*setup).sampleRate.to_bits(), Ordering::Relaxed);
        kResultOk
    }

    unsafe fn setProcessing(&self, _state: TBool) -> tresult {
        kResultOk
    }

    unsafe fn process(&self, data: *mut ProcessData) -> tresult {
        if data.is_null() {
            return kInvalidArgument;
        }
        let data = &mut *data;
        // tempo-synced effects follow the host
        if let Some(c) = data.processContext.as_ref() {
            if c.state & ProcessContext_::StatesAndFlags_::kTempoValid as u32 != 0 {
                self.core.tempo(c.tempo);
            }
        }
        self.changes(data.inputParameterChanges);

        let frames = data.numSamples.max(0) as usize;
        if frames == 0 || data.numOutputs < 1 || data.outputs.is_null() {
            return kResultOk;
        }
        let out = &mut *data.outputs;
        let outs = out.__field0.channelBuffers32;
        if outs.is_null() {
            return kResultOk;
        }
        out.silenceFlags = 0;
        let (mut ins, mut channels) = (std::ptr::null_mut(), 0);
        if data.numInputs > 0 && !data.inputs.is_null() {
            let bus = &*data.inputs;
            ins = bus.__field0.channelBuffers32;
            channels = if ins.is_null() {
                0
            } else {
                bus.numChannels.clamp(0, 2) as usize
            };
        }
        // SAFETY: see `dsp`
        let dsp = (*self.dsp.get()).as_mut();
        let Some(dsp) = dsp else {
            for c in 0..out.numChannels.max(0) as usize {
                let p = *outs.add(c);
                if !p.is_null() {
                    p.write_bytes(0, frames);
                }
            }
            return kResultOk;
        };
        let bypass = self.core.bypass.load(Ordering::Relaxed);
        let mut at = 0;
        while at < frames {
            let n = (frames - at).min(CHUNK);
            // raw pointers: the host may hand the same buffers for input and output
            for c in 0..channels {
                let (p, to) = (*ins.add(c), dsp.input(c, n));
                if p.is_null() {
                    to.fill(0.0);
                } else {
                    std::ptr::copy_nonoverlapping(p.add(at), to.as_mut_ptr(), n);
                }
            }
            let (left, right) = dsp.run(n, channels, bypass);
            for c in 0..out.numChannels.max(0) as usize {
                let p = *outs.add(c);
                let src = if c == 0 { left } else { right };
                if !p.is_null() {
                    std::ptr::copy_nonoverlapping(src.as_ptr(), p.add(at), n);
                }
            }
            at += n;
        }
        kResultOk
    }

    unsafe fn getTailSamples(&self) -> uint32 {
        // delays and reverbs ring on: never cut the plugin off
        kInfiniteTail
    }
}

impl IProcessContextRequirementsTrait for Plugin {
    unsafe fn getProcessContextRequirements(&self) -> uint32 {
        IProcessContextRequirements_::Flags_::kNeedTempo as u32
    }
}

impl IEditControllerTrait for Plugin {
    unsafe fn setComponentState(&self, _state: *mut IBStream) -> tresult {
        // one object: `setState` of the component has already done it
        kResultOk
    }

    unsafe fn setState(&self, _state: *mut IBStream) -> tresult {
        kResultOk
    }

    unsafe fn getState(&self, _state: *mut IBStream) -> tresult {
        kResultOk
    }

    unsafe fn getParameterCount(&self) -> int32 {
        self.core.count() as i32
    }

    unsafe fn getParameterInfo(&self, index: int32, info: *mut ParameterInfo) -> tresult {
        let id = u32::try_from(index).ok().and_then(|i| self.core.id_at(i));
        let (Some(id), false) = (id, info.is_null()) else {
            return kInvalidArgument;
        };
        let def = param(id);
        let info = &mut *info;
        info.id = id;
        let own = if id == BYPASS_ID {
            "Bypass"
        } else {
            "Library preset"
        };
        let name = def.map_or(own, |d| d.name);
        text16(name, &mut info.title);
        text16(name, &mut info.shortTitle);
        // the unit is part of the value's text
        text16("", &mut info.units);
        info.stepCount = steps(&self.core, id);
        let default = def.map_or(0.0, Core::default_of);
        info.defaultNormalizedValue = normalized(&self.core, id, default);
        info.unitId = 0;
        info.flags = ParameterInfo_::ParameterFlags_::kCanAutomate as i32;
        if id == BYPASS_ID {
            info.flags |= ParameterInfo_::ParameterFlags_::kIsBypass as i32;
        } else if def.is_none_or(|d| matches!(d.kind, Kind::Steps(_))) {
            info.flags |= ParameterInfo_::ParameterFlags_::kIsList as i32;
        }
        kResultOk
    }

    unsafe fn getParamStringByValue(
        &self,
        id: ParamID,
        value: ParamValue,
        string: *mut String128,
    ) -> tresult {
        if string.is_null() {
            return kInvalidArgument;
        }
        let value = plain(&self.core, id, value);
        let mut out = String::new();
        if id == PRESET_ID {
            out.push_str(self.core.preset_name(value));
        } else if id == BYPASS_ID {
            out.push_str(if value >= 0.5 { "On" } else { "Off" });
        } else if param(id).is_none_or(|d| d.text(value, &mut out).is_err()) {
            return kInvalidArgument;
        }
        text16(&out, &mut *string);
        kResultOk
    }

    unsafe fn getParamValueByString(
        &self,
        id: ParamID,
        string: *mut TChar,
        value: *mut ParamValue,
    ) -> tresult {
        if string.is_null() || value.is_null() {
            return kInvalidArgument;
        }
        let mut len = 0;
        while len < 128 && *string.add(len) != 0 {
            len += 1;
        }
        let units = std::slice::from_raw_parts(string as *const u16, len);
        let Ok(text) = String::from_utf16(units) else {
            return kResultFalse;
        };
        let parsed = if id == PRESET_ID {
            self.core.preset_named(&text)
        } else if id == BYPASS_ID {
            switch_value(&text)
        } else {
            param(id).and_then(|d| d.parse(&text))
        };
        match parsed {
            Some(v) => {
                *value = normalized(&self.core, id, v);
                kResultOk
            }
            None => kResultFalse,
        }
    }

    unsafe fn normalizedParamToPlain(&self, id: ParamID, value: ParamValue) -> ParamValue {
        plain(&self.core, id, value)
    }

    unsafe fn plainParamToNormalized(&self, id: ParamID, value: ParamValue) -> ParamValue {
        normalized(&self.core, id, value)
    }

    unsafe fn getParamNormalized(&self, id: ParamID) -> ParamValue {
        normalized(&self.core, id, self.core.get(id).unwrap_or(0.0))
    }

    unsafe fn setParamNormalized(&self, id: ParamID, value: ParamValue) -> tresult {
        let value = plain(&self.core, id, value);
        if id == PRESET_ID {
            self.core
                .wanted
                .store(self.core.preset_index(value), Ordering::Relaxed);
        } else if param(id).is_some() || id == BYPASS_ID {
            self.core.set(id, value);
        } else {
            return kInvalidArgument;
        }
        self.service();
        kResultOk
    }

    unsafe fn setComponentHandler(&self, handler: *mut IComponentHandler) -> tresult {
        let handler = ComRef::from_raw(handler).map(|h| h.to_com_ptr());
        *lock(&self.handler) = handler;
        kResultOk
    }

    unsafe fn createView(&self, _name: FIDString) -> *mut IPlugView {
        // the host draws its own controls
        std::ptr::null_mut()
    }
}

struct Factory;

impl Class for Factory {
    type Interfaces = (IPluginFactory2,);
}

impl IPluginFactoryTrait for Factory {
    unsafe fn getFactoryInfo(&self, info: *mut PFactoryInfo) -> tresult {
        if info.is_null() {
            return kInvalidArgument;
        }
        let info = &mut *info;
        text8(VENDOR, &mut info.vendor);
        text8("", &mut info.url);
        text8("", &mut info.email);
        info.flags = PFactoryInfo_::FactoryFlags_::kUnicode as int32;
        kResultOk
    }

    unsafe fn countClasses(&self) -> int32 {
        1
    }

    unsafe fn getClassInfo(&self, index: int32, info: *mut PClassInfo) -> tresult {
        if index != 0 || info.is_null() {
            return kInvalidArgument;
        }
        let info = &mut *info;
        info.cid = CID;
        info.cardinality = PClassInfo_::ClassCardinality_::kManyInstances as int32;
        text8("Audio Module Class", &mut info.category);
        text8(NAME, &mut info.name);
        kResultOk
    }

    unsafe fn createInstance(
        &self,
        cid: FIDString,
        iid: FIDString,
        obj: *mut *mut c_void,
    ) -> tresult {
        if cid.is_null() || iid.is_null() || obj.is_null() || *(cid as *const TUID) != CID {
            return kInvalidArgument;
        }
        let Some(instance) = ComWrapper::new(Plugin::new()).to_com_ptr::<FUnknown>() else {
            return kResultFalse;
        };
        let ptr = instance.as_ptr();
        ((*(*ptr).vtbl).queryInterface)(ptr, iid as *const TUID as *mut TUID, obj)
    }
}

impl IPluginFactory2Trait for Factory {
    unsafe fn getClassInfo2(&self, index: int32, info: *mut PClassInfo2) -> tresult {
        if index != 0 || info.is_null() {
            return kInvalidArgument;
        }
        let info = &mut *info;
        info.cid = CID;
        info.cardinality = PClassInfo_::ClassCardinality_::kManyInstances as int32;
        text8("Audio Module Class", &mut info.category);
        text8(NAME, &mut info.name);
        info.classFlags = 0;
        text8("Fx|Distortion", &mut info.subCategories);
        text8(VENDOR, &mut info.vendor);
        text8(env!("CARGO_PKG_VERSION"), &mut info.version);
        text8("VST 3.7", &mut info.sdkVersion);
        kResultOk
    }
}

#[cfg(target_os = "linux")]
#[no_mangle]
pub extern "system" fn ModuleEntry(_handle: *mut c_void) -> bool {
    true
}

#[cfg(target_os = "linux")]
#[no_mangle]
pub extern "system" fn ModuleExit() -> bool {
    true
}

#[cfg(target_os = "windows")]
#[no_mangle]
pub extern "system" fn InitDll() -> bool {
    true
}

#[cfg(target_os = "windows")]
#[no_mangle]
pub extern "system" fn ExitDll() -> bool {
    true
}

#[no_mangle]
pub extern "system" fn GetPluginFactory() -> *mut IPluginFactory {
    ComWrapper::new(Factory)
        .to_com_ptr::<IPluginFactory>()
        .map_or(std::ptr::null_mut(), ComPtr::into_raw)
}
