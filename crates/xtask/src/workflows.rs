//! GitHub Actions workflow checks (documented in `docs/code-review.md`):
//!
//! - no workflow triggers on `pull_request_target`, which runs with a write
//!   token and secrets beside pull-request code;
//! - every `actions/checkout` step in a job that can run on `pull_request`
//!   sets `persist-credentials: false`; a job whose `if:` compares
//!   `github.event_name ==` without naming `pull_request` never runs there;
//! - some `pull_request` workflow runs an automatic code review
//!   (`automatic_review: true`).
//!
//! The parser is line based and reads the YAML subset the workflows use: a
//! top-level `on:` key and `- ` list items for steps.

use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::Finding;
use crate::files::has_extension;

const CHECK: &str = "workflows";
const WORKFLOW_DIR: &str = ".github/workflows";

fn is_workflow(rel: &Path) -> bool {
    rel.parent() == Some(Path::new(WORKFLOW_DIR))
        && (has_extension(rel, "yml") || has_extension(rel, "yaml"))
}

/// The line without its comment: a `#` at the start or after whitespace.
fn strip_comment(line: &str) -> &str {
    let mut after_space = true;
    for (i, c) in line.char_indices() {
        if c == '#' && after_space {
            return line.get(..i).unwrap_or(line).trim_end();
        }
        after_space = c.is_whitespace();
    }
    line.trim_end()
}

fn indent(line: &str) -> usize {
    line.len().saturating_sub(line.trim_start().len())
}

fn unquote(name: &str) -> &str {
    name.trim().trim_matches(|c| c == '"' || c == '\'')
}

/// Splits `key: value` (or `- key: value`) into its trimmed key and value.
fn key_value(line: &str) -> Option<(&str, &str)> {
    let entry = line.trim().trim_start_matches("- ");
    let (key, value) = entry.split_once(':')?;
    Some((unquote(key), unquote(value)))
}

/// The events a workflow triggers on, each with its 1-based line.
fn triggers(lines: &[&str]) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    let mut rest = lines.iter().enumerate();
    let Some((at, value)) = rest.by_ref().find_map(|(i, line)| {
        let (key, value) = line.split_once(':')?;
        (indent(line) == 0 && unquote(key) == "on").then_some((i, value.trim()))
    }) else {
        return out;
    };
    if !value.is_empty() {
        let list = value.trim_start_matches('[').trim_end_matches(']');
        out.extend(
            list.split(',')
                .map(unquote)
                .filter(|name| !name.is_empty())
                .map(|name| (name.to_owned(), at + 1)),
        );
        return out;
    }
    let mut level = None;
    for (i, line) in rest {
        if line.trim().is_empty() {
            continue;
        }
        let depth = indent(line);
        if depth == 0 {
            break;
        }
        if depth != *level.get_or_insert(depth) {
            continue;
        }
        let entry = line.trim().trim_start_matches("- ");
        let name = unquote(entry.split_once(':').map_or(entry, |(key, _)| key));
        if !name.is_empty() {
            out.push((name.to_owned(), i + 1));
        }
    }
    out
}

/// The list items (`- ...`) of `lines`, as `start..end` index ranges.
fn list_items(lines: &[&str]) -> Vec<Range<usize>> {
    let mut items = Vec::new();
    for (start, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        if !(trimmed.starts_with("- ") || trimmed == "-") {
            continue;
        }
        let dash = indent(line);
        let end = lines
            .iter()
            .enumerate()
            .skip(start + 1)
            .find(|(_, next)| !next.trim().is_empty() && indent(next) <= dash)
            .map_or(lines.len(), |(i, _)| i);
        items.push(start..end);
    }
    items
}

