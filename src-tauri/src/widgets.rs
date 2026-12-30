//! Android's homescreen widgets (packaging/android/Widgets.kt) work while the app isn't open: they
//! call these through JNI. `dir` is the app's data folder; answers are JSON, "" when it went wrong.

use crate::sync;
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jint, jstring};
use jni::JNIEnv;
use recolo_core::{widget, Store};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;

fn text(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(Into::into).unwrap_or_default()
}

/// Runs `f` with the boards; a panic must not cross into Java.
fn with<T>(dir: &str, f: impl FnOnce(&Store) -> Result<T, String>) -> Option<T> {
    catch_unwind(AssertUnwindSafe(|| {
        let store = Store::open(PathBuf::from(dir).join("recolo")).map_err(|e| e.to_string())?;
        f(&store)
    }))
    .ok()?
    .map_err(|e| eprintln!("widget: {e}"))
    .ok()
}

fn json<T: serde::Serialize>(env: &mut JNIEnv, v: Option<T>) -> jstring {
    let s = v.and_then(|v| serde_json::to_string(&v).ok()).unwrap_or_default();
    env.new_string(s).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_io_github_luminoowo_recolo_Boards_list(mut env: JNIEnv, _: JClass, dir: JString) -> jstring {
    let dir = text(&mut env, &dir);
    let v = with(&dir, |s| s.list().map_err(|e| e.to_string()));
    json(&mut env, v)
}

#[no_mangle]
pub extern "system" fn Java_io_github_luminoowo_recolo_Boards_scene(mut env: JNIEnv, _: JClass, dir: JString, board: JString) -> jstring {
    let (dir, board) = (text(&mut env, &dir), text(&mut env, &board));
    let v = with(&dir, |s| widget::scene(s, &board).map_err(|e| e.to_string()));
    json(&mut env, v)
}

#[no_mangle]
pub extern "system" fn Java_io_github_luminoowo_recolo_Boards_choices(mut env: JNIEnv, _: JClass, dir: JString, board: JString) -> jstring {
    let (dir, board) = (text(&mut env, &dir), text(&mut env, &board));
    let v = with(&dir, |s| widget::choices(s, &board).map_err(|e| e.to_string()));
    json(&mut env, v)
}

#[no_mangle]
pub extern "system" fn Java_io_github_luminoowo_recolo_Boards_pin(mut env: JNIEnv, _: JClass, dir: JString, board: JString, id: JString) -> jstring {
    let (dir, board, id) = (text(&mut env, &dir), text(&mut env, &board), text(&mut env, &id));
    let v = with(&dir, |s| widget::pin(s, &board, &id).map_err(|e| e.to_string()));
    json(&mut env, v)
}

#[no_mangle]
pub extern "system" fn Java_io_github_luminoowo_recolo_Boards_tick(mut env: JNIEnv, _: JClass, dir: JString, board: JString, id: JString, line: jint, said: JString, on: jboolean) -> jboolean {
    let (dir, board, id, said) = (text(&mut env, &dir), text(&mut env, &board), text(&mut env, &id), text(&mut env, &said));
    let done = with(&dir, |s| widget::tick(s, &board, &id, line.max(0) as usize, &said, on != 0).map_err(|e| e.to_string())).is_some();
    if done {
        sync::changed(&board);
    }
    done as jboolean
}

/// Syncs with the server, if there is one; returns when it's done. Says what went wrong, else "".
#[no_mangle]
pub extern "system" fn Java_io_github_luminoowo_recolo_Boards_sync(mut env: JNIEnv, _: JClass, dir: JString) -> jstring {
    let dir = text(&mut env, &dir);
    // Tauri keeps the app's settings in the data folder itself on Android.
    let wrong = with(&dir, |s| Ok(sync::once(s.root(), dir.as_ref()).err().unwrap_or_default())).unwrap_or_else(|| "no boards".into());
    env.new_string(wrong).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}
