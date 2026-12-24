//! The single command table: labels, shortcut chords and hints shared by keyboard
//! dispatch, the menus, the Settings shortcut overview and the Omni Bar.

use crust_core::{ImageTransform, Tool};
use eframe::egui::Key;

use super::{ShortcutCommand, tool_label};

/// Action a command runs, whether chosen from the Omni Bar, a menu or a shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) enum OmniCommand {
    /// Runs the same dispatch path as a keyboard shortcut.
    Shortcut(ShortcutCommand),
    /// Applies an image transform to the selection or whole canvas.
    Transform(ImageTransform),
    /// Clears the canvas with the secondary color.
    ClearCanvas,
    /// Opens the Resize Canvas modal.
    ResizeCanvas,
    /// Shows or hides the miniature history timeline.
    ToggleHistoryTimeline,
    /// Opens the About dialog.
    About,
}

/// One key press that triggers a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct Chord {
    /// Key that is pressed.
    pub(crate) key: Key,
    /// Whether `Ctrl` / `Cmd` must be held; a chord without it is a single key.
    pub(crate) ctrl: bool,
    /// Whether `Shift` must be held. A chord without it also fires with `Shift`
    /// held, unless another chord on the same key requires it.
    pub(crate) shift: bool,
    /// Whether the chord also fires while a widget other than a text field has
    /// keyboard focus.
    pub(crate) global: bool,
}

impl Chord {
    const fn bare(key: Key) -> Self {
        Self {
            key,
            ctrl: false,
            shift: false,
            global: false,
        }
    }

    const fn ctrl(key: Key) -> Self {
        Self {
            ctrl: true,
            ..Self::bare(key)
        }
    }

    const fn ctrl_shift(key: Key) -> Self {
        Self {
            shift: true,
            ..Self::ctrl(key)
        }
    }

    const fn global(key: Key) -> Self {
        Self {
            global: true,
            ..Self::ctrl(key)
        }
    }
}

/// One command: how it is named, which keys trigger it, and what it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct CommandEntry {
    /// Command group shown before the label (`Tool`, `File`, ...).
    pub(crate) category: &'static str,
    /// Human-readable command name, shown in the Omni Bar and the Settings overview.
    pub(crate) label: &'static str,
    /// Shorter name used by the menu that already names the group (`New...`).
    pub(crate) menu: &'static str,
    /// Keyboard shortcut hint; empty for commands without a shortcut.
    pub(crate) hint: &'static str,
    /// Key presses that trigger the command.
    pub(crate) chords: &'static [Chord],
    /// Action to execute.
    pub(crate) command: OmniCommand,
}

impl CommandEntry {
    const fn new(category: &'static str, label: &'static str, command: OmniCommand) -> Self {
        Self {
            category,
            label,
            menu: label,
            hint: "",
            chords: &[],
            command,
        }
    }

    const fn tool(tool: Tool, hint: &'static str, chords: &'static [Chord]) -> Self {
        Self::shortcut("Tool", tool_label(tool), ShortcutCommand::SelectTool(tool))
            .keys(hint, chords)
    }

    const fn shortcut(
        category: &'static str,
        label: &'static str,
        command: ShortcutCommand,
    ) -> Self {
        Self::new(category, label, OmniCommand::Shortcut(command))
    }

    const fn transform(label: &'static str, transform: ImageTransform) -> Self {
        Self::new("Image", label, OmniCommand::Transform(transform))
    }

    const fn keys(mut self, hint: &'static str, chords: &'static [Chord]) -> Self {
        self.hint = hint;
        self.chords = chords;
        self
    }

    const fn menu(mut self, menu: &'static str) -> Self {
        self.menu = menu;
        self
    }

    /// Text shown (and exposed to accessibility) for this entry's Omni Bar row.
    #[must_use]
    pub(crate) fn title(&self) -> String {
        format!("{}: {}", self.category, self.label)
    }

    /// Menu item text: the menu name followed by the first shortcut hint, if any.
    #[must_use]
    pub(crate) fn menu_text(&self) -> String {
        match self.hint.split(" / ").next() {
            Some(hint) if !hint.is_empty() => format!("{} ({hint})", self.menu),
            _ => self.menu.to_owned(),
        }
    }

