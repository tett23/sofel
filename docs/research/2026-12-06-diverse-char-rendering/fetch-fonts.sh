#!/bin/sh
# Fetch and SHA-256 verify all pinned test data and supplementary fonts for this research.
# Usage: sh fetch-fonts.sh [DEST]
set -eu
LC_ALL=C
export LC_ALL

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)
dest=${1:-$root/target/testdata/diverse-extra-fonts}
lock=$here/extra-fonts.lock

sh "$root/scripts/fetch-testdata.sh"
sh "$root/scripts/fetch-fonts.sh"
sh "$root/scripts/fetch-fonts.sh" "$root/gallery-fonts.lock" "$root/conformance/gallery-fonts.tsv"

sha() {
  if command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | cut -d ' ' -f 1
  else
    sha256sum "$1" | cut -d ' ' -f 1
  fi
}

verify() {
  [ -f "$1" ] && [ ! -L "$1" ] || return 1
  [ "$(wc -c < "$1" | tr -d ' ')" = "$3" ] && [ "$(sha "$1")" = "$2" ]
}

mkdir -p "$dest"
stage=$(mktemp -d "$dest/.stage.XXXXXX")
trap 'rm -rf "$stage"' EXIT HUP INT TERM

tab=$(printf '\t')
while IFS="$tab" read -r fname url member digest bytes _license || [ -n "${fname:-}" ]; do
  case "$fname" in ''|'#'*) continue;; esac
  out=$dest/$fname
  if verify "$out" "$digest" "$bytes"; then
    echo "$fname: verified"
    continue
  fi
  zip=$stage/archive.zip
  if [ ! -f "$stage/$(echo "$url" | cksum | awk '{print $1}').zip" ]; then
    curl --fail --location --silent --show-error --retry 3 --output "$zip" "$url"
    cp "$zip" "$stage/$(echo "$url" | cksum | awk '{print $1}').zip"
  else
    cp "$stage/$(echo "$url" | cksum | awk '{print $1}').zip" "$zip"
  fi
  ex=$stage/extract
  rm -rf "$ex" && mkdir -p "$ex"
  # unzip exits 11 when one of the two patterns matches nothing, even if
  # the other one extracted the member, so check for the file itself.
  unzip -q -j "$zip" "*/$member" "$member" -d "$ex" 2>/dev/null || [ -f "$ex/$member" ] || unzip -q -j "$zip" "$member" -d "$ex"
  verify "$ex/$fname" "$digest" "$bytes" || {
    echo "fetch-fonts.sh: SHA-256 or byte mismatch for $fname" >&2
    exit 1
  }
  mv "$ex/$fname" "$out"
  echo "$fname: fetched and verified"
done < "$lock"
