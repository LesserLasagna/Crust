//! Omni Bar command palette index, fuzzy filtering, and dispatch on [`PaintAppState`].

use crust_core::{ImageTransform, Tool};

use super::{ActiveModal, PaintAppState, ShortcutCommand, tool_label};

/// Action executed when an Omni Bar entry is chosen.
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

/// One searchable Omni Bar command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct OmniEntry {
    /// Command group shown before the label (`Tool`, `File`, ...).
    pub(crate) category: &'static str,
    /// Human-readable command name.
    pub(crate) label: &'static str,
    /// Keyboard shortcut hint; empty for tools (resolved from the canonical tool
    /// bindings by the view) and for commands without a shortcut.
    pub(crate) hint: &'static str,
    /// Action to execute.
    pub(crate) command: OmniCommand,
}

impl OmniEntry {
    const fn new(
        category: &'static str,
        label: &'static str,
        hint: &'static str,
        command: OmniCommand,
    ) -> Self {
        Self {
            category,
            label,
            hint,
            command,
        }
    }

    const fn tool(tool: Tool) -> Self {
        Self::new(
            "Tool",
            tool_label(tool),
            "",
            OmniCommand::Shortcut(ShortcutCommand::SelectTool(tool)),
        )
    }

    const fn shortcut(
        category: &'static str,
        label: &'static str,
        hint: &'static str,
        command: ShortcutCommand,
    ) -> Self {
        Self::new(category, label, hint, OmniCommand::Shortcut(command))
    }

    const fn transform(label: &'static str, transform: ImageTransform) -> Self {
        Self::new("Image", label, "", OmniCommand::Transform(transform))
    }

    /// Text shown (and exposed to accessibility) for this entry's row.
    #[must_use]
    pub(crate) fn title(&self) -> String {
        format!("{}: {}", self.category, self.label)
    }
}

/// Every command the Omni Bar can search and run, in display order.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const OMNI_COMMANDS: [OmniEntry; 34] = [
    OmniEntry::tool(Tool::Select),
    OmniEntry::tool(Tool::Pencil),
    OmniEntry::tool(Tool::Eraser),
    OmniEntry::tool(Tool::Fill),
    OmniEntry::tool(Tool::Line),
    OmniEntry::tool(Tool::Rect),
    OmniEntry::tool(Tool::Ellipse),
    OmniEntry::tool(Tool::Eyedropper),
    OmniEntry::tool(Tool::Text),
    OmniEntry::shortcut("File", "New Canvas...", "Ctrl+N", ShortcutCommand::New),
    OmniEntry::shortcut("File", "Open PNG...", "Ctrl+O", ShortcutCommand::Open),
    OmniEntry::shortcut("File", "Save", "Ctrl+S", ShortcutCommand::Save),
    OmniEntry::shortcut(
        "File",
        "Save As...",
        "Ctrl+Shift+S",
        ShortcutCommand::SaveAs,
    ),
    OmniEntry::shortcut("Edit", "Undo", "Ctrl+Z", ShortcutCommand::Undo),
    OmniEntry::shortcut(
        "Edit",
        "Redo",
        "Ctrl+Y / Ctrl+Shift+Z",
        ShortcutCommand::Redo,
    ),
    OmniEntry::shortcut("Edit", "Cut", "Ctrl+X", ShortcutCommand::Cut),
    OmniEntry::shortcut("Edit", "Copy", "Ctrl+C", ShortcutCommand::Copy),
    OmniEntry::shortcut("Edit", "Paste", "Ctrl+V", ShortcutCommand::Paste),
    OmniEntry::shortcut(
        "Edit",
        "Delete Selection",
        "Del",
        ShortcutCommand::DeleteSelection,
    ),
    OmniEntry::new("Edit", "Clear Canvas", "", OmniCommand::ClearCanvas),
    OmniEntry::new("Edit", "Resize Canvas...", "", OmniCommand::ResizeCanvas),
    OmniEntry::shortcut("View", "Zoom In", "Ctrl+=", ShortcutCommand::ZoomIn),
    OmniEntry::shortcut("View", "Zoom Out", "Ctrl+-", ShortcutCommand::ZoomOut),
    OmniEntry::shortcut(
        "View",
        "Reset Zoom 100%",
        "Ctrl+0",
        ShortcutCommand::ResetZoom,
    ),
    OmniEntry::shortcut(
        "View",
        "Toggle Pixel Grid",
        "Ctrl+G",
        ShortcutCommand::TogglePixelGrid,
    ),
    OmniEntry::new(
        "View",
        "History Timeline",
        "",
        OmniCommand::ToggleHistoryTimeline,
    ),
    OmniEntry::transform("Rotate 90° CW", ImageTransform::Rotate90Cw),
    OmniEntry::transform("Rotate 90° CCW", ImageTransform::Rotate90Ccw),
    OmniEntry::transform("Rotate 180°", ImageTransform::Rotate180),
    OmniEntry::transform("Flip Horizontal", ImageTransform::FlipHorizontal),
    OmniEntry::transform("Flip Vertical", ImageTransform::FlipVertical),
    OmniEntry::transform("Invert Colors", ImageTransform::InvertColors),
    OmniEntry::shortcut(
        "App",
        "Settings...",
        "Ctrl+,",
        ShortcutCommand::OpenSettings,
    ),
    OmniEntry::new("App", "About Crust", "", OmniCommand::About),
];

