# Design: Project Board Auto-Add (`project-auto-add`)

## Context

Project `#4` is owned by the user `LesserLasagna`. GitHub's built-in project
workflows (`Auto-add to project`, `Item added to project`, `Item closed`,
`Pull request merged`, and others) are configured only in the project settings
UI. The GraphQL API exposes each workflow's `name` and `enabled` flag through
`ProjectV2.workflows`, but not the auto-add filter or the Status value a
workflow sets.

## Decisions

### Audit as a `scripts/feature-pipeline` subcommand

`audit-project [--owner LOGIN] [--project N]` lives beside `audit-labels`, so
it reuses the injectable `FACTORY_GH_BIN` and the existing offline test
harness. Defaults: owner is the owner of `FACTORY_REPO`
(`LesserLasagna`), project is `FACTORY_PROJECT_NUMBER` or `4` (the
`board.projectNumber` in `factory/factory.yaml`).

Query:

```graphql
query($owner: String!, $number: Int!) {
  user(login: $owner) {
    projectV2(number: $number) { workflows(first: 50) { nodes { name enabled } } }
  }
}
```

`gh api graphql --jq` flattens the nodes into `enabled|name` lines.

### Required workflows

| Workflow | Why |
| --- | --- |
| `Auto-add to project` | Adds new issues and pull requests from the repository. |
| `Item added to project` | Sets Status to `Todo`, so a new issue lands in Todo. |
| `Item closed` | Sets Status to `Done`. |
| `Pull request merged` | Sets Status to `Done`. |

`Item added to project` is required because auto-add alone leaves Status
empty; the issue's "appears in Todo" criterion depends on it.

### Outcomes

- Every required workflow enabled: print `audit-project: OK (...)`, exit `0`.
- Any required workflow disabled or absent: print one
  `audit-project: FAIL — ...` line per problem to stderr, exit `1`.
- `gh` fails (project not found or not readable, network): exit `2` with a
  message naming the `read:project` scope.
- Invalid `--project` value or unknown option: exit `2`.

### What stays manual

The audit cannot see the auto-add filter or the target Status values, so the
runbook lists them and ends with a test-issue check that covers both.

## Testing

`scripts/test-feature-pipeline` gains a stub for `gh api graphql` that prints
rows from a state file, records its arguments, and fails on demand. Cases: all
enabled (exit `0`, query carries owner and project number), one disabled
(exit `1`, names it), one missing (exit `1`, names it), API failure (exit `2`),
invalid project number (exit `2`). No Rust code changes, so workspace
coverage is unaffected.
