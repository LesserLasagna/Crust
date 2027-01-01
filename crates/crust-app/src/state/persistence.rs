//! File persistence, Open/Save/Save As modals, and guarded quit actions for [`PaintAppState`].

use std::path::{Path, PathBuf};

use crust_core::{Canvas, CanvasError, Color, IoError, Point};

use super::{ActiveModal, PaintAppState};
use crate::telemetry::{self, Event};

/// Error returned by [`PaintAppState::place_png_path`].
#[derive(Debug)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) enum PlaceImageError {
    /// Failed to read or decode the PNG file.
    Io(IoError),
    /// Placement or memory-budget validation rejected the decoded image.
    Placement(String),
}

impl std::fmt::Display for PlaceImageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(err) => write!(f, "{err}"),
            Self::Placement(msg) => f.write_str(msg),
        }
    }
}

/// Deferred document action waiting on unsaved-changes confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) enum PendingAction {
    /// Open the New Canvas modal.
    NewCanvas,
    /// Open a PNG file via the path prompt (desktop) or browser file picker (`wasm32`).
    OpenPath,
    /// Open a drag-and-dropped PNG image buffer.
    OpenDropped,
    /// Close the application window.
    #[cfg_attr(
        all(target_arch = "wasm32", not(test)),
        expect(dead_code, reason = "window quit is desktop-only")
    )]
    Quit,
    /// Relaunch the desktop application after installing a verified update.
    #[cfg_attr(
        all(target_arch = "wasm32", not(test)),
        expect(dead_code, reason = "binary restart is desktop-only")
    )]
    RestartForUpdate,
    /// Reload the browser page (`wasm32`) to activate a newer deployed build.
    ReloadForUpdate,
}

/// Exit action requested by the UI or update flow.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) enum ExitAction {
    /// Keep the application running.
    #[default]
    None,
    /// Close the application window.
    Quit,
    /// Relaunch the desktop binary at the given path after an update.
    Restart(PathBuf),
}

/// Asynchronous browser file I/O request queued by [`PaintAppState`] for `wasm32`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    all(not(target_arch = "wasm32"), not(test)),
    expect(
        dead_code,
        reason = "web file intents are consumed by wasm32 WebIoBridge and unit tests"
    )
)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) enum WebFileIntent {
    /// Open a browser file picker for selecting a PNG image.
    OpenPicker,
    /// Open a browser file picker for placing a PNG onto the existing canvas.
    PlacePicker {
        /// Document generation active when the picker was requested.
        doc_gen: u64,
        /// Monotonic placement request sequence on that document.
        seq: u64,
    },
    /// Write encoded PNG bytes back to the retained `FileSystemFileHandle`.
    SaveInPlace {
        /// Monotonic save request sequence.
        seq: u64,
        /// Document generation active when the save was queued.
        doc_gen: u64,
        /// Hash of `(width, height, rgba)` at save dispatch time.
        snapshot_hash: u64,
        /// Encoded RGBA PNG payload.
        bytes: Vec<u8>,
    },
    /// Open `showSaveFilePicker`, write PNG bytes, and retain the chosen handle.
    SaveAsPicker {
        /// Monotonic save request sequence.
        seq: u64,
        /// Document generation active when the save was queued.
        doc_gen: u64,
        /// Hash of `(width, height, rgba)` at save dispatch time.
        snapshot_hash: u64,
        /// Suggested default filename (`.png`).
        suggested_name: String,
        /// Encoded RGBA PNG payload.
        bytes: Vec<u8>,
    },
    /// Trigger a browser Blob `<a download>` with encoded PNG bytes.
    Download {
        /// Monotonic save request sequence.
        seq: u64,
        /// Document generation active when the save was queued.
        doc_gen: u64,
        /// Hash of `(width, height, rgba)` at save dispatch time.
        snapshot_hash: u64,
        /// Normalized `.png` download filename.
        filename: String,
        /// Encoded RGBA PNG payload.
        bytes: Vec<u8>,
    },
    /// Clear any retained `FileSystemFileHandle` after starting a new or dropped document.
    ClearRetainedHandle,
}

/// Normalizes a user-supplied or dropped filename into a safe `.png` basename.
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn normalize_web_filename(raw: &str) -> String {
    let base = raw.trim().rsplit(['/', '\\']).next().unwrap_or("").trim();
    if base.is_empty() {
        return "untitled.png".to_owned();
    }
    if let Some((stem, ext)) = base.rsplit_once('.')
        && ext.eq_ignore_ascii_case("png")
    {
        if stem.is_empty() {
            return "untitled.png".to_owned();
        }
        return base.to_owned();
    }
    format!("{base}.png")
}

