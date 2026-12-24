# error-insight Specification

## Purpose

Defines how Sentry error groups become tracked GitHub work: one content-free issue per group, labelled for triage, linked back to Sentry, and updated instead of duplicated when the group receives more events.

## Requirements

### Requirement: Sentry Error Groups Open GitHub Issues
`scripts/sentry-issues` SHALL open exactly one GitHub issue, labelled `type: bug` and `needs-triage`, for each unresolved Sentry error group of the configured project seen within the lookback window that no issue tracks yet, and `.github/workflows/sentry-issues.yml` MUST run it hourly and on manual dispatch when Sentry is configured, skipping with a notice otherwise.

#### Scenario: New error group opens an issue
- GIVEN an unresolved Sentry error group `101` that no GitHub issue tracks
- WHEN `scripts/sentry-issues` runs
- THEN it opens one issue titled `bug: Sentry error group CRUST-101` with labels `type: bug` and `needs-triage` and the marker `<!-- sentry-issue: 101 -->`

#### Scenario: Unconfigured repository skips cleanly
- GIVEN `SENTRY_AUTH_TOKEN`, `SENTRY_ORG` or `SENTRY_PROJECT` is unset
- WHEN the scheduled workflow runs
- THEN it emits a notice and changes no issue, and the script alone exits `2` without sending a request

### Requirement: Content-Free Issue Bodies
Each issue SHALL link to the Sentry group and its latest event and MUST contain only validated identifiers, level, event count, and first and last seen timestamps; Sentry titles, culprits, messages, metadata, permalinks, users and event payloads MUST NOT be copied, so no user path or document data reaches GitHub.

#### Scenario: Private path in Sentry data stays out of GitHub
- GIVEN a Sentry group whose title, culprit, metadata and latest event contain `/home/alice/secret-drawing.png`
- WHEN `scripts/sentry-issues` opens its issue
- THEN the issue links `{base}/organizations/{org}/issues/{id}/` and the latest event page, and no text passed to GitHub contains the path

#### Scenario: Malformed fields are replaced
- GIVEN a group with a non-numeric id and another whose short id, level, count and timestamps fail validation
- WHEN the sync runs
- THEN the first group is skipped and the second issue uses `SENTRY-<id>` and `unknown` placeholders

### Requirement: Duplicate Events Update the Existing Issue
When a group already has an issue carrying its marker authored by an `OWNER`, `MEMBER`, `COLLABORATOR`, or `github-actions[bot]`, the sync SHALL update that issue's body instead of opening another, MUST ignore markers from untrusted authors (such as `NONE`, `FIRST_TIME_CONTRIBUTOR`, or `CONTRIBUTOR`), MUST leave it untouched when nothing changed, and MUST reopen a closed issue only when the group was last seen after the issue was closed.

#### Scenario: Further events update the same issue
- GIVEN issue `#1` authored by `OWNER`, `MEMBER`, `COLLABORATOR`, or `github-actions[bot]` tracks Sentry group `101` with 3 events
- WHEN the group reaches 7 events and the sync runs
- THEN issue `#1` shows 7 events and no new issue is opened

#### Scenario: Untrusted author markers are ignored
- GIVEN an issue carrying `<!-- sentry-issue: 101 -->` whose author has `author_association` `NONE`, `FIRST_TIME_CONTRIBUTOR`, `CONTRIBUTOR`, or missing metadata and is not `github-actions[bot]`
- WHEN `scripts/sentry-issues` runs for group `101`
- THEN the untrusted issue is neither edited nor reopened, and the sync opens or updates a trusted issue instead

#### Scenario: Regression reopens a closed issue
- GIVEN issue `#1` for group `101` was closed at `2026-12-16T11:00:00Z`
- WHEN the group is last seen at `2026-12-16T12:30:00Z` and the sync runs
- THEN issue `#1` is reopened once, while a last seen before the close leaves it closed

## Surface Parity

- `internal-only:` sync script (`scripts/sentry-issues`), GitHub Actions workflow (`.github/workflows/sentry-issues.yml`), and offline test suite (`scripts/test-sentry-issues`); exposes no runtime Desktop GUI (`crust-app`), WebAssembly (`wasm32`), CLI (`crust-cli`), OpenAPI (`openapi/crust-api.yaml`), or MCP (`crust-mcp`) behavior.
