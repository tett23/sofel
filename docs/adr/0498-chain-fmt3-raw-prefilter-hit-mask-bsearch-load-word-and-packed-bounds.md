# ADR 0498: 形式 3 連鎖文脈のパース前絞込み、カバレッジ範囲括り出し、列ロード括り出し、および圧縮連鎖境界判定

Status: accepted-pending
Date: 2027-01-02
Tags: shape, performance

## 文脈

以下の本文と表では、次の略語を用いる。
`cyc_d` はベースライン `4693041e` ([root ADR 0497](0497-chain-fmt3-single-pass-known-marks-fused-rotate-and-sequence-sync.md) をマージした `origin/main` のコミット) に対する `sofel` の `CPU` (Central Processing Unit) サイクル比である。
`ins_d` は同じく `4693041e` に対する `sofel` の命令数比である。
`HB` は比較対象の HarfBuzz 15.1.0 を指す。
`cyc/HB` と `ins/HB` は `HB` に対するサイクル比と命令数比である。
`ALL` は全 43 項目の幾何平均、`WARM` は初回以外のウォーム整形 22 項目、`COLD` は `first shaping` で始まるコールド整形 21 項目、`tlp` は入力テキスト `fa-thelittleprince.txt` を指す。
`GSUB` と `GPOS` は OpenType の Glyph Substitution Table と Glyph Positioning Table、`API` (Application Programming Interface) は公開インタフェース、`ABI` (Application Binary Interface) は C バイナリインタフェースである。

`4693041e` のペア計測 (`SOFEL_PAIRED_MS=250`、`--filter "shaping"`、43 項目) では、`COLD` の 21 項目中 19 項目がすでに `cyc/HB <= 0.50` かつ `ins/HB <= 0.50` に達していたが、`Amiri-Regular tlp` (`cyc/HB 0.5632`、`ins/HB 0.5318`) と `extra/balinese` (`cyc/HB 0.5007`、`ins/HB 0.5152`) の 2 項目が依然として `0.50` を上回っていた。
また、`WARM` においては `hi-words.txt`、`extra/khmer`、`extra/devanagari`、`NotoNastaliqUrdu-Regular`、`extra/arabic`、および `Gulzar-Regular` において、列ロード、カバレッジ二分探索、および圧縮規則ループに未削りの分岐とメモリアクセスが残っていた。

そこで、コールド整形全 21 項目での `<= 0.50` 達成とウォーム整形のさらなる削減を目標に、`Z1` から `Z7` (`Z4b`、`Z5a`、`Z5b` を含む 9 実験) を設計し、すべて `4693041e` と個別にペア計測して採否を決めることにした。

## 調査した事項

`4693041e` のソースコードを調査したところ、コールド整形とウォーム整形に複数の冗長処理が見つかった。
第一に、`crates/sofel-shape/src/layout/apply.rs` の `collect_cold_gsub_subtables` と `apply_cold_gpos_lookup` は、形式 3 の連鎖文脈サブテーブルに対して `chain_fmt3_primary_coverage_within` で先頭入力カバレッジだけを検証したあと、`gsub_view::parse` または `gpos_view::parse` で構造体を構築してから `prefilter_cold_chain_parts` で残りの `backtrack`、`input`、および `lookahead` を検査していた。
そのため、後続配列で弾かれる形式 3 サブテーブルでも `parse` と `Coverage::new` のコストを毎回支払っていた。

第二に、`ColdBufferUnique::hit_mask` は形式 1 と形式 2 のカバレッジ検索ループ内で毎回 `u16::try_from(cp)` を行い、さらに呼び出し元の `ColdGlyphs::hit_mask` と `hit_mask_memo` で空チェックを重複させていた。

第三に、`crates/sofel-shape/src/layout/glyph_lookups.rs` と `crates/sofel-shape/src/layout/apply.rs` の `load_column` は各グリフについて `GlyphLookups::word` を呼び出して毎回 `self.words`、`self.dir`、および `self.bits` スライスを引き直し、`apply_present_inner` は `load_column` の直後に `c.buffer.lazy_cache` から `present` を引き直していた。

