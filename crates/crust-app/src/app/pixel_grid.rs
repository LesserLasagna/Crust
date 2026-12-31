//! Crisp screen-space pixel grid drawn between canvas pixels at high zoom.

use eframe::egui;

use crate::theme;

/// Screen positions of the interior pixel boundaries of an axis `len` pixels long that
/// starts at `origin` and is scaled by `zoom`, limited to `[clip_min, clip_max]`.
fn boundary_positions(
    len: u32,
    origin: f32,
    zoom: f32,
    clip_min: f32,
    clip_max: f32,
) -> impl Iterator<Item = f32> {
    (1..len)
        .map(move |index| {
            #[expect(
                clippy::cast_precision_loss,
                reason = "canvas dimensions are <= 16_384 and fit exactly in f32"
            )]
            let index = index as f32;
            index.mul_add(zoom, origin)
        })
        .filter(move |pos| (clip_min..=clip_max).contains(pos))
}

/// Paints crisp unfeathered one-physical-pixel grid quads between the canvas pixels
/// shown in `rect`, limited to the part of `rect` inside the painter's clip rectangle.
pub(super) fn paint_pixel_grid(
    painter: &egui::Painter,
    rect: egui::Rect,
    zoom: f32,
    width: u32,
    height: u32,
) {
    let visible = painter.clip_rect().intersect(rect);
    if !visible.is_positive() {
        return;
    }
    let ppp = painter.pixels_per_point();
    let px = 1.0 / ppp;
    let half_px = 0.5 * px;
    let color = theme::active_palette(painter.ctx()).pixel_grid_color();
    // Emit unfeathered physical-pixel quads via a single `Mesh`: `epaint`'s feathered
    // `LineSegment` weakens thin `1.0 / ppp` lines on HiDPI displays.
    let mut mesh = egui::Mesh::default();
    for x in boundary_positions(width, rect.min.x, zoom, visible.min.x, visible.max.x) {
        let x0 = painter.round_to_pixel_center(x) - half_px;
        let span = egui::Rect::from_min_max(
            egui::pos2(x0, visible.min.y),
            egui::pos2(x0 + px, visible.max.y),
        );
        mesh.add_colored_rect(span, color);
    }
    for y in boundary_positions(height, rect.min.y, zoom, visible.min.y, visible.max.y) {
        let y0 = painter.round_to_pixel_center(y) - half_px;
        let span = egui::Rect::from_min_max(
            egui::pos2(visible.min.x, y0),
            egui::pos2(visible.max.x, y0 + px),
        );
        mesh.add_colored_rect(span, color);
    }
    if !mesh.vertices.is_empty() {
        painter.add(egui::Shape::mesh(mesh));
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui;

    use super::{boundary_positions, paint_pixel_grid};
    use crate::theme;

    fn positions(len: u32, origin: f32, zoom: f32, clip: (f32, f32)) -> Vec<f32> {
        boundary_positions(len, origin, zoom, clip.0, clip.1).collect()
    }

    #[test]
    fn boundaries_are_interior_only() {
        assert_eq!(
            positions(4, 10.0, 4.0, (0.0, 100.0)),
            vec![14.0, 18.0, 22.0]
        );
    }

    #[test]
    fn boundaries_are_limited_to_the_visible_span() {
        assert_eq!(
            positions(100, 0.0, 8.0, (20.0, 48.0)),
            vec![24.0, 32.0, 40.0, 48.0]
        );
    }

    #[test]
    fn single_pixel_axis_or_empty_span_yields_no_boundaries() {
        assert_eq!(positions(1, 0.0, 16.0, (0.0, 100.0)), [] as [f32; 0]);
        assert_eq!(positions(0, 0.0, 16.0, (0.0, 100.0)), [] as [f32; 0]);
        assert_eq!(positions(10, 0.0, 4.0, (50.0, 60.0)), [] as [f32; 0]);
        assert_eq!(positions(10, 0.0, 4.0, (30.0, 10.0)), [] as [f32; 0]);
    }

    fn grid_quads(
        clip: egui::Rect,
        rect: egui::Rect,
        width: u32,
        height: u32,
        ppp: f32,
    ) -> (Vec<egui::Rect>, egui::Color32) {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(ppp);
        let grid_color = theme::active_palette(&ctx).pixel_grid_color();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let painter = ui.painter().with_clip_rect(clip);
            paint_pixel_grid(&painter, rect, 4.0, width, height);
        });
        output.textures_delta.clear();
        let mut quads = Vec::new();
        for clipped in output.shapes {
            if let egui::Shape::Mesh(mesh) = clipped.shape {
                assert_eq!(mesh.vertices.len() % 4, 0);
                for chunk in mesh.vertices.as_chunks::<4>().0 {
                    if chunk.iter().all(|v| v.color == grid_color) {
                        let min_x = chunk.iter().map(|v| v.pos.x).fold(f32::INFINITY, f32::min);
                        let min_y = chunk.iter().map(|v| v.pos.y).fold(f32::INFINITY, f32::min);
                        let max_x = chunk
                            .iter()
                            .map(|v| v.pos.x)
                            .fold(f32::NEG_INFINITY, f32::max);
                        let max_y = chunk
                            .iter()
                            .map(|v| v.pos.y)
                            .fold(f32::NEG_INFINITY, f32::max);
                        quads.push(egui::Rect::from_min_max(
                            egui::pos2(min_x, min_y),
                            egui::pos2(max_x, max_y),
                        ));
                    }
                }
            }
        }
        (quads, grid_color)
    }

    #[test]
    fn grid_quads_are_one_physical_pixel_and_pixel_aligned() {
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(16.0, 12.0));
        for ppp in [1.0, 2.0] {
            let px = 1.0 / ppp;
            let (quads, _) = grid_quads(rect, rect, 4, 3, ppp);
            assert_eq!(quads.len(), 3 + 2, "ppp={ppp}");
            for quad in &quads {
                let vertical = (quad.width() - px).abs() < 1e-4;
                let horizontal = (quad.height() - px).abs() < 1e-4;
                assert!(vertical ^ horizontal, "ppp={ppp} quad={quad:?}");
                if vertical {
                    let edge_px = quad.min.x * ppp;
                    assert!(
                        (edge_px - edge_px.round()).abs() < 1e-4,
                        "ppp={ppp} x={edge_px}"
                    );
                    assert!(
                        (quad.min.y - 20.0).abs() < 1e-4 && (quad.max.y - 32.0).abs() < 1e-4,
                        "ppp={ppp} quad={quad:?}"
                    );
                } else {
                    let edge_px = quad.min.y * ppp;
                    assert!(
                        (edge_px - edge_px.round()).abs() < 1e-4,
                        "ppp={ppp} y={edge_px}"
                    );
                    assert!(
                        (quad.min.x - 10.0).abs() < 1e-4 && (quad.max.x - 26.0).abs() < 1e-4,
                        "ppp={ppp} quad={quad:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn grid_quads_follow_the_visible_clip() {
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0));
        let clip = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(40.0, 20.0));
        let (quads, _) = grid_quads(clip, rect, 100, 100, 1.0);
        assert_eq!(quads.len(), 11 + 6);

        let hidden = egui::Rect::from_min_size(egui::pos2(500.0, 500.0), egui::vec2(10.0, 10.0));
        assert_eq!(
            grid_quads(hidden, rect, 100, 100, 1.0).0,
            [] as [egui::Rect; 0]
        );
    }

    fn grid_line_count(ctx: &egui::Context, app: &mut super::super::PaintApp) -> usize {
        let grid_color = theme::active_palette(ctx).pixel_grid_color();
        let mut output = ctx.run_ui(super::super::tests::viewport_input(Vec::new()), |ui| {
            app.render_ui(ui);
        });
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Mesh(mesh) => Some(
                    mesh.vertices
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .filter(|quad| quad.iter().all(|v| v.color == grid_color))
                        .count(),
                ),
                _ => None,
            })
            .sum()
    }

    #[test]
    fn headless_ctrl_g_toggles_the_grid_drawn_only_at_high_zoom() {
        use super::super::PaintApp;
        use super::super::tests::{key_press, run_frame};
        use crust_core::Tool;

        let ctx = egui::Context::default();
        let mut app = PaintApp::new();
        app.state.set_zoom(4.0);
        assert_eq!(grid_line_count(&ctx, &mut app), 0);

        run_frame(&ctx, &mut app, key_press(egui::Key::G, true, false));
        assert!(app.state.show_pixel_grid);
        assert_eq!(app.state.status_message, "Pixel grid on");
        assert_eq!(app.state.tool, Tool::Pencil);
        let canvas_before = app.state.canvas.as_rgba().to_vec();
        assert!(grid_line_count(&ctx, &mut app) > 0);
        assert_eq!(app.state.canvas.as_rgba(), canvas_before.as_slice());
        assert!(!app.state.canvas.is_dirty());

        app.state.set_zoom(2.0);
        assert_eq!(grid_line_count(&ctx, &mut app), 0);

        run_frame(&ctx, &mut app, key_press(egui::Key::G, true, false));
        assert!(!app.state.show_pixel_grid);
        assert_eq!(app.state.status_message, "Pixel grid off");

        run_frame(&ctx, &mut app, key_press(egui::Key::G, true, false));
        assert!(app.state.show_pixel_grid);
        assert_eq!(
            app.state.status_message,
            "Pixel grid on (zoom to 400%+ to show)"
        );
        assert_eq!(grid_line_count(&ctx, &mut app), 0);

        app.state.open_resize_modal();
        run_frame(&ctx, &mut app, key_press(egui::Key::G, true, false));
        assert!(app.state.show_pixel_grid);
        run_frame(&ctx, &mut app, key_press(egui::Key::Escape, false, false));

        run_frame(&ctx, &mut app, key_press(egui::Key::G, true, false));
        assert!(!app.state.show_pixel_grid);
        app.state.set_zoom(16.0);
        assert_eq!(grid_line_count(&ctx, &mut app), 0);
    }

    #[test]
    fn narrow_status_bar_keeps_required_zoom_cutoff_visible() {
        use std::path::PathBuf;

        let ctx = egui::Context::default();
        let mut app = super::super::PaintApp::new();
        app.state.active_path = Some(PathBuf::from(
            "/very/long/directory/structure/for/pixel/art/assets/spritesheet_final_v12.png",
        ));
        app.state.set_zoom(1.0);
        app.state.toggle_pixel_grid();

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(640.0, 480.0),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| app.render_ui(ui));
        output.textures_delta.clear();
        let needle = "400%+";
        let mut found_visible = false;
        let mut laid_out_rows = Vec::new();
        for clipped in &output.shapes {
            if let egui::Shape::Text(text) = &clipped.shape {
                for row in &text.galley.rows {
                    let row_str: String = row.glyphs.iter().map(|g| g.chr).collect();
                    laid_out_rows.push(row_str.clone());
                    if let Some(byte_idx) = row_str.find(needle) {
                        let start_char = row_str[..byte_idx].chars().count();
                        let end_char = start_char + needle.chars().count();
                        let all_in_clip = row.glyphs[start_char..end_char].iter().all(|g| {
                            let gx0 = text.pos.x + row.pos.x + g.pos.x;
                            let gx1 = gx0 + g.advance_width;
                            let gy0 = text.pos.y + row.pos.y;
                            let gy1 = gy0 + row.size.y;
                            let grect = egui::Rect::from_min_max(
                                egui::pos2(gx0, gy0),
                                egui::pos2(gx1, gy1),
                            );
                            clipped.clip_rect.intersects(grect)
                                && grect.max.x <= clipped.clip_rect.max.x + 0.5
                                && grect.min.x >= clipped.clip_rect.min.x - 0.5
                        });
                        if all_in_clip {
                            found_visible = true;
                        }
                    }
                }
            }
        }
        assert!(
            found_visible,
            "expected laid-out unclipped glyphs for {needle} at 640px width, got: {laid_out_rows:?}"
        );
    }
}
