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

For telemetry errors, disable `CRUST_TELEMETRY` and restart. Drawing and saving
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

Every green push to `main` automatically runs [Release](../../.github/workflows/release.yml):

1. `scripts/release-meta` derives a deterministic monotonic SemVer tag
   `v<workspace_version>-main.<run_number>.g<short_sha>` from `Cargo.toml`.
2. The job verifies the full gate suite (`kit-drift`, `just gate`,
   `test-posthog`, `test-dev-watch`, `test-release-health`), builds the Linux
   release binary, and packages `crust-linux-x86_64.tar.gz` plus `SHA256SUMS`.
3. `git-cliff` generates changelog notes for unreleased commits, idempotently
   publishes the GitHub Release targeting the pushed commit, and runs
   `scripts/release-notify` for Sentry release/deploy markers (mapped to the
   compiled `crust@<version>`) and webhook notifications when configured.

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
4. Wait for the `Release` workflow to verify the gate, build the Linux
   artifact (`crust-linux-x86_64.tar.gz` and `SHA256SUMS`), generate changelog
   notes with `git-cliff`, and create the draft release.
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

Analytics rollout steps are in
[Rollout owner and review](#rollout-owner-and-review).

## GitHub wiki

The [wiki](https://github.com/LesserLasagna/Crust/wiki) is generated, never
edited by hand. [wiki](../../.github/workflows/wiki.yml) runs on pushes to
`main` that touch `README.md`, `CONTRIBUTING.md`, `docs/`, `openspec/specs/`
or the wiki tooling, and on manual dispatch from `main`:

1. `scripts/test-wiki` runs the offline generator and publisher tests.
2. `scripts/wiki-generate` builds `Home`, `_Sidebar`, User Guide (Tools &
   Shortcuts), Installation & Releases, FAQ & Troubleshooting, and
   Contributing & Architecture from named sections of those files, rewriting
   relative links to GitHub URLs. A renamed or removed source section fails
   the run instead of publishing a partial page; update the section list in
   the script with the docs.
3. `scripts/wiki-publish` clones `Crust.wiki.git` with the workflow's
   `GITHUB_TOKEN` (sent as an HTTP header, never stored), replaces every page
   with the generated set, and commits and pushes only when something changed.

Pull requests touching the same paths run steps 1 and 2 and upload the pages
as the `wiki-pages` artifact for review; they never publish. Preview locally
with `scripts/wiki-generate /tmp/crust-wiki` and `just test-wiki`.

### One-time bootstrap

GitHub creates the wiki's Git repository only after its first page is saved
in the web UI, so the first publish fails with `cannot clone` until then. As
a repository admin, once:

1. Open **Settings > General > Features** and turn on **Wikis**. Optionally
   turn off **Restrict editing to collaborators only** only if outside edits
   are wanted; they are overwritten by the next publish anyway.
2. Open the **Wiki** tab, choose **Create the first page**, and save the
   default `Home` page unchanged.
3. Run the `wiki` workflow from the **Actions** tab (**Run workflow** on
   `main`). It replaces the placeholder `Home` page and adds the rest.

If a publish later fails, read the run log: `cannot clone` means the wiki was
disabled or never bootstrapped, and a rejected push means the workflow token
lost `contents: write`. Rerun the workflow after fixing either; it is safe to
rerun because an up-to-date wiki makes no commit.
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
