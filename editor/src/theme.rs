//! Look like the desktop: KDE's Breeze colors (read from `kdeglobals` when KDE is running,
//! built-in Breeze otherwise), the system UI font, and the system's light/dark setting, which
//! is read through the XDG desktop portal so it works on KDE, GNOME and others.

use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle};
use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    /// Follow the desktop's light/dark setting.
    #[default]
    System,
    Light,
    Dark,
}

/// Colors in the roles KDE color schemes use.
#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub window: Color32,
    pub view: Color32,
    pub view_alt: Color32,
    pub button: Color32,
    pub text: Color32,
    pub text_inactive: Color32,
    pub highlight: Color32,
    pub highlight_text: Color32,
    pub link: Color32,
    pub negative: Color32,
    pub neutral: Color32,
    pub positive: Color32,
}

impl Palette {
    pub fn breeze(dark: bool) -> Palette {
        let rgb = Color32::from_rgb;
        if dark {
            Palette {
                dark,
                window: rgb(32, 35, 38),
                view: rgb(20, 22, 24),
                view_alt: rgb(29, 31, 34),
                button: rgb(41, 44, 48),
                text: rgb(252, 252, 252),
                text_inactive: rgb(161, 169, 177),
                highlight: rgb(61, 174, 233),
                highlight_text: rgb(252, 252, 252),
                link: rgb(29, 153, 243),
                negative: rgb(218, 68, 83),
                neutral: rgb(246, 116, 0),
                positive: rgb(39, 174, 96),
            }
        } else {
            Palette {
                dark,
                window: rgb(239, 240, 241),
                view: rgb(255, 255, 255),
                view_alt: rgb(247, 247, 247),
                button: rgb(252, 252, 252),
                text: rgb(35, 38, 41),
                text_inactive: rgb(112, 125, 138),
                highlight: rgb(61, 174, 233),
                highlight_text: rgb(255, 255, 255),
                link: rgb(41, 128, 185),
                negative: rgb(218, 68, 83),
                neutral: rgb(246, 116, 0),
                positive: rgb(39, 174, 96),
            }
        }
    }

    /// The color scheme KDE is using, from `kdeglobals`.
    pub fn from_kdeglobals(text: &str) -> Option<Palette> {
        let ini = Ini::parse(text);
        let window = ini.color("Colors:Window", "BackgroundNormal")?;
        let dark = luminance(window) < 0.5;
        let base = Palette::breeze(dark);
        let get = |section: &str, key: &str, default: Color32| ini.color(section, key).unwrap_or(default);
        Some(Palette {
            dark,
            window,
            view: get("Colors:View", "BackgroundNormal", base.view),
            view_alt: get("Colors:View", "BackgroundAlternate", base.view_alt),
            button: get("Colors:Button", "BackgroundNormal", base.button),
            text: get("Colors:Window", "ForegroundNormal", base.text),
            text_inactive: get("Colors:Window", "ForegroundInactive", base.text_inactive),
            highlight: get("Colors:Selection", "BackgroundNormal", base.highlight),
            highlight_text: get("Colors:Selection", "ForegroundNormal", base.highlight_text),
            link: get("Colors:View", "ForegroundLink", base.link),
            negative: get("Colors:View", "ForegroundNegative", base.negative),
            neutral: get("Colors:View", "ForegroundNeutral", base.neutral),
            positive: get("Colors:View", "ForegroundPositive", base.positive),
        })
    }

    /// Frame lines, as Breeze draws them: text color blended into the background.
    fn border(&self) -> Color32 {
        mix(self.text, self.window, if self.dark { 0.22 } else { 0.25 })
    }

