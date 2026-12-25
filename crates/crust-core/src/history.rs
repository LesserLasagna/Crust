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

/// Action label recorded by [`History::push`] when the caller gives none.
pub const DEFAULT_EDIT_LABEL: &str = "Edit";

/// One retained canvas state plus the label of the edit applied on top of it
/// (undo stack) or the edit that produces it (redo stack).
#[derive(Debug, Clone)]
struct Snapshot {
    canvas: Canvas,
    label: &'static str,
}

impl Snapshot {
    fn bytes(&self) -> usize {
        self.canvas.as_rgba().len()
    }
}

/// Bounded undo/redo history storing full [`Canvas`] snapshots.
///
/// The retained states form a timeline: state `0` is the oldest undo snapshot,
/// state [`History::cursor`] is the live canvas, and later states are redoable.
#[derive(Debug, Clone)]
pub struct History {
    max_snapshots: usize,
    max_bytes: usize,
    undo_stack: VecDeque<Snapshot>,
    redo_stack: VecDeque<Snapshot>,
    revision: u64,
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
            revision: 0,
        }
    }

    /// Returns the configured maximum snapshot capacity across undo/redo history.
    #[must_use]
    pub const fn max_snapshots(&self) -> usize {
        self.max_snapshots
    }

    /// Returns the timeline index where the outgoing `current` canvas will sit
    /// after jumping from the current cursor to `index`, or `None` if the jump
    /// is invalid or would evict `current` along the way.
    #[must_use]
    pub fn jump_outgoing_index(&self, current: &Canvas, index: usize) -> Option<usize> {
        let cursor = self.cursor();
        let count = self.state_count();
        if self.max_snapshots == 0 || index >= count || index == cursor {
            return None;
        }
        let live_bytes = current.as_rgba().len();
        if live_bytes > self.max_bytes {
            return None;
        }
        // Mirror stack byte sizes via `state_canvas` without cloning pixels.
        let mut undo: VecDeque<(usize, bool)> = (0..cursor)
            .filter_map(|i| {
                self.state_canvas(i, current)
                    .map(|c| (c.as_rgba().len(), false))
            })
            .collect();
        let mut redo: VecDeque<(usize, bool)> = (cursor + 1..count)
            .rev()
            .filter_map(|i| {
                self.state_canvas(i, current)
                    .map(|c| (c.as_rgba().len(), false))
            })
            .collect();
        let mut total_bytes = self.retained_bytes();
        let mut live = (live_bytes, true);
        let backwards = index < cursor;
        for _ in 0..cursor.abs_diff(index) {
            let next = if backwards {
                undo.pop_back()?
            } else {
                redo.pop_back()?
            };
            total_bytes = total_bytes.saturating_sub(next.0);
            if live.0 > self.max_bytes {
                if backwards {
                    redo.clear();
                } else {
                    undo.clear();
                }
            } else {
                total_bytes = total_bytes.saturating_add(live.0);
                if backwards {
                    redo.push_back(live);
                } else {
                    undo.push_back(live);
                }
                while undo.len() + redo.len() > self.max_snapshots || total_bytes > self.max_bytes {
                    let dropped = if backwards {
                        undo.pop_front().or_else(|| redo.pop_front())
                    } else {
                        redo.pop_front().or_else(|| undo.pop_front())
                    };
                    let Some((bytes, _)) = dropped else {
                        break;
                    };
                    total_bytes = total_bytes.saturating_sub(bytes);
                }
            }
            live = next;
        }
        if let Some(pos) = undo.iter().position(|(_, is_out)| *is_out) {
            return Some(pos);
        }
        redo.iter()
            .position(|(_, is_out)| *is_out)
            .map(|pos| undo.len() + redo.len() - pos)
    }

    /// Returns a counter that changes whenever the retained states or the cursor
    /// change, so callers can cache data derived from the timeline.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    const fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    /// Returns total RGBA8 bytes currently retained across undo and redo stacks.
    #[must_use]
    pub fn retained_bytes(&self) -> usize {
        self.undo_stack
            .iter()
            .chain(self.redo_stack.iter())
            .fold(0_usize, |acc, snapshot| {
                acc.saturating_add(snapshot.bytes())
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
        self.touch();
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

    /// Returns the number of timeline states: every undo and redo snapshot plus
    /// the live canvas.
    #[must_use]
    pub fn state_count(&self) -> usize {
        self.undo_stack.len() + self.redo_stack.len() + 1
    }

    /// Returns the timeline index of the live canvas (`undo_len()`).
    #[must_use]
    pub fn cursor(&self) -> usize {
        self.undo_stack.len()
    }

    /// Returns the label of the edit that produced timeline state `index`, or
    /// `None` for state `0` (the oldest retained state) and out-of-range indices.
    #[must_use]
    pub fn state_label(&self, index: usize) -> Option<&'static str> {
        let edit = index.checked_sub(1)?;
        let undo_len = self.undo_stack.len();
        if edit < undo_len {
            return self.undo_stack.get(edit).map(|snapshot| snapshot.label);
        }
        // Redo snapshots are stacked with the next state at the back.
        let from_back = edit - undo_len;
        let position = self.redo_stack.len().checked_sub(from_back + 1)?;
        self.redo_stack.get(position).map(|snapshot| snapshot.label)
    }

    /// Returns the canvas of timeline state `index`: a retained snapshot, or
    /// `current` at the cursor. Returns `None` when `index` is out of range.
    #[must_use]
    pub fn state_canvas<'a>(&'a self, index: usize, current: &'a Canvas) -> Option<&'a Canvas> {
        let cursor = self.cursor();
        match index.cmp(&cursor) {
            std::cmp::Ordering::Less => self.undo_stack.get(index).map(|s| &s.canvas),
            std::cmp::Ordering::Equal => Some(current),
            std::cmp::Ordering::Greater => {
                let position = self.redo_stack.len().checked_sub(index - cursor)?;
                self.redo_stack.get(position).map(|s| &s.canvas)
            }
        }
    }

    /// Records a pre-edit snapshot labelled [`DEFAULT_EDIT_LABEL`] and clears
    /// the redo stack. See [`History::push_labeled`].
    pub fn push(&mut self, snapshot: &Canvas) {
        self.push_labeled(snapshot, DEFAULT_EDIT_LABEL);
    }

    /// Records a pre-edit snapshot for the edit named `label` and clears the redo stack.
    /// If `max_snapshots == 0`, no snapshot is retained. If `snapshot` exceeds
    /// the byte budget, clears `undo_stack` so undo cannot skip over the
    /// unrecorded edit. When at capacity or byte budget, drops oldest undo snapshots.
    pub fn push_labeled(&mut self, snapshot: &Canvas, label: &'static str) {
        self.touch();
        self.redo_stack.clear();
        if self.max_snapshots == 0 {
            return;
        }
        if snapshot.as_rgba().len() > self.max_bytes {
            self.undo_stack.clear();
            return;
        }
        self.undo_stack.push_back(Snapshot {
            canvas: snapshot.clone(),
            label,
        });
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
        self.touch();
        let undone = Snapshot {
            canvas: std::mem::replace(current, prev.canvas),
            label: prev.label,
        };
        if self.max_snapshots == 0 || undone.bytes() > self.max_bytes {
            self.redo_stack.clear();
        } else {
            self.redo_stack.push_back(undone);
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
        self.touch();
        let redone_from = Snapshot {
            canvas: std::mem::replace(current, next.canvas),
            label: next.label,
        };
        if self.max_snapshots == 0 || redone_from.bytes() > self.max_bytes {
            self.undo_stack.clear();
        } else {
            self.undo_stack.push_back(redone_from);
            self.trim_to_bounds(true);
        }
        true
    }

    /// Moves to timeline state `index` by repeated [`History::undo`] or
    /// [`History::redo`], leaving `current` holding that state.
    ///
    /// Returns `true` when that state was reached (including when it already was
    /// current). Evicting other states along the way to stay within the count or
    /// byte bounds shifts indices but does not stop the jump. Returns `false`
    /// without changing anything when `index` is out of range, and `false` at the
    /// last state reached when the target itself is evicted mid-jump.
    pub fn jump_to(&mut self, current: &mut Canvas, index: usize) -> bool {
        if index >= self.state_count() {
            return false;
        }
        let backwards = index < self.cursor();
        for _ in 0..self.cursor().abs_diff(index) {
            let moved = if backwards {
                self.undo(current)
            } else {
                self.redo(current)
            };
            if !moved {
                return false;
            }
        }
        true
    }

    /// Clears both undo and redo stacks (called on New or Load).
    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.touch();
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

    #[test]
    fn timeline_labels_follow_edits_across_undo_redo_and_eviction() {
        let mut history = History::new(3);
        let mut canvas = Canvas::new(1, 1, Color::WHITE).unwrap();
        assert_eq!((history.state_count(), history.cursor()), (1, 0));
        assert_eq!(history.state_label(0), None);
        assert_eq!(history.state_canvas(0, &canvas), Some(&canvas));
        assert_eq!(history.state_canvas(1, &canvas), None);

        let start = history.revision();
        history.push_labeled(&canvas, "Pencil");
        canvas.set_pixel(0, 0, Color::rgb(1, 0, 0));
        history.push_labeled(&canvas, "Fill");
        canvas.set_pixel(0, 0, Color::rgb(2, 0, 0));
        history.push(&canvas);
        canvas.set_pixel(0, 0, Color::rgb(3, 0, 0));
        assert_ne!(history.revision(), start);
        assert_eq!((history.state_count(), history.cursor()), (4, 3));
        let labels = |h: &History| (0..5).map(|i| h.state_label(i)).collect::<Vec<_>>();
        let expected = vec![None, Some("Pencil"), Some("Fill"), Some("Edit"), None];
        assert_eq!(labels(&history), expected);

        // Labels and snapshots stay attached to their states while the cursor moves.
        let before_undo = history.revision();
        assert!(history.undo(&mut canvas));
        assert!(history.undo(&mut canvas));
        assert_ne!(history.revision(), before_undo);
        assert_eq!((history.state_count(), history.cursor()), (4, 1));
        assert_eq!(labels(&history), expected);
        let red = |h: &History, c: &Canvas, i| {
            h.state_canvas(i, c)
                .and_then(|s| s.get_pixel(0, 0))
                .map(|p| p.r)
        };
        assert_eq!(
            (0..5)
                .map(|i| red(&history, &canvas, i))
                .collect::<Vec<_>>(),
            [Some(255), Some(1), Some(2), Some(3), None]
        );
        assert!(history.redo(&mut canvas));
        assert_eq!(history.cursor(), 2);
        assert_eq!(labels(&history), expected);

        // A new edit drops redo states; capacity eviction drops the oldest label.
        history.push_labeled(&canvas, "Line");
        canvas.set_pixel(0, 0, Color::rgb(9, 0, 0));
        assert_eq!(
            labels(&history),
            [None, Some("Pencil"), Some("Fill"), Some("Line"), None]
        );
        history.push_labeled(&canvas, "Rect");
        assert_eq!(
            labels(&history),
            [None, Some("Fill"), Some("Line"), Some("Rect"), None]
        );

        let before_clear = history.revision();
        history.clear();
        assert_ne!(history.revision(), before_clear);
        assert_eq!(history.state_count(), 1);
    }

    #[test]
    fn jump_to_replays_undo_or_redo_and_stops_at_a_broken_chain() {
        let mut history = History::new(10);
        let mut canvas = Canvas::new(1, 1, Color::rgb(0, 0, 0)).unwrap();
        for step in 1..=4_u8 {
            history_push_color(&mut history, &mut canvas, Color::rgb(step, 0, 0));
        }
        let red = |c: &Canvas| c.get_pixel(0, 0).map(|p| p.r);

        assert!(history.jump_to(&mut canvas, 1));
        assert_eq!((history.cursor(), red(&canvas)), (1, Some(1)));
        assert!(history.jump_to(&mut canvas, 4));
        assert_eq!((history.cursor(), red(&canvas)), (4, Some(4)));
        assert!(history.jump_to(&mut canvas, 0));
        assert_eq!((history.cursor(), red(&canvas)), (0, Some(0)));

        // The current index is a no-op; out-of-range indices change nothing.
        let revision = history.revision();
        assert!(history.jump_to(&mut canvas, 0));
        assert!(!history.jump_to(&mut canvas, 5));
        assert_eq!((history.cursor(), history.revision()), (0, revision));

        // An oversized live canvas clears the redo chain on the first undo; the
        // backwards jump itself still reaches its target.
        let mut chain = History::with_byte_budget(10, 8);
        let mut doc = Canvas::new(1, 1, Color::WHITE).unwrap();
        chain.push(&doc);
        doc.set_pixel(0, 0, Color::RED);
        chain.push(&doc);
        doc.resize(2, 2, Color::BLUE).unwrap(); // 16 bytes > 8 budget
        assert!(chain.jump_to(&mut doc, 0));
        assert_eq!((chain.cursor(), chain.state_count()), (0, 2));
        assert_eq!(doc.get_pixel(0, 0), Some(Color::WHITE));

        // Byte-budget eviction of older states shifts indices without stopping
        // the jump: A, B, C (4 bytes each) plus an 8-byte live D in 12 bytes.
        let mut tight = History::with_byte_budget(10, 12);
        let mut sheet = Canvas::new(1, 1, Color::rgb(10, 0, 0)).unwrap();
        history_push_color(&mut tight, &mut sheet, Color::rgb(20, 0, 0));
        history_push_color(&mut tight, &mut sheet, Color::rgb(30, 0, 0));
        tight.push(&sheet);
        sheet.resize(2, 1, Color::WHITE).unwrap();
        assert_eq!(tight.cursor(), 3);
        assert!(tight.jump_to(&mut sheet, 1));
        assert_eq!(red(&sheet), Some(20));

        // A forward jump whose target is evicted stops at the last state reached.
        let mut forward = History::with_byte_budget(10, 8);
        let mut page = Canvas::new(1, 1, Color::rgb(1, 0, 0)).unwrap();
        history_push_color(&mut forward, &mut page, Color::rgb(2, 0, 0));
        history_push_color(&mut forward, &mut page, Color::rgb(3, 0, 0));
        assert!(forward.jump_to(&mut page, 0));
        page.resize(2, 1, Color::rgb(9, 0, 0)).unwrap(); // live canvas is now 8 bytes
        assert!(!forward.jump_to(&mut page, 2));
        assert_eq!(red(&page), Some(2));
        assert!(!forward.can_redo());
    }

    fn history_push_color(history: &mut History, canvas: &mut Canvas, color: Color) {
        history.push(canvas);
        canvas.set_pixel(0, 0, color);
    }

    #[test]
    fn jump_outgoing_index_handles_byte_saturated_and_mixed_size_histories() {
        // Four 2x2 snapshots (16 bytes each) saturate the 64-byte budget.
        let mut history = History::with_byte_budget(10, 64);
        let mut canvas = Canvas::new(2, 2, Color::rgb(1, 0, 0)).unwrap();
        for shade in 2..=5 {
            history_push_color(&mut history, &mut canvas, Color::rgb(shade, 0, 0));
        }
        assert_eq!(history.retained_bytes(), 64);
        assert_eq!(history.jump_outgoing_index(&canvas, 0), Some(4));
        assert_eq!(history.jump_outgoing_index(&canvas, 2), Some(4));
        assert!(history.jump_to(&mut canvas, 0));
        assert_eq!(history.jump_outgoing_index(&canvas, 4), Some(0));
        assert_eq!(history.jump_outgoing_index(&canvas, 1), Some(0));

        // Mixed-size history: undo [24, 24, 4] + live 24 in 64 bytes.
        // Jumping back to state 1 drops only the oldest 24-byte undo entry;
        // outgoing stays redoable at post-trimming index 2.
        let mut mixed = History::with_byte_budget(10, 64);
        let mut doc = Canvas::new(6, 1, Color::rgb(10, 0, 0)).unwrap(); // 24 bytes
        mixed.push(&doc);
        doc.set_pixel(0, 0, Color::rgb(20, 0, 0));
        mixed.push(&doc);
        doc.resize(1, 1, Color::rgb(30, 0, 0)).unwrap(); // 4 bytes
        mixed.push(&doc);
        doc.resize(6, 1, Color::rgb(40, 0, 0)).unwrap(); // 24 bytes
        let outgoing = doc.clone();
        assert_eq!(mixed.jump_outgoing_index(&doc, 1), Some(2));
        assert!(mixed.jump_to(&mut doc, 1));
        assert_eq!(mixed.state_canvas(2, &doc), Some(&outgoing));

        // Growing the live canvas past the budget evicts outgoing on step 0.
        doc.resize(17, 1, Color::WHITE).unwrap(); // 68 bytes > 64
        assert_eq!(mixed.jump_outgoing_index(&doc, 0), None);
        assert_eq!(mixed.jump_outgoing_index(&doc, mixed.cursor()), None);
        assert_eq!(mixed.jump_outgoing_index(&doc, 99), None);
        let zero = History::with_byte_budget(0, 64);
        assert_eq!(zero.jump_outgoing_index(&doc, 0), None);
    }
}
