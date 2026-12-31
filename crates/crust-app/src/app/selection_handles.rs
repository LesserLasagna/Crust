//! Interactive 8-point corner and edge resize handles for active and floating selections.

use eframe::egui;

use crate::state::{ActiveModal, DragState, PaintAppState, SelectionResizeHandle};
use crate::theme;

pub(super) const HANDLE_SIZE: f32 = 6.0;
const HANDLE_HIT_SIZE: f32 = 10.0;

/// Screen-space geometry and interaction state needed to paint one selection resize handle.
#[derive(Debug, Clone, Copy)]
pub(super) struct SelectionHandlePaint {
    rect: egui::Rect,
    hovered_or_active: bool,
}

/// Ordered list of all 8 corner and edge selection resize handles.
pub(super) const ALL_SELECTION_HANDLES: [SelectionResizeHandle; 8] = [
    SelectionResizeHandle::NorthWest,
    SelectionResizeHandle::North,
    SelectionResizeHandle::NorthEast,
    SelectionResizeHandle::East,
    SelectionResizeHandle::SouthEast,
    SelectionResizeHandle::South,
    SelectionResizeHandle::SouthWest,
    SelectionResizeHandle::West,
];

#[expect(
    clippy::cast_precision_loss,
    reason = "selection coordinates and dimensions are within f32 precision"
)]
fn selection_screen_rect(
    canvas_rect: egui::Rect,
    outline: (i64, i64, u32, u32),
    zoom: f32,
) -> egui::Rect {
    let (sx, sy, sw, sh) = outline;
    let min_x = (sx as f32).mul_add(zoom, canvas_rect.min.x);
    let min_y = (sy as f32).mul_add(zoom, canvas_rect.min.y);
    let max_x = ((sx + i64::from(sw)) as f32).mul_add(zoom, canvas_rect.min.x);
    let max_y = ((sy + i64::from(sh)) as f32).mul_add(zoom, canvas_rect.min.y);
    egui::Rect::from_min_max(egui::pos2(min_x, min_y), egui::pos2(max_x, max_y))
}

/// Returns the screen-space center of `handle` on `outline`.
#[must_use]
pub(super) fn handle_center(
    canvas_rect: egui::Rect,
    outline: (i64, i64, u32, u32),
    zoom: f32,
    handle: SelectionResizeHandle,
) -> egui::Pos2 {
    let r = selection_screen_rect(canvas_rect, outline, zoom);
    match handle {
        SelectionResizeHandle::NorthWest => r.left_top(),
        SelectionResizeHandle::North => egui::pos2(r.center().x, r.top()),
        SelectionResizeHandle::NorthEast => r.right_top(),
        SelectionResizeHandle::East => egui::pos2(r.right(), r.center().y),
        SelectionResizeHandle::SouthEast => r.right_bottom(),
        SelectionResizeHandle::South => egui::pos2(r.center().x, r.bottom()),
        SelectionResizeHandle::SouthWest => r.left_bottom(),
        SelectionResizeHandle::West => egui::pos2(r.left(), r.center().y),
    }
}

/// Returns the forgiving interactive hitbox rectangle for `handle`, clamped so adjacent
/// handles on small selections do not overlap.
#[must_use]
pub(super) fn handle_hit_rect(
    canvas_rect: egui::Rect,
    outline: (i64, i64, u32, u32),
    zoom: f32,
    handle: SelectionResizeHandle,
) -> egui::Rect {
    let screen = selection_screen_rect(canvas_rect, outline, zoom);
    let hit_w = HANDLE_HIT_SIZE.min((screen.width() * 0.45).max(2.0));
    let hit_h = HANDLE_HIT_SIZE.min((screen.height() * 0.45).max(2.0));
    egui::Rect::from_center_size(
        handle_center(canvas_rect, outline, zoom, handle),
        egui::vec2(hit_w, hit_h),
    )
}

/// Returns whether `pos` hits any active selection resize handle hitbox.
#[must_use]
pub(super) fn hits_any_handle(
    canvas_rect: egui::Rect,
    outline: Option<(i64, i64, u32, u32)>,
    zoom: f32,
    pos: egui::Pos2,
) -> bool {
    let Some(outline) = outline else {
        return false;
    };
    ALL_SELECTION_HANDLES
        .into_iter()
        .any(|handle| handle_hit_rect(canvas_rect, outline, zoom, handle).contains(pos))
}

