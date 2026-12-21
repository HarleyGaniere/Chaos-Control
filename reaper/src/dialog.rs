//! The settings panel REAPER shows for Chaos Control in Preferences > Control/OSC/Web:
//! MIDI input and output, and a button that opens the editor.
//!
//! On Linux and macOS it is built with SWELL, REAPER's Win32 emulation layer. On Windows no
//! panel is shown yet; the ports then come from chaos-control.toml.

#[cfg(unix)]
pub use swell_dialog::show;

#[cfg(not(unix))]
pub fn show(_parent: reaper_low::raw::HWND, _init: &str) -> reaper_low::raw::HWND {
    std::ptr::null_mut()
}

#[cfg(unix)]
mod swell_dialog {
    use std::ffi::{CString, c_char, c_int};
    use std::ptr::null_mut;
    use std::sync::OnceLock;

    use chaos_core::midi_io;
    use reaper_low::{Swell, raw};

    use crate::port_choice::PortChoice;

    const DIALOG_ID: usize = 0x4C43; // any id unique within this module
    const IDC_INPUT: c_int = 1001;
    const IDC_OUTPUT: c_int = 1002;
    const IDC_EDITOR: c_int = 1003;
    const NO_ID: c_int = -1;

    const SWELL_DLG_WS_CHILD: c_int = 1;
    const SWELL_DLG_WS_NOAUTOSIZE: c_int = 8;
    const CBS_DROPDOWNLIST: c_int = 0x0003;
    const WS_TABSTOP: c_int = 0x0001_0000;
    const BN_CLICKED: usize = 0;
    /// REAPER sends this to collect the config string: wParam = buffer size, lParam = buffer.
    const WM_GET_CONFIG: u32 = raw::WM_USER + 1024;
    /// Same scale REAPER's own SWELL dialogs use for dialog units.
    const SCALE: f32 = 1.7;
    const WIDTH: c_int = 280;
    const HEIGHT: c_int = 80;

    const USE_CONFIG_FILE: &str = "(from chaos-control.toml)";

    /// Layout of SWELL's `SWELL_DialogResourceIndex`.
    #[repr(C)]
    struct DialogResource {
        resid: *const c_char,
        title: *const c_char,
        window_type_flags: c_int,
        create_func: unsafe extern "C" fn(raw::HWND, c_int),
        width: c_int,
        height: c_int,
        next: *mut DialogResource,
    }

    struct Resource(*mut DialogResource);
    // SAFETY: created once, never changed afterwards, only used on REAPER's main thread.
    unsafe impl Send for Resource {}
    unsafe impl Sync for Resource {}

    fn resource() -> *mut DialogResource {
        static RES: OnceLock<Resource> = OnceLock::new();
        RES.get_or_init(|| {
            Resource(Box::into_raw(Box::new(DialogResource {
                resid: DIALOG_ID as *const c_char,
                title: c"Chaos Control".as_ptr(),
                window_type_flags: SWELL_DLG_WS_CHILD,
                create_func: create_controls,
                width: (WIDTH as f32 * SCALE) as c_int,
                height: (HEIGHT as f32 * SCALE) as c_int,
                next: null_mut(),
            })))
        })
        .0
    }

    pub fn show(parent: raw::HWND, init: &str) -> raw::HWND {
        // Handed to WM_INITDIALOG, which runs before SWELL_CreateDialog returns.
        let init = CString::new(init).unwrap_or_default();
        unsafe {
            Swell::get().SWELL_CreateDialog(
                resource() as *mut _,
                DIALOG_ID as *const c_char,
                parent,
                Some(dialog_proc),
                init.as_ptr() as raw::LPARAM,
            )
        }
    }

