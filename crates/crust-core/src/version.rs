//! Single source of truth for Crust release version strings across crates.

/// Normalizes an optional raw release tag into a bare version string.
///
/// Surrounding whitespace and at most one leading `v` or `V` prefix are
/// stripped. When `raw` is `None`, blank, or contains only a prefix marker,
/// `fallback` is returned.
#[must_use]
pub fn normalize_release_version<'a>(raw: Option<&'a str>, fallback: &'a str) -> &'a str {
    raw.map(str::trim)
        .map(|tag| {
            tag.strip_prefix('v')
                .or_else(|| tag.strip_prefix('V'))
                .unwrap_or(tag)
        })
        .filter(|tag| !tag.is_empty())
        .unwrap_or(fallback)
}

/// Returns the running release version string without a leading `v` prefix.
///
/// Prefers compile-time `CRUST_RELEASE_TAG` when set to a non-empty value and
/// falls back to `CARGO_PKG_VERSION`.
#[must_use]
pub fn release_version() -> &'static str {
    normalize_release_version(option_env!("CRUST_RELEASE_TAG"), env!("CARGO_PKG_VERSION"))
}

/// Returns the Sentry release identifier (`crust@<version>`) for the running build.
#[must_use]
pub fn sentry_release() -> String {
    format!("crust@{}", release_version())
}

/// Formats a window or browser page title using an already-resolved version string.
///
/// Empty document names fall back to `"Untitled"`, while non-empty basenames
/// (including whitespace-only filenames on Unix) are preserved verbatim.
/// `version` is interpolated unchanged so values already normalized by
/// [`normalize_release_version`] (such as `"v1.2.3"` from `CRUST_RELEASE_TAG=vv1.2.3`)
/// are not stripped a second time; blank values fall back to [`release_version`].
#[must_use]
pub fn format_window_title_with_version(
    document_name: &str,
    is_dirty: bool,
    version: &str,
) -> String {
    let doc = if document_name.is_empty() {
        "Untitled"
    } else {
        document_name
    };
    let dirty = if is_dirty { "*" } else { "" };
    let resolved = if version.trim().is_empty() {
        release_version()
    } else {
        version
    };
    format!("{doc}{dirty} - Crust v{resolved}")
}

/// Formats the canonical window or browser page title for the running build
/// (`"<document>[*] - Crust v<release_version>"`).
#[must_use]
pub fn format_window_title(document_name: &str, is_dirty: bool) -> String {
    format_window_title_with_version(document_name, is_dirty, release_version())
}

#[cfg(test)]
mod tests {
    use super::{
        format_window_title, format_window_title_with_version, normalize_release_version,
        release_version, sentry_release,
    };

    #[test]
    fn normalize_release_version_strips_single_prefix_and_falls_back() {
        let fallback = "0.1.0";
        assert_eq!(normalize_release_version(None, fallback), "0.1.0");
        assert_eq!(normalize_release_version(Some(""), fallback), "0.1.0");
        assert_eq!(normalize_release_version(Some("  "), fallback), "0.1.0");
        assert_eq!(normalize_release_version(Some("v"), fallback), "0.1.0");
        assert_eq!(normalize_release_version(Some("V"), fallback), "0.1.0");
        assert_eq!(normalize_release_version(Some("v1.2.3"), fallback), "1.2.3");
        assert_eq!(normalize_release_version(Some("V1.2.3"), fallback), "1.2.3");
        assert_eq!(normalize_release_version(Some("1.2.3"), fallback), "1.2.3");
        assert_eq!(
            normalize_release_version(Some("vv1.2.3"), fallback),
            "v1.2.3"
        );
        assert_eq!(
            normalize_release_version(Some(" v0.1.0-main.42.g0123456 "), fallback),
            "0.1.0-main.42.g0123456"
        );
    }

    #[test]
    fn sentry_release_derives_from_release_version() {
        let version = release_version();
        assert!(!version.is_empty());
        assert_eq!(sentry_release(), format!("crust@{version}"));
    }

    #[test]
    fn format_window_title_includes_version_dirty_marker_and_preserves_resolved_values() {
        let version = release_version();
        assert_eq!(
            format_window_title("Untitled", false),
            format!("Untitled - Crust v{version}")
        );
        assert_eq!(
            format_window_title("Untitled", true),
            format!("Untitled* - Crust v{version}")
        );
        assert_eq!(
            format_window_title("sprite.png", false),
            format!("sprite.png - Crust v{version}")
        );
        assert_eq!(
            format_window_title("", false),
            format!("Untitled - Crust v{version}")
        );
        assert_eq!(
            format_window_title("   ", true),
            format!("   * - Crust v{version}")
        );
        assert_eq!(
            format_window_title_with_version("sprite.png", true, "0.1.0-main.42.g0123456"),
            "sprite.png* - Crust v0.1.0-main.42.g0123456"
        );
        // Preserves a resolved value that still starts with `v` (e.g. from CRUST_RELEASE_TAG=vv1.2.3).
        let single_stripped = normalize_release_version(Some("vv1.2.3"), version);
        assert_eq!(single_stripped, "v1.2.3");
        assert_eq!(
            format_window_title_with_version("Untitled", false, single_stripped),
            "Untitled - Crust vv1.2.3"
        );
        assert_eq!(
            format_window_title_with_version("Untitled", false, "   "),
            format!("Untitled - Crust v{version}")
        );
    }
}