第四に、`apply_packed_chain_units` は規則長 `bt_n > bl || idx + 1 + in_n + la_n > len` の境界検査より前に `resolve_packed_subtable` を実行しており、加えて `Rules::word` を `masks.iter().fold` で 4 回呼ぶたびに `before_mask` と `self.wide` を再計算していた。

## 決定

全 9 実験を `4693041e` と個別にペア計測 (`SOFEL_PAIRED_MS=250`、`--filter "shaping"`、43 項目) した結果、**`Z1`、`Z3`、`Z4b`、`Z5a`、および `Z5b`** の 5 群を採用し、無改善または退行した **`Z2`、`Z4`、`Z6`、および `Z7`** の 4 群は破棄して元に戻した。

### 採用した最適化

1. **`Z1` (形式 3 連鎖文脈のパース前生スライス絞込み)**:
   `crates/sofel-shape/src/layout/apply.rs` の `chain_fmt3_primary_coverage_within` を `chain_fmt3_raw` に置き換える。
   この関数は `in_count == 0` を早期に弾き、切り詰め条件が `crates/sofel-read/src/layout/context.rs` と一致する形で `backtrack`、`input`、`lookahead`、および `rec_len` を検査して `ChainFmt3Raw::None` を返し、合計長が `max_len` を超えるとき `ChainFmt3Raw::ExceedsLen` を返し、収まるときに `u16` オフセット配列の生スライス (`bt`、`inp`、`la`) を返す。
   また、`ColdBufferUnique` に `hit_mask_fmt1`、`hit_mask_fmt2`、`hit_mask_raw`、および `hit_mask_memo_raw` を追加し、`ColdGlyphs` に `hit_mask_raw` と `cov_raw_contains` を追加して、形式 1 と形式 2 のカバレッジでは `Coverage::new` を構築せず生スライスを直接読み取り、形式 3 と形式 4 の 24 ビットカバレッジでのみ `Coverage::new` にフォールバックする。
   ただし、`cov_raw_contains` と `hit_mask_raw` は形式 1 と形式 2 に限って先頭 4 バイトの `u16` 件数を読み取り、形式 3 と形式 4 は 24 ビット件数のため直接 `Coverage::new` へ渡す。
   `collect_cold_gsub_subtables` と `apply_cold_gpos_lookup` は `!TRACK_UNSAFE` (かつ `GSUB` では `can_prefilter`) のときに `prefilter_cold_chain_fmt3_raw` で全位置を先に絞り込み、生き残ったサブテーブルだけで `gsub_view::parse` または `gpos_view::parse` を呼ぶ。
2. **`Z3` (`hit_mask` の冗長検査削減と `all_u16` 括り出し)**:
   `ColdBufferUnique::hit_mask` を単一経路のまま保ち、`ColdGlyphs::hit_mask` と `hit_mask_memo` の重複した `cov.format() == 0 || cov.num_records() == 0` 検査を取り除く (`hit_mask_memo` は `cov.data().is_empty() || self.len == 0` のみ検査する)。
   形式 1 と形式 2 の複数レコード経路 (`hit_mask_fmt1` と `hit_mask_fmt2`) では `all_u16 = self.max_cp <= u32::from(u16::MAX)` をループ外へ括り出し、ループ内の `u16::try_from(cp)` を除く。
   一方、二分探索自体は未整列な形式 1 や反転範囲を含む形式 2 でも `Coverage::get` (`hb_bsearch_records` と `range_order`) と完全一致させるため、3 方向比較 (`cmp` および `range_order` の判定順序) を維持した。
3. **`Z4b` (`GlyphLookups::load_word_into` と `load_column` 戻り値返却)**:
   `crates/sofel-shape/src/layout/glyph_lookups.rs` に `GlyphLookups::load_word_into` を追加し、`self.words`、`self.dir.as_slice()`、および `self.bits.as_slice()` をループ外へ括り出して `words == 1 && word == 0` の乗算省略経路と一般幅経路の双方で分岐なしの `dir.get` と単一の `bits.get` により `u64::MAX` 既定値を維持する。
   あわせて、`load_column` が更新後の `present[word]` (`u64`) を返すようにし、`apply_present_inner` から重複していた 2 箇所の `c.buffer.lazy_cache` 引き直しを削除する。
