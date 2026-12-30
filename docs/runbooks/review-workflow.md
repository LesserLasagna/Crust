# Review workflow runbook

How a batch of pull requests on the project board is reviewed, how findings
become comments, and how an architecture review becomes validated backlog
issues. It complements [Code review](../code-review.md), which covers the
automated reviewers, and [CONTRIBUTING.md](../../CONTRIBUTING.md), which owns
issue creation. The agent fleet described here is an operator practice, not
tooling shipped in this repository.

## Review the board's In Review items

Preconditions: `git remote -v` confirms `origin` is the target repository, and
`gh auth status` shows the `project` scope.

1. List the items of project #4:
   `gh project item-list 4 --owner LesserLasagna --limit 500 --format json`.
   The default limit is 30 and a truncated list silently drops items; compare
   `.totalCount` with `.items | length`. Filter on `status` with a null-safe
   `jq` expression, e.g. `(.status // "")`, because some items have no
   `content` or `status`.
2. Items are often issues, not pull requests. Map each item to its pull
   request by (1) the item's `"linked pull requests"` field, (2)
   `gh pr list --state open --json number,title,body,closingIssuesReferences`,
   (3) `Closes #N` text in pull request bodies (formatted ones like
   `**(Closes #N)**` are not parsed by GitHub, so grep the body). Report any
   item with no pull request instead of guessing.
3. Fetch the head of every open pull request mapped from the In Review items
   as a ref, without checking it out:

   ```sh
   git fetch origin pull/<N>/head:refs/remotes/pr/<N>
   ```

   Pull request heads move during a review (agents push to open pull
   requests), so record the head at fetch time with
   `gh pr view <N> --json headRefOid -q .headRefOid`. Save the diff from that
   same fetched ref, not from `gh pr diff`, in the session scratchpad or a temp
   dir outside the repository:

   ```sh
   git diff $(git merge-base origin/<base> refs/remotes/pr/<N>)..refs/remotes/pr/<N>
   ```

4. Measure size with `gh pr view <N> --json changedFiles,additions,deletions`
   and `wc -l` of the saved diff. Above ~800 diff lines or ~10 files, split the
   review by file subset.
5. Review in parallel with read-only reviewers, at most ~6 per pull request:
   breadth (one per file subset for a big diff), depth, adversarial, and tests,
   plus a security lens only when the pull request touches a trust boundary.
   Give each reviewer the diff path, the refs, the head SHA, and
   [AGENTS.md](../../AGENTS.md).
6. Verify every top finding yourself with
   `git show refs/remotes/pr/<N>:<path>`. Mark it CONFIRMED only after
   re-reading the code and the failure scenario; otherwise mark it PLAUSIBLE.
   Drop findings without a concrete failure scenario.
7. Several reviewers rediscover the same defect. Dedupe and say how many found
   it independently. Agreement raises confidence only if every reviewer read
   the final head; reviewers that read the same stale ref count as one
   observation. When reviewers contradict each other (one says safe, another
   unsafe), read the code yourself and report which was right.
8. Immediately before reporting, re-fetch and re-check `headRefOid` and
   whether the pull request is MERGED or CLOSED. If the head moved, name the
   commits that were not reviewed, or refetch and re-review the delta. If it
   merged, re-verify every finding on the merged base
   (`git fetch origin && git show origin/<base>:<path>`); mark fixed ones
   "fixed before merge" and drop them. Never mark a finding CONFIRMED unless
   you read it at the head you report (a lagging ref gives stale CONFIRMED
   verdicts).
9. Report in fixed sections: Recommendation, Summary (with the reviewed SHA of
   each pull request), Findings, Review fleet, Not covered. Say which issues
   each reviewed pull request closes.
10. Security-class findings: this repository is public and has no
    `SECURITY.md` yet, so report them privately to the user; do not file them
    as public issues or comments with exploit detail unless the user decides
    so. If a finding falls in a vulnerability class listed in `SECURITY.md`
    once one exists, do not file it: give the user a short private-report
    summary and offer to re-verify it on the base first.

## Propose fixes and comment

1. Draft fixes per pull request as unified diffs (text only). Re-verify each
   finding first; downgrade or retract the ones that do not hold.
2. Post one comment per pull request. Order findings by severity, mark patches
   as unverified, and list "Checked and dropped" items. Write in English, add
   no AI attribution, and give no exploit recipes on a public repository.
3. Do not push fixes to a pull request branch unless asked. Answer automated
   review threads as described in [Code review](../code-review.md).

## Architecture review

1. Review one area per reviewer (core, app, CLI/MCP/OpenAPI/xtask, factory
   scripts). Weight hot spots from `git log`, apply the deletion test (would
   removing the module concentrate complexity elsewhere, or make it vanish?),
   and return at most five candidates with a strength rating and no interface
   signatures.
2. Check candidates against [architecture](../architecture.md) and the living
   specs under `docs/specs` and `openspec/`, so documented decisions are not
   reported as defects.
3. Keep the report outside the repository and ask which candidates to explore.

## Validate before creating issues

1. For each candidate, verify every `file:line` claim, run the deletion test,
   and search open and closed issues and specs for duplicates. Verdict: CREATE,
   CREATE-WITH-CHANGES, MERGE-INTO, or DROP, with the final title and body.
2. Validators read the merged base, not the pull request head. Expect many
   DROPs (normal, not a failure) and corrections: stale paths, wrong numbers
   (timeouts, retention, line numbers), claims that are documented decisions,
   and the occasional real bug.
3. Summarise the verdicts in one table and get a go before creating anything.

## Create the issues

Follow [CONTRIBUTING.md](../../CONTRIBUTING.md) Step 1; do not use the factory
dispatch skills for plain backlog items. When asked for issues from review
findings, file only findings that survive validation, one issue per root cause
(not per reviewer), and link the pull request.

```sh
gh issue create --repo LesserLasagna/Crust \
  --title "<conventional-commit style title>" \
  --label "P2" --label "type: feature" --label "area: ui" \
  --body-file <path-to-body.md>
scripts/feature-pipeline audit-labels <issue-number>
```

- Set one priority (`P0` to `P3` or `needs-triage`), one `type:` label, and at
  least one `area:` label.
- Do not add the `factory` or `feature-pipeline` label to backlog items; that
  dispatches them (Step 2). A factory ticket is not needed for the backlog.
- Issues join project #4 automatically; check with
  `scripts/feature-pipeline audit-project`.
- Body: Goal, Scope and acceptance criteria, `## Surface Parity`, affected
  components. Say so when the issue depends on an unmerged pull request.
- Write the body to a file; avoid long inline arguments.

## Lessons

- Treat first findings as leads: verification rounds change or retract some.
- Line numbers drift; cite `refs/remotes/pr/<N>` when reading unmerged code.
- Check the repository's documented procedure before reaching for a general
  tool.
