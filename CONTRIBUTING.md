# Contributing to Crust

Welcome! Whether you are a human contributor or pairing with a coding agent, **everyone follows the same engineering contract** defined in [AGENTS.md](AGENTS.md), [openspec/config.yaml](openspec/config.yaml), and [factory/factory.yaml](factory/factory.yaml).

Why? Every pull request—human-written or factory-generated—is held to the exact same Spec-First, Tri-Surface Parity, linting, coverage, and independent-review bars enforced by CI and git hooks.

---

## 1. Quick Start & Local Setup

### Prerequisites

- **Docker** (used to run the pinned `rust-devcontainer` toolchain so host packages never drift)
- **just** (`cargo` tasks and factory helpers)
- **gh** (GitHub CLI for issues, labels, and PRs)

### First-Time Environment Check

Run preflight inside the pinned devcontainer (never install toolchains on the host to work around image checks; report any image mismatch instead):

```sh
scripts/in-container just preflight
```

Install the repository git hooks once per clone:

```sh
scripts/install-hooks
```

- `pre-commit` runs `just check` on what is staged.
- `pre-push` runs `just gate` on each pushed tip.

### Inner Development Loop

| Task | Command | Notes |
| --- | --- | --- |
| Live dev mode (hot reload) | `just dev` | Rebuilds and relaunches `crust` on changes; keeps the current window alive if a compile fails |
| Fast check loop | `scripts/in-container just check` | Runs `fmt`, `taplo`, `typos`, `gitleaks`, `clippy`, `xtask`, and nextest without coverage |
| Full release gate | `scripts/in-container just gate` | Must print `gate: PASSED, every step ran` before any PR is ready to merge |
| WebAssembly build | `scripts/in-container just build-wasm` | Checks/builds `wasm32-unknown-unknown` and packages `wasm-dist` |
| Auto-Wiki check | `scripts/test-build-wiki` | Verifies deterministic generation of all 6 wiki pages |
| Strict OpenSpec validation | `scripts/openspec validate --all --strict --no-interactive` | Validates all living specs and active changes |
| Security advisory check | `scripts/in-container --network just audit` | Runs `cargo deny check advisories` (requires network) |

---

## 2. Queueing Work in the Crust Software Factory

Crust ships work through a declarative software factory ([factory/factory.yaml](factory/factory.yaml)) backed by GitHub Issues, Project `#4`, and [scripts/feature-pipeline](scripts/feature-pipeline).

### Mandatory Issue Label Taxonomy

Every GitHub issue in `LesserLasagna/Crust` is checked on creation and label changes by [.github/workflows/feature-pipeline.yml](.github/workflows/feature-pipeline.yml) (`scripts/feature-pipeline audit-labels`). Issues **must** carry **exactly one Priority**, **exactly one Type**, and **at least one Area** label:

| Category | Required? | Valid Labels | Purpose |
| --- | --- | --- | --- |
| **Priority** | 1 required | `P0`, `P1`, `P2`, `P3`, or `needs-triage` | `P0` drop everything; `P1` next up; `P2` planned; `P3` nice to have |
| **Type** | 1 required | `type: feature`, `type: bug`, `type: chore`, `type: docs`, `type: incident` | Classifies the work item |
| **Area** | >= 1 required | `area: core`, `area: ui`, `area: io`, `area: ci`, `area: deps`, `area: telemetry` | Identifies affected subsystems |
| **Trigger** | Opt-in | `feature-pipeline` | Dispatches the issue into the automated factory pipeline |
| **Stage** | Managed | `stage:triage`, `stage:spec`, `stage:implement`, `stage:score`, `stage:handoff`, `stage:done`, `stage:blocked` | Tracks factory board state (transitions managed and validated by `start` and `advance`) |

> **Important:** Do **not** add the `feature-pipeline` label when filing an unprioritized backlog idea unless you want the automated factory pipeline (`board-intake` + `droid-pipeline`) to pick it up immediately.

