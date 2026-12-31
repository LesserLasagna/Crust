use super::{check, strip_comment, triggers};
use crate::tests_support::TempDir;
use std::path::PathBuf;

const DROID_SHA: &str = "57bb2e3bbbd607ce18816537b8c00f40ed024b4e";
const REVIEW: &str = "on:\n  pull_request:\n    types: [opened, ready_for_review, reopened, synchronize]\nconcurrency:\n  group: ${{ github.workflow }}-${{ github.event.pull_request.number || github.ref }}\n  cancel-in-progress: true\njobs:\n  review:\n    steps:\n      - name: Checkout\n        uses: actions/checkout@abc # v7\n        with:\n          persist-credentials: false\n      - uses: Factory-AI/droid-action@57bb2e3bbbd607ce18816537b8c00f40ed024b4e\n        with:\n          automatic_review: true\n";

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
        names("on:\n  push:\n    branches:\n      - main\n\n  pull_request_review:\njobs: {}\n"),
        pairs(&[("push", 2), ("pull_request_review", 6)])
    );
    assert_eq!(
        names("on: # events\n  - pull_request # PRs\n  - push\n"),
        pairs(&[("pull_request", 2), ("push", 3)])
    );
    assert_eq!(
        names("name: x\njobs: {}\n"),
        [] as [(std::string::String, usize); 0]
    );
}

#[test]
fn a_reviewed_and_pinned_tree_is_clean() {
    let schedule = "on:\n  schedule:\n    - cron: '0 0 * * 1'\njobs:\n  x:\n    steps:\n      - uses: actions/checkout@abc\n        with:\n          token: t\n";
    assert_eq!(
        run(&[("review.yml", REVIEW), ("weekly.yaml", schedule)]),
        [] as [std::string::String; 0]
    );
    assert_eq!(run(&[]), [] as [std::string::String; 0]);
}

