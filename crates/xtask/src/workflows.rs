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

/// Splits a YAML flow sequence (`[a, b]`) into unquoted, non-empty items.
fn flow_items(chunk: &str) -> impl Iterator<Item = &str> {
    chunk
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(unquote)
        .filter(|item| !item.is_empty())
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
        let push_flow = |out: &mut Vec<(String, usize)>, chunk: &str, line_no: usize| {
            out.extend(flow_items(chunk).map(|name| (name.to_owned(), line_no)));
        };
        push_flow(&mut out, value, at + 1);
        if value.starts_with('[') && !value.contains(']') {
            for (i, line) in rest {
                if !line.trim().is_empty() && indent(line) == 0 {
                    break;
                }
                push_flow(&mut out, line, i + 1);
                if line.contains(']') {
                    break;
                }
            }
        }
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

/// Index of the line in `step` that uses an action starting with `action_prefix`, if any.
fn step_uses_line(lines: &[&str], step: &Range<usize>, action_prefix: &str) -> Option<usize> {
    let first = *lines.get(step.start)?;
    let (key, value) = key_value(first)?;
    if key == "uses" {
        return value.starts_with(action_prefix).then_some(step.start);
    }
    let dash = indent(first);
    lines
        .iter()
        .enumerate()
        .take(step.end)
        .skip(step.start + 1)
        .find(|(_, line)| {
            indent(line) == dash + 2
                && key_value(line).is_some_and(|(k, v)| k == "uses" && v.starts_with(action_prefix))
        })
        .map(|(i, _)| i)
}

fn step_uses_exact(lines: &[&str], step: &Range<usize>, expected: &str) -> bool {
    step_uses_line(lines, step, "")
        .and_then(|index| lines.get(index).copied())
        .and_then(key_value)
        .is_some_and(|(key, value)| key == "uses" && value == expected)
}

/// Value of `input_key` under `step`'s `with:` mapping (ignoring unrelated mappings and scalars).
fn step_with_input<'a>(
    lines: &'a [&'a str],
    step: &Range<usize>,
    input_key: &str,
) -> Option<&'a str> {
    let step_lines = lines.get(step.clone())?;
    let first = *step_lines.first()?;
    let dash = indent(first);
    let step_key_indent = dash + 2;
    for (idx, line) in step_lines.iter().enumerate() {
        let expected_indent = if idx == 0 && line.trim_start().starts_with("- ") {
            dash
        } else {
            step_key_indent
        };
        let Some((key, value)) = (indent(line) == expected_indent)
            .then(|| key_value(line))
            .flatten()
        else {
            continue;
        };
        if key != "with" {
            continue;
        }
        if value.starts_with('{') && value.ends_with('}') {
            let flow = value.trim_start_matches('{').trim_end_matches('}');
            return flow
                .split(',')
                .filter_map(key_value)
                .find_map(|(k, v)| (k == input_key).then_some(v));
        }
        if !value.is_empty() {
            return None;
        }
        let mut child_indent = None;
        for inner in step_lines.iter().skip(idx + 1) {
            if inner.trim().is_empty() {
                continue;
            }
            let d = indent(inner);
            if d <= expected_indent {
                break;
            }
            let level = *child_indent.get_or_insert(d);
            if d == level
                && let Some((k, v)) = key_value(inner)
                && k == input_key
            {
                return Some(v);
            }
        }
        return None;
    }
    None
}

