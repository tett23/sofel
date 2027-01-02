# ADR 0492: `apply_known_marks` 走査、`anchor_fmt3_devices` 直接検証、および `SoaColumns` 短区間演算

Status: accepted-pending
Date: 2027-01-02
Tags: shape, read, gpos, sanitize, buffer, performance

## 文脈

[root ADR 0491](0491-cold-coverage-memo-digest-second-and-short-ligature-soa.md) の実装後も、`shaping` 43 項目の HarfBuzz 15.1.0 対比較ベンチマーク (`79b01828`) には比 `> 0.50` の項目がサイクル比で 12 件 (`WARM` 8 件、`COLD` 4 件)、命令数比で 14 件 (`WARM` 10 件、`COLD` 4 件) 残っていた。

`prof_shape` によるホットスポット分析では、ウォーム整形とコールド整形の双方に 8 件の候補 (`T1` から `T8`) が特定された。
ウォーム整形の候補は、ルール実行時の `PackedChainCache` および `RuleForeCache` のパス内再利用とスライス境界検査統合 (`T1`)、`apply_marks` の走査巻き上げと `mark_target` および `place_mark` の高速経路 (`T2`)、ならびに `SoaColumns` の短区間 `rotate_right`、`reverse_range`、および `copy_within` (`T7`) である。
コールド整形の候補は、`san::lookups::anchor_fmt3_devices` の `Device::new` 回避と `marks_fmt1` の連続オフセットメモ (`T3`)、`san::children::chain_body` の形式 2 特化と形式 3 オフセット引き継ぎおよび `single_coverage_budget` 予算差し引き統合 (`T4`)、`ColdBufferUnique::hit_mask_memo` の世代タグ化と 128 スロット化および形式 1 と 2 の線形および分岐なし二分探索 (`T5`)、`or_empty` および `follow` と `coverage_at` のインライン展開と `Coverage::get` 探索改善 (`T6`)、ならびに `MapBuilder::compile` のステージ別単一走査 (`T8`) である。

本 ADR は公開 API と C ABI を一切変更せず、`T1` から `T8` (および `T1b`、`T3a` と `T3b`、`T6a` と `T6b` の分解実験) を個別および統合で `79b01828` (`root ADR 0491` HEAD) とペア比較 (`SOFEL_PAIRED_MS=250`, `--filter "shaping"`, 43 項目) し、命令数比とサイクル比の両面で優位かつ退行のない最適化だけを採用した結果を記録する。

以下の本文と表では、次の略語を用いる。
`cyc_d` はベースライン `79b01828` に対する `sofel` の CPU サイクル比、`ins_d` は同じく命令数比、`cyc/HB` と `ins/HB` は HarfBuzz 15.1.0 に対するサイクル比と命令数比、`tlp` は入力テキスト `fa-thelittleprince.txt` を指す。

## 決定

全 8 実験と分解実験を個別評価した結果、**`T2 + T3a + T7`** の 3 件のみを採用し、**`T1` (`T1b` 含む)、`T3b`、`T4`、`T5`、`T6` (`T6a` および `T6b`)、および `T8`** はすべて破棄して元に戻した。

1. **`T2` (`apply_known_marks`、`mark_target` 直前グリフ高速経路、および `place_mark` 非カーシブ判定, 採用)**:
   - `T2a` として、`crates/sofel-shape/src/layout/pair_cache.rs` の `PairCache` に `raw_mark_slots` と `probe_mark_slice` (`Slots::probe_slice` 委譲) を追加する。`crates/sofel-shape/src/layout/apply.rs` の `apply_marks` は `!per_syllable && !have_output && HAS_DEFAULT_IGNORABLES == 0 && u16::try_from(index).is_ok_and(|u| u >> 15 == 0) && lc.column_word == word` の条件で `apply_known_marks` を呼び出す。`apply_known_marks` は `clean_tail >= len` と `col_len >= len` を確認した上で `column` スライスと `mark_slots` スライスをループ外へ巻き上げ、キャッシュミス時または `MarkTarget::Unclear` 時のみ借用を解放して従来の `ensure_lazy_subs_for_apply` と `apply_lazy_lookup_at` 経路へ戻る。
   - `T2b` として、`crates/sofel-shape/src/layout/gpos.rs` の `mark_target` で `HAS_DEFAULT_IGNORABLES == 0 && idx > 0` のとき直前位置 `at = idx - 1` を検査し、`MarkBase` と `MarkLig` では `IGNORE_MARKS` 非スキップかつマスク一致かつ `!multiplied_at(at)` なら `find_base` を省いて `last_base` と `last_base_until` を同期し、`MarkMark` では `props == 0` かつマスク一致かつ `is_mark_at(at)` かつ `marks_go_together` なら `iter_prev` を省く。
   - `T2c` として、`crates/sofel-shape/src/layout/gpos.rs` の `place_mark` で `pos[glyph_pos]` の `attach_type & ATTACH_TYPE_CURSIVE == 0 || attach_chain == 0` を満たす場合に `resolve_cross_offset` を呼ばず直接交差軸オフセットを取り出す。
