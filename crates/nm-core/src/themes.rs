//! Ditto profile themes: kind 16767 (someone's active profile theme), built
//! from three colors (background, text, primary) plus optional fonts and a
//! background image. Nevermore applies a theme only inside that person's
//! profile column, and only if its text stays readable.

use nm_store::nostr_database::NostrDatabase;
use nostr_sdk::prelude::*;
use serde::Serialize;

use crate::Core;

pub const KIND_ACTIVE_THEME: u16 = 16767;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProfileTheme {
    pub background: String,
    pub text: String,
    pub primary: String,
    /// Font family names (system fonts only; remote font files aren't loaded).
    pub title_font: Option<String>,
    pub body_font: Option<String>,
    /// https background image, and "cover" or "tile".
    pub background_url: Option<String>,
    pub background_mode: String,
}

fn hex_rgb(hex: &str) -> Option<(f64, f64, f64)> {
    let h = hex.trim().strip_prefix('#')?;
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok().map(|b| b as f64 / 255.0);
    Some((v(0)?, v(2)?, v(4)?))
}

fn luminance((r, g, b): (f64, f64, f64)) -> f64 {
    let lin = |c: f64| if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

/// WCAG contrast ratio between two #rrggbb colors.
pub fn contrast(a: &str, b: &str) -> Option<f64> {
    let (la, lb) = (luminance(hex_rgb(a)?), luminance(hex_rgb(b)?));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    Some((hi + 0.05) / (lo + 0.05))
}

/// Parse a kind 16767 (or 36767) event. `None` if colors are missing,
/// malformed, or the text wouldn't be readable (contrast under 4.5:1).
pub fn parse_theme(e: &Event) -> Option<ProfileTheme> {
    let mut colors = std::collections::HashMap::new();
    let (mut title_font, mut body_font, mut bg_url, mut bg_mode) = (None, None, None, "cover".to_string());
    for t in e.tags.iter() {
        let s = t.as_slice();
        match s.first().map(String::as_str) {
            Some("c") if s.len() >= 3 => {
                if hex_rgb(&s[1]).is_some() {
                    colors.insert(s[2].clone(), s[1].to_ascii_lowercase());
                }
            }
            Some("f") if s.len() >= 2 => {
                let name: String = s[1].chars().filter(|c| c.is_alphanumeric() || " -".contains(*c)).take(60).collect();
                match s.get(3).map(String::as_str) {
                    Some("title") => title_font = Some(name),
                    _ => body_font = Some(name),
                }
            }
            Some("bg") => {
                for field in &s[1..] {
                    if let Some(u) = field.strip_prefix("url ").filter(|u| u.starts_with("https://")) {
                        bg_url = Some(u.to_string());
                    }
                    if let Some(m) = field.strip_prefix("mode ") {
                        bg_mode = if m == "tile" { "tile".into() } else { "cover".into() };
                    }
                }
            }
            _ => {}
        }
    }
    let theme = ProfileTheme {
        background: colors.get("background")?.clone(),
        text: colors.get("text")?.clone(),
        primary: colors.get("primary")?.clone(),
        title_font,
        body_font,
        background_url: bg_url,
        background_mode: bg_mode,
    };
    (contrast(&theme.background, &theme.text)? >= 4.5).then_some(theme)
}

impl Core {
    /// Someone's active profile theme, from the store.
    pub async fn profile_theme(&self, pk: &PublicKey) -> Option<ProfileTheme> {
        let found =
            self.store.query(Filter::new().author(*pk).kind(Kind::Custom(KIND_ACTIVE_THEME)).limit(1)).await.ok()?;
        found.into_iter().next().and_then(|e| parse_theme(&e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme(bg: &str, text: &str) -> Event {
        EventBuilder::new(Kind::Custom(KIND_ACTIVE_THEME), "")
            .tags([
                Tag::parse(["c", bg, "background"]).unwrap(),
                Tag::parse(["c", text, "text"]).unwrap(),
                Tag::parse(["c", "#7c4dff", "primary"]).unwrap(),
                Tag::parse(["f", "DM Sans", "", "body"]).unwrap(),
                Tag::parse(["bg", "url https://example.com/stars.jpg", "mode tile"]).unwrap(),
            ])
            .finalize(&Keys::generate())
            .unwrap()
    }

    #[test]
    fn parses_readable_themes_only() {
        let t = parse_theme(&theme("#14141e", "#e8eaf6")).expect("readable theme");
        assert_eq!(t.primary, "#7c4dff");
        assert_eq!(t.body_font.as_deref(), Some("DM Sans"));
        assert_eq!(t.background_url.as_deref(), Some("https://example.com/stars.jpg"));
        assert_eq!(t.background_mode, "tile");
        assert!(parse_theme(&theme("#14141e", "#202030")).is_none(), "unreadable text is ignored");
        assert!(parse_theme(&theme("blue", "#ffffff")).is_none());
    }
}
