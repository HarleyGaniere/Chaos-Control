//! Reusable pieces of the editor UI.

use chaos_core::config::{
    Builtin, CommandRef, General, PageSteps, ParamMode, ParamRef, RawBinding, RawEncoder, RingModeName, UnitStep,
    tidy_floor,
};
use chaos_core::mcu::StripColor;
use chaos_core::plugin_cache::PluginCache;
use eframe::egui::{self, Color32, RichText};

pub struct BindingContext<'a> {
    /// Plugins the surface has seen (short names).
    pub fx_names: &'a [String],
    /// `Some` on a plugin page, where buttons can also bind parameters; holds the parameter
    /// names of the page's plugin when they are known.
    pub params: Option<Option<&'a [String]>>,
    /// REAPER action names.
    pub actions: &'a crate::actions::Actions,
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum Kind {
    Default,
    Nothing,
    Builtin,
    Command,
    Fx,
    Param,
}

fn kind_of(b: &Option<RawBinding>) -> Kind {
    match b {
        None => Kind::Default,
        Some(b) if b.builtin == Some(Builtin::None) => Kind::Nothing,
        Some(b) if b.builtin.is_some() => Kind::Builtin,
        Some(b) if b.command.is_some() => Kind::Command,
        Some(b) if b.fx.is_some() => Kind::Fx,
        Some(b) if b.param.is_some() => Kind::Param,
        Some(_) => Kind::Nothing,
    }
}