2. **`T3a` (`san::lookups::anchor_fmt3_devices` の `Device::new` 回避, 採用)**:
   - `crates/sofel-read/src/layout/sanitize/lookups.rs` の `anchor_fmt3_devices` は `#[inline(never)]` ([root ADR 0474](0474-anchor-fmt3-rem-rules-side-scan-and-deferred-font-float-scale.md)) を保ったままクロージャと `Device::new` の構築を外し、`first_chunk::<6>()` から `startSize`、`endSize`、`deltaFormat` を直接読み取る。
   - `deltaFormat` が `1..=3` のときは `crate::device::size` で必要バイト数を算出して境界検査と `take_rem` を行い、それ以外の形式 (`0x8000` の `VariationIndex` を含む) は 6 バイト境界のみ確認して予算消費 `0` とする。`deltaFormat` が `1..=3` かつ `x_off == y_off != 0` のときはサイズ検証を共有しつつ `take_rem` による減算は厳密に 2 回行い、[root ADR 0059](0059-layout-sanitizer-diagnostics.md) の I1 と同じ予算消費を保つ。
   - 一方、後半案 `T3b` (`marks_fmt1` の連続 `(prev_off, prev_cost)` キャッシュ) は `Roboto-Regular` コールド項目で `+3.32%` と `+1.81%` の命令数退行を招いたため破棄した。
3. **`T7` (`SoaColumns` 短区間 `rotate_right`、`reverse_range`、および `copy_within`, 採用)**:
   - `crates/sofel-shape/src/buffer.rs` の `SoaColumns::rotate_right` は `end <= len`、`k % len`、および `k` と長さによる分岐を 7 列ループの外へ巻き上げ、`k == 2 && len <= 16` に 1 パス右シフト (`rotate_right_2_short`) を適用する。
   - `SoaColumns::reverse_range` は `len <= 32` で 7 列を 1 ループで反転し、`SoaColumns::copy_within` は `n <= 4` で重複方向 (`dst < src_start` は順方向、`dst > src_start` は逆方向) を保った要素コピーを行い `memmove` 呼び出しを省く。

### 各小実験の結果と採否

すべての個別実験はベースライン `79b01828` (`root ADR 0491` HEAD) の固定バイナリとのペア実行 (`SOFEL_PAIRED_MS=250`, `--filter "shaping"`, 43 項目) で評価した。

