//! Reusable pieces of the editor UI.

use chaos_core::config::{Builtin, CommandRef, ParamMode, ParamRef, RawBinding, RawEncoder, RingModeName};
use chaos_core::mcu::StripColor;
use chaos_core::plugin_cache::PluginCache;
use eframe::egui::{self, Color32, RichText};

pub struct BindingContext<'a> {
    /// Plugins the surface has seen (short names).
    pub fx_names: &'a [String],
    /// `Some` on a plugin page, where buttons can also bind parameters; holds the parameter
    /// names of the page's plugin when they are known.
    pub params: Option<Option<&'a [String]>>,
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
        (_, true) => "Normal function".to_string(),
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
            ui.label("Command ID or name:");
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
            ui.label(
                RichText::new(
                    "In REAPER: Actions > Show action list, right-click the action > Copy selected action command ID, \
                     then paste here.",
                )
                .weak()
                .small(),
            );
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
    if let (ParamRef::Index(i), Some(names)) = (&*param, names)
        && let Some(name) = names.get(*i as usize)
    {
        response.on_hover_text(name);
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
                egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    for (i, name) in names.iter().enumerate() {
                        if ui.button(format!("{i}: {name}")).clicked() {
                            *param = param_ref_for(names, i);
                            ui.close();
                        }
                    }
                });
            });
        });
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

/// The cells of one encoder row: parameter, label, ring, step, push value.
pub fn encoder_row(ui: &mut egui::Ui, index: usize, enc: &mut RawEncoder, names: Option<&[String]>) {
    let (mut param, mut label, mut ring, mut step, mut default) = match enc.clone() {
        RawEncoder::Simple(p) => (p, None, None, None, None),
        RawEncoder::Detailed { param, label, ring, step, default } => (param, label, ring, step, default),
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
    optional_number(ui, ("default", index), &mut default, 0.5, 0.005, 0.0..=1.0, "—");

    *enc = if label.is_none() && ring.is_none() && step.is_none() && default.is_none() {
        RawEncoder::Simple(param)
    } else {
        RawEncoder::Detailed { param, label, ring, step, default }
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
) {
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
        });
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

/// Colour picker where "none" means `none_text` decides.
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
