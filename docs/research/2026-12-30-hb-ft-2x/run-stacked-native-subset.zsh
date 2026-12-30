set -euo pipefail
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
stage="$root/.worktrees/hb-ft-2x-stacked-native-subset"
testdata="$stage/target/testdata"
subset_filter='subset (|subset prepared |subset unicode range |preprocess'
cd "$stage"

verify() {
  local kind=$1
  local bench="$stage/target/stacked-$kind"
  local prefix="$raw/stacked-native-subset-$kind"
  "$bench" --once --testdata "$testdata" > "$prefix-once.out" 2> "$prefix-once.err"
  "$bench" --native-verify --testdata "$testdata" > "$prefix-native.out" 2> "$prefix-native.err"
  mkdir -p "$stage/target/stacked-dump-$kind"
  SOFEL_0300_G_DUMP_DIR="$stage/target/stacked-dump-$kind" \
    "$bench" --once --filter "$subset_filter" --testdata "$testdata" \
    > "$prefix-subset.out" 2> "$prefix-subset.err"
}

if [[ "${1:-}" == verify-control ]]; then
  verify control
  exit
fi

if [[ "${1:-}" == verify ]]; then
  if [[ ! -s "$raw/stacked-native-subset-control-native.out" ]]; then verify control; fi
  verify trial
  cmp "$raw/stacked-native-subset-control-once.out" "$raw/stacked-native-subset-trial-once.out"
  cmp "$raw/stacked-native-subset-control-once.err" "$raw/stacked-native-subset-trial-once.err"
  cmp "$raw/stacked-native-subset-control-native.out" "$raw/stacked-native-subset-trial-native.out"
  cmp "$raw/native-empty-glyph-zone-verify.out" "$raw/stacked-native-subset-trial-native.out"
  python3 - "$stage/target" <<'PY' > "$raw/stacked-native-subset-output-check.tsv"
import sys
from pathlib import Path
target = Path(sys.argv[1])
control = target / "stacked-dump-control"
trial = target / "stacked-dump-trial"
names = sorted(p.name for p in control.iterdir())
assert names == sorted(p.name for p in trial.iterdir())
assert len(names) == 75
nonempty = 0
for name in names:
    a, b = (control / name).read_bytes(), (trial / name).read_bytes()
    assert a == b, name
    nonempty += bool(a)
    print(name, len(a), "equal", sep="\t")
assert nonempty == 72
PY
  exit
fi

test -s "$raw/stacked-native-subset-output-check.tsv"
for rep in 1 2 3; do
  order=(control trial)
  if (( rep == 2 )); then order=(trial control); fi
  for kind in "${order[@]}"; do
    prefix="$raw/stacked-native-subset-$kind-$rep"
    test ! -e "$prefix.tsv"
    printf 'rep=%s flavor=%s ' "$rep" "$kind" >> "$raw/stacked-native-subset-host-load.log"
    uptime >> "$raw/stacked-native-subset-host-load.log"
    SOFEL_PAIRED_MS=150 SOFEL_PAIRED="$prefix.tsv" \
      "$stage/target/stacked-$kind" --testdata "$testdata" \
      > "$prefix.out" 2> "$prefix.err"
  done
done
