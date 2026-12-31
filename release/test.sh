#!/bin/bash
# Tries what publish.sh, next-version.sh and notices.py decide, with a gh that only answers, throwaway
# repositories and made-up crates. Changes nothing outside its temporary folder.
#
#   release/test.sh
# shellcheck disable=SC2016,SC2329  # checks are called and quoted by name
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
next=$here/../.github/next-version.sh
source "$here/app.conf"
work=$(mktemp -d)
# Where there is an `archive` command, it keeps what would be deleted.
discard=(rm -rf)
! command -v archive >/dev/null || discard=(archive -rf)
trap '"${discard[@]}" "$work"' EXIT
failed=0

check() { # what should hold, then a command that tells
  "${@:2}" || { echo "FAILED: $1"; failed=1; }
}

# publish.sh in a copy, with a certificate of its own.
mkdir -p "$work/release" "$work/bin" "$work/published"
cp "$here/publish.sh" "$here/app.conf" "$work/release/"
openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj /CN=test \
  -keyout "$work/key.pem" -out "$work/release/certificate.pem" 2>/dev/null
printf 'version 0.2.0\nthe published one\n' >"$work/published/update.txt"
openssl dgst -sha256 -sign "$work/key.pem" -out "$work/published/update.txt.sig" "$work/published/update.txt"
cat >"$work/bin/gh" <<'END'
#!/bin/bash
# The release asked about is STATE (none, draft or public), the latest one LATEST, and TAG_SHA the
# commit its tag is on, empty without a tag.
echo "$1 $2" >>"$WORK/calls"
case "$1 $2" in
  "release view")
    if [[ $3 == --json && -n $LATEST ]]; then echo "$LATEST"
    elif [[ $3 != --json && $STATE == draft ]]; then echo true
    elif [[ $3 != --json && $STATE == public ]]; then echo false
    else echo "release not found" >&2; exit 1; fi ;;
  "release download") cp "$WORK"/published/update.txt* "$5/" ;;
  api\ */matching-refs/*) [[ -z $TAG_SHA ]] || echo "refs/tags/${2##*/}" ;;
  api\ */commits/*) echo "$TAG_SHA" ;;
esac
END
chmod +x "$work/bin/gh"

publish() { # version, STATE, LATEST, TAG_SHA
  rm -f "$work/calls" "$work/out/"*
  mkdir -p "$work/out"
  echo new >"$work/out/$name.dmg"
  echo "First release." >"$work/notes.md"
  PATH="$work/bin:$PATH" WORK=$work STATE=$2 LATEST=$3 TAG_SHA=$4 GITHUB_SHA=here \
    "$work/release/publish.sh" "$1" "$work/out" "$work/notes.md" >"$work/log" 2>&1
}
called() { grep -qx "release $1" "$work/calls"; }
untouched() { ! grep -qE '^release (create|edit|delete)$' "$work/calls"; }

check "a first release is published" publish 0.1.0 none "" ""
check "it is made as a draft and then made public" called edit
check "a published release of this commit is kept" publish 0.2.0 public v0.2.0 here
check "keeping it changes nothing" untouched
check "the folder gets the published list" cmp -s "$work/out/update.txt" "$work/published/update.txt"
check "a published release of another commit is refused" eval '! publish 0.2.0 public v0.2.0 other'
check "an older version is refused" eval '! publish 0.1.1 none v0.2.0 ""'
check "refusing it changes nothing" untouched
check "a leftover draft is replaced" publish 0.3.0 draft v0.2.0 ""
check "the draft is deleted" called delete
check "and made anew" called create
check "a tag on another commit is refused" eval '! publish 0.3.0 none v0.2.0 other'
check "refusing the tag changes nothing" untouched
check "a tag on this commit is used" publish 0.3.0 none v0.2.0 here

# next-version.sh, in a repository that no setting of this computer reaches.
unset GIT_DIR GIT_WORK_TREE
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
export GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@example.invalid
export GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@example.invalid
git init --quiet "$work/repo"
cd "$work/repo"
tree=$(git mktree </dev/null)
head=
commit() {
  head=$(git commit-tree "$tree" ${head:+-p "$head"} -m "$1")
  git update-ref HEAD "$head"
}
gives() { [[ $("$next" "$1" "$work/notes.md" 2>&1) == "$2" ]]; }

commit "fix: one"
for level in auto patch minor major; do
  check "the first release is 0.1.0 with $level" gives "$level" v0.1.0
done
check "its notes are one line" eval '[[ $(cat "$work/notes.md") == "First release." ]]'
git update-ref refs/tags/v1.2.3 "$head"
git update-ref refs/tags/vendor-x "$head"
check "no commits since the tag is refused" eval '! "$next" auto "$work/notes.md" >/dev/null 2>&1'
commit "fix: two"
check "a fix is a patch" gives auto v1.2.4
check "patch" gives patch v1.2.4
check "minor" gives minor v1.3.0
check "major" gives major v2.0.0
commit "feat(menu): three"
git update-ref refs/tags/v1.3.0-rc1 "$head"
check "a feature is a minor" gives auto v1.3.0
check "the notes name it" grep -qx -- "- three" "$work/notes.md"

# notices.py, with licences cut down to the words it knows them by.
cat >"$work/notices.py" <<'END'
import importlib.util, pathlib, sys

script, work = sys.argv[1], pathlib.Path(sys.argv[2])
spec = importlib.util.spec_from_file_location("notices", script)
notices = importlib.util.module_from_spec(spec)
spec.loader.exec_module(notices)

GRANT = "Permission is hereby granted, free of charge, to deal in the"
MIT = f"{GRANT} Software without\nrestriction"
UNICODE = f"Unicode License V3. {GRANT} Data Files or Software without restriction"
APACHE = "Apache License, Version 2.0. Terms and Conditions for use, reproduction,\nand distribution"
BSD2 = "Redistribution and use in source and binary forms"
BSD3 = f"{BSD2}. Neither name may be used to endorse or promote products derived from this"
ZERO = "Permission to use this software for any purpose with or without fee is hereby granted."
POINTER = "Copyright Somebody. Under the Apache License, Version 2.0 or the MIT license."
BOTH = "MIT OR Apache-2.0"

count = 0


def shipped(expression, files):
    global count
    count += 1
    folder = work / f"crate-{count}"
    folder.mkdir()
    for name, text in files.items():
        (folder / name).write_text(text)
    crate = {"manifest_path": str(folder / "Cargo.toml"), "source": "registry+made-up"}
    return refused(lambda: sorted(
        name for name, _ in notices.pick("made-up", expression, notices.licence_files(crate), "")
    ))


def refused(call):
    try:
        return call()
    except SystemExit as error:
        return str(error)


def check(what, result, expected):
    fits = expected in result if isinstance(expected, str) else result == expected
    if not fits:
        print(f"FAILED: {what}: {result}")
        failed.append(what)


failed = []
choice = {"LICENSE-MIT": MIT, "LICENSE-APACHE": APACHE}
check("of a choice only MIT ships", shipped(BOTH, choice), ["LICENSE-MIT"])
check("of AND both ship", shipped("MIT AND Apache-2.0", choice), ["LICENSE-APACHE", "LICENSE-MIT"])
check("a licence beside the declared one ships", shipped("MIT", {"LICENSE": MIT, "LICENSE-UNICODE": UNICODE}),
      ["LICENSE", "LICENSE-UNICODE"])
check("the Unicode licence isn't taken for MIT", shipped("MIT", {"LICENSE": UNICODE}), "no licence text")
check("a longer BSD licence isn't an extra one", shipped("BSD-3-Clause OR Apache-2.0", {
    "LICENSE": BSD3, "LICENSE-APACHE": APACHE}), ["LICENSE-APACHE"])
check("a missing Apache text is added", shipped("Apache-2.0", {"NOTICE": POINTER}), ["Apache-2.0.txt", "NOTICE"])
check("a missing MIT text is refused", shipped("MIT", {}), "no licence text")
check("a notice ships", shipped(BOTH, {**choice, "NOTICE": "Made by somebody"}), ["LICENSE-MIT", "NOTICE"])
check("a file that points to the licences ships", shipped(BOTH, {**choice, "COPYING": POINTER}),
      ["COPYING", "LICENSE-MIT"])
check("a licence that isn't allowed does no harm in a choice", shipped("0BSD OR MIT", {
    "LICENSE-0BSD": ZERO, "LICENSE-MIT": MIT}), ["LICENSE-MIT"])
check("beside the declared one it is refused", shipped("MIT", {"LICENSE": MIT, "LICENSE-0BSD": ZERO}),
      "isn't allowed in LICENSE-0BSD: 0BSD")
check("a declared licence that isn't allowed is refused", shipped("GPL-3.0-only", {"LICENSE": MIT}),
      "isn't allowed: GPL-3.0-only")
check("an unknown licence is refused", shipped("MIT", {"LICENSE": MIT, "COPYING": "GNU General Public License"}),
      "unknown licence in COPYING")
check("a long unknown one that names MIT too", shipped("MIT", {"LICENSE": MIT, "COPYING": "Not MIT. " * 99}),
      "unknown licence in COPYING")

library = work / "lib/rustlib/here/lib"
library.mkdir(parents=True)
for name in ("libstd-1.rlib", "libmemchr-1.rlib"):
    (library / name).touch()
check("the crates in a standard library", notices.std_crates(work, ["here"]), ["memchr"])
check("a target that isn't installed is refused", refused(lambda: notices.std_crates(work, ["here", "there"])),
      "rustup target add there")
sys.exit(bool(failed))
END
check "notices.py picks the right texts" python3 -IB "$work/notices.py" "$here/notices.py" "$work"
echo "$name contains software and fonts by others. Their notices and licences follow." >"$work/ready.txt"
check "it takes in notices made before" env NOTICES="$work/ready.txt" python3 -I "$here/notices.py" "$work/copy.txt" >"$work/log"
check "as they are" cmp -s "$work/ready.txt" "$work/copy.txt"
check "but not those of something else" eval \
  '! NOTICES="$work/notes.md" python3 -I "$here/notices.py" "$work/copy.txt" 2>/dev/null'

[[ $failed -eq 0 ]] && echo "release: all good"
exit "$failed"