/// Choose what a button does. `None` means "keep the default" (or, on a plugin page, "do what
/// the button normally does").
pub fn binding_editor(
    ui: &mut egui::Ui,
    id: &str,
    binding: &mut Option<RawBinding>,
    default: Option<String>,
    ctx: &BindingContext,
) {
    let on_page = ctx.params.is_some();
    let current = kind_of(binding);
    let default_text = match (&default, on_page) {
        (Some(d), true) => format!("Not set: {d}"),
        (None, true) => "Normal function".to_string(),
        (Some(d), false) => format!("Default: {d}"),
        (None, false) => "Default: nothing".to_string(),
    };
    let mut kinds = vec![
        (Kind::Default, default_text),
        (Kind::Nothing, "Nothing".into()),
        (Kind::Builtin, "Built-in function".into()),
        (Kind::Command, "REAPER action".into()),
        (Kind::Fx, "Open a plugin".into()),
    ];
    if on_page {
        kinds.push((Kind::Param, "Plugin parameter".into()));
    }
    let mut chosen = current;
    ui.vertical(|ui| {
        for (kind, text) in &kinds {
            ui.radio_value(&mut chosen, *kind, text.as_str());
        }
    });
    if chosen != current {
        *binding = match chosen {
            Kind::Default => None,
            Kind::Nothing => Some(RawBinding { builtin: Some(Builtin::None), ..Default::default() }),
            Kind::Builtin => Some(RawBinding { builtin: Some(Builtin::Play), ..Default::default() }),
            Kind::Command => Some(RawBinding { command: Some(CommandRef::Name(String::new())), ..Default::default() }),
            Kind::Fx => {
                Some(RawBinding { fx: Some(ctx.fx_names.first().cloned().unwrap_or_default()), ..Default::default() })
            }
            Kind::Param => Some(RawBinding { param: Some(ParamRef::Index(0)), ..Default::default() }),
        };
    }
    ui.add_space(8.0);
    let Some(b) = binding else { return };
    match chosen {
        Kind::Builtin => {
            let selected = b.builtin.unwrap_or(Builtin::Play);
            egui::ComboBox::from_id_salt((id, "builtin")).width(300.0).selected_text(selected.description()).show_ui(
                ui,
                |ui| {
                    for builtin in Builtin::ALL.iter().filter(|b| **b != Builtin::None) {
                        ui.selectable_value(&mut b.builtin, Some(*builtin), builtin.description());
                    }
                },
            );
        }
        Kind::Command => {
            action_search(ui, (id, "actions"), ctx.actions, &mut b.command);
            ui.add_space(4.0);
            ui.label("Or type a command ID or name:");
            let mut text = match &b.command {
                Some(CommandRef::Id(i)) => i.to_string(),
                Some(CommandRef::Name(n)) => n.clone(),
                None => String::new(),
            };
            let edit = egui::TextEdit::singleline(&mut text).hint_text("40044 or _SWS_SAVEVIEW").desired_width(260.0);
            if ui.add(edit).changed() {
                let text = text.trim();
                b.command = Some(match text.parse::<i32>() {
                    Ok(i) => CommandRef::Id(i),
                    Err(_) => CommandRef::Name(text.to_string()),
                });
            }
            match b.command.as_ref().and_then(|c| ctx.actions.name(c)) {
                Some(name) => {
                    ui.label(RichText::new(name).strong());
                }
                None if ctx.actions.has_reaper_list() => {
                    ui.colored_label(ui.visuals().warn_fg_color, "No REAPER action with that ID or name.");
                }
                None => {
                    ui.label(
                        RichText::new(
                            "Open the editor from REAPER (Open editor button or action) to see action names here.",
                        )
                        .weak()
                        .small(),
                    );
                }
            }
            let mut led = b.led.unwrap_or(true);
            if ui.checkbox(&mut led, "Light the button when the action is on").changed() {
                b.led = if led { None } else { Some(false) };
            }
        }
        Kind::Fx => {
            ui.label("Plugin name (or part of it):");
            ui.horizontal(|ui| {
                let fx = b.fx.get_or_insert_with(String::new);
                ui.add(egui::TextEdit::singleline(fx).desired_width(200.0));
                pick_menu(ui, ctx.fx_names, fx);
            });
            ui.label(RichText::new("Opens or closes it on the selected track.").weak().small());
            let mut insert = b.insert.unwrap_or(true);
            if ui.checkbox(&mut insert, "Add it to the track if it isn't there").changed() {
                b.insert = if insert { None } else { Some(false) };
            }
        }
        Kind::Param => {
            let names = ctx.params.flatten();
            ui.horizontal(|ui| {
                ui.label("Parameter:");
                let param = b.param.get_or_insert(ParamRef::Index(0));
                param_field(ui, (id, "param"), param, names);
            });
            let mode = b.mode.unwrap_or_default();
            let mut new_mode = mode;
            ui.horizontal(|ui| {
                ui.radio_value(&mut new_mode, ParamMode::Toggle, "Toggle");
                ui.radio_value(&mut new_mode, ParamMode::Momentary, "While held");
                ui.radio_value(&mut new_mode, ParamMode::Set, "Set to a value");
            });
            if new_mode != mode {
                b.mode = if new_mode == ParamMode::default() { None } else { Some(new_mode) };
            }
            let mut value = b.value.unwrap_or(1.0);
            ui.horizontal(|ui| {
                ui.label(match new_mode {
                    ParamMode::Toggle => "Switches between 0 and",
                    ParamMode::Momentary => "Value while held",
                    ParamMode::Set => "Value",
                });
                if ui.add(egui::DragValue::new(&mut value).range(0.0..=1.0).speed(0.005).max_decimals(3)).changed() {
                    b.value = if value == 1.0 { None } else { Some(value) };
                }
            });
            ui.label(RichText::new("Plugin parameters go from 0 to 1.").weak().small());
        }
        Kind::Default | Kind::Nothing => {}
    }
}

/// A text field for a parameter (index or name) with a menu of the known names.
pub fn param_field(ui: &mut egui::Ui, id: impl egui::AsIdSalt, param: &mut ParamRef, names: Option<&[String]>) {
    let mut text = param_text(param);
    let edit = egui::TextEdit::singleline(&mut text).desired_width(140.0).hint_text("index or name");
    let response = ui.add(edit);
    if let Some(names) = names {
        match resolve(names, param) {
            Some(i) => {
                response.on_hover_text(format!("{i}: {}", names[i]));
            }
            None => {
                response.on_hover_text("Not found in this plugin's parameters");
                ui.colored_label(ui.visuals().warn_fg_color, "⚠")
                    .on_hover_text("Not found in this plugin's parameters");
            }
        }
    }
    if text != param_text(param) {
        *param = match text.trim().parse::<u32>() {
            Ok(i) => ParamRef::Index(i),
            Err(_) => ParamRef::Name(text),
        };
    }
    if let Some(names) = names {
        ui.push_id(id, |ui| {
            ui.menu_button("▾", |ui| {
                let filter = search_box(ui, "Search parameters");
                let matching: Vec<usize> =
                    (0..names.len()).filter(|&i| matches_filter(&format!("{i} {}", names[i]), &filter)).collect();
                let row = ui.spacing().interact_size.y;
                egui::ScrollArea::vertical().max_height(420.0).show_rows(ui, row, matching.len(), |ui, range| {
                    for &i in &matching[range] {
                        if ui.button(format!("{i}: {}", names[i])).clicked() {
                            *param = param_ref_for(names, i);
                            ui.close();
                        }
                    }
                });
            });
        });
    }
}

