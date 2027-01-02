# ADR 0499: 分解写像ゼロ範囲判定、後尾限定列無効化、最終出力限定逆順、照合境界前絞り、および指示文字シェーパ走査削減

Status: accepted-pending
Date: 2027-01-02
Tags: shape, performance

## 文脈

以下の本文と表では、次の略語を用いる。
`cyc_d` はベースライン `bfcb83be` ([root ADR 0498](0498-chain-fmt3-raw-prefilter-hit-mask-bsearch-load-word-and-packed-bounds.md)) に対する `sofel` の `CPU` (Central Processing Unit) サイクル比である。
`ins_d` は同じく `bfcb83be` に対する `sofel` の命令数比である。
`HB` は比較対象の HarfBuzz 15.1.0 を指す。
`cyc/HB` と `ins/HB` は `HB` に対するサイクル比と命令数比である。
`ALL` は全 43 項目の幾何平均、`WARM` は初回以外のウォーム整形 22 項目、`COLD` は `first shaping` で始まるコールド整形 21 項目、`tlp` は入力テキスト `fa-thelittleprince.txt` を指す。
`GSUB` と `GPOS` は OpenType の Glyph Substitution Table と Glyph Positioning Table、`GDEF` は Glyph Definition Table、`SoA` は Structure of Arrays、`RTL` は Right-to-Left、`ZWJ` は Zero Width Joiner (`U+200D`)、`ZWNJ` は Zero Width Non-Joiner (`U+200C`)、`VS` は Variation Selector、`API` (Application Programming Interface) は公開インタフェース、`ABI` (Application Binary Interface) は C バイナリインタフェースである。

`bfcb83be` の時点で、コールド整形全 21 項目はすべて `cyc/HB <= 0.50` かつ `ins/HB <= 0.50` を満たしていたが、`WARM` の 8 項目 (`hi-words.txt`、`extra/hebrew`、`extra/myanmar`、`Urdu fa-words`、`extra/khmer`、`Urdu tlp`、`extra/devanagari`、および `extra/arabic`) がなお `cyc/HB > 0.50` に残っていた。
そこで、`hi-words.txt`、`extra/hebrew`、および `extra/myanmar` の削減を主軸に、正規化判定、`SoA` 列キャッシュ管理、最終 `RTL` 逆順、文脈照合ループ、および Myanmar と Indic の再配列走査を見直す `AA1` から `AA8` (`AA4b` を含む 9 実験) を設計し、`bfcb83be` と個別にペア計測して採否を決めることにした。

## 調査した事項

`bfcb83be` のソースコードを調査したところ、文字スクリプトとウォーム経路をまたぐ冗長処理が複数見つかった。
第一に、`crates/sofel-shape/src/normalize.rs` の `may_decompose_for_plan` は Khmer の 5 文字例外を除くと直ちに `sofel_unicode::decompose` を呼び出しており、ヘブライ文字、アラビア文字、デーヴァナーガリー文字、およびミャンマー文字の大半を含む分解写像が空である連続範囲でも Unicode テーブル検索を行っていた。

第二に、`crates/sofel-shape/src/layout/apply.rs` の `advance_to_next_match` は `clean == len` のときでも先行して `lc.glyph_lookups.get(c.table)` を呼び出し、また `crates/sofel-shape/src/buffer.rs` の `make_room_for`、`shift_forward`、`replace_glyphs`、および `delete_glyph` と `apply.rs` の置換箇所 (`set_glyph_class` と `prepare_sequence_component_props`) は `have_output` 状態の `GSUB` 中に後尾 (`clean_tail..len`) が動かない置換でも即座に `lc.column_word = usize::MAX` を書き込んで再利用を打ち切っていた。

