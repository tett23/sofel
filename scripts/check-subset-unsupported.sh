#!/bin/sh
# Check that every place sofel-subset creates `Unsupported` has one row
# in crates/sofel-subset/unsupported.tsv, and that every row is 後回し
# (ADR 0109 I2) and has no basis beginning with `ADR 0022 deferred`
# (ADR 0115 I3: ADR 0061 does not leave instancing to ADR 0022).
#
# Usage: check-subset-unsupported.sh [CRATE]   (default: crates/sofel-subset)
#
# A place is a line of CRATE/src matched by the pattern of ADR 0109
# (`SubsetError::Unsupported {`, `::Unsupported { tag` or
# `.unsupported(`, the last without its opening quote so that a reason
# that rustfmt moves to the next line is still found). src/error.rs,
# which defines and prints the error, is left out. A row matches a place
# when the row's file is the place's file and its marker occurs in the
# place's window: the line before the place to the third line after it.
# Each place must match exactly one row and each row exactly one place.

set -eu

crate=${1:-$(cd "$(dirname "$0")/.." && pwd)/crates/sofel-subset}
tsv=$crate/unsupported.tsv
tmp=$(mktemp -d "${TMPDIR:-/tmp}/sofel.XXXXXX")
trap 'rm -rf "$tmp"' EXIT HUP INT TERM

if [ ! -f "$tsv" ]; then
  echo "check-subset-unsupported: no $tsv" >&2
  exit 1
fi

# The places, as `file:line` relative to the crate.
(cd "$crate" && grep -rnE --include='*.rs' \
  'SubsetError::Unsupported \{|::Unsupported \{ tag|\.unsupported\(' src) |
  grep -v '^src/error\.rs:' | cut -d: -f1,2 | sort >"$tmp/places"

# The rows without the header, and their count.
tail -n +2 "$tsv" >"$tmp/rows"
status=0
tab=$(printf '\t')

while IFS="$tab" read -r file marker category basis; do
  if [ "$category" != "後回し" ]; then
    echo "check-subset-unsupported: $file: $marker: category is '$category', not 後回し" >&2
    status=1
  fi
  case $basis in
    "ADR 0022 deferred"*)
      echo "check-subset-unsupported: $file: $marker: the basis begins with 'ADR 0022 deferred'" >&2
      status=1
      ;;
  esac
  if [ -z "$marker" ] || [ -z "$basis" ]; then
    echo "check-subset-unsupported: $file: a row without a marker or a basis" >&2
    status=1
  fi
done <"$tmp/rows"

# For each place, the rows whose marker occurs in its window.
: >"$tmp/matched"
while IFS=: read -r file line; do
  start=$((line > 1 ? line - 1 : 1))
  end=$((line + 3))
  sed -n "${start},${end}p" "$crate/$file" >"$tmp/window"
  count=0
  n=0
  while IFS="$tab" read -r rfile marker category basis; do
    n=$((n + 1))
    if [ "$rfile" = "$file" ] && grep -F -- "$marker" "$tmp/window" >/dev/null; then
      count=$((count + 1))
      echo "$n" >>"$tmp/matched"
    fi
  done <"$tmp/rows"
  if [ "$count" -ne 1 ]; then
    echo "check-subset-unsupported: $file:$line matches $count rows of unsupported.tsv, not 1" >&2
    status=1
  fi
done <"$tmp/places"

# Each row matched exactly once.
n=0
while IFS="$tab" read -r file marker category basis; do
  n=$((n + 1))
  times=$(grep -cx -- "$n" "$tmp/matched" || true)
  if [ "$times" -ne 1 ]; then
    echo "check-subset-unsupported: row $n ($file: $marker) matches $times places, not 1" >&2
    status=1
  fi
done <"$tmp/rows"

exit "$status"
