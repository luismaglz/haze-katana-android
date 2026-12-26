//! A small VST3 host against the plugin: in process (to count allocations on the audio thread)
//! and against the built library file.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use vst3::Steinberg::Vst::*;
use vst3::Steinberg::*;
use vst3::{Class, ComPtr, ComWrapper};

mod common;
use common::{library, peak, plugin_file, HEAP_CALLS, WATCH};

/// The host's side of a state stream.
#[derive(Default)]
struct Stream {
    data: RefCell<Vec<u8>>,
    at: Cell<usize>,
}

impl Class for Stream {
    type Interfaces = (IBStream,);
}

impl IBStreamTrait for Stream {
    unsafe fn read(&self, buffer: *mut c_void, n: int32, done: *mut int32) -> tresult {
        let data = self.data.borrow();
        let n = (n as usize).min(data.len() - self.at.get());
        std::ptr::copy_nonoverlapping(data[self.at.get()..].as_ptr(), buffer.cast(), n);
        self.at.set(self.at.get() + n);
        *done = n as int32;
        kResultOk
    }
    unsafe fn write(&self, buffer: *mut c_void, n: int32, done: *mut int32) -> tresult {
        let bytes = std::slice::from_raw_parts(buffer.cast::<u8>(), n as usize);
        self.data.borrow_mut().extend_from_slice(bytes);
        *done = n;
        kResultOk
    }
    unsafe fn seek(&self, _pos: int64, _mode: int32, _result: *mut int64) -> tresult {
        kNotImplemented
    }
    unsafe fn tell(&self, _pos: *mut int64) -> tresult {
        kNotImplemented
    }
}

struct Instance {
    component: ComPtr<IComponent>,
    audio: ComPtr<IAudioProcessor>,
    controller: ComPtr<IEditController>,
}

unsafe fn instance(factory: &ComPtr<IPluginFactory>) -> Instance {
    assert_eq!(factory.countClasses(), 1);
    let mut class: PClassInfo = std::mem::zeroed();
    assert_eq!(factory.getClassInfo(0, &mut class), kResultOk);
    assert_eq!(class.cid, haze_plugin::vst3::CID);
    let mut obj = std::ptr::null_mut();
    let iid = IComponent_iid;
    let r = factory.createInstance(class.cid.as_ptr(), iid.as_ptr(), &mut obj);
    assert_eq!(r, kResultOk);
    let component = ComPtr::from_raw(obj.cast::<IComponent>()).unwrap();
    assert_eq!(component.initialize(std::ptr::null_mut()), kResultOk);
    Instance {
        audio: component.cast().unwrap(),
        controller: component.cast().unwrap(),
        component,
    }
}

unsafe fn set_state(i: &Instance, bytes: &[u8]) -> bool {
    let stream = ComWrapper::new(Stream::default());
    stream.data.borrow_mut().extend_from_slice(bytes);
    let ptr = stream.to_com_ptr::<IBStream>().unwrap();
    i.component.setState(ptr.as_ptr()) == kResultOk
}

unsafe fn get_state(i: &Instance) -> Vec<u8> {
    let stream = ComWrapper::new(Stream::default());
    let ptr = stream.to_com_ptr::<IBStream>().unwrap();
    assert_eq!(i.component.getState(ptr.as_ptr()), kResultOk);
    let data = stream.data.borrow().clone();
    data
}

/// The input of `run`: a string plucked four times a second.
fn pluck(n: usize, fs: f64) -> f32 {
    let t = n as f64 / fs;
    (0.3 * (-(t % 0.25) * 8.0).exp() * (t * 196.0 * std::f64::consts::TAU).sin()) as f32
}

/// A second of a plucked string through the plugin; panics on heap use or a NaN.
unsafe fn run(i: &Instance, fs: f64, block: usize, in_place: bool) -> Vec<f32> {
    let mut setup = ProcessSetup {
        processMode: 0,
        symbolicSampleSize: SymbolicSampleSizes_::kSample32 as i32,
        maxSamplesPerBlock: block as i32,
        sampleRate: fs,
    };
    assert_eq!(i.audio.setupProcessing(&mut setup), kResultOk);
    assert_eq!(i.component.setActive(1), kResultOk);
    let mut all = Vec::new();
    std::thread::scope(|s| {
        let audio = i.audio.as_ptr() as usize;
        let all = &mut all;
        s.spawn(move || {
            let audio = vst3::ComRef::from_raw(audio as *mut IAudioProcessor).unwrap();
            let mut inputs = [vec![0f32; block], vec![0f32; block]];
            let mut outputs = [vec![0f32; block], vec![0f32; block]];
            let mut n = 0usize;
            for _ in 0..fs as usize / block + 1 {
                for k in 0..block {
                    let x = pluck(n, fs);
                    inputs[0][k] = x;
                    inputs[1][k] = x;
                    n += 1;
                }
                let mut out_ptrs = outputs.each_mut().map(|b| b.as_mut_ptr());
                let mut in_ptrs = inputs.each_mut().map(|b| b.as_mut_ptr());
                if in_place {
                    for c in 0..2 {
                        outputs[c].copy_from_slice(&inputs[c]);
                    }
                    out_ptrs = outputs.each_mut().map(|b| b.as_mut_ptr());
                    in_ptrs = out_ptrs;
                }
                let bus = |p: &mut [*mut f32; 2]| AudioBusBuffers {
                    numChannels: 2,
                    silenceFlags: 0,
                    __field0: AudioBusBuffers__type0 {
                        channelBuffers32: p.as_mut_ptr(),
                    },
                };
                let (mut input, mut output) = (bus(&mut in_ptrs), bus(&mut out_ptrs));
                let mut data: ProcessData = std::mem::zeroed();
                data.symbolicSampleSize = SymbolicSampleSizes_::kSample32 as i32;
                data.numSamples = block as i32;
                data.numInputs = 1;
                data.numOutputs = 1;
                data.inputs = &mut input;
                data.outputs = &mut output;
                WATCH.with(|w| w.set(true));
                let r = audio.process(&mut data);
                WATCH.with(|w| w.set(false));
                assert_eq!(r, kResultOk);
                assert!(outputs.iter().flatten().all(|x| x.is_finite()));
                all.extend_from_slice(&outputs[0]);
            }
            assert_eq!(HEAP_CALLS.with(Cell::get), 0, "heap use in process()");
        });
    });
    assert_eq!(i.component.setActive(0), kResultOk);
    all
}

