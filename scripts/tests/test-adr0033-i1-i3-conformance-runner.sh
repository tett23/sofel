#!/bin/sh
# ADR 0033 invariants 1-3: every Cargo test artifact runs once; failures
# propagate; at most JOBS processes run. No font data or Rust build needed.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/sofel-conformance.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/bin" "$tmp/artifacts with spaces"
export TEST_STATE=$tmp
cat >"$tmp/bin/cargo" <<'EOF'
#!/bin/sh
set -eu
case " $* " in
  *' --no-run '*)
    [ "${BUILD_FAIL:-0}" = 0 ] || exit 1
    [ "${BUILD_EMPTY:-0}" = 0 ] || exit 0
    if [ "${BUILD_BAD_JSON:-0}" = 1 ]; then echo '{bad json'; exit 0; fi
    for n in ${TEST_NAMES:-one two three}; do
      jq -nc --arg name "$n" --arg exe "$TEST_STATE/artifacts with spaces/$n" \
        '{reason:"compiler-artifact",profile:{test:true},target:{name:$name},executable:$exe}'
    done
    printf '%s\n' '{"reason":"compiler-artifact","profile":{"test":false},"executable":"/not/a/test"}'
    ;;
  *' --doc '*)
    echo doc >>"$TEST_STATE/done"
    [ "${DOC_FAIL:-0}" = 0 ] || exit 1
    ;;
  *) exit 2 ;;
esac
EOF
cat >"$tmp/test" <<'EOF'
#!/bin/sh
set -eu
[ "$*" = '--nocapture --test-threads=1' ] || exit 2
printf 'start %s\n' "$$" >>"$TEST_STATE/events"
sleep 0.1
printf 'end %s\n' "$$" >>"$TEST_STATE/events"
basename "$0" >>"$TEST_STATE/done"
[ "${TEST_FAIL:-}" != "$(basename "$0")" ] || exit 1
EOF
chmod +x "$tmp/bin/cargo" "$tmp/test"
for n in one two three autohint cff_hint cff_hint_extra ft_charmap_lookup; do cp "$tmp/test" "$tmp/artifacts with spaces/$n"; done
export PATH="$tmp/bin:$PATH"
reset_state() {
  : >"$tmp/events"
  : >"$tmp/done"
}
peak() {
  awk '
    $1 == "start" { active++; if (active > max) max = active; started++ }
    $1 == "end" { active--; ended++; if (active < 0) bad = 1 }
    END { if (bad || active != 0 || started != ended) exit 1; print max + 0 }
  ' "$tmp/events"
}
fail() { echo "FAIL: $*" >&2; exit 1; }
reset_state
sh "$root/scripts/test-conformance.sh" 2 || fail 'runner failed'
printf 'doc\none\nthree\ntwo\n' >"$tmp/expected"
sort "$tmp/done" >"$tmp/sorted"
cmp "$tmp/expected" "$tmp/sorted" || fail 'ADR 0033 I1: artifacts or doc tests omitted/duplicated'
[ "$(peak)" = 2 ] || fail 'ADR 0033 I3: not bounded at two'
reset_state
sh "$root/scripts/test-conformance.sh" 1 || fail 'serial runner failed'
[ "$(peak)" = 1 ] || fail 'ADR 0033 I3: serial limit'
reset_state
TEST_NAMES=one sh "$root/scripts/test-conformance.sh" 2 || fail 'ADR 0033 I1: single artifact'
printf 'one\ndoc\n' >"$tmp/expected"
cmp "$tmp/expected" "$tmp/done" || fail 'ADR 0033 I1: single artifact omitted/duplicated'
for invalid in 0 00 -1 x 1.5 ''; do
  if sh "$root/scripts/test-conformance.sh" "$invalid" >/dev/null 2>&1; then
    fail 'ADR 0033 I3: invalid job count accepted'
  fi
done
reset_state
if BUILD_FAIL=1 sh "$root/scripts/test-conformance.sh" 2; then fail 'ADR 0033 I2: build failure lost'; fi
[ ! -s "$tmp/done" ] || fail 'ADR 0033 I2: ran tests after failed build'
reset_state
if BUILD_EMPTY=1 sh "$root/scripts/test-conformance.sh" 2; then fail 'ADR 0033 I2: empty artifact list accepted'; fi
[ ! -s "$tmp/done" ] || fail 'ADR 0033 I2: ran tests with empty artifact list'
if BUILD_BAD_JSON=1 sh "$root/scripts/test-conformance.sh" 2; then fail 'ADR 0033 I2: malformed JSON accepted'; fi
reset_state
if TEST_FAIL=two sh "$root/scripts/test-conformance.sh" 2; then fail 'ADR 0033 I2: test failure lost'; fi
reset_state
if DOC_FAIL=1 sh "$root/scripts/test-conformance.sh" 2; then fail 'ADR 0033 I2: doc failure lost'; fi
# ADR 0121 I1, I2, I3: the two orders run the same artifacts, including
# paths with spaces. A serial worker exposes the queue order.
for names in 'two one three' 'two cff_hint_extra cff_hint one' 'three ft_charmap_lookup two cff_hint autohint one'; do
  reset_state
  TEST_NAMES="$names" sh "$root/scripts/test-conformance.sh" 1 cargo || fail 'ADR 0121 I2: Cargo order failed'
  printf '%s\n' $names doc >"$tmp/expected"
  cmp "$tmp/expected" "$tmp/done" || fail 'ADR 0121 I2: Cargo order changed'
  reset_state
  TEST_NAMES="$names" sh "$root/scripts/test-conformance.sh" 1 || fail 'ADR 0121 I2: default order failed'
  cmp "$tmp/expected" "$tmp/done" || fail 'ADR 0121 I2: default order differs from Cargo order'

  case "$names" in
    'two one three') ordered='two one three' ;;
    'two cff_hint_extra cff_hint one') ordered='cff_hint two cff_hint_extra one' ;;
    *) ordered='autohint cff_hint ft_charmap_lookup three two one' ;;
  esac
  reset_state
  TEST_NAMES="$names" sh "$root/scripts/test-conformance.sh" 1 priority || fail 'ADR 0121 I1: priority order failed'
  printf '%s\n' $ordered doc >"$tmp/expected"
  cmp "$tmp/expected" "$tmp/done" || fail 'ADR 0121 I1, I2, I3: execution order or artifact set changed'
