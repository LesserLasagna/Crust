//! Central canvas viewport, pointer/drag input, and surrounding click-outside commit.

use crust_core::Tool;
use eframe::egui;

use super::{PaintApp, pixel_grid, resize_handles, selection_handles};
use crate::state::{ActiveModal, PointerButton};
use crate::theme;

impl PaintApp {
    /// Returns whether `Shift` was held on the pointer-release event that stopped the drag.
    fn drag_stop_shift(response: &egui::Response, fallback: bool) -> bool {
        let stopped_button = [egui::PointerButton::Primary, egui::PointerButton::Secondary]
            .into_iter()
            .find(|&button| response.drag_stopped_by(button));
        let Some(button) = stopped_button else {
            return fallback;
        };
        response.ctx.input(|i| {
            i.events
                .iter()
                .rev()
                .find_map(|event| match event {
                    egui::Event::PointerButton {
                        button: event_button,
                        pressed: false,
                        modifiers,
                        ..
                    } if *event_button == button => Some(modifiers.shift),
                    _ => None,
                })
                .unwrap_or(fallback)
        })
    }

    pub(super) fn handle_viewport_pointer(&mut self, response: &egui::Response, rect: egui::Rect) {
        if self.state.modal != ActiveModal::None
            || self.state.resize_drag.is_some()
            || self.state.selection_resize_drag.is_some()
        {
            return;
        }
        if let Some(pos) = response.interact_pointer_pos()
            && selection_handles::hits_any_handle(
                rect,
                self.state.selection_outline_rect(),
                self.state.zoom,
                pos,
            )
        {
            return;
        }
        let shift = response.ctx.input(|i| i.modifiers.shift);
        let drag_stopped = response.drag_stopped();
        let active_shift = if drag_stopped {
            Self::drag_stop_shift(response, shift)
        } else {
            shift
        };
        if self.state.set_shape_constraint(active_shift) {
            response.ctx.request_repaint();
        }
        let point = response
            .hover_pos()
            .or_else(|| response.interact_pointer_pos())
            .and_then(|pos| {
                let rel = pos - rect.min;
                self.state.canvas_point_from_offset(rel.x, rel.y)
            });
        self.state.set_cursor_pos(point);

        let press_point = response
            .ctx
            .input(|i| i.pointer.press_origin())
            .and_then(|pos| {
                let rel = pos - rect.min;
                self.state.canvas_point_from_offset(rel.x, rel.y)
            });

        if response.drag_started_by(egui::PointerButton::Primary)
            && let Some(start_p) = press_point.or(point)
        {
            self.state.begin_stroke(start_p, PointerButton::Primary);
            if let Some(cur_p) = point
                && cur_p != start_p
            {
                self.state.continue_stroke(cur_p);
            }
        } else if let Some(p) = point {
            if response.clicked_by(egui::PointerButton::Primary) {
                if self.state.tool == Tool::Select {
                    if !self.state.selection_contains(p) {
                        self.state.commit_floating_selection();
                    }
                } else {
                    self.state.begin_stroke(p, PointerButton::Primary);
                    self.state.end_stroke();
                }
            } else if response.drag_started_by(egui::PointerButton::Secondary) {
                self.state.begin_stroke(p, PointerButton::Secondary);
            } else if response.clicked_by(egui::PointerButton::Secondary) {
                self.state.begin_stroke(p, PointerButton::Secondary);
                self.state.end_stroke();
            } else if response.dragged() {
                self.state.continue_stroke(p);
            }
        }
        if drag_stopped {
            self.state.end_stroke();
            let _ = self.state.set_shape_constraint(shift);
        }
    }

    fn commit_floating_on_surrounding_click(
        &mut self,
        bg_response: &egui::Response,
        canvas_rect: Option<egui::Rect>,
    ) {
        if self.state.modal == ActiveModal::None
            && self
                .state
                .selection
                .as_ref()
                .is_some_and(|s| s.floating.is_some())
            && self.state.drag.is_none()
            && self.state.selection_resize_drag.is_none()
            && bg_response.clicked_by(egui::PointerButton::Primary)
            && let Some(rect) = canvas_rect
            && let Some(pos) = bg_response.interact_pointer_pos()
            && !rect.contains(pos)
            && !resize_handles::hits_any_handle(rect, pos)
            && !selection_handles::hits_any_handle(
                rect,
                self.state.selection_outline_rect(),
                self.state.zoom,
                pos,
            )
        {
            self.state.commit_floating_selection();
        }
    }

