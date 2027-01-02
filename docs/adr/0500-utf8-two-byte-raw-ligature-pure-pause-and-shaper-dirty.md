# ADR 0500: UTF-8 2 バイト高速デコード、生形式 1 合字参照、純粋 pause、および shaper_dirty 絞り込み

Status: accepted-pending
Date: 2027-01-02
Tags: shape, performance

## 文脈

以下の本文と表では、次の略語を用いる。
`cyc_d` はベースライン `0b12bde5` ([root ADR 0499](0499-zero-dm-range-tail-column-reverse-output-match-clip-and-shaper-scans.md)) に対する `sofel` の `CPU` (Central Processing Unit) サイクル比である。
`ins_d` は同じく `0b12bde5` に対する `sofel` の命令数比である。
`HB` は比較対象の HarfBuzz 15.1.0 を指す。
`cyc/HB` と `ins/HB` は `HB` に対するサイクル比と命令数比である。
`ALL` は全 43 項目の幾何平均、`WARM` は初回以外のウォーム整形 22 項目、`COLD` は `first shaping` で始まるコールド整形 21 項目、`tlp` は入力テキスト `fa-thelittleprince.txt`、`1p` は 1 プロセス計測、`3s` は 3 シャード計測を指す。
`UTF-8` (8-bit Unicode Transformation Format)、`ASCII` (American Standard Code for Information Interchange)、`GSUB` (Glyph Substitution Table)、`GPOS` (Glyph Positioning Table)、`GDEF` (Glyph Definition Table)、`SoA` (Structure of Arrays)、`DI` (`Default_Ignorable_Code_Point`、既定無視符号点)、`NSM` (`NonspacingMark`、非前進結合記号分類)、`Mong` (`Mongolian` 文字体系タグ)、`stch` (`Arabic` 伸縮記号フィーチャタグ)、`API` (Application Programming Interface)、および `ABI` (Application Binary Interface) を用いる。

`0b12bde5` の時点で、公開整形比較全 452 項目中 444 項目が `cyc/HB <= 0.50` を満たし、`COLD` 全 21 項目もすべて `<= 0.50` に達していた。
一方で、`extra/hebrew` (`0.5402` cyc/HB、`0.5760` ins/HB)、`extra/myanmar` (`0.5694` cyc/HB、`0.6308` ins/HB)、`extra/arabic` (`0.6921` cyc/HB、`0.7607` ins/HB)、`extra/devanagari` (`0.6846` cyc/HB)、`extra/khmer` (`0.5832` cyc/HB)、`NotoSansDevanagari-Regular` (`hi-words.txt`)、`NotoNastaliqUrdu-Regular` (`tlp`)、および `NotoNastaliqUrdu-Regular` (`fa-words.txt`) の計 8 項目がなお `WARM` の `cyc/HB > 0.50` に残っていた。
これらを削減し、`ADR 0501` に予定する多軸決定木と平坦検索表の前段として公開 `API` や C 言語 `ABI` を変えずに効く最適化を見極めるため、`AB2` から `AB8` の各小実験 (`AB3_di` と `AB5a`/`AB5b`/`AB5c` を含む 10 実験) を設計し、`0b12bde5` との個別ペア計測で採否を判定した。

## 調査した事項

1. `crates/sofel-shape/src/utf.rs` の `Utf8::add_chunk` は `ASCII` と 3 バイト `UTF-8` に `as_chunks` 高速経路を持っていたが、2 バイト `UTF-8` (`0xC2..=0xDF`) の `as_chunks::<2>()` 経路が欠けており、Hebrew や Arabic の入力取り込みがすべて 1 文字ずつ `decode_utf8_step` に落ちていた。
2. `crates/sofel-shape/src/normalize.rs` の `compute_unicode_props` に対して全 Unicode 符号点 `0..=0x10_FFFF` を `sofel-unicode` と網羅照合したところ、アラビア文字範囲の `U+0640` は `OtherLetter` ではなく `ModifierLetter` であり、クメール文字範囲の `U+17B4..=U+17B5` は `NonspacingMark` かつ `is_default_ignorable == true` であることが判明した。
   これらを補正した純粋 `OtherLetter` 範囲と狭い `NSM` `DI` 判定の単体試験 (`AB3`) および `NSM` `DI` のみ (`AB3_di`) を計測したところ、いずれも `compute_unicode_props` のインライン展開先 (`set_unicode_props_all`) で分岐膨張を招き、`ALL ins_d` が `1.0003` (`AB3`) および `1.0001` (`AB3_di`) へ悪化した。
