#!/usr/bin/env python3
"""Adapt upstream Factory-AI/droid-action test fixtures to Crust's base-bound security contract."""

from pathlib import Path
import sys


DISPATCH_REL = Path("test/dispatch-safety.test.ts")
REVIEW_FLOW_REL = Path("test/integration/review-flow.test.ts")
PUBLISHING_MAINT_REL = Path("test/review/all-comments-publishing-maintenance.test.ts")
REVIEW_LIFECYCLE_REL = Path("test/github/review-lifecycle.test.ts")
UX_ACCEPTANCE_REL = Path("test/core/review/ux-acceptance.test.ts")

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
    "\n"
    '  it("preserves supplied fixed-reply evidence when live node refresh is stale", async () => {\n'
    "    let replies = 0;\n"
    "    let resolutions = 0;\n"
    "    const droidAuthor = {\n"
    '      __typename: "Bot",\n'
    '      login: "factory-droid",\n'
    "      databaseId: 138933559,\n"
    "    };\n"
    "    const octokit = {\n"
    "      rest: {\n"
    "        pulls: {\n"
    "          createReplyForReviewComment: async () => {\n"
    "            replies += 1;\n"
    "            return { data: { id: 1000 } };\n"
    "          },\n"
    "        },\n"
    "      },\n"
    "      graphql: async (query: string) => {\n"
    '        if (query.includes("DroidReviewThreadById")) {\n'
    "          return {\n"
    "            node: {\n"
    '              id: "T_stale",\n'
    "              isResolved: false,\n"
    "              comments: {\n"
    "                pageInfo: { hasNextPage: false, endCursor: null },\n"
    "                nodes: [\n"
    "                  {\n"
    "                    databaseId: 1,\n"
    '                    body: encodeFindingMarker({ id: "f-stale", sev: "P1" }),\n'
    "                    author: droidAuthor,\n"
    "                  },\n"
    "                ],\n"
    "              },\n"
    "            },\n"
    "          };\n"
    "        }\n"
    '        if (query.includes("DroidResolveThread")) {\n'
    "          resolutions += 1;\n"
    "          return { resolveReviewThread: { thread: { isResolved: true } } };\n"
    "        }\n"
    '        throw new Error(`Unexpected query: ${query}`);\n'
    "      },\n"
    "    } as unknown as Octokits;\n"
    "    const thread = {\n"
    '      nodeId: "T_stale",\n'
    "      commentId: 1,\n"
    '      findingId: "f-stale",\n'
    '      path: "src/a.ts",\n'
    "      line: 3,\n"
    '      url: "https://github.com/o/r/pull/7#discussion_r1",\n'
    "      resolved: false,\n"
    "      comments: [\n"
    "        {\n"
    "          id: 1,\n"
    '          body: encodeFindingMarker({ id: "f-stale", sev: "P1" }),\n'
    "          byDroid: true,\n"
    "        },\n"
    "        {\n"
    "          id: 2,\n"
    "          body: `✅ Fixed in ${HEAD.slice(0, 7)}.`,\n"
    "          byDroid: true,\n"
    "        },\n"
    "      ],\n"
    "    };\n"
    '    const options = { octokit, owner: "o", repo: "r", prNumber: 7 };\n'
    "    await resolveDroidThread({ ...options, thread, head: HEAD });\n"
    "    expect(replies).toBe(0);\n"
    "    expect(resolutions).toBe(1);\n"
    "    expect(thread.resolved).toBe(true);\n"
    "  });\n"
    "\n"
    '  it("updates local thread.resolved when live readback shows thread already resolved", async () => {\n'
    "    let replies = 0;\n"
    "    let resolutions = 0;\n"
    "    const droidAuthor = {\n"
    '      __typename: "Bot",\n'
    '      login: "factory-droid",\n'
    "      databaseId: 138933559,\n"
    "    };\n"
    "    const octokit = {\n"
    "      rest: {\n"
    "        pulls: {\n"
    "          createReplyForReviewComment: async () => {\n"
    "            replies += 1;\n"
    "            return { data: { id: 1000 } };\n"
    "          },\n"
    "        },\n"
    "      },\n"
    "      graphql: async (query: string) => {\n"
    '        if (query.includes("DroidReviewThreadById")) {\n'
    "          return {\n"
    "            node: {\n"
    '              id: "T_resolved",\n'
    "              isResolved: true,\n"
    "              comments: {\n"
    "                pageInfo: { hasNextPage: false, endCursor: null },\n"
    "                nodes: [\n"
    "                  {\n"
    "                    databaseId: 1,\n"
    '                    body: encodeFindingMarker({ id: "f-done", sev: "P1" }),\n'
    "                    author: droidAuthor,\n"
    "                  },\n"
    "                ],\n"
    "              },\n"
    "            },\n"
    "          };\n"
    "        }\n"
    '        if (query.includes("DroidResolveThread")) {\n'
    "          resolutions += 1;\n"
    "          return { resolveReviewThread: { thread: { isResolved: true } } };\n"
    "        }\n"
    '        throw new Error(`Unexpected query: ${query}`);\n'
    "      },\n"
    "    } as unknown as Octokits;\n"
    "    const thread = {\n"
    '      nodeId: "T_resolved",\n'
    "      commentId: 1,\n"
    '      findingId: "f-done",\n'
    '      path: "src/a.ts",\n'
    "      line: 3,\n"
    '      url: "https://github.com/o/r/pull/7#discussion_r1",\n'
    "      resolved: false,\n"
    "      comments: [\n"
    "        {\n"
    "          id: 1,\n"
    '          body: encodeFindingMarker({ id: "f-done", sev: "P1" }),\n'
    "          byDroid: true,\n"
    "        },\n"
    "      ],\n"
    "    };\n"
    '    const options = { octokit, owner: "o", repo: "r", prNumber: 7 };\n'
    "    await resolveDroidThread({ ...options, thread, head: HEAD });\n"
    "    expect(replies).toBe(0);\n"
    "    expect(resolutions).toBe(0);\n"
    "    expect(thread.resolved).toBe(true);\n"
    "  });\n"
    "});"
)


