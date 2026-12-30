set -euo pipefail
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
stage="$root/.worktrees/hb-ft-2x-cold-integrated-profile"
bench="$stage/target/release-geometry/release/sofel-diverse-char-research"
export SOFEL_ROOT="$root/.worktrees/hb-ft-2x-string-workspace"
export SOFEL_0346_GEOMETRY=1 SOFEL_0351_FRESH=1
unset SOFEL_WORKSPACE_INTERACTIVE SOFEL_FT_INTEGRATED_PROFILE SOFEL_FT_INTEGRATED_COPY
unset SOFEL_0346_VERIFY_ONLY SOFEL_0346_DIAGNOSE
test -x "$bench"

case "${1:-preflight}" in
  preflight)
    export SOFEL_0346_VERIFY_ONLY=1
    prefix="$raw/cold-integrated-profile-verification"
    "$bench" --paired-ft-integrated-batched > "$prefix.out" 2> "$prefix.err"
    test "$(rg -c '^(GLYF_GEOMETRY_VERIFY|FT_INTEGRATED_(INPUT|VERIFY)).*equal=true$' "$prefix.out")" -eq 12
    diff -u <(rg '^(GLYF_GEOMETRY_VERIFY|FT_INTEGRATED_(INPUT|VERIFY))' "$raw/probed-glyf-geometry-trial-verify.out") \
      <(rg '^(GLYF_GEOMETRY_VERIFY|FT_INTEGRATED_(INPUT|VERIFY))' "$prefix.out") > "$prefix.diff"
    ;;
  paired)
    verification="$raw/cold-integrated-profile-verification"
    test -f "$verification.diff"
    test ! -s "$verification.diff"
    for rep in 1 2 3; do
      prefix="$raw/cold-integrated-profile-paired-$rep"
      test ! -e "$prefix.out"
      printf 'rep=%s start=%s\n' "$rep" "$(date -u '+%FT%TZ')" >> "$raw/cold-integrated-profile-host.log"
      uptime >> "$raw/cold-integrated-profile-host.log"
      "$bench" --paired-ft-integrated-batched > "$prefix.out" 2> "$prefix.err"
      printf 'rep=%s end=%s\n' "$rep" "$(date -u '+%FT%TZ')" >> "$raw/cold-integrated-profile-host.log"
      test "$(rg -c '^FT_INTEGRATED_PAIR .*phase=fresh .*batch=1 ' "$prefix.out")" -eq 72
      diff -u <(rg '^(GLYF_GEOMETRY_VERIFY|FT_INTEGRATED_(INPUT|VERIFY))' "$verification.out") \
        <(rg '^(GLYF_GEOMETRY_VERIFY|FT_INTEGRATED_(INPUT|VERIFY))' "$prefix.out")
    done
    ;;
  profile)
    for size in 1000 10000; do
      for side in sofel hb_ft; do
        prefix="$raw/cold-integrated-profile-$size-$side"
        SOFEL_FT_INTEGRATED_PROFILE="$side" "$bench" --paired-ft-integrated-batched "$size" > "$prefix.out" 2> "$prefix.err" &
        run_pid=$!
        trap 'kill "$run_pid" 2>/dev/null || true' EXIT
        for attempt in {1..60}; do
          if [[ -f "$prefix.err" ]] && rg -q "^FT_INTEGRATED_PROFILE_READY N=$size side=$side$" "$prefix.err"; then break; fi
          kill -0 "$run_pid"
          sleep 1
        done
        rg -q "^FT_INTEGRATED_PROFILE_READY N=$size side=$side$" "$prefix.err"
        /usr/bin/sample "$run_pid" 4 1 -file "$prefix.txt" > "$prefix.sample.log" 2>&1
        kill "$run_pid" 2>/dev/null || true
        wait "$run_pid" 2>/dev/null || true
        trap - EXIT
        test -s "$prefix.txt"
      done
    done
    ;;
  *) exit 2 ;;
esac
