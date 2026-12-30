set -euo pipefail
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
stage="$root/.worktrees/hb-ft-2x-retained-glyf-geometry"
bench="$stage/target/release-geometry/release/sofel-diverse-char-research"
export SOFEL_ROOT="$root/.worktrees/hb-ft-2x-string-workspace"
unset SOFEL_WORKSPACE_INTERACTIVE SOFEL_FT_INTEGRATED_PROFILE SOFEL_FT_INTEGRATED_COPY
unset SOFEL_0346_GEOMETRY SOFEL_0346_VERIFY_ONLY SOFEL_0346_DIAGNOSE
test -x "$bench"

set_variant() {
  unset SOFEL_0346_GEOMETRY
  if [[ "$1" == trial ]]; then export SOFEL_0346_GEOMETRY=1; fi
}

case "${1:-preflight}" in
  preflight)
    export SOFEL_0346_VERIFY_ONLY=1
    for kind in control trial; do
      set_variant "$kind"
      prefix="$raw/retained-glyf-geometry-$kind-verify"
      "$bench" --paired-ft-integrated-batched > "$prefix.out" 2> "$prefix.err"
      test "$(rg -c '^FT_INTEGRATED_(INPUT|VERIFY).*equal=true$' "$prefix.out")" -eq 9
    done
    test "$(rg -c '^GLYF_GEOMETRY_VERIFY.*equal=true$' "$raw/retained-glyf-geometry-trial-verify.out")" -eq 3
    diff -u <(rg '^FT_INTEGRATED_(INPUT|VERIFY)' "$raw/retained-glyf-geometry-control-verify.out") \
      <(rg '^FT_INTEGRATED_(INPUT|VERIFY)' "$raw/retained-glyf-geometry-trial-verify.out") \
      > "$raw/retained-glyf-geometry-verify.diff"
    ;;
  diagnose)
    set_variant trial
    export SOFEL_0346_DIAGNOSE=1
    prefix="$raw/retained-glyf-geometry-diagnostic"
    "$bench" --paired-ft-integrated-batched > "$prefix.out" 2> "$prefix.err"
    test "$(rg -c '^GLYF_GEOMETRY N=' "$prefix.err")" -eq 39
    ;;
  paired)
    test -f "$raw/retained-glyf-geometry-verify.diff"
    test ! -s "$raw/retained-glyf-geometry-verify.diff"
    for rep in 1 2 3; do
      order=(control trial)
      if (( rep == 2 )); then order=(trial control); fi
      for kind in "${order[@]}"; do
        set_variant "$kind"
        prefix="$raw/retained-glyf-geometry-$kind-$rep"
        test ! -e "$prefix.out"
        printf 'rep=%s side=%s start=%s\n' "$rep" "$kind" "$(date -u '+%FT%TZ')" >> "$raw/retained-glyf-geometry-host.log"
        uptime >> "$raw/retained-glyf-geometry-host.log"
        "$bench" --paired-ft-integrated-batched > "$prefix.out" 2> "$prefix.err"
        printf 'rep=%s side=%s end=%s\n' "$rep" "$kind" "$(date -u '+%FT%TZ')" >> "$raw/retained-glyf-geometry-host.log"
        test "$(rg -c '^FT_INTEGRATED_PAIR' "$prefix.out")" -eq 78
        diff -u <(rg '^FT_INTEGRATED_(INPUT|VERIFY)' "$raw/retained-glyf-geometry-control-verify.out") \
          <(rg '^FT_INTEGRATED_(INPUT|VERIFY)' "$prefix.out")
      done
    done
    ;;
  profile)
    export SOFEL_FT_INTEGRATED_PROFILE=sofel
    for kind in control trial; do
      set_variant "$kind"
      prefix="$raw/retained-glyf-geometry-$kind-profile"
      "$bench" --paired-ft-integrated-batched 1000 > "$prefix.out" 2> "$prefix.err" &
      run_pid=$!
      trap 'kill "$run_pid" 2>/dev/null || true' EXIT
      for attempt in {1..60}; do
        if rg -q '^FT_INTEGRATED_PROFILE_READY N=1000 side=sofel$' "$prefix.err"; then break; fi
        kill -0 "$run_pid"
        sleep 1
      done
      rg -q '^FT_INTEGRATED_PROFILE_READY N=1000 side=sofel$' "$prefix.err"
      /usr/bin/sample "$run_pid" 4 1 -file "$prefix.txt" > "$prefix.sample.log" 2>&1
      kill "$run_pid" 2>/dev/null || true
      wait "$run_pid" 2>/dev/null || true
      trap - EXIT
      test -s "$prefix.txt"
    done
    ;;
  *) exit 2 ;;
esac