第三に、`crates/sofel-shape/src/shape.rs` の最終段 (`position` 末尾と `fallback_with_font` 末尾) で `Buffer::reverse` が `ShapedBuffer` から一切読まれない `glyph_props`、`unicode_props`、`syllables`、および `cold` まで含めて全 8 列を逆順にしていた。
ただし、`position` の後段で `substitute_post` が有効になる場合は、`deal_with_variation_selectors` と `hide_default_ignorables` が `unicode_props` を読み取り、アラビア文字の伸縮記号処理 (`apply_stch`) が `cold.shaper_aux` と `unicode_props` を読み取る点を確認した。

第四に、`match_input_props0_zero_lig`、`match_input_props0_lig`、および `match_lookahead_props0_with` はループ内で毎回 `next >= syl_limit` を判定し、`match_lookahead` は `start >= c.buffer.len` でも先に `iter_reset` の音節走査を走らせており、さらに一般照合 (`match_input_general_with`、`match_backtrack_general_with`、`match_lookahead_general_with`) は一致判定の前に `may_skip_kept` を呼んで `unicode_props` と `glyph_props` を読み込んでいた。

第五に、`crates/sofel-shape/src/shapers/myanmar.rs` の `initial_reordering_consonant_syllable` は位置単調時や `PRE_M` が 1 個以下のときにも無条件で `buffer.sort` と `PRE_M` 逆順準備を実行しており、`crates/sofel-shape/src/shapers/indic.rs` の `initial_reordering_consonant_syllable` は `update_consonant_positions_range` が走らず `H + ZWJ` も無い単一子音音節で末尾からの逆向き走査を繰り返していた。

## 決定

全 9 実験を `bfcb83be` と個別にペア計測 (`SOFEL_PAIRED_MS=250`、`--filter "shaping"`、43 項目) した結果、**`AA1`、`AA2`、`AA3`、`AA6`、および `AA8`** の 5 群を採用し、命令数が増加して退行した **`AA4`、`AA4b`、`AA5`、および `AA7`** の 4 群は破棄して元に戻した。

### 採用した最適化

1. **`AA1` (`normalize.rs` の分解写像ゼロ連続範囲による早期復帰)**:
   `crates/sofel-shape/src/normalize.rs` の `may_decompose_for_plan` で Khmer の 5 例外 (`0x17BE`、`0x17BF`、`0x17C0`、`0x17C4`、`0x17C5`) の後かつ `sofel_unicode::decompose(cp)` の前に、分解写像を持たない 6 つの連続範囲 (`0x04FA..=0x0621`、`0x0627..=0x06BF`、`0x06D4..=0x0928`、`0x0960..=0x097F`、`0x0FBA..=0x1025`、および `0x1027..=0x1B05`) で即座に `false` を返す。
2. **`AA2` (`glyph_lookups` 参照遅延と `column_tail_only` による後尾キャッシュ延命)**:
   `crates/sofel-shape/src/layout/apply.rs` の `advance_to_next_match` で `lc.glyph_lookups.get(c.table)` を `clean != len` (または `lc.column_tail_only`) 分岐の内側へ移す。
   あわせて、`crates/sofel-shape/src/buffer.rs` に `LazyLayoutCache::column_tail_only` を追加し、`make_room_for`、`shift_forward`、`replace_glyphs`、`delete_glyph`、および `apply.rs` の `set_glyph_class` と `prepare_sequence_component_props` が `have_output` の `GSUB` 中に即座に `column_word = usize::MAX` とせず `column_tail_only = true` を立てる。
   `advance_to_next_match` の `clean != len` (または `lc.column_tail_only`) 分岐では `clean_tail` に残った後尾列 `clean_col` に対して `position(s, bit)` を使い、解除は `collect_present`、`load_column`、`sync_with_links`、`sync_with_links_slow`、`apply_present_inner`、`pause` の `reordered` 検出時、および後向き `apply_string` の各境界で `column_word` を無効化して `column_tail_only = false` に戻す。
