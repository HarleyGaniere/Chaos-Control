//! Mackie Control protocol as spoken by the Behringer X-Touch in "MC" mode.
//!
//! Everything in here is pure (no REAPER, no MIDI ports) so it can be unit tested.

/// Number of channel strips on the X-Touch (the master fader is handled separately).
pub const STRIPS: usize = 8;
/// Characters per scribble strip line.
pub const STRIP_CHARS: usize = 7;
/// Fader range: 14-bit pitch bend.
pub const FADER_MAX: u16 = 0x3FFF;

/// Mackie device id. The X-Touch reports itself as a Mackie Control (main unit).
const DEVICE_ID: u8 = 0x14;
const SYSEX_HEADER: [u8; 5] = [0xF0, 0x00, 0x00, 0x66, DEVICE_ID];

/// Every button and LED on the X-Touch in MC mode, with the note number it uses.
///
/// Names follow the labels printed on the X-Touch, not the original Mackie overlay,
/// so the config file reads like the hardware.
macro_rules! buttons {
    ($($variant:ident = $note:literal, $name:literal;)*) => {
        #[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
        pub enum Button {
            $($variant,)*
            /// Per-strip buttons (strip index 0..8).
            Rec(u8),
            Solo(u8),
            Mute(u8),
            Select(u8),
            VPotPush(u8),
            /// Fader touch sensors: 0..8 strips, 8 = master.
            FaderTouch(u8),
        }

        impl Button {
            pub fn from_note(note: u8) -> Option<Button> {
                Some(match note {
                    0x00..=0x07 => Button::Rec(note),
                    0x08..=0x0F => Button::Solo(note - 0x08),
                    0x10..=0x17 => Button::Mute(note - 0x10),
                    0x18..=0x1F => Button::Select(note - 0x18),
                    0x20..=0x27 => Button::VPotPush(note - 0x20),
                    0x68..=0x70 => Button::FaderTouch(note - 0x68),
                    $($note => Button::$variant,)*
                    _ => return None,
                })
            }

            pub fn note(self) -> u8 {
                match self {
                    Button::Rec(i) => i,
                    Button::Solo(i) => 0x08 + i,
                    Button::Mute(i) => 0x10 + i,
                    Button::Select(i) => 0x18 + i,
                    Button::VPotPush(i) => 0x20 + i,
                    Button::FaderTouch(i) => 0x68 + i,
                    $(Button::$variant => $note,)*
                }
            }

            /// Name used in the config file (lower case, e.g. `"f1"`, `"global_view"`).
            pub fn name(self) -> Option<&'static str> {
                match self {
                    $(Button::$variant => Some($name),)*
                    _ => None,
                }
            }

            pub fn from_name(name: &str) -> Option<Button> {
                let name = name.trim().to_ascii_lowercase().replace(['-', ' '], "_");
                match name.as_str() {
                    $($name => Some(Button::$variant),)*
                    _ => None,
                }
            }

            /// All named (non-strip) buttons, for docs and validation.
            pub const NAMED: &'static [Button] = &[$(Button::$variant,)*];
        }
    };
}

buttons! {
    // Encoder assign
    Track = 0x28, "track";
    Send = 0x29, "send";
    Pan = 0x2A, "pan";
    Plugin = 0x2B, "plugin";
    Eq = 0x2C, "eq";
    Inst = 0x2D, "inst";
    // Fader bank / channel
    BankLeft = 0x2E, "bank_left";
    BankRight = 0x2F, "bank_right";
    ChannelLeft = 0x30, "channel_left";
    ChannelRight = 0x31, "channel_right";
    Flip = 0x32, "flip";
    GlobalView = 0x33, "global_view";
    // Display
    NameValue = 0x34, "display";
    SmpteBeats = 0x35, "smpte_beats";
    // Function keys
    F1 = 0x36, "f1";
    F2 = 0x37, "f2";
    F3 = 0x38, "f3";
    F4 = 0x39, "f4";
    F5 = 0x3A, "f5";
    F6 = 0x3B, "f6";
    F7 = 0x3C, "f7";
    F8 = 0x3D, "f8";
    // Global view row
    MidiTracks = 0x3E, "midi_tracks";
    Inputs = 0x3F, "inputs";
    AudioTracks = 0x40, "audio_tracks";
    AudioInst = 0x41, "audio_inst";
    Aux = 0x42, "aux";
    Buses = 0x43, "buses";
    Outputs = 0x44, "outputs";
    User = 0x45, "user";
    // Modifiers
    Shift = 0x46, "shift";
    Option = 0x47, "option";
    Control = 0x48, "control";
    Alt = 0x49, "alt";
    // Automation
    Read = 0x4A, "read";
    Write = 0x4B, "write";
    Trim = 0x4C, "trim";
    Touch = 0x4D, "touch";
    Latch = 0x4E, "latch";
    Group = 0x4F, "group";
    // Utility
    Save = 0x50, "save";
    Undo = 0x51, "undo";
    Cancel = 0x52, "cancel";
    Enter = 0x53, "enter";
    // Transport row
    Marker = 0x54, "marker";
    Nudge = 0x55, "nudge";
    Cycle = 0x56, "cycle";
    Drop = 0x57, "drop";
    Replace = 0x58, "replace";
    Click = 0x59, "click";
    SoloClear = 0x5A, "solo";
    Rewind = 0x5B, "rewind";
    FastForward = 0x5C, "fast_forward";
    Stop = 0x5D, "stop";
    Play = 0x5E, "play";
    Record = 0x5F, "record";
    // Navigation
    Up = 0x60, "up";
    Down = 0x61, "down";
    Left = 0x62, "left";
    Right = 0x63, "right";
    Zoom = 0x64, "zoom";
    Scrub = 0x65, "scrub";
    // Foot switches
    FootSwitch1 = 0x66, "foot_switch_1";
    FootSwitch2 = 0x67, "foot_switch_2";
    // LED-only
    SmpteLed = 0x71, "smpte_led";
    BeatsLed = 0x72, "beats_led";
    RudeSoloLed = 0x73, "rude_solo_led";
}

