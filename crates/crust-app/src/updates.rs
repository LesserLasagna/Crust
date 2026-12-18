//! Application metadata, `SemVer` release parsing, desktop link dispatch, and on-demand update checking.

#[cfg(any(not(target_arch = "wasm32"), test))]
use std::cmp::Ordering;
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
use std::process::{Command, Stdio};
#[cfg(not(target_arch = "wasm32"))]
use std::{sync::mpsc, thread, time::Duration};

use eframe::egui;
#[cfg(any(not(target_arch = "wasm32"), test))]
use serde_json::Value;

/// Canonical GitHub repository URL sourced from `Cargo.toml`.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const REPOSITORY_URL: &str = env!("CARGO_PKG_REPOSITORY");

/// Canonical GitHub Releases URL.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const RELEASES_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");

/// Canonical GitHub Wiki URL.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const WIKI_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/wiki");

const REPOSITORY_PATH_PREFIX: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/");
#[cfg(any(not(target_arch = "wasm32"), test))]
const RELEASES_PATH_PREFIX: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/");

/// GitHub Releases API endpoint queried strictly on explicit user request on desktop.
#[cfg(not(target_arch = "wasm32"))]
const LATEST_RELEASE_API_URL: &str =
    "https://api.github.com/repos/LesserLasagna/Crust/releases/latest";

#[cfg(not(target_arch = "wasm32"))]
const MAX_RELEASE_BODY_BYTES: u64 = 64 * 1024;
#[cfg(any(not(target_arch = "wasm32"), test))]
const MAX_NOTES_LINES: usize = 6;
#[cfg(any(not(target_arch = "wasm32"), test))]
const MAX_NOTES_CHARS: usize = 360;

/// Returns the running release `SemVer` string, preferring build-time `CRUST_RELEASE_TAG`
/// when packaged in CI and falling back to `CARGO_PKG_VERSION`.
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn running_version() -> &'static str {
    let raw = option_env!("CRUST_RELEASE_TAG")
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .unwrap_or(env!("CARGO_PKG_VERSION"));
    raw.strip_prefix('v')
        .or_else(|| raw.strip_prefix('V'))
        .unwrap_or(raw)
}

/// Static build metadata and documentation URLs shown in `Help -> About Crust`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct AppMetadata {
    /// Running version (`CRUST_RELEASE_TAG` without leading `v`, or `CARGO_PKG_VERSION`).
    pub(crate) version: &'static str,
    /// SPDX license identifier from `CARGO_PKG_LICENSE`.
    pub(crate) license: &'static str,
    /// Human-readable target summary (`web / wasm32` or `<os> / <arch>`).
    pub(crate) target: String,
    /// Repository homepage URL.
    pub(crate) repository_url: &'static str,
    /// GitHub Releases URL.
    pub(crate) releases_url: &'static str,
    /// GitHub Wiki URL.
    pub(crate) wiki_url: &'static str,
}

impl AppMetadata {
    /// Returns compile-time metadata for the running Crust build.
    #[must_use]
    pub(crate) fn current() -> Self {
        #[cfg(target_arch = "wasm32")]
        let target = "web / wasm32".to_owned();
        #[cfg(not(target_arch = "wasm32"))]
        let target = format!("{} / {}", std::env::consts::OS, std::env::consts::ARCH);

        Self {
            version: running_version(),
            license: env!("CARGO_PKG_LICENSE"),
            target,
            repository_url: REPOSITORY_URL,
            releases_url: RELEASES_URL,
            wiki_url: WIKI_URL,
        }
    }
}

/// Validates that `url` targets the canonical repository host without control characters.
fn is_allowed_external_url(url: &str) -> bool {
    let is_repo_target = url == REPOSITORY_URL || url.starts_with(REPOSITORY_PATH_PREFIX);
    is_repo_target && !url.chars().any(|ch| ch.is_control() || ch.is_whitespace())
}

