use eframe::egui;

use super::PaintApp;
use crate::preferences::{ChromeDensity, UserPreferences};
use crate::state::{ActiveModal, ActiveSelection, PreferencesStorage};
use crate::theme;

fn click_events(pos: egui::Pos2) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(pos),
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        },
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        },
    ]
}

fn key_tap(key: egui::Key) -> Vec<egui::Event> {
    vec![
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        },
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        },
    ]
}

fn run_on(
    ctx: &egui::Context,
    app: &mut PaintApp,
    screen: egui::Rect,
    ppp: f32,
    events: Vec<egui::Event>,
) -> Vec<egui::epaint::ClippedShape> {
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            viewports: std::iter::once((
                egui::ViewportId::ROOT,
                egui::ViewportInfo {
                    native_pixels_per_point: Some(ppp),
                    ..Default::default()
                },
            ))
            .collect(),
            events,
            ..Default::default()
        },
        |ui| app.render_ui(ui),
    );
    out.textures_delta.clear();
    out.shapes
}

fn find_text(
    shapes: &[egui::epaint::ClippedShape],
    label: &str,
) -> Option<(egui::Rect, egui::Rect)> {
    shapes.iter().find_map(|c| match &c.shape {
        egui::Shape::Text(t) if t.galley.text() == label => Some((
            egui::Rect::from_min_size(t.pos, t.galley.size()),
            c.clip_rect,
        )),
        _ => None,
    })
}

fn open_edit_menu_at_290(
    ctx: &egui::Context,
    app: &mut PaintApp,
    screen: egui::Rect,
) -> Vec<egui::epaint::ClippedShape> {
    let shapes = run_on(ctx, app, screen, 1.0, vec![]);
    let (edit_rect, _) = find_text(&shapes, "Edit").expect("Edit menu rendered");
    let _ = run_on(ctx, app, screen, 1.0, click_events(edit_rect.center()));
    let _ = run_on(ctx, app, screen, 1.0, vec![]);
    run_on(ctx, app, screen, 1.0, vec![])
}

#[test]
fn dropdown_stays_open_on_scrollbar_track_click_and_dismisses_on_esc_outside_and_command() {
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 290.0));
    let mut app = PaintApp::from_loaded_preferences(&ctx, UserPreferences::default());
    app.state
        .set_preferences_storage(PreferencesStorage::MemoryOnly);

    let open = open_edit_menu_at_290(&ctx, &mut app, screen);
    let (undo_rect, popup_clip) = find_text(&open, "Undo").expect("Undo visible in Edit");
    let ds = theme::ThemePalette::dawn_signalis();
    let popup_frame = open
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if r.fill == ds.panel
                    && r.rect.contains_rect(undo_rect)
                    && r.rect.width() >= 190.0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("Edit popup frame rendered");
    assert!(
        popup_frame.bottom() <= screen.max.y,
        "Edit popup frame {popup_frame:?} must fit inside viewport {screen:?}"
    );
    // Click near the bottom-right corner of the scrollable menu popup (below the thumb track).
    let track_pos = egui::pos2(popup_clip.right() - 4.0, popup_clip.bottom() - 8.0);
    assert!(track_pos.y > undo_rect.bottom());
    let after_track = run_on(&ctx, &mut app, screen, 1.0, click_events(track_pos));
    assert!(
        find_text(&after_track, "Undo").is_some(),
        "clicking scrollbar track must not close the Edit dropdown"
    );

    // Escape dismisses the dropdown.
    let _ = run_on(&ctx, &mut app, screen, 1.0, key_tap(egui::Key::Escape));
    let after_esc = run_on(&ctx, &mut app, screen, 1.0, vec![]);
    assert!(
        find_text(&after_esc, "Undo").is_none(),
        "Escape closes menu"
    );

    // Outside click dismisses the dropdown.
    let _ = open_edit_menu_at_290(&ctx, &mut app, screen);
    let _ = run_on(
        &ctx,
        &mut app,
        screen,
        1.0,
        click_events(egui::pos2(580.0, 200.0)),
    );
    let after_outside = run_on(&ctx, &mut app, screen, 1.0, vec![]);
    assert!(
        find_text(&after_outside, "Undo").is_none(),
        "outside click closes menu"
    );

    // Explicit command click closes dropdown and runs command.
    let reopened = open_edit_menu_at_290(&ctx, &mut app, screen);
    let (clear_rect, _) = find_text(&reopened, "Clear Canvas").expect("Clear Canvas visible");
    let _ = run_on(
        &ctx,
        &mut app,
        screen,
        1.0,
        click_events(clear_rect.center()),
    );
    let after_cmd = run_on(&ctx, &mut app, screen, 1.0, vec![]);
    assert!(find_text(&after_cmd, "Undo").is_none());
}