    /// The tool this entry selects, if it is a tool command.
    const fn selected_tool(&self) -> Option<Tool> {
        match self.command {
            OmniCommand::Shortcut(ShortcutCommand::SelectTool(tool)) => Some(tool),
            _ => None,
        }
    }
}

/// Every command, in the order the tool panel and the Omni Bar display them.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const COMMANDS: [CommandEntry; 34] = [
    CommandEntry::tool(Tool::Select, "S", &[Chord::bare(Key::S)]),
    CommandEntry::tool(Tool::Pencil, "B", &[Chord::bare(Key::B)]),
    CommandEntry::tool(Tool::Eraser, "E", &[Chord::bare(Key::E)]),
    CommandEntry::tool(Tool::Fill, "G", &[Chord::bare(Key::G)]),
    CommandEntry::tool(Tool::Line, "L", &[Chord::bare(Key::L)]),
    CommandEntry::tool(Tool::Rect, "R", &[Chord::bare(Key::R)]),
    CommandEntry::tool(Tool::Ellipse, "O", &[Chord::bare(Key::O)]),
    CommandEntry::tool(Tool::Eyedropper, "I", &[Chord::bare(Key::I)]),
    CommandEntry::tool(Tool::Text, "T", &[Chord::bare(Key::T)]),
    CommandEntry::shortcut("File", "New Canvas...", ShortcutCommand::New)
        .menu("New...")
        .keys("Ctrl+N", &[Chord::ctrl(Key::N)]),
    CommandEntry::shortcut("File", "Open PNG...", ShortcutCommand::Open)
        .menu("Open...")
        .keys("Ctrl+O", &[Chord::ctrl(Key::O)]),
    CommandEntry::shortcut("File", "Save", ShortcutCommand::Save)
        .keys("Ctrl+S", &[Chord::ctrl(Key::S)]),
    CommandEntry::shortcut("File", "Save As...", ShortcutCommand::SaveAs)
        .keys("Ctrl+Shift+S", &[Chord::ctrl_shift(Key::S)]),
    CommandEntry::shortcut("Edit", "Undo", ShortcutCommand::Undo)
        .keys("Ctrl+Z", &[Chord::ctrl(Key::Z)]),
    CommandEntry::shortcut("Edit", "Redo", ShortcutCommand::Redo).keys(
        "Ctrl+Y / Ctrl+Shift+Z",
        &[Chord::ctrl(Key::Y), Chord::ctrl_shift(Key::Z)],
    ),
    CommandEntry::shortcut("Edit", "Cut", ShortcutCommand::Cut)
        .keys("Ctrl+X", &[Chord::ctrl(Key::X)]),
    CommandEntry::shortcut("Edit", "Copy", ShortcutCommand::Copy)
        .keys("Ctrl+C", &[Chord::ctrl(Key::C)]),
    CommandEntry::shortcut("Edit", "Paste", ShortcutCommand::Paste)
        .keys("Ctrl+V", &[Chord::ctrl(Key::V)]),
    CommandEntry::shortcut("Edit", "Delete Selection", ShortcutCommand::DeleteSelection)
        .menu("Delete")
        .keys(
            "Del",
            &[Chord::bare(Key::Delete), Chord::bare(Key::Backspace)],
        ),
    CommandEntry::new("Edit", "Clear Canvas", OmniCommand::ClearCanvas),
    CommandEntry::new("Edit", "Resize Canvas...", OmniCommand::ResizeCanvas).menu("Resize..."),
    CommandEntry::shortcut("View", "Zoom In", ShortcutCommand::ZoomIn).keys(
        "Ctrl+=",
        &[Chord::ctrl(Key::Equals), Chord::ctrl(Key::Plus)],
    ),
    CommandEntry::shortcut("View", "Zoom Out", ShortcutCommand::ZoomOut)
        .keys("Ctrl+-", &[Chord::ctrl(Key::Minus)]),
    CommandEntry::shortcut("View", "Reset Zoom 100%", ShortcutCommand::ResetZoom)
        .keys("Ctrl+0", &[Chord::ctrl(Key::Num0)]),
    CommandEntry::shortcut(
        "View",
        "Toggle Pixel Grid",
        ShortcutCommand::TogglePixelGrid,
    )
    .menu("Pixel Grid")
    .keys("Ctrl+G", &[Chord::global(Key::G)]),
    CommandEntry::new(
        "View",
        "History Timeline",
        OmniCommand::ToggleHistoryTimeline,
    ),
    CommandEntry::transform("Rotate 90° CW", ImageTransform::Rotate90Cw),
    CommandEntry::transform("Rotate 90° CCW", ImageTransform::Rotate90Ccw),
    CommandEntry::transform("Rotate 180°", ImageTransform::Rotate180),
    CommandEntry::transform("Flip Horizontal", ImageTransform::FlipHorizontal),
    CommandEntry::transform("Flip Vertical", ImageTransform::FlipVertical),
    CommandEntry::transform("Invert Colors", ImageTransform::InvertColors),
    CommandEntry::shortcut("App", "Settings...", ShortcutCommand::OpenSettings)
        .keys("Ctrl+,", &[Chord::global(Key::Comma)]),
    CommandEntry::new("App", "About Crust", OmniCommand::About),
];

