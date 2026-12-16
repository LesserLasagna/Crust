# Design: PostHog Provisioning and Opt-in Usage Dashboard (`posthog-usage-dashboard`)

## Definitions as code (`crates/xtask/src/posthog.rs`)

Std-only, like the rest of `xtask`. Public API:

```rust
pub const PROJECT_NAME: &str = "Crust";
pub const DASHBOARD_NAME: &str = "Crust opt-in usage";
pub enum Measure { Usage, SuccessRate }
pub struct Insight { pub name: &'static str, pub description: &'static str,
                     pub event: &'static str, pub measure: Measure }
pub const INSIGHTS: [Insight; 3];
pub fn render_query(insight: &Insight) -> String;
pub fn render_plan() -> String;
pub fn check(root: &Path) -> io::Result<Vec<Finding>>;
```

`render_plan` prints one JSON object:
`{"project":{"name":"Crust"},"settings":{"anonymize_ips":true},
"dashboard":{"name","description"},"insights":[{"name","description","query"}]}`.

Insights (PostHog `InsightVizNode` wrapping a `TrendsQuery`, daily, last 30 days,
test-account filter off):

| Name | Event | Series | Formula |
| --- | --- | --- | --- |
| Tool usage | `tool` | A: total events, B: unique sessions (`dau`) | none |
| Save success rate | `save` | A: `success = true`, B: all | `A / B * 100`, percent axis |
| Open success rate | `open` | A: `success = true`, B: all | `A / B * 100`, percent axis |

Every event reaching PostHog comes from a session with `CRUST_TELEMETRY=1`
inside the rollout cohort, so the dashboard shows opted-in sessions only, and
`dau` counts sessions because `distinct_id` is the per-launch random ID.

`check` (check name `posthog`) reads `crates/crust-app/src/telemetry.rs` and
reports each insight event that has no `=> "<event>"` arm there, or one finding
when the file is missing.

`cargo xtask posthog` writes `render_plan()` to stdout.

## Applying (`scripts/posthog-provision`)

`plan` prints the rendered plan; it needs no credentials or network.
`apply` needs `POSTHOG_PERSONAL_API_KEY` and either `POSTHOG_PROJECT_ID`
(numeric) or `POSTHOG_ORG_ID`; `POSTHOG_API_HOST` defaults to
`https://us.posthog.com` and must be `https://`. Missing or invalid settings
exit 2 before any request.

1. Project: with `POSTHOG_PROJECT_ID`, use it. Otherwise list the
   organization's projects and reuse the one named `Crust`, else create it.
2. `PATCH /api/projects/<id>/` with `{"anonymize_ips":true}`; exit 1 unless the
   response reports `anonymize_ips: true`. Nothing else is written before this.
3. Dashboard: list dashboards, reuse the non-deleted one named
   `Crust opt-in usage` (`PATCH` its description) or create it.
4. Insights: read the dashboard's tiles; `PATCH` the insight with the same name
   or `POST` a new one attached to the dashboard.
5. Print the project ID and the dashboard URL. Never print the key or the
   project's ingestion token.

Requests go through `curl --config -`: the URL and the bearer header travel on
stdin, so the key is absent from the process list. Every request has a 30 s
timeout and fails the run on an HTTP error. A paginated listing with a `next`
page is an error rather than a silent partial match.

## Rollout ownership (`crates/crust-app/src/flags.rs`, `crates/xtask/src/flags.rs`)

`FlagSpec` gains `owner: &'static str` (GitHub handle) and
`review: &'static str` (`YYYY-MM-DD`). `Analytics`: owner `@LesserLasagna`,
review `2027-03-31`, expiry unchanged `2027-06-30`. The xtask `flags` check
parses both and adds findings (check name `flags`):

| Condition | Message |
| --- | --- |
| no `owner` starting with `@` | ``flag X has no `owner: "@github-handle"` `` |
| no `review` date | ``flag X has no `review: "YYYY-MM-DD"` date`` |
| review before today | `flag X review was due on D; the owner reviews the rollout and moves the date` |
| review after expiry | `flag X review date D is after its expiry E` |

## Tests

- `xtask` unit tests: plan JSON is well formed (balanced, escaped), names the
  privacy setting, dashboard and three insights; success-rate query has the
  `success` filter and formula; usage query counts sessions; JSON escaping of
  quotes, backslashes and control characters; drift check with present,
  missing and absent events; flag owner/review parsing and every new finding;
  `cargo xtask posthog` command output.
- `scripts/test-posthog-provision` (fake `curl` on `PATH`, steered by response
  files): first run creates project, privacy setting, dashboard and insights
  in order; rerun reuses them and patches by name; a project still keeping IPs
  aborts before any dashboard request; missing key, missing project and org,
  non-numeric ID and `http://` host exit 2 without requests; HTTP failure exits
  non-zero; `plan` makes no request; the key never appears in argv or output.
