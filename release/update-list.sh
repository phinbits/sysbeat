#!/bin/bash
# Writes update.txt about the files of a release, and its signature, into the folder with the files.
#
#   release/update-list.sh <version> <folder>
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
# The one of macOS, so that it reads the same files here and on GitHub.
openssl=/usr/bin/openssl
source "$here/app.conf"
version=$1 folder=$2
: "${MAC_CERTIFICATE_P12:?}" "${MAC_CERTIFICATE_PASSWORD:?}"

private_key() {
  "$openssl" pkcs12 -in <(printf %s "$MAC_CERTIFICATE_P12" | base64 --decode) -nocerts -nodes \
    -passin env:MAC_CERTIFICATE_PASSWORD
}

list() {
  local file size sum
  printf 'phinbits-update 1\napp %s\nversion %s\n' "$app" "$version"
  for file in "$name.dmg" $windows; do
    size=$(wc -c <"$folder/$file" | tr -d ' ')
    sum=$(shasum -a 256 "$folder/$file" | cut -d' ' -f1)
    printf 'file %s %s %s\n' "$file" "$size" "$sum"
  done
}

list >"$folder/update.txt"
"$openssl" dgst -sha256 -sign <(private_key) -out "$folder/update.txt.sig" "$folder/update.txt"
# The check the app makes, with the public half that it carries.
"$openssl" dgst -sha256 -verify <("$openssl" x509 -in "$here/certificate.pem" -noout -pubkey) \
  -signature "$folder/update.txt.sig" "$folder/update.txt"