### Step 1: Queue a Backlog Issue (No Auto-Run Yet)

File issues using the GitHub forms ([Feature Request](.github/ISSUE_TEMPLATE/feature_request.yml) / [Bug Report](.github/ISSUE_TEMPLATE/bug_report.yml)) or via `gh issue create`:

```sh
gh issue create --repo LesserLasagna/Crust \
  --title "feat(ui): add pixel grid overlay at high zoom" \
  --label "P2" --label "type: feature" --label "area: ui" \
  --body-file /path/to/issue-body.md
```

A strong factory-ready issue body includes:
1. **Goal**: concise problem statement and boundaries (keeping Crust fast and minimal).
2. **Scope & Acceptance Criteria**: testable outcomes and failure cases.
3. **Surface Parity**: how the feature behaves across Desktop GUI (`crust-app`), WebAssembly (`wasm32`), and CLI/OpenAPI/MCP (`crust-cli`, [openapi/crust-api.yaml](openapi/crust-api.yaml), `crust-mcp`) — or which explicit exception (`gui-only:`, `web-only:`, `desktop-only:`, `cli-only:`, `api-only:`, `mcp-only:`, `internal-only:`) applies.
4. **Affected Components**: `crust-core`, `crust-app`, `crust-cli`, `crust-mcp`, `web/`, or `ci`.

Verify your issue passes the label policy immediately:

```sh
scripts/feature-pipeline audit-labels <issue-number>
```

### Step 2: Dispatch an Issue into the Factory

When you are ready for an issue to move across the board:

- **On GitHub (UI or CLI):** add the `feature-pipeline` trigger label:

  ```sh
  gh issue edit <issue-number> --repo LesserLasagna/Crust --add-label "feature-pipeline"
  ```

  This triggers [.github/workflows/feature-pipeline.yml](.github/workflows/feature-pipeline.yml), which:
  1. Runs `label-policy` (`audit-labels`).
  2. Runs `board-intake` (`scripts/feature-pipeline sync-labels` + `start --apply-label`) to initialize `stage:triage` and post the board checklist comment.
  3. Runs `droid-pipeline` (for maintainers when secrets are configured) — or allows manual/agent execution locally.

- **Via GitHub Actions manual dispatch:** trigger the `feature-pipeline` workflow with `issue_number` set.
- **Locally with scaffolding:** initialize the issue, local work item (`WI-NNN`), and OpenSpec change folder together:

  ```sh
  scripts/feature-pipeline start <issue-number> --slug <change-slug> --apply-label --scaffold
  ```

All new issues and PRs are automatically added to Project `#4` per [docs/runbooks/operations.md](docs/runbooks/operations.md). Check board alignment with:

```sh
scripts/feature-pipeline audit-project
```

### Step 3: Understand Board Stages & Serial Execution (`WIP = 1`)

The factory runs strictly **one item in flight at a time** (`board.maxInFlight: 1` in [factory/factory.yaml](factory/factory.yaml)): finish the active item completely to `stage:done` and `CLOSED` before starting the next.

```text
  feature-pipeline trigger
           │
           ▼
     [stage:triage]      classify scope & slug (factory/stages/triage.md)
           │
           ▼
      [stage:spec]       author OpenSpec change (factory/stages/spec.md)
           │
    ┌──────┴──────┐
    │ intake gate │  scripts/factory-intake <slug> MUST exit 0
    └──────┬──────┘
           ▼
   [stage:implement]     write code & tests (factory/stages/implement.md)
           │
           ▼
     [stage:score]       code-quality & spec-conformance >= 0.8 (factory/stages/score.md)
           │
           ▼
    [stage:handoff]      ready PR, review, just gate, merge, archive (factory/stages/handoff.md)
           │
           ▼
      [stage:done]       issue CLOSED + main synced + audit-labels clean
```

If an item cannot proceed (missing upstream dependency or decision), move it to `stage:blocked` with a reason; once unblocked, transition back to the active stage.

#### `feature-pipeline` CLI Reference

