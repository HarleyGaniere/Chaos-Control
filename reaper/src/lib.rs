//! Chaos Control for REAPER: a REAPER extension (`reaper_chaos_control.dll` / `.dylib` / `.so`)
//! that runs the shared Chaos Control surface inside REAPER.
//!
//! It registers a hidden control surface and talks to the X-Touch directly over MIDI, so the
//! X-Touch must not be enabled in REAPER's MIDI device preferences or used by another surface.

mod reaper_daw;

use std::error::Error;
use std::fmt;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, Ordering};

use chaos_core::{CONFIG_FILE, Surface, TouchKind};
use reaper_low::PluginContext;
use reaper_macros::reaper_extension_plugin;
use reaper_medium::{
    ControlSurface, GetTouchStateArgs, ReaperSession, SetSurfacePanArgs, SetSurfaceVolumeArgs, TouchedParameterType,
};

use crate::reaper_daw::{ReaperDaw, Track};

/// Forwards REAPER's control surface callbacks to the shared surface.
struct ReaperSurface(Surface<ReaperDaw>);

impl fmt::Debug for ReaperSurface {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Chaos Control")
    }
}

impl ControlSurface for ReaperSurface {
    fn run(&mut self) {
        self.0.run();
    }

    fn set_surface_volume(&self, _args: SetSurfaceVolumeArgs) {
        self.0.on_volume_changed();
    }

    fn set_surface_pan(&self, _args: SetSurfacePanArgs) {
        self.0.on_pan_changed();
    }

    fn get_touch_state(&self, args: GetTouchStateArgs) -> bool {
        let kind = match args.parameter_type {
            TouchedParameterType::Volume => TouchKind::Volume,
            TouchedParameterType::Pan => TouchKind::Pan,
            TouchedParameterType::Width => TouchKind::Width,
            _ => return false,
        };
        Track::from_reaper(args.track.as_ptr()).is_some_and(|t| self.0.is_touched(t, kind))
    }
}

/// The registered surface, so it can blank the device when REAPER quits.
/// Only touched on REAPER's main thread.
static SURFACE: AtomicPtr<ReaperSurface> = AtomicPtr::new(null_mut());

extern "C" fn on_reaper_exit() {
    let surface = SURFACE.swap(null_mut(), Ordering::SeqCst);
    if !surface.is_null() {
        // SAFETY: the surface is owned by the session, which is never dropped (see below),
        // and REAPER calls this on the main thread, where nothing else is using it.
        unsafe { (*surface).0.shutdown() };
    }
}

#[reaper_extension_plugin]
fn plugin_main(context: PluginContext) -> Result<(), Box<dyn Error>> {
    let mut session = ReaperSession::load(context);
    let daw = ReaperDaw::new(*session.reaper().low());

    let config_path = PathBuf::from(daw.resource_path()).join(CONFIG_FILE);
    let surface = Box::new(ReaperSurface(Surface::new(daw, config_path)));
    // The box's contents keep their address when the box is handed to REAPER.
    SURFACE.store(&*surface as *const ReaperSurface as *mut ReaperSurface, Ordering::SeqCst);
    session.plugin_register_add_csurf_inst(surface)?;
    daw.register_atexit(on_reaper_exit);

    // The session must live as long as REAPER does; it unregisters everything when dropped.
    Box::leak(Box::new(session));
    Ok(())
}
