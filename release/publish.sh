#!/bin/bash
# Publishes a release on GitHub: a draft first, then all files, then public, so that nobody finds
# half of one, and it works where releases can't be changed. An older version never becomes the
# latest one. A release that this commit already made public stays as it is, and the folder gets
# its update.txt.
#
#   release/publish.sh <version> <folder with the files> <notes file>
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
# The one of macOS, so that it reads the same files here and on GitHub.
openssl=/usr/bin/openssl
version=$1 folder=$2 notes=$3
tag=v$version
: "${GITHUB_SHA:?}"

fail() { echo "$*" >&2; exit 1; }

# view [tag] <options>: `gh release view`, the latest release without a tag. Prints nothing when
# there is none; any other failure stops the run.
view() {
  local answer
  if answer=$(gh release view "$@" 2>&1); then
    echo "$answer"
  elif [[ $answer != "release not found" ]]; then
    fail "$answer"
  fi
}

tag_is_here() {
  [[ $(gh api "repos/{owner}/{repo}/commits/$tag" --jq .sha) == "$GITHUB_SHA" ]]
}

# GitHub ignores --target for a tag that exists, and the release would show that tag's code.
require_free_tag() {
  local refs
  # It answers with every tag that starts like this one.
  refs=$(gh api "repos/{owner}/{repo}/git/matching-refs/tags/$tag" --jq '.[].ref')
  grep -qx "refs/tags/$tag" <<<"$refs" || return 0
  tag_is_here || fail "The tag $tag is on another commit: delete it on GitHub, then run this job again"
}

# A try whose last answer was lost finds its own release here. The tap needs what was published.
keep_published() {
  tag_is_here || fail "$tag is already released, from another commit"
  gh release download "$tag" --dir "$folder" --clobber --pattern update.txt --pattern update.txt.sig
  "$openssl" dgst -sha256 -verify <("$openssl" x509 -in "$here/certificate.pem" -noout -pubkey) \
    -signature "$folder/update.txt.sig" "$folder/update.txt"
  grep -qx "version $version" "$folder/update.txt" || fail "update.txt of $tag names another version"
  echo "$tag is already public, from this commit: left as it is"
}

# A run that is repeated late must not take the download links back to its old version.
require_newer() {
  local latest newest
  latest=$(view --json tagName --jq .tagName)
  [[ -n $latest ]] || return 0
  newest=$(printf '%s\n' "${latest#v}" "$version" | sort -t . -k 1,1n -k 2,2n -k 3,3n | tail -n 1)
  [[ $latest != "$tag" && $newest == "$version" ]] ||
    fail "$latest is released already, so $tag can't come after it: start a new release"
}

write_notes() {
  cat "$notes"
  printf '### SHA-256\n\n```\n'
  (cd "$folder" && shasum -a 256 -- *)
  printf '```\n'
}

# GitHub lets no workflow publish a commit whose workflows aren't those of main any more.
refused() {
  fail "GitHub refused. If main has other workflows by now, start a new release; else run this job again."
}

draft=$(view "$tag" --json isDraft --jq .isDraft)
if [[ $draft == false ]]; then
  keep_published
  exit
fi
require_newer
require_free_tag
# A draft is what an attempt that failed left behind.
[[ -z $draft ]] || gh release delete "$tag" --yes
body=$(write_notes)
gh release create "$tag" --draft --target "$GITHUB_SHA" --title "$tag" --notes "$body" "$folder"/* || refused
gh release edit "$tag" --draft=false --latest || refused
