# Working in this repository

Rust, built and checked in the devcontainer (`.devcontainer/`): a pinned
toolchain, every tool the gate needs, no capabilities, no sudo. Follow this
file over habits from other projects.

## Start of every session

1. Run `just preflight` inside the dev container, or
   `scripts/in-container just preflight` from the host. It checks that rustc
   matches `rust-toolchain.toml`, that every component and tool is present,
   and that the workspace resolves offline.
2. A missing tool or a mismatch is something to report, never something to
   install. Do not run `rustup`, `cargo install`, `apt` or `pip` to fix the
   environment; the image is the environment.

## The gate

One command decides whether a change is done:

```sh
just gate               # full gate (always workspace-wide); host: scripts/in-container just gate
just check              # fast inner loop while editing
just check-pkg PKG      # fast inner loop scoped to one workspace crate (clippy + tests)
just preflight-pkg PKG  # preflight + offline check for a specific workspace crate
```

In multi-crate workspaces, use `just check-pkg <pkg>` (or
`just check -p <pkg1> -p <pkg2>`) during inner-loop iteration to scope clippy
and tests to the crate(s) you are editing. `just gate` always checks the full
workspace and refuses package scoping. Set `RDC_CARGO_BUILD_JOBS` to bound
parallel `rustc` jobs when memory is tight, and `RDC_CARGO_HOME_VOLUME` /
`RDC_TARGET_VOLUME` / `RDC_GATE_TARGET_VOLUME` / `RDC_LSP_TARGET_VOLUME` to
share or isolate Docker cache volumes across worktrees.

`just gate` runs, in order: `cargo fmt --check`, `taplo fmt --check`,
`typos`, `editorconfig-checker`, `gitleaks`, `cargo clippy --workspace
--all-targets --all-features --locked -- -D warnings`, `wasm-clippy`
(`cargo clippy --target wasm32-unknown-unknown --lib --tests --locked
--offline -- -D warnings` for workspace `cdylib` crates), `cargo xtask check`,
the tests through `cargo-nextest` under `cargo-llvm-cov` plus
`cargo test --doc`, `cargo doc` with `-D warnings`, `cargo deny check bans
licenses sources`, `cargo machete`, the line-coverage floor
(`GATE_COVERAGE_MIN`, default 90), then `shellcheck`, `actionlint` and
`hadolint` when the tree has files for them. The git hooks, CI and you run
this same command.

- Report the gate green only when it printed `gate: PASSED, every step ran`.
  `gate: INCOMPLETE` (exit 3) means a step did not run: say "gate
  incomplete" and name the step. `just check` passing is not the gate.
- With timing, signal or process tests, run the tests 5 to 10 times; one
  green run proves nothing about a flake. A test nextest reports as FLAKY is
  a bug to fix, not a pass.
- Never weaken a check to get green: no `--no-verify`, no lowered coverage
  floor, no new `allow` in `deny.toml`, `clippy.toml` or `Cargo.toml`
  without the user's agreement in this session.
- Advisories need the network: `just audit` in the devcontainer, or
  `scripts/in-container --network just audit` from the host; CI runs them
  weekly.
  A network error there is "not run", never a pass.

Optional, when the change calls for it: `just hack` (every feature
combination compiles), `just semver BASELINE` (public API breakage),
`just mutants BASE` (mutation testing of the changed lines).

## Code rules the lints enforce

- Tests use descriptive `snake_case` names without a `test_` prefix.
  Integration test files live under each crate's `tests/` directory.
- For GUI, PNG I/O, or telemetry changes, follow [QA](docs/qa.md).
  The `crust-qa` project skill captures the same evidence workflow.
- `cargo xtask check` validates repository size, duplication, test naming,
  documentation references, and feature-flag usage and expiry. Update the
  relevant documentation when changing a referenced command or path.

- No `unsafe` (`unsafe_code = "forbid"`).
- No `unwrap`, `expect`, `panic!`, `todo!`, `unimplemented!`, `dbg!`,
  `println!` or `eprintln!` in shipping code; tests may use them
  (`clippy.toml`). Return errors with context instead.
- Every public item has a doc comment; a fallible public function has an
  `# Errors` section, a panicking one a `# Panics` section.
- To silence a lint, use `#[expect(lint_name, reason = "why")]` on the
  smallest item, never a bare `#[allow]` and never a crate-wide one.
