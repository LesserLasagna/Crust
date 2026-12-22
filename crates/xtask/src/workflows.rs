//! GitHub Actions workflow checks (documented in `docs/code-review.md`):
//!
//! - no workflow triggers on `pull_request_target`, which runs with a write
//!   token and secrets beside pull-request code;
//! - every `actions/checkout` step in a job that can run on `pull_request`
//!   sets `persist-credentials: false`; a job whose `if:` guard evaluates to
//!   false for `github.event_name == 'pull_request'` never runs there;
//! - some `pull_request` workflow runs an automatic code review
//!   (`automatic_review: true`) on all four required PR activity types and
//!   cancels superseded runs on push.
//!
//! Workflow structure is read from the YAML subset GitHub Actions workflows
//! use, while inline flow mappings, `concurrency.group` property references,
//! and `if:` boolean/comparison expressions use dedicated structured parsers.

mod grammar;

use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};

use self::grammar::{
    FlowSeqScanner, REQUIRED_REVIEW_ACTIONS, decode_yaml_scalar, flow_items,
    group_references_property, normalize_condition, parse_flow_mapping,
    parse_flow_mapping_with_lines, skips_pull_request, skips_review_action,
    strip_yaml_comment as strip_comment, unquote,
};
use crate::Finding;
use crate::files::has_extension;

const CHECK: &str = "workflows";
const WORKFLOW_DIR: &str = ".github/workflows";

fn is_workflow(rel: &Path) -> bool {
    rel.parent() == Some(Path::new(WORKFLOW_DIR))
        && (has_extension(rel, "yml") || has_extension(rel, "yaml"))
}

fn indent(line: &str) -> usize {
    line.len().saturating_sub(line.trim_start().len())
}

/// Splits `key: value` (or `- key: value`) into its unquoted key and raw trimmed value.
fn raw_key_value(line: &str) -> Option<(&str, &str)> {
    let entry = line.trim().trim_start_matches("- ");
    let (key, value) = entry.split_once(':')?;
    Some((unquote(key), value.trim()))
}

/// Splits `key: value` (or `- key: value`) into its trimmed unquoted key and value.
fn key_value(line: &str) -> Option<(&str, &str)> {
    let (key, value) = raw_key_value(line)?;
    Some((key, unquote(value)))
}

fn collect_flow_seq_triggers<'a>(
    first_line: usize,
    first_chunk: &str,
    rest: impl Iterator<Item = (usize, &'a &'a str)>,
) -> Vec<(String, usize)> {
    let mut scanner = FlowSeqScanner::new();
    if !scanner.feed_line(first_line, first_chunk) {
        for (i, line) in rest {
            if !line.trim().is_empty() && indent(line) == 0 && !line.trim_start().starts_with(']') {
                break;
            }
            if scanner.feed_line(i + 1, line) {
                break;
            }
        }
    }
    scanner.finish()
}