4. **`Z5a` (`apply_packed_chain_units` のバッファ境界検査前倒し)**:
   `crates/sofel-shape/src/layout/apply.rs` の `apply_packed_chain_units` で、`bt_n > bl || idx + 1 + in_n + la_n > len` および `cache.back_exhausted` と `cache.fore_exhausted` の検査を `resolve_packed_subtable` の呼び出しより前に移す。
5. **`Z5b` (`Rules::word_and4` による 4 マスク一括積)**:
   `crates/sofel-shape/src/layout/rules.rs` に `Rules::word_and4` を追加し、`before_mask` と `self.wide.as_slice()` を 1 回だけ計算して `m.at == 0` をスキップし、`out == 0` になった時点で早期復帰する。
   `apply.rs` の 6 箇所の `masks.iter().fold(..., |b, &m| b & lc.rules.word(m, word))` を `lc.rules.word_and4(masks, word)` へ置き換える。

### 破棄した実験と理由

1. **`Z2` (`children.rs` の 1 要素オフセット専用 `cover_one_u16_rem`, 破棄)**:
   `crates/sofel-read/src/layout/sanitize/children.rs` で `covers_u16_rem` を `#[inline]` に下げて 1 要素を `cover_one_u16_rem` へ分岐したところ、`COLD` で `ins_d=1.0130` (`Amiri-Regular COLD 1.0372`、`extra/balinese COLD 1.0283`) と退行した。
   `covers_u16_rem` の `#[inline(always)]` 展開の方が分岐予測とレジスタ保持で有利だったため元に戻した。
2. **`Z4` (`first_chunk::<DIR>` と `as_chunks::<PAGE>` と `cp >> 16` 分岐付き `load_word_into`, 破棄)**:
   `Z4` はループ内に `if cp >> 16 == 0` 分岐と 2 段のスライス境界検査を抱えたため `WARM ins_d=0.9997` と無改善であり、`hi-words` (`1.0017`) と `extra/khmer` (`1.0030`) で微小退行したため、分岐なしの `Z4b` に置き換えた。
3. **`Z6` (`apply_sequence` `width == 2` の `lazy_cache` 取り出し括り出し, 破棄)**:
   `output_sequence_u16_synced` で `self.buffer.lazy_cache.take()` を用いてループ外へ括り出したが、標的の `extra/arabic WARM` が `12849 -> 12899` (`+0.39%`) となり、`WARM ins_d=1.0002` と改善しなかったため元に戻した。
4. **`Z7` (`apply_known_marks_impl` の `clusters` 直接比較と状態書き戻し遅延, 破棄)**:
   `max_ops`、`broke`、および `HAS_GPOS_ATTACHMENT` の更新をループ外へ遅延し、`span == 2` の `clusters.get` を直接化したが、`WARM ins_d=1.0000` (`extra/arabic 12849 -> 12843`、`extra/hebrew 8604 -> 8610`) と無改善だったため元に戻した。

## 実装しないこと

- 公開 `API` および C `ABI` の変更は行わない。
- `sofel-read` のサニタイズ境界と動作予算 ([root ADR 0059](0059-layout-sanitizer-diagnostics.md)) は変更しない。
- `#![no_std]`、`#![forbid(unsafe_code)]`、および内部可変性禁止 ([root ADR 0003](0003-crate-layers.md)) の制約は緩めない。

## 不変条件

- **I1 (`chain_fmt3_raw` の切り詰め判定、生スライスカバレッジ一致、および安全フラグ整合)**:
  `chain_fmt3_raw` は `backtrack`、`input`、`lookahead`、または `rec_len` の切り詰めと `in_count == 0` で `ChainFmt3Raw::None` を返し、長さ超過で `ChainFmt3Raw::ExceedsLen` を返し、`hit_mask_raw` と `cov_raw_contains` は形式 1、2、3、4、空、および無効カバレッジで `Coverage::new` と一致し、無効サブテーブルやパース前除外を含め `entry.pos` と `PRODUCE_UNSAFE_TO_CONCAT` が `with_eager_lookups()` と一致しなければならない。
