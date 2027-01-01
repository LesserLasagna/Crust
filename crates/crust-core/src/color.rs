//! RGBA color representation and the classic 16-color Paint palette.

/// Default primary (foreground / outline) drawing color shared across all surfaces.
pub const DEFAULT_PRIMARY_COLOR: Color = Color::BLACK;

/// Default secondary (background / eraser / expand fill) color shared across all surfaces.
pub const DEFAULT_SECONDARY_COLOR: Color = Color::WHITE;

/// An 8-bit-per-channel RGBA pixel color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Color {
    /// Red channel (`0..=255`).
    pub r: u8,
    /// Green channel (`0..=255`).
    pub g: u8,
    /// Blue channel (`0..=255`).
    pub b: u8,
    /// Alpha channel (`0` = transparent, `255` = opaque).
    pub a: u8,
}

impl Color {
    /// Fully transparent black (`rgba(0, 0, 0, 0)`).
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
    /// Opaque black (`rgb(0, 0, 0)`).
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    /// Opaque white (`rgb(255, 255, 255)`).
    pub const WHITE: Self = Self::rgb(255, 255, 255);
    /// Opaque dark gray (`rgb(128, 128, 128)`).
    pub const DARK_GRAY: Self = Self::rgb(128, 128, 128);
    /// Opaque light gray (`rgb(192, 192, 192)`).
    pub const LIGHT_GRAY: Self = Self::rgb(192, 192, 192);
    /// Opaque pure red (`rgb(255, 0, 0)`).
    pub const RED: Self = Self::rgb(255, 0, 0);
    /// Opaque pure green (`rgb(0, 255, 0)`).
    pub const GREEN: Self = Self::rgb(0, 255, 0);
    /// Opaque pure blue (`rgb(0, 0, 255)`).
    pub const BLUE: Self = Self::rgb(0, 0, 255);
    /// Opaque yellow (`rgb(255, 255, 0)`).
    pub const YELLOW: Self = Self::rgb(255, 255, 0);
    /// Opaque cyan (`rgb(0, 255, 255)`).
    pub const CYAN: Self = Self::rgb(0, 255, 255);
    /// Opaque magenta (`rgb(255, 0, 255)`).
    pub const MAGENTA: Self = Self::rgb(255, 0, 255);

    /// Creates a [`Color`] from red, green, blue, and alpha components.
    #[must_use]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Creates an opaque [`Color`] (`a = 255`) from red, green, and blue components.
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::rgba(r, g, b, 255)
    }

    /// Converts this color into a 4-byte `[r, g, b, a]` array.
    #[must_use]
    pub const fn to_rgba_bytes(self) -> [u8; 4] {
        [self.r, self.g, self.b, self.a]
    }

    /// Constructs a [`Color`] from a 4-byte `[r, g, b, a]` array.
    #[must_use]
    pub const fn from_rgba_bytes(bytes: [u8; 4]) -> Self {
        Self::rgba(bytes[0], bytes[1], bytes[2], bytes[3])
    }

    /// Parses a `#RRGGBB` (or `RRGGBB`) hex string, ignoring surrounding ASCII/Unicode
    /// whitespace, into an opaque [`Color`]. Returns `None` for any malformed input.
    #[must_use]
    pub fn from_hex_rgb(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
        if hex.len() != 6 {
            return None;
        }
        let (r, g, b) = decode_rgb_hex(hex)?;
        Some(Self::rgb(r, g, b))
    }

    /// Parses a strict `#RRGGBB` or `#RRGGBBAA` hex string (leading `#` required, no
    /// whitespace trimming) into a [`Color`]. Returns `None` for any malformed input.
    #[must_use]
    pub fn from_hex_rgba(raw: &str) -> Option<Self> {
        let hex = raw.strip_prefix('#')?;
        if hex.len() != 6 && hex.len() != 8 {
            return None;
        }
        let (r, g, b) = decode_rgb_hex(hex)?;
        let a = if hex.len() == 8 {
            parse_hex_pair(hex, 6)?
        } else {
            255
        };
        Some(Self::rgba(r, g, b, a))
    }

    /// Formats the RGB channels of this color as uppercase `#RRGGBB`.
    #[must_use]
    pub fn to_hex_rgb(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Formats this color as uppercase `#RRGGBB` when opaque (`a == 255`), or `#RRGGBBAA` otherwise.
    #[must_use]
    pub fn to_hex_rgba(self) -> String {
        if self.a == 255 {
            self.to_hex_rgb()
        } else {
            format!("#{:02X}{:02X}{:02X}{:02X}", self.r, self.g, self.b, self.a)
        }
    }
}

