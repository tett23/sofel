#!/bin/sh
# Tests for scripts/bench-verdict.sh (ADR 0233 I5 and I6).

set -u

root=$(cd "$(dirname "$0")/.." && pwd)
script=$root/scripts/bench-verdict.sh
real=$root/docs/benchmarks/2026-12-08-adr0165-compare-bench-ci-linux-arm64.md
tmp=$(mktemp -d "${TMPDIR:-/tmp}/sofel.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
failed=0

pass() { echo "ok - $1"; }
fail() {
  echo "FAIL - $1: $2" >&2
  failed=1
}

# verdict <record> <expect>: run the script, keeping its output in
# $tmp/out and its exit code in $code.
verdict() {
  sh "$script" "$1" "$2" >"$tmp/out" 2>"$tmp/err"
  code=$?
}

lines() { awk 'END { print NR }' "$tmp/out"; }

# A record in the form of scripts/bench-compare.sh, with the verdicts of
# its arguments, one row each.
record() {
  printf '# 記録\n\n## 環境\n\n| 項目 | 値 |\n| --- | --- |\n| 枠組み | bench |\n\n## 判定\n\n### bench\n\n'
  printf '| 項目 | フォント | A の中央値 | B の中央値 | B ÷ A − 1 | A の幅 | 判定 |\n'
  printf '| --- | --- | ---: | ---: | ---: | ---: | --- |\n'
  i=0
  for v in "$@"; do
    i=$((i + 1))
    printf '| item%d | font%d.ttf | 100.0 | 1%02d.0 | %d.0%% | 0.5%% | %s |\n' "$i" "$i" "$i" "$i" "$v"
  done
  printf '\n## 値\n\n| 項目 | フォント | A1 | B1 |\n| --- | --- | ---: | ---: |\n| item1 | font1.ttf | 100.0 | 101.0 |\n'
}

name='ADR 0233 I5: a record with no verdict row gives the one line 判定の行が無い'
printf '# 記録\n\n| 項目 | 値 |\n| --- | --- |\n| 枠組み | bench |\n' >"$tmp/none.md"
verdict "$tmp/none.md" not-longer
if [ "$code" = 0 ] && [ "$(cat "$tmp/out")" = '判定の行が無い' ]; then pass "$name"; else fail "$name" "code $code, output: $(cat "$tmp/out")"; fi

name='ADR 0233 I5: one 短い row with shorter gives no output'
record 短い >"$tmp/short.md"
verdict "$tmp/short.md" shorter
if [ "$code" = 0 ] && [ ! -s "$tmp/out" ]; then pass "$name"; else fail "$name" "code $code, output: $(cat "$tmp/out")"; fi

record 短い 揺れの中 長い >"$tmp/three.md"

name='ADR 0233 I5, I6: 短い, 揺れの中 and 長い with shorter give two lines with the columns, verdict and change'
verdict "$tmp/three.md" shorter
expected=$(printf 'item2 | font2.ttf: 揺れの中 (2.0%%)\nitem3 | font3.ttf: 長い (3.0%%)')
if [ "$code" = 0 ] && [ "$(lines)" = 2 ] && [ "$(cat "$tmp/out")" = "$expected" ]; then pass "$name"; else fail "$name" "code $code, output: $(cat "$tmp/out")"; fi

name='ADR 0233 I5, I6: the same record with not-longer gives the 長い line'
verdict "$tmp/three.md" not-longer
if [ "$code" = 0 ] && [ "$(cat "$tmp/out")" = 'item3 | font3.ttf: 長い (3.0%)' ]; then pass "$name"; else fail "$name" "code $code, output: $(cat "$tmp/out")"; fi

name='ADR 0233 I5: the rows of two verdict tables (bench and diverse) are all counted'
{
  record 長い 揺れの中
  printf '\n### diverse\n\n| 名前 | N | A の中央値 | B の中央値 | B ÷ A − 1 | A の幅 | 判定 |\n'
  printf '| --- | --- | ---: | ---: | ---: | ---: | --- |\n'
  printf '| latin | 100 | 10.0 | 12.0 | 20.0%% | 1.0%% | 長い |\n'
  printf '| cjk | 100 | 10.0 | 9.0 | -10.0%% | 1.0%% | 短い |\n'
} >"$tmp/two.md"
verdict "$tmp/two.md" not-longer
expected=$(printf 'item1 | font1.ttf: 長い (1.0%%)\nlatin | 100: 長い (20.0%%)')
not_longer_ok=0
if [ "$code" = 0 ] && [ "$(cat "$tmp/out")" = "$expected" ]; then not_longer_ok=1; fi
verdict "$tmp/two.md" shorter
if [ "$not_longer_ok" = 1 ] && [ "$code" = 0 ] && [ "$(lines)" = 3 ]; then pass "$name"; else fail "$name" "code $code, output: $(cat "$tmp/out")"; fi

name='ADR 0233 I5: a missing record ends with a nonzero exit code'
verdict "$tmp/missing.md" not-longer
if [ "$code" != 0 ]; then pass "$name"; else fail "$name" "exit code 0"; fi

# The real record: count the verdicts in its tables independently of the
# script, by the last cell of each row.
count_real() {
  awk -v want="$1" -F'|' '
    /^\| / { v = $(NF - 1); gsub(/^ +| +$/, "", v); if (v == want) n++ }
    END { print n + 0 }
  ' "$real"
}
shorter_real=$(count_real 短い)
wobble_real=$(count_real 揺れの中)
longer_real=$(count_real 長い)

name='ADR 0233 I5, I6: the record docs/benchmarks/2026-12-08-adr0165-compare-bench-ci-linux-arm64.md with shorter'
verdict "$real" shorter
if [ "$code" = 0 ] && [ "$(lines)" = $((wobble_real + longer_real)) ] && ! grep -q ': 短い (' "$tmp/out" \
  && grep -q '^COLRv0 raster 24px | TwemojiMozilla.subset: 揺れの中 (0.0%)$' "$tmp/out"; then
  pass "$name"
else
  fail "$name" "code $code, $(lines) lines, expected $((wobble_real + longer_real))"
fi

name='ADR 0233 I5, I6: the record docs/benchmarks/2026-12-08-adr0165-compare-bench-ci-linux-arm64.md with not-longer'
verdict "$real" not-longer
if [ "$code" = 0 ] && [ "$(lines)" = "$longer_real" ] && [ "$longer_real" -gt 0 ] && [ "$shorter_real" -gt 0 ] \
  && [ "$(grep -c ': 長い ([0-9.-]*%)$' "$tmp/out")" = "$longer_real" ]; then
  pass "$name"
else
  fail "$name" "code $code, $(lines) lines, expected $longer_real"
fi

# The rows do not depend on the locale. The awk of macOS in a UTF-8
# locale read the table of the environment as a table of verdicts
# (https://github.com/tett23/sofel/actions/runs/49308377527).
name='ADR 0233 I5: the rows of the real record are the same in a UTF-8 locale'
LC_ALL=C sh "$script" "$real" shorter >"$tmp/c.out" 2>&1
for locale in en_US.UTF-8 C.UTF-8 ja_JP.UTF-8; do
  LC_ALL=$locale LANG=$locale sh "$script" "$real" shorter >"$tmp/utf8.out" 2>&1
  if ! cmp -s "$tmp/c.out" "$tmp/utf8.out"; then
    fail "$name" "LC_ALL=$locale gives $(awk 'END { print NR }' "$tmp/utf8.out") lines, LC_ALL=C $(awk 'END { print NR }' "$tmp/c.out")"
    locale=failed
    break
  fi
done
[ "$locale" = failed ] || pass "$name"

exit "$failed"
