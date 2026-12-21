//! An in-memory DAW for testing the surface logic without a real DAW.

use std::cell::RefCell;

use crate::config::CommandRef;
use crate::daw::{AutoMode, Daw, PlayState};

pub const MASTER: usize = 1000;

#[derive(Clone, Debug, Default)]
pub struct MockFx {
    pub name: String,
    pub params: Vec<(String, f64)>,
    /// Shown range and unit per parameter, for `param_text_at` (missing: the plugin can't tell).
    pub display: Vec<Option<(f64, f64, String)>>,
    pub open: bool,
}

#[derive(Clone, Debug)]
pub struct MockTrack {
    pub name: String,
    pub color: Option<(u8, u8, u8)>,
    pub volume: f64,
    pub pan: f64,
    pub width: f64,
    pub muted: bool,
    pub soloed: bool,
    pub armed: bool,
    pub selected: bool,
    pub sends: Vec<f64>,
    pub fx: Vec<MockFx>,
    pub auto: AutoMode,
}

impl MockTrack {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            color: None,
            volume: 1.0,
            pan: 0.0,
            width: 1.0,
            muted: false,
            soloed: false,
            armed: false,
            selected: false,
            sends: Vec::new(),
            fx: Vec::new(),
            auto: AutoMode::TrimRead,
        }
    }
}

#[derive(Debug)]
pub struct MockState {
    pub tracks: Vec<MockTrack>,
    pub master: MockTrack,
    pub commands_run: Vec<i32>,
    pub log: Vec<String>,
    pub play: PlayState,
    pub repeat: bool,
    pub cursor_qn: f64,
}

#[derive(Debug)]
pub struct MockDaw {
    pub state: RefCell<MockState>,
}

impl MockDaw {
    pub fn with_tracks(n: usize) -> Self {
        let tracks = (0..n).map(|i| MockTrack::new(&format!("Track {}", i + 1))).collect();
        MockDaw {
            state: RefCell::new(MockState {
                tracks,
                master: MockTrack::new("MASTER"),
                commands_run: Vec::new(),
                log: Vec::new(),
                play: PlayState::default(),
                repeat: false,
                cursor_qn: 0.0,
            }),
        }
    }

    fn with_track<R>(&self, t: usize, f: impl FnOnce(&mut MockTrack) -> R) -> R {
        let mut s = self.state.borrow_mut();
        if t == MASTER { f(&mut s.master) } else { f(&mut s.tracks[t]) }
    }
}

impl Daw for MockDaw {
    type Track = usize;
    type Command = i32;

    fn log(&self, msg: &str) {
        self.state.borrow_mut().log.push(msg.to_string());
    }

    fn track_count(&self, _mixer: bool) -> u32 {
        self.state.borrow().tracks.len() as u32
    }
    fn track(&self, index: u32, _mixer: bool) -> Option<usize> {
        ((index as usize) < self.state.borrow().tracks.len()).then_some(index as usize)
    }
    fn master(&self) -> usize {
        MASTER
    }
    fn is_valid(&self, t: usize) -> bool {
        t == MASTER || t < self.state.borrow().tracks.len()
    }
    fn name(&self, t: usize) -> String {
        self.with_track(t, |t| t.name.clone())
    }
    fn color(&self, t: usize) -> Option<(u8, u8, u8)> {
        self.with_track(t, |t| t.color)
    }
    fn vol_pan(&self, t: usize) -> (f64, f64) {
        self.with_track(t, |t| (t.volume, t.pan))
    }
    fn width(&self, t: usize) -> f64 {
        self.with_track(t, |t| t.width)
    }
    fn is_muted(&self, t: usize) -> bool {
        self.with_track(t, |t| t.muted)
    }
    fn is_soloed(&self, t: usize) -> bool {
        self.with_track(t, |t| t.soloed)
    }
    fn is_armed(&self, t: usize) -> bool {
        self.with_track(t, |t| t.armed)
    }
    fn is_selected(&self, t: usize) -> bool {
        self.with_track(t, |t| t.selected)
    }
    fn peak_db(&self, _t: usize) -> f64 {
        -160.0
    }
    fn set_volume(&self, t: usize, volume: f64) {
        self.with_track(t, |t| t.volume = volume)
    }
    fn set_pan(&self, t: usize, pan: f64) {
        self.with_track(t, |t| t.pan = pan.clamp(-1.0, 1.0))
    }
    fn set_width(&self, t: usize, width: f64) {
        self.with_track(t, |t| t.width = width.clamp(-1.0, 1.0))
    }
    fn toggle_mute(&self, t: usize) {
        self.with_track(t, |t| t.muted = !t.muted)
    }
    fn toggle_solo(&self, t: usize) {
        self.with_track(t, |t| t.soloed = !t.soloed)
    }
    fn toggle_arm(&self, t: usize) {
        self.with_track(t, |t| t.armed = !t.armed)
    }
    fn select_only(&self, t: usize) {
        let mut s = self.state.borrow_mut();
        for (i, track) in s.tracks.iter_mut().enumerate() {
            track.selected = i == t;
        }
    }
    fn toggle_selected(&self, t: usize) {
        self.with_track(t, |t| t.selected = !t.selected)
    }
    fn selected_tracks(&self) -> Vec<usize> {
        self.state.borrow().tracks.iter().enumerate().filter(|(_, t)| t.selected).map(|(i, _)| i).collect()
    }
    fn auto_mode(&self, t: usize) -> Option<AutoMode> {
        Some(self.with_track(t, |t| t.auto))
    }
    fn set_auto_mode(&self, t: usize, mode: AutoMode) {
        self.with_track(t, |t| t.auto = mode)
    }

