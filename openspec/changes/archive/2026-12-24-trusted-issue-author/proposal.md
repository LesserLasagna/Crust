# Proposal: Trusted Issue Author Verification

## Why

The feature pipeline verifies that the triggering actor has maintainer permission, but the target issue's own `author_association` and author permission were not verified before admission or reading untrusted issue title/body content. Enforcing author trust in both `board-intake` and the pipeline controller ensures only repository insiders can originate autonomous pipeline runs.

## What Changes

- Update `.github/workflows/feature-pipeline.yml` (`board-intake` `authorize` step) to query `author_association` alongside `state` and `pull_request` via `gh api "repos/$FACTORY_REPO/issues/$issue"`. Admit only `OWNER`, `MEMBER`, and `COLLABORATOR`; skip known untrusted associations (`NONE`, `FIRST_TIME_CONTRIBUTOR`, `FIRST_TIMER`, `CONTRIBUTOR`, `MANNEQUIN`) with `authorized=false`; fail non-zero on API errors, malformed responses, empty values, or unexpected association values.
- Update `scripts/factorylib/controller.py` to add `verify_issue_author()` (sharing the same `OWNER`/`MEMBER`/`COLLABORATOR` and `admin`/`maintain`/`write` trust check as `trusted()`) and invoke it at the start of `stage()` (which `prepare()` calls first), refusing untrusted issues and pull requests before reading untrusted issue title or body.
- Extend `scripts/test-feature-pipeline` and `scripts/tests/test_factory_controller.py` with offline tests covering insider acceptance (`OWNER`, `MEMBER`, `COLLABORATOR`), outsider refusal (`NONE`, `FIRST_TIME_CONTRIBUTOR`, `FIRST_TIMER`, `CONTRIBUTOR`, `MANNEQUIN`, empty), unexpected values, permission revocation/downgrade, and API lookup failures.

## Cross-Spec Impact

- `factory-pipeline`: adds `Requirement: Trusted Issue Author Verification`.
- All other specs: unchanged.

## Surface Parity

- `internal-only:` CI workflow admission (`feature-pipeline.yml`), pipeline controller (`scripts/factorylib/controller.py`), and offline test suites; exposes no runtime GUI (`crust-app`), WebAssembly (`wasm32`), CLI (`crust-cli`), OpenAPI (`openapi/crust-api.yaml`), or MCP (`crust-mcp`) behavior.
