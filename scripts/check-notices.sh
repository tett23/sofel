#!/bin/sh
# Check that THIRD_PARTY_NOTICES.md holds the full text of every license
# document under crates/ (ADR 0262). Runs of whitespace compare as one space.
# Usage: scripts/check-notices.sh [ROOT]
set -eu

cd "${1:-$(dirname "$0")/..}"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT HUP INT TERM

squeeze() {
  tr -s '[:space:]' ' ' <"$1" | sed 's/^ //; s/ $//'
}

squeeze THIRD_PARTY_NOTICES.md >"$work/notices"
find crates -type d -name target -prune -o -type f \
  \( -name 'LICENSE*' -o -name 'COPYING*' -o -name 'NOTICE*' \) -print | sort >"$work/files"
status=0
while IFS= read -r file; do
  squeeze "$file" >"$work/text"
  if [ ! -s "$work/text" ]; then
    echo "check-notices.sh: $file is empty" >&2
    status=1
  elif ! grep -qF -f "$work/text" "$work/notices"; then
    echo "check-notices.sh: THIRD_PARTY_NOTICES.md lacks the text of $file" >&2
    status=1
  fi
done <"$work/files"
exit "$status"
