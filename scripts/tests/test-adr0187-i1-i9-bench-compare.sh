#!/bin/sh
# Tests for scripts/bench-compare.sh (ADR 0187 I1 to I9). SOFEL_COMPARE_RUN
# replaces the runs, and the revisions are commits of a temporary repository.

set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
script=$root/scripts/bench-compare.sh
tmp=$(mktemp -d "${TMPDIR:-/tmp}/sofel.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
today=$(date -u +%Y-%m-%d)

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

# A repository with two commits, tagged base and head.
repo=$tmp/repo
mkdir -p "$repo"
(
  cd "$repo"
  git init -q
  printf 'a\n' >f
  git add f
  git -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false commit -qm base
  git tag base
  printf 'b\n' >f
  git -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false commit -qam head
  git tag tip
)

# A fake uname answering Linux aarch64, so the records end in -ci-linux-arm64.md.
mkdir -p "$tmp/uname"
cat >"$tmp/uname/uname" <<'EOF'
#!/bin/sh
case "$1" in
  -m) echo aarch64 ;;
  *) echo Linux ;;
esac
EOF
chmod +x "$tmp/uname/uname"

# A fake run: writes its arguments one per line and an empty line to
# $stub/calls, prints $stub/out.<call> or $stub/out.<side>-<target>, and
# exits with $stub/code.<call> when that file exists.
stub=
new_stub() {
  stub=$tmp/$1
  mkdir -p "$stub/out"
  cat >"$stub/run" <<EOF
#!/bin/sh
dir=$stub
n=\$(cat "\$dir/count" 2>/dev/null || echo 0)
n=\$((n + 1))
echo "\$n" >"\$dir/count"
for a in "\$@"; do printf '%s\n' "\$a"; done >>"\$dir/calls"
printf '\n' >>"\$dir/calls"
if [ -f "\$dir/out.\$n" ]; then cat "\$dir/out.\$n"; else cat "\$dir/out.\$1-\$2"; fi
if [ -f "\$dir/code.\$n" ]; then exit "\$(cat "\$dir/code.\$n")"; fi
exit 0
EOF
  chmod +x "$stub/run"
}

