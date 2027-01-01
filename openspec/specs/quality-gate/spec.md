# quality-gate Specification

## Purpose

Keep the full quality gate independent of stale workspace artifacts in a shared
Cargo target directory, without rebuilding third-party dependencies unnecessarily.

## Cross-Spec Impact

The code-review capability relies on `cargo xtask check` running the current
checkout's workflow checks. Factory delivery relies on the same full gate.
Neither capability's review or delivery requirements change.

## Surface Parity

internal-only: Build validation changes no Desktop GUI, CLI, OpenAPI, or MCP
application behavior.

## Requirements

### Requirement: Full gate cache isolation
Every gate invocation, including fast checks, MUST serialize on shared locks
outside Cargo's cleanup scope (independent of `TMPDIR`) for the effective target
and Cargo-resolved build directories. Full gates MUST clean workspace crate
artifacts before running checks, regardless of `GATE_SNAPSHOT`. Third-party
dependency artifacts MUST remain reusable.

#### Scenario: An older checkout replaces a newer checkout
- GIVEN a shared target directory containing a workspace executable from another checkout
- AND current source files have timestamps older than that executable's build
- WHEN the full gate runs without `GATE_SNAPSHOT`
- THEN repository checks execute code rebuilt from the current source
- AND stale artifacts cannot cause either a false pass or a false failure

#### Scenario: Concurrent gates share a target directory
- GIVEN a full gate and another full gate or fast check using the same target directory
- WHEN either invocation cleans or checks workspace crates
- THEN the other invocation waits for the gate lock before cleaning or checking

#### Scenario: Workspace discovery fails
- GIVEN Cargo metadata or package-name extraction fails during workspace cleanup
- WHEN the full gate runs
- THEN cleanup fails and the gate cannot report success

#### Scenario: Cargo configures a shared target directory
- GIVEN Cargo selects a shared target through `CARGO_BUILD_TARGET_DIR` or `[build] target-dir`
- AND `CARGO_TARGET_DIR` is unset
- WHEN full gates or fast checks run from different checkouts
- THEN they acquire the lock in Cargo's effective target directory

#### Scenario: Direct invocation from a subdirectory
- GIVEN a contributor is in a subdirectory of the checkout
- WHEN they invoke the gate through a relative path in full or check mode
- THEN the gate relaunches successfully after acquiring its lock

### Requirement: Coverage object and container-target isolation
Full-gate cleanup MUST lock and sweep only the active `llvm-cov` roots selected
by `cargo-llvm-cov` (resolving templates and root symlinks) to purge foreign
coverage objects while keeping third-party `.rlib`, `.rmeta`, and external
proc-macro `.so` caches. Coverage MUST fail closed if `lcov.info` references
any physically external or missing file. `scripts/in-container` `gate`-service
runs MUST lock `/cache/target` first under the shared acquisition order.

#### Scenario: Foreign coverage objects survive from another checkout
- GIVEN a shared target directory or separate Cargo build directory whose effective `llvm-cov` root (including a symlinked `CARGO_LLVM_COV_TARGET_DIR`) contains a foreign shared library (`libcrust_app.so` or a foreign crate `.so`), foreign test or binary executables, or stale `.profraw`/`.profdata` files alongside third-party `.rlib` and external proc-macro `.so` caches
- WHEN the full gate runs
- THEN cleanup purges the foreign shared libraries, executables, top-level artifacts, and profile data across every effective coverage root before coverage tests run
- AND third-party `.rlib`, `.rmeta`, and external proc-macro `.so` caches remain intact

#### Scenario: Shared coverage override serializes direct gates
- GIVEN two direct gates with distinct `CARGO_TARGET_DIR` directories sharing one `CARGO_LLVM_COV_TARGET_DIR`
- WHEN both run concurrently
- THEN they acquire locks for all effective target, build, and coverage roots in a consistent sorted order across cleanup, tests, and reporting so neither can delete or corrupt the other's coverage artifacts

#### Scenario: Coverage report contains a foreign or symlink-escaping source file
- GIVEN a generated `lcov.info` contains an `SF:` entry pointing to a missing file, an external path, or an in-tree file or directory symlink resolving outside the physical checkout root
- WHEN the full gate runs its coverage step
- THEN the coverage step fails closed with a diagnostic naming the foreign source file (pre-run object cleanup remains the primary defense against stale objects whose source paths still exist in-tree)

#### Scenario: Container-launched gate-service commands share the gate target volume
- GIVEN `scripts/in-container` launches a command in the `gate` service (including unscoped `cargo clean` or fractional `GATE_LOCK_WAIT` values accepted by `flock`)
- WHEN the container starts
- THEN it acquires `flock` on the `/cache/target` mountpoint itself (setting `GATE_LOCKED=/cache/target`) so full cleanup cannot split the lock inode across queued waiters and new arrivals
- AND a nested `scripts/gate` targeting `/cache/target` (even via a symlink alias) does not deadlock while a distinct target or coverage override still acquires its own lock
- AND out-of-band direct commands inside a separate `dev` container that bypass both `scripts/in-container` and `scripts/gate` are outside launcher serialization and rely on full-gate pre-run cleanup

### Requirement: Fast loop compatibility
The non-snapshot fast check MUST retain incremental workspace artifacts.
Snapshot checks MUST retain their existing locking and cleanup behavior.

#### Scenario: Incremental local checks
- GIVEN a non-snapshot checkout with workspace artifacts
- WHEN the fast check runs
- THEN it does not force workspace cleanup

