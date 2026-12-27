//! Omni Bar command palette index, fuzzy filtering, and dispatch on [`PaintAppState`].

use super::commands::{COMMANDS, CommandEntry, OmniCommand};
use super::{ActiveModal, PaintAppState};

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
pub(crate) fn omni_matches(query: &str) -> Vec<&'static CommandEntry> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return COMMANDS.iter().collect();
    }
    let mut ranked: Vec<(usize, usize, &'static CommandEntry)> = COMMANDS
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
            OmniCommand::PlaceImage => self.request_place_image(),
            OmniCommand::ToggleHistoryTimeline => self.toggle_history_timeline(),
            OmniCommand::About => self.open_about_modal(),
        }
    }
}
