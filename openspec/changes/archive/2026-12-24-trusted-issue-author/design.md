# Design: Trusted Issue Author Verification

## Overview

- **Workflow gate (`board-intake` -> `authorize`)**: Query `state`, `pull_request != null`, and `author_association` in one `gh api "repos/$FACTORY_REPO/issues/$issue"` call using tab-separated fields. Reject multi-line or malformed output with exit `1`. Reject closed issues or pull requests with exit `1` (preserving the existing check). Accept `OWNER`, `MEMBER`, and `COLLABORATOR` and emit `issue` + `authorized=true`. Skip `NONE`, `FIRST_TIME_CONTRIBUTOR`, `FIRST_TIMER`, `CONTRIBUTOR`, and `MANNEQUIN` with `::notice::`, `authorized=false`, and exit `0`. Fail closed (`exit 1`) on empty or unknown association values or API errors.
- **Controller gate (`scripts/factorylib/controller.py`)**: Extract `trusted_author(association, author)` shared by `trusted(comment)` and `verify_issue_author()`, keeping `github-actions[bot]` allowed only for checkpoint comments (not issue authorship). In `verify_issue_author()`, clear `self.permissions`, fetch `issues/{self.issue_number}`, verify identity and non-PR status, and require both `author_association` in `("OWNER", "MEMBER", "COLLABORATOR")` and collaborator permission in `("admin", "maintain", "write")`. Call `verify_issue_author()` at the start of `stage()`, before `gh issue view ... --json number,title,body,labels,state`.
- **Testing**: Execute the actual `authorize` step shell script extracted from `.github/workflows/feature-pipeline.yml` inside `scripts/test-feature-pipeline` with stubbed `gh` and `scripts/feature-pipeline`, and add direct controller tests in `scripts/tests/test_factory_controller.py`.

## Cross-Spec Impact

- Extends `openspec/specs/factory-pipeline/spec.md` only.

## Surface Parity

- `internal-only:` CI workflow admission and pipeline controller only.