    pub(super) fn ui_viewport(&mut self, ui: &mut egui::Ui) {
        let palette = theme::active_palette(ui.ctx());
        egui::CentralPanel::default()
            .frame(palette.viewport_panel_frame())
            .show(ui, |ui| {
                let viewport_rect = ui.max_rect();
                let bg_response = ui.interact(
                    viewport_rect,
                    ui.scope_id().with("crust_viewport_bg"),
                    egui::Sense::click(),
                );
                let mut canvas_rect = None;
                let scroll_out = egui::ScrollArea::both().show(ui, |ui| {
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "canvas dimensions are <= 16_384 and fit exactly in f32"
                    )]
                    let canvas_size = egui::vec2(
                        self.state.canvas.width() as f32 * self.state.zoom,
                        self.state.canvas.height() as f32 * self.state.zoom,
                    );
                    let outer_size = canvas_size
                        + egui::vec2(
                            resize_handles::SCROLL_HANDLE_MARGIN,
                            resize_handles::SCROLL_HANDLE_MARGIN,
                        );
                    let (outer_rect, _) = ui.allocate_exact_size(outer_size, egui::Sense::hover());
                    let rect = egui::Rect::from_min_size(outer_rect.min, canvas_size);
                    let response = ui.interact(
                        rect,
                        ui.scope_id().with("crust_canvas_viewport"),
                        egui::Sense::click_and_drag(),
                    );
                    self.canvas_rect = Some(rect);
                    canvas_rect = Some(rect);

                    let painter = ui.painter_at(rect);
                    let ctx = ui.ctx().clone();
                    let checker_id = self.checker_texture(&ctx).id();
                    let uv = egui::Rect::from_min_max(
                        egui::pos2(0.0, 0.0),
                        (rect.size() / 16.0).to_pos2(),
                    );
                    painter.image(checker_id, rect, uv, egui::Color32::WHITE);

                    if let Some(tex) = &self.texture {
                        painter.image(
                            tex.id(),
                            rect,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                    }
                    if self.state.pixel_grid_visible() {
                        pixel_grid::paint_pixel_grid(
                            &painter,
                            rect,
                            self.state.zoom,
                            self.state.canvas.width(),
                            self.state.canvas.height(),
                        );
                    }
                    ui.painter().rect_stroke(
                        rect,
                        0.0,
                        palette.hairline_stroke(),
                        egui::StrokeKind::Outside,
                    );

                    self.paint_selection_outline(&painter, rect);
                    self.paint_history_flash(&painter, rect);
                    // Register canvas resize handles inside ScrollArea; selection handles are
                    // registered and painted after ScrollArea so visible grips beat both canvas
                    // resize handles and overlapping floating scrollbars.
                    resize_handles::draw_and_handle_resize_handles(ui, rect, &mut self.state);
                    if self.texture_error.is_none() {
                        self.handle_viewport_pointer(&response, rect);
                    }
                });
                let handle_clip = ui.clip_rect().intersect(
                    scroll_out
                        .inner_rect
                        .expand(selection_handles::HANDLE_SIZE * 0.5),
                );
                let selection_handle_visuals = canvas_rect.map_or_else(Vec::new, |rect| {
                    selection_handles::handle_selection_handles(
                        ui,
                        rect,
                        handle_clip,
                        &mut self.state,
                    )
                });
                paint_viewport_overlays(
                    ui,
                    viewport_rect,
                    handle_clip,
                    canvas_rect,
                    &selection_handle_visuals,
                    palette,
                );
                self.commit_floating_on_surrounding_click(&bg_response, canvas_rect);
                if self.texture.is_none()
                    && let Some(err) = &self.texture_error
                {
                    paint_texture_error(ui, viewport_rect, palette, err);
                }
            });
    }
}

fn paint_viewport_overlays(
    ui: &egui::Ui,
    viewport_rect: egui::Rect,
    handle_clip: egui::Rect,
    canvas_rect: Option<egui::Rect>,
    selection_handles: &[selection_handles::SelectionHandlePaint],
    palette: theme::ThemePalette,
) {
    if palette.use_corner_brackets
        && let Some(rect) = canvas_rect
    {
        // Paint after ScrollArea so its post-pass clip does not trim the 1px L-reticles
        // on initial scroll, while bounding them to the viewport margin.
        let bracket_painter = ui.painter().with_clip_rect(
            ui.clip_rect()
                .intersect(viewport_rect.expand(theme::HAIRLINE_WIDTH)),
        );
        theme::paint_corner_brackets(
            &bracket_painter,
            rect.expand(theme::HAIRLINE_WIDTH),
            8.0,
            palette.spark,
        );
    }
    if !selection_handles.is_empty() {
        let handle_painter = ui.painter().with_clip_rect(handle_clip);
        selection_handles::paint_selection_handles(&handle_painter, selection_handles, palette);
    }
}

fn paint_texture_error(
    ui: &egui::Ui,
    viewport_rect: egui::Rect,
    palette: theme::ThemePalette,
    err: &str,
) {
    let wrap_width = (viewport_rect.width() - 24.0).max(1.0);
    let galley = ui.painter().layout(
        err.to_owned(),
        egui::FontId::proportional(14.0),
        palette.status_error,
        wrap_width,
    );
    let pos = egui::pos2(
        galley.size().x.mul_add(-0.5, viewport_rect.center().x),
        galley.size().y.mul_add(-0.5, viewport_rect.center().y),
    );
    let bg_rect = egui::Rect::from_min_size(pos, galley.size()).expand(8.0);
    let vp_painter = ui.painter_at(viewport_rect);
    vp_painter.rect_filled(bg_rect, palette.radius_frame, palette.panel);
    vp_painter.rect_stroke(
        bg_rect,
        palette.radius_frame,
        palette.hairline_stroke(),
        egui::StrokeKind::Outside,
    );
    vp_painter.galley(pos, galley, palette.status_error);
}
