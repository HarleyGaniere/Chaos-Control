//! Chaos Control editor: a window for changing `chaos-control.toml` without editing text.
//!
//! Usage: `chaos-control-editor [path/to/chaos-control.toml]`. The REAPER extension starts it
//! with the right path from the "Open editor" button or action. The surface reloads the file
//! about a second after it is saved.

mod actions;
mod doc;
mod layout;
mod preset_history;
mod presets;
mod settings;
mod theme;
mod widgets;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

use chaos_core::config::{
    Action, ColorRule, RawBinding, RawEncoder, RawPluginPage, TimeFormat, default_bindings, default_shift_bindings,
};
use chaos_core::mcu::{Button, StripColor};
use chaos_core::plugin_cache::PluginCache;
use eframe::egui::{self, RichText};

use actions::Actions;
use doc::{ConfigFile, Model};
use presets::PresetFile;
use settings::Settings;
use theme::{Appearance, Palette, SystemTheme};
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
    eframe::run_native("Chaos Control editor", options, Box::new(|cc| Ok(Box::new(Editor::new(path, &cc.egui_ctx)))))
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
    Settings,
}

enum PresetCmd {
    Create,
    Load(PathBuf),
    LoadAll(String),
    Save,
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
    page_layer: Layer,
    /// Bundled presets updated in this session, by page name.
    /// The bundled preset pages, to offer their latest version.
    bundled_pages: Vec<RawPluginPage>,
    disk_mtime: Option<SystemTime>,
    changed_on_disk: bool,
    next_disk_check: Instant,
    settings: Settings,
    settings_path: PathBuf,
    system_theme: SystemTheme,
    palette: Option<Palette>,
    actions: Actions,
    presets: Vec<PresetFile>,
    /// When the model first differed from the file, for autosave.
    dirty_since: Option<Instant>,
    confirm_reload: bool,
    folder_pick: Option<mpsc::Receiver<Option<PathBuf>>>,
}

impl Editor {
    fn new(path: PathBuf, ctx: &egui::Context) -> Editor {
        theme::install_fonts(ctx);
        let settings_path = Settings::path_for(&path);
        let mut editor = Editor {
            settings: Settings::load(&settings_path),
            settings_path,
            system_theme: SystemTheme::watch(ctx.clone()),
            palette: None,
            actions: Actions::load(&path),
            presets: Vec::new(),
            dirty_since: None,
            confirm_reload: false,
            folder_pick: None,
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
            page_layer: Layer::Normal,
            bundled_pages: presets::bundled_pages(),
            disk_mtime: None,
            changed_on_disk: false,
            next_disk_check: Instant::now(),
        };
        editor.reload();
        editor.sync_presets(false);
        editor
    }

    fn presets_dir(&self) -> PathBuf {
        self.settings.presets_dir(&self.path)
    }

    fn refresh_presets(&mut self) {
        self.presets = presets::list(&self.presets_dir());
    }

    /// Bring the bundled presets in the folder up to date and say what changed.
    fn sync_presets(&mut self, created: bool) {
        let dir = self.presets_dir();
        let result = if created { presets::create(&dir) } else { presets::sync(&dir) };
        match result {
            Ok(report) => {
                if let Some(summary) = report.summary() {
                    self.status = summary;
                } else if created {
                    self.status = "The presets are up to date.".into();
                }
            }
            Err(e) => self.status = e,
        }
        self.refresh_presets();
    }

    fn save_settings(&mut self) {
        if let Err(e) = self.settings.save(&self.settings_path) {
            self.status = e;
        }
    }

    /// Add the pages from a preset file, replacing pages with the same name.
    fn load_preset(&mut self, path: &Path) {
        let Some(model) = &mut self.model else { return };
        match presets::load(path) {
            Ok(pages) => {
                let mut names = Vec::new();
                for page in pages {
                    names.push(page.name.clone());
                    let same = model.plugins.iter().position(|p| p.name.trim().eq_ignore_ascii_case(page.name.trim()));
                    match same {
                        Some(i) => {
                            model.plugins[i] = page;
                            self.page = i;
                        }
                        None => {
                            model.plugins.push(page);
                            self.page = model.plugins.len() - 1;
                        }
                    }
                }
                self.status = format!("Loaded preset: {}.", names.join(", "));
            }
            Err(e) => self.status = e,
        }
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
                self.status = if self.settings.autosave {
                    "All changes saved. The X-Touch picks them up within a second.".into()
                } else {
                    "Saved. The X-Touch picks it up within a second.".into()
                };
                self.dirty_since = None;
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
        if self.tab == Tab::Plugins {
            self.refresh_presets();
        }
    }
}

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

