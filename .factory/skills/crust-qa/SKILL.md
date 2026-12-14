---
name: crust-qa
description: Run Crust GUI and PNG QA when changing drawing controls, shortcuts, dialogs, file I/O, or telemetry consent.
---

# Crust QA

1. Read `docs/qa.md` and the specification for the changed capability under
   `docs/specs/`. Select the affected scenarios.
2. Run the documented headless GUI and PNG checks in the pinned container.
   For telemetry changes, also run the telemetry integration tests. Use only
   loopback receivers; leave real service credentials unset.
3. For visible UI changes, run the native desktop smoke path from `docs/qa.md`.
   If no display is available, mark native QA unverified and name that blocker.
4. Run the repository gate. Record exact test counts, failed scenarios, and
   the final gate status. A skipped step or flaky retry remains unresolved.
5. Report evidence without private drawings, local paths, or credentials.
   Ask for authorization before filing issues or attaching artifacts externally.
