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
When a group already has an issue carrying its marker authored by `github-actions[bot]` or an `OWNER`/`MEMBER`/`COLLABORATOR` with effective `admin`, `maintain`, or `write` permission, the sync SHALL update that issue instead of opening another, MUST ignore markers from untrusted or non-write authors, MUST fail if permission lookup fails, MUST leave it untouched when unchanged, and MUST reopen a closed issue only when last seen after it closed.

#### Scenario: Further events update the same issue
- GIVEN issue `#1` authored by `github-actions[bot]` or an `OWNER`/`MEMBER`/`COLLABORATOR` with effective `admin`/`maintain`/`write` permission tracks Sentry group `101` with 3 events
- WHEN the group reaches 7 events and the sync runs
- THEN issue `#1` shows 7 events and no new issue is opened

#### Scenario: Untrusted author markers are ignored
- GIVEN an issue carrying `<!-- sentry-issue: 101 -->` whose author is not `github-actions[bot]` and either lacks trusted `author_association` (`NONE`, `FIRST_TIME_CONTRIBUTOR`, `CONTRIBUTOR`, missing), lacks a valid login, or lacks `admin`/`maintain`/`write` repository permission (e.g., a read-only org `MEMBER`)
- WHEN `scripts/sentry-issues` runs for group `101`
- THEN the untrusted or non-write issue is neither edited nor reopened, and the sync opens or updates a trusted issue instead (failing closed without opening a duplicate if permission lookup fails)

#### Scenario: Regression reopens a closed issue
- GIVEN issue `#1` for group `101` was closed at `2026-12-16T11:00:00Z`
- WHEN the group is last seen at `2026-12-16T12:30:00Z` and the sync runs
- THEN issue `#1` is reopened once, while a last seen before the close leaves it closed

### Requirement: Supported Creator Identity Before Opening Issues
Before opening a new GitHub issue in non-dry-run mode, `scripts/sentry-issues` SHALL verify the `GH_TOKEN` creator is `github-actions[bot]` (or the Actions `GITHUB_TOKEN` when `GITHUB_ACTIONS=true` and `GET /user` returns HTTP 403) or a user with `admin`, `maintain`, or `write` permission on the repository, and MUST fail without creating issues for custom GitHub App tokens or lower-privileged users.

#### Scenario: Custom GitHub App token outside Actions is rejected before creation
- GIVEN `scripts/sentry-issues` runs without `GITHUB_ACTIONS=true` using a token where `GET /user` returns HTTP 403 or a custom bot login
- WHEN an unresolved Sentry group has no trusted tracking issue yet
- THEN the sync exits `1` with an error explaining supported credentials and creates no GitHub issue

#### Scenario: User token with write permission is allowed and read-only user is rejected
- GIVEN `GH_TOKEN` resolves via `GET /user` to a login whose repository permission is `write`, `maintain`, or `admin` versus `triage`, `read`, `none`, or lookup failure
- WHEN `scripts/sentry-issues` would open a new issue
- THEN the privileged user opens the issue normally, while the lower-privileged or unverifiable user exits `1` without creating an issue

## Surface Parity

- `internal-only:` sync script (`scripts/sentry-issues`), GitHub Actions workflow (`.github/workflows/sentry-issues.yml`), and offline test suite (`scripts/test-sentry-issues`); exposes no runtime Desktop GUI (`crust-app`), WebAssembly (`wasm32`), CLI (`crust-cli`), OpenAPI (`openapi/crust-api.yaml`), or MCP (`crust-mcp`) behavior.
