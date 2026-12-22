//! Bounded undo/redo snapshot history for [`Canvas`].

use std::collections::VecDeque;

use crate::canvas::Canvas;

/// Default maximum number of undo snapshots retained by [`History`].
pub const DEFAULT_MAX_SNAPSHOTS: usize = 50;
/// Default retained pixel-byte budget for [`History`] snapshots.
#[cfg(target_arch = "wasm32")]
pub const DEFAULT_MAX_HISTORY_BYTES: usize = 64 * 1024 * 1024;
/// Default retained pixel-byte budget for [`History`] snapshots.
#[cfg(not(target_arch = "wasm32"))]
pub const DEFAULT_MAX_HISTORY_BYTES: usize = 256 * 1024 * 1024;

/// Bounded undo/redo history storing full [`Canvas`] snapshots.
#[derive(Debug, Clone)]
pub struct History {
    max_snapshots: usize,
    max_bytes: usize,
    undo_stack: VecDeque<Canvas>,
    redo_stack: VecDeque<Canvas>,
}

impl Default for History {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_SNAPSHOTS)
    }
}

impl History {
    /// Creates an empty [`History`] retaining at most `max_snapshots` entries
    /// within [`DEFAULT_MAX_HISTORY_BYTES`].
    #[must_use]
    pub const fn new(max_snapshots: usize) -> Self {
        Self::with_byte_budget(max_snapshots, DEFAULT_MAX_HISTORY_BYTES)
    }

    /// Creates an empty [`History`] bounded by both snapshot count and total
    /// retained RGBA byte budget across undo and redo stacks.
    #[must_use]
    pub const fn with_byte_budget(max_snapshots: usize, max_bytes: usize) -> Self {
        Self {
            max_snapshots,
            max_bytes,
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
        }
    }

    /// Returns the configured maximum snapshot capacity across undo/redo history.
    #[must_use]
    pub const fn max_snapshots(&self) -> usize {
        self.max_snapshots
    }

    /// Returns total RGBA8 bytes currently retained across undo and redo stacks.
    #[must_use]
    pub fn retained_bytes(&self) -> usize {
        self.undo_stack
            .iter()
            .chain(self.redo_stack.iter())
            .fold(0_usize, |acc, canvas| {
                acc.saturating_add(canvas.as_rgba().len())
            })
    }

    fn trim_to_bounds(&mut self, prefer_drop_redo: bool) {
        while self.undo_stack.len() + self.redo_stack.len() > self.max_snapshots
            || self.retained_bytes() > self.max_bytes
        {
            let dropped = if prefer_drop_redo {
                self.redo_stack
                    .pop_front()
                    .or_else(|| self.undo_stack.pop_front())
            } else {
                self.undo_stack
                    .pop_front()
                    .or_else(|| self.redo_stack.pop_front())
            };
            if dropped.is_none() {
                break;
            }
        }
    }

    /// Updates the maximum snapshot capacity, dropping oldest entries across
    /// undo and redo stacks when the new limit is smaller.
    pub fn set_max_snapshots(&mut self, max_snapshots: usize) {
        self.max_snapshots = max_snapshots;
        self.trim_to_bounds(true);
    }

