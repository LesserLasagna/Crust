//! `cargo xtask`: the repository checks the gate runs.
//!
//! ```text
//! cargo xtask check            every repository check; exit 1 on a finding
//! cargo xtask gate-summary DIR write DIR/summary.md from the gate's reports
//! cargo xtask posthog          print the PostHog provisioning plan (JSON)
//! cargo xtask sentry-alerts OPTIONS
//!                              print the Sentry monitors, then their alert, one JSON body per line
//! ```

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use xtask::{
    Finding, alerts, date::Date, docs, dupes, files, flags, posthog, report, size, test_names,
    workflows,
};

const USAGE: &str = "usage: cargo xtask check | cargo xtask gate-summary DIR | cargo xtask posthog | cargo xtask sentry-alerts OPTIONS\n";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn check(root: &Path) -> io::Result<Vec<Finding>> {
    let tree = files::walk(root)?;
    let mut findings = size::check(root, &tree, &size::Limits::default())?;
    findings.extend(dupes::check(root, &tree, dupes::Options::default())?);
    findings.extend(docs::check(root, &tree)?);
    findings.extend(flags::check(root, &tree, Date::today())?);
    findings.extend(posthog::check(root)?);
    findings.extend(test_names::check(root, &tree)?);
    findings.extend(workflows::check(root, &tree)?);
    findings.extend(alerts::check(root, &tree)?);
    Ok(findings)
}

fn run(args: &[String], out: &mut impl Write) -> io::Result<bool> {
    match args {
        [cmd] if cmd == "check" => {
            let findings = check(&repo_root())?;
            for finding in &findings {
                writeln!(out, "{finding}")?;
            }
            if findings.is_empty() {
                writeln!(
                    out,
                    "xtask check: passed (file-size, dupes, docs, flags, posthog, test-names, workflows, alerts)"
                )?;
            } else {
                writeln!(out, "xtask check: {} finding(s)", findings.len())?;
            }
            Ok(findings.is_empty())
        }
        [cmd] if cmd == "posthog" => {
            out.write_all(posthog::render_plan().as_bytes())?;
            Ok(true)
        }
        [cmd, dir] if cmd == "gate-summary" => {
            out.write_all(report::summarise(Path::new(dir))?.as_bytes())?;
            Ok(true)
        }
        [cmd, options @ ..] if cmd == "sentry-alerts" => match alerts::Target::from_args(options) {
            Ok(target) => {
                for monitor in &alerts::MONITORS {
                    writeln!(out, "{}", alerts::render_monitor(monitor, &target))?;
                }
                writeln!(out, "{}", alerts::render_alert(&target))?;
                Ok(true)
            }
            Err(message) => {
                writeln!(out, "sentry-alerts: {message}")?;
                out.write_all(alerts::USAGE.as_bytes())?;
                Ok(false)
            }
        },
        _ => {
            out.write_all(USAGE.as_bytes())?;
            Ok(false)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut stdout = io::stdout().lock();
    match run(&args, &mut stdout) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            let _ = writeln!(io::stderr(), "xtask: {e}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{repo_root, run};

    fn run_args(args: &[&str]) -> (std::io::Result<bool>, String) {
        let args: Vec<String> = args.iter().map(ToString::to_string).collect();
        let mut out = Vec::new();
        let result = run(&args, &mut out);
        (result, String::from_utf8(out).expect("utf-8"))
    }

    #[test]
    fn repository_passes_its_own_checks() {
        assert!(repo_root().join("Cargo.toml").exists());
        let (result, out) = run_args(&["check"]);
        assert!(result.expect("check runs"), "{out}");
        assert!(out.contains("xtask check: passed"));
    }

    #[test]
    fn unknown_command_prints_usage() {
        let (result, out) = run_args(&["nope"]);
        assert!(!result.expect("usage"));
        assert!(out.starts_with("usage:"));
    }

    #[test]
    fn posthog_prints_the_provisioning_plan() {
        let (result, out) = run_args(&["posthog"]);
        assert!(result.expect("plan"));
        assert_eq!(out, xtask::posthog::render_plan());
    }

    #[test]
    fn sentry_alerts_prints_the_monitors_then_the_alert() {
        let (result, out) = run_args(&["sentry-alerts", "--integration-id", "42"]);
        assert!(result.expect("renders"), "{out}");
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(
            lines[0]
                .starts_with(r#"{"name":"Crust crash-free sessions drop","type":"metric_issue""#)
        );
        assert!(lines[1].starts_with(r#"{"name":"Crust error spike","type":"metric_issue""#));
        assert!(lines[2].starts_with(r#"{"name":"Crust alert notifications""#));
    }

    #[test]
    fn sentry_alerts_reports_option_errors_with_usage() {
        let (result, out) = run_args(&["sentry-alerts", "--channel", "ops"]);
        assert!(!result.expect("usage"));
        assert_eq!(
            out,
            "sentry-alerts: `--integration-id` is required\nusage: cargo xtask sentry-alerts --integration-id N [--project SLUG] [--environment NAME] [--channel #NAME]\n"
        );
    }

    #[test]
    fn gate_summary_reports_errors_for_a_missing_directory() {
        let (result, _) = run_args(&["gate-summary", "/nonexistent/crust-xtask-reports"]);
        assert!(result.is_err());
    }
}
