# Delta Specification: Verify Author Association on Sentry Marker Matching (`#170`)

## MODIFIED Requirements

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

## ADDED Requirements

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