fn sets_no_persisted_credentials(lines: &[&str], step: &Range<usize>) -> bool {
    step_with_input(lines, step, "persist-credentials") == Some("false")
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

/// The `if:` expression of a job or step block, including lines of a block scalar.
fn if_condition(lines: &[&str], block: &Range<usize>) -> String {
    let Some(head) = lines.get(block.start) else {
        return String::new();
    };
    let head_trimmed = head.trim_start();
    let key_indent = indent(head) + 2;
    if head_trimmed.starts_with("- ")
        && let Some((k, v)) = key_value(head)
        && k == "if"
    {
        return v.to_owned();
    }
    let body = lines.get(block.start + 1..block.end).unwrap_or_default();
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

fn branch_excludes_pull_request(branch: &str) -> bool {
    branch.split("&&").any(|conjunct| {
        let trimmed = conjunct
            .trim()
            .trim_matches(|c| c == '(' || c == ')')
            .trim();
        let Some((lhs, rhs)) = trimmed.split_once("==") else {
            return false;
        };
        if lhs.trim() != "github.event_name" {
            return false;
        }
        let event = unquote(rhs);
        !event.is_empty() && !event.contains("pull_request")
    })
}

fn skips_pull_request(condition: &str) -> bool {
    let expr = condition
        .trim()
        .trim_start_matches(['|', '>', '-', '+'])
        .trim();
    if expr.is_empty() || expr.contains("pull_request") {
        return false;
    }
    let branches: Vec<&str> = expr.split("||").collect();
    !branches.is_empty() && branches.into_iter().all(branch_excludes_pull_request)
}

fn normalize_condition(condition: &str) -> String {
    let mut expr = condition
        .trim()
        .trim_start_matches(['|', '>', '-', '+'])
        .trim();
    if let Some(inner) = expr.strip_prefix("${{").and_then(|s| s.strip_suffix("}}")) {
        expr = inner.trim();
    }
    expr.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

fn is_disabled_condition(condition: &str) -> bool {
    let normalized = normalize_condition(condition);
    if normalized.is_empty() {
        return false;
    }
    normalized.split("||").all(|branch| {
        branch.split("&&").any(|conjunct| {
            let token = conjunct
                .trim()
                .trim_matches(|c| c == '(' || c == ')')
                .trim();
            matches!(token, "false" | "!true" | "0" | "''" | "\"\"" | "null")
        })
    })
}

fn pinned_local_reviewer(
    lines: &[&str],
    step: &Range<usize>,
    job: &Range<usize>,
    steps: &[Range<usize>],
) -> bool {
    let step_cond = normalize_condition(&if_condition(lines, step));
    step_uses_exact(lines, step, "./.reports/droid-action")
        && steps.iter().any(|checkout| {
            let checkout_cond = if_condition(lines, checkout);
            let norm_checkout = normalize_condition(&checkout_cond);
            let condition_matches = norm_checkout.is_empty()
                || matches!(norm_checkout.as_str(), "true" | "success()" | "always()")
                || norm_checkout == step_cond;
            job.contains(&checkout.start)
                && checkout.end <= step.start
                && !is_disabled_condition(&checkout_cond)
                && !skips_pull_request(&checkout_cond)
                && !skips_review_action(&checkout_cond)
                && condition_matches
                && step_uses_line(lines, checkout, "actions/checkout@").is_some()
                && step_with_input(lines, checkout, "repository") == Some("Factory-AI/droid-action")
                && step_with_input(lines, checkout, "path") == Some(".reports/droid-action")
                && step_with_input(lines, checkout, "ref").is_some_and(|sha| {
                    sha.len() == 40 && sha.bytes().all(|byte| byte.is_ascii_hexdigit())
                })
        })
}

/// What one workflow file contributes to the check.
struct Workflow {
    findings: Vec<Finding>,
    reviews_pull_requests: bool,
}

const REQUIRED_REVIEW_ACTIONS: [&str; 4] =
    ["opened", "ready_for_review", "reopened", "synchronize"];

fn apply_concurrency_field<'a>(
    key: &str,
    value: &'a str,
    cancel: &mut bool,
    group: &mut Option<&'a str>,
) {
    if key == "cancel-in-progress" && value == "true" {
        *cancel = true;
    } else if key == "group" {
        *group = Some(value);
    }
}

/// Returns `true` when `on.pull_request.types` explicitly subscribes to all
/// four required review activity types (`opened`, `ready_for_review`,
/// `reopened`, and `synchronize`). Default `pull_request` omits
/// `ready_for_review`, so it returns `false`.
fn pull_request_triggers_review_events(lines: &[&str]) -> bool {
    let mut rest = lines.iter();
    let Some(on_line) = rest.by_ref().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        (indent(line) == 0 && unquote(key) == "on").then_some(value.trim())
    }) else {
        return false;
    };
    if !on_line.is_empty() {
        return false;
    }
    let Some((pr_indent, pr_value)) = rest.by_ref().find_map(|line| {
        if line.trim().is_empty() {
            return None;
        }
        let d = indent(line);
        if d == 0 {
            return None;
        }
        let (key, value) = line.split_once(':')?;
        (unquote(key) == "pull_request").then_some((d, value.trim()))
    }) else {
        return false;
    };
    let mut seen: Vec<&str> = Vec::new();
    if !pr_value.is_empty() {
        let Some(inner) = pr_value.strip_prefix('{').and_then(|s| s.strip_suffix('}')) else {
            return false;
        };
        if let Some((key, value)) = inner.split_once(':')
            && unquote(key) == "types"
        {
            seen.extend(flow_items(value));
        }
        return REQUIRED_REVIEW_ACTIONS
            .iter()
            .all(|required| seen.contains(required));
    }
    let mut child_iter = rest;
    while let Some(line) = child_iter.next() {
        if line.trim().is_empty() {
            continue;
        }
        let d = indent(line);
        if d <= pr_indent {
            break;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if unquote(key) != "types" {
            continue;
        }
        let v = value.trim();
        if v.is_empty() {
            for next in child_iter.by_ref() {
                if next.trim().is_empty() {
                    continue;
                }
                let next_indent = indent(next);
                let trimmed = next.trim_start();
                let is_seq_item = trimmed.starts_with("- ") || trimmed == "-";
                if next_indent < d || (next_indent == d && !is_seq_item) {
                    break;
                }
                if is_seq_item {
                    seen.push(unquote(trimmed.trim_start_matches("- ")));
                }
            }
        } else {
            seen.extend(flow_items(v));
            if v.starts_with('[') && !v.contains(']') {
                for next in child_iter.by_ref() {
                    if !next.trim().is_empty() && indent(next) <= d {
                        break;
                    }
                    seen.extend(flow_items(next));
                    if next.contains(']') {
                        break;
                    }
                }
            }
        }
    }
    REQUIRED_REVIEW_ACTIONS
        .iter()
        .all(|required| seen.contains(required))
}

/// Returns `true` when top-level `concurrency:` sets `cancel-in-progress: true`
/// and uses a stable PR-scoped `group` containing
/// `github.event.pull_request.number` or `github.ref` (without `github.sha` or
/// `github.event.pull_request.head.sha`).
fn cancels_pr_in_progress(lines: &[&str]) -> bool {
    let mut rest = lines.iter();
    let Some(value) = rest.by_ref().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        (indent(line) == 0 && unquote(key) == "concurrency").then_some(value.trim())
    }) else {
        return false;
    };
    let mut cancel = false;
    let mut group: Option<&str> = None;
    if let Some(inner) = value.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
        for (k, v) in inner.split(',').filter_map(key_value) {
            apply_concurrency_field(k, v, &mut cancel, &mut group);
        }
    } else if value.is_empty() {
        for line in rest {
            if line.trim().is_empty() {
                continue;
            }
            if indent(line) == 0 {
                break;
            }
            if let Some((k, v)) = key_value(line) {
                apply_concurrency_field(k, v, &mut cancel, &mut group);
            }
        }
    }
    cancel
        && group.is_some_and(|g| {
            (g.contains("github.event.pull_request.number") || g.contains("github.ref"))
                && !g.contains("github.sha")
                && !g.contains("github.event.pull_request.head.sha")
        })
}

