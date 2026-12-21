//! The DAW's action list, saved by the connector to `chaos-control-actions.tsv` next to the
//! config file so the editor can show action names and offer a searchable list.

use std::path::{Path, PathBuf};

pub const ACTION_LIST_FILE: &str = "chaos-control-actions.tsv";

#[derive(Clone, Debug, PartialEq)]
pub struct ActionInfo {
    /// Command ID. Stable for the DAW's own actions; extension and script actions get a new
    /// one each session, so those should be stored by `named`.
    pub id: i32,
    /// Named command (e.g. `_SWS_ABOUT`) for extension and script actions.
    pub named: Option<String>,
    /// Name as the action list shows it, e.g. "Track: Insert new track".
    pub name: String,
}

pub fn path_for(config_path: &Path) -> PathBuf {
    config_path.with_file_name(ACTION_LIST_FILE)
}

pub fn save(path: &Path, actions: &[ActionInfo]) -> std::io::Result<()> {
    let mut text = String::from("# Written by Chaos Control: id, named command, name\n");
    for a in actions {
        let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        text.push_str(&format!("{}\t{}\t{}\n", a.id, clean(a.named.as_deref().unwrap_or("")), clean(&a.name)));
    }
    if std::fs::read_to_string(path).is_ok_and(|old| old == text) {
        return Ok(());
    }
    std::fs::write(path, text)
}

pub fn load(path: &Path) -> Vec<ActionInfo> {
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let id = parts.next()?.parse().ok()?;
            let named = parts.next().filter(|n| !n.is_empty()).map(str::to_string);
            let name = parts.next()?.to_string();
            Some(ActionInfo { id, named, name })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let dir = std::env::temp_dir().join(format!("chaos-actions-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(ACTION_LIST_FILE);
        let actions = vec![
            ActionInfo { id: 40001, named: None, name: "Track: Insert new track".into() },
            ActionInfo { id: 53000, named: Some("_SWS_ABOUT".into()), name: "SWS: About".into() },
        ];
        save(&path, &actions).unwrap();
        assert_eq!(load(&path), actions);
    }
}