- **I2 (`hit_mask` の `all_u16` 括り出しと範囲外判定整合)**:
  `ColdBufferUnique::hit_mask` と `hit_mask_memo` は `max_cp > 0xFFFF` (`bounded` 有無)、`min_cp > 0xFFFF`、空カバレッジ、形式 1 の境界ヒットや未整列入力、および形式 2 の正常範囲や `first > last` 反転範囲ですべて `Coverage::get` の厳密判定と一致しなければならない。
- **I3 (`GlyphLookups::load_word_into` と `load_column` の全幅一致)**:
  `GlyphLookups::load_word_into` と `load_column` は `words == 0`、`words == 1 && word == 0`、`words > 1`、`word >= words`、未知グリフ、および `cp >> 16 != 0` の全組で各要素が `GlyphLookups::word(cp, word)` と一致し、戻り値も全要素のビット論理和 (`lc.present[word]`) および `with_eager_lookups()` と一致しなければならない。
- **I4 (`apply_packed_chain_units` 境界前倒しと `Rules::word_and4` 一致)**:
  `Rules::word_and4` は `m.at == 0`、広域ビットマスク、`out == 0` 早期復帰、および全 `word` で `masks.iter().fold(u64::MAX, |b, &m| b & rules.word(m, word))` と一致し、`apply_packed_chain_units` はバッファ長不足単位を `resolve_packed_subtable` より前に飛ばしても `with_eager_lookups()` と出力が一致しなければならない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 形式 3 の `bt`、`in`、`la`、`rec_len` 各切り詰め、`in_count = 0`、長さ超過と境界一致、形式 1 から 4 と空および切り詰めカバレッジ、`hit_mask_memo_raw` キャッシュ、`PRODUCE_UNSAFE_TO_CONCAT` 有無のコールド `GSUB` と `GPOS` | 切り詰めと `in_count = 0` は `None`、超過は `ExceedsLen`、形式 1 から 4 は `Coverage` と一致し、遅延と先行評価の出力、安全フラグ、および `entry.pos` が一致する | `I1` |
| `max_cp = 0x1_0001` (`bounded = true` と `false`)、`min_cp > 0xFFFF`、空カバレッジ、未整列形式 1、および形式 2 の正常範囲と `first > last` 反転範囲 | `min_cp > 0xFFFF` と反転範囲と空カバレッジは `0` を返し、その他は `Coverage::get` オラクルと全件一致する | `I2` |
| `words = 0`、`1`、`2` に対する `word = 0..=2` (既知、同一ページ未知、未割当ページ、`cp >> 16 != 0`、空配列) および `1` 個と `66` 個のルックアップを持つウォーム整形 | 配列要素と戻り値が `word()` およびビット論理和と一致し、ウォーム整形が `with_eager_lookups()` と一致する | `I3` |
| `130` 単位の `long` リストに対する `Mask::ALL`、部分マスク、空マスクの `word = 0..4`、および `70` 規則中先頭 `69` 個が長すぎ後続 1 個のみ有効な連鎖文脈整形 | `word_and4` が `fold(word)` と全語一致し、短入力と長入力のウォーム整形が `with_eager_lookups()` と一致する | `I4` |

## トレードオフ

- `hit_mask_raw` と `cov_raw_contains` は形式 1 と形式 2 のヘッダだけを直接解釈してコード量を小さく抑えており、形式 3 と形式 4 の 24 ビットカバレッジでは `Coverage::new` へフォールバックする。
- `Rules::word` は単体テスト専用 (`#[cfg(test)]`) とし、本番経路を `Rules::word_and4` へ一本化した。
- 既存の [root ADR 0497](0497-chain-fmt3-single-pass-known-marks-fused-rotate-and-sequence-sync.md) 向け単体テストを維持するため、`chain_fmt3_primary_coverage_within` は `#[cfg(test)]` ラッパーとして残している。

## 結果

### 個別実験のペア比較 (`4693041e` 比、`SOFEL_PAIRED_MS=250`、`--filter "shaping"`、43 項目)

