//! `PostHog` project, privacy setting, dashboard and insights as code
//! (provisioning and rollout steps in `docs/runbooks/operations.md`).
//!
//! `cargo xtask posthog` prints [`render_plan`], and
//! `scripts/posthog-provision apply` sends it to `PostHog`: the project named
//! [`PROJECT_NAME`] with client IP data discarded, and the dashboard
//! [`DASHBOARD_NAME`] holding [`INSIGHTS`]. Only consenting sessions inside the
//! rollout send events, so every chart shows opted-in sessions only.
//! [`check`] keeps the dashboard in step with the events `crust-app` emits.

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

use crate::Finding;

const CHECK: &str = "posthog";

/// The telemetry module whose closed event vocabulary the insights chart.
pub const TELEMETRY: &str = "crates/crust-app/src/telemetry.rs";

/// The `PostHog` project the provisioning script creates or reuses.
pub const PROJECT_NAME: &str = "Crust";

/// The dashboard the provisioning script creates or updates.
pub const DASHBOARD_NAME: &str = "Crust opt-in usage";

const DASHBOARD_DESCRIPTION: &str = "Content-free events from sessions that opted in with CRUST_TELEMETRY=1 and fall inside the CRUST_ANALYTICS_PERCENT rollout. Managed by scripts/posthog-provision: edits to this description and to the managed insights are overwritten on the next apply.";

/// What an insight charts for its event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measure {
    /// Daily event count and daily unique sessions.
    Usage,
    /// Daily percentage of events whose `success` property is `true`.
    SuccessRate,
}

/// One saved insight on the dashboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Insight {
    /// The insight name, which provisioning matches on.
    pub name: &'static str,
    /// The description shown under the name.
    pub description: &'static str,
    /// The `crust-app` event it charts.
    pub event: &'static str,
    /// What it charts.
    pub measure: Measure,
}

/// The dashboard's insights, in tile order.
pub const INSIGHTS: [Insight; 3] = [
    Insight {
        name: "Tool usage",
        description: "Tool selections per day, and the number of sessions selecting a tool.",
        event: "tool",
        measure: Measure::Usage,
    },
    Insight {
        name: "Save success rate",
        description: "Percentage of saves that succeeded per day.",
        event: "save",
        measure: Measure::SuccessRate,
    },
    Insight {
        name: "Open success rate",
        description: "Percentage of opens that succeeded per day.",
        event: "open",
        measure: Measure::SuccessRate,
    },
];

/// `value` as a JSON string literal.
#[must_use]
pub fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn series(event: &str, label: &str, math: &str, only_successes: bool) -> String {
    let filter = if only_successes {
        r#","properties":[{"key":"success","type":"event","operator":"exact","value":["true"]}]"#
    } else {
        ""
    };
    format!(
        r#"{{"kind":"EventsNode","event":{event},"name":{event},"custom_name":{label},"math":{math}{filter}}}"#,
        event = json_string(event),
        label = json_string(label),
        math = json_string(math),
    )
}

/// The `PostHog` query (an `InsightVizNode` over a daily `TrendsQuery` for the
/// last 30 days) that `insight` saves.
#[must_use]
pub fn render_query(insight: &Insight) -> String {
    let event = insight.event;
    let (first, second, trends) = match insight.measure {
        Measure::Usage => (
            series(event, &format!("{event} events"), "total", false),
            series(event, "sessions", "dau", false),
            r#"{"display":"ActionsLineGraph"}"#,
        ),
        Measure::SuccessRate => (
            series(event, &format!("successful {event} events"), "total", true),
            series(event, &format!("all {event} events"), "total", false),
            r#"{"display":"ActionsLineGraph","formula":"A / B * 100","aggregationAxisFormat":"percentage"}"#,
        ),
    };
    format!(
        r#"{{"kind":"InsightVizNode","source":{{"kind":"TrendsQuery","series":[{first},{second}],"interval":"day","dateRange":{{"date_from":"-30d"}},"filterTestAccounts":false,"trendsFilter":{trends}}}}}"#
    )
}

