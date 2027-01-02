# ADR 0494: 構文検査のヘッダ統合とクラス重複共有、`apply_known_marks` 巻き上げ、および既定無視文字の文字種別マスク

Status: accepted-pending
Date: 2027-01-02
Tags: shape, read, gpos, sanitize, normalize, performance

## 文脈

以下の本文と表では、次の略語を用いる。
`cyc_d` はベースライン `0c803467` ([root ADR 0493](0493-anchor-variation-known-marks-present-and-short-ligatures.md) 時点の実装) に対する `sofel` の CPU サイクル比である。
`ins_d` は同じく `0c803467` に対する `sofel` の命令数比である。
`cyc/HB` と `ins/HB` は HarfBuzz 15.1.0 に対するサイクル比と命令数比、`ALL` は全 43 項目の幾何平均、`WARM` は初回以外のウォーム整形 22 項目、`COLD` は `first shaping` で始まるコールド整形 21 項目、`tlp` は入力テキスト `fa-thelittleprince.txt` を指す。
`GSUB` と `GPOS` は OpenType の Glyph Substitution Table と Glyph Positioning Table、`GDEF` は Glyph Definition Table、`GC` は Unicode の General Category (`sofel_unicode::GeneralCategory`)、`SoA` は Structure of Arrays レイアウト (`SoaColumns`)、`API` は公開インタフェース、`ABI` は C バイナリインタフェースである。

[root ADR 0493](0493-anchor-variation-known-marks-present-and-short-ligatures.md) の実装後も、`shaping` 43 項目の HarfBuzz 15.1.0 対比較ベンチマーク (`0c803467`) には、サイクル比 `> 0.50` の項目が 12 件 (`WARM` 8 件、`COLD` 4 件)、命令数比 `> 0.50` の項目が 14 件 (`WARM` 10 件、`COLD` 4 件) 残っていた。

プロファイルとコード分析から、コールド経路 3 件 (`V1` から `V3`) とウォーム経路 5 件 (`V4` から `V8`、うち `V7` を `V7a` と `V7b` に分割) の計 9 実験を抽出した。
本 ADR は `API` と `ABI` を変更せず、全 9 実験を個別に `0c803467` とペア比較 (`SOFEL_PAIRED_MS=250`, `--filter "shaping"`, 43 項目) し、命令数比とサイクル比の両面で確実に優位な最適化だけを採用した結果を記録する。

## 決定

全 9 実験を個別評価した結果、**`V3 + V4 + V6`** の 3 件のみを採用し、**`V1`、`V2`、`V5`、`V7a`、`V7b`、および `V8`** は命令数の退行または無改善のため破棄して元に戻した。

1. **`V3` (`sanitize::lookups` の `PAIR` 形式 1 と 2 および `MARK_*` 形式 1 のヘッダ参照統合, 採用)**:
   - `crates/sofel-read/src/layout/sanitize/lookups.rs` の `subtable_body_const` において、`gpos::PAIR` 形式 1 の 8 バイト境界検査と `data.get(8..)` による `PairSetCount` 読み出しを単一の `data.first_chunk::<10>()` へ統合する。
   - 同じく `gpos::PAIR` 形式 2 では `cd1 == cd2 != 0` のとき `class_bytes_cost` を 1 回だけ計算しつつ、`Cost::Bytes(n)` に対する `take_rem` 呼び出しは 2 回維持して [root ADR 0059](0059-layout-sanitizer-diagnostics.md) I1 と同一の予算消費を保つ。
   - `POSITIONING && matches!(TY, 4..=6)` の `!wide` (`MARK_*` 形式 1) では、前段の 12 バイト長検査を通過した後に `data.first_chunk::<12>()` を 1 回だけ読み取り、`cov_off` と `cov2_off` を確認した上で同一スライス `hdr` を直接 `marks_fmt1` へ渡す。
