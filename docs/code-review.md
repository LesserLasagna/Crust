# Code review

Every pull request gets automated review before a maintainer reads it. This
page says what each reviewer does, how to read what it posts, and how to
answer it. `AGENTS.md` holds the short rule: answer every review comment.

## The reviewers

| Reviewer | Workflow | When it runs | What it posts |
| --- | --- | --- | --- |
| Droid review | [droid-review.yml](../.github/workflows/droid-review.yml) | A non-draft pull request is opened, updated, reopened, or marked ready for review | Inline comments on the diff and a summary review, plus security findings |
| Risk checklist | [pr-review.yml](../.github/workflows/pr-review.yml) | A pull request is opened, updated, reopened, or marked ready for review | A checklist in the Actions job summary, plus a pull request comment when the token can write |
| `@droid` | [droid.yml](../.github/workflows/droid.yml) | A comment, review, or pull request body mentions `@droid` | A reply, or commits when asked to change code |
| CodeQL | [codeql.yml](../.github/workflows/codeql.yml) | Pushes to `main` and pull requests | Code scanning alerts on the pull request |
| The gate | [gate.yml](../.github/workflows/gate.yml) | Pushes to `main` and pull requests | A status check running the same `just gate` you run locally |

Droid review runs again on every push to a ready pull request. Each new head
invalidates old factory delivery evidence. Edited events also force fresh full
code and security review, including same-head base retargets. The workflow checks
out the pinned upstream action and applies a bounded compatibility patch because
that release otherwise remembers only the head and can reuse an identical diff.
The shared patch script (`scripts/patch-droid-retarget`) checks its source
anchors and fails closed if they change. In `droid-review.yml`, the credentialed
review job runs the helper from the trusted base checkout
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
and bump the pinned SHA in a follow-up pull request. You can also run the same
patch and check commands locally against a checkout of the pinned action.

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

Ordinary workflow failures (such as a failed checkout, API error, usage quota
exhaustion, or timeout) fail the `Droid Auto Review` job instead of finishing
green, and a clean skip is not an approval. When Droid skips or fails solely on
usage quota/availability:

1. Inspect the failed run log to confirm it is not a repository or security
   issue, while still fixing any unrelated workflow errors normally.
2. Run an independent reviewer agent or harness along both the repo standards
   (`AGENTS.md`, this file) and the originating spec (issue, OpenSpec, work
   item).
3. Fix every valid finding with `just gate` green, confirm all other CI checks
   pass, and post a concise review summary comment on the pull request before
   merging (never self-approve without an independent review).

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
