//! The X-Touch's buttons, grouped and labelled the way they are printed on the device.

pub struct Group {
    pub title: &'static str,
    /// (name in the config file, label printed on the X-Touch)
    pub buttons: &'static [(&'static str, &'static str)],
}

pub const GROUPS: &[Group] = &[
    Group {
        title: "Encoder assign",
        buttons: &[
            ("track", "TRACK"),
            ("send", "SEND"),
            ("pan", "PAN/SURROUND"),
            ("plugin", "PLUG-IN"),
            ("eq", "EQ"),
            ("inst", "INST"),
        ],
    },
    Group { title: "Display", buttons: &[("display", "NAME/VALUE"), ("smpte_beats", "SMPTE/BEATS")] },
    Group {
        title: "Function",
        buttons: &[
            ("f1", "F1"),
            ("f2", "F2"),
            ("f3", "F3"),
            ("f4", "F4"),
            ("f5", "F5"),
            ("f6", "F6"),
            ("f7", "F7"),
            ("f8", "F8"),
        ],
    },
    Group {
        title: "Global view",
        buttons: &[
            ("global_view", "GLOBAL VIEW"),
            ("midi_tracks", "MIDI TRACKS"),
            ("inputs", "INPUTS"),
            ("audio_tracks", "AUDIO TRACKS"),
            ("audio_inst", "AUDIO INST"),
            ("aux", "AUX"),
            ("buses", "BUSES"),
            ("outputs", "OUTPUTS"),
            ("user", "USER"),
        ],
    },
    Group {
        title: "Automation",
        buttons: &[
            ("read", "READ/OFF"),
            ("write", "WRITE"),
            ("trim", "TRIM"),
            ("touch", "TOUCH"),
            ("latch", "LATCH"),
            ("group", "GROUP"),
        ],
    },
    Group {
        title: "Utility",
        buttons: &[("save", "SAVE"), ("undo", "UNDO"), ("cancel", "CANCEL"), ("enter", "ENTER")],
    },
    Group {
        title: "Transport",
        buttons: &[
            ("marker", "MARKER"),
            ("nudge", "NUDGE"),
            ("cycle", "CYCLE"),
            ("drop", "DROP"),
            ("replace", "REPLACE"),
            ("click", "CLICK"),
            ("solo", "SOLO"),
            ("rewind", "<< REW"),
            ("fast_forward", "FF >>"),
            ("stop", "STOP"),
            ("play", "PLAY"),
            ("record", "REC"),
        ],
    },
    Group {
        title: "Fader bank / channel",
        buttons: &[
            ("bank_left", "< BANK"),
            ("bank_right", "BANK >"),
            ("channel_left", "< CHANNEL"),
            ("channel_right", "CHANNEL >"),
            ("flip", "FLIP"),
        ],
    },
    Group {
        title: "Navigation",
        buttons: &[
            ("up", "UP"),
            ("down", "DOWN"),
            ("left", "LEFT"),
            ("right", "RIGHT"),
            ("zoom", "ZOOM"),
            ("scrub", "SCRUB"),
        ],
    },
    Group { title: "Foot switches", buttons: &[("foot_switch_1", "FOOT SW 1"), ("foot_switch_2", "FOOT SW 2")] },
];

/// Printed label for a config button name.
pub fn label(name: &str) -> &str {
    GROUPS.iter().flat_map(|g| g.buttons).find(|(n, _)| *n == name).map(|(_, l)| *l).unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chaos_core::mcu::Button;

    #[test]
    fn every_bindable_button_is_shown_once() {
        let shown: Vec<&str> = GROUPS.iter().flat_map(|g| g.buttons).map(|(n, _)| *n).collect();
        for name in &shown {
            assert!(Button::from_name(name).is_some(), "{name}");
            assert_eq!(shown.iter().filter(|n| *n == name).count(), 1, "{name}");
        }
        let fixed = ["shift", "option", "control", "alt", "smpte_led", "beats_led", "rude_solo_led"];
        for b in Button::NAMED {
            let name = b.name().unwrap();
            assert!(shown.contains(&name) || fixed.contains(&name), "{name} missing");
        }
    }
}
