//! Minimal hand-written binding to libmpv (client API 2.x), loaded at run time.
//!
//! Only the functions and constants this crate uses are declared. Values were checked
//! against `include/mpv/client.h`, `render.h` and `render_gl.h` from the pinned dev package
//! (see STATUS.md). The library is opened with `libloading`, so nothing links against
//! libmpv at build time and `cargo build` works without it.

#![allow(non_camel_case_types, dead_code)]

use std::ffi::{c_char, c_int, c_void};
use std::path::{Path, PathBuf};

pub type mpv_handle = c_void;
pub type mpv_render_context = c_void;

// --- mpv_format -------------------------------------------------------------------------
pub const MPV_FORMAT_NONE: c_int = 0;
pub const MPV_FORMAT_STRING: c_int = 1;
pub const MPV_FORMAT_OSD_STRING: c_int = 2;
pub const MPV_FORMAT_FLAG: c_int = 3;
pub const MPV_FORMAT_INT64: c_int = 4;
pub const MPV_FORMAT_DOUBLE: c_int = 5;
pub const MPV_FORMAT_NODE: c_int = 6;
pub const MPV_FORMAT_NODE_ARRAY: c_int = 7;
pub const MPV_FORMAT_NODE_MAP: c_int = 8;
pub const MPV_FORMAT_BYTE_ARRAY: c_int = 9;

// --- mpv_event_id -----------------------------------------------------------------------
pub const MPV_EVENT_NONE: c_int = 0;
pub const MPV_EVENT_SHUTDOWN: c_int = 1;
pub const MPV_EVENT_LOG_MESSAGE: c_int = 2;
pub const MPV_EVENT_GET_PROPERTY_REPLY: c_int = 3;
pub const MPV_EVENT_SET_PROPERTY_REPLY: c_int = 4;
pub const MPV_EVENT_COMMAND_REPLY: c_int = 5;
pub const MPV_EVENT_START_FILE: c_int = 6;
pub const MPV_EVENT_END_FILE: c_int = 7;
pub const MPV_EVENT_FILE_LOADED: c_int = 8;
pub const MPV_EVENT_CLIENT_MESSAGE: c_int = 16;
pub const MPV_EVENT_VIDEO_RECONFIG: c_int = 17;
pub const MPV_EVENT_AUDIO_RECONFIG: c_int = 18;
pub const MPV_EVENT_SEEK: c_int = 20;
pub const MPV_EVENT_PLAYBACK_RESTART: c_int = 21;
pub const MPV_EVENT_PROPERTY_CHANGE: c_int = 22;
pub const MPV_EVENT_QUEUE_OVERFLOW: c_int = 24;
pub const MPV_EVENT_HOOK: c_int = 25;

// --- mpv_end_file_reason ----------------------------------------------------------------
pub const MPV_END_FILE_REASON_EOF: c_int = 0;
pub const MPV_END_FILE_REASON_STOP: c_int = 2;
pub const MPV_END_FILE_REASON_QUIT: c_int = 3;
pub const MPV_END_FILE_REASON_ERROR: c_int = 4;
pub const MPV_END_FILE_REASON_REDIRECT: c_int = 5;

// --- render API -------------------------------------------------------------------------
pub const MPV_RENDER_PARAM_INVALID: c_int = 0;
pub const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
pub const MPV_RENDER_PARAM_OPENGL_INIT_PARAMS: c_int = 2;
pub const MPV_RENDER_PARAM_OPENGL_FBO: c_int = 3;
pub const MPV_RENDER_PARAM_FLIP_Y: c_int = 4;
pub const MPV_RENDER_PARAM_ADVANCED_CONTROL: c_int = 10;
pub const MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME: c_int = 12;

pub const MPV_RENDER_UPDATE_FRAME: u64 = 1 << 0;
pub const MPV_RENDER_API_TYPE_OPENGL: &[u8] = b"opengl\0";

