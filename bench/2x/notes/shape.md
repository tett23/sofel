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

## 案 4b: グリフごとの規則の一覧と、片側の隣による絞り込み (Rules)
- 狙い: 案 4a の三つ組をやめ、(lookup, グリフ) の規則の一覧と、(一覧, 前か次のグリフ) の 64 ビットのマスクに分ける。
- 変えた所: layout/rules.rs (新規)、layout/apply.rs (`apply_by_rules`、`apply_units`、`around`)、sofel-read の `RuleSets::value_width`・`LigatureSet::data`。
- 一度目 (b5、`shape5-cmp.txt`): Amiri 0.57、balinese 0.22、hi-words 0.96 に改善したが、Gulzar words 5.92・little 5.69、Nastaliq words 2.91 に悪化。
- 原因 (数を数えた): 上限 64K 単位を溢れて全消去を繰り返した。Gulzar fa-words 1 周で消去 906 回、一覧の作り直し 425,620 回 (46.0M 単位)、マスク 716,590 回。
- 直し: 中身が同じ一覧を lookup ごとに共有し、マスクの鍵を一覧にした。Gulzar fa-words は全単位が 63,833 に収まり消去 0 回、作り直し 11,434 回・56,871 回 (2 周目以降)。残る外れは直接写像の衝突なので、表 (layout/slots.rs) を 2 択にした。

## 案 5: Buffer の Box 化、配列の使い回し、非 ASCII の cmap の表
- UnicodeBuffer と GlyphBuffer の間で約 800 B の構造体を写すのをやめ、`clear` で 0 埋めし直していた列を残して使う範囲だけ消す (buffer.rs `room`、`grow`、`wipe`)。normalize.rs の cmap の表は呼び出しをまたいで残す。

## 案 6: ペアの一走り (apply_known_pairs)、送り幅の一括 (h_advances)、propagate_flags の近道
- 狙い: Roboto little のプロファイルで `advance_to_next_match` 20.5%、送り幅 7.4%、`collect_present` 11%。

## 案 7: 印の位置の表 (apply_marks)
- 狙い: MarkBase、MarkLig、MarkMark の解析とアンカーの計算を (lookup, 印, 相手, 成分) で引く。

## 案 8: 初回の短い run では後の run のための表を作らない (WARM_RUN = 128)
- 狙い: first shaping en-thelittleprince の 52.6% が `ensure_lazy_lookup_accel` (compute_pos_digest_second 31.2%)、Amiri の first では 18.7%。
- あわせて、計画の構築で機能の一覧を段ごとに複製するのをやめ、BTreeMap を整列した配列に替えた (layout/map.rs、layout/mod.rs `features_map`)。Amiri の first で `new_from_layout` の解放が 8.2% (2803 標本中 230) あった。

### b6 の計測 (案 4b の直し + 6 + 7 + 8、コミット d815e9a8、`shape6-cmp.txt`、`../out/shape6.tsv`)
- lto 比の幾何平均 0.782 (b5 は 0.926)。43 項目、LTO fat、負荷 300〜550 の中で相手と対にして測った。
- HB 比で 0.50 以下: balinese 0.19、Roboto en-words first 0.33、Gulzar words first 0.49、amstelvar first 0.26、devanagari first 0.09、Nastaliq first 0.05/0.07。
- shaping の HB 比 (b5 → b6): Gulzar words 5.92 → 2.95、little 5.69 → 4.03、Nastaliq words 2.91 → 1.11、little 2.06 → 1.19、arabic 1.95 → 1.23、hebrew 1.80 → 1.34、Roboto little 0.82 → 0.58、react-dom 0.83 → 0.60、wght=500 0.71 → 0.61、Amiri 0.57 → 0.61。
- first の HB 比 (b5 → b6): Roboto little 2.00 → 0.81、Amiri 3.10 → 1.81、Gulzar little 1.85 → 0.90、Nastaliq・balinese・source-han はほぼ同じ。
- 採否: 採用。ただし案 8 (warm) が [ADR 0247](../../../docs/adr/0247-eliminate-per-line-shape-buffer-and-font-allocations.md) の「温めた後の短い行は確保 0 回」を破った (`short variable line "a" allocated: 8 回、5008 B、最大 4096 B`、test6.log:1373)。冷たい初回に表の場所だけを取る (`reserve`) ことで直す (b8)。
- Gulzar が悪い理由: 1 グリフ当たりの lookup の試行の数。プロファイルは apply_by_rules 23%、apply_forward 11%、iter_next 9.5% で、一つの重い所が無い。

