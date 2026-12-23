//! JNI bridge for the Kotlin class com.erdevirlabs.doomscroll.Native.
//! One JSON event goes in, one JSON reply (commands and screen state) comes out.

use doomscroll_core::App;
use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jstring};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

static APP: Mutex<Option<App>> = Mutex::new(None);

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn text(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(Into::into).unwrap_or_default()
}

fn reply(env: &mut JNIEnv, s: &str) -> jstring {
    env.new_string(s).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

/// Opens the profile stored in `dir` and returns the script for the pages.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_erdevirlabs_doomscroll_Native_open(
    mut env: JNIEnv,
    _c: JClass,
    dir: JString,
) -> jstring {
    let dir = PathBuf::from(text(&mut env, &dir));
    let mut app = APP.lock().unwrap_or_else(|e| e.into_inner());
    if app.is_none() {
        *app = Some(App::open(&dir, now_ms()));
    }
    reply(&mut env, doomscroll_core::PAGE_SCRIPT)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_erdevirlabs_doomscroll_Native_send(
    mut env: JNIEnv,
    _c: JClass,
    event: JString,
) -> jstring {
    let event = text(&mut env, &event);
    let mut app = APP.lock().unwrap_or_else(|e| e.into_inner());
    let out = app.as_mut().map_or_else(|| "{}".into(), |a| a.handle_json(&event, now_ms()));
    reply(&mut env, &out)
}

/// Reads the answer of the GitHub release check; see `find_update`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_erdevirlabs_doomscroll_Native_update(
    mut env: JNIEnv,
    _c: JClass,
    release: JString,
    current: JString,
    abis: JString,
) -> jstring {
    let (release, current, abis) = (text(&mut env, &release), text(&mut env, &current), text(&mut env, &abis));
    reply(&mut env, &doomscroll_core::find_update(&release, &current, &abis))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_erdevirlabs_doomscroll_Native_mayOpen(
    mut env: JNIEnv,
    _c: JClass,
    url: JString,
) -> jboolean {
    doomscroll_core::may_open(&text(&mut env, &url)).into()
}