/// A search field at the top of a menu; its text is kept while the menu is open.
fn search_box(ui: &mut egui::Ui, hint: &str) -> String {
    let id = ui.scope_id().with("search");
    let mut text: String = ui.data_mut(|d| d.get_temp(id).unwrap_or_default());
    let response = ui.add(egui::TextEdit::singleline(&mut text).hint_text(hint).desired_width(380.0));
    if ui.memory(|m| m.focused().is_none()) {
        response.request_focus();
    }
    ui.data_mut(|d| d.insert_temp(id, text.clone()));
    ui.separator();
    text
}

/// Every word of the filter appears in the text (case-insensitive).
fn matches_filter(text: &str, filter: &str) -> bool {
    let text = text.to_lowercase();
    filter.to_lowercase().split_whitespace().all(|w| text.contains(w))
}

/// Pick a REAPER action from the list REAPER saved, by typing part of its name.
pub fn action_search(
    ui: &mut egui::Ui,
    id: impl egui::AsIdSalt,
    actions: &crate::actions::Actions,
    command: &mut Option<CommandRef>,
) {
    ui.push_id(id, |ui| {
        ui.menu_button("Search REAPER actions…", |ui| {
            if !actions.has_reaper_list() {
                ui.label(
                    RichText::new("Showing only a few actions. Open the editor from REAPER to search all of them.")
                        .weak()
                        .small(),
                );
            }
            let filter = search_box(ui, "Type part of an action name, e.g. \"metronome\"");
            let matching: Vec<&chaos_core::action_list::ActionInfo> = actions
                .list
                .iter()
                .filter(|a| {
                    matches_filter(&format!("{} {} {}", a.id, a.named.as_deref().unwrap_or(""), a.name), &filter)
                })
                .collect();
            ui.label(RichText::new(format!("{} actions", matching.len())).weak().small());
            let row = ui.spacing().interact_size.y;
            egui::ScrollArea::vertical().max_height(440.0).min_scrolled_width(420.0).show_rows(
                ui,
                row,
                matching.len(),
                |ui, range| {
                    for a in &matching[range] {
                        let r = ui.button(&a.name).on_hover_text(match &a.named {
                            Some(n) => n.clone(),
                            None => format!("Command ID {}", a.id),
                        });
                        if r.clicked() {
                            *command = Some(crate::actions::Actions::reference(a));
                            ui.close();
                        }
                    }
                },
            );
        });
    });
}

/// Index of the parameter a reference points to, matched like the surface does: by index,
/// or by exact name first and then by the first name containing it.
pub fn resolve(names: &[String], param: &ParamRef) -> Option<usize> {
    match param {
        ParamRef::Index(i) => ((*i as usize) < names.len()).then_some(*i as usize),
        ParamRef::Name(name) => {
            let wanted = name.to_lowercase();
            let lower: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
            lower.iter().position(|n| *n == wanted).or_else(|| lower.iter().position(|n| n.contains(&wanted)))
        }
    }
}

pub fn resolves(names: &[String], param: &ParamRef) -> bool {
    resolve(names, param).is_some()
}

pub fn encoder_param(e: &RawEncoder) -> &ParamRef {
    match e {
        RawEncoder::Simple(p) => p,
        RawEncoder::Detailed { param, .. } => param,
    }
}

pub fn param_text(p: &ParamRef) -> String {
    match p {
        ParamRef::Index(i) => i.to_string(),
        ParamRef::Name(n) => n.clone(),
    }
}

/// Refer to a parameter by name when the name is unique (survives plugin updates that add
/// parameters), otherwise by index.
pub fn param_ref_for(names: &[String], index: usize) -> ParamRef {
    match names.get(index) {
        Some(name) if !name.is_empty() && names.iter().filter(|n| *n == name).count() == 1 => {
            ParamRef::Name(name.clone())
        }
        _ => ParamRef::Index(index as u32),
    }
}