/// Index of the line in `step` that uses `actions/checkout`, if any.
fn checkout_line(lines: &[&str], step: &Range<usize>) -> Option<usize> {
    let first = *lines.get(step.start)?;
    let (key, value) = key_value(first)?;
    if key == "uses" {
        return value.starts_with("actions/checkout@").then_some(step.start);
    }
    let dash = indent(first);
    lines
        .iter()
        .enumerate()
        .take(step.end)
        .skip(step.start + 1)
        .find(|(_, line)| {
            indent(line) == dash + 2
                && key_value(line)
                    .is_some_and(|(k, v)| k == "uses" && v.starts_with("actions/checkout@"))
        })
        .map(|(i, _)| i)
}

fn sets_no_persisted_credentials(lines: &[&str], step: &Range<usize>) -> bool {
    lines
        .get(step.clone())
        .unwrap_or_default()
        .iter()
        .filter_map(|line| key_value(line))
        .any(|(key, value)| key == "persist-credentials" && value == "false")
}

/// The top-level jobs of a workflow, as `start..end` index ranges.
fn jobs(lines: &[&str]) -> Vec<Range<usize>> {
    let Some(header) = lines
        .iter()
        .position(|line| indent(line) == 0 && line.trim_end() == "jobs:")
    else {
        return Vec::new();
    };
    let end = lines
        .iter()
        .enumerate()
        .skip(header + 1)
        .find(|(_, line)| !line.trim().is_empty() && indent(line) == 0)
        .map_or(lines.len(), |(i, _)| i);
    let mut level = None;
    let starts: Vec<usize> = lines
        .iter()
        .enumerate()
        .take(end)
        .skip(header + 1)
        .filter(|(_, line)| !line.trim().is_empty())
        .filter(|(_, line)| indent(line) == *level.get_or_insert_with(|| indent(line)))
        .map(|(i, _)| i)
        .collect();
    starts
        .iter()
        .enumerate()
        .map(|(n, &start)| start..starts.get(n + 1).copied().unwrap_or(end))
        .collect()
}

/// The job-level `if:` of `job`, including the lines of a block scalar.
fn job_condition(lines: &[&str], job: &Range<usize>) -> String {
    let Some(head) = lines.get(job.start) else {
        return String::new();
    };
    let key_indent = indent(head) + 2;
    let body = lines.get(job.start + 1..job.end).unwrap_or_default();
    let Some(at) = body.iter().position(|line| {
        indent(line) == key_indent && key_value(line).is_some_and(|(key, _)| key == "if")
    }) else {
        return String::new();
    };
    let mut condition = body
        .get(at)
        .and_then(|line| key_value(line))
        .map_or_else(String::new, |(_, value)| value.to_owned());
    for line in body.iter().skip(at + 1) {
        if !line.trim().is_empty() && indent(line) <= key_indent {
            break;
        }
        condition.push(' ');
        condition.push_str(line.trim());
    }
    condition
}

fn skips_pull_request(condition: &str) -> bool {
    condition.contains("github.event_name ==") && !condition.contains("pull_request")
}

/// What one workflow file contributes to the check.
struct Workflow {
    findings: Vec<Finding>,
    reviews_pull_requests: bool,
}

fn inspect(rel: &Path, text: &str) -> Workflow {
    let lines: Vec<&str> = text.lines().map(strip_comment).collect();
    let events = triggers(&lines);
    let mut findings: Vec<Finding> = events
        .iter()
        .filter(|(name, _)| name == "pull_request_target")
        .map(|(_, line)| {
            Finding::new(
                CHECK,
                rel,
                Some(*line),
                "pull_request_target runs with a write token and secrets beside pull-request code; use pull_request",
            )
        })
        .collect();
    let on_pull_request = events.iter().any(|(name, _)| name == "pull_request");
    if on_pull_request {
        let other_event_jobs: Vec<Range<usize>> = jobs(&lines)
            .into_iter()
            .filter(|job| skips_pull_request(&job_condition(&lines, job)))
            .collect();
        for step in list_items(&lines) {
            if let Some(at) = checkout_line(&lines, &step)
                && !other_event_jobs.iter().any(|job| job.contains(&at))
                && !sets_no_persisted_credentials(&lines, &step)
            {
                findings.push(Finding::new(
                    CHECK,
                    rel,
                    Some(at + 1),
                    "checkout in a pull_request workflow must set persist-credentials: false",
                ));
            }
        }
    }
    let reviews = lines
        .iter()
        .filter_map(|line| key_value(line))
        .any(|(key, value)| key == "automatic_review" && value == "true");
    Workflow {
        findings,
        reviews_pull_requests: on_pull_request && reviews,
    }
}