2. **`V4` (`apply_known_marks` の状態巻き上げ、マーク種別判定省略、および `apply_marks` 重複検査除去, 採用)**:
   - `crates/sofel-shape/src/layout/apply.rs` の `apply_known_marks` で `c.last_base` と `c.last_base_until` をローカル変数へ巻き上げ、状態変更後の各出口 (`KNOWN_FALLBACK` と `KNOWN_DONE`) で 1 回だけ書き戻す。
   - `MarkMark` かつ `props != 0` ループでは `use_mark_set` (`props & USE_MARK_FILTERING_SET != 0`) が真のときだけ `cps.get(at)` と `mark_pages` を参照し、`!use_mark_set` 時 (`MarkAttachmentType` のみまたは `props & mat == 0`) は `gp_at` ビット比較または無条件通過として `cps.get(at)` と `mark_pages` を参照しない。
   - `apply_marks` 入口で `c.buffer.successful` 確認と `can_known_marks` 判定 (`clean_tail >= len`、`!lc.present.is_empty()`、`lc.glyph_lookups.get(GPOS).is_some()`、および `col_len >= len`) を行い、ループ先頭の `if can_known_marks && c.buffer.successful` で `apply_known_marks` 側の重複前提検査を除去しつつ `!successful` 時の再入を防止する。
3. **`V6` (`compute_unicode_props` の既定無視文字 `GC` ビットマスク制限, 採用)**:
   - `crates/sofel-shape/src/normalize.rs` に `DEFAULT_IGNORABLE_GC_MASK` (`Format | Unassigned | NonspacingMark`) を定義し、`compute_unicode_props` で `((1u32 << (gc as u8)) & DEFAULT_IGNORABLE_GC_MASK) != 0` を満たすときだけ `unicode::is_default_ignorable(u)` を呼び出す。
   - 全 Unicode スカラ値範囲 `0..=0x10FFFF` に対する網羅テスト (`adr0494_i3_default_ignorable_gc_mask_exhaustive`) により、`is_default_ignorable` が真となる符号位置の `GC` が上記 3 種別に限られ、出力とフラグがマスクなし実装と全件一致することを検証する。

### 各小実験の結果と採否

すべての個別実験は `0c803467` 固定バイナリとのペア実行 (`SOFEL_PAIRED_MS=250`, `--filter "shaping"`, 43 項目) で評価した。

| 実験 | 内容 | 採否 | `ALL` (`cyc_d` / `ins_d`) | `WARM` (`cyc_d` / `ins_d`) | `COLD` (`cyc_d` / `ins_d`) | 主な変動 (`ins_d` 等) と判断理由 |
| --- | --- | --- | --- | --- | --- | --- |
| `V1` | `marks_fmt1` の `VariationIndex` 連続オフセット重複スキップ | 破棄 | `0.9920` / `1.0017` | `0.9861` / `0.9999` | `0.9982` / `1.0037` | `extra/hebrew` COLD `+1.11%`、`extra/arabic` COLD `+2.20%` (ループ肥大化) |
| `V2` | `ColdBufferUnique` に `cp_bloom` 追加と `num_records() <= 2` メモ迂回 | 破棄 | `0.9961` / `1.0021` | `0.9947` / `0.9998` | `0.9976` / `1.0046` | `Gulzar tlp` COLD `+2.39%`、`extra/balinese` COLD `+1.58%` (`ensure` 費用増) |
| `V3` | `pair_pos` 形式 1 と 2 の共有化および `MARK_*` 形式 1 ヘッダ統合 | **採用** | `0.9756` / `0.9989` | `0.9591` / `0.9993` | `0.9932` / `0.9985` | `extra/arabic` COLD `-0.63%`、`Roboto tlp` COLD `-0.89%`、退行なし |
| `V4` | `apply_known_marks` `last_base` 巻き上げ、`MarkMark` 省参照、重複検査除去 | **採用** | `0.9946` / `0.9992` | `0.9947` / `0.9988` | `0.9945` / `0.9997` | `extra/hebrew` WARM `-0.94%`、`extra/arabic` WARM `-0.93%`、退行なし |
| `V5` | `HEBREW_SWAP` の `no_mark_attach` 分離と `lazy_cache.take()` 遅延 | 破棄 | `1.0005` / `1.0011` | `0.9939` / `1.0002` | `1.0075` / `1.0021` | `extra/hebrew` WARM `ins_d=1.0001` で改善せず `COLD` `+0.92%` |
| `V6` | `compute_unicode_props` の `DEFAULT_IGNORABLE_GC_MASK` 制限 | **採用** | `0.9926` / `0.9984` | `0.9859` / `0.9985` | `0.9997` / `0.9983` | `extra/khmer` WARM `-0.42%`、`Urdu fa-words` WARM `-0.37%`、退行なし |
| `V7a` | `apply_short_ligature_soa` の `GDEF` 同期巻き上げと複数サブテーブル拡張 | 破棄 | `1.0332` / `1.0028` | `1.0645` / `1.0023` | `1.0013` / `1.0034` | `Urdu fa-words` `+1.33%`、`SourceSerif` COLD `+2.81%` |
| `V7b` | `apply_lazy_other_gsub` での `GSUB Multiple` `parsed_cache` 経由化 | 破棄 | `1.0007` / `1.0000` | `1.0026` / `0.9993` | `0.9987` / `1.0008` | `Amiri tlp` `-2.16%` に対し `extra/arabic` WARM `+1.58%`、`ALL` 無改善 |
| `V8` | `apply_by_rules` の `bytes` と `masks_and` 引数渡しおよび `win_in_slots` 遅延 | 破棄 | `0.9882` / `1.0012` | `0.9819` / `1.0026` | `0.9949` / `0.9998` | `Gulzar fa-words` `+1.35%`、`Amiri tlp` `+0.73%` (レジスタ圧迫) |

