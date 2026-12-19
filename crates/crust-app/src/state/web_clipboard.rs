//! Browser clipboard intent queue and completion handlers for [`PaintAppState`].

use crust_core::SelectionBuffer;

use super::{ClipboardSync, PaintAppState};
use crate::clipboard::{decode_bounded_clipboard_png, encode_clipboard_png};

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
    WritePng(Vec<u8>),
    /// Attempt to read an image via `navigator.clipboard.read()`.
    ReadImage,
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
    /// [`WebClipboardIntent::WritePng`] for the `wasm32` browser bridge.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "web clipboard copy queuing is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn copy_to_web_clipboard(&mut self, copied: &SelectionBuffer, status: &str) -> bool {
        self.clipboard = Some(copied.clone());
        match encode_clipboard_png(copied) {
            Ok(png) => {
                self.pending_web_clipboard_intents
                    .push_back(WebClipboardIntent::WritePng(png));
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

    /// Queues an asynchronous browser clipboard image read for `wasm32`.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "web clipboard read queuing is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn queue_web_clipboard_read(&mut self) {
        self.pending_web_clipboard_intents
            .push_back(WebClipboardIntent::ReadImage);
    }

    /// Decodes bounded PNG bytes received from the browser clipboard and places them as a
    /// floating selection at `(0, 0)`.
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
    pub(crate) fn finish_web_clipboard_paste_bytes(&mut self, bytes: &[u8]) -> Result<(), String> {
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

    /// Handles an empty browser clipboard read by falling back to the in-app clipboard if present.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "web clipboard empty handler is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn finish_web_clipboard_paste_empty(&mut self) {
        if let Some(local) = self.clipboard.clone() {
            let _ = self.place_pasted_patch(local, None);
        } else {
            "Clipboard has no image".clone_into(&mut self.status_message);
        }
    }

    /// Handles a denied or failed browser clipboard read by falling back to the in-app clipboard
    /// if present, or reporting a non-failing unavailable status.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "web clipboard error handler is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn finish_web_clipboard_paste_error(&mut self, msg: &str) {
        tracing::warn!(error = %msg, "web clipboard read failed");
        if let Some(local) = self.clipboard.clone() {
            let _ = self.place_pasted_patch(local, None);
        } else {
            "Clipboard unavailable".clone_into(&mut self.status_message);
        }
    }

    /// Marks the in-app and browser clipboards synchronized after a successful async write.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "web clipboard copy completion is used on wasm32 and unit tests"
        )
    )]
    pub(crate) const fn finish_web_clipboard_copy_ok(&mut self) {
        self.clipboard_sync = ClipboardSync::Synced;
    }

    /// Preserves the in-app clipboard buffer when an async browser clipboard write fails or is
    /// denied, updating the status bar with a clear non-failing `(in-app only)` message.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "web clipboard copy error handler is used on wasm32 and unit tests"
        )
    )]
    pub(crate) fn finish_web_clipboard_copy_error(&mut self, msg: &str) {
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