LIFECYCLE_BY_ID_ANCHOR = (
    '        if (query.includes("DroidReviewThreads"))\n'
    "          return {\n"
    "            repository: {\n"
    "              pullRequest: {\n"
    "                reviewThreads: {\n"
    "                  nodes: threads,\n"
    "                  pageInfo: { hasNextPage: false, endCursor: null },\n"
    "                },\n"
    "              },\n"
    "            },\n"
    "          };"
)
LIFECYCLE_BY_ID_REPLACEMENT = (
    '        if (query.includes("DroidReviewThreadById")) {\n'
    "          const found = threads.find((item: any) => item.id === input.id);\n"
    "          return {\n"
    "            node: found\n"
    "              ? { isResolved: found.isResolved, comments: found.comments }\n"
    "              : null,\n"
    "          };\n"
    "        }\n"
    + LIFECYCLE_BY_ID_ANCHOR
)
LIFECYCLE_AMBIGUOUS_ANCHOR = (
    '  it("incremental safety: retries only native resolution after an ambiguous fixed-reply create", async () => {\n'
    "    const f = fixture();\n"
    "    f.setThreads(false);\n"
    "    const failReply = Object.assign(async () => {\n"
    '      throw Object.assign(new Error("Synthetic ambiguous reply"), {\n'
    "        status: 500,\n"
    "      });\n"
    "    }, f.octokit.rest.pulls.createReplyForReviewComment);\n"
    "    const reply = spyOn(\n"
    "      f.octokit.rest.pulls,\n"
    '      "createReplyForReviewComment",\n'
    "    ).mockImplementation(failReply);\n"
    "    await f.prepare();\n"
    "    await f.post(\n"
    "      [],\n"
    "      [\n"
    "        {\n"
    '          id: "f-known",\n'
    '          status: "fixed",\n'
    '          evidence: "The timeout guard is restored.",\n'
    "        },\n"
    "      ],\n"
    "    );\n"
    "    expect(reply).toHaveBeenCalledTimes(1);\n"
    "    expect(\n"
    "      f.calls.filter(\n"
    "        (call) =>\n"
    '          call.method === "graphql" &&\n'
    '          call.input.query.includes("DroidResolveThread"),\n'
    "      ),\n"
    "    ).toHaveLength(1);\n"
    '    expect(decodeReviewState(f.body())?.findings[0]?.state).toBe("resolved");\n'
    "    expect(\n"
    "      decodeReviewState(f.body())?.findings[0]?.finding?.pendingThreadAction,\n"
    "    ).toBeUndefined();\n"
    "  });"
)
LIFECYCLE_AMBIGUOUS_REPLACEMENT = (
    '  it("incremental safety: retries only native resolution after an ambiguous fixed-reply create", async () => {\n'
    "    const f = fixture();\n"
    "    f.setThreads(false);\n"
    "    let replyLanded = false;\n"
    "    const graphql = f.octokit.graphql;\n"
    '    spyOn(f.octokit, "graphql").mockImplementation((async (\n'
    "      query: string,\n"
    "      input: any,\n"
    "    ) => {\n"
    "      const result = await graphql(query, input);\n"
    '      if (replyLanded && query.includes("DroidReviewThreadById") && (result as any)?.node?.comments?.nodes) {\n'
    "        const node = (result as any).node;\n"
    "        return {\n"
    "          node: {\n"
    "            ...node,\n"
    "            comments: {\n"
    "              ...node.comments,\n"
    "              nodes: [\n"
    "                ...node.comments.nodes,\n"
    "                {\n"
    "                  databaseId: 901,\n"
    "                  body: `✅ Fixed in ${HEAD.slice(0, 7)}.`,\n"
    '                  author: { __typename: "Bot", login: "factory-droid", databaseId: 138933559 },\n'
    "                },\n"
    "              ],\n"
    "            },\n"
    "          },\n"
    "        };\n"
    "      }\n"
    "      return result;\n"
    "    }) as typeof f.octokit.graphql);\n"
    "    const failReply = Object.assign(async () => {\n"
    "      replyLanded = true;\n"
    '      throw Object.assign(new Error("Synthetic ambiguous reply"), {\n'
    "        status: 500,\n"
    "      });\n"
    "    }, f.octokit.rest.pulls.createReplyForReviewComment);\n"
    "    const reply = spyOn(\n"
    "      f.octokit.rest.pulls,\n"
    '      "createReplyForReviewComment",\n'
    "    ).mockImplementation(failReply);\n"
    "    await f.prepare();\n"
    "    await f.post(\n"
    "      [],\n"
    "      [\n"
    "        {\n"
    '          id: "f-known",\n'
    '          status: "fixed",\n'
    '          evidence: "The timeout guard is restored.",\n'
    "        },\n"
    "      ],\n"
    "    );\n"
    "    expect(reply).toHaveBeenCalledTimes(1);\n"
    "    expect(\n"
    "      f.calls.filter(\n"
    "        (call) =>\n"
    '          call.method === "graphql" &&\n'
    '          call.input.query.includes("DroidResolveThread"),\n'
    "      ),\n"
    "    ).toHaveLength(1);\n"
    '    expect(decodeReviewState(f.body())?.findings[0]?.state).toBe("resolved");\n'
    "    expect(\n"
    "      decodeReviewState(f.body())?.findings[0]?.finding?.pendingThreadAction,\n"
    "    ).toBeUndefined();\n"
    "  });\n"
    '  it("incremental safety: never resolves without a confirmed fixed reply after 4xx or unconfirmed 5xx", async () => {\n'
    "    for (const status of [422, 500]) {\n"
    "      const f = fixture();\n"
    "      f.setThreads(false);\n"
    "      const failReply = Object.assign(async () => {\n"
    '        throw Object.assign(new Error(`Synthetic reply failure ${status}`), {\n'
    "          status,\n"
    "        });\n"
    "      }, f.octokit.rest.pulls.createReplyForReviewComment);\n"
    "      const reply = spyOn(\n"
    "        f.octokit.rest.pulls,\n"
    '        "createReplyForReviewComment",\n'
    "      ).mockImplementation(failReply);\n"
    "      await f.prepare();\n"
    "      await f.post(\n"
    "        [],\n"
    "        [\n"
    "          {\n"
    '            id: "f-known",\n'
    '            status: "fixed",\n'
    '            evidence: "The timeout guard is restored.",\n'
    "          },\n"
    "        ],\n"
    "      );\n"
    "      expect(reply).toHaveBeenCalledTimes(status === 500 ? 1 : 3);\n"
    "      expect(\n"
    "        f.calls.filter(\n"
    "          (call) =>\n"
    '            call.method === "graphql" &&\n'
    '            call.input.query.includes("DroidResolveThread"),\n'
    "        ),\n"
    "      ).toHaveLength(0);\n"
    "      expect(\n"
    "        decodeReviewState(f.body())?.findings[0]?.finding?.pendingThreadAction,\n"
    '      ).toBe("resolve");\n'
    "      expect(\n"
    "        decodeReviewState(f.body())?.findings[0]?.finding?.fixedReplyState,\n"
    '      ).toBe(status === 500 ? "ambiguous" : "needed");\n'
    "      // Review 2 reloads flattened prior.fixedReplyState from persisted summary state.\n"
    "      await f.prepare(undefined, true);\n"
    "      await f.post([], []);\n"
    "      expect(reply).toHaveBeenCalledTimes(status === 500 ? 1 : 6);\n"
    "      expect(\n"
    "        f.calls.filter(\n"
    "          (call) =>\n"
    '            call.method === "graphql" &&\n'
    '            call.input.query.includes("DroidResolveThread"),\n'
    "        ),\n"
    "      ).toHaveLength(0);\n"
    "      expect(\n"
    "        decodeReviewState(f.body())?.findings[0]?.finding?.fixedReplyState,\n"
    '      ).toBe(status === 500 ? "ambiguous" : "needed");\n'
    "    }\n"
    "  });\n"
    '  it("incremental safety: preserves fixedReplyState when thread listing omits the thread and posts reply on retry", async () => {\n'
    "    const f = fixture();\n"
    "    // Review 1: thread listing returns no threads (e.g. transient optional listing failure).\n"
    "    const reply = spyOn(\n"
    "      f.octokit.rest.pulls,\n"
    '      "createReplyForReviewComment",\n'
    "    );\n"
    "    await f.prepare();\n"
    "    await f.post(\n"
    "      [],\n"
    "      [\n"
    "        {\n"
    '          id: "f-known",\n'
    '          status: "fixed",\n'
    '          evidence: "The timeout guard is restored.",\n'
    "        },\n"
    "      ],\n"
    "    );\n"
    "    expect(reply).toHaveBeenCalledTimes(0);\n"
    "    expect(\n"
    "      decodeReviewState(f.body())?.findings[0]?.finding?.fixedReplyState,\n"
    '    ).toBe("needed");\n'
    "    // Review 2: thread listing succeeds -> posts fixed reply first, then resolves thread.\n"
    "    f.setThreads(false);\n"
    "    await f.prepare(undefined, true);\n"
    "    await f.post([], []);\n"
    "    expect(reply).toHaveBeenCalledTimes(1);\n"
    "    expect(\n"
    "      f.calls.filter(\n"
    "        (call) =>\n"
    '          call.method === "graphql" &&\n'
    '          call.input.query.includes("DroidResolveThread"),\n'
    "      ),\n"
    "    ).toHaveLength(1);\n"
    "    expect(\n"
    "      decodeReviewState(f.body())?.findings[0]?.finding?.fixedReplyState,\n"
    '    ).toBe("confirmed");\n'
    "    // Review 3: stale readback observes thread as unresolved without the reply -> must not duplicate reply.\n"
    "    f.setThreads(false);\n"
    "    await f.prepare(undefined, true);\n"
    "    await f.post([], []);\n"
    "    expect(reply).toHaveBeenCalledTimes(1);\n"
    "    expect(\n"
    "      f.calls.filter(\n"
    "        (call) =>\n"
    '          call.method === "graphql" &&\n'
    '          call.input.query.includes("DroidResolveThread"),\n'
    "      ),\n"
    "    ).toHaveLength(2);\n"
    "    expect(\n"
    "      decodeReviewState(f.body())?.findings[0]?.finding?.fixedReplyState,\n"
    '    ).toBe("confirmed");\n'
    "  });\n"
    '  it("incremental safety: ordinary same-head rerun retries pending fixed-reply and resolution work after recovery", async () => {\n'
    "    const f = fixture();\n"
    "    f.setThreads(false);\n"
    "    let failReply = true;\n"
    "    const origReply = f.octokit.rest.pulls.createReplyForReviewComment;\n"
    "    const reply = spyOn(\n"
    "      f.octokit.rest.pulls,\n"
    '      "createReplyForReviewComment",\n'
    "    ).mockImplementation(\n"
    "      Object.assign(async (...args: Parameters<typeof origReply>) => {\n"
    "        if (failReply)\n"
    '          throw Object.assign(new Error("Temporary 422"), { status: 422 });\n'
    "        return origReply(...args);\n"
    "      }, origReply),\n"
    "    );\n"
    "    await f.prepare();\n"
    "    await f.post(\n"
    "      [],\n"
    "      [\n"
    "        {\n"
    '          id: "f-known",\n'
    '          status: "fixed",\n'
    '          evidence: "The timeout guard is restored.",\n'
    "        },\n"
    "      ],\n"
    "    );\n"
    "    expect(reply).toHaveBeenCalledTimes(3);\n"
    "    expect(\n"
    "      decodeReviewState(f.body())?.findings[0]?.finding?.pendingThreadAction,\n"
    '    ).toBe("resolve");\n'
    "    expect(\n"
    "      decodeReviewState(f.body())?.findings[0]?.finding?.fixedReplyState,\n"
    '    ).toBe("needed");\n'
    "    // Endpoint recovers; an ordinary same-head rerun (without force-full) must NOT skip.\n"
    "    failReply = false;\n"
    "    const rerun = await f.prepare();\n"
    "    expect(rerun.skipReason).toBeUndefined();\n"
    "    await f.post([], []);\n"
    "    expect(reply).toHaveBeenCalledTimes(4);\n"
    "    expect(\n"
    '      f.calls.filter((call) => call.method === "reply"),\n'
    "    ).toHaveLength(1);\n"
    "    expect(\n"
    "      f.calls.filter(\n"
    "        (call) =>\n"
    '          call.method === "graphql" &&\n'
    '          call.input.query.includes("DroidResolveThread"),\n'
    "      ),\n"
    "    ).toHaveLength(1);\n"
    "    expect(\n"
    "      decodeReviewState(f.body())?.findings[0]?.finding?.pendingThreadAction,\n"
    "    ).toBeUndefined();\n"
    "    expect(\n"
    "      decodeReviewState(f.body())?.findings[0]?.finding?.fixedReplyState,\n"
    '    ).toBe("confirmed");\n'
    "    // Subsequent ordinary same-head rerun with no pending work skips cleanly.\n"
    "    const afterClean = await f.prepare();\n"
    '    expect(afterClean.skipReason).toContain("No new changes");\n'
    "  });"
)
UX_BY_ID_ANCHOR = (
    '      if (String(call.body.query).includes("DroidReviewThreads"))\n'
    "        return Response.json({\n"
    "          data: {\n"
    "            repository: {\n"
    "              pullRequest: {\n"
    "                reviewThreads: {\n"
    "                  nodes: [thread(options.resolved)],\n"
    "                  pageInfo: { hasNextPage: false, endCursor: null },\n"
    "                },\n"
    "              },\n"
    "            },\n"
    "          },\n"
    "        });"
)
UX_BY_ID_REPLACEMENT = (
    '      if (String(call.body.query).includes("DroidReviewThreadById")) {\n'
    "        const target = thread(options.resolved);\n"
    "        return Response.json({\n"
    "          data: {\n"
    "            node:\n"
    "              object(call.body.variables).id === target.id\n"
    "                ? { isResolved: target.isResolved, comments: target.comments }\n"
    "                : null,\n"
    "          },\n"
    "        });\n"
    "      }\n"
    + UX_BY_ID_ANCHOR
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
    review_lifecycle = root / REVIEW_LIFECYCLE_REL
    ux_acceptance = root / UX_ACCEPTANCE_REL
    for path in (dispatch, review_flow, publishing_maint, review_lifecycle, ux_acceptance):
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

    review_lifecycle_text = review_lifecycle.read_text(encoding="utf-8")
    review_lifecycle_text = _replace_once(
        review_lifecycle,
        review_lifecycle_text,
        LIFECYCLE_BY_ID_ANCHOR,
        LIFECYCLE_BY_ID_REPLACEMENT,
        "review-lifecycle DroidReviewThreadById mock",
    )
    review_lifecycle_text = _replace_once(
        review_lifecycle,
        review_lifecycle_text,
        LIFECYCLE_AMBIGUOUS_ANCHOR,
        LIFECYCLE_AMBIGUOUS_REPLACEMENT,
        "review-lifecycle ambiguous reply retry",
    )

    ux_acceptance_text = ux_acceptance.read_text(encoding="utf-8")
    ux_acceptance_text = _replace_once(
        ux_acceptance,
        ux_acceptance_text,
        UX_BY_ID_ANCHOR,
        UX_BY_ID_REPLACEMENT,
        "ux-acceptance DroidReviewThreadById mock",
    )

    dispatch.write_text(dispatch_text, encoding="utf-8")
    review_flow.write_text(review_flow_text, encoding="utf-8")
    publishing_maint.write_text(publishing_maint_text, encoding="utf-8")
    review_lifecycle.write_text(review_lifecycle_text, encoding="utf-8")
    ux_acceptance.write_text(ux_acceptance_text, encoding="utf-8")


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
