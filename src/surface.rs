//! The control surface: turns X-Touch input into REAPER changes and keeps every fader,
//! LED, ring, display and colour on the X-Touch in sync with REAPER.
//!
//! Feedback works by comparing what REAPER currently says with what was last sent, every
//! time REAPER calls `run()` (about 30 times a second), so the surface never drifts. Volume
//! and pan changes are also pushed the moment REAPER reports them.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use reaper_medium::{ControlSurface, GetTouchStateArgs, SetSurfacePanArgs, SetSurfaceVolumeArgs, TouchedParameterType};

use crate::config::{Action, Builtin, CommandRef, Config, DEFAULT_CONFIG, ParamMode, ParamRef, TimeFormat};
use crate::daw::{AutoMode, Daw, Track, amp_to_db, db_to_amp};
use crate::mcu::{self, Button, Input, Led, RingMode, STRIP_CHARS, STRIPS, StripColor};
use crate::midi_io::Ports;

const CONFIG_FILE: &str = "chaos-control.toml";
/// All timing uses the clock, not the number of `run()` calls, because how often REAPER calls
/// `run()` depends on its "control surface display update frequency" preference.
const SECOND: Duration = Duration::from_secs(1);
/// An encoder counts as "touched" (for touch automation) this long after its last turn.
const ENCODER_TOUCH: Duration = Duration::from_millis(500);
/// Rewind / fast forward repeat interval while held.
const REPEAT: Duration = Duration::from_millis(100);
const MASTER: usize = 8;

pub struct Surface {
    inner: RefCell<Inner>,
}

impl fmt::Debug for Surface {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Chaos Control surface")
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Mode {
    Pan,
    Width,
    Send(u32),
    Plugin,
}

#[derive(Clone, Debug)]
struct ResolvedParam {
    index: u32,
    label: String,
    ring: RingMode,
    step: Option<f64>,
    default: Option<f64>,
}

/// The plugin shown in plugin mode, with its parameter list worked out.
#[derive(Clone, Debug)]
struct Resolved {
    track: Track,
    fx: u32,
    fx_name: String,
    page: Option<usize>,
    params: Vec<ResolvedParam>,
}

#[derive(Default, Debug)]
struct PluginState {
    track: Option<Track>,
    fx: u32,
    page: u32,
    last_focus: Option<(Track, u32)>,
    last_selected: Option<Track>,
    resolved: Option<Resolved>,
}

/// What a fader or encoder currently controls.
#[derive(Clone, Debug)]
enum Target {
    None,
    Volume(Track),
    Pan(Track),
    Width(Track),
    Send(Track, u32),
    Param(Track, u32, ResolvedParam),
}

/// Last state sent to the device, so only changes go out.
#[derive(Default)]
struct Sent {
    leds: HashMap<u8, Led>,
    faders: [Option<u16>; 9],
    rings: [Option<[u8; 3]>; STRIPS],
    text: [[Option<String>; STRIPS]; 2],
    colors: Option<[StripColor; STRIPS]>,
    timecode: Option<String>,
    assignment: Option<String>,
    meters: [u8; STRIPS],
}

struct Inner {
    daw: Daw,
    config: Config,
    config_path: PathBuf,
    config_mtime: Option<SystemTime>,
    ports: Option<Ports>,
    now: Instant,
    next_connect: Instant,
    next_config_check: Instant,
    next_repeat: Instant,
    bank: u32,
    mode: Mode,
    plugin: PluginState,
    shift: bool,
    option: bool,
    control: bool,
    alt: bool,
    touched: [bool; 9],
    last_turn: [Option<Instant>; STRIPS],
    flip: bool,
    show_values: bool,
    zoom: bool,
    scrub: bool,
    time_format: TimeFormat,
    held: HashSet<Builtin>,
    /// Temporary full-display message: (top row, bottom row, until).
    flash: Option<(String, String, Instant)>,
    commands: HashMap<String, i32>,
    warned: HashSet<String>,
    sent: Sent,
}

impl Surface {
    pub fn new(daw: Daw) -> Surface {
        let config_path = PathBuf::from(daw.resource_path()).join(CONFIG_FILE);
        let mut inner = Inner {
            daw,
            config: Config::default(),
            config_path,
            config_mtime: None,
            ports: None,
            now: Instant::now(),
            next_connect: Instant::now(),
            next_config_check: Instant::now() + SECOND,
            next_repeat: Instant::now(),
            bank: 0,
            mode: Mode::Pan,
            plugin: PluginState::default(),
            shift: false,
            option: false,
            control: false,
            alt: false,
            touched: [false; 9],
            last_turn: [None; STRIPS],
            flip: false,
            show_values: false,
            zoom: false,
            scrub: false,
            time_format: TimeFormat::Beats,
            held: HashSet::new(),
            flash: None,
            commands: HashMap::new(),
            warned: HashSet::new(),
            sent: Sent::default(),
        };
        inner.load_config(true);
        Surface { inner: RefCell::new(inner) }
    }

    /// Blank the device. Called when REAPER shuts down.
    pub fn shutdown(&self) {
        if let Ok(mut inner) = self.inner.try_borrow_mut() {
            inner.blank();
        }
    }
}

impl ControlSurface for Surface {
    fn run(&mut self) {
        // Borrow through the RefCell (not get_mut) so callbacks REAPER makes while we are
        // inside run() see the borrow and back off instead of aliasing the state.
        self.inner.borrow_mut().run();
    }

    fn set_surface_volume(&self, _args: SetSurfaceVolumeArgs) {
        // Fails (and is skipped) if the change came from us; `run()` catches up anyway.
        if let Ok(mut inner) = self.inner.try_borrow_mut() {
            inner.refresh_faders();
        }
    }

