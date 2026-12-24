# Tasks: Trusted Issue Author Verification

- [x] Author OpenSpec delta and living spec update in `openspec/specs/factory-pipeline/spec.md` and `openspec/changes/archive/2026-12-24-trusted-issue-author/`.
- [x] Enforce trusted `author_association` in `.github/workflows/feature-pipeline.yml` (`board-intake` -> `authorize`).
- [x] Enforce trusted `author_association` and author permission in `scripts/factorylib/controller.py` before reading untrusted issue title/body.
- [x] Add offline regression tests in `scripts/test-feature-pipeline` and `scripts/tests/test_factory_controller.py`.
- [x] Verify OpenSpec validation, offline test suites, and `just gate`.
