# shellcheck shell=bash
# Shared by scripts/release-notify and scripts/sentry-dashboard: JSON
# requests through curl with the URL and any bearer token passed on stdin
# (`curl --config -`), so secrets never appear in a process list.

die() {
  printf '%s: %s\n' "${0##*/}" "$*" >&2
  exit 1
}

# A curl config value may not hold a quote, a backslash or a newline/CR.
config_safe() {
  [[ $1 != *[\"\\$'\n'$'\r']* ]]
}

# request METHOD URL BODY [TOKEN]: prints the response body; fails on an HTTP
# error, a timeout, or a value that cannot be passed safely.
request() {
  local method=$1 target=$2 body=$3 token=${4:-}
  config_safe "$target" || die 'URL holds a quote, backslash or newline'
  config_safe "$token" || die 'token holds a quote, backslash or newline'
  {
    printf 'url = "%s"\n' "$target"
    if [ -n "$token" ]; then
      printf 'header = "Authorization: Bearer %s"\n' "$token"
    fi
  } | curl --silent --show-error --fail-with-body --max-time 30 --retry 2 \
    --request "$method" --header 'Content-Type: application/json' \
    --data-binary "$body" --config -
}

# uri VALUE: VALUE percent-encoded for one URL path segment.
uri() {
  jq -rn --arg value "$1" '$value | @uri'
}
