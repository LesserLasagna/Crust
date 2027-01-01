//! Text tool placement, live preview, and commit on [`PaintAppState`].

use crust_core::{
    Color, GLYPH_HEIGHT, GLYPH_WIDTH, MAX_OUTLINE_WIDTH, Point, TextAlign, TextStyle, font_scale,
    normalize_font_size, text_extent_styled,
};

#[cfg(not(target_arch = "wasm32"))]
use crust_core::{DEFAULT_PRIMARY_COLOR, Tool, font_size_for_scale};

use super::{ActiveModal, DragState, PaintAppState, PointerButton};

/// Parameters for one-shot desktop API text rendering.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct TextDrawParams<'a> {
    /// Top-left canvas coordinate of the text block.
    pub(crate) origin: Point,
    /// Text string to rasterize.
    pub(crate) text: &'a str,
    /// Integer glyph scale factor.
    pub(crate) scale: u32,
    /// Optional foreground color (defaults to active primary color).
    pub(crate) color: Option<Color>,
    /// Horizontal multi-line alignment.
    pub(crate) align: TextAlign,
    /// Outline stroke width in pixels.
    pub(crate) outline_width: u32,
    /// Optional outline color (defaults to `DEFAULT_PRIMARY_COLOR`).
    pub(crate) outline_color: Option<Color>,
}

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
    /// Foreground text color.
    pub(crate) color: Color,
    /// Multi-line horizontal alignment.
    pub(crate) align: TextAlign,
    /// Outline thickness in pixels (`0..=MAX_OUTLINE_WIDTH`).
    pub(crate) outline_width: u32,
    /// Outline stroke color when `outline_width > 0`.
    pub(crate) outline_color: Color,
}

impl PaintAppState {
    /// Returns the [`TextStyle`] for `entry` using the state-owned `font_size`.
    #[must_use]
    pub(crate) fn text_entry_style(&self, entry: &TextEntry) -> TextStyle {
        TextStyle {
            color: entry.color,
            font_size: self.font_size,
            align: entry.align,
            outline_width: entry.outline_width.min(MAX_OUTLINE_WIDTH),
            outline_color: entry.outline_color,
        }
    }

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
            color: self.primary_color,
            align: TextAlign::Left,
            outline_width: 0,
            outline_color: Color::BLACK,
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

    /// Sets the foreground color of the open text entry.
    pub(crate) fn set_text_entry_color(&mut self, color: Color) {
        if let Some(entry) = &mut self.text_entry
            && entry.color != color
        {
            entry.color = color;
            self.texture_dirty = true;
        }
    }

    /// Sets the multi-line alignment of the open text entry.
    pub(crate) fn set_text_entry_align(&mut self, align: TextAlign) {
        if let Some(entry) = &mut self.text_entry
            && entry.align != align
        {
            entry.align = align;
            self.texture_dirty = true;
        }
    }

    /// Sets the outline width (clamped to `0..=MAX_OUTLINE_WIDTH`) of the open text entry.
    pub(crate) fn set_text_entry_outline_width(&mut self, width: u32) {
        let clamped = width.min(MAX_OUTLINE_WIDTH);
        if let Some(entry) = &mut self.text_entry
            && entry.outline_width != clamped
        {
            entry.outline_width = clamped;
            self.texture_dirty = true;
        }
    }

    /// Sets the outline stroke color of the open text entry.
    pub(crate) fn set_text_entry_outline_color(&mut self, color: Color) {
        if let Some(entry) = &mut self.text_entry
            && entry.outline_color != color
        {
            entry.outline_color = color;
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

    /// Returns `true` when `point` lies inside the open text entry placement box.
    #[must_use]
    pub(crate) fn text_entry_contains(&self, point: Point) -> bool {
        let Some((x, y, width, height)) = self.text_entry_outline_rect() else {
            return false;
        };
        let px = i64::from(point.x);
        let py = i64::from(point.y);
        px >= x && px < x + i64::from(width) && py >= y && py < y + i64::from(height)
    }

    /// Rasterizes `text` at `origin` with `style` as a single undoable edit when it modifies pixels.
    pub(crate) fn rasterize_text(&mut self, origin: Point, text: &str, style: TextStyle) -> bool {
        let mut next = self.canvas.clone();
        if next.draw_text_styled(origin, text, style) && next.as_rgba() != self.canvas.as_rgba() {
            self.history.push_labeled(&self.canvas, "Text");
            self.canvas = next;
            self.texture_dirty = true;
            "Placed text".clone_into(&mut self.status_message);
            true
        } else {
            "No text placed".clone_into(&mut self.status_message);
            false
        }
    }

    /// Selects the Text tool, updates font size from `scale`, and rasterizes `params`.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn apply_text(&mut self, params: TextDrawParams<'_>) {
        self.set_tool(Tool::Text);
        self.set_font_size(font_size_for_scale(params.scale));
        let style = TextStyle {
            color: params.color.unwrap_or(self.primary_color),
            font_size: self.font_size,
            align: params.align,
            outline_width: params.outline_width,
            outline_color: params.outline_color.unwrap_or(DEFAULT_PRIMARY_COLOR),
        };
        let _ = self.rasterize_text(params.origin, params.text, style);
    }

    /// Rasterizes the open text entry as a single undoable edit. Text that writes no pixel
    /// (empty, blank, or off-canvas) closes the entry without touching the canvas or history.
    pub(crate) fn confirm_text_entry(&mut self) {
        let Some(entry) = self.text_entry.take() else {
            return;
        };
        if matches!(self.drag, Some(DragState::MoveText { .. })) {
            self.drag = None;
        }
        self.texture_dirty = true;
        let style = self.text_entry_style(&entry);
        let _ = self.rasterize_text(entry.origin, &entry.text, style);
    }

    /// Discards the open text entry without mutating the canvas or history.
    pub(crate) fn cancel_text_entry(&mut self) {
        if matches!(self.drag, Some(DragState::MoveText { .. })) {
            self.drag = None;
        }
        if self.text_entry.take().is_some() {
            self.texture_dirty = true;
            "Canceled text".clone_into(&mut self.status_message);
        }
    }

    /// Returns the placement box `(x, y, width, height)` of the open text entry in canvas
    /// coordinates; it is never smaller than one glyph cell, and expands left/up by `outline_width`
    /// when non-empty text has an active outline.
    #[must_use]
    pub(crate) fn text_entry_outline_rect(&self) -> Option<(i64, i64, u32, u32)> {
        let entry = self.text_entry.as_ref()?;
        let scale = font_scale(self.font_size);
        let style = self.text_entry_style(entry);
        let (width, height) = text_extent_styled(&entry.text, style);
        if width > 0 && height > 0 {
            let pad = i64::from(style.outline_width);
            Some((
                i64::from(entry.origin.x) - pad,
                i64::from(entry.origin.y) - pad,
                width.max(GLYPH_WIDTH * scale),
                height.max(GLYPH_HEIGHT * scale),
            ))
        } else {
            Some((
                i64::from(entry.origin.x),
                i64::from(entry.origin.y),
                GLYPH_WIDTH * scale,
                GLYPH_HEIGHT * scale,
            ))
        }
    }
}
