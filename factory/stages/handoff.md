# Stage: Handoff

Finalize an approved feature branch onto `main`.

## Procedure
1. Merge (or fast-forward / PR-merge) the approved feature branch into `main`.
2. Re-run `scripts/in-container just gate` on `main` if any conflict or
   integration adjustment occurred.
3. Update the corresponding `factory/work-items/WI-*.md` status to `done`.
4. Push `main` to `origin` on GitHub and report completion on the board.