3. **`AA3` (最終出力段専用の `Buffer::reverse_output`)**:
   `crates/sofel-shape/src/buffer.rs` に `SoaColumns::reverse_output` (`codepoints`、`masks`、および `clusters` の 3 列) と `Buffer::reverse_output` (`SoaColumns::reverse_output` に加えて `have_positions` が真のときに `pos.v` を逆順にする) を追加する。
   `crates/sofel-shape/src/shape.rs` の中間段にある `reverse` は維持しつつ、最終出力の 2 箇所 (`position` 末尾と `fallback_with_font` 末尾) で `reverse_output` を使う。
   ただし、`position` 末尾では直後に `substitute_post` が `unicode_props` または `cold.shaper_aux` を読む条件 (`scratch::HAS_VARIATION_SELECTOR_FALLBACK`、`scratch::HAS_DEFAULT_IGNORABLES`、または `postprocess_glyphs` かつ `scratch::SHAPER0`) があるときに限り完全な `reverse` にフォールバックする。
4. **`AA6` (`match_lookahead` 終端早期復帰、`props0` 音節上限前クリップ、および `may_skip_kept` 遅延)**:
   `crates/sofel-shape/src/layout/apply.rs` の `match_lookahead` で `start >= c.buffer.len` なら `iter_reset` の前に `Err(c.buffer.len)` を返す。
   `match_input_props0_zero_lig`、`match_input_props0_lig`、および `match_lookahead_props0_with` では `max_rel = syl_limit.saturating_sub(start)` と `steps = need.min(avail).min(max_rel)` によりループ内の `next >= syl_limit` を外し、音節境界超過時の `Err(start + max_rel + 1)` と `iter_*.idx` の値を保つ。
   `match_input_general_with`、`match_backtrack_general_with`、および `match_lookahead_general_with` では一致成立時に `Skip::Maybe` も `Match` となる性質を利用し、`may_skip_kept` による `unicode_props` と `glyph_props` の読込みを不一致経路の内側へ移す。
5. **`AA8` (Myanmar と Indic の初期再配列走査削減)**:
   `crates/sofel-shape/src/shapers/myanmar.rs` の `set_positions` が `(pre_m_count, needs_sort)` を返すようにし、`needs_sort` が偽のとき `buffer.sort` を、`pre_m_count < 2` のとき `PRE_M` 逆順処理を省く。
   `crates/sofel-shape/src/shapers/indic.rs` の `initial_reordering_consonant_syllable` は `limit..end` の前向き走査で `last_cons` と `any_halant_zwj` を記録し、`update_consonant_positions_range` が走らず `any_halant_zwj` が偽かつ `limit < end` のとき、`last_cons` を `base` に設定して末尾からの逆向き走査を省く。

### 破棄した実験と理由

1. **`AA4` と `AA4b` (`resolve_packed_subtable` の `ClassValues` 直接保持と配列ゼロ初期化削減, 破棄)**:
   `PackedClassDef` への検索ポインタ追加と `PackedRuleWinner` への `win_in_slots` 統合 (`AA4`) では `ALL ins_d=1.0004` (`WARM ins_d=1.0011`、`Gulzar tlp ins_d=1.0217`) と退行した。
   さらに `cur_bt_cv`、`cur_in_cv`、および `cur_la_cv` を引数で直接渡す `AA4b` でもレジスタ圧迫により `ALL ins_d=1.0010` (`WARM ins_d=1.0018`、`Gulzar tlp ins_d=1.0343`、`Urdu fa-words ins_d=1.0028`) と悪化したため、双方を破棄して元に戻した。
2. **`AA5` (`NeighborWindow` の `#[inline(never)]` 分離と `lazy_sub_hit_at` バイパス, 破棄)**:
   `local_win` の確保を `#[inline(never)]` 関数へ逃がし `context_id.is_none()` で `lazy_sub_hit_at` を迂回したところ、インライン化と分岐配置が崩れて `ALL ins_d=1.0004` (`WARM ins_d=1.0006`、`extra/arabic ins_d=1.0028`、`hi-words ins_d=1.0019`、`Urdu tlp ins_d=1.0016`) と退行したため元に戻した。