/// Shortcuts that are not commands of their own, listed in the Settings overview
/// after the table's commands as `(keys, description)`.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const EXTRA_SHORTCUTS: [(&str, &str); 3] = [
    ("Ctrl+K / Ctrl+Shift+P", "Command Palette"),
    ("[ / ]", "Brush Size"),
    ("Enter / Esc", "Confirm / Cancel or Close"),
];

/// Returns the table entry for `command`.
#[must_use]
fn command_entry(command: OmniCommand) -> Option<&'static CommandEntry> {
    COMMANDS.iter().find(|entry| entry.command == command)
}

/// Returns the full name of `command` (empty when it is not in the table).
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn command_label(command: OmniCommand) -> &'static str {
    command_entry(command).map_or("", |entry| entry.label)
}

/// Returns the menu item text of `command` (empty when it is not in the table).
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn menu_text(command: OmniCommand) -> String {
    command_entry(command).map_or_else(String::new, CommandEntry::menu_text)
}

/// Tools in the order the tool panel and the Omni Bar display them.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn tool_order() -> impl Iterator<Item = Tool> {
    COMMANDS.iter().filter_map(CommandEntry::selected_tool)
}

/// Returns the single-key shortcut label displayed in tool tiles and tooltips.
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn tool_hotkey(tool: Tool) -> &'static str {
    command_entry(OmniCommand::Shortcut(ShortcutCommand::SelectTool(tool)))
        .map_or("", |entry| entry.hint)
}

/// Returns the shortcut command whose chord is down according to `pressed`.
///
/// Only chords whose `Ctrl` requirement equals `ctrl` are considered. A chord
/// that requires `Shift` wins over one on the same key that does not.
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn chord_command(
    ctrl: bool,
    shift: bool,
    pressed: impl Fn(Key) -> bool,
) -> Option<ShortcutCommand> {
    let find = |want_shift: bool| {
        shortcut_chords().find_map(|(chord, command)| {
            (chord.ctrl == ctrl && chord.shift == want_shift && pressed(chord.key))
                .then_some(command)
        })
    };
    shift.then(|| find(true)).flatten().or_else(|| find(false))
}

/// Returns the shortcut command of the first `global` chord that `pressed` reports.
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn global_chord_command(pressed: impl Fn(Key) -> bool) -> Option<ShortcutCommand> {
    shortcut_chords()
        .find_map(|(chord, command)| (chord.global && pressed(chord.key)).then_some(command))
}

/// Every chord of the table paired with the shortcut command it triggers.
fn shortcut_chords() -> impl Iterator<Item = (&'static Chord, ShortcutCommand)> {
    COMMANDS.iter().flat_map(|entry| {
        let command = match entry.command {
            OmniCommand::Shortcut(command) => Some(command),
            _ => None,
        };
        entry
            .chords
            .iter()
            .filter_map(move |chord| command.map(|command| (chord, command)))
    })
}