/// Computes the desktop URL-opener executable and argv without shell interpolation.
#[cfg(not(target_arch = "wasm32"))]
fn desktop_browser_command(url: &str) -> (&'static str, Vec<&str>) {
    #[cfg(target_os = "macos")]
    {
        ("open", vec![url])
    }
    #[cfg(target_os = "windows")]
    {
        ("cmd", vec!["/C", "start", "", url])
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        ("xdg-open", vec![url])
    }
}

/// Opens a validated repository/releases/wiki URL in the browser.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn open_external_url(ctx: &egui::Context, url: &str) -> bool {
    if !is_allowed_external_url(url) {
        return false;
    }
    #[cfg(target_arch = "wasm32")]
    {
        ctx.open_url(egui::OpenUrl::new_tab(url));
        true
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = ctx;
        let (program, args) = desktop_browser_command(url);
        #[cfg(not(test))]
        {
            Command::new(program)
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .is_ok()
        }
        #[cfg(test)]
        {
            let _ = (program, args);
            true
        }
    }
}

/// Settled result of an explicit on-demand update check.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) enum UpdateCheckState {
    /// No completed check in this session yet.
    #[default]
    Idle,
    /// Running version is up to date with (or newer than) the latest GitHub release.
    #[cfg_attr(
        all(target_arch = "wasm32", not(test)),
        expect(dead_code, reason = "desktop update worker state; shared UI enum")
    )]
    UpToDate {
        current: String,
        latest: String,
        release_url: String,
    },
    /// A newer GitHub release is available.
    #[cfg_attr(
        all(target_arch = "wasm32", not(test)),
        expect(dead_code, reason = "desktop update worker state; shared UI enum")
    )]
    UpdateAvailable {
        current: String,
        latest: String,
        release_name: String,
        release_url: String,
        notes_excerpt: Option<String>,
    },
    /// Network, HTTP, or response-parsing error from an explicit desktop check.
    #[cfg_attr(
        all(target_arch = "wasm32", not(test)),
        expect(dead_code, reason = "desktop update worker state; shared UI enum")
    )]
    Error(String),
    /// Browser `wasm32` build preserves `connect-src 'self'` with zero fetch calls.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(
            dead_code,
            reason = "wasm32 zero-network state rendered in browser builds and desktop tests"
        )
    )]
    WebManaged,
}

/// `SemVer` 2.0.0 version representation ignoring `+build` metadata during comparison.
#[cfg(any(not(target_arch = "wasm32"), test))]
#[derive(Debug, Clone, PartialEq, Eq)]
struct SemVer {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Vec<PrereleaseId>,
}

#[cfg(any(not(target_arch = "wasm32"), test))]
#[derive(Debug, Clone, PartialEq, Eq)]
enum PrereleaseId {
    Numeric(u64),
    AlphaNum(String),
}

#[cfg(any(not(target_arch = "wasm32"), test))]
impl Ord for PrereleaseId {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Numeric(a), Self::Numeric(b)) => a.cmp(b),
            // SemVer 2.0.0 §11.4.3: numeric identifiers always have lower precedence than non-numeric.
            (Self::Numeric(_), Self::AlphaNum(_)) => Ordering::Less,
            (Self::AlphaNum(_), Self::Numeric(_)) => Ordering::Greater,
            (Self::AlphaNum(a), Self::AlphaNum(b)) => a.cmp(b),
        }
    }
}

#[cfg(any(not(target_arch = "wasm32"), test))]
impl PartialOrd for PrereleaseId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(any(not(target_arch = "wasm32"), test))]
impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        let core =
            (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch));
        if core != Ordering::Equal {
            return core;
        }
        match (self.prerelease.is_empty(), other.prerelease.is_empty()) {
            (true, true) => Ordering::Equal,
            // SemVer 2.0.0 §11.3: a normal version has higher precedence than a pre-release.
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => {
                for (left, right) in self.prerelease.iter().zip(other.prerelease.iter()) {
                    let ord = left.cmp(right);
                    if ord != Ordering::Equal {
                        return ord;
                    }
                }
                self.prerelease.len().cmp(&other.prerelease.len())
            }
        }
    }
}

