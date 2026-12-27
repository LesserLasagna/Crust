//! The single command table: labels, shortcut chords and derived hints shared by
//! keyboard dispatch, the menus, the Settings shortcut overview and the Omni Bar.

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
    /// Opens the Import / Place Image flow without replacing the active document.
    PlaceImage,
    /// Shows or hides the miniature history timeline.
    ToggleHistoryTimeline,
    /// Opens the About dialog.
    About,
}

/// Returns the short display label for `key` used in menus, tooltips, and hints.
#[must_use]
fn key_label(key: Key) -> &'static str {
    match key {
        Key::Delete => "Del",
        Key::Escape => "Esc",
        Key::Minus => "-",
        other => other.symbol_or_name(),
    }
}

/// Whether a chord with `shift == false` also matches when `Shift` is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShiftMatch {
    Any,
    Exact,
}

/// Whether a chord appears in derived shortcut hint strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HintDisplay {
    Shown,
    Hidden,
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
    /// held, unless `shift_match` is `Exact` or another chord on the same key
    /// requires it.
    pub(crate) shift: bool,
    /// Whether the chord also fires while a widget other than a text field has
    /// keyboard focus.
    pub(crate) global: bool,
    /// Whether `Shift` must match `shift` strictly (prevents fallback matches).
    shift_match: ShiftMatch,
    /// Whether this chord appears in formatted shortcut hint strings.
    hint_display: HintDisplay,
}

impl Chord {
    const fn bare(key: Key) -> Self {
        Self {
            key,
            ctrl: false,
            shift: false,
            global: false,
            shift_match: ShiftMatch::Any,
            hint_display: HintDisplay::Shown,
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
            shift_match: ShiftMatch::Exact,
            ..Self::ctrl(key)
        }
    }

    const fn global(key: Key) -> Self {
        Self::ctrl(key).as_global()
    }

    /// Marks this chord as active while a non-text widget has keyboard focus.
    const fn as_global(mut self) -> Self {
        self.global = true;
        self
    }

    /// Requires `Shift` to match `self.shift` strictly.
    const fn exact_shift(mut self) -> Self {
        self.shift_match = ShiftMatch::Exact;
        self
    }

    /// Marks an alias chord as active for dispatch but omitted from hint strings.
    const fn hidden(mut self) -> Self {
        self.hint_display = HintDisplay::Hidden;
        self
    }

    /// Whether `Shift` must match `self.shift` strictly.
    pub(crate) const fn is_exact_shift(self) -> bool {
        matches!(self.shift_match, ShiftMatch::Exact)
    }

    /// Whether this chord is included in formatted shortcut hints.
    const fn is_shown(self) -> bool {
        matches!(self.hint_display, HintDisplay::Shown)
    }

    /// Formats this chord as a human-readable shortcut label (e.g. `Ctrl+Shift+S`).
    #[must_use]
    pub(crate) fn label(self) -> String {
        let mut out = String::new();
        if self.ctrl {
            out.push_str("Ctrl+");
        }
        if self.shift {
            out.push_str("Shift+");
        }
        out.push_str(key_label(self.key));
        out
    }
}

/// Returns the first visible chord label in `chords`, if any.
#[must_use]
fn primary_hint(chords: &[Chord]) -> Option<String> {
    chords
        .iter()
        .copied()
        .find(|chord| chord.is_shown())
        .map(Chord::label)
}

/// Formats a menu label with the primary visible chord suffix when present.
#[must_use]
fn format_menu_text(menu: &str, chords: &[Chord]) -> String {
    primary_hint(chords).map_or_else(|| menu.to_owned(), |hint| format!("{menu} ({hint})"))
}

