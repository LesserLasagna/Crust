use crust_core::{Color, ImageTransform, Tool};

use super::super::commands::COMMANDS;
use super::super::omni_bar::omni_matches;
use super::super::{ActiveModal, OmniBarDraft, OmniCommand, PaintAppState, ShortcutCommand};
use super::small_state;

fn labels(query: &str) -> Vec<&'static str> {
    omni_matches(query).iter().map(|e| e.label).collect()
}

fn draft(state: &PaintAppState) -> &OmniBarDraft {
    match &state.modal {
        ActiveModal::OmniBar(draft) => draft,
        other => panic!("expected an open Omni Bar, got {other:?}"),
    }
}

#[test]
fn omni_index_covers_every_tool_file_edit_view_transform_and_settings_command() {
    let commands: Vec<OmniCommand> = COMMANDS.iter().map(|e| e.command).collect();
    for tool in [
        Tool::Select,
        Tool::Pencil,
        Tool::Eraser,
        Tool::Fill,
        Tool::Line,
        Tool::Rect,
        Tool::Ellipse,
        Tool::Eyedropper,
        Tool::Text,
    ] {
        assert!(commands.contains(&OmniCommand::Shortcut(ShortcutCommand::SelectTool(tool))));
    }
    for shortcut in [
        ShortcutCommand::New,
        ShortcutCommand::Open,
        ShortcutCommand::Save,
        ShortcutCommand::SaveAs,
        ShortcutCommand::Undo,
        ShortcutCommand::Redo,
        ShortcutCommand::Cut,
        ShortcutCommand::Copy,
        ShortcutCommand::Paste,
        ShortcutCommand::ZoomIn,
        ShortcutCommand::ZoomOut,
        ShortcutCommand::ResetZoom,
        ShortcutCommand::OpenSettings,
    ] {
        assert!(commands.contains(&OmniCommand::Shortcut(shortcut)));
    }
    for transform in [
        ImageTransform::Rotate90Cw,
        ImageTransform::Rotate90Ccw,
        ImageTransform::Rotate180,
        ImageTransform::FlipHorizontal,
        ImageTransform::FlipVertical,
        ImageTransform::InvertColors,
    ] {
        assert!(commands.contains(&OmniCommand::Transform(transform)));
    }
    assert!(commands.contains(&OmniCommand::ClearCanvas));

    // Every entry is distinct, and every non-tool shortcut entry shows its hint.
    for (index, entry) in COMMANDS.iter().enumerate() {
        assert!(
            COMMANDS[index + 1..]
                .iter()
                .all(|other| other.command != entry.command && other.title() != entry.title())
        );
        if matches!(entry.command, OmniCommand::Shortcut(_)) {
            assert!(!entry.hint().is_empty(), "{} has no hint", entry.label);
        }
    }
    assert_eq!(
        COMMANDS
            .iter()
            .find(|e| e.label == "Settings...")
            .map(super::super::commands::CommandEntry::hint)
            .as_deref(),
        Some("Ctrl+,")
    );
}

#[test]
fn omni_matches_filters_case_insensitively_and_ranks_contiguous_matches_first() {
    // Empty and whitespace-only queries list everything in display order.
    assert_eq!(omni_matches("").len(), COMMANDS.len());
    assert_eq!(labels("   "), labels(""));

    assert_eq!(
        labels("ROTATE"),
        ["Rotate 90° CW", "Rotate 90° CCW", "Rotate 180°"]
    );
    // A scattered match ("hoRizOnTal") is kept but ranks after contiguous ones.
    assert_eq!(
        labels("rot"),
        [
            "Rotate 90° CW",
            "Rotate 90° CCW",
            "Rotate 180°",
            "Flip Horizontal"
        ]
    );
    assert_eq!(labels("flip h"), ["Flip Horizontal"]);
    // Scattered subsequence without the degree sign still finds the transform.
    assert_eq!(labels("rotate 90 ccw"), ["Rotate 90° CCW"]);
    // Contiguous matches outrank scattered ones; earlier positions outrank later ones.
    let save = labels("save");
    assert_eq!(&save[..2], ["Save", "Save As..."]);
    let zoom = labels("zoom");
    assert_eq!(&zoom[..3], ["Zoom In", "Zoom Out", "Reset Zoom 100%"]);
    // The category prefix is searchable but ranks after label matches.
    let tool = labels("tool");
    assert_eq!(tool.len(), 9);
    assert_eq!(labels("tool: pen"), ["Pencil"]);
    assert_eq!(labels("image inv"), ["Invert Colors"]);
    assert_eq!(labels("zzzz"), [] as [&str; 0]);
}

