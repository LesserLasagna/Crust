//! Undo, redo, miniature history timeline jumps, and the change highlight on
//! [`PaintAppState`].

use std::ops::Range;

use super::{ActiveModal, PaintAppState};

/// Seconds the undo/redo change highlight stays visible while fading out.
const HISTORY_FLASH_SECONDS: f64 = 0.45;

/// Canvas region changed by the latest undo, redo, or timeline jump.
#[derive(Debug, Clone, Copy, PartialEq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct HistoryFlash {
    /// Changed rectangle `(x, y, width, height)` in canvas pixels.
    pub(crate) bounds: (u32, u32, u32, u32),
    /// [`crust_core::History::revision`] the highlight belongs to; any later
    /// history mutation invalidates it.
    revision: u64,
    /// UI time (seconds) at which the highlight was first painted.
    started: Option<f64>,
}

impl PaintAppState {
    fn prepare_undo(&mut self) {
        self.cancel_stroke();
        if self
            .selection
            .as_ref()
            .is_some_and(|s| s.floating.is_some())
        {
            self.commit_floating_selection();
        } else {
            self.selection = None;
        }
    }

    fn prepare_redo(&mut self) {
        self.cancel_stroke();
        if let Some(origin) = self
            .selection
            .take()
            .and_then(|s| s.floating)
            .and_then(|f| f.origin_snapshot)
        {
            self.canvas = origin;
        }
    }

    /// Returns whether undo/redo change highlight flashes are enabled.
    const fn history_flash_enabled(&self) -> bool {
        self.preferences.history_transition_effects
            && !self
                .preferences
                .effective_accessibility()
                .strong_focus_and_reduced_flash
    }

    /// Records the highlight for a history move that changed `bounds`.
    fn finish_history_move(&mut self, bounds: Option<(u32, u32, u32, u32)>) {
        self.texture_dirty = true;
        self.history_flash = bounds
            .filter(|_| self.history_flash_enabled())
            .map(|bounds| HistoryFlash {
                bounds,
                revision: self.history.revision(),
                started: None,
            });
    }

    /// Returns the region that differs between the live canvas and the state it
    /// just left: the whole canvas when `previous_size` differs, otherwise the
    /// diff against timeline state `previous` when it is still retained. Skipped
    /// entirely when transition effects are off.
    fn history_move_bounds(
        &self,
        previous_size: (u32, u32),
        previous: Option<usize>,
    ) -> Option<(u32, u32, u32, u32)> {
        if !self.history_flash_enabled() {
            return None;
        }
        let size = (self.canvas.width(), self.canvas.height());
        if size != previous_size {
            return Some((0, 0, size.0, size.1));
        }
        self.history
            .state_canvas(previous?, &self.canvas)
            .and_then(|canvas| self.canvas.diff_bounds(canvas))
    }

    /// Undoes the most recent edit, returning `true` if state changed.
    pub(crate) fn undo(&mut self) -> bool {
        self.prepare_undo();
        let size = (self.canvas.width(), self.canvas.height());
        if !self.history.undo(&mut self.canvas) {
            return false;
        }
        let bounds = self.history_move_bounds(size, Some(self.history.cursor() + 1));
        self.finish_history_move(bounds);
        "Undid last edit".clone_into(&mut self.status_message);
        true
    }

    /// Redoes the most recently undone edit, returning `true` if state changed.
    pub(crate) fn redo(&mut self) -> bool {
        if !self.history.can_redo() {
            return false;
        }
        self.prepare_redo();
        let size = (self.canvas.width(), self.canvas.height());
        if !self.history.redo(&mut self.canvas) {
            return false;
        }
        let bounds = self.history_move_bounds(size, self.history.cursor().checked_sub(1));
        self.finish_history_move(bounds);
        "Redid edit".clone_into(&mut self.status_message);
        true
    }

