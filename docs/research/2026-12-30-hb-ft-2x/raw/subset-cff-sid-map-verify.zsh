#!/bin/zsh
set -euo pipefail
root=/Users/tett23/repositories/src/github.com/tett23/sofel
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
data=$root/.worktrees/hb-ft-2x-subset-output-scope-trial/target/testdata
base=/private/tmp/sofel-0322-trial-outputs
trial=/private/tmp/sofel-0332-sid-map-outputs
[[ -d $base && ! -e $trial ]] || exit 2
mkdir $trial
filter='subset (|subset prepared |subset unicode range |preprocess'
env SOFEL_0322_NO_HASH=1 SOFEL_0322_DUMP_DIR=$trial /private/tmp/sofel-0332-sid-map --once --filter "$filter" --testdata $data > $raw/subset-cff-sid-map-once.out 2> $raw/subset-cff-sid-map-once.err
table=$raw/subset-cff-sid-map-byte-comparison.tsv
print 'item\tbase_sofel_bytes\ttrial_sofel_bytes\ttrial_hb_bytes\tsofel_equal\ttrial_hb_equal\thb_base_equal' > $table
count=0
mismatches=0
for old in $base/*__sofel; do
  key=${old:t}
  key=${key%__sofel}
  new=$trial/${key}__sofel
  hb=$trial/${key}__hb
  old_hb=$base/${key}__hb
  [[ -f $new && -f $hb && -f $old_hb ]] || { print -u2 "Missing $key"; exit 1; }
  result=()
  for pair in "$old $new" "$new $hb" "$old_hb $hb"; do
    parts=($=pair)
    if cmp -s $parts[1] $parts[2]; then
      result+=(same)
    else
      result+=(DIFF)
      mismatches=$((mismatches + 1))
    fi
  done
  sizes=($(stat -f%z $old $new $hb))
  print "$key\t$sizes[1]\t$sizes[2]\t$sizes[3]\t$result[1]\t$result[2]\t$result[3]" >> $table
  count=$((count + 1))
done
print "items=$count comparisons=$(( count * 3 )) mismatches=$mismatches"
[[ $count -eq 72 && $mismatches -eq 0 ]]
