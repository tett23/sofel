# ADR 0460: `kerx` 探索省略、単一部分表 `ColdBufferUnique`、冷経路 Format 3 事前フィルタ、および `u128` 二系統冷ディスパッチ

Status: accepted-pending

## 文脈

[ADR 0459](0459-deferred-output-rules-side-mask-and-indic-fast-path.md) を取り込んだ `d3ad4fb8` の時点でも、初回シェーピング（`first shaping`）の 11 項目が対 HarfBuzz（以下 HB）サイクル比 `0.50` 倍を超えている（`Amiri-Regular` `1.0119`、`extra/balinese` `0.8590`、`NotoSansDuployan-Regular` `0.7952`、`extra/source-han` 縦書き `0.7646`、`extra/arabic` `0.7081`、`Gulzar-Regular` `0.6572`、`extra/hebrew` `0.6429`、`extra/khmer` `0.6377`、`extra/source-serif` `0.5747`、`Roboto-Regular` `0.5367`、`Mplus1p-Regular` 縦書き `0.5127`）。

本 ADR は、[ADR 0059](0059-layout-sanitizer-diagnostics.md) I1（サニタイズによる `GSUB`、`GPOS`、および `GDEF` 採否の HB 15.1.0 一致）、再利用バッファのゼロ確保契約（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)、[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）、`sofel-shape` の `#![no_std]`（`extern crate alloc` 範囲）および `#![forbid(unsafe_code)]`、ならびに HB 出力との完全一致を維持したまま、初回シェーピングの不要なテーブル探索、冷経路の反復確保、および Format 3 過剰走査を削減する方針を決める。

## 調査した事項

以下の `cyc_delta` と `ins_delta` は試行側 ÷ 基準側のサイクル比と命令数比であり、`1.0000` 未満が改善を表す。
`fat` LTO 対計測（`SOFEL_PAIRED_MS=250`）で各変更を段階的に検証し、5 案を採用して 4 案を棄却した。

1. `kerx` と `ankr` の探索スキップ（採用、`exp1b` vs `ctrl`）: `ALL` `ins_delta` `0.9983`、`WARM` `0.9986`（最大 `1.0020`）、`COLD` `0.9978`（`Mplus1p-Regular` 縦書き `0.9900`、`Roboto-Regular` `0.9922`）だった。
2. `num_subtables == 1` の `ColdBufferUnique` 化（採用、`exp2a` vs `exp1b`）: `ALL` `ins_delta` `0.9967`、`WARM` `1.0008`、`COLD` `0.9924`（`Amiri-Regular` `0.9869`、`extra/hebrew` `0.9833`、`extra/source-serif` `0.9872`）だった。
3. `apply_forward_cold_gsub` の遅延 `clear_output` と `union_hit_mask` 反復（採用、`exp2b` vs `exp2a`）: `ALL` `ins_delta` `0.9985`、`WARM` `1.0002`、`COLD` `0.9966`（`Amiri-Regular` `0.9573`、`cyc_delta` `0.9466`）だった。
4. 冷経路 Format 3 事前フィルタ（採用、`exp2c` vs `exp2b`）: `ALL` `ins_delta` `0.9961`、`WARM` `1.0003`、`COLD` `0.9917`（`Amiri-Regular` `0.9174`、`cyc_delta` `0.9088`、`extra/balinese` `0.9002`、`cyc_delta` `0.8692`）だった。
5. `COLD_SMALL_LIMIT = 32`（`u32`）と `33..128`（`u128`）の二系統ディスパッチ（採用、`exp3_dual` vs `exp2c`）: `ALL` `ins_delta` `0.9966`、`WARM` `0.9997`、`COLD` `0.9933`（`Roboto-Regular` `0.5427` → `0.4373`、`cyc_delta` `0.8083`、`ins_delta` `0.8641`）だった。
6. キャッシュレス `v_advances_and_origins` および `v_origins`（不採用、`exp1a` および `exp1a_cold`）: インライン版は `COLD` `ins_delta` `0.9988` に対し `WARM` `1.0017`（`Mplus1p-Regular` 温状態 `+0.56%`）、`ALL` `1.0002` だった。
   `#[cold] #[inline(never)]` 版も `WARM` `1.0019`、`ALL` `1.0004` となり棄却した。
7. 全長さ一律 `COLD_LEN_LIMIT = 64`（`u64`）および `128`（`u128`）（不採用、`exp3_64`、`exp3_128`）: 一律 `64` は `ALL` `1.0025`、`COLD` `1.0053`（`Amiri-Regular` `1.0203`、`extra/source-han` `1.0147`）だった。
   一律 `128` は `Roboto-Regular` `0.8574` を得た一方、2.5 KB 初期化と `u128` 演算で `Amiri-Regular` `1.0979`、`extra/balinese` `1.0345`、`COLD` `1.0087`、`ALL` `1.0042` となり棄却した。

## 実装すること

以下の行番号は本 ADR 適用後のソースツリーを指す。

### 1. `ShapePlan::new_from_layout` の `kerx` および `ankr` 探索スキップ

[`plan.rs`](../../crates/sofel-shape/src/plan.rs#L612-L620) において、`has_gsub = morx.is_none() && layout.gsub.has_data` かつ `has_gpos_kern = has_gpos && map.feature_index(GPOS, kern_tag).is_some()` のときに `kerx` と `ankr` の探索を省略する。

### 2. 単一部分表 `ColdBufferUnique` 化

[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L9984) の `ColdGlyphs` から `Direct` バリアントを削除し、`apply_cold_gsub_lookup`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L10464)）および `apply_cold_gpos_lookup`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L10586)）では `num_subtables == 0` で即座に戻り、`num_subtables == 1` でも単一アクティブ時は `Single`、複数時は `ColdBufferUnique` を使う。

