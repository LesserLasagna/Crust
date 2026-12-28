//! Application metadata, `SemVer` release parsing, desktop link dispatch, and on-demand update checking.

use std::cmp::Ordering;
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
use std::process::Command;
#[cfg(not(target_arch = "wasm32"))]
use std::process::Stdio;
#[cfg(not(target_arch = "wasm32"))]
use std::{sync::mpsc, thread, time::Duration};

use eframe::egui;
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
    crust_core::version::release_version()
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
    UpToDate {
        current: String,
        latest: String,
        release_url: String,
    },
    /// A newer GitHub release is available.
    UpdateAvailable {
        current: String,
        latest: String,
        tag_name: String,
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
#[derive(Debug, Clone, PartialEq, Eq)]
struct SemVer {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Vec<PrereleaseId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PrereleaseId {
    Numeric(u64),
    AlphaNum(String),
}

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

impl PartialOrd for PrereleaseId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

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

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn is_valid_semver_ident(ident: &str) -> bool {
    !ident.is_empty()
        && ident
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
}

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
            tag_name: tag_name.trim().to_owned(),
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

#[cfg(any(not(target_arch = "wasm32"), test))]
const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

#[cfg(any(not(target_arch = "wasm32"), test))]
fn sha256_compress_block(hash: &mut [u32; 8], chunk: &[u8; 64]) {
    let mut schedule = [0_u32; 64];
    for (slot, word) in schedule.iter_mut().zip(chunk.as_chunks::<4>().0) {
        *slot = u32::from_be_bytes(*word);
    }
    for idx in 16..64 {
        let w15 = schedule.get(idx - 15).copied().unwrap_or(0);
        let w2 = schedule.get(idx - 2).copied().unwrap_or(0);
        let w16 = schedule.get(idx - 16).copied().unwrap_or(0);
        let w7 = schedule.get(idx - 7).copied().unwrap_or(0);
        let s0 = w15.rotate_right(7) ^ w15.rotate_right(18) ^ (w15 >> 3);
        let s1 = w2.rotate_right(17) ^ w2.rotate_right(19) ^ (w2 >> 10);
        if let Some(slot) = schedule.get_mut(idx) {
            *slot = w16.wrapping_add(s0).wrapping_add(w7).wrapping_add(s1);
        }
    }
    let [
        mut sa,
        mut sb,
        mut sc,
        mut sd,
        mut se,
        mut sf,
        mut sg,
        mut sh,
    ] = *hash;
    for (k_val, sched_val) in SHA256_K.iter().copied().zip(schedule) {
        let s1 = se.rotate_right(6) ^ se.rotate_right(11) ^ se.rotate_right(25);
        let ch = (se & sf) ^ ((!se) & sg);
        let temp1 = sh
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(k_val)
            .wrapping_add(sched_val);
        let s0 = sa.rotate_right(2) ^ sa.rotate_right(13) ^ sa.rotate_right(22);
        let maj = (sa & sb) ^ (sa & sc) ^ (sb & sc);
        let temp2 = s0.wrapping_add(maj);

        sh = sg;
        sg = sf;
        sf = se;
        se = sd.wrapping_add(temp1);
        sd = sc;
        sc = sb;
        sb = sa;
        sa = temp1.wrapping_add(temp2);
    }
    let add = [sa, sb, sc, sd, se, sf, sg, sh];
    for (acc, delta) in hash.iter_mut().zip(add) {
        *acc = acc.wrapping_add(delta);
    }
}

/// Computes lowercase hex-encoded SHA-256 over `data` in pure Rust (FIPS 180-4).
#[cfg(any(not(target_arch = "wasm32"), test))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn sha256_hex(data: &[u8]) -> String {
    let mut hash: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((data.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        sha256_compress_block(&mut hash, chunk);
    }

    let mut out = String::with_capacity(64);
    for word in hash {
        use std::fmt::Write;
        let _ = write!(out, "{word:08x}");
    }
    out
}

/// Verifies `archive_bytes` against the matching `asset_name` entry in `SHA256SUMS`.
///
/// # Errors
///
/// Returns an error if `SHA256SUMS` omits `asset_name` or the computed SHA-256 digest differs.
#[cfg(any(not(target_arch = "wasm32"), test))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn verify_archive_sha256(
    archive_bytes: &[u8],
    sha256sums: &str,
    asset_name: &str,
) -> Result<(), String> {
    let expected = sha256sums
        .lines()
        .find_map(|line| {
            let mut parts = line.split_whitespace();
            let digest = parts.next()?;
            let name = parts.next()?.trim_start_matches('*');
            (name == asset_name
                && digest.len() == 64
                && digest.chars().all(|c| c.is_ascii_hexdigit()))
            .then(|| digest.to_ascii_lowercase())
        })
        .ok_or_else(|| format!("SHA256SUMS does not contain an entry for {asset_name}."))?;
    let actual = sha256_hex(archive_bytes);
    if actual != expected {
        return Err(format!(
            "SHA-256 verification failed for {asset_name} (expected {expected}, got {actual})."
        ));
    }
    Ok(())
}

/// Checks whether `exe_path` resides in a writable, non-sticky user-owned directory rather than
/// a package-manager, shared sticky, or read-only system location.
///
/// # Errors
///
/// Returns a user-facing fallback message when the executable is in a system/sticky/read-only
/// directory.
#[cfg(any(not(target_arch = "wasm32"), test))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn check_install_writable(exe_path: &std::path::Path) -> Result<(), String> {
    const SYSTEM_PREFIXES: &[&str] = &[
        "/usr/bin",
        "/usr/local/bin",
        "/bin",
        "/sbin",
        "/opt",
        "/snap",
        "/nix/store",
    ];
    for prefix in SYSTEM_PREFIXES {
        if exe_path.starts_with(prefix) {
            return Err(format!(
                "Crust is installed in a system/package-managed location ({}). Please update via your package manager or download manually from GitHub Releases.",
                exe_path.display()
            ));
        }
    }
    let Some(parent) = exe_path.parent() else {
        return Err("Unable to determine executable directory for self-update.".to_owned());
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::symlink_metadata(parent)
            && (meta.permissions().mode() & 0o1000) != 0
        {
            return Err(format!(
                "Install directory {} is a shared sticky directory. Please move Crust to a private user directory or download manually from GitHub Releases.",
                parent.display()
            ));
        }
    }
    let probe = parent.join(format!(".crust-update-probe-{}", std::process::id()));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            Ok(())
        }
        Err(err) => Err(format!(
            "Install directory {} is not writable ({err}). Please update via your package manager or download manually from GitHub Releases.",
            parent.display()
        )),
    }
}

