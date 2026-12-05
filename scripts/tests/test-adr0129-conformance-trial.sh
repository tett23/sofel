#!/bin/sh
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export TEST_STATE=$tmp
export PATH="$tmp:$PATH"
fail() { printf 'FAIL: %s\n' "$*" >&2; exit 1; }

cat >"$tmp/cargo" <<'MOCK'
#!/bin/sh
case " $* " in
  *' --no-run '*)
    for name in ${MOCK_NAMES-autohint cff_hint ft_charmap_lookup other autohint_extra}; do
      jq -nc --arg name "$name" --arg exe "$TEST_STATE/$name" \
        '{reason:"compiler-artifact", profile:{test:true}, target:{name:$name}, executable:$exe}'
    done ;;
  *' --doc '*) printf 'doc\n' >>"$TEST_STATE/executed" ;;
  *) exit 3 ;;
esac
MOCK
cat >"$tmp/binary" <<'MOCK'
#!/bin/sh
[ "$*" = '--nocapture --test-threads=1' ] || exit 7
name=$(basename "$0")
printf '%s\n' "$name" >>"$TEST_STATE/executed"
[ "$name" != "${MOCK_FAIL-}" ]
MOCK
chmod +x "$tmp/cargo" "$tmp/binary"
for name in autohint cff_hint ft_charmap_lookup other autohint_extra; do
  cp "$tmp/binary" "$tmp/$name"
done

run() {
  : >"$tmp/executed"
  sh "$root/scripts/run-conformance-trial.sh" 1 priority "$1" "$tmp/results"
}

run all || fail 'ADR 0129 I1: full run failed'
cp "$tmp/executed" "$tmp/all"
run heavy || fail 'ADR 0129 I1: heavy run failed'
printf '%s\n' autohint cff_hint ft_charmap_lookup | cmp - "$tmp/executed" ||
  fail 'ADR 0129 I1: wrong heavy executables or order'
cp "$tmp/executed" "$tmp/heavy"
run rest || fail 'ADR 0129 I1: rest run failed'
printf '%s\n' other autohint_extra doc | cmp - "$tmp/executed" ||
  fail 'ADR 0129 I1, I2: wrong rest executables or doctests'
sort "$tmp/heavy" "$tmp/executed" >"$tmp/split-sorted"
sort "$tmp/all" | cmp - "$tmp/split-sorted" || fail 'ADR 0129 I1: split differs from all'

for shard in all heavy rest; do
  for names in '' 'autohint cff_hint other' 'autohint cff_hint ft_charmap_lookup cff_hint'; do
    if MOCK_NAMES="$names" run "$shard"; then fail 'ADR 0129 I1: accepted incomplete/duplicated artifacts'; fi
    [ ! -s "$tmp/executed" ] || fail 'ADR 0129 I1: ran partial test suite'
  done
done
if MOCK_FAIL=autohint run heavy; then fail 'ADR 0129 I2: heavy failure lost'; fi
if MOCK_FAIL=other run rest; then fail 'ADR 0129 I2: rest failure lost'; fi
if grep -qx doc "$tmp/executed"; then fail 'ADR 0129 I2: ran doctest after binary failure'; fi

probe() { sh "$root/scripts/configure-conformance-trial.sh" "$@"; }
probe all false ignored >"$tmp/mode"
grep -Fx 'docs_only=false' "$tmp/mode" >/dev/null
grep '^matrix=' "$tmp/mode" | cut -d= -f2- | jq -e '.include | length == 2' >/dev/null
probe '' false codex/probe-ci-conformance-paired/pair01-split >"$tmp/mode"
grep '^matrix=' "$tmp/mode" | cut -d= -f2- | jq -e '.include | length == 4' >/dev/null
probe '' false codex/probe-ci-conformance-paired/smoke-docs >"$tmp/mode"
grep -Fx 'docs_only=true' "$tmp/mode" >/dev/null
if probe '' false unexpected; then fail 'ADR 0129 I3: unsupported trigger selected a mode'; fi

run_gate() {
  CHANGES_RESULT=success ADR_RESULT=success DOCS_ONLY=$1 CONFORMANCE_RESULT=$2 \
  RUST_RESULT=$3 GENERATORS_RESULT=$3 WASM_RESULT=$3 FUZZ_RESULT=$3 \
  BENCH_RESULT=$3 CAPI_WASM_RESULT=$3 bash "$root/scripts/ci-result.sh"
}
run_gate true skipped skipped || fail 'ADR 0129 I3: docs-only path rejected'
run_gate false success success || fail 'ADR 0129 I2: passing test result rejected'
for status in failure cancelled skipped; do
  if run_gate false "$status" success; then fail 'ADR 0129 I2: invalid aggregate result passed'; fi
done
if run_gate true success skipped; then fail 'ADR 0129 I3: docs-only path ran conformance'; fi
cat >"$tmp/libtest.log" <<'LOG'
running 3 tests
test fixture::ignored ... ignored, reference file optional
test fixture::passing ... output from the test
ok
test fixture::failing ... FAILED
test result: FAILED. 1 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
LOG
awk -v target=sample -f "$root/scripts/conformance-trial-test-list.awk" "$tmp/libtest.log" >"$tmp/list"
printf 'sample\tfixture::ignored\tignored\nsample\tfixture::passing\tok\nsample\tfixture::failing\tFAILED\n' |
  cmp - "$tmp/list" || fail 'ADR 0129 A2: incomplete outcome list'

printf '%s\n' '{"id":1,"head_sha":"fixed","created_at":"2026-12-05T00:00:00Z","status":"completed","conclusion":"cancelled"}' >"$tmp/workflow.json"
printf '%s\n' '{"jobs":[{"name":"ci-result (conformance trial)","conclusion":"cancelled","completed_at":"2026-12-05T00:00:06Z"},{"name":"conformance (ubuntu-latest, heavy)","conclusion":"cancelled","started_at":null,"completed_at":"2026-12-05T00:00:05Z","steps":[]}]}' >"$tmp/jobs.json"
jq -n --slurpfile run "$tmp/workflow.json" --slurpfile pages "$tmp/jobs.json" \
  --arg pair 01 --arg mode split -f "$root/scripts/conformance-trial-metrics.jq" |
  jq -e '.wall_seconds == 6 and .gate == "cancelled" and .conformance[0].runner_seconds == null' >/dev/null ||
  fail 'ADR 0129 A2: cancelled job did not retain the actual aggregate end and outcome'
echo 'ADR 0129 I1, I2, I3: trial artifacts, branch mode, failure and cancellation aggregation'