/// Reports workflow trust-boundary and automated-review findings for the
/// files under `.github/workflows/`.
///
/// # Errors
///
/// Returns an error when a workflow file cannot be read.
pub fn check(root: &Path, files: &[PathBuf]) -> io::Result<Vec<Finding>> {
    let mut findings = Vec::new();
    let mut any_workflow = false;
    let mut reviewed = false;
    for rel in files.iter().filter(|rel| is_workflow(rel)) {
        any_workflow = true;
        let workflow = inspect(rel, &fs::read_to_string(root.join(rel))?);
        findings.extend(workflow.findings);
        reviewed |= workflow.reviews_pull_requests;
    }
    if any_workflow && !reviewed {
        findings.push(Finding::new(
            CHECK,
            WORKFLOW_DIR,
            None,
            "no pull_request workflow runs an automatic code review (automatic_review: true)",
        ));
    }
    Ok(findings)
}

#[cfg(test)]
mod tests {
    use super::{check, strip_comment, triggers};
    use crate::tests_support::TempDir;
    use std::path::PathBuf;

    const REVIEW: &str = "on:\n  pull_request:\n    types: [opened]\njobs:\n  review:\n    steps:\n      - name: Checkout\n        uses: actions/checkout@abc # v7\n        with:\n          persist-credentials: false\n      - uses: Factory-AI/droid-action@def\n        with:\n          automatic_review: true\n";

    fn names(text: &str) -> Vec<(String, usize)> {
        let lines: Vec<&str> = text.lines().map(strip_comment).collect();
        triggers(&lines)
    }

