//! Loading `chaos-control.toml` into an editable model, and writing changes back without
//! disturbing the comments and layout of the file. Only the values that changed are touched.

use std::collections::BTreeMap;
use std::path::Path;

use chaos_core::config::{
    ColorRule, Colors, Config, DEFAULT_CONFIG, General, MidiConfig, RawBinding, RawConfig, RawPluginPage,
};
use chaos_core::mcu::Button;
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, Value};

/// Everything the editor can change.
#[derive(Clone, Debug)]
pub struct Model {
    pub midi: MidiConfig,
    pub general: General,
    pub colors: Colors,
    pub buttons: BTreeMap<String, RawBinding>,
    pub shift_buttons: BTreeMap<String, RawBinding>,
    pub plugins: Vec<RawPluginPage>,
}

impl Model {
    fn from_raw(raw: RawConfig) -> Model {
        Model {
            midi: raw.midi,
            general: raw.general,
            colors: raw.colors,
            buttons: canonical(raw.buttons),
            shift_buttons: canonical(raw.shift_buttons),
            plugins: raw.plugin.into_iter().map(canonical_page).collect(),
        }
    }

    /// True if anything differs from `other` as it would be written to the file.
    pub fn differs(&self, other: &Model) -> bool {
        value(&self.midi) != value(&other.midi)
            || value(&self.general) != value(&other.general)
            || value(&self.colors) != value(&other.colors)
            || value(&self.buttons) != value(&other.buttons)
            || value(&self.shift_buttons) != value(&other.shift_buttons)
            || value(&self.plugins) != value(&other.plugins)
    }
}

/// Button names as the surface understands them ("Fast-Forward" -> "fast_forward").
fn canonical(map: impl IntoIterator<Item = (String, RawBinding)>) -> BTreeMap<String, RawBinding> {
    map.into_iter().map(|(k, v)| (canonical_name(&k), v)).collect()
}

fn canonical_name(name: &str) -> String {
    Button::from_name(name).and_then(Button::name).map(str::to_string).unwrap_or_else(|| name.to_string())
}

fn canonical_page(mut page: RawPluginPage) -> RawPluginPage {
    page.buttons = canonical(page.buttons).into_iter().collect();
    page.shift_buttons = canonical(page.shift_buttons).into_iter().collect();
    page
}

/// The config file as loaded: the editable model plus the document it came from.
pub struct ConfigFile {
    pub doc: DocumentMut,
    /// The model as it was when loaded or last saved.
    pub saved: Model,
}

impl ConfigFile {
    /// Load the file, or the bundled example if it doesn't exist yet.
    pub fn load(path: &Path) -> Result<ConfigFile, String> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => DEFAULT_CONFIG.to_string(),
            Err(e) => return Err(format!("Could not read {}: {e}", path.display())),
        };
        let raw: RawConfig = toml::from_str(&text).map_err(|e| format!("{} has an error:\n{e}", path.display()))?;
        let doc: DocumentMut = text.parse().map_err(|e| format!("{e}"))?;
        Ok(ConfigFile { doc, saved: Model::from_raw(raw) })
    }

    /// Apply the model to the document and write it. Returns the warnings the surface would
    /// print when it loads the file.
    pub fn save(&mut self, path: &Path, model: &Model) -> Result<Vec<String>, String> {
        let text = self.render(model);
        let (_, warnings) = Config::parse(&text).map_err(|e| format!("Not saved, the result would not load: {e}"))?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
        }
        // Write next to it and rename, so the surface never reads a half-written file.
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, &text).map_err(|e| format!("Could not write {}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("Could not replace {}: {e}", path.display()))?;
        self.saved = model.clone();
        Ok(warnings)
    }

    /// The file contents with `model` applied.
    pub fn render(&mut self, model: &Model) -> String {
        let old = self.saved.clone();
        sync_table(table(&mut self.doc, "midi"), &value(&model.midi), &value(&old.midi), &[]);
        sync_table(table(&mut self.doc, "general"), &value(&model.general), &value(&old.general), &[]);
        let colors = table(&mut self.doc, "colors");
        sync_table(colors, &value(&model.colors), &value(&old.colors), &["rule"]);
        if value(&model.colors.rule) != value(&old.colors.rule) {
            write_rules(colors, &model.colors.rule);
        }
        sync_bindings(table(&mut self.doc, "buttons"), &model.buttons, &old.buttons);
        sync_bindings(table(&mut self.doc, "shift_buttons"), &model.shift_buttons, &old.shift_buttons);
        if value(&model.plugins) != value(&old.plugins) {
            write_plugins(&mut self.doc, &model.plugins);
        }
        self.doc.to_string()
    }
}

