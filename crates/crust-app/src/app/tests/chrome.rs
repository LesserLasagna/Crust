use eframe::egui;

use super::PaintApp;
use crate::theme;

fn render_shapes(app: &mut PaintApp) -> Vec<egui::Shape> {
    fn push_shape(shape: &egui::Shape, out: &mut Vec<egui::Shape>) {
        if let egui::Shape::Vec(nested) = shape {
            for child in nested {
                push_shape(child, out);
            }
        } else {
            out.push(shape.clone());
        }
    }

    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 768.0),
            )),
            ..Default::default()
        },
        |ui| app.render_ui(ui),
    );
    let mut shapes = Vec::new();
    for clipped in &output.shapes {
        push_shape(&clipped.shape, &mut shapes);
    }
    output.textures_delta.clear();
    shapes
}

#[test]
fn palette_16_grid_fits_all_16_swatches_inside_sidebar() {
    let mut app = PaintApp::new();
    let shapes = render_shapes(&mut app);

    let swatch_rects: Vec<egui::Rect> = shapes
        .iter()
        .filter_map(|shape| match shape {
            egui::Shape::Rect(rect_shape)
                if (rect_shape.rect.width() - 18.0).abs() < 0.5
                    && (rect_shape.rect.height() - 18.0).abs() < 0.5
                    && rect_shape.fill != egui::Color32::TRANSPARENT =>
            {
                Some(rect_shape.rect)
            }
            _ => None,
        })
        .collect();

    assert_eq!(
        swatch_rects.len(),
        16,
        "expected all 16 PALETTE_16 swatches to be drawn"
    );
    for rect in &swatch_rects {
        assert!(
            rect.max.x <= 176.0,
            "palette swatch {rect:?} overflows 176pt sidebar"
        );
    }
}

#[test]
fn stroke_section_header_and_slider_rail_contrast() {
    let mut app = PaintApp::new();
    let shapes = render_shapes(&mut app);

    let has_stroke = shapes
        .iter()
        .any(|s| matches!(s, egui::Shape::Text(t) if t.galley.text() == "STROKE"));
    let has_brush = shapes
        .iter()
        .any(|s| matches!(s, egui::Shape::Text(t) if t.galley.text() == "BRUSH"));
    assert!(has_stroke, "sidebar should label the size section STROKE");
    assert!(
        !has_brush,
        "sidebar should not label the size section BRUSH"
    );

    let has_viewport_rail = shapes.iter().any(|shape| match shape {
        egui::Shape::Rect(r) => {
            r.rect.max.x <= 176.0
                && r.rect.width() >= 40.0
                && r.rect.height() <= 14.0
                && r.fill == theme::VIEWPORT
        }
        _ => false,
    });
    assert!(
        has_viewport_rail,
        "stroke slider rail should use VIEWPORT fill for contrast against PANEL"
    );
    let has_violet_numeric_border = shapes.iter().any(|shape| match shape {
        egui::Shape::Rect(r) => {
            r.rect.max.x <= 176.0
                && r.rect.width() >= 24.0
                && r.rect.width() <= 60.0
                && r.rect.height() >= 14.0
                && r.stroke.color == theme::BORDER_VIOLET
        }
        _ => false,
    });
    assert!(
        has_violet_numeric_border,
        "stroke numeric DragValue should retain BORDER_VIOLET outline"
    );
}

#[test]
fn timeline_toggle_chip_uses_selected_fill_when_open() {
    let mut app = PaintApp::new();
    app.state.show_history_timeline = true;
    let open_shapes = render_shapes(&mut app);

    let open_label_pos = open_shapes
        .iter()
        .find_map(|s| match s {
            egui::Shape::Text(t) if t.galley.text() == "Timeline ▾" => Some(t.pos),
            _ => None,
        })
        .expect("Timeline ▾ chip visible");
    let open_fill = open_shapes
        .iter()
        .find_map(|s| match s {
            egui::Shape::Rect(r)
                if r.rect.contains(open_label_pos) && (r.rect.width() - 82.0).abs() < 1.0 =>
            {
                Some(r.fill)
            }
            _ => None,
        })
        .expect("Timeline ▾ chip background rect");
    assert_eq!(open_fill, theme::ACCENT_CORAL);
}
