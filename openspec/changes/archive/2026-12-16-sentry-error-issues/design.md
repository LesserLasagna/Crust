# Design: Sentry Errors Become GitHub Issues (`sentry-error-issues`)

## Choice of mechanism

Sentry's GitHub integration can open an issue from an alert rule, but the
issue body is Sentry's rendering of the event (title, culprit, stack frames)
and the repository cannot review or test it. An in-repository script driven by
a scheduled workflow keeps the copied fields to an explicit allow-list that the
gate's shellcheck and an offline test suite cover. It follows the pattern of
`.github/workflows/gate-alert.yml` (find-or-update an issue by a stable key)
and `scripts/feature-pipeline` (bash with an offline stub test suite).

## `scripts/sentry-issues`

```text
scripts/sentry-issues [--repo OWNER/NAME] [--dry-run]
```

Configuration (environment):

| Variable | Rule |
| --- | --- |
| `SENTRY_AUTH_TOKEN` | non-empty; sent only as `Authorization: Bearer` through a pipe (`--header @<(...)`), never on a command line or on disk |
| `SENTRY_ORG`, `SENTRY_PROJECT` | slug `^[a-z0-9][a-z0-9_-]*$` |
| `SENTRY_BASE_URL` | `https://` origin, default `https://sentry.io` |
| `SENTRY_LOOKBACK` | `^[0-9]+[mhdw]$`, default `24h` |
| `--repo` / `GITHUB_REPOSITORY` | `OWNER/NAME` |
| `SENTRY_CURL_BIN`, `SENTRY_GH_BIN` | stub binaries for tests |

Exit status: `0` synced, `1` a Sentry or GitHub call failed (before any
partial change for list failures), `2` usage or configuration error (no
request sent).

Steps:

1. `GET /api/0/organizations/{org}/issues/?project={project}&query=is:unresolved&statsPeriod={lookback}&sort=date&limit=100`,
   following `Link` headers whose `rel="next"` has `results="true"`, at most
   10 pages. A non-array response fails the run.
2. Reduce each group with `jq` to `id` (digits, else the group is skipped),
   `shortId` (`^[A-Z0-9]+(-[A-Z0-9]+)*$`, else `SENTRY-<id>`), `level`
   (`fatal|error|warning|info|debug`, else `unknown`), event count
   (`lifetime.count` or `count`, digits, else `unknown`), and first/last seen
   (ISO 8601, else `unknown`). Groups repeated across pages are kept once.
   No other field is read.
3. List existing issues once (`gh api --paginate repos/{repo}/issues?state=all`),
   ignoring pull requests, and key them by the marker
   `<!-- sentry-issue: <id> -->`; the lowest issue number wins.
4. For each group, `GET /api/0/organizations/{org}/issues/{id}/events/latest/`
   and keep `eventID` only if it is 32 lowercase hex digits; otherwise link the
   `events/latest/` page.
5. Render the body: project, links to
   `{base}/organizations/{org}/issues/{id}/` and its event page, level, event
   count, first and last seen, a note that no payload is copied, a pointer to
   `docs/runbooks/operations.md`, and the marker.
6. No tracked issue: `gh issue create` titled `bug: Sentry error group <shortId>`
   with labels `type: bug` and `needs-triage`. Tracked issue: `gh issue edit`
   the body only when it changed (labels and title stay as triage left them);
   if the issue is closed and the group's last seen is later than `closed_at`,
   `gh issue reopen` with a fixed comment.
7. Print `sentry-issues: N opened, N updated, N reopened, N unchanged, N skipped`.

`--dry-run` prints the intended changes and mutates nothing.

## Workflow `.github/workflows/sentry-issues.yml`

- `schedule` (hourly) and `workflow_dispatch` run job `sync` with
  `issues: write`; a first step skips with a notice unless
  `secrets.SENTRY_AUTH_TOKEN`, `vars.SENTRY_ORG` and `vars.SENTRY_PROJECT` are
  set. Sync runs share one concurrency group without cancellation, so two
  runs cannot both open an issue for one group.
- `push` to `main` and `pull_request`, filtered to the sync's files, run job
  `test` (`scripts/test-sentry-issues`) with read-only permissions.
- Every checkout sets `persist-credentials: false`, satisfying the existing
  `workflows` check in `cargo xtask check`.

## Edge Cases and Tests (`scripts/test-sentry-issues`)

- Missing token, `http://` base URL, invalid org slug: exit 2, no request.
- New group: one issue, both labels, title, group and event links, marker,
  count; the private path in title, culprit, metadata, permalink and event
  payload never reaches `gh`; the token never appears in curl's argv.
- Duplicate events: same issue edited, count updated, no new issue;
  unchanged group: no GitHub call.
- Closed issue: not reopened for older events; reopened once for newer ones
  (fractional-second timestamp).
- Two pages followed; a `results="false"` next page not fetched; a group on
  both pages opens once; a pull request carrying a marker is ignored.
- Non-numeric id skipped; invalid short id, level, count and timestamps
  replaced; failed event lookup falls back to `events/latest/`.
- Sentry list failure, non-array response and GitHub listing failure exit 1
  without changes; `--dry-run` changes nothing.

The Rust workspace is unchanged, so the coverage floor is unaffected.
