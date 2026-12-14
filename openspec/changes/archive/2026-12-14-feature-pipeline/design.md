# Design: End-to-End Feature Pipeline (`feature-pipeline`)

## Architecture

The pipeline pairs a deterministic bash CLI (`scripts/feature-pipeline`) with a
GitHub Actions event/CI workflow (`.github/workflows/feature-pipeline.yml`) and
the Open Factory Spec manifest (`factory/factory.yaml`).

### Board Stage Model

Every tracked issue carries the trigger label `feature-pipeline` plus **at most
one** active `stage:*` label:
- `stage:triage` (`#a7a1db`)
- `stage:spec` (`#fee484`)
- `stage:implement` (`#7cabcc`)
- `stage:score` (`#9184d9`)
- `stage:handoff` (`#ffa44e`)
- `stage:done` (`#e1e49e`)
- `stage:blocked` (`#ff7a73`)

Valid transitions:
- `triage -> spec` (never `triage -> implement`)
- `spec -> implement` (requires `scripts/factory-intake <slug>` exit 0)
- `implement -> score` (requires `just gate` / `FACTORY_GATE_CMD` exit 0)
- `score -> implement` (revision loop-back; requires `--reason`)
- `score -> handoff` (requires `--code-score >= 0.8` and `--spec-score >= 0.8`)
- `handoff -> done` (requires `openspec validate --all --strict --no-interactive` exit 0)
- `<any non-done> -> blocked` (requires `--reason`)
- `blocked -> <triage|spec|implement|score|handoff>` (applies target guard)

### `scripts/feature-pipeline` CLI Contract

Subcommands:
- `sync-labels [--repo OWNER/NAME]` — idempotently creates `feature-pipeline` and
  all 7 `stage:*` labels using `gh label create --force`.
- `start <issue> [--slug SLUG] [--wi WI-NNN] [--apply-label] [--scaffold] [--repo OWNER/NAME]` —
  verifies issue exists, optionally applies `feature-pipeline`, sets
  `stage:triage` if no `stage:*` label is present, optionally scaffolds
  `factory/work-items/<WI>-<slug>.md` + `openspec/changes/<slug>/`, posts the
  structured board checklist comment, and optionally links Project #4
  (`FACTORY_PROJECT_NUMBER`).
- `status <issue> [--repo OWNER/NAME]` — prints current stage, slug/metadata, and
  labels on stdout.
- `advance <issue> --to <stage> [--slug SLUG] [--reason TEXT] [--code-score N] [--spec-score N] [--repo OWNER/NAME]` —
  reads current `stage:*` label, validates the transition and mechanical guard,
  atomically removes old `stage:*` label(s) and applies `stage:<to>`, posts a
  terse transition comment (NO AI attribution), and syncs Project #4 if enabled.
- `run <issue> --slug <slug> [--wi WI-NNN] [--code-score N] [--spec-score N] [--repo OWNER/NAME]` —
  convenience driver verifying guards end-to-end across remaining stages when
  running automated/local pipeline runs.

Environment overrides (for deterministic offline testing in `scripts/test-feature-pipeline`):
- `FACTORY_GH_BIN` (defaults to `gh`)
- `FACTORY_INTAKE_BIN` (defaults to `scripts/factory-intake`)
- `FACTORY_GATE_CMD` (defaults to `scripts/in-container --no-fetch just gate`)
- `FACTORY_OPENSPEC_BIN` (defaults to `scripts/openspec`)
- `FACTORY_REPO` (defaults to `LesserLasagna/Crust`)
- `FACTORY_PROJECT_NUMBER` (optional, e.g. `4`; non-fatal if skipped/unset)
- `FACTORY_WORKTREE` (defaults to repo root)

All scripts follow `.editorconfig` (2-space indent, LF), `shellcheck -x`, and
contain zero AI attribution in any generated comments or files.

### CI Workflow (`.github/workflows/feature-pipeline.yml`)

Two jobs (passing `actionlint` cleanly):
1. `test-pipeline`: runs on `push` (`branches: [main]`) and `pull_request`;
   executes `scripts/test-feature-pipeline` (verifying `feature-pipeline` CLI
   offline without requiring network or GH tokens).
2. `board-intake`: runs on `issues: [labeled]` when
   `github.event.label.name == 'feature-pipeline'` (and `workflow_dispatch` with
   `issue_number`); uses `GITHUB_TOKEN` (`issues: write`) to run
   `scripts/feature-pipeline sync-labels` and `scripts/feature-pipeline start`.