/// Everything `scripts/posthog-provision` sends, as one JSON object with the
/// keys `project`, `settings`, `dashboard` and `insights`.
#[must_use]
pub fn render_plan() -> String {
    let insights: Vec<String> = INSIGHTS
        .iter()
        .map(|insight| {
            format!(
                r#"{{"name":{},"description":{},"query":{}}}"#,
                json_string(insight.name),
                json_string(insight.description),
                render_query(insight)
            )
        })
        .collect();
    format!(
        r#"{{"project":{{"name":{}}},"settings":{{"anonymize_ips":true}},"dashboard":{{"name":{},"description":{}}},"insights":[{}]}}"#,
        json_string(PROJECT_NAME),
        json_string(DASHBOARD_NAME),
        json_string(DASHBOARD_DESCRIPTION),
        insights.join(",")
    ) + "\n"
}

/// Reports every insight event that the telemetry vocabulary in
/// [`TELEMETRY`] under `root` does not emit (no `=> "event"` arm).
///
/// # Errors
///
/// Returns an error when the telemetry module exists but cannot be read.
pub fn check(root: &Path) -> io::Result<Vec<Finding>> {
    let telemetry = match fs::read_to_string(root.join(TELEMETRY)) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(vec![Finding::new(
                CHECK,
                TELEMETRY,
                None,
                "the telemetry event vocabulary is missing; the PostHog dashboard has no events to chart",
            )]);
        }
        Err(e) => return Err(e),
    };
    let mut findings = Vec::new();
    for insight in &INSIGHTS {
        if !telemetry.contains(&format!("=> \"{}\"", insight.event)) {
            findings.push(Finding::new(
                CHECK,
                TELEMETRY,
                None,
                format!(
                    "PostHog insight \"{}\" charts event `{}`, which crust-app never emits",
                    insight.name, insight.event
                ),
            ));
        }
    }
    Ok(findings)
}

#[cfg(test)]
mod tests {
    use super::{
        DASHBOARD_NAME, INSIGHTS, Measure, TELEMETRY, check, json_string, render_plan, render_query,
    };
    use crate::tests_support::TempDir;

    /// Whether `text` is one balanced JSON value: brackets match outside
    /// strings and every string closes.
    fn balanced(text: &str) -> bool {
        let mut stack = Vec::new();
        let mut in_string = false;
        let mut escaped = false;
        for c in text.chars() {
            if in_string {
                match (escaped, c) {
                    (true, _) => escaped = false,
                    (false, '\\') => escaped = true,
                    (false, '"') => in_string = false,
                    (false, c) if c.is_control() => return false,
                    _ => {}
                }
                continue;
            }
            match c {
                '"' => in_string = true,
                '{' | '[' => stack.push(c),
                '}' if stack.pop() != Some('{') => return false,
                ']' if stack.pop() != Some('[') => return false,
                _ => {}
            }
        }
        stack.is_empty() && !in_string
    }

    #[test]
    fn json_strings_escape_quotes_backslashes_and_controls() {
        assert_eq!(json_string("plain"), "\"plain\"");
        assert_eq!(
            json_string("a\"b\\c\nd\re\tf\u{1}"),
            "\"a\\\"b\\\\c\\nd\\re\\tf\\u0001\""
        );
        assert!(balanced(&json_string("{[\"]}")));
    }

    #[test]
    fn balance_helper_rejects_malformed_json() {
        assert!(!balanced("{\"a\":[1}"));
        assert!(!balanced("{\"a\":1"));
        assert!(!balanced("\"open"));
        assert!(!balanced("\"a\nb\""));
        assert!(!balanced("]"));
    }

