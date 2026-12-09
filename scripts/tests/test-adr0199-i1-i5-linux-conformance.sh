#!/bin/sh
# ADR 0199 I1-I5: pull requests run conformance on Linux in four jobs
# (heavy-1, heavy-2, rest, extra); pushes to main add the macOS heavy and
# rest jobs. No font data or Rust build needed: Cargo and the test
# executables are replaced, and the workflow is read as text.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/sofel-adr0199.XXXXXX")
trap 'rm -rf "$tmp"' EXIT HUP INT TERM
fail() { echo "FAIL: $*" >&2; exit 1; }

# --- The runner: scripts/test-conformance.sh ------------------------------

mkdir -p "$tmp/bin" "$tmp/artifacts with spaces" "$tmp/list"
export TEST_STATE=$tmp
cat >"$tmp/bin/cargo" <<'EOF'
#!/bin/sh
set -eu
case " $* " in
  *' --no-run '*)
    for n in ${TEST_NAMES:-one autohint two cff_hint ft_charmap_lookup}; do
      jq -nc --arg name "$n" --arg exe "$TEST_STATE/artifacts with spaces/$n" \
        '{reason:"compiler-artifact",profile:{test:true},target:{name:$name},executable:$exe}'
    done
    ;;
  *' --doc '*) echo doc >>"$TEST_STATE/done" ;;
  *) exit 2 ;;
esac
EOF
# A libtest stand-in. Its tests are the lines of list/<name>.
cat >"$tmp/test" <<'EOF'
#!/bin/sh
set -eu
self=$(basename "$0")
list=$TEST_STATE/list/$self
run_one() {
  printf 'start %s\n' "$$" >>"$TEST_STATE/events"
  sleep 0.05
  printf 'end %s\n' "$$" >>"$TEST_STATE/events"
  printf '%s %s\n' "$self" "$1" >>"$TEST_STATE/done"
  [ "${TEST_FAIL:-}" != "$self $1" ] || exit 1
}
if [ "$*" = '--list --format terse' ]; then
  [ "${LIST_FAIL:-}" != "$self" ] || exit 1
  sed 's/$/: test/' "$list"
  printf '%s\n' '0 benchmarks'
elif [ "$*" = '--nocapture --test-threads=1' ]; then
  while IFS= read -r t; do run_one "$t"; done <"$list"
elif [ "$#" = 4 ] && [ "$2 $3 $4" = '--exact --nocapture --test-threads=1' ]; then
  if grep -Fqx -- "$1" "$list"; then run_one "$1"; fi
else
  exit 2
fi
EOF
chmod +x "$tmp/bin/cargo" "$tmp/test"
for n in one two autohint cff_hint ft_charmap_lookup; do cp "$tmp/test" "$tmp/artifacts with spaces/$n"; done
printf '%s\n' r1 r2 >"$tmp/list/one"
printf '%s\n' r3 >"$tmp/list/two"
printf '%s\n' a1 a2 'mod::a3' >"$tmp/list/autohint"
printf '%s\n' c1 c2 >"$tmp/list/cff_hint"
printf '%s\n' f1 >"$tmp/list/ft_charmap_lookup"
cat >"$tmp/shards.txt" <<'EOF'
# shard target test
heavy-1 autohint a1
heavy-1 cff_hint c2

heavy-2 autohint a2
EOF
export SOFEL_CONFORMANCE_HEAVY_SHARDS="$tmp/shards.txt"
export PATH="$tmp/bin:$PATH"
reset_state() { : >"$tmp/events"; : >"$tmp/done"; }
peak() {
  awk '
    $1 == "start" { active++; if (active > max) max = active }
    $1 == "end" { active-- }
    END { print max + 0 }
  ' "$tmp/events"
}
# Runs a shard and keeps the tests it ran (without doctests) and the log.
run_shard() {
  reset_state
  sh "$root/scripts/test-conformance.sh" 2 cargo "$1" >"$tmp/log.$1" 2>&1 ||
    { cat "$tmp/log.$1" >&2; fail "shard $1 failed"; }
  grep -vx doc "$tmp/done" | sort >"$tmp/tests.$1" || true
  grep -cx doc "$tmp/done" >"$tmp/doc.$1" || true
}

