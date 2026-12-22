//! Platform paths, device label and the Android JNI hook that supplies the app's private files
//! directory before Rune starts.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicI64, Ordering};

static CONFIG: OnceLock<(PathBuf, PathBuf, String)> = OnceLock::new();
static TZ_OFFSET_MIN: AtomicI64 = AtomicI64::new(0);

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn set_host_config(files: PathBuf, cache: PathBuf, device: String, tz_offset_min: i64) {
    let _ = CONFIG.set((files, cache, device));
    TZ_OFFSET_MIN.store(tz_offset_min, Ordering::Relaxed);
}

pub fn tz_offset_min() -> i64 {
    let set = TZ_OFFSET_MIN.load(Ordering::Relaxed);
    if set != 0 {
        return set;
    }
    std::env::var("RUNE_TZ_OFFSET_MIN")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

pub fn host_config() -> (PathBuf, String) {
    if let Some((files, _, device)) = CONFIG.get() {
        return (files.clone(), device.clone());
    }
    let fallback = std::env::var_os("RUNE_MOBILE_DATA")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share/rune-mobile"))
        })
        .unwrap_or_else(|| std::env::temp_dir().join("rune-mobile"));
    let device = std::env::var("RUNE_DEVICE").unwrap_or_else(|_| "Aperçu bureau".into());
    (fallback, device)
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_tech_rune_android_RuneHost_nativeConfigure(
    mut env: jni::JNIEnv,
    _class: jni::objects::JClass,
    files: jni::objects::JString,
    cache: jni::objects::JString,
    device: jni::objects::JString,
    tz_offset_min: jni::sys::jint,
) {
    let text = |env: &mut jni::JNIEnv, s: &jni::objects::JString| -> String {
        env.get_string(s).map(|v| v.into()).unwrap_or_default()
    };
    let files = PathBuf::from(text(&mut env, &files));
    let cache = PathBuf::from(text(&mut env, &cache));
    let device = text(&mut env, &device);
    let _ = std::fs::create_dir_all(&files);
    let _ = std::fs::create_dir_all(&cache);
    set_host_config(files, cache, device, tz_offset_min as i64);
}
