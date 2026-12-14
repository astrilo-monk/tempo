//! How the visualizer looks: styles, colours and ASCII options. The drawing
//! itself is in `visualizer.rs`.

use eframe::egui::Vec2;

/// Four neon colour pairs: low notes take the first, high notes the second.
pub const COLORS: [(&str, [u8; 3], [u8; 3]); 4] = [
    ("Plasma", [255, 46, 196], [110, 100, 255]),
    ("Acid", [198, 255, 0], [0, 224, 140]),
    ("Glacier", [0, 255, 200], [70, 140, 255]),
    ("Ultraviolet", [168, 85, 255], [255, 90, 170]),
];

/// How the sound is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Look {
    #[default]
    Glow,
    Lines,
    Circle,
    /// A small strip of bars under the timer.
    Spectrum,
    Ambient,
    Ascii,
}

impl Look {
    pub const ALL: [Look; 6] = [Look::Glow, Look::Lines, Look::Circle, Look::Spectrum, Look::Ambient, Look::Ascii];

    pub fn name(self) -> &'static str {
        match self {
            Look::Glow => "Glow",
            Look::Lines => "Lines",
            Look::Circle => "Circle",
            Look::Spectrum => "Compact",
            Look::Ambient => "Ambient",
            Look::Ascii => "ASCII",
        }
    }
    pub fn about(self) -> &'static str {
        match self {
            Look::Glow => "A soft glowing wave with rings on the beat.",
            Look::Lines => "The same wave in thin lines.",
            Look::Circle => "Bars around a circle, one for each slice of pitch.",
            Look::Spectrum => "A small strip of bars under the clock and timers.",
            Look::Ambient => "Slow, faint colour that stays out of your way.",
            Look::Ascii => "Drawn with text characters.",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Look::Glow => "glow",
            Look::Lines => "lines",
            Look::Circle => "circle",
            Look::Spectrum => "spectrum",
            Look::Ambient => "ambient",
            Look::Ascii => "ascii",
        }
    }
    pub fn from_key(key: &str) -> Option<Look> {
        Look::ALL.into_iter().find(|l| l.key() == key)
    }
}

/// Which characters ASCII mode draws with, faintest first.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum AsciiSet {
    #[default]
    Classic,
    Blocks,
    Symbols,
    Binary,
}

impl AsciiSet {
    pub const ALL: [AsciiSet; 4] = [AsciiSet::Classic, AsciiSet::Blocks, AsciiSet::Symbols, AsciiSet::Binary];

    pub fn name(self) -> &'static str {
        match self {
            AsciiSet::Classic => "Classic",
            AsciiSet::Blocks => "Blocks",
            AsciiSet::Symbols => "Symbols",
            AsciiSet::Binary => "Binary",
        }
    }
    pub fn from_name(name: &str) -> Option<AsciiSet> {
        AsciiSet::ALL.into_iter().find(|s| s.name() == name)
    }
    pub fn glyphs(self) -> &'static [&'static str] {
        match self {
            AsciiSet::Classic => &[".", ":", "+", "o", "O", "@"],
            AsciiSet::Blocks => &["░", "▒", "▓", "█"],
            AsciiSet::Symbols => &["'", "-", "=", "*", "#", "%"],
            AsciiSet::Binary => &["0", "1"],
        }
    }
}

pub const ASCII_SIZES: std::ops::RangeInclusive<u32> = 9..=24;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ascii {
    pub set: AsciiSet,
    /// Text size in points.
    pub size: u32,
    /// Columns like a spectrum, rather than a ring.
    pub columns: bool,
}

impl Default for Ascii {
    fn default() -> Self {
        Self { set: AsciiSet::Classic, size: 14, columns: false }
    }
}

impl Ascii {
    /// The grid spacing that suits the text size.
    pub fn cell(self) -> Vec2 {
        Vec2::new(self.size as f32 * 0.8, self.size as f32 * 1.35)
    }
}

/// Appearance choices for one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub low: [u8; 3],
    pub high: [u8; 3],
    pub look: Look,
    pub dark: bool,
    /// 0.0 (faint) to 1.0 (bold).
    pub strength: f32,
    pub ascii: Ascii,
}

impl Default for Style {
    fn default() -> Self {
        let (_, low, high) = COLORS[2];
        Self { low, high, look: Look::Glow, dark: true, strength: 0.6, ascii: Ascii::default() }
    }
}

impl Style {
    /// A colour as it should be drawn on the current background. Neon on white
    /// needs to be darker to show up.
    pub fn shade(&self, c: [u8; 3]) -> [u8; 3] {
        if self.dark { c } else { c.map(|v| (v as f32 * 0.7) as u8) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_distinct_colours() {
        for (i, a) in COLORS.iter().enumerate() {
            for b in COLORS.iter().skip(i + 1) {
                assert_ne!(a.1, b.1);
                assert_ne!(a.0, b.0);
            }
        }
    }

    #[test]
    fn looks_and_sets_survive_saving() {
        for look in Look::ALL {
            assert_eq!(Look::from_key(look.key()), Some(look));
        }
        for set in AsciiSet::ALL {
            assert_eq!(AsciiSet::from_name(set.name()), Some(set));
        }
    }
}
