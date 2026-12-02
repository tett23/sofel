#!/bin/sh
# ADR 0107 I1: the normal dependencies of sofel-font, transitive ones
# included, contain no container decoder. scripts/deps.txt only checks
# direct dependencies, so this test reads `cargo tree`.

set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
decoders='^sofel-(inflate|lzw|bzip2|woff|brotli) '

tree() {
  (cd "$root" && cargo tree -p "$1" -e normal --prefix none)
}

# The check must see a decoder where one is: sofel-container has them all.
container=$(tree sofel-container)
for crate in inflate lzw bzip2 woff brotli; do
  if ! printf '%s\n' "$container" | grep -Eq "^sofel-$crate "; then
    echo "ADR 0107 I1: sofel-$crate missing from the sofel-container tree" >&2
    exit 1
  fi
done

found=$(tree sofel-font | grep -E "$decoders" || true)
if [ -n "$found" ]; then
  echo "ADR 0107 I1: sofel-font depends on container decoders:" >&2
  printf '%s\n' "$found" | sort -u >&2
  exit 1
fi
echo "ADR 0107 I1: sofel-font depends on no container decoder"
