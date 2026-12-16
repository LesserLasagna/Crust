# Design: Sentry Project Provisioning for Opt-In Error Tracking (`sentry-error-tracking`)

## Existing Behavior (unchanged)

`crust_app::telemetry::Config::from_lookup` reads `CRUST_SENTRY_DSN` only when
`CRUST_TELEMETRY` is exactly `1`, and drops a DSN that does not parse.
`Config::sentry_options` returns `None` without a DSN. `Telemetry::record`
with `success == false` captures `application failure` tagged `operation`;
`before_send` rebuilds every event from an allowlist (id, timestamp, level,
fixed message, release `crust@<version>`, environment `desktop`, tags
`session_id` and `operation`). No public API changes.

## DSN Handling

- The DSN is a runtime environment value, never a build input. Release
  artifacts contain no DSN; a process sends errors only when its environment
  sets both `CRUST_TELEMETRY=1` and `CRUST_SENTRY_DSN`.
- Operators keep the DSN in a password manager or an untracked `.env.local`
  (ignored by `.gitignore`) and export it explicitly; Crust never loads it.
- `.gitleaks.toml` gains rule `sentry-dsn`, matching
  `https://<32 hex>@<host>.ingest[.<region>].sentry.io/<digits>`, so a real
  DSN in any tracked file fails `gitleaks` in `just gate`. Test DSNs use
  `sentry.invalid` or `127.0.0.1` and do not match.

## Project Settings (runbook)

`docs/runbooks/sentry.md` requires: platform Rust, project `crust-desktop`;
Security & Privacy: Data Scrubber on, Use Default Scrubbers on, Prevent
Storing of IP Addresses on, Scrub IP addresses rule on `$user.ip_address`
as defence in depth; access restricted to one team; retention set and
published before distribution. It ends with the live test procedure: launch
with both variables, open a missing PNG, quit, and inspect the issue.

## Tests (`crates/crust-app/tests/telemetry.rs`)

1. `opted_in_failure_reaches_sentry_with_release_and_operation_only`: a
   nonblocking local `TcpListener` acts as the Sentry endpoint
   (`http://public@127.0.0.1:<port>/1`). The receiver answers every request
   `200` with `Connection: close` and collects bodies until the test signals
   the end. The test records `Event::Open` failure, flushes, and drops the
   telemetry (closing the session). It parses each body as an envelope and
   asserts exactly one `event` item with release `crust@<version>`,
   environment `desktop`, message `application failure`, tag
   `operation=open`, exactly the fields `environment`, `event_id`,
   `message`, `release`, `tags`, `timestamp` (so no `user`,
   `server_name`, `extra`, `contexts`, or `exception`), exactly the tags
   `operation` and `session_id`, and that no body contains the home
   directory, the working directory, or the crate path.
2. `sentry_dsn_requires_exact_consent_and_a_valid_dsn`: consent missing,
   `0`, `true`, ` 1` with a valid DSN, and consent `1` with an empty or
   malformed DSN all yield `sentry_options() == None`; consent `1` with a
   valid DSN yields `Some`.
3. `env_example_keeps_telemetry_off_and_the_dsn_empty`: parses the
   repository `.env.example` and asserts `CRUST_TELEMETRY=0` and an empty
   `CRUST_SENTRY_DSN`.

The existing `receive` helper is split into a raw-bytes reader shared by the
analytics and Sentry receivers, avoiding duplicated HTTP parsing.

## Edge Cases

- Transactions are sampled at 10%: the test tolerates zero or one
  `transaction` item but still scans it for private data.
- Sessions and metrics arrive as separate envelopes; all are scanned.
- Every wait has a deadline (5 s accept loop, 4 s flush, 2 s reads).