adr0199_i1_i2_heavy_tests_split_once() {
  for shard in all heavy heavy-1 heavy-2 rest; do run_shard "$shard"; done
  printf '%s\n' 'autohint a1' 'cff_hint c2' >"$tmp/expected"
  cmp "$tmp/expected" "$tmp/tests.heavy-1" || fail 'adr0199_i1: heavy-1 does not run the tests of the table'
  printf '%s\n' 'autohint a2' 'autohint mod::a3' 'cff_hint c1' 'ft_charmap_lookup f1' >"$tmp/expected"
  cmp "$tmp/expected" "$tmp/tests.heavy-2" || fail 'adr0199_i1: heavy-2 does not run the rest of the heavy tests'
  sort "$tmp/tests.heavy-1" "$tmp/tests.heavy-2" >"$tmp/union"
  cmp "$tmp/tests.heavy" "$tmp/union" || fail 'adr0199_i2: heavy-1 and heavy-2 differ from heavy'
  [ -z "$(comm -12 "$tmp/tests.heavy-1" "$tmp/tests.heavy-2")" ] || fail 'adr0199_i2: heavy-1 and heavy-2 overlap'
  sort "$tmp/tests.heavy-1" "$tmp/tests.heavy-2" "$tmp/tests.rest" >"$tmp/linux"
  cmp "$tmp/tests.all" "$tmp/linux" || fail 'adr0199_i1: the Linux shards do not run every test exactly once'
  for t in 'autohint mod::a3' 'cff_hint c1' 'ft_charmap_lookup f1'; do
    grep -Fq "$t" "$tmp/log.heavy-2" || fail "adr0199_i1: heavy-2 does not log the unlisted test $t"
  done
  # ADR 0033 I3 as supplemented: at most JOBS test processes at a time.
  reset_state
  sh "$root/scripts/test-conformance.sh" 1 cargo heavy-2 >/dev/null 2>&1 || fail 'adr0199_i1: serial heavy-2 failed'
  [ "$(peak)" = 1 ] || fail 'adr0199_i1: heavy-2 ran more processes than JOBS'
  echo 'ok adr0199_i1_i2_heavy_tests_split_once'
}

adr0199_i1_single_heavy_test_runs_once() {
  printf '%s\n' c1 >"$tmp/list/cff_hint"
  run_shard heavy-1
  run_shard heavy-2
  sort "$tmp/tests.heavy-1" "$tmp/tests.heavy-2" | grep -c '^cff_hint ' >"$tmp/count" || true
  [ "$(cat "$tmp/count")" = 1 ] || fail 'adr0199_i1: a heavy executable with one test did not run it once'
  printf '%s\n' c1 c2 >"$tmp/list/cff_hint"
  echo 'ok adr0199_i1_single_heavy_test_runs_once'
}

adr0199_i1_failures_stop_the_run() {
  reset_state
  if TEST_FAIL='autohint a1' sh "$root/scripts/test-conformance.sh" 2 cargo heavy-1 >/dev/null 2>&1; then
    fail 'adr0199_i1: a failed heavy-1 test was lost'
  fi
  reset_state
  if LIST_FAIL=cff_hint sh "$root/scripts/test-conformance.sh" 2 cargo heavy-2 >/dev/null 2>&1; then
    fail 'adr0199_i1: a failed test listing was lost'
  fi
  [ ! -s "$tmp/done" ] || fail 'adr0199_i1: tests ran after a failed listing'
  for table in 'heavy-3 autohint a1' 'heavy-1 one r1' 'heavy-1 autohint' \
    "$(printf 'heavy-1 autohint a1\nheavy-2 autohint a1')"; do
    printf '%s\n' "$table" >"$tmp/bad.txt"
    reset_state
    if SOFEL_CONFORMANCE_HEAVY_SHARDS="$tmp/bad.txt" sh "$root/scripts/test-conformance.sh" 2 cargo heavy-1 >/dev/null 2>&1; then
      fail "adr0199_i1, i2: accepted the table: $table"
    fi
    [ ! -s "$tmp/done" ] || fail 'adr0199_i1: tests ran with an invalid table'
  done
  echo 'ok adr0199_i1_failures_stop_the_run'
}

