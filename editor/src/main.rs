//! Chaos Control editor: a window for changing `chaos-control.toml` without editing text.
//!
//! Usage: `chaos-control-editor [path/to/chaos-control.toml]`. The REAPER extension starts it
//! with the right path from the "Open editor" button or action. The surface reloads the file
//! about a second after it is saved.

mod doc;
mod layout;
mod widgets;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use chaos_core::config::{
    Action, ColorRule, RawBinding, RawEncoder, RawPluginPage, TimeFormat, default_bindings, default_shift_bindings,
};
use chaos_core::mcu::{Button, StripColor};
use chaos_core::plugin_cache::PluginCache;
use eframe::egui::{self, RichText};

use doc::{ConfigFile, Model};
use widgets::{BindingContext, binding_editor, color_combo, encoder_row, param_names_for, short_fx_name};

fn main() -> eframe::Result {
    let path = std::env::args_os().nth(1).map(PathBuf::from).unwrap_or_else(default_config_path);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Chaos Control editor")
            .with_app_id("chaos-control-editor")
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([760.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native("Chaos Control editor", options, Box::new(|_cc| Ok(Box::new(Editor::new(path)))))
}

/// REAPER's default resource folder, for when the editor is started by hand.
fn default_config_path() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let dir = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default().join("REAPER")
    } else if cfg!(target_os = "macos") {
        home.join("Library/Application Support/REAPER")
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config")).join("REAPER")
    };
    dir.join(chaos_core::CONFIG_FILE)
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum Tab {
    Buttons,
    Plugins,
    Colors,
    General,
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum Layer {
    Normal,
    Shift,
}

struct Editor {
    path: PathBuf,
    file: Option<ConfigFile>,
    model: Option<Model>,
    error: Option<String>,
    status: String,
    warnings: Vec<String>,
    cache: PluginCache,
    fx_names: Vec<String>,
    ports: (Vec<String>, Vec<String>),
    defaults: HashMap<Button, Action>,
    shift_defaults: HashMap<Button, Action>,
    tab: Tab,
    layer: Layer,
    selected: Option<&'static str>,
    page: usize,
    page_button: Option<&'static str>,
    disk_mtime: Option<SystemTime>,
    changed_on_disk: bool,
    next_disk_check: Instant,
}

impl Editor {
    fn new(path: PathBuf) -> Editor {
        let mut editor = Editor {
            path,
            file: None,
            model: None,
            error: None,
            status: String::new(),
            warnings: Vec::new(),
            cache: PluginCache::default(),
            fx_names: Vec::new(),
            ports: chaos_core::midi_io::list_ports(),
            defaults: default_bindings(),
            shift_defaults: default_shift_bindings(),
            tab: Tab::Buttons,
            layer: Layer::Normal,
            selected: None,
            page: 0,
            page_button: None,
            disk_mtime: None,
            changed_on_disk: false,
            next_disk_check: Instant::now(),
        };
        editor.reload();
        editor
    }

    fn reload(&mut self) {
        self.load_cache();
        self.disk_mtime = mtime(&self.path);
        self.changed_on_disk = false;
        match ConfigFile::load(&self.path) {
            Ok(file) => {
                self.model = Some(file.saved.clone());
                self.file = Some(file);
                self.error = None;
                self.status = if self.disk_mtime.is_some() {
                    "Loaded.".into()
                } else {
                    "No config file yet: showing the defaults. Save creates it.".into()
                };
            }
            Err(e) => {
                self.file = None;
                self.model = None;
                self.error = Some(e);
            }
        }
    }

    fn load_cache(&mut self) {
        self.cache = PluginCache::load(&PluginCache::path_for(&self.path));
        let mut names: Vec<String> = self.cache.plugins.keys().map(|n| short_fx_name(n)).collect();
        names.sort_by_key(|n| n.to_lowercase());
        names.dedup();
        self.fx_names = names;
    }

    fn save(&mut self) {
        let (Some(file), Some(model)) = (&mut self.file, &self.model) else { return };
        match file.save(&self.path, model) {
            Ok(warnings) => {
                self.status = "Saved. The X-Touch picks it up within a second.".into();
                self.warnings = warnings;
                self.disk_mtime = mtime(&self.path);
                self.changed_on_disk = false;
            }
            Err(e) => self.status = e,
        }
    }

    fn dirty(&self) -> bool {
        match (&self.file, &self.model) {
            (Some(file), Some(model)) => model.differs(&file.saved),
            _ => false,
        }
    }

    fn check_disk(&mut self) {
        if Instant::now() < self.next_disk_check {
            return;
        }
        self.next_disk_check = Instant::now() + Duration::from_secs(1);
        let now = mtime(&self.path);
        if now != self.disk_mtime {
            if self.dirty() {
                self.changed_on_disk = true;
            } else {
                self.reload();
                self.status = "The file changed on disk and was reloaded.".into();
            }
        }
        // New plugins seen by the surface show up in the pickers without restarting.
        self.load_cache();
    }
}

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

impl eframe::App for Editor {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.check_disk();
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        if ui.ctx().input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
            self.save();
        }
        let dirty = self.dirty();

        egui::Panel::top("top").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.heading("Chaos Control");
                ui.separator();
                ui.label(RichText::new(self.path.display().to_string()).monospace().weak());
            });
            ui.horizontal(|ui| {
                let save = ui.add_enabled(self.model.is_some(), egui::Button::new(if dirty { "Save *" } else { "Save" }));
                if save.on_hover_text("Ctrl+S").clicked() {
                    self.save();
                }
                if ui.add_enabled(dirty, egui::Button::new("Undo all changes")).clicked() {
                    self.model = self.file.as_ref().map(|f| f.saved.clone());
                    self.status = "Changes discarded.".into();
                }
                if ui.button("Reload from disk").clicked() {
                    self.reload();
                }
                ui.separator();
                ui.label(&self.status);
            });
            if self.changed_on_disk {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "The file was changed outside the editor. Saving keeps your version; \"Reload from disk\" takes theirs.",
                );
            }
            for w in &self.warnings {
                ui.colored_label(ui.visuals().warn_fg_color, w);
            }
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Buttons, RichText::new("Buttons").strong());
                ui.selectable_value(&mut self.tab, Tab::Plugins, RichText::new("Plugin pages").strong());
                ui.selectable_value(&mut self.tab, Tab::Colors, RichText::new("Colours").strong());
                ui.selectable_value(&mut self.tab, Tab::General, RichText::new("General").strong());
            });
            ui.add_space(2.0);
        });

        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(error) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
                ui.label("Fix the file in a text editor, then press \"Reload from disk\".");
                return;
            }
            match self.tab {
                Tab::Buttons => self.buttons_tab(ui),
                Tab::Plugins => self.plugins_tab(ui),
                Tab::Colors => self.colors_tab(ui),
                Tab::General => self.general_tab(ui),
            }
        });
    }
}