    fn set_surface_pan(&self, _args: SetSurfacePanArgs) {
        if let Ok(mut inner) = self.inner.try_borrow_mut() {
            inner.refresh_rings();
        }
    }

    fn get_touch_state(&self, args: GetTouchStateArgs) -> bool {
        match self.inner.try_borrow() {
            Ok(inner) => {
                Track::from_reaper(args.track.as_ptr()).is_some_and(|t| inner.is_touched(t, args.parameter_type))
            }
            Err(_) => false,
        }
    }
}

fn fmt_db(volume: f64) -> String {
    let db = amp_to_db(volume);
    if db < -144.0 {
        "-inf".into()
    } else if db <= -100.0 {
        format!("{db:.0}dB")
    } else {
        format!("{db:.1}dB")
    }
}

fn fmt_pan(pan: f64) -> String {
    let pct = (pan.abs() * 100.0).round();
    if pct < 1.0 {
        "<C>".into()
    } else if pan < 0.0 {
        format!("L{pct:.0}")
    } else {
        format!("R{pct:.0}")
    }
}

/// Strip "VST3: " etc. prefixes and "(Vendor)" suffixes from plugin names.
fn short_fx_name(name: &str) -> String {
    let name = name.split_once(": ").map(|(_, rest)| rest).unwrap_or(name);
    let name = name.split(" (").next().unwrap_or(name);
    name.trim().to_string()
}

fn same_track(a: Option<Track>, b: Option<Track>) -> bool {
    a == b
}

impl Inner {
    // ------------------------------------------------------------------
    // Config and connection
    // ------------------------------------------------------------------

    fn warn_once(&mut self, msg: String) {
        if self.warned.insert(msg.clone()) {
            self.daw.console(&msg);
        }
    }

    fn load_config(&mut self, first: bool) {
        if !self.config_path.exists() {
            if let Err(e) = std::fs::write(&self.config_path, DEFAULT_CONFIG) {
                self.daw.console(&format!("could not create {}: {e}", self.config_path.display()));
                return;
            }
            self.daw.console(&format!("created config file {}", self.config_path.display()));
        }
        self.config_mtime = std::fs::metadata(&self.config_path).and_then(|m| m.modified()).ok();
        let text = match std::fs::read_to_string(&self.config_path) {
            Ok(t) => t,
            Err(e) => {
                self.daw.console(&format!("could not read {}: {e}", self.config_path.display()));
                return;
            }
        };
        match Config::parse(&text) {
            Ok((config, warnings)) => {
                for w in &warnings {
                    self.daw.console(w);
                }
                let midi_changed =
                    config.midi.input != self.config.midi.input || config.midi.output != self.config.midi.output;
                self.time_format = config.general.timecode;
                self.config = config;
                self.commands.clear();
                self.warned.clear();
                self.plugin.resolved = None;
                if !first {
                    self.daw.console("config reloaded");
                    if midi_changed {
                        self.ports = None;
                        self.next_connect = self.now;
                    }
                }
            }
            Err(e) => self.daw.console(&format!("config error, keeping previous settings:\n{e}")),
        }
    }

    fn check_config(&mut self) {
        let mtime = std::fs::metadata(&self.config_path).and_then(|m| m.modified()).ok();
        if mtime.is_some() && mtime != self.config_mtime {
            self.load_config(false);
        }
    }

    fn connect(&mut self) {
        match Ports::open(&self.config.midi.input, &self.config.midi.output) {
            Ok(ports) => {
                self.daw.console(&format!("connected (in: {}, out: {})", ports.names.0, ports.names.1));
                self.ports = Some(ports);
                self.sent = Sent::default();
                self.touched = [false; 9];
            }
            Err(e) => {
                self.warn_once(e);
                self.next_connect = self.now + 2 * SECOND;
            }
        }
    }

    fn send(&mut self, msg: &[u8]) {
        if let Some(ports) = &mut self.ports
            && let Err(e) = ports.send(msg)
        {
            self.daw.console(&format!("MIDI output failed ({e}), reconnecting"));
            self.ports = None;
            self.next_connect = self.now + SECOND;
        }
    }

    // ------------------------------------------------------------------
    // Main loop
    // ------------------------------------------------------------------

    fn run(&mut self) {
        self.now = Instant::now();
        if self.now >= self.next_config_check {
            self.next_config_check = self.now + SECOND;
            self.check_config();
        }
        if self.ports.is_none() {
            if self.now >= self.next_connect {
                self.connect();
            }
            if self.ports.is_none() {
                return;
            }
        }

        let mut inputs = Vec::new();
        if let Some(ports) = &self.ports {
            loop {
                match ports.poll() {
                    Ok(Some(i)) => inputs.push(i),
                    Ok(None) => break,
                    Err(_) => {
                        self.daw.console("MIDI input closed, reconnecting");
                        self.ports = None;
                        self.next_connect = self.now + SECOND;
                        return;
                    }
                }
            }
        }
        for input in inputs {
            self.handle(input);
        }

        // Rewind / fast forward repeat while held.
        if !self.held.is_empty() && self.now >= self.next_repeat {
            self.next_repeat = self.now + REPEAT;
            if self.held.contains(&Builtin::Rewind) {
                self.daw.rewind();
            }
            if self.held.contains(&Builtin::FastForward) {
                self.daw.fast_forward();
            }
        }

        self.update_plugin();
        self.refresh();
    }

    // ------------------------------------------------------------------
    // Which tracks / parameters are on the surface
    // ------------------------------------------------------------------

    fn mixer_view(&self) -> bool {
        self.config.general.follow_mixer_visibility
    }

    fn clamp_bank(&mut self) {
        let count = self.daw.track_count(self.mixer_view());
        self.bank = self.bank.min(count.saturating_sub(STRIPS as u32));
    }