# A bench table; each argument is "<item>|<font>|<sofel cell>".
bench_table() {
  printf '| 項目 | フォント | sofel (µs) | FreeType (µs) | sofel ÷ FreeType | HarfBuzz (µs) | sofel ÷ HarfBuzz |\n'
  printf '|---|---|---:|---:|---:|---:|---:|\n'
  for row in "$@"; do
    item=${row%%|*}
    rest=${row#*|}
    font=${rest%%|*}
    cell=${rest#*|}
    printf '| %s | %s | %s | 1.0 ±0.1 | 1.00 | — | — |\n' "$item" "$font" "$cell"
  done
}

# Diverse lines; each argument is "<name>|<N>|<med>".
diverse_lines() {
  printf 'corpus: 3 fonts\n'
  for row in "$@"; do
    name=${row%%|*}
    rest=${row#*|}
    n=${rest%%|*}
    med=${rest#*|}
    printf '%-26s N=%-7s med=%10s ms (min=   0.0001, max=   9.0000) |    1.000 us/ch |        1.0 ch/s | \n' "$name" "$n" "$med"
  done
}

# Run the script in the repository with the fake uname and run.
compare() {
  (cd "$repo" && SOFEL_COMPARE_RUN=$stub/run PATH="$tmp/uname:$PATH" sh "$script" --out "$stub/records" "$@")
}

# The calls as one line each, the arguments joined by spaces.
calls() {
  [ -f "$stub/calls" ] || return 0
  awk 'BEGIN { RS = ""; FS = "\n" } { line = $1; for (i = 2; i <= NF; i++) line = line " " $i; print line }' "$stub/calls"
}

# The body of a section (## <name>), or of its subsection (### <sub>).
section() {
  awk -v s="$2" -v sub_="${3:-}" '
    /^## / { in_s = ($0 == "## " s); in_sub = (sub_ == ""); next }
    in_s && /^### / { in_sub = ($0 == "### " sub_); next }
    in_s && in_sub { print }
  ' "$1"
}

record() {
  ls "$stub/records"/*.md
}

# Fails unless the script exits 2 without any run.
expect_usage() {
  label=$1
  shift
  set +e
  compare "$@" >/dev/null 2>&1
  code=$?
  set -e
  [ "$code" = 2 ] || fail "$label: exited $code"
  [ ! -f "$stub/calls" ] || fail "$label: a run was started"
}

adr0187_i1_i2_bench_one_round() {
  new_stub i1
  bench_table 'cmap|Roboto|1.0 ±0.1' >"$stub/out.A-native"
  bench_table 'cmap|Roboto|1.0 ±0.1' >"$stub/out.B-native"
  bench_table 'cmap|Roboto|2.0 ±0.1' >"$stub/out.A-wasm"
  bench_table 'cmap|Roboto|2.0 ±0.1' >"$stub/out.B-wasm"
  printed=$(compare --subject stage2 --base base --head tip --rounds 1) || fail "adr0187_i1: a successful run failed"
  [ "$(ls "$stub/records" | wc -l | tr -d ' ')" = 1 ] || fail "adr0187_i1: not exactly one file: $(ls "$stub/records")"
  f=$stub/records/$today-stage2-compare-bench-ci-linux-arm64.md
  [ -f "$f" ] || fail "adr0187_i1: no $f (got $(ls "$stub/records"))"
  [ "$printed" = "$f" ] || [ "$printed" = "$stub/records/$(basename "$f")" ] || fail "adr0187_i1: printed $printed"
  got=$(calls | tr '\n' ',')
  [ "$got" = "A native,B native,B native,A native,A wasm,B wasm,B wasm,A wasm," ] || fail "adr0187_i2: calls are $got"
  echo 'ok adr0187_i1_i2_bench_one_round'
}

adr0187_i2_diverse_two_rounds() {
  new_stub i2
  diverse_lines 'sofel_hint_auto|1|1.0000' >"$stub/out.A-native"
  diverse_lines 'sofel_hint_auto|1|1.0000' >"$stub/out.B-native"
  compare --subject d --base base --head tip --harness diverse --rounds 2 >/dev/null || fail "adr0187_i2: diverse failed"
  got=$(calls | tr '\n' ',')
  [ "$got" = "A native,B native,B native,A native,B native,A native,A native,B native," ] || fail "adr0187_i2: diverse calls are $got"
  [ -f "$stub/records/$today-d-compare-diverse-ci-linux-arm64.md" ] || fail "adr0187_i1: diverse got $(ls "$stub/records")"
  echo 'ok adr0187_i2_diverse_two_rounds'
}

adr0187_i2_twenty_rounds() {
  new_stub i2b
  diverse_lines 'sofel_hint_auto|1|1.0000' >"$stub/out.A-native"
  diverse_lines 'sofel_hint_auto|1|1.0000' >"$stub/out.B-native"
  compare --subject d --base base --head tip --harness diverse --rounds 20 >/dev/null || fail "adr0187_i2: 20 rounds failed"
  [ "$(calls | wc -l | tr -d ' ')" = 80 ] || fail "adr0187_i2: 20 rounds gave $(calls | wc -l) runs"
  expected=$(awk 'BEGIN { for (r = 1; r <= 20; r++) printf "%s", (r % 2 ? "ABBA" : "BAAB") }')
  got=$(calls | cut -c1 | tr -d '\n')
  [ "$got" = "$expected" ] || fail "adr0187_i2: 20 rounds are $got"
  echo 'ok adr0187_i2_twenty_rounds'
}

adr0187_i7_bad_arguments() {
  new_stub i7
  bench_table 'cmap|Roboto|1.0 ±0.1' >"$stub/out.A-native"
  for r in 0 21 x ''; do
    expect_usage "adr0187_i7: rounds '$r'" --subject s --base base --head tip --rounds "$r"
  done
  for s in Stage2 stage2- ''; do
    expect_usage "adr0187_i7: subject '$s'" --subject "$s" --base base --head tip
  done
  expect_usage 'adr0187_i7: no subject' --base base --head tip
  expect_usage 'adr0187_i7: no base' --subject s --head tip
  expect_usage 'adr0187_i7: no head' --subject s --base base
  expect_usage 'adr0187_i7: unresolvable base' --subject s --base no-such-revision --head tip
  expect_usage 'adr0187_i7: unresolvable bench' --subject s --base base --head tip --bench no-such-revision
  expect_usage 'adr0187_i7: unresolvable bench-base' --subject s --base base --head tip --bench-base no-such-revision
  expect_usage 'adr0187_i7: harness foo' --subject s --base base --head tip --harness foo
  expect_usage 'adr0187_i7: diverse with a filter' --subject s --base base --head tip --harness diverse --filter x
  expect_usage 'adr0187_i7: an unknown argument' --subject s --base base --head tip --what
  mkdir -p "$stub/records"
  : >"$stub/records/$today-s-compare-bench-ci-linux-arm64.md"
  expect_usage 'adr0187_i7: the record exists' --subject s --base base --head tip
  echo 'ok adr0187_i7_bad_arguments'
}

# The verdict of key cmap/Roboto in the native table, for A at calls 1 and
# 4 and B at calls 2 and 3.
verdict() {
  new_stub "i3-$1-$2-$3-$4"
  bench_table "cmap|Roboto|$1 ±0.1" >"$stub/out.1"
  bench_table "cmap|Roboto|$3 ±0.1" >"$stub/out.2"
  bench_table "cmap|Roboto|$4 ±0.1" >"$stub/out.3"
  bench_table "cmap|Roboto|$2 ±0.1" >"$stub/out.4"
  bench_table 'cmap|Roboto|1.0 ±0.1' >"$stub/out.A-wasm"
  bench_table 'cmap|Roboto|1.0 ±0.1' >"$stub/out.B-wasm"
  compare --subject v --base base --head tip --rounds 1 >/dev/null || fail "adr0187_i3: run failed"
  section "$(record)" 判定 native | awk -F ' *\\| *' '$2 == "cmap" && $3 == "Roboto" { print $8 }'
}

adr0187_i3_verdicts() {
  [ "$(verdict 10.0 11.0 8.0 9.0)" = 短い ] || fail "adr0187_i3: SB {8, 9} gave $(verdict 10.0 11.0 8.0 9.0)"
  [ "$(verdict 10.0 11.0 9.0 10.0)" = 揺れの中 ] || fail "adr0187_i3: SB {9, 10} gave $(verdict 10.0 11.0 9.0 10.0)"
  [ "$(verdict 10.0 11.0 11.0 12.0)" = 揺れの中 ] || fail "adr0187_i3: SB {11, 12} gave $(verdict 10.0 11.0 11.0 12.0)"
  [ "$(verdict 10.0 11.0 12.0 13.0)" = 長い ] || fail "adr0187_i3: SB {12, 13} gave $(verdict 10.0 11.0 12.0 13.0)"
  echo 'ok adr0187_i3_verdicts'
}

adr0187_i4_i5_missing_keys() {
  new_stub i4
  bench_table 'cmap|Roboto|1.0 ±0.1' 'gone|Roboto|1.0 ±0.1' 'twice|Roboto|1.0 ±0.1' 'none|Roboto|—' >"$stub/out.B-native"
  bench_table 'cmap|Roboto|1.0 ±0.1' 'gone|Roboto|1.0 ±0.1' 'twice|Roboto|1.0 ±0.1' >"$stub/out.A-native"
  bench_table 'cmap|Roboto|1.0 ±0.1' 'twice|Roboto|1.0 ±0.1' >"$stub/out.1"
  bench_table 'cmap|Roboto|1.0 ±0.1' 'gone|Roboto|1.0 ±0.1' 'twice|Roboto|1.0 ±0.1' 'twice|Roboto|1.0 ±0.1' >"$stub/out.3"
  bench_table 'cmap|Roboto|2.0 ±0.1' 'gone|Roboto|2.0 ±0.1' >"$stub/out.A-wasm"
  bench_table 'cmap|Roboto|2.0 ±0.1' 'gone|Roboto|2.0 ±0.1' >"$stub/out.B-wasm"
  compare --subject m --base base --head tip --rounds 1 >/dev/null || fail "adr0187_i4: run failed"
  f=$(record)
  judged=$(section "$f" 判定 native | awk -F ' *\\| *' '$3 == "Roboto" { print $2 }' | tr '\n' ',')
  [ "$judged" = "cmap," ] || fail "adr0187_i4: native judged $judged"
  missing=$(section "$f" 欠けた項目 native)
  printf '%s\n' "$missing" | grep -q 'gone' || fail "adr0187_i4: gone is not missing: $missing"
  printf '%s\n' "$missing" | grep -q 'twice' || fail "adr0187_i4: twice is not missing: $missing"
  ! printf '%s\n' "$missing" | grep -q 'cmap' || fail "adr0187_i4: cmap is missing: $missing"
  ! printf '%s\n' "$missing" | grep -q 'none' || fail "adr0187_i4: a — row was taken: $missing"
  judged=$(section "$f" 判定 wasm | awk -F ' *\\| *' '$3 == "Roboto" { print $2 }' | tr '\n' ',')
  [ "$judged" = "cmap,gone," ] || fail "adr0187_i4: wasm judged $judged"
  [ "$(section "$f" 欠けた項目 wasm | grep -v '^$')" = なし ] || fail "adr0187_i5: wasm missing is $(section "$f" 欠けた項目 wasm)"
  echo 'ok adr0187_i4_i5_missing_keys'
}

adr0187_i5_sections_and_environment() {
  new_stub i5
  bench_table 'cmap|Roboto|1.0 ±0.1' >"$stub/out.A-native"
  bench_table 'cmap|Roboto|1.0 ±0.1' >"$stub/out.B-native"
  bench_table 'cmap|Roboto|1.0 ±0.1' >"$stub/out.A-wasm"
  bench_table 'cmap|Roboto|1.0 ±0.1' >"$stub/out.B-wasm"
  mkdir -p "$tmp/bin"
  for t in sh date sed awk cat mkdir mv rm mktemp grep head tr cut ls sort wc git env dirname basename; do
    p=$(command -v "$t") && ln -sf "$p" "$tmp/bin/$t"
  done
  cp "$tmp/uname/uname" "$tmp/bin/uname"
  (cd "$repo" && SOFEL_COMPARE_RUN=$stub/run PATH="$tmp/bin" sh "$script" --out "$stub/records" \
    --subject bare --base base --head tip --rounds 1) >/dev/null || fail "adr0187_i5: a run with a bare PATH failed"
  f=$(record)
  order=$(grep '^## ' "$f" | sed 's/^## //' | tr '\n' ',')
  [ "$order" = "環境,判定,回ごとの値,欠けた項目," ] || fail "adr0187_i5: sections are $order"
  for row in 'ランナーのイメージと版' 'OS の名前と版' 'CPU の名前' '論理 CPU の数' 'メモリ' \
    '計測の直前の負荷平均' 'Rust の版' 'C と C++ のコンパイラの版' 'wasmtime の版' 'wasi-sdk の版' \
    'FreeType と HarfBuzz の版' 'sofel のコミット' '実行の URL' 'A のコミット' 'B のコミット' \
    '--bench のコミット' '--bench-base のコミット' '枠組み' '巡の数' 'CPU の固定'; do
    section "$f" 環境 | grep -qF "| $row | " || fail "adr0187_i5: no row $row"
  done
  grep -q '^| CPU の名前 | 未取得 |$' "$f" || fail "adr0187_i5: CPU without lscpu and sysctl: $(grep 'CPU の名前' "$f")"
  base=$(git -C "$repo" rev-parse base)
  head=$(git -C "$repo" rev-parse tip)
  grep -q "^| A のコミット | $base |\$" "$f" || fail "adr0187_i5: A is $(grep 'A のコミット' "$f")"
  grep -q "^| B のコミット | $head |\$" "$f" || fail "adr0187_i5: B is $(grep 'B のコミット' "$f")"
  grep -q "^| --bench のコミット | $head |\$" "$f" || fail "adr0187_i5: --bench is $(grep -- '--bench のコミット' "$f")"
  grep -q "^| --bench-base のコミット | $head |\$" "$f" || fail "adr0187_i5: --bench-base is $(grep -- '--bench-base のコミット' "$f")"
  [ "$(section "$f" 欠けた項目 native | grep -v '^$')" = なし ] || fail "adr0187_i5: native missing is not なし"
  values=$(section "$f" 回ごとの値 native | grep '^| 項目 ')
  [ "$values" = '| 項目 | フォント | A1 | B1 | B2 | A2 |' ] || fail "adr0187_i5: run headings are $values"
  section "$f" 回ごとの値 native | grep -qF '| cmap | Roboto | 1.0 ±0.1 | 1.0 ±0.1 | 1.0 ±0.1 | 1.0 ±0.1 |' ||
    fail "adr0187_i5: run values are $(section "$f" 回ごとの値 native)"
  echo 'ok adr0187_i5_sections_and_environment'
}

adr0187_i6_failing_run() {
  new_stub i6
  bench_table 'cmap|Roboto|1.0 ±0.1' >"$stub/out.A-native"
  bench_table 'cmap|Roboto|1.0 ±0.1' >"$stub/out.B-native"
  echo 3 >"$stub/code.3"
  set +e
  compare --subject f --base base --head tip --rounds 1 >/dev/null 2>&1
  code=$?
  set -e
  [ "$code" = 3 ] || fail "adr0187_i6: exited $code"
  [ -z "$(ls "$stub/records" 2>/dev/null)" ] || fail "adr0187_i6: a record was written"
  [ "$(calls | wc -l | tr -d ' ')" = 3 ] || fail "adr0187_i6: runs after the failure: $(calls | wc -l)"
  echo 'ok adr0187_i6_failing_run'
}

adr0187_i8_filter() {
  new_stub i8
  bench_table 'raster 24px|Roboto|1.0 ±0.1' >"$stub/out.A-native"
  bench_table 'raster 24px|Roboto|1.0 ±0.1' >"$stub/out.B-native"
  bench_table 'raster 24px|Roboto|1.0 ±0.1' >"$stub/out.A-wasm"
  bench_table 'raster 24px|Roboto|1.0 ±0.1' >"$stub/out.B-wasm"
  compare --subject g --base base --head tip --rounds 1 --filter 'raster 24px' >/dev/null || fail "adr0187_i8: run failed"
  bad=$(awk 'BEGIN { RS = ""; FS = "\n" } !(NF == 4 && $3 == "--filter" && $4 == "raster 24px") { print }' "$stub/calls")
  [ -z "$bad" ] || fail "adr0187_i8: calls without the filter: $bad"
  [ "$(calls | wc -l | tr -d ' ')" = 8 ] || fail "adr0187_i8: $(calls | wc -l) runs"
  rm -rf "$stub/records" "$stub/calls"
  compare --subject g --base base --head tip --rounds 1 >/dev/null || fail "adr0187_i8: run without a filter failed"
  bad=$(awk 'BEGIN { RS = ""; FS = "\n" } NF != 2 { print }' "$stub/calls")
  [ -z "$bad" ] || fail "adr0187_i8: calls with extra arguments: $bad"
  echo 'ok adr0187_i8_filter'
}

# The row of key cmap/Roboto (bench) in the native table, as
# "<A median>,<B median>,<B ÷ A − 1>,<A width>".
adr0187_i9_medians() {
  new_stub i9a
  # Round 1 A, B, B, A and round 2 B, A, A, B: A at calls 1, 4, 6, 7.
  bench_table 'cmap|Roboto|3.0 ±0.1' >"$stub/out.1"
  bench_table 'cmap|Roboto|1.0 ±0.1' >"$stub/out.4"
  bench_table 'cmap|Roboto|4.0 ±0.1' >"$stub/out.6"
  bench_table 'cmap|Roboto|2.0 ±0.1' >"$stub/out.7"
  bench_table 'cmap|Roboto|2.0 ±0.1' >"$stub/out.B-native"
  bench_table 'cmap|Roboto|1.0 ±0.1' >"$stub/out.A-wasm"
  bench_table 'cmap|Roboto|1.0 ±0.1' >"$stub/out.B-wasm"
  compare --subject h --base base --head tip --rounds 2 >/dev/null || fail "adr0187_i9: run failed"
  row=$(section "$(record)" 判定 native | awk -F ' *\\| *' '$2 == "cmap" { print $4 "," $5 "," $6 "," $7 }')
  [ "$row" = "2.50,2.00,-20.0%,120.0%" ] || fail "adr0187_i9: SA {1, 2, 3, 4} gave $row"

  new_stub i9b
  bench_table 'cmap|Roboto|10.1 ±0.1' >"$stub/out.1"
  bench_table 'cmap|Roboto|9.0 ±0.1' >"$stub/out.2"
  bench_table 'cmap|Roboto|9.2 ±0.1' >"$stub/out.3"
  bench_table 'cmap|Roboto|10.2 ±0.1' >"$stub/out.4"
  bench_table 'cmap|Roboto|1.0 ±0.1' >"$stub/out.A-wasm"
  bench_table 'cmap|Roboto|1.0 ±0.1' >"$stub/out.B-wasm"
  compare --subject h --base base --head tip --rounds 1 >/dev/null || fail "adr0187_i9: run failed"
  row=$(section "$(record)" 判定 native | awk -F ' *\\| *' '$2 == "cmap" { print $4 "," $5 "," $6 "," $7 }')
  [ "$row" = "10.15,9.10,-10.3%,1.0%" ] || fail "adr0187_i9: SA {10.1, 10.2}, SB {9.0, 9.2} gave $row"

  new_stub i9c
  diverse_lines 'sofel_hint_auto|100|1.2345' >"$stub/out.1"
  diverse_lines 'sofel_hint_auto|100|1.2346' >"$stub/out.4"
  diverse_lines 'sofel_hint_auto|100|1.0000' >"$stub/out.B-native"
  compare --subject h --base base --head tip --harness diverse --rounds 1 >/dev/null || fail "adr0187_i9: diverse run failed"
  row=$(section "$(record)" 判定 native | awk -F ' *\\| *' '$2 == "sofel_hint_auto" { print $3 "," $4 "," $5 "," $6 "," $7 "," $8 }')
  [ "$row" = "100,1.23455,1.00000,-19.0%,0.0%,短い" ] || fail "adr0187_i9: diverse gave $row"
  section "$(record)" 回ごとの値 native | grep -qF '| sofel_hint_auto | 100 | 1.2345 | 1.0000 | 1.0000 | 1.2346 |' ||
    fail "adr0187_i9: diverse run values are $(section "$(record)" 回ごとの値 native)"
  echo 'ok adr0187_i9_medians'
}

adr0187_i1_i2_bench_one_round
adr0187_i2_diverse_two_rounds
adr0187_i2_twenty_rounds
adr0187_i7_bad_arguments
adr0187_i3_verdicts
adr0187_i4_i5_missing_keys
adr0187_i5_sections_and_environment
adr0187_i6_failing_run
adr0187_i8_filter
adr0187_i9_medians
