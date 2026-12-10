//! Reads the active Omarchy theme so the Omarchy skin can follow it.
//!
//! Omarchy writes the current theme to `~/.local/state/omarchy/current/`:
//! `theme/colors.toml` (semantic palette), `theme/shell.toml` (font size,
//! Hyprland border colours) and `theme.name`. Everything here is plain Rust
//! so it can be tested without Qt.

use serde::Deserialize;
use std::path::{Path, PathBuf};

/// The parts of an Omarchy theme the Omarchy skin uses. Missing keys stay
/// `None`; the QML skin falls back to Nevermore's own values for those.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OmarchyPalette {
    pub name: String,
    pub dark_mode: bool,
    pub background: Option<String>,
    pub dark_background: Option<String>,
    pub darker_background: Option<String>,
    pub lighter_background: Option<String>,
    pub foreground: Option<String>,
    pub light_foreground: Option<String>,
    pub bright_foreground: Option<String>,
    pub accent: Option<String>,
    pub selection: Option<String>,
    pub muted: Option<String>,
    pub red: Option<String>,
    pub yellow: Option<String>,
    pub green: Option<String>,
    pub active_border: Option<String>,
    pub font_base_size: Option<i32>,
}

#[derive(Deserialize, Default)]
struct ColorsToml {
    mode: Option<String>,
    background: Option<String>,
    dark_background: Option<String>,
    darker_background: Option<String>,
    lighter_background: Option<String>,
    foreground: Option<String>,
    light_foreground: Option<String>,
    bright_foreground: Option<String>,
    accent: Option<String>,
    selection: Option<String>,
    muted: Option<String>,
    red: Option<String>,
    yellow: Option<String>,
    green: Option<String>,
}

#[derive(Deserialize, Default)]
struct ShellToml {
    hyprland: Option<ShellHyprland>,
    font: Option<ShellFont>,
}

#[derive(Deserialize, Default)]
struct ShellHyprland {
    #[serde(rename = "active-border")]
    active_border: Option<String>,
}

#[derive(Deserialize, Default)]
struct ShellFont {
    #[serde(rename = "base-size")]
    base_size: Option<i32>,
}

/// Directory Omarchy keeps its current state in, if this looks like Omarchy.
pub fn state_dir() -> Option<PathBuf> {
    let dir = dirs::state_dir()?.join("omarchy").join("current");
    dir.join("theme").join("colors.toml").is_file().then_some(dir)
}

/// Only accept `#rgb`, `#rrggbb` or `#rrggbbaa`, so nothing odd reaches QML.
fn hex(value: Option<String>) -> Option<String> {
    let v = value?.trim().to_owned();
    let digits = v.strip_prefix('#')?;
    let ok = matches!(digits.len(), 3 | 6 | 8) && digits.chars().all(|c| c.is_ascii_hexdigit());
    ok.then_some(v)
}

/// Parse the theme from file contents. `shell` and `name` may be absent.
pub fn parse(colors: &str, shell: Option<&str>, name: Option<&str>) -> Result<OmarchyPalette, toml::de::Error> {
    let c: ColorsToml = toml::from_str(colors)?;
    // shell.toml is optional; a broken one shouldn't lose the colours.
    let s: ShellToml = shell.and_then(|s| toml::from_str(s).ok()).unwrap_or_default();
    Ok(OmarchyPalette {
        name: name.map(|n| n.trim().to_owned()).unwrap_or_default(),
        dark_mode: c.mode.as_deref() != Some("light"),
        background: hex(c.background),
        dark_background: hex(c.dark_background),
        darker_background: hex(c.darker_background),
        lighter_background: hex(c.lighter_background),
        foreground: hex(c.foreground),
        light_foreground: hex(c.light_foreground),
        bright_foreground: hex(c.bright_foreground),
        accent: hex(c.accent),
        selection: hex(c.selection),
        muted: hex(c.muted),
        red: hex(c.red),
        yellow: hex(c.yellow),
        green: hex(c.green),
        active_border: hex(s.hyprland.and_then(|h| h.active_border)),
        font_base_size: s.font.and_then(|f| f.base_size).filter(|n| (8..=32).contains(n)),
    })
}

/// Load the current theme from Omarchy's state directory.
pub fn load(dir: &Path) -> Option<OmarchyPalette> {
    let colors = std::fs::read_to_string(dir.join("theme").join("colors.toml")).ok()?;
    let shell = std::fs::read_to_string(dir.join("theme").join("shell.toml")).ok();
    let name = std::fs::read_to_string(dir.join("theme.name")).ok();
    parse(&colors, shell.as_deref(), name.as_deref()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLORS: &str = r##"
mode = "dark"
accent = "#7aa2f7"
background = "#1a1b26"
foreground = "#a9b1d6"
red = "not-a-colour"
"##;

    const SHELL: &str = r##"
[hyprland]
active-border = "#7aa2f7"
[font]
base-size = 12
"##;

    #[test]
    fn parses_palette_and_shell() {
        let p = parse(COLORS, Some(SHELL), Some("tokyo-night\n")).unwrap();
        assert_eq!(p.name, "tokyo-night");
        assert!(p.dark_mode);
        assert_eq!(p.accent.as_deref(), Some("#7aa2f7"));
        assert_eq!(p.background.as_deref(), Some("#1a1b26"));
        assert_eq!(p.active_border.as_deref(), Some("#7aa2f7"));
        assert_eq!(p.font_base_size, Some(12));
    }

    #[test]
    fn rejects_values_that_are_not_hex_colours() {
        let p = parse(COLORS, None, None).unwrap();
        assert_eq!(p.red, None);
    }

    #[test]
    fn broken_shell_toml_keeps_colours() {
        let p = parse(COLORS, Some("[[[ nope"), None).unwrap();
        assert_eq!(p.accent.as_deref(), Some("#7aa2f7"));
        assert_eq!(p.active_border, None);
    }

    #[test]
    fn light_mode_is_detected() {
        let p = parse("mode = \"light\"", None, None).unwrap();
        assert!(!p.dark_mode);
    }
}
