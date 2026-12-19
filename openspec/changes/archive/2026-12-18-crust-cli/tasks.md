# Tasks

- [x] Author OpenSpec change (`openspec/changes/archive/2026-12-18-crust-cli/`) and validate `openspec` + `cross-specs`.
- [x] Add `crates/crust-cli` to `Cargo.toml` and `Cargo.lock` with zero new third-party dependencies.
- [x] Implement `cli.rs`, `live.rs`, `headless.rs`, `lib.rs`, and `main.rs` covering all OpenAPI and headless subcommands with `--json` and exit codes `0`/`1`/`2`.
- [x] Add parser, mock-HTTP, and headless PNG integration tests covering all command families and pass `just gate`.