3. `crates/sofel-shape/src/layout/apply.rs` の `apply_present_inner::<GPOS, false>` における連続 `MarkBase`、`MarkLig`、`MarkMark` ルックアップ融合 (`AB4`) を個別計測したところ、各ルックアップの `resolve_gpos_kept` 先読みと最大 16 エントリのスタック配列生成および引数 16 個の受け渡しが命令キャッシュとレジスタ割当を圧迫し、`WARM ins_d=1.0161` (`extra/hebrew` `ins_d=1.0700`) の明確な後退となった。
4. `apply_short_ligature_soa` では `SoaColumns` へ単調フラグ `has_lig_props` を追加する `AB5a` が構造体サイズ増とコピー経路の分岐増により `extra/amstelvar` で `ins_d=1.2293` を招いた一方、書式 1 の合字サブテーブルと 2 バイト境界検索 `CoverageFormat1`/`CoverageFormat2` を直接参照して `gsub_view::parse` を省く `AB5b` は `extra/myanmar` (`ins_d=0.9803`)、`extra/amstelvar` (`ins_d=0.9538`)、および `extra/source-serif` (`ins_d=0.9695`) で安定した命令削減を示した。
5. `apply_short_warm_gsub` のステージ `pause` 呼び出しでは、マスクを書き換えないコールバック (`myanmar::setup_syllables`、`myanmar::reorder` 正常時、`myanmar::clear_syllables`、`arabic::record_stch` 等) が `!changed` のときも無条件に `buffer_mask_union` を再走査していた。
   マスクを変更しない純粋 `pause` を `StageMap::pause_changes_masks = false` で区別し、`!stage.pause_changes_masks && !changed` のとき `buffer_mask_union` を省く `AB5c` は `extra/myanmar` で `ins_d=0.9905` を達成した。
6. `advance_to_next_match::<false>` への `check_glyph_property_soa_ready` 導入 (`AB6`) と `words == 1 && len <= 16` 向け二重化ループ (`AB7`) は、いずれも `apply_short_warm_gsub` や `apply_present_inner` のインライン本体を肥大化させ、`WARM ins_d` が `1.0002` (`AB6`) および `1.0057` (`AB7`) へ後退した。
7. `crates/sofel-shape/src/shape.rs` の `buffer.shaper_dirty = true` 条件は従来 `funcs.preprocess_text.is_some() || funcs.setup_masks.is_some() || !matches!(plan.shaper, Shaper::Default | Shaper::Dumber)` としていたため、`syllables` や `cold` のシェーパ専用列を一切使わない `Shaper::Hebrew` と通常のアラビア文字 (`!Mong`、`!has_stch`、`!fallback_mark_positioning`) でも再利用バッファの `add_utf` 毎に `wipe_shaper` が走っていた。
   この除外 (`AB8`) により `extra/hebrew` は `ins_d=0.9889`、`extra/arabic` は `ins_d=0.9960` を示した。

## 決定

公開 `API` と C 言語 `ABI` を変更せず、かつ `#![no_std]`、`#![forbid(unsafe_code)]`、および内部可変性なし ([root ADR 0003](0003-crate-layers.md)) を保ったまま、1 実験ずつ `0b12bde5` に対して確かな改善が確認できた次の 4 件 (`AB2`、`AB5b`、`AB5c`、`AB8`) のみを採用し、後退または中立だった 6 実験 (`AB3`、`AB3_di`、`AB4`、`AB5a`、`AB6`、`AB7`) は採択せず破棄する。

