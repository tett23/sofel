#!/bin/sh
# ADR 0262 I1: every license document under crates/ is in the notices.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT HUP INT TERM
license=crates/sofel-brotli/src/dictionary/LICENSE
check() {
  expected=$1
  name=$2
  status=0
  sh "$root/scripts/check-notices.sh" "$tmp" >"$tmp/output" 2>&1 || status=$?
  if [ "$status" -ne "$expected" ]; then
    cat "$tmp/output"
    echo "FAIL: $name" >&2
    exit 1
  fi
}

mkdir -p "$tmp/crates/a/src"
printf '# Notices\n' >"$tmp/THIRD_PARTY_NOTICES.md"
check 0 'ADR 0262 I1: no license document'

mkdir -p "$tmp/$(dirname "$license")"
cp "$root/$license" "$tmp/$license"
check 1 'ADR 0262 I1: no section of the dictionary'
grep -qF "$license" "$tmp/output"

{ printf '# Notices\n\n```\n'; cat "$root/$license"; printf '```\n'; } >"$tmp/THIRD_PARTY_NOTICES.md"
check 0 'ADR 0262 I1: the section of the dictionary'

{ printf '# Notices\n\n```\n'; fold -s -w 60 "$root/$license"; printf '```\n'; } >"$tmp/THIRD_PARTY_NOTICES.md"
check 0 'ADR 0262 I1: other line breaks'

{ printf '# Notices\n\n```\n'; sed 's/must retain/must keep/' "$root/$license"; printf '```\n'; } >"$tmp/THIRD_PARTY_NOTICES.md"
check 1 'ADR 0262 I1: one other word'
grep -qF "$license" "$tmp/output"

{ printf '# Notices\n\n```\n'; cat "$root/$license"; printf '```\n'; } >"$tmp/THIRD_PARTY_NOTICES.md"
printf 'Copying terms of b\n' >"$tmp/crates/a/COPYING"
check 1 'ADR 0262 I1: a new crate with COPYING'
grep -qF crates/a/COPYING "$tmp/output"

: >"$tmp/crates/a/COPYING"
check 1 'ADR 0262 I1: an empty document'

echo 'ok: notices'