/// Parameter names of the first cached plugin whose name contains `page_name`.
pub fn param_names_for(cache: &PluginCache, page_name: &str) -> Option<Vec<String>> {
    let wanted = page_name.trim().to_lowercase();
    if wanted.is_empty() {
        return None;
    }
    cache.plugins.iter().find(|(name, _)| name.to_lowercase().contains(&wanted)).map(|(_, params)| params.clone())
}

/// "VST3: Pro-Q 3 (FabFilter)" -> "Pro-Q 3".
pub fn short_fx_name(name: &str) -> String {
    let mut name = name.trim();
    if let Some((prefix, rest)) = name.split_once(": ")
        && !prefix.contains(' ')
        && prefix.len() <= 6
    {
        name = rest;
    }
    if name.ends_with(')')
        && let Some(open) = name.rfind(" (")
        && open > 0
    {
        name = &name[..open];
    }
    name.to_string()
}

/// A "Pick…" menu that fills `target` with one of `items`.
pub fn pick_menu(ui: &mut egui::Ui, items: &[String], target: &mut String) {
    ui.add_enabled_ui(!items.is_empty(), |ui| {
        ui.menu_button("Pick…", |ui| {
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                for item in items {
                    if ui.selectable_label(item == target, item).clicked() {
                        *target = item.clone();
                        ui.close();
                    }
                }
            });
        });
    });
}

/// The cells of one encoder row: parameter, label, ring, step, rounding, push value.
pub fn encoder_row(ui: &mut egui::Ui, index: usize, enc: &mut RawEncoder, names: Option<&[String]>) {
    let (mut param, mut label, mut ring, mut step, mut snap, mut snap_fast, mut default) = match enc.clone() {
        RawEncoder::Simple(p) => (p, None, None, None, None, None, None),
        RawEncoder::Detailed { param, label, ring, step, snap, snap_fast, default } => {
            (param, label, ring, step, snap, snap_fast, default)
        }
    };
    ui.horizontal(|ui| param_field(ui, ("enc", index), &mut param, names));

    let mut text = label.clone().unwrap_or_default();
    let hint = match (&param, names) {
        (ParamRef::Index(i), Some(n)) => n.get(*i as usize).cloned().unwrap_or_default(),
        (ParamRef::Name(n), _) => n.clone(),
        _ => String::new(),
    };
    let hint: String = hint.chars().take(7).collect();
    let edit = egui::TextEdit::singleline(&mut text).char_limit(7).hint_text(hint);
    if ui.add_sized([92.0, 20.0], edit).changed() {
        label = if text.is_empty() { None } else { Some(text) };
    }

    egui::ComboBox::from_id_salt(("ring", index)).width(110.0).selected_text(ring_name(ring)).show_ui(ui, |ui| {
        for r in [None, Some(RingModeName::Dot), Some(RingModeName::BoostCut), Some(RingModeName::Spread)] {
            ui.selectable_value(&mut ring, r, ring_name(r));
        }
    });
    if ring == Some(RingModeName::Wrap) {
        ring = None;
    }

    optional_number(ui, ("step", index), &mut step, 0.01, 0.0005, 0.0001..=0.5, "default");
    ui.horizontal(|ui| {
        optional_number(ui, ("snap", index), &mut snap, 0.5, 0.05, 0.0..=10000.0, "auto");
        if snap.is_some_and(|s| s > 0.0) {
            optional_number(
                ui,
                ("snap_fast", index),
                &mut snap_fast,
                snap.unwrap_or(0.5) * 5.0,
                0.1,
                0.0..=10000.0,
                "auto",
            )
            .on_hover_text("Step when turning fast. Unticked: the slow step times the speed-up of its unit.");
        } else {
            snap_fast = None;
        }
    });
    optional_number(ui, ("default", index), &mut default, 0.5, 0.005, 0.0..=1.0, "—");

    *enc = if label.is_none() && ring.is_none() && step.is_none() && snap.is_none() && default.is_none() {
        RawEncoder::Simple(param)
    } else {
        RawEncoder::Detailed { param, label, ring, step, snap, snap_fast, default }
    };
}

