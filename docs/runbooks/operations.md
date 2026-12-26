# Operations runbook

## Gate failure

1. Open the failing Actions run and identify its first failed step.
2. Download its gate-report artifact. Inspect timings, JUnit, and coverage.
3. Reproduce with `scripts/in-container just gate` at the failing commit.
4. Repair the underlying failure and rerun the gate. Preserve the 90% floor.
5. A missing step is incomplete, not green. Close the failure issue only after
   the required check passes on the repaired revision.

### GHCR 403 when pulling the pinned image

The workflow's `packages: read` permission does not grant cross-repository
access to a private package.

The package owner must open the `rust-devcontainer` package settings,
find **Manage Actions access**, add **Crust**, and grant **Read**.
Alternatively the owner may choose to make the package public.
Rerun the failed workflow after changing access. Do not copy personal tokens
into the workflow or replace the pinned digest with a mutable tag.

## Feature matrix

The [Feature matrix](../../.github/workflows/feature-matrix.yml) workflow runs
`scripts/in-container just hack`
(`cargo hack check --workspace --feature-powerset --all-targets --locked`)
weekly (`cron: "23 6 * * 1"`), on manual `workflow_dispatch`, and on pull requests
that touch `Cargo.toml`, `Cargo.lock`, `crates/**/Cargo.toml`, `justfile`, or the
workflow itself.

To reproduce a failure locally inside the pinned devcontainer:

```sh
scripts/in-container just hack
```

Fix any feature-combination compilation error before adding or changing crate
features in `Cargo.toml`.

## Sentry alerts

Two Sentry metric monitors watch the `crust-desktop` project (#16) in the
`desktop` environment. Each opens a high-priority issue when its condition
holds and resolves it when the value recovers. One alert,
`Crust alert notifications`, is connected to both and posts those issues, and
their resolution, to the Slack channel `#crust-alerts`. All three are defined
in `crates/xtask/src/alerts.rs`, and each monitor's description, which its
issues carry, links its section below. Change them in code and re-apply,
never only in the Sentry UI, or the next apply reverts the change.

Applying them needs Sentry organization access, the project, and the
organization's Slack integration (its id is in the integration's
configuration URL under **Settings > Integrations > Slack**). Run from a
checkout with the toolchain:

```sh
export SENTRY_ORG=<org> SENTRY_SLACK_INTEGRATION_ID=<id>
scripts/sentry-alerts plan
read -rs SENTRY_AUTH_TOKEN && export SENTRY_AUTH_TOKEN
scripts/sentry-alerts apply
```

The token needs the `alerts:write` scope. Apply creates what is missing and
updates what has the same name, so it is safe to rerun. On the tracking
issue, record the ids it printed and a screenshot of the Monitors page, never
the token. Thresholds are starting values: tune them from real baselines in
code. With few opted-in sessions a single crash can cross a threshold, so
check the session and event counts before escalating.

### Crash-free sessions drop

Monitor `Crust crash-free sessions drop`: fewer than 98% of the sessions in
the last hour ended without a crash. Its issue resolves when the rate is back
at 99%.

1. Open a `type: incident` issue with `area: telemetry` and a priority
   (`P0` when the affected release is the recommended download). Link the
   Sentry issue, and post updates there.
2. In Sentry, open **Releases**, filter environment `desktop`, and find the
   release whose crash-free rate dropped. Compare it with the previous one.
3. Open that release's crash events. The `operation` tag names what failed;
   `session_id` groups the events of one launch.
4. Reproduce locally with a release build and that operation, following
   [QA](../qa.md). Never ask users for drawings or paths.