    /// Undoes up to `steps` edits, returning `false` without mutating state when `steps == 0` or undo is empty.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn undo_steps(&mut self, steps: usize) -> bool {
        if steps == 0 || !self.history.can_undo() {
            return false;
        }
        for _ in 0..steps {
            if !self.undo() {
                break;
            }
        }
        true
    }

    /// Redoes up to `steps` edits, returning `false` without mutating state when `steps == 0` or redo is empty.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn redo_steps(&mut self, steps: usize) -> bool {
        if steps == 0 || !self.redo() {
            return false;
        }
        for _ in 1..steps {
            if !self.redo() {
                break;
            }
        }
        true
    }

    /// Returns the display name of timeline state `index`: the action that
    /// produced it, or `Start` for the oldest retained state.
    pub(crate) fn history_state_title(&self, index: usize) -> &'static str {
        self.history.state_label(index).unwrap_or("Start")
    }

    /// Returns the at most `max_tiles` timeline state indices nearest the cursor.
    pub(crate) fn history_timeline_window(&self, max_tiles: usize) -> Range<usize> {
        let count = self.history.state_count();
        if count <= max_tiles {
            return 0..count;
        }
        let start = self
            .history
            .cursor()
            .saturating_sub(max_tiles / 2)
            .min(count - max_tiles);
        start..start + max_tiles
    }

    /// Jumps to timeline state `index` through the undo/redo path, returning
    /// `true` when that state was reached. Ignored while a modal is open, for the
    /// current state, and for out-of-range indices.
    ///
    /// Jumping backwards first commits a floating selection like undo does; the
    /// target keeps its identity even when that commit evicts older states, and
    /// the jump is abandoned when the commit evicts the target itself.
    pub(crate) fn jump_to_history_state(&mut self, index: usize) -> bool {
        let cursor = self.history.cursor();
        if self.modal != ActiveModal::None || index == cursor || index >= self.history.state_count()
        {
            return false;
        }
        let target = if index < cursor {
            let before = self.history.revision();
            self.prepare_undo();
            let committed = usize::from(self.history.revision() != before);
            self.history
                .cursor()
                .checked_sub(cursor - index + committed)
        } else {
            self.prepare_redo();
            Some(index)
        };
        let Some(target) = target else {
            "History state is no longer available".clone_into(&mut self.status_message);
            return false;
        };
        let size = (self.canvas.width(), self.canvas.height());
        let outgoing_after = self
            .history_flash_enabled()
            .then(|| self.history.jump_outgoing_index(&self.canvas, target))
            .flatten();
        // Only clone the outgoing canvas when the jump can evict it; otherwise
        // diff against its retained post-trimming snapshot directly.
        let before =
            (self.history_flash_enabled() && outgoing_after.is_none()).then(|| self.canvas.clone());
        let revision = self.history.revision();
        let reached = self.history.jump_to(&mut self.canvas, target);
        if self.history.revision() == revision {
            return false;
        }
        let restored = (self.canvas.width(), self.canvas.height());
        let bounds = match before {
            Some(previous) => {
                if restored == size {
                    self.canvas.diff_bounds(&previous)
                } else {
                    Some((0, 0, restored.0, restored.1))
                }
            }
            None => self.history_move_bounds(size, outgoing_after),
        };
        self.finish_history_move(bounds);
        let title = self.history_state_title(self.history.cursor());
        self.status_message = if reached {
            format!("Jumped to history state: {title}")
        } else {
            format!("History state is no longer available; stopped at: {title}")
        };
        reached
    }

    /// Returns the committed document pixels: the live canvas, or the pre-lift
    /// snapshot while a floating selection is being moved or pasted.
    pub(crate) fn committed_canvas(&self) -> &crust_core::Canvas {
        self.selection
            .as_ref()
            .and_then(|active| active.floating.as_ref())
            .and_then(|floating| floating.origin_snapshot.as_ref())
            .unwrap_or(&self.canvas)
    }

    /// Toggles the miniature history timeline strip for this session.
    pub(crate) fn toggle_history_timeline(&mut self) {
        self.show_history_timeline = !self.show_history_timeline;
        let label = if self.show_history_timeline {
            "History timeline shown"
        } else {
            "History timeline hidden"
        };
        label.clone_into(&mut self.status_message);
    }

    /// Returns the highlighted canvas rectangle and its opacity (`0.0..=1.0`) at
    /// UI time `now`, starting the fade on the first call and dropping the
    /// highlight once it expired, history changed, or the effect was disabled.
    pub(crate) fn history_flash_at(&mut self, now: f64) -> Option<((u32, u32, u32, u32), f32)> {
        let flash_enabled = self.history_flash_enabled();
        let flash = self.history_flash.as_mut()?;
        let elapsed = now - *flash.started.get_or_insert(now);
        if flash.revision != self.history.revision()
            || !flash_enabled
            || !(0.0..HISTORY_FLASH_SECONDS).contains(&elapsed)
        {
            self.history_flash = None;
            return None;
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the ratio is within 0.0..=1.0"
        )]
        let opacity = (1.0 - elapsed / HISTORY_FLASH_SECONDS) as f32;
        Some((flash.bounds, opacity))
    }
}
