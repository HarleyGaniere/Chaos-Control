//! Chaos Control: a native REAPER control surface for the Behringer X-Touch (Mackie Control mode).
//!
//! Built as a REAPER extension (`reaper_chaos_control.dll` / `.dylib` / `.so`) that registers a
//! hidden control surface. It talks to the X-Touch directly over MIDI, so the X-Touch must
//! not be enabled in REAPER's MIDI device preferences or used by another control surface.

pub mod color;
pub mod config;
pub mod daw;
pub mod mcu;
pub mod midi_io;
pub mod surface;

use std::error::Error;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, Ordering};

use reaper_low::PluginContext;
use reaper_macros::reaper_extension_plugin;
use reaper_medium::ReaperSession;

use crate::daw::Daw;
use crate::surface::Surface;

/// The registered surface, so it can blank the device when REAPER quits.
/// Only touched on REAPER's main thread.
static SURFACE: AtomicPtr<Surface> = AtomicPtr::new(null_mut());

extern "C" fn on_reaper_exit() {
    let surface = SURFACE.swap(null_mut(), Ordering::SeqCst);
    if !surface.is_null() {
        // SAFETY: the surface is owned by the session, which is never dropped (see below),
        // and REAPER calls this on the main thread, where nothing else is using it.
        unsafe { (*surface).shutdown() };
    }
}

#[reaper_extension_plugin]
fn plugin_main(context: PluginContext) -> Result<(), Box<dyn Error>> {
    let mut session = ReaperSession::load(context);
    let daw = Daw::new(*session.reaper().low());

    let surface = Box::new(Surface::new(daw));
    // The box's contents keep their address when the box is handed to REAPER.
    SURFACE.store(&*surface as *const Surface as *mut Surface, Ordering::SeqCst);
    session.plugin_register_add_csurf_inst(surface)?;
    daw.register_atexit(on_reaper_exit);

    // The session must live as long as REAPER does; it unregisters everything when dropped.
    Box::leak(Box::new(session));
    Ok(())
}