| 実験 | 内容 | 採否 | `ALL` (`cyc_d` / `ins_d`) | `WARM` (`cyc_d` / `ins_d`) | `COLD` (`cyc_d` / `ins_d`) | 主な変動 (`ins_d` 等) と判断理由 |
| --- | --- | --- | --- | --- | --- | --- |
| `T1` | `apply_forward` 内 `Option<PackedChainCache>` 再利用と `split_at_checked` | 破棄 | `0.9980` / `1.0007` | `0.9990` / `1.0019` | `0.9970` / `0.9994` | `Gulzar tlp` `+0.92%`、`SourceSerif` `+0.74%`、`Roboto` `+0.67%` (`apply_forward` スタック増大と引数追加)、`Urdu` 改善なし |
| `T1b` | `apply_packed_chain_units` と `apply_rule_classes_units` の `split_at_checked` のみ | 破棄 | `0.9970` / `1.0014` | `0.9908` / `1.0010` | `1.0037` / `1.0019` | `Gulzar tlp` `+1.83%`、`SourceSerif first` `+1.33%` (境界分岐増) |
| `T2` | `apply_known_marks` + `mark_target` 直前判定 + `place_mark` 非カーシブ分岐 | **採用** | `0.9844` / `0.9951` | `0.9754` / `0.9910` | `0.9939` / `0.9994` | `extra/arabic` `-8.63%` (`cyc_d=0.9406`)、`extra/hebrew` `-6.71%` (`cyc_d=0.9275`)、`Urdu fa-words` `-1.19%`、退行なし |
| `T3` | `T3a` (`anchor_fmt3_devices`) + `T3b` (`marks_fmt1` `(prev_off, prev_cost)`) | 分解 | `0.9943` / `0.9947` | `0.9877` / `0.9998` | `1.0012` / `0.9894` | `extra/arabic first` `-9.16%` 改善と `Roboto en-words first` `+3.32%` 退行が混在したため分離 |
| `T3a` | `anchor_fmt3_devices` で `Device::new` を回避 | **採用** | `0.9971` / `0.9928` | `1.0024` / `1.0000` | `0.9916` / `0.9854` | `extra/arabic first` `-9.82%`、`extra/hebrew first` `-5.17%`、`extra/khmer first` `-4.24%`、`extra/devanagari first` `-3.27%`、退行なし |
| `T4` | `chain_body` fmt 2 特化 + fmt 3 引き継ぎ + `single_coverage_budget` 統合 | 破棄 | `1.0029` / `1.0019` | `0.9997` / `0.9999` | `1.0062` / `1.0040` | `Urdu fa-words first` `+3.60%`、`Urdu tlp first` `+2.45%`、`SourceSerif first` `+1.35%` |
| `T5` | `ColdBufferUnique` `cov_gen` + 128 スロット + fmt 1 と 2 高速探索 | 破棄 | `1.0025` / `0.9998` | `1.0039` / `1.0002` | `1.0010` / `0.9993` | `extra/balinese first` `-1.83%` に対し `hi-words` `+0.62%`、`COLD cyc_d=1.0010` (128 スロット初期化費超過) |
| `T6a` | `follow` と `or_empty` と `Coverage::new` のインライン展開 | 破棄 | `1.0104` / `1.0023` | `1.0182` / `1.0004` | `1.0023` / `1.0042` | `extra/balinese first` `+1.74%`、`Gulzar fa-words first` `+1.06%`、`Amiri tlp first` `+0.97%` (命令展開膨張) |
| `T6b` | `Coverage::get` fmt 1 と 2 の `<= 6` 線形および分岐なし二分探索 | 破棄 | `1.0066` / `1.0002` | `1.0004` / `0.9999` | `1.0130` / `1.0005` | 効果なし (`COLD cyc_d=1.0130`) |
| `T7` | `SoaColumns` `rotate_right` + `reverse_range` + `copy_within` 短区間最適化 | **採用** | `0.9965` / `0.9965` | `0.9969` / `0.9948` | `0.9962` / `0.9983` | `extra/khmer` `-3.75%` (`cyc_d=0.9357`)、`extra/balinese` `-1.46%` (`cyc_d=0.9610`)、`extra/myanmar` `-1.42%`、退行なし |
| `T8` | `MapBuilder::compile` のステージ別単一走査 | 破棄 | `0.9891` / `1.0003` | `0.9828` / `0.9992` | `0.9958` / `1.0014` | `hi-words first` `+1.11%`、`extra/khmer first` `+0.90%`、`extra/source-serif first` `+0.74%` (`staged` 確保と整列費用超過) |

## 実装すること

1. **`crates/sofel-shape/src/layout/pair_cache.rs`**:
   - `PairCache::raw_mark_slots` と `PairCache::probe_mark_slice` を追加し、`Slots::probe_slice` へ委譲する。
2. **`crates/sofel-shape/src/layout/apply.rs`**:
   - `apply_known_marks` (`clean_tail >= len` および `col_len >= len` の検証を含む) と `cold_lig_id`、`cold_lig_comp`、および `marks_go_together_cold` を追加し、`apply_marks` から `!per_syllable && !have_output && HAS_DEFAULT_IGNORABLES == 0 && u16::try_from(index).is_ok_and(|u| u >> 15 == 0) && lc.column_word == (index >> 6)` の条件で呼び出す。
   - `class_cache_tests` に `adr0492_i1_apply_known_marks_max_ops_and_cursive_parent_parity` を追加する。
3. **`crates/sofel-shape/src/layout/gpos.rs`**:
   - `mark_target` に `HAS_DEFAULT_IGNORABLES == 0 && idx > 0` の直前グリフ高速判定 (`MarkMark` かつ `props == 0` 経路、および `MarkBase` と `MarkLig` での `last_base` と `last_base_until` 同期) を追加する。
   - `place_mark` に非カーシブ基底 (`attach_type & ATTACH_TYPE_CURSIVE == 0 || attach_chain == 0`) 時の直接オフセット読み取りを追加する。
