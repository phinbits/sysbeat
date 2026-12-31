#!/bin/bash
# Points the app's cask in a checkout of the tap at a new release, and pushes that.
#
#   release/update-tap.sh <version> <SHA-256 of the dmg> <checkout of the tap>
set -euo pipefail
source "$(dirname "$0")/app.conf"
version=$1 sum=$2
cd "$3"

bin/update-cask "$app" "$version" "$sum"
git add --all
# Nothing to do when an earlier run got this far.
if git diff --cached --quiet; then
  echo "the tap already has $app $version"
else
  git -c user.name="github-actions[bot]" -c user.email="41898282+github-actions[bot]@users.noreply.github.com" \
    commit --message "$app $version"
  git push
fi
