#!/usr/bin/env bash
set -euo pipefail

root=$PWD
out=$RUNNER_TEMP/adr0131
base=$root/target/adr0131-base
typed=$root/target/adr0131-typed
mkdir -p "$out"
git worktree add --detach "$base" dba215802e0880bf986a173261bff4224197c9fc
git worktree add --detach "$typed" HEAD
git -C "$typed" apply "$root/.github/measure-adr0131/typed-only.patch"
for path in "$base" "$typed"; do
  mkdir -p "$path/target" "$path/bench/src/bin"
  ln -s "$root/target/bench-c" "$path/target/bench-c"
  cp bench/src/bin/adr0131-read.rs "$path/bench/src/bin/"
done
for path in "$base" "$typed" "$root"; do
  sed -i.bak -e 's/warmup: 3,/warmup: 1,/' -e 's/samples: 30,/samples: 5,/' "$path/bench/src/harness.rs"
  awk '
    /fn wanted\(&self, font: &str, item: &str\) -> bool \{/ {
      print
      print "        if let Some((wanted_font, wanted_item)) = self.filter.as_deref().and_then(|f| f.split_once(\":\")) {"
      print "            return font == wanted_font && item == wanted_item;"
      print "        }"
      next
    }
    { print }
  ' "$path/bench/src/main.rs" > "$path/bench/src/main.rs.new"
  mv "$path/bench/src/main.rs.new" "$path/bench/src/main.rs"
  grep -q 'wanted_font' "$path/bench/src/main.rs"
  cargo build --release --manifest-path "$path/bench/Cargo.toml" --bin sofel-bench --bin adr0131-read
done

{ rustc -Vv; uname -a; lscpu; git rev-parse HEAD; } > "$out/environment.txt"
cargo test --release -p sofel-read --lib --test layout > "$out/reader-tests.txt" 2>&1
printf 'side\tcase\tmeasurement\n' > "$out/timings.tsv"
cat > "$out/cases.txt" <<'CASES'
Gulzar-Regular|shaping fa-thelittleprince.txt
Gulzar-Regular|first shaping fa-thelittleprince.txt
NotoSansDuployan-Regular|shaping duployan.txt
NotoSansDuployan-Regular|first shaping duployan.txt
Roboto-Regular|shaping en-thelittleprince.txt
Roboto-Regular|first shaping en-thelittleprince.txt
Mplus1p-Regular|shaping ja-runs.txt
Mplus1p-Regular|first shaping ja-runs.txt
Mplus1p-Regular|shaping ja-runs.txt TTB
Mplus1p-Regular|first shaping ja-runs.txt TTB
CASES
round=0
for side in A B C C B A; do
  round=$((round + 1))
  case "$side" in A) path=$base;; B) path=$typed;; C) path=$root;; esac
  "$path/bench/target/release/adr0131-read" > "$out/read-$round-$side.tsv"
  cut -f1,4,5 "$out/read-$round-$side.tsv" > "$out/checksums-$round-$side.tsv"
  cmp "$out/checksums-1-A.tsv" "$out/checksums-$round-$side.tsv"
done
while IFS='|' read -r font item; do
  id=$(printf '%s' "$font-$item" | tr -c 'A-Za-z0-9' '_')
  round=0
  for side in A B C C B A; do
    round=$((round + 1))
    case "$side" in A) path=$base;; B) path=$typed;; C) path=$root;; esac
    log="$out/$id-$round-$side.log"
    "$path/bench/target/release/sofel-bench" --filter "$font:$item" --testdata "$root/target/testdata" > "$log" 2>&1
    row=$(grep -F "| $item | $font |" "$log")
    printf '%s\t%s\t%s\n' "$round-$side" "$id" "$row" >> "$out/timings.tsv"
  done
done < "$out/cases.txt"

layout=$base/crates/sofel-read/src/layout
cp "$root/.github/measure-adr0131/profile.rs" "$layout/profile_adr0131.rs"
awk '
  /^impl.*Coverage</ { kind=0 }
  /^impl.*ClassDef</ { kind=1 }
  /pub fn get\(&self, glyph: GlyphId\)/ {
    print
    printf "        let _adr0131_probe = profile_adr0131::enter(%d, self.format);\n", kind
    next
  }
  { print }
' "$layout/mod.rs" > "$layout/mod.rs.new"
mv "$layout/mod.rs.new" "$layout/mod.rs"
printf '\n#[path = "profile_adr0131.rs"]\npub mod profile_adr0131;\n' >> "$layout/mod.rs"
sed -i.bak '/let failed = report_checks/a\
    sofel_font::read::layout::profile_adr0131::report();
' "$base/bench/src/main.rs"
cargo build --release --manifest-path "$base/bench/Cargo.toml" --bin sofel-bench
for item in 'Gulzar-Regular:shaping fa-thelittleprince.txt' 'NotoSansDuployan-Regular:shaping duployan.txt'; do
  id=$(printf '%s' "$item" | tr -c 'A-Za-z0-9' '_')
  "$base/bench/target/release/sofel-bench" --once --filter "$item" --testdata "$root/target/testdata" > "$out/profile-$id.log" 2>&1
  grep 'ADR0131:' "$out/profile-$id.log"
done
