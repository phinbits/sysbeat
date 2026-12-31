#!/bin/bash
# Prints the version that follows the last tag, and writes notes about the commits since then.
# The first release is 0.1.0, and its notes don't list what led to it.
#
#   next-version.sh auto|patch|minor|major <notes file>
set -euo pipefail
level=$1 notes=$2

last=$(git describe --tags --abbrev=0 --match 'v[0-9]*.[0-9]*.[0-9]*' --exclude '*-*' 2>/dev/null || true)
commits=$(git log --no-merges --reverse --format=%s "${last:+$last..}HEAD")
if [[ -z $commits ]]; then
  echo "no commits since $last" >&2
  exit 1
fi

if [[ $level == auto ]]; then
  if grep -qE '^feat(\(.*\))?!?: ' <<<"$commits"; then level='minor'; else level='patch'; fi
fi

IFS=. read -r major minor patch <<<"${last#v}"
case $level in
  major) next=$((major + 1)).0.0 ;;
  minor) next=$((major)).$((minor + 1)).0 ;;
  patch) next=$((major)).$((minor)).$((patch + 1)) ;;
  *) echo "unknown level $level" >&2; exit 2 ;;
esac
[[ -n $last ]] || next=0.1.0

# title, grep options that pick its commits
section() {
  local lines
  lines=$(grep -E "${@:2}" <<<"$commits" | sed -E 's/^(feat|fix)(\(.*\))?!?: //; s/^/- /') || return 0
  printf '### %s\n%s\n\n' "$1" "$lines"
}
all() {
  section New '^feat(\(.*\))?!?: '
  section Fixed '^fix(\(.*\))?!?: '
  section Other -v '^(feat|fix)(\(.*\))?!?: '
}
if [[ -n $last ]]; then all >"$notes"; else echo "First release." >"$notes"; fi
echo "v$next"
