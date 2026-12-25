## ADDED Requirements

### Requirement: Local Docker endpoint pinning and helper isolation
`scripts/in-container`, build cleanup, and orphan recovery MUST pin Docker to
`--context default` with `--env-file /dev/null` and strip `DOCKER_HOST`,
`DOCKER_TLS_VERIFY`, `DOCKER_CERT_PATH`, and `COMPOSE_*` overrides.
`scripts/openspec` MUST drop capabilities, disable network and new privileges,
and reject empty or flag-like `OPENSPEC_IMAGE`. `scripts/check-rust-lsp` MUST
isolate its extracted workspace and `stderr.log` in separate entries under a
`0700` scratch directory.

#### Scenario: Hostile Docker environment on local gate and orphan recovery
- GIVEN `DOCKER_HOST`, `DOCKER_TLS_VERIFY`, `DOCKER_CERT_PATH`, or `COMPOSE_*` are set in the caller environment
- WHEN `scripts/in-container`, `scripts/factory-volumes`, or `remove_owned_build` runs
- THEN local Compose, volume, and lease operations execute against `--context default` with those overrides stripped
- AND inherited `HOST_UID`, `HOST_GID`, and `RDC_*` variables still reach Compose

#### Scenario: Fallback validator and worker probe endpoint ownership
- GIVEN a non-local Docker endpoint is configured for workers or fallback validators
- WHEN `remove_owned_build` or `droid_in_image` executes
- THEN `remove_owned_build` cleans build volumes only on `--context default` while also reconciling owner-labeled containers on the inherited endpoint
- AND `droid_in_image` runs and cleans its probe on the worker endpoint without touching local build volumes

#### Scenario: OpenSpec container hardening and image validation
- GIVEN `scripts/openspec` runs through its Docker fallback
- WHEN invoked with a valid `OPENSPEC_IMAGE`, an empty `OPENSPEC_IMAGE=""`, or a flag-like `OPENSPEC_IMAGE`
- THEN valid invocations run with `--network=none`, `--cap-drop=ALL`, and `--security-opt no-new-privileges:true`
- AND empty or `-*` overrides exit `2` before invoking Docker

#### Scenario: Smoke test stderr collides with checkout content
- GIVEN a checkout contains a directory or absolute symlink named `stderr.log`
- WHEN `scripts/check-rust-lsp` runs
- THEN the extracted workspace uses `tar --no-overwrite-dir` under a `0700` scratch directory separate from `stderr.log`
- AND external symlink targets remain untouched and the scratch directory is removed on exit