    fn strip_track(&self, strip: usize) -> Option<Track> {
        if strip == MASTER {
            return Some(self.daw.master());
        }
        self.daw.track(self.bank + strip as u32, self.mixer_view())
    }

    fn update_plugin(&mut self) {
        let mut changed_by_focus = false;
        let focus = self.daw.focused_fx();
        if focus != self.plugin.last_focus {
            self.plugin.last_focus = focus;
            if let Some((t, fx)) = focus {
                self.plugin.track = Some(t);
                self.plugin.fx = fx;
                self.plugin.page = 0;
                changed_by_focus = true;
            }
        }
        let selected = self.daw.selected_tracks().first().copied();
        if !same_track(selected, self.plugin.last_selected) {
            self.plugin.last_selected = selected;
            if !changed_by_focus && selected.is_some() && !same_track(selected, self.plugin.track) {
                self.plugin.track = selected;
                self.plugin.fx = 0;
                self.plugin.page = 0;
            }
        }
        if let Some(t) = self.plugin.track {
            if !self.daw.is_valid(t) {
                self.plugin.track = selected;
                self.plugin.fx = 0;
            }
        } else {
            self.plugin.track = selected;
        }

        let Some(track) = self.plugin.track else {
            self.plugin.resolved = None;
            return;
        };
        let count = self.daw.fx_count(track);
        if count == 0 {
            self.plugin.resolved = None;
            return;
        }
        if self.plugin.fx >= count {
            self.plugin.fx = 0;
        }
        let fx = self.plugin.fx;
        let fx_name = self.daw.fx_name(track, fx);
        if let Some(r) = &self.plugin.resolved
            && r.track == track
            && r.fx == fx
            && r.fx_name == fx_name
        {
            return;
        }
        self.plugin.resolved = Some(self.resolve_plugin(track, fx, fx_name));
        self.plugin.page = self.plugin.page.min(self.page_count().saturating_sub(1));
        if self.mode == Mode::Plugin {
            self.flash_plugin_name();
        }
    }

    fn resolve_param(&self, track: Track, fx: u32, param: &ParamRef) -> Option<u32> {
        let count = self.daw.param_count(track, fx);
        match param {
            ParamRef::Index(i) => (*i < count).then_some(*i),
            ParamRef::Name(name) => {
                let wanted = name.to_lowercase();
                let names: Vec<String> = (0..count).map(|p| self.daw.param_name(track, fx, p).to_lowercase()).collect();
                names
                    .iter()
                    .position(|n| *n == wanted)
                    .or_else(|| names.iter().position(|n| n.contains(&wanted)))
                    .map(|p| p as u32)
            }
        }
    }

    fn resolve_plugin(&mut self, track: Track, fx: u32, fx_name: String) -> Resolved {
        let page = self.config.plugins.iter().position(|p| fx_name.to_lowercase().contains(&p.name.to_lowercase()));
        let mut params = Vec::new();
        let mut missing = Vec::new();
        match page.map(|i| &self.config.plugins[i]) {
            Some(p) if !p.encoders.is_empty() => {
                for enc in &p.encoders {
                    match self.resolve_param(track, fx, &enc.param) {
                        Some(index) => params.push(ResolvedParam {
                            index,
                            label: enc.label.clone().unwrap_or_else(|| self.daw.param_name(track, fx, index)),
                            ring: enc.ring,
                            step: enc.step,
                            default: enc.default,
                        }),
                        None => missing.push(format!("{:?}", enc.param)),
                    }
                }
            }
            _ => {
                for index in 0..self.daw.param_count(track, fx) {
                    params.push(ResolvedParam {
                        index,
                        label: self.daw.param_name(track, fx, index),
                        ring: RingMode::Wrap,
                        step: None,
                        default: None,
                    });
                }
            }
        }
        for m in missing {
            self.warn_once(format!("plugin page for \"{fx_name}\": no parameter matches {m}"));
        }
        Resolved { track, fx, fx_name, page, params }
    }

    fn page_count(&self) -> u32 {
        self.plugin.resolved.as_ref().map(|r| r.params.len().div_ceil(STRIPS) as u32).unwrap_or(0)
    }

    fn flash_plugin_name(&mut self) {
        let Some(r) = &self.plugin.resolved else { return };
        let track_name = self.daw.name(r.track);
        let top = short_fx_name(&r.fx_name);
        let bottom = format!("{} - FX {} - {} params", track_name, r.fx + 1, r.params.len());
        self.flash = Some((top, bottom, self.now + SECOND * 3 / 2));
    }

    fn mode_target(&self, strip: usize) -> Target {
        if self.mode == Mode::Plugin {
            let Some(r) = &self.plugin.resolved else { return Target::None };
            let i = self.plugin.page as usize * STRIPS + strip;
            return match r.params.get(i) {
                Some(p) => Target::Param(r.track, r.fx, p.clone()),
                None => Target::None,
            };
        }
        let Some(track) = self.strip_track(strip) else { return Target::None };
        match self.mode {
            Mode::Pan => Target::Pan(track),
            Mode::Width => Target::Width(track),
            Mode::Send(n) if n < self.daw.send_count(track) => Target::Send(track, n),
            _ => Target::None,
        }
    }

    fn fader_target(&self, strip: usize) -> Target {
        if strip == MASTER {
            return Target::Volume(self.daw.master());
        }
        if self.flip {
            return self.mode_target(strip);
        }
        match self.strip_track(strip) {
            Some(t) => Target::Volume(t),
            None => Target::None,
        }
    }

    fn encoder_target(&self, strip: usize) -> Target {
        if self.flip {
            return match self.strip_track(strip) {
                Some(t) => Target::Volume(t),
                None => Target::None,
            };
        }
        self.mode_target(strip)
    }