#[cfg(any(not(target_arch = "wasm32"), test))]
impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(any(not(target_arch = "wasm32"), test))]
fn is_valid_semver_ident(ident: &str) -> bool {
    !ident.is_empty()
        && ident
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
}

#[cfg(any(not(target_arch = "wasm32"), test))]
impl SemVer {
    fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        let without_v = trimmed
            .strip_prefix('v')
            .or_else(|| trimmed.strip_prefix('V'))
            .unwrap_or(trimmed);
        let (without_build, build_opt) = match without_v.split_once('+') {
            Some((_, "")) => return Err(format!("empty build metadata in version `{trimmed}`")),
            Some((before, build)) => (before, Some(build)),
            None => (without_v, None),
        };
        if let Some(build) = build_opt {
            for ident in build.split('.') {
                if !is_valid_semver_ident(ident) {
                    return Err(format!(
                        "invalid build metadata identifier `{ident}` in `{trimmed}`"
                    ));
                }
            }
        }
        let (core, pre_opt) = match without_build.split_once('-') {
            Some((core, pre)) if !pre.is_empty() => (core, Some(pre)),
            Some(_) => return Err(format!("empty prerelease suffix in version `{trimmed}`")),
            None => (without_build, None),
        };

        let mut parts = core.split('.');
        let major_s = parts
            .next()
            .ok_or_else(|| format!("missing major version in `{trimmed}`"))?;
        let minor_s = parts
            .next()
            .ok_or_else(|| format!("missing minor version in `{trimmed}`"))?;
        let patch_s = parts
            .next()
            .ok_or_else(|| format!("missing patch version in `{trimmed}`"))?;
        if parts.next().is_some() {
            return Err(format!("too many version components in `{trimmed}`"));
        }

        let major = parse_numeric_component(major_s, trimmed)?;
        let minor = parse_numeric_component(minor_s, trimmed)?;
        let patch = parse_numeric_component(patch_s, trimmed)?;

        let mut prerelease = Vec::new();
        if let Some(pre) = pre_opt {
            for ident in pre.split('.') {
                if !is_valid_semver_ident(ident) {
                    return Err(format!(
                        "invalid prerelease identifier `{ident}` in `{trimmed}`"
                    ));
                }
                if ident.bytes().all(|b| b.is_ascii_digit()) {
                    if ident.len() > 1 && ident.starts_with('0') {
                        return Err(format!(
                            "leading zero in numeric prerelease identifier `{ident}`"
                        ));
                    }
                    let num = ident
                        .parse::<u64>()
                        .map_err(|err| format!("invalid prerelease number `{ident}`: {err}"))?;
                    prerelease.push(PrereleaseId::Numeric(num));
                } else {
                    prerelease.push(PrereleaseId::AlphaNum(ident.to_owned()));
                }
            }
        }

        Ok(Self {
            major,
            minor,
            patch,
            prerelease,
        })
    }

    fn canonical(&self) -> String {
        if self.prerelease.is_empty() {
            format!("{}.{}.{}", self.major, self.minor, self.patch)
        } else {
            let pre: Vec<String> = self
                .prerelease
                .iter()
                .map(|id| match id {
                    PrereleaseId::Numeric(n) => n.to_string(),
                    PrereleaseId::AlphaNum(s) => s.clone(),
                })
                .collect();
            format!(
                "{}.{}.{}-{}",
                self.major,
                self.minor,
                self.patch,
                pre.join(".")
            )
        }
    }
}

#[cfg(any(not(target_arch = "wasm32"), test))]
fn parse_numeric_component(part: &str, full: &str) -> Result<u64, String> {
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("invalid version component `{part}` in `{full}`"));
    }
    if part.len() > 1 && part.starts_with('0') {
        return Err(format!(
            "leading zero in version component `{part}` in `{full}`"
        ));
    }
    part.parse::<u64>()
        .map_err(|err| format!("out-of-range version `{part}` in `{full}`: {err}"))
}

