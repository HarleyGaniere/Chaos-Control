//! Mapping 24-bit DAW track colours onto the 8 X-Touch scribble strip colours.

use crate::mcu::StripColor;

/// Tunables for the colour mapping (exposed in the config file under `[colors]`).
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct ColorMatching {
    /// Below this saturation (0..1) a colour counts as grey and maps to `grey`.
    pub min_saturation: f64,
    /// Below this brightness (0..1) a colour maps to `dark`.
    pub min_brightness: f64,
    pub grey: StripColor,
    pub dark: StripColor,
    /// Hue boundaries in degrees, going round the colour wheel starting at red.
    /// red → yellow → green → cyan → blue → magenta → (back to red).
    pub hue_yellow: f64,
    pub hue_green: f64,
    pub hue_cyan: f64,
    pub hue_blue: f64,
    pub hue_magenta: f64,
    pub hue_red: f64,
}

impl Default for ColorMatching {
    fn default() -> Self {
        Self {
            min_saturation: 0.18,
            min_brightness: 0.12,
            grey: StripColor::White,
            dark: StripColor::White,
            hue_yellow: 25.0,
            hue_green: 75.0,
            hue_cyan: 160.0,
            hue_blue: 200.0,
            hue_magenta: 265.0,
            hue_red: 335.0,
        }
    }
}

impl ColorMatching {
    pub fn nearest(&self, r: u8, g: u8, b: u8) -> StripColor {
        let (h, s, v) = rgb_to_hsv(r, g, b);
        if v < self.min_brightness {
            return self.dark;
        }
        if s < self.min_saturation {
            return self.grey;
        }
        if h >= self.hue_red || h < self.hue_yellow {
            StripColor::Red
        } else if h < self.hue_green {
            StripColor::Yellow
        } else if h < self.hue_cyan {
            StripColor::Green
        } else if h < self.hue_blue {
            StripColor::Cyan
        } else if h < self.hue_magenta {
            StripColor::Blue
        } else {
            StripColor::Magenta
        }
    }
}

/// Returns hue in degrees (0..360), saturation and value (0..1).
pub fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (f64, f64, f64) {
    let (r, g, b) = (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let hue = if delta == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / delta).rem_euclid(6.0))
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    let saturation = if max == 0.0 { 0.0 } else { delta / max };
    (hue, saturation, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primaries() {
        let m = ColorMatching::default();
        assert_eq!(m.nearest(255, 0, 0), StripColor::Red);
        assert_eq!(m.nearest(0, 255, 0), StripColor::Green);
        assert_eq!(m.nearest(0, 0, 255), StripColor::Blue);
        assert_eq!(m.nearest(255, 255, 0), StripColor::Yellow);
        assert_eq!(m.nearest(0, 255, 255), StripColor::Cyan);
        assert_eq!(m.nearest(255, 0, 255), StripColor::Magenta);
        assert_eq!(m.nearest(128, 128, 128), StripColor::White);
        assert_eq!(m.nearest(5, 5, 5), StripColor::White);
    }

    #[test]
    fn reaper_default_palette_like_colors() {
        let m = ColorMatching::default();
        assert_eq!(m.nearest(255, 140, 0), StripColor::Yellow); // orange
        assert_eq!(m.nearest(220, 60, 60), StripColor::Red);
        assert_eq!(m.nearest(70, 130, 220), StripColor::Blue);
        assert_eq!(m.nearest(150, 80, 220), StripColor::Magenta);
        assert_eq!(m.nearest(60, 180, 90), StripColor::Green);
    }
}