    unsafe extern "C" fn create_controls(view: raw::HWND, flags: c_int) {
        let s = Swell::get();
        unsafe {
            s.SWELL_MakeSetCurParms(SCALE, SCALE, 0.0, 0.0, view, false, flags & SWELL_DLG_WS_NOAUTOSIZE == 0);
            s.SWELL_MakeLabel(-1, c"MIDI input:".as_ptr(), NO_ID, 6, 8, 52, 10, 0);
            s.SWELL_MakeCombo(IDC_INPUT, 62, 6, 210, 100, CBS_DROPDOWNLIST | WS_TABSTOP);
            s.SWELL_MakeLabel(-1, c"MIDI output:".as_ptr(), NO_ID, 6, 26, 52, 10, 0);
            s.SWELL_MakeCombo(IDC_OUTPUT, 62, 24, 210, 100, CBS_DROPDOWNLIST | WS_TABSTOP);
            s.SWELL_MakeButton(0, c"Open editor...".as_ptr(), IDC_EDITOR, 62, 44, 80, 14, WS_TABSTOP);
            s.SWELL_MakeLabel(
                -1,
                c"Buttons, plugin pages and colours are set in the editor.".as_ptr(),
                NO_ID,
                6,
                64,
                266,
                10,
                0,
            );
            s.SWELL_MakeSetCurParms(1.0, 1.0, 0.0, 0.0, null_mut(), false, false);
        }
    }

    fn fill_combo(dlg: raw::HWND, id: c_int, ports: &[String], selected: Option<&str>) {
        let s = Swell::get();
        unsafe {
            let combo = s.GetDlgItem(dlg, id);
            s.SendMessage(combo, raw::CB_RESETCONTENT, 0, 0);
            let mut items: Vec<String> = vec![USE_CONFIG_FILE.to_string()];
            items.extend(ports.iter().cloned());
            // Keep a saved port selectable even while the device is switched off.
            if let Some(sel) = selected
                && !ports.iter().any(|p| p == sel)
            {
                items.push(sel.to_string());
            }
            let mut index = 0;
            for (i, item) in items.iter().enumerate() {
                let text = CString::new(item.as_str()).unwrap_or_default();
                s.SendMessage(combo, raw::CB_ADDSTRING, 0, text.as_ptr() as raw::LPARAM);
                if i > 0 && Some(item.as_str()) == selected {
                    index = i;
                }
            }
            s.SendMessage(combo, raw::CB_SETCURSEL, index as raw::WPARAM, 0);
        }
    }

    fn selected(dlg: raw::HWND, id: c_int) -> Option<String> {
        let s = Swell::get();
        unsafe {
            let combo = s.GetDlgItem(dlg, id);
            let index = s.SendMessage(combo, raw::CB_GETCURSEL, 0, 0);
            if index <= 0 {
                return None;
            }
            let mut buf = [0 as c_char; 512];
            s.SendMessage(combo, raw::CB_GETLBTEXT, index as raw::WPARAM, buf.as_mut_ptr() as raw::LPARAM);
            let text = std::ffi::CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned();
            (!text.is_empty()).then_some(text)
        }
    }

    unsafe extern "C" fn dialog_proc(
        dlg: raw::HWND,
        msg: raw::UINT,
        wparam: raw::WPARAM,
        lparam: raw::LPARAM,
    ) -> raw::INT_PTR {
        let result = std::panic::catch_unwind(|| match msg {
            raw::WM_INITDIALOG => {
                let init = if lparam == 0 {
                    String::new()
                } else {
                    unsafe { std::ffi::CStr::from_ptr(lparam as *const c_char) }.to_string_lossy().into_owned()
                };
                let choice = PortChoice::parse(&init);
                let (inputs, outputs) = midi_io::list_ports();
                fill_combo(dlg, IDC_INPUT, &inputs, choice.input.as_deref());
                fill_combo(dlg, IDC_OUTPUT, &outputs, choice.output.as_deref());
                0
            }
            WM_GET_CONFIG => {
                if wparam > 1 && lparam != 0 {
                    let choice = PortChoice { input: selected(dlg, IDC_INPUT), output: selected(dlg, IDC_OUTPUT) };
                    let text = choice.encode();
                    let bytes = text.as_bytes();
                    let n = bytes.len().min(wparam - 1);
                    unsafe {
                        std::ptr::copy_nonoverlapping(bytes.as_ptr(), lparam as *mut u8, n);
                        *(lparam as *mut u8).add(n) = 0;
                    }
                }
                0
            }
            raw::WM_COMMAND => {
                if (wparam & 0xFFFF) as c_int == IDC_EDITOR && (wparam >> 16) & 0xFFFF == BN_CLICKED {
                    crate::editor::open();
                }
                0
            }
            _ => 0,
        });
        result.unwrap_or(0)
    }
}
