---
description: Describes controller-owned routing and protected two-PR delivery.
workerRole: foreman
runner: rust-devcontainer
---

`scripts/run-droid-pipeline` runs the non-model controller. It owns admission,
stage labels, checkpoint publication, quality evidence, and protected delivery.
Use `factory/stages/handoff.md` for its delivery contract. Model workers only
return the assigned artifacts and structured results in disposable checkouts.
