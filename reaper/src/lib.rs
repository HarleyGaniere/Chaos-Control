//! Chaos Control for REAPER: a REAPER extension (`reaper_chaos_control.dll` / `.dylib` / `.so`).
//!
//! It adds "Chaos Control (Behringer X-Touch)" to Preferences > Control/OSC/Web, where it is
//! added and configured like any other control surface, and an "Chaos Control: Open editor"
//! action. The surface talks to the X-Touch directly over MIDI, so the X-Touch must not be
//! enabled in REAPER's MIDI device preferences.

mod dialog;
mod editor;
mod port_choice;
mod reaper_daw;
mod surface_bridge;

use std::error::Error;

use reaper_low::{PluginContext, Reaper};
use reaper_macros::reaper_extension_plugin;

#[reaper_extension_plugin]
fn plugin_main(context: PluginContext) -> Result<(), Box<dyn Error>> {
    let _ = Reaper::make_available_globally(Reaper::load(context));
    #[cfg(unix)]
    let _ = reaper_low::Swell::make_available_globally(reaper_low::Swell::load(context));
    let reaper = Reaper::get();
    surface_bridge::register(reaper)?;
    editor::register_action(reaper);
    Ok(())
}
