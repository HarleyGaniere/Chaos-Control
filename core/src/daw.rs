//! What the surface needs from a DAW. Each DAW connector (REAPER, later Ardour) implements
//! this trait; the surface logic in [`crate::surface`] only ever talks to it.
//!
//! All methods are called from one thread (the DAW's main/UI thread for in-process
//! connectors). Volumes are linear gain (1.0 = 0 dB), pan and width go from -1 to 1, and
//! plugin parameter values are normalized to 0..1.

use std::fmt::Debug;
use std::hash::Hash;

use crate::config::CommandRef;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub struct PlayState {
    pub playing: bool,
    pub paused: bool,
    pub recording: bool,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AutoMode {
    /// REAPER's "Trim/Read", Ardour's "Manual".
    TrimRead,
    Read,
    Touch,
    Write,
    Latch,
}

/// Which control of a track is being touched (for touch / latch automation).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TouchKind {
    Volume,
    Pan,
    Width,
}

pub trait Daw {
    /// A handle to a track. Must stay cheap to copy and compare.
    type Track: Copy + Eq + Hash + Debug;
    /// A resolved action / command.
    type Command: Copy + Eq + Debug;

    /// Show a message to the user (REAPER: console window).
    fn log(&self, msg: &str);

    // ----- Tracks -----

    /// Number of tracks, without master. `mixer` = only tracks visible in the mixer.
    fn track_count(&self, mixer: bool) -> u32;
    /// Track by 0-based index, without master.
    fn track(&self, index: u32, mixer: bool) -> Option<Self::Track>;
    fn master(&self) -> Self::Track;
    /// Whether a handle kept from earlier still points at an existing track.
    fn is_valid(&self, t: Self::Track) -> bool;
    fn name(&self, t: Self::Track) -> String;
    /// Custom track color as RGB, if the track has one.
    fn color(&self, t: Self::Track) -> Option<(u8, u8, u8)>;
    /// Volume and pan as shown in the DAW's track UI.
    fn vol_pan(&self, t: Self::Track) -> (f64, f64);
    fn width(&self, t: Self::Track) -> f64;
    fn is_muted(&self, t: Self::Track) -> bool;
    fn is_soloed(&self, t: Self::Track) -> bool;
    fn is_armed(&self, t: Self::Track) -> bool;
    fn is_selected(&self, t: Self::Track) -> bool;
    /// Current peak of the track's output in dBFS.
    fn peak_db(&self, t: Self::Track) -> f64;
    fn set_volume(&self, t: Self::Track, volume: f64);
    fn set_pan(&self, t: Self::Track, pan: f64);
    fn set_width(&self, t: Self::Track, width: f64);
    fn toggle_mute(&self, t: Self::Track);
    fn toggle_solo(&self, t: Self::Track);
    fn toggle_arm(&self, t: Self::Track);
    fn select_only(&self, t: Self::Track);
    fn toggle_selected(&self, t: Self::Track);
    fn selected_tracks(&self) -> Vec<Self::Track>;
    fn auto_mode(&self, t: Self::Track) -> Option<AutoMode>;
    fn set_auto_mode(&self, t: Self::Track, mode: AutoMode);

    // ----- Sends -----

    fn send_count(&self, t: Self::Track) -> u32;
    fn send_volume(&self, t: Self::Track, send: u32) -> f64;
    fn set_send_volume(&self, t: Self::Track, send: u32, volume: f64);

    // ----- Plugins -----

    fn fx_count(&self, t: Self::Track) -> u32;
    fn fx_name(&self, t: Self::Track, fx: u32) -> String;
    /// Find a plugin by name on the track, adding it if `insert` is true.
    fn fx_by_name(&self, t: Self::Track, name: &str, insert: bool) -> Option<u32>;
    fn fx_is_open(&self, t: Self::Track, fx: u32) -> bool;
    /// Open the plugin's window (`true`) or close it.
    fn fx_show(&self, t: Self::Track, fx: u32, show: bool);
    fn param_count(&self, t: Self::Track, fx: u32) -> u32;
    fn param_name(&self, t: Self::Track, fx: u32, param: u32) -> String;
    fn param_value(&self, t: Self::Track, fx: u32, param: u32) -> f64;
    /// Value as the plugin displays it, e.g. "-12.0 dB".
    fn param_text(&self, t: Self::Track, fx: u32, param: u32) -> String;
    fn set_param(&self, t: Self::Track, fx: u32, param: u32, value: f64);
    /// The text the plugin would show for the 0..1 value `value`, if it can tell.
    fn param_text_at(&self, _t: Self::Track, _fx: u32, _param: u32, _value: f64) -> Option<String> {
        None
    }
    /// The plugin whose window has focus, if any.
    fn focused_fx(&self) -> Option<(Self::Track, u32)>;

    // ----- Actions -----

    /// Look up an action from the config file. `None` if the DAW doesn't know it.
    fn resolve_command(&self, command: &CommandRef) -> Option<Self::Command>;
    fn run_command(&self, command: Self::Command);
    /// On/off state of the action, or `None` if it has no state.
    fn command_state(&self, command: Self::Command) -> Option<bool>;

    // ----- Transport and editing -----

    fn play_state(&self) -> PlayState;
    fn play(&self);
    fn stop(&self);
    fn record(&self);
    /// One step of rewind / fast forward (called repeatedly while the button is held).
    fn rewind(&self);
    fn fast_forward(&self);
    fn go_start(&self);
    fn go_end(&self);
    fn repeat(&self) -> bool;
    fn toggle_repeat(&self);
    fn undo(&self);
    fn redo(&self);
    fn unsolo_all(&self);
    fn unmute_all(&self);
    fn any_solo(&self) -> bool;
    /// Zoom the arrange view: `x` horizontally, `y` vertically (-1, 0 or 1).
    fn zoom(&self, x: i32, y: i32);
    /// Play position while playing, edit cursor otherwise, in seconds.
    fn position(&self) -> f64;
    /// Bar (1-based), beat (1-based) and fraction of the beat at `time`.
    fn bars_beats(&self, time: f64) -> (i32, i32, f64);
    /// Move the edit cursor by quarter notes.
    fn move_cursor_qn(&self, qn: f64);

    // ----- Fader law -----

    /// Linear volume -> fader position 0..1, using the DAW's own fader curve.
    fn volume_to_fader(&self, volume: f64) -> f64;
    fn fader_to_volume(&self, position: f64) -> f64;
}

pub fn amp_to_db(amp: f64) -> f64 {
    if amp <= 1e-8 { -160.0 } else { 20.0 * amp.log10() }
}

pub fn db_to_amp(db: f64) -> f64 {
    if db <= -150.0 { 0.0 } else { 10f64.powf(db / 20.0) }
}