### Requirement: Local Docker endpoint pinning and helper isolation
`scripts/in-container`, build cleanup, and orphan recovery MUST pin Docker to
`--context default` with `--env-file /dev/null` and strip `DOCKER_HOST`,
`DOCKER_TLS_VERIFY`, `DOCKER_CERT_PATH`, and `COMPOSE_*` overrides.
`scripts/openspec` MUST drop capabilities, disable network and new privileges,
and reject empty or flag-like `OPENSPEC_IMAGE`. `scripts/check-rust-lsp` MUST
isolate its extracted workspace and `stderr.log` in separate entries under a
`0700` scratch directory.

#### Scenario: Hostile Docker environment on local gate and orphan recovery
- GIVEN `DOCKER_HOST`, `DOCKER_TLS_VERIFY`, `DOCKER_CERT_PATH`, or `COMPOSE_*` are set in the caller environment
- WHEN `scripts/in-container`, `scripts/factory-volumes`, or `remove_owned_build` runs
- THEN local Compose, volume, and lease operations execute against `--context default` with those overrides stripped
- AND inherited `HOST_UID`, `HOST_GID`, and `RDC_*` variables still reach Compose

#### Scenario: Fallback validator and worker probe endpoint ownership
- GIVEN a non-local Docker endpoint is configured for workers or fallback validators
- WHEN `remove_owned_build` or `droid_in_image` executes
- THEN `remove_owned_build` cleans build volumes only on `--context default` while also reconciling owner-labeled containers on the inherited endpoint
- AND `droid_in_image` runs and cleans its probe on the worker endpoint without touching local build volumes

#### Scenario: OpenSpec container hardening and image validation
- GIVEN `scripts/openspec` runs through its Docker fallback
- WHEN invoked with a valid `OPENSPEC_IMAGE`, an empty `OPENSPEC_IMAGE=""`, or a flag-like `OPENSPEC_IMAGE`
- THEN valid invocations run with `--network=none`, `--cap-drop=ALL`, and `--security-opt no-new-privileges:true`
- AND empty or `-*` overrides exit `2` before invoking Docker

#### Scenario: Smoke test stderr collides with checkout content
- GIVEN a checkout contains a directory or absolute symlink named `stderr.log`
- WHEN `scripts/check-rust-lsp` runs
- THEN the extracted workspace uses `tar --no-overwrite-dir` under a `0700` scratch directory separate from `stderr.log`
- AND external symlink targets remain untouched and the scratch directory is removed on exit

### Requirement: Pinned rust-devcontainer v1.0.0 kit and offline cargo-home isolation
Crust SHALL pin the `rust-devcontainer` `v1.0.0` OCI digest across `.kit-image-digest`, `.devcontainer/compose.yaml`, and `factory/runners/rust-devcontainer.yaml`, mount `cargo-home` read-only in offline `gate`/`rust-lsp` services with an ephemeral `/tmp/cargo-home` entrypoint, allow package-scoped fast checks (`just check-pkg`, `just preflight-pkg`) while keeping `just gate` workspace-wide, and preserve the `e2e` sidecar and `wasm32-unknown-unknown` target.

#### Scenario: Offline services isolate cargo-home read-only
- GIVEN `.devcontainer/compose.yaml` starts `gate` or `rust-lsp`
- WHEN the container runs `just gate` or `mcp-language-server`
- THEN `cargo-home` is mounted read-only at `/cache/cargo:ro` and `CARGO_HOME` points to `/tmp/cargo-home` with unpacked sources stored in the service's own target volume

#### Scenario: Package-scoped check mode rejects full-gate scoping
- GIVEN a contributor invokes `scripts/gate` or `just check-pkg`
- WHEN `-p <pkg>` is passed in `check` mode or in `full` mode
- THEN `check` mode scopes clippy and tests to `<pkg>`
- AND `full` mode rejects `-p <pkg>` with exit `2`

### Requirement: WebAssembly library and test compilation check in gate
`scripts/gate` MUST run `cargo clippy --target wasm32-unknown-unknown --lib --tests --locked --offline -- -D warnings` for in-scope workspace `cdylib` crates in both `full` and `check` modes (recording `n/a` when no `cdylib` crate is in scope and failing closed on metadata errors), and `full`/snapshot `clean_local` MUST also clean workspace crate artifacts for `wasm32-unknown-unknown` when any workspace `cdylib` crate exists.

#### Scenario: Full gate and unscoped check validate wasm32 library and tests
- GIVEN a workspace containing a `cdylib` crate such as `crust-app`
- WHEN `scripts/gate full` or unscoped `scripts/gate check` runs
- THEN `wasm-clippy` runs `cargo clippy --target wasm32-unknown-unknown` with `--lib --tests --locked --offline -- -D warnings` for every workspace `cdylib` crate
- AND desktop-only test code missing `#[cfg(not(target_arch = "wasm32"))]` fails the gate

#### Scenario: Scoped check mode filters wasm32 validation by package
- GIVEN a contributor runs `scripts/gate check -p <pkg>`
- WHEN `<pkg>` has a `cdylib` target, has no `cdylib` target, or workspace metadata fails
- THEN a `cdylib` package runs `wasm-clippy` scoped to `-p <pkg>`
- AND a non-`cdylib` package records `n/a (no cdylib crate in scope)`; a metadata failure during package validation fails the gate, while a failure during wasm discovery fails `wasm-clippy` rather than recording `n/a`

#### Scenario: Full gate cleans stale wasm32 workspace artifacts
- GIVEN a workspace containing at least one `cdylib` crate
- WHEN `scripts/gate full` or `GATE_SNAPSHOT=1 scripts/gate check` runs `clean_local`
- THEN `clean_local` also runs `cargo clean --locked --offline --target wasm32-unknown-unknown` for workspace crates