4. **`crates/sofel-read/src/layout/sanitize/lookups.rs`**:
   - `anchor_fmt3_devices` を `Device::new` を使わない直接 `first_chunk::<6>()` 検査へ置き換え、`adr0492_tests::adr0492_i2_anchor_fmt3_devices_budget_dedup_variation_and_short_device` を追加する。
5. **`crates/sofel-shape/src/buffer.rs`**:
   - `rotate_right_1_short`、`rotate_right_2_short`、`rotate_right_1_long` を切り出し、`SoaColumns::rotate_right`、`SoaColumns::reverse_range`、および `SoaColumns::copy_within` に短区間高速経路を実装する。
   - `tests` に `adr0492_i3_soa_columns_rotate_reverse_copy_within_parity` を追加する。
6. **結合およびゼロアロケーションテスト追加**:
   - `crates/sofel-read/tests/adr0492_anchor_device_budget.rs` (`I2`)、`crates/sofel-shape/tests/adr0492_mark_paths.rs` (`I1`)、および `crates/sofel-shape/tests/adr0492_zero_alloc.rs` (`I4`) を追加する。

## 実装しないこと

- `sofel-read`、`sofel-font`、`sofel-shape`、`sofel-capi` を含む公開 API、構造体公開フィールド、および C ABI シンボルは一切変更しない。
- 破棄した `T1` (`T1b` 含む)、`T3b`、`T4`、`T5`、`T6` (`T6a` と `T6b`)、および `T8` のコードは一切残さない。

## 不変条件

- **I1 (`apply_known_marks`、`mark_target` 直前判定、および `place_mark` 非カーシブ経路の整合)**:
  `MarkBase`、`MarkLig`、および `MarkMark` のウォーム高速経路 (`apply_known_marks`、`mark_target` の直前グリフ判定、および `place_mark` の非カーシブ基底オフセット取得) は、直前非スキップ基底、介在マークによるスキップ、`MarkFilteringSet`、`CursivePos` 基底と非カーシブ基底、`MultipleSubst` 由来グリフ (`multiplied_at`)、`have_output == true`、全 4 `ClusterLevel` (`UNSAFE_TO_BREAK` と `max_ops` 境界含む)、および部分マスク不一致のすべてで `with_eager_lookups()` および `TRACK_UNSAFE = true` と完全に一致しなければならない。
- **I2 (`anchor_fmt3_devices` の予算消費と [root ADR 0059](0059-layout-sanitizer-diagnostics.md) I1 整合)**:
  `anchor_fmt3_devices` は、`x_off == y_off` の重複オフセットでもデバイスサイズ分を 2 回 `take_rem` で消費し、`x_off` 成功後に `y_off` が短小または予算不足で失敗したときは `x_off` 減算後の残余または 0 を返す規則に従い、`VariationIndex` (`0x8000`) は 6 バイト境界のみ要求して予算消費 `0` とし、6 バイト未満またはデルタ配列不足の不正 `Device` を拒否して従来の `Device::new` 経路と一致しなければならない。
- **I3 (`SoaColumns` の短区間 `rotate_right`、`reverse_range`、および `copy_within` 整合)**:
  `SoaColumns::rotate_right` (`k = 0, 1, 2, 3`, `len = 0, 1, 2, 16, 17`)、`SoaColumns::reverse_range` (`len = 0, 1, 32, 33`)、および `SoaColumns::copy_within` (`n = 0..=5` の前方重複と後方重複) は、全 7 列について要素単位の標準スライス演算 (`slice::rotate_right`、`slice::reverse`、`slice::copy_within`) と完全に一致しなければならない。
- **I4 (安全性、不変制約、`#![no_std]`、およびウォームゼロアロケーション)**:
  全ライブラリクレートで `#![no_std]` (`extern crate alloc`) と `#![forbid(unsafe_code)]` を維持し、共有構造体に内部可変性を入れず ([root ADR 0003](0003-crate-layers.md)、部分置換済みだが内部可変性禁止の節は有効)、ウォーム再利用された `UnicodeBuffer` での `apply_known_marks` 経路がヒープ割り当て `0` 回で動作しなければならない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `apply_known_marks` でカーシブ接続された基底と非カーシブ基底にマークを接続し、`max_ops = -1..=6` と全 4 `ClusterLevel` を走査する | `apply_marks` 通常経路と出力フラグ、位置、`max_ops`、`successful` がすべて一致する | `I1` |
