# Design: Quota Classification & Non-Fatal Pipeline Hygiene

## Overview

- Preserve live streaming output in CI by executing `"$droid_bin" exec --auto high "$prompt" 2>&1 | tee "$droid_log"` and inspecting `PIPESTATUS[0]` under `set +e` / `set -e`.
- Classify quota / rate-limit failures conservatively via pattern matching (`402`, `payment required`, `usage limit`, `extra usage balance is empty`, `insufficient_quota`, `429`, `too many requests`, `rate[- ]limit`) and extract reset hints (`resets in <duration>`) with POSIX regex / `sed`.
- Separate exit semantics: default CLI callers receive exit `75` (`EX_TEMPFAIL`) on quota pauses so external schedulers can distinguish quota pauses from crashes (`1`), while GitHub Actions `droid-pipeline` opts into `FACTORY_NONFATAL_QUOTA=1` (`exit 0` with `::warning::` and `$GITHUB_STEP_SUMMARY`) so `main` stays green during expected quota pauses.
- Keep `scripts/feature-pipeline audit-labels` exit `1` strictly intact; handle non-failing warning reporting only at the `issues`-event workflow step boundary in `.github/workflows/feature-pipeline.yml`.

## Cross-Spec Impact

- Extends `openspec/specs/factory-pipeline/spec.md`; no runtime UI or API specs altered.

## Surface Parity

- `internal-only:` CI workflow and pipeline runner scripts only.
