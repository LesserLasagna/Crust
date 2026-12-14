# WI-006: Factory UI Design System (`forge` over `nocturne`)

- **Status**: `done`
- **GitHub Issue**: `#8` (`feat(ui): apply Factory UI design system (forge over nocturne)`)
- **OpenSpec Change**: Archived at `openspec/changes/archive/2026-12-14-factory-design-system/`; requirements synced into `openspec/specs/`
- **Crates**: `crust-app`
- **Branch / Commit**: `feat/factory-design-system` (`1d3fb8f`)

## Admission Prerequisite
Must pass the factory OpenSpec admission gate before entering `implement`:

```sh
scripts/factory-intake factory-design-system
```

## Scope
Apply the Factory UI design system (`forge` over `nocturne`, dark-only) to
`crust-app` (`theme.rs`, `app.rs`, `state.rs`) with middle-dot status facts and
glyph-with-word state indicators (`◆ modified` / `✔ clean`).

## Acceptance Criteria
- [x] `scripts/factory-intake factory-design-system` exits `0`.
- [x] All requirements and scenarios in `openspec/changes/archive/2026-12-14-factory-design-system/specs/paint-ui/spec.md` are implemented and unit-tested.
- [x] `scripts/in-container --no-fetch just gate` passes cleanly (`>= 90%` coverage).
- [x] OpenSpec change archived into `openspec/specs/` on handoff.
