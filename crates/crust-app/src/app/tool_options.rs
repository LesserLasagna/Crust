//! Contextual `02 // <TOOL>` options panel, live stamp preview, pip gauge,
//! pixel-dot brush presets, `Outline`/`Filled` toggles, and `03 // COLORS` controls.

use crust_core::{
    BrushTip, Color, GLYPH_HEIGHT, ImageTransform, MAX_FONT_SIZE, MIN_FONT_SIZE, PALETTE_16, Point,
    StrokeStyle, Tool,
};
use eframe::egui::{self, emath::GuiRounding as _};

use super::chrome::{
    allocate_styled_tile, compact_icon_action_button, mono, reveal_on_focus_gain,
    section_header_row, tile_mode_from_enabled, tile_mode_from_selected,
};
use super::pixel_icons::{
    ActionGlyph, action_bitmap, bitmap_logical_size, brush_dot_bitmap, brush_tip_bitmap,
    brush_tip_label, effective_pixels_per_point, paint_bitmap_with,
};
use super::{PaintApp, from_color32, to_color32};
use crate::preferences::format_hex_rgb;
use crate::state::{
    BRUSH_PRESETS, MAX_BRUSH_SIZE, MIN_BRUSH_SIZE, OmniCommand, ShortcutCommand, brush_tip_code,
    tool_label,
};
use crate::theme::{self, ThemePalette};

/// Discrete stops for the 8-block pixel pip gauge.
pub(super) const PIP_STOPS: [u16; 8] = [1, 2, 4, 8, 12, 16, 32, 64];
/// Font-size presets for `Tool::Text` (all multiples of `GLYPH_HEIGHT = 8`).
pub(super) const TEXT_SIZE_PRESETS: [u32; 6] = [8, 16, 24, 32, 48, 64];
/// Square logical edge (pt) for each `PALETTE_16` swatch cell in default mode.
const PALETTE_SWATCH_SIZE: f32 = 18.0;
/// Returns the canonical accessible color name keyed by exact RGB value
/// (keeping `crust_core::PALETTE_16` authoritative for display order).
pub(super) const fn palette_color_name(color: Color) -> &'static str {
    match (color.r, color.g, color.b) {
        (0, 0, 0) => "Black",
        (128, 128, 128) => "Dark Gray",
        (128, 0, 0) => "Maroon",
        (128, 128, 0) => "Olive",
        (0, 128, 0) => "Dark Green",
        (0, 128, 128) => "Teal",
        (0, 0, 128) => "Navy",
        (128, 0, 128) => "Purple",
        (255, 255, 255) => "White",
        (192, 192, 192) => "Light Gray",
        (255, 0, 0) => "Red",
        (255, 255, 0) => "Yellow",
        (0, 255, 0) => "Green",
        (0, 255, 255) => "Cyan",
        (0, 0, 255) => "Blue",
        (255, 0, 255) => "Magenta",
        _ => "Color",
    }
}
/// Size in logical points of each repeating checker cell in the stamp preview.
const STAMP_CHECKER_CELL_PT: f32 = 4.0;

/// Section header string for the contextual tool options panel, derived from [`tool_label`].
#[must_use]
pub(super) fn tool_options_header(tool: Tool) -> String {
    format!("02 // {}", tool_label(tool).to_ascii_uppercase())
}

/// Formats an RGB triplet telemetry string.
fn format_rgb(color: Color) -> String {
    format!("RGB({}, {}, {})", color.r, color.g, color.b)
}

/// Returns inclusive horizontal pixel spans `(dy, dx_start, dx_end)` derived directly
/// from [`crust_core::for_each_brush_stamp_pixel`] at origin `(0, 0)`.
#[must_use]
pub(super) fn brush_stamp_runs(size_px: u16, tip: BrushTip) -> Vec<(i64, i64, i64)> {
    let style = StrokeStyle::new(size_px, false).with_tip(tip);
    let mut runs: Vec<(i64, i64, i64)> = Vec::new();
    crust_core::for_each_brush_stamp_pixel(Point::new(0, 0), style, |pt| {
        let dx = i64::from(pt.x);
        let dy = i64::from(pt.y);
        if let Some(last) = runs.last_mut()
            && last.0 == dy
            && last.2 + 1 == dx
        {
            last.2 = dx;
        } else {
            runs.push((dy, dx, dx));
        }
    });
    runs
}

