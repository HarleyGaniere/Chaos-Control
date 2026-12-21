//! Registers Chaos Control as a control surface type in REAPER's Control/OSC/Web preferences,
//! and connects REAPER's C++ surface objects (see `cpp/surface_bridge.cpp`) to the shared
//! surface logic.

use std::cell::Cell;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::ptr::null_mut;

use chaos_core::{CONFIG_FILE, Surface, TouchKind};
use reaper_low::{Reaper, raw};

use crate::port_choice::PortChoice;
use crate::reaper_daw::{ReaperDaw, Track};

/// Identifies the surface type in reaper.ini. Letters and digits only.
const TYPE_STRING: &CStr = c"CHAOSCONTROL";
const DESC_STRING: &CStr = c"Chaos Control (Behringer X-Touch)";
/// REAPER asks whether GetTouchState also understands width (isPan == 2).
const CSURF_EXT_SUPPORTS_EXTENDED_TOUCH: c_int = 0x0008_0001;

/// Layout of REAPER's `reaper_csurf_reg_t`.
#[repr(C)]
struct CsurfReg {
    type_string: *const c_char,
    desc_string: *const c_char,
    create: unsafe extern "C" fn(*const c_char, *const c_char, *mut c_int) -> *mut raw::IReaperControlSurface,
    show_config: unsafe extern "C" fn(*const c_char, raw::HWND, *const c_char) -> raw::HWND,
}

// SAFETY: only immutable static data and function pointers.
unsafe impl Sync for CsurfReg {}

static REGISTRATION: CsurfReg =
    CsurfReg { type_string: TYPE_STRING.as_ptr(), desc_string: DESC_STRING.as_ptr(), create, show_config };

unsafe extern "C" {
    fn chaos_cs_create(instance: *mut c_void) -> *mut raw::IReaperControlSurface;
}

pub fn register(reaper: &Reaper) -> Result<(), &'static str> {
    let ok = unsafe { reaper.plugin_register(c"csurf".as_ptr(), &REGISTRATION as *const CsurfReg as *mut c_void) };
    if ok == 0 { Err("REAPER refused to register the Chaos Control surface") } else { Ok(()) }
}

/// One surface added in Control/OSC/Web.
struct Instance {
    surface: Surface<ReaperDaw>,
    config_string: CString,
    desc: CString,
    /// REAPER asked to close without resetting the device.
    no_reset: Cell<bool>,
}

pub fn config_path(reaper: &Reaper) -> PathBuf {
    let p = reaper.GetResourcePath();
    let dir = if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() };
    PathBuf::from(dir).join(CONFIG_FILE)
}

fn c_str(p: *const c_char) -> String {
    if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
}

/// Runs `f`, turning a panic into `fallback` so it never unwinds into REAPER.
fn guard<R>(fallback: R, f: impl FnOnce() -> R) -> R {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}

/// # Safety
/// `t` must be a pointer handed out by [`create`] and not yet dropped.
unsafe fn instance<'a>(t: *mut c_void) -> &'a Instance {
    unsafe { &*(t as *const Instance) }
}

unsafe extern "C" fn create(
    _type: *const c_char,
    config: *const c_char,
    _err_stats: *mut c_int,
) -> *mut raw::IReaperControlSurface {
    guard(null_mut(), || {
        let reaper = Reaper::get();
        let choice = PortChoice::parse(&c_str(config));
        let surface = Surface::new(ReaperDaw::new(*reaper), config_path(reaper));
        surface.set_ports(choice.input.clone(), choice.output.clone());
        let desc = match (&choice.input, &choice.output) {
            (None, None) => "Chaos Control (ports from chaos-control.toml)".to_string(),
            (i, o) => format!(
                "Chaos Control (in: {}, out: {})",
                i.as_deref().unwrap_or("from config"),
                o.as_deref().unwrap_or("from config")
            ),
        };
        let instance = Box::new(Instance {
            surface,
            config_string: CString::new(choice.encode()).unwrap_or_default(),
            desc: CString::new(desc).unwrap_or_default(),
            no_reset: Cell::new(false),
        });
        unsafe { chaos_cs_create(Box::into_raw(instance) as *mut c_void) }
    })
}

unsafe extern "C" fn show_config(_type: *const c_char, parent: raw::HWND, init: *const c_char) -> raw::HWND {
    guard(null_mut(), || crate::dialog::show(parent, &c_str(init)))
}

#[unsafe(no_mangle)]
extern "C" fn chaos_cs_type_string(_t: *mut c_void) -> *const c_char {
    TYPE_STRING.as_ptr()
}

#[unsafe(no_mangle)]
extern "C" fn chaos_cs_desc_string(t: *mut c_void) -> *const c_char {
    unsafe { instance(t) }.desc.as_ptr()
}

#[unsafe(no_mangle)]
extern "C" fn chaos_cs_config_string(t: *mut c_void) -> *const c_char {
    unsafe { instance(t) }.config_string.as_ptr()
}

#[unsafe(no_mangle)]
extern "C" fn chaos_cs_close_no_reset(t: *mut c_void) {
    unsafe { instance(t) }.no_reset.set(true);
}

#[unsafe(no_mangle)]
extern "C" fn chaos_cs_run(t: *mut c_void) {
    guard((), || unsafe { instance(t) }.surface.run());
}

#[unsafe(no_mangle)]
extern "C" fn chaos_cs_set_surface_volume(t: *mut c_void, _track: *mut raw::MediaTrack, _volume: f64) {
    guard((), || unsafe { instance(t) }.surface.on_volume_changed());
}

#[unsafe(no_mangle)]
extern "C" fn chaos_cs_set_surface_pan(t: *mut c_void, _track: *mut raw::MediaTrack, _pan: f64) {
    guard((), || unsafe { instance(t) }.surface.on_pan_changed());
}

#[unsafe(no_mangle)]
extern "C" fn chaos_cs_get_touch_state(t: *mut c_void, track: *mut raw::MediaTrack, is_pan: c_int) -> bool {
    guard(false, || {
        let kind = match is_pan {
            0 => TouchKind::Volume,
            1 => TouchKind::Pan,
            2 => TouchKind::Width,
            _ => return false,
        };
        Track::from_reaper(track).is_some_and(|t2| unsafe { instance(t) }.surface.is_touched(t2, kind))
    })
}

#[unsafe(no_mangle)]
extern "C" fn chaos_cs_extended(
    _t: *mut c_void,
    call: c_int,
    _parm1: *mut c_void,
    _parm2: *mut c_void,
    _parm3: *mut c_void,
) -> c_int {
    if call == CSURF_EXT_SUPPORTS_EXTENDED_TOUCH { 1 } else { 0 }
}

/// REAPER deleted the surface (removed, Preferences applied, or REAPER quitting).
#[unsafe(no_mangle)]
extern "C" fn chaos_cs_drop(t: *mut c_void) {
    guard((), || {
        // SAFETY: REAPER deletes each surface once; the pointer came from `create`.
        let instance = unsafe { Box::from_raw(t as *mut Instance) };
        if !instance.no_reset.get() {
            instance.surface.shutdown();
        }
    });
}
