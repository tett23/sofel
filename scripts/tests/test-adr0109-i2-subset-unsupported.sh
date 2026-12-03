#!/bin/sh
# ADR 0109 I2: the places where sofel-subset creates `Unsupported` and
# the rows of crates/sofel-subset/unsupported.tsv correspond one to one,
# and every row is 後回し (scripts/check-subset-unsupported.sh).

set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
script=$root/scripts/check-subset-unsupported.sh
tmp=$(mktemp -d "${TMPDIR:-/tmp}/sofel.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

fail() {
  echo "ADR 0109 I2: $*" >&2
  exit 1
}

# A copy of the crate's sources and list to change.
copy() {
  rm -rf "$tmp/crate"
  mkdir -p "$tmp/crate"
  cp -R "$root/crates/sofel-subset/src" "$tmp/crate/src"
  cp "$root/crates/sofel-subset/unsupported.tsv" "$tmp/crate/unsupported.tsv"
}

sh "$script" >/dev/null || fail "the repository's list does not match its sources"

# One more place that the list does not name.
copy
cat >>"$tmp/crate/src/lib.rs" <<'RS'
fn extra(tag: Tag) -> SubsetError {
    SubsetError::Unsupported { tag, reason: "not listed" }
}
RS
if sh "$script" "$tmp/crate" >/dev/null 2>&1; then
  fail "a place without a row was accepted"
fi

# A reason that rustfmt moved below `.unsupported(`.
copy
cat >>"$tmp/crate/src/lib.rs" <<'RS'
fn extra(s: &mut Sub<'_, '_>) {
    s.unsupported(
        "not listed either",
    );
}
RS
if sh "$script" "$tmp/crate" >/dev/null 2>&1; then
  fail "a place with its reason on the next line was accepted"
fi

# A row without its place.
copy
printf 'src/lib.rs\tno such reason\t後回し\tnone\n' >>"$tmp/crate/unsupported.tsv"
if sh "$script" "$tmp/crate" >/dev/null 2>&1; then
  fail "a row without a place was accepted"
fi

# A row whose category is not 後回し.
copy
awk 'BEGIN { FS = OFS = "\t" } NR == 2 { $3 = "調べる" } { print }' \
  "$root/crates/sofel-subset/unsupported.tsv" >"$tmp/crate/unsupported.tsv"
if sh "$script" "$tmp/crate" >/dev/null 2>&1; then
  fail "a row of category 調べる was accepted"
fi

echo "ADR 0109 I2: unsupported.tsv matches the sources"