#[cfg_attr(
    all(not(target_arch = "wasm32"), not(test)),
    expect(
        dead_code,
        reason = "save snapshot hashing is used on wasm32 and unit tests"
    )
)]
fn canvas_snapshot_hash(canvas: &crust_core::Canvas) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in canvas
        .width()
        .to_le_bytes()
        .into_iter()
        .chain(canvas.height().to_le_bytes())
    {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    for &b in canvas.as_rgba() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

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
    #[cfg_attr(
        all(target_arch = "wasm32", not(test)),
        expect(dead_code, reason = "local path open prompt is desktop-only")
    )]
    pub(crate) fn open_load_modal(&mut self) {
        self.pending_after_save = None;
        self.cancel_stroke();
        let path_text = self
            .active_path
            .as_ref()
            .map_or_default(|p| p.display().to_string());
        self.modal = ActiveModal::OpenPath {
            path_text,
            error: None,
        };
    }

    /// Requests opening a PNG file, prompting first if unsaved changes exist.
    pub(crate) fn request_open_path(&mut self) {
        self.request_guarded_action(PendingAction::OpenPath);
    }

    /// Requests opening a drag-and-dropped PNG buffer, prompting if unsaved changes exist.
    pub(crate) fn request_open_dropped_png(&mut self, name: String, bytes: Vec<u8>) {
        if self.canvas.is_dirty() {
            self.request_guarded_action(PendingAction::OpenDropped);
            self.pending_dropped_file = Some((name, bytes));
        } else {
            let _ = self.open_png_bytes(&name, &bytes);
        }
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

    /// Requests restarting the desktop app after an update, prompting if the canvas is dirty.
    #[cfg_attr(
        all(target_arch = "wasm32", not(test)),
        expect(dead_code, reason = "binary restart is desktop-only")
    )]
    pub(crate) fn request_update_restart(&mut self, exe_path: PathBuf) {
        self.pending_update_exe = Some(exe_path);
        self.request_guarded_action(PendingAction::RestartForUpdate);
    }

    /// Requests reloading the browser page after a web update, prompting if the canvas is dirty.
    pub(crate) fn request_update_reload(&mut self) {
        self.request_guarded_action(PendingAction::ReloadForUpdate);
    }

    pub(super) fn request_guarded_action(&mut self, action: PendingAction) {
        self.cancel_drag_previews();
        self.pending_after_save = None;
        self.pending_dropped_file = None;
        if !matches!(action, PendingAction::RestartForUpdate) {
            self.pending_update_exe = None;
        }
        let has_uncommitted_draft = matches!(
            action,
            PendingAction::RestartForUpdate | PendingAction::ReloadForUpdate
        ) && (self
            .text_entry
            .as_ref()
            .is_some_and(|entry| !entry.text.trim().is_empty())
            || self
                .selection
                .as_ref()
                .is_some_and(|sel| sel.floating.is_some()));
        if self.canvas.is_dirty() || has_uncommitted_draft {
            self.modal = ActiveModal::ConfirmUnsaved { action };
        } else {
            self.execute_pending_action(action);
        }
    }

    fn execute_pending_action(&mut self, action: PendingAction) {
        self.cancel_stroke();
        match action {
            PendingAction::NewCanvas => self.open_new_modal(),
            PendingAction::OpenPath => {
                #[cfg(not(target_arch = "wasm32"))]
                self.open_load_modal();
                #[cfg(target_arch = "wasm32")]
                self.queue_web_open();
            }
            PendingAction::OpenDropped => {
                if let Some((name, bytes)) = self.pending_dropped_file.take() {
                    let _ = self.open_png_bytes(&name, &bytes);
                }
            }
            PendingAction::Quit => self.exit_action = ExitAction::Quit,
            PendingAction::RestartForUpdate => {
                if let Some(exe_path) = self.pending_update_exe.take() {
                    self.exit_action = ExitAction::Restart(exe_path);
                }
            }
            PendingAction::ReloadForUpdate => {
                self.should_reload_web = true;
            }
        }
    }

    /// Saves the document from the unsaved-changes confirmation modal and continues the
    /// pending action, routing untitled canvases through Save As first.
    #[cfg_attr(
        all(target_arch = "wasm32", not(test)),
        expect(
            dead_code,
            reason = "desktop save path flow uses confirm_unsaved_save_web on wasm32"
        )
    )]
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

    /// Saves the document from `ConfirmUnsaved` via browser file flows (`wasm32`) and keeps
    /// any deferred action pending until `finish_external_save` completes.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "browser unsaved-save confirmation is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn confirm_unsaved_save_web(
        &mut self,
        has_fs_access: bool,
        has_retained_handle: bool,
    ) {
        let ActiveModal::ConfirmUnsaved { action } = self.modal else {
            return;
        };
        if !has_fs_access && self.active_path.is_none() {
            self.open_save_as_with_pending(Some(action));
            return;
        }
        self.pending_after_save = Some(action);
        self.modal = ActiveModal::None;
        self.queue_web_save(has_fs_access, has_retained_handle);
        if self.pending_web_intent.is_none() {
            self.pending_after_save = None;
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
            self.pending_update_exe = None;
            self.close_modal();
        }
    }

    /// Replaces the active document, bumping generation and clearing all transient interactions.
    pub(crate) fn replace_document(&mut self, canvas: Canvas, path: Option<PathBuf>) {
        let w = canvas.width();
        let h = canvas.height();
        let status_message = path.as_ref().map_or_else(
            || format!("Created {w}x{h} canvas"),
            |p| format!("Opened {} ({w}x{h})", p.display()),
        );
        self.cancel_drag_previews();
        self.selection = None;
        self.text_entry = None;
        self.history_flash = None;
        self.pending_after_save = None;
        self.pending_dropped_file = None;
        self.canvas = canvas;
        self.document_generation = self.document_generation.wrapping_add(1);
        self.startup_canvas_pending_limit_check = false;
        self.history.clear();
        self.active_path = path;
        self.texture_dirty = true;
        self.modal = ActiveModal::None;
        self.pending_web_intent = Some(WebFileIntent::ClearRetainedHandle);
        self.status_message = status_message;
    }

    /// Decodes raw PNG bytes into the canvas, resetting history and marking a clean state.
    pub(crate) fn open_png_bytes(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let display_name = normalize_web_filename(name);
        let started = OpTimer::start();
        let result = Canvas::from_png_bytes(bytes);
        telemetry::record(Event::Open, result.is_ok(), started.elapsed());
        match result {
            Ok(loaded) => {
                self.replace_document(loaded, Some(PathBuf::from(&display_name)));
                Ok(())
            }
            Err(err) => {
                let msg = err.to_string();
                self.pending_dropped_file = None;
                self.status_message.clone_from(&msg);
                Err(msg)
            }
        }
    }

    /// Creates a new canvas of `(width, height)` filled with `fill` and replaces the document.
    pub(crate) fn new_canvas(
        &mut self,
        width: u32,
        height: u32,
        fill: Color,
    ) -> Result<(), CanvasError> {
        let canvas = Canvas::new(width, height, fill)?;
        self.replace_document(canvas, None);
        Ok(())
    }

    /// Loads a PNG from `path`, records `Event::Open` telemetry, and replaces the document on success.
    pub(crate) fn open_png_path(&mut self, path: impl AsRef<Path>) -> Result<(), IoError> {
        let path = path.as_ref();
        let started = OpTimer::start();
        let result = Canvas::load_png(path);
        telemetry::record(Event::Open, result.is_ok(), started.elapsed());
        let loaded = result?;
        self.replace_document(loaded, Some(path.to_path_buf()));
        Ok(())
    }

    /// Loads a PNG from `path` and places it onto the canvas as a floating (or committed) layer.
    pub(crate) fn place_png_path(
        &mut self,
        path: impl AsRef<Path>,
        at: Option<Point>,
        commit: bool,
    ) -> Result<(), PlaceImageError> {
        let path = path.as_ref();
        let loaded = Canvas::load_png(path).map_err(PlaceImageError::Io)?;
        let w = loaded.width();
        let h = loaded.height();
        self.place_imported_canvas(&loaded, at)
            .map_err(PlaceImageError::Placement)?;
        if commit {
            self.commit_floating_selection();
            self.status_message = format!("Placed and committed {} ({w}x{h})", path.display());
        }
        Ok(())
    }

    /// Commits pending overlays, writes the canvas as a PNG to `path`, and records `Event::Save`.
    pub(crate) fn save_png_to_path(&mut self, path: impl AsRef<Path>) -> Result<(), IoError> {
        let path = path.as_ref();
        self.confirm_text_entry();
        self.commit_floating_selection();
        let started = OpTimer::start();
        let result = self.canvas.save_png(path);
        telemetry::record(Event::Save, result.is_ok(), started.elapsed());
        result?;
        self.canvas.mark_clean();
        self.active_path = Some(path.to_path_buf());
        self.status_message = format!("Saved {}", path.display());
        Ok(())
    }

    /// Validates and confirms loading a PNG from the path in the Open modal.
    pub(crate) fn confirm_open_path(&mut self) {
        let trimmed = {
            let ActiveModal::OpenPath { path_text, error } = &mut self.modal else {
                return;
            };

            let trimmed = path_text.trim().to_owned();
            if trimmed.is_empty() {
                *error = Some("Enter a file path".to_owned());
                return;
            }
            trimmed
        };

        if let Err(err) = self.open_png_path(&trimmed) {
            let msg = err.to_string();
            if let ActiveModal::OpenPath { error, .. } = &mut self.modal {
                *error = Some(msg.clone());
            }
            self.status_message = msg;
        }
    }

    /// Requests importing and placing a PNG onto the existing canvas without replacing the
    /// active document or triggering an unsaved-changes prompt.
    pub(crate) fn request_place_image(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        self.open_place_modal();
        #[cfg(target_arch = "wasm32")]
        self.queue_web_place();
    }

    /// Opens the Import / Place Image file path modal.
    #[cfg_attr(
        all(target_arch = "wasm32", not(test)),
        expect(dead_code, reason = "local path place prompt is desktop-only")
    )]
    pub(crate) fn open_place_modal(&mut self) {
        self.cancel_drag_previews();
        self.modal = ActiveModal::PlaceImagePath {
            path_text: String::new(),
            error: None,
        };
    }

    /// Validates, decodes, and places a PNG from the path in the Import / Place Image modal.
    pub(crate) fn confirm_place_image_path(&mut self) {
        let trimmed = {
            let ActiveModal::PlaceImagePath { path_text, error } = &mut self.modal else {
                return;
            };
            let trimmed = path_text.trim().to_owned();
            if trimmed.is_empty() {
                *error = Some("Enter a file path".to_owned());
                return;
            }
            trimmed
        };

        match self.place_png_path(&trimmed, None, false) {
            Ok(()) => {
                self.modal = ActiveModal::None;
            }
            Err(err) => {
                let msg = err.to_string();
                if let ActiveModal::PlaceImagePath { error, .. } = &mut self.modal {
                    *error = Some(msg.clone());
                }
                self.status_message = msg;
            }
        }
    }

    /// Decodes raw PNG bytes and places the image onto the active canvas as an alpha-composited
    /// floating selection.
    ///
    /// # Errors
    /// Returns a human-readable error if PNG decoding or canvas placement/budget validation fails.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "browser PNG placement helper is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn place_png_bytes(&mut self, bytes: &[u8]) -> Result<(), String> {
        let loaded = Canvas::from_png_bytes(bytes).map_err(|err| {
            let msg = err.to_string();
            self.status_message.clone_from(&msg);
            msg
        })?;
        self.place_imported_canvas(&loaded, None)
    }

    /// Applies an asynchronous browser placement payload only if `doc_gen` and `seq` still match
    /// the active document generation and latest placement request.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "generation-checked browser PNG placement is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn place_png_bytes_for_generation(&mut self, doc_gen: u64, seq: u64, bytes: &[u8]) {
        if doc_gen == self.document_generation && seq == self.active_place_seq {
            let _ = self.place_png_bytes(bytes);
        }
    }

    /// Surfaces a browser placement picker error only if `doc_gen` and `seq` still match the
    /// active document generation and latest placement request, without disturbing any unrelated
    /// guarded-save continuation.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "generation-checked browser placement error is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn fail_external_place_op(&mut self, doc_gen: u64, seq: u64, msg: String) {
        if doc_gen == self.document_generation && seq == self.active_place_seq {
            self.status_message = msg;
        }
    }

    /// Handles cancellation of a browser placement picker without clearing unrelated guarded-save
    /// continuation state.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "generation-checked browser placement cancel is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn cancel_external_place_op(&mut self, doc_gen: u64, seq: u64) {
        if doc_gen == self.document_generation && seq == self.active_place_seq {
            "Cancelled".clone_into(&mut self.status_message);
        }
    }

    /// Commits any open text entry, then saves to `active_path` if set, otherwise opens the
    /// Save As modal.
    pub(crate) fn save(&mut self) {
        let Some(path) = self.active_path.clone() else {
            self.open_save_as_modal();
            return;
        };

        if let Err(err) = self.save_png_to_path(&path) {
            self.status_message = err.to_string();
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
    #[cfg_attr(
        all(target_arch = "wasm32", not(test)),
        expect(dead_code, reason = "local path save-as prompt is desktop-only")
    )]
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

        match self.save_png_to_path(&trimmed) {
            Ok(()) => {
                self.modal = ActiveModal::None;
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

    /// Commits text/selection overlays and encodes the canvas as PNG bytes for browser save.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "browser PNG encoding helper is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn encode_png_for_save(&mut self) -> Result<Vec<u8>, String> {
        self.confirm_text_entry();
        self.commit_floating_selection();
        let started = OpTimer::start();
        match self.canvas.to_png_bytes() {
            Ok(bytes) => Ok(bytes),
            Err(err) => {
                telemetry::record(Event::Save, false, started.elapsed());
                let msg = err.to_string();
                self.status_message.clone_from(&msg);
                Err(msg)
            }
        }
    }

    /// Queues a browser file picker open request.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "browser open queuing is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn queue_web_open(&mut self) {
        self.cancel_stroke();
        self.pending_after_save = None;
        self.pending_dropped_file = None;
        self.pending_web_intent = Some(WebFileIntent::OpenPicker);
    }

    /// Queues a browser file picker request for placing a PNG onto the active canvas.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "browser place queuing is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn queue_web_place(&mut self) {
        self.cancel_drag_previews();
        self.active_place_seq = self.active_place_seq.wrapping_add(1);
        self.pending_web_intent = Some(WebFileIntent::PlacePicker {
            doc_gen: self.document_generation,
            seq: self.active_place_seq,
        });
    }

    /// Queues a browser Save request using File System Access when supported or Blob download.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "browser save queuing is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn queue_web_save(&mut self, has_fs_access: bool, has_retained_handle: bool) {
        if has_fs_access {
            if let Ok(bytes) = self.encode_png_for_save() {
                self.active_save_seq = self.active_save_seq.wrapping_add(1);
                let seq = self.active_save_seq;
                let doc_gen = self.document_generation;
                let snapshot_hash = canvas_snapshot_hash(&self.canvas);
                if has_retained_handle {
                    self.pending_web_intent = Some(WebFileIntent::SaveInPlace {
                        seq,
                        doc_gen,
                        snapshot_hash,
                        bytes,
                    });
                } else {
                    let suggested_name = self.suggested_web_filename();
                    self.pending_web_intent = Some(WebFileIntent::SaveAsPicker {
                        seq,
                        doc_gen,
                        snapshot_hash,
                        suggested_name,
                        bytes,
                    });
                }
            }
            return;
        }

        if let Some(active) = self.active_path.as_ref() {
            let raw = active.display().to_string();
            let filename = normalize_web_filename(&raw);
            if let Ok(bytes) = self.encode_png_for_save() {
                self.active_save_seq = self.active_save_seq.wrapping_add(1);
                let seq = self.active_save_seq;
                let doc_gen = self.document_generation;
                let snapshot_hash = canvas_snapshot_hash(&self.canvas);
                self.pending_web_intent = Some(WebFileIntent::Download {
                    seq,
                    doc_gen,
                    snapshot_hash,
                    filename,
                    bytes,
                });
            }
        } else {
            let pending = self.pending_after_save;
            self.open_save_as_with_pending(pending);
        }
    }

    /// Queues a browser Save As request (`showSaveFilePicker` or filename download prompt).
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "browser save-as queuing is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn queue_web_save_as(&mut self, has_fs_access: bool) {
        if has_fs_access {
            if let Ok(bytes) = self.encode_png_for_save() {
                self.active_save_seq = self.active_save_seq.wrapping_add(1);
                let seq = self.active_save_seq;
                let doc_gen = self.document_generation;
                let snapshot_hash = canvas_snapshot_hash(&self.canvas);
                let suggested_name = self.suggested_web_filename();
                self.pending_web_intent = Some(WebFileIntent::SaveAsPicker {
                    seq,
                    doc_gen,
                    snapshot_hash,
                    suggested_name,
                    bytes,
                });
            }
        } else {
            self.pending_dropped_file = None;
            self.open_save_as_modal();
        }
    }

    /// Validates the filename entered in `SaveAsPath` on `wasm32` and queues a download.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "download filename prompt confirmation is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn confirm_web_download_filename(&mut self) {
        let trimmed = {
            let ActiveModal::SaveAsPath { path_text, error } = &mut self.modal else {
                return;
            };
            let trimmed = path_text.trim().to_owned();
            if trimmed.is_empty() {
                *error = Some("Enter a filename".to_owned());
                return;
            }
            trimmed
        };

        let filename = normalize_web_filename(&trimmed);
        if let Ok(bytes) = self.encode_png_for_save() {
            self.active_save_seq = self.active_save_seq.wrapping_add(1);
            let seq = self.active_save_seq;
            let doc_gen = self.document_generation;
            let snapshot_hash = canvas_snapshot_hash(&self.canvas);
            self.modal = ActiveModal::None;
            self.pending_web_intent = Some(WebFileIntent::Download {
                seq,
                doc_gen,
                snapshot_hash,
                filename,
                bytes,
            });
        }
    }

    /// Applies completion of an async browser save only when `seq`, `doc_gen`, and
    /// `snapshot_hash` still match the latest save and active canvas, so older saves never clear
    /// a newer save's continuation or mark later edits clean.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "generation-checked external save completion is used by wasm32 WebIoBridge and unit tests"
        )
    )]
    pub(crate) fn finish_external_save_checked(
        &mut self,
        seq: u64,
        doc_gen: u64,
        snapshot_hash: u64,
        display_name: &str,
        result: Result<(), String>,
    ) {
        if seq != self.active_save_seq || doc_gen != self.document_generation {
            return;
        }
        if result.is_ok() && canvas_snapshot_hash(&self.canvas) != snapshot_hash {
            telemetry::record(Event::Save, true, std::time::Duration::ZERO);
            let clean_name = normalize_web_filename(display_name);
            self.pending_after_save = None;
            self.pending_dropped_file = None;
            self.status_message =
                format!("Exported earlier snapshot as {clean_name} (newer edits unsaved)");
            return;
        }
        self.finish_external_save(display_name, result);
    }

    /// Cancels an async browser save only if `seq` still matches the latest save request.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "sequence-checked save cancellation is used by wasm32 WebIoBridge and unit tests"
        )
    )]
    pub(crate) fn cancel_external_save_op(&mut self, seq: u64) {
        if seq == self.active_save_seq {
            self.cancel_external_file_op();
        }
    }

    /// Applies completion of an async browser save, marking the canvas clean and continuing any
    /// deferred action on success.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "external save completion is used by wasm32 WebIoBridge and unit tests"
        )
    )]
    pub(crate) fn finish_external_save(&mut self, display_name: &str, result: Result<(), String>) {
        telemetry::record(Event::Save, result.is_ok(), std::time::Duration::ZERO);
        match result {
            Ok(()) => {
                let clean_name = normalize_web_filename(display_name);
                self.canvas.mark_clean();
                self.active_path = Some(PathBuf::from(&clean_name));
                self.status_message = format!("Saved {clean_name}");
                if let Some(action) = self.pending_after_save.take() {
                    self.modal = ActiveModal::None;
                    self.execute_pending_action(action);
                } else if !self.modal.is_non_document() {
                    // Unrelated background saves leave auxiliary overlays open.
                    self.modal = ActiveModal::None;
                }
            }
            Err(msg) => {
                self.pending_after_save = None;
                self.pending_dropped_file = None;
                if let ActiveModal::SaveAsPath { error, .. } = &mut self.modal {
                    *error = Some(msg.clone());
                }
                self.status_message = msg;
            }
        }
    }

    /// Clears deferred save/drop continuation state when a browser file picker is cancelled.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "browser picker cancellation cleanup is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn cancel_external_file_op(&mut self) {
        self.pending_after_save = None;
        self.pending_dropped_file = None;
        "Cancelled".clone_into(&mut self.status_message);
    }

    /// Takes the next queued [`WebFileIntent`], if any.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "web intent consumer is used on wasm32 and unit tests"
        )
    )]
    pub(crate) const fn take_web_intent(&mut self) -> Option<WebFileIntent> {
        self.pending_web_intent.take()
    }

    fn suggested_web_filename(&self) -> String {
        self.active_path.as_ref().map_or_else(
            || "untitled.png".to_owned(),
            |p| normalize_web_filename(&p.display().to_string()),
        )
    }
}
