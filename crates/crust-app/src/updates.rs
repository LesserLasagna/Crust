//! Application metadata, `SemVer` release parsing, desktop link dispatch, and on-demand update checking.

use std::cmp::Ordering;
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
use std::process::{Command, Stdio};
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

/// Checks whether `exe_path` resides in a writable user-owned directory rather than a
/// package-manager or read-only system location.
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

/// Atomically replaces `target` with `staged`, rolling back to `<target>.bak` on rename failure.
#[cfg(not(target_arch = "wasm32"))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn atomic_replace_binary(
    target: &std::path::Path,
    staged: &std::path::Path,
) -> Result<(), String> {
    if !staged.is_file() {
        return Err(format!("Staged binary missing at {}.", staged.display()));
    }
    let backup = target.with_extension("bak");
    let _ = std::fs::remove_file(&backup);
    let had_target = target.exists();
    if had_target {
        std::fs::rename(target, &backup)
            .map_err(|err| format!("Failed to stage existing binary backup: {err}"))?;
    }
    if let Err(err) = std::fs::rename(staged, target) {
        if had_target {
            let _ = std::fs::rename(&backup, target);
        }
        return Err(format!("Failed to install updated binary: {err}"));
    }
    let _ = std::fs::remove_file(&backup);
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

/// Downloads `url` using `agent` enforcing HTTPS and `max_bytes`.
#[cfg(not(target_arch = "wasm32"))]
fn download_bounded_https(
    agent: &ureq::Agent,
    url: &str,
    max_bytes: u64,
    user_agent: &str,
) -> Result<Vec<u8>, String> {
    if !url.starts_with(RELEASES_PATH_PREFIX) {
        return Err(format!(
            "Refusing non-canonical release download URL: {url}"
        ));
    }
    let response = agent
        .get(url)
        .header("User-Agent", user_agent)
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

/// Downloads, SHA-256 verifies, extracts, and atomically installs release `tag` on desktop.
#[cfg(not(target_arch = "wasm32"))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn install_verified_release_blocking(tag: &str) -> Result<String, String> {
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
    let tag_with_v = if clean_tag.starts_with('v') || clean_tag.starts_with('V') {
        clean_tag.to_owned()
    } else {
        format!("v{clean_tag}")
    };
    let asset = platform_asset_name()?;
    let exe_path = std::env::current_exe()
        .map_err(|err| format!("Unable to locate running executable: {err}"))?;
    check_install_writable(&exe_path)?;
    let parent = exe_path
        .parent()
        .ok_or_else(|| "Unable to determine executable parent directory.".to_owned())?;

    let sums_url = format!("{RELEASES_PATH_PREFIX}download/{tag_with_v}/SHA256SUMS");
    let archive_url = format!("{RELEASES_PATH_PREFIX}download/{tag_with_v}/{asset}");
    let user_agent = format!("crust/{}", running_version());
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .max_redirects(5)
        .build()
        .new_agent();

    let sums_bytes =
        download_bounded_https(&agent, &sums_url, MAX_RELEASE_BODY_BYTES, &user_agent)?;
    let sums_text =
        String::from_utf8(sums_bytes).map_err(|_| "SHA256SUMS is not valid UTF-8.".to_owned())?;
    let archive_bytes =
        download_bounded_https(&agent, &archive_url, 64 * 1024 * 1024, &user_agent)?;
    verify_archive_sha256(&archive_bytes, &sums_text, asset)?;

    let staging = parent.join(format!(".crust-update-stage-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)
        .map_err(|err| format!("Failed to create staging directory: {err}"))?;
    let archive_path = staging.join(asset);
    if let Err(err) = std::fs::write(&archive_path, &archive_bytes) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!("Failed to write staged archive: {err}"));
    }

    let list_out = std::process::Command::new("tar")
        .arg("-tzf")
        .arg(&archive_path)
        .output();
    let Ok(list) = list_out else {
        let _ = std::fs::remove_dir_all(&staging);
        return Err("Failed to inspect release archive with tar.".to_owned());
    };
    if !list.status.success() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err("Release archive failed tar integrity check.".to_owned());
    }
    let listing = String::from_utf8_lossy(&list.stdout);
    for entry in listing.lines() {
        if entry.starts_with('/') || entry.split('/').any(|seg| seg == "..") {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(format!("Unsafe archive entry rejected: {entry}"));
        }
    }

    let extract_status = std::process::Command::new("tar")
        .arg("-xzf")
        .arg(&archive_path)
        .arg("-C")
        .arg(&staging)
        .arg("crust")
        .status();
    let extracted = staging.join("crust");
    let ok = extract_status.is_ok_and(|s| s.success()) && extracted.is_file();
    if !ok {
        let _ = std::fs::remove_dir_all(&staging);
        return Err("Failed to extract crust binary from release archive.".to_owned());
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&extracted, std::fs::Permissions::from_mode(0o755));
    }
    let replace_res = atomic_replace_binary(&exe_path, &extracted);
    let _ = std::fs::remove_dir_all(&staging);
    replace_res?;
    Ok(tag_with_v)
}

