#!/usr/bin/env python3
"""Adapt upstream Factory-AI/droid-action test fixtures to Crust's base-bound security contract."""

from pathlib import Path
import sys


DISPATCH_REL = Path("test/dispatch-safety.test.ts")
REVIEW_FLOW_REL = Path("test/integration/review-flow.test.ts")

TEST_BASE = '"c".repeat(40)'

DISPATCH_KIT_ANCHOR = "    rest: { issues: { listComments: async () => ({ data: [] }) } },"
DISPATCH_KIT_REPLACEMENT = (
    "    rest: {\n"
    "      pulls: {\n"
    f"        get: async () => ({{ data: {{ base: {{ sha: {TEST_BASE} }}, head: {{ sha: HEAD }} }} }}),\n"
    "      },\n"
    "      issues: { listComments: async () => ({ data: [] }) },\n"
    "    },"
)
SECURITY_RECEIPT_REPLACEMENT = (
    f"`${{SUMMARY_MARKER}}\\n${{encodeReviewState({{ head, base: {TEST_BASE}, findings: [], "
    f"securityReviewedHead: head, securityReviewedBase: {TEST_BASE} }} as any)}}`;"
)
DISPATCH_RECEIPT_ANCHOR = (
    "`${SUMMARY_MARKER}\\n${encodeReviewState({ head, findings: [], securityReviewedHead: head } as any)}`;"
)
REVIEW_FLOW_RECEIPT_ANCHOR = (
    "`${SUMMARY_MARKER}\\n${encodeReviewState({ head, findings: [], securityReviewedHead: head })}`;"
)
REVIEW_FLOW_REST_ANCHOR = (
    "    const octokit = {\n"
    "      rest: {\n"
    "        issues: {\n"
    "          listComments: () =>\n"
    "            Promise.resolve({"
)
REVIEW_FLOW_REST_REPLACEMENT = (
    "    const octokit = {\n"
    "      rest: {\n"
    "        pulls: {\n"
    f"          get: async () => ({{ data: {{ base: {{ sha: {TEST_BASE} }}, head: {{ sha: HEAD }} }} }}),\n"
    "        },\n"
    "        issues: {\n"
    "          listComments: () =>\n"
    "            Promise.resolve({"
)
REVIEW_FLOW_PULLS_V15_ANCHOR = (
    "        pulls: { listReviews: async () => ({ data: [] }) },"
)
REVIEW_FLOW_PULLS_V15_REPLACEMENT = (
    "        pulls: {\n"
    "          listReviews: async () => ({ data: [] }),\n"
    f"          get: async () => ({{ data: {{ base: {{ sha: {TEST_BASE} }}, head: {{ sha: HEAD }} }} }}),\n"
    "        },"
)


def _replace_once(path, text, anchor, replacement, label):
    count = text.count(anchor)
    if count != 1:
        raise ValueError(f"expected 1 {label} anchor in {path}, found {count}")
    return text.replace(anchor, replacement, 1)


def adapt_tests(checkout_dir):
    root = Path(checkout_dir)
    dispatch = root / DISPATCH_REL
    review_flow = root / REVIEW_FLOW_REL
    for path in (dispatch, review_flow):
        if not path.is_file():
            raise ValueError(f"missing upstream test file: {path}")

    dispatch_text = dispatch.read_text(encoding="utf-8")
    dispatch_text = _replace_once(
        dispatch, dispatch_text, DISPATCH_KIT_ANCHOR, DISPATCH_KIT_REPLACEMENT, "dispatch kit"
    )
    dispatch_text = _replace_once(
        dispatch,
        dispatch_text,
        DISPATCH_RECEIPT_ANCHOR,
        SECURITY_RECEIPT_REPLACEMENT,
        "dispatch security receipt",
    )

    review_flow_text = review_flow.read_text(encoding="utf-8")
    review_flow_text = _replace_once(
        review_flow,
        review_flow_text,
        REVIEW_FLOW_RECEIPT_ANCHOR,
        SECURITY_RECEIPT_REPLACEMENT,
        "review-flow security receipt",
    )
    v14_count = review_flow_text.count(REVIEW_FLOW_REST_ANCHOR)
    v15_count = review_flow_text.count(REVIEW_FLOW_PULLS_V15_ANCHOR)
    if v14_count + v15_count != 1:
        raise ValueError(
            f"expected 1 review-flow octokit rest anchor in {review_flow}, found {v14_count + v15_count}"
        )
    if v14_count == 1:
        review_flow_text = review_flow_text.replace(
            REVIEW_FLOW_REST_ANCHOR, REVIEW_FLOW_REST_REPLACEMENT, 1
        )
    else:
        review_flow_text = review_flow_text.replace(
            REVIEW_FLOW_PULLS_V15_ANCHOR, REVIEW_FLOW_PULLS_V15_REPLACEMENT, 1
        )

    dispatch.write_text(dispatch_text, encoding="utf-8")
    review_flow.write_text(review_flow_text, encoding="utf-8")


def main():
    if len(sys.argv) != 2:
        print("usage: adapt_droid_upstream_tests.py <droid-action-checkout>", file=sys.stderr)
        return 2
    try:
        adapt_tests(sys.argv[1])
    except (OSError, ValueError) as error:
        print(f"adapt_droid_upstream_tests: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
