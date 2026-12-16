//! Sentry monitors and alert as code (response steps in
//! `docs/runbooks/operations.md`).
//!
//! [`MONITORS`] holds the metric monitors for the Crust Sentry project; each
//! opens a high-priority metric issue when its condition holds and resolves
//! it when the value recovers. One alert, [`ALERT_NAME`], connects to every
//! monitor and notifies a named Slack channel. `cargo xtask sentry-alerts`
//! renders the request bodies for Sentry's Monitors & Alerts API with
//! [`render_monitor`] and [`render_alert`], and `scripts/sentry-alerts apply`
//! sends them. [`check`] keeps the runbook in step: every monitor needs a
//! section that names it and lists numbered response steps.

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::Finding;

const CHECK: &str = "alerts";

/// The runbook that holds each monitor's response steps, relative to the root.
pub const RUNBOOK: &str = "docs/runbooks/operations.md";

const RUNBOOK_URL: &str =
    "https://github.com/LesserLasagna/Crust/blob/main/docs/runbooks/operations.md";

/// The Sentry project the monitors watch unless `--project` names another.
pub const DEFAULT_PROJECT: &str = "crust-desktop";

/// The Sentry environment the monitors watch unless `--environment` names another.
pub const DEFAULT_ENVIRONMENT: &str = "desktop";

/// The Slack channel the alert notifies unless `--channel` names another.
pub const DEFAULT_CHANNEL: &str = "#crust-alerts";

/// The name of the alert that sends every monitor's issues to Slack.
pub const ALERT_NAME: &str = "Crust alert notifications";

/// The least time between two notifications for one issue, in minutes.
pub const ALERT_FREQUENCY_MINUTES: u32 = 60;

/// Sentry's issue priority for a firing monitor (high).
const HIGH_PRIORITY: u8 = 75;

/// The usage line of `cargo xtask sentry-alerts`.
pub const USAGE: &str = "usage: cargo xtask sentry-alerts --integration-id N [--project SLUG] [--environment NAME] [--channel #NAME]\n";

/// Which direction of the monitored value is bad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// The monitor fires when the value rises above the threshold.
    Above,
    /// The monitor fires when the value falls below the threshold.
    Below,
}

impl Direction {
    /// Sentry's condition types: (fire, resolve).
    const fn condition_types(self) -> (&'static str, &'static str) {
        match self {
            Self::Above => ("gt", "lte"),
            Self::Below => ("lt", "gte"),
        }
    }
}

/// One Sentry metric monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Monitor {
    /// The monitor name in Sentry, its issues and notifications.
    pub name: &'static str,
    /// The `###` heading of the monitor's section in [`RUNBOOK`].
    pub runbook_heading: &'static str,
    /// Sentry dataset: `metrics` for release-health sessions, `events` for errors.
    pub dataset: &'static str,
    /// Sentry aggregate the threshold applies to.
    pub aggregate: &'static str,
    /// Sentry query type: `0` errors, `2` crash rate.
    pub query_type: u8,
    /// Event types counted; empty for session metrics.
    pub event_types: &'static [&'static str],
    /// Evaluation window, in seconds.
    pub time_window_seconds: u32,
    /// Which side of [`Monitor::threshold`] fires.
    pub direction: Direction,
    /// Firing threshold: a percentage, or the current value as a percentage
    /// of the earlier one when [`Monitor::comparison_delta_seconds`] is set.
    pub threshold: u32,
    /// The value at which the issue resolves.
    pub resolve: u32,
    /// Compare against the same window this many seconds earlier
    /// (percent-change detection) instead of an absolute value.
    pub comparison_delta_seconds: Option<u32>,
}