fn ring_name(r: Option<RingModeName>) -> &'static str {
    match r {
        None | Some(RingModeName::Wrap) => "Fill (default)",
        Some(RingModeName::Dot) => "Dot",
        Some(RingModeName::BoostCut) => "Boost/cut",
        Some(RingModeName::Spread) => "Spread",
    }
}

fn optional_number(
    ui: &mut egui::Ui,
    id: impl egui::AsIdSalt,
    value: &mut Option<f64>,
    initial: f64,
    speed: f64,
    range: std::ops::RangeInclusive<f64>,
    off_text: &str,
) -> egui::Response {
    ui.push_id(id, |ui| {
        ui.horizontal(|ui| {
            let mut on = value.is_some();
            if ui.checkbox(&mut on, "").changed() {
                *value = on.then_some(initial);
            }
            match value {
                Some(v) => {
                    ui.add(egui::DragValue::new(v).range(range).speed(speed).max_decimals(4));
                }
                None => {
                    ui.label(RichText::new(off_text).weak());
                }
            }
        })
        .response
    })
    .inner
}

/// The kinds of value that have their own step sizes.
#[derive(Copy, Clone)]
pub enum StepKind {
    Db,
    Percent,
    Hz,
    Ms,
    Other,
}

impl StepKind {
    pub const ALL: [StepKind; 5] = [StepKind::Db, StepKind::Percent, StepKind::Hz, StepKind::Ms, StepKind::Other];

    pub fn name(self) -> &'static str {
        match self {
            StepKind::Db => "dB",
            StepKind::Percent => "%",
            StepKind::Hz => "Hz",
            StepKind::Ms => "ms, s",
            StepKind::Other => "Other (ratio, …)",
        }
    }

    pub fn general(self, g: &mut General) -> &mut UnitStep {
        match self {
            StepKind::Db => &mut g.snap_db,
            StepKind::Percent => &mut g.snap_percent,
            StepKind::Hz => &mut g.snap_hz,
            StepKind::Ms => &mut g.snap_ms,
            StepKind::Other => &mut g.snap_other,
        }
    }

    pub fn page(self, p: &mut PageSteps) -> &mut Option<UnitStep> {
        match self {
            StepKind::Db => &mut p.db,
            StepKind::Percent => &mut p.percent,
            StepKind::Hz => &mut p.hz,
            StepKind::Ms => &mut p.ms,
            StepKind::Other => &mut p.other,
        }
    }

    fn relative(self) -> bool {
        matches!(self, StepKind::Hz | StepKind::Ms | StepKind::Other)
    }

    /// What the steps come to, e.g. "at 1 kHz: 10 Hz … 250 Hz".
    pub fn example(self, step: UnitStep) -> String {
        let show = |x: f64| {
            let s = format!("{x:.3}");
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        };
        let (at, value, unit) = match self {
            StepKind::Db => return format!("{} dB … {} dB", show(step.slow), show(step.fast)),
            StepKind::Percent => return format!("{} % … {} %", show(step.slow), show(step.fast)),
            StepKind::Hz => ("1 kHz", 1000.0, " Hz"),
            StepKind::Ms => ("100 ms", 100.0, " ms"),
            StepKind::Other => ("4:1", 4.0, ""),
        };
        let g = |p: f64| show(tidy_floor(value * p / 100.0));
        format!("at {at}: {}{unit} … {}{unit}", g(step.slow), g(step.fast))
    }
}

/// Slow and fast fields for one step size, and what they come to.
pub fn step_fields(ui: &mut egui::Ui, kind: StepKind, step: &mut UnitStep) {
    let (suffix, max) = if kind.relative() {
        (" % of value", 100.0)
    } else {
        (if matches!(kind, StepKind::Db) { " dB" } else { " %" }, 100.0)
    };
    ui.add(egui::DragValue::new(&mut step.slow).range(0.001..=max).speed(0.05).max_decimals(3).suffix(suffix));
    ui.add(egui::DragValue::new(&mut step.fast).range(0.001..=max).speed(0.1).max_decimals(3).suffix(suffix));
    if step.fast < step.slow {
        step.fast = step.slow;
    }
    ui.label(RichText::new(kind.example(*step)).weak());
}