## 実装すること

1. **`crates/sofel-read/src/layout/sanitize/lookups.rs`**:
   - `subtable_body_const` の `gpos::PAIR` 形式 1 を `first_chunk::<10>()` 化し、形式 2 の `cd1 == cd2 != 0` で `class_bytes_cost` を 1 回計算して `take_rem` を 2 回呼び、形式 1 `MARK_*` で `first_chunk::<12>()` を `marks_fmt1` と共有する。
   - `adr0493_tests::adr0494_i1_pair_pos_and_mark_fmt1_budget_parity` を追加する。
2. **`crates/sofel-shape/src/layout/apply.rs` と `crates/sofel-shape/tests/adr0494_fast_paths.rs`**:
   - `apply_known_marks` で `last_base` と `last_base_until` をローカル変数化し、`MarkMark` `props != 0` で `USE_MARK_FILTERING_SET` 非設定時に `cps.get(at)` と `mark_pages` をスキップし、`apply_marks` で `can_known_marks && c.buffer.successful` を検査して重複前提検査を除去する。
   - `crates/sofel-shape/src/layout/apply.rs` (`class_cache_tests`) に `adr0494_i2_apply_marks_does_not_reenter_after_unsuccessful` を追加する。
   - `crates/sofel-shape/tests/adr0494_fast_paths.rs` に `adr0494_i2_apply_known_marks_last_base_hoist_parity`、`adr0494_i2_apply_known_marks_mark_mark_attachment_type_parity`、および `adr0494_i2_apply_known_marks_mark_filtering_set_parity` を追加する。
3. **`crates/sofel-shape/src/normalize.rs`**:
   - `DEFAULT_IGNORABLE_GC_MASK` を導入し、`compute_unicode_props` の `is_default_ignorable` 呼び出しをマスクで制限する。
   - `tests::adr0494_i3_default_ignorable_gc_mask_exhaustive` を追加する。

## 実装しないこと

- `sofel-read`、`sofel-font`、`sofel-shape`、`sofel-capi` を含む公開 `API`、構造体公開フィールド、および C `ABI` シンボルは変更しない。
- 破棄した `V1`、`V2`、`V5`、`V7a`、`V7b`、および `V8` のコードは一切残さない。

## 不変条件

- **I1 (`subtable_body_const` の `PAIR` と `MARK_*` 予算消費および [root ADR 0059](0059-layout-sanitizer-diagnostics.md) I1 整合)**:
  `gpos::PAIR` 形式 1 の 10 バイト未満切り詰め、`gpos::PAIR` 形式 2 で `cd1 == cd2 != 0` 時に `class_bytes_cost` を 2 回 `take_rem` で減算すること、および `gpos::MARK_BASE`、`gpos::MARK_LIG`、`gpos::MARK_MARK` 形式 1 の 12 バイト未満拒否と `cov_off` および `cov2_off` 減算順序が、従来の個別参照実装と真偽値および残余予算の双方で完全に一致しなければならない。
