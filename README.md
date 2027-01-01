# Crust

A fast, minimal desktop paint application written in Rust.

## Overview

Crust aims for instant startup, crisp pixel editing, and a distraction-free
interface modeled after classic Paint:

- `crates/crust-core` — pure-Rust headless pixel canvas, raster drawing tools
  (pencil/brush with `Round`, `Square`, `Pixel 1px`, `Diamond`, and world-aligned
  `Dither` tip shapes, eraser, flood fill, line, rectangle, ellipse, eyedropper,
  and built-in 5x8 bitmap text), bounded undo/redo history, and PNG load/save.
- `crates/crust-app` — lightweight desktop and WebAssembly (`wasm32`) GUI built on `eframe`/`egui` with
  zoom/pan, live shape preview (hold Shift for squares, circles, and
  45-degree lines), bitmap text placement (`T`, with multi-line `Shift+Enter`,
  alignment, foreground/outline styling, and preview drag-to-move), keyboard shortcuts, classic
  16-color + custom RGB picker, a fuzzy Omni Bar command palette (`Ctrl+K` /
  `Ctrl+Shift+P`), a miniature history timeline with clickable thumbnails and
  an undo/redo change highlight (`View -> History Timeline`), in-app `Settings...` (`Ctrl+,`) with persistent
  preferences (`preferences.json` on desktop, `localStorage` on `wasm32`),
  an opt-in non-blocking update available popup (`Help -> Auto-Update` and
  `Settings -> Privacy & Telemetry`, default off on desktop with zero startup
  network calls; same-origin `/version.json` with a 300s focus-return cooldown
  on `wasm32`), `File -> Import / Place Image...` (alpha-composited floating PNG placement),
  and OS/browser image clipboard Copy/Cut/Paste (client-side `paste` events and
  `navigator.clipboard.read()`/`write()` on `wasm32` with bounded PNG validation
  and in-app fallback when denied or unavailable).
- `factory/` — declarative software factory following the
  [Open Factory Spec](https://github.com/warpdotdev/open-factory-spec)
  (`schemaVersion: "0.1"`).
- `openspec/` — living OpenSpec capability specifications (`openspec/specs/`)
  and change workflow configuration (`openspec/config.yaml`).

## Development

All quality checks run inside the pinned `rust-devcontainer` environment:

```sh
scripts/in-container just preflight
scripts/in-container just gate
scripts/openspec validate --all --strict --no-interactive
scripts/test-feature-pipeline
scripts/test-dev-watch
```

Run Crust in dev mode (auto-rebuilds and relaunches on source changes, keeping
the open window alive if a compile fails):

```sh
just dev
```

Manage label-triggered factory issues (`feature-pipeline` -> `stage:triage`
through `stage:done`):

```sh
scripts/feature-pipeline sync-labels
scripts/feature-pipeline start <issue> --slug <slug> --apply-label
```

Run the application:

```sh
cargo run --release -p crust-app --bin crust --locked
```

## Quality and operations

- [Contributing](CONTRIBUTING.md) and [agent engineering rules](AGENTS.md):
  factory issue queueing, labels, spec-first parity, and coding standards.
- [Architecture](docs/architecture.md) and generated Rust API docs (`cargo doc`).
- [Interactive QA](docs/qa.md), including the headless egui harness.
- [Code review](docs/code-review.md): automated pull request reviewers and
  how to answer them.
- [Operations and CI recovery](docs/runbooks/operations.md).
- [Review workflow](docs/runbooks/review-workflow.md): batch pull request
  review and architecture review to backlog issues.
- [Observability](docs/observability.md), [privacy](PRIVACY.md),
  [security](SECURITY.md), and [code of conduct](CODE_OF_CONDUCT.md).

Remote telemetry is opt-in and off by default. Configuration names and safe
defaults are in [.env.example](.env.example); Crust reads process environment
variables and does not automatically load that file.
