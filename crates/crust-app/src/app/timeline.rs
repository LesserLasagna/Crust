//! Miniature history timeline strip and undo/redo change highlight for [`PaintApp`].

use std::ops::Range;

use eframe::egui;

use super::PaintApp;
use super::chrome::{compact_labeled_chip_button, mono};
use crate::state::ActiveModal;
use crate::theme;

/// Maximum number of timeline tiles shown around the cursor.
const MAX_TILES: usize = 12;
/// Longer side of a generated thumbnail texture in pixels.
const THUMB_SIDE: u32 = 48;
/// Screen size of one timeline tile.
const TILE_SIZE: egui::Vec2 = egui::vec2(64.0, 54.0);
/// Screen area reserved for the thumbnail inside a tile.
const THUMB_AREA: egui::Vec2 = egui::vec2(56.0, 34.0);

/// Thumbnail textures of the retained snapshots shown by the timeline strip.
#[derive(Default)]
pub(super) struct TimelineThumbs {
    /// History revision the textures were built for.
    revision: Option<u64>,
    /// Timeline state index and its texture (the live state has none).
    tiles: Vec<(usize, egui::TextureHandle)>,
    /// Thumbnail of the committed live canvas, without drafts or drag previews.
    current: Option<egui::TextureHandle>,
    /// Whether the canvas changed since `current` was built.
    current_stale: bool,
    /// How many times `current` was built, so tests can tell a rebuild from a wait.
    #[cfg(test)]
    current_builds: usize,
}

impl TimelineThumbs {
    fn texture(&self, index: usize) -> Option<&egui::TextureHandle> {
        self.tiles
            .iter()
            .find_map(|(tile, texture)| (*tile == index).then_some(texture))
    }
}

/// Builds the thumbnail image of `canvas` for a timeline tile.
fn thumbnail_image(canvas: &crust_core::Canvas) -> egui::ColorImage {
    let thumb = canvas.thumbnail(THUMB_SIDE);
    let size = [
        usize::try_from(thumb.width()).unwrap_or(1),
        usize::try_from(thumb.height()).unwrap_or(1),
    ];
    egui::ColorImage::from_rgba_unmultiplied(size, thumb.as_rgba())
}

/// Fits `size` inside `area` around its center, keeping the aspect ratio.
fn fit_rect(area: egui::Rect, size: egui::Vec2) -> egui::Rect {
    let scale = (area.width() / size.x.max(1.0)).min(area.height() / size.y.max(1.0));
    egui::Rect::from_center_size(area.center(), size.max(egui::Vec2::splat(1.0)) * scale)
}

/// What one timeline tile shows.
struct Tile<'a> {
    /// One-based position in the timeline, used for the accessible name.
    number: usize,
    title: &'static str,
    texture: Option<&'a egui::TextureHandle>,
    checker_id: egui::TextureId,
    current: bool,
    redoable: bool,
}