    // ------------------------------------------------------------------
    // Reading / writing a target
    // ------------------------------------------------------------------

    /// Current value in 0..1.
    fn value(&self, target: &Target) -> f64 {
        match target {
            Target::None => 0.0,
            Target::Volume(t) => self.daw.volume_to_fader(self.daw.vol_pan(*t).0),
            Target::Pan(t) => (self.daw.vol_pan(*t).1 + 1.0) / 2.0,
            Target::Width(t) => (self.daw.width(*t) + 1.0) / 2.0,
            Target::Send(t, n) => self.daw.volume_to_fader(self.daw.send_volume(*t, *n)),
            Target::Param(t, fx, p) => self.daw.param_value(*t, *fx, p.index),
        }
    }

    fn text(&self, target: &Target) -> String {
        match target {
            Target::None => String::new(),
            Target::Volume(t) => fmt_db(self.daw.vol_pan(*t).0),
            Target::Pan(t) => fmt_pan(self.daw.vol_pan(*t).1),
            Target::Width(t) => format!("W{:.0}", self.daw.width(*t) * 100.0),
            Target::Send(t, n) => fmt_db(self.daw.send_volume(*t, *n)),
            Target::Param(t, fx, p) => {
                let text = self.daw.param_text(*t, *fx, p.index);
                if text.trim().is_empty() {
                    format!("{:.0}%", self.daw.param_value(*t, *fx, p.index) * 100.0)
                } else {
                    text
                }
            }
        }
    }

    fn set_value(&self, target: &Target, v: f64) {
        let v = v.clamp(0.0, 1.0);
        match target {
            Target::None => {}
            Target::Volume(t) => self.daw.set_volume(*t, self.daw.fader_to_volume(v)),
            Target::Pan(t) => self.daw.set_pan(*t, v * 2.0 - 1.0),
            Target::Width(t) => self.daw.set_width(*t, v * 2.0 - 1.0),
            Target::Send(t, n) => self.daw.set_send_volume(*t, *n, self.daw.fader_to_volume(v)),
            Target::Param(t, fx, p) => self.daw.set_param(*t, *fx, p.index, v),
        }
    }

    fn nudge(&self, target: &Target, ticks: i8) {
        let fine = if self.shift { self.config.general.fine_divisor.max(1.0) } else { 1.0 };
        let ticks = ticks as f64;
        let step_db = |volume: f64| {
            let db = amp_to_db(volume);
            if db < -60.0 && ticks < 0.0 {
                return 0.0;
            }
            let new = db.max(-60.0) + ticks * self.config.general.send_step_db / fine;
            if new < -60.0 { 0.0 } else { db_to_amp(new.min(12.0)) }
        };
        match target {
            Target::None => {}
            Target::Volume(t) => self.daw.set_volume(*t, step_db(self.daw.vol_pan(*t).0)),
            Target::Send(t, n) => self.daw.set_send_volume(*t, *n, step_db(self.daw.send_volume(*t, *n))),
            Target::Pan(t) => {
                let pan = self.daw.vol_pan(*t).1 + ticks * self.config.general.pan_step / fine;
                self.daw.set_pan(*t, pan);
            }
            Target::Width(t) => {
                let width = self.daw.width(*t) + ticks * self.config.general.pan_step / fine;
                self.daw.set_width(*t, width);
            }
            Target::Param(t, fx, p) => {
                let step = p.step.unwrap_or(self.config.general.param_step);
                let v = self.daw.param_value(*t, *fx, p.index) + ticks * step / fine;
                self.daw.set_param(*t, *fx, p.index, v);
            }
        }
    }

    fn push(&self, target: &Target) {
        match target {
            Target::None => {}
            Target::Volume(t) => self.daw.set_volume(*t, 1.0),
            Target::Send(t, n) => self.daw.set_send_volume(*t, *n, 1.0),
            Target::Pan(t) => self.daw.set_pan(*t, 0.0),
            Target::Width(t) => self.daw.set_width(*t, 1.0),
            Target::Param(t, fx, p) => {
                if let Some(d) = p.default {
                    self.daw.set_param(*t, *fx, p.index, d);
                }
            }
        }
    }

    fn ring(&self, target: &Target) -> (RingMode, f64, bool) {
        match target {
            Target::None => (RingMode::Dot, 0.0, false),
            Target::Pan(t) => {
                let pan = self.daw.vol_pan(*t).1;
                (RingMode::Dot, (pan + 1.0) / 2.0, pan.abs() < 0.01)
            }
            Target::Width(_) => (RingMode::Spread, self.value(target), false),
            Target::Volume(_) | Target::Send(..) => (RingMode::Wrap, self.value(target), false),
            Target::Param(_, _, p) => {
                let v = self.value(target);
                (p.ring, v, p.ring == RingMode::BoostCut && (v - 0.5).abs() < 0.005)
            }
        }
    }

    fn is_touched(&self, track: Track, kind: TouchedParameterType) -> bool {
        let matches = |target: &Target| match (target, kind) {
            (Target::Volume(t), TouchedParameterType::Volume) => *t == track,
            (Target::Pan(t), TouchedParameterType::Pan) => *t == track,
            (Target::Width(t), TouchedParameterType::Width) => *t == track,
            _ => false,
        };
        for strip in 0..=MASTER {
            if self.touched[strip] && matches(&self.fader_target(strip)) {
                return true;
            }
        }
        for strip in 0..STRIPS {
            if self.last_turn[strip].is_some_and(|t| self.now.duration_since(t) < ENCODER_TOUCH)
                && matches(&self.encoder_target(strip))
            {
                return true;
            }
        }
        false
    }

    // ------------------------------------------------------------------
    // Input
    // ------------------------------------------------------------------

