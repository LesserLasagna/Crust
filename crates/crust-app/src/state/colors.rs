//! Primary/secondary color mutation helpers for [`PaintAppState`].

use crust_core::Color;

use super::PaintAppState;

impl PaintAppState {
    /// Sets the primary (foreground) color, refreshing any open text preview if it changed.
    pub(crate) const fn set_primary_color(&mut self, color: Color) {
        self.primary_color = color;
        if let Some(entry) = &mut self.text_entry {
            let entry_changed = entry.color.r != color.r
                || entry.color.g != color.g
                || entry.color.b != color.b
                || entry.color.a != color.a;
            if entry_changed {
                entry.color = color;
                self.texture_dirty = true;
            }
        }
    }

    /// Sets the secondary (background / eraser) color.
    pub(crate) const fn set_secondary_color(&mut self, color: Color) {
        self.secondary_color = color;
    }

    /// Swaps primary and secondary colors, refreshing any open text preview if primary changed.
    pub(crate) const fn swap_colors(&mut self) {
        let changed = self.primary_color.r != self.secondary_color.r
            || self.primary_color.g != self.secondary_color.g
            || self.primary_color.b != self.secondary_color.b
            || self.primary_color.a != self.secondary_color.a;
        std::mem::swap(&mut self.primary_color, &mut self.secondary_color);
        if changed && let Some(entry) = &mut self.text_entry {
            entry.color = self.primary_color;
            self.texture_dirty = true;
        }
    }

    /// Resets foreground to black (`#000000`) and background to white (`#FFFFFF`),
    /// syncing any open text entry color and marking the texture dirty if changed.
    pub(crate) const fn reset_colors(&mut self) {
        self.set_primary_color(crust_core::DEFAULT_PRIMARY_COLOR);
        self.set_secondary_color(crust_core::DEFAULT_SECONDARY_COLOR);
    }
}
