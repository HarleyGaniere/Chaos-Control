//! Chaos Control core: everything about driving a Behringer X-Touch that doesn't depend on
//! a particular DAW. DAW connectors implement [`daw::Daw`] and drive a [`surface::Surface`].

pub mod action_list;
pub mod color;
pub mod config;
pub mod daw;
pub mod log_file;
pub mod mcu;
pub mod midi_io;
#[cfg(test)]
mod mock;
pub mod plugin_cache;
pub mod snap;
pub mod surface;

pub use daw::{AutoMode, Daw, PlayState, TouchKind};
pub use surface::{CONFIG_FILE, Surface};
