//! File persistence, Open/Save/Save As modals, and guarded quit actions for [`PaintAppState`].

use std::path::PathBuf;

use crust_core::Canvas;

use super::{ActiveModal, PaintAppState, PendingAction};
use crate::telemetry::{self, Event};

struct OpTimer {
    #[cfg(not(target_arch = "wasm32"))]
    started: std::time::Instant,
}

#[cfg(not(target_arch = "wasm32"))]
impl OpTimer {
    fn start() -> Self {
        Self {
            started: std::time::Instant::now(),
        }
    }

    fn elapsed(&self) -> std::time::Duration {
        self.started.elapsed()
    }
}

#[cfg(target_arch = "wasm32")]
impl OpTimer {
    const fn start() -> Self {
        Self {}
    }

    #[expect(
        clippy::unused_self,
        reason = "matches native OpTimer::elapsed(&self) method API"
    )]
    const fn elapsed(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
}

impl PaintAppState {
    /// Opens the Open PNG modal prefilled with `active_path` (or empty string).
    pub(crate) fn open_load_modal(&mut self) {
        self.pending_after_save = None;
        self.cancel_stroke();
        let path_text = self
            .active_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        self.modal = ActiveModal::OpenPath {
            path_text,
            error: None,
        };
    }

    /// Requests opening a PNG file, prompting first if unsaved changes exist.
    #[cfg_attr(
        all(target_arch = "wasm32", not(test)),
        expect(
            dead_code,
            reason = "native open entry point is desktop-only until browser file I/O (#86)"
        )
    )]
    pub(crate) fn request_open_path(&mut self) {
        self.request_guarded_action(PendingAction::OpenPath);
    }

    /// Requests quitting the application, prompting first if unsaved changes exist.
    #[cfg_attr(
        all(target_arch = "wasm32", not(test)),
        expect(dead_code, reason = "quit is desktop-only")
    )]
    #[cfg_attr(
        target_arch = "wasm32",
        expect(
            clippy::missing_const_for_fn,
            clippy::unused_self,
            clippy::needless_pass_by_ref_mut,
            reason = "quit is a desktop-only no-op on wasm32"
        )
    )]
    pub(crate) fn request_quit(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        self.request_guarded_action(PendingAction::Quit);
    }

    pub(super) fn request_guarded_action(&mut self, action: PendingAction) {
        self.cancel_stroke();
        self.pending_after_save = None;
        if self.canvas.is_dirty() {
            self.modal = ActiveModal::ConfirmUnsaved { action };
        } else {
            self.execute_pending_action(action);
        }
    }

    fn execute_pending_action(&mut self, action: PendingAction) {
        match action {
            PendingAction::NewCanvas => self.open_new_modal(),
            PendingAction::OpenPath => self.open_load_modal(),
            PendingAction::Quit => self.should_quit = true,
        }
    }

    /// Saves the document from the unsaved-changes confirmation modal and continues the
    /// pending action, routing untitled canvases through Save As first.
    pub(crate) fn confirm_unsaved_save(&mut self) {
        let ActiveModal::ConfirmUnsaved { action } = self.modal else {
            return;
        };
        if self.active_path.is_some() {
            self.save();
            if !self.canvas.is_dirty() {
                self.pending_after_save = None;
                self.modal = ActiveModal::None;
                self.execute_pending_action(action);
            }
        } else {
            self.open_save_as_with_pending(Some(action));
        }
    }

    /// Discards unsaved changes in the confirmation modal and executes the pending action.
    pub(crate) fn confirm_unsaved_discard(&mut self) {
        let ActiveModal::ConfirmUnsaved { action } = self.modal else {
            return;
        };
        self.pending_after_save = None;
        self.modal = ActiveModal::None;
        self.execute_pending_action(action);
    }

    /// Cancels the unsaved-changes confirmation modal without discarding edits.
    pub(crate) fn confirm_unsaved_cancel(&mut self) {
        if matches!(self.modal, ActiveModal::ConfirmUnsaved { .. }) {
            self.close_modal();
        }
    }

    /// Validates and confirms loading a PNG from the path in the Open modal.
    pub(crate) fn confirm_open_path(&mut self) {
        let ActiveModal::OpenPath { path_text, error } = &mut self.modal else {
            return;
        };

        let trimmed = path_text.trim().to_owned();
        if trimmed.is_empty() {
            *error = Some("Enter a file path".to_owned());
            return;
        }

        let started = OpTimer::start();
        let result = Canvas::load_png(&trimmed);
        telemetry::record(Event::Open, result.is_ok(), started.elapsed());
        match result {
            Ok(loaded) => {
                let w = loaded.width();
                let h = loaded.height();
                self.canvas = loaded;
                self.history.clear();
                self.active_path = Some(PathBuf::from(&trimmed));
                self.drag = None;
                self.selection = None;
                self.text_entry = None;
                self.texture_dirty = true;
                self.modal = ActiveModal::None;
                self.status_message = format!("Opened {trimmed} ({w}x{h})");
            }
            Err(err) => {
                let msg = err.to_string();
                *error = Some(msg.clone());
                self.status_message = msg;
            }
        }
    }

    /// Commits any open text entry, then saves to `active_path` if set, otherwise opens the
    /// Save As modal.
    pub(crate) fn save(&mut self) {
        let Some(path) = self.active_path.clone() else {
            self.open_save_as_modal();
            return;
        };

        self.confirm_text_entry();
        self.commit_floating_selection();
        let started = OpTimer::start();
        let result = self.canvas.save_png(&path);
        telemetry::record(Event::Save, result.is_ok(), started.elapsed());
        match result {
            Ok(()) => {
                self.canvas.mark_clean();
                self.status_message = format!("Saved {}", path.display());
            }
            Err(err) => {
                self.status_message = err.to_string();
            }
        }
    }

    /// Opens the Save As modal prefilled with `active_path` or `"untitled.png"`.
    pub(crate) fn open_save_as_modal(&mut self) {
        self.open_save_as_with_pending(None);
    }

    fn open_save_as_with_pending(&mut self, pending: Option<PendingAction>) {
        self.confirm_text_entry();
        self.cancel_stroke();
        self.pending_after_save = pending;
        let path_text = self
            .active_path
            .as_ref()
            .map_or_else(|| "untitled.png".to_owned(), |p| p.display().to_string());
        self.modal = ActiveModal::SaveAsPath {
            path_text,
            error: None,
        };
    }

    /// Validates and confirms saving a PNG to the path in the Save As modal.
    pub(crate) fn confirm_save_as_path(&mut self) {
        let trimmed = {
            let ActiveModal::SaveAsPath { path_text, error } = &mut self.modal else {
                return;
            };
            let trimmed = path_text.trim().to_owned();
            if trimmed.is_empty() {
                *error = Some("Enter a file path".to_owned());
                return;
            }
            trimmed
        };

        self.commit_floating_selection();
        let started = OpTimer::start();
        let result = self.canvas.save_png(&trimmed);
        telemetry::record(Event::Save, result.is_ok(), started.elapsed());
        match result {
            Ok(()) => {
                self.canvas.mark_clean();
                self.active_path = Some(PathBuf::from(&trimmed));
                self.modal = ActiveModal::None;
                self.status_message = format!("Saved {trimmed}");
                if let Some(action) = self.pending_after_save.take() {
                    self.execute_pending_action(action);
                }
            }
            Err(err) => {
                if let ActiveModal::SaveAsPath { error, .. } = &mut self.modal {
                    *error = Some(err.to_string());
                }
            }
        }
    }
}