### 実装すること

1. **`AB2`: `UTF-8` 2 バイト高速デコード経路 (`crates/sofel-shape/src/utf.rs`)**
   `Utf8::add_chunk` の `ASCII` 経路と 3 バイト `UTF-8` 経路の後ろに `as_chunks::<2>()` を用いた 2 バイト `UTF-8` (`b0 in 0xC2..=0xDF && (b1 & 0xC0) == 0x80`) の連続デコード経路を追加する。
   過長符号 (`0xC0`、`0xC1`)、不正継続バイト、または 2 バイト以外の列に当たった時点で安全に抜けて既存の `decode_utf8_step` へフォールバックする。
2. **`AB5b`: 書式 1 合字サブテーブルの直接参照 (`crates/sofel-shape/src/layout/apply.rs`)**
   `ShortLigTable` と `cov_raw_index` を導入し、16 ビットオフセットの書式 1 `LigatureSubst` (`coverage` と `ligature_set_offsets`) をヘッダ境界検証だけで直接引き、書式 1 以外、`cov_off == 0`、`cov_off > slice.len()`、または `offsets` 切り詰め時は `gsub_view::parse` へフォールバックする。
   `LigatureSet` オフセットが `0` の場合も既存パーサと同じく安全に不一致 (`None`) として扱う。
3. **`AB5c`: マスク非変更 `pause` での `buffer_mask_union` 省略 (`crates/sofel-shape/src/layout/map.rs`, `shapers/*.rs`, `layout/apply.rs`)**
   `MapBuilder::add_gsub_pause_pure` と `StageMap::pause_changes_masks` を追加し、要素の挿入削除がない限りマスクを変えないことが証明された `pause` (`myanmar` 全 3 段、`arabic::record_stch`、`khmer` の `setup_syllables`/`clear_syllables`、`use_` の `clear_substitution_flags`/`record_rphf`/`record_pref`/`reorder`/`clear_syllables`、および `indic` の `setup_syllables`/`clear_syllables`) のみに設定する。
   `apply_short_warm_gsub` では `if stage.pause_changes_masks || changed` のときのみ `buf_masks = buffer_mask_union(c.buffer)` を再計算する。
4. **`AB8`: `Shaper::Hebrew` と通常 `Shaper::Arabic` の `shaper_dirty` 除外 (`crates/sofel-shape/src/shape.rs`)**
   `buffer.shaper_dirty = true` の設定条件を `funcs.preprocess_text.is_some()`、または `Shaper::Hebrew` かつ `plan.fallback_mark_positioning`、または `Shaper::Arabic` かつ (`plan.fallback_mark_positioning || Mong || ap.has_stch`)、またはその他シェーパに限定し、`Shaper::Hebrew` と通常 `Shaper::Arabic` の不要な `wipe_shaper` を省く。

## 実装しないこと

- `AB3` および `AB3_di` (`compute_unicode_props` への `OtherLetter` 範囲や狭い `NSM` `DI` 判定の追加)。
- `AB4` (`apply_present_inner::<GPOS, false>` での連続 `Mark*` 融合ディスパッチ)。
- `AB5a` (`SoaColumns::has_lig_props` の追加)。
- `AB6` (`advance_to_next_match::<false>` への `check_glyph_property_soa_ready` 展開)。
- `AB7` (`apply_present_inner` および `advance_to_next_match::<true>` の `words == 1 && len <= 16` 専用複製ループ)。
- `AB1` (多軸決定木および 2 次元平坦表は `ADR 0501` へ分離する)。

## 不変条件