#[cfg(any(not(target_arch = "wasm32"), test))]
fn sanitize_release_url(raw: Option<&str>) -> String {
    match raw.map(str::trim) {
        Some(url)
            if url.starts_with(RELEASES_PATH_PREFIX)
                && !url.chars().any(|ch| ch.is_control() || ch.is_whitespace()) =>
        {
            url.to_owned()
        }
        _ => RELEASES_URL.to_owned(),
    }
}

#[cfg(any(not(target_arch = "wasm32"), test))]
fn truncate_release_notes(raw: &str) -> Option<String> {
    let mut lines = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        lines.push(trimmed);
        if lines.len() >= MAX_NOTES_LINES {
            break;
        }
    }
    if lines.is_empty() {
        return None;
    }
    let joined = lines.join("\n");
    let char_count = joined.chars().count();
    if char_count <= MAX_NOTES_CHARS {
        Some(joined)
    } else {
        let clipped: String = joined.chars().take(MAX_NOTES_CHARS).collect();
        Some(format!("{clipped}..."))
    }
}

/// Parses a GitHub Releases API JSON payload and compares it against `current_version`.
#[cfg(any(not(target_arch = "wasm32"), test))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn parse_latest_release_json(
    current_version: &str,
    json_body: &str,
) -> Result<UpdateCheckState, String> {
    let current = SemVer::parse(current_version)?;
    let parsed: Value = serde_json::from_str(json_body)
        .map_err(|err| format!("Invalid release metadata JSON: {err}"))?;
    let tag_name = parsed
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or_else(|| "Release metadata missing tag_name".to_owned())?;
    let latest = SemVer::parse(tag_name)?;
    let release_url = sanitize_release_url(parsed.get("html_url").and_then(Value::as_str));
    let current_str = current.canonical();
    let latest_str = latest.canonical();

    if latest > current {
        let release_name = parsed
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or(tag_name)
            .to_owned();
        let notes_excerpt = parsed
            .get("body")
            .and_then(Value::as_str)
            .and_then(truncate_release_notes);
        Ok(UpdateCheckState::UpdateAvailable {
            current: current_str,
            latest: latest_str,
            release_name,
            release_url,
            notes_excerpt,
        })
    } else {
        Ok(UpdateCheckState::UpToDate {
            current: current_str,
            latest: latest_str,
            release_url,
        })
    }
}

/// Fetches release metadata synchronously using `agent` with a bounded response size.
#[cfg(not(target_arch = "wasm32"))]
fn fetch_latest_release_with_agent(
    agent: &ureq::Agent,
    url: &str,
    current_version: &str,
) -> UpdateCheckState {
    let user_agent = format!("crust/{current_version}");
    let response = match agent
        .get(url)
        .header("User-Agent", &user_agent)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call()
    {
        Ok(resp) => resp,
        Err(err) => {
            return UpdateCheckState::Error(format!("Unable to check for updates: {err}"));
        }
    };
    let body = match response
        .into_body()
        .with_config()
        .limit(MAX_RELEASE_BODY_BYTES)
        .read_to_string()
    {
        Ok(text) => text,
        Err(err) => {
            return UpdateCheckState::Error(format!("Failed reading release metadata: {err}"));
        }
    };
    match parse_latest_release_json(current_version, &body) {
        Ok(state) => state,
        Err(err) => UpdateCheckState::Error(err),
    }
}

/// Checks GitHub Releases synchronously on desktop (intended for explicit API worker threads).
#[cfg(not(target_arch = "wasm32"))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn check_for_updates_blocking() -> UpdateCheckState {
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(5)))
        .max_redirects(3)
        .build()
        .new_agent();
    fetch_latest_release_with_agent(&agent, LATEST_RELEASE_API_URL, running_version())
}