/// Short description of what a binding does, for the button tiles.
fn describe_raw(b: &RawBinding) -> String {
    if let Some(builtin) = b.builtin {
        return builtin.description().to_string();
    }
    if let Some(c) = &b.command {
        return describe_command(c);
    }
    if let Some(fx) = &b.fx {
        return format!("Open {fx}");
    }
    if let Some(p) = &b.param {
        return format!("Param {}", widgets::param_text(p));
    }
    "?".into()
}

fn describe_action(a: &Action) -> String {
    match a {
        Action::Builtin(b) => b.description().to_string(),
        Action::Command { command, .. } => describe_command(command),
        Action::Fx { name, .. } => format!("Open {name}"),
        Action::Param { param, .. } => format!("Param {}", widgets::param_text(param)),
    }
}

fn describe_command(c: &chaos_core::config::CommandRef) -> String {
    match c {
        chaos_core::config::CommandRef::Id(id) => format!("Action {id}"),
        chaos_core::config::CommandRef::Name(n) if n.is_empty() => "Action (not set)".into(),
        chaos_core::config::CommandRef::Name(n) => format!("Action {n}"),
    }
}

const TILE: [f32; 2] = [122.0, 44.0];

/// One X-Touch button: printed label on top, what it does below.
fn tile(ui: &mut egui::Ui, selected: bool, label: &str, what: &str, custom: bool) -> egui::Response {
    let mut job = egui::text::LayoutJob { halign: egui::Align::Center, ..Default::default() };
    let strong = if custom { ui.visuals().strong_text_color() } else { ui.visuals().text_color() };
    job.append(label, 0.0, egui::TextFormat::simple(egui::FontId::proportional(12.5), strong));
    job.append("\n", 0.0, egui::TextFormat::default());
    let small = if custom { ui.visuals().hyperlink_color } else { ui.visuals().weak_text_color() };
    let short: String =
        if what.chars().count() > 20 { what.chars().take(19).chain(['…']).collect() } else { what.into() };
    job.append(&short, 0.0, egui::TextFormat::simple(egui::FontId::proportional(11.0), small));
    let button = egui::Button::new(job).selected(selected).frame(true).min_size(TILE.into());
    ui.add_sized(TILE, button).on_hover_text(what)
}