fn parse_hex_pair(hex: &str, start: usize) -> Option<u8> {
    let pair = hex.get(start..start + 2)?;
    if !pair.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u8::from_str_radix(pair, 16).ok()
}

fn decode_rgb_hex(hex: &str) -> Option<(u8, u8, u8)> {
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((
        parse_hex_pair(hex, 0)?,
        parse_hex_pair(hex, 2)?,
        parse_hex_pair(hex, 4)?,
    ))
}

/// Classic 16-color Paint palette (8 dark/base tones + 8 bright tones).
pub const PALETTE_16: [Color; 16] = [
    Color::BLACK,
    Color::DARK_GRAY,
    Color::rgb(128, 0, 0),
    Color::rgb(128, 128, 0),
    Color::rgb(0, 128, 0),
    Color::rgb(0, 128, 128),
    Color::rgb(0, 0, 128),
    Color::rgb(128, 0, 128),
    Color::WHITE,
    Color::LIGHT_GRAY,
    Color::RED,
    Color::YELLOW,
    Color::GREEN,
    Color::CYAN,
    Color::BLUE,
    Color::MAGENTA,
];

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{Color, PALETTE_16};

    #[test]
    fn color_constructors_and_bytes_round_trip() {
        let c = Color::rgba(12, 34, 56, 78);
        assert_eq!(c.r, 12);
        assert_eq!(c.g, 34);
        assert_eq!(c.b, 56);
        assert_eq!(c.a, 78);

        let bytes = c.to_rgba_bytes();
        assert_eq!(bytes, [12, 34, 56, 78]);
        assert_eq!(Color::from_rgba_bytes(bytes), c);

        let opaque = Color::rgb(90, 100, 110);
        assert_eq!(opaque.a, 255);
        assert_eq!(Color::default(), Color::TRANSPARENT);
    }

    #[test]
    fn palette_16_has_16_unique_opaque_colors() {
        assert_eq!(PALETTE_16.len(), 16);
        let unique: HashSet<Color> = PALETTE_16.iter().copied().collect();
        assert_eq!(unique.len(), 16);
        for color in PALETTE_16 {
            assert_eq!(color.a, 255);
        }
    }

    #[test]
    fn color_hex_rgb_and_rgba_round_trip_and_reject_invalid() {
        let opaque = Color::rgb(0xFC, 0x61, 0x83);
        let translucent = Color::rgba(0x12, 0xAB, 0xCD, 0x80);

        assert_eq!(opaque.to_hex_rgb(), "#FC6183");
        assert_eq!(opaque.to_hex_rgba(), "#FC6183");
        assert_eq!(translucent.to_hex_rgb(), "#12ABCD");
        assert_eq!(translucent.to_hex_rgba(), "#12ABCD80");

        assert_eq!(Color::from_hex_rgb("#fc6183"), Some(opaque));
        assert_eq!(Color::from_hex_rgb("  FC6183\n"), Some(opaque));
        assert_eq!(Color::from_hex_rgba("#fc6183"), Some(opaque));
        assert_eq!(Color::from_hex_rgba("#12abcd80"), Some(translucent));

        for bad in [
            "",
            "#12345",
            "#1234567",
            "#12345678",
            "#123456789",
            "#ZZZZZZ",
            "#+F0000",
            "#00+F00",
            "#ééé",
        ] {
            assert_eq!(Color::from_hex_rgb(bad), None, "rgb rejected {bad:?}");
        }
        for bad in [
            "",
            "FC6183",
            " #FC6183",
            "#FC6183 ",
            "#12345",
            "#1234567",
            "#123456789",
            "#ZZZZZZ",
            "#+F0000",
            "#00+F0000",
            "#ééé",
        ] {
            assert_eq!(Color::from_hex_rgba(bad), None, "rgba rejected {bad:?}");
        }
    }
}