done
reset_state
status=0
sh "$root/scripts/test-conformance.sh" 1 invalid || status=$?
[ "$status" = 2 ] && [ ! -s "$tmp/done" ] || fail 'ADR 0121 I4: invalid order accepted'
reset_state
if TEST_NAMES='one autohint' TEST_FAIL=autohint sh "$root/scripts/test-conformance.sh" 1 priority; then
  fail 'ADR 0121 I4: prioritized test failure lost'
fi
if grep -qx doc "$tmp/done"; then fail 'ADR 0121 I3: ran doctests after failure'; fi
reset_state
if TEST_NAMES=missing sh "$root/scripts/test-conformance.sh" 1 priority; then
  fail 'ADR 0121 I4: executable launch failure lost'
fi
if grep -qx doc "$tmp/done"; then fail 'ADR 0121 I3: ran doctests after launch failure'; fi
# ADR 0129 I1, I2: partition the Cargo artifacts without changing
# the queue order or the errors that reach CI.
names='one cff_hint_extra cff_hint ft_charmap_lookup two autohint three'
shard_run() { sh "$root/scripts/test-conformance.sh" "$@"; }
for shard in all heavy rest; do
  reset_state
  TEST_NAMES="$names" shard_run 1 priority "$shard" ||
    fail 'ADR 0129 I1: shard failed'
  cp "$tmp/done" "$tmp/$shard"
done
printf '%s\n' autohint cff_hint ft_charmap_lookup >"$tmp/expected"
cmp "$tmp/expected" "$tmp/heavy" || fail 'ADR 0129 I1: heavy shard includes the wrong tests or doctests'
printf '%s\n' one cff_hint_extra two three doc >"$tmp/expected"
cmp "$tmp/expected" "$tmp/rest" || fail 'ADR 0129 I1: rest shard includes the wrong tests or doctests'
reset_state
TEST_NAMES="$names" shard_run 1 cargo heavy || fail 'ADR 0129 I1: heavy Cargo-order run failed'
printf '%s\n' cff_hint ft_charmap_lookup autohint >"$tmp/expected"
cmp "$tmp/expected" "$tmp/done" || fail 'ADR 0129 I1: heavy Cargo order changed'
sort "$tmp/heavy" "$tmp/rest" >"$tmp/sorted"
sort "$tmp/all" >"$tmp/expected"
cmp "$tmp/expected" "$tmp/sorted" || fail 'ADR 0129 I1: split run differs from the full run'

reset_state
TEST_NAMES="$names" sh "$root/scripts/test-conformance.sh" 1 priority ||
  fail 'ADR 0129 I1: legacy invocation failed'
cmp "$tmp/all" "$tmp/done" || fail 'ADR 0129 I1: omitted shard changes the run'

reset_state
if TEST_NAMES=one shard_run 1 cargo heavy; then
  fail 'ADR 0129 I1: heavy shard accepted absent required targets'
fi
if TEST_NAMES=autohint shard_run 1 cargo rest; then
  fail 'ADR 0129 I1: rest shard accepted absent required targets'
fi
[ ! -s "$tmp/done" ] || fail 'ADR 0129 I1: ran an incomplete shard'
if TEST_NAMES='autohint cff_hint ft_charmap_lookup cff_hint' shard_run 1 cargo rest; then
  fail 'ADR 0129 I1: rest shard accepted a duplicate Cargo target'
fi
[ ! -s "$tmp/done" ] || fail 'ADR 0129 I1: ran a shard with duplicate artifacts'

for shard in heavy rest; do
  reset_state
  if BUILD_FAIL=1 shard_run 1 cargo "$shard"; then
    fail 'ADR 0129 I2: shard build failure lost'
  fi
  if BUILD_EMPTY=1 shard_run 1 cargo "$shard"; then
    fail 'ADR 0129 I2: shard accepted a build without test artifacts'
  fi
  [ ! -s "$tmp/done" ] || fail 'ADR 0129 I2: tests ran after a failed build'
  case "$shard" in
    heavy) broken=autohint ;;
    rest) broken=one ;;
  esac
  if TEST_NAMES="$names" TEST_FAIL="$broken" shard_run 1 cargo "$shard"; then
    fail 'ADR 0129 I2: shard test failure lost'
  fi
  if grep -qx doc "$tmp/done"; then fail 'ADR 0129 I2: doctests ran after failure'; fi
done
reset_state
if TEST_NAMES="$names" DOC_FAIL=1 shard_run 1 cargo rest; then
  fail 'ADR 0129 I2: rest doctest failure lost'
fi
for invalid in '' other; do
  reset_state
  status=0
  shard_run 1 cargo "$invalid" || status=$?
  [ "$status" = 2 ] && [ ! -s "$tmp/done" ] || fail 'conformance trial: invalid shard accepted'
done
echo 'ADR 0033 I1, I2, I3: conformance runner'
echo 'ADR 0121 I1, I2, I3, I4: conformance queue orders'
echo 'ADR 0129 I1, I2: conformance shards'
