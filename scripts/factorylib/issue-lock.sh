#!/usr/bin/env bash
# Shared by the controller and its mechanical stage CLI, never by sandboxed workers.

factory_issue_lock() {
  local repo=$1 issue=$2 lock_dir lock_key lock_path inherited=${FACTORY_ISSUE_LOCK_FD:-}
  [[ "$repo" =~ ^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$ ]] || die "invalid repository" 2
  lock_dir="${XDG_RUNTIME_DIR:-/tmp}/crust-factory-$UID"
  [ ! -L "$lock_dir" ] || die "unsafe factory lock directory" 1
  (umask 077; mkdir -p "$lock_dir")
  [ -O "$lock_dir" ] && [ "$(stat -c %a "$lock_dir")" = "700" ] ||
    die "factory lock directory must be private and owned by this user" 1
  # GitHub repository names are case-insensitive; every spelling shares one lock.
  lock_key=$(printf '%s/%s' "${repo,,}" "$issue" | sha256sum)
  lock_path="$lock_dir/${lock_key%% *}.lock"
  [ ! -L "$lock_path" ] || die "unsafe factory lock file" 1
  if [[ "$inherited" =~ ^[0-9]+$ ]] && [ "$(readlink "/proc/self/fd/$inherited")" = "$lock_path" ]; then
    flock -n "$inherited" || die "inherited factory lock is unavailable" 1
    return 0
  fi
  exec {factory_lock_fd}>"$lock_path"
  flock -w 30 "$factory_lock_fd" || die "issue execution already owns the lock; retry this issue" 1
  export FACTORY_ISSUE_LOCK_FD=$factory_lock_fd
}

factory_repository_lock() {
  local repo=$1 lock_dir lock_key lock_path inherited=${FACTORY_REPOSITORY_LOCK_FD:-}
  [[ "$repo" =~ ^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$ ]] || die "invalid repository" 2
  lock_dir="${XDG_RUNTIME_DIR:-/tmp}/crust-factory-$UID"
  [ ! -L "$lock_dir" ] || die "unsafe factory lock directory" 1
  (umask 077; mkdir -p "$lock_dir")
  [ -O "$lock_dir" ] && [ "$(stat -c %a "$lock_dir")" = "700" ] ||
    die "factory lock directory must be private and owned by this user" 1
  lock_key=$(printf '%s' "${repo,,}" | sha256sum)
  lock_path="$lock_dir/repository-${lock_key%% *}.lock"
  [ ! -L "$lock_path" ] || die "unsafe factory repository lock file" 1
  if [[ "$inherited" =~ ^[0-9]+$ ]] && [ "$(readlink "/proc/self/fd/$inherited")" = "$lock_path" ]; then
    flock -n "$inherited" || die "inherited factory repository lock is unavailable" 1
    return 0
  fi
  exec {factory_repository_lock_fd}>"$lock_path"
  flock -w 30 "$factory_repository_lock_fd" ||
    die "repository admission is already active; retry after the current admission completes" 1
  export FACTORY_REPOSITORY_LOCK_FD=$factory_repository_lock_fd
}