const fn handle_cursor(handle: SelectionResizeHandle) -> egui::CursorIcon {
    match handle {
        SelectionResizeHandle::NorthWest | SelectionResizeHandle::SouthEast => {
            egui::CursorIcon::ResizeNwSe
        }
        SelectionResizeHandle::NorthEast | SelectionResizeHandle::SouthWest => {
            egui::CursorIcon::ResizeNeSw
        }
        SelectionResizeHandle::North | SelectionResizeHandle::South => {
            egui::CursorIcon::ResizeVertical
        }
        SelectionResizeHandle::East | SelectionResizeHandle::West => {
            egui::CursorIcon::ResizeHorizontal
        }
    }
}

fn handle_id(ui: &egui::Ui, handle: SelectionResizeHandle) -> egui::Id {
    let tag = match handle {
        SelectionResizeHandle::NorthWest => "nw",
        SelectionResizeHandle::North => "n",
        SelectionResizeHandle::NorthEast => "ne",
        SelectionResizeHandle::East => "e",
        SelectionResizeHandle::SouthEast => "se",
        SelectionResizeHandle::South => "s",
        SelectionResizeHandle::SouthWest => "sw",
        SelectionResizeHandle::West => "w",
    };
    ui.scope_id().with(("crust_selection_resize_handle", tag))
}

/// Handles interaction for all 8 corner/edge resize handles on the active selection and
/// returns their paint records so the caller can layer handles above viewport corner reticles.
/// Handles are hidden during marquee creation or text entry and inert behind open modals.
pub(super) fn handle_selection_handles(
    ui: &egui::Ui,
    canvas_rect: egui::Rect,
    visible_clip: egui::Rect,
    state: &mut PaintAppState,
) -> Vec<SelectionHandlePaint> {
    if state.selection.is_none()
        || state.text_entry.is_some()
        || matches!(state.drag, Some(DragState::SelectMarquee { .. }))
    {
        return Vec::new();
    }
    let Some(outline) = state.selection_outline_rect() else {
        return Vec::new();
    };

    let modal_open = state.modal != ActiveModal::None;
    let mut visuals = Vec::with_capacity(ALL_SELECTION_HANDLES.len());

    for handle in ALL_SELECTION_HANDLES {
        let is_drag_handle = state
            .selection_resize_drag
            .as_ref()
            .is_some_and(|drag| drag.handle == handle);
        let center = handle_center(canvas_rect, outline, state.zoom, handle);
        let raw_hit_rect = handle_hit_rect(canvas_rect, outline, state.zoom, handle);
        let visual_rect =
            egui::Rect::from_center_size(center, egui::vec2(HANDLE_SIZE, HANDLE_SIZE));
        let is_visible = visible_clip.intersects(visual_rect);
        // Keep the active drag handle registered even after its preview leaves `visible_clip`
        // so `drag_stopped()` always fires and commits instead of sticking.
        if !is_visible && !is_drag_handle {
            continue;
        }
        let hit_rect = if is_drag_handle {
            raw_hit_rect
        } else {
            raw_hit_rect.intersect(visible_clip)
        };
        let mut hovered_or_active = false;

        if !modal_open && (is_drag_handle || hit_rect.is_positive()) {
            let response = ui.interact(
                hit_rect,
                handle_id(ui, handle),
                egui::Sense::click_and_drag(),
            );
            if response.drag_started_by(egui::PointerButton::Primary) {
                state.begin_selection_resize(handle);
            }
            let is_active = state
                .selection_resize_drag
                .as_ref()
                .is_some_and(|drag| drag.handle == handle);
            if is_active
                && response.dragged()
                && let Some((canvas_x, canvas_y)) =
                    super::resize_handles::drag_canvas_coords(&response, canvas_rect, state.zoom)
            {
                let lock_aspect = ui.input(|i| i.modifiers.shift);
                state.update_selection_resize(canvas_x, canvas_y, lock_aspect);
            }
            if is_active && response.drag_stopped() {
                state.commit_selection_resize();
            }
            let still_active = state
                .selection_resize_drag
                .as_ref()
                .is_some_and(|drag| drag.handle == handle);
            hovered_or_active = response.hovered() || still_active;
            if hovered_or_active {
                ui.ctx().set_cursor_icon(handle_cursor(handle));
            }
        }

        if is_visible {
            visuals.push(SelectionHandlePaint {
                rect: visual_rect,
                hovered_or_active,
            });
        }
    }
    visuals
}

/// Paints previously collected selection resize handles onto `painter`.
pub(super) fn paint_selection_handles(
    painter: &egui::Painter,
    handles: &[SelectionHandlePaint],
    palette: theme::ThemePalette,
) {
    for handle in handles {
        let (outer, inner) = if handle.hovered_or_active {
            (palette.accent_coral, palette.viewport)
        } else {
            (palette.spark, palette.viewport)
        };
        theme::paint_square_handle(painter, handle.rect, outer, inner);
    }
}