fn collect_flow_map_triggers<'a>(
    first_line: usize,
    first_chunk: &str,
    rest: impl Iterator<Item = (usize, &'a &'a str)>,
) -> Vec<(String, usize)> {
    let mut flow = first_chunk.trim().to_owned();
    if let Some(parsed) = parse_flow_mapping_with_lines(&flow) {
        return parsed
            .into_iter()
            .map(|(k, offset, _)| (k, first_line + offset))
            .collect();
    }
    for (_, line) in rest {
        let trimmed = line.trim();
        if !trimmed.is_empty() && indent(line) == 0 && !trimmed.starts_with('}') {
            break;
        }
        flow.push('\n');
        flow.push_str(trimmed);
        if trimmed.ends_with('}')
            && let Some(parsed) = parse_flow_mapping_with_lines(&flow)
        {
            return parsed
                .into_iter()
                .map(|(k, offset, _)| (k, first_line + offset))
                .collect();
        }
    }
    Vec::new()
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
        if value.starts_with('[') {
            out.extend(collect_flow_seq_triggers(at + 1, value, rest));
        } else if value.starts_with('{') {
            out.extend(collect_flow_map_triggers(at + 1, value, rest));
        } else if let Some(decoded) = decode_yaml_scalar(value)
            && !decoded.is_empty()
        {
            out.push((decoded, at + 1));
        }
        return out;
    }
    let mut level = None;
    for (i, line) in rest.by_ref() {
        if line.trim().is_empty() {
            continue;
        }
        let depth = indent(line);
        if depth == 0 {
            break;
        }
        if level.is_none() {
            let trimmed = line.trim_start();
            if trimmed.starts_with('[') {
                out.extend(collect_flow_seq_triggers(i + 1, trimmed, rest));
                return out;
            }
            if trimmed.starts_with('{') {
                out.extend(collect_flow_map_triggers(i + 1, trimmed, rest));
                return out;
            }
        }
        if depth != *level.get_or_insert(depth) {
            continue;
        }
        let entry = line.trim().trim_start_matches("- ");
        if let Some(name) = decode_yaml_scalar(entry.split_once(':').map_or(entry, |(key, _)| key))
            && !name.is_empty()
        {
            out.push((name, i + 1));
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
            return parse_flow_mapping(value)?
                .into_iter()
                .find_map(|(k, v)| (k == input_key).then(|| unquote(v)));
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

/// Joins indented continuation lines of an `if:` scalar (preserving YAML 1.2
/// blank-line folding, double-quoted `\` line continuations, and trailing
/// comments after a closing quote) before YAML scalar decoding.
fn decode_if_continuations(head_val: &str, rest: &[&str], key_indent: usize) -> Option<String> {
    let mut raw = head_val.to_owned();
    let trimmed_head = raw.trim_start();
    let double_quoted = trimmed_head.starts_with('"');
    let quoted = double_quoted || trimmed_head.starts_with('\'');
    let mut blank_lines: usize = 0;
    for line in rest {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            blank_lines += 1;
            continue;
        }
        if indent(line) <= key_indent {
            break;
        }
        let trailing_backslashes = raw.bytes().rev().take_while(|&b| b == b'\\').count();
        if double_quoted && blank_lines == 0 && trailing_backslashes % 2 == 1 {
            raw.pop();
            raw.push_str(line.trim_start());
        } else if quoted && blank_lines > 0 {
            for _ in 0..blank_lines {
                raw.push('\n');
            }
            raw.push_str(trimmed);
        } else {
            raw.push(' ');
            raw.push_str(trimmed);
        }
        blank_lines = 0;
    }
    if quoted {
        decode_yaml_scalar(strip_comment(&raw))
    } else {
        decode_yaml_scalar(&raw)
    }
}

/// The `if:` expression of a job or step block, including lines of a block
/// or wrapped quoted scalar. Returns `Some(String::new())` when absent, and
/// `None` when a double-quoted scalar contains an unsupported or malformed YAML escape.
fn if_condition(lines: &[&str], block: &Range<usize>) -> Option<String> {
    let Some(head) = lines.get(block.start) else {
        return Some(String::new());
    };
    let head_trimmed = head.trim_start();
    let key_indent = indent(head) + 2;
    let body = lines.get(block.start + 1..block.end).unwrap_or_default();
    if head_trimmed.starts_with("- ")
        && let Some((k, v)) = raw_key_value(head)
        && k == "if"
    {
        return decode_if_continuations(v, body, key_indent);
    }
    let Some(at) = body.iter().position(|line| {
        indent(line) == key_indent && raw_key_value(line).is_some_and(|(key, _)| key == "if")
    }) else {
        return Some(String::new());
    };
    let head_val = body
        .get(at)
        .and_then(|line| raw_key_value(line))
        .map_or("", |(_, value)| value);
    decode_if_continuations(head_val, body.get(at + 1..).unwrap_or_default(), key_indent)
}

fn pinned_local_reviewer(
    lines: &[&str],
    step: &Range<usize>,
    job: &Range<usize>,
    steps: &[Range<usize>],
) -> bool {
    let Some(step_cond_raw) = if_condition(lines, step) else {
        return false;
    };
    let step_cond = normalize_condition(&step_cond_raw);
    step_uses_exact(lines, step, "./.reports/droid-action")
        && steps.iter().any(|checkout| {
            let Some(checkout_cond) = if_condition(lines, checkout) else {
                return false;
            };
            let norm_checkout = normalize_condition(&checkout_cond);
            let condition_matches = norm_checkout.is_empty()
                || matches!(norm_checkout.as_str(), "true" | "success()" | "always()")
                || norm_checkout == step_cond;
            job.contains(&checkout.start)
                && checkout.end <= step.start
                && !skips_review_action(Some(&checkout_cond))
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

fn collect_inline_pr_types<'a>(
    pr_value: &'a str,
    pr_indent: usize,
    rest: std::slice::Iter<'a, &'a str>,
) -> Option<Vec<String>> {
    let wrapped_flow;
    let flow_text = if pr_value.starts_with('{') && !pr_value.ends_with('}') {
        let mut buf = pr_value.to_owned();
        for next in rest {
            let trimmed = next.trim();
            if !trimmed.is_empty() && indent(next) <= pr_indent && !trimmed.starts_with('}') {
                break;
            }
            buf.push('\n');
            buf.push_str(trimmed);
            if trimmed.ends_with('}') {
                break;
            }
        }
        wrapped_flow = buf;
        wrapped_flow.as_str()
    } else {
        pr_value
    };
    let entries = parse_flow_mapping(flow_text)?;
    let types = entries
        .into_iter()
        .find(|(k, _)| k == "types")
        .map(|(_, value)| flow_items(value))
        .unwrap_or_default();
    Some(types)
}

fn collect_block_pr_types<'a>(
    pr_indent: usize,
    mut child_iter: std::slice::Iter<'a, &'a str>,
) -> Vec<String> {
    let mut seen = Vec::new();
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
                    seen.push(unquote(trimmed.trim_start_matches("- ")).to_owned());
                }
            }
        } else if v.starts_with('[') {
            let mut scanner = FlowSeqScanner::new();
            if !scanner.feed_line(1, v) {
                for next in child_iter.by_ref() {
                    if !next.trim().is_empty() && indent(next) <= d {
                        break;
                    }
                    if scanner.feed_line(1, next) {
                        break;
                    }
                }
            }
            seen.extend(scanner.finish().into_iter().map(|(item, _)| item));
        } else {
            seen.extend(flow_items(v));
        }
    }
    seen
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
    let seen = if on_line.starts_with('{') {
        let Some(on_entries) = parse_flow_mapping(on_line) else {
            return false;
        };
        let Some((_, pr_val)) = on_entries.into_iter().find(|(k, _)| k == "pull_request") else {
            return false;
        };
        let Some(types) = collect_inline_pr_types(pr_val, 0, [].iter()) else {
            return false;
        };
        types
    } else if !on_line.is_empty() {
        return false;
    } else {
        let mut pr_entry = None;
        for line in rest.by_ref() {
            if line.trim().is_empty() {
                continue;
            }
            let d = indent(line);
            if d == 0 {
                break;
            }
            if let Some((key, value)) = line.split_once(':')
                && unquote(key) == "pull_request"
            {
                pr_entry = Some((d, value.trim()));
                break;
            }
        }
        let Some((pr_indent, pr_value)) = pr_entry else {
            return false;
        };
        if pr_value.is_empty() {
            collect_block_pr_types(pr_indent, rest)
        } else {
            let Some(types) = collect_inline_pr_types(pr_value, pr_indent, rest) else {
                return false;
            };
            types
        }
    };
    REQUIRED_REVIEW_ACTIONS
        .iter()
        .all(|required| seen.iter().any(|item| item == required))
}

