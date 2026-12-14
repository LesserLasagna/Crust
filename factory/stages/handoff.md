# Stage: Handoff

Finalize an approved feature branch onto `main`.

## Procedure
1. Merge (or fast-forward / PR-merge) the approved feature branch into `main`.
2. Archive the completed OpenSpec change into `openspec/specs/` via
   `scripts/openspec archive <change-name>` (when an active change exists) and
   verify `scripts/openspec validate --all --strict --no-interactive`.
3. Re-run `scripts/in-container just gate` on `main` if any conflict or
   integration adjustment occurred.
4. Update the corresponding `factory/work-items/WI-*.md` status to `done`.
5. Push `main` to `origin` on GitHub and report completion on the board.