impl eframe::App for Editor {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        theme::apply(ui.ctx(), self.settings.appearance, &self.system_theme, &mut self.palette);
        self.check_disk();
        ui.ctx().request_repaint_after(Duration::from_millis(500));
        if ui.ctx().input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
            self.save();
        }
        if let Some(rx) = &self.folder_pick
            && let Ok(picked) = rx.try_recv()
        {
            self.folder_pick = None;
            if let Some(dir) = picked {
                self.settings.presets_folder = dir.display().to_string();
                self.save_settings();
                self.refresh_presets();
            }
        }
        let dirty = self.dirty();
        // Autosave shortly after the last change, so typing doesn't write on every key.
        match (dirty, self.dirty_since) {
            (false, _) => self.dirty_since = None,
            (true, None) => self.dirty_since = Some(Instant::now()),
            (true, Some(since)) => {
                let busy = ui.ctx().input(|i| i.pointer.any_down());
                if self.settings.autosave && !busy && since.elapsed() > Duration::from_millis(700) {
                    self.save();
                }
            }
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
                if !self.settings.autosave {
                    let save =
                        ui.add_enabled(self.model.is_some(), egui::Button::new(if dirty { "Save *" } else { "Save" }));
                    if save.on_hover_text("Ctrl+S").clicked() {
                        self.save();
                    }
                    if ui.add_enabled(dirty, egui::Button::new("Undo all changes")).clicked() {
                        self.model = self.file.as_ref().map(|f| f.saved.clone());
                        self.status = "Changes discarded.".into();
                    }
                }
                if self.confirm_reload {
                    ui.colored_label(ui.visuals().warn_fg_color, "Discard your unsaved changes?");
                    if ui.button("Discard and reload").clicked() {
                        self.confirm_reload = false;
                        self.reload();
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm_reload = false;
                    }
                } else if ui.button("Reload from disk").clicked() {
                    if dirty {
                        self.confirm_reload = true;
                    } else {
                        self.reload();
                    }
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
                ui.selectable_value(&mut self.tab, Tab::Colors, RichText::new("Colors").strong());
                ui.selectable_value(&mut self.tab, Tab::General, RichText::new("General").strong());
                ui.selectable_value(&mut self.tab, Tab::Settings, RichText::new("Settings").strong());
            });
            ui.add_space(2.0);
        });

        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(error) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
                ui.label("Fix the file in a text editor, then press \"Reload from disk\".");
                if self.tab == Tab::Settings {
                    self.settings_tab(ui);
                }
                return;
            }
            match self.tab {
                Tab::Buttons => self.buttons_tab(ui),
                Tab::Plugins => self.plugins_tab(ui),
                Tab::Colors => self.colors_tab(ui),
                Tab::General => self.general_tab(ui),
                Tab::Settings => self.settings_tab(ui),
            }
        });
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        // Don't lose the last edit when the window is closed right after it.
        if self.settings.autosave && self.dirty() {
            self.save();
        }
    }
}

/// Short description of what a binding does, for the button tiles.
fn describe_raw(b: &RawBinding, actions: &Actions) -> String {
    if let Some(builtin) = b.builtin {
        return tile_text(builtin);
    }
    if let Some(c) = &b.command {
        return actions.describe(c);
    }
    if let Some(fx) = &b.fx {
        return format!("Open {fx}");
    }
    if let Some(p) = &b.param {
        return describe_param(p, b.mode.unwrap_or_default(), b.value.unwrap_or(1.0));
    }
    "?".into()
}

fn describe_param(param: &chaos_core::config::ParamRef, mode: chaos_core::config::ParamMode, value: f64) -> String {
    use chaos_core::config::ParamMode;
    let name = widgets::param_text(param);
    match mode {
        ParamMode::Toggle => format!("Toggle {name}"),
        ParamMode::Momentary => format!("Hold: {name}"),
        ParamMode::Set => format!("Set {name} to {value}"),
    }
}

