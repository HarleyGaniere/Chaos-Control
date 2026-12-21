//! The REAPER side of the [`Daw`] trait: each method is a thin wrapper around REAPER's API.
//!
//! All functions must be called from REAPER's main thread. Track pointers come from REAPER
//! and are validated before use where they may have gone stale.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr::null_mut;

use chaos_core::config::CommandRef;
use chaos_core::daw::{AutoMode, Daw, PlayState, amp_to_db, db_to_amp};
use reaper_low::raw;

/// A REAPER track. Only created from pointers REAPER handed us.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Track(*mut raw::MediaTrack);

impl Track {
    /// Wraps a non-null track pointer received from REAPER.
    pub fn from_reaper(ptr: *mut raw::MediaTrack) -> Option<Track> {
        (!ptr.is_null()).then_some(Track(ptr))
    }
}

const NAME_BUF: usize = 512;

#[derive(Copy, Clone, Debug)]
pub struct ReaperDaw {
    r: reaper_low::Reaper,
}

fn read_buf(buf: &[c_char]) -> String {
    // SAFETY: REAPER always NUL-terminates within the buffer size we pass, and we zero it first.
    unsafe { CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().into_owned()
}

impl ReaperDaw {
    pub fn new(r: reaper_low::Reaper) -> Self {
        Self { r }
    }

    pub fn resource_path(&self) -> String {
        let p = self.r.GetResourcePath();
        if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
    }

    /// Track by REAPER's 1-based track number, 0 = master.
    pub fn track_by_number(&self, number: i32) -> Option<Track> {
        Track::from_reaper(self.r.CSurf_TrackFromID(number, false))
    }

    fn info(&self, t: Track, key: &CStr) -> f64 {
        unsafe { self.r.GetMediaTrackInfo_Value(t.0, key.as_ptr()) }
    }
}

impl Daw for ReaperDaw {
    type Track = Track;
    type Command = i32;

    /// Messages go to chaos-control.log next to the config (the editor shows them), not to
    /// REAPER's console, which pops up a window.
    fn log(&self, msg: &str) {
        let config = std::path::Path::new(&self.resource_path()).join(chaos_core::CONFIG_FILE);
        chaos_core::log_file::append(&chaos_core::log_file::path_for(&config), msg);
    }

    // ----- Tracks -----

    /// Number of tracks (without master). `mixer` = only tracks visible in the mixer.
    fn track_count(&self, mixer: bool) -> u32 {
        self.r.CSurf_NumTracks(mixer).max(0) as u32
    }

    /// Track by 0-based index (without master).
    fn track(&self, index: u32, mixer: bool) -> Option<Track> {
        Track::from_reaper(self.r.CSurf_TrackFromID(index as c_int + 1, mixer))
    }

    fn master(&self) -> Track {
        Track(unsafe { self.r.GetMasterTrack(null_mut()) })
    }

    fn is_valid(&self, t: Track) -> bool {
        unsafe { self.r.ValidatePtr2(null_mut(), t.0 as *mut c_void, c"MediaTrack*".as_ptr()) }
    }

    fn name(&self, t: Track) -> String {
        let mut buf = [0 as c_char; NAME_BUF];
        unsafe { self.r.GetTrackName(t.0, buf.as_mut_ptr(), buf.len() as c_int) };
        read_buf(&buf)
    }

    /// Custom track color as RGB, if set.
    fn color(&self, t: Track) -> Option<(u8, u8, u8)> {
        let native = unsafe { self.r.GetTrackColor(t.0) };
        if native & 0x0100_0000 == 0 {
            return None;
        }
        let (mut r, mut g, mut b) = (0, 0, 0);
        unsafe { self.r.ColorFromNative(native & 0x00FF_FFFF, &mut r, &mut g, &mut b) };
        Some((r as u8, g as u8, b as u8))
    }

    /// Volume (linear, 1.0 = 0 dB) and pan (-1..1) as shown in the track UI.
    fn vol_pan(&self, t: Track) -> (f64, f64) {
        let (mut v, mut p) = (0.0, 0.0);
        unsafe { self.r.GetTrackUIVolPan(t.0, &mut v, &mut p) };
        (v, p)
    }

    fn width(&self, t: Track) -> f64 {
        self.info(t, c"D_WIDTH")
    }
    fn is_muted(&self, t: Track) -> bool {
        self.info(t, c"B_MUTE") != 0.0
    }
    fn is_soloed(&self, t: Track) -> bool {
        self.info(t, c"I_SOLO") != 0.0
    }
    fn is_armed(&self, t: Track) -> bool {
        self.info(t, c"I_RECARM") != 0.0
    }
    fn is_selected(&self, t: Track) -> bool {
        unsafe { self.r.IsTrackSelected(t.0) }
    }

    /// Peak of both channels in dBFS since the last call.
    fn peak_db(&self, t: Track) -> f64 {
        let peak = unsafe { self.r.Track_GetPeakInfo(t.0, 0).max(self.r.Track_GetPeakInfo(t.0, 1)) };
        amp_to_db(peak)
    }

    fn set_volume(&self, t: Track, volume: f64) {
        unsafe {
            let v = self.r.CSurf_OnVolumeChangeEx(t.0, volume, false, true);
            self.r.CSurf_SetSurfaceVolume(t.0, v, null_mut());
        }
    }

    fn set_pan(&self, t: Track, pan: f64) {
        unsafe {
            let p = self.r.CSurf_OnPanChangeEx(t.0, pan.clamp(-1.0, 1.0), false, true);
            self.r.CSurf_SetSurfacePan(t.0, p, null_mut());
        }
    }

    fn set_width(&self, t: Track, width: f64) {
        unsafe { self.r.CSurf_OnWidthChangeEx(t.0, width.clamp(-1.0, 1.0), false, true) };
    }

    fn toggle_mute(&self, t: Track) {
        unsafe {
            let m = self.r.CSurf_OnMuteChangeEx(t.0, -1, true);
            self.r.CSurf_SetSurfaceMute(t.0, m, null_mut());
        }
    }

    fn toggle_solo(&self, t: Track) {
        unsafe {
            let s = self.r.CSurf_OnSoloChangeEx(t.0, -1, true);
            self.r.CSurf_SetSurfaceSolo(t.0, s, null_mut());
        }
    }

    fn toggle_arm(&self, t: Track) {
        unsafe {
            let a = self.r.CSurf_OnRecArmChangeEx(t.0, -1, true);
            self.r.CSurf_SetSurfaceRecArm(t.0, a, null_mut());
        }
    }

    fn select_only(&self, t: Track) {
        unsafe { self.r.SetOnlyTrackSelected(t.0) };
    }

    fn toggle_selected(&self, t: Track) {
        unsafe { self.r.SetTrackSelected(t.0, !self.r.IsTrackSelected(t.0)) };
    }

    fn selected_tracks(&self) -> Vec<Track> {
        let n = unsafe { self.r.CountSelectedTracks(null_mut()) };
        (0..n).filter_map(|i| Track::from_reaper(unsafe { self.r.GetSelectedTrack(null_mut(), i) })).collect()
    }

    fn auto_mode(&self, t: Track) -> Option<AutoMode> {
        match unsafe { self.r.GetTrackAutomationMode(t.0) } {
            0 => Some(AutoMode::TrimRead),
            1 => Some(AutoMode::Read),
            2 => Some(AutoMode::Touch),
            3 => Some(AutoMode::Write),
            4 | 5 => Some(AutoMode::Latch), // 5 = latch preview
            _ => None,
        }
    }

    fn set_auto_mode(&self, t: Track, mode: AutoMode) {
        let mode = match mode {
            AutoMode::TrimRead => 0,
            AutoMode::Read => 1,
            AutoMode::Touch => 2,
            AutoMode::Write => 3,
            AutoMode::Latch => 4,
        };
        unsafe { self.r.SetTrackAutomationMode(t.0, mode) };
    }

    // ----- Sends -----

    fn send_count(&self, t: Track) -> u32 {
        unsafe { self.r.GetTrackNumSends(t.0, 0) }.max(0) as u32
    }

    fn send_volume(&self, t: Track, send: u32) -> f64 {
        unsafe { self.r.GetTrackSendInfo_Value(t.0, 0, send as c_int, c"D_VOL".as_ptr()) }
    }

    fn set_send_volume(&self, t: Track, send: u32, volume: f64) {
        unsafe { self.r.SetTrackSendInfo_Value(t.0, 0, send as c_int, c"D_VOL".as_ptr(), volume) };
    }

    // ----- FX -----

    fn fx_count(&self, t: Track) -> u32 {
        unsafe { self.r.TrackFX_GetCount(t.0) }.max(0) as u32
    }

    fn fx_name(&self, t: Track, fx: u32) -> String {
        let mut buf = [0 as c_char; NAME_BUF];
        unsafe { self.r.TrackFX_GetFXName(t.0, fx as c_int, buf.as_mut_ptr(), buf.len() as c_int) };
        read_buf(&buf)
    }

    /// Finds a plugin by name on the track, optionally adding it.
    fn fx_by_name(&self, t: Track, name: &str, insert: bool) -> Option<u32> {
        let name = CString::new(name).ok()?;
        let idx = unsafe { self.r.TrackFX_AddByName(t.0, name.as_ptr(), false, if insert { 1 } else { 0 }) };
        (idx >= 0).then_some(idx as u32)
    }

    fn fx_is_open(&self, t: Track, fx: u32) -> bool {
        unsafe { self.r.TrackFX_GetOpen(t.0, fx as c_int) }
    }

    /// Show the plugin in a floating window (`true`) or close it.
    fn fx_show(&self, t: Track, fx: u32, show: bool) {
        unsafe { self.r.TrackFX_Show(t.0, fx as c_int, if show { 3 } else { 2 }) };
    }

    fn param_count(&self, t: Track, fx: u32) -> u32 {
        unsafe { self.r.TrackFX_GetNumParams(t.0, fx as c_int) }.max(0) as u32
    }

    fn param_name(&self, t: Track, fx: u32, param: u32) -> String {
        let mut buf = [0 as c_char; NAME_BUF];
        unsafe { self.r.TrackFX_GetParamName(t.0, fx as c_int, param as c_int, buf.as_mut_ptr(), buf.len() as c_int) };
        read_buf(&buf)
    }

    fn param_value(&self, t: Track, fx: u32, param: u32) -> f64 {
        unsafe { self.r.TrackFX_GetParamNormalized(t.0, fx as c_int, param as c_int) }
    }

    fn param_text(&self, t: Track, fx: u32, param: u32) -> String {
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

    fn param_text_at(&self, t: Track, fx: u32, param: u32, value: f64) -> Option<String> {
        let mut buf = [0 as c_char; NAME_BUF];
        let ok = unsafe {
            self.r.TrackFX_FormatParamValueNormalized(
                t.0,
                fx as c_int,
                param as c_int,
                value,
                buf.as_mut_ptr(),
                buf.len() as c_int,
            )
        };
        ok.then(|| read_buf(&buf)).filter(|s| !s.is_empty())
    }

    fn set_param(&self, t: Track, fx: u32, param: u32, value: f64) {
        unsafe { self.r.TrackFX_SetParamNormalized(t.0, fx as c_int, param as c_int, value.clamp(0.0, 1.0)) };
    }

    /// Track FX whose window has keyboard focus, if any (input FX and item FX are ignored).
    fn focused_fx(&self) -> Option<(Track, u32)> {
        let (mut track, mut item, mut fx) = (0, 0, 0);
        let ret = unsafe { self.r.GetFocusedFX2(&mut track, &mut item, &mut fx) };
        // Bit 0: track FX, bit 1: item FX, bit 2: window no longer focused.
        if ret & 1 == 0 || ret & 4 != 0 || !(0..0x0100_0000).contains(&fx) {
            return None;
        }
        Some((self.track_by_number(track)?, fx as u32))
    }

    // ----- Actions -----

    /// Numeric command IDs, or named ones such as "_SWS_ABOUT" (the "_" may be left out).
    fn resolve_command(&self, command: &CommandRef) -> Option<i32> {
        let id = match command {
            CommandRef::Id(id) => *id,
            CommandRef::Name(name) => match name.trim().parse::<i32>() {
                Ok(id) => id,
                Err(_) => {
                    let name = if name.starts_with('_') { name.clone() } else { format!("_{name}") };
                    let name = CString::new(name).ok()?;
                    unsafe { self.r.NamedCommandLookup(name.as_ptr()) }
                }
            },
        };
        (id > 0).then_some(id)
    }

    fn run_command(&self, id: i32) {
        unsafe { self.r.Main_OnCommandEx(id, 0, null_mut()) };
    }

    fn command_state(&self, id: i32) -> Option<bool> {
        match self.r.GetToggleCommandState(id) {
            1 => Some(true),
            0 => Some(false),
            _ => None,
        }
    }

    // ----- Transport -----

    fn play_state(&self) -> PlayState {
        let s = unsafe { self.r.GetPlayStateEx(null_mut()) };
        PlayState { playing: s & 1 != 0, paused: s & 2 != 0, recording: s & 4 != 0 }
    }

    fn play(&self) {
        self.r.CSurf_OnPlay();
    }
    fn stop(&self) {
        self.r.CSurf_OnStop();
    }
    fn record(&self) {
        self.r.CSurf_OnRecord();
    }
    fn rewind(&self) {
        self.r.CSurf_OnRew(1);
    }
    fn fast_forward(&self) {
        self.r.CSurf_OnFwd(1);
    }
    fn go_start(&self) {
        self.r.CSurf_GoStart();
    }
    fn go_end(&self) {
        self.r.CSurf_GoEnd();
    }
    fn repeat(&self) -> bool {
        self.r.GetSetRepeat(-1) == 1
    }
    fn toggle_repeat(&self) {
        self.r.GetSetRepeat(2);
    }
    fn undo(&self) {
        unsafe { self.r.Undo_DoUndo2(null_mut()) };
    }
    fn redo(&self) {
        unsafe { self.r.Undo_DoRedo2(null_mut()) };
    }
    fn unsolo_all(&self) {
        self.r.SoloAllTracks(0);
    }
    fn unmute_all(&self) {
        self.r.MuteAllTracks(false);
    }
    fn any_solo(&self) -> bool {
        unsafe { self.r.AnyTrackSolo(null_mut()) }
    }
    fn zoom(&self, x: i32, y: i32) {
        self.r.CSurf_OnZoom(x, y);
    }

    /// Play position while playing, edit cursor otherwise.
    fn position(&self) -> f64 {
        if self.play_state().playing || self.play_state().recording {
            unsafe { self.r.GetPlayPositionEx(null_mut()) }
        } else {
            unsafe { self.r.GetCursorPositionEx(null_mut()) }
        }
    }

    /// Bar (1-based), beat (1-based) and fraction of beat at `time`.
    fn bars_beats(&self, time: f64) -> (i32, i32, f64) {
        let mut measures = 0;
        let beats =
            unsafe { self.r.TimeMap2_timeToBeats(null_mut(), time, &mut measures, null_mut(), null_mut(), null_mut()) };
        (measures + 1, beats.floor() as i32 + 1, beats.fract())
    }

    /// Move the edit cursor by quarter notes (seeks while playing).
    fn move_cursor_qn(&self, qn: f64) {
        unsafe {
            let pos = self.r.GetCursorPositionEx(null_mut());
            let target = self.r.TimeMap2_QNToTime(null_mut(), self.r.TimeMap2_timeToQN(null_mut(), pos) + qn);
            self.r.SetEditCurPos2(null_mut(), target.max(0.0), true, true);
        }
    }

    // ----- Fader law -----

    /// Linear volume -> REAPER fader position 0..1 (same curve as REAPER's own faders).
    fn volume_to_fader(&self, volume: f64) -> f64 {
        (self.r.DB2SLIDER(amp_to_db(volume)) / 1000.0).clamp(0.0, 1.0)
    }

    fn fader_to_volume(&self, pos: f64) -> f64 {
        if pos <= 0.0 {
            return 0.0;
        }
        db_to_amp(self.r.SLIDER2DB(pos.clamp(0.0, 1.0) * 1000.0))
    }
}