fn paint_tile(ui: &mut egui::Ui, tile: &Tile<'_>, enabled: bool) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(TILE_SIZE, sense);
    let (fill, border, text) = if tile.current {
        (theme::PANEL, theme::SPARK, theme::TEXT)
    } else if resp.has_focus() && enabled {
        (theme::SURFACE_HOVER, theme::ACCENT_LAVENDER, theme::TEXT)
    } else if resp.hovered() && enabled {
        (theme::SURFACE_HOVER, theme::BORDER_VIOLET, theme::TEXT)
    } else {
        (theme::VIEWPORT, theme::BORDER_SUBTLE, theme::TEXT_SECONDARY)
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, theme::RADIUS_FRAME, fill);
    painter.rect_stroke(
        rect,
        theme::RADIUS_FRAME,
        egui::Stroke::new(theme::HAIRLINE_WIDTH, border),
        egui::StrokeKind::Inside,
    );
    if let Some(texture) = tile.texture {
        let area = egui::Rect::from_center_size(
            egui::pos2(rect.center().x, rect.min.y + 4.0 + THUMB_AREA.y / 2.0),
            THUMB_AREA,
        );
        let img_rect = fit_rect(area, texture.resolution_vec2());
        let checker_uv =
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), (img_rect.size() / 8.0).to_pos2());
        painter.image(tile.checker_id, img_rect, checker_uv, egui::Color32::WHITE);
        painter.image(
            texture.id(),
            img_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        if tile.redoable {
            let scrim = egui::Color32::from_rgba_unmultiplied(fill.r(), fill.g(), fill.b(), 159);
            painter.rect_filled(img_rect, 0.0, scrim);
        }
    }
    let galley = painter.layout(
        tile.title.to_owned(),
        egui::FontId::monospace(9.5),
        text.gamma_multiply(if tile.redoable { 0.6 } else { 1.0 }),
        f32::INFINITY,
    );
    let text_pos = egui::pos2(
        (rect.center().x - galley.size().x / 2.0).max(rect.min.x + 3.0),
        rect.max.y - 3.0 - galley.size().y,
    );
    painter.galley(text_pos, galley, text);

    resp.widget_info(|| {
        let name = format!("History {}: {}", tile.number, tile.title);
        egui::WidgetInfo::selected(egui::Role::Button, enabled, tile.current, name)
    });
    resp.on_hover_ui(|ui| {
        let prefix = if tile.current {
            "Current state"
        } else if tile.redoable {
            "Redo to"
        } else {
            "Undo to"
        };
        ui.label(format!("{prefix}: {}", tile.title));
    })
}

impl PaintApp {
    /// Rebuilds the snapshot thumbnails when history changed, returning whether it did.
    fn sync_timeline_thumbs(&mut self, ctx: &egui::Context, window: Range<usize>) -> bool {
        let revision = Some(self.state.history.revision());
        if self.timeline_thumbs.revision == revision {
            return false;
        }
        let cursor = self.state.history.cursor();
        let history = &self.state.history;
        let canvas = &self.state.canvas;
        self.timeline_thumbs.tiles = window
            .filter(|index| *index != cursor)
            .filter_map(|index| {
                let image = thumbnail_image(history.state_canvas(index, canvas)?);
                let name = format!("crust_history_{index}");
                Some((
                    index,
                    ctx.load_texture(name, image, egui::TextureOptions::NEAREST),
                ))
            })
            .collect();
        self.timeline_thumbs.revision = revision;
        // The previous current thumbnail stays until the canvas settles: a stroke
        // adds its history state when it starts, not when it ends.
        self.timeline_thumbs.current_stale = true;
        true
    }

    /// Rebuilds the current-state thumbnail from committed pixels when the canvas
    /// changed. While a stroke or drag is in progress the rebuild waits for its
    /// end instead of running on every frame.
    fn sync_current_thumb(&mut self, ctx: &egui::Context, canvas_refreshed: bool) {
        self.timeline_thumbs.current_stale |= canvas_refreshed;
        let missing = self.timeline_thumbs.current.is_none();
        let settled = self.state.drag.is_none();
        if !(missing || self.timeline_thumbs.current_stale && settled) {
            return;
        }
        self.timeline_thumbs.current_stale = !settled;
        #[cfg(test)]
        {
            self.timeline_thumbs.current_builds += 1;
        }
        let image = thumbnail_image(self.state.committed_canvas());
        match &mut self.timeline_thumbs.current {
            Some(handle) => handle.set(image, egui::TextureOptions::NEAREST),
            None => {
                self.timeline_thumbs.current = Some(ctx.load_texture(
                    "crust_history_current",
                    image,
                    egui::TextureOptions::NEAREST,
                ));
            }
        }
    }