/// The monitors for Crust: a crash-free-session drop and an error spike.
///
/// Sentry evaluates the crash-rate aggregate as the crash-free session rate,
/// so the first monitor fires when fewer than 98% of an hour's sessions ended
/// without a crash. Crust reports failures as message events, which Sentry
/// types `default`, so the error monitor counts `default` and `error`.
pub const MONITORS: [Monitor; 2] = [
    Monitor {
        name: "Crust crash-free sessions drop",
        runbook_heading: "Crash-free sessions drop",
        dataset: "metrics",
        aggregate: "percentage(sessions_crashed, sessions) AS _crash_rate_alert_aggregate",
        query_type: 2,
        event_types: &[],
        time_window_seconds: 3600,
        direction: Direction::Below,
        threshold: 98,
        resolve: 99,
        comparison_delta_seconds: None,
    },
    Monitor {
        name: "Crust error spike",
        runbook_heading: "Error spike",
        dataset: "events",
        aggregate: "count()",
        query_type: 0,
        event_types: &["default", "error"],
        time_window_seconds: 3600,
        direction: Direction::Above,
        threshold: 200,
        resolve: 200,
        comparison_delta_seconds: Some(86_400),
    },
];

/// Where the monitors apply and whom the alert notifies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// Sentry project slug.
    pub project: String,
    /// Sentry environment name.
    pub environment: String,
    /// Slack channel, starting with `#`.
    pub channel: String,
    /// Id of the organization's Slack integration in Sentry.
    pub integration_id: u64,
}

impl Target {
    /// Parses `--integration-id N [--project SLUG] [--environment NAME]
    /// [--channel #NAME]`, defaulting to [`DEFAULT_PROJECT`],
    /// [`DEFAULT_ENVIRONMENT`] and [`DEFAULT_CHANNEL`].
    ///
    /// # Errors
    ///
    /// Returns a message for an unknown or repeated option, a missing or
    /// empty value, a missing, zero or non-numeric integration id, or a
    /// channel that does not start with `#`.
    pub fn from_args(args: &[String]) -> Result<Self, String> {
        let mut project = None;
        let mut environment = None;
        let mut channel = None;
        let mut integration = None;
        let mut rest = args.iter();
        while let Some(flag) = rest.next() {
            let slot = match flag.as_str() {
                "--project" => &mut project,
                "--environment" => &mut environment,
                "--channel" => &mut channel,
                "--integration-id" => &mut integration,
                _ => return Err(format!("unknown option `{flag}`")),
            };
            let Some(value) = rest.next().filter(|value| !value.is_empty()) else {
                return Err(format!("`{flag}` needs a value"));
            };
            if slot.replace(value.clone()).is_some() {
                return Err(format!("`{flag}` given twice"));
            }
        }
        let integration_id = integration
            .ok_or("`--integration-id` is required")?
            .parse::<u64>()
            .ok()
            .filter(|id| *id > 0)
            .ok_or("`--integration-id` must be a positive integer")?;
        let channel = channel.unwrap_or_else(|| DEFAULT_CHANNEL.to_owned());
        if channel.len() < 2 || !channel.starts_with('#') {
            return Err(format!(
                "`--channel` must name a channel starting with `#`, not `{channel}`"
            ));
        }
        Ok(Self {
            project: project.unwrap_or_else(|| DEFAULT_PROJECT.to_owned()),
            environment: environment.unwrap_or_else(|| DEFAULT_ENVIRONMENT.to_owned()),
            channel,
            integration_id,
        })
    }
}

/// GitHub's anchor for a Markdown heading: lowercase, spaces as `-`, other
/// punctuation dropped.
#[must_use]
pub fn anchor(heading: &str) -> String {
    heading
        .trim()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c.to_ascii_lowercase()),
            _ => None,
        })
        .collect()
}

/// The link to `monitor`'s response steps in the runbook on `main`.
#[must_use]
pub fn runbook_url(monitor: &Monitor) -> String {
    format!("{RUNBOOK_URL}#{}", anchor(monitor.runbook_heading))
}

fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A JSON object from already-encoded values, keeping the field order.
fn json_object(fields: &[(&str, String)]) -> String {
    let body: Vec<String> = fields
        .iter()
        .map(|(key, value)| format!("{}:{value}", json_string(key)))
        .collect();
    format!("{{{}}}", body.join(","))
}

fn json_list(values: &[&str]) -> String {
    let items: Vec<String> = values.iter().map(|value| json_string(value)).collect();
    format!("[{}]", items.join(","))
}

fn condition(kind: &str, comparison: u32, result: u8) -> String {
    json_object(&[
        ("type", json_string(kind)),
        ("comparison", comparison.to_string()),
        ("conditionResult", result.to_string()),
    ])
}

