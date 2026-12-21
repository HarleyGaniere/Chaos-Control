//! Opening the Chaos Control editor (a separate program) from REAPER: from the
//! Control/OSC/Web panel, or with the "Chaos Control: Open editor" action.

use std::ffi::{CStr, c_int, c_void};
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicI32, Ordering};

use chaos_core::Daw;
use reaper_low::Reaper;

use crate::reaper_daw::ReaperDaw;
use crate::surface_bridge::config_path;

const EDITOR_NAME: &str = if cfg!(windows) { "chaos-control-editor.exe" } else { "chaos-control-editor" };

/// Layout of REAPER's `custom_action_register_t`.
#[repr(C)]
struct CustomAction {
    section: c_int,
    id: *const std::ffi::c_char,
    name: *const std::ffi::c_char,
    extra: *mut c_void,
}
// SAFETY: immutable static data only.
unsafe impl Sync for CustomAction {}

static ACTION: CustomAction = CustomAction {
    section: 0,
    id: c"CHAOS_CONTROL_OPEN_EDITOR".as_ptr(),
    name: c"Chaos Control: Open editor".as_ptr(),
    extra: null_mut(),
};
static ACTION_ID: AtomicI32 = AtomicI32::new(0);

pub fn register_action(reaper: &Reaper) {
    unsafe {
        let id = reaper.plugin_register(c"custom_action".as_ptr(), &ACTION as *const CustomAction as *mut c_void);
        ACTION_ID.store(id, Ordering::SeqCst);
        if id != 0 {
            reaper.plugin_register(c"hookcommand".as_ptr(), on_command as *mut c_void);
        }
    }
}

extern "C" fn on_command(command: c_int, _flag: c_int) -> bool {
    if command != 0 && command == ACTION_ID.load(Ordering::SeqCst) {
        let _ = std::panic::catch_unwind(open);
        return true;
    }
    false
}

/// Where the editor is looked for: REAPER's UserPlugins folder first, then the PATH.
fn editor_path(reaper: &Reaper) -> PathBuf {
    let resource = {
        let p = reaper.GetResourcePath();
        if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
    };
    let beside = PathBuf::from(resource).join("UserPlugins").join(EDITOR_NAME);
    if beside.exists() { beside } else { PathBuf::from(EDITOR_NAME) }
}

pub fn open() {
    let reaper = Reaper::get();
    let program = editor_path(reaper);
    if let Err(e) = std::process::Command::new(&program).arg(config_path(reaper)).spawn() {
        ReaperDaw::new(*reaper)
            .log(&format!("could not start the editor ({e}). Copy {EDITOR_NAME} into REAPER's UserPlugins folder."));
    }
}