3. **`AA7` (`apply_short_ligature_soa` の `second_mask` 前検査と `!no_pause` の局所 `buf_digest`, 破棄)**:
   `has_second` 時に `masks[i + 1]` を先に読み `1..` スライスを切り出し、`apply_short_warm_gsub` で `buf_digest` をローカル保持したが、`apply_short_ligature_soa` のレジスタ退避と余分なマスク読込みが増えて `ALL ins_d=1.0004` (`WARM ins_d=1.0010`、`extra/myanmar ins_d=1.0023`、`extra/source-serif ins_d=1.0072`、`extra/amstelvar ins_d=1.0125`) と悪化したため元に戻した。

## 実装しないこと

- 公開 `API` および C `ABI` の変更は行わない。
- `sofel-read` のサニタイズ境界と動作予算 ([root ADR 0059](0059-layout-sanitizer-diagnostics.md)) は変更しない。
- `#![no_std]`、`#![forbid(unsafe_code)]`、および内部可変性禁止 ([root ADR 0003](0003-crate-layers.md)) の制約は緩めない。

## 不変条件

- **I1 (`may_decompose_for_plan` の分解写像ゼロ範囲網羅一致)**:
  `may_decompose_for_plan` は全 Unicode スカラ値 `0..=0x10_FFFF` について、`Shaper::Khmer` の 5 例外 (`0x17BE`、`0x17BF`、`0x17C0`、`0x17C4`、`0x17C5`) で真となり、`Shaper::Indic` の 4 例外 (`0x0931`、`0x09DC`、`0x09DD`、`0x0B94`) で偽となる点を除き `sofel_unicode::decompose(cp).is_some()` と完全に一致しなければならない。
- **I2 (`column_tail_only` 遅延無効化と `clean_tail` 整合)**:
  1 から 2 へ展開した直後に 2 から 1 へ合字化して元の長さへ戻る置換列の後で未変更後尾 `clean_tail` のルックアップを適用しても、`column_word` と位置再利用が破綻せず `with_eager_lookups()` と出力および安全フラグが一致しなければならない。
- **I3 (`Buffer::reverse_output` の列保存と `substitute_post` 条件一致)**:
  `Buffer::reverse_output` は `codepoints`、`masks`、`clusters`、および `have_positions` 時の `pos.v` を `Buffer::reverse` と一致させつつ `glyph_props`、`unicode_props`、`syllables`、および `cold` を変更せず、最終段の `substitute_post` 有効時は完全な `reverse` へ分岐して `with_eager_lookups()` と出力が一致しなければならない。
- **I4 (`match_lookahead` 終端、`props0` 音節上限、および `may_skip_kept` 遅延の安全フラグ一致)**:
  `match_lookahead` の終端到達、`props0` の音節境界 `syl_limit` 超過、および `has_di == true` 時の `may_skip_kept` 遅延は、`UNSAFE_TO_BREAK` と `UNSAFE_TO_CONCAT` を含め `with_eager_lookups()` と完全に一致しなければならない。
- **I5 (Myanmar `set_positions` と Indic 逆向き走査削減の出力一致)**:
  Myanmar の 0 個と 1 個の `pos::PRE_M`、`2` 個以上の `pos::PRE_M` と `VS` 混在、および単調位置音節、ならびに Indic の 1 子音音節、`cat::H` (Halant) と `ZWJ` の組を含む音節、および `Ra + H + ZWJ` を含む音節のすべてで、`with_eager_lookups()` と出力が一致しなければならない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| Unicode スカラ値 `0..=0x10_FFFF` 全件 (`Default`、`Khmer`、および `Indic` の各シェーパ) | `Shaper::Khmer` の 5 例外で真となり `Shaper::Indic` の 4 例外で偽となる点を除き `sofel_unicode::decompose(cp).is_some()` と全件一致する | `I1` |