- I1: `Utf8::add_chunk` の 2 バイト高速経路は、正常列、混在列、過長符号 (`0xC0`、`0xC1`)、不正継続バイト、および末尾余りの全入力で `Utf8::next` と同一の符号点列、クラスタ値、および消費バイト数を返す。
- I2: `ShortLigTable` と `cov_raw_index` は、`CoverageFormat1`/`CoverageFormat2` およびオフセット `0` の `LigatureSet` を含む入力で `gsub_view::parse` および `apply_short_warm_gsub::<true>` と同一の結果を返す。
- I3: `StageMap::pause_changes_masks` を用いた `apply_short_warm_gsub` は、Myanmar の正常音節 (`!changed`) と壊れた音節 (`changed == true` の点線丸挿入) および Arabic `stch` で `with_eager_lookups()` と一致する。
- I4: `shaper_dirty` 除外後も、1 つの `UnicodeBuffer` を `Hebrew` (フォールバック位置決め有無)、通常 `Arabic`、`Mong`、`Indic` (`Deva`)、`Myanmar` (`Mymr`) 間で連続再利用した結果が、毎回新規バッファで整形した結果と一致する。

## トレードオフ

- `StageMap` は `pause_changes_masks: bool` の追加により 16 バイトから 24 バイトへ増えたが、`Map::stages` の保持数自体がごく少ないため許容でき、`extra/myanmar` で命令数 0.95% 削減の効果が上回る。
- `AB3`、`AB3_di`、`AB4`、`AB5a`、`AB6`、および `AB7` を不採用としたことで `extra/hebrew` (`0.5289` cyc/HB) と `extra/myanmar` (`0.5579` cyc/HB) はいずれも 0.50 を完全には下回らなかったが、コード膨張を排し、`extra/source-serif` の `ins/HB` (`0.5086 -> 0.4926`) を 0.50 以下へ反転させたうえで、`ADR 0501` (`AB1`) への清浄な基盤を残す。

## 結果

### 個別実験結果 (`SOFEL_PAIRED_MS=250`, `--filter "shaping"`, 43 項目, 対 `0b12bde5`)

| 実験 | ALL `cyc_d` | ALL `ins_d` | WARM `ins_d` | 主対象 `ins_d` | 判定 |
| --- | --- | --- | --- | --- | --- |
| `AB2` (`3s` / `1p` `extra/hebrew`) | 1.0516 (`1p`) | 1.0016 (`1p`) | 0.9998 (`3s`) | `hebrew` 0.9897 (`1p`/`3s`), `arabic` 0.9970 (`3s`) | 採用 |
| `AB3` (pure `OtherLetter` + DI) | 1.0158 | 1.0003 | 1.0007 | `hebrew` 0.9933, `ja-runs` 1.0032 | 却下 |
| `AB3_di` (`NSM` `DI` 範囲のみ) | 1.0073 | 1.0001 | 1.0005 | `hebrew` 1.0023, `myanmar` 1.0015 | 却下 |
| `AB4` (連続 `Mark*` 融合) | 1.0132 | 1.0085 | 1.0161 | `hebrew` 1.0700, `arabic` 1.0486 | 却下 |
| `AB5a` (`has_lig_props` フラグ) | 1.0040 | 1.0057 | 1.0091 | `myanmar` 0.9971, `amstelvar` 1.2293 | 却下 |
| `AB5b` (書式 1 生合字参照) | 0.9955 | 0.9975 | 0.9951 | `myanmar` 0.9803, `amstelvar` 0.9538 | 採用 |
| `AB5c` (純粋 `pause` 省略) | 1.0051 | 1.0000 | 0.9998 | `myanmar` 0.9905, `hi-words` 0.9977 | 採用 |
| `AB6` (`mark_pages` + SoA `advance`) | 1.0064 | 0.9996 | 1.0002 | `Urdu words` 0.9812, `Amiri tlp` 1.0057 | 却下 |
| `AB7` (`words == 1 && len <= 16`) | 1.0221 | 1.0026 | 1.0057 | `deva` 1.0148, `hebrew` 1.0136 | 却下 |
| `AB8` (`Hebrew`/通常 `Arabic` 除外) | 1.0095 | 0.9990 | 0.9991 | `hebrew` 0.9889, `arabic` 0.9960 | 採用 |

