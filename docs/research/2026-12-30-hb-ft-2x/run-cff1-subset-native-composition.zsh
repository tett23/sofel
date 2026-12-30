set -euo pipefail
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
stage="$root/.worktrees/hb-ft-2x-cff1-subset-native-composition"
data="$stage/target/testdata"
unset SOFEL_0322_DUMP_DIR SOFEL_0300_G_DUMP_DIR SOFEL_ONLY SOFEL_SHARD
export SOFEL_0322_NO_HASH=1
test -x "$stage/target/composition-control"
test -x "$stage/target/composition-trial"

case "${1:-preflight}" in
  preflight)
    zsh "$root/docs/research/2026-12-30-hb-ft-2x/verify-cff1-subset-native-composition.zsh"
    for kind in control trial; do
      bench="$stage/target/composition-$kind"
      prefix="$raw/cff1-subset-native-composition-$kind"
      "$bench" --once --testdata "$data" > "$prefix-full-once.out" 2> "$prefix-full-once.err"
      "$bench" --native-verify --testdata "$data" > "$prefix-native.out" 2> "$prefix-native.err"
      test "$(wc -l < "$prefix-native.out")" -eq 15498
    done
    cmp "$raw/cff1-subset-native-composition-control-full-once.err" "$raw/cff1-subset-native-composition-trial-full-once.err"
    cmp "$raw/cff1-subset-native-composition-control-native.out" "$raw/cff1-subset-native-composition-trial-native.out"
    cmp "$raw/native-empty-glyph-zone-verify.out" "$raw/cff1-subset-native-composition-trial-native.out"
    ;;
  paired)
    test "$(wc -l < "$raw/cff1-subset-native-composition-byte-comparison.tsv")" -eq 73
    test "$(wc -l < "$raw/cff1-subset-native-composition-trial-native.out")" -eq 15498
    for rep in 1 2 3; do
      order=(control trial)
      if (( rep == 2 )); then order=(trial control); fi
      for kind in "${order[@]}"; do
        prefix="$raw/cff1-subset-native-composition-$kind-$rep"
        test ! -e "$prefix.tsv"
        printf 'rep=%s side=%s start=%s\n' "$rep" "$kind" "$(date -u '+%FT%TZ')" >> "$raw/cff1-subset-native-composition-host.log"
        uptime >> "$raw/cff1-subset-native-composition-host.log"
        SOFEL_PAIRED_MS=150 SOFEL_PAIRED="$prefix.tsv" \
          "$stage/target/composition-$kind" --testdata "$data" > "$prefix.out" 2> "$prefix.err"
        test "$(wc -l < "$prefix.tsv")" -eq 402
        printf 'rep=%s side=%s end=%s\n' "$rep" "$kind" "$(date -u '+%FT%TZ')" >> "$raw/cff1-subset-native-composition-host.log"
      done
    done
    ;;
  *) exit 2 ;;
esac