    fn send_count(&self, t: usize) -> u32 {
        self.with_track(t, |t| t.sends.len() as u32)
    }
    fn send_volume(&self, t: usize, send: u32) -> f64 {
        self.with_track(t, |t| t.sends[send as usize])
    }
    fn set_send_volume(&self, t: usize, send: u32, volume: f64) {
        self.with_track(t, |t| t.sends[send as usize] = volume)
    }

    fn fx_count(&self, t: usize) -> u32 {
        self.with_track(t, |t| t.fx.len() as u32)
    }
    fn fx_name(&self, t: usize, fx: u32) -> String {
        self.with_track(t, |t| t.fx[fx as usize].name.clone())
    }
    fn fx_by_name(&self, t: usize, name: &str, insert: bool) -> Option<u32> {
        self.with_track(t, |t| {
            let found = t.fx.iter().position(|f| f.name.contains(name));
            match found {
                Some(i) => Some(i as u32),
                None if insert => {
                    t.fx.push(MockFx { name: name.into(), ..Default::default() });
                    Some(t.fx.len() as u32 - 1)
                }
                None => None,
            }
        })
    }
    fn fx_is_open(&self, t: usize, fx: u32) -> bool {
        self.with_track(t, |t| t.fx[fx as usize].open)
    }
    fn fx_show(&self, t: usize, fx: u32, show: bool) {
        self.with_track(t, |t| t.fx[fx as usize].open = show)
    }
    fn param_count(&self, t: usize, fx: u32) -> u32 {
        self.with_track(t, |t| t.fx[fx as usize].params.len() as u32)
    }
    fn param_name(&self, t: usize, fx: u32, param: u32) -> String {
        self.with_track(t, |t| t.fx[fx as usize].params[param as usize].0.clone())
    }
    fn param_value(&self, t: usize, fx: u32, param: u32) -> f64 {
        self.with_track(t, |t| t.fx[fx as usize].params[param as usize].1)
    }
    fn param_text(&self, t: usize, fx: u32, param: u32) -> String {
        format!("{:.2}", self.param_value(t, fx, param))
    }
    fn set_param(&self, t: usize, fx: u32, param: u32, value: f64) {
        self.with_track(t, |t| t.fx[fx as usize].params[param as usize].1 = value.clamp(0.0, 1.0))
    }
    fn param_text_at(&self, t: usize, fx: u32, param: u32, value: f64) -> Option<String> {
        self.with_track(t, |t| {
            let (min, max, unit) = t.fx[fx as usize].display.get(param as usize)?.clone()?;
            Some(format!("{:.2} {unit}", min + (max - min) * value))
        })
    }
    fn focused_fx(&self) -> Option<(usize, u32)> {
        None
    }

    fn resolve_command(&self, command: &CommandRef) -> Option<i32> {
        match command {
            CommandRef::Id(id) => Some(*id),
            CommandRef::Name(n) if n == "_KNOWN" => Some(55555),
            CommandRef::Name(_) => None,
        }
    }
    fn run_command(&self, command: i32) {
        self.state.borrow_mut().commands_run.push(command);
    }
    fn command_state(&self, _command: i32) -> Option<bool> {
        None
    }

    fn play_state(&self) -> PlayState {
        self.state.borrow().play
    }
    fn play(&self) {
        self.state.borrow_mut().play.playing = true;
    }
    fn stop(&self) {
        self.state.borrow_mut().play = PlayState::default();
    }
    fn record(&self) {
        self.state.borrow_mut().play.recording = true;
    }
    fn rewind(&self) {}
    fn fast_forward(&self) {}
    fn go_start(&self) {}
    fn go_end(&self) {}
    fn repeat(&self) -> bool {
        self.state.borrow().repeat
    }
    fn toggle_repeat(&self) {
        let mut s = self.state.borrow_mut();
        s.repeat = !s.repeat;
    }
    fn undo(&self) {}
    fn redo(&self) {}
    fn unsolo_all(&self) {
        self.state.borrow_mut().tracks.iter_mut().for_each(|t| t.soloed = false);
    }
    fn unmute_all(&self) {
        self.state.borrow_mut().tracks.iter_mut().for_each(|t| t.muted = false);
    }
    fn any_solo(&self) -> bool {
        self.state.borrow().tracks.iter().any(|t| t.soloed)
    }
    fn zoom(&self, _x: i32, _y: i32) {}
    fn position(&self) -> f64 {
        0.0
    }
    fn bars_beats(&self, _time: f64) -> (i32, i32, f64) {
        (1, 1, 0.0)
    }
    fn move_cursor_qn(&self, qn: f64) {
        self.state.borrow_mut().cursor_qn += qn;
    }

    /// Simple linear law for tests: fader 0.5 = 0 dB, fader 1.0 = +6 dB.
    fn volume_to_fader(&self, volume: f64) -> f64 {
        (volume / 2.0).clamp(0.0, 1.0)
    }
    fn fader_to_volume(&self, position: f64) -> f64 {
        position * 2.0
    }
}