- Dependencies: `cargo add` only when the user asked for the dependency or
  agreed to it; keep `Cargo.lock` committed and the gate `--locked`. Take a
  release only once it is at least seven days old.
- A `TODO`, `FIXME` or `HACK` names the issue that tracks it (`TODO(#12)`).

## Commits

Conventional Commits (`type(scope): subject`), enforced by
`.githooks/commit-msg`. No AI attribution of any kind: no `Co-Authored-By`
trailer, no "Generated with" line. Turn the hooks on once per clone with
`scripts/install-hooks`: `pre-commit` runs `just check` over exactly what is
staged, `pre-push` runs `just gate` over each pushed tip.

Pull requests get a Droid review (`.github/workflows/droid-review.yml`).
Answer every review comment: fix it, or reply with the reason it stands.
[Code review](docs/code-review.md) says how to read and answer its comments,
when it skips, and the trust rules `cargo xtask check` enforces on workflows.

## Spec-first delivery

Every behavioral or feature change (whether dispatched through
`feature-pipeline` or implemented directly) is **spec-first**:

- Author or update the OpenSpec capability (`openspec/specs/<capability>/spec.md`)
  or active change (`openspec/changes/<slug>/`, including `## Cross-Spec Impact`
  and `## Surface Parity`) *before* writing implementation code.
- **Tri-surface parity & 7-step Core+CLI-first rule**: every feature or
  behavioral spec MUST define parity across **Desktop GUI** (`crust-app`),
  **WebAssembly** (`wasm32`), and **CLI / OpenAPI / MCP** (`crust-cli`,
  `openapi/crust-api.yaml`, `crust-mcp`, with `crust-mcp` delegating through
  `crust-cli`) under `## Surface Parity` — or an explicit `gui-only:` /
  `web-only:` / `desktop-only:` / `cli-only:` / `api-only:` / `mcp-only:` /
  `internal-only:` justification. Default delivery order:
  1. Spec-first (`openspec/` + `scripts/factory-intake`)
  2. Core + CLI-first TDD (`crust-core`, `crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`)
  3. Desktop TDD (`PaintAppState` + native adapters + `egui_kittest`)
  4. WebAssembly TDD/build (`PaintAppState` + `wasm32` + `scripts/build-wasm` + `scripts/test-deploy-web`)
  5. E2E & `scripts/in-container just gate`
  6. Docs (`README.md`, `CONTRIBUTING.md`, `docs/architecture.md`, runbooks)
  7. Auto-Wiki (`scripts/build-wiki` + `scripts/test-build-wiki`)
  (`scripts/check-spec-first` enforces tri-surface parity on active changes and
  accepts the documented single-surface escape hatches.)
- Cross-check against all existing specs and strictly validate before pushing:
  `scripts/check-spec-first cross-specs` and
  `scripts/openspec validate --all --strict --no-interactive`.
- Pull requests altering `crates/crust-core/src/`, `crates/crust-app/src/`,
  the CLI and MCP crate sources (`crust-cli`, `crust-mcp`),
  `openapi/crust-api.yaml`, or factory scripts without an accompanying OpenSpec
  update fail CI (`openspec.yml` runs `scripts/check-spec-first pr-diff`).

## Board delivery

Run [Crust factory](factory/factory.yaml) work items serially from end to end:

- **One item at a time (`WIP = 1`)**: finish the active issue completely
  (PR merged into `main`, local `main` synced, `stage:done`, issue `CLOSED`,
  `audit-labels` passing) before starting the next.
- **Ready by default**: open PRs ready for review unless unresolved uncertainty
  requires `--draft`.
- **Droid or Claude Code review before merge**: every PR MUST have a completed
  **Droid Auto Review** (`@droid review` / `droid-review.yml`) OR **Claude
  Code** review (`claude` CLI / Claude Code review) on its final head commit
  before merge. A skipped, superseded, or failed Droid run or generic subagent
  review alone is not an approval. If Droid skips or hits quota/turn limits,
  run a read-only Claude Code review across Standards and Spec axes, fix valid
  findings, pass `just gate` and CI, and post the summary comment on the PR
  before merging.