| 1 から 2 の `MultipleSubst` 後に 2 から 1 の `Ligature` で元長へ戻り後尾 `clean_tail` を置換する入力 (`DEFAULT` と `PRODUCE_UNSAFE_TO_CONCAT`) | 遅延評価と `with_eager_lookups()` の出力、位置、および安全フラグが一致する | `I2` |
| `len = 0, 1, 2, 5` かつ `have_positions = false, true` の `Buffer` と、通常 `RTL`、規定無視文字混在、`stch` 付きアラビア語 | `reverse_output` が 4 非出力列を保ったまま出力 4 列を逆順にし、エンドツーエンド整形が `with_eager_lookups()` と一致する | `I3` |
| 終端 `lookahead`、`U+034F` 混在一致と不一致、`Deva` 音節境界越え 2 字入力と 1 字先読み (`DEFAULT` と `PRODUCE_UNSAFE_TO_CONCAT`) | 全入力で `with_eager_lookups()` とグリフおよび安全フラグが一致する | `I4` |
| Myanmar の無並び替え、`1 pos::PRE_M`、`2 pos::PRE_M + VS`、`cat::MR + cat::VBLW + cat::VPRE`、および Devanagari の 1 子音、`cat::H + ZWJ`、および `rphf + cat::H + ZWJ` | `2 pos::PRE_M + VS` が `[11, 11, 17, 10]` に並び、全件が `with_eager_lookups()` と一致する | `I5` |

## トレードオフ

- `AA1` の連続範囲は `sofel_unicode` のデータ世代 (`Unicode` 版) に依存するため、全スカラ値テスト `adr0499_i1_may_decompose_zero_dm_ranges_exhaustive` で将来のデータ更新時に不整合を即座に検出する形とした。
- `AA2` では `make_room_for`、`shift_forward`、`replace_glyphs`、`delete_glyph`、および `apply.rs` の書換え経路は `column_tail_only = true` のみを立て、解除を `collect_present`、`load_column`、`sync_with_links`、`sync_with_links_slow`、`apply_present_inner`、`pause` の `reordered` 検出時、および後向き `apply_string` に集約したため、新しい書換えまたは同期経路を追加する際は同じ設定と解除の規約を保つ必要がある。
- `AA3` の `Buffer::reverse_output` は将来のパイプライン変更で `position` 後に `cold` や `unicode_props` を読む新処理を追加した場合に `need_full` 条件へ加える必要がある。

## 結果

### 個別実験のペア比較 (`bfcb83be` 比、`SOFEL_PAIRED_MS=250`、`--filter "shaping"`、43 項目)

| 実験 | 対象 | `ALL cyc_d` | `ALL ins_d` | `WARM ins_d` | `COLD ins_d` | 採否 | 備考 |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| `AA1` | `normalize` 分解写像ゼロ範囲判定 | `0.9998` | `0.9992` | `0.9995` | `0.9990` | 採用 | `extra/hebrew 0.9894`、`extra/myanmar 0.9955`、`extra/khmer 0.9966` |
| `AA2` | `column_tail_only` と `clean_tail` | `0.9988` | `0.9975` | `0.9947` | `1.0004` | 採用 | `Urdu tlp 0.9692`、`Amiri tlp 0.9887`、`hi-words 0.9922`、`extra/devanagari 0.9933` |
| `AA3` | `Buffer::reverse_output` | `1.0061` | `0.9996` | `0.9994` | `0.9999` | 採用 | `extra/hebrew 0.9890` (`cyc_d=0.9972`)、`extra/arabic 0.9941` |
| `AA4` | `PackedClassDef` と `win_in_slots` 統合 | `0.9981` | `1.0004` | `1.0011` | `0.9997` | 破棄 | `Gulzar tlp 1.0217` (`1515946099 -> 1548810855`) |
| `AA4b` | `cur_*_cv` 直接引数渡し | `0.9957` | `1.0010` | `1.0018` | `1.0001` | 破棄 | `Gulzar tlp 1.0343` (`1517971607 -> 1569997304`)、`Urdu fa-words 1.0028` |
| `AA5` | `local_win` 分離と `lazy_sub_hit_at` 迂回 | `1.0032` | `1.0004` | `1.0006` | `1.0002` | 破棄 | `extra/arabic 1.0028`、`hi-words 1.0019`、`Urdu tlp 1.0016` |
| `AA6` | `match_lookahead`、`props0`、`may_skip_kept` | `0.9851` | `0.9991` | `0.9994` | `0.9988` | 採用 | `hi-words 0.9972` (`cyc_d=0.9652`)、`extra/devanagari 0.9987`、`Gulzar tlp 0.9957` |
| `AA7` | `short_ligature` と局所 `buf_digest` | `1.0043` | `1.0004` | `1.0010` | `0.9998` | 破棄 | `extra/myanmar 1.0023`、`extra/source-serif 1.0072`、`extra/amstelvar 1.0125` |
| `AA8` | `myanmar` と `indic` 走査削減 | `0.9916` | `0.9991` | `0.9993` | `0.9990` | 採用 | `hi-words 0.9931` (`cyc_d=0.9874`)、`extra/myanmar 0.9933` (`cyc_d=0.9896`) |

