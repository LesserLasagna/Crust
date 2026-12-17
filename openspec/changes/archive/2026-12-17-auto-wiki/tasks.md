# Tasks: Auto-Publish the GitHub Wiki from Repository Docs

- [x] Add the `wiki-publishing` capability delta with `## Cross-Spec Impact` and `## Surface Parity` and pass `scripts/factory-intake auto-wiki`
- [x] Add `scripts/wiki-generate` (pages, section extraction, heading shift, link rewriting, deterministic output, failure without partial output)
- [x] Add `scripts/wiki-publish` (mirror, commit only on change, token via `GIT_CONFIG_*` header, bootstrap diagnostic)
- [x] Add offline tests in `scripts/test-wiki` and the `just test-wiki` recipe covering every scenario and edge case
- [x] Add `.github/workflows/wiki.yml` (pinned SHAs, `persist-credentials: false`, verify on pull requests, publish on `main`)
- [x] Document the pipeline and one-time bootstrap in `docs/runbooks/operations.md` and link the wiki from `README.md`
- [x] Pass `scripts/test-wiki`, `scripts/check-spec-first cross-specs`, `scripts/openspec validate --all --strict --no-interactive`, and `scripts/in-container just gate`