#[test]
fn dropdown_arrow_navigation_scrolls_newly_focused_settings_into_view() {
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 290.0));
    let mut app = PaintApp::from_loaded_preferences(&ctx, UserPreferences::default());
    app.state
        .set_preferences_storage(PreferencesStorage::MemoryOnly);

    let initial_open = open_edit_menu_at_290(&ctx, &mut app, screen);
    let initially_unclipped = find_text(&initial_open, "Settings...").is_some_and(|(r, c)| {
        r.top() >= c.top() - 0.5 && r.bottom() <= c.bottom() + 0.5 && r.bottom() <= screen.bottom()
    });
    assert!(
        !initially_unclipped,
        "Settings... should start clipped outside the 290pt Edit dropdown scroll clip"
    );
    // Navigate down across all Edit items until Settings... receives keyboard focus.
    let mut settings_visible = None;
    for _ in 0..16 {
        let _ = run_on(&ctx, &mut app, screen, 1.0, key_tap(egui::Key::ArrowDown));
        let frame = run_on(&ctx, &mut app, screen, 1.0, vec![]);
        if let Some((rect, clip)) = find_text(&frame, "Settings...")
            && rect.top() >= clip.top() - 0.5
            && rect.bottom() <= clip.bottom() + 0.5
            && rect.bottom() <= screen.bottom()
        {
            settings_visible = Some((rect, clip));
        }
    }
    let (rect, clip) = settings_visible.expect("Settings... scrolled into view by arrow keys");
    assert!(rect.top() >= clip.top() - 0.5 && rect.bottom() <= clip.bottom() + 0.5);

    // Manual scroll away while focus is unchanged must not snap back.
    let _ = run_on(
        &ctx,
        &mut app,
        screen,
        1.0,
        vec![
            egui::Event::PointerMoved(rect.center()),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, 320.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
            },
        ],
    );
    let after_scroll = run_on(&ctx, &mut app, screen, 1.0, vec![]);
    let (undo_rect, undo_clip) = find_text(&after_scroll, "Undo").expect("Undo visible again");
    assert!(
        undo_rect.top() >= undo_clip.top() - 0.5,
        "manual scroll back to top should stay put while focus is unchanged"
    );

    // Refocus Settings... by advancing ArrowDown until the focus stroke sits on Settings...,
    // then activate with Enter.
    let ds = theme::ThemePalette::dawn_signalis();
    let _ = run_on(&ctx, &mut app, screen, 1.0, key_tap(egui::Key::Escape));
    let _ = open_edit_menu_at_290(&ctx, &mut app, screen);
    let mut settings_focused = false;
    for _ in 0..16 {
        let _ = run_on(&ctx, &mut app, screen, 1.0, key_tap(egui::Key::ArrowDown));
        let frame = run_on(&ctx, &mut app, screen, 1.0, vec![]);
        if let Some((s_rect, s_clip)) = find_text(&frame, "Settings...")
            && s_rect.top() >= s_clip.top() - 0.5
            && s_rect.bottom() <= s_clip.bottom() + 0.5
            && frame.iter().any(|c| {
                matches!(
                    &c.shape,
                    egui::Shape::Rect(r)
                        if r.stroke.color == ds.accent_lavender
                            && r.rect.contains_rect(s_rect)
                )
            })
        {
            settings_focused = true;
            break;
        }
    }
    assert!(
        settings_focused,
        "ArrowDown focuses revealed Settings... row"
    );
    let _ = run_on(&ctx, &mut app, screen, 1.0, key_tap(egui::Key::Enter));
    assert!(
        matches!(app.state.modal, ActiveModal::Settings(_)),
        "Enter activates revealed Settings... row"
    );
}