#[repr(C)]
pub struct mpv_event {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct mpv_event_property {
    pub name: *const c_char,
    pub format: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct mpv_event_log_message {
    pub prefix: *const c_char,
    pub level: *const c_char,
    pub text: *const c_char,
    pub log_level: c_int,
}

#[repr(C)]
pub struct mpv_event_end_file {
    pub reason: c_int,
    pub error: c_int,
    pub playlist_entry_id: i64,
    pub playlist_insert_id: i64,
    pub playlist_insert_num_entries: c_int,
}

#[repr(C)]
pub struct mpv_event_command {
    pub result: mpv_node,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union mpv_node_u {
    pub string: *mut c_char,
    pub flag: c_int,
    pub int64: i64,
    pub double_: f64,
    pub list: *mut mpv_node_list,
    pub ba: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct mpv_node {
    pub u: mpv_node_u,
    pub format: c_int,
}

#[repr(C)]
pub struct mpv_node_list {
    pub num: c_int,
    pub values: *mut mpv_node,
    pub keys: *mut *mut c_char,
}

#[repr(C)]
pub struct mpv_render_param {
    pub type_: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct mpv_opengl_init_params {
    pub get_proc_address: Option<unsafe extern "C" fn(ctx: *mut c_void, name: *const c_char) -> *mut c_void>,
    pub get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
pub struct mpv_opengl_fbo {
    pub fbo: c_int,
    pub w: c_int,
    pub h: c_int,
    pub internal_format: c_int,
}

pub type mpv_render_update_fn = unsafe extern "C" fn(cb_ctx: *mut c_void);

/// Function table loaded from libmpv-2.dll.
pub struct MpvLib {
    _lib: libloading::Library,
    pub path: PathBuf,
    pub client_api_version: unsafe extern "C" fn() -> std::ffi::c_ulong,
    pub error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    pub free: unsafe extern "C" fn(*mut c_void),
    pub create: unsafe extern "C" fn() -> *mut mpv_handle,
    pub initialize: unsafe extern "C" fn(*mut mpv_handle) -> c_int,
    pub terminate_destroy: unsafe extern "C" fn(*mut mpv_handle),
    pub set_option_string: unsafe extern "C" fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int,
    pub command_async: unsafe extern "C" fn(*mut mpv_handle, u64, *mut *const c_char) -> c_int,
    pub observe_property: unsafe extern "C" fn(*mut mpv_handle, u64, *const c_char, c_int) -> c_int,
    pub request_log_messages: unsafe extern "C" fn(*mut mpv_handle, *const c_char) -> c_int,
    pub wait_event: unsafe extern "C" fn(*mut mpv_handle, f64) -> *mut mpv_event,
    pub wakeup: unsafe extern "C" fn(*mut mpv_handle),
    pub render_context_create:
        unsafe extern "C" fn(*mut *mut mpv_render_context, *mut mpv_handle, *mut mpv_render_param) -> c_int,
    pub render_context_set_update_callback:
        unsafe extern "C" fn(*mut mpv_render_context, Option<mpv_render_update_fn>, *mut c_void),
    pub render_context_update: unsafe extern "C" fn(*mut mpv_render_context) -> u64,
    pub render_context_render: unsafe extern "C" fn(*mut mpv_render_context, *mut mpv_render_param) -> c_int,
    pub render_context_report_swap: unsafe extern "C" fn(*mut mpv_render_context),
    pub render_context_free: unsafe extern "C" fn(*mut mpv_render_context),
}

/// The DLL file name shipped next to the app.
pub const DLL_NAME: &str = "libmpv-2.dll";
/// Environment variable that may point at the DLL (a file) or the folder holding it.
pub const DLL_ENV: &str = "MPV_DLL_PATH";

/// The copy of the DLL the app unpacked from inside its own exe, when it carries one.
static UNPACKED_DLL: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Tells the player where the app unpacked its own copy of the DLL. Only the first call counts.
pub fn set_unpacked_dll(path: PathBuf) {
    let _ = UNPACKED_DLL.set(path);
}

/// Places searched for the DLL, in order:
/// 1. `MPV_DLL_PATH` (a file, or a folder containing `libmpv-2.dll`);
/// 2. the copy the app unpacked from inside its exe ([`set_unpacked_dll`]);
/// 3. the folder of the running executable;
/// 4. `third_party/mpv/` of this crate (development builds only);
/// 5. the bare name, which lets Windows search its usual DLL path.
pub fn dll_candidates(env_value: Option<&str>, unpacked: Option<&Path>, exe_dir: Option<&Path>, crate_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(v) = env_value.filter(|v| !v.trim().is_empty()) {
        let p = PathBuf::from(v.trim());
        if p.extension().map(|e| e.eq_ignore_ascii_case("dll")).unwrap_or(false) {
            out.push(p);
        } else {
            out.push(p.join(DLL_NAME));
        }
    }
    if let Some(p) = unpacked {
        out.push(p.to_path_buf());
    }
    if let Some(d) = exe_dir {
        out.push(d.join(DLL_NAME));
    }
    if let Some(d) = crate_dir {
        out.push(d.join("third_party").join("mpv").join(DLL_NAME));
    }
    out.push(PathBuf::from(DLL_NAME));
    out
}

impl MpvLib {
    /// Finds and loads libmpv-2.dll, trying [`dll_candidates`] in order.
    pub fn load() -> Result<MpvLib, String> {
        let env = std::env::var(DLL_ENV).ok();
        let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
        // Only meaningful while developing: the path of this crate when it was compiled.
        let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let mut tried = Vec::new();
        for cand in dll_candidates(env.as_deref(), UNPACKED_DLL.get().map(PathBuf::as_path), exe_dir.as_deref(), Some(&crate_dir)) {
            let is_bare = cand.components().count() == 1;
            if !is_bare && !cand.is_file() {
                tried.push(format!("{} (not found)", cand.display()));
                continue;
            }
            match unsafe { Self::open(&cand) } {
                Ok(lib) => return Ok(lib),
                Err(e) => tried.push(format!("{} ({e})", cand.display())),
            }
        }
        Err(format!("Could not load {DLL_NAME}. Tried: {}", tried.join("; ")))
    }

    unsafe fn open(path: &Path) -> Result<MpvLib, String> {
        let lib = libloading::Library::new(path).map_err(|e| e.to_string())?;
        macro_rules! sym {
            ($name:literal) => {{
                let s: libloading::Symbol<_> =
                    lib.get(concat!($name, "\0").as_bytes()).map_err(|e| format!("{}: {e}", $name))?;
                *s
            }};
        }
        Ok(MpvLib {
            path: path.to_path_buf(),
            client_api_version: sym!("mpv_client_api_version"),
            error_string: sym!("mpv_error_string"),
            free: sym!("mpv_free"),
            create: sym!("mpv_create"),
            initialize: sym!("mpv_initialize"),
            terminate_destroy: sym!("mpv_terminate_destroy"),
            set_option_string: sym!("mpv_set_option_string"),
            command_async: sym!("mpv_command_async"),
            observe_property: sym!("mpv_observe_property"),
            request_log_messages: sym!("mpv_request_log_messages"),
            wait_event: sym!("mpv_wait_event"),
            wakeup: sym!("mpv_wakeup"),
            render_context_create: sym!("mpv_render_context_create"),
            render_context_set_update_callback: sym!("mpv_render_context_set_update_callback"),
            render_context_update: sym!("mpv_render_context_update"),
            render_context_render: sym!("mpv_render_context_render"),
            render_context_report_swap: sym!("mpv_render_context_report_swap"),
            render_context_free: sym!("mpv_render_context_free"),
            _lib: lib,
        })
    }

    /// mpv's own text for an error code (static string from the library).
    pub fn error_text(&self, code: c_int) -> String {
        unsafe {
            let p = (self.error_string)(code);
            if p.is_null() {
                return format!("mpv error {code}");
            }
            std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_layout_matches_c() {
        // mpv_node is { union (8 bytes), int format } -> 16 bytes on 64-bit.
        assert_eq!(std::mem::size_of::<mpv_node>(), 16);
        assert_eq!(std::mem::size_of::<mpv_event>(), 24);
        assert_eq!(std::mem::size_of::<mpv_opengl_fbo>(), 16);
    }

    #[test]
    fn dll_search_order() {
        let unpacked = Path::new(r"C:\Users\u\AppData\Local\IPTViewer\mpv\abc\libmpv-2.dll");
        let c = dll_candidates(Some(r"D:\x\libmpv-2.dll"), Some(unpacked), Some(Path::new(r"C:\app")), Some(Path::new(r"C:\src\player")));
        assert_eq!(c[0], PathBuf::from(r"D:\x\libmpv-2.dll"));
        assert_eq!(c[1], unpacked.to_path_buf());
        assert_eq!(c[2], PathBuf::from(r"C:\app\libmpv-2.dll"));
        assert_eq!(c[3], PathBuf::from(r"C:\src\player\third_party\mpv\libmpv-2.dll"));
        assert_eq!(c[4], PathBuf::from("libmpv-2.dll"));

        let c = dll_candidates(Some(r"D:\mpvdir"), None, None, None);
        assert_eq!(c[0], PathBuf::from(r"D:\mpvdir\libmpv-2.dll"));
        assert_eq!(c.len(), 2);

        let c = dll_candidates(Some("  "), None, None, None);
        assert_eq!(c, vec![PathBuf::from("libmpv-2.dll")]);
    }
}
