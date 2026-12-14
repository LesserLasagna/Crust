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
1. `.github/workflows/feature-pipeline.yml` runs `scripts/feature-pipeline sync-labels`
   and `scripts/feature-pipeline start <issue>` to assign `stage:triage` and post
   the structured board checklist comment.
2. Advance issues through `triage -> spec -> implement -> score -> handoff -> done`
   via `scripts/feature-pipeline advance <issue> --to <stage>` (or `run`):
   - `spec -> implement`: guarded by `scripts/factory-intake <slug>`.
   - `implement -> score`: guarded by `scripts/in-container --no-fetch just gate`.
   - `score -> implement`: revision loop-back requiring `--reason`.
   - `score -> handoff`: requires `--code-score >= 0.8` and `--spec-score >= 0.8`.
   - `handoff -> done`: guarded by `scripts/openspec validate --all --strict --no-interactive`.
   - `<non-done> -> blocked` and `blocked -> <stage>`: requires `--reason` to
     block and re-checks target stage guards when unblocking.
3. Set `FACTORY_PROJECT_NUMBER=4` when syncing issues to GitHub Project #4.