/// Paints a live 1:1 stamp preview over the shared repeating checker texture,
/// matching `Canvas::draw_brush_stamp_styled` with an optional `spark` overflow tick.
fn paint_stamp_preview(
    ui: &mut egui::Ui,
    checker_id: egui::TextureId,
    side: f32,
    size_px: u16,
    tip: BrushTip,
    stamp_color: Color,
    is_eraser: bool,
) -> egui::Response {
    let palette = theme::active_palette(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
    ui.painter().rect(
        rect,
        palette.radius_frame,
        palette.viewport,
        palette.subtle_stroke(),
        egui::StrokeKind::Inside,
    );

    let inner = rect.shrink(2.0);
    let inner_painter = ui.painter_at(inner);
    let uv = egui::Rect::from_min_max(
        egui::pos2(0.0, 0.0),
        (inner.size() / (STAMP_CHECKER_CELL_PT * 2.0)).to_pos2(),
    );
    inner_painter.image(checker_id, inner, uv, egui::Color32::WHITE);

    let eff = StrokeStyle::new(size_px, false)
        .with_tip(tip)
        .effective_stamp_size();
    let ppp = effective_pixels_per_point(&inner_painter);
    let cell = if ppp < 1.0 { 1.0 / ppp } else { 1.0 };
    let d = f32::from(eff);
    let grid_side = d * cell;
    let snap_origin = |center: f32, lo: f32, hi: f32| {
        let snapped = grid_side.mul_add(-0.5, center).round_to_pixels(ppp);
        if grid_side <= hi - lo {
            snapped.clamp(lo, hi - grid_side)
        } else {
            snapped
        }
    };
    let origin_x = snap_origin(inner.center().x, inner.min.x, inner.max.x);
    let origin_y = snap_origin(inner.center().y, inner.min.y, inner.max.y);
    let offset_bias = f32::from((eff - 1) / 2);
    let fill = to_color32(stamp_color);

    // Emit pixel-exact quads via a single unfeathered `Mesh`: `epaint`'s feathered
    // `RectShape` collapses `1×1` physical-pixel spans (`1PX`, `Dither`) to zero area.
    let mut mesh = egui::Mesh::default();
    #[expect(
        clippy::cast_precision_loss,
        reason = "brush stamp offsets are strictly within -32..=32"
    )]
    for (dy, dx_start, dx_end) in brush_stamp_runs(size_px, tip) {
        let x0 = (offset_bias + dx_start as f32).mul_add(cell, origin_x);
        let x1 = (offset_bias + dx_end as f32 + 1.0).mul_add(cell, origin_x);
        let y0 = (offset_bias + dy as f32).mul_add(cell, origin_y);
        let span = egui::Rect::from_min_max(egui::pos2(x0, y0), egui::pos2(x1, y0 + cell));
        mesh.add_colored_rect(span, fill);
    }
    if !mesh.vertices.is_empty() {
        inner_painter.add(egui::Shape::mesh(mesh));
    }

    if is_eraser {
        let bbox = egui::Rect::from_min_size(
            egui::pos2(origin_x, origin_y),
            egui::vec2(grid_side, grid_side),
        );
        inner_painter.rect_stroke(
            bbox,
            0.0,
            egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.border_violet),
            egui::StrokeKind::Outside,
        );
    }

    let overflows = grid_side > inner.width() || grid_side > inner.height();
    if overflows {
        let tick = egui::Rect::from_min_size(
            egui::pos2(
                (inner.max.x - 4.0)
                    .round_to_pixels(ppp)
                    .clamp(inner.min.x, (inner.max.x - 4.0).max(inner.min.x)),
                inner
                    .min
                    .y
                    .round_to_pixels(ppp)
                    .clamp(inner.min.y, (inner.max.y - 4.0).max(inner.min.y)),
            ),
            egui::vec2(4.0, 4.0),
        );
        let mut tick_mesh = egui::Mesh::default();
        tick_mesh.add_colored_rect(tick, palette.spark);
        inner_painter.add(egui::Shape::mesh(tick_mesh));
    }

    let label = if tip == BrushTip::Round {
        if overflows {
            format!("Stamp preview {eff} px (overflow)")
        } else {
            format!("Stamp preview {eff} px")
        }
    } else if overflows {
        format!(
            "Stamp preview {eff} px · {} (overflow)",
            brush_tip_label(tip)
        )
    } else {
        format!("Stamp preview {eff} px · {}", brush_tip_label(tip))
    };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, label.clone()));
    resp.on_hover_text(label)
}

/// Returns the index into [`PIP_STOPS`] for the greatest stop `<= current_size`.
fn pip_stop_index(current_size: u16) -> usize {
    PIP_STOPS
        .iter()
        .rposition(|&stop| stop <= current_size)
        .unwrap_or(0)
}

/// Resolves keyboard and AccessKit slider actions on the focused 8-block pip gauge.
fn pip_gauge_non_pointer_update(
    ui: &egui::Ui,
    resp: &egui::Response,
    current_size: u16,
) -> Option<u16> {
    use egui::accesskit::{Action, ActionData};

    let idx = pip_stop_index(current_size);
    let last_idx = PIP_STOPS.len() - 1;
    let mut next = None;

    ui.input(|input| {
        for req in input.accesskit_action_requests(resp.id, Action::SetValue) {
            if let Some(ActionData::NumericValue(val)) = req.data
                && val.is_finite()
            {
                let clamped = val
                    .round()
                    .clamp(f64::from(MIN_BRUSH_SIZE), f64::from(MAX_BRUSH_SIZE));
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "clamped strictly inside [MIN_BRUSH_SIZE, MAX_BRUSH_SIZE]"
                )]
                let px = clamped as u16;
                next = Some(px);
            }
        }
        if next.is_none() {
            let inc = input.num_accesskit_action_requests(resp.id, Action::Increment);
            let dec = input.num_accesskit_action_requests(resp.id, Action::Decrement);
            if inc > dec {
                let target = idx.saturating_add(inc - dec).min(last_idx);
                next = PIP_STOPS.get(target).copied();
            } else if dec > inc {
                let target = idx.saturating_sub(dec - inc);
                next = PIP_STOPS.get(target).copied();
            }
        }
    });

    if next.is_none() && resp.has_focus() {
        ui.input_mut(|input| {
            if input.consume_key(egui::Modifiers::NONE, egui::Key::Home) {
                next = PIP_STOPS.first().copied();
            } else if input.consume_key(egui::Modifiers::NONE, egui::Key::End) {
                next = PIP_STOPS.last().copied();
            } else if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight)
                || input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)
            {
                next = PIP_STOPS.get((idx + 1).min(last_idx)).copied();
            } else if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft)
                || input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)
            {
                next = PIP_STOPS.get(idx.saturating_sub(1)).copied();
            }
        });
    }
    next
}

/// Attaches AccessKit slider metadata and supported actions to the pip gauge node.
fn attach_pip_gauge_a11y(ui: &egui::Ui, resp: &egui::Response, current_size: u16) {
    use egui::accesskit::Action;

    let label = format!("Brush size gauge {current_size} px");
    resp.widget_info(|| egui::WidgetInfo::slider(true, f64::from(current_size), label.clone()));
    ui.ctx().accesskit_node_builder(resp.id, |builder| {
        builder.set_min_numeric_value(f64::from(MIN_BRUSH_SIZE));
        builder.set_max_numeric_value(f64::from(MAX_BRUSH_SIZE));
        builder.set_numeric_value(f64::from(current_size));
        builder.set_value(format!("{current_size} px"));
        builder.add_action(Action::SetValue);
        if current_size < MAX_BRUSH_SIZE {
            builder.add_action(Action::Increment);
        }
        if current_size > MIN_BRUSH_SIZE {
            builder.add_action(Action::Decrement);
        }
    });
}

