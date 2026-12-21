//! Remembers the parameter names of every plugin the surface has seen, in
//! `chaos-control-plugins.toml` next to the config file. The editor reads it so plugin pages
//! can be built by picking real parameter names instead of typing them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const PLUGIN_CACHE_FILE: &str = "chaos-control-plugins.toml";

#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct PluginCache {
    /// Plugin name as the DAW shows it -> parameter names in order.
    #[serde(default)]
    pub plugins: BTreeMap<String, Vec<String>>,
}

impl PluginCache {
    /// Path of the cache file for a given config file path.
    pub fn path_for(config_path: &Path) -> PathBuf {
        config_path.with_file_name(PLUGIN_CACHE_FILE)
    }

    pub fn load(path: &Path) -> PluginCache {
        std::fs::read_to_string(path).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string(self).map_err(std::io::Error::other)?;
        std::fs::write(path, format!("# Written by Chaos Control: parameter names of plugins it has seen.\n\n{text}"))
    }

    /// Record a plugin's parameters. Returns true if anything changed.
    pub fn record(&mut self, name: &str, params: Vec<String>) -> bool {
        if self.plugins.get(name) == Some(&params) {
            return false;
        }
        self.plugins.insert(name.to_string(), params);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let dir = std::env::temp_dir().join(format!("chaos-plugin-cache-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(PLUGIN_CACHE_FILE);
        let mut cache = PluginCache::default();
        assert!(cache.record("VST: ReaComp (Cockos)", vec!["Thresh".into(), "Ratio".into()]));
        assert!(!cache.record("VST: ReaComp (Cockos)", vec!["Thresh".into(), "Ratio".into()]));
        cache.save(&path).unwrap();
        assert_eq!(PluginCache::load(&path), cache);
    }
}