- **I2 (`apply_known_marks` の巻き上げ `last_base` と `MarkMark` 属性検査整合)**:
  `apply_known_marks` は `MarkBase` で連続マークや基底交代と `KNOWN_FALLBACK` 復帰および `!buffer.successful` 時の非再入を含め `c.last_base` と `c.last_base_until` を正しく保持し、`MarkMark` で `MARK_ATTACHMENT_TYPE_MASK` 指定時と `USE_MARK_FILTERING_SET` 指定時の双方において全 4 `ClusterLevel` で `with_eager_lookups()` および `TRACK_UNSAFE = true` と完全に一致しなければならない。
- **I3 (`DEFAULT_IGNORABLE_GC_MASK` 網羅一致)**:
  `0..=0x10FFFF` のすべての符号位置 `u` に対して、`unicode::is_default_ignorable(u)` が真ならば `(1u32 << (sofel_unicode::general_category(u) as u8)) & DEFAULT_IGNORABLE_GC_MASK != 0` が成り立ち、`compute_unicode_props` の出力 `(GeneralCategory, u16)` と `scratch_flags` がマスクなし実装と全件一致しなければならない。
- **I4 (安全性、不変制約、および `#![no_std]`)**:
  全ライブラリクレートで `#![no_std]` (`extern crate alloc`) と `#![forbid(unsafe_code)]` を維持し、共有構造体に内部可変性を入れない ([root ADR 0003](0003-crate-layers.md)、部分置換済みだが内部可変性禁止の節は有効)。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `PairPos` 形式 1 の 9 バイト入力、形式 2 の `cd1 == cd2 != 0` と `cd1 != cd2` 同一データ、および `MARK_BASE` 形式 1 の 10 バイト入力と不正 `cov2` 入力を `subtable_body` で検証する | `PairPos` 形式 2 は共有時も 2 回分減算し、全境界入力で真偽値と残余予算が一致する | `I1` |
| `MarkBase` で複数基底間の連続マークとフォールバックおよび `max_ops` 枯渇時を含めて整形し、`MarkAttachmentType` と `USE_MARK_FILTERING_SET` 付きの `MarkMark` を全 4 `ClusterLevel` でウォーム整形する | `with_eager_lookups()` および `TRACK_UNSAFE = true` と出力グリフ、位置、およびフラグがすべて一致する | `I2` |
| `0..=0x10FFFF` の全符号位置を `compute_unicode_props` と無マスク参照実装へ通す | すべての既定無視符号位置が `DEFAULT_IGNORABLE_GC_MASK` に含まれ、種別、属性、および `scratch_flags` が全件一致する | `I3` |

## トレードオフ

- `apply_known_marks` の前提条件チェックを `apply_marks` 側へ寄せたことで、`apply_known_marks` 単体は `apply_marks` からの呼び出し専用になったが、クレート外や他経路からの呼び出しはなく、`can_known_marks && c.buffer.successful` で判定が完結する。
- コールド専用の `V1` と `V2`、および多段合字の `V7a` と規則走査の `V8` は特定フォントでは効果を見せたものの、他のフォントで命令数を増加させたため、全体の退行許容を守り採用を見送った。

## 結果

採用 3 件 (`V3 + V4 + V6`) を統合し、ベースライン `0c803467` (`root ADR 0493` HEAD) とペア比較 (`SOFEL_PAIRED_MS=250`, `--filter "shaping"`, 43 項目) した最終結果は次のとおりである。

| 区分 | 件数 | `cyc_d` | `ins_d` | `cyc/HB` 推移 | `ins/HB` 推移 |
| --- | --- | --- | --- | --- | --- |
| `ALL` | 43 | `0.9863` (`-1.37%`) | `0.9983` (`-0.17%`) | `0.3126 -> 0.3103` | `0.3168 -> 0.3164` |
| `WARM` | 22 | `0.9795` (`-2.05%`) | `0.9970` (`-0.30%`) | `0.4003 -> 0.3950` | `0.4140 -> 0.4129` |
| `COLD` | 21 | `0.9935` (`-0.65%`) | `0.9998` (`-0.02%`) | `0.2413 -> 0.2410` | `0.2393 -> 0.2395` |

