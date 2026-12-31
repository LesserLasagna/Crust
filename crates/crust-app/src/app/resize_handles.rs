//! Interactive canvas edge/corner resize handles and dashed preview outline rendering.

use eframe::egui;

use crate::state::{ActiveModal, PaintAppState, ResizeHandle};
use crate::theme;

/// Visual square side length in logical pixels for each resize handle.
pub(super) const RESIZE_HANDLE_SIZE: f32 = 7.0;

/// Interactive square hitbox side length in logical pixels for each resize handle.
pub(super) const RESIZE_HANDLE_HIT_SIZE: f32 = 11.0;

/// Right and bottom margin reserved in the viewport `ScrollArea` so handles are never clipped.
pub(super) const SCROLL_HANDLE_MARGIN: f32 = RESIZE_HANDLE_HIT_SIZE + 4.0;

/// Dash length and gap length in logical pixels for clipped selection and resize-preview outlines.
const OUTLINE_DASH_LENGTH: f32 = 4.0;

/// Ordered list of interactive resize handles drawn outside the canvas border.
pub(super) const ALL_HANDLES: [ResizeHandle; 3] = [
    ResizeHandle::Right,
    ResizeHandle::Bottom,
    ResizeHandle::BottomRight,
];

/// Returns the center position of `handle` in screen space relative to `canvas_rect`.
#[must_use]
pub(super) fn handle_center(canvas_rect: egui::Rect, handle: ResizeHandle) -> egui::Pos2 {
    let half = RESIZE_HANDLE_SIZE * 0.5;
    match handle {
        ResizeHandle::Right => egui::pos2(canvas_rect.right() + half, canvas_rect.center().y),
        ResizeHandle::Bottom => egui::pos2(canvas_rect.center().x, canvas_rect.bottom() + half),
        ResizeHandle::BottomRight => {
            egui::pos2(canvas_rect.right() + half, canvas_rect.bottom() + half)
        }
    }
}

/// Returns the drawn square rectangle for `handle` outside `canvas_rect`.
#[must_use]
pub(super) fn handle_visual_rect(canvas_rect: egui::Rect, handle: ResizeHandle) -> egui::Rect {
    egui::Rect::from_center_size(
        handle_center(canvas_rect, handle),
        egui::vec2(RESIZE_HANDLE_SIZE, RESIZE_HANDLE_SIZE),
    )
}

/// Returns the forgiving interactive hitbox rectangle for `handle`.
#[must_use]
pub(super) fn handle_hit_rect(canvas_rect: egui::Rect, handle: ResizeHandle) -> egui::Rect {
    egui::Rect::from_center_size(
        handle_center(canvas_rect, handle),
        egui::vec2(RESIZE_HANDLE_HIT_SIZE, RESIZE_HANDLE_HIT_SIZE),
    )
}

/// Returns whether `pos` hits any canvas resize handle hitbox.
#[must_use]
pub(super) fn hits_any_handle(canvas_rect: egui::Rect, pos: egui::Pos2) -> bool {
    ALL_HANDLES
        .into_iter()
        .any(|handle| handle_hit_rect(canvas_rect, handle).contains(pos))
}

/// Returns the directional cursor icon for `handle`.
#[must_use]
pub(super) const fn handle_cursor(handle: ResizeHandle) -> egui::CursorIcon {
    match handle {
        ResizeHandle::Right => egui::CursorIcon::ResizeHorizontal,
        ResizeHandle::Bottom => egui::CursorIcon::ResizeVertical,
        ResizeHandle::BottomRight => egui::CursorIcon::ResizeNwSe,
    }
}

/// Returns a stable `egui::Id` for `handle`.
fn handle_id(ui: &egui::Ui, handle: ResizeHandle) -> egui::Id {
    let tag = match handle {
        ResizeHandle::Right => "right",
        ResizeHandle::Bottom => "bottom",
        ResizeHandle::BottomRight => "bottom_right",
    };
    ui.scope_id().with(("crust_resize_handle", tag))
}

/// Stroke styling for [`paint_clipped_outline_rect`].
#[derive(Clone, Copy)]
pub(super) struct ClippedOutlineStyle {
    /// Background/backdrop stroke drawn beneath `fg`.
    pub(super) bg: egui::Stroke,
    /// Foreground dashed stroke.
    pub(super) fg: egui::Stroke,
    /// When `true`, `bg` is drawn dashed in phase with `fg`; otherwise solid.
    pub(super) bg_dashed: bool,
}