/// Reserves a unique backup file owned by this update and copies `target` into it without
/// removing `target`, then commits `staged` onto `target` in a single atomic rename.
#[cfg(not(target_arch = "wasm32"))]
fn atomic_replace_binary(target: &std::path::Path, staged: &std::path::Path) -> Result<(), String> {
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
    static BACKUP_SEQ: AtomicU64 = AtomicU64::new(0);

    let meta = std::fs::symlink_metadata(staged)
        .map_err(|err| format!("Staged binary missing at {}: {err}", staged.display()))?;
    if !meta.file_type().is_file() {
        return Err(format!(
            "Staged binary at {} is not a regular file.",
            staged.display()
        ));
    }

    let owned_backup = if target.exists() {
        let parent = target
            .parent()
            .ok_or_else(|| "Target executable has no parent directory.".to_owned())?;
        let file_name = target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("crust");
        let mut created_backup = None;
        for _ in 0..32 {
            let seq = BACKUP_SEQ.fetch_add(1, AtomicOrdering::Relaxed);
            let candidate = parent.join(format!("{file_name}.bak.{}.{seq}", std::process::id()));
            if let Ok(file) = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate)
            {
                drop(file);
                created_backup = Some(candidate);
                break;
            }
        }
        let backup = created_backup
            .ok_or_else(|| "Failed to reserve a unique backup path for self-update.".to_owned())?;
        if let Err(err) = std::fs::copy(target, &backup) {
            let _ = std::fs::remove_file(&backup);
            return Err(format!("Failed to copy existing binary to backup: {err}"));
        }
        Some(backup)
    } else {
        None
    };

    if let Err(err) = std::fs::rename(staged, target) {
        if let Some(backup) = &owned_backup
            && let Err(rm_err) = std::fs::remove_file(backup)
        {
            return Err(format!(
                "Failed to install updated binary ({err}) and failed removing temporary backup {} ({rm_err}).",
                backup.display()
            ));
        }
        return Err(format!("Failed to install updated binary: {err}"));
    }
    if let Some(backup) = owned_backup {
        let _ = std::fs::remove_file(&backup);
    }
    Ok(())
}

