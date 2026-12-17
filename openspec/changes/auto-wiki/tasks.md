# Tasks: Auto-Publish the GitHub Wiki from Repository Docs

- [ ] Add the `wiki-publishing` capability delta with `## Cross-Spec Impact` and `## Surface Parity` and pass `scripts/factory-intake auto-wiki`
- [ ] Add `scripts/wiki-generate` (pages, section extraction, heading shift, link rewriting, deterministic output, failure without partial output)
- [ ] Add `scripts/wiki-publish` (mirror, commit only on change, token via `GIT_CONFIG_*` header, bootstrap diagnostic)
- [ ] Add offline tests in `scripts/test-wiki` and the `just test-wiki` recipe covering every scenario and edge case
- [ ] Add `.github/workflows/wiki.yml` (pinned SHAs, `persist-credentials: false`, verify on pull requests, publish on `main`)
- [ ] Document the pipeline and one-time bootstrap in `docs/runbooks/operations.md` and link the wiki from `README.md`
- [ ] Pass `scripts/test-wiki`, `scripts/check-spec-first cross-specs`, `scripts/openspec validate --all --strict --no-interactive`, and `scripts/in-container just gate`
