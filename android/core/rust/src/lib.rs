//! The brain for Android: `core-brain`'s [`Brain`] behind JNI, for
//! `app.iptviewer.core.NativeBrain` (Kotlin). The Kotlin side (`RustBrain`) gives the screens
//! the `Brain` interface; this file only moves bytes across.
//!
//! Every text crosses as UTF-8 bytes (`ByteArray` in Kotlin), both ways, so Arabic and emoji
//! need no conversion through Java's modified UTF-8. A brain is a handle (a `Long`): a boxed
//! `Mutex<Brain>`. The brain's state uses `RefCell`, so it must never be entered from two
//! threads at once; the lock makes sure of it even if the Kotlin side calls from two threads.
//! A panic answers that one call with an error instead of ending the app.
//!
//! The answers are those of `Brain`: `{ "ok": …, "saves": { … } }` or `{ "err": { … } }`.
//! Nothing here logs: request and stream addresses carry the login.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::sync::Mutex;

use iptviewer_core_brain::Brain;
use jni_sys::{jbyte, jbyteArray, jclass, jlong, jsize, JNIEnv};

type Handle = Mutex<Brain>;

const STOPPED: &str = r#"{"err":{"kind":"invalid","message":"The brain stopped on this call."}}"#;

/// The bytes of a Java `byte[]` (empty for null).
unsafe fn bytes_of(env: *mut JNIEnv, arr: jbyteArray) -> Vec<u8> {
    if arr.is_null() {
        return Vec::new();
    }
    unsafe {
        let f = &**env;
        let n = (f.GetArrayLength.unwrap())(env, arr);
        let mut out = vec![0u8; n.max(0) as usize];
        if n > 0 {
            (f.GetByteArrayRegion.unwrap())(env, arr, 0, n, out.as_mut_ptr() as *mut jbyte);
        }
        out
    }
}

/// A UTF-8 text from a Java `byte[]` (bad bytes become U+FFFD; Kotlin always sends UTF-8).
unsafe fn text_of(env: *mut JNIEnv, arr: jbyteArray) -> String {
    let b = unsafe { bytes_of(env, arr) };
    match String::from_utf8(b) {
        Ok(s) => s,
        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
    }
}

/// A new Java `byte[]` holding `b` (null if the JVM is out of memory; it then has an
/// OutOfMemoryError pending, which Kotlin sees).
unsafe fn new_bytes(env: *mut JNIEnv, b: &[u8]) -> jbyteArray {
    unsafe {
        let f = &**env;
        let arr = (f.NewByteArray.unwrap())(env, b.len() as jsize);
        if !arr.is_null() && !b.is_empty() {
            (f.SetByteArrayRegion.unwrap())(env, arr, 0, b.len() as jsize, b.as_ptr() as *const jbyte);
        }
        arr
    }
}

/// Runs `f` on the brain behind `handle`, one thread at a time; a panic gives `None`.
fn with_brain<R>(handle: jlong, f: impl FnOnce(&mut Brain) -> R) -> Option<R> {
    if handle == 0 {
        return None;
    }
    let h = unsafe { &*(handle as *const Handle) };
    // a lock left poisoned by an earlier panic is taken anyway: the call that panicked has
    // already answered with an error, and the brain's lists are still whole
    let mut b = h.lock().unwrap_or_else(|p| p.into_inner());
    catch_unwind(AssertUnwindSafe(|| f(&mut b))).ok()
}

fn answer(env: *mut JNIEnv, r: Option<String>) -> jbyteArray {
    let s = r.unwrap_or_else(|| STOPPED.to_string());
    unsafe { new_bytes(env, s.as_bytes()) }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_iptviewer_core_NativeBrain_create(_env: *mut JNIEnv, _c: jclass) -> jlong {
    let h: Box<Handle> = Box::new(Mutex::new(Brain::new()));
    Box::into_raw(h) as jlong
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_iptviewer_core_NativeBrain_free(_env: *mut JNIEnv, _c: jclass, handle: jlong) {
    if handle != 0 {
        drop(unsafe { Box::from_raw(handle as *mut Handle) });
    }
}

/// `call(handle, method, argsJson)`: one call of the contract.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_iptviewer_core_NativeBrain_call(
    env: *mut JNIEnv,
    _c: jclass,
    handle: jlong,
    method: jbyteArray,
    args: jbyteArray,
) -> jbyteArray {
    let (m, a) = unsafe { (text_of(env, method), text_of(env, args)) };
    answer(env, with_brain(handle, |b| b.call(&m, &a)))
}

/// `readList(handle, action, text)`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_iptviewer_core_NativeBrain_readList(
    env: *mut JNIEnv,
    _c: jclass,
    handle: jlong,
    action: jbyteArray,
    text: jbyteArray,
) -> jbyteArray {
    let (act, t) = unsafe { (text_of(env, action), text_of(env, text)) };
    answer(env, with_brain(handle, |b| b.read_list(&act, &t)))
}

/// `readEpisodes(handle, id, text)`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_iptviewer_core_NativeBrain_readEpisodes(
    env: *mut JNIEnv,
    _c: jclass,
    handle: jlong,
    id: jbyteArray,
    text: jbyteArray,
) -> jbyteArray {
    let (i, t) = unsafe { (text_of(env, id), text_of(env, text)) };
    answer(env, with_brain(handle, |b| b.read_episodes(&i, &t)))
}

/// `saveCatalogue(handle)`: the bytes to keep; empty when there is no catalogue, null when
/// the brain stopped.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_iptviewer_core_NativeBrain_saveCatalogue(env: *mut JNIEnv, _c: jclass, handle: jlong) -> jbyteArray {
    match with_brain(handle, |b| b.save_catalogue()) {
        Some(bytes) => unsafe { new_bytes(env, &bytes) },
        None => ptr::null_mut(),
    }
}

/// `loadDetails(handle, text)`: what was looked up on this device (empty when nothing was).
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_iptviewer_core_NativeBrain_loadDetails(env: *mut JNIEnv, _c: jclass, handle: jlong, text: jbyteArray) {
    let t = unsafe { text_of(env, text) };
    with_brain(handle, |b| b.load_details(&t));
}

/// `detailsText(handle)`: what was looked up, to save; null when the brain stopped.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_iptviewer_core_NativeBrain_detailsText(env: *mut JNIEnv, _c: jclass, handle: jlong) -> jbyteArray {
    match with_brain(handle, |b| b.details_text()) {
        Some(t) => unsafe { new_bytes(env, t.as_bytes()) },
        None => ptr::null_mut(),
    }
}

/// `readPiece(handle, piece)`: a piece of a details file or of IMDb's.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_iptviewer_core_NativeBrain_readPiece(env: *mut JNIEnv, _c: jclass, handle: jlong, piece: jbyteArray) -> jbyteArray {
    let p = unsafe { bytes_of(env, piece) };
    answer(env, with_brain(handle, |b| b.read_piece(&p)))
}

/// `loadCatalogue(handle, bytes)`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_iptviewer_core_NativeBrain_loadCatalogue(
    env: *mut JNIEnv,
    _c: jclass,
    handle: jlong,
    bytes: jbyteArray,
) -> jbyteArray {
    let b = unsafe { bytes_of(env, bytes) };
    answer(env, with_brain(handle, move |br| br.load_catalogue(b)))
}