/// Returns the canonical release archive filename for the current desktop target.
#[cfg(not(target_arch = "wasm32"))]
fn platform_asset_name() -> Result<&'static str, String> {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Ok("crust-linux-x86_64.tar.gz")
    } else {
        Err(format!(
            "Automatic binary replacement is not packaged for {} / {}; please download from GitHub Releases.",
            std::env::consts::OS,
            std::env::consts::ARCH
        ))
    }
}

/// Downloads `url` using `agent` enforcing canonical GitHub Releases start URL and `max_bytes`.
#[cfg(not(target_arch = "wasm32"))]
fn download_bounded_https(
    agent: &ureq::Agent,
    url: &str,
    max_bytes: u64,
) -> Result<Vec<u8>, String> {
    if !url.starts_with(RELEASES_PATH_PREFIX) {
        return Err(format!(
            "Refusing non-canonical release download URL: {url}"
        ));
    }
    let user_agent = format!("crust/{}", running_version());
    let response = agent
        .get(url)
        .header("User-Agent", &user_agent)
        .call()
        .map_err(|err| format!("Download failed for {url}: {err}"))?;
    let mut reader = response.into_body().into_reader();
    let mut out = Vec::new();
    let mut buf = [0_u8; 16 * 1024];
    loop {
        let n = std::io::Read::read(&mut reader, &mut buf)
            .map_err(|err| format!("Failed reading download stream: {err}"))?;
        if n == 0 {
            break;
        }
        if (out.len() as u64).saturating_add(n as u64) > max_bytes {
            return Err(format!(
                "Download exceeded maximum size limit ({max_bytes} bytes)."
            ));
        }
        if let Some(slice) = buf.get(..n) {
            out.extend_from_slice(slice);
        }
    }
    Ok(out)
}

/// Metadata returned when a desktop self-update has been verified and installed.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct InstalledUpdate {
    /// Exact release tag installed (e.g. `v0.2.0` or `v0.2.0+build.7`).
    pub(crate) tag: String,
    /// Path to the newly installed executable to relaunch.
    pub(crate) exe_path: std::path::PathBuf,
}

#[cfg(not(target_arch = "wasm32"))]
fn create_exclusive_staging_dir(parent: &std::path::Path) -> Result<std::path::PathBuf, String> {
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
    static STAGE_SEQ: AtomicU64 = AtomicU64::new(0);

    for _ in 0..32 {
        let seq = STAGE_SEQ.fetch_add(1, AtomicOrdering::Relaxed);
        let candidate = parent.join(format!(".crust-update-stage-{}.{seq}", std::process::id()));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(err) => {
                return Err(format!("Failed to create private staging directory: {err}"));
            }
        }
    }
    Err("Failed to allocate unique staging directory for self-update.".to_owned())
}