    #[test]
    fn plan_turns_off_ip_capture_and_names_the_dashboard() {
        let plan = render_plan();
        assert!(balanced(&plan), "{plan}");
        assert!(plan.ends_with("}\n"));
        assert!(plan.starts_with(r#"{"project":{"name":"Crust"},"settings":{"anonymize_ips":true},"dashboard":{"name":"Crust opt-in usage""#));
        assert!(plan.contains(DASHBOARD_NAME));
        for insight in &INSIGHTS {
            assert!(plan.contains(&format!("\"name\":\"{}\"", insight.name)));
        }
        assert_eq!(plan.matches("\"kind\":\"InsightVizNode\"").count(), 3);
    }

    #[test]
    fn insights_cover_tool_usage_and_save_open_success() {
        let charted: Vec<_> = INSIGHTS.iter().map(|i| (i.event, i.measure)).collect();
        assert_eq!(
            charted,
            vec![
                ("tool", Measure::Usage),
                ("save", Measure::SuccessRate),
                ("open", Measure::SuccessRate),
            ]
        );
    }

    #[test]
    fn usage_query_counts_events_and_sessions() {
        let query = render_query(&INSIGHTS[0]);
        assert!(balanced(&query), "{query}");
        assert!(query.contains(
            r#""event":"tool","name":"tool","custom_name":"tool events","math":"total"}"#
        ));
        assert!(query.contains(r#""custom_name":"sessions","math":"dau"}"#));
        assert!(!query.contains("formula"));
        assert!(!query.contains("\"success\""));
        assert!(query.contains(r#""interval":"day","dateRange":{"date_from":"-30d"}"#));
    }

    #[test]
    fn success_rate_query_divides_successes_by_all_events() {
        for insight in &INSIGHTS[1..] {
            let query = render_query(insight);
            assert!(balanced(&query), "{query}");
            let event = insight.event;
            assert!(query.contains(&format!(
                r#""event":"{event}","name":"{event}","custom_name":"successful {event} events","math":"total","properties":[{{"key":"success","type":"event","operator":"exact","value":["true"]}}]}}"#
            )));
            assert!(query.contains(&format!(
                r#""custom_name":"all {event} events","math":"total"}}"#
            )));
            assert!(
                query.contains(r#""formula":"A / B * 100","aggregationAxisFormat":"percentage""#)
            );
            assert_eq!(query.matches("\"success\"").count(), 1);
        }
    }

    #[test]
    fn drift_check_accepts_the_emitted_vocabulary() {
        let dir = TempDir::new("posthog-ok");
        dir.write(
            TELEMETRY,
            "Self::Save => \"save\",\nSelf::Open => \"open\",\nSelf::Tool => \"tool\",\n",
        );
        assert_eq!(check(dir.path()).expect("check"), [] as [crate::Finding; 0]);
    }

    #[test]
    fn drift_check_reports_events_crust_app_never_emits() {
        let dir = TempDir::new("posthog-drift");
        dir.write(TELEMETRY, "Self::Save => \"save\",\nlet open = \"open\";\n");
        let messages: Vec<_> = check(dir.path())
            .expect("check")
            .into_iter()
            .map(|f| f.to_string())
            .collect();
        assert_eq!(
            messages,
            vec![
                "posthog: crates/crust-app/src/telemetry.rs: PostHog insight \"Tool usage\" charts event `tool`, which crust-app never emits",
                "posthog: crates/crust-app/src/telemetry.rs: PostHog insight \"Open success rate\" charts event `open`, which crust-app never emits",
            ]
        );
    }

    #[test]
    fn drift_check_reports_a_missing_vocabulary_and_errors_on_unreadable_one() {
        let dir = TempDir::new("posthog-missing");
        let findings = check(dir.path()).expect("check");
        assert_eq!(findings.len(), 1);
        assert!(findings[0].message.contains("vocabulary is missing"));
        dir.write(&format!("{TELEMETRY}/nested"), "");
        assert!(check(dir.path()).is_err());
    }

    #[test]
    fn repository_dashboard_matches_crust_app_events() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("repository root");
        assert_eq!(check(root).expect("check"), [] as [crate::Finding; 0]);
    }
}