adr0199_i1_i2_committed_table_names_heavy_tests() {
  table=$root/scripts/conformance-heavy-shards.txt
  [ -f "$table" ] || fail 'adr0199_i1: scripts/conformance-heavy-shards.txt is missing'
  grep -v '^#' "$table" | grep -v '^[[:space:]]*$' >"$tmp/rows" || true
  [ -s "$tmp/rows" ] || fail 'adr0199_i1: the committed table is empty'
  while read -r shard target name extra; do
    case "$shard" in heavy-1|heavy-2) ;; *) fail "adr0199_i1: invalid shard $shard" ;; esac
    case "$target" in autohint|cff_hint|ft_charmap_lookup) ;; *) fail "adr0199_i1: $target is not heavy" ;; esac
    [ -z "$extra" ] || fail "adr0199_i1: extra field in the row for $name"
    grep -Eq "^[[:space:]]*fn $name\(" "$root/crates/sofel-conformance/tests/$target.rs" ||
      fail "adr0199_i1: $target has no test $name"
  done <"$tmp/rows"
  awk '{ print $2, $3 }' "$tmp/rows" | sort | uniq -d >"$tmp/dups"
  [ ! -s "$tmp/dups" ] || fail "adr0199_i2: duplicate rows: $(cat "$tmp/dups")"
  echo 'ok adr0199_i1_i2_committed_table_names_heavy_tests'
}

adr0199_i5_doctests_only_in_rest() {
  for shard in heavy heavy-1 heavy-2 rest all; do run_shard "$shard"; done
  for shard in heavy heavy-1 heavy-2; do
    [ "$(cat "$tmp/doc.$shard")" = 0 ] || fail "adr0199_i5: $shard ran doctests"
  done
  for shard in rest all; do
    [ "$(cat "$tmp/doc.$shard")" = 1 ] || fail "adr0199_i5: $shard did not run doctests once"
  done
  echo 'ok adr0199_i5_doctests_only_in_rest'
}

# --- The workflow: .github/workflows/ci.yml -------------------------------

workflow="$root/.github/workflows/ci.yml"
conformance=$(awk '/^  conformance:$/ { matched=1; next } matched && /^  [^ ]/ && !/^  #/ { exit } matched { print }' "$workflow")

# The matrix of an event (push or pull_request) as lines "os shard extra".
matrix_of() {
  printf '%s\n' "$conformance" | awk '
    /^      matrix: >-$/ { on = 1; next }
    on && /^        / { sub(/^ +/, ""); text = text " " $0; next }
    on { exit }
    END { print text }
  ' >"$tmp/matrix.expr"
  case "$1" in push) group=1 ;; *) group=2 ;; esac
  sed -n "s/.*fromJSON(github.event_name == 'push' && '\\([^']*\\)' || '\\([^']*\\)') }}.*/\\$group/p" \
    "$tmp/matrix.expr" >"$tmp/matrix.json"
  [ -s "$tmp/matrix.json" ] || fail 'adr0199_i3: the conformance matrix is not chosen by the event'
  jq -r '.include[] | "\(.os) \(.shard) \(.extra)"' "$tmp/matrix.json" ||
    fail 'adr0199_i3: the conformance matrix is not JSON'
}

