set -euo pipefail
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
base="$root/.worktrees/hb-ft-2x-integrated-legacy-kern-admission"
stage="$root/.worktrees/hb-ft-2x-expanded-mixed-retention-budget"
control="$base/target/release-geometry/release/sofel-diverse-char-research"
trial="$stage/target/release-geometry/release/sofel-diverse-char-research"
export SOFEL_ROOT="$root/.worktrees/hb-ft-2x-string-workspace"
export SOFEL_0346_GEOMETRY=1 SOFEL_0355_MIXED=1 SOFEL_0355_RETAIN_CFF1=1 SOFEL_0358_KERN=1
unset SOFEL_WORKSPACE_INTERACTIVE SOFEL_FT_INTEGRATED_PROFILE SOFEL_FT_INTEGRATED_COPY
unset SOFEL_0346_VERIFY_ONLY SOFEL_0346_DIAGNOSE SOFEL_0351_FRESH SOFEL_0352_CFF_ONLY

select_binary() {
  bench="$control"
  if [[ "$1" == trial ]]; then bench="$trial"; fi
  test -x "$bench"
}

manifest() {
  rg '^(CFF_INTEGRATED_CANDIDATE|KERN_INTEGRATED_CANDIDATE|FT_INTEGRATED_(INPUT|VERIFY)|GLYF_GEOMETRY_VERIFY)' "$1"
}

case "${1:-preflight}" in
  preflight)
    export SOFEL_0346_VERIFY_ONLY=1
    for kind in control trial; do
      select_binary "$kind"
      prefix="$raw/expanded-mixed-retention-budget-$kind-verify"
      "$bench" --paired-ft-integrated-batched > "$prefix.out" 2> "$prefix.err"
      rg '^FT_INTEGRATED_INPUT ' "$prefix.out"
    done
    diff -u <(manifest "$raw/expanded-mixed-retention-budget-control-verify.out") \
      <(manifest "$raw/expanded-mixed-retention-budget-trial-verify.out") > "$raw/expanded-mixed-retention-budget-verify.diff"
    ;;
  paired)
    verified="$raw/expanded-mixed-retention-budget-control-verify.out"
    test -f "$raw/expanded-mixed-retention-budget-verify.diff"
    test ! -s "$raw/expanded-mixed-retention-budget-verify.diff"
    for n_count in 100:5 1000:48 10000:543; do
      n="${n_count%:*}"
      count="${n_count#*:}"
      rg -q "^FT_INTEGRATED_VERIFY N=$n mode=draw lines=$count equal=true$" "$verified"
    done
    sizes=$(rg -c '^FT_INTEGRATED_VERIFY .*mode=draw lines=[1-9]' "$verified")
    test "$sizes" -ge 1
    for rep in 1 2 3; do
      order=(control trial)
      if (( rep == 2 )); then order=(trial control); fi
      for kind in "${order[@]}"; do
        select_binary "$kind"
        prefix="$raw/expanded-mixed-retention-budget-$kind-$rep"
        test ! -e "$prefix.out"
        printf 'rep=%s side=%s start=%s\n' "$rep" "$kind" "$(date -u '+%FT%TZ')" >> "$raw/expanded-mixed-retention-budget-host.log"
        uptime >> "$raw/expanded-mixed-retention-budget-host.log"
        "$bench" --paired-ft-integrated-batched > "$prefix.out" 2> "$prefix.err"
        printf 'rep=%s side=%s end=%s\n' "$rep" "$kind" "$(date -u '+%FT%TZ')" >> "$raw/expanded-mixed-retention-budget-host.log"
        test "$(rg -c '^FT_INTEGRATED_PAIR' "$prefix.out")" -eq "$((sizes * 26))"
        diff -u <(manifest "$verified") <(manifest "$prefix.out")
      done
    done
    ;;
  diagnose)
    export SOFEL_0346_DIAGNOSE=1
    for kind in control trial; do
      select_binary "$kind"
      prefix="$raw/expanded-mixed-retention-budget-$kind-diagnostic"
      "$bench" --paired-ft-integrated-batched > "$prefix.out" 2> "$prefix.err"
      test "$(rg -c '^GLYF_GEOMETRY N=' "$prefix.err")" -eq 39
    done
    ;;
  profile)
    size="${2:-10000}"
    export SOFEL_FT_INTEGRATED_PROFILE=sofel
    for kind in control trial; do
      select_binary "$kind"
      prefix="$raw/expanded-mixed-retention-budget-$kind-profile-$size"
      "$bench" --paired-ft-integrated-batched "$size" > "$prefix.out" 2> "$prefix.err" &
      run_pid=$!
      trap 'kill "$run_pid" 2>/dev/null || true' EXIT
      for attempt in {1..60}; do
        if [[ -f "$prefix.err" ]] && rg -q "^FT_INTEGRATED_PROFILE_READY N=$size side=sofel$" "$prefix.err"; then break; fi
        kill -0 "$run_pid"
        sleep 1
      done
      rg -q "^FT_INTEGRATED_PROFILE_READY N=$size side=sofel$" "$prefix.err"
      /usr/bin/sample "$run_pid" 4 1 -file "$prefix.txt" > "$prefix.sample.log" 2>&1
      kill "$run_pid" 2>/dev/null || true
      wait "$run_pid" 2>/dev/null || true
      trap - EXIT
      test -s "$prefix.txt"
    done
    ;;
  *) exit 2 ;;
esac
