# Tasks

- [x] Pin `scripts/in-container`, local build cleanup, and orphan recovery to `--context default` with `--env-file /dev/null` and stripped `DOCKER_HOST`/`DOCKER_TLS_VERIFY`/`DOCKER_CERT_PATH`/`COMPOSE_*`.
- [x] Reconcile owner-labeled fallback validator containers on inherited endpoints without touching remote volumes, and route Droid compatibility probes to the worker endpoint.
- [x] Harden `scripts/openspec` Docker fallback flags and reject empty or flag-like `OPENSPEC_IMAGE` overrides with exit `2`.
- [x] Isolate `scripts/check-rust-lsp` extracted workspace and `stderr.log` under a `0700` scratch directory using `tar --no-overwrite-dir`.
- [x] Verify `shellcheck`, script test suites, OpenSpec validation, and `just gate` on a clean `git archive HEAD` export.
