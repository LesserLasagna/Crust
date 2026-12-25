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

/// Joins indented continuation lines of an `if:` scalar (preserving literal
/// block newlines, YAML 1.2 blank-line folding, double-quoted `\` line
/// continuations, and trailing comments after a closing quote) before YAML
/// scalar decoding.
fn decode_if_continuations(head_val: &str, rest: &[&str], key_indent: usize) -> Option<String> {
    let mut raw = head_val.to_owned();
    let trimmed_head = raw.trim_start();
    let double_quoted = trimmed_head.starts_with('"');
    let quoted = double_quoted || trimmed_head.starts_with('\'');
    let literal_block = trimmed_head.starts_with('|');
    let mut has_body = !literal_block;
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
        if double_quoted && trailing_backslashes % 2 == 1 {
            raw.pop();
            for _ in 0..blank_lines {
                raw.push('\n');
            }
            raw.push_str(line.trim_start());
        } else if literal_block {
            if has_body {
                for _ in 0..=blank_lines {
                    raw.push('\n');
                }
            } else {
                raw.push(' ');
                has_body = true;
            }
            raw.push_str(trimmed);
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

/// A `Factory-AI/droid-action` reference discovered in a workflow file.
struct DroidPin {
    rel: PathBuf,
    line: usize,
    sha: String,
}

fn is_commit_sha(value: &str) -> bool {
    value.len() == 40 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn collect_droid_pins(rel: &Path, lines: &[&str], steps: &[Range<usize>]) -> Vec<DroidPin> {
    let mut pins = Vec::new();
    for step in steps {
        if let Some(at) = step_uses_line(lines, step, "Factory-AI/droid-action@")
            && let Some((_, value)) = lines.get(at).copied().and_then(key_value)
            && let Some(ref_part) = value.strip_prefix("Factory-AI/droid-action@")
        {
            pins.push(DroidPin {
                rel: rel.to_path_buf(),
                line: at + 1,
                sha: ref_part.trim().to_ascii_lowercase(),
            });
        } else if let Some(at) = step_uses_line(lines, step, "actions/checkout@")
            && step_with_input(lines, step, "repository") == Some("Factory-AI/droid-action")
        {
            let sha = step_with_input(lines, step, "ref")
                .map(|r| r.trim().to_ascii_lowercase())
                .unwrap_or_default();
            pins.push(DroidPin {
                rel: rel.to_path_buf(),
                line: at + 1,
                sha,
            });
        }
    }
    pins
}

/// What one workflow file contributes to the check.
struct Workflow {
    findings: Vec<Finding>,
    reviews_pull_requests: bool,
    droid_pins: Vec<DroidPin>,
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
    let droid_pins = collect_droid_pins(rel, &lines, &all_steps);
    Workflow {
        findings,
        reviews_pull_requests,
        droid_pins,
    }
}

/// Reports workflow trust-boundary, automated-review, and `Factory-AI/droid-action`
/// pin-parity findings for the files under `.github/workflows/`.
///
/// # Errors
///
/// Returns an error when a workflow file cannot be read.
pub fn check(root: &Path, files: &[PathBuf]) -> io::Result<Vec<Finding>> {
    let mut findings = Vec::new();
    let mut any_workflow = false;
    let mut reviewed = false;
    let mut droid_pins = Vec::new();
    for rel in files.iter().filter(|rel| is_workflow(rel)) {
        any_workflow = true;
        let workflow = inspect(rel, &fs::read_to_string(root.join(rel))?);
        findings.extend(workflow.findings);
        reviewed |= workflow.reviews_pull_requests;
        droid_pins.extend(workflow.droid_pins);
    }
    droid_pins.sort_by(|a, b| a.rel.cmp(&b.rel).then_with(|| a.line.cmp(&b.line)));
    let mut baseline: Option<&DroidPin> = None;
    for pin in &droid_pins {
        if !is_commit_sha(&pin.sha) {
            findings.push(Finding::new(
                CHECK,
                &pin.rel,
                Some(pin.line),
                "Factory-AI/droid-action must be pinned to a 40-char commit SHA",
            ));
            continue;
        }
        if let Some(first) = baseline {
            if pin.sha != first.sha {
                findings.push(Finding::new(
                    CHECK,
                    &pin.rel,
                    Some(pin.line),
                    format!(
                        "Factory-AI/droid-action pin {} disagrees with {} in {}",
                        pin.sha,
                        first.sha,
                        first.rel.display()
                    ),
                ));
            }
        } else {
            baseline = Some(pin);
        }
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
mod tests;