/// All bindable buttons in their X-Touch groups, wrapped to the available width.
/// `describe` gives a button's current function and whether it differs from normal.
fn button_board(
    ui: &mut egui::Ui,
    selected: Option<&str>,
    describe: impl Fn(&str) -> (String, bool),
) -> Option<&'static str> {
    let mut clicked = None;
    let spacing = ui.spacing().item_spacing.x;
    let group_width = |cols: usize| cols as f32 * TILE[0] + (cols.saturating_sub(1)) as f32 * spacing + 14.0;
    let available = ui.available_width();
    let mut rows: Vec<Vec<&layout::Group>> = vec![Vec::new()];
    let mut used = 0.0;
    for group in layout::GROUPS {
        let w = group_width(group.buttons.len().min(per_row(group))) + spacing;
        if used + w > available && !rows.last().unwrap().is_empty() {
            rows.push(Vec::new());
            used = 0.0;
        }
        used += w;
        rows.last_mut().unwrap().push(group);
    }
    for row in rows {
        ui.horizontal_top(|ui| {
            for group in row {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(group.title).small().strong());
                        for line in group.buttons.chunks(per_row(group)) {
                            ui.horizontal(|ui| {
                                for (name, label) in line {
                                    let (what, custom) = describe(name);
                                    if tile(ui, selected == Some(*name), label, &what, custom).clicked() {
                                        clicked = Some(*name);
                                    }
                                }
                            });
                        }
                    });
                });
            }
        });
    }
    clicked
}

fn per_row(group: &layout::Group) -> usize {
    match group.buttons.len() {
        n if n > 8 => 6,
        n if n > 4 => 4,
        n => n,
    }
}

impl Editor {
    fn buttons_tab(&mut self, ui: &mut egui::Ui) {
        let Some(model) = &mut self.model else { return };
        ui.horizontal(|ui| {
            ui.label("Layer:");
            ui.selectable_value(&mut self.layer, Layer::Normal, "Normal");
            ui.selectable_value(&mut self.layer, Layer::Shift, "With Shift held");
            ui.separator();
            ui.label(RichText::new("Highlighted text = changed from the default. Shift, Option, Control and Alt are modifiers and can't be rebound.").weak());
        });
        ui.separator();
        let (map, defaults) = match self.layer {
            Layer::Normal => (&mut model.buttons, &self.defaults),
            Layer::Shift => (&mut model.shift_buttons, &self.shift_defaults),
        };

        egui::Panel::right("button_editor").default_size(340.0).show(ui, |ui| {
            let Some(name) = self.selected else {
                ui.label("Click a button to change what it does.");
                return;
            };
            let button = Button::from_name(name).expect("layout names are valid");
            ui.heading(layout::label(name));
            ui.label(RichText::new(format!("config name: {name}")).weak().monospace());
            ui.add_space(6.0);
            let mut binding = map.get(name).cloned();
            let ctx = BindingContext { fx_names: &self.fx_names, params: None };
            binding_editor(ui, name, &mut binding, defaults.get(&button).map(describe_action), &ctx);
            match binding {
                Some(b) => {
                    map.insert(name.to_string(), b);
                }
                None => {
                    map.remove(name);
                }
            }
        });

        egui::ScrollArea::vertical().show(ui, |ui| {
            let describe = |name: &str| match map.get(name) {
                Some(b) => (describe_raw(b), true),
                None => match Button::from_name(name).and_then(|b| defaults.get(&b)) {
                    Some(a) => (describe_action(a), false),
                    None => ("—".to_string(), false),
                },
            };
            if let Some(name) = button_board(ui, self.selected, describe) {
                self.selected = Some(name);
            }
        });
    }