- **In Review Opus `/lean-review` & comment check**: when a PR is in
  `In Review` and the local `claude` CLI is available, run
  `scripts/pr-lean-review <pr>` (`just lean-review <pr>`) to run read-only
  Claude Opus `/claude-toolkit:lean-review` and post its findings on the PR.
  Before merging, run `scripts/check-pr-comments <pr>`
  (`just check-pr-comments <pr>`) to mechanically confirm zero unresolved
  threads, no `CHANGES_REQUESTED`, and no unaddressed review findings.
  To automate the full `In Review` lifecycle (discovery on Project `#4`,
  Opus `/lean-review`, Dependabot `@droid review` / `@dependabot rebase`,
  conflict flagging, `--match-head-commit` squash-merge, Project `#4` `Done`
  sync, and safe worktree/volume cleanup), run `scripts/process-in-review`
  (`scripts/feature-pipeline process-in-review` or `just process-in-review`).
- **Full handoff checklist**: follow [handoff](factory/stages/handoff.md) and
  [Code review](docs/code-review.md) for `WI-NNN` uniqueness, OpenSpec
  validation, merge, and board closeout.

## Code intelligence (LSP)

The `rust-lsp` MCP server (`.mcp.json`) gives `definition`, `references`,
`hover` and `diagnostics` from the pinned rust-analyzer. On the host it runs
in its own container with no network and the checkout read-only; in the dev
container it runs directly. Its `edit_file` and `rename_symbol` tools are
denied: edit files with your normal tools.

- Indexing is asynchronous. An early "not found" or an empty reference list
  can be incomplete: retry after a few seconds before concluding.
- Retry a `ContentModified` error; it means the index changed mid-read.
- An empty diagnostics answer is not proof the code is clean: the gate is.
- `diagnostics` reads files from disk; save before asking.
- Pull the image once with `scripts/rust-lsp pull`; serving never pulls
  or fetches. `scripts/check-rust-lsp SYMBOL FILE` is the end-to-end smoke.

## Tests that spawn processes or handle signals

- **ETXTBSY ("Text file busy")**: a test that writes a fake executable and
  then runs it flakes in a multi-threaded test binary, because another
  thread's fork inherits the still-open write descriptor. Write the script
  through a child process (`cp` from a source file), never with
  `std::fs::write` on the path you execute.
- Steer fakes with files beside the script, never with environment variables
  shared across parallel tests; have them record their argv and assert on it.
- Every wait has a deadline: poll with a timeout instead of blocking. nextest
  kills a test after 2 minutes (`.config/nextest.toml`); do not raise it to
  hide a hang.
- `.output()` has no timeout and no pid anyone can signal: bound every
  external command (spawn, poll `try_wait` against a deadline, kill).
- Orphans: spawn worker children with `process_group(0)` so a terminal
  Ctrl-C does not reach them before your own cancel logic; stop them with
  kill, then clear the recorded pid, then wait. Never `kill` a stored raw pid
  after the child was reaped: the number may belong to another process.
- Check for cancellation before and after spawning a child; latch
  "terminated" only after a signal was actually delivered.
- A real-signal integration test starts the binary in its own session
  (`setsid` in `pre_exec`, with a `// SAFETY:` comment where unsafe is
  allowed) so it cannot grab the runner's terminal, waits for the fake's
  pidfile before signalling, spaces repeated signals a few ms apart (the
  kernel merges them), and reaps the child before reading piped stderr.
- Forced exit (the N-th interrupt): count signals in an atomic, SIGKILL only
  the recorded child, remove only the temporary files this run created, and
  exit non-zero unless the job had already succeeded.

## Parallel agents and worktrees

- One git worktree per agent, each owning a disjoint set of files.
- Start a branch from the base only when it does not exist yet:
  `git checkout -B <branch> <base>` on an existing branch throws away its
  committed work. Resume an existing branch with `git checkout <branch>`.
- Dev containers of several worktrees share one target volume unless each
  sets `RDC_TARGET_VOLUME`; cargo judges local crates fresh by mtime, so set
  it per worktree when they build at once. The hooks' gate is already
  serialized and rebuilds the workspace crates.
- Integrate with linear cherry-picks, running the gate after each, then run
  the full gate again and re-review the combined diff: each branch green
  alone does not make the combination correct.
- Before deleting an agent branch, `git cherry <base> <branch>`: account for
  every `+` (a patch changed in conflict resolution also shows `+`).
- Before rewriting history, keep a backup ref (`git branch backup/<name>`),
  and prove every rewritten commit green, not only the tip.