/// A page as it would be written, for comparing pages.
pub fn page_value(page: &RawPluginPage) -> toml::Value {
    value(page)
}

fn value<T: serde::Serialize + ?Sized>(v: &T) -> toml::Value {
    toml::Value::try_from(v).unwrap_or_else(|_| toml::Value::Table(Default::default()))
}

fn table<'a>(doc: &'a mut DocumentMut, name: &str) -> &'a mut Table {
    let item = doc.entry(name).or_insert_with(toml_edit::table);
    if !item.is_table() {
        *item = toml_edit::table();
    }
    item.as_table_mut().expect("just made sure")
}

/// Write the keys whose value changed, keeping each key's position and trailing comment.
fn sync_table(table: &mut Table, new: &toml::Value, old: &toml::Value, skip: &[&str]) {
    let (Some(new), Some(old)) = (new.as_table(), old.as_table()) else { return };
    for (key, v) in new {
        if skip.contains(&key.as_str()) || old.get(key) == Some(v) {
            continue;
        }
        set_keep_decor(table, key, to_edit(v));
    }
    for key in old.keys() {
        if !skip.contains(&key.as_str()) && !new.contains_key(key) {
            table.remove(key);
        }
    }
}

fn sync_bindings(table: &mut Table, new: &BTreeMap<String, RawBinding>, old: &BTreeMap<String, RawBinding>) {
    for (name, binding) in new {
        let v = value(binding);
        if old.get(name).map(value).as_ref() == Some(&v) {
            continue;
        }
        let key = existing_key(table, name).unwrap_or_else(|| name.clone());
        set_keep_decor(table, &key, to_edit(&v));
    }
    for name in old.keys().filter(|n| !new.contains_key(*n)) {
        if let Some(key) = existing_key(table, name) {
            table.remove(&key);
        }
    }
}

/// The key as written in the file for a canonical button name.
fn existing_key(table: &Table, name: &str) -> Option<String> {
    table.iter().map(|(k, _)| k).find(|k| canonical_name(k) == name).map(str::to_string)
}

fn set_keep_decor(table: &mut Table, key: &str, mut v: Value) {
    if let Some(old) = table.get(key).and_then(Item::as_value) {
        *v.decor_mut() = old.decor().clone();
    }
    table.insert(key, Item::Value(v));
}

fn to_edit(v: &toml::Value) -> Value {
    match v {
        toml::Value::String(s) => s.as_str().into(),
        toml::Value::Integer(i) => (*i).into(),
        toml::Value::Float(f) => (*f).into(),
        toml::Value::Boolean(b) => (*b).into(),
        toml::Value::Datetime(d) => d.to_string().into(),
        toml::Value::Array(a) => Value::Array(a.iter().map(to_edit).collect()),
        toml::Value::Table(t) => {
            let mut inline = InlineTable::new();
            for (k, v) in t {
                inline.insert(k, to_edit(v));
            }
            Value::InlineTable(inline)
        }
    }
}

fn write_rules(colors: &mut Table, rules: &[ColorRule]) {
    if rules.is_empty() {
        colors.remove("rule");
        return;
    }
    let mut array = ArrayOfTables::new();
    for rule in rules {
        let mut t = Table::new();
        t.insert("name", Item::Value(rule.name.as_str().into()));
        t.insert("color", Item::Value(to_edit(&value(&rule.color))));
        array.push(t);
    }
    colors.insert("rule", Item::ArrayOfTables(array));
}

/// Rewrite all `[[plugin]]` pages, keeping the comment block above the first one.
pub(crate) fn write_plugins(doc: &mut DocumentMut, pages: &[RawPluginPage]) {
    let first_decor =
        doc.get("plugin").and_then(Item::as_array_of_tables).and_then(|a| a.get(0)).map(|t| t.decor().clone());
    if pages.is_empty() {
        doc.remove("plugin");
        return;
    }
    let mut array = ArrayOfTables::new();
    for (i, page) in pages.iter().enumerate() {
        let mut t = Table::new();
        t.insert("name", Item::Value(page.name.as_str().into()));
        if let Some(color) = page.color {
            t.insert("color", Item::Value(to_edit(&value(&color))));
        }
        if !page.steps.is_empty() {
            t.insert("steps", Item::Value(to_edit(&value(&page.steps))));
        }
        if !page.encoders.is_empty() {
            let mut encoders = Array::new();
            for e in &page.encoders {
                let mut v = to_edit(&value(e));
                v.decor_mut().set_prefix("\n  ");
                encoders.push_formatted(v);
            }
            encoders.set_trailing_comma(true);
            encoders.set_trailing("\n");
            t.insert("encoders", Item::Value(Value::Array(encoders)));
        }
        if !page.buttons.is_empty() {
            let buttons: BTreeMap<_, _> = page.buttons.iter().collect();
            t.insert("buttons", Item::Value(to_edit(&value(&buttons))));
        }
        if !page.shift_buttons.is_empty() {
            let buttons: BTreeMap<_, _> = page.shift_buttons.iter().collect();
            t.insert("shift_buttons", Item::Value(to_edit(&value(&buttons))));
        }
        if i == 0
            && let Some(decor) = &first_decor
        {
            *t.decor_mut() = decor.clone();
        } else if i > 0 {
            t.decor_mut().set_prefix("\n");
        }
        array.push(t);
    }
    doc.insert("plugin", Item::ArrayOfTables(array));
}

