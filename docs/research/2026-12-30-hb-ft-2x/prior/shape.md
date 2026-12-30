# shape の試行の記録

計測は LTO fat + codegen-units=1 (`target/lto`)、`run.sh` (対の計測)。比は sofel ÷ HarfBuzz のサイクル。Mac は load 200 台で動いており、サイクルは ±10% ほど揺れる。命令数を併せて見る。

## 案 1: 無視グリフの連なりを飛ぶリンク (SkipLinks)
- 狙い: Duployan の `ApplyContext::iter_prev` (sofel 側の約 75%) が、mark filtering set で無視するグリフを毎回一つずつ戻る。
- 変えた所: crates/sofel-shape/src/layout/skip_links.rs (新規)、buffer.rs (`skip_links`、`move_to`、`shift_forward`、`sync`)、layout/apply.rs (`iter_prev`、`iter_next_slow`)。
- 効果 (../out/lto.tsv → ../out/shape1.tsv): Duployan shaping サイクル 0.73 倍・命令 0.57 倍 (HB 比 1.63 → 1.10)、first shaping 0.66 倍・0.57 倍。ほかの項目の命令数は 1.00〜1.08 倍で、少し増えた。
- 採否: 採用 (後の案で増えた分を取り返す)。

注意: 案 1〜4 の生の表 (`../out/shape1.tsv`〜`shape3.tsv`) は 12-30 の再起動で消えた。下の数値は消える前に読み取ったもの。

## 案 2: グリフから始まりうる lookup の表 (GlyphLookups、Candidates)
- 狙い: lookup ごとに全グリフを走査して coverage を引く費用を、グリフ→始まりうる lookup のビット列で省く。グリフを覆う subtable だけを試す。
- 変えた所: layout/glyph_lookups.rs (新規)、layout/apply.rs (`collect_present`、`load_column`、`note_glyph`、`apply_present`、`advance_to_next_match`)、map.rs (`lookup_bits`)、buffer.rs (`LazyLayoutCache`、`clean_tail`、`broke`)。
- 効果は案 3、Unicode の表と合わせて測った (下)。
- 直した誤り: Indic の並べ替えの pause が false を返しても列が古くなり、hi-words で 154/10000 行が HB と食い違った。pause の後は列を必ず読み直す。

## 案 3: ペア位置決めの結果の表 (PairCache)
- 狙い: 値だけのペア (デバイス表なし) の結果を (lookup, 左, 右) で引く。
- 変えた所: layout/pair_cache.rs (新規)、layout/apply.rs (`apply_pairs`、`pairs_are_kept`)、layout/gpos.rs (`is_simple_pair`)。

## Unicode の性質を一つの表に
- 狙い: gc、ccc、sc、bmg を一度の表引きで得る。
- 変えた所: tools/gen-unicode/src/main.rs、emit.rs、crates/sofel-unicode/src/lib.rs (`Props`、`props_of`)、tables.rs (再生成)。
- 効果: Unicode properties の HB 比 0.57 → 0.26 (サイクル 0.46 倍、命令 0.51 倍)。採用。

### 案 1+2+3+Unicode の計測 (lto 比の幾何平均 0.930、HB 比)
Roboto little 1.26→0.83、en-words 1.34→1.04、SourceSerif react-dom 1.30→0.80、wght=500 1.17→0.79、Amiri 1.37→0.95、hi-words 1.80→1.38、Nastaliq words 1.90、Gulzar words 1.03、Mplus 1.31。first shaping はほぼ不変。採用。

## 案 4a: 前後のグリフの組で規則の有無を覚える (Neighbors) — 不採用
- 狙い: 文脈 lookup を (前, 今, 次) の三つ組をキーに「掛からない」と覚えて飛ばす。
- 効果: 案 1+2+3 比の幾何平均 0.955 だが、Gulzar words は命令 1.58 倍、HB 比 1.03 → 1.63 に悪化。
- だめだった理由: 三つ組の種類が多く、表を外すたびに計算し直した (プロファイルで `first_possible`、chain、context、`RuleSet::get` が上位)。
- 差分: `shape-neighbors.rs.txt` (コミット f2f6f876 にもある)。

## bench の変更
- bench/src/paired.rs: `SOFEL_ONLY` があると相手側を回さない (プロファイル用。計測には使わない)。繰り返し回数は 3 回の最短から決める (color と同じ形)。相手と自分の両方に同じく当たる。
