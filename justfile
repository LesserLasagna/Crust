# Project tasks. `just gate` is the one gate that hooks, CI and agents run;
# `just check` is its fast subset for the inner loop. Both run where the
# tools are: inside the dev container, or from the host through
# `scripts/in-container just gate`.

set shell := ["bash", "-euo", "pipefail", "-c"]

# Line-coverage floor for `just gate`, in percent.
coverage_min := env("GATE_COVERAGE_MIN", "90")

# The fast inner loop: fmt, taplo, typos, gitleaks, clippy, tests.
default: check

# Fast inner loop (no coverage, doc, deny, machete or linters).
# Pass `-p <pkg>` to scope clippy and tests to specific workspace member(s).
check *args:
    scripts/check {{ args }}

# Fast inner loop scoped to one workspace package (clippy + tests).
check-pkg pkg:
    scripts/check -p "{{ pkg }}"

# The full gate. Not green unless every step ran and passed.
gate:
    GATE_COVERAGE_MIN={{ coverage_min }} scripts/gate full

# Toolchain, tools and offline readiness, before trusting anything else.
preflight *args:
    scripts/preflight.sh {{ args }}

# Preflight environment and offline resolution for one workspace package.
preflight-pkg pkg:
    scripts/preflight.sh -p "{{ pkg }}"

# Format Rust and TOML in place.
fmt:
    cargo fmt --all
    taplo fmt

# RustSec advisories (network: fetches the advisory database). From the host:
# scripts/in-container --network just audit.
audit:
    cargo deny check advisories

# Public API breakage against a git revision (default: the crates.io release).
semver baseline="":
    cargo semver-checks --workspace {{ if baseline == "" { "" } else { "--baseline-rev " + baseline } }}

# Mutation testing of the lines changed since BASE.
mutants base="origin/main":
    git diff "{{ base }}...HEAD" >"${CARGO_TARGET_DIR:-target}/mutants.diff"
    cargo mutants --workspace --in-diff "${CARGO_TARGET_DIR:-target}/mutants.diff" --output "${CARGO_TARGET_DIR:-target}"

# Every feature combination compiles (cargo-hack powerset).
hack:
    cargo hack check --workspace --feature-powerset --all-targets --locked

# Is a newer kit release available? Host only, networked; never in the gate.
kit-status:
    scripts/kit-status

# Use the repository's git hooks (refuses to replace another hooks setup).
hooks:
    scripts/install-hooks

# Strictly validate OpenSpec specs and changes.
openspec-validate:
    scripts/openspec validate --all --strict --no-interactive

# Exercise full-gate isolation from stale workspace binaries using real Cargo.
test-gate-cache:
    bash scripts/test-gate-cache

# Verify an OpenSpec change is complete and strictly valid before factory dispatch.
factory-intake change:
    scripts/factory-intake {{ change }}

# Enforce spec-first diffs and cross-spec consistency checks.
[positional-arguments]
check-spec-first *args:
    scripts/check-spec-first "$@"

# Run the offline spec-first and cross-spec consistency test suite.
test-spec-first:
    scripts/test-spec-first

# Run the offline feature-pipeline CLI test suite.
test-pipeline:
    scripts/test-feature-pipeline
    python3 -B -m unittest discover -s scripts/tests -p 'test_factory_*.py'

# Run optional local read-only Claude Opus /lean-review on an In Review PR.
[positional-arguments]
lean-review pr *args:
    scripts/pr-lean-review "$@"

# Mechanically verify all PR review threads and actionable review comments are addressed.
[positional-arguments]
check-pr-comments pr *args:
    scripts/check-pr-comments "$@"

# Automate In Review PR processing (lean-review, Dependabot triggers, conflicts, auto-merge).
[positional-arguments]
process-in-review *args:
    scripts/process-in-review "$@"

# Run the offline PostHog provisioning tests.
test-posthog:
    scripts/test-posthog-provision

# Run the offline release health dashboard and notification tests.
test-release-health:
    scripts/test-release-health

# Run Crust in dev mode with auto-rebuild and relaunch on source changes.
[positional-arguments]
dev *args:
    scripts/dev-watch "$@"

# Run the offline Sentry-to-GitHub issue sync test suite.
test-sentry-issues:
    scripts/test-sentry-issues

# Run the offline dev-watch hot-reload test suite.
test-dev-watch:
    scripts/test-dev-watch

# Run the Crust feature-pipeline orchestrator CLI.
feature-pipeline *args:
    scripts/feature-pipeline {{ args }}

# Audit Crust GitHub issues against the required label taxonomy.
audit-labels *args:
    scripts/feature-pipeline audit-labels {{ args }}

# Check that the Crust project's built-in auto-add and status workflows are on.
audit-project *args:
    scripts/feature-pipeline audit-project {{ args }}

# Build the browser WebAssembly bundle into $GATE_REPORTS_DIR/wasm-dist, .reports/wasm-dist, or OUT_DIR.
build-wasm out_dir="":
    @if [ -n {{ quote(out_dir) }} ]; then scripts/build-wasm {{ quote(out_dir) }}; else scripts/build-wasm; fi

# Run offline tests for Cloudflare WebAssembly deployment and _headers rules.
test-deploy-web:
    scripts/test-deploy-web

# Generate deterministic GitHub Wiki pages into .reports/wiki or OUT_DIR.
build-wiki out_dir="":
    @if [ -n {{ quote(out_dir) }} ]; then scripts/build-wiki {{ quote(out_dir) }}; else scripts/build-wiki; fi

# Run offline tests for GitHub Wiki page generation.
test-build-wiki:
    scripts/test-build-wiki