/// Locks arrow keys onto the focused pip gauge so focus stays on the slider.
fn lock_pip_gauge_arrows(ui: &egui::Ui, id: egui::Id) {
    ui.ctx().memory_mut(|m| {
        m.set_focus_lock_filter(
            id,
            egui::EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..Default::default()
            },
        );
    });
}

/// Renders an 8-block chunky pixel pip gauge mapped to [`PIP_STOPS`] with
/// pointer, keyboard (`Arrow*`/`Home`/`End`), and AccessKit slider support.
fn render_pip_gauge(ui: &mut egui::Ui, current_size: u16, width: f32) -> Option<u16> {
    let palette = theme::active_palette(ui.ctx());
    let a11y = theme::active_a11y(ui.ctx());
    let height = if a11y.large_targets {
        theme::LARGE_TARGET_MIN
    } else {
        14.0_f32
    };
    let (rail, resp) =
        ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click_and_drag());
    let rail_stroke = if resp.has_focus() {
        egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.spark)
    } else if resp.hovered() {
        egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.accent_lavender)
    } else {
        palette.subtle_stroke()
    };
    ui.painter().rect(
        rail,
        palette.radius_frame,
        palette.viewport,
        rail_stroke,
        egui::StrokeKind::Inside,
    );
    if resp.has_focus() {
        theme::paint_focus_ring(ui.painter(), rail, palette, a11y);
    }
    reveal_on_focus_gain(ui, &resp);

    let inner = rail.shrink(2.0);
    let gap = 2.0_f32;
    #[expect(
        clippy::cast_precision_loss,
        reason = "PIP_STOPS has exactly 8 elements"
    )]
    let count = PIP_STOPS.len() as f32;
    let block_w = (gap.mul_add(-(count - 1.0), inner.width()) / count).max(2.0);

    for (idx, stop) in PIP_STOPS.iter().copied().enumerate() {
        #[expect(
            clippy::cast_precision_loss,
            reason = "pip gauge index is strictly 0..8"
        )]
        let x = (idx as f32).mul_add(block_w + gap, inner.min.x);
        let block = egui::Rect::from_min_size(
            egui::pos2(x, inner.min.y),
            egui::vec2(block_w, inner.height()),
        );
        let filled = stop <= current_size;
        let fill = if filled {
            palette.accent_coral
        } else {
            palette.viewport
        };
        let stroke = if filled {
            egui::Stroke::NONE
        } else {
            palette.subtle_stroke()
        };
        ui.painter().rect(
            block,
            palette.radius_frame,
            fill,
            stroke,
            egui::StrokeKind::Inside,
        );
    }

    attach_pip_gauge_a11y(ui, &resp, current_size);
    if let Some(updated) = pip_gauge_non_pointer_update(ui, &resp, current_size) {
        if resp.has_focus() {
            lock_pip_gauge_arrows(ui, resp.id);
        }
        return Some(updated);
    }
    if (resp.clicked() || resp.dragged())
        && let Some(pos) = resp.interact_pointer_pos()
    {
        if resp.clicked() {
            resp.request_focus();
            lock_pip_gauge_arrows(ui, resp.id);
        } else if resp.has_focus() {
            lock_pip_gauge_arrows(ui, resp.id);
        }
        let t = ((pos.x - inner.min.x) / inner.width().max(1.0)).clamp(0.0, 0.9999);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "t is clamped to [0.0, 1.0) so t * 8 fits in 0..8"
        )]
        let idx = (t * count) as usize;
        return PIP_STOPS.get(idx).copied();
    }
    if resp.has_focus() {
        lock_pip_gauge_arrows(ui, resp.id);
    }
    None
}

/// Applies high-contrast `viewport` fill and `border_violet` outline to a compact `DragValue`.
fn styled_drag_value_scope<R>(
    ui: &mut egui::Ui,
    palette: ThemePalette,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.scope(|ui| {
        let visuals = ui.visuals_mut();
        visuals.widgets.inactive.bg_fill = palette.viewport;
        visuals.widgets.inactive.weak_bg_fill = palette.viewport;
        visuals.widgets.inactive.bg_stroke =
            egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.border_violet);
        visuals.widgets.hovered.bg_stroke =
            egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.accent_lavender);
        add(ui)
    })
    .inner
}

/// Renders a compact `DragValue` styled with `palette.border_violet` outline.
fn brush_drag_value(ui: &mut egui::Ui, current: u16) -> Option<u16> {
    let palette = theme::active_palette(ui.ctx());
    let large = theme::active_a11y(ui.ctx()).large_targets;
    let mut size = current;
    let h = if large { theme::LARGE_TARGET_MIN } else { 20.0 };
    let w = if large { 56.0 } else { 46.0 };
    let changed = styled_drag_value_scope(ui, palette, |ui| {
        let resp = ui
            .add_sized(
                [w, h],
                egui::DragValue::new(&mut size)
                    .range(MIN_BRUSH_SIZE..=MAX_BRUSH_SIZE)
                    .suffix(" px"),
            )
            .on_hover_text("Brush diameter (1..=64 px)");
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::SpinButton, true, "Brush size"));
        resp.changed()
    });
    changed.then_some(size)
}