    /// Renders the miniature history timeline strip above the status bar.
    pub(super) fn ui_history_timeline(&mut self, ui: &mut egui::Ui, canvas_refreshed: bool) {
        if !self.state.show_history_timeline {
            self.timeline_thumbs = TimelineThumbs::default();
            return;
        }
        let window = self.state.history_timeline_window(MAX_TILES);
        // Follow the cursor when history moves, without fighting manual scrolling.
        // The revision, not the index: at capacity a new edit keeps the same cursor index.
        let reveal = self.sync_timeline_thumbs(ui.ctx(), window.clone());
        self.sync_current_thumb(ui.ctx(), canvas_refreshed);
        let cursor = self.state.history.cursor();
        let total = self.state.history.state_count();
        let enabled = self.state.modal == ActiveModal::None;
        let checker_id = self.checker_texture(ui.ctx()).id();
        let mut jump = None;
        let mut collapse = false;
        egui::Panel::bottom("history_timeline")
            .show_separator_line(false)
            .frame(theme::ground_panel_frame())
            .show(ui, |ui| {
                // Keep the collapse control pinned outside the horizontal scroll area
                // while keeping the scroll area top-aligned so tile Y positions stay stable.
                let collapse_reserve = 22.0 + ui.spacing().item_spacing.x;
                let scroll_width = (ui.available_width() - collapse_reserve).max(0.0);
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(scroll_width, TILE_SIZE.y),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::ScrollArea::horizontal()
                                .id_salt("history_timeline_scroll")
                                .max_width(scroll_width)
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        ui.label(mono("TIMELINE", 10.5, theme::SPARK).strong());
                                        ui.label(mono(
                                            format!("{}/{total}", cursor + 1),
                                            10.5,
                                            theme::TEXT_SECONDARY,
                                        ));
                                        for index in window {
                                            let tile = Tile {
                                                number: index + 1,
                                                title: self.state.history_state_title(index),
                                                texture: if index == cursor {
                                                    self.timeline_thumbs.current.as_ref()
                                                } else {
                                                    self.timeline_thumbs.texture(index)
                                                },
                                                checker_id,
                                                current: index == cursor,
                                                redoable: index > cursor,
                                            };
                                            let resp = paint_tile(ui, &tile, enabled);
                                            if reveal && index == cursor {
                                                resp.scroll_to_me(None);
                                            }
                                            if resp.clicked() {
                                                // Keep Ctrl+Z / Ctrl+Y working right after a jump.
                                                resp.surrender_focus();
                                                jump = Some(index);
                                            }
                                        }
                                    });
                                });
                        },
                    );
                    ui.vertical(|ui| {
                        ui.add_space((TILE_SIZE.y - 22.0) * 0.5);
                        let collapse_resp = compact_labeled_chip_button(
                            ui,
                            egui::vec2(22.0, 22.0),
                            enabled,
                            None,
                            "▾",
                            "Collapse History Timeline",
                            "Hide history timeline",
                        );
                        if collapse_resp.clicked() {
                            collapse_resp.surrender_focus();
                            collapse = true;
                        }
                    });
                });
            });
        if collapse {
            self.state.toggle_history_timeline();
        } else if let Some(index) = jump {
            let _ = self.state.jump_to_history_state(index);
            // Upload the restored pixels before the viewport paints this frame. The tiles
            // were already laid out; their thumbnails follow the new revision next frame.
            let _ = self.sync_texture(ui.ctx());
        }
    }

    /// Outlines the canvas region changed by the latest history move while it fades.
    pub(super) fn paint_history_flash(&mut self, painter: &egui::Painter, rect: egui::Rect) {
        let now = painter.ctx().input(|i| i.time);
        let Some(((x, y, width, height), opacity)) = self.state.history_flash_at(now) else {
            return;
        };
        let zoom = self.state.zoom;
        #[expect(
            clippy::cast_precision_loss,
            reason = "canvas coordinates fit within f32 precision"
        )]
        let to_screen =
            |px: u32, py: u32| rect.min + egui::vec2(px as f32 * zoom, py as f32 * zoom);
        let area = egui::Rect::from_min_max(
            to_screen(x, y),
            to_screen(x.saturating_add(width), y.saturating_add(height)),
        );
        painter.rect_filled(area, 0.0, theme::SPARK.gamma_multiply(0.18 * opacity));
        painter.rect_stroke(
            area,
            0.0,
            egui::Stroke::new(2.0, theme::SPARK.gamma_multiply(opacity)),
            egui::StrokeKind::Inside,
        );
        painter.ctx().request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use crust_core::{Point, Tool};
    use eframe::egui;

    use crate::app::PaintApp;
    use crate::state::PointerButton;

    fn frame(ctx: &egui::Context, app: &mut PaintApp) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1024.0, 768.0),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| app.render_ui(ui));
        output.textures_delta.clear();
    }

    fn dot(app: &mut PaintApp, x: i32) {
        app.state.set_tool(Tool::Pencil);
        app.state
            .begin_stroke(Point::new(x, 0), PointerButton::Primary);
        app.state.end_stroke();
    }

    fn cached(app: &PaintApp) -> Vec<usize> {
        app.timeline_thumbs
            .tiles
            .iter()
            .map(|tile| tile.0)
            .collect()
    }

    #[test]
    fn thumbnail_cache_follows_history_and_is_dropped_when_the_strip_is_hidden() {
        let ctx = egui::Context::default();
        let mut app = PaintApp::new();
        frame(&ctx, &mut app);
        assert!(cached(&app).is_empty());
        assert!(app.timeline_thumbs.current.is_some());

        dot(&mut app, 0);
        dot(&mut app, 1);
        frame(&ctx, &mut app);
        // Every state except the live one has a snapshot thumbnail.
        assert_eq!(cached(&app), [0, 1]);
        let built = app.timeline_thumbs.revision;
        frame(&ctx, &mut app);
        assert_eq!(app.timeline_thumbs.revision, built);

        assert!(app.state.undo());
        frame(&ctx, &mut app);
        assert_eq!(cached(&app), [0, 2]);
        assert_ne!(app.timeline_thumbs.revision, built);
        assert_eq!(
            app.timeline_thumbs.revision,
            Some(app.state.history.revision())
        );

        app.state.toggle_history_timeline();
        frame(&ctx, &mut app);
        assert!(cached(&app).is_empty());
        assert!(app.timeline_thumbs.current.is_none());
        assert_eq!(app.timeline_thumbs.revision, None);
    }

    #[test]
    fn current_thumbnail_waits_for_the_end_of_a_stroke() {
        let ctx = egui::Context::default();
        let mut app = PaintApp::new();
        frame(&ctx, &mut app);
        frame(&ctx, &mut app);
        let built = app.timeline_thumbs.current_builds;
        assert_eq!(built, 1);

        // A stroke adds its history state when it starts and repaints the canvas
        // on every frame, yet the previous thumbnail is kept until it ends.
        app.state.set_tool(Tool::Pencil);
        app.state
            .begin_stroke(Point::new(0, 0), PointerButton::Primary);
        for x in 1..4 {
            app.state.continue_stroke(Point::new(x, 0));
            frame(&ctx, &mut app);
            assert_eq!(app.timeline_thumbs.current_builds, built);
            assert!(app.timeline_thumbs.current_stale);
        }
        assert_eq!(cached(&app), [0]);

        // Ending the stroke rebuilds it once, and idle frames do not rebuild it.
        app.state.end_stroke();
        frame(&ctx, &mut app);
        assert_eq!(app.timeline_thumbs.current_builds, built + 1);
        assert!(!app.timeline_thumbs.current_stale);
        frame(&ctx, &mut app);
        assert_eq!(app.timeline_thumbs.current_builds, built + 1);

        // Undo is not a drag: the thumbnail follows on the next frame.
        assert!(app.state.undo());
        frame(&ctx, &mut app);
        assert_eq!(app.timeline_thumbs.current_builds, built + 2);
    }

    fn frame_sized(
        ctx: &egui::Context,
        app: &mut PaintApp,
        size: egui::Vec2,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size)),
            events,
            ..Default::default()
        };
        ctx.run_ui(input, |ui| app.render_ui(ui))
    }

    fn uploaded_color_image(
        output: &egui::FullOutput,
        id: egui::TextureId,
    ) -> Option<&egui::ColorImage> {
        output.textures_delta.set.iter().find_map(|(tid, deltas)| {
            (*tid == id).then_some(deltas.last()?).map(|delta| {
                let egui::ImageData::Color(image) = &delta.image;
                image.as_ref()
            })
        })
    }

    fn find_text_center(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<egui::Pos2> {
        find_text_pos_and_clip(shapes, needle).map(|(pos, _)| pos)
    }

    fn find_text_pos_and_clip(
        shapes: &[egui::epaint::ClippedShape],
        needle: &str,
    ) -> Option<(egui::Pos2, egui::Rect)> {
        shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if text.galley.text() == needle => Some((
                egui::Rect::from_min_size(text.pos, text.galley.size()).center(),
                clipped.clip_rect,
            )),
            _ => None,
        })
    }

    fn frame_at(
        ctx: &egui::Context,
        app: &mut PaintApp,
        size: egui::Vec2,
        time: f64,
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size)),
            time: Some(time),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| app.render_ui(ui));
        output.textures_delta.clear();
        output
    }

    #[test]
    fn timeline_scrolls_current_tile_into_view_when_history_moves() {
        let ctx = egui::Context::default();
        let size = egui::vec2(320.0, 600.0);
        let mut app = PaintApp::new();
        let mut time = 0.0;
        let _ = frame_at(&ctx, &mut app, size, time);

        // Push enough edits to overflow the narrow 320 pt horizontal timeline strip.
        for x in 0..10 {
            dot(&mut app, x);
        }
        // Advance time over a few frames so egui applies and settles scroll_to_me.
        let mut out_end = frame_at(&ctx, &mut app, size, time);
        for _ in 0..5 {
            time += 0.1;
            out_end = frame_at(&ctx, &mut app, size, time);
        }
        let start_after_edits = find_text_pos_and_clip(&out_end.shapes, "Start");
        let (last_pos, last_clip) = out_end
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if text.galley.text() == "Pencil" => Some((
                    egui::Rect::from_min_size(text.pos, text.galley.size()).center(),
                    clipped.clip_rect,
                )),
                _ => None,
            })
            .next_back()
            .expect("latest Pencil tile laid out");
        assert!(
            last_pos.x >= last_clip.left() && last_pos.x <= last_clip.right(),
            "latest tile {last_pos:?} should be inside clip {last_clip:?}"
        );
        assert!(
            start_after_edits.is_none_or(|(pos, clip)| pos.x < clip.left()),
            "expected Start to be scrolled left past clip, got {start_after_edits:?}"
        );

        // Jumping back to Start reveals it inside the visible strip again.
        assert!(app.state.jump_to_history_state(0));
        let mut out_start = frame_at(&ctx, &mut app, size, time);
        for _ in 0..5 {
            time += 0.1;
            out_start = frame_at(&ctx, &mut app, size, time);
        }
        let (start_pos, start_clip) =
            find_text_pos_and_clip(&out_start.shapes, "Start").expect("Start visible");
        assert!(
            start_pos.x >= start_clip.left() && start_pos.x <= start_clip.right(),
            "Start tile {start_pos:?} should be inside clip {start_clip:?}"
        );
    }

    #[test]
    fn current_thumbnail_renders_committed_pixels_during_floating_selection() {
        let ctx = egui::Context::default();
        let size = egui::vec2(1024.0, 768.0);
        let mut app = PaintApp::new();
        app.state.canvas = crust_core::Canvas::new(8, 8, crust_core::Color::WHITE).unwrap();
        app.state.texture_dirty = true;
        dot(&mut app, 0);
        let mut init = frame_sized(&ctx, &mut app, size, vec![]);
        init.textures_delta.clear();

        // Lift and move a floating selection; drag is finished (settled), yet uncommitted.
        app.state.set_tool(Tool::Select);
        app.state
            .begin_stroke(Point::new(0, 0), PointerButton::Primary);
        app.state.continue_stroke(Point::new(1, 1));
        app.state.end_stroke();
        app.state
            .begin_stroke(Point::new(0, 0), PointerButton::Primary);
        app.state.continue_stroke(Point::new(4, 4));
        app.state.end_stroke();
        assert!(app.state.drag.is_none());
        assert_ne!(
            app.state.canvas.as_rgba(),
            app.state.committed_canvas().as_rgba()
        );

        let expected = super::thumbnail_image(app.state.committed_canvas());
        let uncommitted = super::thumbnail_image(&app.state.canvas);
        assert_ne!(expected.pixels(), uncommitted.pixels());

        let mut out = frame_sized(&ctx, &mut app, size, vec![]);
        let thumb_id = app
            .timeline_thumbs
            .current
            .as_ref()
            .expect("current thumb exists")
            .id();
        let uploaded =
            uploaded_color_image(&out, thumb_id).expect("current thumb texture re-uploaded");
        assert_eq!(uploaded.pixels(), expected.pixels());
        out.textures_delta.clear();
    }

    #[test]
    fn clicking_a_timeline_tile_uploads_restored_texture_in_the_same_frame() {
        let ctx = egui::Context::default();
        let size = egui::vec2(1024.0, 768.0);
        let mut app = PaintApp::new();
        app.state.canvas = crust_core::Canvas::new(8, 8, crust_core::Color::WHITE).unwrap();
        app.state.primary_color = crust_core::Color::BLACK;
        app.state.texture_dirty = true;
        dot(&mut app, 0);
        let mut initial = frame_sized(&ctx, &mut app, size, vec![]);
        initial.textures_delta.clear();
        assert!(!app.state.texture_dirty);
        assert_eq!(app.state.history.cursor(), 1);
        assert_eq!(
            app.state.canvas.get_pixel(0, 0),
            Some(crust_core::Color::BLACK)
        );

        let start_center = find_text_center(&initial.shapes, "Start").expect("Start tile visible");
        let button = |pressed| egui::Event::PointerButton {
            pos: start_center,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut down = frame_sized(
            &ctx,
            &mut app,
            size,
            vec![egui::Event::PointerMoved(start_center), button(true)],
        );
        down.textures_delta.clear();
        let mut up = frame_sized(&ctx, &mut app, size, vec![button(false)]);

        // The jump, texture clear, and GPU upload of the white Start canvas all happen now.
        assert_eq!(app.state.history.cursor(), 0);
        assert!(!app.state.texture_dirty);
        assert_eq!(
            app.state.canvas.get_pixel(0, 0),
            Some(crust_core::Color::WHITE)
        );
        let canvas_id = app.texture.as_ref().expect("canvas texture exists").id();
        let uploaded =
            uploaded_color_image(&up, canvas_id).expect("canvas texture uploaded same frame");
        assert_eq!(uploaded.pixels()[0], egui::Color32::WHITE);
        up.textures_delta.clear();
    }

    #[test]
    fn collapse_button_stays_visible_when_timeline_overflows_and_hides_strip() {
        let ctx = egui::Context::default();
        let size = egui::vec2(320.0, 600.0);
        let mut app = PaintApp::new();
        for x in 0..10 {
            dot(&mut app, x);
        }
        let mut initial = frame_sized(&ctx, &mut app, size, vec![]);
        initial.textures_delta.clear();
        let (btn_pos, btn_clip) =
            find_text_pos_and_clip(&initial.shapes, "▾").expect("strip collapse button visible");
        assert!(
            btn_pos.x >= btn_clip.left()
                && btn_pos.x <= btn_clip.right()
                && btn_pos.y >= btn_clip.top()
                && btn_pos.y <= btn_clip.bottom(),
            "collapse button {btn_pos:?} must stay inside clip {btn_clip:?}"
        );

        let button = |pressed| egui::Event::PointerButton {
            pos: btn_pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut down = frame_sized(
            &ctx,
            &mut app,
            size,
            vec![egui::Event::PointerMoved(btn_pos), button(true)],
        );
        down.textures_delta.clear();
        let mut up = frame_sized(&ctx, &mut app, size, vec![button(false)]);
        up.textures_delta.clear();
        assert!(!app.state.show_history_timeline);

        let mut after = frame_sized(&ctx, &mut app, size, vec![]);
        after.textures_delta.clear();
        assert!(cached(&app).is_empty());
        assert!(app.timeline_thumbs.current.is_none());
        assert_eq!(app.timeline_thumbs.revision, None);
    }

    fn assert_nearest_deltas(
        output: &egui::FullOutput,
        ids: &[egui::TextureId],
        label: &str,
    ) -> usize {
        let mut checked = 0;
        for (tid, deltas) in &output.textures_delta.set {
            if ids.contains(tid) {
                for delta in deltas {
                    assert_eq!(
                        delta.options.magnification,
                        egui::TextureFilter::Nearest,
                        "{label}: magnification must be Nearest for {tid:?}"
                    );
                    assert_eq!(
                        delta.options.minification,
                        egui::TextureFilter::Nearest,
                        "{label}: minification must be Nearest for {tid:?}"
                    );
                    checked += 1;
                }
            }
        }
        checked
    }

    #[test]
    fn timeline_thumbnails_use_nearest_filtering() {
        let ctx = egui::Context::default();
        let size = egui::vec2(1024.0, 768.0);
        let mut app = PaintApp::new();

        // Initial load builds `crust_history_current` via `ctx.load_texture`.
        let mut first = frame_sized(&ctx, &mut app, size, vec![]);
        let current_id = app
            .timeline_thumbs
            .current
            .as_ref()
            .expect("current thumb loaded")
            .id();
        assert!(assert_nearest_deltas(&first, &[current_id], "initial current") >= 1);
        first.textures_delta.clear();

        // A committed stroke builds a snapshot tile via `ctx.load_texture` and updates
        // `crust_history_current` via `handle.set`.
        dot(&mut app, 0);
        let mut second = frame_sized(&ctx, &mut app, size, vec![]);
        let mut ids: Vec<egui::TextureId> = app
            .timeline_thumbs
            .tiles
            .iter()
            .map(|(_, h)| h.id())
            .collect();
        assert!(!ids.is_empty(), "expected snapshot tile texture");
        let snapshot_checked = assert_nearest_deltas(&second, &ids, "snapshot tile");
        assert!(snapshot_checked >= ids.len());

        ids.push(current_id);
        assert!(assert_nearest_deltas(&second, &[current_id], "updated current") >= 1);
        second.textures_delta.clear();
    }

    #[test]
    fn timeline_tile_paints_checkerboard_behind_thumbnail() {
        let ctx = egui::Context::default();
        let size = egui::vec2(1024.0, 768.0);
        let mut app = PaintApp::new();
        let mut out = frame_sized(&ctx, &mut app, size, vec![]);

        let checker_id = app
            .checker_texture
            .as_ref()
            .expect("checker texture created")
            .id();
        let thumb_id = app
            .timeline_thumbs
            .current
            .as_ref()
            .expect("current thumb created")
            .id();

        let thumb_mesh = out
            .shapes
            .iter()
            .enumerate()
            .find_map(|(idx, clipped)| match &clipped.shape {
                egui::Shape::Mesh(mesh) if mesh.texture_id == thumb_id => {
                    Some((idx, mesh.calc_bounds()))
                }
                _ => None,
            })
            .expect("thumbnail mesh painted");

        let checker_mesh_idx = out
            .shapes
            .iter()
            .enumerate()
            .find_map(|(idx, clipped)| match &clipped.shape {
                egui::Shape::Mesh(mesh)
                    if mesh.texture_id == checker_id && mesh.calc_bounds() == thumb_mesh.1 =>
                {
                    Some(idx)
                }
                _ => None,
            })
            .expect("checkerboard mesh painted at thumbnail bounds");

        assert!(
            checker_mesh_idx < thumb_mesh.0,
            "checkerboard ({checker_mesh_idx}) must draw behind thumbnail ({})",
            thumb_mesh.0
        );
        out.textures_delta.clear();
    }

    fn assert_tile_scrim(
        shapes: &[egui::epaint::ClippedShape],
        checker_id: egui::TextureId,
        thumb_id: egui::TextureId,
        expected_scrim: Option<egui::Color32>,
    ) {
        let (thumb_idx, img_rect) = shapes
            .iter()
            .enumerate()
            .find_map(|(idx, clipped)| match &clipped.shape {
                egui::Shape::Mesh(mesh) if mesh.texture_id == thumb_id => {
                    assert!(
                        mesh.vertices
                            .iter()
                            .all(|v| v.color == egui::Color32::WHITE),
                        "thumbnail mesh must use Color32::WHITE tint"
                    );
                    Some((idx, mesh.calc_bounds()))
                }
                _ => None,
            })
            .expect("thumbnail mesh painted");

        let checker_idx = shapes
            .iter()
            .enumerate()
            .find_map(|(idx, clipped)| match &clipped.shape {
                egui::Shape::Mesh(mesh)
                    if mesh.texture_id == checker_id && mesh.calc_bounds() == img_rect =>
                {
                    assert!(
                        mesh.vertices
                            .iter()
                            .all(|v| v.color == egui::Color32::WHITE),
                        "checkerboard mesh must use Color32::WHITE tint"
                    );
                    Some(idx)
                }
                _ => None,
            })
            .expect("checkerboard mesh painted at thumbnail bounds");
        assert!(checker_idx < thumb_idx);

        let scrim = shapes
            .iter()
            .enumerate()
            .find_map(|(idx, clipped)| match &clipped.shape {
                egui::Shape::Rect(rect)
                    if rect.rect == img_rect && rect.fill != egui::Color32::TRANSPARENT =>
                {
                    Some((idx, rect.fill))
                }
                _ => None,
            });
        match expected_scrim {
            Some(color) => {
                let (scrim_idx, scrim_fill) = scrim.expect("expected dimming scrim over img_rect");
                assert!(scrim_idx > thumb_idx, "scrim must paint after thumbnail");
                assert_eq!(scrim_fill, color);
            }
            None => assert!(scrim.is_none(), "unexpected scrim on non-redoable tile"),
        }
    }

    fn verify_redoable_scrim_for_background(bg: crust_core::Color, expect_transparent: bool) {
        let ctx = egui::Context::default();
        let size = egui::vec2(1024.0, 768.0);
        let mut app = PaintApp::new();
        app.state.canvas = crust_core::Canvas::new(8, 8, bg).unwrap();
        app.state.texture_dirty = true;
        dot(&mut app, 0);
        assert!(app.state.undo());

        let mut out = frame_sized(&ctx, &mut app, size, vec![]);
        let checker_id = app
            .checker_texture
            .as_ref()
            .expect("checker texture created")
            .id();
        let current_id = app
            .timeline_thumbs
            .current
            .as_ref()
            .expect("current thumb created")
            .id();
        let redo_id = app
            .timeline_thumbs
            .texture(1)
            .expect("redoable state 1 thumb created")
            .id();
        let redo_img = uploaded_color_image(&out, redo_id).expect("redoable thumb uploaded");
        let has_transparent = redo_img.pixels().iter().any(|p| p.a() == 0);
        assert_eq!(has_transparent, expect_transparent);

        let fill = crate::theme::VIEWPORT;
        let expected = egui::Color32::from_rgba_unmultiplied(fill.r(), fill.g(), fill.b(), 159);
        assert_tile_scrim(&out.shapes, checker_id, current_id, None);
        assert_tile_scrim(&out.shapes, checker_id, redo_id, Some(expected));
        out.textures_delta.clear();
    }

    #[test]
    fn redoable_opaque_tile_uses_scrim_and_white_image_tints() {
        verify_redoable_scrim_for_background(crust_core::Color::WHITE, false);
    }

    #[test]
    fn redoable_transparent_tile_uses_scrim_and_white_image_tints() {
        verify_redoable_scrim_for_background(crust_core::Color::TRANSPARENT, true);
    }
}
