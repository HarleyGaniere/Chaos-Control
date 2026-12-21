//! Plugin page presets: one `[[plugin]]` page per `.toml` file in a presets folder, with
//! subfolders for grouping (e.g. `FabFilter/Pro-Q 3.toml`).

use std::path::{Path, PathBuf};

use chaos_core::config::RawPluginPage;
use serde::Deserialize;

/// Presets that ship with Chaos Control, written into a new presets folder.
pub const BUNDLED: &[(&str, &str)] = &[
    ("FabFilter/Micro.toml", include_str!("../../presets/FabFilter/Micro.toml")),
    ("FabFilter/One.toml", include_str!("../../presets/FabFilter/One.toml")),
    ("FabFilter/Pro-C 2.toml", include_str!("../../presets/FabFilter/Pro-C 2.toml")),
    ("FabFilter/Pro-DS.toml", include_str!("../../presets/FabFilter/Pro-DS.toml")),
    ("FabFilter/Pro-G.toml", include_str!("../../presets/FabFilter/Pro-G.toml")),
    ("FabFilter/Pro-L 2.toml", include_str!("../../presets/FabFilter/Pro-L 2.toml")),
    ("FabFilter/Pro-MB.toml", include_str!("../../presets/FabFilter/Pro-MB.toml")),
    ("FabFilter/Pro-Q 3.toml", include_str!("../../presets/FabFilter/Pro-Q 3.toml")),
    ("FabFilter/Pro-R.toml", include_str!("../../presets/FabFilter/Pro-R.toml")),
    ("FabFilter/Pro-R 2.toml", include_str!("../../presets/FabFilter/Pro-R 2.toml")),
    ("FabFilter/Saturn 2.toml", include_str!("../../presets/FabFilter/Saturn 2.toml")),
    ("FabFilter/Simplon.toml", include_str!("../../presets/FabFilter/Simplon.toml")),
    ("FabFilter/Timeless 3.toml", include_str!("../../presets/FabFilter/Timeless 3.toml")),
    ("FabFilter/Twin 3.toml", include_str!("../../presets/FabFilter/Twin 3.toml")),
    ("FabFilter/Volcano 3.toml", include_str!("../../presets/FabFilter/Volcano 3.toml")),
];

pub const DEFAULT_FOLDER: &str = "chaos-control-presets";

pub fn default_dir(config_path: &Path) -> PathBuf {
    config_path.with_file_name(DEFAULT_FOLDER)
}

/// Create the folder and write the bundled presets that aren't there yet. Returns how many
/// were written.
pub fn create(dir: &Path) -> Result<usize, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    let mut written = 0;
    for (name, text) in BUNDLED {
        let path = dir.join(name);
        if path.exists() {
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("Could not create {}: {e}", parent.display()))?;
        }
        std::fs::write(&path, text).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
        written += 1;
    }
    Ok(written)
}

#[derive(Clone, Debug, PartialEq)]
pub struct PresetFile {
    pub path: PathBuf,
    /// File name without `.toml`.
    pub name: String,
    /// Subfolder, empty for presets at the top level.
    pub folder: String,
}

/// All presets in the folder and its direct subfolders, sorted by folder then name.
pub fn list(dir: &Path) -> Vec<PresetFile> {
    let mut out = Vec::new();
    let mut scan = |folder: &str, path: &Path| {
        let Ok(entries) = std::fs::read_dir(path) else { return Vec::new() };
        let mut subfolders = Vec::new();
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                subfolders.push(p);
            } else if p.extension().is_some_and(|e| e == "toml") {
                let name = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                out.push(PresetFile { path: p, name, folder: folder.to_string() });
            }
        }
        subfolders
    };
    for sub in scan("", dir) {
        let folder = sub.file_name().unwrap_or_default().to_string_lossy().into_owned();
        scan(&folder, &sub);
    }
    out.sort_by_key(|p| (p.folder.to_lowercase(), p.name.to_lowercase()));
    out
}

#[derive(Deserialize)]
struct PresetText {
    #[serde(default)]
    plugin: Vec<RawPluginPage>,
}

pub fn load(path: &Path) -> Result<Vec<RawPluginPage>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    let preset: PresetText = toml::from_str(&text).map_err(|e| format!("{} has an error: {e}", path.display()))?;
    if preset.plugin.is_empty() {
        return Err(format!("{} has no [[plugin]] page.", path.display()));
    }
    Ok(preset.plugin)
}

/// A file name for a page name, without characters file systems dislike.
pub fn file_name(page_name: &str) -> String {
    let clean: String = page_name
        .trim()
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '-' } else { c })
        .collect();
    let clean = clean.trim_matches('.').trim().to_string();
    format!("{}.toml", if clean.is_empty() { "Untitled" } else { &clean })
}

/// Save one page as a preset in `dir`. Returns the file written.
pub fn save(dir: &Path, page: &RawPluginPage) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    let mut doc = toml_edit::DocumentMut::new();
    crate::doc::write_plugins(&mut doc, std::slice::from_ref(page));
    let text = format!("# Chaos Control preset: {}\n\n{}", page.name, doc);
    let path = dir.join(file_name(&page.name));
    std::fs::write(&path, text).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    Ok(path)
}

/// Open a folder in the desktop's file manager.
pub fn open_folder(dir: &Path) {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(program).arg(dir).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_presets_parse_and_match_their_file_names() {
        for (name, text) in BUNDLED {
            let preset: PresetText = toml::from_str(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(preset.plugin.len(), 1, "{name}");
            let page = &preset.plugin[0];
            assert_eq!(format!("FabFilter/{}", file_name(&page.name)), *name);
            // Every label fits the 7-character scribble strip.
            for e in &page.encoders {
                if let chaos_core::config::RawEncoder::Detailed { label: Some(l), .. } = e {
                    assert!(l.chars().count() <= 7, "{name}: {l}");
                }
            }
            let (config, warnings) = chaos_core::config::Config::parse(text).unwrap();
            assert!(warnings.is_empty(), "{name}: {warnings:?}");
            assert_eq!(config.plugins.len(), 1);
        }
    }

    #[test]
    fn create_list_save_load() {
        let dir = std::env::temp_dir().join(format!("chaos-presets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(create(&dir).unwrap(), BUNDLED.len());
        assert_eq!(create(&dir).unwrap(), 0);
        let listed = list(&dir);
        assert_eq!(listed.len(), BUNDLED.len());
        assert!(listed.iter().all(|p| p.folder == "FabFilter"));

        let mut page = load(&listed[0].path).unwrap().remove(0);
        page.name = "My: Plugin".into();
        let path = save(&dir, &page).unwrap();
        assert!(path.ends_with("My- Plugin.toml"));
        assert_eq!(load(&path).unwrap()[0].name, "My: Plugin");
        assert_eq!(list(&dir).len(), BUNDLED.len() + 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