| 実験 | 対象 | `ALL cyc_d` | `ALL ins_d` | `WARM ins_d` | `COLD ins_d` | 採否 | 備考 |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| `Z1` | 形式 3 パース前絞込みと生スライス読取 | `0.9936` | `0.9965` | `1.0004` | `0.9924` | 採用 | `extra/balinese COLD 0.9105`、`Amiri-Regular COLD 0.9206` |
| `Z2` | `cover_one_u16_rem` (`children.rs`) | `1.0007` | `1.0062` | `0.9998` | `1.0130` | 破棄 | `Amiri-Regular COLD 1.0372`、`extra/balinese COLD 1.0283` |
| `Z3` | `hit_mask` 冗長検査削減と `all_u16` 括り出し | `1.0100` | `0.9994` | `1.0004` | `0.9983` | 採用 (比較は 3 方向維持) | `Coverage::get` 完全一致のため 3 方向比較を維持 (`0.9994` は 2 分岐計測値) |
| `Z4` | `load_word_into` (`first_chunk` と `cp >> 16` 分岐) | `1.0109` | `0.9999` | `0.9997` | `1.0002` | 破棄 | `Z4b` で置換 (`hi-words 1.0017`、`extra/khmer 1.0030`) |
| `Z4b` | `load_word_into` (分岐なし `dir.get` と `bits.get`) | `1.0035` | `0.9986` | `0.9972` | `1.0001` | 採用 | `Amiri tlp 0.9876`、`Urdu tlp 0.9905`、`extra/khmer 0.9929` |
| `Z5a` | `apply_packed_chain_units` 境界前倒し | `1.0090` | `0.9991` | `0.9961` | `1.0022` | 採用 | `Gulzar tlp 0.9297`、`Gulzar fa-words 0.9774` |
| `Z5b` | `Rules::word_and4` | `0.9950` | `1.0004` | `0.9998` | `1.0011` | 採用 | `WARM cyc_d=0.9884`、`Gulzar fa-words 0.9971` (`cyc_d=0.8610`) |
| `Z6` | `apply_sequence` `lazy_cache` 括り出し | `0.9963` | `1.0000` | `1.0002` | `0.9997` | 破棄 | `extra/arabic WARM 12849 -> 12899` (`+0.39%`) |
| `Z7` | `apply_known_marks_impl` 遅延フラグ化 | `0.9989` | `1.0003` | `1.0000` | `0.9985` | 破棄 | `extra/arabic 12849 -> 12843`、`extra/hebrew 8604 -> 8610` |

### 統合版 (`Z1 + Z3 + Z4b + Z5a + Z5b`) と `4693041e` のペア比較

| 区分 | 件数 | `cyc_d` | `ins_d` | `cyc/HB` 推移 | `ins/HB` 推移 |
| --- | --- | ---: | ---: | --- | --- |
| `ALL` | 43 | `0.9853` | `0.9887` | `0.2990 -> 0.2929` | `0.3052 -> 0.3014` |
| `WARM` | 22 | `1.0036` | `0.9911` | `0.3948 -> 0.3923` | `0.4096 -> 0.4058` |
| `COLD` | 21 | `0.9664` | `0.9862` | `0.2235 -> 0.2157` | `0.2242 -> 0.2208` |

`HB` 比 `> 0.50` の項目数は、サイクル比が `10 -> 8` (`WARM 8 -> 8`、`COLD 2 -> 0`)、命令数比が `12 -> 10` (`WARM 10 -> 10`、`COLD 2 -> 0`) に減少し、コールド整形全 21 項目がサイクル比および命令数比の双方で `<= 0.50` (`21/21 = 100.0%`) を達成した。
特に、`Amiri-Regular tlp` `COLD` は `cyc/HB 0.5632 -> 0.4594` (`cyc_d=0.8242`) および `ins/HB 0.5318 -> 0.4796` (`ins_d=0.9045`) へ反転し、`extra/balinese` `COLD` は `cyc/HB 0.5007 -> 0.4040` (`cyc_d=0.7791`) および `ins/HB 0.5152 -> 0.4626` (`ins_d=0.8995`) へ反転した。
3 方向比較を維持した最終版 (`M-001` 修正後) の再計測でも、`Amiri-Regular tlp` `COLD` (`cyc/HB 0.5638 -> 0.4637`、`ins/HB 0.5318 -> 0.4854`) および `extra/balinese` `COLD` (`cyc/HB 0.5102 -> 0.4079`、`ins/HB 0.5142 -> 0.4656`) はともに `<= 0.50` を維持した。
ウォーム整形の主な改善項目は、`Gulzar-Regular tlp` (`ins_d=0.8919`)、`Gulzar-Regular fa-words.txt` (`ins_d=0.9672`)、`Amiri-Regular tlp` (`ins_d=0.9900`)、`extra/khmer` (`ins_d=0.9929`)、`extra/devanagari` (`ins_d=0.9933`)、`NotoNastaliqUrdu-Regular tlp` (`ins_d=0.9936`)、`extra/balinese` (`ins_d=0.9939`)、および `extra/arabic` (`cyc_d=0.9694`) である。