#[cfg(not(target_arch = "wasm32"))]
fn run_tar_bounded(
    args: &[&std::ffi::OsStr],
    timeout: Duration,
    max_stdout: usize,
) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut child = std::process::Command::new("tar")
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("Failed to spawn tar: {err}"))?;

    let deadline = std::time::Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut out = Vec::new();
                if let Some(mut stdout) = child.stdout.take() {
                    let mut limited = stdout.by_ref().take((max_stdout as u64) + 1);
                    limited
                        .read_to_end(&mut out)
                        .map_err(|err| format!("Failed reading tar output: {err}"))?;
                    if out.len() > max_stdout {
                        return Err("Archive listing exceeded maximum output limit.".to_owned());
                    }
                }
                if !status.success() {
                    return Err(format!("tar exited with status {status}."));
                }
                return Ok(out);
            }
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("Archive inspection/extraction timed out.".to_owned());
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Failed polling tar process: {err}"));
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn validate_tar_listing(listing: &str) -> Result<(), String> {
    const MAX_MEMBERS: usize = 256;
    const MAX_UNCOMPRESSED_BYTES: u64 = 128 * 1024 * 1024;
    let mut count = 0usize;
    let mut total_bytes = 0_u64;
    for line in listing.lines().filter(|l| !l.trim().is_empty()) {
        count += 1;
        if count > MAX_MEMBERS {
            return Err("Release archive contains too many members.".to_owned());
        }
        let kind = line.chars().next().unwrap_or('?');
        if !matches!(kind, '-' | 'd') {
            return Err(format!("Unsafe archive member type rejected: {line}"));
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 6 {
            return Err(format!("Malformed tar listing line: {line}"));
        }
        let size: u64 = parts
            .get(2)
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or_else(|| format!("Malformed member size in tar listing: {line}"))?;
        total_bytes = total_bytes
            .checked_add(size)
            .ok_or_else(|| "Archive uncompressed size overflow.".to_owned())?;
        if total_bytes > MAX_UNCOMPRESSED_BYTES {
            return Err("Release archive exceeds maximum extracted size budget.".to_owned());
        }
        let name = parts.last().copied().unwrap_or("");
        if name.starts_with('/') || name.split('/').any(|seg| seg == "..") {
            return Err(format!("Unsafe archive entry path rejected: {name}"));
        }
    }
    Ok(())
}

/// Downloads, SHA-256 verifies, extracts, and atomically installs release `tag` on desktop.
#[cfg(not(target_arch = "wasm32"))]
fn install_verified_release_blocking(tag: &str) -> Result<InstalledUpdate, String> {
    const MAX_EXTRACTED_BIN_BYTES: u64 = 128 * 1024 * 1024;
    let clean_tag = tag.trim();
    if clean_tag.is_empty()
        || clean_tag.contains('/')
        || clean_tag.contains("..")
        || clean_tag
            .chars()
            .any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("Invalid release tag for self-update.".to_owned());
    }
    let asset = platform_asset_name()?;
    let exe_path = std::env::current_exe()
        .map_err(|err| format!("Unable to locate running executable: {err}"))?;
    check_install_writable(&exe_path)?;
    let parent = exe_path
        .parent()
        .ok_or_else(|| "Unable to determine executable parent directory.".to_owned())?;

    let sums_url = format!("{RELEASES_PATH_PREFIX}download/{clean_tag}/SHA256SUMS");
    let archive_url = format!("{RELEASES_PATH_PREFIX}download/{clean_tag}/{asset}");
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .max_redirects(5)
        .https_only(true)
        .build()
        .new_agent();

    let sums_bytes = download_bounded_https(&agent, &sums_url, MAX_RELEASE_BODY_BYTES)?;
    let sums_text =
        String::from_utf8(sums_bytes).map_err(|_| "SHA256SUMS is not valid UTF-8.".to_owned())?;
    let archive_bytes = download_bounded_https(&agent, &archive_url, 64 * 1024 * 1024)?;
    verify_archive_sha256(&archive_bytes, &sums_text, asset)?;

    let staging = create_exclusive_staging_dir(parent)?;
    let result = (|| -> Result<InstalledUpdate, String> {
        let archive_path = staging.join(asset);
        std::fs::write(&archive_path, &archive_bytes)
            .map_err(|err| format!("Failed to write staged archive: {err}"))?;

        let list_bytes = run_tar_bounded(
            &[std::ffi::OsStr::new("-tzvf"), archive_path.as_os_str()],
            Duration::from_secs(10),
            1024 * 1024,
        )?;
        let listing = String::from_utf8_lossy(&list_bytes);
        validate_tar_listing(&listing)?;

        let _ = run_tar_bounded(
            &[
                std::ffi::OsStr::new("-xzf"),
                archive_path.as_os_str(),
                std::ffi::OsStr::new("-C"),
                staging.as_os_str(),
                std::ffi::OsStr::new("crust"),
            ],
            Duration::from_secs(15),
            64 * 1024,
        )?;

        let extracted = staging.join("crust");
        let extracted_meta = std::fs::symlink_metadata(&extracted)
            .map_err(|err| format!("Extracted binary missing: {err}"))?;
        if !extracted_meta.file_type().is_file() {
            return Err("Extracted crust member is not a regular file.".to_owned());
        }
        if extracted_meta.len() > MAX_EXTRACTED_BIN_BYTES {
            return Err("Extracted crust binary exceeds size budget.".to_owned());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&extracted, std::fs::Permissions::from_mode(0o755));
        }
        atomic_replace_binary(&exe_path, &extracted)?;
        Ok(InstalledUpdate {
            tag: clean_tag.to_owned(),
            exe_path: exe_path.clone(),
        })
    })();

    let _ = std::fs::remove_dir_all(&staging);
    result
}

