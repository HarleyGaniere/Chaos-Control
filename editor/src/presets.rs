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
pub fn create(dir: &Path) -> Result<SyncReport, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    sync(dir)
}

/// All bundled preset pages.
pub fn bundled_pages() -> Vec<RawPluginPage> {
    BUNDLED.iter().filter_map(|(_, text)| toml::from_str::<PresetText>(text).ok()).flat_map(|p| p.plugin).collect()
}

/// Records which bundled preset versions were written into a presets folder.
const MANIFEST: &str = ".chaos-control-bundled.toml";

/// FNV-1a: a stable fingerprint of a preset file's contents.
pub fn fingerprint(text: &[u8]) -> u64 {
    text.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

#[derive(Debug, Default, PartialEq)]
pub struct SyncReport {
    /// Bundled presets that weren't in the folder yet.
    pub added: Vec<String>,
    /// Untouched copies replaced by a newer version.
    pub updated: Vec<String>,
    /// Bundled presets with a newer version that were left alone because they were edited.
    pub kept: Vec<String>,
}

impl SyncReport {
    pub fn summary(&self) -> Option<String> {
        let mut parts = Vec::new();
        if !self.updated.is_empty() {
            parts.push(format!("Updated presets: {}.", self.updated.join(", ")));
        }
        if !self.added.is_empty() {
            parts.push(format!("New presets: {}.", self.added.join(", ")));
        }
        if !self.kept.is_empty() {
            parts.push(format!("Kept your edited presets: {} (newer versions not applied).", self.kept.join(", ")));
        }
        (!parts.is_empty()).then(|| parts.join(" "))
    }
}

fn preset_name(file: &str) -> String {
    file.rsplit('/').next().unwrap_or(file).trim_end_matches(".toml").to_string()
}

/// Bring the bundled presets in an existing folder up to date: add new ones, replace copies
/// that weren't edited, and leave alone presets that were edited, saved by the user, or
/// deleted on purpose. Does nothing if the folder doesn't exist.
pub fn sync(dir: &Path) -> Result<SyncReport, String> {
    let mut report = SyncReport::default();
    if !dir.is_dir() {
        return Ok(report);
    }
    let manifest_path = dir.join(MANIFEST);
    let mut manifest: std::collections::BTreeMap<String, String> =
        std::fs::read_to_string(&manifest_path).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default();
    let written = |m: &std::collections::BTreeMap<String, String>, name: &str| {
        m.get(name).and_then(|h| u64::from_str_radix(h, 16).ok())
    };
    for (name, text) in BUNDLED {
        let path = dir.join(name);
        let new = fingerprint(text.as_bytes());
        let write = |path: &Path| -> Result<(), String> {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| format!("Could not create {}: {e}", parent.display()))?;
            }
            std::fs::write(path, text).map_err(|e| format!("Could not write {}: {e}", path.display()))
        };
        match std::fs::read(&path) {
            Err(_) => {
                // Deleted after we wrote this version: respect that. A newer version comes back.
                if written(&manifest, name) == Some(new) {
                    continue;
                }
                write(&path)?;
                report.added.push(preset_name(name));
            }
            Ok(current) => {
                let have = fingerprint(&current);
                if have == new {
                    // Already the latest.
                } else if written(&manifest, name) == Some(have)
                    || crate::preset_history::OLD_VERSIONS.iter().any(|(n, h)| n == name && *h == have)
                {
                    write(&path)?;
                    report.updated.push(preset_name(name));
                } else {
                    report.kept.push(preset_name(name));
                    continue;
                }
            }
        }
        manifest.insert(name.to_string(), format!("{new:016x}"));
    }
    let text = format!(
        "# Written by Chaos Control: versions of the bundled presets in this folder.\n\n{}",
        toml::to_string(&manifest).map_err(|e| e.to_string())?
    );
    std::fs::write(&manifest_path, text).map_err(|e| format!("Could not write {}: {e}", manifest_path.display()))?;
    Ok(report)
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
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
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
        assert_eq!(create(&dir).unwrap().added.len(), BUNDLED.len());
        assert_eq!(create(&dir).unwrap(), SyncReport::default());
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

    #[test]
    fn sync_updates_untouched_copies_only() {
        let dir = std::env::temp_dir().join(format!("chaos-presets-sync-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("FabFilter")).unwrap();
        let path = |n: &str| dir.join(format!("FabFilter/{n}.toml"));
        // A folder made by the previous version: old Pro-Q 3, an edited Pro-C 2, no manifest.
        let old_q = "an old Pro-Q 3";
        assert!(crate::preset_history::OLD_VERSIONS.iter().any(|(n, _)| *n == "FabFilter/Pro-Q 3.toml"));
        std::fs::write(path("Pro-Q 3"), old_q).unwrap();
        std::fs::write(path("Pro-C 2"), "my own edits").unwrap();
        std::fs::write(dir.join("Mine.toml"), "saved by the user").unwrap();

        let report = sync(&dir).unwrap();
        // Unknown old text counts as edited; only real old versions are replaced.
        assert!(report.kept.contains(&"Pro-Q 3".to_string()));
        assert!(report.kept.contains(&"Pro-C 2".to_string()));
        assert_eq!(report.added.len(), BUNDLED.len() - 2);
        assert_eq!(std::fs::read_to_string(dir.join("Mine.toml")).unwrap(), "saved by the user");

        // A copy we wrote ourselves and nobody touched gets the new version.
        let manifest = dir.join(MANIFEST);
        let text = std::fs::read_to_string(&manifest).unwrap();
        std::fs::write(path("Micro"), "older micro").unwrap();
        let older = format!("{:016x}", fingerprint(b"older micro"));
        let text = text
            .lines()
            .map(|l| {
                if l.starts_with("\"FabFilter/Micro.toml\"") {
                    format!("\"FabFilter/Micro.toml\" = \"{older}\"")
                } else {
                    l.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(&manifest, text).unwrap();
        let report = sync(&dir).unwrap();
        assert_eq!(report.updated, vec!["Micro".to_string()]);

        // Deleting a bundled preset sticks.
        std::fs::remove_file(path("Simplon")).unwrap();
        assert_eq!(sync(&dir).unwrap().added, Vec::<String>::new());
        assert!(!path("Simplon").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn old_versions_are_recognized() {
        // The fingerprints in preset_history are FNV-1a 64 of the old files.
        assert_eq!(fingerprint(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fingerprint(b"a"), 0xaf63_dc4c_8601_ec8c);
        for (name, hash) in crate::preset_history::OLD_VERSIONS {
            let current = BUNDLED.iter().find(|(n, _)| n == name).expect("old version of a bundled preset").1;
            assert_ne!(fingerprint(current.as_bytes()), *hash, "{name} is listed as old but is current");
        }
    }
}
