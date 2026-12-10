//! QR codes as an SVG path, so QML can draw them crisply at any size.

use qrcode::{Color, EcLevel, QrCode};

/// `(path, modules)`: an SVG path of the dark modules on a `modules`×`modules`
/// grid (quiet zone included), or `None` if the text is too long for a QR code.
pub fn svg_path(text: &str) -> Option<(String, usize)> {
    let code = QrCode::with_error_correction_level(text.as_bytes(), EcLevel::M).ok()?;
    let width = code.width();
    let colors = code.to_colors();
    const QUIET: usize = 4;
    let mut path = String::with_capacity(colors.len() * 4);
    for (i, c) in colors.iter().enumerate() {
        if *c == Color::Dark {
            let (x, y) = (i % width + QUIET, i / width + QUIET);
            path.push_str(&format!("M{x} {y}h1v1h-1z"));
        }
    }
    Some((path, width + 2 * QUIET))
}

#[cfg(test)]
mod tests {
    #[test]
    fn makes_a_path_with_a_quiet_zone() {
        let (path, modules) = super::svg_path("nostrconnect://abc?relay=wss%3A%2F%2Frelay.example&secret=x").unwrap();
        assert!(path.starts_with('M'));
        assert!(modules >= 21 + 8);
    }
}
