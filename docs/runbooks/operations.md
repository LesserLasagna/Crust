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
there is no persistent queue to recover. To set up, verify, or rotate the
Sentry project and its DSN, follow the [Sentry project runbook](sentry.md).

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

Analytics rollout can progress from 0 to a small percentage to 100 through
`CRUST_ANALYTICS_PERCENT`, with consent still required. Set it back to 0 for
an immediate operator-controlled kill switch on the next launch.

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