    /// Returns `true` if at least one undo snapshot is available.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// Returns `true` if at least one redo snapshot is available.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Returns the number of stored undo snapshots.
    #[must_use]
    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    /// Returns the number of stored redo snapshots.
    #[must_use]
    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }

    /// Records a pre-edit snapshot and clears the redo stack.
    /// If `max_snapshots == 0`, no snapshot is retained. If `snapshot` exceeds
    /// the byte budget, clears `undo_stack` so undo cannot skip over the
    /// unrecorded edit. When at capacity or byte budget, drops oldest undo snapshots.
    pub fn push(&mut self, snapshot: &Canvas) {
        self.redo_stack.clear();
        if self.max_snapshots == 0 {
            return;
        }
        if snapshot.as_rgba().len() > self.max_bytes {
            self.undo_stack.clear();
            return;
        }
        self.undo_stack.push_back(snapshot.clone());
        self.trim_to_bounds(true);
    }

    /// Restores the most recent undo snapshot into `current`, pushing `current`
    /// onto the redo stack within configured count and byte bounds (clearing
    /// `redo_stack` if `current` exceeds the byte budget).
    /// Returns `false` if the undo stack is empty.
    pub fn undo(&mut self, current: &mut Canvas) -> bool {
        let Some(prev) = self.undo_stack.pop_back() else {
            return false;
        };
        let next_redo = std::mem::replace(current, prev);
        if self.max_snapshots == 0 || next_redo.as_rgba().len() > self.max_bytes {
            self.redo_stack.clear();
        } else {
            self.redo_stack.push_back(next_redo);
            self.trim_to_bounds(false);
        }
        true
    }

    /// Re-applies the most recent redo snapshot into `current`, pushing `current`
    /// onto the undo stack within configured count and byte bounds (clearing
    /// `undo_stack` if `current` exceeds the byte budget).
    /// Returns `false` if the redo stack is empty.
    pub fn redo(&mut self, current: &mut Canvas) -> bool {
        let Some(next) = self.redo_stack.pop_back() else {
            return false;
        };
        let next_undo = std::mem::replace(current, next);
        if self.max_snapshots == 0 || next_undo.as_rgba().len() > self.max_bytes {
            self.undo_stack.clear();
        } else {
            self.undo_stack.push_back(next_undo);
            self.trim_to_bounds(true);
        }
        true
    }

    /// Clears both undo and redo stacks (called on New or Load).
    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_MAX_SNAPSHOTS, History};
    use crate::canvas::Canvas;
    use crate::color::Color;

    #[test]
    fn empty_history_undo_redo_return_false() {
        let mut history = History::default();
        assert_eq!(history.max_snapshots(), DEFAULT_MAX_SNAPSHOTS);
        assert!(!history.can_undo());
        assert!(!history.can_redo());
        assert_eq!(history.undo_len(), 0);
        assert_eq!(history.redo_len(), 0);

        let mut canvas = Canvas::new(2, 2, Color::WHITE).unwrap();
        assert!(!history.undo(&mut canvas));
        assert!(!history.redo(&mut canvas));
    }

    #[test]
    fn push_undo_redo_across_resize_and_clear_redo_on_new_push() {
        let mut history = History::default();
        let mut canvas = Canvas::new(2, 2, Color::WHITE).unwrap();

        history.push(&canvas);
        canvas.set_pixel(0, 0, Color::RED);

        history.push(&canvas);
        canvas.resize(4, 3, Color::BLUE).unwrap();

        assert_eq!(history.undo_len(), 2);
        assert_eq!(history.redo_len(), 0);

        // Undo resize
        assert!(history.undo(&mut canvas));
        assert_eq!(canvas.width(), 2);
        assert_eq!(canvas.height(), 2);
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::RED));
        assert_eq!(history.undo_len(), 1);
        assert_eq!(history.redo_len(), 1);

        // Redo resize
        assert!(history.redo(&mut canvas));
        assert_eq!(canvas.width(), 4);
        assert_eq!(canvas.height(), 3);
        assert_eq!(canvas.get_pixel(3, 2), Some(Color::BLUE));

        // Undo both, then push a new edit which must clear redo
        assert!(history.undo(&mut canvas));
        assert!(history.undo(&mut canvas));
        assert!(history.can_redo());
        history.push(&canvas);
        assert!(!history.can_redo());
        assert_eq!(history.redo_len(), 0);
    }

    #[test]
    fn capacity_truncation_drops_oldest_and_clear_empties() {
        let mut small = History::new(3);
        let mut canvas = Canvas::new(1, 1, Color::WHITE).unwrap();

        for step in 1..=5_u8 {
            history_push_color(&mut small, &mut canvas, Color::rgb(step, 0, 0));
        }

        assert_eq!(small.undo_len(), 3);
        // Current has r=5; undo stack should have r=2, r=3, r=4 (r=0 and r=1 dropped)
        assert!(small.undo(&mut canvas));
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::rgb(4, 0, 0)));
        assert!(small.undo(&mut canvas));
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::rgb(3, 0, 0)));
        assert!(small.undo(&mut canvas));
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::rgb(2, 0, 0)));
        assert!(!small.undo(&mut canvas));

        small.clear();
        assert!(!small.can_undo());
        assert!(!small.can_redo());

        // Default capacity (50) drops oldest past 50
        let mut default_hist = History::default();
        let mut c50 = Canvas::new(1, 1, Color::BLACK).unwrap();
        for step in 0..55_u8 {
            history_push_color(&mut default_hist, &mut c50, Color::rgb(step, 0, 0));
        }
        assert_eq!(default_hist.undo_len(), DEFAULT_MAX_SNAPSHOTS);
    }

    #[test]
    fn zero_capacity_history_is_noop_except_clearing_redo() {
        let mut zero = History::new(0);
        let mut canvas = Canvas::new(2, 2, Color::WHITE).unwrap();
        zero.push(&canvas);
        assert!(!zero.can_undo());
        assert_eq!(zero.undo_len(), 0);
        assert!(!zero.undo(&mut canvas));
    }

    #[test]
    fn set_max_snapshots_trims_oldest_entries_and_bounds_redo() {
        let mut history = History::new(5);
        let mut canvas = Canvas::new(2, 2, Color::WHITE).unwrap();
        for i in 0..4_u8 {
            history_push_color(
                &mut history,
                &mut canvas,
                Color::rgb(i.saturating_mul(50), 0, 0),
            );
        }
        assert_eq!(history.undo_len(), 4);
        history.set_max_snapshots(2);
        assert_eq!(history.max_snapshots(), 2);
        assert_eq!(history.undo_len(), 2);
        assert!(history.undo(&mut canvas));
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::rgb(100, 0, 0)));
        assert!(history.undo(&mut canvas));
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::rgb(50, 0, 0)));
        assert!(!history.undo(&mut canvas));
        assert_eq!(history.redo_len(), 2);

        history.set_max_snapshots(1);
        assert_eq!(history.redo_len(), 1);
        assert!(history.redo(&mut canvas));
        assert_eq!(history.undo_len(), 1);
        assert_eq!(history.undo_len() + history.redo_len(), 1);

        // Mixed undo+redo shrink enforces total retained bound across undo transitions.
        let mut mixed = History::new(4);
        let mut c = Canvas::new(2, 2, Color::WHITE).unwrap();
        history_push_color(&mut mixed, &mut c, Color::RED);
        history_push_color(&mut mixed, &mut c, Color::BLUE);
        assert!(mixed.undo(&mut c));
        assert_eq!((mixed.undo_len(), mixed.redo_len()), (1, 1));
        mixed.set_max_snapshots(1);
        assert_eq!(mixed.undo_len() + mixed.redo_len(), 1);
        assert!(mixed.undo(&mut c));
        assert_eq!(mixed.undo_len() + mixed.redo_len(), 1);
    }

    #[test]
    fn byte_budget_evicts_and_breaks_chain_on_oversized_snapshot() {
        // Byte-budget eviction caps retained bytes even when count limit is large.
        let mut budgeted = History::with_byte_budget(512, 32);
        let mut small = Canvas::new(2, 2, Color::WHITE).unwrap(); // 16 bytes each
        for step in 1..=5_u8 {
            history_push_color(&mut budgeted, &mut small, Color::rgb(step, 0, 0));
        }
        assert_eq!(budgeted.undo_len(), 2);
        assert!(budgeted.retained_bytes() <= 32);

        // Oversized pre-edit snapshot breaks the history chain instead of letting
        // undo/redo jump over unrecorded edits to an older small canvas.
        let mut chain = History::with_byte_budget(10, 32);
        let mut doc = Canvas::new(2, 2, Color::WHITE).unwrap(); // 16 bytes
        chain.push(&doc);
        doc.resize(4, 4, Color::RED).unwrap(); // 64 bytes (> 32 budget)
        assert_eq!(chain.undo_len(), 1);
        // Undo when current doc exceeds budget clears redo_stack instead of keeping stale redo.
        assert!(chain.undo(&mut doc));
        assert_eq!(chain.redo_len(), 0);
        assert_eq!((doc.width(), doc.height()), (2, 2));

        // Push when pre-edit doc exceeds budget clears undo_stack.
        chain.push(&doc);
        doc.resize(4, 4, Color::BLUE).unwrap();
        chain.push(&doc);
        assert_eq!(chain.undo_len(), 0);
        assert!(!chain.undo(&mut doc));

        // Redo when current doc exceeds budget clears undo_stack.
        let mut redo_chain = History::with_byte_budget(10, 32);
        let mut small_doc = Canvas::new(2, 2, Color::WHITE).unwrap();
        history_push_color(&mut redo_chain, &mut small_doc, Color::RED);
        assert!(redo_chain.undo(&mut small_doc));
        assert_eq!(redo_chain.redo_len(), 1);
        small_doc.resize(4, 4, Color::GREEN).unwrap(); // 64 bytes (> 32 budget)
        assert!(redo_chain.redo(&mut small_doc));
        assert_eq!(redo_chain.undo_len(), 0);
    }

    fn history_push_color(history: &mut History, canvas: &mut Canvas, color: Color) {
        history.push(canvas);
        canvas.set_pixel(0, 0, color);
    }
}
