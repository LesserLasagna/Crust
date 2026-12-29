//! Non-blocking update notification popup state and `SemVer`-aware version suppression.

use super::PaintAppState;
use crate::preferences::sanitize_skipped_update_version;
use crate::updates::{SemVer, UpdateCheckState};

/// Payload shown by the non-blocking update-available popup.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct UpdateNotification {
    /// Currently running version string.
    pub(crate) current: String,
    /// Newly available version string.
    pub(crate) latest: String,
    /// Release tag name (for example `"v0.2.0"`).
    pub(crate) tag_name: String,
    /// Human-readable release name.
    pub(crate) release_name: String,
    /// Canonical release URL.
    pub(crate) release_url: String,
    /// Optional truncated release notes excerpt.
    pub(crate) notes_excerpt: Option<String>,
}

/// Returns `true` when `candidate` should be suppressed by `suppressed`.
///
/// When both strings parse as `SemVer`, returns `candidate <= suppressed` so
/// skipping `0.2.0` suppresses `0.2.0`, `v0.2.0`, and older releases (such as
/// `0.1.9` or `0.2.0-rc.1`) while a newer release (`0.2.1`) notifies again.
/// Non-`SemVer` values fall back to trimmed non-empty exact string equality.
#[must_use]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "wired by update popup UI in Milestone 2")
)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn versions_match_for_suppression(candidate: &str, suppressed: &str) -> bool {
    if let (Ok(cand), Ok(supp)) = (SemVer::parse(candidate), SemVer::parse(suppressed)) {
        return cand <= supp;
    }
    let cand = candidate.trim();
    let supp = suppressed.trim();
    !cand.is_empty() && cand == supp
}

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "wired by update popup UI in Milestone 2")
)]
impl PaintAppState {
    /// Returns `true` when `version` is suppressed by either the current
    /// session dismissal or the persisted skipped release version.
    #[must_use]
    pub(crate) fn is_update_version_suppressed(&self, version: &str) -> bool {
        let dismissed = self
            .dismissed_update_version
            .as_deref()
            .is_some_and(|suppressed| versions_match_for_suppression(version, suppressed));
        let skipped = self
            .preferences
            .skipped_update_version
            .as_deref()
            .is_some_and(|suppressed| versions_match_for_suppression(version, suppressed));
        dismissed || skipped
    }

    /// Populates `update_popup` from `self.update_check` when an unsuppressed
    /// `UpdateAvailable` outcome is present. Never mutates `modal`,
    /// `text_entry`, `selection`, `canvas`, or `history`.
    pub(crate) fn show_update_popup_from_check(&mut self) -> bool {
        let UpdateCheckState::UpdateAvailable {
            current,
            latest,
            tag_name,
            release_name,
            release_url,
            notes_excerpt,
        } = &self.update_check
        else {
            return false;
        };
        if self.is_update_version_suppressed(latest) {
            return false;
        }
        self.update_popup = Some(UpdateNotification {
            current: current.clone(),
            latest: latest.clone(),
            tag_name: tag_name.clone(),
            release_name: release_name.clone(),
            release_url: release_url.clone(),
            notes_excerpt: notes_excerpt.clone(),
        });
        true
    }

    /// Dismisses the active update popup for the current session only.
    pub(crate) fn dismiss_update_popup(&mut self) {
        if let Some(notification) = self.update_popup.take() {
            self.dismissed_update_version = Some(notification.latest);
        }
    }

    /// Persistently skips the version shown in the active update popup and
    /// clears the popup, preserving newer persisted telemetry revocation and
    /// `auto_update` changes from other instances.
    pub(crate) fn skip_update_popup_version(&mut self) {
        let Some(notification) = self.update_popup.take() else {
            return;
        };
        if let Some(version) = sanitize_skipped_update_version(&notification.latest) {
            self.persist_skipped_update_version(Some(version));
        } else {
            self.dismissed_update_version = Some(notification.latest);
        }
    }

    /// Clears any persisted skipped update version while preserving newer
    /// persisted telemetry revocation and `auto_update` changes.
    pub(crate) fn clear_skipped_update_version(&mut self) {
        self.persist_skipped_update_version(None);
    }

    fn persist_skipped_update_version(&mut self, version: Option<String>) {
        self.sync_update_prefs_from_persisted(true, false);
        self.preferences.skipped_update_version = version;
        if let Err(err) = self.persist_preferences(&self.preferences) {
            self.status_message = format!("Update preference applied (not persisted: {err})");
        }
    }
}