### 統合版 (`AA1 + AA2 + AA3 + AA6 + AA8`) と `bfcb83be` のペア比較

250 ミリ秒バッチ (`SOFEL_PAIRED_MS=250`) と 500 ミリ秒バッチ (`SOFEL_PAIRED_MS=500`) の結果は以下のとおりである。

| 計測条件 | 区分 | 件数 | `cyc_d` | `ins_d` | `cyc/HB` 推移 | `ins/HB` 推移 |
| --- | --- | ---: | ---: | ---: | --- | --- |
| `250ms` | `ALL` | 43 | `0.9995` | `0.9953` | `0.2903 -> 0.2942` | `0.3021 -> 0.3009` |
| `250ms` | `WARM` | 22 | `1.0054` | `0.9929` | `0.3828 -> 0.3967` | `0.4057 -> 0.4030` |
| `250ms` | `COLD` | 21 | `0.9935` | `0.9978` | `0.2173 -> 0.2151` | `0.2218 -> 0.2215` |
| `500ms` | `ALL` | 43 | `0.9945` | `0.9962` | `0.2934 -> 0.2931` | `0.3021 -> 0.3009` |
| `500ms` | `WARM` | 22 | `0.9902` | `0.9930` | `0.3906 -> 0.3913` | `0.4057 -> 0.4028` |
| `500ms` | `COLD` | 21 | `0.9989` | `0.9996` | `0.2174 -> 0.2165` | `0.2218 -> 0.2216` |

500 ミリ秒バッチで標的の `WARM` 8 項目はいずれも命令数が減少し、`Urdu tlp` が `cyc_d=0.9444` かつ `ins_d=0.9709` (`cyc/HB 0.5918 -> 0.5635`)、`extra/hebrew` が `cyc_d=0.9840` かつ `ins_d=0.9755` (`cyc/HB 0.5465 -> 0.5445`、`ins/HB 0.5918 -> 0.5773`)、`extra/myanmar` が `cyc_d=0.9849` かつ `ins_d=0.9898` (`cyc/HB 0.5751 -> 0.5684`、`ins/HB 0.6374 -> 0.6309`)、`extra/arabic` が `cyc_d=0.9825` かつ `ins_d=0.9911` (`cyc/HB 0.7051 -> 0.6812`)、`extra/khmer` が `cyc_d=0.9896` かつ `ins_d=0.9931` (`cyc/HB 0.6050 -> 0.5835`)、`extra/devanagari` が `ins_d=0.9933` (`ins/HB 0.6803 -> 0.6757`)、`hi-words.txt` が `ins_d=0.9936` (`ins/HB 0.6162 -> 0.6122`)、そして `Urdu fa-words` が `cyc_d=0.9355` かつ `ins_d=0.9965` (`cyc/HB 0.6439 -> 0.6361`) となった。
一方で、`AA4`、`AA5`、および `AA7` が退行により採用見送りとなったため、`HB` 比 `> 0.50` の件数はサイクル比の超過 8 項目が `8 -> 8`、命令数比の超過 10 項目が `10 -> 10` にとどまり、サイクル比で残る 8 項目から `<= 0.50` への新規到達は次回施策へ持ち越した。