/// Rank added when the query only matches as a scattered subsequence.
const SUBSEQUENCE_PENALTY: usize = 1_000;
/// Rank added when the query needs the category prefix to match.
const CATEGORY_PENALTY: usize = 2_000;

/// Ranks `needle` against `haystack` (both lowercase); lower is better.
///
/// A contiguous occurrence ranks by its position. Otherwise the non-whitespace
/// characters of `needle` must appear in order, ranked after every contiguous
/// match by where the scattered match ends.
fn fuzzy_rank(needle: &str, haystack: &str) -> Option<usize> {
    if let Some(position) = haystack.find(needle) {
        return Some(position);
    }
    let mut remaining = haystack.char_indices();
    let mut last = None;
    for wanted in needle.chars().filter(|c| !c.is_whitespace()) {
        let (index, _) = remaining.find(|&(_, c)| c == wanted)?;
        last = Some(index);
    }
    last.map(|end| SUBSEQUENCE_PENALTY + end)
}

/// Returns the entries matching `query`, best match first.
///
/// An empty or whitespace-only query returns every command in display order.
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn omni_matches(query: &str) -> Vec<&'static OmniEntry> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return OMNI_COMMANDS.iter().collect();
    }
    let mut ranked: Vec<(usize, usize, &'static OmniEntry)> = OMNI_COMMANDS
        .iter()
        .enumerate()
        .filter_map(|(order, entry)| {
            let rank = fuzzy_rank(&needle, &entry.label.to_lowercase()).or_else(|| {
                fuzzy_rank(&needle, &entry.title().to_lowercase())
                    .map(|rank| rank + CATEGORY_PENALTY)
            })?;
            Some((rank, order, entry))
        })
        .collect();
    ranked.sort_by_key(|&(rank, order, _)| (rank, order));
    ranked.into_iter().map(|(_, _, entry)| entry).collect()
}

/// Search text and highlighted row of an open Omni Bar.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct OmniBarDraft {
    /// Current search text.
    pub(crate) query: String,
    /// Index of the highlighted row within [`omni_matches`] for `query`.
    pub(crate) selected: usize,
}

impl PaintAppState {
    /// Opens the Omni Bar when no modal is active, cancelling any active resize
    /// or shape/marquee drag preview without disturbing open text drafts or
    /// floating selections.
    pub(crate) fn open_omni_bar(&mut self) {
        if self.modal != ActiveModal::None {
            return;
        }
        self.cancel_drag_previews();
        self.modal = ActiveModal::OmniBar(OmniBarDraft::default());
    }

    /// Dismisses an open Omni Bar without running a command. Unlike
    /// [`Self::close_modal`], this keeps any deferred document action (such as a
    /// browser save still completing before `New` / `Open`) intact.
    pub(crate) fn close_omni_bar(&mut self) {
        if matches!(self.modal, ActiveModal::OmniBar(_)) {
            self.modal = ActiveModal::None;
        }
    }

    /// Replaces the Omni Bar search text and highlights the best match.
    pub(crate) fn set_omni_query(&mut self, query: &str) {
        if let ActiveModal::OmniBar(draft) = &mut self.modal {
            query.clone_into(&mut draft.query);
            draft.selected = 0;
        }
    }

    /// Moves the Omni Bar highlight down (`forward`) or up, wrapping at both ends.
    pub(crate) fn move_omni_selection(&mut self, forward: bool) {
        if let ActiveModal::OmniBar(draft) = &mut self.modal {
            let count = omni_matches(&draft.query).len();
            if count == 0 {
                draft.selected = 0;
                return;
            }
            let current = draft.selected.min(count - 1);
            draft.selected = if forward {
                (current + 1) % count
            } else {
                (current + count - 1) % count
            };
        }
    }

    /// Closes the Omni Bar and returns the highlighted command, or leaves it open
    /// and returns `None` when nothing matches the query.
    pub(crate) fn take_omni_selection(&mut self) -> Option<OmniCommand> {
        let ActiveModal::OmniBar(draft) = &self.modal else {
            return None;
        };
        let command = omni_matches(&draft.query).get(draft.selected)?.command;
        self.modal = ActiveModal::None;
        Some(command)
    }

    /// Runs an Omni Bar command through the same state entry points as its
    /// shortcut or menu item.
    pub(crate) fn run_omni_command(&mut self, command: OmniCommand) {
        match command {
            OmniCommand::Shortcut(shortcut) => self.handle_shortcut(shortcut),
            OmniCommand::Transform(transform) => self.apply_transform(transform),
            OmniCommand::ClearCanvas => self.clear_canvas(),
            OmniCommand::ResizeCanvas => self.open_resize_modal(),
            OmniCommand::ToggleHistoryTimeline => self.toggle_history_timeline(),
            OmniCommand::About => self.open_about_modal(),
        }
    }
}