    pub fn visuals(&self) -> egui::Visuals {
        let mut v = if self.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        let border = self.border();
        let radius = CornerRadius::same(3);
        v.dark_mode = self.dark;
        v.window_fill = self.window;
        v.panel_fill = self.window;
        v.window_stroke = Stroke::new(1.0, border);
        v.window_corner_radius = CornerRadius::same(5);
        v.menu_corner_radius = CornerRadius::same(5);
        v.extreme_bg_color = self.view;
        v.text_edit_bg_color = Some(self.view);
        v.faint_bg_color = mix(self.view_alt, self.window, 0.5);
        v.hyperlink_color = self.link;
        v.warn_fg_color = self.neutral;
        v.error_fg_color = self.negative;
        v.weak_text_color = Some(self.text_inactive);
        v.selection.bg_fill = self.highlight;
        v.selection.stroke = Stroke::new(1.0, self.highlight_text);

        let w = &mut v.widgets;
        w.noninteractive.bg_fill = self.window;
        w.noninteractive.weak_bg_fill = self.window;
        w.noninteractive.bg_stroke = Stroke::new(1.0, border);
        w.noninteractive.fg_stroke = Stroke::new(1.0, self.text);
        w.noninteractive.corner_radius = radius;

        for state in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            state.bg_fill = self.button;
            state.weak_bg_fill = self.button;
            state.fg_stroke = Stroke::new(1.0, self.text);
            state.corner_radius = radius;
            state.expansion = 0.0;
        }
        w.inactive.bg_stroke = Stroke::new(1.0, border);
        // Breeze marks hover and focus with the highlight color around the control.
        w.hovered.bg_stroke = Stroke::new(1.0, self.highlight);
        w.open.bg_stroke = Stroke::new(1.0, self.highlight);
        w.active.bg_stroke = Stroke::new(1.0, self.highlight);
        w.active.bg_fill = mix(self.highlight, self.button, 0.35);
        w.active.weak_bg_fill = w.active.bg_fill;
        v
    }
}

fn luminance(c: Color32) -> f32 {
    (0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32) / 255.0
}

/// `amount` of `a` over `b`.
fn mix(a: Color32, b: Color32, amount: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 * amount + y as f32 * (1.0 - amount)).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Just enough of an INI reader for `kdeglobals`.
struct Ini(Vec<(String, String, String)>);

impl Ini {
    fn parse(text: &str) -> Ini {
        let mut section = String::new();
        let mut entries = Vec::new();
        for line in text.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = name.to_string();
            } else if let Some((k, v)) = line.split_once('=') {
                entries.push((section.clone(), k.trim().to_string(), v.trim().to_string()));
            }
        }
        Ini(entries)
    }

    fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.0.iter().find(|(s, k, _)| s == section && k == key).map(|(_, _, v)| v.as_str())
    }

    fn color(&self, section: &str, key: &str) -> Option<Color32> {
        let parts: Vec<u8> = self.get(section, key)?.split(',').filter_map(|p| p.trim().parse().ok()).collect();
        match parts[..] {
            [r, g, b, ..] => Some(Color32::from_rgb(r, g, b)),
            _ => None,
        }
    }
}

fn config_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(Into::into)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
}

fn read_kdeglobals() -> Option<String> {
    std::fs::read_to_string(config_dir()?.join("kdeglobals")).ok()
}

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The desktop's light/dark preference: `Some(true)` for dark.
pub fn system_prefers_dark() -> Option<bool> {
    // XDG desktop portal: KDE, GNOME and most others. 1 = dark, 2 = light, 0 = no preference.
    let portal = run(
        "gdbus",
        &[
            "call",
            "--session",
            "--timeout=2",
            "--dest=org.freedesktop.portal.Desktop",
            "--object-path=/org/freedesktop/portal/desktop",
            "--method=org.freedesktop.portal.Settings.ReadOne",
            "org.freedesktop.appearance",
            "color-scheme",
        ],
    );
    if let Some(out) = portal {
        if out.contains("uint32 1") {
            return Some(true);
        }
        if out.contains("uint32 2") {
            return Some(false);
        }
    }
    // GNOME without a portal.
    if let Some(out) = run("gsettings", &["get", "org.gnome.desktop.interface", "color-scheme"]) {
        if out.contains("dark") {
            return Some(true);
        }
        if out.contains("light") {
            return Some(false);
        }
    }
    // KDE: the color scheme itself.
    if let Some(p) = read_kdeglobals().as_deref().and_then(Palette::from_kdeglobals) {
        return Some(p.dark);
    }
    None
}

/// Watches the desktop's dark/light setting in the background.
#[derive(Clone)]
pub struct SystemTheme(Arc<AtomicU8>);