#[test]
fn compact_sidebar_tool_glyphs_stay_inside_tiles_at_quarter_dpi() {
    let ds = theme::ThemePalette::dawn_signalis();
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 900.0));
    let prefs = UserPreferences {
        chrome_density: ChromeDensity::Compact,
        show_shortcut_hints: true,
        ..UserPreferences::default()
    };
    let mut app = PaintApp::from_loaded_preferences(&ctx, prefs);
    app.state
        .set_preferences_storage(PreferencesStorage::MemoryOnly);
    app.state.tool = crust_core::Tool::Select;

    let _ = run_on(&ctx, &mut app, screen, 0.25, vec![]);
    let shapes = run_on(&ctx, &mut app, screen, 0.25, vec![]);

    // Active Select tile has accent_coral fill in the left sidebar.
    let select_tile = shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if r.fill == ds.accent_coral
                    && r.rect.left() < 120.0
                    && r.rect.top() < 160.0
                    && r.rect.width() >= 40.0
                    && r.rect.height() >= 40.0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("compact Select tool tile rendered at 0.25 ppp");
    let select_cells: Vec<egui::Rect> = shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Mesh(m) => Some(m),
            _ => None,
        })
        .flat_map(|m| m.vertices.as_chunks::<4>().0.iter())
        .filter_map(|q| {
            let rect = egui::Rect::from_points(&[q[0].pos, q[1].pos, q[2].pos, q[3].pos]);
            (q.iter().all(|v| v.color == ds.viewport)
                && rect.width() <= 4.2
                && rect.height() <= 4.2
                && rect.center().x >= select_tile.left() - 10.0
                && rect.center().x <= select_tile.right() + 10.0
                && rect.center().y >= select_tile.top() - 16.0
                && rect.center().y <= select_tile.bottom() + 20.0)
                .then_some(rect)
        })
        .collect();
    assert!(!select_cells.is_empty(), "Select bitmap cells rendered");
    for cell in select_cells {
        assert!(
            select_tile.expand(0.1).contains_rect(cell),
            "Select bitmap cell {cell:?} overflows tile {select_tile:?} at 0.25 ppp"
        );
    }
    // Next row tile must begin strictly below Select tile.
    let next_row_top = shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if r.fill == ds.ground
                    && r.rect.left() < 120.0
                    && (r.rect.left() - select_tile.left()).abs() < 2.0
                    && r.rect.top() > select_tile.top() + 5.0
                    && r.rect.width() >= 40.0
                    && r.rect.height() >= 40.0 =>
            {
                Some(r.rect.top())
            }
            _ => None,
        })
        .min_by(f32::total_cmp)
        .expect("next row tile rendered below Select tile");
    assert!(
        next_row_top >= select_tile.bottom(),
        "next row tile starts at {next_row_top} above Select tile bottom {}",
        select_tile.bottom()
    );
}

fn settle_scroll(
    ctx: &egui::Context,
    app: &mut PaintApp,
    screen: egui::Rect,
) -> Vec<egui::epaint::ClippedShape> {
    let base_t = ctx.input(|i| i.time);
    let mut prev_rect = app.canvas_rect;
    let mut stable_frames = 0_usize;
    let mut shapes = Vec::new();
    for step in 0..30_u32 {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(f64::from(step + 1).mul_add(0.05, base_t)),
                ..Default::default()
            },
            |ui| app.render_ui(ui),
        );
        out.textures_delta.clear();
        shapes = out.shapes;
        if app.canvas_rect == prev_rect {
            stable_frames += 1;
            if stable_frames >= 3 {
                break;
            }
        } else {
            stable_frames = 0;
            prev_rect = app.canvas_rect;
        }
    }
    shapes
}

