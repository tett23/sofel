set -eu
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
cd "$root/.worktrees/hb-ft-2x-chain-rule-admission"
manifest="$raw/prepared-fresh-plans-gulzar.manifest"
for kind in control trial; do
  if [[ "$kind" == control ]]; then
    bench="$root/.worktrees/hb-ft-2x-stage-feature-borrow/target/fresh-plan/release/sofel-bench"
  else
    bench="$PWD/target/fresh-plan/release/sofel-bench"
  fi
  prefix="$raw/chain-rule-admission-$kind-profile"
  : > "$prefix.out"
  "$bench" --prepared-plan-profile --case gulzar \
    --manifest "$manifest" --route B --variant base --seconds 45 --cold \
    > "$prefix.out" 2> "$prefix.err" &
  run_pid=$!
  for attempt in {1..60}; do
    if rg -q '^PROFILE_READY' "$prefix.out"; then break; fi
    if ! kill -0 "$run_pid" 2>/dev/null; then break; fi
    sleep 1
  done
  if rg -q '^PROFILE_READY' "$prefix.out"; then
    sample "$run_pid" 4 1 -file "$prefix.txt" > "$prefix.sample.log" 2>&1 || true
  fi
  kill "$run_pid" 2>/dev/null || true
  wait "$run_pid" 2>/dev/null || true
  test -s "$prefix.txt"
done
