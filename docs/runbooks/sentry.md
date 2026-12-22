# Sentry project runbook

Crust reports errors to Sentry only from a desktop process that opted in: one
with `CRUST_TELEMETRY=1` (or persisted Settings `Privacy & Telemetry` opt-in
when `CRUST_TELEMETRY` is unset) and a valid `CRUST_SENTRY_DSN`. Explicit
`CRUST_TELEMETRY=0` always overrides saved consent. This
runbook creates the project, hands out the DSN, and proves with one test event
that the project matches [privacy](../../PRIVACY.md). Creating the project
needs Sentry organization access; nothing in this repository does it for you.

## 1. Create the project

1. In the Sentry organization, create a project with platform **Rust**, named
   `crust-desktop`, owned by one team. Skip the SDK setup wizard: `crust-app`
   already configures the SDK.
2. Under **Settings > Teams**, keep project access to that team. Turn off
   **Open Membership** for the organization if anyone outside the team could
   otherwise join.

## 2. Security and privacy settings

Under **Project Settings > Security & Privacy** set:

| Setting | Value | Why |
| --- | --- | --- |
| Data Scrubber | on | Server-side scrubbing of values that look like secrets or personal data. |
| Use Default Scrubbers | on | Applies Sentry's default sensitive-field list. |
| Prevent Storing of IP Addresses | on | `PRIVACY.md`: the connecting IP is received at the network layer but not stored. |
| Advanced Data Scrubbing | add `[Remove] [Anything] from [$user.ip_address]` | Defense in depth if an SDK change ever sends an address. |
| Additional Sensitive Fields | `path`, `file`, `filename` | Catches field names that could carry a document path. |

Organization-level settings override project settings where they are
stricter. If the organization already enforces them, confirm they are on.

Under **Project Settings > Client Keys (DSN)**, set a per-key rate limit (for
example 100 events per minute). Anyone holding a DSN can submit events, so the
limit caps abuse of a leaked key.

Record the event retention period that the organization's plan applies, and
publish it with the contact and deletion procedure before distributing an
opted-in configuration (see [privacy](../../PRIVACY.md)).

## 3. Store and distribute the DSN

The DSN is a runtime setting, never a build input. Release artifacts contain
no DSN, and no workflow reads one, so do not add it to repository or
organization secrets.

- Keep the DSN in the team password manager.
- Give it only to people or machines that run Crust with telemetry opted in.
  They export it in the shell that launches Crust, or keep it in an untracked
  `.env.local` (ignored by `.gitignore`) and source it explicitly. Crust never
  loads `.env` files on its own.
- Never commit it. [.env.example](../../.env.example) keeps the value empty,
  and the `sentry-dsn` rule in `.gitleaks.toml` fails `just gate` and the
  pre-commit hook when a tracked file contains a DSN with a `sentry.io` host.
- If a DSN leaks, revoke it under **Client Keys (DSN)**, create a new key, and
  redistribute it.

## 4. Send one test event

Use a disposable shell so the DSN does not stay in your environment:

```sh
export CRUST_TELEMETRY=1
read -r CRUST_SENTRY_DSN   # paste the DSN; it stays out of shell history
export CRUST_SENTRY_DSN
cargo run --release -p crust-app --bin crust --locked
```

In Crust, choose **Open...**, enter `/tmp/crust-sentry-check/missing.png`
(a path that does not exist), confirm, dismiss the Open dialog, and quit. The failed
open is recorded as one error event; quitting flushes it and ends the session.

In Sentry, open the new issue **application failure** and check the event:

- release `crust@<version>` (the workspace version) and environment `desktop`;
- tags `operation: open` and a random `session_id`;
- no user, no IP address, no server name, no stack trace, no contexts;
- the event JSON (**...** > **JSON**) does not contain `crust-sentry-check`,
  `missing.png`, your home directory, or your hostname.

Then check **Releases > crust@<version>**: one session, ended, with one error.

Finally confirm the default stays off: start Crust again with `CRUST_TELEMETRY=0`
(or with `CRUST_TELEMETRY` unset and Settings `Privacy & Telemetry` opt-in off)
and the DSN still set, repeat the failed open, and check that no new event arrives.

`opted_in_failure_reaches_sentry_with_release_and_operation_only` in
`crates/crust-app/tests/telemetry.rs` makes the same checks against a local
endpoint on every `just gate`, so a regression fails before release.

## 5. Record the evidence

On the tracking issue, post:

- the project slug and a screenshot of **Security & Privacy** showing the
  settings above;
- the test event ID, its release, environment, and tags, and the event JSON
  with the event ID and session ID left in (they are random);
- confirmation that the opted-out launch sent nothing.

Never post the DSN itself.
