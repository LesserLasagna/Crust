# Design: Issue Label Taxonomy Policy (`issue-label-policy`)

## CLI Addition (`scripts/feature-pipeline`)

Add subcommand `audit-labels`:
```text
scripts/feature-pipeline audit-labels [<issue> | --all] [--state open|all] [--repo OWNER/NAME]
```

Validation rules per issue:
1. Count labels matching `type: feature|bug|chore|docs|incident` -> must equal `1`.
2. Count labels matching `area: core|io|ui|ci|deps|telemetry` -> must be `>= 1`.
3. Count priority labels (`P0|P1|P2|P3`) and `needs-triage`:
   - Either `priority_count == 1 && needs_triage == 0`, OR `priority_count == 0 && needs_triage == 1`.
   - Any other combination (0 of both, multiple `P*`, or both `P*` and `needs-triage`) is reported as a violation.
4. For `--all`, invoke `gh issue list --repo "$repo" --state "$state" --limit 200 --json number,labels` and inspect every returned issue so the full violation summary appears in one pass before exiting `1`.

## CI Addition (`.github/workflows/feature-pipeline.yml`)

- Expand `on.issues.types` from `[labeled]` to `[opened, labeled, unlabeled]`.
- Keep `board-intake` strictly gated on:
  `(github.event_name == 'issues' && github.event.action == 'labeled' && github.event.label.name == 'feature-pipeline') || github.event_name == 'workflow_dispatch'`.
- Add `label-policy` job running on `github.event_name == 'issues'` (`permissions: { issues: read, contents: read }`) executing:
  `scripts/feature-pipeline audit-labels "$ISSUE_NUMBER" --repo "$FACTORY_REPO"`.

## Offline Tests (`scripts/test-feature-pipeline`)

Extend stubbed `gh` in `scripts/test-feature-pipeline` to support `gh issue list --repo ... --state ... --limit ... --json number,labels` and test:
- compliant `P*` issue and compliant `needs-triage` issue pass,
- missing `type:*`, duplicate `type:*`, missing `area:*`, missing priority/`needs-triage`, and conflicting `P1` + `needs-triage` fail with exit `1`,
- `--all --state all` audits multiple issues cleanly.