/// Renders the five brush tip selector cards (`RND`, `SQR`, `1PX`, `DMD`, `DTH`).
fn render_brush_tip_cards(
    ui: &mut egui::Ui,
    active_tip: BrushTip,
    horizontal: bool,
) -> Option<BrushTip> {
    let palette = theme::active_palette(ui.ctx());
    let font_id = theme::chrome_font_id(ui.ctx(), 9.0);
    let min_side = theme::LARGE_TARGET_MIN;
    let mut picked = None;
    let draw_cards = |ui: &mut egui::Ui, picked: &mut Option<BrushTip>| {
        ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
        for tip in BrushTip::ALL {
            let selected = active_tip == tip;
            let bitmap = brush_tip_bitmap(tip);
            let icon = bitmap_logical_size(ui.painter(), &bitmap, 1.0);
            let code = brush_tip_code(tip);
            let label = format!("{} brush tip", brush_tip_label(tip));
            let text_w = ui
                .painter()
                .layout_no_wrap(code.to_owned(), font_id.clone(), palette.text)
                .size()
                .x;
            let card_w = (text_w.max(icon.x) + 6.0).max(min_side);
            let card_h = (icon.y + font_id.size + 6.0).max(min_side);
            let (rect, resp, fg) = allocate_styled_tile(
                ui,
                egui::vec2(card_w, card_h),
                tile_mode_from_selected(selected),
            );
            if selected && palette.use_corner_brackets {
                theme::paint_corner_brackets(
                    ui.painter(),
                    rect.shrink(1.0),
                    3.0,
                    palette.text_inverse,
                );
            }
            let icon_rect = egui::Rect::from_center_size(
                egui::pos2(rect.center().x, icon.y.mul_add(0.5, rect.min.y + 3.0)),
                icon,
            );
            paint_bitmap_with(ui.painter(), icon_rect, &bitmap, 1.0, fg, None);
            ui.painter().text(
                egui::pos2(rect.center().x, rect.max.y - font_id.size.mul_add(0.5, 2.0)),
                egui::Align2::CENTER_CENTER,
                code,
                font_id.clone(),
                fg,
            );
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Button, true, selected, &label)
            });
            if resp.on_hover_text(&label).clicked() {
                *picked = Some(tip);
            }
        }
    };
    if horizontal {
        ui.horizontal(|ui| draw_cards(ui, &mut picked));
    } else {
        ui.horizontal_wrapped(|ui| draw_cards(ui, &mut picked));
    }
    picked
}

/// Renders the six `10×10` symmetric pixel-dot brush size preset cards (`[1, 2, 4, 8, 16, 32]`).
fn render_brush_dot_cards(ui: &mut egui::Ui, current_size: u16, horizontal: bool) -> Option<u16> {
    let min_side = if theme::active_a11y(ui.ctx()).large_targets {
        theme::LARGE_TARGET_MIN
    } else {
        22.0
    };
    let mut picked = None;
    let draw_cards = |ui: &mut egui::Ui, picked: &mut Option<u16>| {
        ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
        for preset in BRUSH_PRESETS {
            let selected = current_size == preset;
            let bitmap = brush_dot_bitmap(preset);
            let icon = bitmap_logical_size(ui.painter(), &bitmap, 1.0);
            let card_size =
                egui::vec2((icon.x + 12.0).max(min_side), (icon.y + 12.0).max(min_side));
            let (rect, resp, fg) =
                allocate_styled_tile(ui, card_size, tile_mode_from_selected(selected));
            paint_bitmap_with(ui.painter(), rect, &bitmap, 1.0, fg, None);
            let label = format!("{preset}");
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Button, true, selected, &label)
            });
            if resp.on_hover_text(format!("{preset} px")).clicked() {
                *picked = Some(preset);
            }
        }
    };
    if horizontal {
        ui.horizontal(|ui| draw_cards(ui, &mut picked));
    } else {
        ui.horizontal_wrapped(|ui| draw_cards(ui, &mut picked));
    }
    picked
}

/// Renders the 2-tile pixel-art segmented toggle (`Outline` / `Filled`) for `Rect` & `Ellipse`.
fn render_shape_fill_toggle(ui: &mut egui::Ui, filled: bool, compact: bool) -> Option<bool> {
    let palette = theme::active_palette(ui.ctx());
    let large = theme::active_a11y(ui.ctx()).large_targets;
    let font_id = theme::chrome_font_id(ui.ctx(), 10.5);
    let min_h = if large { theme::LARGE_TARGET_MIN } else { 22.0 };
    let mut next = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (is_filled, glyph, label) in [
            (false, ActionGlyph::ShapeOutline, "Outline"),
            (true, ActionGlyph::ShapeFilled, "Filled"),
        ] {
            let selected = filled == is_filled;
            let bitmap = action_bitmap(glyph);
            let icon = bitmap_logical_size(ui.painter(), &bitmap, 1.0);
            let text_w = ui
                .painter()
                .layout_no_wrap(label.to_owned(), font_id.clone(), palette.text)
                .size()
                .x;
            let min_w = if compact { 58.0 } else { 74.0 };
            let tile_w = (icon.x + text_w + 14.0).max(min_w);
            let tile_h = (icon.y + 8.0).max(min_h);
            let (rect, resp, fg) = allocate_styled_tile(
                ui,
                egui::vec2(tile_w, tile_h),
                tile_mode_from_selected(selected),
            );
            if selected && palette.use_corner_brackets {
                theme::paint_corner_brackets(
                    ui.painter(),
                    rect.shrink(1.0),
                    4.0,
                    palette.text_inverse,
                );
            }
            let total_w = icon.x + 5.0 + text_w;
            let start_x = total_w.mul_add(-0.5, rect.center().x);
            let icon_rect = egui::Rect::from_center_size(
                egui::pos2(icon.x.mul_add(0.5, start_x), rect.center().y),
                icon,
            );
            paint_bitmap_with(ui.painter(), icon_rect, &bitmap, 1.0, fg, None);
            ui.painter().text(
                egui::pos2(start_x + icon.x + 5.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                font_id.clone(),
                fg,
            );
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Button, true, selected, label)
            });
            if resp.clicked() {
                next = Some(is_filled);
            }
        }
    });
    next
}

