# Design: Deterministic Auto-Wiki Generator & Workflow

## Overview

- Author `scripts/build-wiki` in pure Bash + POSIX tools (no network, no timestamps, no new dependencies): cleans existing top-level `*.md` files inside `<OUT_DIR>` without touching `.git/`, renders `_Sidebar.md` and five focused pages (`Home.md`, `User-Guide.md`, `Installation-and-Releases.md`, `FAQ-and-Troubleshooting.md`, `Contributing-and-Architecture.md`) from `README.md`, `CONTRIBUTING.md`, `docs/`, `openspec/specs/`, and extracts a sorted OpenSpec capabilities index directly from `openspec/specs/*/spec.md`.
- Enforce workflow security rules in `.github/workflows/wiki.yml`: top-level `permissions: contents: read`, `contents: write` scoped strictly to `publish` (`if: github.event_name != 'pull_request'`), SHA-pinned `actions/checkout` with `persist-credentials: false`, and `GIT_TERMINAL_PROMPT=0` + `http.extraheader` auth header rather than embedding `GITHUB_TOKEN` in remote URLs.
- Gracefully handle uninitialized GitHub wikis on `push` (notice + exit `0`) while failing loudly on `workflow_dispatch`.

## Cross-Spec Impact

- Extends `release-observability`; keeps `paint-ui` (future `#88` consumer of the Wiki URL), CLI, OpenAPI, MCP, and canvas specs untouched.

## Surface Parity

- `internal-only:` CI/CD and repository documentation automation only.