# The steps of the conformance job as lines "label<TAB>condition".
steps_of_job() {
  printf '%s\n' "$conformance" | awk '
    function flush() { if (have) print label "\t" cond; have = 0 }
    /^    steps:$/ { in_steps = 1; next }
    !in_steps { next }
    /^      - / {
      flush(); have = 1; label = ""; cond = ""; line = $0; sub(/^      - /, "", line)
      if (line ~ /^name: /) { sub(/^name: /, "", line); label = line }
      else if (line ~ /^(uses|run|id): /) fallback = line
      else fallback = line
      if (label == "") label = fallback
      next
    }
    have && /^        name: / { line = $0; sub(/^        name: /, "", line); label = line; next }
    have && /^        if: / { line = $0; sub(/^        if: /, "", line); cond = line; next }
    END { flush() }
  '
}

# Evaluates a step condition for a job; steps.* is unknown before the run,
# so it counts as true. Prints 1 or 0; fails on anything else.
evaluate() {
  awk -v cond="$1" -v shard="$2" -v os="$3" -v extra="$4" -v runner="$5" '
    function atom(a,   m) {
      if (a ~ /^steps\./) return 1
      if (a == "matrix.extra") return extra == "true"
      if (a == "!matrix.extra") return extra != "true"
      if (match(a, /^(matrix\.shard|matrix\.os|runner\.os) (==|!=) \047[^\047]*\047$/)) {
        split(a, m, " ")
        v = m[3]; gsub(/\047/, "", v)
        lhs = (m[1] == "matrix.shard") ? shard : (m[1] == "matrix.os") ? os : runner
        return (m[2] == "==") ? (lhs == v) : (lhs != v)
      }
      print "unknown condition: " a > "/dev/stderr"; bad = 1; return 0
    }
    BEGIN {
      if (cond == "") { print 1; exit }
      n = split(cond, ors, / \|\| /); any = 0
      for (i = 1; i <= n; i++) {
        k = split(ors[i], ands, / && /); all = 1
        for (j = 1; j <= k; j++) if (!atom(ands[j])) all = 0
        if (all) any = 1
      }
      if (bad) exit 2
      print any
    }
  ' || fail "adr0199_i3, i4: cannot evaluate: $1"
}

# For an event, the jobs ("os/shard") that run a step with this label.
jobs_running() {
  matrix_of "$1" >"$tmp/jobs.$1"
  steps_of_job >"$tmp/steps"
  cond=$(awk -F '\t' -v l="$2" '$1 == l { print $2; found = 1 } END { if (!found) exit 1 }' "$tmp/steps") ||
    fail "adr0199_i4: no conformance step $2"
  while read -r os shard extra; do
    case "$os" in ubuntu-latest) runner=Linux ;; macos-latest) runner=macOS ;; *) fail "unknown os $os" ;; esac
    [ "$(evaluate "$cond" "$shard" "$os" "$extra" "$runner")" = 0 ] || printf '%s/%s\n' "$os" "$shard"
  done <"$tmp/jobs.$1"
}

adr0199_i3_macos_conformance_only_on_push() {
  printf '%s\n' 'ubuntu-latest heavy-1 false' 'ubuntu-latest heavy-2 false' \
    'ubuntu-latest rest false' 'ubuntu-latest extra true' >"$tmp/expected"
  matrix_of pull_request >"$tmp/got"
  cmp "$tmp/expected" "$tmp/got" || fail 'adr0199_i3: pull requests do not run exactly the four Linux jobs'
  printf '%s\n' 'macos-latest heavy false' 'macos-latest rest true' >>"$tmp/expected"
  matrix_of push >"$tmp/got"
  cmp "$tmp/expected" "$tmp/got" || fail 'adr0199_i3: pushes do not add exactly the macOS heavy and rest jobs'
  for line in "if: needs.changes.outputs.docs_only == 'false'" 'fail-fast: false' \
    'runs-on: ${{ matrix.os }}'; do
    printf '%s\n' "$conformance" | grep -Fq "$line" || fail "adr0199_i3: missing $line"
  done
  # Push runs are neither cancelled in progress nor replaced while pending.
  grep -Fqx "  group: \${{ github.workflow }}-\${{ github.event_name == 'pull_request' && github.event.pull_request.number || github.run_id }}" "$workflow" ||
    fail 'adr0199_i3: push runs share a concurrency group'
  grep -Fqx "  cancel-in-progress: \${{ github.event_name == 'pull_request' }}" "$workflow" ||
    fail 'adr0199_i3: push runs can be cancelled'
  echo 'ok adr0199_i3_macos_conformance_only_on_push'
}

