#!/bin/bash
# Signs the app with the certificate in MAC_CERTIFICATE_P12 (base64), which has to be the one in
# release/certificate.pem. It is in a keychain of its own, which is gone when this script ends.
#
#   release/sign.sh <app> <version> <empty folder to work in>
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
# The one of macOS, so that it reads the same files here and on GitHub.
openssl=/usr/bin/openssl
source "$here/app.conf"
bundle=$1 version=$2 work=$3
certificate=$here/certificate.pem
: "${MAC_CERTIFICATE_P12:?}" "${MAC_CERTIFICATE_PASSWORD:?}"

fail() { echo "$*" >&2; exit 1; }

plist() { /usr/libexec/PlistBuddy -c "Print :$1" "$bundle/Contents/Info.plist"; }

# Before the key is touched: is this the app that is to be released, for both kinds of Mac?
check_app() {
  local program
  [[ $(plist CFBundleIdentifier) == "$bundle_id" ]] || fail "$bundle has another bundle ID than $bundle_id"
  [[ $(plist CFBundleShortVersionString) == "$version" ]] || fail "$bundle isn't version $version"
  for program in "Contents/MacOS/$(plist CFBundleExecutable)" $nested; do
    lipo "$bundle/$program" -verify_arch arm64 x86_64 || fail "$program isn't built for Apple and Intel"
  done
}

open_keychain() {
  local password line listed=()
  password=$("$openssl" rand -hex 16)
  keychain=$work/sign.keychain-db
  security create-keychain -p "$password" "$keychain"
  # Deleting it also takes it off the search list.
  trap 'security delete-keychain "$keychain"' EXIT
  security set-keychain-settings "$keychain"
  security unlock-keychain -p "$password" "$keychain"
  security import <(printf %s "$MAC_CERTIFICATE_P12" | base64 --decode) -f pkcs12 -k "$keychain" \
    -P "$MAC_CERTIFICATE_PASSWORD" -T /usr/bin/codesign
  security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$keychain" >/dev/null
  # codesign only finds keychains on the search list, so it goes after those already there.
  while IFS= read -r line; do
    line=${line#*\"}
    listed+=("${line%\"}")
  done <<<"$(security list-keychains -d user)"
  security list-keychains -d user -s "${listed[@]}" "$keychain"
}

# Sets `hash`, the certificate's SHA-1, by which codesign and code requirements name it.
find_identity() {
  hash=$("$openssl" x509 -in "$certificate" -outform der | shasum | cut -c1-40)
  grep -qiF "$hash" <<<"$(security find-identity -p codesigning "$keychain")" ||
    fail "MAC_CERTIFICATE_P12 doesn't hold the key of release/certificate.pem"
}

# codesign <path> [more options]
sign() {
  # shellcheck disable=SC2086  # sign_options is a list
  codesign --force --timestamp=none --sign "$hash" --keychain "$keychain" $sign_options "${@:2}" "$1"
}

check_app
[[ -f $certificate ]] || fail "release/certificate.pem is missing"
open_keychain
find_identity

# What the next version has to meet to replace this one, and to keep its permissions.
requirement="identifier \"$bundle_id\" and certificate leaf = H\"$hash\""
for program in $nested; do sign "$bundle/$program"; done
sign "$bundle" --requirements "=designated => $requirement"

codesign --verify --strict --deep -R="$requirement" "$bundle"
codesign --display --requirements - "$bundle"
echo "signed $bundle_id $version, $(lipo -archs "$bundle/Contents/MacOS/$(plist CFBundleExecutable)")"