    fn run(workflows: &[(&str, &str)]) -> Vec<String> {
        let dir = TempDir::new("workflows");
        let mut files = vec![PathBuf::from("README.md")];
        dir.write("README.md", "");
        for (name, text) in workflows {
            let rel = format!(".github/workflows/{name}");
            dir.write(&rel, text);
            files.push(PathBuf::from(rel));
        }
        check(dir.path(), &files)
            .expect("check")
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn comments_are_stripped_but_hashes_inside_words_stay() {
        assert_eq!(strip_comment("  uses: a@b # v7"), "  uses: a@b");
        assert_eq!(strip_comment("# pull_request_target"), "");
        assert_eq!(strip_comment("  run: echo a#b"), "  run: echo a#b");
    }

    #[test]
    fn reads_every_on_form() {
        let pairs = |list: &[(&str, usize)]| -> Vec<(String, usize)> {
            list.iter().map(|(n, l)| ((*n).to_owned(), *l)).collect()
        };
        assert_eq!(names("on: push\n"), pairs(&[("push", 1)]));
        assert_eq!(
            names("name: x\n\"on\": [push, 'pull_request']\n"),
            pairs(&[("push", 2), ("pull_request", 2)])
        );
        assert_eq!(
            names(
                "on:\n  push:\n    branches:\n      - main\n\n  pull_request_review:\njobs: {}\n"
            ),
            pairs(&[("push", 2), ("pull_request_review", 6)])
        );
        assert_eq!(
            names("on: # events\n  - pull_request # PRs\n  - push\n"),
            pairs(&[("pull_request", 2), ("push", 3)])
        );
        assert!(names("name: x\njobs: {}\n").is_empty());
    }

    #[test]
    fn a_reviewed_and_pinned_tree_is_clean() {
        let schedule = "on:\n  schedule:\n    - cron: '0 0 * * 1'\njobs:\n  x:\n    steps:\n      - uses: actions/checkout@abc\n        with:\n          token: t\n";
        assert!(run(&[("review.yml", REVIEW), ("weekly.yaml", schedule)]).is_empty());
        assert!(run(&[]).is_empty());
    }

    #[test]
    fn reports_pull_request_target_at_its_trigger_line() {
        let text = "# pull_request_target is banned\non:\n  pull_request_target:\n  pull_request_review:\n";
        assert_eq!(
            run(&[("review.yml", REVIEW), ("target.yml", text)]),
            vec![
                "workflows: .github/workflows/target.yml:3: pull_request_target runs with a write token and secrets beside pull-request code; use pull_request"
            ]
        );
    }

    #[test]
    fn reports_checkouts_that_persist_credentials_in_pull_request_workflows() {
        let text = "on: [pull_request]\njobs:\n  a:\n    steps:\n      - uses: actions/checkout@abc\n      - name: Persisted\n        uses: actions/checkout@abc\n        with:\n          persist-credentials: true\n      - name: Clean\n        uses: actions/checkout@abc\n        with:\n          persist-credentials: \"false\"\n      - name: Other\n        uses: actions/setup-node@abc\n";
        assert_eq!(
            run(&[("review.yml", REVIEW), ("build.yml", text)]),
            vec![
                "workflows: .github/workflows/build.yml:5: checkout in a pull_request workflow must set persist-credentials: false",
                "workflows: .github/workflows/build.yml:7: checkout in a pull_request workflow must set persist-credentials: false",
            ]
        );
    }

    #[test]
    fn skips_checkouts_in_jobs_that_never_run_on_pull_requests() {
        let text = "on:\n  pull_request:\n  issues:\njobs:\n  test:\n    if: github.event_name == 'pull_request'\n    steps:\n      - uses: actions/checkout@abc\n  push:\n    if: >-\n      github.event_name == 'issues' ||\n      github.event_name == 'workflow_dispatch'\n    steps:\n      - uses: actions/checkout@abc\n        with:\n          token: t\n  always:\n    if: github.event_name != 'issues'\n    steps:\n      - uses: actions/checkout@abc\nenv: {}\n";
        assert_eq!(
            run(&[("review.yml", REVIEW), ("mixed.yml", text)]),
            vec![
                "workflows: .github/workflows/mixed.yml:8: checkout in a pull_request workflow must set persist-credentials: false",
                "workflows: .github/workflows/mixed.yml:20: checkout in a pull_request workflow must set persist-credentials: false",
            ]
        );
    }

    #[test]
    fn reports_a_missing_reviewer_even_when_another_event_reviews() {
        let pushed = REVIEW.replace("pull_request:", "push:");
        assert_eq!(
            run(&[("review.yml", &pushed)]),
            vec![
                "workflows: .github/workflows: no pull_request workflow runs an automatic code review (automatic_review: true)"
            ]
        );
        let disabled = REVIEW.replace("automatic_review: true", "automatic_review: false");
        assert_eq!(run(&[("review.yml", &disabled)]).len(), 1);
    }

    #[test]
    fn ignores_files_outside_the_workflow_directory() {
        let dir = TempDir::new("workflows-other");
        dir.write(".github/dependabot.yml", "on: [pull_request_target]\n");
        let files = vec![
            PathBuf::from(".github/dependabot.yml"),
            PathBuf::from(".github/workflows/notes.md"),
        ];
        assert!(check(dir.path(), &files).expect("check").is_empty());
    }

    #[test]
    fn unreadable_workflow_is_an_error() {
        let dir = TempDir::new("workflows-missing");
        assert!(check(dir.path(), &[PathBuf::from(".github/workflows/gone.yml")]).is_err());
    }
}
