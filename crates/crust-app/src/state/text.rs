//! Text tool placement, live preview, and commit on [`PaintAppState`].

use crust_core::{GLYPH_HEIGHT, GLYPH_WIDTH, Point, font_scale, normalize_font_size, text_extent};

use super::{ActiveModal, PaintAppState, PointerButton};

/// Uncommitted text being typed with the Text tool.
#[derive(Debug)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct TextEntry {
    /// Monotonic identity assigned when opening the entry.
    pub(crate) id: u64,
    /// Top-left canvas coordinate of the text block.
    pub(crate) origin: Point,
    /// Text typed so far (previewed live, rasterized on commit).
    pub(crate) text: String,
}

impl PaintAppState {
    /// Opens an empty text entry at `point` on a primary click, first committing any entry
    /// that is already open. Secondary clicks and clicks while a modal is active are ignored.
    pub(crate) fn begin_text_entry(&mut self, point: Point, button: PointerButton) {
        if button != PointerButton::Primary || self.modal != ActiveModal::None {
            return;
        }
        self.confirm_text_entry();
        let id = self.next_text_entry_id;
        self.next_text_entry_id = self.next_text_entry_id.wrapping_add(1);
        self.text_entry = Some(TextEntry {
            id,
            origin: point,
            text: String::new(),
        });
        self.texture_dirty = true;
        "Type text, then press Enter to place it".clone_into(&mut self.status_message);
    }

    /// Replaces the text of the open entry, refreshing the preview when it changed.
    pub(crate) fn set_text_entry_text(&mut self, text: &str) {
        if let Some(entry) = &mut self.text_entry
            && entry.text != text
        {
            text.clone_into(&mut entry.text);
            self.texture_dirty = true;
        }
    }

    /// Sets the Text tool font size, clamped to `8..=128` px and rounded down to a
    /// multiple of `8`, refreshing the preview of an open entry.
    pub(crate) fn set_font_size(&mut self, size: u32) {
        let normalized = normalize_font_size(size);
        if normalized != self.font_size {
            self.font_size = normalized;
            if self.text_entry.is_some() {
                self.texture_dirty = true;
            }
        }
    }

    /// Rasterizes the open text entry in `primary_color` as a single undoable edit. Text that
    /// writes no pixel (empty, blank, or off-canvas) closes the entry without touching the
    /// canvas or history.
    pub(crate) fn confirm_text_entry(&mut self) {
        let Some(entry) = self.text_entry.take() else {
            return;
        };
        self.texture_dirty = true;
        let mut next = self.canvas.clone();
        if next.draw_text(
            entry.origin,
            &entry.text,
            self.primary_color,
            self.font_size,
        ) && next.as_rgba() != self.canvas.as_rgba()
        {
            self.history.push_labeled(&self.canvas, "Text");
            self.canvas = next;
            "Placed text".clone_into(&mut self.status_message);
        } else {
            "No text placed".clone_into(&mut self.status_message);
        }
    }

    /// Discards the open text entry without mutating the canvas or history.
    pub(crate) fn cancel_text_entry(&mut self) {
        if self.text_entry.take().is_some() {
            self.texture_dirty = true;
            "Canceled text".clone_into(&mut self.status_message);
        }
    }

    /// Returns the placement box `(x, y, width, height)` of the open text entry in canvas
    /// coordinates; it is never smaller than one glyph cell.
    #[must_use]
    pub(crate) fn text_entry_outline_rect(&self) -> Option<(i64, i64, u32, u32)> {
        let entry = self.text_entry.as_ref()?;
        let scale = font_scale(self.font_size);
        let (width, height) = text_extent(&entry.text, self.font_size);
        Some((
            i64::from(entry.origin.x),
            i64::from(entry.origin.y),
            width.max(GLYPH_WIDTH * scale),
            height.max(GLYPH_HEIGHT * scale),
        ))
    }
}
