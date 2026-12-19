# Tasks

- [x] Create spec-first OpenSpec change (`proposal.md`, `design.md`, `tasks.md`, `specs/crust-api/spec.md`) and validate `openspec` + `cross-specs`.
- [x] Implement desktop loopback HTTP/1.1 listener, `session.json` (`0600`) lifecycle, constant-time Bearer auth, and bounded channel bridge in `crates/crust-app/src/api/mod.rs` and `http.rs`.
- [x] Implement all routes and schema validations from `openapi/crust-api.yaml` in `crates/crust-app/src/api/handlers.rs` and wire `ApiServerHandle` + `ApiBridge` into `PaintApp`.
- [x] Add unit and integration tests covering `session.json`, auth, error responses, live `PaintAppState` round-trips, repaint wakeup, and OpenAPI path parity, then pass `just gate` and `just build-wasm`.
