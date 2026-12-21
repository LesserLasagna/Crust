# Delta Specification: canvas-core

## ADDED Requirements

### Requirement: Shared Release Version Resolution
`crust-core` SHALL export `crust_core::version::release_version()` returning build-time `CRUST_RELEASE_TAG` (trimmed, stripped of one leading `v`/`V`) or falling back to `CARGO_PKG_VERSION`, with a `build.rs` `rerun-if-env-changed=CRUST_RELEASE_TAG` directive so release builds never reuse a stale cached version.

#### Scenario: Release tag normalization and fallback
- GIVEN raw release tag strings with leading `v`, leading `V`, surrounding whitespace, empty strings, or unset `CRUST_RELEASE_TAG`
- WHEN `crust_core::version` resolves the version string
- THEN a single leading `v`/`V` is stripped after trimming, and blank or unset values fall back to `CARGO_PKG_VERSION`