#[test]
fn omni_bar_opens_only_without_modal_and_blocks_canvas_shortcuts() {
    let mut state = PaintAppState::new();
    state.handle_shortcut(ShortcutCommand::OpenOmniBar);
    assert_eq!(draft(&state), &OmniBarDraft::default());

    // Canvas shortcuts are ignored while the Omni Bar is open.
    state.handle_shortcut(ShortcutCommand::SelectTool(Tool::Fill));
    state.handle_shortcut(ShortcutCommand::ZoomIn);
    assert_eq!(state.tool, Tool::Pencil);
    assert!((state.zoom - 1.0).abs() < f32::EPSILON);

    // Escape closes it without side effects.
    state.set_omni_query("fill");
    state.handle_shortcut(ShortcutCommand::CancelOrCloseModal);
    assert_eq!(state.modal, ActiveModal::None);
    assert_eq!(state.tool, Tool::Pencil);
    assert!(!state.history.can_undo());

    // Dismissing keeps a deferred document action that is still completing.
    state.pending_after_save = Some(super::super::PendingAction::NewCanvas);
    state.open_omni_bar();
    state.handle_shortcut(ShortcutCommand::CancelOrCloseModal);
    assert_eq!(state.modal, ActiveModal::None);
    assert_eq!(
        state.pending_after_save,
        Some(super::super::PendingAction::NewCanvas)
    );
    state.pending_after_save = None;

    // An unrelated browser save finishing in the background keeps the palette and its query.
    state.open_omni_bar();
    state.set_omni_query("fill");
    state.finish_external_save("draft.png", Ok(()));
    assert_eq!(draft(&state).query, "fill");
    state.close_omni_bar();

    // A save that a deferred action was waiting for still continues with that
    // action, which takes over from the palette.
    state.open_omni_bar();
    state.pending_after_save = Some(super::super::PendingAction::NewCanvas);
    state.finish_external_save("draft.png", Ok(()));
    assert!(matches!(state.modal, ActiveModal::NewCanvas { .. }));
    assert_eq!(state.pending_after_save, None);
    state.close_modal();

    // It never replaces another open modal.
    state.open_settings_modal();
    state.open_omni_bar();
    assert!(matches!(state.modal, ActiveModal::Settings(_)));
    state.close_modal();

    // Without an open Omni Bar the palette helpers are inert.
    state.set_omni_query("fill");
    state.move_omni_selection(true);
    assert_eq!(state.take_omni_selection(), None);
    assert_eq!(state.modal, ActiveModal::None);
}

#[test]
fn omni_selection_wraps_resets_on_query_edit_and_stays_open_without_matches() {
    let mut state = PaintAppState::new();
    state.open_omni_bar();

    state.move_omni_selection(false);
    assert_eq!(draft(&state).selected, COMMANDS.len() - 1);
    state.move_omni_selection(true);
    assert_eq!(draft(&state).selected, 0);

    state.set_omni_query("rotate");
    state.move_omni_selection(true);
    state.move_omni_selection(true);
    assert_eq!(draft(&state).selected, 2);
    state.move_omni_selection(true);
    assert_eq!(draft(&state).selected, 0);

    // Editing the query re-highlights the best match.
    state.move_omni_selection(true);
    state.set_omni_query("rota");
    assert_eq!(draft(&state).selected, 0);

    // No matches: navigation and Enter keep the palette open and run nothing.
    state.set_omni_query("zzzz");
    state.move_omni_selection(true);
    assert_eq!(draft(&state).selected, 0);
    assert_eq!(state.take_omni_selection(), None);
    assert!(matches!(state.modal, ActiveModal::OmniBar(_)));
}