| `MarkMark` の `MarkFilteringSet` により直前マークがスキップされ、さらに前のマークへ接続する | 通常経路 (`with_eager_lookups()` および `TRACK_UNSAFE = true`) と同じ接続先と位置を出力する | `I1` |
| `Anchor` fmt 3 で `x_off == y_off != 0`、`VariationIndex` (`0x8000`)、および `x_off` 成功後に `y_off` が 6 バイト未満または予算枯渇となる入力を検証する | 重複時は 2 回 `take_rem` し、`VariationIndex` はコスト `0`、失敗時は `x_off` 減算後または `0` の残余で拒否する | `I2` |
| `SoaColumns` で `rotate_right` (`k=0..=3`, `len=0,1,2,16,17`)、`reverse_range` (`len=0,1,32,33`)、および `copy_within` (`n=0..=5`, 前後重複) を実行する | 全 7 列の内容が標準スライス操作の参照実装と完全に一致する | `I3` |
| ウォーム再利用された `UnicodeBuffer` で `MarkBase` と `MarkMark` の整形を実行する | `CountingAlloc` で計測したヒープ割り当てが `0` 回で期待グリフと位置を返す | `I4` |

## トレードオフ

- `apply_known_marks` と `SoaColumns` 短区間高速経路の追加によりコード量は増えるが、両者は独立した小関数として分離されており、公開 API と既存の中立経路へは影響を与えない。
- 共有ホットパスへ無条件のスタック確保や事前整列を追加する案 (`T1`、`T5`、`T8`) および小さな補助関数を過度にインライン化する案 (`T3b`、`T4`、`T6`) は、対象外のフォントで命令数やコードサイズを悪化させたため採用しない。

## 結果

採用 3 件 (`T2 + T3a + T7`) を統合し、ベースライン `79b01828` (`root ADR 0491` HEAD) とペア比較 (`SOFEL_PAIRED_MS=250`, `--filter "shaping"`, 43 項目) した最終結果は次のとおりである。

| 区分 | 件数 | `cyc_d` | `ins_d` | `cyc/HB` 推移 | `ins/HB` 推移 |
| --- | --- | --- | --- | --- | --- |
| `ALL` | 43 | `0.9777` (`-2.23%`) | `0.9855` (`-1.45%`) | `0.3167 -> 0.3147` | `0.3247 -> 0.3203` |
| `WARM` | 22 | `0.9742` (`-2.58%`) | `0.9857` (`-1.43%`) | `0.4058 -> 0.4055` | `0.4240 -> 0.4182` |
| `COLD` | 21 | `0.9814` (`-1.86%`) | `0.9853` (`-1.47%`) | `0.2443 -> 0.2412` | `0.2455 -> 0.2422` |

HarfBuzz 比 `> 0.50` の項目数は `cyc/HB` が `12 -> 12` (`WARM 8 -> 8`, `COLD 4 -> 4`)、`ins/HB` が `14 -> 14` (`WARM 10 -> 10`, `COLD 4 -> 4`) で横ばいとなったが、対象の 4 項目 (`extra/arabic` WARM と COLD、`extra/hebrew` WARM と COLD) を中心に大きく前進した。
主な改善は、`extra/arabic` COLD (`ins_d=0.9005`, `cyc_d=0.9290`, `ins/HB 0.6368 -> 0.5795`)、`extra/arabic` WARM (`ins_d=0.9095`, `cyc_d=0.9468`, `ins/HB 0.8831 -> 0.8031`)、`extra/hebrew` WARM (`ins_d=0.9262`, `cyc_d=0.9200`, `ins/HB 0.6702 -> 0.6208`)、`extra/hebrew` COLD (`ins_d=0.9451`, `cyc_d=0.9176`, `ins/HB 0.5451 -> 0.5174`)、`extra/khmer` COLD (`ins_d=0.9554`, `cyc_d=0.9458`)、`extra/khmer` WARM (`ins_d=0.9625`, `cyc_d=0.9404`)、`extra/devanagari` COLD (`ins_d=0.9688`)、`SourceSerifVariable-Roman react-dom` COLD (`ins_d=0.9699`)、`extra/myanmar` COLD (`ins_d=0.9710`)、`extra/balinese` WARM (`ins_d=0.9774`)、`extra/myanmar` WARM (`ins_d=0.9781`)、`NotoNastaliqUrdu-Regular fa-words` WARM (`ins_d=0.9823`)、および `NotoSansDevanagari-Regular hi-words` WARM (`ins_d=0.9858`) である。
命令数比の退行は最大の `Roboto-Regular en-words` COLD でも `+0.95%` (`106277 -> 107285`、`cyc_d=0.9805`) に収まった。

