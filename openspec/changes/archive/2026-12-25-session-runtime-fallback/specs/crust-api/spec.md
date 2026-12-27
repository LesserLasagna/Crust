# Delta Specification: crust-api

## MODIFIED Requirements

### Requirement: Loopback OpenAPI Server and Session Discovery
`crust-app` SHALL bind an ephemeral loopback HTTP/JSON server on `127.0.0.1:0`, write `$XDG_RUNTIME_DIR/crust/session.json` (or `/tmp/crust-runtime-<uid>/crust/session.json` on Linux when `XDG_RUNTIME_DIR` is unset, mode `0600`) with `url`, `token`, and `pid`, remove it on clean shutdown, require `Authorization: Bearer <token>` on `/v1/*` routes, and serve `GET /openapi.yaml` and `GET /v1/health`.

#### Scenario: Live startup publishes loopback discovery file and enforces Bearer auth
- GIVEN a desktop `crust` session starting on a system with `$XDG_RUNTIME_DIR` set
- WHEN the embedded API server binds cleanly and receives an unauthenticated vs authenticated `GET /v1/health` request
- THEN `$XDG_RUNTIME_DIR/crust/session.json` exists with `0600` permissions containing `url`, `token`, and `pid`, unauthenticated `/v1/health` returns `401`, and valid `Bearer <token>` returns `200`

#### Scenario: Discovery file is not published through a symlinked directory
- GIVEN a Unix desktop session where `$XDG_RUNTIME_DIR/crust` is a symbolic link instead of a plain directory, or a plain directory that cannot be restricted to `0700`
- WHEN the embedded API server tries to publish `session.json`
- THEN the write is refused without changing the permissions of a link target, no discovery file is created, and the desktop app keeps running without the embedded API, while a plain `crust` directory is restricted to `0700` before the file is written

#### Scenario: Live startup falls back to per-user runtime directory when XDG_RUNTIME_DIR is unset
- GIVEN a Linux desktop session where `XDG_RUNTIME_DIR` is unset or empty and `/proc/self` yields the current user's UID
- WHEN the embedded API server binds cleanly
- THEN `/tmp/crust-runtime-<uid>/crust/session.json` is published with `0700` directory permissions and `0600` file permissions (refusing symlinks or untrusted ownership) and removed on clean shutdown
