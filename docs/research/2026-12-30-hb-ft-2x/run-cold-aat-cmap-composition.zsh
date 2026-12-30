set -euo pipefail
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
control="$root/.worktrees/hb-ft-2x-cold-integrated-profile/target/release-geometry/release/sofel-diverse-char-research"
trial="$root/.worktrees/hb-ft-2x-cold-aat-cmap-composition/target/release-geometry/release/sofel-diverse-char-research"
export SOFEL_ROOT="$root/.worktrees/hb-ft-2x-string-workspace"
export SOFEL_0346_GEOMETRY=1 SOFEL_0351_FRESH=1
unset SOFEL_WORKSPACE_INTERACTIVE SOFEL_0346_VERIFY_ONLY SOFEL_0346_DIAGNOSE
unset SOFEL_FT_INTEGRATED_PROFILE SOFEL_0352_CFF_ONLY SOFEL_0355_MIXED SOFEL_0358_KERN

select_variant() {
  bench="$control"
  if [[ "$1" == trial ]]; then bench="$trial"; fi
  test -x "$bench"
}

verify_lines() {
  rg '^(GLYF_GEOMETRY_VERIFY|FT_INTEGRATED_(INPUT|VERIFY))' "$1"
}

case "${1:-preflight}" in
  preflight)
    export SOFEL_0346_VERIFY_ONLY=1
    for kind in control trial; do
      select_variant "$kind"
      prefix="$raw/cold-aat-cmap-composition-$kind-verify"
      "$bench" --paired-ft-integrated-batched > "$prefix.out" 2> "$prefix.err"
      test "$(rg -c '^(GLYF_GEOMETRY_VERIFY|FT_INTEGRATED_(INPUT|VERIFY)).*equal=true$' "$prefix.out")" -eq 12
    done
    diff -u <(verify_lines "$raw/cold-aat-cmap-composition-control-verify.out") \
      <(verify_lines "$raw/cold-aat-cmap-composition-trial-verify.out") > "$raw/cold-aat-cmap-composition-verify.diff"
    ;;
  paired)
    test -f "$raw/cold-aat-cmap-composition-verify.diff"
    test ! -s "$raw/cold-aat-cmap-composition-verify.diff"
    for rep in 1 2 3; do
      order=(control trial)
      if (( rep == 2 )); then order=(trial control); fi
      for kind in "${order[@]}"; do
        select_variant "$kind"
        prefix="$raw/cold-aat-cmap-composition-$kind-$rep"
        test ! -e "$prefix.out"
        printf 'rep=%s side=%s start=%s\n' "$rep" "$kind" "$(date -u '+%FT%TZ')" >> "$raw/cold-aat-cmap-composition-host.log"
        uptime >> "$raw/cold-aat-cmap-composition-host.log"
        "$bench" --paired-ft-integrated-batched > "$prefix.out" 2> "$prefix.err"
        printf 'rep=%s side=%s end=%s\n' "$rep" "$kind" "$(date -u '+%FT%TZ')" >> "$raw/cold-aat-cmap-composition-host.log"
        test "$(rg -c '^FT_INTEGRATED_PAIR .*phase=fresh .*batch=1 ' "$prefix.out")" -eq 72
        diff -u <(verify_lines "$raw/cold-aat-cmap-composition-control-verify.out") <(verify_lines "$prefix.out")
      done
    done
    ;;
  profile)
    export SOFEL_FT_INTEGRATED_PROFILE=sofel
    for kind in control trial; do
      select_variant "$kind"
      prefix="$raw/cold-aat-cmap-composition-$kind-profile-1000"
      "$bench" --paired-ft-integrated-batched 1000 > "$prefix.out" 2> "$prefix.err" &
      run_pid=$!
      trap 'kill "$run_pid" 2>/dev/null || true' EXIT
      for attempt in {1..80}; do
        if [[ -f "$prefix.err" ]] && rg -q '^FT_INTEGRATED_PROFILE_READY N=1000 side=sofel$' "$prefix.err"; then break; fi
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
