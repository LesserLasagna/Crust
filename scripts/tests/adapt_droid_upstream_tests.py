#!/usr/bin/env python3
"""Adapt upstream Factory-AI/droid-action test fixtures to Crust's base-bound security contract."""

from pathlib import Path
import sys


DISPATCH_REL = Path("test/dispatch-safety.test.ts")
REVIEW_FLOW_REL = Path("test/integration/review-flow.test.ts")
PUBLISHING_MAINT_REL = Path("test/review/all-comments-publishing-maintenance.test.ts")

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
PUBLISHING_RESOLVE_ANCHOR = (
    "      await expect(\n"
    "        resolveDroidThread({ ...options, thread, head: HEAD }),\n"
    '      ).rejects.toThrow("Resolution response lost");\n'
    "      const fresh = (await listDroidThreads(options))[0]!;\n"
    "      await resolveDroidThread({ ...options, thread: fresh, head: HEAD });\n"
    "      expect(replies).toBe(0);\n"
    "      expect(commentPages).toBe(2);\n"
    "      expect(fresh.resolved).toBe(true);\n"
    "    });\n"
    "  }\n"
    "});"
)
PUBLISHING_RESOLVE_REPLACEMENT = (
    "      await resolveDroidThread({ ...options, thread, head: HEAD });\n"
    "      expect(replies).toBe(0);\n"
    "      expect(resolutions).toBe(0);\n"
    "      expect(commentPages).toBe(1);\n"
    "      expect(thread.resolved).toBe(false);\n"
    "    });\n"
    "  }\n"
    '  it("0458/0480/0489 retries bot-only resolution without duplicating replies", async () => {\n'
    "    let commentPages = 0;\n"
    "    let resolutions = 0;\n"
    "    let replies = 0;\n"
    "    const droidAuthor = {\n"
    '      __typename: "Bot",\n'
    '      login: "factory-droid",\n'
    "      databaseId: 138933559,\n"
    "    };\n"
    "    const octokit = {\n"
    "      rest: {\n"
    "        pulls: {\n"
    "          createReplyForReviewComment: async () => {\n"
    "            replies++;\n"
    "            return { data: { id: 1000 } };\n"
    "          },\n"
    "        },\n"
    "      },\n"
    "      graphql: async (query: string, input: Record<string, unknown>) => {\n"
    '        if (query.includes("DroidViewer"))\n'
    '          return { viewer: { login: "factory-droid[bot]" } };\n'
    '        if (query.includes("DroidReviewThreadComments")) {\n'
    "          commentPages++;\n"
    '          expect(input).toEqual({ id: "THREAD", cursor: "NEXT" });\n'
    "          return {\n"
    "            node: {\n"
    "              comments: {\n"
    "                nodes: [\n"
    "                  {\n"
    "                    databaseId: 101,\n"
    "                    body: `✅ Fixed in ${HEAD.slice(0, 7)}.`,\n"
    "                    author: droidAuthor,\n"
    "                  },\n"
    "                ],\n"
    "                pageInfo: { hasNextPage: false, endCursor: null },\n"
    "              },\n"
    "            },\n"
    "          };\n"
    "        }\n"
    '        if (query.includes("DroidReviewThreadById")) {\n'
    '          expect(input).toEqual({ id: "THREAD" });\n'
    "          return {\n"
    "            node: {\n"
    '              id: "THREAD",\n'
    "              isResolved: false,\n"
    "              comments: {\n"
    "                nodes: [\n"
    "                  {\n"
    "                    databaseId: 1,\n"
    "                    body: encodeFindingMarker({\n"
    '                      id: "known",\n'
    '                      sev: "P1",\n'
    "                    }),\n"
    "                    author: droidAuthor,\n"
    "                  },\n"
    "                  ...Array.from({ length: 99 }, (_, n) => ({\n"
    "                    databaseId: n + 2,\n"
    '                    body: "Earlier bot reply",\n'
    "                    author: droidAuthor,\n"
    "                  })),\n"
    "                ],\n"
    '                pageInfo: { hasNextPage: true, endCursor: "NEXT" },\n'
    "              },\n"
    "            },\n"
    "          };\n"
    "        }\n"
    '        if (query.includes("DroidResolveThread")) {\n'
    "          if (++resolutions === 1)\n"
    '            throw new Error("Resolution response lost");\n'
    "          return { resolveReviewThread: { thread: { isResolved: true } } };\n"
    "        }\n"
    "        return {\n"
    "          repository: {\n"
    "            pullRequest: {\n"
    "              reviewThreads: {\n"
    "                nodes: [\n"
    "                  {\n"
    '                    id: "THREAD",\n'
    "                    isResolved: false,\n"
    '                    path: "src/a.ts",\n'
    "                    line: 3,\n"
    "                    comments: {\n"
    "                      nodes: [\n"
    "                        {\n"
    "                          databaseId: 1,\n"
    "                          body: encodeFindingMarker({\n"
    '                            id: "known",\n'
    '                            sev: "P1",\n'
    "                          }),\n"
    '                          url: "https://github.com/o/r/pull/7#discussion_r1",\n'
    "                          author: droidAuthor,\n"
    "                        },\n"
    "                        ...Array.from({ length: 99 }, (_, n) => ({\n"
    "                          databaseId: n + 2,\n"
    '                          body: "Earlier bot reply",\n'
    "                          author: droidAuthor,\n"
    "                        })),\n"
    "                      ],\n"
    '                      pageInfo: { hasNextPage: true, endCursor: "NEXT" },\n'
    "                    },\n"
    "                  },\n"
    "                ],\n"
    "                pageInfo: { hasNextPage: false, endCursor: null },\n"
    "              },\n"
    "            },\n"
    "          },\n"
    "        };\n"
    "      },\n"
    "    } as unknown as Octokits;\n"
    '    const options = { octokit, owner: "o", repo: "r", prNumber: 7 };\n'
    "    const thread = (await listDroidThreads(options))[0]!;\n"
    "    await expect(\n"
    "      resolveDroidThread({ ...options, thread, head: HEAD }),\n"
    '    ).rejects.toThrow("Resolution response lost");\n'
    "    const fresh = (await listDroidThreads(options))[0]!;\n"
    "    await resolveDroidThread({ ...options, thread: fresh, head: HEAD });\n"
    "    expect(replies).toBe(0);\n"
    "    expect(resolutions).toBe(2);\n"
    "    expect(commentPages).toBe(4);\n"
    "    expect(fresh.resolved).toBe(true);\n"
    "  });\n"
    "});"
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
    publishing_maint = root / PUBLISHING_MAINT_REL
    for path in (dispatch, review_flow, publishing_maint):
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

    publishing_maint_text = publishing_maint.read_text(encoding="utf-8")
    publishing_maint_text = _replace_once(
        publishing_maint,
        publishing_maint_text,
        PUBLISHING_RESOLVE_ANCHOR,
        PUBLISHING_RESOLVE_REPLACEMENT,
        "publishing maintenance human-reply auto-resolve",
    )

    dispatch.write_text(dispatch_text, encoding="utf-8")
    review_flow.write_text(review_flow_text, encoding="utf-8")
    publishing_maint.write_text(publishing_maint_text, encoding="utf-8")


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
