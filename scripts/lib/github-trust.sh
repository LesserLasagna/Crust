# shellcheck shell=bash
# Shared GitHub author-trust helpers for scripts/sentry-issues and
# scripts/feature-pipeline.

# Null-safe jq predicate: true when an issue or comment carries trusted author
# metadata (OWNER, MEMBER, or COLLABORATOR, or github-actions[bot]).
# Note: MEMBER does not guarantee repository write access on org repos, so
# callers MUST still verify effective write/maintain/admin permission via
# gh_check_repo_write for every non-Actions login.
# shellcheck disable=SC2034
gh_trusted_marker_author_jq='((.author_association | IN("OWNER", "MEMBER", "COLLABORATOR")) or ((if (.user | type) == "object" then .user.login else null end) == "github-actions[bot]"))'

# gh_check_repo_write GH_BIN REPO ACTOR
# Prints the resolved permission on stdout (admin|maintain|write on success,
# `invalid` on invalid syntax, or the lower/empty permission as `none`).
# Returns:
#   0  actor has admin, maintain, or write permission on REPO
#   1  actor is syntactically invalid or lacks write/maintain/admin permission
#   3  permission lookup failed (unavailable / API error)
gh_check_repo_write() {
  local gh_exec=$1 repo=$2 actor=$3 perm
  [[ "$actor" =~ ^[A-Za-z0-9][A-Za-z0-9-]*(\[bot\])?$ ]] || {
    printf 'invalid\n'
    return 1
  }
  perm=$("$gh_exec" api "repos/$repo/collaborators/$actor/permission" --jq '.permission // empty' 2>/dev/null) \
    || return 3
  printf '%s\n' "${perm:-none}"
  case "$perm" in
    admin | maintain | write) return 0 ;;
    *) return 1 ;;
  esac
}
