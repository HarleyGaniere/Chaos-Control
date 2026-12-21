//! User configuration, loaded from `chaos-control.toml` (the connector decides where it lives;
//! for REAPER it is the REAPER resource folder).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::color::ColorMatching;
use crate::mcu::{Button, RingMode, StripColor};

/// The commented example config, also written out on first start.
pub const DEFAULT_CONFIG: &str = include_str!("../../config/chaos-control.toml");

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RawConfig {
    pub midi: MidiConfig,
    pub general: General,
    pub colors: Colors,
    pub buttons: HashMap<String, RawBinding>,
    pub shift_buttons: HashMap<String, RawBinding>,
    pub plugin: Vec<RawPluginPage>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct MidiConfig {
    /// Name (or part of the name) of the X-Touch MIDI input port.
    pub input: String,
    /// Name (or part of the name) of the X-Touch MIDI output port.
    pub output: String,
}

impl Default for MidiConfig {
    fn default() -> Self {
        Self { input: "X-Touch".into(), output: "X-Touch".into() }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TimeFormat {
    Beats,
    Time,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct General {
    /// How far one press of Bank Left/Right moves.
    pub bank_size: u32,
    /// Pan change per encoder tick (pan range is -1..1).
    pub pan_step: f64,
    /// Plugin parameter change per encoder tick (parameter range is 0..1).
    pub param_step: f64,
    /// Send level change per encoder tick, in dB.
    pub send_step_db: f64,
    /// Hold Shift for steps this many times smaller.
    pub fine_divisor: f64,
    /// Round plugin parameters to tidy values as the plugin shows them (e.g. -15.5 dB, not -15.6 dB).
    pub snap_params: bool,
    /// Plugin parameter step for values in dB.
    pub snap_db: f64,
    /// Plugin parameter step for values in %.
    pub snap_percent: f64,
    /// Other plugin values (Hz, ms, ratio, ...) keep this many significant digits.
    pub snap_digits: u32,
    pub meters: bool,
    pub timecode: TimeFormat,
    /// Edit cursor movement per jog wheel tick, in quarter notes.
    pub jog_step_qn: f64,
    /// Same, while Scrub is on.
    pub jog_scrub_step_qn: f64,
    /// Show tracks from the mixer view (respects "show in mixer") instead of the arrange view.
    pub follow_mixer_visibility: bool,
}

impl Default for General {
    fn default() -> Self {
        Self {
            bank_size: 8,
            pan_step: 0.02,
            param_step: 0.01,
            send_step_db: 0.5,
            fine_divisor: 8.0,
            snap_params: true,
            snap_db: 0.5,
            snap_percent: 1.0,
            snap_digits: 3,
            meters: true,
            timecode: TimeFormat::Beats,
            jog_step_qn: 0.25,
            jog_scrub_step_qn: 0.0625,
            follow_mixer_visibility: true,
        }
    }
}

// No `deny_unknown_fields` here: serde does not support it together with `flatten`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct Colors {
    #[serde(flatten)]
    pub matching: ColorMatching,
    /// Color for tracks with no custom color.
    pub uncolored: StripColor,
    /// Strip color in send mode and plugin mode (overrides track colors).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub send_mode: Option<StripColor>,
    pub plugin_mode: StripColor,
    /// Name based overrides, first match wins.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rule: Vec<ColorRule>,
}

impl Default for Colors {
    fn default() -> Self {
        Self {
            matching: ColorMatching::default(),
            uncolored: StripColor::White,
            send_mode: None,
            plugin_mode: StripColor::Cyan,
            rule: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ColorRule {
    /// Case-insensitive part of the track name.
    pub name: String,
    pub color: StripColor,
}

/// A DAW action. In REAPER: a numeric command ID or a named command such as `_SWS_ABOUT`.
/// Other DAWs use names only (e.g. Ardour's `Transport/ToggleRoll`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(untagged)]
pub enum CommandRef {
    Id(i32),
    Name(String),
}

/// Plugin parameter by index (0-based) or by (part of its) name.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum ParamRef {
    Index(u32),
    Name(String),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ParamMode {
    /// Flip between 0 and 1 (or between `value` and 0).
    #[default]
    Toggle,
    /// `value` (default 1) while held, 0 when released.
    Momentary,
    /// Set to `value` on press.
    Set,
}

/// Built-in surface functions.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Builtin {
    None,
    Play,
    Stop,
    Record,
    Rewind,
    FastForward,
    Cycle,
    BankLeft,
    BankRight,
    ChannelLeft,
    ChannelRight,
    ModePan,
    ModeWidth,
    ModeSend,
    ModePlugin,
    Flip,
    NameValue,
    SmpteBeats,
    Zoom,
    Scrub,
    AutoRead,
    AutoWrite,
    AutoTrim,
    AutoTouch,
    AutoLatch,
    Undo,
    Redo,
    UnsoloAll,
    UnmuteAll,
    /// Move the edit cursor to the start / end of the project.
    GoStart,
    GoEnd,
    /// Close the floating window of the plugin being edited, or open it.
    ToggleFxWindow,
}

/// One button binding as written in the config file. Exactly one of
/// `builtin`, `command`, `fx` or `param` must be given.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct RawBinding {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub builtin: Option<Builtin>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<CommandRef>,
    /// Open/close the plugin with this name on the selected track.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fx: Option<String>,
    /// For `fx`: add the plugin to the track if it isn't there yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insert: Option<bool>,
    /// Parameter of the plugin page this binding belongs to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub param: Option<ParamRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<ParamMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    /// Light the button's LED from the action's toggle state (default: true for commands).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub led: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Builtin(Builtin),
    Command { command: CommandRef, led: bool },
    Fx { name: String, insert: bool },
    Param { param: ParamRef, mode: ParamMode, value: f64 },
}

impl Builtin {
    /// Every built-in, in the order the editor lists them.
    pub const ALL: &'static [Builtin] = &[
        Builtin::None,
        Builtin::Play,
        Builtin::Stop,
        Builtin::Record,
        Builtin::Rewind,
        Builtin::FastForward,
        Builtin::Cycle,
        Builtin::GoStart,
        Builtin::GoEnd,
        Builtin::BankLeft,
        Builtin::BankRight,
        Builtin::ChannelLeft,
        Builtin::ChannelRight,
        Builtin::ModePan,
        Builtin::ModeWidth,
        Builtin::ModeSend,
        Builtin::ModePlugin,
        Builtin::ToggleFxWindow,
        Builtin::Flip,
        Builtin::NameValue,
        Builtin::SmpteBeats,
        Builtin::Zoom,
        Builtin::Scrub,
        Builtin::AutoRead,
        Builtin::AutoWrite,
        Builtin::AutoTrim,
        Builtin::AutoTouch,
        Builtin::AutoLatch,
        Builtin::Undo,
        Builtin::Redo,
        Builtin::UnsoloAll,
        Builtin::UnmuteAll,
    ];

    /// Name as written in the config file, e.g. `"fast_forward"`.
    pub fn name(self) -> String {
        match toml::Value::try_from(self) {
            Ok(toml::Value::String(s)) => s,
            _ => format!("{self:?}"),
        }
    }

    /// Plain-language description for the editor.
    pub fn description(self) -> &'static str {
        match self {
            Builtin::None => "Nothing",
            Builtin::Play => "Play",
            Builtin::Stop => "Stop",
            Builtin::Record => "Record",
            Builtin::Rewind => "Rewind (repeats while held)",
            Builtin::FastForward => "Fast forward (repeats while held)",
            Builtin::Cycle => "Toggle loop",
            Builtin::GoStart => "Go to project start",
            Builtin::GoEnd => "Go to project end",
            Builtin::BankLeft => "Previous 8 tracks",
            Builtin::BankRight => "Next 8 tracks",
            Builtin::ChannelLeft => "Previous track (plugin mode: previous page)",
            Builtin::ChannelRight => "Next track (plugin mode: next page)",
            Builtin::ModePan => "Encoders: pan",
            Builtin::ModeWidth => "Encoders: stereo width",
            Builtin::ModeSend => "Encoders: send level (press again for next send)",
            Builtin::ModePlugin => "Encoders: plugin (press again for next plugin)",
            Builtin::ToggleFxWindow => "Open / close the plugin window",
            Builtin::Flip => "Swap faders and encoders",
            Builtin::NameValue => "Bottom row shows fader values",
            Builtin::SmpteBeats => "Time display: beats / time",
            Builtin::Zoom => "Arrows and jog wheel zoom",
            Builtin::Scrub => "Jog wheel in fine steps",
            Builtin::AutoRead => "Automation: Read",
            Builtin::AutoWrite => "Automation: Write",
            Builtin::AutoTrim => "Automation: Trim/Read",
            Builtin::AutoTouch => "Automation: Touch",
            Builtin::AutoLatch => "Automation: Latch",
            Builtin::Undo => "Undo",
            Builtin::Redo => "Redo",
            Builtin::UnsoloAll => "Unsolo all tracks",
            Builtin::UnmuteAll => "Unmute all tracks",
        }
    }
}

impl RawBinding {
    fn into_action(self, allow_param: bool) -> Result<Action, String> {
        let given = [self.builtin.is_some(), self.command.is_some(), self.fx.is_some(), self.param.is_some()]
            .iter()
            .filter(|&&b| b)
            .count();
        if given != 1 {
            return Err("needs exactly one of `builtin`, `command`, `fx` or `param`".into());
        }
        if let Some(b) = self.builtin {
            return Ok(Action::Builtin(b));
        }
        if let Some(command) = self.command {
            return Ok(Action::Command { command, led: self.led.unwrap_or(true) });
        }
        if let Some(name) = self.fx {
            return Ok(Action::Fx { name, insert: self.insert.unwrap_or(true) });
        }
        let param = self.param.expect("checked above");
        if !allow_param {
            return Err("`param` bindings only work inside a [[plugin]] page".into());
        }
        Ok(Action::Param { param, mode: self.mode.unwrap_or_default(), value: self.value.unwrap_or(1.0) })
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(untagged)]
pub enum RawEncoder {
    Simple(ParamRef),
    Detailed {
        param: ParamRef,
        #[serde(skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ring: Option<RingModeName>,
        #[serde(skip_serializing_if = "Option::is_none")]
        step: Option<f64>,
        /// Round to multiples of this, in the plugin's own units (0 = don't round).
        #[serde(skip_serializing_if = "Option::is_none")]
        snap: Option<f64>,
        /// Value set when the encoder is pushed.
        #[serde(skip_serializing_if = "Option::is_none")]
        default: Option<f64>,
    },
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RingModeName {
    Dot,
    BoostCut,
    Wrap,
    Spread,
}

impl From<RingModeName> for RingMode {
    fn from(value: RingModeName) -> Self {
        match value {
            RingModeName::Dot => RingMode::Dot,
            RingModeName::BoostCut => RingMode::BoostCut,
            RingModeName::Wrap => RingMode::Wrap,
            RingModeName::Spread => RingMode::Spread,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RawPluginPage {
    /// Case-insensitive part of the plugin name as the DAW shows it, e.g. "Pro-Q 3" or "ReaComp".
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub encoders: Vec<RawEncoder>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub buttons: HashMap<String, RawBinding>,
    /// Page buttons while Shift is held.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub shift_buttons: HashMap<String, RawBinding>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<StripColor>,
}

#[derive(Clone, Debug)]
pub struct EncoderMap {
    pub param: ParamRef,
    pub label: Option<String>,
    pub ring: RingMode,
    pub step: Option<f64>,
    pub snap: Option<f64>,
    pub default: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct PluginPage {
    pub name: String,
    pub encoders: Vec<EncoderMap>,
    pub buttons: HashMap<Button, Action>,
    pub shift_buttons: HashMap<Button, Action>,
    pub color: Option<StripColor>,
}

/// Validated configuration used by the surface.
#[derive(Clone, Debug)]
pub struct Config {
    pub midi: MidiConfig,
    pub general: General,
    pub colors: Colors,
    pub buttons: HashMap<Button, Action>,
    pub shift_buttons: HashMap<Button, Action>,
    pub plugins: Vec<PluginPage>,
}

impl Default for Config {
    fn default() -> Self {
        Config::from_raw(RawConfig::default()).0
    }
}

impl Config {
    /// Parse a config file. Problems with individual entries are reported as warnings and
    /// skipped, so a typo in one binding doesn't take the whole surface down.
    pub fn parse(text: &str) -> Result<(Config, Vec<String>), String> {
        let raw: RawConfig = toml::from_str(text).map_err(|e| e.to_string())?;
        Ok(Config::from_raw(raw))
    }

    fn from_raw(raw: RawConfig) -> (Config, Vec<String>) {
        let mut warnings = Vec::new();
        let mut buttons = default_bindings();
        merge_bindings(&mut buttons, raw.buttons, "buttons", false, &mut warnings);
        let mut shift_buttons = default_shift_bindings();
        merge_bindings(&mut shift_buttons, raw.shift_buttons, "shift_buttons", false, &mut warnings);
        let plugins = raw
            .plugin
            .into_iter()
            .map(|page| {
                let mut buttons = HashMap::new();
                let section = format!("plugin \"{}\" buttons", page.name);
                merge_bindings(&mut buttons, page.buttons, &section, true, &mut warnings);
                let mut shift_buttons = HashMap::new();
                let section = format!("plugin \"{}\" shift_buttons", page.name);
                merge_bindings(&mut shift_buttons, page.shift_buttons, &section, true, &mut warnings);
                PluginPage {
                    name: page.name,
                    encoders: page
                        .encoders
                        .into_iter()
                        .map(|e| match e {
                            RawEncoder::Simple(param) => EncoderMap {
                                param,
                                label: None,
                                ring: RingMode::Wrap,
                                step: None,
                                snap: None,
                                default: None,
                            },
                            RawEncoder::Detailed { param, label, ring, step, snap, default } => EncoderMap {
                                param,
                                label,
                                ring: ring.map(Into::into).unwrap_or(RingMode::Wrap),
                                step,
                                snap,
                                default,
                            },
                        })
                        .collect(),
                    buttons,
                    shift_buttons,
                    color: page.color,
                }
            })
            .collect();
        let config =
            Config { midi: raw.midi, general: raw.general, colors: raw.colors, buttons, shift_buttons, plugins };
        (config, warnings)
    }

    /// The plugin page for an FX name: of the pages whose name it contains, the most specific
    /// (longest) one, so "Pro-R 2" beats "Pro-R". Ties go to the first page.
    pub fn plugin_page(&self, fx_name: &str) -> Option<&PluginPage> {
        self.plugin_page_index(fx_name).map(|i| &self.plugins[i])
    }

    pub fn plugin_page_index(&self, fx_name: &str) -> Option<usize> {
        let fx_name = fx_name.to_lowercase();
        let mut best: Option<(usize, usize)> = None;
        for (i, page) in self.plugins.iter().enumerate() {
            let name = page.name.trim().to_lowercase();
            if !name.is_empty() && fx_name.contains(&name) && best.is_none_or(|(_, len)| name.len() > len) {
                best = Some((i, name.len()));
            }
        }
        best.map(|(i, _)| i)
    }

    pub fn color_rule(&self, track_name: &str) -> Option<StripColor> {
        let track_name = track_name.to_lowercase();
        self.colors
            .rule
            .iter()
            .find(|r| !r.name.is_empty() && track_name.contains(&r.name.to_lowercase()))
            .map(|r| r.color)
    }
}

fn merge_bindings(
    target: &mut HashMap<Button, Action>,
    source: HashMap<String, RawBinding>,
    section: &str,
    allow_param: bool,
    warnings: &mut Vec<String>,
) {
    for (name, binding) in source {
        let Some(button) = Button::from_name(&name) else {
            warnings.push(format!("[{section}] unknown button \"{name}\""));
            continue;
        };
        match binding.into_action(allow_param) {
            Ok(Action::Builtin(Builtin::None)) => {
                target.remove(&button);
            }
            Ok(action) => {
                target.insert(button, action);
            }
            Err(e) => warnings.push(format!("[{section}] \"{name}\": {e}")),
        }
    }
}

/// What every button does out of the box. Chosen to match the labels printed on the X-Touch.
pub fn default_bindings() -> HashMap<Button, Action> {
    use Builtin as B;
    let cmd = |id: i32| Action::Command { command: CommandRef::Id(id), led: true };
    let b = Action::Builtin;
    HashMap::from([
        // Encoder assign
        (Button::Track, b(B::ModeWidth)),
        (Button::Pan, b(B::ModePan)),
        (Button::Send, b(B::ModeSend)),
        (Button::Plugin, b(B::ModePlugin)),
        // Banking
        (Button::BankLeft, b(B::BankLeft)),
        (Button::BankRight, b(B::BankRight)),
        (Button::ChannelLeft, b(B::ChannelLeft)),
        (Button::ChannelRight, b(B::ChannelRight)),
        (Button::Flip, b(B::Flip)),
        (Button::GlobalView, cmd(40078)), // View: Toggle mixer visible
        // Display
        (Button::NameValue, b(B::NameValue)),
        (Button::SmpteBeats, b(B::SmpteBeats)),
        // Automation (applies to selected tracks)
        (Button::Read, b(B::AutoRead)),
        (Button::Write, b(B::AutoWrite)),
        (Button::Trim, b(B::AutoTrim)),
        (Button::Touch, b(B::AutoTouch)),
        (Button::Latch, b(B::AutoLatch)),
        // Utility
        (Button::Save, cmd(40026)), // File: Save project
        (Button::Undo, b(B::Undo)),
        (Button::Cancel, b(B::Redo)),
        // Transport row
        (Button::Marker, cmd(40157)), // Markers: Insert marker at current position
        (Button::Cycle, b(B::Cycle)),
        (Button::Click, cmd(40364)), // Options: Toggle metronome
        (Button::SoloClear, b(B::UnsoloAll)),
        (Button::Rewind, b(B::Rewind)),
        (Button::FastForward, b(B::FastForward)),
        (Button::Stop, b(B::Stop)),
        (Button::Play, b(B::Play)),
        (Button::Record, b(B::Record)),
        // Navigation
        (Button::Up, cmd(40286)),    // Track: Go to previous track
        (Button::Down, cmd(40285)),  // Track: Go to next track
        (Button::Left, cmd(40172)),  // Markers: Go to previous marker/project start
        (Button::Right, cmd(40173)), // Markers: Go to next marker/project end
        (Button::Zoom, b(B::Zoom)),
        (Button::Scrub, b(B::Scrub)),
    ])
}

/// What buttons do with Shift held, out of the box.
pub fn default_shift_bindings() -> HashMap<Button, Action> {
    use Builtin as B;
    HashMap::from([
        (Button::Rewind, Action::Builtin(B::GoStart)),
        (Button::FastForward, Action::Builtin(B::GoEnd)),
        (Button::Undo, Action::Builtin(B::Redo)),
        (Button::SoloClear, Action::Builtin(B::UnmuteAll)),
        (Button::Plugin, Action::Builtin(B::ToggleFxWindow)),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_config_parses_without_warnings() {
        let (config, warnings) = Config::parse(DEFAULT_CONFIG).expect("bundled config must parse");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(config.buttons.get(&Button::Play), Some(&Action::Builtin(Builtin::Play)));
    }

    #[test]
    fn user_bindings_override_defaults() {
        let text = r#"
            [buttons]
            f1 = { command = 40044 }
            f2 = { command = "_SWS_SAVEVIEW" }
            f3 = { fx = "ReaEQ" }
            marker = { builtin = "none" }
            nonsense = { command = 1 }

            [[plugin]]
            name = "ReaComp"
            encoders = [0, "Ratio", { param = "Attack", label = "Atk", ring = "boost_cut" }]
            buttons = { f1 = { param = "Bypass" } }
        "#;
        let (config, warnings) = Config::parse(text).unwrap();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(
            config.buttons.get(&Button::F1),
            Some(&Action::Command { command: CommandRef::Id(40044), led: true })
        );
        assert_eq!(
            config.buttons.get(&Button::F2),
            Some(&Action::Command { command: CommandRef::Name("_SWS_SAVEVIEW".into()), led: true })
        );
        assert_eq!(config.buttons.get(&Button::F3), Some(&Action::Fx { name: "ReaEQ".into(), insert: true }));
        assert!(!config.buttons.contains_key(&Button::Marker));
        let page = config.plugin_page("VST: ReaComp (Cockos)").unwrap();
        assert!(config.plugin_page("VST3: Pro-R 2 (FabFilter)").is_none());
        assert_eq!(page.encoders.len(), 3);
        assert_eq!(page.encoders[2].ring, RingMode::BoostCut);
        assert!(matches!(page.buttons.get(&Button::F1), Some(Action::Param { .. })));
    }

    #[test]
    fn most_specific_plugin_page_wins() {
        let text = "[[plugin]]\nname = \"Pro-R\"\n[[plugin]]\nname = \"Pro-R 2\"\n";
        let (config, _) = Config::parse(text).unwrap();
        assert_eq!(config.plugin_page("VST3: Pro-R 2 (FabFilter)").unwrap().name, "Pro-R 2");
        assert_eq!(config.plugin_page("VST3: Pro-R (FabFilter)").unwrap().name, "Pro-R");
    }

    #[test]
    fn param_binding_outside_plugin_is_rejected() {
        let (_, warnings) = Config::parse("[buttons]\nf1 = { param = 3 }").unwrap();
        assert_eq!(warnings.len(), 1);
    }
}