/// Step sizes for one plugin page: each kind follows the General tab unless ticked.
pub fn page_steps(ui: &mut egui::Ui, steps: &mut PageSteps, general: &General) {
    egui::Grid::new("page_steps").num_columns(5).spacing([12.0, 4.0]).show(ui, |ui| {
        for h in ["", "Values in", "Slow", "Fast", ""] {
            ui.label(RichText::new(h).small().strong());
        }
        ui.end_row();
        for kind in StepKind::ALL {
            let mut general = general.clone();
            let default = *kind.general(&mut general);
            let slot = kind.page(steps);
            let mut on = slot.is_some();
            if ui.checkbox(&mut on, "").on_hover_text("Use its own step sizes on this page").changed() {
                *slot = on.then_some(default);
            }
            ui.label(kind.name());
            match slot {
                Some(step) => step_fields(ui, kind, step),
                None => {
                    ui.label(RichText::new("as in General").weak());
                    ui.label("");
                    ui.label(RichText::new(kind.example(default)).weak());
                }
            }
            ui.end_row();
        }
    });
}

pub const STRIP_COLORS: [StripColor; 8] = [
    StripColor::Off,
    StripColor::Red,
    StripColor::Green,
    StripColor::Yellow,
    StripColor::Blue,
    StripColor::Magenta,
    StripColor::Cyan,
    StripColor::White,
];

fn swatch(c: StripColor) -> RichText {
    let (name, color) = match c {
        StripColor::Off => ("Off", Color32::from_gray(60)),
        StripColor::Red => ("Red", Color32::from_rgb(230, 50, 50)),
        StripColor::Green => ("Green", Color32::from_rgb(60, 200, 70)),
        StripColor::Yellow => ("Yellow", Color32::from_rgb(235, 210, 40)),
        StripColor::Blue => ("Blue", Color32::from_rgb(60, 110, 240)),
        StripColor::Magenta => ("Magenta", Color32::from_rgb(220, 60, 220)),
        StripColor::Cyan => ("Cyan", Color32::from_rgb(50, 210, 220)),
        StripColor::White => ("White", Color32::from_gray(235)),
    };
    RichText::new(format!("■ {name}")).color(color)
}

pub fn color_combo(ui: &mut egui::Ui, id: impl egui::AsIdSalt, color: &mut StripColor) {
    egui::ComboBox::from_id_salt(id).selected_text(swatch(*color)).show_ui(ui, |ui| {
        for c in STRIP_COLORS {
            ui.selectable_value(color, c, swatch(c));
        }
    });
}

/// Color picker where "none" means `none_text` decides.
pub fn optional_color_combo(
    ui: &mut egui::Ui,
    id: impl egui::AsIdSalt,
    color: &mut Option<StripColor>,
    none_text: &str,
) {
    let selected = match color {
        Some(c) => swatch(*c),
        None => RichText::new(format!("Use {none_text}")),
    };
    egui::ComboBox::from_id_salt(id).selected_text(selected).show_ui(ui, |ui| {
        ui.selectable_value(color, None, format!("Use {none_text}"));
        for c in STRIP_COLORS {
            ui.selectable_value(color, Some(c), swatch(c));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_matches_all_words() {
        assert!(matches_filter("40364 Options: Toggle metronome", "metro"));
        assert!(matches_filter("40364 Options: Toggle metronome", "toggle METRO"));
        assert!(!matches_filter("40364 Options: Toggle metronome", "metro click"));
        assert!(matches_filter("anything", ""));
    }

    #[test]
    fn short_names() {
        assert_eq!(short_fx_name("VST3: Pro-Q 3 (FabFilter)"), "Pro-Q 3");
        assert_eq!(short_fx_name("VST: ReaComp (Cockos)"), "ReaComp");
        assert_eq!(short_fx_name("JS: Utility/volume"), "Utility/volume");
        assert_eq!(short_fx_name("My Synth"), "My Synth");
    }

    #[test]
    fn params_by_name_only_when_unique() {
        let names: Vec<String> = ["Freq", "Gain", "Freq"].iter().map(|s| s.to_string()).collect();
        assert_eq!(param_ref_for(&names, 1), ParamRef::Name("Gain".into()));
        assert_eq!(param_ref_for(&names, 2), ParamRef::Index(2));
        assert_eq!(param_ref_for(&names, 9), ParamRef::Index(9));
    }
}
