# wiki-publishing Specification

## Purpose

Defines how Crust's GitHub Wiki is generated offline from `README.md`, `CONTRIBUTING.md`, `docs/`, and `openspec/specs/` by `scripts/wiki-generate`, and published to `<repo>.wiki.git` on pushes to `main` by `.github/workflows/wiki.yml` and `scripts/wiki-publish`, including the one-time wiki bootstrap.

## Surface Parity

- internal-only: a GitHub Actions documentation publishing pipeline and offline generator and publisher scripts; it exposes no runtime behavior in the Desktop GUI (`crust-app`) or in the CLI / OpenAPI / MCP surfaces (`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`).

## Requirements

### Requirement: Offline Wiki Page Generation
`scripts/wiki-generate` SHALL build, without network access, `Home.md`, `_Sidebar.md`, `User-Guide.md`, `Installation-and-Releases.md`, `FAQ-and-Troubleshooting.md`, and `Contributing-and-Architecture.md` from named sections of `README.md`, `CONTRIBUTING.md`, `docs/`, and `openspec/specs/`, byte-identical for identical sources. It MUST exit non-zero and write no page when a source file or section is missing or the output directory is not empty.

#### Scenario: Repository docs generate the full page set
- GIVEN a checkout containing `README.md`, `CONTRIBUTING.md`, `docs/`, and `openspec/specs/`
- WHEN `scripts/wiki-generate OUT_DIR` runs
- THEN `OUT_DIR` holds exactly the six pages, every page is non-empty, and `_Sidebar.md` links to every other page

#### Scenario: Unchanged sources regenerate identical pages
- GIVEN the same source tree generated twice into two empty directories
- WHEN the two outputs are compared
- THEN every page is byte-identical and contains no timestamp or commit SHA

#### Scenario: Missing source section fails without partial output
- GIVEN a source tree whose `docs/runbooks/operations.md` lacks the `Gate failure` section
- WHEN `scripts/wiki-generate OUT_DIR` runs
- THEN it exits `1` naming the file and section, and `OUT_DIR` contains no page

#### Scenario: Non-empty output directory is refused
- GIVEN an `OUT_DIR` that already contains a file
- WHEN `scripts/wiki-generate OUT_DIR` runs
- THEN it exits non-zero and leaves the existing file untouched

### Requirement: Wiki Links Resolve Outside the Repository Tree
Copied content SHALL have relative Markdown links, images, reference definitions, and same-file anchors rewritten to `https://github.com/<repo>/blob/<ref>/<path>` resolved from the source file's directory. Absolute URLs MUST stay unchanged, and fenced code blocks MUST be copied verbatim, with no heading shift or link rewrite inside them.

#### Scenario: Relative and anchor links point at GitHub
- GIVEN `docs/architecture.md` linking the relative target `../PRIVACY.md`, and a `docs/runbooks/operations.md` section linking the relative target `../qa.md` and the anchor `#releases-and-rollback`
- WHEN the wiki is generated for repository `LesserLasagna/Crust` and ref `main`
- THEN the links become `https://github.com/LesserLasagna/Crust/blob/main/PRIVACY.md`, `https://github.com/LesserLasagna/Crust/blob/main/docs/qa.md`, and `https://github.com/LesserLasagna/Crust/blob/main/docs/runbooks/operations.md#releases-and-rollback`

#### Scenario: Absolute URLs and fenced code stay unchanged
- GIVEN a section with an `https://` link and a fenced `sh` block containing a `# comment` line and a Markdown link to a relative target
- WHEN the wiki is generated
- THEN the URL and the fenced lines appear unchanged

### Requirement: Wiki Publication on Main
`.github/workflows/wiki.yml` SHALL, on pushes to `main` touching wiki sources or tooling and on `workflow_dispatch`, run `scripts/test-wiki`, generate the pages, and run `scripts/wiki-publish` with `GITHUB_TOKEN`; pull requests MUST verify without publishing. Publishing MUST mirror the pages into `<repo>.wiki.git`, commit and push only on changes, and keep the token out of argv, URLs, and clone config. Actions MUST be SHA-pinned with `persist-credentials: false`.

#### Scenario: Changed pages are committed and pushed
- GIVEN a wiki remote holding an outdated `Home.md` and a stale `Old-Page.md`
- WHEN `scripts/wiki-publish PAGES_DIR` runs
- THEN the remote branch gains one commit containing exactly the generated pages and no `Old-Page.md`

#### Scenario: Unchanged pages make no commit
- GIVEN a wiki remote already matching the generated pages
- WHEN `scripts/wiki-publish PAGES_DIR` runs again
- THEN it exits `0` reporting the wiki is up to date and the remote branch head is unchanged

#### Scenario: Pull requests never publish
- GIVEN a pull request that changes `docs/qa.md`
- WHEN `.github/workflows/wiki.yml` runs
- THEN the `verify` job runs the offline tests and generator and the `publish` job is skipped

### Requirement: Wiki Bootstrap Runbook
`scripts/wiki-publish` SHALL exit non-zero with a diagnostic pointing to `docs/runbooks/operations.md` when the wiki repository cannot be cloned, and that runbook MUST document the one-time step of enabling the wiki and saving its first page in the GitHub web UI before automated pushes can succeed.

#### Scenario: Uninitialized wiki fails with bootstrap guidance
- GIVEN a repository whose wiki has never had a page saved, so `<repo>.wiki.git` cannot be cloned
- WHEN `scripts/wiki-publish PAGES_DIR` runs
- THEN it exits `1` with a message naming `docs/runbooks/operations.md` and pushes nothing