/// Paints an axis-aligned clipped dual-tone outline edge inside `visible`, preserving dash phase
/// across clip boundaries so offscreen geometry is never allocated.
fn paint_clipped_outline_edge(
    painter: &egui::Painter,
    start: egui::Pos2,
    end: egui::Pos2,
    visible: egui::Rect,
    style: ClippedOutlineStyle,
) {
    let horizontal = (start.y - end.y).abs() <= f32::EPSILON;
    let (coord, perp_min, perp_max, clip_min, clip_max, raw_a, raw_b) = if horizontal {
        (
            start.y,
            visible.min.y,
            visible.max.y,
            visible.min.x,
            visible.max.x,
            start.x,
            end.x,
        )
    } else {
        (
            start.x,
            visible.min.x,
            visible.max.x,
            visible.min.y,
            visible.max.y,
            start.y,
            end.y,
        )
    };
    if coord < perp_min || coord > perp_max {
        return;
    }
    let span_min = raw_a.min(raw_b);
    let span_max = raw_a.max(raw_b);
    let a = span_min.max(clip_min);
    let b = span_max.min(clip_max);
    if a >= b {
        return;
    }
    let period = OUTLINE_DASH_LENGTH * 2.0;
    let dash_start = if a > span_min {
        a - (a - span_min).rem_euclid(period)
    } else {
        a
    };
    let make = |t| {
        if horizontal {
            egui::pos2(t, coord)
        } else {
            egui::pos2(coord, t)
        }
    };
    if style.bg_dashed {
        painter.add(egui::Shape::dashed_line(
            &[make(dash_start), make(b)],
            style.bg,
            OUTLINE_DASH_LENGTH,
            OUTLINE_DASH_LENGTH,
        ));
    } else {
        painter.line_segment([make(a), make(b)], style.bg);
    }
    painter.add(egui::Shape::dashed_line(
        &[make(dash_start), make(b)],
        style.fg,
        OUTLINE_DASH_LENGTH,
        OUTLINE_DASH_LENGTH,
    ));
}

/// Paints all four edges of `rect` clipped to `visible` using `style`.
pub(super) fn paint_clipped_outline_rect(
    painter: &egui::Painter,
    rect: egui::Rect,
    visible: egui::Rect,
    style: ClippedOutlineStyle,
) {
    let tl = rect.left_top();
    let tr = rect.right_top();
    let br = rect.right_bottom();
    let bl = rect.left_bottom();
    for (start, end) in [(tl, tr), (tr, br), (bl, br), (tl, bl)] {
        paint_clipped_outline_edge(painter, start, end, visible, style);
    }
}

/// Paints the dashed `SPARK` preview outline for an active resize drag on an unclipped painter
/// so expansions past the current canvas edge remain visible, while clipping dash generation to
/// `painter.clip_rect()`.
pub(super) fn paint_preview_outline(
    painter: &egui::Painter,
    canvas_rect: egui::Rect,
    zoom: f32,
    preview_width: u32,
    preview_height: u32,
) {
    #[expect(
        clippy::cast_precision_loss,
        reason = "preview dimensions are <= MAX_PNG_DIMENSION (16_384) and fit exactly in f32"
    )]
    let preview_size = egui::vec2(preview_width as f32 * zoom, preview_height as f32 * zoom);
    let target = egui::Rect::from_min_size(canvas_rect.min, preview_size);
    let palette = theme::active_palette(painter.ctx());
    let style = ClippedOutlineStyle {
        bg: egui::Stroke::new(theme::HAIRLINE_WIDTH + 1.0, palette.text_inverse),
        fg: egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.spark),
        bg_dashed: true,
    };
    let visible = painter.clip_rect().expand(style.bg.width);
    paint_clipped_outline_rect(painter, target, visible, style);
}

/// Converts an active pointer drag event's position to canvas pixel coordinates.
#[must_use]
pub(super) fn drag_canvas_coords(
    response: &egui::Response,
    canvas_rect: egui::Rect,
    zoom: f32,
) -> Option<(f32, f32)> {
    if !zoom.is_finite() || zoom <= 0.0 {
        return None;
    }
    let pos = response
        .interact_pointer_pos()
        .or_else(|| response.hover_pos())?;
    Some((
        (pos.x - canvas_rect.min.x) / zoom,
        (pos.y - canvas_rect.min.y) / zoom,
    ))
}

/// Renders and updates all three canvas resize handles outside `canvas_rect`.
/// Handles remain visible but completely inert while any modal dialog is open.
pub(super) fn draw_and_handle_resize_handles(
    ui: &egui::Ui,
    canvas_rect: egui::Rect,
    state: &mut PaintAppState,
) {
    let modal_open = state.modal != ActiveModal::None;
    let palette = theme::active_palette(ui.ctx());
    let painter = ui.painter();

    for handle in ALL_HANDLES {
        let hit_rect = handle_hit_rect(canvas_rect, handle);
        let visual_rect = handle_visual_rect(canvas_rect, handle);
        let mut hovered_or_active = false;

        if !modal_open {
            let response = ui.interact(hit_rect, handle_id(ui, handle), egui::Sense::drag());
            if response.drag_started_by(egui::PointerButton::Primary) {
                state.begin_canvas_resize(handle);
            }
            let is_active = state.resize_drag.is_some_and(|drag| drag.handle == handle);
            if is_active
                && response.dragged()
                && let Some((canvas_x, canvas_y)) =
                    drag_canvas_coords(&response, canvas_rect, state.zoom)
            {
                state.update_canvas_resize(canvas_x, canvas_y);
            }
            if is_active && response.drag_stopped() {
                state.commit_canvas_resize();
            }
            let still_active = state.resize_drag.is_some_and(|drag| drag.handle == handle);
            hovered_or_active = response.hovered() || still_active;
            if hovered_or_active {
                ui.ctx().set_cursor_icon(handle_cursor(handle));
            }
        }

        let (outer, inner) = if hovered_or_active {
            (palette.accent_coral, palette.spark)
        } else {
            (palette.border_violet, palette.viewport)
        };
        theme::paint_square_handle(painter, visual_rect, outer, inner);
    }

    if let Some(drag) = state.resize_drag {
        paint_preview_outline(
            painter,
            canvas_rect,
            state.zoom,
            drag.preview_width,
            drag.preview_height,
        );
    }
}
