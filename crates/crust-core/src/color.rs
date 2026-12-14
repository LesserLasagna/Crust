//! RGBA color representation and the classic 16-color Paint palette.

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
}
