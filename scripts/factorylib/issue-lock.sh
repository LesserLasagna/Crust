#!/usr/bin/env bash
# Shared by the controller and its mechanical stage CLI, never by sandboxed workers.

factory_acquire_lock() {
  local key=$1 prefix=$2 variable=$3 scope=$4 busy=$5
  local lock_dir lock_key lock_path inherited=${!variable:-} descriptor
  lock_dir="${XDG_RUNTIME_DIR:-/tmp}/crust-factory-$UID"
  [ ! -L "$lock_dir" ] || die "unsafe factory lock directory" 1
  (umask 077; mkdir -p "$lock_dir")
  [ -O "$lock_dir" ] && [ "$(stat -c %a "$lock_dir")" = "700" ] ||
    die "factory lock directory must be private and owned by this user" 1
  lock_key=$(printf '%s' "$key" | sha256sum)
  lock_path="$lock_dir/$prefix${lock_key%% *}.lock"
  [ ! -L "$lock_path" ] || die "unsafe factory $scope lock file" 1
  if [[ "$inherited" =~ ^[0-9]+$ ]] && [ "$(readlink "/proc/self/fd/$inherited")" = "$lock_path" ]; then
    flock -n "$inherited" || die "inherited factory $scope lock is unavailable" 1
    return 0
  fi
  # The descriptor must survive this function and every inherited child.
  exec {descriptor}>"$lock_path"
  flock -w 30 "$descriptor" || die "$busy" 1
  export "$variable=$descriptor"
}

factory_issue_lock() {
  local repo=$1 issue=$2
  [[ "$repo" =~ ^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$ ]] || die "invalid repository" 2
  # GitHub repository names are case-insensitive; every spelling shares one lock.
  factory_acquire_lock "${repo,,}/$issue" "" FACTORY_ISSUE_LOCK_FD issue \
    "issue execution already owns the lock; retry this issue"
}

factory_repository_lock() {
  local repo=$1
  [[ "$repo" =~ ^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$ ]] || die "invalid repository" 2
  factory_acquire_lock "${repo,,}" repository- FACTORY_REPOSITORY_LOCK_FD repository \
    "repository admission is already active; retry after the current admission completes"
}
