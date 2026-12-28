//! Android entry point (`android_main`) and JVM helpers for `com.haze.katana.MainActivity`.

use android_activity::AndroidApp;
use jni::objects::{JObject, JValue};
use jni::JavaVM;
use katana_core::Library;
use std::path::PathBuf;

#[no_mangle]
fn android_main(app: AndroidApp) {
    slint::android::init(app.clone()).expect("init slint android");

    let base = app
        .internal_data_path()
        .unwrap_or_else(|| PathBuf::from("/data/local/tmp"));
    let _ = std::fs::create_dir_all(&base);
    // Keep export_dir() and home_dir() callers inside app-private storage.
    std::env::set_var("HOME", &base);

    let root = base.join("katana-studio");
    let lib = Library::open(&root).expect("open katana library");
    crate::run_gui(lib);
}

pub fn open_browser(url: &str) -> bool {
    let ctx = ndk_context::android_context();
    let Ok(vm) = (unsafe { JavaVM::from_raw(ctx.vm().cast()) }) else {
        return false;
    };
    let Ok(mut env) = vm.attach_current_thread() else {
        return false;
    };
    let activity = unsafe { JObject::from_raw(ctx.context().cast()) };
    let ok = env
        .new_string(url)
        .ok()
        .and_then(|jurl| {
            env.call_method(
                &activity,
                "openUrl",
                "(Ljava/lang/String;)Z",
                &[JValue::Object(&jurl.into())],
            )
            .ok()
        })
        .and_then(|v| v.z().ok())
        .unwrap_or(false);
    std::mem::forget(activity);
    ok
}
