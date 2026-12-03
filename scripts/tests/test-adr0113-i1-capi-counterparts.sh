#!/bin/sh
# ADR 0113 I1: every function comment in sofel.h that has a "Rust:" line
# also has a "HarfBuzz:" line and a "FreeType:" line (ADR 0110).
#
# Usage: test-adr0113-i1-capi-counterparts.sh [HEADER]
#   (default: crates/sofel-capi/include/sofel.h)

set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
header=${1:-$root/crates/sofel-capi/include/sofel.h}

# Print "<line>: <declaration>" for each comment block with a "Rust:" line
# but without a "HarfBuzz:" or "FreeType:" line; <line> is where the
# comment starts and <declaration> is the line after the comment.
missing() {
  awk '
    function report() {
      if (rust && !(harfbuzz && freetype)) {
        printf "%d: %s (missing:%s%s)\n", start, $0, \
          harfbuzz ? "" : " HarfBuzz", freetype ? "" : " FreeType"
      }
      pending = 0
    }
    pending && NF > 0 { report() }
    /^\/\*/ { inside = 1; start = FNR; rust = 0; harfbuzz = 0; freetype = 0 }
    inside && /^ \* Rust:/ { rust = 1 }
    inside && /^ \* HarfBuzz:/ { harfbuzz = 1 }
    inside && /^ \* FreeType:/ { freetype = 1 }
    inside && /\*\/[[:space:]]*$/ { inside = 0; pending = 1; next }
    END { if (pending) { $0 = "(end of file)"; report() } }
  ' "$1"
}

found=$(missing "$header")
if [ -n "$found" ]; then
  count=$(printf '%s\n' "$found" | wc -l | tr -d ' ')
  echo "ADR 0113 I1: $count function comments in $header have a Rust: line but lack a HarfBuzz: or FreeType: line:" >&2
  printf '%s\n' "$found" >&2
  exit 1
fi

# The check itself rejects a header with one HarfBuzz: line removed.
if [ -z "${1:-}" ]; then
  tmp=$(mktemp -d "${TMPDIR:-/tmp}/sofel.XXXXXX")
  trap 'rm -rf "$tmp"' EXIT
  awk '!done && /^ \* HarfBuzz:/ { done = 1; next } { print }' "$header" >"$tmp/sofel.h"
  if sh "$0" "$tmp/sofel.h" 2>/dev/null; then
    echo "ADR 0113 I1: a sofel.h without one HarfBuzz: line was accepted" >&2
    exit 1
  fi
  echo "ADR 0113 I1: every function comment with a Rust: line names its HarfBuzz and FreeType counterparts"
fi