    fn handle(&mut self, input: Input) {
        match input {
            Input::Fader { strip, value } => {
                let strip = strip as usize;
                let target = self.fader_target(strip);
                self.set_value(&target, value as f64 / mcu::FADER_MAX as f64);
                // Don't echo the position back while the hand is on the fader.
                self.sent.faders[strip] = Some(value);
            }
            Input::Encoder { strip, delta } => {
                let strip = strip as usize;
                self.last_turn[strip] = Some(self.now);
                let target = self.encoder_target(strip);
                self.nudge(&target, delta);
            }
            Input::Jog { delta } => {
                if self.zoom {
                    self.daw.zoom(delta.signum() as i32, 0);
                } else {
                    let step = if self.scrub {
                        self.config.general.jog_scrub_step_qn
                    } else {
                        self.config.general.jog_step_qn
                    };
                    self.daw.move_cursor_qn(delta as f64 * step);
                }
            }
            Input::Button { button, pressed } => self.button(button, pressed),
        }
    }

    fn button(&mut self, button: Button, pressed: bool) {
        match button {
            Button::Shift => self.shift = pressed,
            Button::Option => self.option = pressed,
            Button::Control => self.control = pressed,
            Button::Alt => self.alt = pressed,
            Button::FaderTouch(i) => {
                let i = (i as usize).min(MASTER);
                self.touched[i] = pressed;
                if !pressed {
                    // Snap the fader to REAPER's value once released.
                    self.sent.faders[i] = None;
                }
            }
            Button::Rec(i) | Button::Solo(i) | Button::Mute(i) | Button::Select(i) => {
                if !pressed {
                    return;
                }
                let Some(track) = self.strip_track(i as usize) else { return };
                match button {
                    Button::Rec(_) => self.daw.toggle_arm(track),
                    Button::Solo(_) => self.daw.toggle_solo(track),
                    Button::Mute(_) => self.daw.toggle_mute(track),
                    _ if self.shift || self.control => self.daw.toggle_selected(track),
                    _ => self.daw.select_only(track),
                }
            }
            Button::VPotPush(i) => {
                if pressed {
                    let target = self.encoder_target(i as usize);
                    self.push(&target);
                }
            }
            Button::Left | Button::Right | Button::Up | Button::Down if self.zoom => {
                if pressed {
                    match button {
                        Button::Left => self.daw.zoom(-1, 0),
                        Button::Right => self.daw.zoom(1, 0),
                        Button::Up => self.daw.zoom(0, 1),
                        _ => self.daw.zoom(0, -1),
                    }
                }
            }
            _ => {
                if let Some(action) = self.action_for(button) {
                    self.perform(&action, pressed);
                }
            }
        }
    }

    /// Plugin page bindings win, then Shift bindings (while Shift is held), then normal ones.
    fn action_for(&self, button: Button) -> Option<Action> {
        if self.mode == Mode::Plugin
            && let Some(page) = self.plugin.resolved.as_ref().and_then(|r| r.page)
            && let Some(a) = self.config.plugins[page].buttons.get(&button)
        {
            return Some(a.clone());
        }
        if self.shift
            && let Some(a) = self.config.shift_buttons.get(&button)
        {
            return Some(a.clone());
        }
        self.config.buttons.get(&button).cloned()
    }

    fn command_id(&mut self, command: &CommandRef) -> i32 {
        match command {
            CommandRef::Id(id) => *id,
            CommandRef::Name(name) => {
                if let Some(&id) = self.commands.get(name) {
                    return id;
                }
                let id = self.daw.lookup_command(name);
                if id != 0 {
                    self.commands.insert(name.clone(), id);
                }
                id
            }
        }
    }

    fn perform(&mut self, action: &Action, pressed: bool) {
        match action {
            Action::Builtin(b) => {
                if pressed {
                    self.builtin(*b);
                } else {
                    self.held.remove(b);
                }
            }
            Action::Command { command, .. } => {
                if !pressed {
                    return;
                }
                let id = self.command_id(command);
                if id == 0 {
                    self.warn_once(format!("action {command:?} not found (is the extension or script installed?)"));
                } else {
                    self.daw.run_command(id);
                }
            }
            Action::Fx { name, insert } => {
                if !pressed {
                    return;
                }
                let Some(track) = self.daw.selected_tracks().first().copied() else {
                    self.flash = Some(("Select a track first".into(), String::new(), self.now + SECOND));
                    return;
                };
                match self.daw.fx_by_name(track, name, *insert) {
                    Some(fx) if self.daw.fx_is_open(track, fx) => self.daw.fx_show(track, fx, false),
                    Some(fx) => {
                        self.daw.fx_show(track, fx, true);
                        self.plugin.track = Some(track);
                        self.plugin.fx = fx;
                        self.plugin.page = 0;
                        self.mode = Mode::Plugin;
                    }
                    None => self.warn_once(format!("plugin \"{name}\" not found")),
                }
            }
            Action::Param { param, mode, value } => {
                let Some(r) = &self.plugin.resolved else { return };
                let (track, fx) = (r.track, r.fx);
                let Some(index) = self.resolve_param(track, fx, param) else {
                    self.warn_once(format!("parameter {param:?} not found on \"{}\"", r.fx_name));
                    return;
                };
                match (mode, pressed) {
                    (ParamMode::Toggle, true) => {
                        let current = self.daw.param_value(track, fx, index);
                        let new = if (current - value).abs() < 0.01 { 0.0 } else { *value };
                        self.daw.set_param(track, fx, index, new);
                    }
                    (ParamMode::Momentary, true) | (ParamMode::Set, true) => {
                        self.daw.set_param(track, fx, index, *value)
                    }
                    (ParamMode::Momentary, false) => self.daw.set_param(track, fx, index, 0.0),
                    _ => {}
                }
            }
        }
    }

