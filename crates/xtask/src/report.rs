//! The gate's performance report.
//!
//! Step durations from `timings.tsv`, the slowest tests from nextest's
//! `JUnit` report and the coverage total, as one Markdown summary CI shows on
//! the run page and keeps as an artifact.

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

/// One gate step's outcome and duration.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// The step name, e.g. `clippy`.
    pub name: String,
    /// What the gate recorded, e.g. `PASS`.
    pub status: String,
    /// Wall-clock seconds.
    pub seconds: f64,
}

/// One test case from the `JUnit` report.
#[derive(Debug, Clone, PartialEq)]
pub struct TestCase {
    /// `binary::module::test_name`.
    pub name: String,
    /// Seconds the test took.
    pub seconds: f64,
    /// True when it passed only on a retry.
    pub flaky: bool,
}

/// Parses `timings.tsv`: `step<TAB>status<TAB>seconds` per line.
#[must_use]
pub fn parse_timings(tsv: &str) -> Vec<Step> {
    tsv.lines()
        .filter_map(|line| {
            let mut cols = line.split('\t');
            let name = cols.next()?.to_owned();
            let status = cols.next()?.to_owned();
            let seconds = cols.next()?.trim().parse().ok()?;
            Some(Step {
                name,
                status,
                seconds,
            })
        })
        .collect()
}

/// The value of `attr="..."` inside one XML start tag.
fn attribute<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
    let needle = format!(" {attr}=\"");
    let start = tag.find(&needle)? + needle.len();
    tag.get(start..)?.split('"').next()
}

/// Parses the `<testcase>` elements of a nextest `JUnit` report.
#[must_use]
pub fn parse_junit(xml: &str) -> Vec<TestCase> {
    let mut cases = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<testcase ") {
        let after = rest.get(start..).unwrap_or_default();
        let tag_end = after.find('>').unwrap_or(after.len());
        let tag = after.get(..tag_end).unwrap_or_default();
        let body_end = if tag.ends_with('/') {
            tag_end
        } else {
            after.find("</testcase>").unwrap_or(tag_end)
        };
        let body = after.get(..body_end).unwrap_or_default();
        if let (Some(name), Some(time)) = (attribute(tag, "name"), attribute(tag, "time")) {
            let class = attribute(tag, "classname").unwrap_or_default();
            cases.push(TestCase {
                name: if class.is_empty() {
                    name.to_owned()
                } else {
                    format!("{class}::{name}")
                },
                seconds: time.parse().unwrap_or(0.0),
                flaky: body.contains("<flakyFailure"),
            });
        }
        rest = after.get(body_end.max(1)..).unwrap_or_default();
    }
    cases
}

/// Renders the Markdown summary from the parsed reports.
#[must_use]
pub fn render(steps: &[Step], tests: &[TestCase], coverage: Option<&str>) -> String {
    let mut out =
        String::from("## Gate performance\n\n| Step | Status | Seconds |\n|---|---|---:|\n");
    let mut total = 0.0;
    for step in steps {
        total += step.seconds;
        let _ = writeln!(
            out,
            "| {} | {} | {:.1} |",
            step.name, step.status, step.seconds
        );
    }
    let _ = writeln!(out, "| **total** | | **{total:.1}** |");
    if let Some(line) = coverage {
        let _ = writeln!(out, "\nCoverage: `{}`", line.trim());
    }
    if !tests.is_empty() {
        let mut slow: Vec<&TestCase> = tests.iter().collect();
        slow.sort_by(|a, b| b.seconds.total_cmp(&a.seconds));
        let test_total: f64 = tests.iter().map(|t| t.seconds).sum();
        let flaky = tests.iter().filter(|t| t.flaky).count();
        let _ = write!(
            out,
            "\n## Tests\n\n{} tests, {test_total:.2}s in total, {flaky} flaky.\n\n| Slowest tests | Seconds |\n|---|---:|\n",
            tests.len()
        );
        for case in slow.iter().take(10) {
            let _ = writeln!(out, "| `{}` | {:.3} |", case.name, case.seconds);
        }
    }
    out
}

/// Reads `timings.tsv`, `junit.xml` and `coverage.txt` from `dir` (each
/// optional) and writes `summary.md` there; returns the summary.
///
/// # Errors
///
/// Returns an error when a report exists but cannot be read, or the summary
/// cannot be written.
pub fn summarise(dir: &Path) -> io::Result<String> {
    let read = |name: &str| match fs::read_to_string(dir.join(name)) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    };
    let steps = read("timings.tsv")?.map_or_else(Vec::new, |t| parse_timings(&t));
    let tests = read("junit.xml")?.map_or_else(Vec::new, |x| parse_junit(&x));
    let coverage = read("coverage.txt")?;
    let total_line = coverage
        .as_deref()
        .and_then(|c| c.lines().find(|l| l.starts_with("TOTAL")));
    let summary = render(&steps, &tests, total_line);
    fs::write(dir.join("summary.md"), &summary)?;
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::{parse_junit, parse_timings, render, summarise};
    use crate::tests_support::TempDir;

    const JUNIT: &str = r#"<?xml version="1.0"?>
<testsuites><testsuite name="crust-core">
<testcase name="fast" classname="crust-core::lib" time="0.010"/>
<testcase name="slow" classname="crust-core::lib" time="1.500"><flakyFailure message="x"/></testcase>
<testcase name="noclass" time="0.2"></testcase>
<testcase name="broken"/>
</testsuite></testsuites>"#;

    #[test]
    fn parses_timings_and_skips_bad_lines() {
        let steps = parse_timings("fmt\tPASS\t1.25\nbad line\nclippy\tFAIL (exit 1)\t30\n");
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[1].name, "clippy");
        assert_eq!(steps[1].status, "FAIL (exit 1)");
        assert!((steps[1].seconds - 30.0).abs() < f64::EPSILON);
    }

    #[test]
    fn parses_junit_cases_and_flaky_retries() {
        let cases = parse_junit(JUNIT);
        let names: Vec<_> = cases.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["crust-core::lib::fast", "crust-core::lib::slow", "noclass"]
        );
        assert!(!cases[0].flaky);
        assert!(cases[1].flaky);
    }

    #[test]
    fn renders_slowest_first() {
        let md = render(
            &parse_timings("test\tPASS\t12.0\n"),
            &parse_junit(JUNIT),
            Some("TOTAL 100 5 95.00%"),
        );
        assert!(md.contains("| test | PASS | 12.0 |"));
        assert!(md.contains("**12.0**"));
        assert!(md.contains("Coverage: `TOTAL 100 5 95.00%`"));
        assert!(md.contains("3 tests, 1.71s in total, 1 flaky."));
        let slow = md.find("crust-core::lib::slow").expect("slow listed");
        let fast = md.find("crust-core::lib::fast").expect("fast listed");
        assert!(slow < fast);
        assert!(!render(&[], &[], None).contains("## Tests"));
    }

    #[test]
    fn summarise_writes_summary_md() {
        let dir = TempDir::new("report");
        dir.write("timings.tsv", "fmt\tPASS\t0.5\n");
        dir.write("coverage.txt", "Filename ...\nTOTAL 10 1 90.00%\n");
        let summary = summarise(dir.path()).expect("summarise");
        assert!(summary.contains("TOTAL 10 1 90.00%"));
        let written = std::fs::read_to_string(dir.path().join("summary.md")).expect("read");
        assert_eq!(written, summary);

        let empty = TempDir::new("report-empty");
        assert!(
            summarise(empty.path())
                .expect("summarise")
                .contains("**0.0**")
        );
        assert!(summarise(&empty.path().join("missing")).is_err());
    }
}
