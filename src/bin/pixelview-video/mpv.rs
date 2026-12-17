//! refid: 177

use std::ffi::{CStr, CString, c_char, c_double, c_int, c_void};

unsafe extern "C" {
    fn dlopen(file: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlerror() -> *mut c_char;
}

const RTLD_NOW: c_int = 2;

pub type Handle = *mut c_void;
pub type RenderContext = *mut c_void;

pub const FORMAT_FLAG: c_int = 3;
pub const FORMAT_INT64: c_int = 4;
pub const FORMAT_DOUBLE: c_int = 5;

pub const EVENT_SHUTDOWN: c_int = 1;
pub const EVENT_END_FILE: c_int = 7;
pub const EVENT_SEEK: c_int = 20;
pub const EVENT_PLAYBACK_RESTART: c_int = 21;
pub const EVENT_PROPERTY_CHANGE: c_int = 22;

pub const END_FILE_REASON_ERROR: c_int = 4;

pub const RENDER_PARAM_INVALID: c_int = 0;
pub const RENDER_PARAM_API_TYPE: c_int = 1;
pub const RENDER_PARAM_NEXT_FRAME_INFO: c_int = 11;
pub const RENDER_PARAM_BLOCK_FOR_TARGET_TIME: c_int = 12;
pub const RENDER_PARAM_SKIP_RENDERING: c_int = 13;
pub const RENDER_PARAM_SW_SIZE: c_int = 17;
pub const RENDER_PARAM_SW_FORMAT: c_int = 18;
pub const RENDER_PARAM_SW_STRIDE: c_int = 19;
pub const RENDER_PARAM_SW_POINTER: c_int = 20;
pub const RENDER_UPDATE_FRAME: u64 = 1;
pub const RENDER_FRAME_INFO_REDRAW: u64 = 2;

#[repr(C)]
pub struct Event {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct EventProperty {
    pub name: *const c_char,
    pub format: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct EventEndFile {
    pub reason: c_int,
    pub error: c_int,
    pub playlist_entry_id: i64,
    pub playlist_insert_id: i64,
    pub playlist_insert_num_entries: c_int,
}

#[repr(C)]
pub struct RenderParam {
    pub kind: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct RenderFrameInfo {
    pub flags: u64,
    pub target_time: i64,
}

pub type UpdateCallback = unsafe extern "C" fn(*mut c_void);

macro_rules! api {
    ($($name:ident: fn($($argument:ty),*) $(-> $result:ty)?;)*) => {
        pub struct Api {
            $(pub $name: unsafe extern "C" fn($($argument),*) $(-> $result)?,)*
        }

        impl Api {
            fn resolve(library: *mut c_void, file: &str) -> Result<Api, String> {
                Ok(Api {
                    $($name: {
                        let symbol = unsafe { dlsym(library, concat!(stringify!($name), "\0").as_ptr().cast()) };
                        if symbol.is_null() {
                            return Err(format!("{file} lacks the function {}; libmpv is too old", stringify!($name)));
                        }
                        unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn($($argument),*) $(-> $result)?>(symbol) }
                    },)*
                })
            }
        }
    };
}

api! {
    mpv_create: fn() -> Handle;
    mpv_initialize: fn(Handle) -> c_int;
    mpv_set_option_string: fn(Handle, *const c_char, *const c_char) -> c_int;
    mpv_command: fn(Handle, *const *const c_char) -> c_int;
    mpv_observe_property: fn(Handle, u64, *const c_char, c_int) -> c_int;
    mpv_get_property: fn(Handle, *const c_char, c_int, *mut c_void) -> c_int;
    mpv_wait_event: fn(Handle, c_double) -> *mut Event;
    mpv_wakeup: fn(Handle);
    mpv_error_string: fn(c_int) -> *const c_char;
    mpv_terminate_destroy: fn(Handle);
    mpv_render_context_create: fn(*mut RenderContext, Handle, *mut RenderParam) -> c_int;
    mpv_render_context_set_update_callback: fn(RenderContext, Option<UpdateCallback>, *mut c_void);
    mpv_render_context_update: fn(RenderContext) -> u64;
    mpv_render_context_get_info: fn(RenderContext, RenderParam) -> c_int;
    mpv_render_context_render: fn(RenderContext, *mut RenderParam) -> c_int;
    mpv_render_context_free: fn(RenderContext);
}

/// refid: 178
pub fn load(file: &str) -> Result<&'static Api, String> {
    let name = CString::new(file).map_err(|_| format!("Invalid libmpv name: {file}"))?;
    let library = unsafe { dlopen(name.as_ptr(), RTLD_NOW) };
    if library.is_null() {
        let reason = unsafe { dlerror() };
        let reason = if reason.is_null() { "unknown reason".into() } else { unsafe { CStr::from_ptr(reason) }.to_string_lossy() };
        return Err(format!("Video playback needs libmpv ({file}), which could not be loaded: {reason}"));
    }
    Ok(Box::leak(Box::new(Api::resolve(library, file)?)))
}

impl Api {
    pub fn error_text(&self, code: c_int) -> String {
        let text = unsafe { (self.mpv_error_string)(code) };
        if text.is_null() { format!("error {code}") } else { unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned() }
    }
}

/// refid: 179
#[derive(Clone, Copy)]
pub struct Player {
    pub api: &'static Api,
    pub handle: Handle,
}

unsafe impl Send for Player {}
unsafe impl Sync for Player {}

fn c_string(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

impl Player {
    pub fn set_option(&self, name: &str, value: &str) -> Result<(), String> {
        let code = unsafe { (self.api.mpv_set_option_string)(self.handle, c_string(name).as_ptr(), c_string(value).as_ptr()) };
        if code < 0 { Err(format!("mpv option {name}={value}: {}", self.api.error_text(code))) } else { Ok(()) }
    }

    /// refid: 180
    pub fn command(&self, words: &[&str]) {
        let strings: Vec<CString> = words.iter().map(|word| c_string(word)).collect();
        let mut pointers: Vec<*const c_char> = strings.iter().map(|word| word.as_ptr()).collect();
        pointers.push(std::ptr::null());
        let code = unsafe { (self.api.mpv_command)(self.handle, pointers.as_ptr()) };
        if code < 0 {
            eprintln!("pixelview-video: {} failed: {}", words.join(" "), self.api.error_text(code));
        }
    }

    pub fn observe(&self, id: u64, name: &str, format: c_int) {
        unsafe { (self.api.mpv_observe_property)(self.handle, id, c_string(name).as_ptr(), format) };
    }

    pub fn double(&self, name: &str) -> Option<f64> {
        let mut value: f64 = 0.0;
        let code = unsafe { (self.api.mpv_get_property)(self.handle, c_string(name).as_ptr(), FORMAT_DOUBLE, (&raw mut value).cast()) };
        (code >= 0).then_some(value)
    }

    pub fn integer(&self, name: &str) -> Option<i64> {
        let mut value: i64 = 0;
        let code = unsafe { (self.api.mpv_get_property)(self.handle, c_string(name).as_ptr(), FORMAT_INT64, (&raw mut value).cast()) };
        (code >= 0).then_some(value)
    }

    pub fn flag(&self, name: &str) -> Option<bool> {
        let mut value: c_int = 0;
        let code = unsafe { (self.api.mpv_get_property)(self.handle, c_string(name).as_ptr(), FORMAT_FLAG, (&raw mut value).cast()) };
        (code >= 0).then_some(value != 0)
    }

    pub fn wake(&self) {
        unsafe { (self.api.mpv_wakeup)(self.handle) };
    }
}