5. If the release caused it, roll back as in
   [Releases and rollback](#releases-and-rollback), then fix through a
   reviewed PR.
6. Close the incident issue once the Sentry issue resolved and the fix
   shipped, naming the cause.

### Error spike

Monitor `Crust error spike`: error events in the last hour are more than
double those in the same hour one day earlier. Its issue resolves when they
are back at or under double.

1. Open a `type: incident` issue with `area: telemetry` and a priority. Link
   the Sentry issue, and post updates there.
2. In Sentry, open **Issues**, filter environment `desktop` and the last hour,
   and break the events down by release and `operation` tag.
3. If one release dominates, treat it as a regression: reproduce it as in
   [Crash-free sessions drop](#crash-free-sessions-drop) and roll back if
   needed.
4. If errors rose across releases, check service status and endpoint
   configuration as in
   [Document or telemetry failures](#document-or-telemetry-failures).
5. If the spike is normal growth or a tiny baseline, raise the threshold in
   `crates/xtask/src/alerts.rs` through a PR and rerun
   `scripts/sentry-alerts apply`.
6. Close the incident issue with the cause and the action taken.

## Document or telemetry failures

Preserve the original PNG before investigating. Reproduce using a disposable
copy and follow [QA](../qa.md). Capture the displayed error locally without
uploading filenames, drawings, or unreviewed logs.

For telemetry errors, set `CRUST_TELEMETRY=0` (or uncheck `Privacy & Telemetry`
in `Edit -> Settings...` and save) and restart. Drawing and saving
must remain usable. Check endpoint configuration, service status, and consent
before re-enabling. The analytics circuit automatically probes after backoff;
there is no persistent queue to recover. To set up, verify, or rotate the
Sentry project and its DSN, follow the [Sentry project runbook](sentry.md).

## Sentry error issue

Issues titled `bug: Sentry error group <short id>` come from
`scripts/sentry-issues` (see [observability](../observability.md)).

1. Open the linked Sentry group and event. Treat anything there as private:
   do not paste stack frames, messages or tags into GitHub.
2. Triage as usual: replace `needs-triage` with a priority and add an area.
3. When the fix ships, close the issue and resolve the group in Sentry. If the
   group gets new events after the close, the sync reopens the issue.
4. If the workflow fails, read its log, then check the token's `event:read`
   scope and the `SENTRY_ORG`/`SENTRY_PROJECT` variables. With the same
   environment, `scripts/sentry-issues --repo OWNER/NAME --dry-run` previews
   the changes without making them. The next successful run repairs any
   issue a failed run left out of date.

## Product analytics (PostHog)

The PostHog project and its dashboard are code: `crates/xtask/src/posthog.rs`
defines them and `scripts/posthog-provision` applies them. UI edits to the
dashboard description or to its managed insights are overwritten on the next
apply; tiles added by hand are kept.

### Provisioning

1. Create a personal API key in PostHog with `project:write`,
   `dashboard:write`, `insight:write` and `organization:read`. Keep it in your
   shell only; never commit it or paste it into an issue.
2. Review the plan with `scripts/posthog-provision plan` (no network).
3. Apply it with `POSTHOG_PERSONAL_API_KEY`, and `POSTHOG_ORG_ID` for a new
   project or `POSTHOG_PROJECT_ID` for an existing one. For an EU project set
   `POSTHOG_API_HOST=https://eu.posthog.com`. Then run
   `scripts/posthog-provision apply`.
4. Apply turns on "Discard client IP data" (`anonymize_ips`) first and stops
   unless PostHog confirms it. It then creates or updates the
   `Crust opt-in usage` dashboard: tool usage (events and sessions per day)
   and the save and open success rates in percent.
5. Copy the project API key from PostHog's project settings into the
   distribution's `CRUST_POSTHOG_KEY`. Before distributing, set the retention
   period and project access described in [privacy](../../PRIVACY.md).

Rerunning apply is safe: it matches the project, dashboard and insights by
name. `just test-posthog` tests the script offline against a fake API.

### Rollout owner and review

`crates/crust-app/src/flags.rs` records, for each rollout flag, the owner who
decides its percentage, the next review date, and the expiry:

| Flag | Variable | Owner | Review | Expires |
| --- | --- | --- | --- | --- |
| `Analytics` | `CRUST_ANALYTICS_PERCENT` | `@LesserLasagna` | 2027-03-31 | 2027-06-30 |

`cargo xtask check`, and so the gate, fails once a review date has passed, so
the review cannot be skipped silently. At each review the owner:

1. Checks the dashboard for save or open success rates below the previous
   release, and confirms no event carries a property beyond those listed in
   [privacy](../../PRIVACY.md).
2. Decides the percentage: rollout progresses from 0 to a small percentage to
   100 through `CRUST_ANALYTICS_PERCENT`, with consent still required. Setting
   it back to 0 is an immediate kill switch on the next launch.
3. Moves `review` forward in a reviewed PR that states the decision, keeping it
   on or before `expires`. At expiry, remove the flag or extend it with a
   reason.

## Releases and rollback

### Continuous deployment on `main`

Every green push to `main` automatically runs [Release](../../.github/workflows/release.yml) as a fan-out/fan-in DAG:

1. `prepare` runs `scripts/release-meta` to derive a deterministic monotonic
   SemVer tag `v<workspace_version>-main.<run_number>.g<short_sha>` from
   `Cargo.toml` and verifies the full gate suite (`kit-drift`, `just gate`,
   `test-posthog`, `test-dev-watch`, `test-release-health`, `test-deploy-web`,
   `test-build-wiki`, `check-spec-first cross-specs`, and strict OpenSpec
   validation).
2. In parallel, `build-native` compiles `crust`, `crust-cli`, and `crust-mcp`
   with `CRUST_RELEASE_TAG` (from `crust_core::version`), asserts `--version`
   on all three binaries, and packages `crust-linux-x86_64.tar.gz`; `build-wasm`
   runs `scripts/build-wasm` (stamping `version.json` and the HTML-escaped
   `<title>Untitled - Crust v<version></title>` in `index.html`), runs the
   headless Playwright smoke test `scripts/e2e-wasm-smoke.mjs` (zero
   console/page errors, visible `#crust-canvas`, `document.title` matching
   `Untitled - Crust v<version>` from `/version.json`, valid `/version.json`,
   zero outbound non-loopback requests), and packages `crust-web-wasm.tar.gz`.
3. `publish-release` merges both artifacts under one combined `SHA256SUMS`,
   generates changelog notes with `git-cliff`, and idempotently publishes the
   GitHub Release targeting the resolved commit SHA.
4. In parallel post-publish, `deploy-web` invokes
   `.github/workflows/deploy-web.yml` via `workflow_call` (validating bundle
   and live `https://crust.run/version.json` tag match, skipping only with
   `--allow-unconfigured` when Cloudflare credentials are unset), and
   `announce` runs `scripts/release-notify` for Sentry release `crust@<version>`
   and webhook notifications when configured.

### Release cadence

Crust follows a regular **biweekly** release cadence for planned minor and patch
releases (or whenever a planned milestone completes), plus ad-hoc patch releases
for critical regressions or security fixes.

### Cutting a manual release

1. Verify `[workspace.package].version` in `Cargo.toml` matches the target
   `vX.Y.Z` tag (`scripts/release-meta` and `.github/workflows/release.yml`
   enforce an exact match and ignore automated `-main.` tags).
2. Confirm `main` is up to date and passes `scripts/in-container --no-fetch just gate`.
3. Create and push an annotated tag on `main`:
   `git tag -a vX.Y.Z -m "Release vX.Y.Z" && git push origin vX.Y.Z`.
4. Wait for the `Release` workflow to verify the gate, build both artifacts
   (`crust-linux-x86_64.tar.gz`, `crust-web-wasm.tar.gz`, and combined
   `SHA256SUMS`), generate changelog notes with `git-cliff`, and create the
   draft release.
5. Inspect the draft release notes and assets, run the automated and native
   desktop QA checks in [QA](../qa.md), then publish with
   `gh release edit vX.Y.Z --draft=false`.
6. Publishing runs the `release-notify.yml` workflow: it creates Sentry
   release and deploy markers and posts to the release channel when
   configured ([observability](../observability.md#release-notifications)).
   Check its run, then watch the
   [release health dashboard](../dashboards/release-health.json) for the new
   release's crash-free sessions and errors.

The manual tag flow verifies the gate before creating a draft release.
Review its generated changelog and artifact, run desktop QA, then explicitly
publish it. Draft releases are not automatically promoted to stable.

To roll back, mark the bad release as a prerelease or remove it from the
recommended download link, and direct users to the previous verified release.
Revert the faulty source change through a reviewed PR and gate it before a
replacement tag. This desktop app has no automatic updater or remote binary
rollback; installed users must choose which version to run.

### Continuous-delivery release retention

Automated `main` builds create continuous-delivery GitHub Releases and git tags
(`v<version>-main.<run_number>.g<sha7>`). After `publish-release` and
`deploy-web` succeed, [release.yml](../../.github/workflows/release.yml) runs
[prune-cd-releases](../../scripts/prune-cd-releases) to keep only the newest
`CD_RELEASE_KEEP` (default `10`, configurable via repository variable
`CD_RELEASE_KEEP`) published CD releases and delete older CD releases together
with their git tags.

- Manual SemVer releases/tags (`vX.Y.Z`, prereleases), draft releases, the
  current `latest` release, and the tag served at
  `https://crust.run/version.json` are always preserved.
- Preview locally with `scripts/prune-cd-releases --dry-run`.
- If `https://crust.run/version.json` returns HTTP 404 (pre-manifest or
  unconfigured web deploy), pruning logs a notice and proceeds without a live
  tag pin (still protecting newest `N`, `latest`, SemVer, and drafts). Any
  network error or non-404 HTTP status fails closed without deleting anything;
  pass `--skip-live-check` only for deliberate manual maintenance.

### Cloudflare WebAssembly hosting (staging & production)

Each published release containing `crust-web-wasm.tar.gz` promotes through
[deploy-web.yml](../../.github/workflows/deploy-web.yml),
[deploy-web](../../scripts/deploy-web), and `web/cloudflare.config.ts`
(mode-aware Workers Static Assets with `web/_headers`):

1. **`deploy-staging`:** deploys `crust-web-staging` to
   **`https://staging.crust.run`** (`cf deploy --mode staging`), verifies
   the authoritative commit SHA, HTTPS redirects, strict security headers,
   `application/wasm`, and `/version.json`, and captures the archive SHA-256
   digest, per-asset SHA-256 digests, plus resolved staging URL for promotion.
2. **`e2e-staging`:** runs `scripts/e2e-wasm-smoke.mjs --url <staging-url>`
   with exact `EXPECTED_RELEASE_TAG`, `EXPECTED_RELEASE_SHA`, and
   `EXPECTED_ASSET_DIGESTS` (edge headers, live asset digest verification
   against the exact staged archive, canvas mount, `/version.json` match,
   interactive stroke/undo/redo/zoom/grid/Omni Bar/timeline/fill/PNG download
   checks, zero cookies including `Set-Cookie`/`HttpOnly`, zero console/page
   errors, zero non-origin requests or popups/WebSockets). Any failure stops
   promotion before production is touched.
3. **`deploy-prod`:** promotes the exact staging-verified archive (enforcing
   both `--expect-sha` and `--expect-archive-sha256`) to `crust-web` at
   **`https://crust.run`** (`cf deploy --mode production`) and runs post-deploy
   smoke checks.

- **Required GitHub Actions secret:** `CLOUDFLARE_API_TOKEN` with `Workers
  Scripts: Edit`, `Account Settings: Read`, plus `Workers Routes: Edit`,
  `Zone: Read`, and `DNS: Edit` on the `crust.run` zone (staging lives on
  `staging.crust.run` with Bot Fight Mode and JavaScript Detections disabled so
  CI runners are not challenged and zero inline scripts are injected into
  `index.html`).
- **Optional GitHub Actions secret:** `CLOUDFLARE_ACCOUNT_ID` (must never be
  set without `CLOUDFLARE_API_TOKEN`).
- Automatic `release` triggers pass `--allow-unconfigured` so releases before the
  Cloudflare token is provisioned succeed with a workflow notice; manual
  `workflow_dispatch` triggers require `CLOUDFLARE_API_TOKEN` and fail loudly
  when missing or when staging E2E or post-deploy smoke checks fail.
- **Manual deploy from release or local bundle:**
  `scripts/deploy-web --env staging --release vX.Y.Z` (or `--env prod`, or
  `scripts/deploy-web --env staging --dir .reports/wasm-dist --local-auth` after
  `cf auth login`).
- **Rollback & staging-only dispatch:** dispatch
  `.github/workflows/deploy-web.yml` with `target=staging` to test staging
  only, `target=promote` for full staging -> E2E -> prod promotion, or
  `target=prod` with an **explicit** known-good release `tag` for emergency
  production rollback (blank `tag` is rejected on `target=prod`, and
  `allow_legacy_manifest=true` is restricted to `target=prod` so E2E promotion
  cannot be bypassed). During initial cutover from a single-Worker deployment,
  first check `gh release list` for any pre-cutover draft releases and delete
  them (or never publish them via GitHub's `Publish` action, which runs the
  historical workflow from the pre-cutover tag and can bypass staging —
  recreate from a post-cutover tag or promote via `workflow_dispatch` on
  `main`). Then run `target=prod` once with the currently live `crust.run` tag
  to detach `crust.lesserlasagna.com` from `crust-web` before
  `crust-web-staging` attaches it (avoiding Cloudflare custom domain HTTP `409`
  / error `100116`). You can
  also inspect/roll back versions inside `web/` via
  `cf workers deployments list` (`cf cli search "rollback worker"`).

#### Transport security and zero-knowledge privacy

- **Cloudflare TLS settings (`crust.run` zone):** keep SSL/TLS mode on
  **Full (strict)** with **Always Use HTTPS**, **Minimum TLS Version: 1.2**
  (TLS 1.3 enabled), and **Automatic HTTPS Rewrites** enabled on the zone.
- **Hardened response headers (`web/_headers`):** sets
  `Strict-Transport-Security: max-age=31536000; includeSubDomains; preload`,
  `Content-Security-Policy` (`default-src 'self'`, `script-src 'self'
  'wasm-unsafe-eval'` loading external `web/boot.js`, `connect-src 'self'`
  strictly for same-origin WebAssembly asset loading, `frame-ancestors 'none'`,
  `upgrade-insecure-requests`), `Referrer-Policy: no-referrer`,
  `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`,
  `Cross-Origin-Opener-Policy: same-origin`, `Cross-Origin-Resource-Policy:
  same-origin`, and restrictive `Permissions-Policy`.
- **Zero-knowledge guarantee:** `crust-app` on `wasm32` executes 100% locally in
  the browser sandbox (images, edits, undo history, PNG encode/decode, and
  File System Access / download flows never leave the device; `sentry`/`ureq`
  network clients stay gated off `wasm32`, `web/cloudflare.config.ts` declares
  no KV/R2/D1 persistence bindings, and zero cookies or tracking scripts exist).
  `scripts/deploy-web` validates both these static invariants and post-deploy
  HTTP `301`/`308` redirects + security headers on every deploy.

Analytics rollout steps are in
[Rollout owner and review](#rollout-owner-and-review).

### Automated GitHub Wiki (`wiki.yml`)

Pushing documentation or OpenSpec changes to `main` (or dispatching
[Wiki](../../.github/workflows/wiki.yml)) runs [build-wiki](../../scripts/build-wiki)
and publishes generated Markdown pages (`_Sidebar.md`, `Home.md`,
`User-Guide.md`, `Installation-and-Releases.md`,
`FAQ-and-Troubleshooting.md`, and `Contributing-and-Architecture.md`) to
`Crust.wiki.git`:

- **One-time GitHub Wiki bootstrap:** GitHub does not provision `Crust.wiki.git`
  until the Wiki feature is enabled and an initial page (e.g. `Home`) is saved
  once in **Repository -> Wiki -> Create the first page**. Before that first
  page exists, push runs emit a `::notice::` and succeed (`exit 0`), whereas
  manual `workflow_dispatch` runs fail with remediation instructions.
- **Local preview & offline tests:** run `just build-wiki` (writes `.reports/wiki/`)
  and `just test-build-wiki` (`scripts/test-build-wiki`).

## Project board

Every issue and pull request in `LesserLasagna/Crust` should land on the
[Crust project](https://github.com/users/LesserLasagna/projects/4) (Project
`#4`) without anyone adding it. GitHub's built-in project workflows do this,
and they can only be changed in the project settings UI.

### Settings

As the project owner, open Project `#4`, choose **...** then **Workflows**,
and set:

1. **Auto-add to project**: choose the repository `LesserLasagna/Crust`, set
   the filter to `is:issue,pr` (the full filter reads
   `repo:LesserLasagna/Crust is:issue,pr`), then save and turn it on. It adds
   items created or updated after it is on; add older items by hand once.
2. **Item added to project**: set Status to **Todo** and turn it on. Without
   it, auto-added items have no Status and do not show in the Todo column.
3. **Item closed**: set Status to **Done** and turn it on.
4. **Pull request merged**: set Status to **Done** and turn it on.

### Verification

1. Run `just audit-project` with a token that has the `read:project` scope
   (`gh auth refresh -s read:project`). It exits `0` only when the four
   workflows above are on, `1` naming each one that is off or missing, and
   `2` when it cannot read the project. The Actions `GITHUB_TOKEN` cannot read
   a user-owned project, so CI does not run it.
2. The API does not expose the auto-add filter or the Status a workflow sets,
   so confirm those with a test issue: open one in `LesserLasagna/Crust`, check
   that it appears in **Todo** without manual action, close it, and check that
   it moves to **Done**. Delete the test item from the project afterwards.

`scripts/feature-pipeline` still adds the issues it advances when
`FACTORY_PROJECT_NUMBER` is set; with auto-add on, that call is a harmless
duplicate.