/// Returns `true` when top-level `concurrency:` sets `cancel-in-progress: true`
/// and uses a stable PR-scoped `group` referencing exact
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
    if value.starts_with('{') && value.ends_with('}') {
        let Some(entries) = parse_flow_mapping(value) else {
            return false;
        };
        for (k, v) in entries {
            apply_concurrency_field(&k, unquote(v), &mut cancel, &mut group);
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
            (group_references_property(g, "github.event.pull_request.number")
                || group_references_property(g, "github.ref"))
                && !group_references_property(g, "github.sha")
                && !group_references_property(g, "github.event.pull_request.head.sha")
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
            .filter(|job| skips_pull_request(if_condition(&lines, job).as_deref()))
            .collect();
        for step in &all_steps {
            if let Some(at) = step_uses_line(&lines, step, "actions/checkout@")
                && !other_event_jobs.iter().any(|job| job.contains(&at))
                && !skips_pull_request(if_condition(&lines, step).as_deref())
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
            .filter(|job| !skips_review_action(if_condition(&lines, job).as_deref()))
            .any(|job| {
                all_steps
                    .iter()
                    .filter(|step| job.contains(&step.start))
                    .any(|step| {
                        !skips_review_action(if_condition(&lines, step).as_deref())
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
    fn enforces_parenthesized_boolean_precedence_in_if_guards() {
        let skipped_sync = REVIEW.replace(
            "  review:\n    steps:",
            "  review:\n    if: (github.event_name == 'pull_request' || github.event_name == 'issues') && github.event.action != 'synchronize'\n    steps:",
        );
        assert_eq!(run(&[("review.yml", &skipped_sync)]).len(), 1);

        let negated_sync = REVIEW.replace(
            "  review:\n    steps:",
            "  review:\n    if: !(github.event.action == 'synchronize')\n    steps:",
        );
        assert_eq!(run(&[("review.yml", &negated_sync)]).len(), 1);

        let reversed_sync = REVIEW.replace(
            "  review:\n    steps:",
            "  review:\n    if: 'synchronize' != github.event.action\n    steps:",
        );
        assert_eq!(run(&[("review.yml", &reversed_sync)]).len(), 1);

        let disabled_parens = REVIEW.replace(
            "  review:\n    steps:",
            "  review:\n    if: (false || true) && false\n    steps:",
        );
        assert_eq!(run(&[("review.yml", &disabled_parens)]).len(), 1);

        let malformed_guard = REVIEW.replace(
            "  review:\n    steps:",
            "  review:\n    if: (github.event_name == 'pull_request'\n    steps:",
        );
        assert_eq!(run(&[("review.yml", &malformed_guard)]).len(), 1);

        let admits_all_actions = REVIEW.replace(
            "  review:\n    steps:",
            "  review:\n    if: (github.event_name == 'pull_request' || github.event_name == 'issues') && (github.event.action == 'opened' || github.event.action == 'ready_for_review' || github.event.action == 'reopened' || github.event.action == 'synchronize')\n    steps:",
        );
        assert!(run(&[("review.yml", &admits_all_actions)]).is_empty());

        let with_call_and_rel = REVIEW.replace(
            "  review:\n    steps:",
            "  review:\n    if: (github.event_name == 'pull_request' || github.event_name == 'issues') && !contains(github.event.pull_request.labels.*.name, 'skip') && github.run_number > 0\n    steps:",
        );
        assert!(run(&[("review.yml", &with_call_and_rel)]).is_empty());
    }

    #[test]
    fn matches_event_name_literals_exactly() {
        let review_event_checkout = "on: [pull_request, pull_request_review]\njobs:\n  on_review:\n    if: github.event_name == 'pull_request_review'\n    steps:\n      - uses: actions/checkout@abc\n";
        assert!(run(&[("review.yml", REVIEW), ("mixed.yml", review_event_checkout)]).is_empty());

        let combined_checkout = "on: [pull_request, pull_request_review]\njobs:\n  both:\n    if: github.event_name == 'pull_request' || github.event_name == 'pull_request_review'\n    steps:\n      - uses: actions/checkout@abc\n";
        assert_eq!(
            run(&[("review.yml", REVIEW), ("mixed.yml", combined_checkout)]),
            vec![
                "workflows: .github/workflows/mixed.yml:6: checkout in a pull_request workflow must set persist-credentials: false"
            ]
        );

        let review_only_event = REVIEW.replace(
            "  review:\n    steps:",
            "  review:\n    if: github.event_name == 'pull_request_review'\n    steps:",
        );
        assert_eq!(run(&[("review.yml", &review_only_event)]).len(), 1);
    }

    #[test]
    fn matches_concurrency_group_properties_on_exact_boundaries() {
        for bad_group in [
            "${{ github.workflow }}-${{ github.ref_type }}",
            "${{ github.workflow }}-${{ github.ref_protected }}",
            "${{ github.workflow }}-${{ github.ref_name }}",
            "${{ 'github.ref' }}",
            "review-github.ref",
            "${{ github.event.pull_request.number }}-${{ github.event.pull_request.head.sha }}",
        ] {
            let yaml = REVIEW.replace(
                "${{ github.workflow }}-${{ github.event.pull_request.number || github.ref }}",
                bad_group,
            );
            assert_eq!(
                run(&[("review.yml", &yaml)]).len(),
                1,
                "expected rejection for concurrency group: {bad_group}"
            );
        }

        for ok_group in [
            "${{ github.workflow }}-${{ github.ref }}",
            "${{ format('{0}-{1}', github.workflow, github.ref) }}",
            "${{ github.event.pull_request.number }}",
        ] {
            let yaml = REVIEW.replace(
                "${{ github.workflow }}-${{ github.event.pull_request.number || github.ref }}",
                ok_group,
            );
            assert!(
                run(&[("review.yml", &yaml)]).is_empty(),
                "expected acceptance for concurrency group: {ok_group}"
            );
        }

        let inline_concurrency = REVIEW.replace(
            "concurrency:\n  group: ${{ github.workflow }}-${{ github.event.pull_request.number || github.ref }}\n  cancel-in-progress: true",
            "concurrency: { group: '${{ github.workflow }}-${{ github.ref }}', cancel-in-progress: true }",
        );
        assert!(run(&[("review.yml", &inline_concurrency)]).is_empty());
    }

    #[test]
    fn parses_sibling_and_reordered_keys_in_inline_flow_mappings() {
        for inline in [
            "  pull_request: {types: [opened, ready_for_review, reopened, synchronize], branches: ['**']}",
            "  pull_request: {branches: ['**'], types: [opened, ready_for_review, reopened, synchronize]}",
            "  pull_request: {branches: ['main, release'], types: ['opened', \"ready_for_review\", reopened, synchronize]}",
            "  pull_request: {\n    branches: ['**'],\n    types: [opened, ready_for_review, reopened, synchronize]\n  }",
        ] {
            let yaml = REVIEW.replace(
                "  pull_request:\n    types: [opened, ready_for_review, reopened, synchronize]",
                inline,
            );
            assert!(
                run(&[("review.yml", &yaml)]).is_empty(),
                "expected acceptance for inline pull_request mapping: {inline}"
            );
        }

        for invalid in [
            "  pull_request: {branches: ['**'], types: [opened, reopened, synchronize]}",
            "  pull_request: {branches: ['**']}",
            "  pull_request: {types: [opened, ready_for_review, reopened, synchronize]",
        ] {
            let yaml = REVIEW.replace(
                "  pull_request:\n    types: [opened, ready_for_review, reopened, synchronize]",
                invalid,
            );
            assert_eq!(
                run(&[("review.yml", &yaml)]).len(),
                1,
                "expected rejection for inline pull_request mapping: {invalid}"
            );
        }

        let inline_with = REVIEW.replace(
            "        with:\n          persist-credentials: false",
            "        with: { fetch-depth: 0, persist-credentials: 'false' }",
        );
        assert!(run(&[("review.yml", &inline_with)]).is_empty());
    }

    #[test]
    fn handles_wrapped_quoted_triggers_yaml_escapes_apostrophes_numbers_and_indents() {
        // Wrapped double-quoted event followed by forbidden pull_request_target trigger.
        let wrapped_quoted = "on: [\"pu\\\n  sh\", pull_request_target]\njobs: {}\n";
        assert_eq!(
            run(&[("review.yml", REVIEW), ("target.yml", wrapped_quoted)]),
            vec![
                "workflows: .github/workflows/target.yml:2: pull_request_target runs with a write token and secrets beside pull-request code; use pull_request"
            ]
        );

        // Inline flow-mapping `on:` trigger with pull_request_target.
        let inline_target = "on: {pull_request_target: {}}\njobs: {}\n";
        assert_eq!(
            run(&[("review.yml", REVIEW), ("inline.yml", inline_target)]),
            vec![
                "workflows: .github/workflows/inline.yml:1: pull_request_target runs with a write token and secrets beside pull-request code; use pull_request"
            ]
        );

        // YAML single-quoted guard with doubled apostrophes.
        let yaml_quoted_guard = REVIEW.replace(
            "  review:\n    steps:",
            "  review:\n    if: 'github.event_name == ''pull_request'''\n    steps:",
        );
        assert!(run(&[("review.yml", &yaml_quoted_guard)]).is_empty());

        // Plain-scalar apostrophes in inline flow mappings (branches and checkout with:).
        let apostrophe_branch = REVIEW
            .replace(
                "  pull_request:\n    types: [opened, ready_for_review, reopened, synchronize]",
                "  pull_request: {branches: [feature/team's-work], types: [opened, ready_for_review, reopened, synchronize]}",
            )
            .replace(
                "        with:\n          persist-credentials: false",
                "        with: { path: don't, persist-credentials: false }",
            );
        assert!(run(&[("review.yml", &apostrophe_branch)]).is_empty());

        // Quoted `}}` inside interpolation strings (concurrency group and if: wrapper).
        let quoted_braces = REVIEW
            .replace(
                "${{ github.workflow }}-${{ github.event.pull_request.number || github.ref }}",
                "${{ format('review-}}-{0}', github.ref) }}",
            )
            .replace(
                "  review:\n    steps:",
                "  review:\n    if: ${{ github.event_name == 'pull_request' && '}}' != '' }}\n    steps:",
            );
        assert!(run(&[("review.yml", &quoted_braces)]).is_empty());

        // Numeric guards: -0 disables reviewer; 1 and 1e+3 remain enabled.
        let neg_zero = REVIEW.replace("  review:\n    steps:", "  review:\n    if: -0\n    steps:");
        assert_eq!(run(&[("review.yml", &neg_zero)]).len(), 1);
        for ok_num in ["1", "github.run_number >= 1e+3"] {
            let yaml = REVIEW.replace(
                "  review:\n    steps:",
                &format!("  review:\n    if: {ok_num}\n    steps:"),
            );
            assert!(
                run(&[("review.yml", &yaml)]).is_empty(),
                "expected acceptance for numeric guard: {ok_num}"
            );
        }

        // Explicit YAML block-scalar indentation indicators in both orders (>2- and >-2).
        for header in [">2-", ">-2"] {
            let yaml = REVIEW.replace(
                "  review:\n    steps:",
                &format!(
                    "  review:\n    if: {header}\n      github.event_name == 'pull_request'\n    steps:"
                ),
            );
            assert!(
                run(&[("review.yml", &yaml)]).is_empty(),
                "expected acceptance for block-scalar header: {header}"
            );
        }
    }

    #[test]
    fn enforces_typed_numbers_yaml_escapes_nested_comparisons_and_quoted_hashes() {
        // 1 != 2 is true: checkout MUST NOT be exempted from persist-credentials: false.
        let reachable_checkout = "on: [pull_request]\njobs:\n  build:\n    if: 1 != 2\n    steps:\n      - uses: actions/checkout@abc\n";
        assert_eq!(
            run(&[("review.yml", REVIEW), ("num.yml", reachable_checkout)]),
            vec![
                "workflows: .github/workflows/num.yml:6: checkout in a pull_request workflow must set persist-credentials: false"
            ]
        );
        // 1 == 2 disables reviewer; 1 != 2 keeps reviewer enabled.
        let eq_disabled = REVIEW.replace(
            "  review:\n    steps:",
            "  review:\n    if: 1 == 2\n    steps:",
        );
        assert_eq!(run(&[("review.yml", &eq_disabled)]).len(), 1);
        let ne_enabled = REVIEW.replace(
            "  review:\n    steps:",
            "  review:\n    if: 1 != 2\n    steps:",
        );
        assert!(run(&[("review.yml", &ne_enabled)]).is_empty());

        // YAML Unicode escape `\u0031` == '1' is true: checkout MUST NOT be exempted.
        let unicode_checkout = "on: [pull_request]\njobs:\n  build:\n    if: \"'\\u0031' == '1'\"\n    steps:\n      - uses: actions/checkout@abc\n";
        assert_eq!(
            run(&[("review.yml", REVIEW), ("esc.yml", unicode_checkout)]),
            vec![
                "workflows: .github/workflows/esc.yml:6: checkout in a pull_request workflow must set persist-credentials: false"
            ]
        );
        let hex_unicode_reviewer = REVIEW.replace(
            "  review:\n    steps:",
            "  review:\n    if: \"'\\x31' == '\\u0031'\"\n    steps:",
        );
        assert!(run(&[("review.yml", &hex_unicode_reviewer)]).is_empty());

        // Nested comparison `(github.event.action == 'opened') == true` skips other actions.
        let nested_cmp = REVIEW.replace(
            "  review:\n    steps:",
            "  review:\n    if: (github.event.action == 'opened') == true\n    steps:",
        );
        assert_eq!(run(&[("review.yml", &nested_cmp)]).len(), 1);

        // Wrapped double-quoted activity string inside block-form `types: [...]`.
        let wrapped_types = REVIEW.replace(
            "    types: [opened, ready_for_review, reopened, synchronize]",
            "    types: [opened, ready_for_review, \"converted_to_\\\n      draft\", reopened, synchronize]",
        );
        assert!(run(&[("review.yml", &wrapped_types)]).is_empty());

        // Whitespace-prefixed `#` inside a double-quoted condition is preserved, trailing comment stripped.
        let quoted_hash = REVIEW.replace(
            "  review:\n    steps:",
            "  review:\n    if: \"github.event_name == 'pull_request' && ' #tag' != ''\" # trailing comment\n    steps:",
        );
        assert!(run(&[("review.yml", &quoted_hash)]).is_empty());

        // Top-level inline `on:` flow mapping with complete vs incomplete PR types.
        let inline_on_ok = REVIEW.replace(
            "on:\n  pull_request:\n    types: [opened, ready_for_review, reopened, synchronize]",
            "on: { push: {}, pull_request: { types: [opened, ready_for_review, reopened, synchronize] } }",
        );
        assert!(run(&[("review.yml", &inline_on_ok)]).is_empty());
        let inline_on_missing = REVIEW.replace(
            "on:\n  pull_request:\n    types: [opened, ready_for_review, reopened, synchronize]",
            "on: { push: {}, pull_request: { types: [opened, reopened, synchronize] } }",
        );
        assert_eq!(run(&[("review.yml", &inline_on_missing)]).len(), 1);
    }

    #[test]
    fn enforces_logical_operands_unicode_octals_wrapped_guards_and_escaped_triggers() {
        // Logical operand short-circuit semantics (&&/|| return operands, not bool).
        for reachable_guard in [
            "('a' || 'b') != ('c' || 'd')",
            "(github.event_name == 'pull_request' && 'x') != true",
            "'É' == 'é'",
        ] {
            let checkout = format!(
                "on: [pull_request]\njobs:\n  build:\n    if: {reachable_guard}\n    steps:\n      - uses: actions/checkout@abc\n"
            );
            assert_eq!(
                run(&[("review.yml", REVIEW), ("reach.yml", &checkout)]),
                vec![
                    "workflows: .github/workflows/reach.yml:6: checkout in a pull_request workflow must set persist-credentials: false"
                ],
                "expected checkout finding for guard: {reachable_guard}"
            );
        }
        for disabling_guard in [
            "('a' || 'b') == ('c' || 'd')",
            "'É' != 'é'",
            "0o0",
            "0o8",
            "'github.event_name == ''pull_request'' &&\n      github.event.action != ''synchronize'''",
            "\"github.event_name == 'pull_request' &&\n      github.event.action != 'synchronize'\"",
        ] {
            let yaml = REVIEW.replace(
                "  review:\n    steps:",
                &format!("  review:\n    if: {disabling_guard}\n    steps:"),
            );
            assert_eq!(
                run(&[("review.yml", &yaml)]).len(),
                1,
                "expected reviewer disqualification for guard: {disabling_guard}"
            );
        }

        // Nonzero octal literal keeps reviewer eligible.
        let octal_ok = REVIEW.replace(
            "  review:\n    steps:",
            "  review:\n    if: 0o7\n    steps:",
        );
        assert!(run(&[("review.yml", &octal_ok)]).is_empty());

        // Plain-scalar apostrophe with trailing YAML comment.
        let plain_apostrophe_comment = REVIEW.replace(
            "        with:\n          persist-credentials: false",
            "        with: { path: a 'b, persist-credentials: false } # real comment",
        );
        assert!(run(&[("review.yml", &plain_apostrophe_comment)]).is_empty());

        // Hex-escaped forbidden trigger in flow sequence & escaped activity in inline flow mapping.
        let escaped_target = "on: [\"pull_request\\x5ftarget\"]\njobs: {}\n";
        assert_eq!(
            run(&[("review.yml", REVIEW), ("esc-trig.yml", escaped_target)]),
            vec![
                "workflows: .github/workflows/esc-trig.yml:1: pull_request_target runs with a write token and secrets beside pull-request code; use pull_request"
            ]
        );
        let escaped_inline_type = REVIEW.replace(
            "  pull_request:\n    types: [opened, ready_for_review, reopened, synchronize]",
            "  pull_request: {types: [\"opened\", \"ready\\x5ffor_review\", reopened, synchronize]}",
        );
        assert!(run(&[("review.yml", &escaped_inline_type)]).is_empty());

        // Implicit-null flow mappings, wrapped mappings, indented sequences, and escaped block keys.
        for (name, yaml) in [
            (
                "flow-null.yml",
                "on: {push, pull_request_target}\njobs: {}\n",
            ),
            (
                "flow-wrap.yml",
                "on: {\n  push,\n  pull_request_target\n}\njobs: {}\n",
            ),
            ("indent-seq.yml", "on:\n  [pull_request_target]\njobs: {}\n"),
            ("indent-map.yml", "on:\n  {pull_request_target}\njobs: {}\n"),
            (
                "indent-map-wrap.yml",
                "on:\n  {\n    push,\n    pull_request_target: {}\n  }\njobs: {}\n",
            ),
            (
                "esc-map.yml",
                "on: {\"pull_request\\x5ftarget\": {}}\njobs: {}\n",
            ),
            (
                "esc-blk.yml",
                "on:\n  \"pull_request\\x5ftarget\":\njobs: {}\n",
            ),
        ] {
            assert_eq!(
                run(&[("review.yml", REVIEW), (name, yaml)]).len(),
                1,
                "expected pull_request_target finding for {name}"
            );
        }

        // Parenthesized `skips_pull_request` guard and wrapped quoted guard with `\` + trailing `#`.
        let paren_skip = "on: [pull_request, push]\njobs:\n  build:\n    if: (github.event_name == 'push' || github.event_name == 'schedule') && true\n    steps:\n      - uses: actions/checkout@abc\n";
        assert!(run(&[("review.yml", REVIEW), ("skip.yml", paren_skip)]).is_empty());
        let wrapped_comment_cont = REVIEW.replace(
            "  review:\n    steps:",
            "  review:\n    if: \"github.event_name == 'pull_request' && \\\n      github.event.action != 'synchronize'\" # trailing\n    steps:",
        );
        assert_eq!(run(&[("review.yml", &wrapped_comment_cont)]).len(), 1);
    }

    #[test]
    fn enforces_coercion_signed_radix_blank_line_folding_padded_types_and_exact_map_lines() {
        // Mixed-type coercion, known action fallback, and signed 32-bit radix wrap disqualify reviewers.
        for guard in [
            "${{ (false || '1') != true }}",
            "${{ (github.event.action || 'opened') != 'synchronize' }}",
            "${{ 0o37777777777 != -1 }}",
            "${{ 0xffffffff != -1 }}",
            "${{ 0o40000000000 }}",
            "${{ -0x1 }}",
        ] {
            let yaml = REVIEW.replace(
                "  review:\n    steps:",
                &format!("  review:\n    if: {guard}\n    steps:"),
            );
            assert_eq!(
                run(&[("review.yml", &yaml)]).len(),
                1,
                "expected reviewer disqualification for guard: {guard}"
            );
        }

        // Blank-line folding inside double-quoted step `if:` preserves `\n` so checkout is flagged.
        let blank_line_checkout = "on: [pull_request]\njobs:\n  build:\n    steps:\n      - if: \"'a\\nb' == 'a\n\n          b'\"\n        uses: actions/checkout@abc\n";
        assert_eq!(
            run(&[("review.yml", REVIEW), ("blank.yml", blank_line_checkout)]),
            vec![
                "workflows: .github/workflows/blank.yml:8: checkout in a pull_request workflow must set persist-credentials: false"
            ]
        );

        // Inline vs block `pull_request` activity list with `\` line continuation both qualify.
        let inline_escaped = REVIEW.replace(
            "  pull_request:\n    types: [opened, ready_for_review, reopened, synchronize]",
            "  pull_request: { types: [opened, \"ready_for_\\\n    review\", reopened, synchronize] }",
        );
        assert!(run(&[("review.yml", &inline_escaped)]).is_empty());

        // Quoted trailing whitespace inside activity list is preserved and fails exact match.
        let padded_activity = REVIEW.replace(
            "  pull_request:\n    types: [opened, ready_for_review, reopened, synchronize]",
            "  pull_request: { types: [opened, ready_for_review, reopened, \"synchronize \"] }",
        );
        assert_eq!(run(&[("review.yml", &padded_activity)]).len(), 1);

        // Wrapped flow mapping reports the trigger's exact line (line 3), not the header (line 1).
        let wrapped_map = "on: {\n  push,\n  pull_request_target: {}\n}\njobs: {}\n";
        assert_eq!(
            run(&[("review.yml", REVIEW), ("wrap-line.yml", wrapped_map)]),
            vec![
                "workflows: .github/workflows/wrap-line.yml:3: pull_request_target runs with a write token and secrets beside pull-request code; use pull_request"
            ]
        );
    }

    #[test]
    fn unreadable_workflow_is_an_error() {
        let dir = TempDir::new("workflows-missing");
        assert!(check(dir.path(), &[PathBuf::from(".github/workflows/gone.yml")]).is_err());
    }
}