#[test]
fn visible_east_selection_grip_wins_drag_over_vertical_scrollbar() {
    let ds = theme::ThemePalette::dawn_signalis();
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 400.0));
    let mut app = PaintApp::from_loaded_preferences(&ctx, UserPreferences::default());
    app.state
        .set_preferences_storage(PreferencesStorage::MemoryOnly);
    // Canvas larger than the viewport so both scrollbars appear.
    app.state.canvas =
        crust_core::Canvas::new(500, 400, crust_core::Color::WHITE).expect("500x400 canvas");
    app.state.set_zoom(1.0);
    app.state.texture_dirty = true;
    app.state.selection = Some(ActiveSelection {
        bounds: crust_core::SelectionRect::new(0, 0, 500, 400).expect("full-canvas selection"),
        floating: None,
    });

    let _ = run_on(&ctx, &mut app, screen, 1.0, vec![]);
    let _ = run_on(&ctx, &mut app, screen, 1.0, vec![]);
    let target_x = screen.right() - 16.0;
    // Scroll until the east selection grip lands inside the vertical scrollbar strip.
    for _ in 0..20 {
        let cur = app.canvas_rect.expect("canvas_rect");
        if cur.right() <= target_x + 2.0 {
            break;
        }
        let step_x = (target_x - cur.right()).max(-30.0);
        let _ = run_on(
            &ctx,
            &mut app,
            screen,
            1.0,
            vec![
                egui::Event::PointerMoved(egui::pos2(400.0, 200.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(step_x, -20.0),
                    modifiers: egui::Modifiers::NONE,
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                },
            ],
        );
    }
    let scrolled = settle_scroll(&ctx, &mut app, screen);
    let canvas_mid = app.canvas_rect.expect("scrolled canvas_rect");
    let east_grip = scrolled
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if (r.fill == ds.spark || r.fill == ds.accent_coral)
                    && (r.rect.width() - 6.0).abs() < 0.1
                    && (r.rect.height() - 6.0).abs() < 0.1
                    && r.rect.center().x > canvas_mid.left() + 100.0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .max_by(|a, b| a.center().x.total_cmp(&b.center().x))
        .unwrap_or_else(|| panic!("visible east selection grip painted (mid={canvas_mid:?})"));
    assert!(
        east_grip.center().x >= screen.right() - 28.0,
        "east grip {east_grip:?} should overlap the vertical scrollbar strip"
    );
    let press = east_grip.center();
    let drag_to = egui::pos2(press.x - 24.0, press.y);
    let btn = |pos, pressed| {
        vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }]
    };
    let _ = run_on(
        &ctx,
        &mut app,
        screen,
        1.0,
        vec![egui::Event::PointerMoved(press)],
    );
    let canvas_before_press = app.canvas_rect;
    let _ = run_on(&ctx, &mut app, screen, 1.0, btn(press, true));
    let _ = run_on(
        &ctx,
        &mut app,
        screen,
        1.0,
        vec![egui::Event::PointerMoved(drag_to)],
    );
    let _ = run_on(&ctx, &mut app, screen, 1.0, btn(drag_to, false));
    let _ = run_on(&ctx, &mut app, screen, 1.0, vec![]);
    let sel_w = app.state.selection_outline_rect().expect("selection").2;
    assert!(sel_w < 500, "expected selection width < 500, got {sel_w}");
    assert_eq!(
        app.canvas_rect, canvas_before_press,
        "drag must not scroll canvas"
    );
    assert_eq!(app.state.canvas.width(), 500);
    assert_eq!(app.state.canvas.height(), 400);
}

