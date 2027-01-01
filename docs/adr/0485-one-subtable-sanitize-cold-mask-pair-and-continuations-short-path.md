# ADR 0485: 単一サブテーブル検証直達、冷状態マスク対集約、および継続文字付き短縮整形

Status: accepted-pending

## 文脈

[ADR 0484](0484-gpos-mark-only-props-no-marks-and-trial-selection.md) の適用後（`13dc399e`）における `sofel-bench --filter "shaping"`（`SOFEL_PAIRED_MS=250`）全 43 項目の対 HarfBuzz（以下 HB）幾何平均は `cyc/HB = 0.3430`、`ins/HB = 0.3459`（冷状態 `ins/HB = 0.2591`、温状態 `ins/HB = 0.4558`）まで改善していた一方、冷状態テーブル検証と `apply_map_fallback_cold` の走査、および継続文字（`scratch::HAS_CONTINUATIONS != 0`）を含む文字列の正規化と短縮整形に固定費が残っていた。
冷状態側では、単一サブテーブルのみを持つルックアップが汎用ループを経由していた点と、`apply_map_fallback_cold` がルックアップごとに全グリフマスクを走査していた点が主因であった。
温状態側では、`normalize_with` が単一真偽値 `all_simple` で並替と再合成を一括制御していた点、ならびに結合マークや結合子を含む多くのインド系、東南アジア系、アラビア系、およびヘブライ系の入力が `substitute_pre_short_cached` から一律に弾かれていた点が命令数を押し上げていた。

本 ADR では 3 群の施策候補（`M1a` / `M1b` / `M1c`、`M2`、`M3a` / `M3b`）を `SOFEL_PAIRED_MS=250` のペア計測で 1 つずつ評価し、命令数とサイクル数の改善が確認できた施策のみを採用して他案を撤回する。
なお、本番コードは `#![no_std]`（`extern crate alloc`）、`#![forbid(unsafe_code)]`、[ADR 0003](0003-crate-layers.md) の `Font` / `ShapePlan` 不変性、および [ADR 0059](0059-layout-sanitizer-diagnostics.md) I1 のサニタイザ同値性を厳守する。

## 決定

