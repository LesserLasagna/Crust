# Design: Automated Code Review on Pull Requests (`automated-pr-review`)

## Reviewer

`.github/workflows/droid-review.yml` runs `Factory-AI/droid-action` with
`automatic_review: true` on `pull_request` (`opened`, `reopened`,
`ready_for_review`) for non-draft pull requests. It uses `pull_request`, not
`pull_request_target`, so a fork or Dependabot pull request gets a read-only
token and no secrets; the `FACTORY_API_KEY` probe then skips with a notice.
The checkout sets `persist-credentials: false`, so the write token never lands
in `.git/config` beside pull-request code.

## Gate Check (`crates/xtask/src/workflows.rs`)

Public API:

```rust
/// Reports workflow trust-boundary and automated-review findings.
pub fn check(root: &Path, files: &[PathBuf]) -> io::Result<Vec<Finding>>;
```

Every finding uses check name `workflows`. Inputs are the files under
`.github/workflows/` ending in `.yml` or `.yaml`.

Parsing (line based, std only):

1. Strip comments: a `#` at line start or preceded by whitespace ends the
   line's content (`# v7.0.1` pins, prose comments).
2. Triggers: the value of the top-level `on:` key. Inline scalar
   (`on: push`), inline list (`on: [push, pull_request]`), or a block whose
   entries are the keys (`pull_request:`) or list items (`- pull_request`)
   one indent level below `on:`.
3. Steps: a line whose trimmed text starts with `- ` opens a step at that
   indent; the step ends at the next non-blank line indented at or left of
   the dash.
4. Jobs: the keys one level below the top-level `jobs:`. A job can run on
   `pull_request` unless its job-level `if:` (inline or a block scalar)
   compares `github.event_name ==` and never names `pull_request`; such a
   job (an issue- or dispatch-only job sharing the workflow) may persist a
   push token.

Rules:

| Rule | Finding |
| --- | --- |
| a trigger named `pull_request_target` | `pull_request_target runs with a write token and secrets beside pull-request code; use pull_request` at the trigger line |
| in a `pull_request` workflow, a step using `actions/checkout@` without a `persist-credentials: false` line, inside a job that can run on `pull_request` | `checkout in a pull_request workflow must set persist-credentials: false` at the `uses` line |
| no `pull_request` workflow contains `automatic_review: true` | one finding at `.github/workflows` (no line): `no pull_request workflow runs an automatic code review (automatic_review: true)` |

The third rule applies only when the tree has a `.github/workflows/` file, so
a repository without workflows reports nothing.

`main.rs` adds the check to `check()` and the success line names it.

## Edge Cases and Tests

- Inline scalar, inline list, block map, and block list `on:` forms.
- `pull_request_review` and `pull_request_target` are distinct from
  `pull_request`; a comment that mentions `pull_request_target` is ignored.
- A checkout written `- uses:` and one written after `- name:`; a checkout
  with `persist-credentials: true` or with no `with:` block.
- A checkout without the setting in a non-`pull_request` workflow passes.
- In a `pull_request` workflow, a job whose `if:` names only other events
  (inline or `>-` block) may persist credentials; a job with no `if:`, an
  `if:` naming `pull_request`, or an `if:` using `!=` is checked.
- `automatic_review: true` only in a non-`pull_request` workflow still
  reports the missing reviewer.
- An unreadable workflow file is an error; a tree with no workflows is clean.
- `repository_passes_its_own_checks` proves the real workflows pass.

## Documentation

`docs/code-review.md` covers: the reviewers (risk checklist, Droid review,
`@droid`, CodeQL, the gate), when each runs or skips, how to read a Droid
comment (inline on the diff, a summary, security findings), how to respond
(fix and push, or reply with the reason; resolve the thread; `@droid` for a
follow-up), and the trust model enforced by `cargo xtask check`.
