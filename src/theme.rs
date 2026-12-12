//! Color themes: one dark, one light. `t` (or the ☾/☼ switch in the title bar)
//! toggles between them.

use ratzilla::ratatui::style::Color;

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    /// Stored in localStorage.
    pub name: &'static str,
    /// "dark" / "light", shown next to the icon.
    pub mode: &'static str,
    /// ☾ for dark, ☼ for light.
    pub icon: &'static str,
    /// Page background.
    pub bg: Color,
    /// Slightly raised background (selected rows, popups).
    pub surface: Color,
    /// Main text.
    pub fg: Color,
    /// Secondary text, borders, hints.
    pub dim: Color,
    /// Primary accent: headings, active tab, links.
    pub accent: Color,
    /// Secondary accent: organisations, years.
    pub accent2: Color,
    /// Tertiary accent: venues, keys.
    pub accent3: Color,
}

const fn hex(rgb: u32) -> Color {
    Color::Rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// Dark theme: Nord background with the "snow" text colors: Snow Storm white
/// and Frost light blues only (no green or purple accents).
pub const NORD: Theme = Theme {
    name: "nord",
    mode: "dark",
    icon: "☾",
    bg: hex(0x2E3440),
    surface: hex(0x3B4252),
    fg: hex(0xECEFF4),
    dim: hex(0x7B88A1),
    accent: hex(0x88C0D0),
    // Pale sky blue: Snow's #8FBCBB read as mint green on this background.
    accent2: hex(0x9CC5E4),
    accent3: hex(0x81A1C1),
};

/// Light theme: dark text on snow-white.
pub const WHITEOUT: Theme = Theme {
    name: "whiteout",
    mode: "light",
    icon: "☼",
    bg: hex(0xF3F5F8),
    surface: hex(0xE2E7EF),
    fg: hex(0x2E3440),
    dim: hex(0x737D90),
    accent: hex(0x3E6A9A),
    accent2: hex(0x2F7A84),
    accent3: hex(0x5E81AC),
};

pub const THEMES: [Theme; 2] = [NORD, WHITEOUT];
pub const DARK: usize = 0;
pub const LIGHT: usize = 1;

/// `#rrggbb` string for CSS (page background around the canvas).
pub fn css_hex(color: Color) -> String {
    match color {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        _ => "#000000".to_string(),
    }
}

/// Theme index for a stored name, if it exists.
pub fn index_of(name: &str) -> Option<usize> {
    THEMES.iter().position(|t| t.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_hex_formats_rgb() {
        assert_eq!(css_hex(NORD.bg), "#2e3440");
        assert_eq!(css_hex(NORD.fg), "#eceff4");
    }

    #[test]
    fn accents_are_blue_not_green_or_pink() {
        for t in THEMES {
            for c in [t.accent, t.accent2, t.accent3] {
                let Color::Rgb(r, g, b) = c else {
                    panic!("not rgb")
                };
                // Red lowest (rules out pink/purple), blue strongest (rules
                // out green and mint).
                assert!(r < g && g < b, "{} accent #{r:02x}{g:02x}{b:02x}", t.name);
            }
        }
    }

    #[test]
    fn one_dark_and_one_light_theme() {
        for (i, t) in THEMES.iter().enumerate() {
            assert_eq!(index_of(t.name), Some(i));
        }
        assert_eq!(THEMES[DARK].mode, "dark");
        assert_eq!(THEMES[LIGHT].mode, "light");
        // Names of removed themes fall back to the default.
        assert_eq!(index_of("snow"), None);
        assert_eq!(index_of("gruvbox"), None);
    }
}