/// A built-in's description without the explanation in parentheses, to fit a tile.
fn tile_text(b: chaos_core::config::Builtin) -> String {
    let d = b.description();
    d.split(" (").next().unwrap_or(d).to_string()
}

fn describe_action(a: &Action, actions: &Actions) -> String {
    match a {
        Action::Builtin(b) => tile_text(*b),
        Action::Command { command, .. } => actions.describe(command),
        Action::Fx { name, .. } => format!("Open {name}"),
        Action::Param { param, mode, value } => describe_param(param, *mode, *value),
    }
}

const TILE: [f32; 2] = [136.0, 56.0];

/// One X-Touch button: printed label on top, what it does below (up to two lines).
fn tile(ui: &mut egui::Ui, selected: bool, label: &str, what: &str, custom: bool) -> egui::Response {
    let body = ui.style().text_styles.get(&egui::TextStyle::Body).map_or(13.0, |f| f.size);
    let mut job = egui::text::LayoutJob { halign: egui::Align::Center, ..Default::default() };
    job.wrap = egui::text::TextWrapping {
        max_width: TILE[0] - 12.0,
        max_rows: 3,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    let on_highlight = ui.visuals().selection.stroke.color;
    let strong = match (selected, custom) {
        (true, _) => on_highlight,
        (false, true) => ui.visuals().strong_text_color(),
        (false, false) => ui.visuals().text_color(),
    };
    job.append(label, 0.0, egui::TextFormat::simple(egui::FontId::proportional(body * 0.95), strong));
    job.append("\n", 0.0, egui::TextFormat::simple(egui::FontId::proportional(body * 0.95), strong));
    let small = match (selected, custom) {
        (true, _) => on_highlight,
        (false, true) => ui.visuals().hyperlink_color,
        (false, false) => ui.visuals().weak_text_color(),
    };
    job.append(what, 0.0, egui::TextFormat::simple(egui::FontId::proportional(body * 0.8), small));
    let button =
        egui::Button::new(job).wrap_mode(egui::TextWrapMode::Wrap).selected(selected).frame(true).min_size(TILE.into());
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
            let ctx = BindingContext { fx_names: &self.fx_names, params: None, actions: &self.actions };
            binding_editor(
                ui,
                name,
                &mut binding,
                defaults.get(&button).map(|a| describe_action(a, &self.actions)),
                &ctx,
            );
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
                Some(b) => (describe_raw(b, &self.actions), true),
                None => match Button::from_name(name).and_then(|b| defaults.get(&b)) {
                    Some(a) => (describe_action(a, &self.actions), false),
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
        let mut preset_cmd = None;
        let presets_dir = self.settings.presets_dir(&self.path);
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

            ui.add_space(14.0);
            ui.separator();
            ui.label(RichText::new("Presets").strong());
            if !presets_dir.is_dir() {
                ui.label(RichText::new("The presets folder doesn't exist yet.").weak().small());
                let create = ui.button("Create presets folder");
                if create.on_hover_text(presets_dir.display().to_string()).clicked() {
                    preset_cmd = Some(PresetCmd::Create);
                }
            } else {
                ui.menu_button("Load preset…", |ui| {
                    if self.presets.is_empty() {
                        ui.label("No presets in the folder yet.");
                    }
                    let user = presets::USER_FOLDER;
                    if self.presets.iter().any(|p| p.folder == user) {
                        ui.label(RichText::new(user).strong());
                        for p in self.presets.iter().filter(|p| p.folder == user) {
                            if ui.button(&p.name).clicked() {
                                preset_cmd = Some(PresetCmd::Load(p.path.clone()));
                                ui.close();
                            }
                        }
                        ui.separator();
                    }
                    for p in self.presets.iter().filter(|p| p.folder.is_empty()) {
                        if ui.button(&p.name).clicked() {
                            preset_cmd = Some(PresetCmd::Load(p.path.clone()));
                            ui.close();
                        }
                    }
                    let mut folders: Vec<&str> = self
                        .presets
                        .iter()
                        .map(|p| p.folder.as_str())
                        .filter(|f| !f.is_empty() && *f != user)
                        .collect();
                    folders.dedup();
                    for folder in folders {
                        ui.menu_button(folder, |ui| {
                            for p in self.presets.iter().filter(|p| p.folder == folder) {
                                let mine = presets::user_has(&self.presets, &p.name);
                                let text = if mine { format!("{} (bundled)", p.name) } else { p.name.clone() };
                                let button = ui.button(text);
                                let button = if mine {
                                    button.on_hover_text(format!(
                                        "You have your own {} in {user}. \"Load all\" uses yours.",
                                        p.name
                                    ))
                                } else {
                                    button
                                };
                                if button.clicked() {
                                    preset_cmd = Some(PresetCmd::Load(p.path.clone()));
                                    ui.close();
                                }
                            }
                            ui.separator();
                            if ui.button(format!("Load all {folder} presets")).clicked() {
                                preset_cmd = Some(PresetCmd::LoadAll(folder.to_string()));
                                ui.close();
                            }
                        });
                    }
                });
                let can_save = !model.plugins.is_empty();
                let save = ui.add_enabled(can_save, egui::Button::new("Save page as preset"));
                let tip = format!(
                    "Saves the selected page into \"{}\" in the presets folder. Your presets take priority \
                     over bundled ones and are never replaced by updates.",
                    presets::USER_FOLDER
                );
                if save.on_hover_text(tip).clicked() {
                    preset_cmd = Some(PresetCmd::Save);
                }
                if ui.button("Open presets folder").clicked() {
                    presets::open_folder(&presets_dir);
                }
            }
            ui.label(RichText::new(presets_dir.display().to_string()).weak().small());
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
                let shift = self.page_layer == Layer::Shift;
                egui::Panel::right("page_button_editor").default_size(300.0).show(ui, |ui| {
                    let map = if shift { &mut page.shift_buttons } else { &mut page.buttons };
                    ui.heading(if shift { format!("Shift + {}", layout::label(name)) } else { layout::label(name).into() });
                    ui.label(RichText::new("while this page is shown").weak());
                    ui.add_space(6.0);
                    let mut binding = map.get(name).cloned();
                    let ctx = BindingContext { fx_names: &self.fx_names, params: Some(params.as_deref()), actions: &self.actions };
                    let id = format!("page_{name}_{shift}");
                    let fallback = shift.then(|| "use the Shift function from the Buttons tab".to_string());
                    binding_editor(ui, &id, &mut binding, fallback, &ctx);
                    match binding {
                        Some(b) => {
                            map.insert(name.to_string(), b);
                        }
                        None => {
                            map.remove(name);
                        }
                    }
                    ui.add_space(8.0);
                    if ui.button("Close").clicked() {
                        self.page_button = None;
                    }
                });
            }
            let general = model.general.clone();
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
                    ui.label("Strip color:");
                    let mut color = page.color;
                    widgets::optional_color_combo(ui, "page_color", &mut color, "plugin mode color");
                    page.color = color;
                    ui.separator();
                    if ui.button("Delete page").clicked() {
                        remove = true;
                    }
                });
                // Only pages that are an unchanged older bundled preset get the update offer:
                // customized pages, and plugins with a preset in My presets, are left alone.
                let bundled = self.bundled_pages.iter().find(|b| b.name.trim().eq_ignore_ascii_case(page.name.trim()));
                if let Some(bundled) = bundled
                    && doc::page_value(bundled) != doc::page_value(page)
                    && !presets::user_has(&self.presets, &page.name)
                    && presets::is_bundled_version(page)
                {
                    ui.horizontal(|ui| {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            "A newer version of the bundled preset for this plugin is available.",
                        );
                        let button = ui.button("Use latest preset").on_hover_text(
                            "Replaces this page with the latest bundled preset. You haven't changed this page, \
                             so nothing of yours is lost.",
                        );
                        if button.clicked() {
                            *page = bundled.clone();
                        }
                    });
                }
                let missing = params.as_deref().map_or(0, |names| {
                    let encoders = page.encoders.iter().map(widgets::encoder_param);
                    let buttons = page.buttons.values().chain(page.shift_buttons.values()).filter_map(|b| b.param.as_ref());
                    encoders.chain(buttons).filter(|p| !widgets::resolves(names, p)).count()
                });
                if missing > 0 {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        format!(
                            "⚠ {missing} parameter(s) on this page weren't found in this plugin. Pick the right ones from the lists."
                        ),
                    );
                }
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
                egui::CollapsingHeader::new("Step sizes for this plugin")
                    .default_open(!page.steps.is_empty())
                    .show(ui, |ui| widgets::page_steps(ui, &mut page.steps, &general));
                ui.add_space(8.0);

                ui.label(RichText::new("Encoders").strong());
                ui.label(
                    RichText::new("In order: the first 8 are shown first, Channel Left/Right page through the rest.")
                        .weak()
                        .small(),
                );
                let mut action = None;
                egui::Grid::new("encoders").striped(true).num_columns(8).show(ui, |ui| {
                    for (h, tip) in [
                        ("#", ""),
                        ("Parameter", ""),
                        ("Label", ""),
                        ("Ring", ""),
                        ("Step", "For parameters that show no number: how far one tick moves the knob (0..1 of its range)."),
                        (
                            "Tidy step · fast",
                            "Step in the plugin's own units, e.g. 0.1 for 0.1 dB or 50 for 50 Hz, and optionally a \
                             bigger one for turning fast. Auto uses this page's or the General tab's step sizes. \
                             0 turns tidy steps off for this encoder.",
                        ),
                        ("Push sets", ""),
                        ("", ""),
                    ] {
                        let label = ui.label(RichText::new(h).small().strong());
                        if !tip.is_empty() {
                            label.on_hover_text(tip);
                        }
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
                ui.horizontal(|ui| {
                    ui.label("Layer:");
                    ui.selectable_value(&mut self.page_layer, Layer::Normal, "Normal");
                    ui.selectable_value(&mut self.page_layer, Layer::Shift, "With Shift held");
                });
                if self.page_layer == Layer::Shift {
                    ui.label(
                        RichText::new(
                            "Buttons without a Shift function here do their Shift function from the Buttons tab, \
                             or else their function on this page.",
                        )
                        .weak()
                        .small(),
                    );
                }
                ui.add_space(4.0);
                let (map, unset) = match self.page_layer {
                    Layer::Normal => (&page.buttons, "normal"),
                    Layer::Shift => (&page.shift_buttons, "—"),
                };
                let describe = |name: &str| match map.get(name) {
                    Some(b) => (describe_raw(b, &self.actions), true),
                    None => (unset.to_string(), false),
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

        match preset_cmd {
            Some(PresetCmd::Create) => self.sync_presets(true),
            Some(PresetCmd::Load(path)) => self.load_preset(&path),
            Some(PresetCmd::LoadAll(folder)) => {
                // Your own version of a preset wins over the bundled one.
                let mut own = 0;
                let paths: Vec<PathBuf> = self
                    .presets
                    .iter()
                    .filter(|p| p.folder == folder)
                    .map(|p| {
                        let user = self
                            .presets
                            .iter()
                            .find(|u| u.folder == presets::USER_FOLDER && u.name.eq_ignore_ascii_case(&p.name));
                        own += usize::from(user.is_some());
                        user.unwrap_or(p).path.clone()
                    })
                    .collect();
                for path in &paths {
                    self.load_preset(path);
                }
                self.status = if own > 0 {
                    format!(
                        "Loaded {} {folder} presets ({own} of them your own from {}).",
                        paths.len(),
                        presets::USER_FOLDER
                    )
                } else {
                    format!("Loaded {} {folder} presets.", paths.len())
                };
            }
            Some(PresetCmd::Save) => {
                let page = self.model.as_ref().and_then(|m| m.plugins.get(self.page)).cloned();
                if let Some(page) = page {
                    match presets::save(&presets_dir, &page) {
                        Ok(path) => self.status = format!("Saved preset {}.", path.display()),
                        Err(e) => self.status = e,
                    }
                }
                self.refresh_presets();
            }
            None => {}
        }
    }

    fn colors_tab(&mut self, ui: &mut egui::Ui) {
        let Some(model) = &mut self.model else { return };
        let colors = &mut model.colors;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.label(
                RichText::new("Track colors are matched to the nearest of the eight scribble strip colors.").weak(),
            );
            ui.add_space(6.0);
            egui::Grid::new("colors").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                ui.label("Tracks without a color");
                color_combo(ui, "uncolored", &mut colors.uncolored);
                ui.end_row();
                ui.label("While editing a plugin");
                color_combo(ui, "plugin_mode", &mut colors.plugin_mode);
                ui.end_row();
                ui.label("In send mode");
                widgets::optional_color_combo(ui, "send_mode", &mut colors.send_mode, "track colors");
                ui.end_row();
            });

            ui.add_space(12.0);
            ui.label(RichText::new("Name rules").strong());
            ui.label(RichText::new("A track whose name contains the text gets the color. First match wins.").weak());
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
            ui.collapsing("Fine-tune color matching", |ui| {
                let m = &mut colors.matching;
                egui::Grid::new("matching").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                    ui.label("Grayer than this counts as gray");
                    ui.add(egui::Slider::new(&mut m.min_saturation, 0.0..=1.0));
                    ui.end_row();
                    ui.label("Gray tracks");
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
            ui.label(RichText::new("Behavior").strong());
            let g = &mut model.general;
            egui::Grid::new("general").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                ui.label("Bank Left/Right moves by");
                ui.add(egui::DragValue::new(&mut g.bank_size).range(1..=64).suffix(" tracks"));
                ui.end_row();
                ui.label("Pan per encoder tick");
                ui.add(egui::DragValue::new(&mut g.pan_step).range(0.001..=0.5).speed(0.001).max_decimals(4));
                ui.end_row();
                ui.label("Plugin parameter per tick").on_hover_text(
                    "For parameters that show no number, or with tidy steps off (0..1 of the range).",
                );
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
            ui.label(RichText::new("Plugin encoder steps").strong());
            ui.checkbox(&mut g.snap_params, "Move plugin parameters in tidy steps of the value the plugin shows")
                .on_hover_text("-15.0, -15.5, -16.0 dB rather than -15.0, -15.6, -16.2 dB.");
            ui.add_enabled_ui(g.snap_params, |ui| {
                egui::Grid::new("snap_steps").num_columns(4).spacing([12.0, 4.0]).show(ui, |ui| {
                    for h in ["Values in", "Slow", "Fast", ""] {
                        ui.label(RichText::new(h).small().strong());
                    }
                    ui.end_row();
                    for kind in widgets::StepKind::ALL {
                        ui.label(kind.name());
                        widgets::step_fields(ui, kind, kind.general(g));
                        ui.end_row();
                    }
                });
                ui.label(
                    RichText::new(
                        "Hz, ms and other steps are a % of the value, rounded down to 1, 2.5 or 5 \
                         (10, 25, 50, 100, 250 …). Plugin pages and single encoders can have their own. \
                         Hold Shift for a fifth of the slow step.",
                    )
                    .weak()
                    .small(),
                );
            });
            ui.add_space(6.0);
            ui.checkbox(&mut g.accel, "Bigger steps when an encoder turns fast")
                .on_hover_text("Also speeds up volume and send encoders.");
            ui.add_enabled_ui(g.accel, |ui| {
                egui::Grid::new("accel").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                    ui.label("Slow steps up to");
                    ui.add(egui::DragValue::new(&mut g.accel_slow).range(1.0..=200.0).speed(0.5).suffix(" ticks per second"));
                    ui.end_row();
                    ui.label("Fast steps from");
                    ui.add(egui::DragValue::new(&mut g.accel_fast).range(1.0..=400.0).speed(0.5).suffix(" ticks per second"));
                    ui.end_row();
                });
                if g.accel_fast <= g.accel_slow {
                    g.accel_fast = g.accel_slow + 1.0;
                }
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
    RawPluginPage {
        name: name.to_string(),
        encoders: Vec::new(),
        buttons: Default::default(),
        shift_buttons: Default::default(),
        color: None,
        steps: Default::default(),
    }
}

impl Editor {
    fn settings_tab(&mut self, ui: &mut egui::Ui) {
        let before = self.settings.clone();
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.label(RichText::new("Appearance").strong());
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.settings.appearance, Appearance::System, "Follow the system");
                ui.radio_value(&mut self.settings.appearance, Appearance::Light, "Light");
                ui.radio_value(&mut self.settings.appearance, Appearance::Dark, "Dark");
            });
            ui.label(
                RichText::new(
                    "Uses the Breeze colors (your KDE color scheme when KDE is running) and the desktop font. \
                     \"Follow the system\" tracks the light/dark setting of KDE, GNOME and other desktops.",
                )
                .weak()
                .small(),
            );

            ui.add_space(14.0);
            ui.label(RichText::new("Saving").strong());
            ui.checkbox(&mut self.settings.autosave, "Save changes automatically");
            ui.label(
                RichText::new(
                    "The X-Touch picks up each change within a second. Turn this off to save by hand (Ctrl+S).",
                )
                .weak()
                .small(),
            );

            ui.add_space(14.0);
            ui.label(RichText::new("Plugin page presets").strong());
            let dir = self.presets_dir();
            ui.horizontal(|ui| {
                ui.label("Folder:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.settings.presets_folder)
                        .hint_text(presets::default_dir(&self.path).display().to_string())
                        .desired_width(420.0),
                );
                let picking = self.folder_pick.is_some();
                if ui.add_enabled(!picking, egui::Button::new("Choose…")).clicked() {
                    let (tx, rx) = mpsc::channel();
                    let start =
                        if dir.is_dir() { dir.clone() } else { self.path.parent().unwrap_or(&self.path).into() };
                    let ctx = ui.ctx().clone();
                    std::thread::spawn(move || {
                        let picked = rfd::FileDialog::new()
                            .set_title("Folder for Chaos Control presets")
                            .set_directory(start)
                            .pick_folder();
                        let _ = tx.send(picked);
                        ctx.request_repaint();
                    });
                    self.folder_pick = Some(rx);
                }
                if ui.button("Use default").clicked() {
                    self.settings.presets_folder.clear();
                }
            });
            ui.horizontal(|ui| {
                let label = if dir.is_dir() { "Update bundled presets" } else { "Create folder" };
                if ui
                    .button(label)
                    .on_hover_text(
                        "Creates the folder if needed, adds new bundled presets and updates ones you haven't edited.",
                    )
                    .clicked()
                {
                    self.sync_presets(true);
                }
                if ui.add_enabled(dir.is_dir(), egui::Button::new("Open folder")).clicked() {
                    presets::open_folder(&dir);
                }
            });
            ui.label(
                RichText::new(format!(
                    "{} presets found. Each .toml file holds one [[plugin]] page; subfolders group them. \
                     Presets you save go to \"My presets\", which updates never touch.",
                    self.presets.len()
                ))
                .weak()
                .small(),
            );

            ui.add_space(14.0);
            ui.label(RichText::new("REAPER actions").strong());
            ui.label(if self.actions.has_reaper_list() {
                format!("{} actions loaded from REAPER.", self.actions.list.len())
            } else {
                "Only the built-in action names are known. Open the editor from REAPER (the Open editor button or \
                 the \"Chaos Control: Open editor\" action) to load REAPER's full action list."
                    .to_string()
            });

            ui.add_space(14.0);
            ui.label(RichText::new("Messages from REAPER").strong());
            let log_path = chaos_core::log_file::path_for(&self.path);
            ui.label(
                RichText::new(
                    "Connections, config problems and other messages. They're written to a log file instead of \
                     REAPER's console, so no window pops up.",
                )
                .weak()
                .small(),
            );
            ui.horizontal(|ui| {
                if ui.button("Refresh").clicked() {
                    // Read again below.
                }
                if ui.button("Open log file").on_hover_text(log_path.display().to_string()).clicked() {
                    presets::open_folder(&log_path);
                }
            });
            let lines = chaos_core::log_file::tail(&log_path, 40);
            if lines.is_empty() {
                ui.label(RichText::new("No messages yet.").weak());
            } else {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("log").max_height(220.0).stick_to_bottom(true).show(
                        ui,
                        |ui| {
                            for line in &lines {
                                ui.label(RichText::new(line).monospace().small());
                            }
                        },
                    );
                });
            }
        });
        if self.settings != before {
            self.save_settings();
            if self.settings.presets_folder != before.presets_folder {
                self.sync_presets(false);
            }
        }
    }
}