## テスト設計

- `crates/sofel-shape/src/normalize.rs` (`tests`):
  1. `adr0499_i1_may_decompose_zero_dm_ranges_exhaustive`: `0..=0x10_FFFF` の全 Unicode スカラ値について、`Shaper::Default`、`Shaper::Khmer` (5 例外を含む)、および `Shaper::Indic` (4 例外を含む) の各 `ShapePlan` で `may_decompose_for_plan` を直接呼び出して仕様一致を検証する。
- `crates/sofel-shape/src/layout/apply.rs` (`class_cache_tests`):
  1. `adr0499_i2_column_tail_only_in_lookup_and_clean_tail_advance`: 同一ルックアップ内の 1 から 2 置換と 2 から 1 置換で `column_tail_only` と `column_word == 0` を保ったまま `advance_to_next_match` が `clean_col` により後尾をスキップし、`sync_with_links` で解除されることを検証する。
- `crates/sofel-shape/src/buffer.rs` (`tests`):
  1. `adr0499_i3_reverse_output_preserves_cold_and_matches_output_columns`: `have_positions = false` と `true` および `len = 0, 1, 2, 5` で `reverse_output` が出力 4 列のみ逆順にして他の 4 列を変更しないことを検証する。
- `crates/sofel-shape/tests/adr0499_tail_reverse_match_and_shaper_parity.rs`:
  1. `adr0499_i2_tail_only_expand_then_shrink_to_original_len_parity`: 1 から 2 への置換後に 2 から 1 へ合字化して元の長さへ戻り、未変更後尾 `clean_tail` を置換するウォーム整形で `with_eager_lookups()` との出力一致を検証する。
  2. `adr0499_i3_rtl_final_reverse_output_and_stch_default_ignorable_parity`: `RTL` 整形、`U+200D` 混在、`stch` (`apply_stch` による伸縮記号後処理) 付きアラビア語、および `GPOS` なしの `fallback_with_font` (`scratch::HAS_VARIATION_SELECTOR_FALLBACK` を含む) で `with_eager_lookups()` との出力一致を検証する。
  3. `adr0499_i4_props0_syl_limit_lookahead_oob_and_di_unsafe_parity`: `match_lookahead` の終端到達、`U+034F` 混在一致と不一致、および Devanagari 音節境界 `syl_limit` において実際に `UNSAFE_TO_BREAK` と `UNSAFE_TO_CONCAT` が立つことを確かめつつ `with_eager_lookups()` との一致を検証する。
  4. `adr0499_i5_myanmar_pre_m_vs_reversal_and_indic_halant_zwj_parity`: Myanmar の `needs_sort` 分岐と `2 pos::PRE_M + VS` 順序、ならびに Devanagari の単一子音 (`cat::H + ZWJ` 無しと `cons == 1 && !has_reph && any_halant_zwj` 有りの双方)、複数子音 `cat::H + ZWJ`、および `rphf + cat::H + ZWJ` で `with_eager_lookups()` との出力一致を検証する。

## 受けいれ条件

- `cargo +1.99 fmt --all -- --check` および `cargo +1.99 clippy -p sofel-shape -p sofel-read -p sofel-font --all-targets -- -D warnings` が通ること。
- `cargo +1.99 test -p sofel-shape` (および `shape_random_agrees_with_harfbuzz`) が全件通過すること。
- `sofel-bench --once --filter "shaping"` で `HB` との出力一致 43/43 が通ること。
- `sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh` (`0`)、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` (`2442`)、および `adr-guard` (`check-status`、`check-numbers`、`links`、`check-range --allow-status origin/main HEAD`) がすべて通ること。

## 参考文献

なし