    fn set_auto_mode(&self, mode: AutoMode) {
        for t in self.daw.selected_tracks() {
            self.daw.set_auto_mode(t, mode);
        }
    }

    fn builtin(&mut self, b: Builtin) {
        let bank_size = self.config.general.bank_size.max(1);
        match b {
            Builtin::None => {}
            Builtin::Play => self.daw.play(),
            Builtin::Stop => self.daw.stop(),
            Builtin::Record => self.daw.record(),
            Builtin::Rewind => {
                self.daw.rewind();
                self.held.insert(b);
            }
            Builtin::FastForward => {
                self.daw.fast_forward();
                self.held.insert(b);
            }
            Builtin::Cycle => self.daw.toggle_repeat(),
            Builtin::BankLeft => self.bank = self.bank.saturating_sub(bank_size),
            Builtin::BankRight => {
                self.bank += bank_size;
                self.clamp_bank();
            }
            Builtin::ChannelLeft | Builtin::ChannelRight if self.mode == Mode::Plugin => {
                let pages = self.page_count();
                if b == Builtin::ChannelLeft {
                    self.plugin.page = self.plugin.page.saturating_sub(1);
                } else if self.plugin.page + 1 < pages {
                    self.plugin.page += 1;
                }
                let msg = format!("Page {} / {}", self.plugin.page + 1, pages.max(1));
                self.flash = Some((String::new(), msg, self.now + SECOND / 2));
            }
            Builtin::ChannelLeft => self.bank = self.bank.saturating_sub(1),
            Builtin::ChannelRight => {
                self.bank += 1;
                self.clamp_bank();
            }
            Builtin::ModePan => self.mode = Mode::Pan,
            Builtin::ModeWidth => self.mode = Mode::Width,
            Builtin::ModeSend => {
                let max_sends = (0..STRIPS)
                    .filter_map(|i| self.strip_track(i))
                    .map(|t| self.daw.send_count(t))
                    .max()
                    .unwrap_or(0)
                    .max(1);
                self.mode = match self.mode {
                    Mode::Send(n) => Mode::Send((n + 1) % max_sends),
                    _ => Mode::Send(0),
                };
            }
            Builtin::ModePlugin => {
                if self.mode == Mode::Plugin {
                    if let Some(t) = self.plugin.track {
                        let count = self.daw.fx_count(t).max(1);
                        self.plugin.fx = (self.plugin.fx + 1) % count;
                        self.plugin.page = 0;
                    }
                } else {
                    self.mode = Mode::Plugin;
                    self.flash_plugin_name();
                }
            }
            Builtin::Flip => self.flip = !self.flip,
            Builtin::NameValue => self.show_values = !self.show_values,
            Builtin::SmpteBeats => {
                self.time_format = match self.time_format {
                    TimeFormat::Beats => TimeFormat::Time,
                    TimeFormat::Time => TimeFormat::Beats,
                }
            }
            Builtin::Zoom => self.zoom = !self.zoom,
            Builtin::Scrub => self.scrub = !self.scrub,
            Builtin::AutoRead => self.set_auto_mode(AutoMode::Read),
            Builtin::AutoWrite => self.set_auto_mode(AutoMode::Write),
            Builtin::AutoTrim => self.set_auto_mode(AutoMode::TrimRead),
            Builtin::AutoTouch => self.set_auto_mode(AutoMode::Touch),
            Builtin::AutoLatch => self.set_auto_mode(AutoMode::Latch),
            Builtin::Undo => self.daw.undo(),
            Builtin::Redo => self.daw.redo(),
            Builtin::UnsoloAll => self.daw.unsolo_all(),
            Builtin::UnmuteAll => self.daw.unmute_all(),
            Builtin::GoStart => self.daw.go_start(),
            Builtin::GoEnd => self.daw.go_end(),
            Builtin::ToggleFxWindow => {
                if let Some(r) = &self.plugin.resolved {
                    let open = self.daw.fx_is_open(r.track, r.fx);
                    self.daw.fx_show(r.track, r.fx, !open);
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Feedback
    // ------------------------------------------------------------------

    fn refresh(&mut self) {
        if self.ports.is_none() {
            return;
        }
        self.clamp_bank();
        self.refresh_faders();
        self.refresh_rings();
        self.refresh_text();
        self.refresh_colors();
        self.refresh_leds();
        self.refresh_meters();
        self.refresh_timecode();
    }

    fn refresh_faders(&mut self) {
        for strip in 0..=MASTER {
            if self.touched[strip] {
                continue;
            }
            let target = self.fader_target(strip);
            let value = match target {
                Target::None => 0,
                _ => (self.value(&target) * mcu::FADER_MAX as f64).round() as u16,
            };
            if self.sent.faders[strip] != Some(value) {
                self.sent.faders[strip] = Some(value);
                self.send(&mcu::fader(strip as u8, value));
            }
        }
    }

    fn refresh_rings(&mut self) {
        for strip in 0..STRIPS {
            let target = self.encoder_target(strip);
            let msg = match target {
                Target::None => mcu::ring_off(strip as u8),
                _ => {
                    let (mode, value, center) = self.ring(&target);
                    mcu::ring(strip as u8, mode, value, center)
                }
            };
            if self.sent.rings[strip] != Some(msg) {
                self.sent.rings[strip] = Some(msg);
                self.send(&msg);
            }
        }
    }

    /// Both display rows, each as 8 strips of exactly 7 characters.
    fn display_rows(&mut self) -> [[String; STRIPS]; 2] {
        let split = |text: &str| -> [String; STRIPS] {
            let chars: Vec<char> = text.chars().chain(std::iter::repeat(' ')).take(STRIPS * STRIP_CHARS).collect();
            std::array::from_fn(|i| chars[i * STRIP_CHARS..(i + 1) * STRIP_CHARS].iter().collect())
        };
        if let Some((top, bottom, until)) = &self.flash {
            if self.now < *until {
                return [split(top), split(bottom)];
            }
            self.flash = None;
        }
        if self.mode == Mode::Plugin && !self.flip && self.plugin.resolved.is_none() {
            return [split("No plugin"), split("Select a track that has FX")];
        }
        let mut top: [String; STRIPS] = Default::default();
        let mut bottom: [String; STRIPS] = Default::default();
        for strip in 0..STRIPS {
            let encoder = self.encoder_target(strip);
            top[strip] = match (&encoder, self.mode) {
                (Target::Param(_, _, p), _) => p.label.clone(),
                _ => self.strip_track(strip).map(|t| self.daw.name(t)).unwrap_or_default(),
            };
            let fader = self.fader_target(strip);
            let value = if self.touched[strip] || self.show_values { self.text(&fader) } else { self.text(&encoder) };
            bottom[strip] = if self.strip_track(strip).is_some() && matches!(encoder, Target::None) && !self.show_values
            {
                "   -".into()
            } else {
                value
            };
        }
        [top.map(|s| mcu::fit_strip(&s)), bottom.map(|s| mcu::fit_strip(&s))]
    }

    fn refresh_text(&mut self) {
        let rows = self.display_rows();
        for (row, cells) in rows.into_iter().enumerate() {
            for (strip, cell) in cells.into_iter().enumerate() {
                if self.sent.text[row][strip].as_deref() != Some(cell.as_str()) {
                    self.send(&mcu::display_text(row as u8, strip as u8, &cell));
                    self.sent.text[row][strip] = Some(cell);
                }
            }
        }
    }

    fn strip_color(&self, strip: usize) -> StripColor {
        let colors = &self.config.colors;
        if self.mode == Mode::Plugin && !self.flip {
            let page_color =
                self.plugin.resolved.as_ref().and_then(|r| r.page).and_then(|i| self.config.plugins[i].color);
            return match self.mode_target(strip) {
                Target::None => StripColor::Off,
                _ => page_color.unwrap_or(colors.plugin_mode),
            };
        }
        let Some(track) = self.strip_track(strip) else { return StripColor::Off };
        if let (Mode::Send(_), Some(c)) = (self.mode, colors.send_mode) {
            return c;
        }
        if let Some(c) = self.config.color_rule(&self.daw.name(track)) {
            return c;
        }
        match self.daw.color(track) {
            Some((r, g, b)) => colors.matching.nearest(r, g, b),
            None => colors.uncolored,
        }
    }

    fn refresh_colors(&mut self) {
        let colors: [StripColor; STRIPS] = std::array::from_fn(|i| self.strip_color(i));
        if self.sent.colors != Some(colors) {
            self.sent.colors = Some(colors);
            self.send(&mcu::strip_colors(&colors));
        }
    }

    fn led_for_action(&self, action: &Action, button: Button) -> Led {
        let on = |b: bool| if b { Led::On } else { Led::Off };
        match action {
            Action::Command { command, led: true } => {
                let id = match command {
                    CommandRef::Id(id) => *id,
                    CommandRef::Name(n) => self.commands.get(n).copied().unwrap_or(0),
                };
                on(id != 0 && self.daw.command_state(id) == 1)
            }
            Action::Command { .. } => Led::Off,
            Action::Fx { name, .. } => {
                let open = self
                    .daw
                    .selected_tracks()
                    .first()
                    .and_then(|&t| self.daw.fx_by_name(t, name, false).map(|fx| self.daw.fx_is_open(t, fx)));
                on(open == Some(true))
            }
            Action::Param { param, .. } => {
                let Some(r) = &self.plugin.resolved else { return Led::Off };
                match param {
                    ParamRef::Index(i) => on(self.daw.param_value(r.track, r.fx, *i) >= 0.5),
                    ParamRef::Name(_) => match self.resolve_param(r.track, r.fx, param) {
                        Some(i) => on(self.daw.param_value(r.track, r.fx, i) >= 0.5),
                        None => Led::Off,
                    },
                }
            }
            Action::Builtin(b) => {
                let play = self.daw.play_state();
                let first_selected_mode = || self.daw.selected_tracks().first().map(|&t| self.daw.auto_mode(t));
                match b {
                    Builtin::Play if play.paused => Led::Blink,
                    Builtin::Play => on(play.playing),
                    Builtin::Record => on(play.recording),
                    Builtin::Rewind | Builtin::FastForward => on(self.held.contains(b)),
                    Builtin::Cycle => on(self.daw.repeat()),
                    Builtin::ModePan => on(self.mode == Mode::Pan),
                    Builtin::ModeWidth => on(self.mode == Mode::Width),
                    Builtin::ModeSend => on(matches!(self.mode, Mode::Send(_))),
                    Builtin::ModePlugin => on(self.mode == Mode::Plugin),
                    Builtin::Flip => on(self.flip),
                    Builtin::NameValue => on(self.show_values),
                    Builtin::Zoom => on(self.zoom),
                    Builtin::Scrub => on(self.scrub),
                    Builtin::AutoTrim => on(first_selected_mode() == Some(0)),
                    Builtin::AutoRead => on(first_selected_mode() == Some(1)),
                    Builtin::AutoTouch => on(first_selected_mode() == Some(2)),
                    Builtin::AutoWrite => on(first_selected_mode() == Some(3)),
                    Builtin::AutoLatch => on(matches!(first_selected_mode(), Some(4) | Some(5))),
                    Builtin::UnsoloAll => on(self.daw.any_solo()),
                    Builtin::ToggleFxWindow => {
                        on(self.plugin.resolved.as_ref().is_some_and(|r| self.daw.fx_is_open(r.track, r.fx)))
                    }
                    _ => {
                        let _ = button;
                        Led::Off
                    }
                }
            }
        }
    }

    fn refresh_leds(&mut self) {
        let on = |b: bool| if b { Led::On } else { Led::Off };
        let mut leds: Vec<(Button, Led)> = Vec::with_capacity(128);
        for strip in 0..STRIPS as u8 {
            let track = self.strip_track(strip as usize);
            let state = |f: &dyn Fn(Track) -> bool| on(track.is_some_and(f));
            leds.push((Button::Rec(strip), state(&|t| self.daw.is_armed(t))));
            leds.push((Button::Solo(strip), state(&|t| self.daw.is_soloed(t))));
            leds.push((Button::Mute(strip), state(&|t| self.daw.is_muted(t))));
            leds.push((Button::Select(strip), state(&|t| self.daw.is_selected(t))));
        }
        for &button in Button::NAMED {
            let led = match button {
                Button::Shift => on(self.shift),
                Button::Option => on(self.option),
                Button::Control => on(self.control),
                Button::Alt => on(self.alt),
                Button::SmpteLed => on(self.time_format == TimeFormat::Time),
                Button::BeatsLed => on(self.time_format == TimeFormat::Beats),
                Button::RudeSoloLed => on(self.daw.any_solo()),
                Button::Left | Button::Right | Button::Up | Button::Down if self.zoom => Led::On,
                _ => match self.action_for(button) {
                    Some(action) => self.led_for_action(&action, button),
                    None => Led::Off,
                },
            };
            leds.push((button, led));
        }
        for (button, led) in leds {
            let note = button.note();
            if self.sent.leds.get(&note) != Some(&led) {
                self.sent.leds.insert(note, led);
                self.send(&mcu::led(button, led));
            }
        }
    }

    fn refresh_meters(&mut self) {
        if !self.config.general.meters {
            return;
        }
        for strip in 0..STRIPS {
            let level = self.strip_track(strip).map(|t| mcu::meter_level(self.daw.peak_db(t))).unwrap_or(0);
            // The X-Touch lets meters fall on its own, so keep sending while there is signal.
            if level > 0 || self.sent.meters[strip] != 0 {
                self.send(&mcu::meter(strip as u8, level));
            }
            self.sent.meters[strip] = level;
        }
    }

    fn refresh_timecode(&mut self) {
        let pos = self.daw.position();
        let text = match self.time_format {
            TimeFormat::Beats => {
                let (bar, beat, frac) = self.daw.bars_beats(pos);
                let sixteenths = frac * 4.0;
                format!(
                    "{:>3}.{:>2}.{:02}.{:03}",
                    bar.rem_euclid(1000),
                    beat.rem_euclid(100),
                    sixteenths.floor() as i32 + 1,
                    (sixteenths.fract() * 1000.0).floor() as i32
                )
            }
            TimeFormat::Time => {
                let ms_total = (pos.max(0.0) * 1000.0).round() as u64;
                let (h, m, s, ms) =
                    (ms_total / 3_600_000, ms_total / 60_000 % 60, ms_total / 1000 % 60, ms_total % 1000);
                format!("{:>3}.{:02}.{:02}.{:03}", h % 1000, m, s, ms)
            }
        };
        if self.sent.timecode.as_deref() != Some(text.as_str()) {
            for msg in mcu::timecode(&text) {
                self.send(&msg);
            }
            self.sent.timecode = Some(text);
        }
        let assignment = match self.mode {
            _ if self.flip => "FL".to_string(),
            Mode::Pan => "PN".into(),
            Mode::Width => "WD".into(),
            Mode::Send(n) => format!("S{}", n + 1),
            Mode::Plugin => match &self.plugin.resolved {
                Some(r) => format!("{:>2}", r.fx + 1),
                None => "--".into(),
            },
        };
        if self.sent.assignment.as_deref() != Some(assignment.as_str()) {
            for msg in mcu::assignment(&assignment) {
                self.send(&msg);
            }
            self.sent.assignment = Some(assignment);
        }
    }

    /// Turn everything off (REAPER is closing).
    fn blank(&mut self) {
        if self.ports.is_none() {
            return;
        }
        for strip in 0..=MASTER {
            self.send(&mcu::fader(strip as u8, 0));
        }
        for strip in 0..STRIPS {
            self.send(&mcu::ring_off(strip as u8));
            self.send(&mcu::meter(strip as u8, 0));
        }
        for row in 0..2 {
            self.send(&mcu::display_text(row, 0, &" ".repeat(STRIPS * STRIP_CHARS)));
        }
        self.send(&mcu::strip_colors(&[StripColor::Off; STRIPS]));
        for msg in mcu::timecode("").into_iter().chain(mcu::assignment("")) {
            self.send(&msg);
        }
        let notes: Vec<u8> = self.sent.leds.iter().filter(|(_, l)| **l != Led::Off).map(|(n, _)| *n).collect();
        for note in notes {
            self.send(&[0x90, note, 0]);
        }
        self.sent = Sent::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting() {
        assert_eq!(fmt_db(1.0), "0.0dB");
        assert_eq!(fmt_db(0.0), "-inf");
        assert_eq!(fmt_pan(0.0), "<C>");
        assert_eq!(fmt_pan(-0.35), "L35");
        assert_eq!(fmt_pan(1.0), "R100");
        assert_eq!(short_fx_name("VST3: Pro-Q 3 (FabFilter)"), "Pro-Q 3");
        assert_eq!(short_fx_name("JS: ReaComp"), "ReaComp");
    }
}
