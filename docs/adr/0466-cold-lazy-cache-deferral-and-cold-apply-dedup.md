# ADR 0466: 冷経路 `LazyLayoutCache` 遅延閾値引き上げと冷適用重複探索の削減

Status: rejected

## 文脈

[ADR 0465](0465-hoist-known-pairs-guard-and-ignore-marks-next-pair-pos.md) を取り込んだ `51c53b7a` の時点でも、初回シェーピング（`first shaping`）の 21 項目には `Amiri-Regular`（12 文字、`fa-thelittleprince.txt`）、`NotoSansDuployan-Regular`（29 文字、`duployan.txt`）、および `Gulzar-Regular`（12 文字、`fa-thelittleprince.txt`）など、短い初回入力で `LazyLayoutCache` の確保や冷適用での重複解析が生じる箇所が残っていた。

第一に、[`ensure_buffer_lazy_cache`](../../crates/sofel-shape/src/layout/apply.rs#L9930-L9948) は `shape_count == 0` かつ `buffer.lazy_cache.is_none()` のときに `LAZY_DIGEST_THRESHOLD`（[`buffer.rs`](../../crates/sofel-shape/src/buffer.rs#L1266) の `8`）以下だけで `LazyLayoutCache` の確保を止めており、`9..=63` 文字の初回実行でも `Box<LazyLayoutCache>` の確保と [`apply_map`](../../crates/sofel-shape/src/layout/apply.rs#L11332-L11339) での `lc.pairs.bind` が実行されていた。
しかし、[`apply_map`](../../crates/sofel-shape/src/layout/apply.rs#L11316) の先行予約閾値は `64`（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md) の 64 グリフウォームアップ契約）であり、[`apply_map_fallback`](../../crates/sofel-shape/src/layout/apply.rs#L11364) も `!is_warm && len < 128`（`WARM_RUN = 128`、`:11288`）をスタック上の `apply_cold_gsub_lookup` と `apply_cold_gpos_lookup` で直接処理できるため、`shape_count == 0` かつ `len < 64` の確保と `!lc.warm` 時の `lc.pairs.bind` は不要に見えた。

第二に、冷適用の [`filter_props_mask`](../../crates/sofel-shape/src/layout/apply.rs#L10801-L10819)、[`apply_cold_gsub_lookup`](../../crates/sofel-shape/src/layout/apply.rs#L11057-L11182)、および [`apply_cold_gpos_lookup`](../../crates/sofel-shape/src/layout/apply.rs#L11186-L11283) には 3 つの重複処理が存在する。
一つ目は `lazy_cache.is_none()` かつ `USE_MARK_FILTERING_SET` 指定時にマークごとに `MarkGlyphSets::coverage(set)` を再解析する点、二つ目は [`apply_cold_win`](../../crates/sofel-shape/src/layout/gsub.rs#L44-L50)（[`gpos.rs`](../../crates/sofel-shape/src/layout/gpos.rs#L623-L629) も同様）が `cov_index = None` を渡すため [`ColdGlyphs`](../../crates/sofel-shape/src/layout/apply.rs#L10541) での主カバレッジ探索を重複実行する点、三つ目は [`extension_types_agree`](../../crates/sofel-read/src/layout/mod.rs#L873) と [`unwrapped_subtable`](../../crates/sofel-read/src/gsub.rs#L399)（[`gpos.rs`](../../crates/sofel-read/src/gpos.rs#L983)）が拡張サブテーブルを 2 回走査する点である。

本 ADR は、`sofel-shape` の `#![no_std]`（`extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、再利用バッファのゼロ確保契約（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)、[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）、および HarfBuzz（以下 HB）出力との完全一致を保ったまま、これら 2 つの仮説（`K1` と `K2`）を段階的に実装および対計測して採否を検証する。

## 調査した事項

以下の `cyc_delta` と `ins_delta` は試行側 ÷ 基準側（`51c53b7a`）のサイクル比と命令数比であり、`1.0000` 未満が改善を表す。
すべての計測は `fat` LTO（`codegen-units=1`、`panic=abort`、`SOFEL_PAIRED_MS=250`、43 項目）で実施した。

### 1. `K1`（不採用、`ensure_buffer_lazy_cache` の `len < 64` 遅延と `!lc.warm` 時 `lc.pairs.bind` 抑止）

最初に、`!use_lazy && c.buffer.len <= N` 分岐へ `raw.num_subtables() <= 64` 制限（超過時は生ルックアップ [`apply_raw_lookup_at`](../../crates/sofel-shape/src/layout/apply.rs#L3790) へフォールバック）を付けた `K1` を計測した。
その結果、`ALL`（43 項目）が `cyc_delta` `1.0765`、`ins_delta` `1.0660`、`COLD`（21 項目）が `cyc_delta` `1.1366`、`ins_delta` `1.1409` と大きく悪化した。
`extra/devanagari`（3 文字、`ins_delta` `1.3897`）、`extra/balinese`（4 文字、`1.6439`）、`extra/source-han` TTB（2 文字、`1.4576`）、`Gulzar-Regular` 初回 `fa-thelittleprince.txt`（12 文字、`2.5789`）、`fa-words.txt`（1 文字、`1.1529`）、および `NotoSansDuployan-Regular` 初回（29 文字、`2.0795`）は 64 個を超えるサブテーブルを持つルックアップを含むため、既存の `len <= 8` を含めて `apply_cold_*_lookup` から `Digest::full()` の生走査へ落ちたことが原因である。

次に、`!use_lazy && c.buffer.len <= N` 分岐では従来どおりサブテーブル数制限を設けず `apply_cold_*_lookup` を維持した `K1b` を計測した。
`NotoNastaliqUrdu-Regular` 初回 `fa-thelittleprince.txt`（12 文字）は `cyc_delta` `0.7799`、`ins_delta` `0.7667`、`Amiri-Regular` 初回（12 文字）は `cyc_delta` `0.9830`、`ins_delta` `0.9856` へ改善したものの、全体では `ALL` `cyc_delta` `1.0331`、`ins_delta` `1.0141`、`COLD` `cyc_delta` `1.0243`、`ins_delta` `1.0292` と悪化した。
特に `NotoSansDuployan-Regular` 初回（29 文字）は `cyc_delta` `1.9741`、`ins_delta` `2.0795`（72,005,494 → 149,736,541 命令）、`Gulzar-Regular` 初回 `fa-thelittleprince.txt`（12 文字）は `cyc_delta` `0.9523` ながら `ins_delta` `1.1013` と悪化した。
これらは `ChainContext` 内の入れ子参照 `c.recurse`、`ClassDef` 照合、および `MarkGlyphSets` 照合が多用されており、`LazyLayoutCache` を持たないと `c.recurse` が無キャッシュの `apply_raw_lookup_at` へ落ち、`ClassCache` や `MarkSetPages` も使えないため、キャッシュ確保の節約分を大きく上回る命令増が生じた。

### 2. `K2`（不採用、冷適用経路の `MarkSet` メモ、`cov_index` 伝播、および `extension_types_agree` 統合）

`K1b` へ `K2` を重ねた比較（`K1b+K2` 対 `K1b`）では、`ALL`（43 項目）が `cyc_delta` `0.9960`、`ins_delta` `1.0029`、`WARM`（22 項目）が `cyc_delta` `0.9796`、`ins_delta` `0.9995` と揺れの範囲だった一方、`COLD`（21 項目）は `cyc_delta` `1.0135`、`ins_delta` `1.0066` と悪化した。
また、`K1` を完全に外して `51c53b7a` 基準へ `K2` 単独を適用した比較（`K2` 対 `ctrl`）でも、`ALL` `cyc_delta` `1.0247`、`ins_delta` `1.0042`、`WARM` `cyc_delta` `1.0331`、`ins_delta` `1.0003`、`COLD` `cyc_delta` `1.0161`、`ins_delta` `1.0083` となった。

個別の初回項目では `extra/hebrew`（`ins_delta` `0.9914`）、`Gulzar-Regular` `fa-thelittleprince.txt`（`0.9957`）、`Gulzar-Regular` `fa-words.txt`（`0.9968`）、および `extra/arabic`（`0.9970`）で `MarkSet` 1 枠メモと `cov_index` 伝播による削減が確認できた。
しかし、`ColdEntry` への `cov_index: Option<u32>` 追加（スタック領域の増加）、`ColdBufferUnique::hit_mask` 全分岐への単一ヒット追跡追加、ならびに `#[inline] fn filter_props_mask` とインライン `extension_types_agree` によるコード膨張が `apply_cold_gsub_lookup` と `apply_cold_gpos_lookup` の命令キャッシュ効率を下げ、`Amiri-Regular` 初回（`ins_delta` `1.0410`）、`extra/devanagari` 初回（`1.0255`）、`extra/khmer` 初回（`1.0238`）、`extra/source-han` 初回（`1.0211`）、および `extra/balinese` 初回（`1.0195`）を悪化させた。

## 実装すること

両仮説および組み合わせがいずれも対計測の受けいれ基準を満たさなかったため、ソースコードへの変更は実装せず、`51c53b7a` の状態をそのまま維持する。
参考として検証した変更案の箇所（行番号は基準 `51c53b7a` を指す）は次のとおりである。

- `K1`（検証後取り消し）: [`ensure_buffer_lazy_cache`](../../crates/sofel-shape/src/layout/apply.rs#L9930-L9948) の `buffer.len <= LAZY_DIGEST_THRESHOLD` を `buffer.len < 64` へ引き上げ、[`apply_map`](../../crates/sofel-shape/src/layout/apply.rs#L11332-L11339) の `lc.pairs.bind` を `lc.warm` で保護する。
- `K2`（検証後取り消し）: [`apply_map_fallback_cold`](../../crates/sofel-shape/src/layout/apply.rs#L11373) のスタック上に `Option<(u32, Option<Coverage<'a>>)>` の 1 枠 `MarkSet` メモを置いて [`filter_props_mask`](../../crates/sofel-shape/src/layout/apply.rs#L10801) へ渡し、[`ColdEntry`](../../crates/sofel-shape/src/layout/apply.rs#L10282) と [`apply_cold_win`](../../crates/sofel-shape/src/layout/gsub.rs#L44)（[`gpos.rs`](../../crates/sofel-shape/src/layout/gpos.rs#L623)）へ `cov_index: Option<u32>` を通すとともに、[`apply_cold_gsub_lookup`](../../crates/sofel-shape/src/layout/apply.rs#L11057) と [`apply_cold_gpos_lookup`](../../crates/sofel-shape/src/layout/apply.rs#L11186) の `0..num_subtables` ループ内へ `extension_types_agree` 判定を統合する。

## 実装しないこと

- `K1` および `K1b`（`shape_count == 0` かつ `len < 64` での `LazyLayoutCache` 遅延確保と `!lc.warm` 時 `lc.pairs.bind` 抑止、ならびに `!use_lazy` 時 `num_subtables() > 64` の生フォールバック）は、`Duployan` と `Gulzar` 等で大幅な命令増を招くため実装しない。
- `K2`（冷経路 `MarkSet` 1 枠メモ、`ColdBufferUnique::hit_mask` と `ColdEntry` の `cov_index` 伝播、および `extension_types_agree` インライン統合）は、`Amiri` と Indic 系および USE 系冷経路で命令増を招くため実装しない。
- 既存の `LAZY_DIGEST_THRESHOLD = 8`（[`buffer.rs`](../../crates/sofel-shape/src/buffer.rs#L1266)）、`WARM_RUN = 128`、および 64 グリフウォームアップ契約は変更しない。

## 不変条件

本 ADR は却下（`rejected`）であり新規の振る舞いを追加しないため、基準 `51c53b7a` で既に成立している次の不変条件を引き続き維持する。

- I1: `sofel-shape` は `#![no_std]`（`extern crate alloc` 範囲）および `#![forbid(unsafe_code)]` を保ち、再利用バッファのゼロ確保契約（`adr0247_i3_empty_line_variable_font_skips_advance_cache` および `adr0438_i4_cold_multi_subtable_keeps_warm_reuse_parity`）を維持する。
- I2: `sofel-bench --once --filter "shaping" --testdata target/testdata` の全 43 項目が HB 出力と完全一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空行後の 64 グリフ可変フォントウォームアップと短行再利用 | 既存テスト `adr0247_i3_empty_line_variable_font_skips_advance_cache` が通過する | I1 |
| 12 文字冷実行後の短行と長行の温再利用 | 既存テスト `adr0438_i4_cold_multi_subtable_keeps_warm_reuse_parity` が通過する | I1 |
| 全 `shaping` 43 項目 | HB と完全一致し終了コード 0 を返す | I2 |

## トレードオフ

- `K1b` を採用すれば `NotoNastaliqUrdu-Regular` 初回（`-23.3%` 命令）と `Amiri-Regular` 初回（`-1.4%` 命令）のキャッシュ確保費用を省けるが、`ChainContext` の入れ子参照や `ClassDef` 展開を必要とする `NotoSansDuployan-Regular` 初回（`+108.0%` 命令）と `Gulzar-Regular` 初回（`+10.1%` 命令）が大幅に悪化する。
- `K2` を採用すれば `MarkGlyphSets` を伴う `extra/hebrew`（`-0.86%` 命令）と `Gulzar-Regular` `fa-thelittleprince.txt`（`-0.43%` 命令）はわずかに減るが、標準の `apply_cold_*_lookup` 本体のコード肥大により `Amiri-Regular`（`+4.10%` 命令）をはじめ多数の初回項目が悪化する。
- そのため双方を却下し、コードの簡潔性と `51c53b7a` のベースライン性能を保つ判断とした。

## 結果

`51c53b7a` を基準（`ctrl.tsv`、ロードアベレージ `44.17 49.22 63.58` → `36.93 46.19 61.39`）とした `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`、43 項目、記録はセッション内一時ファイル `adr0466-shape.tsv`）の要約を下に示す。
`K1` と `K1b+K2` で `sofel-bench --once --filter "shaping"`（全 43 項目 HB 一致、終了コード 0）と `cargo +1.99 test -p sofel-shape` および `cargo +1.99 clippy -p sofel-shape --all-targets -- -D warnings` の通過を確認し、`K1b` と `K2` でも関連冷経路テストおよび `clippy` を通過した上で、両仮説の悪化により `crates/` と `bench/` を元の状態へ戻した。

| 実験 | ロードアベレージ（計測前 → 後） | `ALL`（43）`cyc` / `ins` | `WARM`（22）`cyc` / `ins` | `COLD`（21）`cyc` / `ins` | 主な変動項目（`ins_delta`） |
| --- | --- | ---: | ---: | ---: | --- |
| `K1`（`> 64` 生フォールバックあり） | `35.98 43.89 58.62` → `52.22 44.66 57.27` | `1.0765` / `1.0660` | `1.0222` / `0.9992` | `1.1366` / `1.1409` | `Nastaliq` 初回 `0.7656`、`Gulzar` 初回 `2.5789`、`Duployan` 初回 `2.0795` |
| `K1b`（`!use_lazy` `apply_cold` 維持） | `119.21 77.60 68.71` → `62.22 68.79 66.12` | `1.0331` / `1.0141` | `1.0415` / `0.9999` | `1.0243` / `1.0292` | `Nastaliq` 初回 `0.7667`、`Amiri` 初回 `0.9856`、`Duployan` 初回 `2.0795` |
| `K1b+K2`（対 `K1b`） | `84.93 78.09 70.52` → `54.05 67.35 67.15` | `0.9960` / `1.0029` | `0.9796` / `0.9995` | `1.0135` / `1.0066` | `extra/hebrew` 初回 `0.9913`、`Amiri` 初回 `1.0389` |
| `K1b+K2`（対 `ctrl`） | 同上 | `1.0290` / `1.0171` | `1.0203` / `0.9994` | `1.0381` / `1.0359` | `Nastaliq` 初回 `0.7663`、`Gulzar` 初回 `1.1281`、`Duployan` 初回 `2.0795` |
| `K2` 単独（対 `ctrl`） | `69.71 68.53 67.62` → `120.74 84.46 73.74` | `1.0247` / `1.0042` | `1.0331` / `1.0003` | `1.0161` / `1.0083` | `extra/hebrew` 初回 `0.9914`、`Gulzar` 初回 `0.9957`、`Amiri` 初回 `1.0410` |

## テスト設計

コード変更を戻した `51c53b7a` 上で、既存の `cargo +1.99 test -p sofel-shape`（`adr0247_i3_empty_line_variable_font_skips_advance_cache` および `adr0438_i4_cold_multi_subtable_keeps_warm_reuse_parity` を含む）、`sofel-bench --once --filter "shaping" --testdata target/testdata`、`cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-shape --all-targets -- -D warnings`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `adr-guard`（`check-status`、`check-numbers`、`links`）を実行して I1 と I2 を確認する。

## 受けいれ条件

- A1: `K1`、`K1b`、および `K2` を同一 `fat` LTO 条件で段階的に計測し、採用か却下の根拠となる数値が揃う（達成）。
- A2: 両仮説の棄却に伴い、`crates/` と `bench/` に実験差分が残らず（`git diff -- crates/ bench/` が空）、本 ADR が `Status: rejected` として記録される（達成）。
- A3: I1 と I2 を満たし、`cargo +1.99 test -p sofel-shape` と `sofel-bench --once --filter "shaping" --testdata target/testdata`（全 43 項目 HB 一致）が通過する（達成、差し戻し後に再確認済み）。
- A4: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-shape --all-targets -- -D warnings`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `adr-guard`（`check-status`、`check-numbers`、`links`、`check-range`）がすべて通過する（達成、差し戻し後に再確認済み）。

## 参考文献

- [ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)
- [ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- [ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)
- [ADR 0438](0438-deduplicate-cold-shaping-and-sanitize-lookups.md)
- [ADR 0464](0464-cold-gdef-deferral-single-pass-font-tables-and-extension-sanitize.md)
- [ADR 0465](0465-hoist-known-pairs-guard-and-ignore-marks-next-pair-pos.md)