adr0199_i4_i5_rest_only_steps_run_once_on_linux() {
  # The steps that ran only in the rest shard before ADR 0199, without
  # the preparation of the comparison.
  linux_only='Compare rendered PDF pages
Compare embedded PNG pixels with FreeType
Compare WOFF and WOFF2 tables with FreeType
Compare gallery sbix glyphs with FreeType
Compare color glyphs with HarfBuzz raster
Upload font gallery'
  both='Check inflate against pinned Wuffs streams
Compare real legacy fonts with FreeType
Render font gallery and check SVG feature conformance
Check that the gallery holds no font files
Regenerate the automatic hinter'\''s tables
Check HarfBuzz-backed FreeType reference
Hash CFF outlines natively
Hash shaping natively
Hash the trigonometry natively
Hash atan2f natively
Hash variation arithmetic natively
Test the C ABI'\''s shaping and subsetting
Save extra fonts and licenses
Save conformance build artifacts'
  printf '%s\n%s\n' "$linux_only" "$both" | while IFS= read -r step; do
    got=$(jobs_running pull_request "$step" | tr '\n' ' ')
    [ "$got" = 'ubuntu-latest/extra ' ] || fail "adr0199_i4: $step runs in [$got] of a pull request"
  done
  printf '%s\n' "$linux_only" | while IFS= read -r step; do
    got=$(jobs_running push "$step" | tr '\n' ' ')
    [ "$got" = 'ubuntu-latest/extra ' ] || fail "adr0199_i4: $step runs in [$got] of a push"
  done
  printf '%s\n' "$both" | while IFS= read -r step; do
    got=$(jobs_running push "$step" | tr '\n' ' ')
    [ "$got" = 'ubuntu-latest/extra macos-latest/rest ' ] || fail "adr0199_i4: $step runs in [$got] of a push"
  done
  # The preparation of the rest comparison runs in rest.
  for step in 'Restore the UCD files' 'Fetch the UCD files' 'Build VARC outline reference'; do
    got=$(jobs_running pull_request "$step" | tr '\n' ' ')
    [ "$got" = 'ubuntu-latest/rest ' ] || fail "adr0199_i4: $step runs in [$got] of a pull request"
    got=$(jobs_running push "$step" | tr '\n' ' ')
    [ "$got" = 'ubuntu-latest/rest macos-latest/rest ' ] || fail "adr0199_i4: $step runs in [$got] of a push"
  done
  # I5: the comparison runs the shard of each job but not in extra; only
  # test-conformance.sh runs the doctests, and only for rest.
  got=$(jobs_running pull_request 'Compare with FreeType and HarfBuzz' | tr '\n' ' ')
  [ "$got" = 'ubuntu-latest/heavy-1 ubuntu-latest/heavy-2 ubuntu-latest/rest ' ] ||
    fail "adr0199_i5: the comparison runs in [$got] of a pull request"
  printf '%s\n' "$conformance" | grep -Fq 'SOFEL_SHARD: ${{ matrix.shard }}' ||
    fail 'adr0199_i5: the comparison does not run the shard of the job'
  if printf '%s\n' "$conformance" | grep -Eq 'sofel-conformance.*--doc|--doc.*sofel-conformance'; then
    fail 'adr0199_i5: the workflow runs the doctests outside test-conformance.sh'
  fi
  echo 'ok adr0199_i4_i5_rest_only_steps_run_once_on_linux'
}

adr0199_i1_i2_heavy_tests_split_once
adr0199_i1_single_heavy_test_runs_once
adr0199_i1_failures_stop_the_run
adr0199_i1_i2_committed_table_names_heavy_tests
adr0199_i5_doctests_only_in_rest
adr0199_i3_macos_conformance_only_on_push
adr0199_i4_i5_rest_only_steps_run_once_on_linux