### 採用 4 件統合ペア計測結果 (`SOFEL_PAIRED_MS=500`, `PAIRED_BASE=1`, 43 項目, 対 `0b12bde5`)

- `ALL (43)`: `cyc_d=0.9979`, `ins_d=0.9976`, `cyc/HB 0.2972 -> 0.2955`, `ins/HB 0.3010 -> 0.3004`。
- `WARM (22)`: `cyc_d=0.9966`, `ins_d=0.9939`, `cyc/HB 0.4027 -> 0.4001`, `ins/HB 0.4036 -> 0.4011` (`ins/HB > 0.50` は 10 件から 9 件へ減少)。
- `COLD (21)`: `cyc_d=0.9993`, `ins_d=1.0015`, `cyc/HB 0.2162 -> 0.2151`, `ins/HB 0.2214 -> 0.2219` (`> 0.50` は 0 件を維持)。
- `extra/hebrew`: `cyc_d=0.9732` (-2.68%), `ins_d=0.9790` (-2.10%), `cyc/HB 0.5481 -> 0.5289`, `ins/HB 0.5760 -> 0.5639`。
- `extra/myanmar`: `cyc_d=0.9775` (-2.25%), `ins_d=0.9710` (-2.90%), `cyc/HB 0.5732 -> 0.5579`, `ins/HB 0.6308 -> 0.6125`。
- `extra/arabic`: `ins_d=0.9932` (-0.68%), `ins/HB 0.7607 -> 0.7556`。
- `extra/source-serif`: `cyc_d=0.9001`, `ins_d=0.9683`, `cyc/HB 0.4873 -> 0.4449`, `ins/HB 0.5086 -> 0.4926` (`ins/HB <= 0.50` 反転)。
- `extra/amstelvar`: `cyc_d=0.9252`, `ins_d=0.9542`, `cyc/HB 0.4394 -> 0.4108`, `ins/HB 0.4845 -> 0.4623`。

## テスト設計

- `adr0500_i1_utf8_two_byte_fast_path_matches_next`: `crates/sofel-shape/src/utf.rs` で I1 を検証する。
- `adr0500_i2_short_ligature_raw_header_coverage_fmt2_and_zero_offset_parity`: `crates/sofel-shape/src/layout/apply.rs` で I2 を検証する。
- `adr0500_i3_pure_pause_skip_mask_union_matches_eager_myanmar_and_arabic_stch`: `crates/sofel-shape/tests/adr0500_utf8_ligature_pause_shaper_dirty.rs` で I3 を検証する。
- `adr0500_i4_shaper_dirty_exemption_and_buffer_reuse_contamination_parity`: `crates/sofel-shape/tests/adr0500_utf8_ligature_pause_shaper_dirty.rs` で I4 を検証する。

## 受けいれ条件

- A1: `cargo +1.99 test -p sofel-shape`、`shape_random_agrees_with_harfbuzz`、および `sofel-bench --once --filter "shaping"` の 43 項目すべてが合格する。
- A2: `scripts/check-deps.sh`、`scripts/check-test-names.sh`、`scripts/ci/count-test-skips.sh` (`0`)、`scripts/check-capi.sh` (`2442`)、および `adr-guard` の全検査が合格し、公開 `API` や C 言語 `ABI` の変更がない。
- A3: `0b12bde5` との 500ms ペア計測で `ALL ins_d < 1.0` かつ `WARM ins_d < 1.0` を満たし、`extra/hebrew` と `extra/myanmar` で命令数およびサイクルの両方が有意に改善する。

## 参考文献

- [root ADR 0003](0003-crate-layers.md)
- [root ADR 0020](0020-shaping-foundation.md)
- [root ADR 0494](0494-sanitize-pair-mark-headers-known-marks-and-ignorable-gc-mask.md)
- [root ADR 0497](0497-chain-fmt3-single-pass-known-marks-fused-rotate-and-sequence-sync.md)
- [root ADR 0499](0499-zero-dm-range-tail-column-reverse-output-match-clip-and-shaper-scans.md)
