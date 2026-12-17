# Design: Auto-Publish the GitHub Wiki from Repository Docs

## Generator (`scripts/wiki-generate`)

Usage: `scripts/wiki-generate [--source DIR] [--repo OWNER/NAME] [--ref REF] OUT_DIR`.

- `--source` defaults to the checkout root, `--repo` to `GITHUB_REPOSITORY` or `LesserLasagna/Crust`, and `--ref` to `main`. `--repo` must match `OWNER/NAME` and `--ref` must be a plain branch or tag name.
- `OUT_DIR` is created when missing and must be empty when it exists, so a stale page can never survive into a publish.
- Every page is built in memory first; the generator writes nothing when any source file or named section is missing, and exits `1` naming the file and section. Usage errors exit `2`.
- Output is deterministic: no timestamps, no commit SHAs, and capabilities in sorted order, so unchanged sources produce byte-identical pages and the publisher makes no commit.

Pages and sources:

| Page | Sources |
| --- | --- |
| `Home.md` | `README.md` introduction and `Overview`, plus an index of the wiki pages |
| `_Sidebar.md` | links to every generated page |
| `User-Guide.md` | requirement titles and statements from `openspec/specs/paint-ui/spec.md`, `openspec/specs/canvas-core/spec.md`, and `openspec/specs/png-io/spec.md`, plus the `Native desktop smoke test` section of `docs/qa.md` |
| `Installation-and-Releases.md` | `README.md` `Development`, `CONTRIBUTING.md` `1. Quick Start & Local Setup`, `docs/runbooks/operations.md` `Releases and rollback` |
| `FAQ-and-Troubleshooting.md` | `README.md` `Quality and operations`, `docs/runbooks/operations.md` `Gate failure`, `Document or telemetry failures`, and `Sentry error issue` |
| `Contributing-and-Architecture.md` | `CONTRIBUTING.md` body, `docs/architecture.md` body, and the `## Purpose` of every `openspec/specs/*/spec.md` capability |

Copy rules:

- A section is the heading whose text matches exactly, up to the next heading of the same or a higher level; headings inside fenced code blocks are ignored.
- Copied headings are shifted so the section heading becomes level 2 (or level 3 when nested under a page group) and its subsections keep their relative depth.
- Relative inline links, images, and reference definitions are resolved against the source file's directory and rewritten to `https://github.com/<repo>/blob/<ref>/<path>`; a bare `#anchor` points at the source file on GitHub. Absolute URLs (`scheme:`) and links that escape the repository stay unchanged. Lines inside fenced code blocks are copied verbatim.
- Every page except `_Sidebar.md` starts with an HTML comment naming `scripts/wiki-generate` and its sources and stating that manual edits are overwritten.

## Publisher (`scripts/wiki-publish`)

Usage: `scripts/wiki-publish PAGES_DIR`. Environment: `WIKI_REMOTE` (default `https://github.com/${GITHUB_REPOSITORY}.wiki.git`), `GITHUB_TOKEN` (optional), `WIKI_SOURCE_SHA` (optional, recorded in the commit message).

1. Rejects a missing or empty `PAGES_DIR` (exit `2`).
2. Clones the remote with `--depth 1` into a temporary directory that is always removed. With a token, authentication is an `AUTHORIZATION: basic` header supplied through `GIT_CONFIG_COUNT`/`GIT_CONFIG_KEY_0`/`GIT_CONFIG_VALUE_0`, so the token never appears in argv, the remote URL, or the clone's `.git/config`.
3. A failed clone exits `1` with a `::error::` diagnostic that points at the bootstrap steps in `docs/runbooks/operations.md`.
4. Mirrors `PAGES_DIR` into the clone (removes every tracked or untracked entry except `.git`, then copies the pages), stages everything, and exits `0` with `wiki-publish: wiki already up to date` when nothing changed.
5. Otherwise commits as `github-actions[bot]` with `docs(wiki): regenerate from <sha>` and pushes `HEAD` to the cloned branch (the wiki's default branch).

## Workflow (`.github/workflows/wiki.yml`)

- Triggers: `push` to `main` and `pull_request`, both filtered to `README.md`, `CONTRIBUTING.md`, `docs/**`, `openspec/specs/**`, `scripts/wiki-generate`, `scripts/wiki-publish`, `scripts/test-wiki`, and `.github/workflows/wiki.yml`; plus `workflow_dispatch`.
- Workflow permissions `contents: read`; concurrency group `wiki-publish` for pushes and manual runs (`wiki-<ref>` for pull requests) with `cancel-in-progress: false`, so two publishes never race on the wiki branch.
- `verify` job: checkout (pinned SHA, `persist-credentials: false`), `scripts/test-wiki`, then `scripts/wiki-generate .reports/wiki` and an uploaded `wiki-pages` artifact for review.
- `publish` job: `needs: verify`, runs only for `push` or `workflow_dispatch` on `refs/heads/main`, has `contents: write`, regenerates the pages from the same commit and runs `scripts/wiki-publish` with `GITHUB_TOKEN` and `WIKI_SOURCE_SHA`.

## Bootstrap

GitHub does not create `<repo>.wiki.git` until the first wiki page is saved in the web UI, and the wiki feature must be enabled in the repository settings. `docs/runbooks/operations.md` documents this one-time step; after it, the workflow overwrites that placeholder `Home` page.

## Tests (`scripts/test-wiki`, `just test-wiki`)

Offline only, using a fixture source tree, the real checkout, and local bare Git repositories as the wiki remote:

- the fixture produces exactly the six pages, `_Sidebar.md` links every page, and each page carries its source text;
- relative links, images, reference definitions and same-file anchors are rewritten; absolute URLs and fenced code stay unchanged; headings shift correctly and fenced `#` lines are not treated as headings;
- two runs are byte-identical; a missing section or file exits `1` and writes nothing; a non-empty output directory and a malformed `--repo` are refused;
- the real repository generates every page non-empty;
- publishing commits and pushes new pages and removes a stale page, a second publish of the same pages makes no commit, an empty pages directory is refused, a failed clone exits `1` naming the runbook, and a token never reaches argv, the remote URL, or the pushed history.

## Surface Parity

- internal-only: GitHub Actions documentation publishing and offline scripts; no Desktop GUI (`crust-app`), CLI (`crust-cli`), OpenAPI (`openapi/crust-api.yaml`), or MCP (`crust-mcp`) behavior changes.