## テスト設計

- `crates/sofel-shape/src/layout/apply.rs` (`class_cache_tests`):
  1. `adr0492_i1_apply_known_marks_max_ops_and_cursive_parent_parity`: `apply_known_marks` 経路と通常 `apply_marks` 経路を、`max_ops = -1..=6`、全 4 `ClusterLevel`、非単調クラスタ `[2, 0, 1, 3]`、`have_output = true` 直接呼び出し、およびカーシブ親と非カーシブ親の双方について比較し、出力マスクと位置および `max_ops` の一致を検証する。
- `crates/sofel-shape/tests/adr0492_mark_paths.rs`:
  1. `adr0492_i1_mark_base_mark_mark_cursive_and_mark_set_parity`: `MarkBase`、`MarkMark`、`CursivePos` 親と非カーシブ親、`MarkFilteringSet` によるスキップ、`MultipleSubst` (`multiplied_at`)、および部分マスク不一致について、ウォーム再利用出力の具体座標 (`MarkFilteringSet` によるスキップ先 `20` とカーシブ親 `11->12` を含む) と、`with_eager_lookups()` および `TRACK_UNSAFE = true` との一致を検証する。
  2. `adr0492_i1_mark_lig_after_gsub_parity`: GSUB が `have_output` を既定値へ戻した後の `MarkLig` について、非ゼロ成分 (`component > 0`) を含む具体座標と `with_eager_lookups()` および `TRACK_UNSAFE = true` との一致を検証する。
- `crates/sofel-shape/tests/adr0492_zero_alloc.rs`:
  1. `adr0492_i4_warm_apply_known_marks_zero_alloc`: `CountingAlloc` によりウォーム `apply_known_marks` 経路 (`MarkBase` と `MarkMark`) のヒープ割り当て回数が `0` であり期待グリフと位置を出力することを検証する。
- `crates/sofel-read/src/layout/sanitize/lookups.rs` (`adr0492_tests`):
  1. `adr0492_i2_anchor_fmt3_devices_budget_dedup_variation_and_short_device`: `x_off == y_off` 重複 2 回減算、境界枯渇、`VariationIndex` (`0x8000`) コスト `0`、短小不正 `Device`、および `x_off` 成功後の `y_off` 失敗時の残余予算を検証する。
- `crates/sofel-read/tests/adr0492_anchor_device_budget.rs`:
  1. `adr0492_i2_assess_anchor_fmt3_dedup_variation_and_malformed_device`: `assess` を通して `GPOS MarkBase` 内 `Anchor` fmt 3 の重複デバイス、`VariationIndex`、短小デバイス、および切り詰めデバイスの採否を検証する。
- `crates/sofel-shape/src/buffer.rs` (`tests`):
  1. `adr0492_i3_soa_columns_rotate_reverse_copy_within_parity`: `SoaColumns` 全 7 列で `rotate_right` (`k=0..=3`, `len=0,1,2,16,17`)、`reverse_range` (`len=0,1,32,33`)、および `copy_within` (`n=0..=5`, 前方および後方重複) が標準スライス操作と一致することを検証する。

## 受けいれ条件

- `cargo +1.99 fmt --check` および `cargo +1.99 clippy -p sofel-shape -p sofel-read --all-targets -- -D warnings` が通ること。
- `cargo +1.99 test -p sofel-read` (`adr0438_sanitize_memo`、`adr0486_sanitizer_matrix`、および `adr0492_anchor_device_budget` 含む)、`cargo +1.99 test -p sofel-shape` (`adr0490_*`、`adr0491_*`、および `adr0492_*` 含む)、および `shape_random_agrees_with_harfbuzz` が全件通過すること。
- `sofel-bench --once --filter "shaping"` で HarfBuzz との出力一致 43/43 が通ること。
- `sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh` (`0`)、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` (`2442`)、および `adr-guard` (`check-status`、`check-numbers`、`links`、`check-range --allow-status 79b01828 HEAD`) がすべて通ること。

## 参考文献

なし
