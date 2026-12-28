//! Android MIDI & USB Host transport bridged to `com.haze.katana.MainActivity` via JNI.

use crate::{Incoming, Link, Opened, Transport};
use jni::objects::{JByteArray, JClass, JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock, RwLock};

static INCOMING: Mutex<Option<Incoming>> = Mutex::new(None);
static HOTPLUG_CB: OnceLock<Mutex<Option<Box<dyn Fn() + Send + 'static>>>> = OnceLock::new();
static ANDROID_ACTIVITY: RwLock<Option<(usize, usize)>> = RwLock::new(None);

/// Registers the `JavaVM` and `MainActivity` global ref from `android_activity::AndroidApp`.
pub fn init_android_activity(vm: *mut c_void, activity: *mut c_void) {
    if let Ok(mut guard) = ANDROID_ACTIVITY.write() {
        *guard = Some((vm as usize, activity as usize));
    }
}

pub(crate) fn register_hotplug(cb: impl Fn() + Send + 'static) {
    let lock = HOTPLUG_CB.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = lock.lock() {
        *guard = Some(Box::new(cb));
    }
}

fn with_activity<T>(
    f: impl FnOnce(&mut JNIEnv<'_>, &JObject<'_>) -> Result<T, String>,
) -> Result<T, String> {
    let (vm_ptr, act_ptr) = ANDROID_ACTIVITY
        .read()
        .ok()
        .and_then(|g| *g)
        .ok_or_else(|| "android activity not initialized".to_string())?;
    let vm = unsafe { JavaVM::from_raw(vm_ptr as *mut jni::sys::JavaVM) }
        .map_err(|e| format!("android JavaVM: {e}"))?;
    let mut env = vm
        .attach_current_thread()
        .map_err(|e| format!("attach JVM thread: {e}"))?;
    let activity = unsafe { JObject::from_raw(act_ptr as jni::sys::jobject) };
    let res = f(&mut env, &activity);
    // Do not drop the global activity ref owned by AndroidApp.
    std::mem::forget(activity);
    res
}

pub(crate) struct AndroidLink;

struct AndroidTransport;

impl Transport for AndroidTransport {
    fn send(&mut self, msg: &[u8]) -> Result<(), String> {
        with_activity(|env, activity| {
            let bytes = env
                .byte_array_from_slice(msg)
                .map_err(|e| format!("jni byte array: {e}"))?;
            let ret = env
                .call_method(
                    activity,
                    "sendKatanaMidi",
                    "([B)Ljava/lang/String;",
                    &[JValue::Object(&bytes.into())],
                )
                .map_err(|e| format!("sendKatanaMidi: {e}"))?
                .l()
                .map_err(|e| format!("sendKatanaMidi return: {e}"))?;
            if ret.is_null() {
                Ok(())
            } else {
                let s: String = env
                    .get_string(&JString::from(ret))
                    .map(|j| j.into())
                    .unwrap_or_else(|_| "android midi send failed".into());
                Err(s)
            }
        })
    }
}

impl Drop for AndroidTransport {
    fn drop(&mut self) {
        if let Ok(mut guard) = INCOMING.lock() {
            *guard = None;
        }
        let _ = with_activity(|env, activity| {
            let _ = env.call_method(activity, "closeKatanaMidi", "()V", &[]);
            Ok(())
        });
    }
}

impl Link for AndroidLink {
    fn open(&mut self, incoming: Incoming) -> Result<Option<Opened>, String> {
        if let Ok(mut guard) = INCOMING.lock() {
            *guard = Some(incoming);
        }
        let port = with_activity(|env, activity| {
            let ret = env
                .call_method(activity, "openKatanaMidi", "()Ljava/lang/String;", &[])
                .map_err(|e| format!("openKatanaMidi: {e}"))?
                .l()
                .map_err(|e| format!("openKatanaMidi return: {e}"))?;
            if ret.is_null() {
                Ok(None)
            } else {
                let s: String = env
                    .get_string(&JString::from(ret))
                    .map_err(|e| format!("openKatanaMidi string: {e}"))?
                    .into();
                Ok(Some(s))
            }
        })?;
        match port {
            Some(port) => Ok(Some(Opened {
                port,
                transport: Box::new(AndroidTransport),
            })),
            None => {
                if let Ok(mut guard) = INCOMING.lock() {
                    *guard = None;
                }
                Ok(None)
            }
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_haze_katana_KatanaMidiBridge_nativeOnMidiReceived(
    env: JNIEnv<'_>,
    _class: JClass<'_>,
    data: JByteArray<'_>,
) {
    let Ok(bytes) = env.convert_byte_array(data) else {
        return;
    };
    if bytes.is_empty() {
        return;
    }
    if let Ok(guard) = INCOMING.lock() {
        if let Some(inc) = guard.as_ref() {
            inc.deliver(&bytes);
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_haze_katana_KatanaMidiBridge_nativeOnHotplug(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) {
    if let Some(lock) = HOTPLUG_CB.get() {
        if let Ok(guard) = lock.lock() {
            if let Some(cb) = guard.as_ref() {
                cb();
            }
        }
    }
}