#[test]
fn local_review_requires_an_earlier_pinned_upstream_checkout_in_the_same_job() {
    let local = REVIEW.replace(
        &format!("Factory-AI/droid-action@{DROID_SHA}"),
        "./.reports/droid-action",
    );
    assert_eq!(run(&[("review.yml", &local)]).len(), 1);
    let checkout = "      - uses: actions/checkout@abc\n        with:\n          repository: Factory-AI/droid-action\n          ref: 035954f0d86a72304d87a75a8625aa34699e1274\n          path: .reports/droid-action\n          persist-credentials: false\n";
    let pinned = local.replace(
        "      - uses: ./.reports/droid-action",
        &format!("{checkout}      - uses: ./.reports/droid-action"),
    );
    assert_eq!(
        run(&[("review.yml", &pinned)]),
        [] as [std::string::String; 0]
    );
    let unpinned_findings = run(&[(
        "review.yml",
        &pinned.replace("035954f0d86a72304d87a75a8625aa34699e1274", "main"),
    )]);
    assert_eq!(unpinned_findings.len(), 2);
    assert!(
        unpinned_findings
            .iter()
            .any(|f| f.contains("must be pinned to a 40-char commit SHA"))
    );
    for invalid in [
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
    let text = include_str!("../../../../.github/workflows/droid-review.yml");
    assert_eq!(
        run(&[("droid-review.yml", text)]),
        [] as [std::string::String; 0]
    );
}

#[test]
fn reports_pull_request_target_at_its_trigger_line() {
    let text =
        "# pull_request_target is banned\non:\n  pull_request_target:\n  pull_request_review:\n";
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
    let push_guarded = "on: [push, pull_request]\njobs:\n  review:\n    if: github.event_name == 'push'\n    steps:\n      - uses: actions/checkout@abc\n        with:\n          persist-credentials: false\n      - uses: Factory-AI/droid-action@57bb2e3bbbd607ce18816537b8c00f40ed024b4e\n        with:\n          automatic_review: true\n";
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
    assert_eq!(
        run(&[("review.yml", &inline_pr)]),
        [] as [std::string::String; 0]
    );
    let ref_group = REVIEW.replace(
        "${{ github.workflow }}-${{ github.event.pull_request.number || github.ref }}",
        "${{ github.workflow }}-${{ github.ref }}",
    );
    assert_eq!(
        run(&[("review.yml", &ref_group)]),
        [] as [std::string::String; 0]
    );
    let or_guard = REVIEW.replace(
        "  review:\n    steps:",
        "  review:\n    if: github.event_name == 'pull_request' || github.event.action == 'created'\n    steps:",
    );
    assert_eq!(
        run(&[("review.yml", &or_guard)]),
        [] as [std::string::String; 0]
    );
}

#[test]
fn accepts_indentless_activity_list_under_types() {
    let indentless = REVIEW.replace(
        "    types: [opened, ready_for_review, reopened, synchronize]",
        "    types:\n    - opened\n    - ready_for_review\n    - reopened\n    - synchronize",
    );
    assert_eq!(
        run(&[("review.yml", &indentless)]),
        [] as [std::string::String; 0]
    );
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
        "      - uses: Factory-AI/droid-action@57bb2e3bbbd607ce18816537b8c00f40ed024b4e",
        "      - uses: Factory-AI/droid-action@57bb2e3bbbd607ce18816537b8c00f40ed024b4e\n        if: github.event.action != 'synchronize'",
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
    assert_eq!(
        check(dir.path(), &files).expect("check"),
        [] as [crate::Finding; 0]
    );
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
    assert_eq!(
        run(&[("review.yml", &valid)]),
        [] as [std::string::String; 0]
    );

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
        "      - uses: Factory-AI/droid-action@57bb2e3bbbd607ce18816537b8c00f40ed024b4e",
        "      - uses: Factory-AI/droid-action@57bb2e3bbbd607ce18816537b8c00f40ed024b4e\n        if: ${{ false }}",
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
    assert_eq!(
        run(&[("review.yml", &admits_all_actions)]),
        [] as [std::string::String; 0]
    );

    let with_call_and_rel = REVIEW.replace(
        "  review:\n    steps:",
        "  review:\n    if: (github.event_name == 'pull_request' || github.event_name == 'issues') && !contains(github.event.pull_request.labels.*.name, 'skip') && github.run_number > 0\n    steps:",
    );
    assert_eq!(
        run(&[("review.yml", &with_call_and_rel)]),
        [] as [std::string::String; 0]
    );
}

#[test]
fn matches_event_name_literals_exactly() {
    let review_event_checkout = "on: [pull_request, pull_request_review]\njobs:\n  on_review:\n    if: github.event_name == 'pull_request_review'\n    steps:\n      - uses: actions/checkout@abc\n";
    assert_eq!(
        run(&[("review.yml", REVIEW), ("mixed.yml", review_event_checkout)]),
        [] as [std::string::String; 0]
    );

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
    assert_eq!(
        run(&[("review.yml", &inline_concurrency)]),
        [] as [std::string::String; 0]
    );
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
    assert_eq!(
        run(&[("review.yml", &inline_with)]),
        [] as [std::string::String; 0]
    );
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
    assert_eq!(
        run(&[("review.yml", &yaml_quoted_guard)]),
        [] as [std::string::String; 0]
    );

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
    assert_eq!(
        run(&[("review.yml", &apostrophe_branch)]),
        [] as [std::string::String; 0]
    );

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
    assert_eq!(
        run(&[("review.yml", &quoted_braces)]),
        [] as [std::string::String; 0]
    );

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
    assert_eq!(
        run(&[("review.yml", &ne_enabled)]),
        [] as [std::string::String; 0]
    );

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
    assert_eq!(
        run(&[("review.yml", &hex_unicode_reviewer)]),
        [] as [std::string::String; 0]
    );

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
    assert_eq!(
        run(&[("review.yml", &wrapped_types)]),
        [] as [std::string::String; 0]
    );

    // Whitespace-prefixed `#` inside a double-quoted condition is preserved, trailing comment stripped.
    let quoted_hash = REVIEW.replace(
        "  review:\n    steps:",
        "  review:\n    if: \"github.event_name == 'pull_request' && ' #tag' != ''\" # trailing comment\n    steps:",
    );
    assert_eq!(
        run(&[("review.yml", &quoted_hash)]),
        [] as [std::string::String; 0]
    );

    // Top-level inline `on:` flow mapping with complete vs incomplete PR types.
    let inline_on_ok = REVIEW.replace(
        "on:\n  pull_request:\n    types: [opened, ready_for_review, reopened, synchronize]",
        "on: { push: {}, pull_request: { types: [opened, ready_for_review, reopened, synchronize] } }",
    );
    assert_eq!(
        run(&[("review.yml", &inline_on_ok)]),
        [] as [std::string::String; 0]
    );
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
    assert_eq!(run(&[("review.yml", &octal_ok)]), [] as [String; 0]);

    // Plain-scalar apostrophe with trailing YAML comment.
    let plain_apostrophe_comment = REVIEW.replace(
        "        with:\n          persist-credentials: false",
        "        with: { path: a 'b, persist-credentials: false } # real comment",
    );
    assert_eq!(
        run(&[("review.yml", &plain_apostrophe_comment)]),
        [] as [String; 0]
    );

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
    assert_eq!(
        run(&[("review.yml", &escaped_inline_type)]),
        [] as [String; 0]
    );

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
}

#[test]
fn skips_parenthesized_non_pr_guards_and_catches_wrapped_comment_continuations() {
    // Parenthesized `skips_pull_request` guard and wrapped quoted guard with `\` + trailing `#`.
    let paren_skip = "on: [pull_request, push]\njobs:\n  build:\n    if: (github.event_name == 'push' || github.event_name == 'schedule') && true\n    steps:\n      - uses: actions/checkout@abc\n";
    assert_eq!(
        run(&[("review.yml", REVIEW), ("skip.yml", paren_skip)]),
        [] as [String; 0]
    );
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
    assert_eq!(
        run(&[("review.yml", &inline_escaped)]),
        [] as [std::string::String; 0]
    );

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

    // Invalid radix string coercion ('0X1', '0x+1') and literal block newlines do not exempt checkouts.
    for (name, yaml, expected_line) in [
        (
            "upper-hex.yml",
            "on: [pull_request]\njobs:\n  build:\n    if: ${{ '0X1' != 1 }}\n    steps:\n      - uses: actions/checkout@abc\n",
            6,
        ),
        (
            "plus-hex.yml",
            "on: [pull_request]\njobs:\n  build:\n    if: ${{ '0x+1' != 1 }}\n    steps:\n      - uses: actions/checkout@abc\n",
            6,
        ),
        (
            "lit-block.yml",
            "on: [pull_request]\njobs:\n  build:\n    if: |-\n      'a\n      b' != 'a b'\n    steps:\n      - uses: actions/checkout@abc\n",
            8,
        ),
    ] {
        assert_eq!(
            run(&[("review.yml", REVIEW), (name, yaml)]),
            vec![format!(
                "workflows: .github/workflows/{name}:{expected_line}: checkout in a pull_request workflow must set persist-credentials: false"
            )],
            "expected checkout finding for {name}"
        );
    }

    // Backslash-escaped break followed by a blank line in a double-quoted guard keeps reviewer valid.
    let esc_break_blank = REVIEW.replace(
        "  review:\n    steps:",
        "  review:\n    if: \"true \\\n\n      && true\"\n    steps:",
    );
    assert_eq!(
        run(&[("review.yml", &esc_break_blank)]),
        [] as [std::string::String; 0]
    );
}

#[test]
fn matching_droid_action_shas_across_uses_and_checkout_pass() {
    let checkout_wf = format!(
        "on: [workflow_dispatch]\njobs:\n  prep:\n    steps:\n      - uses: actions/checkout@abc\n        with:\n          repository: Factory-AI/droid-action\n          ref: {DROID_SHA}\n          persist-credentials: false\n"
    );
    assert_eq!(
        run(&[("review.yml", REVIEW), ("prep.yml", &checkout_wf)]),
        [] as [std::string::String; 0]
    );
}

#[test]
fn drifted_droid_action_sha_across_workflows_is_reported() {
    let old_sha = "035954f0d86a72304d87a75a8625aa34699e1274";
    let drifted = format!(
        "on: [workflow_dispatch]\njobs:\n  prep:\n    steps:\n      - uses: actions/checkout@abc\n        with:\n          repository: Factory-AI/droid-action\n          ref: {old_sha}\n          persist-credentials: false\n"
    );
    let findings = run(&[("a-review.yml", REVIEW), ("b-prep.yml", &drifted)]);
    assert_eq!(findings.len(), 1);
    assert!(findings[0].contains(".github/workflows/b-prep.yml:5:"));
    assert!(findings[0].contains(old_sha));
    assert!(findings[0].contains(DROID_SHA));
}

#[test]
fn floating_droid_action_tag_ref_is_reported() {
    let floating = "on: [workflow_dispatch]\njobs:\n  tag:\n    steps:\n      - uses: Factory-AI/droid-action@v15\n";
    let findings = run(&[("review.yml", REVIEW), ("tag.yml", floating)]);
    assert_eq!(findings.len(), 1);
    assert!(findings[0].contains(".github/workflows/tag.yml:5:"));
    assert!(findings[0].contains("must be pinned to a 40-char commit SHA"));
}

#[test]
fn unreadable_workflow_is_an_error() {
    let dir = TempDir::new("workflows-missing");
    assert!(check(dir.path(), &[PathBuf::from(".github/workflows/gone.yml")]).is_err());
}