    fn plugins_tab(&mut self, ui: &mut egui::Ui) {
        let Some(model) = &mut self.model else { return };
        egui::Panel::left("page_list").default_size(220.0).show(ui, |ui| {
            ui.label(RichText::new("Pages").strong());
            ui.label(
                RichText::new("A page is used for every plugin whose name contains the page name.").weak().small(),
            );
            ui.add_space(4.0);
            for (i, page) in model.plugins.iter().enumerate() {
                let name = if page.name.is_empty() { "(no name)" } else { &page.name };
                if ui.selectable_label(self.page == i, name).clicked() {
                    self.page = i;
                }
            }
            ui.add_space(6.0);
            ui.menu_button("+ Add page", |ui| {
                ui.label(RichText::new("Plugins Chaos Control has seen:").weak());
                egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                    for fx in &self.fx_names {
                        if ui.button(fx).clicked() {
                            model.plugins.push(new_page(fx));
                            self.page = model.plugins.len() - 1;
                            ui.close();
                        }
                    }
                });
                if self.fx_names.is_empty() {
                    ui.label("None yet. Open a plugin on the X-Touch (Plug-In button) and it appears here.");
                }
                ui.separator();
                if ui.button("Empty page").clicked() {
                    model.plugins.push(new_page(""));
                    self.page = model.plugins.len() - 1;
                    ui.close();
                }
            });
        });

        egui::CentralPanel::default().show(ui, |ui| {
            if model.plugins.is_empty() {
                ui.label("No plugin pages yet. Plugins without a page show all their parameters in order.");
                return;
            }
            self.page = self.page.min(model.plugins.len() - 1);
            let index = self.page;
            let mut remove = false;
            if let Some(name) = self.page_button {
                let page = &mut model.plugins[index];
                let params = param_names_for(&self.cache, &page.name);
                egui::Panel::right("page_button_editor").default_size(300.0).show(ui, |ui| {
                    ui.heading(layout::label(name));
                    ui.label(RichText::new("while this page is shown").weak());
                    ui.add_space(6.0);
                    let mut binding = page.buttons.get(name).cloned();
                    let ctx = BindingContext { fx_names: &self.fx_names, params: Some(params.as_deref()) };
                    binding_editor(ui, &format!("page_{name}"), &mut binding, None, &ctx);
                    match binding {
                        Some(b) => {
                            page.buttons.insert(name.to_string(), b);
                        }
                        None => {
                            page.buttons.remove(name);
                        }
                    }
                    ui.add_space(8.0);
                    if ui.button("Close").clicked() {
                        self.page_button = None;
                    }
                });
            }
            egui::ScrollArea::both().show(ui, |ui| {
                let page = &mut model.plugins[index];
                let params = param_names_for(&self.cache, &page.name);
                ui.horizontal(|ui| {
                    ui.label("Plugin name contains:");
                    ui.add(egui::TextEdit::singleline(&mut page.name).desired_width(200.0));
                    ui.menu_button("Pick…", |ui| {
                        for fx in &self.fx_names {
                            if ui.button(fx).clicked() {
                                page.name = fx.clone();
                                ui.close();
                            }
                        }
                    });
                    ui.separator();
                    ui.label("Strip colour:");
                    let mut color = page.color;
                    widgets::optional_color_combo(ui, "page_color", &mut color, "plugin mode colour");
                    page.color = color;
                    ui.separator();
                    if ui.button("Delete page").clicked() {
                        remove = true;
                    }
                });
                match &params {
                    Some(p) => ui.label(RichText::new(format!("{} parameters known for this plugin.", p.len())).weak()),
                    None => ui.label(
                        RichText::new(
                            "No parameter names known yet: open this plugin on the X-Touch once and they appear here.",
                        )
                        .weak(),
                    ),
                };
                ui.add_space(8.0);

                ui.label(RichText::new("Encoders").strong());
                ui.label(
                    RichText::new("In order: the first 8 are shown first, Channel Left/Right page through the rest.")
                        .weak()
                        .small(),
                );
                let mut action = None;
                egui::Grid::new("encoders").striped(true).num_columns(8).show(ui, |ui| {
                    for h in ["#", "Parameter", "Label", "Ring", "Step", "Push sets", "", ""] {
                        ui.label(RichText::new(h).small().strong());
                    }
                    ui.end_row();
                    let count = page.encoders.len();
                    for (i, enc) in page.encoders.iter_mut().enumerate() {
                        ui.label(format!("{}", i + 1));
                        encoder_row(ui, i, enc, params.as_deref());
                        ui.horizontal(|ui| {
                            if ui.add_enabled(i > 0, egui::Button::new("↑").small()).clicked() {
                                action = Some((i, -1));
                            }
                            if ui.add_enabled(i + 1 < count, egui::Button::new("↓").small()).clicked() {
                                action = Some((i, 1));
                            }
                            if ui.button("✕").on_hover_text("Remove").clicked() {
                                action = Some((i, 0));
                            }
                        });
                        ui.end_row();
                    }
                });
                match action {
                    Some((i, 0)) => {
                        page.encoders.remove(i);
                    }
                    Some((i, d)) => page.encoders.swap(i, (i as isize + d) as usize),
                    None => {}
                }
                if ui.button("+ Add encoder").clicked() {
                    let next = page.encoders.len() as u32;
                    let param = match params.as_deref() {
                        Some(names) => widgets::param_ref_for(names, next as usize),
                        None => chaos_core::config::ParamRef::Index(next),
                    };
                    page.encoders.push(RawEncoder::Simple(param));
                }

                ui.add_space(12.0);
                ui.label(RichText::new("Page buttons").strong());
                ui.label(
                    RichText::new("While this page is shown these override the normal buttons. They can also switch plugin parameters.")
                        .weak()
                        .small(),
                );
                ui.add_space(4.0);
                let describe = |name: &str| match page.buttons.get(name) {
                    Some(b) => (describe_raw(b), true),
                    None => ("normal".to_string(), false),
                };
                if let Some(name) = button_board(ui, self.page_button, describe) {
                    self.page_button = Some(name);
                }
            });
            if remove {
                model.plugins.remove(index);
                self.page = index.saturating_sub(1);
            }
        });
    }

    fn colors_tab(&mut self, ui: &mut egui::Ui) {
        let Some(model) = &mut self.model else { return };
        let colors = &mut model.colors;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.label(
                RichText::new("Track colours are matched to the nearest of the eight scribble strip colours.").weak(),
            );
            ui.add_space(6.0);
            egui::Grid::new("colors").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                ui.label("Tracks without a colour");
                color_combo(ui, "uncolored", &mut colors.uncolored);
                ui.end_row();
                ui.label("While editing a plugin");
                color_combo(ui, "plugin_mode", &mut colors.plugin_mode);
                ui.end_row();
                ui.label("In send mode");
                widgets::optional_color_combo(ui, "send_mode", &mut colors.send_mode, "track colours");
                ui.end_row();
            });

            ui.add_space(12.0);
            ui.label(RichText::new("Name rules").strong());
            ui.label(RichText::new("A track whose name contains the text gets the colour. First match wins.").weak());
            let mut remove = None;
            egui::Grid::new("rules").num_columns(3).show(ui, |ui| {
                for (i, rule) in colors.rule.iter_mut().enumerate() {
                    ui.add(egui::TextEdit::singleline(&mut rule.name).hint_text("part of a track name"));
                    color_combo(ui, ("rule", i), &mut rule.color);
                    if ui.button("✕").clicked() {
                        remove = Some(i);
                    }
                    ui.end_row();
                }
            });
            if let Some(i) = remove {
                colors.rule.remove(i);
            }
            if ui.button("+ Add rule").clicked() {
                colors.rule.push(ColorRule { name: String::new(), color: StripColor::Red });
            }

            ui.add_space(12.0);
            ui.collapsing("Fine-tune colour matching", |ui| {
                let m = &mut colors.matching;
                egui::Grid::new("matching").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                    ui.label("Greyer than this counts as grey");
                    ui.add(egui::Slider::new(&mut m.min_saturation, 0.0..=1.0));
                    ui.end_row();
                    ui.label("Grey tracks");
                    color_combo(ui, "grey", &mut m.grey);
                    ui.end_row();
                    ui.label("Darker than this counts as dark");
                    ui.add(egui::Slider::new(&mut m.min_brightness, 0.0..=1.0));
                    ui.end_row();
                    ui.label("Dark tracks");
                    color_combo(ui, "dark", &mut m.dark);
                    ui.end_row();
                    for (label, v) in [
                        ("Yellow starts at hue", &mut m.hue_yellow),
                        ("Green starts at hue", &mut m.hue_green),
                        ("Cyan starts at hue", &mut m.hue_cyan),
                        ("Blue starts at hue", &mut m.hue_blue),
                        ("Magenta starts at hue", &mut m.hue_magenta),
                        ("Red starts at hue", &mut m.hue_red),
                    ] {
                        ui.label(label);
                        ui.add(egui::Slider::new(v, 0.0..=360.0).suffix("°"));
                        ui.end_row();
                    }
                });
            });
        });
    }

    fn general_tab(&mut self, ui: &mut egui::Ui) {
        let Some(model) = &mut self.model else { return };
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.label(RichText::new("MIDI ports").strong());
            ui.label(
                RichText::new(
                    "Used when the REAPER settings dialog says \"(from chaos-control.toml)\". Part of the name is enough.",
                )
                .weak(),
            );
            egui::Grid::new("midi").num_columns(3).spacing([16.0, 6.0]).show(ui, |ui| {
                ui.label("Input");
                ui.add(egui::TextEdit::singleline(&mut model.midi.input).desired_width(280.0));
                widgets::pick_menu(ui, &self.ports.0, &mut model.midi.input);
                ui.end_row();
                ui.label("Output");
                ui.add(egui::TextEdit::singleline(&mut model.midi.output).desired_width(280.0));
                widgets::pick_menu(ui, &self.ports.1, &mut model.midi.output);
                ui.end_row();
            });
            if ui.button("Refresh port list").clicked() {
                self.ports = chaos_core::midi_io::list_ports();
            }

            ui.add_space(12.0);
            ui.label(RichText::new("Behaviour").strong());
            let g = &mut model.general;
            egui::Grid::new("general").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                ui.label("Bank Left/Right moves by");
                ui.add(egui::DragValue::new(&mut g.bank_size).range(1..=64).suffix(" tracks"));
                ui.end_row();
                ui.label("Pan per encoder tick");
                ui.add(egui::DragValue::new(&mut g.pan_step).range(0.001..=0.5).speed(0.001).max_decimals(4));
                ui.end_row();
                ui.label("Plugin parameter per tick");
                ui.add(egui::DragValue::new(&mut g.param_step).range(0.0005..=0.5).speed(0.001).max_decimals(4));
                ui.end_row();
                ui.label("Send level per tick");
                ui.add(egui::DragValue::new(&mut g.send_step_db).range(0.05..=6.0).speed(0.05).suffix(" dB"));
                ui.end_row();
                ui.label("Shift makes encoder steps");
                ui.add(egui::DragValue::new(&mut g.fine_divisor).range(1.0..=64.0).speed(0.25).prefix("÷ "));
                ui.end_row();
                ui.label("Jog wheel step");
                ui.add(egui::DragValue::new(&mut g.jog_step_qn).range(0.001..=16.0).speed(0.01).suffix(" quarter notes"));
                ui.end_row();
                ui.label("Jog wheel step with Scrub on");
                ui.add(
                    egui::DragValue::new(&mut g.jog_scrub_step_qn)
                        .range(0.001..=16.0)
                        .speed(0.005)
                        .suffix(" quarter notes"),
                );
                ui.end_row();
                ui.label("Level meters");
                ui.checkbox(&mut g.meters, "");
                ui.end_row();
                ui.label("Time display starts in");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut g.timecode, TimeFormat::Beats, "Beats");
                    ui.selectable_value(&mut g.timecode, TimeFormat::Time, "Time");
                });
                ui.end_row();
                ui.label("Skip tracks hidden in the mixer");
                ui.checkbox(&mut g.follow_mixer_visibility, "");
                ui.end_row();
            });

            ui.add_space(12.0);
            ui.label(RichText::new("Smoother automation").strong());
            ui.label(
                "How often REAPER updates the X-Touch (and how finely fader moves are recorded) is set in REAPER: \
                 Preferences > Control/OSC/Web > \"Control surface display update frequency\". 30–60 Hz works well.",
            );
        });
    }
}

fn new_page(name: &str) -> RawPluginPage {
    RawPluginPage { name: name.to_string(), encoders: Vec::new(), buttons: Default::default(), color: None }
}