unsafe fn exercise(factory: *mut IPluginFactory) {
    let factory = &ComPtr::from_raw(factory).unwrap();
    let i = instance(factory);
    assert_eq!(
        i.controller.getParameterCount(),
        haze_plugin::params::TABLE.len() as i32 + 2
    );
    let preset = haze_plugin::params::PRESET_ID;
    let mut name: String128 = [0; 128];
    assert_eq!(
        i.controller.getParamStringByValue(preset, 1.0, &mut name),
        kResultOk
    );
    let len = name.iter().position(|c| *c == 0).unwrap();
    assert_eq!(String::from_utf16_lossy(&name[..len]), "Plugin Test");

    // every parameter keeps what it is given, at its default too
    for k in 0..i.controller.getParameterCount() {
        if k == haze_plugin::params::TABLE.len() as i32 {
            continue; // the preset: checked below
        }
        let mut info: ParameterInfo = std::mem::zeroed();
        assert_eq!(i.controller.getParameterInfo(k, &mut info), kResultOk);
        let now = i.controller.getParamNormalized(info.id);
        assert!(
            (now - info.defaultNormalizedValue).abs() < 1e-6,
            "{}",
            info.id
        );
        i.controller.setParamNormalized(info.id, now);
        assert!((i.controller.getParamNormalized(info.id) - now).abs() < 1e-6);
    }

    for (fs, block) in [(44_100.0, 64), (48_000.0, 1), (96_000.0, 4096)] {
        let out = run(&i, fs, block, false);
        assert!(peak(&out) > 0.001, "{fs} / {block}");
    }

    assert!(set_state(&i, &library().tone));
    assert_eq!(i.controller.getParamNormalized(preset), 1.0);
    let saved = get_state(&i);
    let from_state = run(&i, 48_000.0, 256, false);
    assert!(peak(&from_state) > 0.001);

    let j = instance(factory);
    assert!(set_state(&j, &saved));
    assert_eq!(get_state(&j), saved);
    assert_eq!(run(&j, 48_000.0, 256, true), from_state, "in place differs");
    assert!(!set_state(&j, b"not a state"));

    // the host's bypass: the input, as late as the plugin says it is
    let bypass = haze_plugin::params::BYPASS_ID;
    let mut info: ParameterInfo = std::mem::zeroed();
    let last = j.controller.getParameterCount() - 1;
    assert_eq!(j.controller.getParameterInfo(last, &mut info), kResultOk);
    assert_eq!(info.id, bypass);
    assert!(info.flags & ParameterInfo_::ParameterFlags_::kIsBypass as i32 != 0);
    assert_eq!(j.controller.setParamNormalized(bypass, 1.0), kResultOk);
    let dry = run(&j, 48_000.0, 256, true);
    let late = j.audio.getLatencySamples() as usize;
    for (n, y) in dry.iter().enumerate().skip(1024) {
        assert_eq!(*y, pluck(n - late, 48_000.0), "sample {n}");
    }

    // the preset parameter loads the same sound
    let k = instance(factory);
    assert_eq!(k.controller.setParamNormalized(preset, 1.0), kResultOk);
    assert_eq!(run(&k, 48_000.0, 256, false), from_state);
    for i in [i, j, k] {
        assert_eq!(i.component.terminate(), kResultOk);
    }
}

#[test]
fn in_process() {
    library();
    // SAFETY: our own plugin
    unsafe { exercise(haze_plugin::vst3::GetPluginFactory()) };
}

#[test]
#[cfg(target_os = "linux")]
fn built_library_loads() {
    library();
    let path = plugin_file();
    // SAFETY: our own plugin, loaded and unloaded as a VST3 host does it
    unsafe {
        let lib = libloading::Library::new(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        let enter: libloading::Symbol<extern "system" fn(*mut c_void) -> bool> =
            lib.get(b"ModuleEntry").unwrap();
        let exit: libloading::Symbol<extern "system" fn() -> bool> =
            lib.get(b"ModuleExit").unwrap();
        let factory: libloading::Symbol<extern "system" fn() -> *mut IPluginFactory> =
            lib.get(b"GetPluginFactory").unwrap();
        assert!(enter(std::ptr::null_mut()));
        exercise(factory());
        assert!(exit());
    }
}
