//! Names for REAPER actions: from the list the REAPER extension saves when it opens the
//! editor, plus built-in names for the actions the defaults and the example config use.

use std::collections::HashMap;
use std::path::Path;

use chaos_core::action_list::{self, ActionInfo};
use chaos_core::config::CommandRef;

/// Native REAPER actions used by the defaults and the example config.
const KNOWN: &[(i32, &str)] = &[
    (1155, "Options: Cycle ripple editing mode"),
    (40001, "Track: Insert new track"),
    (40005, "Track: Remove tracks"),
    (40012, "Item: Split items at edit or play cursor"),
    (40020, "Time selection: Remove time selection and loop points"),
    (40022, "File: Save project as..."),
    (40026, "File: Save project"),
    (40044, "Transport: Play/stop"),
    (40075, "View: Toggle master track visible"),
    (40078, "View: Toggle mixer visible"),
    (40157, "Markers: Insert marker at current position"),
    (40172, "Markers: Go to previous marker/project start"),
    (40173, "Markers: Go to next marker/project end"),
    (40271, "View: Show FX browser window"),
    (40285, "Track: Go to next track"),
    (40286, "Track: Go to previous track"),
    (40296, "Track: Select all tracks"),
    (40297, "Track: Unselect all tracks"),
    (40364, "Options: Toggle metronome"),
];

#[derive(Default)]
pub struct Actions {
    /// The full list from REAPER, for searching.
    pub list: Vec<ActionInfo>,
    by_id: HashMap<i32, usize>,
    by_named: HashMap<String, usize>,
    from_reaper: bool,
}

impl Actions {
    pub fn load(config_path: &Path) -> Actions {
        let mut list = action_list::load(&action_list::path_for(config_path));
        let from_reaper = !list.is_empty();
        for (id, name) in KNOWN {
            if !list.iter().any(|a| a.id == *id) {
                list.push(ActionInfo { id: *id, named: None, name: name.to_string() });
            }
        }
        let mut actions = Actions { list, from_reaper, ..Default::default() };
        for (i, a) in actions.list.iter().enumerate() {
            // Extension actions get a new ID each session; only trust IDs of native actions.
            if a.named.is_none() {
                actions.by_id.insert(a.id, i);
            }
            if let Some(n) = &a.named {
                actions.by_named.insert(n.to_lowercase(), i);
            }
        }
        actions
    }

    /// True if REAPER's own list was loaded (not just the built-in names).
    pub fn has_reaper_list(&self) -> bool {
        self.from_reaper
    }

    /// Full name as REAPER shows it, e.g. "Track: Insert new track".
    pub fn name(&self, command: &CommandRef) -> Option<&str> {
        let index = match command {
            CommandRef::Id(id) => self.by_id.get(id),
            CommandRef::Name(n) => match n.trim().parse::<i32>() {
                Ok(id) => self.by_id.get(&id),
                Err(_) => {
                    let n = n.trim().to_lowercase();
                    let n = if n.starts_with('_') { n } else { format!("_{n}") };
                    self.by_named.get(&n)
                }
            },
        }?;
        Some(self.list[*index].name.as_str())
    }

    /// Short text for a button tile: "REAPER: Insert new track".
    pub fn describe(&self, command: &CommandRef) -> String {
        match (self.name(command), command) {
            (Some(name), _) => format!("REAPER: {}", short(name)),
            (None, CommandRef::Id(id)) => format!("REAPER action {id}"),
            (None, CommandRef::Name(n)) if n.trim().is_empty() => "REAPER action (not set)".into(),
            (None, CommandRef::Name(n)) => format!("REAPER: {n}"),
        }
    }

    /// The reference to store for an action: its named command when it has one (stable
    /// between sessions), otherwise its ID.
    pub fn reference(action: &ActionInfo) -> CommandRef {
        match &action.named {
            Some(n) => CommandRef::Name(n.clone()),
            None => CommandRef::Id(action.id),
        }
    }
}

/// "Track: Insert new track" -> "Insert new track". Extension prefixes like "SWS: " stay,
/// so it's clear where the action comes from.
pub fn short(name: &str) -> &str {
    const CATEGORIES: &[&str] = &[
        "Track: ",
        "View: ",
        "File: ",
        "Transport: ",
        "Markers: ",
        "Options: ",
        "Item: ",
        "Edit: ",
        "Time selection: ",
        "Item edit: ",
        "Envelope: ",
        "Region: ",
        "Regions: ",
        "Marker: ",
        "Mixer: ",
        "Automation: ",
        "Project: ",
        "Global automation override: ",
        "Insert: ",
        "Item properties: ",
        "Item navigation: ",
        "Loop points: ",
        "Monitoring FX: ",
        "Peaks: ",
        "Take: ",
    ];
    CATEGORIES.iter().find_map(|c| name.strip_prefix(c)).unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_known_list() {
        let actions = Actions::load(Path::new("/nonexistent/chaos-control.toml"));
        assert_eq!(actions.describe(&CommandRef::Id(40364)), "REAPER: Toggle metronome");
        assert_eq!(actions.describe(&CommandRef::Name("40001".into())), "REAPER: Insert new track");
        assert_eq!(actions.describe(&CommandRef::Id(99999)), "REAPER action 99999");
        assert!(!actions.has_reaper_list());
    }
}