## 案 9: 規則の読み方の控え、lookup の位置を bit の数で引く、直前の部分表の控え、Indic の子音の位置の控え、母音の制約の早い見切り
- 変えた所: layout/apply.rs (`rule_match`・`read_rule_match`、`apply_present`、`kept_glyph`、`parsed`)、layout/rules.rs (`List::shift`)、shapers/indic.rs (`update_consonant_positions`)、shapers/vowel_constraints.rs、utf.rs。
- b7 の計測 (`../out/shape7.tsv`、LTO): b6 比の幾何平均 0.990、命令数はどの項目も増えず 0.94〜1.01。HB 比: Nastaliq little 1.19 → 1.06、Roboto little 0.58 → 0.55、source-serif 0.99 → 0.92。採用 (効きは小さい)。b6 は `--once --filter shaping` が rc=0。

## 案 10: 長い一覧 (65 単位以上) のマスクを 1 単位 1 ビットにする
- 狙い: 計数の写し (`target/snap2`、`examples/cnt.rs`) で Gulzar fa-words 1 周 = 69,069 グリフ、apply_by_rules 689,352 回、**試した単位 29,028,423** (うち部分表まるごと 6,691,494)、掛かったのは 191,243。Nastaliq は 384,485 回に対し 501,543 単位。案 4b は一覧を 64 個の束に分けて 1 ビットにするので、長い一覧では束の中の全部を試していた。
- 変えた所: layout/rules.rs (`Mask`、`word`、`wide`、`add_mask`)、layout/apply.rs (`apply_units`)。上限 `MAX_WIDE` 512K 語 (4 MiB)。

## 案 11: 短い初回 (8 グリフ以下) で、どのグリフからも始まらない lookup を先に外す (`starts_somewhere`)
- 狙い: first balinese は apply_raw_lookup_at が 57% (部分表をグリフごとに読み直す)、sanitize が 28%。後者は検査なので触らない。

## 案 12: 横の位置もずらすペア (右から左の字送り) を PairCache に入れる
- 変えた所: layout/pair_cache.rs (`PairResult::shift`)、layout/gpos.rs (`is_simple_pair`)、layout/apply.rs (`apply_pairs`、`apply_known_pairs`)。

### 案 10〜12 の計測
- 案 10 だけ (b8、`../out/shape8.tsv`): b7 比 1.003 で**効かなかった**。Gulzar words は命令 1.05 倍、Duployan 1.10 倍。数え直すと、試した単位は 29.0M → 28.1M しか減らず、うち 21.4M は両隣がクラスとして実際に合う連鎖の規則、6.6M は GSUB lookup 90 (3,625 部分表)・56 (548 部分表) の逆向き連鎖 (`../notes/lookups.py`) だった。束の粗さが原因という見立ては外れ。ただし案 13 の土台なので残した。
- 案 11 + 12 (b9、`../out/shape9.tsv`): b7 比 0.958、lto 比 0.741。hebrew 1.37 → 1.00、devanagari first 命令 0.73 倍、khmer first 1.18 → 0.97、hebrew first 1.03 → 0.76、source-han first 1.73 → 1.50。採用。

## 案 13: 長い一覧では二つ先の隣も見る
- 変えた所: layout/rules.rs (`Side` に深さ)、layout/apply.rs (`around::<DEEP>`、`on_side`)。
- Gulzar の連鎖の規則の試行 21.4M → 3.7M。b10 (`../out/shape10.tsv`): Gulzar words 3.13 → 1.40 (b9 比 0.45)、Duployan 1.11 → 1.07、Nastaliq 1.05 → 1.03。採用。