```sh
scripts/feature-pipeline sync-labels [--repo OWNER/NAME]
scripts/feature-pipeline status <issue> [--repo OWNER/NAME]
scripts/feature-pipeline start <issue> [--slug SLUG] [--wi WI-NNN] [--apply-label] [--scaffold]
scripts/feature-pipeline advance <issue> --to <stage> [--slug SLUG] [--reason TEXT] [--code-score N] [--spec-score N]
scripts/feature-pipeline audit-labels [<issue> | --all] [--state open|all]
scripts/feature-pipeline audit-project
```

---

## 3. Spec-First, Tri-Surface Parity & 7-Step Core+CLI-First Order

Every behavioral change in `crates/crust-core/src/`, `crates/crust-app/src/`, `crust-cli`, `crust-mcp`, [openapi/crust-api.yaml](openapi/crust-api.yaml), or factory scripts **must update OpenSpec before implementation**.

### Default 7-Step Delivery Order

1. **Spec-first** (`openspec/` + `scripts/factory-intake`)
2. **Core + CLI-first TDD** (`crust-core`, `crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`)
3. **Desktop TDD** (`PaintAppState` + native adapters + `egui_kittest`)
4. **WebAssembly TDD/build** (`PaintAppState` + `wasm32` + `scripts/build-wasm` + `scripts/test-deploy-web`)
5. **E2E & gate** (cross-surface verification + `scripts/in-container just gate`)
6. **Docs** (`README.md`, `CONTRIBUTING.md`, `docs/architecture.md`, runbooks)
7. **Auto-Wiki** (`scripts/build-wiki` + `scripts/test-build-wiki`)

Single-surface or platform changes skip only non-applicable surface steps via an explicit justified exception below.

### OpenSpec Requirements

Whether you open an active change under `openspec/changes/<slug>/` (`proposal.md`, `design.md`, `tasks.md`, and `specs/<capability>/spec.md`) or update a living capability under `openspec/specs/<capability>/spec.md`:

1. **Cross-Spec Impact**: active changes need a non-empty `## Cross-Spec Impact` section explaining compatibility against all existing capabilities in `openspec/specs/`.
2. **Tri-Surface Parity (`## Surface Parity`)**: every active change must describe all three surfaces (legacy living specs remain compatible until updated):
   - **Desktop GUI** (`crust-app`)
   - **WebAssembly** (`wasm32` browser target)
   - **CLI / OpenAPI / MCP** (`crust-cli`, [openapi/crust-api.yaml](openapi/crust-api.yaml), `crust-mcp`, where MCP delegates strictly via argv to `crust-cli --json`)
   - Or, if truly single-surface/internal, begin with a justified prefix (`gui-only:`, `web-only:`, `desktop-only:`, `cli-only:`, `api-only:`, `mcp-only:`, or `internal-only:` followed by rationale). Placeholder comments (`<!-- ... -->`) and incomplete descriptions without an exception are rejected mechanically.
3. **Requirement Format** ([openspec/config.yaml](openspec/config.yaml)):
   - `### Requirement: <Unique Title>` (unique across all capabilities) with `SHALL` or `MUST` statements under 500 characters.
   - At least one `#### Scenario: <Name>` using `- GIVEN`, `- WHEN`, and `- THEN`.

Validate before committing or pushing:

```sh
scripts/factory-intake <change-slug>
scripts/check-spec-first cross-specs
scripts/check-spec-first pr-diff --base origin/main --head HEAD
scripts/openspec validate --all --strict --no-interactive
```

---

## 4. Coding Standards, Commits & Quality Gate

Human contributors follow the same strict rules enforced on agents in [AGENTS.md](AGENTS.md) and [Cargo.lints.toml](Cargo.lints.toml):