#[test]
fn active_selection_handle_commits_when_dragged_outside_visible_clip() {
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 400.0));
    let mut app = PaintApp::from_loaded_preferences(&ctx, UserPreferences::default());
    app.state
        .set_preferences_storage(PreferencesStorage::MemoryOnly);
    app.state.canvas =
        crust_core::Canvas::new(120, 80, crust_core::Color::WHITE).expect("120x80 canvas");
    app.state.set_zoom(4.0);
    app.state.texture_dirty = true;
    app.state.selection = Some(ActiveSelection {
        bounds: crust_core::SelectionRect::new(0, 0, 20, 20).expect("initial selection"),
        floating: None,
    });
    let _ = run_on(&ctx, &mut app, screen, 1.0, vec![]);
    let _ = run_on(&ctx, &mut app, screen, 1.0, vec![]);
    let canvas = app.canvas_rect.expect("canvas_rect populated");
    let east_press = egui::pos2(
        20.0_f32.mul_add(4.0, canvas.left()),
        10.0_f32.mul_add(4.0, canvas.top()),
    );
    let outside_viewport = egui::pos2(screen.right() + 120.0, east_press.y);
    let btn = |pos, pressed| {
        vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }]
    };

    let _ = run_on(
        &ctx,
        &mut app,
        screen,
        1.0,
        vec![egui::Event::PointerMoved(east_press)],
    );
    let _ = run_on(&ctx, &mut app, screen, 1.0, btn(east_press, true));
    let _ = run_on(
        &ctx,
        &mut app,
        screen,
        1.0,
        vec![egui::Event::PointerMoved(outside_viewport)],
    );
    assert!(
        app.state.selection_resize_drag.is_some(),
        "selection resize drag should stay active while dragged outside clip"
    );
    let _ = run_on(&ctx, &mut app, screen, 1.0, btn(outside_viewport, false));
    let _ = run_on(&ctx, &mut app, screen, 1.0, vec![]);

    assert!(
        app.state.selection_resize_drag.is_none(),
        "releasing dragged handle outside visible_clip must clear selection_resize_drag"
    );
    let resized_w = app.state.selection_outline_rect().expect("selection").2;
    assert!(
        resized_w > 20,
        "expected resized selection width > 20, got {resized_w}"
    );
    // Normal canvas drawing works immediately after release (not frozen).
    app.state.tool = crust_core::Tool::Pencil;
    let draw_pos = egui::pos2(canvas.left() + 6.0, canvas.top() + 6.0);
    let _ = run_on(
        &ctx,
        &mut app,
        screen,
        1.0,
        vec![egui::Event::PointerMoved(draw_pos)],
    );
    let _ = run_on(&ctx, &mut app, screen, 1.0, btn(draw_pos, true));
    let _ = run_on(&ctx, &mut app, screen, 1.0, btn(draw_pos, false));
    assert!(
        app.state.canvas.is_dirty(),
        "canvas interaction must be restored after out-of-clip handle release"
    );
}

#[test]
fn failed_update_relaunch_keeps_window_open_and_surfaces_error() {
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    app.state.exit_action = crate::state::ExitAction::Restart(std::path::PathBuf::from(
        "/nonexistent/crust-updated-binary-for-test",
    ));

    let cmds = crate::app::tests::run_frame_commands(&ctx, &mut app, egui::RawInput::default());
    assert_eq!(app.state.exit_action, crate::state::ExitAction::None);
    assert!(!cmds.contains(&egui::ViewportCommand::Close));
    assert!(
        app.state.status_message.contains("Restart failed:"),
        "expected restart error in status_message, got: {}",
        app.state.status_message
    );
}

#[test]
fn auto_update_preference_controls_startup_check() {
    let ctx = egui::Context::default();
    let disabled = PaintApp::from_loaded_preferences(
        &ctx,
        UserPreferences {
            auto_update: false,
            ..UserPreferences::default()
        },
    );
    assert!(disabled.update_rx.is_none());
    assert_eq!(disabled.state.modal, ActiveModal::None);

    let enabled = PaintApp::from_loaded_preferences(
        &ctx,
        UserPreferences {
            auto_update: true,
            ..UserPreferences::default()
        },
    );
    assert!(enabled.update_rx.is_some());
    assert_eq!(enabled.state.modal, ActiveModal::None);
}

#[test]
fn dismissed_manual_update_check_retains_result_without_reopening() {
    let mut app = PaintApp::new();
    let (tx, rx) = std::sync::mpsc::channel();
    app.state.open_check_updates_modal();
    app.update_rx = Some(rx);
    app.pending_update_notify = false;
    app.state.close_modal();
    assert_eq!(app.state.modal, ActiveModal::None);

    tx.send(crate::updates::UpdateCheckState::UpdateAvailable {
        current: "0.1.0".to_owned(),
        latest: "9.9.9".to_owned(),
        tag_name: "v9.9.9".to_owned(),
        release_name: "v9.9.9".to_owned(),
        release_url: crate::updates::RELEASES_URL.to_owned(),
        notes_excerpt: None,
    })
    .unwrap();
    app.pump_update_check();

    assert_eq!(app.state.modal, ActiveModal::None);
    assert!(matches!(
        app.state.update_check,
        crate::updates::UpdateCheckState::UpdateAvailable { ref latest, .. } if latest == "9.9.9"
    ));
}

