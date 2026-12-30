set -euo pipefail
root=/Users/tett23/repositories/src/github.com/tett23/sofel
cd "$root/.worktrees/hb-ft-2x-subset-table-bulk"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
filter='subset (|subset prepared |subset unicode range |preprocess'
for number in 1 2 3; do
  order=(control trial)
  if (( number == 2 )); then order=(trial control); fi
  for route in "${order[@]}"; do
    log="$raw/subset-table-bulk-$route-helper-$number"
    if [[ -e "$log.tsv" ]]; then
      print -u2 "Existing result $log.tsv"
      exit 1
    fi
    env SOFEL_PAIRED="$log.tsv" SOFEL_PAIRED_MS=150 "/private/tmp/sofel-0315-$route-helper" --filter "$filter" --testdata target/testdata > "$log.out" 2> "$log.err"
    python3 - "$log.tsv" <<'PY'
import sys
from pathlib import Path
rows = [line.split('\t') for line in Path(sys.argv[1]).read_text().splitlines()]
prefix = ('subset (', 'subset prepared ', 'subset unicode range ', 'preprocess')
assert len(rows) == 75, (sys.argv[1], len(rows))
assert all(len(row) >= 2 and row[1].startswith(prefix) for row in rows)
print(sys.argv[1], 'rows=75', 'prefix=ok')
PY
  done
done