- **No `unsafe`**: `unsafe_code = "forbid"` workspace-wide.
- **No panics or debug prints in shipping code**: `unwrap`, `expect`, `panic!`, `todo!`, `unimplemented!`, `dbg!`, `println!`, and `eprintln!` are banned outside test code; propagate typed errors instead.
- **Documentation comments**: every public item needs doc comments; fallible public functions need `# Errors`, panicking ones `# Panics`.
- **Scoped lint suppressions**: use `#[expect(lint_name, reason = "why")]` on the smallest item — never bare `#[allow]` or crate-wide overrides.
- **Tests & coverage**: descriptive `snake_case` names without a `test_` prefix; integration tests under each crate's `tests/` directory; workspace line coverage must stay at or above 90% (`GATE_COVERAGE_MIN`).
- **Timing, signal, or process tests**: follow the determinism rules in [AGENTS.md](AGENTS.md) (no `ETXTBSY`, bounded waits, clean child teardown, and run 5–10 times cleanly).
- **Dependencies**: discuss new crates first; keep `Cargo.lock` committed (`--locked`), pass `cargo deny check bans licenses sources`, avoid C-library build deps in the devcontainer, and only adopt releases at least 7 days old.
- **UI, PNG I/O, or telemetry changes**: follow the evidence checklist in [docs/qa.md](docs/qa.md).

### Commit & Attribution Rules

- Use **Conventional Commits** (`type(scope): subject`), enforced by git hooks (`feat`, `fix`, `docs`, `chore`, `ci`, `refactor`, `test`).
- **Zero AI attribution**: never include `Co-Authored-By` AI/model trailers or `"Generated with ..."` lines in commits, PR bodies, or comments.
- Work on **feature branches**; never force-push `main`.
- Keep changes atomic and clean up temporary `openspec/changes/` once archived.

---

## 5. Pull Requests, Reviews & Handoff

Before opening a pull request, verify:

1. `scripts/in-container just gate` prints `gate: PASSED, every step ran` (note: `just check` is the fast inner loop, **not** the full gate).
2. `scripts/check-spec-first pr-diff --base origin/main --head HEAD` exits `0`.
3. `scripts/openspec validate --all --strict --no-interactive` exits `0`.

### PR & Review Workflow

1. **Open PRs ready for review by default** (`--draft` only when genuine uncertainty requires feedback before completion).
2. **Droid or Claude Code review**: [.github/workflows/droid-review.yml](.github/workflows/droid-review.yml) runs automatically on ready PRs and on every follow-up push (`synchronize`). Every PR MUST have a completed **Droid** or **Claude Code** review on its final head commit before merge (a skipped, superseded, failed run or generic subagent alone does not satisfy this gate). Follow [docs/code-review.md](docs/code-review.md) to answer every review comment (fix valid issues or reply with justification); if Droid skips or hits usage quota/turn limits, run a read-only **Claude Code** review across both **Standards** and **Spec** axes before merging.
3. **All CI checks green**: wait for `gate`, `CodeQL`, `openspec`, `advisories`, and offline test workflows before merging.
4. **Board closeout** ([factory/stages/handoff.md](factory/stages/handoff.md)):
   - Merge PR cleanly and sync local `main`.
   - Advance the linked issue to `stage:done`, confirm it is `CLOSED`, and confirm `scripts/feature-pipeline audit-labels --all --state all` exits `0`.

---

## Further Reading

- [AGENTS.md](AGENTS.md) — Complete agent/contributor engineering rules and process-test safeguards
- [README.md](README.md) — Project overview and quick commands
- [factory/factory.yaml](factory/factory.yaml) — Declarative factory blueprint and board stage mapping
- [docs/architecture.md](docs/architecture.md) — Crate boundaries and module overview
- [docs/code-review.md](docs/code-review.md) — Automated reviewers, thread etiquette, and workflow trust checks
- [docs/qa.md](docs/qa.md) — GUI/PNG/telemetry interactive & headless QA guide
- [docs/runbooks/operations.md](docs/runbooks/operations.md) — Project `#4` automation settings and CI recovery runbooks
- [SECURITY.md](SECURITY.md) — Vulnerability reporting policy and security scope
- [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) — Community behavior standards and enforcement guidelines