#[test]
fn omni_commands_execute_through_shortcut_and_menu_entry_points() {
    let mut state = small_state(4, 2);

    // Tool selection.
    state.open_omni_bar();
    state.set_omni_query("eyedrop");
    let command = state.take_omni_selection().unwrap();
    assert_eq!(state.modal, ActiveModal::None);
    state.run_omni_command(command);
    assert_eq!(state.tool, Tool::Eyedropper);

    // Transform via arrow navigation: "rot" -> second row is Rotate 90° CCW.
    state.open_omni_bar();
    state.set_omni_query("rot");
    state.move_omni_selection(true);
    let command = state.take_omni_selection().unwrap();
    assert_eq!(command, OmniCommand::Transform(ImageTransform::Rotate90Ccw));
    state.run_omni_command(command);
    assert_eq!((state.canvas.width(), state.canvas.height()), (2, 4));
    assert!(state.history.can_undo());

    // Undo, then view and clear commands.
    state.run_omni_command(OmniCommand::Shortcut(ShortcutCommand::Undo));
    assert_eq!((state.canvas.width(), state.canvas.height()), (4, 2));
    state.run_omni_command(OmniCommand::Shortcut(ShortcutCommand::ZoomIn));
    assert!((state.zoom - 2.0).abs() < f32::EPSILON);
    state.set_secondary_color(Color::RED);
    state.run_omni_command(OmniCommand::ClearCanvas);
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::RED));

    // Commands that open another modal replace the closed Omni Bar.
    state.open_omni_bar();
    state.set_omni_query("settings");
    let command = state.take_omni_selection().unwrap();
    state.run_omni_command(command);
    assert!(matches!(state.modal, ActiveModal::Settings(_)));
    state.close_modal();
    state.run_omni_command(OmniCommand::ResizeCanvas);
    assert!(matches!(state.modal, ActiveModal::ResizeCanvas { .. }));
    state.close_modal();
    state.run_omni_command(OmniCommand::About);
    assert_eq!(state.modal, ActiveModal::About);
}

#[test]
fn opening_omni_bar_cancels_shape_preview_but_keeps_floating_selection() {
    use super::super::PointerButton;
    use crust_core::Point;

    let mut state = small_state(8, 8);
    state.set_tool(Tool::Rect);
    state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
    state.continue_stroke(Point::new(5, 5));
    assert!(state.drag.is_some());
    state.open_omni_bar();
    assert!(state.drag.is_none());
    assert!(!state.history.can_undo());
    state.close_modal();

    state.copy_selection();
    state.paste_selection();
    assert!(
        state
            .selection
            .as_ref()
            .is_some_and(|s| s.floating.is_some())
    );
    state.open_omni_bar();
    assert!(
        state
            .selection
            .as_ref()
            .is_some_and(|s| s.floating.is_some())
    );
}

#[test]
fn place_image_command_is_indexed_and_opens_flow_without_confirm_unsaved() {
    let entry = COMMANDS
        .iter()
        .find(|e| e.command == OmniCommand::PlaceImage)
        .expect("PlaceImage must be in COMMANDS");
    assert_eq!(entry.title(), "File: Import / Place Image...");
    assert_eq!(entry.menu, "Import / Place Image...");

    let mut state = small_state(8, 8);
    assert!(state.canvas.set_pixel(1, 1, Color::RED));
    assert!(state.canvas.is_dirty());

    state.open_omni_bar();
    state.set_omni_query("Place Image");
    let command = state.take_omni_selection().unwrap();
    assert_eq!(command, OmniCommand::PlaceImage);
    state.run_omni_command(command);
    assert!(matches!(state.modal, ActiveModal::PlaceImagePath { .. }));
}
