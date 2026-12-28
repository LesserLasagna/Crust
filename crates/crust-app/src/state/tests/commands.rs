use std::collections::HashSet;

use crust_core::{ImageTransform, Tool};
use eframe::egui::Key;

use super::super::commands::{
    COMMANDS, EXTRA_SHORTCUTS, OmniCommand, chord_command, global_chord_command, menu_parts,
    omni_bar_menu_parts, tool_hotkey, tool_order,
};
use super::super::{ShortcutCommand, tool_label};

fn format_menu_pair((label, hint): (&str, String)) -> String {
    if hint.is_empty() {
        label.to_owned()
    } else {
        format!("{label} ({hint})")
    }
}

fn menu_text(command: OmniCommand) -> String {
    format_menu_pair(menu_parts(command))
}

fn command_label(command: OmniCommand) -> &'static str {
    COMMANDS
        .iter()
        .find(|entry| entry.command == command)
        .map_or("", |entry| entry.label)
}

fn shortcut(command: ShortcutCommand) -> String {
    menu_text(OmniCommand::Shortcut(command))
}

#[test]
fn command_table_keeps_tool_order_hints_and_chords_consistent() {
    assert_eq!(
        tool_order().collect::<Vec<_>>(),
        [
            Tool::Select,
            Tool::Pencil,
            Tool::Eraser,
            Tool::Fill,
            Tool::Line,
            Tool::Rect,
            Tool::Ellipse,
            Tool::Eyedropper,
            Tool::Text,
        ]
    );
    let mut chords = HashSet::new();
    let mut hints = HashSet::new();
    for entry in &COMMANDS {
        let hint = entry.hint();
        // A hint is shown exactly when keys trigger the command, and only
        // shortcut commands can be triggered by keys.
        assert_eq!(hint.is_empty(), entry.chords.is_empty(), "{}", entry.label);
        assert!(
            entry.chords.is_empty() || matches!(entry.command, OmniCommand::Shortcut(_)),
            "{}",
            entry.label
        );
        if !hint.is_empty() {
            assert_eq!(
                hint.starts_with("Ctrl+"),
                entry.chords.iter().all(|chord| chord.ctrl),
                "{}",
                entry.label
            );
            assert!(hints.insert(hint), "duplicate hint {}", entry.hint());
        }
        for chord in entry.chords {
            assert!(
                chords.insert((chord.key, chord.ctrl, chord.shift)),
                "{} reuses a chord",
                entry.label
            );
            assert!(
                chord.ctrl || !(chord.shift || chord.global),
                "{}",
                entry.label
            );
            // Global chords are only Shift-qualified when exact_shift is set.
            assert!(
                !(chord.global && chord.shift && !chord.is_exact_shift()),
                "{}",
                entry.label
            );
        }
    }
    for tool in tool_order() {
        assert_eq!(tool_hotkey(tool).len(), 1);
        assert_eq!(
            command_label(OmniCommand::Shortcut(ShortcutCommand::SelectTool(tool))),
            tool_label(tool)
        );
    }
    assert_eq!(
        EXTRA_SHORTCUTS
            .iter()
            .map(|extra| (extra.hint(), extra.label))
            .collect::<Vec<_>>(),
        vec![
            ("Ctrl+K / Ctrl+Shift+P".to_owned(), "Command Palette"),
            ("[ / ]".to_owned(), "Brush Size"),
            ("Enter / Esc".to_owned(), "Confirm / Cancel or Close"),
        ]
    );
    assert!(
        EXTRA_SHORTCUTS
            .iter()
            .all(|extra| !hints.contains(&extra.hint()))
    );
}

#[test]
fn menu_text_comes_from_the_table_with_the_first_shortcut_hint() {
    assert_eq!(shortcut(ShortcutCommand::New), "New... (Ctrl+N)");
    assert_eq!(shortcut(ShortcutCommand::Open), "Open... (Ctrl+O)");
    assert_eq!(shortcut(ShortcutCommand::Save), "Save (Ctrl+S)");
    assert_eq!(
        shortcut(ShortcutCommand::SaveAs),
        "Save As... (Ctrl+Shift+S)"
    );
    assert_eq!(shortcut(ShortcutCommand::Undo), "Undo (Ctrl+Z)");
    assert_eq!(shortcut(ShortcutCommand::Redo), "Redo (Ctrl+Y)");
    assert_eq!(shortcut(ShortcutCommand::Cut), "Cut (Ctrl+X)");
    assert_eq!(shortcut(ShortcutCommand::Copy), "Copy (Ctrl+C)");
    assert_eq!(shortcut(ShortcutCommand::Paste), "Paste (Ctrl+V)");
    assert_eq!(shortcut(ShortcutCommand::DeleteSelection), "Delete (Del)");
    assert_eq!(shortcut(ShortcutCommand::ZoomIn), "Zoom In (Ctrl+=)");
    assert_eq!(shortcut(ShortcutCommand::ZoomOut), "Zoom Out (Ctrl+-)");
    assert_eq!(
        shortcut(ShortcutCommand::ResetZoom),
        "Reset Zoom 100% (Ctrl+0)"
    );
    assert_eq!(
        shortcut(ShortcutCommand::TogglePixelGrid),
        "Pixel Grid (Ctrl+G)"
    );
    assert_eq!(
        shortcut(ShortcutCommand::OpenSettings),
        "Settings... (Ctrl+,)"
    );
    assert_eq!(menu_text(OmniCommand::ClearCanvas), "Clear Canvas");
    assert_eq!(menu_text(OmniCommand::ResizeCanvas), "Resize...");
    assert_eq!(command_label(OmniCommand::ResizeCanvas), "Resize Canvas...");
    assert_eq!(
        menu_text(OmniCommand::ToggleHistoryTimeline),
        "History Timeline"
    );
    assert_eq!(
        command_label(OmniCommand::Transform(ImageTransform::Rotate90Cw)),
        "Rotate 90° CW"
    );
    // A command that is not in the table has no text rather than a wrong one.
    assert_eq!(shortcut(ShortcutCommand::OpenOmniBar), "");
    assert_eq!(
        format_menu_pair(omni_bar_menu_parts()),
        "Command Palette... (Ctrl+K)"
    );
}