/// Renders `monitor` for `target` as a one-line JSON body for Sentry's
/// `POST /api/0/organizations/{org}/projects/{project}/detectors/` and
/// `PUT /api/0/organizations/{org}/detectors/{id}/`.
#[must_use]
pub fn render_monitor(monitor: &Monitor, target: &Target) -> String {
    let mut source = vec![
        ("aggregate", json_string(monitor.aggregate)),
        ("dataset", json_string(monitor.dataset)),
        ("environment", json_string(&target.environment)),
    ];
    if !monitor.event_types.is_empty() {
        source.push(("eventTypes", json_list(monitor.event_types)));
    }
    source.extend([
        ("query", json_string("")),
        ("queryType", monitor.query_type.to_string()),
        ("timeWindow", monitor.time_window_seconds.to_string()),
    ]);
    let (fire, resolve) = monitor.direction.condition_types();
    let conditions = [
        condition(fire, monitor.threshold, HIGH_PRIORITY),
        condition(resolve, monitor.resolve, 0),
    ];
    let condition_group = json_object(&[
        ("logicType", json_string("any")),
        ("conditions", format!("[{}]", conditions.join(","))),
    ]);
    let config = monitor.comparison_delta_seconds.map_or_else(
        || json_object(&[("detectionType", json_string("static"))]),
        |delta| {
            json_object(&[
                ("detectionType", json_string("percent")),
                ("comparisonDelta", delta.to_string()),
            ])
        },
    );
    json_object(&[
        ("name", json_string(monitor.name)),
        ("type", json_string("metric_issue")),
        (
            "description",
            json_string(&format!("Response steps: {}", runbook_url(monitor))),
        ),
        ("enabled", "true".to_owned()),
        ("dataSources", format!("[{}]", json_object(&source))),
        ("conditionGroup", condition_group),
        ("config", config),
    ])
}

/// Renders the alert that notifies `target`'s Slack channel.
///
/// The one-line JSON body for Sentry's
/// `POST /api/0/organizations/{org}/workflows/` and `PUT .../workflows/{id}/`
/// fires on every high-priority monitor issue and on its de-escalation.
/// `detectorIds` is empty: the caller fills in the monitor ids Sentry assigned.
#[must_use]
pub fn render_alert(target: &Target) -> String {
    let channel_name = target.channel.trim_start_matches('#');
    let slack = json_object(&[
        ("type", json_string("slack")),
        (
            "integrationId",
            json_string(&target.integration_id.to_string()),
        ),
        ("data", "{}".to_owned()),
        (
            "config",
            json_object(&[
                ("targetType", json_string("specific")),
                ("targetIdentifier", json_string("")),
                ("targetDisplay", json_string(channel_name)),
            ]),
        ),
        ("status", json_string("active")),
    ]);
    let priority = |kind: &str| {
        json_object(&[
            ("type", json_string(kind)),
            ("comparison", HIGH_PRIORITY.to_string()),
            ("conditionResult", "true".to_owned()),
        ])
    };
    let filter = json_object(&[
        ("logicType", json_string("any")),
        (
            "conditions",
            format!(
                "[{},{}]",
                priority("issue_priority_greater_or_equal"),
                priority("issue_priority_deescalating")
            ),
        ),
        ("actions", format!("[{slack}]")),
    ]);
    json_object(&[
        ("name", json_string(ALERT_NAME)),
        ("enabled", "true".to_owned()),
        ("environment", json_string(&target.environment)),
        (
            "config",
            json_object(&[("frequency", ALERT_FREQUENCY_MINUTES.to_string())]),
        ),
        ("detectorIds", "[]".to_owned()),
        (
            "triggers",
            json_object(&[
                ("logicType", json_string("any-short")),
                ("conditions", "[]".to_owned()),
            ]),
        ),
        ("actionFilters", format!("[{filter}]")),
    ])
}

fn is_heading_at_most_three(line: &str) -> bool {
    let hashes = line.chars().take_while(|c| *c == '#').count();
    (1..=3).contains(&hashes) && line.chars().nth(hashes) == Some(' ')
}

