# Security Policy

Crust edits drawings locally. Remote telemetry and desktop automatic update
checks are off by default; the browser build checks same-origin `/version.json`
for updates. This policy explains which versions receive security fixes and how
to report vulnerabilities privately.

## Supported Versions

Security fixes target the latest tagged release and the `main` branch.

| Version | Supported |
| --- | --- |
| `main` | Yes |
| Latest tagged release | Yes |
| Older releases | No |

## Reporting a Vulnerability

Report security vulnerabilities privately through GitHub Security Advisories:

- <https://github.com/LesserLasagna/Crust/security/advisories/new>

Do **not** open public GitHub issues, pull requests, or discussions for
unpatched security vulnerabilities. To keep reporting pseudonymous, this
project does not list a personal email address; use GitHub Security Advisories
for all private reports.

When submitting a report, please include:

- The affected surface and version (release tag or commit SHA).
- A minimal reproduction or proof of concept.
- Expected versus actual behavior and security impact.

Review any attached images, drawings, or diagnostic output before sending so
private data is not included (see [PRIVACY.md](PRIVACY.md)).

## Response and Triage Timeline

- **Acknowledgement**: within 72 hours.
- **Initial triage and severity assessment**: within 7 days.
- **Remediation and disclosure**: coordinated fix on `main` (and latest release
  where applicable), followed by a published GitHub Security Advisory once a
  fix is available.

## Scope

In scope:

- `crates/crust-core` — headless canvas, raster tools, history, and PNG I/O.
- Desktop GUI (`crates/crust-app`) — native window, local file handling,
  clipboard integration, and local HTTP API.
- WebAssembly (`wasm32`) — browser build, storage, clipboard, and update check.
- CLI (`crates/crust-cli`) — headless command-line execution and file I/O.
- MCP (`crates/crust-mcp`) — Model Context Protocol adapter.
- OpenAPI contract (`openapi/crust-api.yaml`).
- Factory and CI automation scripts under `scripts/` and `.github/workflows/`.

Out of scope:

- Vulnerabilities in upstream dependencies without a Crust-specific exploit path
  (report those upstream and mention them if Crust exposes the vulnerable path).
- Social engineering, phishing, or physical attacks.
- Misconfiguration of self-hosted telemetry collectors, proxies, or deployment
  infrastructure outside this repository's defaults.

## Dependency Advisories

Every quality gate runs `cargo deny check bans licenses sources` offline.
Upstream RustSec advisories are checked weekly in CI and can be run locally
with:

```sh
scripts/in-container --network just audit
```

## Related Policies

- [PRIVACY.md](PRIVACY.md) — telemetry consent, data sent when enabled, and log scrubbing.
- [CONTRIBUTING.md](CONTRIBUTING.md) — development workflow, review rules, and quality gates.