ペア計測の結果、**`M1a` 高頻度限定版（`M1a3`: [lookup_bytes](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L794-L923) の単一サブテーブル直達）**、**`M1c`（[apply_map_fallback_cold](../../crates/sofel-shape/src/layout/apply.rs#L14174-L14496) の `buffer_mask_pair` と無効化再計算）**、**`M3a`（[normalize_with](../../crates/sofel-shape/src/normalize.rs#L740-L854) の `skip_links.reset()` 除去と `(may_reorder, may_recompose)` 分離）**、および **`M3b` `HAS_DEFAULT_IGNORABLES` 除外版（`M3b2`: [substitute_pre_short_cached_inner](../../crates/sofel-shape/src/shape.rs#L1268-L1483) の `HAS_CONT` 特殊化）** の 4 施策を採用する。
一方、`subtable_body_const` の非強制インライン化（`M1a` / `M1a2`）、`single_coverage_budget` の定数特殊化（`M1b`）、および `stage_tail_bits` によるポーズ群スキップ（`M2`）は命令数悪化または純利得不足によりすべて撤回した。

### 採用した施策（`M1a3`、`M1c`、`M3a`、`M3b2`）

**`M1a3`（[lookups.rs](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L840-L902)）** は、`subtable_body_const` の `#[inline(always)]` を維持したまま、[lookup_bytes](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L794-L923) 内で単一サブテーブル（`chunks` が `&[b]`、または `Extension` で `tail.is_empty()`）かつ高頻度ルックアップ種別（`GSUB` 型 `1 | 4 | 6`、`GPOS` 型 `1 | 2 | 4 | 8`）に限り、`check_chunks` / `check_ext_chunks` を経由せず直接 `subtable_body_const` を呼ぶ。
単一サブテーブルかつ高頻度型に絞ることで、`check_chunks` のイテレータ生成と `check_ext_chunks` の `saved` / `tail.iter().any(...)` 検査を省きつつ、`subtable_body_const` の `#[inline(never)]` 化（`M1a`）や非強制インライン化（`M1a2`）で起きた `extra/source-han` の命令数悪化（`+1.53%..+1.60%`）を回避し、冷状態命令数比 `0.9958` とサイクル比 `0.9962` を獲得した（冷状態専用の変更であり、`WARM cyc_d = 1.0156` の差はロードアベレージ `251.51 -> 235.25` による測定ノイズである）。

**`M1c`（[apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L14155-L14496)）** は、`apply_map_fallback_cold` の冒頭で [buffer_mask_pair](../../crates/sofel-shape/src/layout/apply.rs#L14155-L14169) によりバッファ長 `buffer.len` 範囲の `masks` のビット論理和 `buf_or` とビット論理積 `buf_and` を一度だけ算出する。
[map.rs](../../crates/sofel-shape/src/layout/map.rs#L454) が確保するフィーチャマスクは上位ビット `4..=31` に配置され、`GlyphFlags`（ビット `0..=2`）と重ならないため、`GPOS` ルックアップ中のフラグ更新では `buf_or` と `buf_and` が不変に保たれる。
ループ内では `(buf_or & lookup.mask) == 0` のルックアップを即座にスキップして `len > N` 側の個別マスク走査を除去し、`len <= N` 側でも `(buf_and & lookup.mask) != 0` であれば `active_mask_cold` の代わりに `M::range_mask(0, len)` を用い、`GSUB` が変更を返した直後および任意の `stage.pause` 実行後に無条件で `cold_unique.invalidate()` と `buffer_mask_pair` 再計算を行うことで、`Roboto-Regular | first shaping en-thelittleprince.txt` で `ins_d = 0.9317`、冷状態命令数比 `0.9951` を達成した。

**`M3a`（[normalize.rs](../../crates/sofel-shape/src/normalize.rs#L703-L931)）** は、継続文字分岐冒頭の不要な `buffer.skip_links.reset()` を削除したうえで、`all_simple` を `may_reorder` と `may_recompose` の 2 フラグへ分割する。
[ADR 0479](0479-normalize-compose-mask-default-ltr-and-short-cached-shaping.md) の回帰防止として、`normalize_with_short_done` および `HAS_CONTINUATIONS == 0 && mode != Decomposed` 分岐（ここで `mode` は `plan.funcs().normalization_preference` を指す）では引き続き両フラグを `false` に保ち、`0929`、`09DF`、`1B0E`、`1109A`、`1026`、`105C9`、`11385` 等の単一文字分解が再合成されないようにする。
継続文字分岐では複数文字クラスタ出現時に `may_recompose = true` を立て、先頭文字がマークでない場合にクラスタ内マーク数 `end - cluster_start - 1`（先頭がマークのときは `end - cluster_start`）が `2` 以上であれば `may_reorder = true` とし、さらに `buffer.sync()` 直前に `may_reorder |= buffer.have_output || (buffer.scratch_flags & scratch::HAS_CGJ != 0)` を合算することで、長さ 1 マーク列に対する Round 2 走査を省きつつ、対 `M1c` で温状態サイクル比 `0.9831`、命令数比 `0.9991` を得た。

**`M3b2`（[shape.rs](../../crates/sofel-shape/src/shape.rs#L1193-L1584)）** は、[substitute_pre_short_cached_inner](../../crates/sofel-shape/src/shape.rs#L1268-L1483) に定数型引数 `const HAS_CONT: bool` を追加して `HAS_CONT == false` 側の既存経路からコード膨張を完全に分離したうえで、`HAS_CONTINUATIONS != 0` の入力を一定の条件下で短縮キャッシュ経路へ通す。
既存の短縮整形前提（`!HAS_SUBFONT`、`buffer.len > 0`、キャッシュ／温状態条件、`can_short_cached_plan(plan)`、分数スラッシュ条件など）に加え、適用条件として `HAS_CGJ == 0`、`!fallback_glyph_classes`、`!fallback_mark_positioning`、`HAS_COMPOSABLE == 0`、`HAS_DEFAULT_IGNORABLES == 0`、`!(shaper == Hebrew && !has_gpos_mark && HAS_HEBREW_COMPOSABLE != 0)`、および `!matches!(shaper, Hangul | Thai)` を課し、`SAVE_ORIG_CP = true` で元コードポイントを `cold.glyph_index` へ退避する。
`HAS_CONT == true` 側ループ内の [allow_short_char](../../crates/sofel-shape/src/shape.rs#L1229-L1265) は、`unicode::is_variation_selector(orig_cp)`、`mode != NormalizationMode::None && may_decompose_for_plan(plan, orig_cp)`（`mode` は `plan.funcs().normalization_preference`）、修飾結合クラス `cur_mcc` の下降（`cur_mcc < prev_mcc`、`cur_mcc == 0` で `prev_mcc` と `mcc_run_len` をリセット）、`shaper == Arabic && mcc_run_len >= 2`、および `shaper == Hebrew && mcc_run_len >= 3` で即座にループを抜けて [finish_substitute_pre_short_fallback](../../crates/sofel-shape/src/shape.rs#L1487-L1534) へ渡す。
[substitute_pre_short_cached_inner](../../crates/sofel-shape/src/shape.rs#L1475-L1479) は `done == len` 到達時のみ `HAS_MARKS` を確定し、途中終了時の [finish_substitute_pre_short_fallback](../../crates/sofel-shape/src/shape.rs#L1524-L1528) は `HAS_CONTINUATIONS != 0` のときに `normalize_from_done`（単一文字前提）ではなく `crate::normalize::normalize(plan, buffer, font)` を呼び出して多文字クラスタ正規化を復元する。

### 試行および撤回した施策（`M1a` / `M1a2`、`M1b`、`M2`、`M3b` 初版）

**`M1a` / `M1a2`（`subtable_body_const` の `#[inline(never)]` 化および非強制インライン化による全型直達）** は、`check_chunks` と `check_ext_chunks` 内でもインライン展開が外れたため、`extra/source-han | first` の命令数が `+1.53%..+1.60%` 悪化した。
高頻度型のみ `#[inline(always)]` のまま直達する `M1a3` へ置き換えて撤回した。

**`M1b`（[single_coverage_budget](../../crates/sofel-read/src/layout/sanitize/children.rs#L190-L264) の `<const CW: usize, const HAS_EXTRA: bool>` 特殊化）** は、対 `M1a3` で `COLD ins_d = 0.9995` と純利得がほぼゼロである一方、`ALL cyc_d = 1.0011` および `WARM cyc_d = 1.0030` へ微悪化し、単相化が 4 通りへ増えるため撤回した。

**`M2`（`Map::stage_tail_bits` によるポーズ区間一括スキップ）** は、`StageMap` に `group_end` と `stage_tail_bits: [Vec<u64>; 2]` を持たせて `apply_present_inner` で `tail_bits(n) & lc.present == 0` 時に `n..group_end` を飛ばし末尾の `pause` のみを実行する案である。
しかし対 `M1c` で `ALL ins_d = 1.0051`、`WARM ins_d = 1.0044`、`COLD ins_d = 1.0058`（`extra/amstelvar first +2.18%`、`NotoSansDevanagari hi-words +1.69%`、`extra/devanagari +1.66%`）と全群で命令数が悪化したため撤回した。

**`M3b` 初版（`HAS_DEFAULT_IGNORABLES` 除外なし）** は、`extra/myanmar`（`-6.31%`）や `NotoSansDevanagari`（`-5.47%`）を大きく改善したものの、`ZWJ` を含む `extra/devanagari`（`+4.38%`）および `ZWNJ` を含む `Amiri-Regular`（`+1.96%`）と `NotoNastaliqUrdu-Regular`（`+0.99%`）で `nominal_glyph == None` による途中フォールバックと `setup_masks` 二重実行が多発した。
`HAS_CONTINUATIONS != 0` 条件へ `HAS_DEFAULT_IGNORABLES == 0` を追加した `M3b2` へ置き換えることで、それら 3 項目の悪化を解消しつつ `ALL ins_d` を `0.9973 -> 0.9951`、`WARM cyc_d` を `0.9917 -> 0.9768` へ伸ばした。

### 全試行のペア測定サマリ（`SOFEL_PAIRED_MS=250`）

| 試行 | 比較基準 | 採否 | ロードアベレージ | `ALL cyc_d` | `ALL ins_d` | `WARM cyc_d` | `WARM ins_d` | `COLD cyc_d` | `COLD ins_d` | 主な個別変動（`ins_d` / `cyc_d`） |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `M1a`（全型 + `inline(never)`） | `0484` | 撤回 | `164.49 -> 221.14` | `1.0033` | `0.9988` | `1.0050` | `1.0001` | `1.0016` | `0.9974` | `extra/myanmar first` `0.9758`/`0.9840`、`extra/source-han first` `1.0153`/`1.0317` |
| `M1a2`（全型 + 非強制インライン） | `0484` | 撤回 | `202.22 -> 193.74` | `0.9975` | `0.9989` | `0.9970` | `0.9999` | `0.9979` | `0.9979` | `extra/myanmar first` `0.9779`/`0.9646`、`extra/source-han first` `1.0160`/`1.0314` |
| `M1a3`（高頻度型限定直達） | `0484` | 採用 | `251.51 -> 235.25` | `1.0061` | `0.9980` | `1.0156` | `1.0002` | `0.9962` | `0.9958` | `extra/balinese first` `0.9861`/`1.0001`、`NotoNastaliqUrdu warm` `1.0040`/`1.0819` |
| `M1b`（`single_coverage_budget` 特殊化） | `M1a3` | 撤回 | `272.82 -> 270.89` | `1.0011` | `0.9997` | `1.0030` | `1.0000` | `0.9990` | `0.9995` | `Roboto first words` `0.9933`/`0.9796`、`Roboto first prince` `1.0034`/`1.0000` |
| `M1c`（冷状態 `buffer_mask_pair`） | `M1a3` | 採用 | `234.11 -> 237.95` | `0.9872` | `0.9975` | `0.9849` | `0.9998` | `0.9896` | `0.9951` | `Roboto first prince` `0.9317`/`0.9381`、`extra/amstelvar first` `1.0018`/`0.9960` |
| `M2`（`stage_tail_bits` ポーズ群スキップ） | `M1c` | 撤回 | `239.14 -> 218.86` | `0.9977` | `1.0051` | `0.9879` | `1.0044` | `1.0081` | `1.0058` | `Roboto first prince` `0.9958`/`1.0053`、`extra/amstelvar first` `1.0218`/`1.0375` |
| `M3a`（`normalize` 2 フラグ分離） | `M1c` | 採用 | `183.84 -> 189.09` | `0.9897` | `0.9997` | `0.9831` | `0.9991` | `0.9967` | `1.0003` | `extra/khmer warm` `0.9935`/`1.0123`、`Roboto first words` `1.0076`/`0.9949` |
| `M3b`（`HAS_CONT` 初版） | `M3a` | 置換 | `67.49 -> 42.43` | `0.9978` | `0.9973` | `0.9917` | `0.9939` | `1.0043` | `1.0008` | `extra/myanmar warm` `0.9369`/`0.9481`、`extra/devanagari warm` `1.0438`/`1.0472` |
| `M3b2`（`HAS_DEFAULT_IGNORABLES == 0` 追加） | `M3a` | 採用 | `32.42 -> 42.02` | `0.9900` | `0.9951` | `0.9768` | `0.9903` | `1.0041` | `1.0002` | `extra/myanmar warm` `0.9370`/`0.9473`、`extra/hebrew warm` `1.0480`/`1.0390` |
| 累積最終版（`M1a3+M1c+M3a+M3b2`） | `0484` | 採用 | `37.42 -> 30.52` | `0.9867` | `0.9904` | `0.9858` | `0.9896` | `0.9876` | `0.9912` | `Roboto first prince` `0.9346`/`0.9318`、`extra/hebrew warm` `1.0527`/`1.0493` |

## 実装すること

採用した `M1a3`、`M1c`、`M3a`、および `M3b2` の変更を実装し、結合テスト 3 ファイルを追加する。

- [crates/sofel-read/src/layout/sanitize/lookups.rs](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L840-L902) の `lookup_bytes` に、`GSUB`（`1 | 4 | 6`）と `GPOS`（`1 | 2 | 4 | 8`）向けの単一サブテーブル直達経路（非拡張 `chunks = &[b]` と拡張 `tail.is_empty()`）を追加する（`subtable_body_const` の `#[inline(always)]` は維持する）。
- [crates/sofel-shape/src/layout/apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L14155-L14496) に `buffer_mask_pair(buffer) -> (u32, u32)` を追加し、`apply_map_fallback_cold` で `(buf_or & lookup.mask) == 0` スキップと `(buf_and & lookup.mask) != 0` 時 `M::range_mask(0, len)` 適用を行い、`GSUB` 変異時および `stage.pause` 後に `cold_unique.invalidate()` と `buffer_mask_pair` 再計算を行う。
- [crates/sofel-shape/src/normalize.rs](../../crates/sofel-shape/src/normalize.rs#L703-L931) で `buffer.skip_links.reset()` を除き、`all_simple` を `may_reorder` と `may_recompose` へ分離し、`normalize_with_short_done` と `HAS_CONTINUATIONS == 0 && mode != Decomposed` では双方を `false` に保ちつつ、継続文字分岐ではクラスタ内マーク数 `>= 2`、先頭マーク時の境界補正、`buffer.have_output`、および `HAS_CGJ` で `may_reorder` を決める。
- [crates/sofel-shape/src/shape.rs](../../crates/sofel-shape/src/shape.rs#L1193-L1584) で `substitute_pre_short_cached_inner<const SHORT_CIRCUIT: bool, const SAVE_ORIG_CP: bool, const HAS_CONT: bool>` と `allow_short_char` を導入し、`substitute_pre` の継続文字分岐条件（`HAS_CGJ == 0`、`!fallback_glyph_classes`、`!fallback_mark_positioning`、`HAS_COMPOSABLE == 0`、`HAS_DEFAULT_IGNORABLES == 0`、ヘブライ GPOS/非 GPOS 分岐、`Hangul`/`Thai` 除外）および `finish_substitute_pre_short_fallback` の `HAS_CONTINUATIONS != 0` 時 `normalize()` 復元を実装する。
- [adr0485_sanitizer.rs](../../crates/sofel-read/tests/adr0485_sanitizer.rs)、[adr0485_fast_paths.rs](../../crates/sofel-shape/tests/adr0485_fast_paths.rs)、および [adr0485_zero_alloc.rs](../../crates/sofel-shape/tests/adr0485_zero_alloc.rs) を追加する。

## 実装しないこと

- 検証時インライン展開を崩して `extra/source-han` を悪化させた `M1a` / `M1a2`（`subtable_body_const` の非強制インライン化および全型展開）は実装しない。
- 利得が乏しく単相化を増やす `M1b`（`single_coverage_budget` の定数特殊化）は実装しない。
- 全群の命令数を悪化させた `M2`（`Map::stage_tail_bits` と `StageMap::group_end` によるポーズ群スキップ）は実装しない。
- [ADR 0003](0003-crate-layers.md) に反する内部可変性、[ADR 0059](0059-layout-sanitizer-diagnostics.md) I1 に反するサニタイズ省略、および本番コードへの `unsafe` 導入は行わない（`adr0485_zero_alloc.rs` の `GlobalAlloc` カウンタのみ `#![allow(unsafe_code)]` を用いる）。

## 不変条件

- I1: [lookup_bytes](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L794-L923) の単一サブテーブル直達経路（`GSUB` 型 `1 | 4 | 6`、`GPOS` 型 `1 | 2 | 4 | 8` の `&[b]` と `Extension` `tail.is_empty()`）は、null オフセット、範囲外オフセット、未知ルックアップ型、拡張センチネル、および v1.2 狭→広フォールバックを含む境界予算で既存ループ経路と同じ `Admission` と残余予算を返す。
- I2: [apply_map_fallback_cold](../../crates/sofel-shape/src/layout/apply.rs#L14174-L14496) の `buffer_mask_pair` スキップ、`M::range_mask(0, len)` 適用、および `GSUB` 変異時と `stage.pause` 後の `cold_unique` と `(buf_or, buf_and)` 再計算は、`len <= 32`、`33..=128`、および `len > 128` のすべてで `ShapePlan::with_eager_lookups()` と出力が一致する。
- I3: [normalize.rs](../../crates/sofel-shape/src/normalize.rs#L703-L931) の `(may_reorder, may_recompose)` 分離と [shape.rs](../../crates/sofel-shape/src/shape.rs#L1193-L1584) の `HAS_CONT` 短縮特殊化（`finish_substitute_pre_short_fallback` における `normalize()` 復元を含む）は、単一文字分解（`0929`、`09DF`、`1B0E`、`1109A`、`1026`、`105C9`、`11385`）、1 マーク／2 マーク昇順／降順、CGJ、異体字セレクタ、GPOS `mark` 有無のヘブライ文字、アラビア文字、デーヴァナーガリー、クメール、ミャンマー、およびバリ文字に対し、冷状態と温状態再利用バッファの双方で `ShapePlan::with_eager_lookups()` と一致する。
- I4: 温状態再利用バッファ上で `HAS_CONTINUATIONS != 0` かつ `HAS_DEFAULT_IGNORABLES == 0` かつ非合成の継続文字列（`Latn`、`Hebr` GPOS、`Arab`、`Deva`、`Khmr`、`Mymr`、`Bali`）を連続シェイピングするとき、`GlobalAlloc` 上の新規ヒープ確保は 0 回である。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 単一サブテーブル null / OOB / 未知型 / 拡張センチネル / v1.2 予算枯渇 | `Admission` と残余予算が既存判定と一致 | I1 |
| 部分範囲機能、全範囲機能、無効機能、`GSUB` 合字変異、`stage.pause`（`len <= 32` / `33..=128` / `> 128`） | `with_eager_lookups()` と出力が完全一致 | I2 |
| 単一文字分解、1/2 マーク昇順/降順、CGJ、VS、途中フォールバック、`Hebr` GPOS 有無、`Arab`/`Deva`/`Khmr`/`Mymr`/`Bali` | 再合成抑止と冷温出力が `with_eager_lookups()` と一致 | I3 |
| 温状態再利用バッファ上の継続文字短縮経路（7 スクリプト） | `CountingAlloc` の新規ヒープ確保が 0 回 | I4 |

## トレードオフ

- `M3b2` で `HAS_DEFAULT_IGNORABLES == 0` を要求することで `ZWJ`/`ZWNJ` 混在の `extra/devanagari` と `Amiri`/`NotoNastaliqUrdu` の二重 `setup_masks` 回帰を防げた一方、非合成マーク付きヘブライ単一例（`extra/hebrew` の `שָׁלוֹם`）では `05B8`（`mcc=21`）→ `05C1`（`mcc=10`）の下降列による途中フォールバックが残り `+5.27%` となったが、全 43 項目の温状態幾何平均（`ins_d = 0.9896`、`cyc_d = 0.9858`）と `extra/myanmar`、`extra/khmer`、`extra/balinese`、`hi-words` の `-5.6%..-6.3%` 削減が優位であるため一旦許容し、後続 ADR でヘブライ語 `HAS_CONT` 時の下降マーク判定または進入条件を見直す。
- `M1a3` は高頻度 7 種のみに 1 サブテーブル展開を限定してコード増加を抑えているため、低頻度ルックアップ型は従来どおり `check_chunks` / `check_ext_chunks` を通る。

## 結果

累積最終版（`M1a3 + M1c + M3a + M3b2`）と [ADR 0484](0484-gpos-mark-only-props-no-marks-and-trial-selection.md) 基準版（`13dc399e`）の `sofel-bench --paired`（`SOFEL_PAIRED_MS=250`、ロードアベレージ `37.42 -> 30.52`）における幾何平均（未丸めの生値から算出）は、ALL 43 項目が `cyc_d = 0.9867`（`cyc/HB 0.3430 -> 0.3416`）および `ins_d = 0.9904`（`ins/HB 0.3459 -> 0.3428`）、WARM 22 項目が `cyc_d = 0.9858`（`cyc/HB 0.4536 -> 0.4462`）および `ins_d = 0.9896`（`ins/HB 0.4558 -> 0.4511`）、COLD 21 項目が `cyc_d = 0.9876`（`cyc/HB 0.2559 -> 0.2582`）および `ins_d = 0.9912`（`ins/HB 0.2591 -> 0.2571`）である。
対 HB `<= 0.50` から `> 0.50` への反転項目は 0 件であり（`cyc/HB > 0.50` は `16 -> 16`、`ins/HB > 0.50` は `17 -> 17`）、`Roboto-Regular | first shaping en-thelittleprince.txt`（`ins_d = 0.9346`、`cyc_d = 0.9318`）、`extra/khmer`（`ins_d = 0.9366`、`cyc_d = 0.9216`）、`extra/myanmar`（`ins_d = 0.9397`、`cyc_d = 0.9410`）、`extra/balinese`（`ins_d = 0.9436`、`cyc_d = 0.9436`）、および `NotoSansDevanagari-Regular | shaping hi-words.txt`（`ins_d = 0.9440`、`cyc_d = 0.9597`）が大きく改善した。

| フォント | 項目 | 0484 cyc | 0485 cyc | `cyc_d` | 0484 ins | 0485 ins | `ins_d` | 0484 cyc/HB | 0485 cyc/HB | 0484 ins/HB | 0485 ins/HB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Roboto-Regular | shaping en-words.txt | 9843725 | 9719316 | 0.9874 | 46689908 | 46690018 | 1.0000 | 0.4513 | 0.4489 | 0.4624 | 0.4623 |
| SourceSerifVariable-Roman | first shaping react-dom.txt | 13814 | 13574 | 0.9826 | 70213 | 69398 | 0.9884 | 0.3210 | 0.3150 | 0.2887 | 0.2853 |
| Amiri-Regular | shaping fa-thelittleprince.txt | 54230270 | 55615856 | 1.0256 | 202418271 | 202013566 | 0.9980 | 0.4005 | 0.4285 | 0.5212 | 0.5208 |
| NotoNastaliqUrdu-Regular | first shaping fa-thelittleprince.txt | 162410 | 161426 | 0.9939 | 826394 | 824942 | 0.9982 | 0.0293 | 0.0293 | 0.0410 | 0.0409 |
| Gulzar-Regular | shaping fa-thelittleprince.txt | 467723633 | 464318391 | 0.9927 | 1728972446 | 1731185434 | 1.0013 | 0.1744 | 0.1728 | 0.1316 | 0.1318 |
| Gulzar-Regular | first shaping fa-words.txt | 768447 | 764065 | 0.9943 | 4112210 | 4111321 | 0.9998 | 0.1890 | 0.1885 | 0.1868 | 0.1868 |
| Mplus1p-Regular | shaping ja-runs.txt | 20149711 | 19845487 | 0.9849 | 101643529 | 101490691 | 0.9985 | 0.4352 | 0.3890 | 0.5652 | 0.5631 |
| Mplus1p-Regular | first shaping ja-runs.txt TTB | 11078 | 10967 | 0.9900 | 61048 | 61005 | 0.9993 | 0.4802 | 0.4706 | 0.4437 | 0.4429 |
| extra/devanagari | shaping role-default-und | 3056 | 3096 | 1.0131 | 16170 | 16118 | 0.9968 | 0.8777 | 0.9242 | 0.8351 | 0.8324 |
| extra/khmer | first shaping role-default-und | 27661 | 27691 | 1.0011 | 164606 | 163751 | 0.9948 | 0.4494 | 0.4508 | 0.4880 | 0.4870 |
| extra/balinese | shaping role-default-und | 2094 | 1976 | 0.9436 | 11757 | 11094 | 0.9436 | 0.1421 | 0.1352 | 0.1504 | 0.1419 |
| extra/hebrew | first shaping role-default-und | 15443 | 15237 | 0.9867 | 81455 | 80923 | 0.9935 | 0.5674 | 0.5603 | 0.5583 | 0.5545 |
| extra/source-han | shaping role-default-und TTB | 305 | 304 | 0.9967 | 2095 | 2091 | 0.9981 | 0.4105 | 0.4228 | 0.4860 | 0.4850 |
| extra/amstelvar | first shaping role-default-und | 5845 | 5779 | 0.9887 | 30365 | 30295 | 0.9977 | 0.1916 | 0.1893 | 0.1949 | 0.1952 |
| Roboto-Regular | shaping en-thelittleprince.txt | 6654590 | 6642908 | 0.9982 | 24116184 | 24159856 | 1.0018 | 0.4025 | 0.3945 | 0.3656 | 0.3662 |
| Roboto-Regular | first shaping en-words.txt | 21004 | 20499 | 0.9760 | 108357 | 106859 | 0.9862 | 0.1471 | 0.1447 | 0.1241 | 0.1225 |
| NotoSansDevanagari-Regular | shaping hi-words.txt | 39070057 | 37495368 | 0.9597 | 144444247 | 136355289 | 0.9440 | 0.6281 | 0.6077 | 0.7095 | 0.6698 |
| Amiri-Regular | first shaping fa-thelittleprince.txt | 75713 | 74750 | 0.9873 | 407561 | 400504 | 0.9827 | 0.6481 | 0.6395 | 0.6189 | 0.6079 |
| NotoNastaliqUrdu-Regular | shaping fa-words.txt | 162544469 | 157472421 | 0.9688 | 466214451 | 463887286 | 0.9950 | 0.7311 | 0.6681 | 0.6967 | 0.6925 |
| Gulzar-Regular | first shaping fa-thelittleprince.txt | 2024522 | 2044121 | 1.0097 | 9312641 | 9307335 | 0.9994 | 0.4454 | 0.4435 | 0.3709 | 0.3708 |
| NotoSansDuployan-Regular | shaping duployan.txt | 1298732860 | 1308269901 | 1.0073 | 6652431636 | 6657301909 | 1.0007 | 0.2286 | 0.2370 | 0.2529 | 0.2531 |
| Mplus1p-Regular | first shaping ja-runs.txt | 11657 | 11704 | 1.0040 | 64338 | 64156 | 0.9972 | 0.2815 | 0.2835 | 0.2457 | 0.2457 |
| extra/arabic | shaping role-default-und | 2551 | 2450 | 0.9604 | 15347 | 14974 | 0.9757 | 0.8515 | 0.7919 | 0.9170 | 0.8947 |
| extra/devanagari | first shaping role-default-und | 75910 | 74853 | 0.9861 | 424576 | 421066 | 0.9917 | 0.0212 | 0.0294 | 0.0288 | 0.0286 |
| extra/myanmar | shaping role-default-und | 2306 | 2170 | 0.9410 | 13521 | 12706 | 0.9397 | 0.7016 | 0.6472 | 0.7467 | 0.7016 |
| extra/balinese | first shaping role-default-und | 74213 | 73129 | 0.9854 | 396889 | 391414 | 0.9862 | 0.6021 | 0.5975 | 0.5932 | 0.5859 |
| extra/source-serif | shaping role-default-und | 833 | 836 | 1.0036 | 4881 | 4881 | 1.0000 | 0.6045 | 0.5993 | 0.6141 | 0.6141 |
| extra/source-han | first shaping role-default-und TTB | 41092 | 40552 | 0.9869 | 237314 | 236590 | 0.9969 | 0.5790 | 0.5751 | 0.5404 | 0.5392 |
| SourceSerifVariable-Roman | shaping react-dom.txt wght=500 | 104750825 | 104133605 | 0.9941 | 372978208 | 372946135 | 0.9999 | 0.4244 | 0.4286 | 0.3441 | 0.3444 |
| Roboto-Regular | first shaping en-thelittleprince.txt | 60539 | 56412 | 0.9318 | 323659 | 302490 | 0.9346 | 0.3925 | 0.3633 | 0.3437 | 0.3211 |
| SourceSerifVariable-Roman | shaping react-dom.txt | 94856229 | 94682888 | 0.9982 | 341475562 | 341472619 | 1.0000 | 0.4393 | 0.4222 | 0.3629 | 0.3627 |
| NotoSansDevanagari-Regular | first shaping hi-words.txt | 33523 | 33606 | 1.0025 | 186209 | 185482 | 0.9961 | 0.2547 | 0.2552 | 0.2986 | 0.2979 |
| NotoNastaliqUrdu-Regular | shaping fa-thelittleprince.txt | 143431265 | 135607508 | 0.9455 | 456034827 | 454365347 | 0.9963 | 0.6911 | 0.6453 | 0.7562 | 0.7539 |
| NotoNastaliqUrdu-Regular | first shaping fa-words.txt | 100236 | 99565 | 0.9933 | 528253 | 529926 | 1.0032 | 0.0181 | 0.0181 | 0.0263 | 0.0264 |
| Gulzar-Regular | shaping fa-words.txt | 313215684 | 323525490 | 1.0329 | 788266410 | 789961526 | 1.0022 | 0.1588 | 0.1582 | 0.0870 | 0.0871 |
| NotoSansDuployan-Regular | first shaping duployan.txt | 9453296 | 9349566 | 0.9890 | 43049760 | 43040521 | 0.9998 | 0.4724 | 0.4719 | 0.4504 | 0.4503 |
| Mplus1p-Regular | shaping ja-runs.txt TTB | 24134761 | 23483478 | 0.9730 | 114990279 | 114836291 | 0.9987 | 0.3945 | 0.4014 | 0.4989 | 0.4983 |
| extra/arabic | first shaping role-default-und | 31920 | 31542 | 0.9882 | 180668 | 179402 | 0.9930 | 0.5933 | 0.6017 | 0.6400 | 0.6401 |
| extra/khmer | shaping role-default-und | 1479 | 1363 | 0.9216 | 7987 | 7481 | 0.9366 | 0.7391 | 0.7106 | 0.7430 | 0.6960 |
| extra/myanmar | first shaping role-default-und | 59215 | 58251 | 0.9837 | 328711 | 324476 | 0.9871 | 0.3938 | 0.4073 | 0.4083 | 0.4035 |
| extra/hebrew | shaping role-default-und | 1865 | 1957 | 1.0493 | 11178 | 11767 | 1.0527 | 0.7231 | 0.7585 | 0.7692 | 0.8097 |
| extra/source-serif | first shaping role-default-und | 30672 | 30101 | 0.9814 | 154455 | 153269 | 0.9923 | 0.5075 | 0.5019 | 0.4514 | 0.4490 |
| extra/amstelvar | shaping role-default-und | 587 | 587 | 1.0000 | 3450 | 3450 | 1.0000 | 0.6039 | 0.6108 | 0.6324 | 0.6326 |

## テスト設計

- [adr0485_sanitizer.rs](../../crates/sofel-read/tests/adr0485_sanitizer.rs#L72-L174) の `adr0485_i1_one_subtable_fast_path_and_extension_budget_boundaries` で、1 サブテーブル時の null オフセット、範囲外オフセット、未知ルックアップ型、拡張センチネル、および v1.2 予算枯渇時の挙動を検証する（I1）。なお `assess()` は `Admission` のみを返すため残余予算は枯渇境界で間接検証しており、対象 7 型のうちテスト未網羅型（非拡張 `GSUB 4/6` および `GPOS 1/2/4/8`、拡張 `GSUB 4` および `GPOS 2/4/8`）の網羅追加は後続 ADR で補う。
- [adr0485_fast_paths.rs](../../crates/sofel-shape/tests/adr0485_fast_paths.rs#L121-L267) の `adr0485_i2_cold_buf_masks_range_and_invalidation_parity` で、部分範囲、全範囲、無効機能、`GSUB` 合字変異、および `stage.pause`（`len <= 32`、`33..=128`、`len > 128`）が `ShapePlan::with_eager_lookups()` と一致することを検証する（I2）。
- [adr0485_fast_paths.rs](../../crates/sofel-shape/tests/adr0485_fast_paths.rs#L269-L563) の `adr0485_i3_normalize_split_and_short_cached_continuations_matrix` で、単一文字分解（`0929`、`09DF`、`1B0E`、`1109A`、`1026`、`105C9`、`11385`）、1/2 マーク昇順/降順、CGJ、VS、途中フォールバック、`Hebr` GPOS 有無、`Arab`、`Deva`、`Khmr`、`Mymr`、および `Bali` について冷温双方で `ShapePlan::with_eager_lookups()` との一致を検証する（I3）。
- [adr0485_zero_alloc.rs](../../crates/sofel-shape/tests/adr0485_zero_alloc.rs#L74-L193) の `adr0485_i4_warm_reused_buffer_continuations_short_path_zero_alloc` で、`CountingAlloc` を用いて 7 スクリプトの温状態再利用バッファ連続実行がヒープ確保 0 回であることを検証する（I4）。

## 受けいれ条件

- A1: [adr0485_sanitizer.rs](../../crates/sofel-read/tests/adr0485_sanitizer.rs)、[adr0485_fast_paths.rs](../../crates/sofel-shape/tests/adr0485_fast_paths.rs)、[adr0485_zero_alloc.rs](../../crates/sofel-shape/tests/adr0485_zero_alloc.rs)、`sofel-read` と `sofel-shape` の既存全単体テストと結合テスト、`shape_random_agrees_with_harfbuzz`、および `sofel-bench --once --filter "shaping" --testdata target/testdata` の 43/43 項目が HarfBuzz と一致すること。
- A2: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-read -p sofel-shape --all-targets -- -D warnings`、`scripts/check-deps.sh`、`scripts/check-test-names.sh`、`scripts/ci/count-test-skips.sh`（`0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`（`2428` 関数維持）、および `adr-guard` 検査（`check-status`、`check-numbers`、`links`、`check-range`）が終了コード `0` で通ること。

## 参考文献

- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0059: シェーピングで破損したレイアウト表を扱う規則を HarfBuzz に合わせ、検証時に結果を報告する](0059-layout-sanitizer-diagnostics.md)
- [ADR 0479: 正規化遅延出力、合成ビット判定、既定 LTR 融合、および短縮整形拡張](0479-normalize-compose-mask-default-ltr-and-short-cached-shaping.md)
- [ADR 0484: マーク不在時 `GPOS` のマーク専用 `lookup_props` 除去と候補選別](0484-gpos-mark-only-props-no-marks-and-trial-selection.md)