### 3. `apply_forward_cold_gsub` の遅延 `clear_output` と `union_hit_mask` 直接反復

[`apply_forward_cold_gsub`](../../crates/sofel-shape/src/layout/apply.rs#L10264) では `prepare_deferred_output()` を使い、`hit_mask_valid` の間は `union_hit_mask` の立っているビット位置のみを反復し、終了時に `sync_with_links(ret)` で同期する。

### 4. 冷経路 Format 3 事前フィルタ

`!TRACK_UNSAFE` 時に、`prefilter_cold_forward_array`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L10033)）と `prefilter_cold_chain_parts`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L10063)）によって `SequenceContext::Coverages` と `ChainedSequenceContext::Coverages` の `bt`、`in`、および `la` 長の境界検査と `ColdBufferUnique` による位置絞り込みを行う。
`hit_mask == 0` でスキップした場合は `skipped_any = true` を記録する。

### 5. `u32` と `u128` の二系統冷ディスパッチ

[`COLD_SMALL_LIMIT = 32`](../../crates/sofel-shape/src/layout/apply.rs#L9642) を維持して `len <= 32` では `u32` 版の [`ColdBufferUnique`](../../crates/sofel-shape/src/layout/apply.rs#L9772) を使い、`!is_warm && buffer.len > 32 && buffer.len < WARM_RUN (128)` のときのみ `u128` 版の [`apply_map_fallback_cold`](../../crates/sofel-shape/src/layout/apply.rs#L10776) を呼ぶ（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L10767)）。
あわせて `adr0247_i3` の再利用時ゼロ確保契約を維持するため、`!lc.warm && buffer.len > COLD_SMALL_LIMIT && lc.subtables.capacity() == 0 && (!lc.gsub.is_empty() || !lc.gpos.is_empty())` のときに `lc.subtables.reserve(64)` を事前実行する（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L10728-L10733)）。

## 実装しないこと

不採用としたキャッシュレス `v_advances_and_origins` および `v_origins`、ならびに全長さ一律 `64` および `128` の `COLD_LEN_LIMIT` は実装しない。

## 不変条件