/// Something the X-Touch sent us.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Input {
    Button {
        button: Button,
        pressed: bool,
    },
    /// Fader moved. `strip` 0..8 are channels, 8 is master. `value` is 14-bit.
    Fader {
        strip: u8,
        value: u16,
    },
    /// Encoder turned. `delta` is signed ticks (bigger when turned faster).
    Encoder {
        strip: u8,
        delta: i8,
    },
    /// Jog wheel turned.
    Jog {
        delta: i8,
    },
}

/// Decode one short MIDI message coming from the X-Touch.
pub fn parse(msg: &[u8]) -> Option<Input> {
    let (&status, data) = msg.split_first()?;
    match status & 0xF0 {
        0x90 | 0x80 => {
            let note = *data.first()?;
            let velocity = if status & 0xF0 == 0x80 { 0 } else { *data.get(1)? };
            Some(Input::Button { button: Button::from_note(note)?, pressed: velocity > 0 })
        }
        0xE0 => {
            let strip = status & 0x0F;
            if strip > 8 {
                return None;
            }
            let value = (*data.first()? as u16 & 0x7F) | ((*data.get(1)? as u16 & 0x7F) << 7);
            Some(Input::Fader { strip, value })
        }
        0xB0 => {
            let cc = *data.first()?;
            let raw = *data.get(1)?;
            let delta = relative(raw);
            match cc {
                0x10..=0x17 => Some(Input::Encoder { strip: cc - 0x10, delta }),
                0x3C => Some(Input::Jog { delta }),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Mackie relative encoding: bit 6 is the sign, bits 0..5 the magnitude.
fn relative(raw: u8) -> i8 {
    let magnitude = (raw & 0x3F) as i8;
    if raw & 0x40 != 0 { -magnitude } else { magnitude }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Led {
    Off,
    On,
    Blink,
}

pub fn led(button: Button, state: Led) -> [u8; 3] {
    let velocity = match state {
        Led::Off => 0x00,
        Led::On => 0x7F,
        Led::Blink => 0x01,
    };
    [0x90, button.note(), velocity]
}

pub fn fader(strip: u8, value: u16) -> [u8; 3] {
    let value = value.min(FADER_MAX);
    [0xE0 | (strip & 0x0F), (value & 0x7F) as u8, (value >> 7) as u8]
}

/// V-Pot LED ring display modes.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum RingMode {
    /// One LED lit (good for pan).
    Dot,
    /// Bar from the centre outwards (boost/cut, e.g. EQ gain).
    BoostCut,
    /// Bar from the left (good for levels and most plugin parameters).
    Wrap,
    /// Spread from the centre to both sides (good for width / Q).
    Spread,
}

/// LED ring around encoder `strip`. `value` is 0.0..=1.0.
pub fn ring(strip: u8, mode: RingMode, value: f64, center_led: bool) -> [u8; 3] {
    let mode_bits = match mode {
        RingMode::Dot => 0,
        RingMode::BoostCut => 1,
        RingMode::Wrap => 2,
        RingMode::Spread => 3,
    };
    // Positions 1..=11 light LEDs; 0 means all off. Spread only has 6 steps.
    let position = match mode {
        RingMode::Spread => 1 + (value.clamp(0.0, 1.0) * 5.0).round() as u8,
        _ => 1 + (value.clamp(0.0, 1.0) * 10.0).round() as u8,
    };
    let center = if center_led { 0x40 } else { 0 };
    [0xB0, 0x30 + (strip & 7), center | (mode_bits << 4) | position]
}

pub fn ring_off(strip: u8) -> [u8; 3] {
    [0xB0, 0x30 + (strip & 7), 0]
}

/// Channel meter. `level` is 0..=12 (12 = 0 dBFS), 14 lights the clip LED.
pub fn meter(strip: u8, level: u8) -> [u8; 2] {
    [0xD0, ((strip & 7) << 4) | level.min(0x0E)]
}

/// Map a peak in dBFS to a Mackie meter level (0..=12), using the Mackie scale.
pub fn meter_level(db: f64) -> u8 {
    const STEPS: [f64; 12] = [-60.0, -50.0, -40.0, -30.0, -20.0, -14.0, -10.0, -8.0, -6.0, -4.0, -2.0, 0.0];
    STEPS.iter().take_while(|&&threshold| db >= threshold).count() as u8
}

/// Write text to the scribble strips. `row` is 0 (top) or 1 (bottom); `strip` is where the
/// text starts. Non-ASCII characters are replaced.
pub fn display_text(row: u8, strip: u8, text: &str) -> Vec<u8> {
    let offset = (row.min(1) as usize) * 0x38 + (strip as usize) * STRIP_CHARS;
    let mut msg = Vec::with_capacity(SYSEX_HEADER.len() + 3 + text.len());
    msg.extend_from_slice(&SYSEX_HEADER);
    msg.push(0x12);
    msg.push(offset as u8);
    msg.extend(text.chars().map(|c| if c.is_ascii() && !c.is_ascii_control() { c as u8 } else { b'?' }));
    msg.push(0xF7);
    msg
}

/// Fit text into exactly one strip's width, abbreviating sensibly.
pub fn fit_strip(text: &str) -> String {
    let text = text.trim();
    let mut out: String = if text.chars().count() <= STRIP_CHARS {
        text.to_string()
    } else {
        // Drop vowels after the first char, then spaces, until it fits.
        let mut s: String = text.to_string();
        let passes: [fn(char, bool) -> bool; 2] = [|c, first| first || !"aeiouAEIOU".contains(c), |c, _first| c != ' '];
        for pass in passes {
            if s.chars().count() <= STRIP_CHARS {
                break;
            }
            s = s.chars().enumerate().filter(|&(i, c)| pass(c, i == 0)).map(|(_, c)| c).collect();
        }
        s.chars().take(STRIP_CHARS).collect()
    };
    while out.chars().count() < STRIP_CHARS {
        out.push(' ');
    }
    out
}

/// X-Touch scribble strip backlight colours (X-Touch firmware 1.21 and later in MC mode).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StripColor {
    Off = 0,
    Red = 1,
    Green = 2,
    Yellow = 3,
    Blue = 4,
    Magenta = 5,
    Cyan = 6,
    White = 7,
}

/// Set the backlight colour of all eight scribble strips at once.
pub fn strip_colors(colors: &[StripColor; STRIPS]) -> Vec<u8> {
    let mut msg = Vec::with_capacity(SYSEX_HEADER.len() + 2 + STRIPS);
    msg.extend_from_slice(&SYSEX_HEADER);
    msg.push(0x72);
    msg.extend(colors.iter().map(|&c| c as u8));
    msg.push(0xF7);
    msg
}

/// The 10-digit timecode display plus the 2-digit assignment display.
///
/// `digits` is laid out left to right exactly as printed on the X-Touch
/// (3 + 2 + 2 + 3 digits). A `.` after a character lights that digit's dot.
pub fn timecode(text: &str) -> Vec<[u8; 3]> {
    let cells = seven_segment_cells(text, 10);
    // CC 0x49 is the leftmost digit, 0x40 the rightmost.
    cells.iter().enumerate().map(|(i, &v)| [0xB0, 0x49 - i as u8, v]).collect()
}

pub fn assignment(text: &str) -> Vec<[u8; 3]> {
    let cells = seven_segment_cells(text, 2);
    cells.iter().enumerate().map(|(i, &v)| [0xB0, 0x4B - i as u8, v]).collect()
}

fn seven_segment_cells(text: &str, count: usize) -> Vec<u8> {
    let mut cells: Vec<u8> = Vec::with_capacity(count);
    for c in text.chars() {
        if c == '.' {
            if let Some(last) = cells.last_mut() {
                *last |= 0x40;
            }
            continue;
        }
        let c = c.to_ascii_uppercase();
        let code = match c as u32 {
            0x40..=0x5F => c as u8 - 0x40,
            0x20..=0x3F => c as u8,
            _ => b' ',
        };
        cells.push(code);
    }
    // Right-align, truncate from the left.
    while cells.len() < count {
        cells.insert(0, b' ');
    }
    cells.split_off(cells.len() - count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_notes_round_trip() {
        for note in 0..=0x73u8 {
            if let Some(b) = Button::from_note(note) {
                assert_eq!(b.note(), note, "{b:?}");
            }
        }
        assert_eq!(Button::from_note(0x5E), Some(Button::Play));
        assert_eq!(Button::from_note(0x36), Some(Button::F1));
        assert_eq!(Button::from_note(0x13), Some(Button::Mute(3)));
        assert_eq!(Button::from_note(0x70), Some(Button::FaderTouch(8)));
    }

    #[test]
    fn button_names_round_trip() {
        for &b in Button::NAMED {
            assert_eq!(Button::from_name(b.name().unwrap()), Some(b));
        }
        assert_eq!(Button::from_name("Fast-Forward"), Some(Button::FastForward));
    }

    #[test]
    fn parses_input() {
        assert_eq!(parse(&[0x90, 0x5E, 0x7F]), Some(Input::Button { button: Button::Play, pressed: true }));
        assert_eq!(parse(&[0x90, 0x5E, 0x00]), Some(Input::Button { button: Button::Play, pressed: false }));
        assert_eq!(parse(&[0xE8, 0x7F, 0x7F]), Some(Input::Fader { strip: 8, value: 0x3FFF }));
        assert_eq!(parse(&[0xE0, 0x00, 0x40]), Some(Input::Fader { strip: 0, value: 0x2000 }));
        assert_eq!(parse(&[0xB0, 0x12, 0x03]), Some(Input::Encoder { strip: 2, delta: 3 }));
        assert_eq!(parse(&[0xB0, 0x12, 0x41]), Some(Input::Encoder { strip: 2, delta: -1 }));
        assert_eq!(parse(&[0xB0, 0x3C, 0x41]), Some(Input::Jog { delta: -1 }));
    }

    #[test]
    fn fader_encoding() {
        assert_eq!(fader(0, 0x3FFF), [0xE0, 0x7F, 0x7F]);
        assert_eq!(fader(3, 0x2000), [0xE3, 0x00, 0x40]);
    }

    #[test]
    fn meter_levels() {
        assert_eq!(meter_level(-100.0), 0);
        assert_eq!(meter_level(-60.0), 1);
        assert_eq!(meter_level(-5.0), 9);
        assert_eq!(meter_level(0.0), 12);
        assert_eq!(meter_level(3.0), 12);
    }

    #[test]
    fn strip_text_fits() {
        assert_eq!(fit_strip("Kick"), "Kick   ");
        assert_eq!(fit_strip("Background Vocals").len(), 7);
        assert_eq!(fit_strip("Snare Top"), "Snr Tp ");
    }

    #[test]
    fn display_sysex() {
        let msg = display_text(1, 2, "Hi");
        assert_eq!(msg, vec![0xF0, 0, 0, 0x66, 0x14, 0x12, 0x38 + 14, b'H', b'i', 0xF7]);
    }

    #[test]
    fn color_sysex() {
        let msg = strip_colors(&[StripColor::Red; 8]);
        assert_eq!(&msg[..6], &[0xF0, 0, 0, 0x66, 0x14, 0x72]);
        assert_eq!(msg.len(), 6 + 8 + 1);
    }

    #[test]
    fn timecode_layout() {
        let msgs = timecode("001.01.00.000");
        assert_eq!(msgs.len(), 10);
        // Leftmost digit goes to CC 0x49.
        assert_eq!(msgs[0], [0xB0, 0x49, b'0']);
        // Third digit carries the dot.
        assert_eq!(msgs[2], [0xB0, 0x47, b'1' | 0x40]);
        assert_eq!(assignment("PL"), vec![[0xB0, 0x4B, b'P' - 0x40], [0xB0, 0x4A, b'L' - 0x40]]);
    }

    #[test]
    fn ring_values() {
        assert_eq!(ring(0, RingMode::Dot, 0.5, false), [0xB0, 0x30, 6]);
        assert_eq!(ring(7, RingMode::Wrap, 1.0, true), [0xB0, 0x37, 0x40 | 0x20 | 11]);
    }
}
