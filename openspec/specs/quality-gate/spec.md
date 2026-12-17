# quality-gate Specification

## Purpose

Keep the full quality gate independent of stale workspace artifacts in a shared
Cargo target directory, without rebuilding third-party dependencies unnecessarily.

## Cross-Spec Impact

The code-review capability relies on `cargo xtask check` running the current
checkout's workflow checks. Factory delivery relies on the same full gate.
Neither capability's review or delivery requirements change.

## Surface Parity

internal-only: Build validation changes no Desktop GUI, CLI, OpenAPI, or MCP
application behavior.

## Requirements

### Requirement: Full gate cache isolation
Every gate invocation, including fast checks, MUST serialize on the target
directory's gate lock. Full gates MUST clean workspace crate artifacts before
running checks, regardless of
`GATE_SNAPSHOT`. Third-party dependency artifacts MUST remain reusable.

#### Scenario: An older checkout replaces a newer checkout
- GIVEN a shared target directory containing a workspace executable from another checkout
- AND current source files have timestamps older than that executable's build
- WHEN the full gate runs without `GATE_SNAPSHOT`
- THEN repository checks execute code rebuilt from the current source
- AND stale artifacts cannot cause either a false pass or a false failure

#### Scenario: Concurrent gates share a target directory
- GIVEN a full gate and another full gate or fast check using the same target directory
- WHEN either invocation cleans or checks workspace crates
- THEN the other invocation waits for the gate lock before cleaning or checking

#### Scenario: Workspace discovery fails
- GIVEN Cargo metadata or package-name extraction fails during workspace cleanup
- WHEN the full gate runs
- THEN cleanup fails and the gate cannot report success

#### Scenario: Cargo configures a shared target directory
- GIVEN Cargo selects a shared target through `CARGO_BUILD_TARGET_DIR` or `[build] target-dir`
- AND `CARGO_TARGET_DIR` is unset
- WHEN full gates or fast checks run from different checkouts
- THEN they acquire the lock in Cargo's effective target directory

#### Scenario: Direct invocation from a subdirectory
- GIVEN a contributor is in a subdirectory of the checkout
- WHEN they invoke the gate through a relative path in full or check mode
- THEN the gate relaunches successfully after acquiring its lock

### Requirement: Fast loop compatibility
The non-snapshot fast check MUST retain incremental workspace artifacts.
Snapshot checks MUST retain their existing locking and cleanup behavior.

#### Scenario: Incremental local checks
- GIVEN a non-snapshot checkout with workspace artifacts
- WHEN the fast check runs
- THEN it does not force workspace cleanup
