# WI-006: Factory UI Design System (`forge` over `nocturne`)

- **Status**: `ready`
- **GitHub Issue**: `#8` (`feat(ui): apply Factory UI design system (forge over nocturne)`)
- **OpenSpec Change**: [`openspec/changes/factory-design-system/`](../../openspec/changes/factory-design-system/proposal.md)
- **Crates**: `crust-app`
- **Target Branch**: `feat/factory-design-system`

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
- [ ] `scripts/factory-intake factory-design-system` exits `0`.
- [ ] All requirements and scenarios in `openspec/changes/factory-design-system/specs/paint-ui/spec.md` are implemented and unit-tested.
- [ ] `scripts/in-container --no-fetch just gate` passes cleanly (`>= 90%` coverage).
- [ ] OpenSpec change archived into `openspec/specs/` on handoff.