## 案 14: 逆向き連鎖 (GSUB type 8) も両隣で絞る。二つ先を見るのは 17 単位以上の一覧から
- 変えた所: layout/rules.rs (`Subtable::Reverse`)、layout/apply.rs (`rules_subtable`、`apply_by_rules`)。
- b11 の計測 (`../out/shape11.tsv`、`shape11-cmp.txt`): lto 比の幾何平均 0.694。b9 比で Gulzar little 0.16 倍 (HB 比 4.12 → 0.68)、words 0.20 倍 (3.13 → 0.62)。採用。`--once --filter shaping` rc=0、test rc=0 (1012 件)、clippy rc=0、check-deps rc=0、gen-unicode 34 件合格。

## 案 15: 短い並びの回転を memmove なしで行う
- 狙い: khmer の自分の時間の 15.8% が memmove で、その多くが `khmer::reorder` の `rotate_right` (長さ数個を 1〜2 回す) から。
- 変えた所: buffer.rs (`rotate_right`、`rotate_left`)。

## 0.50 に届いていない項目と、その理由 (b11 の時点)
根拠は b11 までのプロファイル。「推測」と書いた所は計測で確かめていない。
- extra/arabic・hebrew・source-serif・amstelvar の shaping (1.27〜0.99): 1 回の呼び出しが短く、平ら。最上位でも `apply_forward` 9〜24%、memset 4% で、消せば半分になる一か所が無い。固定費 (バッファの用意、lookup ごとの出入り) が占めるという見立ては推測。
- extra/khmer (1.05)・devanagari (1.21): khmer は memmove 15.8% (案 15 で対処)、`apply_forward` 9.6%、`apply_map` 8.8%、`into_glyph_buffer` 7.5%。devanagari は `apply_map` 18.0% が最上位。
- 縦書き (Mplus TTB 1.02、source-han TTB 1.14): `v_origin` 17%。extents は呼び出し側の `dyn Fn` で、同じ関数かを確かめられないため、呼び出しをまたぐ表にできない。公開 API を足せば変えられるが、比較の条件が変わるので試していない。
- Roboto little (0.56): ペア 17%、`shape_core` 11.7%、`collect_present` 9%。checksum 14.5% は bench の側で、両者に入る。
- first Amiri: b12 で項目ごとに分けて採り直すと、sanitize の `assess` 12〜13%、`build_lazy_*` 30〜32% (いずれも包括)。検査を除いても 1.98 は 0.50 に遠く、控えを作る費用が一番大きい。以前の記録の `assess` 20% は書体を分けずに採った値の可能性がある。
- first balinese (1.62): `assess` 28% (検査なので削らない)、控えを作らない経路の lookup 57%。
- first Gulzar little (0.93): **内訳は採れていない**。計測の前の `first_difference` (一致の確かめ) が 30 秒を超えて続き、計測の本体の標本が無い。理由は未確認。
- first Nastaliq little は達成済み (0.08) だが、内訳は `assess` 49.1%。

### 案 15 の計測 (b11 と b12 を続けて採った `../out/r11.tsv`、`r12.tsv`)
- 命令数: khmer 0.96、hebrew 0.96、myanmar 0.97、devanagari 0.99、balinese 1.00。サイクル: khmer 0.84、hebrew 0.92、devanagari 0.80、myanmar 1.09、balinese 0.99。
- 負荷 500 前後で採ったため、命令数が変わらない項目でもサイクルが 0.74〜1.19 倍に揺れた。サイクルの差は効果の証拠にせず、命令数の 3〜4% 減を根拠に採用した。

### b12 の全項目 (`../out/shape12.tsv`、`shape12-cmp.txt`)
- lto 比 0.712 (44 項目)、b11 比 1.035。b11 比の命令数は全項目で 0.96〜1.01 倍なので、サイクルの差は負荷 (450〜530) の揺れとみる (推測)。first Amiri は命令 1.01 倍でサイクル 1.38 倍、HB 比は 1.98 と 2.71 に割れた。静かなときの測り直しが要る。
- `--once --filter 'shaping|Unicode'` rc=0、4 クレートの test rc=0、clippy rc=0、check-deps rc=0。
