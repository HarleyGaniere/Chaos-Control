//! The editor's own settings, kept in `chaos-control-editor.toml` next to the config file.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::theme::Appearance;

pub const SETTINGS_FILE: &str = "chaos-control-editor.toml";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub appearance: Appearance,
    /// Save changes as soon as you make them.
    pub autosave: bool,
    /// Folder for plugin page presets. Empty: `chaos-control-presets` next to the config.
    pub presets_folder: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { appearance: Appearance::System, autosave: true, presets_folder: String::new() }
    }
}

impl Settings {
    pub fn path_for(config_path: &Path) -> PathBuf {
        config_path.with_file_name(SETTINGS_FILE)
    }

    pub fn load(path: &Path) -> Settings {
        std::fs::read_to_string(path).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
        std::fs::write(path, format!("# Chaos Control editor settings\n\n{text}"))
            .map_err(|e| format!("Could not write {}: {e}", path.display()))
    }

    pub fn presets_dir(&self, config_path: &Path) -> PathBuf {
        if self.presets_folder.trim().is_empty() {
            crate::presets::default_dir(config_path)
        } else {
            PathBuf::from(self.presets_folder.trim())
        }
    }
}