/// Spawns a background desktop worker to check GitHub Releases without blocking UI rendering.
#[cfg(not(target_arch = "wasm32"))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn spawn_update_check(ctx: egui::Context) -> mpsc::Receiver<UpdateCheckState> {
    let (sender, receiver) = mpsc::channel();
    let spawn_result = thread::Builder::new()
        .name("crust-update-check".to_owned())
        .spawn(move || {
            let agent = ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(5)))
                .max_redirects(3)
                .build()
                .new_agent();
            let outcome =
                fetch_latest_release_with_agent(&agent, LATEST_RELEASE_API_URL, running_version());
            let _ = sender.send(outcome);
            ctx.request_repaint();
        });
    if let Err(err) = spawn_result {
        let (err_tx, err_rx) = mpsc::channel();
        let _ = err_tx.send(UpdateCheckState::Error(format!(
            "Failed to launch update check worker: {err}"
        )));
        return err_rx;
    }
    receiver
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_ordering_matches_spec() {
        let pre_num = SemVer::parse("v0.2.0-10").unwrap();
        let pre_alpha = SemVer::parse("0.2.0-alpha.1+build.42").unwrap();
        let pre_main = SemVer::parse("v0.2.0-main.10.gabcdef1").unwrap();
        let release = SemVer::parse("0.2.0").unwrap();
        let newer = SemVer::parse("V0.2.1").unwrap();

        assert!(pre_alpha > pre_num); // alphanumeric identifier > numeric prerelease (SemVer §11.4.3)
        assert!(pre_main > pre_alpha); // "main" > "alpha" lexicographically
        assert!(release > pre_num);
        assert!(release > pre_main);
        assert!(newer > release);
        assert_eq!(SemVer::parse("0.1.0+local"), SemVer::parse("v0.1.0"));
    }

    #[test]
    fn semver_rejects_invalid_inputs_and_malformed_build_metadata() {
        assert!(SemVer::parse("").is_err());
        assert!(SemVer::parse("01.0.0").is_err());
        assert!(SemVer::parse("1.2").is_err());
        assert!(SemVer::parse("1.2.3.4").is_err());
        assert!(SemVer::parse("1.2.3-").is_err());
        assert!(SemVer::parse("1.2.3-01").is_err());
        assert!(SemVer::parse("1.2.3-bad!").is_err());
        assert!(SemVer::parse("v0.2.0+").is_err());
        assert!(SemVer::parse("v0.2.0+ci..42").is_err());
        assert!(SemVer::parse("v0.2.0+bad!").is_err());
        assert!(SemVer::parse("v0.2.0+build.42-rc.1").is_ok());
    }

    #[test]
    fn parse_release_json_detects_continuous_prerelease_updates() {
        let newer_prerelease = serde_json::json!({
            "tag_name": "v0.1.0-main.43.g1234567",
            "html_url": "https://github.com/LesserLasagna/Crust/releases/tag/v0.1.0-main.43.g1234567"
        })
        .to_string();
        assert!(matches!(
            parse_latest_release_json("0.1.0-main.42.gabcdef1", &newer_prerelease).unwrap(),
            UpdateCheckState::UpdateAvailable { latest, .. } if latest == "0.1.0-main.43.g1234567"
        ));

        let stable_release = serde_json::json!({
            "tag_name": "v0.1.0",
            "html_url": "https://github.com/LesserLasagna/Crust/releases/tag/v0.1.0"
        })
        .to_string();
        assert!(matches!(
            parse_latest_release_json("0.1.0-main.42.gabcdef1", &stable_release).unwrap(),
            UpdateCheckState::UpdateAvailable { latest, .. } if latest == "0.1.0"
        ));
    }

    #[test]
    fn parse_release_json_detects_update_and_sanitizes_url() {
        let payload = serde_json::json!({
            "tag_name": "v0.2.0",
            "name": "Crust 0.2.0",
            "html_url": "https://github.com/LesserLasagna/Crust/releases/tag/v0.2.0",
            "body": "Line one\n\nLine two"
        })
        .to_string();

        let result = parse_latest_release_json("0.1.0", &payload).unwrap();
        assert_eq!(
            result,
            UpdateCheckState::UpdateAvailable {
                current: "0.1.0".to_owned(),
                latest: "0.2.0".to_owned(),
                release_name: "Crust 0.2.0".to_owned(),
                release_url: "https://github.com/LesserLasagna/Crust/releases/tag/v0.2.0"
                    .to_owned(),
                notes_excerpt: Some("Line one\nLine two".to_owned()),
            }
        );

        let evil_url_payload = serde_json::json!({
            "tag_name": "v0.2.0",
            "html_url": "https://evil.example.test/phish"
        })
        .to_string();
        assert!(matches!(
            parse_latest_release_json("0.1.0", &evil_url_payload).unwrap(),
            UpdateCheckState::UpdateAvailable { release_url, .. } if release_url == RELEASES_URL
        ));
    }

    #[test]
    fn parse_release_json_detects_up_to_date_and_truncates_notes() {
        let long_notes = "A".repeat(420);
        let up_to_date_payload = serde_json::json!({
            "tag_name": "v0.1.0",
            "html_url": "https://github.com/LesserLasagna/Crust/releases/tag/v0.1.0",
            "body": long_notes
        })
        .to_string();
        assert_eq!(
            parse_latest_release_json("0.1.0", &up_to_date_payload).unwrap(),
            UpdateCheckState::UpToDate {
                current: "0.1.0".to_owned(),
                latest: "0.1.0".to_owned(),
                release_url: "https://github.com/LesserLasagna/Crust/releases/tag/v0.1.0"
                    .to_owned(),
            }
        );

        let truncated = truncate_release_notes(&"é".repeat(400)).unwrap();
        assert!(truncated.ends_with("..."));
        assert_eq!(truncated.chars().count(), MAX_NOTES_CHARS + 3);
        assert!(truncate_release_notes("\n   \n").is_none());
    }

    #[test]
    fn parse_release_json_rejects_malformed_or_missing_tag() {
        assert!(parse_latest_release_json("0.1.0", "{not json").is_err());
        assert!(parse_latest_release_json("0.1.0", "{}").is_err());
    }

    #[test]
    fn app_metadata_and_external_url_validation_match_contract() {
        let meta = AppMetadata::current();
        assert_eq!(meta.version, running_version());
        assert_eq!(meta.license, env!("CARGO_PKG_LICENSE"));
        assert!(!meta.target.is_empty());
        assert_eq!(meta.wiki_url, WIKI_URL);
        assert_eq!(meta.releases_url, RELEASES_URL);
        assert_eq!(meta.repository_url, REPOSITORY_URL);

        let ctx = egui::Context::default();
        assert!(open_external_url(&ctx, WIKI_URL));
        assert!(open_external_url(&ctx, RELEASES_URL));
        assert!(open_external_url(&ctx, REPOSITORY_URL));
        assert!(!open_external_url(
            &ctx,
            "https://github.com/LesserLasagna/Crust.evil"
        ));
        assert!(!open_external_url(&ctx, "https://evil.example.test/"));
        assert!(!open_external_url(
            &ctx,
            "https://github.com/LesserLasagna/Crust/wiki\n"
        ));
        assert!(!open_external_url(
            &ctx,
            " https://github.com/LesserLasagna/Crust/wiki"
        ));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn fetch_latest_release_handles_local_http_responses() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        fn serve_once(status_line: &str, body: String) -> String {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let status = status_line.to_owned();
            thread::spawn(move || {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut req = [0_u8; 1024];
                    let _ = stream.read(&mut req);
                    let resp = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                }
            });
            format!("http://{addr}/releases/latest")
        }

        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(5)))
            .proxy(None)
            .build()
            .new_agent();

        let update_url = serve_once(
            "200 OK",
            r#"{"tag_name":"v0.9.0","name":"v0.9.0","html_url":"https://github.com/LesserLasagna/Crust/releases/tag/v0.9.0"}"#.to_owned(),
        );
        assert!(matches!(
            fetch_latest_release_with_agent(&agent, &update_url, "0.1.0"),
            UpdateCheckState::UpdateAvailable { latest, .. } if latest == "0.9.0"
        ));

        let err_url = serve_once("500 Internal Server Error", "{}".to_owned());
        assert!(matches!(
            fetch_latest_release_with_agent(&agent, &err_url, "0.1.0"),
            UpdateCheckState::Error(_)
        ));
    }
}
