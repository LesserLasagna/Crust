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
