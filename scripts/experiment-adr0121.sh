#!/bin/bash
set -euo pipefail
export REPORT="$RUNNER_TEMP/adr0121-report"
bootstrap="$RUNNER_TEMP/adr0121-bin"
mkdir -p "$REPORT" "$bootstrap"
export REAL_CARGO
REAL_CARGO=$(command -v cargo)
{
  git rev-parse HEAD
  uname -a
  rustc -V
  printf 'image_os=%s image_version=%s pair=%s\n' "${ImageOS:-?}" "${ImageVersion:-?}" "$PAIR"
  if [ "$RUNNER_OS" = Linux ]; then
    lscpu
    nproc
    cat /sys/fs/cgroup/cpu.max 2>/dev/null || :
  else
    sw_vers
    sysctl -n machdep.cpu.brand_string hw.ncpu hw.memsize
  fi
} >"$REPORT/environment.txt"
"$REAL_CARGO" test --release -p sofel-conformance --no-run --message-format=json >"$REPORT/artifacts.jsonl"
"$REAL_CARGO" test --release -p sofel-conformance --doc
cat >"$bootstrap/cargo" <<'WRAPPER'
#!/bin/sh
case " $* " in
  *' --no-run '*) cat "$REPORT/artifacts.jsonl" ;;
  *) exec "$REAL_CARGO" "$@" ;;
esac
WRAPPER
cat >"$bootstrap/test" <<'WRAPPER'
#!/bin/bash
set -eu
id=${1##*/}
date -u +%Y-%m-%dT%H:%M:%SZ >"$OUT/$id.start"
status=0
if [ "$RUNNER_OS" = Linux ]; then
  /usr/bin/time -v -o "$OUT/$id.time" "$@" >"$OUT/$id.log" 2>&1 || status=$?
else
  /usr/bin/time -lp "$@" >"$OUT/$id.log" 2>"$OUT/$id.stderr" || status=$?
fi
date -u +%Y-%m-%dT%H:%M:%SZ >"$OUT/$id.end"
# Include diagnostics in the visible Actions log on failure.
if [ "$status" != 0 ]; then
  tail -100 "$OUT/$id.log" >&2
  if [ -f "$OUT/$id.stderr" ]; then tail -100 "$OUT/$id.stderr" >&2; fi
fi
exit "$status"
WRAPPER
chmod +x "$bootstrap/cargo" "$bootstrap/test"
export PATH="$bootstrap:$PATH" SOFEL_TIMED_TEST="$bootstrap/test"
snapshot() {
  date -u +%Y-%m-%dT%H:%M:%SZ
  if [ "$RUNNER_OS" = Linux ]; then
    for f in /proc/stat /proc/pressure/cpu /proc/pressure/io /proc/pressure/memory /sys/fs/cgroup/cpu.stat /sys/fs/cgroup/io.stat; do
      if [ -r "$f" ]; then printf '\n%s\n' "$f"; cat "$f"; fi
    done
  else
    vm_stat
    iostat -d -c 1
  fi
}
if [ "$((PAIR % 2))" = 1 ]; then modes=(cargo priority); else modes=(priority cargo); fi
for order in "${modes[@]}"; do
  export OUT="$REPORT/$order"
  mkdir -p "$OUT"
  snapshot >"$OUT/before.txt"
  status=0
  {
    if [ "$RUNNER_OS" = Linux ]; then
      /usr/bin/time -v -o "$OUT/order.time" sh scripts/measure-process-tree.sh sh scripts/test-conformance.sh 2 "$order"
    else
      /usr/bin/time -lp sh scripts/measure-process-tree.sh sh scripts/test-conformance.sh 2 "$order"
    fi
  } >"$OUT/order.log" 2>&1 || status=$?
  snapshot >"$OUT/after.txt"
  cat "$OUT/order.log"
  if [ -f "$OUT/order.time" ]; then cat "$OUT/order.time"; fi
  printf '%s\n' "$status" >"$OUT/status"
  [ "$status" = 0 ] || exit "$status"
done
for order in cargo priority; do
  find "$REPORT/$order" -name '*.start' -exec basename {} .start \; | sort >"$REPORT/$order.names"
  rg --no-filename '^test result:' "$REPORT/$order" -g '*.log' | sed -E 's/; finished in [0-9.]+s$//' | sort >"$REPORT/$order.results"
done
test -s "$REPORT/cargo.names" && test -s "$REPORT/cargo.results"
diff -u "$REPORT/cargo.names" "$REPORT/priority.names"
diff -u "$REPORT/cargo.results" "$REPORT/priority.results"
