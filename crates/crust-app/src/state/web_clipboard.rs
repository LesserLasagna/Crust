//! Browser clipboard intent queue and completion handlers for [`PaintAppState`].

use crust_core::SelectionBuffer;

use super::{ClipboardSync, PaintAppState};
use crate::clipboard::{
    MAX_CLIPBOARD_PNG_BYTES, decode_bounded_clipboard_png, encode_clipboard_png,
};

/// Asynchronous browser clipboard operation queued by [`PaintAppState`] for `wasm32`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    all(not(target_arch = "wasm32"), not(test)),
    expect(
        dead_code,
        reason = "web clipboard intents are consumed by wasm32 WebClipboardBridge and unit tests"
    )
)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) enum WebClipboardIntent {
    /// Write an encoded `image/png` payload via `navigator.clipboard.write()`.
    WritePng {
        /// Monotonic copy sequence assigned when this write was queued.
        seq: u64,
        /// Encoded RGBA8 PNG bytes (`<= MAX_CLIPBOARD_PNG_BYTES`).
        bytes: Vec<u8>,
    },
    /// Attempt to read an image via `navigator.clipboard.read()`.
    ReadImage {
        /// Monotonic paste sequence assigned when this read was queued.
        seq: u64,
        /// Active document generation when this read was requested.
        doc_gen: u64,
    },
}