fn is_numbered_step(line: &str) -> bool {
    let trimmed = line.trim_start();
    let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
    digits > 0
        && trimmed
            .get(digits..)
            .is_some_and(|rest| rest.starts_with(". "))
}

/// What is wrong with `monitor`'s runbook section, with the heading's 1-based
/// line when the section exists.
fn section_problem(runbook: &str, monitor: &Monitor) -> Option<(Option<usize>, String)> {
    let heading = format!("### {}", monitor.runbook_heading);
    let lines: Vec<&str> = runbook.lines().collect();
    let Some(at) = lines.iter().position(|line| line.trim_end() == heading) else {
        return Some((None, format!("no `{heading}` section")));
    };
    let body: Vec<&str> = lines
        .iter()
        .skip(at + 1)
        .take_while(|line| !is_heading_at_most_three(line))
        .copied()
        .collect();
    let named = format!("`{}`", monitor.name);
    if !body.iter().any(|line| line.contains(&named)) {
        return Some((
            Some(at + 1),
            format!("section does not name the monitor as {named}"),
        ));
    }
    if !body.iter().any(|line| is_numbered_step(line)) {
        return Some((
            Some(at + 1),
            "section has no numbered response steps".to_owned(),
        ));
    }
    None
}

/// Reports a missing [`RUNBOOK`], and each monitor in [`MONITORS`] whose
/// runbook section is missing, does not name the monitor, or has no numbered
/// steps.
///
/// # Errors
///
/// Returns an error when the runbook is listed but cannot be read.
pub fn check(root: &Path, files: &[PathBuf]) -> io::Result<Vec<Finding>> {
    if !files.iter().any(|rel| rel == Path::new(RUNBOOK)) {
        return Ok(vec![Finding::new(
            CHECK,
            RUNBOOK,
            None,
            "missing; it holds the response steps of the Sentry monitors",
        )]);
    }
    let runbook = fs::read_to_string(root.join(RUNBOOK))?;
    Ok(MONITORS
        .iter()
        .filter_map(|monitor| {
            section_problem(&runbook, monitor).map(|(line, problem)| {
                Finding::new(
                    CHECK,
                    RUNBOOK,
                    line,
                    format!("`{}`: {problem}", monitor.name),
                )
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::{
        Direction, MONITORS, Target, anchor, check, is_numbered_step, json_string, render_alert,
        render_monitor, runbook_url,
    };
    use crate::tests_support::TempDir;
    use std::path::PathBuf;

    const RUNBOOK_OK: &str = "# Operations\n\n## Sentry alerts\n\n### Crash-free sessions drop\n\nMonitor `Crust crash-free sessions drop`.\n\n1. Open an issue.\n\n### Error spike\n\nMonitor `Crust error spike`.\n\n1. Open an issue.\n2. Look.\n\n## Releases\n";

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(ToString::to_string).collect()
    }

    fn target() -> Target {
        Target::from_args(&args(&["--integration-id", "42"])).expect("target")
    }

    fn findings(runbook: Option<&str>) -> Vec<String> {
        let dir = TempDir::new("alerts");
        let mut files = vec![PathBuf::from("README.md")];
        dir.write("README.md", "");
        if let Some(text) = runbook {
            dir.write("docs/runbooks/operations.md", text);
            files.push(PathBuf::from("docs/runbooks/operations.md"));
        }
        check(dir.path(), &files)
            .expect("check")
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn monitors_watch_crash_free_sessions_and_error_spikes() {
        let [crash, spike] = MONITORS;
        assert_eq!(crash.name, "Crust crash-free sessions drop");
        assert_eq!((crash.dataset, crash.query_type), ("metrics", 2));
        assert_eq!(crash.direction, Direction::Below);
        assert_eq!((crash.threshold, crash.resolve), (98, 99));
        assert_eq!(crash.time_window_seconds, 3600);
        assert_eq!(crash.comparison_delta_seconds, None);
        assert_eq!(spike.name, "Crust error spike");
        assert_eq!((spike.dataset, spike.query_type), ("events", 0));
        assert_eq!(spike.event_types, ["default", "error"]);
        assert_eq!(spike.direction, Direction::Above);
        assert_eq!((spike.threshold, spike.resolve), (200, 200));
        assert_eq!(spike.comparison_delta_seconds, Some(86_400));
    }

    #[test]
    fn renders_the_error_spike_monitor_for_the_default_target() {
        assert_eq!(
            render_monitor(&MONITORS[1], &target()),
            concat!(
                r#"{"name":"Crust error spike","type":"metric_issue","#,
                r#""description":"Response steps: https://github.com/LesserLasagna/Crust/blob/main/docs/runbooks/operations.md#error-spike","#,
                r#""enabled":true,"dataSources":[{"aggregate":"count()","dataset":"events","#,
                r#""environment":"desktop","eventTypes":["default","error"],"query":"","queryType":0,"timeWindow":3600}],"#,
                r#""conditionGroup":{"logicType":"any","conditions":["#,
                r#"{"type":"gt","comparison":200,"conditionResult":75},"#,
                r#"{"type":"lte","comparison":200,"conditionResult":0}]},"#,
                r#""config":{"detectionType":"percent","comparisonDelta":86400}}"#,
            )
        );
    }

    #[test]
    fn renders_the_crash_monitor_with_hysteresis_for_a_custom_target() {
        let custom = Target::from_args(&args(&[
            "--channel",
            "#ops",
            "--project",
            "p",
            "--environment",
            "sta\"ging",
            "--integration-id",
            "7",
        ]))
        .expect("target");
        let body = render_monitor(&MONITORS[0], &custom);
        assert!(body.contains(concat!(
            r#""dataSources":[{"aggregate":"percentage(sessions_crashed, sessions) AS _crash_rate_alert_aggregate","#,
            r#""dataset":"metrics","environment":"sta\"ging","query":"","queryType":2,"timeWindow":3600}]"#
        )));
        assert!(body.contains(concat!(
            r#"{"type":"lt","comparison":98,"conditionResult":75},"#,
            r#"{"type":"gte","comparison":99,"conditionResult":0}"#
        )));
        assert!(body.ends_with(r#""config":{"detectionType":"static"}}"#));
        assert!(body.contains("operations.md#crash-free-sessions-drop"));
        assert!(!body.contains("eventTypes"));
    }

    #[test]
    fn renders_the_alert_for_the_named_channel() {
        assert_eq!(
            render_alert(&target()),
            concat!(
                r#"{"name":"Crust alert notifications","enabled":true,"environment":"desktop","#,
                r#""config":{"frequency":60},"detectorIds":[],"#,
                r#""triggers":{"logicType":"any-short","conditions":[]},"#,
                r#""actionFilters":[{"logicType":"any","conditions":["#,
                r#"{"type":"issue_priority_greater_or_equal","comparison":75,"conditionResult":true},"#,
                r#"{"type":"issue_priority_deescalating","comparison":75,"conditionResult":true}],"#,
                r#""actions":[{"type":"slack","integrationId":"42","data":{},"#,
                r#""config":{"targetType":"specific","targetIdentifier":"","targetDisplay":"crust-alerts"},"#,
                r#""status":"active"}]}]}"#,
            )
        );
        let custom = Target::from_args(&args(&["--integration-id", "7", "--channel", "#ops"]))
            .expect("target");
        assert!(render_alert(&custom).contains(r#""integrationId":"7""#));
        assert!(render_alert(&custom).contains(r#""targetDisplay":"ops""#));
    }

    #[test]
    fn every_monitor_links_its_runbook_section_and_fires_at_high_priority() {
        for monitor in &MONITORS {
            let body = render_monitor(monitor, &target());
            assert!(body.contains(&runbook_url(monitor)), "{body}");
            assert_eq!(body.matches(r#""conditionResult":75"#).count(), 1, "{body}");
            assert_eq!(body.matches(r#""conditionResult":0"#).count(), 1, "{body}");
        }
    }

    #[test]
    fn json_strings_escape_quotes_backslashes_and_controls() {
        assert_eq!(json_string("a\"b\\c"), r#""a\"b\\c""#);
        assert_eq!(json_string("\n\r\t\u{1}é"), "\"\\n\\r\\t\\u0001é\"");
    }

    #[test]
    fn anchors_follow_github_heading_slugs() {
        assert_eq!(
            anchor("Crash-free sessions drop"),
            "crash-free-sessions-drop"
        );
        assert_eq!(anchor(" Error spike "), "error-spike");
        assert_eq!(anchor("A `code`, (x) & y_z"), "a-code-x--y_z");
    }

    #[test]
    fn target_defaults_to_the_crust_project_and_alert_channel() {
        let target = target();
        assert_eq!(target.project, "crust-desktop");
        assert_eq!(target.environment, "desktop");
        assert_eq!(target.channel, "#crust-alerts");
        assert_eq!(target.integration_id, 42);
    }

    #[test]
    fn target_rejects_bad_options() {
        let cases: &[(&[&str], &str)] = &[
            (&[], "`--integration-id` is required"),
            (&["--integration-id", "0"], "must be a positive integer"),
            (&["--integration-id", "x1"], "must be a positive integer"),
            (&["--integration-id", "-3"], "must be a positive integer"),
            (&["--integration-id"], "`--integration-id` needs a value"),
            (
                &["--project", "", "--integration-id", "1"],
                "`--project` needs a value",
            ),
            (
                &["--integration-id", "1", "--integration-id", "2"],
                "given twice",
            ),
            (
                &["--integration-id", "1", "--verbose"],
                "unknown option `--verbose`",
            ),
            (
                &["--integration-id", "1", "--channel", "ops"],
                "starting with `#`",
            ),
            (
                &["--integration-id", "1", "--channel", "#"],
                "starting with `#`",
            ),
        ];
        for (input, expected) in cases {
            let error = Target::from_args(&args(input)).expect_err("rejected");
            assert!(error.contains(expected), "{input:?}: {error}");
        }
    }

    #[test]
    fn numbered_steps_need_digits_and_a_dot() {
        assert!(is_numbered_step("1. Open"));
        assert!(is_numbered_step("   12. Close"));
        assert!(!is_numbered_step("- 1. no"));
        assert!(!is_numbered_step("1) no"));
        assert!(!is_numbered_step("Step 1."));
    }

    #[test]
    fn a_runbook_with_every_section_is_clean() {
        assert!(findings(Some(RUNBOOK_OK)).is_empty());
    }

    #[test]
    fn reports_a_missing_runbook() {
        assert_eq!(
            findings(None),
            vec![
                "alerts: docs/runbooks/operations.md: missing; it holds the response steps of the Sentry monitors"
            ]
        );
    }

    #[test]
    fn reports_a_missing_section() {
        let without = RUNBOOK_OK.replace("### Error spike", "### Errors");
        assert_eq!(
            findings(Some(&without)),
            vec![
                "alerts: docs/runbooks/operations.md: `Crust error spike`: no `### Error spike` section"
            ]
        );
    }

    #[test]
    fn reports_a_section_that_does_not_name_its_monitor_or_lacks_steps() {
        let unnamed = RUNBOOK_OK.replace("Monitor `Crust crash-free sessions drop`.", "A monitor.");
        assert_eq!(
            findings(Some(&unnamed)),
            vec![
                "alerts: docs/runbooks/operations.md:5: `Crust crash-free sessions drop`: section does not name the monitor as `Crust crash-free sessions drop`"
            ]
        );
        let stepless = RUNBOOK_OK.replace("1. Open an issue.\n2. Look.", "Look around.");
        assert_eq!(
            findings(Some(&stepless)),
            vec![
                "alerts: docs/runbooks/operations.md:11: `Crust error spike`: section has no numbered response steps"
            ]
        );
    }

    #[test]
    fn a_later_section_does_not_lend_its_steps() {
        let moved = "### Crash-free sessions drop\n`Crust crash-free sessions drop`\n#### Detail\nnone\n### Error spike\n`Crust error spike`\n1. Act.\n";
        assert_eq!(
            findings(Some(moved)),
            vec![
                "alerts: docs/runbooks/operations.md:1: `Crust crash-free sessions drop`: section has no numbered response steps"
            ]
        );
    }

    #[test]
    fn unreadable_listed_runbook_is_an_error() {
        let dir = TempDir::new("alerts-missing");
        assert!(check(dir.path(), &[PathBuf::from("docs/runbooks/operations.md")]).is_err());
    }
}
