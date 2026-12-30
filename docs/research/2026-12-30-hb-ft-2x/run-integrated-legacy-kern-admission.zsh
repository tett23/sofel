set -euo pipefail
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
stage="$root/.worktrees/hb-ft-2x-integrated-legacy-kern-admission"
bench="$stage/target/release-geometry/release/sofel-diverse-char-research"
export SOFEL_ROOT="$root/.worktrees/hb-ft-2x-string-workspace"
export SOFEL_0346_GEOMETRY=1 SOFEL_0355_MIXED=1 SOFEL_0355_RETAIN_CFF1=1
unset SOFEL_WORKSPACE_INTERACTIVE SOFEL_FT_INTEGRATED_PROFILE SOFEL_FT_INTEGRATED_COPY
unset SOFEL_0346_VERIFY_ONLY SOFEL_0351_FRESH SOFEL_0346_DIAGNOSE SOFEL_0352_CFF_ONLY SOFEL_0358_KERN
test -x "$bench"

select_binary() {
  unset SOFEL_0358_KERN
  if [[ "$1" == trial ]]; then export SOFEL_0358_KERN=1; fi
}

manifest() {
  rg '^(CFF_INTEGRATED_CANDIDATE|KERN_INTEGRATED_CANDIDATE|FT_INTEGRATED_(INPUT|VERIFY)|GLYF_GEOMETRY_VERIFY)' "$1"
}

case "${1:-paired}" in
  paired)
    test "$(rg -c '^FT_INTEGRATED_VERIFY.*equal=true$' "$raw/integrated-legacy-kern-admission-control-verify.out")" -eq 6
    test "$(rg -c '^FT_INTEGRATED_VERIFY.*equal=true$' "$raw/integrated-legacy-kern-admission-trial-verify.out")" -eq 6
    for rep in 1 2 3; do
      order=(control trial)
      if (( rep == 2 )); then order=(trial control); fi
      for kind in "${order[@]}"; do
        select_binary "$kind"
        prefix="$raw/integrated-legacy-kern-admission-$kind-$rep"
        test ! -e "$prefix.out"
        printf 'rep=%s side=%s start=%s\n' "$rep" "$kind" "$(date -u '+%FT%TZ')" >> "$raw/integrated-legacy-kern-admission-host.log"
        uptime >> "$raw/integrated-legacy-kern-admission-host.log"
        "$bench" --paired-ft-integrated-batched > "$prefix.out" 2> "$prefix.err"
        printf 'rep=%s side=%s end=%s\n' "$rep" "$kind" "$(date -u '+%FT%TZ')" >> "$raw/integrated-legacy-kern-admission-host.log"
        test "$(rg -c '^FT_INTEGRATED_PAIR' "$prefix.out")" -eq 78
        diff -u <(manifest "$raw/integrated-legacy-kern-admission-$kind-verify.out") <(manifest "$prefix.out")
      done
    done
    ;;
  profile)
    size="${2:-10000}"
    export SOFEL_FT_INTEGRATED_PROFILE=sofel
    for kind in control trial; do
      select_binary "$kind"
      prefix="$raw/integrated-legacy-kern-admission-$kind-profile-$size"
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
