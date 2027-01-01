# Code review

Every pull request gets automated review before a maintainer reads it. This
page says what each reviewer does, how to read what it posts, and how to
answer it. `AGENTS.md` holds the short rule: answer every review comment.

## The reviewers

| Reviewer | Workflow | When it runs | What it posts |
| --- | --- | --- | --- |
| Droid review | [droid-review.yml](../.github/workflows/droid-review.yml) | A non-draft pull request is opened, edited, reopened, marked ready for review, or updated (`synchronize`) | Inline comments on the diff and a summary review, plus security findings |
| Risk checklist | [pr-review.yml](../.github/workflows/pr-review.yml) | A pull request is opened, updated, reopened, or marked ready for review | A checklist in the Actions job summary, plus a pull request comment when the token can write |
| `@droid` | [droid.yml](../.github/workflows/droid.yml) | A comment, review, or pull request body mentions `@droid` | A reply, or commits when asked to change code |
| CodeQL | [codeql.yml](../.github/workflows/codeql.yml) | Pushes to `main` and pull requests | Code scanning alerts on the pull request |
| The gate | [gate.yml](../.github/workflows/gate.yml) | Pushes to `main` and pull requests | A status check running the same `just gate` you run locally |

Droid review runs on every push to a ready pull request (`synchronize`), with
`cancel-in-progress: true` so newer pushes cancel stale runs and review the
final head. Each new head invalidates old factory delivery evidence. Edited
events also force fresh full code and security review, including same-head base
retargets. The workflow checks out the pinned upstream action and applies a
bounded compatibility patch because that release otherwise remembers only the
head, can reuse an identical diff, and omits `securityReviewedHead` on combined
automatic security reviews. The shared patch script
(`scripts/patch-droid-retarget`) checks its source anchors and fails closed if
they change. In `droid-review.yml`, the credentialed review job runs the helper
from the trusted base checkout with `python3 -I`
(`.reports/review-base/scripts/patch-droid-retarget`, with a SHA-256 pinned
bootstrap only while the base branch lacks it). CI (`verify-droid-retarget` in
[feature-pipeline.yml](../.github/workflows/feature-pipeline.yml)) checks out
the same pinned commit SHA (verified against `droid-review.yml` via
`scripts/patch-droid-retarget --print-pin`), applies
`scripts/patch-droid-retarget`, runs `node scripts/tests/check_droid_retarget.mjs`,
and runs the upstream Bun test suite with a pinned Bun runtime so any pin or
patch drift fails CI without secrets. On pull requests whose base branch already
carries `scripts/patch-droid-retarget`, `verify-droid-retarget` also verifies
the trusted base helper against the candidate action pin so a combined pin and
helper update cannot break the live reviewer; if a new `Factory-AI/droid-action`
release changes source anchors, land a backward-compatible helper update first
and bump the pinned SHA in a follow-up pull request. All
`Factory-AI/droid-action` references across `.github/workflows/*.yml` (both
`uses:` and `actions/checkout` `repository:`) must share the same 40-character
commit SHA; `cargo xtask check` enforces parity and `.github/dependabot.yml`
ignores `Factory-AI/droid-action` so pins move together. You can also run the
same patch and check commands locally against a checkout of the pinned action.

For an additional manual pass,
comment `@droid review` on the pull request (contributors without repository
write access must ask a maintainer to post the command).

### When Droid review skips

The job finishes green with a notice, and posts nothing, when:

- the pull request is a draft (it runs when you mark it ready);
- `FACTORY_API_KEY` is not configured as a repository secret;
- the pull request comes from a fork or from Dependabot: GitHub gives those
  runs no secrets.

### When Droid is unavailable or skipped