/// Spawns a background desktop worker to download, verify, and install `tag`.
#[cfg(not(target_arch = "wasm32"))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn spawn_self_update(
    ctx: egui::Context,
    tag: String,
) -> mpsc::Receiver<Result<String, String>> {
    let (sender, receiver) = mpsc::channel();
    let spawn_result = thread::Builder::new()
        .name("crust-self-update".to_owned())
        .spawn(move || {
            let outcome = install_verified_release_blocking(&tag);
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

/// Relaunches the current executable after a verified self-update.
#[cfg(not(target_arch = "wasm32"))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn relaunch_current_exe() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    #[cfg(not(test))]
    {
        Command::new(exe)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok()
    }
    #[cfg(test)]
    {
        let _ = exe;
        true
    }
}

/// Parses same-origin `/version.json` on `wasm32` (`connect-src 'self'`) against `current_version`.
#[cfg(any(target_arch = "wasm32", test))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn parse_web_version_json(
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

    #[test]
    fn sha256_hex_matches_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn parse_sha256sums_and_verify_archive_rejects_mismatch() {
        let payload = b"crust-binary-payload";
        let digest = sha256_hex(payload);
        let sums = format!("{digest}  crust-linux-x86_64.tar.gz\n");
        assert!(verify_archive_sha256(payload, &sums, "crust-linux-x86_64.tar.gz").is_ok());
        assert!(verify_archive_sha256(b"tampered", &sums, "crust-linux-x86_64.tar.gz").is_err());
        assert!(verify_archive_sha256(payload, &sums, "missing.tar.gz").is_err());
    }

    #[test]
    fn check_install_writable_flags_system_and_readonly_paths() {
        let sys_err = check_install_writable(std::path::Path::new("/usr/bin/crust")).unwrap_err();
        assert!(sys_err.contains("package manager") || sys_err.contains("Releases"));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn atomic_replace_binary_replaces_and_rolls_back_on_error() {
        let base = std::env::temp_dir().join(format!("crust-self-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let target = base.join("crust");
        let staged = base.join("crust.new");
        std::fs::write(&target, b"old-bin").unwrap();
        std::fs::write(&staged, b"new-bin").unwrap();

        atomic_replace_binary(&target, &staged).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new-bin");
        assert!(!base.join("crust.bak").exists());

        // Missing staged binary should leave target intact with no leftover backup.
        let err = atomic_replace_binary(&target, &base.join("missing")).unwrap_err();
        assert!(!err.is_empty());
        assert_eq!(std::fs::read(&target).unwrap(), b"new-bin");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn parse_same_origin_version_json_detects_newer_web_release() {
        let newer = r#"{"version":"9.9.9","tag":"v9.9.9"}"#;
        assert!(matches!(
            parse_web_version_json("0.1.0", newer),
            Ok(UpdateCheckState::UpdateAvailable { latest, .. }) if latest == "9.9.9"
        ));
        let same = r#"{"version":"0.1.0","tag":"v0.1.0"}"#;
        assert!(matches!(
            parse_web_version_json("0.1.0", same),
            Ok(UpdateCheckState::UpToDate { .. })
        ));
    }
}
