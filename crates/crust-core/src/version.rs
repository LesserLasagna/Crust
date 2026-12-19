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

/// Returns the canonical `v`-prefixed release tag for the running build.
#[must_use]
pub fn release_tag() -> String {
    format!("v{}", release_version())
}

/// Returns the Sentry release identifier (`crust@<version>`) for the running build.
#[must_use]
pub fn sentry_release() -> String {
    format!("crust@{}", release_version())
}

#[cfg(test)]
mod tests {
    use super::{normalize_release_version, release_tag, release_version, sentry_release};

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
    fn release_tag_and_sentry_release_derive_from_release_version() {
        let version = release_version();
        assert!(!version.is_empty());
        assert_eq!(release_tag(), format!("v{version}"));
        assert_eq!(sentry_release(), format!("crust@{version}"));
    }
}