/// Renders one `Select` action tile with a `7×7` pixel glyph and short label.
fn select_action_tile(
    ui: &mut egui::Ui,
    glyph: ActionGlyph,
    label: &str,
    enabled: bool,
    min_w: f32,
) -> egui::Response {
    let font_id = theme::chrome_font_id(ui.ctx(), 9.5);
    let bitmap = action_bitmap(glyph);
    let icon = bitmap_logical_size(ui.painter(), &bitmap, 1.0);
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_id.clone(), egui::Color32::WHITE)
        .size()
        .x;
    let size = egui::vec2(
        (icon.x.max(text_w) + 8.0).max(min_w),
        (icon.y + 18.0).max(theme::LARGE_TARGET_MIN),
    );
    let (rect, resp, fg) = allocate_styled_tile(ui, size, tile_mode_from_enabled(enabled));
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.center().x, icon.y.mul_add(0.5, rect.min.y + 4.0)),
        icon,
    );
    paint_bitmap_with(ui.painter(), icon_rect, &bitmap, 1.0, fg, None);
    ui.painter().text(
        egui::pos2(rect.center().x, rect.max.y - 6.0),
        egui::Align2::CENTER_CENTER,
        label,
        font_id,
        fg,
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    resp
}

#[derive(Clone, Copy)]
enum SelectAction {
    Cut,
    Copy,
    Paste,
    Crop,
    FlipH,
    FlipV,
}

/// Shared descriptor table for the six `Select` contextual action tiles.
const fn select_action_descriptors(
    has_selection: bool,
) -> [(SelectAction, ActionGlyph, &'static str, bool); 6] {
    [
        (SelectAction::Cut, ActionGlyph::Cut, "Cut", has_selection),
        (SelectAction::Copy, ActionGlyph::Copy, "Copy", true),
        (SelectAction::Paste, ActionGlyph::Paste, "Paste", true),
        (SelectAction::Crop, ActionGlyph::Crop, "Crop", has_selection),
        (SelectAction::FlipH, ActionGlyph::FlipH, "Flip H", true),
        (SelectAction::FlipV, ActionGlyph::FlipV, "Flip V", true),
    ]
}

fn render_framed_hex_chip(ui: &mut egui::Ui, palette: ThemePalette, color: Color) {
    let hex = format_hex_rgb(color);
    let a11y = theme::active_a11y(ui.ctx());
    let w = if a11y.readable_sans { 76.0 } else { 64.0 };
    let h = if a11y.large_targets {
        theme::LARGE_TARGET_MIN
    } else if a11y.readable_sans {
        22.0
    } else {
        20.0
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
    ui.painter().rect(
        rect,
        palette.radius_frame,
        palette.viewport,
        palette.subtle_stroke(),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        &hex,
        theme::chrome_font_id(ui.ctx(), 10.5),
        palette.text,
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &hex));
}

fn render_color_telemetry(
    ui: &mut egui::Ui,
    palette: ThemePalette,
    primary: Color,
    secondary: Color,
    swatch_side: f32,
    horizontal: bool,
) {
    let draw_swatch = |ui: &mut egui::Ui| {
        let (rect, resp) =
            ui.allocate_exact_size(egui::vec2(swatch_side, swatch_side), egui::Sense::hover());
        ui.painter().rect(
            rect,
            palette.radius_frame,
            palette.viewport,
            palette.subtle_stroke(),
            egui::StrokeKind::Inside,
        );
        ui.painter()
            .rect_filled(rect.shrink(3.0), 0.0, to_color32(primary));
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Image,
                true,
                format!("Active swatch {}", format_hex_rgb(primary)),
            )
        });
    };
    let fg_hex = format!("FG {}", format_hex_rgb(primary));
    let fg_rgb = format_rgb(primary);
    let bg_info = format!("BG {} {}", format_hex_rgb(secondary), format_rgb(secondary));

    if horizontal {
        draw_swatch(ui);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(mono(
                ui.ctx(),
                format!("{fg_hex} · {fg_rgb}"),
                10.0,
                palette.text,
            ));
            ui.label(mono(ui.ctx(), bg_info, 9.5, palette.text_secondary));
        });
    } else {
        ui.horizontal(|ui| {
            draw_swatch(ui);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(mono(ui.ctx(), fg_hex, 10.5, palette.text));
                ui.label(mono(ui.ctx(), fg_rgb, 9.5, palette.text_secondary));
            });
        });
        ui.add_space(2.0);
        ui.label(mono(ui.ctx(), bg_info, 9.5, palette.text_secondary));
    }
}

fn render_text_size_drag(
    ui: &mut egui::Ui,
    palette: ThemePalette,
    current_size: u32,
    large_targets: bool,
) -> Option<u32> {
    let min_scale = (MIN_FONT_SIZE / GLYPH_HEIGHT).max(1);
    let max_scale = (MAX_FONT_SIZE / GLYPH_HEIGHT).max(min_scale);
    let mut scale = (current_size / GLYPH_HEIGHT).clamp(min_scale, max_scale);
    let drag_h = if large_targets {
        theme::LARGE_TARGET_MIN
    } else {
        20.0
    };
    let label = ui.label(mono(ui.ctx(), "Text size:", 10.5, palette.text_secondary));
    let changed = styled_drag_value_scope(ui, palette, |ui| {
        // Edit directly in glyph-height units (`1..=16`) so egui's internal drag
        // accumulator never fights external snapping.
        ui.add_sized(
            [if large_targets { 60.0 } else { 50.0 }, drag_h],
            egui::DragValue::new(&mut scale)
                .range(min_scale..=max_scale)
                .speed(0.25)
                .update_while_editing(false)
                .custom_formatter(|val, _| {
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "scale is clamped within 1..=16"
                    )]
                    let step = val
                        .round()
                        .clamp(f64::from(min_scale), f64::from(max_scale))
                        as u32;
                    format!("{} px", crust_core::font_size_for_scale(step))
                })
                .custom_parser(|text| {
                    let stripped = text.trim().trim_end_matches("px").trim();
                    let px: f64 = stripped.parse().ok()?;
                    if !px.is_finite() {
                        return None;
                    }
                    let step = (px / f64::from(GLYPH_HEIGHT))
                        .round()
                        .clamp(f64::from(min_scale), f64::from(max_scale));
                    Some(step)
                }),
        )
        .labelled_by(label.id)
        .on_hover_text("Text font size (multiples of 8 px, 8..=128 px)")
        .changed()
    });
    changed.then(|| crust_core::font_size_for_scale(scale))
}