/// Spawns a background desktop worker to download, verify, and install `tag_name`.
#[cfg(not(target_arch = "wasm32"))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn spawn_self_update(
    ctx: egui::Context,
    tag_name: String,
) -> mpsc::Receiver<Result<InstalledUpdate, String>> {
    let (sender, receiver) = mpsc::channel();
    let spawn_result = thread::Builder::new()
        .name("crust-self-update".to_owned())
        .spawn(move || {
            let outcome = install_verified_release_blocking(&tag_name);
            let _ = sender.send(outcome);
            ctx.request_repaint();
        });
    if let Err(err) = spawn_result {
        let (err_tx, err_rx) = mpsc::channel();
        let _ = err_tx.send(Err(format!("Failed to launch self-update worker: {err}")));
        return err_rx;
    }
    receiver
}

/// Relaunches `exe_path` after a verified self-update.
///
/// # Errors
///
/// Returns an error if spawning the replacement executable fails.
#[cfg(not(target_arch = "wasm32"))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn relaunch_executable(exe_path: &std::path::Path) -> Result<(), String> {
    std::process::Command::new(exe_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("Failed to relaunch {}: {err}", exe_path.display()))
}

/// Parses same-origin `/version.json` on `wasm32` (`connect-src 'self'`) against `running_version()`.
///
/// # Errors
///
/// Returns an error if `json_body` is invalid JSON, omits `version`/`tag`, or has invalid `SemVer`.
#[cfg(any(target_arch = "wasm32", test))]
#[cfg_attr(
    not(target_arch = "wasm32"),
    expect(
        dead_code,
        reason = "called by wasm32 web::spawn_web_version_check; desktop tests use parse_web_version_json_for"
    )
)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn parse_web_version_json(json_body: &str) -> Result<UpdateCheckState, String> {
    parse_web_version_json_for(running_version(), json_body)
}

#[cfg(any(target_arch = "wasm32", test))]
fn parse_web_version_json_for(
    current_version: &str,
    json_body: &str,
) -> Result<UpdateCheckState, String> {
    let current = SemVer::parse(current_version)?;
    let parsed: Value = serde_json::from_str(json_body)
        .map_err(|err| format!("Invalid /version.json metadata: {err}"))?;
    let raw_version = parsed
        .get("version")
        .and_then(Value::as_str)
        .or_else(|| parsed.get("tag").and_then(Value::as_str))
        .ok_or_else(|| "/version.json missing version field".to_owned())?;
    let latest = SemVer::parse(raw_version)?;
    let current_str = current.canonical();
    let latest_str = latest.canonical();
    if latest > current {
        Ok(UpdateCheckState::UpdateAvailable {
            current: current_str,
            latest: latest_str.clone(),
            tag_name: raw_version.trim().to_owned(),
            release_name: format!("Crust Web v{latest_str}"),
            release_url: RELEASES_URL.to_owned(),
            notes_excerpt: Some("A newer WebAssembly build is live on this origin.".to_owned()),
        })
    } else {
        Ok(UpdateCheckState::UpToDate {
            current: current_str,
            latest: latest_str,
            release_url: RELEASES_URL.to_owned(),
        })
    }
}

#[cfg(test)]
#[path = "updates_tests.rs"]
mod tests;