#[test]
fn startup_update_notification_defers_until_active_shape_drag_finishes() {
    let mut app = PaintApp::new();
    let (tx, rx) = std::sync::mpsc::channel();
    app.update_rx = Some(rx);
    app.pending_update_notify = true;

    app.state.set_tool(crust_core::Tool::Rect);
    app.state.begin_stroke(
        crust_core::Point::new(1, 1),
        crate::state::PointerButton::Primary,
    );
    app.state.continue_stroke(crust_core::Point::new(5, 5));
    assert!(app.state.drag.is_some());

    tx.send(crate::updates::UpdateCheckState::UpdateAvailable {
        current: "0.1.0".to_owned(),
        latest: "9.9.9".to_owned(),
        tag_name: "v9.9.9".to_owned(),
        release_name: "v9.9.9".to_owned(),
        release_url: crate::updates::RELEASES_URL.to_owned(),
        notes_excerpt: None,
    })
    .unwrap();
    app.pump_update_check();

    assert_eq!(app.state.modal, ActiveModal::None);
    assert!(app.state.drag.is_some());
    assert!(app.pending_update_notify);

    app.state.end_stroke();
    assert!(app.state.drag.is_none());
    app.pump_update_check();

    assert_eq!(app.state.modal, ActiveModal::None);
    assert!(app.state.update_popup.is_some());
    assert_eq!(
        app.state.update_popup.as_ref().map(|p| p.latest.as_str()),
        Some("9.9.9")
    );
    assert!(!app.pending_update_notify);
}

#[test]
fn web_focus_update_cooldown_and_version_tag_formatting() {
    use super::super::update_popup::{
        WEB_FOCUS_UPDATE_COOLDOWN_SECS, format_version_tag, should_spawn_web_focus_update_check,
    };

    // Single `v` prefix normalization (never `vv0.2.0`).
    assert_eq!(format_version_tag("0.2.0"), "v0.2.0");
    assert_eq!(format_version_tag("v0.2.0"), "v0.2.0");
    assert_eq!(format_version_tag("vv0.2.0"), "v0.2.0");
    assert_eq!(format_version_tag("  V1.0.0  "), "v1.0.0");

    // Focus-return cooldown gating (300s).
    assert!(!should_spawn_web_focus_update_check(
        true, true, 500.0, None, false
    ));
    assert!(!should_spawn_web_focus_update_check(
        false, false, 500.0, None, false
    ));
    assert!(!should_spawn_web_focus_update_check(
        false, true, 500.0, None, true
    ));
    assert!(!should_spawn_web_focus_update_check(
        false,
        true,
        f64::NAN,
        None,
        false
    ));
    assert!(should_spawn_web_focus_update_check(
        false, true, 10.0, None, false
    ));
    assert!(!should_spawn_web_focus_update_check(
        false,
        true,
        10.0 + WEB_FOCUS_UPDATE_COOLDOWN_SECS - 1.0,
        Some(10.0),
        false
    ));
    assert!(should_spawn_web_focus_update_check(
        false,
        true,
        10.0 + WEB_FOCUS_UPDATE_COOLDOWN_SECS,
        Some(10.0),
        false
    ));
    assert!(!should_spawn_web_focus_update_check(
        false,
        true,
        100.0,
        Some(200.0),
        false
    ));

    // Skipped or dismissed versions suppress popup notifications until a newer SemVer arrives.
    let mut app = PaintApp::new();
    assert!(app.notify_update_available(
        "0.1.0",
        "0.2.0",
        "Crust 0.2.0",
        crate::updates::RELEASES_URL
    ));
    app.state.dismiss_update_popup();
    assert!(!app.has_update_popup());
    assert!(!app.notify_update_available(
        "0.1.0",
        "v0.2.0",
        "Crust 0.2.0",
        crate::updates::RELEASES_URL
    ));
    assert!(app.notify_update_available(
        "0.1.0",
        "0.2.1",
        "Crust 0.2.1",
        crate::updates::RELEASES_URL
    ));
    app.state.skip_update_popup_version();
    assert_eq!(app.skipped_update_version(), Some("0.2.1"));
    assert!(!app.notify_update_available(
        "0.1.0",
        "0.2.1",
        "Crust 0.2.1",
        crate::updates::RELEASES_URL
    ));
}