fn branch_admits_action(branch: &str, action: &str) -> bool {
    if skips_pull_request(branch) {
        return false;
    }
    for clause in branch.split("&&") {
        let clause = clause.trim();
        if let Some((lhs, rhs)) = clause.split_once("!=")
            && lhs.trim().ends_with("github.event.action")
            && unquote(rhs.trim().trim_end_matches(')')) == action
        {
            return false;
        }
        if let Some((lhs, rhs)) = clause.split_once("==")
            && lhs.trim().ends_with("github.event.action")
            && unquote(rhs.trim().trim_end_matches(')')) != action
        {
            return false;
        }
    }
    true
}

/// Returns `true` when an `if:` expression excludes any required PR review
/// action via `github.event.action`.
fn skips_review_action(condition: &str) -> bool {
    if !condition.contains("github.event.action") {
        return false;
    }
    REQUIRED_REVIEW_ACTIONS.iter().any(|action| {
        !condition
            .split("||")
            .any(|branch| branch_admits_action(branch, action))
    })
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
    let all_jobs = jobs(&lines);
    let all_steps = list_items(&lines);
    if on_pull_request {
        let other_event_jobs: Vec<&Range<usize>> = all_jobs
            .iter()
            .filter(|job| skips_pull_request(&if_condition(&lines, job)))
            .collect();
        for step in &all_steps {
            if let Some(at) = step_uses_line(&lines, step, "actions/checkout@")
                && !other_event_jobs.iter().any(|job| job.contains(&at))
                && !skips_pull_request(&if_condition(&lines, step))
                && !sets_no_persisted_credentials(&lines, step)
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
    let reviews_pull_requests = on_pull_request
        && pull_request_triggers_review_events(&lines)
        && cancels_pr_in_progress(&lines)
        && all_jobs
            .iter()
            .filter(|job| {
                let cond = if_condition(&lines, job);
                !is_disabled_condition(&cond)
                    && !skips_pull_request(&cond)
                    && !skips_review_action(&cond)
            })
            .any(|job| {
                all_steps
                    .iter()
                    .filter(|step| job.contains(&step.start))
                    .any(|step| {
                        let cond = if_condition(&lines, step);
                        !is_disabled_condition(&cond)
                            && !skips_pull_request(&cond)
                            && !skips_review_action(&cond)
                            && (step_uses_line(&lines, step, "Factory-AI/droid-action@").is_some()
                                || pinned_local_reviewer(&lines, step, job, &all_steps))
                            && step_with_input(&lines, step, "automatic_review") == Some("true")
                    })
            });
    Workflow {
        findings,
        reviews_pull_requests,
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

    const REVIEW: &str = "on:\n  pull_request:\n    types: [opened, ready_for_review, reopened, synchronize]\nconcurrency:\n  group: ${{ github.workflow }}-${{ github.event.pull_request.number || github.ref }}\n  cancel-in-progress: true\njobs:\n  review:\n    steps:\n      - name: Checkout\n        uses: actions/checkout@abc # v7\n        with:\n          persist-credentials: false\n      - uses: Factory-AI/droid-action@def\n        with:\n          automatic_review: true\n";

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
    fn local_review_requires_an_earlier_pinned_upstream_checkout_in_the_same_job() {
        let local = REVIEW.replace("Factory-AI/droid-action@def", "./.reports/droid-action");
        assert_eq!(run(&[("review.yml", &local)]).len(), 1);
        let checkout = "      - uses: actions/checkout@abc\n        with:\n          repository: Factory-AI/droid-action\n          ref: 035954f0d86a72304d87a75a8625aa34699e1274\n          path: .reports/droid-action\n          persist-credentials: false\n";
        let pinned = local.replace(
            "      - uses: ./.reports/droid-action",
            &format!("{checkout}      - uses: ./.reports/droid-action"),
        );
        assert!(run(&[("review.yml", &pinned)]).is_empty());
        for invalid in [
            pinned.replace("035954f0d86a72304d87a75a8625aa34699e1274", "main"),
            pinned.replace(
                "repository: Factory-AI/droid-action",
                "repository: other/action",
            ),
            pinned.replace("path: .reports/droid-action", "path: .reports/other"),
            pinned.replace("./.reports/droid-action", "./.reports/droid-action-other"),
            pinned.replace(
                "        with:\n          repository:",
                "        if: github.event_name == 'push'\n        with:\n          repository:",
            ),
            format!("{local}{checkout}"),
        ] {
            assert_eq!(run(&[("review.yml", &invalid)]).len(), 1);
        }
    }

    #[test]
    fn the_repository_review_workflow_is_recognized() {
        let text = include_str!("../../../.github/workflows/droid-review.yml");
        assert!(run(&[("droid-review.yml", text)]).is_empty());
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
    fn wrapped_flow_sequences_report_exact_trigger_lines_and_checkouts() {
        let wrapped_target = "on: [push,\n  pull_request_target]\njobs: {}\n";
        assert_eq!(
            run(&[("review.yml", REVIEW), ("target.yml", wrapped_target)]),
            vec![
                "workflows: .github/workflows/target.yml:2: pull_request_target runs with a write token and secrets beside pull-request code; use pull_request"
            ]
        );
        let wrapped_pr = "on: [push,\n  pull_request]\njobs:\n  build:\n    steps:\n      - uses: actions/checkout@abc\n";
        assert_eq!(
            run(&[("review.yml", REVIEW), ("build.yml", wrapped_pr)]),
            vec![
                "workflows: .github/workflows/build.yml:6: checkout in a pull_request workflow must set persist-credentials: false"
            ]
        );
    }

    #[test]
    fn ambiguous_or_conditions_and_scalar_notes_do_not_bypass_checkout_check() {
        let or_owner = "on: [pull_request, issues]\njobs:\n  build:\n    if: github.event_name == 'issues' || github.repository_owner == 'LesserLasagna'\n    steps:\n      - uses: actions/checkout@abc\n";
        assert_eq!(
            run(&[("review.yml", REVIEW), ("bypass.yml", or_owner)]),
            vec![
                "workflows: .github/workflows/bypass.yml:6: checkout in a pull_request workflow must set persist-credentials: false"
            ]
        );
        let scalar_note = "on: [pull_request]\njobs:\n  build:\n    steps:\n      - uses: actions/checkout@abc\n        env:\n          NOTE: |\n            persist-credentials: 'false'\n";
        assert_eq!(
            run(&[("review.yml", REVIEW), ("note.yml", scalar_note)]),
            vec![
                "workflows: .github/workflows/note.yml:5: checkout in a pull_request workflow must set persist-credentials: false"
            ]
        );
    }

    #[test]
    fn push_only_review_job_does_not_satisfy_pull_request_review_requirement() {
        let push_guarded = "on: [push, pull_request]\njobs:\n  review:\n    if: github.event_name == 'push'\n    steps:\n      - uses: actions/checkout@abc\n        with:\n          persist-credentials: false\n      - uses: Factory-AI/droid-action@def\n        with:\n          automatic_review: true\n";
        assert_eq!(
            run(&[("review.yml", push_guarded)]),
            vec![
                "workflows: .github/workflows: no pull_request workflow runs an automatic code review (automatic_review: true)"
            ]
        );
    }

    #[test]
    fn reports_review_workflow_missing_required_activity_types() {
        let missing_sync = REVIEW.replace(", synchronize", "");
        assert_eq!(run(&[("review.yml", &missing_sync)]).len(), 1);
        let missing_ready = REVIEW.replace("ready_for_review, ", "");
        assert_eq!(run(&[("review.yml", &missing_ready)]).len(), 1);
        let default_pr = REVIEW.replace(
            "    types: [opened, ready_for_review, reopened, synchronize]\n",
            "",
        );
        assert_eq!(run(&[("review.yml", &default_pr)]).len(), 1);
    }

    #[test]
    fn accepts_inline_mapping_ref_group_and_or_action_guard() {
        let inline_pr = REVIEW.replace(
            "  pull_request:\n    types: [opened, ready_for_review, reopened, synchronize]",
            "  pull_request: {types: [opened, ready_for_review, reopened, synchronize]}",
        );
        assert!(run(&[("review.yml", &inline_pr)]).is_empty());
        let ref_group = REVIEW.replace(
            "${{ github.workflow }}-${{ github.event.pull_request.number || github.ref }}",
            "${{ github.workflow }}-${{ github.ref }}",
        );
        assert!(run(&[("review.yml", &ref_group)]).is_empty());
        let or_guard = REVIEW.replace(
            "  review:\n    steps:",
            "  review:\n    if: github.event_name == 'pull_request' || github.event.action == 'created'\n    steps:",
        );
        assert!(run(&[("review.yml", &or_guard)]).is_empty());
    }

    #[test]
    fn accepts_indentless_activity_list_under_types() {
        let indentless = REVIEW.replace(
            "    types: [opened, ready_for_review, reopened, synchronize]",
            "    types:\n    - opened\n    - ready_for_review\n    - reopened\n    - synchronize",
        );
        assert!(run(&[("review.yml", &indentless)]).is_empty());
    }

    #[test]
    fn reports_review_workflow_without_pr_scoped_cancel_in_progress() {
        let no_cancel = REVIEW.replace("cancel-in-progress: true", "cancel-in-progress: false");
        assert_eq!(run(&[("review.yml", &no_cancel)]).len(), 1);
        let constant_group = REVIEW.replace(
            "${{ github.workflow }}-${{ github.event.pull_request.number || github.ref }}",
            "review",
        );
        assert_eq!(run(&[("review.yml", &constant_group)]).len(), 1);
        let sha_group = REVIEW.replace(
            "${{ github.workflow }}-${{ github.event.pull_request.number || github.ref }}",
            "${{ github.event.pull_request.number }}-${{ github.sha }}",
        );
        assert_eq!(run(&[("review.yml", &sha_group)]).len(), 1);
    }

    #[test]
    fn reports_review_workflow_that_skips_synchronize_action() {
        let skipped_job = REVIEW.replace(
            "  review:\n    steps:",
            "  review:\n    if: github.event.action != 'synchronize'\n    steps:",
        );
        assert_eq!(run(&[("review.yml", &skipped_job)]).len(), 1);
        let skipped_step = REVIEW.replace(
            "      - uses: Factory-AI/droid-action@def",
            "      - uses: Factory-AI/droid-action@def\n        if: github.event.action != 'synchronize'",
        );
        assert_eq!(run(&[("review.yml", &skipped_step)]).len(), 1);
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
    fn reports_pinned_local_reviewer_with_disabled_or_mismatched_checkout_condition() {
        let base_local = "\
on:
  pull_request:
    types: [opened, ready_for_review, reopened, synchronize]
concurrency:
  group: ${{ github.workflow }}-${{ github.event.pull_request.number || github.ref }}
  cancel-in-progress: true
jobs:
  review:
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1
        if: CHECKOUT_IF
        with:
          repository: Factory-AI/droid-action
          ref: 035954f0d86a72304d87a75a8625aa34699e1274
          path: .reports/droid-action
          persist-credentials: false
      - uses: ./.reports/droid-action
        if: steps.key.outputs.present == 'true'
        with:
          automatic_review: true
";
        let valid = base_local.replace("CHECKOUT_IF", "steps.key.outputs.present == 'true'");
        assert!(run(&[("review.yml", &valid)]).is_empty());

        for bad in [
            "false",
            "${{ false }}",
            "${{ !true }}",
            "0",
            "github.event.action != 'synchronize'",
            "steps.other.outputs.enabled == 'true'",
        ] {
            let yaml = base_local.replace("CHECKOUT_IF", bad);
            assert_eq!(
                run(&[("review.yml", &yaml)]).len(),
                1,
                "expected rejection for checkout if: {bad}"
            );
        }

        let disabled_step = REVIEW.replace(
            "      - uses: Factory-AI/droid-action@def",
            "      - uses: Factory-AI/droid-action@def\n        if: ${{ false }}",
        );
        assert_eq!(run(&[("review.yml", &disabled_step)]).len(), 1);
    }

    #[test]
    fn unreadable_workflow_is_an_error() {
        let dir = TempDir::new("workflows-missing");
        assert!(check(dir.path(), &[PathBuf::from(".github/workflows/gone.yml")]).is_err());
    }
}
