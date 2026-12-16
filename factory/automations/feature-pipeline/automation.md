---
name: Feature Pipeline
description: Walks issues labeled feature-pipeline through guarded Crust board stages.
triggers:
  - type: github_issue
    events:
      - labeled
    label: feature-pipeline
blueprint:
  start: triage
---

When a GitHub issue receives the `feature-pipeline` label in `LesserLasagna/Crust`:
1. `.github/workflows/feature-pipeline.yml` runs `board-intake` (`scripts/feature-pipeline sync-labels`
   and `scripts/feature-pipeline start <issue>`) to assign `stage:triage` and post
   the structured board checklist comment.
2. When `FACTORY_API_KEY` is configured as a repository secret and the triggering actor has
   `admin` or `write` repository permission (or via `workflow_dispatch`), the `droid-pipeline`
   job runs `scripts/run-droid-pipeline` (`droid exec --auto high`) to advance the issue
   through `spec -> implement -> score -> handoff`, run `just gate`, archive the OpenSpec
   change, push a feature branch, and open a PR for maintainer review and merge
   (ready for review by default when the gate and scorers pass cleanly; Draft only when
   unresolved uncertainty must be flagged for the maintainer).
   - If `FACTORY_API_KEY` is unset, `droid-pipeline` emits a notice and skips cleanly.
   - Optionally configure `PIPELINE_GH_TOKEN` if PRs opened by the workflow should
     automatically trigger downstream PR CI workflows (`GITHUB_TOKEN` suppresses recursive
     `pull_request` events by GitHub Actions design).
3. Advance issues locally through `triage -> spec -> implement -> score -> handoff -> done`
   via `scripts/feature-pipeline advance <issue> --to <stage>` (or `run`):
   - `spec -> implement`: guarded by `scripts/factory-intake <slug>`.
   - `implement -> score`: guarded by `scripts/in-container --no-fetch just gate`.
   - `score -> implement`: revision loop-back requiring `--reason`.
   - `score -> handoff`: requires `--code-score >= 0.8` and `--spec-score >= 0.8`.
   - `handoff -> done`: guarded by `scripts/openspec validate --all --strict --no-interactive`.
   - `<non-done> -> blocked` and `blocked -> <stage>`: requires `--reason` to
     block and re-checks target stage guards when unblocking.
4. Process work items strictly serially (`board.maxInFlight: 1` in
   `factory/factory.yaml`): drive one `feature-pipeline` item all the way
   through `stage:handoff -> stage:done`, independent review
   (`docs/code-review.md`), PR merge, and issue close (`factory/stages/handoff.md`)
   before starting the next item.
5. Set `FACTORY_PROJECT_NUMBER=4` when syncing issues to GitHub Project #4.
