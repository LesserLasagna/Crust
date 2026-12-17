# shellcheck shell=bash
# Shared by the hooks in .githooks/. Sourced, never run.

hooks_say() { printf 'hooks: %s\n' "$@" >&2; }

# hooks_fail LINE...: print LINEs and the escape hatch, then exit 1.
hooks_fail() {
  hooks_say "$@"
  hooks_say 'nothing was committed or pushed.' \
    '--no-verify skips the hooks; CI still runs the gate.'
  exit 1
}

# The launcher comes from the hooks' own checkout, so hooks pointed at another
# clone (core.hooksPath) never execute that clone's scripts on the host.
HOOKS_SELF=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
HOOKS_TMP=
trap 'if [ -n "$HOOKS_TMP" ]; then rm -rf "$HOOKS_TMP"; fi' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

# hooks_new_tree: a fresh private directory in HOOKS_TMP, with HOOKS_TREE
# inside it for an exported tree. The gate reads the export, never the
# working tree, so unstaged edits cannot make a commit pass.
hooks_new_tree() {
  [ -z "$HOOKS_TMP" ] || rm -rf "$HOOKS_TMP"
  HOOKS_TMP=$(mktemp -d)
  HOOKS_TREE=$HOOKS_TMP/tree
  mkdir "$HOOKS_TREE"
}

# hooks_gate MODE: `just MODE` over HOOKS_TREE, in the hardened gate
# container from the host, or directly inside the dev container.
hooks_gate() {
  [ -x "$HOOKS_TREE/scripts/gate" ] \
    || hooks_fail 'the tree has no scripts/gate, so the hooks cannot gate it.'
  # Reports stay beside the export: gated code must not write into the hooks' checkout.
  RDC_REPORTS=$HOOKS_TMP/reports GATE_SNAPSHOT=1 \
    "$HOOKS_SELF/scripts/in-container" --tree "$HOOKS_TREE" just "$1"
}