impl SystemTheme {
    pub fn watch(ctx: egui::Context) -> SystemTheme {
        let state = Arc::new(AtomicU8::new(encode(system_prefers_dark())));
        let watched = state.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(2));
                let now = encode(system_prefers_dark());
                if watched.swap(now, Ordering::Relaxed) != now {
                    ctx.request_repaint();
                }
            }
        });
        SystemTheme(state)
    }

    pub fn dark(&self) -> Option<bool> {
        match self.0.load(Ordering::Relaxed) {
            1 => Some(true),
            2 => Some(false),
            _ => None,
        }
    }
}

fn encode(v: Option<bool>) -> u8 {
    match v {
        Some(true) => 1,
        Some(false) => 2,
        None => 0,
    }
}

/// The palette for a light or dark window: KDE's own colors when KDE's scheme is of the same
/// kind, Breeze otherwise.
pub fn palette(dark: bool) -> Palette {
    match read_kdeglobals().as_deref().and_then(Palette::from_kdeglobals) {
        Some(p) if p.dark == dark => p,
        _ => Palette::breeze(dark),
    }
}

/// The desktop's UI font as (family, point size).
fn system_font() -> (String, f32) {
    let parse = |s: &str| -> Option<(String, f32)> {
        // KDE: "Noto Sans,10,-1,5,400,..."; GNOME: "'Cantarell 11'".
        let s = s.trim().trim_matches('\'');
        if let Some((family, rest)) = s.split_once(',') {
            return Some((family.to_string(), rest.split(',').next()?.parse().ok()?));
        }
        let (family, size) = s.rsplit_once(' ')?;
        Some((family.to_string(), size.parse().ok()?))
    };
    if let Some(font) = read_kdeglobals().and_then(|t| Ini::parse(&t).get("General", "font").and_then(parse)) {
        return font;
    }
    if let Some(font) = run("gsettings", &["get", "org.gnome.desktop.interface", "font-name"]).and_then(|s| parse(&s)) {
        return font;
    }
    ("Noto Sans".into(), 10.0)
}

/// Use the desktop font for all text (the bundled fonts stay as fallbacks for symbols), at the
/// desktop's size.
pub fn install_fonts(ctx: &egui::Context) {
    let (family, points) = system_font();
    let file = run("fc-match", &["-f", "%{file}", &family]);
    if let Some(bytes) = file.and_then(|f| std::fs::read(f).ok()) {
        ctx.add_font(egui::epaint::text::FontInsert::new(
            "system-ui",
            egui::FontData::from_owned(bytes),
            vec![egui::epaint::text::InsertFontFamily {
                family: FontFamily::Proportional,
                priority: egui::epaint::text::FontPriority::Highest,
            }],
        ));
    }
    // Points to pixels at 96 dpi; egui scales by the display scale on top of this.
    let body = (points * 96.0 / 72.0).clamp(11.0, 20.0);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(body * 0.8)),
            (TextStyle::Body, FontId::proportional(body)),
            (TextStyle::Button, FontId::proportional(body)),
            (TextStyle::Heading, FontId::proportional(body * 1.4)),
            (TextStyle::Monospace, FontId::monospace(body * 0.95)),
        ]
        .into();
        style.spacing.button_padding = egui::vec2(8.0, 4.0);
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.interact_size.y = body + 10.0;
    });
}

/// Apply the chosen appearance; call every frame (cheap when nothing changed).
pub fn apply(ctx: &egui::Context, appearance: Appearance, system: &SystemTheme, current: &mut Option<Palette>) {
    let dark = match appearance {
        Appearance::Light => false,
        Appearance::Dark => true,
        Appearance::System => system.dark().unwrap_or(true),
    };
    if current.as_ref().is_some_and(|p| p.dark == dark) {
        return;
    }
    let palette = palette(dark);
    let visuals = palette.visuals();
    ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
    ctx.set_visuals_of(if dark { egui::Theme::Dark } else { egui::Theme::Light }, visuals);
    *current = Some(palette);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_kde_colors() {
        let text = "[Colors:Window]\nBackgroundNormal=32,35,38\nForegroundNormal=252,252,252\n\
                    [Colors:Selection]\nBackgroundNormal=200,100,50\n";
        let p = Palette::from_kdeglobals(text).unwrap();
        assert!(p.dark);
        assert_eq!(p.highlight, Color32::from_rgb(200, 100, 50));
        assert_eq!(p.view, Palette::breeze(true).view);
    }
}