- I1: `has_gsub && has_gpos_kern` は `candidate.is_some()` のときに `kerx` が適用されない十分条件であり、`ShapePlan` の `kerx`、`apply_gpos`、および `legacy_kern` 判定を変えない。
- I2: `ColdGlyphs::Single` および `ColdBufferUnique<M, N>` は、`num_subtables == 1` を含む全部分表数で、従来の `Direct` と同じ一致位置ビット集合を返す。
- I3: `apply_forward_cold_gsub` は `prepare_deferred_output()` と `sync_with_links(ret)` を組み合わせて遅延出力状態を正しく同期し、`union_hit_mask` のビットのみを巡回しても非一致位置に対する副作用を失わない。
- I4: 冷経路 Format 3 事前フィルタは `!TRACK_UNSAFE` 下で必ず不一致となる長さ不足またはカバレッジ不一致のみを棄却する。
- I5: `!is_warm && buffer.len > 32 && buffer.len < WARM_RUN (128)` で `u128` 経路、それ以外の冷経路（`len <= 32`）で `u32` 経路を使う二系統ディスパッチは、`buffer.len` に対してビット幅が足り、かつ `!lc.warm && buffer.len > 32 && lc.subtables.capacity() == 0 && (!lc.gsub.is_empty() || !lc.gpos.is_empty())` の `lc.subtables.reserve(64)` により再利用バッファのゼロ確保契約（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)、[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）を維持する。
- I6: `sofel-shape` は `#![no_std]`（`extern crate alloc` 範囲）および `#![forbid(unsafe_code)]` を維持し、全 43 項目の HB 出力と完全一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `morx` なし、`GSUB` あり、`GPOS` に `kern` あり | `kerx` および `ankr` を読まずに同じ計画を返す | I1 |
| `num_subtables == 0` または `1` の冷ルックアップ | `0` は即時復帰、`1` は `Single` または `ColdBufferUnique` で従来と一致 | I2 |
| 初回置換後に残余ビットを持つ `apply_forward_cold_gsub` | `ensure_output()` と `sync_with_links(ret)` 後に `apply_covered_win` で一致 | I3 |
| `!TRACK_UNSAFE` 下の Format 3 冷ルックアップ（長不足または無視グリフ含む） | 偽陰性なしで HB と一致 | I4 |
| `buffer.len == 32`、`33`、`67`、`127`、`128`（`!is_warm` / `is_warm`） | `32` 以下は `u32`、`!is_warm` の `33..128` は `u128`、`128` 以上は温経路で一致 | I5 |
| 空 `GSUB` かつ空 `GPOS` の初回 `buffer.len > 32` | `lc.subtables.reserve(64)` を呼ばない | I5 |
| 全 43 項目の HB 出力比較 | 全項目完全一致 | I6 |

## トレードオフ

- `apply_map_fallback_cold` が `M = u32` と `M = u128` の 2 通りに単相化されるためバイナリサイズはやや増えるが、短尺（`<= 32`）の `Amiri-Regular` や `extra/balinese` を遅くすることなく、`Roboto-Regular` 初回（`len = 67`）の命令数を `13.8%` 削減できる。
- 一部項目では `NotoSansDuployan-Regular` 初回（`ins_delta` `1.0022`）や `NotoSansDevanagari-Regular` 温状態（`1.0012`）のわずかな命令数増があるものの、`COLD` 21 項目幾何平均は `ins_delta` `0.9728`、`WARM` 22 項目幾何平均は `1.0000` と良好である。

## 結果

`d3ad4fb8` 相当（`5f58928a`）を基準とした `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`、43 項目）で次の結果を得た。
ロードアベレージは計測直後 `513.07 404.87 352.41`、集計時点 `312.79 372.94 351.15` だったため、決定論的な命令数比（`ins_delta`）を重視して評価した。

- 全 43 項目幾何平均: 対 HB サイクル比 `0.4253` から `0.4177`（`cyc_delta` `0.9839`、`ins_delta` `0.9866`）。
- 初回（冷状態）21 項目幾何平均: `0.3286` から `0.3199`（`cyc_delta` `0.9701`、`ins_delta` `0.9728`）。
- 温状態 22 項目幾何平均: `0.5441` から `0.5388`（`cyc_delta` `0.9972`、`ins_delta` `1.0000`、最大 `1.0012`）。

対象とした初回シェーピング 11 項目の結果を下に示す。

| 対象 | 入力 | 基準 → 試行（対 HB 比） | `cyc_delta` | `ins_delta` |
| --- | --- | --- | ---: | ---: |
| `Amiri-Regular` | `fa-thelittleprince.txt` | `1.0119` → `0.8755` | `0.8591` | `0.8706` |
| `extra/balinese` | `role-default-und` | `0.8590` → `0.7623` | `0.8805` | `0.8911` |
| `NotoSansDuployan-Regular` | `duployan.txt` | `0.7952` → `0.7912` | `0.9983` | `1.0022` |
| `extra/source-han` 縦書き | `role-default-und` | `0.7646` → `0.7608` | `0.9920` | `0.9966` |
| `extra/arabic` | `role-default-und` | `0.7081` → `0.7087` | `0.9840` | `0.9930` |
| `Gulzar-Regular` | `fa-thelittleprince.txt` | `0.6572` → `0.6610` | `1.0132` | `0.9920` |
| `extra/hebrew` | `role-default-und` | `0.6429` → `0.6353` | `0.9904` | `0.9914` |
| `extra/khmer` | `role-default-und` | `0.6377` → `0.6314` | `1.0060` | `0.9955` |
| `extra/source-serif` | `role-default-und` | `0.5747` → `0.5647` | `0.9880` | `0.9795` |
| `Roboto-Regular` | `en-thelittleprince.txt` | `0.5367` → `0.4396` | `0.8069` | `0.8621` |
| `Mplus1p-Regular` 縦書き | `ja-runs.txt` | `0.5127` → `0.5231` | `0.9993` | `0.9987` |

検証コマンドでは、`cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-read -p sofel-shape --all-targets -- -D warnings`、`cargo +1.99 test -p sofel-read -p sofel-shape`（91 スイート計 802 件通過、失敗 0、無視 0）、`sofel-bench --testdata target/testdata --once --filter "shaping"`（全 43 項目 HB 一致、終了コード 0）、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`（`2428` 関数）、および `adr-guard`（`check-status`、`check-numbers`、`links`）が通過した。

## テスト設計

新規テストは追加せず、次の既存テスト群および実フォント一致検査で I1 から I6 を検証する（境界入力の網羅は既存 `adr0247_i3`、`adr0438_cold_dedup`、および `shaping` パリティ検査が担う）。

- `sofel-read` および `sofel-shape` の既存テスト 802 件（`adr0247_i3`、`adr0438_cold_dedup` を含む）。
- `sofel-bench --once --filter "shaping"`（全 43 項目 HB 一致）。
- `sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、および `RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`。

## 受けいれ条件

- A1: I1 から I6 を満たし、`sofel-read` と `sofel-shape` の全テストが通過する。
- A2: `sofel-bench --once --filter "shaping"` で全 43 項目が HB と一致する。
- A3: `fat` LTO 対計測の幾何平均が全 43 項目と初回 21 項目の双方で `cyc_delta < 1.0000` かつ `ins_delta < 1.0000` であり、温状態 22 項目で `ins_delta <= 1.0005` である。
- A4: `cargo +1.99 fmt --check`、`clippy -- -D warnings`、`check-deps.sh`、`check-test-names.sh`、`count-test-skips.sh`（`0`）、`check-capi.sh`、および `adr-guard`（`check-status`、`check-numbers`、`links`、`check-range`）がすべて通過する。

## 参考文献

- [ADR 0059](0059-layout-sanitizer-diagnostics.md)
- [ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)
- [ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- [ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)
- [ADR 0459](0459-deferred-output-rules-side-mask-and-indic-fast-path.md)
