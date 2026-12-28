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

/// Paints one-physical-pixel grid lines between the canvas pixels shown in `rect`,
/// limited to the part of `rect` inside the painter's clip rectangle.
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
    let palette = theme::active_palette(painter.ctx());
    let stroke = egui::Stroke::new(1.0 / painter.pixels_per_point(), palette.pixel_grid_color());
    for x in boundary_positions(width, rect.min.x, zoom, visible.min.x, visible.max.x) {
        let x = painter.round_to_pixel_center(x);
        painter.line_segment(
            [egui::pos2(x, visible.min.y), egui::pos2(x, visible.max.y)],
            stroke,
        );
    }
    for y in boundary_positions(height, rect.min.y, zoom, visible.min.y, visible.max.y) {
        let y = painter.round_to_pixel_center(y);
        painter.line_segment(
            [egui::pos2(visible.min.x, y), egui::pos2(visible.max.x, y)],
            stroke,
        );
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
        assert!(positions(1, 0.0, 16.0, (0.0, 100.0)).is_empty());
        assert!(positions(0, 0.0, 16.0, (0.0, 100.0)).is_empty());
        assert!(positions(10, 0.0, 4.0, (50.0, 60.0)).is_empty());
        assert!(positions(10, 0.0, 4.0, (30.0, 10.0)).is_empty());
    }

    fn grid_lines(
        clip: egui::Rect,
        rect: egui::Rect,
        width: u32,
        height: u32,
    ) -> Vec<([egui::Pos2; 2], egui::Stroke)> {
        let ctx = egui::Context::default();
        let grid_color = theme::active_palette(&ctx).pixel_grid_color();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let painter = ui.painter().with_clip_rect(clip);
            paint_pixel_grid(&painter, rect, 4.0, width, height);
        });
        output.textures_delta.clear();
        output
            .shapes
            .into_iter()
            .filter_map(|clipped| match clipped.shape {
                egui::Shape::LineSegment { points, stroke } if stroke.color == grid_color => {
                    Some((points, stroke))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn grid_lines_are_one_physical_pixel_and_pixel_centered() {
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(16.0, 12.0));
        let lines = grid_lines(rect, rect, 4, 3);
        assert_eq!(lines.len(), 3 + 2);
        for (points, stroke) in &lines {
            assert!((stroke.width - 1.0).abs() < f32::EPSILON);
            let vertical = (points[0].x - points[1].x).abs() < f32::EPSILON;
            let (along, start, end) = if vertical {
                (points[0].x, points[0].y, points[1].y)
            } else {
                (points[0].y, points[0].x, points[1].x)
            };
            assert!((along.fract() - 0.5).abs() < f32::EPSILON, "{along}");
            if vertical {
                assert!((start - 20.0).abs() < f32::EPSILON && (end - 32.0).abs() < f32::EPSILON);
            } else {
                assert!((start - 10.0).abs() < f32::EPSILON && (end - 26.0).abs() < f32::EPSILON);
            }
        }
    }

    #[test]
    fn grid_lines_follow_the_visible_clip() {
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0));
        let clip = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(40.0, 20.0));
        let lines = grid_lines(clip, rect, 100, 100);
        assert_eq!(lines.len(), 11 + 6);

        let hidden = egui::Rect::from_min_size(egui::pos2(500.0, 500.0), egui::vec2(10.0, 10.0));
        assert!(grid_lines(hidden, rect, 100, 100).is_empty());
    }
}