/// Formats all visible chords in `chords` separated by ` / `.
#[must_use]
fn format_chords_hint(chords: &[Chord]) -> String {
    chords
        .iter()
        .copied()
        .filter(|chord| chord.is_shown())
        .map(Chord::label)
        .collect::<Vec<_>>()
        .join(" / ")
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
            chords: &[],
            command,
        }
    }

    const fn tool(tool: Tool, chords: &'static [Chord]) -> Self {
        Self::shortcut("Tool", tool_label(tool), ShortcutCommand::SelectTool(tool)).keys(chords)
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

    const fn keys(mut self, chords: &'static [Chord]) -> Self {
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

    /// Shortcut hint derived from this entry's visible chords (empty if none).
    #[must_use]
    pub(crate) fn hint(&self) -> String {
        format_chords_hint(self.chords)
    }

    /// Menu item text: the menu name followed by the primary shortcut hint, if any.
    #[must_use]
    pub(crate) fn menu_text(&self) -> String {
        format_menu_text(self.menu, self.chords)
    }

    /// The tool this entry selects, if it is a tool command.
    pub(crate) const fn selected_tool(&self) -> Option<Tool> {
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
pub(crate) const COMMANDS: [CommandEntry; 35] = [
    CommandEntry::tool(Tool::Select, &[Chord::bare(Key::S)]),
    CommandEntry::tool(Tool::Pencil, &[Chord::bare(Key::B)]),
    CommandEntry::tool(Tool::Eraser, &[Chord::bare(Key::E)]),
    CommandEntry::tool(Tool::Fill, &[Chord::bare(Key::G)]),
    CommandEntry::tool(Tool::Line, &[Chord::bare(Key::L)]),
    CommandEntry::tool(Tool::Rect, &[Chord::bare(Key::R)]),
    CommandEntry::tool(Tool::Ellipse, &[Chord::bare(Key::O)]),
    CommandEntry::tool(Tool::Eyedropper, &[Chord::bare(Key::I)]),
    CommandEntry::tool(Tool::Text, &[Chord::bare(Key::T)]),
    CommandEntry::shortcut("File", "New Canvas...", ShortcutCommand::New)
        .menu("New...")
        .keys(&[Chord::ctrl(Key::N)]),
    CommandEntry::shortcut("File", "Open PNG...", ShortcutCommand::Open)
        .menu("Open...")
        .keys(&[Chord::ctrl(Key::O)]),
    CommandEntry::new("File", "Import / Place Image...", OmniCommand::PlaceImage),
    CommandEntry::shortcut("File", "Save", ShortcutCommand::Save).keys(&[Chord::ctrl(Key::S)]),
    CommandEntry::shortcut("File", "Save As...", ShortcutCommand::SaveAs)
        .keys(&[Chord::ctrl_shift(Key::S)]),
    CommandEntry::shortcut("Edit", "Undo", ShortcutCommand::Undo).keys(&[Chord::ctrl(Key::Z)]),
    CommandEntry::shortcut("Edit", "Redo", ShortcutCommand::Redo)
        .keys(&[Chord::ctrl(Key::Y), Chord::ctrl_shift(Key::Z)]),
    CommandEntry::shortcut("Edit", "Cut", ShortcutCommand::Cut).keys(&[Chord::ctrl(Key::X)]),
    CommandEntry::shortcut("Edit", "Copy", ShortcutCommand::Copy).keys(&[Chord::ctrl(Key::C)]),
    CommandEntry::shortcut("Edit", "Paste", ShortcutCommand::Paste).keys(&[Chord::ctrl(Key::V)]),
    CommandEntry::shortcut("Edit", "Delete Selection", ShortcutCommand::DeleteSelection)
        .menu("Delete")
        .keys(&[
            Chord::bare(Key::Delete),
            Chord::bare(Key::Backspace).hidden(),
        ]),
    CommandEntry::new("Edit", "Clear Canvas", OmniCommand::ClearCanvas),
    CommandEntry::new("Edit", "Resize Canvas...", OmniCommand::ResizeCanvas).menu("Resize..."),
    CommandEntry::shortcut("View", "Zoom In", ShortcutCommand::ZoomIn)
        .keys(&[Chord::ctrl(Key::Equals), Chord::ctrl(Key::Plus).hidden()]),
    CommandEntry::shortcut("View", "Zoom Out", ShortcutCommand::ZoomOut)
        .keys(&[Chord::ctrl(Key::Minus)]),
    CommandEntry::shortcut("View", "Reset Zoom 100%", ShortcutCommand::ResetZoom)
        .keys(&[Chord::ctrl(Key::Num0)]),
    CommandEntry::shortcut(
        "View",
        "Toggle Pixel Grid",
        ShortcutCommand::TogglePixelGrid,
    )
    .menu("Pixel Grid")
    .keys(&[Chord::global(Key::G)]),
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
        .keys(&[Chord::global(Key::Comma)]),
    CommandEntry::new("App", "About Crust", OmniCommand::About),
];

/// Canonical chords that open the Omni Bar command palette.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const OMNI_BAR_CHORDS: [Chord; 2] = [
    Chord::global(Key::K).exact_shift(),
    Chord::ctrl_shift(Key::P).as_global(),
];

/// Canonical chord that decreases brush size.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const DECREASE_BRUSH_CHORD: Chord = Chord::bare(Key::OpenBracket);

/// Canonical chord that increases brush size.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const INCREASE_BRUSH_CHORD: Chord = Chord::bare(Key::CloseBracket);

/// Canonical chord that confirms selections and overlays.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const CONFIRM_CHORD: Chord = Chord::bare(Key::Enter);

/// Canonical chord that cancels active operations or closes modals.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const CANCEL_CHORD: Chord = Chord::bare(Key::Escape);

const BRUSH_SIZE_CHORDS: [Chord; 2] = [DECREASE_BRUSH_CHORD, INCREASE_BRUSH_CHORD];
const CONFIRM_CANCEL_CHORDS: [Chord; 2] = [CONFIRM_CHORD, CANCEL_CHORD];

/// Returns the `View` menu label and primary shortcut hint derived from [`OMNI_BAR_CHORDS`].
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn omni_bar_menu_parts() -> (&'static str, String) {
    (
        "Command Palette...",
        primary_hint(&OMNI_BAR_CHORDS).unwrap_or_default(),
    )
}

/// Returns the `View` menu label for the Command Palette derived from
/// [`OMNI_BAR_CHORDS`].
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn omni_bar_menu_text() -> String {
    format_menu_text("Command Palette...", &OMNI_BAR_CHORDS)
}

/// Shortcut listed in the Settings overview that is not an entry in [`COMMANDS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct ExtraShortcut {
    /// Chords displayed for this row.
    pub(crate) chords: &'static [Chord],
    /// Short description displayed beside the chords.
    pub(crate) label: &'static str,
}

impl ExtraShortcut {
    /// Shortcut hint derived from `self.chords`.
    #[must_use]
    pub(crate) fn hint(&self) -> String {
        format_chords_hint(self.chords)
    }
}

/// Shortcuts that are not commands of their own, listed in the Settings overview
/// after the table's commands.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const EXTRA_SHORTCUTS: [ExtraShortcut; 3] = [
    ExtraShortcut {
        chords: &OMNI_BAR_CHORDS,
        label: "Command Palette",
    },
    ExtraShortcut {
        chords: &BRUSH_SIZE_CHORDS,
        label: "Brush Size",
    },
    ExtraShortcut {
        chords: &CONFIRM_CANCEL_CHORDS,
        label: "Confirm / Cancel or Close",
    },
];

