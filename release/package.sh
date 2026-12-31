#!/bin/bash
# Turns what was built into the files of a release: signs the app, makes the dmg, adds the Windows
# files and the signed list of them all.
#
#   release/package.sh <version> <folder with the app and the Windows files> <new folder for the release>
#
# The app is there as <name>.app.tar, or as <name>.app.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
source "$here/app.conf"
version=$1 built=$2 out=$3
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "not a version: $version" >&2; exit 2; }
# Kept apart from the files of the release, and never deleted: nothing in it is secret.
work=$out.work
for folder in "$out" "$work"; do
  [[ ! -e $folder ]] || { echo "$folder is already there" >&2; exit 1; }
done
mkdir -p "$out" "$work/dmg"

# The app alone, and a way to drag it into Applications.
unpack() {
  if [[ -f $built/$name.app.tar ]]; then
    tar -xf "$built/$name.app.tar" -C "$work/dmg" "$name.app"
  else
    ditto "$built/$name.app" "$work/dmg/$name.app"
  fi
  ln -s /Applications "$work/dmg/Applications"
}

# workaround: hdiutil on GitHub's Macs fails now and then with "Resource busy"
# (https://github.com/actions/runner-images/issues/7522), remove when that is fixed.
make_dmg() {
  local try answer
  for try in 1 2 3 4 5; do
    if answer=$(hdiutil create -ov -volname "$name" -srcfolder "$work/dmg" -format UDZO -fs HFS+ \
      "$out/$name.dmg" 2>&1); then
      echo "$answer"
      return
    fi
    echo "$answer" >&2
    [[ $answer == *"Resource busy"* && $try != 5 ]] || return 1
    sleep 5
  done
}

unpack
"$here/sign.sh" "$work/dmg/$name.app" "$version" "$work"
make_dmg
for file in $windows; do cp "$built/$file" "$out/$file"; done
# Also beside the other files, for whoever downloads only a program for Windows.
cp "$work/dmg/$name.app/Contents/Resources/THIRD-PARTY-NOTICES.txt" "$out/"
"$here/update-list.sh" "$version" "$out"
