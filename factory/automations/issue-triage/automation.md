---
name: GitHub Issue Triage
description: Routes newly labeled factory issues into the Crust blueprint starting at triage.
triggers:
  - type: github_issue
    events:
      - opened
      - labeled
    label: factory
blueprint:
  start: triage
---

When a GitHub issue receives the `factory` label in `LesserLasagna/Crust`:
1. Dispatch `foreman` to create or link a `factory/work-items/WI-*.md` entry.
2. Require a strictly validated OpenSpec change (`scripts/factory-intake <change-name>`)
   during `spec` before entering `implement`.
3. Route through `triage -> spec -> implement -> score -> handoff`.
4. Open a pull request or merge onto `main` only after both scorers score `>= 0.8`.