#[cfg(test)]
mod tests {
    use super::*;
    use chaos_core::config::{Builtin, CommandRef, ParamRef, RawEncoder};

    fn load(text: &str) -> ConfigFile {
        let raw: RawConfig = toml::from_str(text).unwrap();
        ConfigFile { doc: text.parse().unwrap(), saved: Model::from_raw(raw) }
    }

    #[test]
    fn page_steps_and_encoder_fast_steps_are_saved() {
        let mut file = load(DEFAULT_CONFIG);
        let mut model = file.saved.clone();
        let mut page: RawPluginPage = toml::from_str("name = \"Test\"").unwrap();
        page.steps.hz = Some(chaos_core::config::UnitStep { slow: 1.0, fast: 10.0 });
        page.encoders.push(
            toml::from_str::<std::collections::HashMap<String, RawEncoder>>(
                "e = { param = \"Gain\", snap = 0.1, snap_fast = 1.0 }",
            )
            .unwrap()
            .remove("e")
            .unwrap(),
        );
        model.plugins.push(page);
        let text = file.render(&model);
        assert!(text.contains("steps = { hz = { slow = 1.0, fast = 10.0 } }"), "{text}");
        assert!(text.contains("snap = 0.1, snap_fast = 1.0"), "{text}");
        let (config, warnings) = chaos_core::config::Config::parse(&text).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let page = config.plugins.iter().find(|p| p.name == "Test").unwrap();
        assert_eq!(page.steps.hz.unwrap().fast, 10.0);
        assert_eq!(page.encoders[0].snap_fast, Some(1.0));
    }

    #[test]
    fn bundled_pages_stay_recognized_after_saving_to_the_config() {
        let mut file = load(DEFAULT_CONFIG);
        let mut model = file.saved.clone();
        model.plugins = crate::presets::bundled_pages();
        let text = file.render(&model);
        let raw: RawConfig = toml::from_str(&text).unwrap();
        assert_eq!(raw.plugin.len(), crate::presets::BUNDLED.len());
        for page in &raw.plugin {
            assert!(crate::presets::is_bundled_version(page), "{}", page.name);
            let mut edited = page.clone();
            edited.color = None;
            edited.encoders.pop();
            assert!(!crate::presets::is_bundled_version(&edited), "{}", page.name);
        }
    }

    #[test]
    fn unchanged_model_keeps_file_byte_for_byte() {
        let mut file = load(DEFAULT_CONFIG);
        let model = file.saved.clone();
        assert_eq!(file.render(&model), DEFAULT_CONFIG);
    }

    #[test]
    fn edits_keep_comments() {
        let mut file = load(DEFAULT_CONFIG);
        let mut model = file.saved.clone();
        model.general.bank_size = 4;
        model.buttons.insert("f1".into(), RawBinding { builtin: Some(Builtin::Flip), ..Default::default() });
        model.buttons.insert("drop".into(), RawBinding { command: Some(CommandRef::Id(40001)), ..Default::default() });
        model.buttons.remove("f3");
        model.colors.send_mode = Some(chaos_core::mcu::StripColor::Green);
        model.colors.rule.push(ColorRule { name: "drum".into(), color: chaos_core::mcu::StripColor::Red });
        model.plugins[0].encoders.push(RawEncoder::Simple(ParamRef::Index(9)));
        let text = file.render(&model);

        assert!(text.contains("bank_size = 4            # tracks moved by Bank Left/Right"), "{text}");
        assert!(text.contains("f1 = { builtin = \"flip\" }"), "{text}");
        assert!(text.contains("drop = { command = 40001 }"), "{text}");
        assert!(!text.contains("f3 ="), "{text}");
        assert!(text.contains("# Built-ins: play stop record"));
        assert!(text.contains("# Plugin pages"));
        let (config, warnings) = Config::parse(&text).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(config.general.bank_size, 4);
        assert_eq!(config.colors.rule.len(), 1);
        assert_eq!(config.plugins[0].encoders.len(), 9);

        // Loading what we wrote gives back the same model.
        let again = load(&text);
        assert!(!again.saved.differs(&model));
    }
}