/// Returns the table entry for `command`.
#[must_use]
fn command_entry(command: OmniCommand) -> Option<&'static CommandEntry> {
    COMMANDS.iter().find(|entry| entry.command == command)
}

/// Returns `(menu_label, primary_hint, a11y_label)` for `command`.
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn menu_parts(command: OmniCommand) -> (&'static str, String, String) {
    command_entry(command).map_or_else(
        || ("", String::new(), String::new()),
        |entry| {
            (
                entry.menu,
                primary_hint(entry.chords).unwrap_or_default(),
                entry.menu_text(),
            )
        },
    )
}

/// Returns the menu item text of `command` (empty when it is not in the table).
#[cfg(test)]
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
        .and_then(|entry| entry.chords.first())
        .map_or("", |chord| key_label(chord.key))
}

/// Finds the shortcut command matching `(ctrl, shift, key)`, optionally limiting
/// to `global` chords. An exact `Shift` match wins over a non-exact fallback.
fn match_chords(ctrl: bool, shift: bool, key: Key, global_only: bool) -> Option<ShortcutCommand> {
    let find = |allow_fallback: bool| {
        shortcut_chords().find_map(|(chord, command)| {
            let scope_ok = !global_only || chord.global;
            let shift_ok = if allow_fallback {
                !chord.shift && !chord.is_exact_shift()
            } else {
                chord.shift == shift
            };
            (scope_ok && chord.ctrl == ctrl && shift_ok && chord.key == key).then_some(command)
        })
    };
    find(false).or_else(|| shift.then(|| find(true)).flatten())
}

/// Returns the shortcut command that a press of `key` triggers.
///
/// Only chords whose `Ctrl` requirement equals `ctrl` are considered. A chord
/// that requires `Shift` wins over one on the same key that does not, and
/// chords marked `exact_shift` never match when `Shift` differs.
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn chord_command(ctrl: bool, shift: bool, key: Key) -> Option<ShortcutCommand> {
    match_chords(ctrl, shift, key, false)
}

/// Returns the global shortcut command matching `(ctrl, shift, key)`.
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn global_chord_command(ctrl: bool, shift: bool, key: Key) -> Option<ShortcutCommand> {
    match_chords(ctrl, shift, key, true)
}

/// Every chord of the table plus the Omni Bar launcher chords paired with the
/// shortcut command each triggers.
fn shortcut_chords() -> impl Iterator<Item = (&'static Chord, ShortcutCommand)> {
    COMMANDS
        .iter()
        .flat_map(|entry| {
            let command = match entry.command {
                OmniCommand::Shortcut(command) => Some(command),
                _ => None,
            };
            entry
                .chords
                .iter()
                .filter_map(move |chord| command.map(|command| (chord, command)))
        })
        .chain(
            OMNI_BAR_CHORDS
                .iter()
                .map(|chord| (chord, ShortcutCommand::OpenOmniBar)),
        )
}