The pinned action defaults to 100 turns for candidate generation but only 40
for validation. Large pull requests can exhaust validation with
`Droid Exec exceeded the maximum of 40 turns`. Our automatic review workflow
sets `review_validator_max_turns: '100'` using the pinned action's supported
input. This keeps deep code review and security review enabled and retains the
60-minute job deadline; it does not hide an exhausted budget or approve a
partial review. See the [action inputs](https://github.com/Factory-AI/droid-action/blob/57bb2e3bbbd607ce18816537b8c00f40ed024b4e/action.yml)
and [Factory review configuration](https://docs.factory.com/automations/code-review-ci#configuration).

If the larger budget still runs out, follow the mandatory **Claude Code**
review fallback below. A failed, skipped, or partial review is not an approval.

Every pull request MUST have a completed review from either **Droid**
(`Droid Auto Review` / `@droid review`) or **Claude Code** (`claude` CLI or
Claude Code review) on its final head commit before merge. Ordinary workflow
failures (such as a failed checkout, API error, usage quota or turn-budget
exhaustion, or timeout) fail the `Droid Auto Review` job instead of finishing
green, and a clean skip or generic subagent review alone is not an approval.
When `ANTHROPIC_API_KEY` is configured as a repository secret, [droid-review.yml](../.github/workflows/droid-review.yml) automatically invokes [scripts/claude-review](../scripts/claude-review) as a read-only **Claude Code** fallback whenever Droid skips or fails (such as `usage_limit`), posting the structured Standards and Spec review summary directly on the pull request. If `ANTHROPIC_API_KEY` is absent, the workflow emits a clear `::notice::` and still fails whenever Droid failed.

When Droid skips or fails without an automated fallback completion:

1. Inspect the failed run log to confirm it is not a repository or security
   issue, while still fixing any unrelated workflow errors normally.
2. Run a read-only **Claude Code** review (`claude` CLI or Claude Code review)
   along both the repo standards (`AGENTS.md`, this file) and the originating
   spec (issue, OpenSpec, work item) against the final PR diff.
3. Fix every valid finding with `just gate` green, confirm all other CI checks
   pass, and post a concise Claude Code review summary comment on the pull
   request before merging (never merge without a completed Droid or Claude Code
   review on the final head).

### Local In Review Claude Opus `/lean-review` and comment check

When an item is in `In Review` with an open PR and the local `claude` CLI is
available, run:

```sh
just lean-review <pr>        # runs scripts/pr-lean-review <pr>
just check-pr-comments <pr>  # runs scripts/check-pr-comments <pr>
```

- `scripts/pr-lean-review` fetches the exact PR diff from GitHub, runs read-only
  Claude Opus (`--model opus --permission-mode plan --tools "" --strict-mcp-config
  --mcp-config '{"mcpServers":{}}' --setting-sources user`) in an empty
  temporary directory with `GH_TOKEN`, `GITHUB_TOKEN`, `PIPELINE_GH_TOKEN`, and
  `FACTORY_API_KEY` stripped, then posts a header-line marker comment
  (`<!-- crust-lean-review:v1 head=<sha> base=<base> status=<clean|findings> -->`)
  without AI attribution. Because the full diff is embedded in the prompt,
  `--tools ""` and `--strict-mcp-config` disable all built-in tools and MCP
  servers, preventing diff prompt injections from reading local files or
  running shell/`gh` commands, while empty cwd isolates from candidate hooks and
  project `.mcp.json` (`--setting-sources user` retains operator `~/.claude`
  auth). If `claude` is unavailable it skips
  with exit `0` (pass `--require-claude` to exit `2`). Already-reviewed
  `(head, base)` comparisons skip unless `--force` is given; legacy base-less
  markers never suppress a new comparison.
- `scripts/check-pr-comments` validates GraphQL `reviewThreads` with the shared
  bounded validator, checks `reviewDecision`, and trusts only header-line
  markers from `OWNER`/`MEMBER`/`COLLABORATOR` authors (plus trusted bot
  metadata headers for `Claude Automated Review (Fallback)`), failing closed on
  pagination overflow (`>= 100`). Any trusted `findings` verdict for the
  current head (including from an older base after `main` moves or a legacy
  base-less marker) stays blocking until a later exact `(head, base)` `clean`
  verdict or a later head-scoped
  `<!-- crust-review-addressed:v1 head=<sha> -->` comment on line 1 (which
  acknowledges earlier lean-review and fallback findings for that head).
  `--require-lean-review` requires an exact `(head, base)` marker. A later
  clean fallback review on the same head clears an earlier blocking fallback.
  `scripts/check-pr-comments` exits `0` only when zero unresolved threads, no
  `CHANGES_REQUESTED`, and no unaddressed current-head findings remain.
- `scripts/factorylib/delivery.py` enforces the same
  `crust-lean-review:v1` guard before atomic merge, and routes trusted
  unaddressed `lean-review` `status=findings` comments on `implementation`
  factory-delivery PRs through the shared bounded `attempts.revision` budget
  as untrusted review data (metadata PRs and the final pre-merge TOCTOU guard
  still fail closed without auto-revision).

### Automated `In Review` PR processing

`scripts/process-in-review` (`scripts/feature-pipeline process-in-review` or
`just process-in-review`) automates the `In Review` stage while preserving
all trust and merge boundaries:

```sh
just process-in-review --all --dry-run   # preview actions without mutating
just process-in-review --all             # process all Project #4 In Review PRs
just process-in-review 42 --no-merge     # review/triage PR #42 without merging
```

- Discovers same-repository PRs in Project `#4` `In Review` (including
  `OPEN` PRs, `MERGED` PRs, `OPEN` PRs linked to `OPEN` issues, and historical
  `MERGED` closing PRs only for `CLOSED` issues so reopened `OPEN` issues are
  never marked `Done`), failing closed on pagination truncation.
- Verifies maintainer repository permission (`admin`, `maintain`, or `write`)
  and validates Project `#4` readability before any mutation (unless
  `--dry-run`).
- Defers PRs carrying `<!-- crust-factory-delivery:v1 issue=<N> kind=... -->`
  as `delegated_factory` so the two-PR `delivery.py` contract is never broken.
- Runs `scripts/pr-lean-review` on heads lacking an exact `(head, base)`
  review (skipping gracefully when local `claude` is absent unless
  `--require-lean-review` is set, which passes `--require-claude`).
- For PRs strictly authored by verified `Bot` login `app/dependabot` /
  `dependabot[bot]`, revalidates green CI and posts an idempotent
  `<!-- crust-dependabot-review:v1 head=<sha> -->` `@droid review` comment
  (never via `pull_request_target`), authenticates triggered completions
  against default-branch `droid.yml`, and posts at most one
  `<!-- crust-dependabot-rebase:v1 head=<sha> base=<base> -->`
  `@dependabot rebase` comment per pair (capped at `3`) when conflicting.
- For non-Dependabot conflicts, posts one
  `<!-- crust-in-review-conflict:v1 head=<sha> base=<base> -->` notice per
  head without force-pushing `main`.
- Authenticates Claude fallback approvals against the latest matching
  succeeded `droid-review.yml` run (`Run Claude Code Review Fallback` step)
  bound to the exact PR, head, exact base or verified `main` ancestor base
  (via GitHub compare ancestry and workflow-file parity), and matching step
  timestamp window. Never merges with unresolved threads,
  `CHANGES_REQUESTED`, failing/pending required CI checks, missing/pending
  Droid review without authenticated fallback, or unaddressed findings
  (bounded `--revision-cmd` dispatches Droid and lean-review findings under a
  per-PR lock, reserving its attempt marker fail-closed before invoking the
  reviser with untrusted JSON on stdin).
- Re-checks live PR metadata, later thread readback (`state`/`head`/`base`),
  CI, authenticated review provenance, and comments immediately before
  `gh pr merge --squash --delete-branch --match-head-commit <head>`, updates
  Project `#4` `Status = Done` on both the PR and linked closing issue(s) with
  readback verification, and prunes `.crust-in-review-pr`-marked temp worktrees
  (when `--worktree-root` is passed) plus unused local per-run Docker cache
  volumes.

## Reading Droid comments

- **Inline comments** sit on the lines they are about. Each names one
  problem: what is wrong, why, and usually a suggested fix. Droid reports
  only issues it has high confidence in, so treat each one as a real
  finding until you have shown otherwise.
- **The summary review** lists what was checked and any finding that does not
  belong to a single line.
- **Security findings** come from the security pass (`automatic_security_review`)
  and name the risk, such as injection, token exposure, or unsafe input
  handling. Treat them as blocking until resolved.
- **Suggested changes** use GitHub's suggestion blocks. Apply them from the
  web UI only after you check them; the gate still has to pass.

The risk checklist is different: it is a deterministic list built from the
changed paths, not a review of the code. Work through each item and say in
the pull request description how you covered it.

## Responding

Answer every comment, human or bot, before asking for merge:

1. **It is right**: fix it in a new commit (Conventional Commits, as in
   `AGENTS.md`), push, and reply with the commit that fixes it. Then resolve
   the thread.
2. **It is wrong or does not apply**: reply with the reason, citing the code,
   test, or spec that shows it. Leave the thread for the maintainer to
   resolve.
3. **It is right but out of scope**: open an issue, reply with its number,
   and resolve the thread.

Do not resolve a thread without a reply, and do not weaken a check to make a
finding go away. To ask Droid a follow-up question about a comment, reply to
it with `@droid` and your question (contributors without repository write access
must ask a maintainer to invoke Droid).

## Trust boundary

No reviewer runs pull-request code with a write token:

- Review workflows trigger on `pull_request`, never `pull_request_target`, so
  a fork or Dependabot pull request gets a read-only token and no secrets.
- Every checkout in a job that can run on `pull_request` sets
  `persist-credentials: false`, so the token never lands in the checked-out
  `.git/config` beside pull-request code.
- The risk checklist reads the file list through the API and checks out
  nothing.

`cargo xtask check` enforces these rules in the gate: it reports a
`workflows` finding for a `pull_request_target` trigger, for a checkout that
persists credentials in a job that can run on `pull_request`, and when no
`pull_request` workflow runs an automatic code review.
