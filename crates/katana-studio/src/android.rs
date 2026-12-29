//! Android entry point (`android_main`) and JVM helpers for `com.haze.katana.MainActivity`.

use android_activity::AndroidApp;
use jni::objects::{JObject, JString, JValue};
use jni::JavaVM;
use katana_core::Library;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

static ANDROID_APP: RwLock<Option<AndroidApp>> = RwLock::new(None);

#[no_mangle]
fn android_main(app: AndroidApp) {
    if let Ok(mut guard) = ANDROID_APP.write() {
        *guard = Some(app.clone());
    }
    katana_midi::init_android_activity(app.vm_as_ptr(), app.activity_as_ptr());
    slint::android::init(app.clone()).expect("init slint android");

    let base = app
        .internal_data_path()
        .unwrap_or_else(|| PathBuf::from("/data/local/tmp"));
    let _ = std::fs::create_dir_all(&base);
    // Point HOME (used by export_dir()) at external app storage so exported .tsl/.haze files
    // are reachable via file managers and USB/MTP without extra storage permissions.
    let external = app.external_data_path().unwrap_or_else(|| base.clone());
    let _ = std::fs::create_dir_all(&external);
    std::env::set_var("HOME", &external);

    let root = base.join("katana-studio");
    let lib = Library::open(&root).expect("open katana library");
    crate::run_gui(lib);
}

fn with_activity<T>(f: impl FnOnce(&mut jni::JNIEnv<'_>, &JObject<'_>) -> Option<T>) -> Option<T> {
    let app = ANDROID_APP.read().ok()?.clone()?;
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) }.ok()?;
    let mut env = vm.attach_current_thread().ok()?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    let res = f(&mut env, &activity);
    std::mem::forget(activity);
    res
}

pub fn ensure_record_audio_permission() -> bool {
    with_activity(|env, activity| {
        env.call_method(activity, "ensureRecordAudioPermission", "()Z", &[])
            .ok()?
            .z()
            .ok()
    })
    .unwrap_or(false)
}

#[no_mangle]
pub extern "system" fn Java_com_haze_katana_MainActivity_nativeOnAudioPermissionGranted(
    _env: jni::JNIEnv<'_>,
    _class: jni::objects::JClass<'_>,
) {
    crate::app::on_audio_permission_granted();
}

pub fn pick_file(kind: &str) -> bool {
    with_activity(|env, activity| {
        let jkind = env.new_string(kind).ok()?;
        env.call_method(
            activity,
            "pickFileForImport",
            "(Ljava/lang/String;)Z",
            &[JValue::Object(&jkind.into())],
        )
        .ok()?
        .z()
        .ok()
    })
    .unwrap_or(false)
}

#[no_mangle]
pub extern "system" fn Java_com_haze_katana_MainActivity_nativeOnFilePicked(
    mut env: jni::JNIEnv<'_>,
    _class: jni::objects::JClass<'_>,
    jkind: JString<'_>,
    jpath: JString<'_>,
) {
    let Ok(kind) = env
        .get_string(&jkind)
        .map(|s| s.to_string_lossy().into_owned())
    else {
        return;
    };
    let Ok(path) = env
        .get_string(&jpath)
        .map(|s| s.to_string_lossy().into_owned())
    else {
        return;
    };
    crate::app::on_android_file_picked(kind, path);
}

pub fn share_files(paths: &[PathBuf]) -> bool {
    if paths.is_empty() {
        return false;
    }
    with_activity(|env, activity| {
        let string_cls = env.find_class("java/lang/String").ok()?;
        let arr = env
            .new_object_array(paths.len() as i32, string_cls, JObject::null())
            .ok()?;
        for (i, path) in paths.iter().enumerate() {
            let s = path.to_str()?;
            let js = env.new_string(s).ok()?;
            env.set_object_array_element(&arr, i as i32, js).ok()?;
        }
        let arr_obj: JObject<'_> = arr.into();
        env.call_method(
            activity,
            "shareFiles",
            "([Ljava/lang/String;)Z",
            &[JValue::Object(&arr_obj)],
        )
        .ok()?
        .z()
        .ok()
    })
    .unwrap_or(false)
}

pub fn share_file(path: &Path) -> bool {
    share_files(&[path.to_path_buf()])
}

pub fn open_browser(url: &str) -> bool {
    with_activity(|env, activity| {
        let jurl = env.new_string(url).ok()?;
        env.call_method(
            activity,
            "openUrl",
            "(Ljava/lang/String;)Z",
            &[JValue::Object(&jurl.into())],
        )
        .ok()?
        .z()
        .ok()
    })
    .unwrap_or(false)
}
