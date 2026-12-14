# Stage: Spec

Produce a concise, unambiguous technical specification under `docs/specs/` for
the work item before any implementation begins.

## Requirements
- Define exact public types, function signatures, error variants, and invariants.
- Specify edge cases (zero-size inputs, out-of-bounds coordinates, history caps,
  unsupported pixel formats).
- Define concrete unit and integration tests required to verify behavior and
  maintain the >=90% line-coverage floor in `just gate`.
- Keep designs minimal, idiomatic Rust 2024, and free of `unsafe` code.