fn render_text_size_controls(
    ui: &mut egui::Ui,
    palette: ThemePalette,
    current_size: u32,
    horizontal: bool,
) -> Option<u32> {
    let a11y = theme::active_a11y(ui.ctx());
    let font_id = theme::chrome_font_id(ui.ctx(), 10.0);
    let preset_h = if a11y.large_targets {
        theme::LARGE_TARGET_MIN
    } else {
        22.0
    };
    let preset_w = if horizontal {
        if a11y.large_targets {
            theme::LARGE_TARGET_MIN
        } else {
            26.0
        }
    } else if a11y.readable_sans {
        48.0
    } else {
        42.0
    };
    let mut picked = None;
    let draw_presets = |ui: &mut egui::Ui, picked: &mut Option<u32>| {
        for preset in TEXT_SIZE_PRESETS {
            let selected = current_size == preset;
            let label = format!("{preset} px");
            let short = format!("{preset}");
            let (rect, resp, fg) = allocate_styled_tile(
                ui,
                egui::vec2(preset_w, preset_h),
                tile_mode_from_selected(selected),
            );
            if selected && palette.use_corner_brackets {
                theme::paint_corner_brackets(
                    ui.painter(),
                    rect.shrink(1.0),
                    4.0,
                    palette.text_inverse,
                );
            }
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                if horizontal { &short } else { &label },
                font_id.clone(),
                fg,
            );
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Button, true, selected, &label)
            });
            if resp
                .on_hover_text(format!("Set text size to {label}"))
                .clicked()
            {
                *picked = Some(preset);
            }
        }
    };
    if horizontal {
        if let Some(next) = render_text_size_drag(ui, palette, current_size, a11y.large_targets) {
            picked = Some(next);
        }
        draw_presets(ui, &mut picked);
    } else {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            draw_presets(ui, &mut picked);
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if let Some(next) = render_text_size_drag(ui, palette, current_size, a11y.large_targets)
            {
                picked = Some(next);
            }
        });
    }
    picked
}

impl PaintApp {
    fn dispatch_select_action(&mut self, action: SelectAction) {
        match action {
            SelectAction::Cut => self.run_omni_command(OmniCommand::Shortcut(ShortcutCommand::Cut)),
            SelectAction::Copy => {
                self.run_omni_command(OmniCommand::Shortcut(ShortcutCommand::Copy));
            }
            SelectAction::Paste => {
                self.run_omni_command(OmniCommand::Shortcut(ShortcutCommand::Paste));
            }
            SelectAction::Crop => self.state.crop_to_selection(),
            SelectAction::FlipH => {
                self.run_omni_command(OmniCommand::Transform(ImageTransform::FlipHorizontal));
            }
            SelectAction::FlipV => {
                self.run_omni_command(OmniCommand::Transform(ImageTransform::FlipVertical));
            }
        }
    }

    fn render_decrease_brush_button(&mut self, ui: &mut egui::Ui, size: u16) {
        if compact_icon_action_button(
            ui,
            ActionGlyph::Minus,
            size > MIN_BRUSH_SIZE,
            "Decrease brush size",
            "Decrease brush size ([)",
        )
        .clicked()
        {
            self.state.decrement_brush_size();
        }
    }

    fn render_increase_brush_button(&mut self, ui: &mut egui::Ui, size: u16) {
        if compact_icon_action_button(
            ui,
            ActionGlyph::Plus,
            size < MAX_BRUSH_SIZE,
            "Increase brush size",
            "Increase brush size (])",
        )
        .clicked()
        {
            self.state.increment_brush_size();
        }
    }

    fn render_color_controls_row(&mut self, ui: &mut egui::Ui, palette: ThemePalette) {
        self.render_fg_bg_stack(ui, palette);

        let mut fg = to_color32(self.state.primary_color);
        if ui.color_edit_button_srgba(&mut fg).changed() {
            self.state.set_primary_color(from_color32(fg));
        }

        if compact_icon_action_button(
            ui,
            ActionGlyph::Swap,
            true,
            "Swap",
            "Swap primary & secondary colors",
        )
        .clicked()
        {
            self.state.swap_colors();
        }

        if compact_icon_action_button(
            ui,
            ActionGlyph::ResetColors,
            true,
            "Reset colors",
            "Reset FG/BG to black & white",
        )
        .clicked()
        {
            self.state.reset_colors();
        }
    }

    fn stroke_preview_params(&self, tool: Tool) -> (bool, BrushTip, bool, Color, u16) {
        let is_eraser = tool == Tool::Eraser;
        let show_tips = matches!(tool, Tool::Pencil | Tool::Eraser);
        let preview_tip = if show_tips {
            self.state.brush_tip()
        } else {
            BrushTip::Round
        };
        let stamp_color = if is_eraser {
            self.state.secondary_color
        } else {
            self.state.primary_color
        };
        (
            show_tips,
            preview_tip,
            is_eraser,
            stamp_color,
            self.state.style.size,
        )
    }

