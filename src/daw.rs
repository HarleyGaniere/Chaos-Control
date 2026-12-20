//! Thin, typed wrapper around the REAPER functions the surface uses.
//!
//! All functions must be called from REAPER's main thread. Track pointers come from REAPER
//! and are validated before use where they may have gone stale.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr::null_mut;

use reaper_low::raw;

/// A REAPER track. Only created from pointers REAPER handed us.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Track(*mut raw::MediaTrack);

impl Track {
    /// Wraps a non-null track pointer received from REAPER.
    pub(crate) fn from_reaper(ptr: *mut raw::MediaTrack) -> Option<Track> {
        (!ptr.is_null()).then_some(Track(ptr))
    }
}

const NAME_BUF: usize = 512;

#[derive(Copy, Clone, Debug)]
pub struct Daw {
    r: reaper_low::Reaper,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub struct PlayState {
    pub playing: bool,
    pub paused: bool,
    pub recording: bool,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AutoMode {
    TrimRead = 0,
    Read = 1,
    Touch = 2,
    Write = 3,
    Latch = 4,
}

fn read_buf(buf: &[c_char]) -> String {
    // SAFETY: REAPER always NUL-terminates within the buffer size we pass, and we zero it first.
    unsafe { CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().into_owned()
}

impl Daw {
    pub fn new(r: reaper_low::Reaper) -> Self {
        Self { r }
    }

    pub fn console(&self, msg: &str) {
        let msg = CString::new(format!("Chaos Control: {msg}\n").replace('\0', " ")).unwrap_or_default();
        unsafe { self.r.ShowConsoleMsg(msg.as_ptr()) }
    }

    pub fn resource_path(&self) -> String {
        let p = self.r.GetResourcePath();
        if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
    }

    /// Registers a function REAPER calls once while shutting down.
    pub fn register_atexit(&self, f: extern "C" fn()) {
        unsafe { self.r.plugin_register(c"atexit".as_ptr(), f as *mut c_void) };
    }

    // ----- Tracks -----

    /// Number of tracks (without master). `mixer` = only tracks visible in the mixer.
    pub fn track_count(&self, mixer: bool) -> u32 {
        self.r.CSurf_NumTracks(mixer).max(0) as u32
    }

    /// Track by 0-based index (without master).
    pub fn track(&self, index: u32, mixer: bool) -> Option<Track> {
        Track::from_reaper(self.r.CSurf_TrackFromID(index as c_int + 1, mixer))
    }

    pub fn master(&self) -> Track {
        Track(unsafe { self.r.GetMasterTrack(null_mut()) })
    }

    /// Track by REAPER's 1-based track number, 0 = master.
    pub fn track_by_number(&self, number: i32) -> Option<Track> {
        Track::from_reaper(self.r.CSurf_TrackFromID(number, false))
    }

    pub fn is_valid(&self, t: Track) -> bool {
        unsafe { self.r.ValidatePtr2(null_mut(), t.0 as *mut c_void, c"MediaTrack*".as_ptr()) }
    }

    pub fn name(&self, t: Track) -> String {
        let mut buf = [0 as c_char; NAME_BUF];
        unsafe { self.r.GetTrackName(t.0, buf.as_mut_ptr(), buf.len() as c_int) };
        read_buf(&buf)
    }

    /// Custom track colour as RGB, if set.
    pub fn color(&self, t: Track) -> Option<(u8, u8, u8)> {
        let native = unsafe { self.r.GetTrackColor(t.0) };
        if native & 0x0100_0000 == 0 {
            return None;
        }
        let (mut r, mut g, mut b) = (0, 0, 0);
        unsafe { self.r.ColorFromNative(native & 0x00FF_FFFF, &mut r, &mut g, &mut b) };
        Some((r as u8, g as u8, b as u8))
    }

    fn info(&self, t: Track, key: &CStr) -> f64 {
        unsafe { self.r.GetMediaTrackInfo_Value(t.0, key.as_ptr()) }
    }

    /// Volume (linear, 1.0 = 0 dB) and pan (-1..1) as shown in the track UI.
    pub fn vol_pan(&self, t: Track) -> (f64, f64) {
        let (mut v, mut p) = (0.0, 0.0);
        unsafe { self.r.GetTrackUIVolPan(t.0, &mut v, &mut p) };
        (v, p)
    }

    pub fn width(&self, t: Track) -> f64 {
        self.info(t, c"D_WIDTH")
    }
    pub fn is_muted(&self, t: Track) -> bool {
        self.info(t, c"B_MUTE") != 0.0
    }
    pub fn is_soloed(&self, t: Track) -> bool {
        self.info(t, c"I_SOLO") != 0.0
    }
    pub fn is_armed(&self, t: Track) -> bool {
        self.info(t, c"I_RECARM") != 0.0
    }
    pub fn is_selected(&self, t: Track) -> bool {
        unsafe { self.r.IsTrackSelected(t.0) }
    }

    /// Peak of both channels in dBFS since the last call.
    pub fn peak_db(&self, t: Track) -> f64 {
        let peak = unsafe { self.r.Track_GetPeakInfo(t.0, 0).max(self.r.Track_GetPeakInfo(t.0, 1)) };
        amp_to_db(peak)
    }

    pub fn set_volume(&self, t: Track, volume: f64) {
        unsafe {
            let v = self.r.CSurf_OnVolumeChangeEx(t.0, volume, false, true);
            self.r.CSurf_SetSurfaceVolume(t.0, v, null_mut());
        }
    }

    pub fn set_pan(&self, t: Track, pan: f64) {
        unsafe {
            let p = self.r.CSurf_OnPanChangeEx(t.0, pan.clamp(-1.0, 1.0), false, true);
            self.r.CSurf_SetSurfacePan(t.0, p, null_mut());
        }
    }

    pub fn set_width(&self, t: Track, width: f64) {
        unsafe { self.r.CSurf_OnWidthChangeEx(t.0, width.clamp(-1.0, 1.0), false, true) };
    }

    pub fn toggle_mute(&self, t: Track) {
        unsafe {
            let m = self.r.CSurf_OnMuteChangeEx(t.0, -1, true);
            self.r.CSurf_SetSurfaceMute(t.0, m, null_mut());
        }
    }

    pub fn toggle_solo(&self, t: Track) {
        unsafe {
            let s = self.r.CSurf_OnSoloChangeEx(t.0, -1, true);
            self.r.CSurf_SetSurfaceSolo(t.0, s, null_mut());
        }
    }

    pub fn toggle_arm(&self, t: Track) {
        unsafe {
            let a = self.r.CSurf_OnRecArmChangeEx(t.0, -1, true);
            self.r.CSurf_SetSurfaceRecArm(t.0, a, null_mut());
        }
    }

    pub fn select_only(&self, t: Track) {
        unsafe { self.r.SetOnlyTrackSelected(t.0) };
    }

    pub fn toggle_selected(&self, t: Track) {
        unsafe { self.r.SetTrackSelected(t.0, !self.r.IsTrackSelected(t.0)) };
    }

    pub fn selected_tracks(&self) -> Vec<Track> {
        let n = unsafe { self.r.CountSelectedTracks(null_mut()) };
        (0..n).filter_map(|i| Track::from_reaper(unsafe { self.r.GetSelectedTrack(null_mut(), i) })).collect()
    }

    pub fn auto_mode(&self, t: Track) -> i32 {
        unsafe { self.r.GetTrackAutomationMode(t.0) }
    }

    pub fn set_auto_mode(&self, t: Track, mode: AutoMode) {
        unsafe { self.r.SetTrackAutomationMode(t.0, mode as c_int) };
    }

    // ----- Sends -----

    pub fn send_count(&self, t: Track) -> u32 {
        unsafe { self.r.GetTrackNumSends(t.0, 0) }.max(0) as u32
    }

    pub fn send_volume(&self, t: Track, send: u32) -> f64 {
        unsafe { self.r.GetTrackSendInfo_Value(t.0, 0, send as c_int, c"D_VOL".as_ptr()) }
    }

    pub fn set_send_volume(&self, t: Track, send: u32, volume: f64) {
        unsafe { self.r.SetTrackSendInfo_Value(t.0, 0, send as c_int, c"D_VOL".as_ptr(), volume) };
    }

    pub fn send_dest_name(&self, t: Track, send: u32) -> String {
        let dest = unsafe { self.r.GetSetTrackSendInfo(t.0, 0, send as c_int, c"P_DESTTRACK".as_ptr(), null_mut()) };
        Track::from_reaper(dest as *mut raw::MediaTrack).map(|t| self.name(t)).unwrap_or_default()
    }

    // ----- FX -----

    pub fn fx_count(&self, t: Track) -> u32 {
        unsafe { self.r.TrackFX_GetCount(t.0) }.max(0) as u32
    }

    pub fn fx_name(&self, t: Track, fx: u32) -> String {
        let mut buf = [0 as c_char; NAME_BUF];
        unsafe { self.r.TrackFX_GetFXName(t.0, fx as c_int, buf.as_mut_ptr(), buf.len() as c_int) };
        read_buf(&buf)
    }

    /// Finds a plugin by name on the track, optionally adding it.
    pub fn fx_by_name(&self, t: Track, name: &str, insert: bool) -> Option<u32> {
        let name = CString::new(name).ok()?;
        let idx = unsafe { self.r.TrackFX_AddByName(t.0, name.as_ptr(), false, if insert { 1 } else { 0 }) };
        (idx >= 0).then_some(idx as u32)
    }

    pub fn fx_is_open(&self, t: Track, fx: u32) -> bool {
        unsafe { self.r.TrackFX_GetOpen(t.0, fx as c_int) }
    }

    /// Show the plugin in a floating window (`true`) or close it.
    pub fn fx_show(&self, t: Track, fx: u32, show: bool) {
        unsafe { self.r.TrackFX_Show(t.0, fx as c_int, if show { 3 } else { 2 }) };
    }

    pub fn param_count(&self, t: Track, fx: u32) -> u32 {
        unsafe { self.r.TrackFX_GetNumParams(t.0, fx as c_int) }.max(0) as u32
    }

    pub fn param_name(&self, t: Track, fx: u32, param: u32) -> String {
        let mut buf = [0 as c_char; NAME_BUF];
        unsafe { self.r.TrackFX_GetParamName(t.0, fx as c_int, param as c_int, buf.as_mut_ptr(), buf.len() as c_int) };
        read_buf(&buf)
    }

    pub fn param_value(&self, t: Track, fx: u32, param: u32) -> f64 {
        unsafe { self.r.TrackFX_GetParamNormalized(t.0, fx as c_int, param as c_int) }
    }

    pub fn param_text(&self, t: Track, fx: u32, param: u32) -> String {
        let mut buf = [0 as c_char; NAME_BUF];
        unsafe {
            self.r.TrackFX_GetFormattedParamValue(
                t.0,
                fx as c_int,
                param as c_int,
                buf.as_mut_ptr(),
                buf.len() as c_int,
            )
        };
        read_buf(&buf)
    }

    pub fn set_param(&self, t: Track, fx: u32, param: u32, value: f64) {
        unsafe { self.r.TrackFX_SetParamNormalized(t.0, fx as c_int, param as c_int, value.clamp(0.0, 1.0)) };
    }

    /// Track FX whose window has keyboard focus, if any (input FX and item FX are ignored).
    pub fn focused_fx(&self) -> Option<(Track, u32)> {
        let (mut track, mut item, mut fx) = (0, 0, 0);
        let ret = unsafe { self.r.GetFocusedFX2(&mut track, &mut item, &mut fx) };
        // Bit 0: track FX, bit 1: item FX, bit 2: window no longer focused.
        if ret & 1 == 0 || ret & 4 != 0 || !(0..0x0100_0000).contains(&fx) {
            return None;
        }
        Some((self.track_by_number(track)?, fx as u32))
    }

    // ----- Actions -----

    /// Resolves a numeric or named command ID ("_SWS_..." or "40044"). 0 means not found.
    pub fn lookup_command(&self, name: &str) -> i32 {
        if let Ok(id) = name.trim().parse::<i32>() {
            return id;
        }
        let name = if name.starts_with('_') { name.to_string() } else { format!("_{name}") };
        match CString::new(name) {
            Ok(c) => unsafe { self.r.NamedCommandLookup(c.as_ptr()) },
            Err(_) => 0,
        }
    }

    pub fn run_command(&self, id: i32) {
        unsafe { self.r.Main_OnCommandEx(id, 0, null_mut()) };
    }

    /// 1 = on, 0 = off, -1 = the action has no on/off state.
    pub fn command_state(&self, id: i32) -> i32 {
        self.r.GetToggleCommandState(id)
    }

    // ----- Transport -----

    pub fn play_state(&self) -> PlayState {
        let s = unsafe { self.r.GetPlayStateEx(null_mut()) };
        PlayState { playing: s & 1 != 0, paused: s & 2 != 0, recording: s & 4 != 0 }
    }

    pub fn play(&self) {
        self.r.CSurf_OnPlay();
    }
    pub fn stop(&self) {
        self.r.CSurf_OnStop();
    }
    pub fn record(&self) {
        self.r.CSurf_OnRecord();
    }
    pub fn rewind(&self) {
        self.r.CSurf_OnRew(1);
    }
    pub fn fast_forward(&self) {
        self.r.CSurf_OnFwd(1);
    }
    pub fn go_start(&self) {
        self.r.CSurf_GoStart();
    }
    pub fn go_end(&self) {
        self.r.CSurf_GoEnd();
    }
    pub fn repeat(&self) -> bool {
        self.r.GetSetRepeat(-1) == 1
    }
    pub fn toggle_repeat(&self) {
        self.r.GetSetRepeat(2);
    }
    pub fn undo(&self) {
        unsafe { self.r.Undo_DoUndo2(null_mut()) };
    }
    pub fn redo(&self) {
        unsafe { self.r.Undo_DoRedo2(null_mut()) };
    }
    pub fn unsolo_all(&self) {
        self.r.SoloAllTracks(0);
    }
    pub fn unmute_all(&self) {
        self.r.MuteAllTracks(false);
    }
    pub fn any_solo(&self) -> bool {
        unsafe { self.r.AnyTrackSolo(null_mut()) }
    }
    pub fn zoom(&self, x: i32, y: i32) {
        self.r.CSurf_OnZoom(x, y);
    }

    /// Play position while playing, edit cursor otherwise.
    pub fn position(&self) -> f64 {
        if self.play_state().playing || self.play_state().recording {
            unsafe { self.r.GetPlayPositionEx(null_mut()) }
        } else {
            unsafe { self.r.GetCursorPositionEx(null_mut()) }
        }
    }

    /// Bar (1-based), beat (1-based) and fraction of beat at `time`.
    pub fn bars_beats(&self, time: f64) -> (i32, i32, f64) {
        let mut measures = 0;
        let beats =
            unsafe { self.r.TimeMap2_timeToBeats(null_mut(), time, &mut measures, null_mut(), null_mut(), null_mut()) };
        (measures + 1, beats.floor() as i32 + 1, beats.fract())
    }

    /// Move the edit cursor by quarter notes (seeks while playing).
    pub fn move_cursor_qn(&self, qn: f64) {
        unsafe {
            let pos = self.r.GetCursorPositionEx(null_mut());
            let target = self.r.TimeMap2_QNToTime(null_mut(), self.r.TimeMap2_timeToQN(null_mut(), pos) + qn);
            self.r.SetEditCurPos2(null_mut(), target.max(0.0), true, true);
        }
    }

    // ----- Fader law -----

    /// Linear volume -> REAPER fader position 0..1 (same curve as REAPER's own faders).
    pub fn volume_to_fader(&self, volume: f64) -> f64 {
        (self.r.DB2SLIDER(amp_to_db(volume)) / 1000.0).clamp(0.0, 1.0)
    }

    pub fn fader_to_volume(&self, pos: f64) -> f64 {
        if pos <= 0.0 {
            return 0.0;
        }
        db_to_amp(self.r.SLIDER2DB(pos.clamp(0.0, 1.0) * 1000.0))
    }
}

pub fn amp_to_db(amp: f64) -> f64 {
    if amp <= 1e-8 { -160.0 } else { 20.0 * amp.log10() }
}

pub fn db_to_amp(db: f64) -> f64 {
    if db <= -150.0 { 0.0 } else { 10f64.powf(db / 20.0) }
}