impl PaintAppState {
    /// Pops the oldest queued [`WebClipboardIntent`], if any.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "web clipboard intent consumer is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn take_web_clipboard_intent(&mut self) -> Option<WebClipboardIntent> {
        self.pending_web_clipboard_intents.pop_front()
    }

    /// Stores `copied` in the in-app clipboard immediately, encodes it to PNG, and queues
    /// [`WebClipboardIntent::WritePng`] when the encoded payload fits within
    /// [`MAX_CLIPBOARD_PNG_BYTES`].
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "web clipboard copy queuing is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn copy_to_web_clipboard(&mut self, copied: &SelectionBuffer, status: &str) -> bool {
        self.copy_to_web_clipboard_with_limit(copied, status, MAX_CLIPBOARD_PNG_BYTES)
    }

    pub(super) fn copy_to_web_clipboard_with_limit(
        &mut self,
        copied: &SelectionBuffer,
        status: &str,
        max_png_bytes: usize,
    ) -> bool {
        self.clipboard = Some(copied.clone());
        self.clipboard_copy_seq = self.clipboard_copy_seq.wrapping_add(1);
        let seq = self.clipboard_copy_seq;
        match encode_clipboard_png(copied) {
            Ok(png) if png.len() > max_png_bytes => {
                self.clipboard_sync = ClipboardSync::LocalOnly;
                self.status_message =
                    format!("{status} (in-app only: exceeds clipboard PNG limit)");
                false
            }
            Ok(png) => {
                self.pending_web_clipboard_intents
                    .push_back(WebClipboardIntent::WritePng { seq, bytes: png });
                self.clipboard_sync = ClipboardSync::Synced;
                status.clone_into(&mut self.status_message);
                true
            }
            Err(err) => {
                self.clipboard_sync = ClipboardSync::LocalOnly;
                tracing::warn!(error = %err, "web clipboard PNG encode failed");
                self.status_message = format!("{status} (in-app only)");
                false
            }
        }
    }

    /// Handles app-initiated `Paste` (`Ctrl+V` / `Edit -> Paste`) on `wasm32`, preferring the
    /// locally retained clipboard buffer when the previous copy/cut failed to sync to the browser
    /// clipboard (`ClipboardSync::LocalOnly`).
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "web clipboard paste initiation is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn paste_web_selection(&mut self) {
        if self.clipboard_sync == ClipboardSync::LocalOnly
            && let Some(local) = self.clipboard.clone()
        {
            let _ = self.place_pasted_patch(local, None);
        } else {
            self.queue_web_clipboard_read();
        }
    }

    /// Queues an asynchronous browser clipboard image read tagged with the current paste sequence
    /// and document generation.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "web clipboard read queuing is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn queue_web_clipboard_read(&mut self) {
        self.clipboard_paste_seq = self.clipboard_paste_seq.wrapping_add(1);
        let seq = self.clipboard_paste_seq;
        let doc_gen = self.document_generation;
        self.pending_web_clipboard_intents
            .push_back(WebClipboardIntent::ReadImage { seq, doc_gen });
    }

    const fn accept_paste_completion(&mut self, seq: Option<u64>, doc_gen: u64) -> bool {
        if doc_gen != self.document_generation {
            return false;
        }
        if let Some(req_seq) = seq {
            if req_seq != self.clipboard_paste_seq {
                return false;
            }
        } else {
            // A direct browser paste event supersedes any earlier queued ReadImage intent.
            self.clipboard_paste_seq = self.clipboard_paste_seq.wrapping_add(1);
        }
        true
    }

    /// Decodes bounded PNG bytes received from the browser clipboard and places them as a
    /// floating selection at `(0, 0)`. Stale completions (wrong `doc_gen` or superseded `seq`)
    /// are ignored without mutating state.
    ///
    /// # Errors
    /// Returns a human-readable error if the payload fails bounded PNG decoding or exceeds
    /// canvas/renderer limits, leaving the canvas unchanged on decode failure.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "web clipboard paste completion is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn finish_web_clipboard_paste_bytes(
        &mut self,
        seq: Option<u64>,
        doc_gen: u64,
        bytes: &[u8],
    ) -> Result<(), String> {
        if !self.accept_paste_completion(seq, doc_gen) {
            return Ok(());
        }
        let patch = match decode_bounded_clipboard_png(bytes) {
            Ok(patch) => patch,
            Err(msg) => {
                let status = format!("Paste failed: {msg}");
                self.status_message.clone_from(&status);
                return Err(status);
            }
        };
        self.clipboard = Some(patch.clone());
        self.clipboard_sync = ClipboardSync::Synced;
        self.place_pasted_patch(patch, None)
    }

    /// Reports a rejected browser clipboard image payload (oversized, unsupported, or corrupt)
    /// without falling back to the local clipboard and without committing any active floating
    /// selection.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "web clipboard rejection handler is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn finish_web_clipboard_paste_rejected(
        &mut self,
        seq: Option<u64>,
        doc_gen: u64,
        msg: &str,
    ) {
        if !self.accept_paste_completion(seq, doc_gen) {
            return;
        }
        self.status_message = format!("Paste failed: {msg}");
    }

    /// Handles an empty browser clipboard read by falling back to the in-app clipboard if present.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "web clipboard empty handler is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn finish_web_clipboard_paste_empty(&mut self, seq: Option<u64>, doc_gen: u64) {
        if !self.accept_paste_completion(seq, doc_gen) {
            return;
        }
        if let Some(local) = self.clipboard.clone() {
            let _ = self.place_pasted_patch(local, None);
        } else {
            "Clipboard has no image".clone_into(&mut self.status_message);
        }
    }

    /// Handles a denied or unavailable browser clipboard read by falling back to the in-app
    /// clipboard if present, or reporting a non-failing unavailable status.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "web clipboard error handler is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn finish_web_clipboard_paste_error(
        &mut self,
        seq: Option<u64>,
        doc_gen: u64,
        msg: &str,
    ) {
        if !self.accept_paste_completion(seq, doc_gen) {
            return;
        }
        tracing::warn!(error = %msg, "web clipboard read failed");
        if let Some(local) = self.clipboard.clone() {
            let _ = self.place_pasted_patch(local, None);
        } else {
            "Clipboard unavailable".clone_into(&mut self.status_message);
        }
    }

    /// Marks the in-app and browser clipboards synchronized after the latest async write succeeds.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "web clipboard copy completion is used on wasm32 and unit tests"
        )
    )]
    pub(crate) const fn finish_web_clipboard_copy_ok(&mut self, seq: u64) {
        if seq == self.clipboard_copy_seq {
            self.clipboard_sync = ClipboardSync::Synced;
        }
    }

    /// Preserves the in-app clipboard buffer when the latest async browser clipboard write fails
    /// or is denied, updating the status bar with a clear non-failing `(in-app only)` message.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "web clipboard copy error handler is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn finish_web_clipboard_copy_error(&mut self, seq: u64, msg: &str) {
        if seq != self.clipboard_copy_seq {
            return;
        }
        tracing::warn!(error = %msg, "web clipboard write failed");
        self.clipboard_sync = ClipboardSync::LocalOnly;
        let lower = msg.to_ascii_lowercase();
        let status = if lower.contains("denied")
            || lower.contains("notallowed")
            || lower.contains("permission")
        {
            "Clipboard write denied (in-app only)"
        } else {
            "Clipboard write unavailable (in-app only)"
        };
        status.clone_into(&mut self.status_message);
    }
}