    fn render_stroke_controls_sidebar(&mut self, ui: &mut egui::Ui, include_fill_toggle: bool) {
        let checker_id = self.checker_texture(ui.ctx()).id();
        let (show_tips, preview_tip, is_eraser, stamp_color, size) =
            self.stroke_preview_params(self.state.tool);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            paint_stamp_preview(
                ui,
                checker_id,
                36.0,
                size,
                preview_tip,
                stamp_color,
                is_eraser,
            );
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                if let Some(next) = brush_drag_value(ui, size) {
                    self.state.set_brush_size(next);
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    self.render_decrease_brush_button(ui, size);
                    self.render_increase_brush_button(ui, size);
                });
            });
        });

        if show_tips {
            ui.add_space(4.0);
            if let Some(tip) = render_brush_tip_cards(ui, self.state.brush_tip(), false) {
                self.state.set_brush_tip(tip);
            }
        }

        ui.add_space(4.0);
        if let Some(stop) = render_pip_gauge(ui, self.state.style.size, 152.0) {
            self.state.set_brush_size(stop);
        }

        ui.add_space(4.0);
        if let Some(preset) = render_brush_dot_cards(ui, self.state.style.size, false) {
            self.state.set_brush_size(preset);
        }

        if include_fill_toggle {
            ui.add_space(4.0);
            if let Some(filled) = render_shape_fill_toggle(ui, self.state.style.filled, false) {
                self.state.set_filled(filled);
            }
        }
    }

    fn render_select_grid_sidebar(&mut self, ui: &mut egui::Ui) {
        let items = select_action_descriptors(self.state.selection.is_some());
        let mut fired = None;
        egui::Grid::new("select_options_grid")
            .num_columns(3)
            .spacing([4.0, 4.0])
            .show(ui, |ui| {
                for (idx, (action, glyph, label, enabled)) in items.into_iter().enumerate() {
                    if select_action_tile(ui, glyph, label, enabled, 48.0).clicked() {
                        fired = Some(action);
                    }
                    if idx % 3 == 2 {
                        ui.end_row();
                    }
                }
            });
        if let Some(action) = fired {
            self.dispatch_select_action(action);
        }
    }

    /// Renders the contextual `02 // <TOOL>` options section inside the 176 pt sidebar.
    pub(super) fn render_tool_options_section(&mut self, ui: &mut egui::Ui) {
        let palette = theme::active_palette(ui.ctx());
        let tool = self.state.tool;
        let badge = match tool {
            Tool::Pencil | Tool::Eraser if self.state.brush_tip() != BrushTip::Round => {
                format!(
                    "{} px · {}",
                    self.state.style.effective_stamp_size(),
                    brush_tip_code(self.state.brush_tip())
                )
            }
            Tool::Pencil | Tool::Eraser | Tool::Line | Tool::Rect | Tool::Ellipse => {
                format!("{} px", self.state.style.size)
            }
            Tool::Text => format!("{} px", self.state.font_size),
            Tool::Select => self.state.selection.as_ref().map_or_else(
                || "none".to_owned(),
                |s| {
                    let b = s.bounds;
                    format!("{}×{}", b.width, b.height)
                },
            ),
            Tool::Fill | Tool::Eyedropper => "RGB".to_owned(),
        };
        section_header_row(ui, &tool_options_header(tool), &badge);
        ui.add_space(3.0);

        match tool {
            Tool::Pencil | Tool::Eraser | Tool::Line => {
                self.render_stroke_controls_sidebar(ui, false);
            }
            Tool::Rect | Tool::Ellipse => {
                self.render_stroke_controls_sidebar(ui, true);
            }
            Tool::Text => {
                if let Some(next_size) =
                    render_text_size_controls(ui, palette, self.state.font_size, false)
                {
                    self.state.set_font_size(next_size);
                }
            }
            Tool::Select => self.render_select_grid_sidebar(ui),
            Tool::Fill | Tool::Eyedropper => {
                render_color_telemetry(
                    ui,
                    palette,
                    self.state.primary_color,
                    self.state.secondary_color,
                    36.0,
                    false,
                );
            }
        }
    }

    /// Renders the `03 // COLORS` section inside the 176 pt sidebar.
    pub(super) fn render_colors_section(&mut self, ui: &mut egui::Ui) {
        let palette = theme::active_palette(ui.ctx());
        section_header_row(ui, "03 // COLORS", "16C");
        ui.add_space(4.0);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            self.render_color_controls_row(ui, palette);
        });

        ui.add_space(3.0);
        render_framed_hex_chip(ui, palette, self.state.primary_color);

        ui.add_space(4.0);
        self.render_palette_16_grid(ui, palette, false);
    }

    fn render_fg_bg_stack(&mut self, ui: &mut egui::Ui, palette: ThemePalette) {
        let a11y = theme::active_a11y(ui.ctx());
        let (stack_rect, stack_resp) =
            ui.allocate_exact_size(egui::vec2(34.0, 32.0), egui::Sense::click());
        let bg_rect = egui::Rect::from_min_size(
            egui::pos2(stack_rect.max.x - 20.0, stack_rect.max.y - 20.0),
            egui::vec2(20.0, 20.0),
        );
        let fg_rect = egui::Rect::from_min_size(stack_rect.min, egui::vec2(20.0, 20.0));
        let radius = egui::CornerRadius::same(palette.radius_frame.min(2));

        ui.painter()
            .rect_filled(bg_rect, radius, to_color32(self.state.secondary_color));
        ui.painter().rect_stroke(
            bg_rect,
            radius,
            palette.hairline_stroke(),
            egui::StrokeKind::Inside,
        );
        ui.painter()
            .rect_filled(fg_rect, radius, to_color32(self.state.primary_color));
        ui.painter().rect_stroke(
            fg_rect,
            radius,
            egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.accent_coral),
            egui::StrokeKind::Inside,
        );
        if stack_resp.has_focus() {
            theme::paint_focus_ring(ui.painter(), stack_rect, palette, a11y);
        }
        reveal_on_focus_gain(ui, &stack_resp);
        let fg_hex = format_hex_rgb(self.state.primary_color);
        let bg_hex = format_hex_rgb(self.state.secondary_color);
        stack_resp.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                true,
                format!("FG/BG colors (FG {fg_hex}, BG {bg_hex}) — click to swap"),
            )
        });
        if stack_resp
            .on_hover_text("Click to swap FG / BG colors")
            .clicked()
        {
            self.state.swap_colors();
        }
    }

    fn render_palette_16_grid(
        &mut self,
        ui: &mut egui::Ui,
        palette: ThemePalette,
        horizontal_strip: bool,
    ) {
        let large = theme::active_a11y(ui.ctx()).large_targets;
        let swatch_size = if large {
            theme::LARGE_TARGET_MIN
        } else {
            PALETTE_SWATCH_SIZE
        };
        let columns = if large && !horizontal_strip { 4 } else { 8 };
        let gap = if large { 4.0 } else { 2.0 };
        egui::Grid::new("palette_16")
            .num_columns(columns)
            .min_col_width(swatch_size)
            .spacing([gap, gap])
            .show(ui, |ui| {
                for (idx, color) in PALETTE_16.iter().copied().enumerate() {
                    self.render_swatch_cell(ui, palette, color, swatch_size);
                    if idx % columns == columns - 1 {
                        ui.end_row();
                    }
                }
            });
    }

    fn render_swatch_cell(
        &mut self,
        ui: &mut egui::Ui,
        palette: ThemePalette,
        color: Color,
        swatch_size: f32,
    ) {
        let a11y = theme::active_a11y(ui.ctx());
        let (rect, resp) =
            ui.allocate_exact_size(egui::vec2(swatch_size, swatch_size), egui::Sense::click());
        let is_primary = color == self.state.primary_color;
        let border = if is_primary {
            egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.accent_coral)
        } else if color == self.state.secondary_color {
            egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.accent_lavender)
        } else if resp.hovered() {
            egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.text)
        } else {
            palette.subtle_stroke()
        };
        let swatch_radius = palette.radius_frame.min(2);
        ui.painter()
            .rect_filled(rect, swatch_radius, to_color32(color));
        ui.painter()
            .rect_stroke(rect, swatch_radius, border, egui::StrokeKind::Inside);
        if resp.has_focus() {
            theme::paint_focus_ring(ui.painter(), rect, palette, a11y);
        }
        reveal_on_focus_gain(ui, &resp);
        let name = palette_color_name(color);
        let label = format!("{name} ({})", format_hex_rgb(color));
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, is_primary, label.clone())
        });
        let resp = resp.on_hover_text(label);
        if resp.clicked_by(egui::PointerButton::Secondary) {
            self.state.set_secondary_color(color);
        } else if resp.clicked() {
            self.state.set_primary_color(color);
        }
    }

    fn render_strip_stroke_controls(&mut self, ui: &mut egui::Ui, tool: Tool) {
        let checker_id = self.checker_texture(ui.ctx()).id();
        let (show_tips, preview_tip, is_eraser, stamp_color, size) =
            self.stroke_preview_params(tool);
        paint_stamp_preview(
            ui,
            checker_id,
            28.0,
            size,
            preview_tip,
            stamp_color,
            is_eraser,
        );
        if show_tips && let Some(tip) = render_brush_tip_cards(ui, self.state.brush_tip(), true) {
            self.state.set_brush_tip(tip);
        }
        self.render_decrease_brush_button(ui, size);
        if let Some(stop) = render_pip_gauge(ui, size, 96.0) {
            self.state.set_brush_size(stop);
        }
        self.render_increase_brush_button(ui, size);
        if let Some(next) = brush_drag_value(ui, size) {
            self.state.set_brush_size(next);
        }
        if let Some(preset) = render_brush_dot_cards(ui, self.state.style.size, true) {
            self.state.set_brush_size(preset);
        }
        if matches!(tool, Tool::Rect | Tool::Ellipse)
            && let Some(filled) = render_shape_fill_toggle(ui, self.state.style.filled, true)
        {
            self.state.set_filled(filled);
        }
    }

    fn render_strip_select_actions(&mut self, ui: &mut egui::Ui) {
        let items = select_action_descriptors(self.state.selection.is_some());
        let mut fired = None;
        for (action, glyph, label, enabled) in items {
            if select_action_tile(ui, glyph, label, enabled, 44.0).clicked() {
                fired = Some(action);
            }
        }
        if let Some(action) = fired {
            self.dispatch_select_action(action);
        }
    }

    /// Renders contextual tool options and all 16 palette swatches in the horizontal top strip.
    pub(super) fn render_tool_options_strip_contents(&mut self, ui: &mut egui::Ui) {
        let palette = theme::active_palette(ui.ctx());
        let tool = self.state.tool;
        ui.label(mono(ui.ctx(), tool_options_header(tool), 10.5, palette.spark).strong());
        ui.separator();

        match tool {
            Tool::Pencil | Tool::Eraser | Tool::Line | Tool::Rect | Tool::Ellipse => {
                self.render_strip_stroke_controls(ui, tool);
            }
            Tool::Text => {
                if let Some(next) =
                    render_text_size_controls(ui, palette, self.state.font_size, true)
                {
                    self.state.set_font_size(next);
                }
            }
            Tool::Select => self.render_strip_select_actions(ui),
            Tool::Fill | Tool::Eyedropper => {
                render_color_telemetry(
                    ui,
                    palette,
                    self.state.primary_color,
                    self.state.secondary_color,
                    26.0,
                    true,
                );
            }
        }

        ui.separator();
        self.render_color_controls_row(ui, palette);
        render_framed_hex_chip(ui, palette, self.state.primary_color);
        self.render_palette_16_grid(ui, palette, true);
    }
}