## テスト設計

- `crates/sofel-shape/src/layout/apply.rs` (`class_cache_tests`):
  1. `adr0498_i1_chain_fmt3_raw_prefilter_truncation_coverage_and_unsafe_parity`: 形式 3 連鎖文脈の `bt`、`in`、`la`、`rec_len` 切り詰めと `in_count == 0`、長さ境界、`cov_raw_contains` と `hit_mask_raw` の形式 1 から 4 (3 と 4 の `Coverage::new` フォールバックを含む) と空、切り詰め、および反転範囲、`hit_mask_memo_raw` キャッシュ、ならびに無効サブテーブルやパース前除外時の `entry.pos` と `skipped_any` を検証する。
  2. `adr0498_i2_hit_mask_max_cp_over_u16_and_fmt2_inverted_range_parity`: `max_cp > 0xFFFF` (`bounded = true` と `false`)、`min_cp > 0xFFFF`、空カバレッジ、未整列形式 1、および形式 2 の正常範囲と `first > last` 反転範囲について `Coverage::get` オラクルとの一致を検証する。
- `crates/sofel-shape/src/layout/glyph_lookups.rs` (`tests`):
  1. `adr0498_i3_load_word_into_matches_word_across_widths`: `words = 0`、`1`、`2` に対する `word = 0..=2` で既知、同一ページ未知、未割当ページ、`cp >> 16 != 0`、および空入力の要素一致と戻り値論理和一致を検証する。
- `crates/sofel-shape/src/layout/rules.rs` (`tests`):
  1. `adr0498_i4_word_and4_matches_fold_word`: `130` 単位の `long` リストで `Mask::ALL`、`m.at != 0`、および `out == 0` 早期復帰の全 `word` 一致を検証する。
- `crates/sofel-shape/tests/adr0498_warm_load_and_rules_parity.rs`:
  1. `adr0498_i1_cold_chain_fmt3_end_to_end_unsafe_to_concat_parity`: `PRODUCE_UNSAFE_TO_CONCAT` 有無のコールド整形で、長さ超過、パース前除外、および形式 3 カバレッジフォールバックを含む `GSUB` と `GPOS` 形式 3 連鎖文脈の `with_eager_lookups()` 完全一致を検証する。
  2. `adr0498_i3_load_column_warm_single_and_multi_word_parity`: `words == 1` と `words > 1` (`> 64` ルックアップ) のウォーム再利用で未知グリフを含む入力の `with_eager_lookups()` 完全一致を検証する。
  3. `adr0498_i4_packed_chain_oob_before_resolve_and_wide_rules_parity`: `70` 規則中先頭 `69` 個がバッファ長超過となる形式 2 連鎖文脈の短入力と長入力における `with_eager_lookups()` 完全一致を検証する。

## 受けいれ条件

- `cargo +1.99 fmt --all -- --check` および `cargo +1.99 clippy -p sofel-shape -p sofel-read -p sofel-font --all-targets -- -D warnings` が通ること。
- `cargo +1.99 test -p sofel-read`、`cargo +1.99 test -p sofel-font`、`cargo +1.99 test -p sofel-shape`、および `shape_random_agrees_with_harfbuzz` が全件通過すること。
- `sofel-bench --once --filter "shaping"` で `HB` との出力一致 43/43 が通ること。
- `sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh` (`0`)、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` (`2442`)、および `adr-guard` (`check-status`、`check-numbers`、`links`、`check-range --allow-status origin/main HEAD`) がすべて通ること。

## 参考文献

なし