HarfBuzz 比 `> 0.50` の項目数は `cyc/HB` が `12 -> 12` (`WARM 8 -> 8`, `COLD 4 -> 4`)、`ins/HB` が `14 -> 14` (`WARM 10 -> 10`, `COLD 4 -> 4`) であり、`<= 0.50` への新規到達項目は 0 件であった。
主な改善は、`extra/hebrew` WARM (`ins_d=0.9867`, `cyc_d=0.9805`, `ins/HB 0.6034 -> 0.5954`, `cyc/HB 0.5783 -> 0.5571`)、`extra/arabic` WARM (`ins_d=0.9891`, `cyc_d=0.9846`, `ins/HB 0.7874 -> 0.7789`, `cyc/HB 0.7324 -> 0.7012`)、`extra/balinese` WARM (`ins_d=0.9946`, `cyc_d=0.9885`)、`NotoSansDevanagari-Regular hi-words` WARM (`ins_d=0.9951`, `cyc_d=0.9926`)、および `extra/arabic` COLD (`ins_d=0.9953`, `cyc_d=0.9924`) である。
加えて、`Mplus1p-Regular ja-runs` WARM (`ins_d=0.9953`, `cyc_d=0.8801`)、`extra/khmer` WARM (`ins_d=0.9958`, `cyc_d=0.9894`)、`Amiri-Regular tlp` WARM (`ins_d=0.9960`, `cyc_d=0.9630`)、`Gulzar-Regular fa-words` WARM (`ins_d=0.9965`, `cyc_d=0.9148`)、および `NotoNastaliqUrdu-Regular fa-words` WARM (`ins_d=0.9966`, `cyc_d=0.9884`) も改善した。

## テスト設計

- `crates/sofel-read/src/layout/sanitize/lookups.rs` (`adr0493_tests`):
  1. `adr0494_i1_pair_pos_and_mark_fmt1_budget_parity`: `PairPos` 形式 1 の切り詰めと正常予算消費、形式 2 の `cd1 == cd2 != 0` による 2 回減算、および `MARK_BASE` 形式 1 の 12 バイト未満拒否と `cov1` 減算後 `cov2` 領域外失敗時の残余を検証する。
- `crates/sofel-shape/src/layout/apply.rs` (`class_cache_tests`):
  1. `adr0494_i2_apply_marks_does_not_reenter_after_unsuccessful`: `KNOWN_FALLBACK` 後の `apply_lazy_lookup_at` で `max_ops` が枯渇して `successful == false` となった後続ループで `apply_known_marks` へ再入せず通常経路と一致することを検証する。
- `crates/sofel-shape/tests/adr0494_fast_paths.rs`:
  1. `adr0494_i2_apply_known_marks_last_base_hoist_parity`: `MarkBase` で連続マーク、基底交代、および未登録マークによるフォールバックを含め、全 4 `ClusterLevel` で `with_eager_lookups()` および `TRACK_UNSAFE = true` と一致することを検証する。
  2. `adr0494_i2_apply_known_marks_mark_mark_attachment_type_parity`: `MarkAttachmentType` 指定 (`USE_MARK_FILTERING_SET` 非設定) の `MarkMark` で非対象マークを飛ばした接続が全 4 `ClusterLevel` で一致することを検証する。
  3. `adr0494_i2_apply_known_marks_mark_filtering_set_parity`: `USE_MARK_FILTERING_SET` 指定の `MarkMark` で対象外マークを飛ばした接続が全 4 `ClusterLevel` で一致することを検証する。
- `crates/sofel-shape/src/normalize.rs` (`tests`):
  1. `adr0494_i3_default_ignorable_gc_mask_exhaustive`: `0..=0x10FFFF` の全符号位置で `DEFAULT_IGNORABLE_GC_MASK` と `compute_unicode_props` の出力と `scratch_flags` が無マスク参照実装と一致することを網羅検証する。

## 受けいれ条件

- `cargo +1.99 fmt --all -- --check` および `cargo +1.99 clippy -p sofel-shape -p sofel-read --all-targets -- -D warnings` が通ること。
- `cargo +1.99 test -p sofel-read`、`cargo +1.99 test -p sofel-shape`、および `shape_random_agrees_with_harfbuzz` が全件通過すること。
- `sofel-bench --once --filter "shaping"` で HarfBuzz との出力一致 43/43 が通ること。
- `sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh` (`0`)、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` (`2442`)、および `adr-guard` (`check-status`、`check-numbers`、`links`、`check-range --allow-status origin/main HEAD`) がすべて通ること。

## 参考文献

なし
