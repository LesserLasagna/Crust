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

## Document or telemetry failures

Preserve the original PNG before investigating. Reproduce using a disposable
copy and follow [QA](../qa.md). Capture the displayed error locally without
uploading filenames, drawings, or unreviewed logs.

For telemetry errors, disable `CRUST_TELEMETRY` and restart. Drawing and saving
must remain usable. Check endpoint configuration, service status, and consent
before re-enabling. The analytics circuit automatically probes after backoff;
there is no persistent queue to recover.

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

### Release cadence

Crust follows a regular **biweekly** release cadence for planned minor and patch
releases (or whenever a planned milestone completes), plus ad-hoc patch releases
for critical regressions or security fixes.

### Cutting the next release

1. Verify `[workspace.package].version` in `Cargo.toml` matches the target
   `vX.Y.Z` tag (`.github/workflows/release.yml` enforces an exact match).
2. Confirm `main` is up to date and passes `scripts/in-container --no-fetch just gate`.
3. Create and push an annotated tag on `main`:
   `git tag -a vX.Y.Z -m "Release vX.Y.Z" && git push origin vX.Y.Z`.
4. Wait for the `Draft release` workflow to verify the gate, build the Linux
   artifact (`crust-linux-x86_64.tar.gz` and `SHA256SUMS`), generate changelog
   notes with `git-cliff`, and create the draft release.
5. Inspect the draft release notes and assets, run the automated and native
   desktop QA checks in [QA](../qa.md), then publish with
   `gh release edit vX.Y.Z --draft=false`.

The release workflow verifies the gate before creating a draft release.
Review its generated changelog and artifact, run desktop QA, then explicitly
publish it. Draft releases are not automatically promoted to stable.

To roll back, mark the bad release as a prerelease or remove it from the
recommended download link, and direct users to the previous verified release.
Revert the faulty source change through a reviewed PR and gate it before a
replacement tag. This desktop app has no automatic updater or remote binary
rollback; installed users must choose which version to run.

Analytics rollout steps are in
[Rollout owner and review](#rollout-owner-and-review).