#[test]
fn chord_command_resolves_keys_through_the_table() {
    // Ctrl chords: Shift picks the Shift-specific chord, and is otherwise ignored.
    assert_eq!(
        chord_command(true, false, Key::Z),
        Some(ShortcutCommand::Undo)
    );
    assert_eq!(
        chord_command(true, true, Key::Z),
        Some(ShortcutCommand::Redo)
    );
    assert_eq!(
        chord_command(true, false, Key::Y),
        Some(ShortcutCommand::Redo)
    );
    assert_eq!(
        chord_command(true, false, Key::S),
        Some(ShortcutCommand::Save)
    );
    assert_eq!(
        chord_command(true, true, Key::S),
        Some(ShortcutCommand::SaveAs)
    );
    assert_eq!(
        chord_command(true, true, Key::O),
        Some(ShortcutCommand::Open)
    );
    for key in [Key::Equals, Key::Plus] {
        assert_eq!(
            chord_command(true, false, key),
            Some(ShortcutCommand::ZoomIn)
        );
    }
    assert_eq!(
        chord_command(true, false, Key::G),
        Some(ShortcutCommand::TogglePixelGrid)
    );
    assert_eq!(
        chord_command(true, false, Key::Comma),
        Some(ShortcutCommand::OpenSettings)
    );
    // Single keys never fire with Ctrl held, and Ctrl chords never fire without it.
    assert_eq!(chord_command(true, false, Key::B), None);
    assert_eq!(chord_command(true, false, Key::Delete), None);
    assert_eq!(chord_command(false, false, Key::Z), None);
    assert_eq!(chord_command(false, false, Key::N), None);

    assert_eq!(
        chord_command(false, false, Key::G),
        Some(ShortcutCommand::SelectTool(Tool::Fill))
    );
    assert_eq!(
        chord_command(false, true, Key::S),
        Some(ShortcutCommand::SelectTool(Tool::Select))
    );
    assert_eq!(
        chord_command(false, false, Key::O),
        Some(ShortcutCommand::SelectTool(Tool::Ellipse))
    );
    for key in [Key::Delete, Key::Backspace] {
        assert_eq!(
            chord_command(false, false, key),
            Some(ShortcutCommand::DeleteSelection)
        );
    }
    assert_eq!(chord_command(false, false, Key::Enter), None);
}

#[test]
fn global_chords_and_derived_hints_match_table_definitions() {
    // Global chords include the pixel grid, Settings, and exact Omni Bar chords.
    assert_eq!(
        global_chord_command(true, false, Key::G),
        Some(ShortcutCommand::TogglePixelGrid)
    );
    assert_eq!(
        global_chord_command(true, false, Key::Comma),
        Some(ShortcutCommand::OpenSettings)
    );
    assert_eq!(
        global_chord_command(true, false, Key::K),
        Some(ShortcutCommand::OpenOmniBar)
    );
    assert_eq!(
        global_chord_command(true, true, Key::P),
        Some(ShortcutCommand::OpenOmniBar)
    );
    // Exact-shift chords reject mismatched Shift; non-global chords stay ignored.
    assert_eq!(global_chord_command(true, true, Key::K), None);
    assert_eq!(global_chord_command(true, false, Key::P), None);
    assert_eq!(global_chord_command(false, false, Key::G), None);
    assert_eq!(chord_command(true, true, Key::K), None);
    assert_eq!(chord_command(true, false, Key::P), None);
    assert_eq!(
        chord_command(true, false, Key::K),
        Some(ShortcutCommand::OpenOmniBar)
    );
    assert_eq!(
        chord_command(true, true, Key::P),
        Some(ShortcutCommand::OpenOmniBar)
    );
    for key in [Key::S, Key::Z, Key::N, Key::B, Key::Delete] {
        assert_eq!(global_chord_command(true, false, key), None);
    }
    // Redo derives both chords cleanly while aliased Delete/Zoom In omit hidden chords.
    let hint_of = |command: ShortcutCommand| {
        COMMANDS
            .iter()
            .find(|entry| entry.command == OmniCommand::Shortcut(command))
            .map(super::super::commands::CommandEntry::hint)
    };
    assert_eq!(
        hint_of(ShortcutCommand::Redo).as_deref(),
        Some("Ctrl+Y / Ctrl+Shift+Z")
    );
    assert_eq!(
        hint_of(ShortcutCommand::DeleteSelection).as_deref(),
        Some("Del")
    );
    assert_eq!(hint_of(ShortcutCommand::ZoomIn).as_deref(), Some("Ctrl+="));
}
