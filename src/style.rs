//! How the visualizer looks: styles, colours and ASCII options. The drawing
//! itself is in `visualizer.rs`.

use eframe::egui::Vec2;
use std::time::Duration;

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

/// How much work to spend on drawing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Quality {
    #[default]
    Smooth,
    Balanced,
    Saver,
}

impl Quality {
    pub const ALL: [Quality; 3] = [Quality::Smooth, Quality::Balanced, Quality::Saver];

    pub fn name(self) -> &'static str {
        match self {
            Quality::Smooth => "Smooth",
            Quality::Balanced => "Balanced",
            Quality::Saver => "Saver",
        }
    }
    pub fn about(self) -> &'static str {
        match self {
            Quality::Smooth => "Up to 60 frames a second.",
            Quality::Balanced => "Up to 30 frames a second.",
            Quality::Saver => "About 15 frames a second with less detail. Uses the least CPU.",
        }
    }
    pub fn from_name(name: &str) -> Option<Quality> {
        Quality::ALL.into_iter().find(|q| q.name() == name)
    }
    /// The shortest time between two frames.
    pub fn frame(self) -> Duration {
        Duration::from_millis(match self {
            Quality::Smooth => 16,
            Quality::Balanced => 33,
            Quality::Saver => 66,
        })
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
    pub quality: Quality,
}

impl Default for Style {
    fn default() -> Self {
        let (_, low, high) = COLORS[2];
        Self { low, high, look: Look::Glow, dark: true, strength: 0.6, ascii: Ascii::default(), quality: Quality::Smooth }
    }
}

impl Style {
    /// A colour as it should be drawn on the current background. Neon on white
    /// needs to be darker to show up, and any colour too close to the
    /// background is moved away from it.
    pub fn shade(&self, c: [u8; 3]) -> [u8; 3] {
        let c = if self.dark { c } else { c.map(|v| (v as f32 * 0.7) as u8) };
        readable(c, self.dark)
    }
}

/// The window background in each theme, near enough for judging contrast.
const DARK_BG: [u8; 3] = [14, 15, 20];
const LIGHT_BG: [u8; 3] = [248, 248, 250];
/// The usual minimum contrast for graphics.
const MIN_CONTRAST: f32 = 3.0;

fn luminance(c: [u8; 3]) -> f32 {
    let linear = c.map(|v| {
        let x = v as f32 / 255.0;
        if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
    });
    0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]
}

/// How far apart two colours are in brightness, from 1 (the same) to 21.
pub fn contrast(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// `c`, lightened on a dark background or darkened on a light one just enough
/// to be visible.
pub fn readable(c: [u8; 3], dark: bool) -> [u8; 3] {
    let (bg, towards) = if dark { (DARK_BG, 255.0) } else { (LIGHT_BG, 0.0) };
    let mut out = c;
    for step in 1..=20 {
        if contrast(out, bg) >= MIN_CONTRAST {
            break;
        }
        let t = step as f32 / 20.0;
        out = c.map(|v| (v as f32 + (towards - v as f32) * t).round() as u8);
    }
    out
}

/// A colour pair you made.
#[derive(Clone, Debug, PartialEq)]
pub struct Custom {
    pub name: String,
    pub low: [u8; 3],
    pub high: [u8; 3],
}

pub const MAX_CUSTOM: usize = 8;
pub const MAX_PROFILES: usize = 12;

/// A saved look. Which sound to listen to is deliberately not part of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub name: String,
    pub look: Look,
    pub low: [u8; 3],
    pub high: [u8; 3],
    /// 10 to 100.
    pub strength: u32,
    pub ascii: Ascii,
}

/// The profiles that come with Tempo.
pub fn built_in_profiles() -> [Profile; 4] {
    let make = |name: &str, look, colour: usize, strength, ascii| {
        let (_, low, high) = COLORS[colour];
        Profile { name: name.into(), look, low, high, strength, ascii }
    };
    let columns = Ascii { columns: true, ..Ascii::default() };
    [
        make("Everyday", Look::Glow, 2, 60, Ascii::default()),
        make("Focus", Look::Ambient, 2, 40, Ascii::default()),
        make("Party", Look::Glow, 0, 95, Ascii::default()),
        make("Terminal", Look::Ascii, 1, 75, columns),
    ]
}

/// A typed name made safe to store, or `None` if there is nothing left.
pub fn clean_name(typed: &str) -> Option<String> {
    let name: String = typed.chars().filter(|c| !c.is_control()).collect();
    let name: String = name.trim().chars().take(24).collect();
    (!name.is_empty()).then(|| name.trim_end().to_string())
}

fn hex(c: [u8; 3]) -> String {
    format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn unhex(s: &str) -> Option<[u8; 3]> {
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// One palette per line, fields separated by tabs.
pub fn encode_palettes(list: &[Custom]) -> String {
    list.iter().map(|c| format!("{}\t{}\t{}", c.name, hex(c.low), hex(c.high))).collect::<Vec<_>>().join("\n")
}

/// Lines that don't make sense are skipped.
pub fn decode_palettes(text: &str) -> Vec<Custom> {
    text.lines()
        .filter_map(|line| {
            let mut f = line.split('\t');
            let name = clean_name(f.next()?)?;
            Some(Custom { name, low: unhex(f.next()?)?, high: unhex(f.next()?)? })
        })
        .take(MAX_CUSTOM)
        .collect()
}

pub fn encode_profiles(list: &[Profile]) -> String {
    list.iter()
        .map(|p| {
            format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                p.name,
                p.look.key(),
                hex(p.low),
                hex(p.high),
                p.strength,
                p.ascii.set.name(),
                p.ascii.size,
                u8::from(p.ascii.columns),
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn decode_profiles(text: &str) -> Vec<Profile> {
    let one = |line: &str| {
        let f: Vec<&str> = line.split('\t').collect();
        let [name, look, low, high, strength, set, size, columns] = f[..] else { return None };
        Some(Profile {
            name: clean_name(name)?,
            look: Look::from_key(look)?,
            low: unhex(low)?,
            high: unhex(high)?,
            strength: strength.parse::<u32>().ok()?.clamp(10, 100),
            ascii: Ascii {
                set: AsciiSet::from_name(set)?,
                size: size.parse::<u32>().ok()?.clamp(*ASCII_SIZES.start(), *ASCII_SIZES.end()),
                columns: columns == "1",
            },
        })
    };
    text.lines().filter_map(one).take(MAX_PROFILES).collect()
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
    fn faint_colours_are_made_visible() {
        for dark in [true, false] {
            let bg = if dark { DARK_BG } else { LIGHT_BG };
            for c in [[0, 0, 0], [255, 255, 255], [10, 10, 60], [250, 250, 120]] {
                assert!(contrast(readable(c, dark), bg) >= MIN_CONTRAST, "{c:?} dark={dark}");
            }
        }
        // A colour that already stands out is left alone.
        assert_eq!(readable([0, 255, 200], true), [0, 255, 200]);
    }

    #[test]
    fn profiles_and_palettes_survive_saving() {
        let profiles = built_in_profiles().to_vec();
        assert_eq!(decode_profiles(&encode_profiles(&profiles)), profiles);
        let palettes = vec![Custom { name: "Sea".into(), low: [1, 2, 3], high: [250, 251, 252] }];
        assert_eq!(decode_palettes(&encode_palettes(&palettes)), palettes);
        assert!(decode_profiles("nonsense\nmore\tnonsense").is_empty());
        assert!(decode_palettes("x\tzz\t010203").is_empty());
        assert_eq!(clean_name("  a\tb\n "), Some("ab".into()));
        assert_eq!(clean_name("   "), None);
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
