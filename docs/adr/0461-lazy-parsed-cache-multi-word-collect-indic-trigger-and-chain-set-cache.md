# ADR 0461: `LazyParsedCache` 遅延初期化、多ワード `collect_words_into`、Indic トリガ短絡、`chain_rules` 添字キャッシュ、および冷経路 `hit_mask` 維持

Status: accepted-pending

## 文脈

[ADR 0460](0460-cold-format3-prefilter-kerx-guard-and-wide-cold-dispatch.md) を取り込んだ `20f9ffc7` の時点の Wave 8 ギャップ監査では、残り 22 項目のうち 21 項目で命令数比が HarfBuzz（以下 HB）を既に下回っているものの、次の 4 つの構造的オーバーヘッドが残っていた。

- `apply_present_inner` が毎回の呼び出しで `LazyParsedCache` をスタック上にゼロ初期化し、また `words > 1`（`Devanagari`、`Nastaliq`、`SourceSerif`）で `collect_present` が一括収集を飛ばしていた。
- Indic シェーパーが `cat::H`、`cat::REPHA`、`cat::CM`、`cat::CS`、`cat::ZWJ`、`cat::ZWNJ`、および `pos::PRE_M` を含まない単純な行に対しても `initial_reordering_consonant_syllable` 内の `rphf`、`pref`、`joiner`、および `old_spec` halant 検査を実行していた。
- `try_chain_lazy_set` が `find_set_index` を毎回呼び出し、短い規則でも大きなスタックコピーを行っていた。
- 冷経路の `apply_forward_cold_gsub` と `apply_backward_cold_gsub` が置換後に `hit_mask_valid` を落とし、`ColdBufferUnique` の重複排除も `N > 32` で線形走査していた。

本 ADR は、[ADR 0059](0059-layout-sanitizer-diagnostics.md) I1、再利用バッファのゼロ確保契約（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)、[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）、`sofel-shape` の `#![no_std]`（`extern crate alloc` 範囲）および `#![forbid(unsafe_code)]`、ならびに HB 出力との完全一致を維持したまま、これら 4 箇所を削減する方針を決める。

## 調査した事項

以下の `cyc_delta` と `ins_delta` は試行側 ÷ 基準側のサイクル比と命令数比であり、`1.0000` 未満が改善を表す。
7 案を `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`）で段階的に検証し、4 案を採用して 3 案を棄却した。

1. `Exp 1B`（採用、`LazyParsedCache` 遅延初期化 + `collect_words_into` + 空ステージ省略）: `ctrl` 比で `ALL` `ins_delta` `0.9966`（`WARM` `0.9946`、`COLD` `0.9986`）だった。
2. `Exp 2A`（採用、Indic `has_reordering_trigger` 短絡）: `Exp 1B` 比で `ALL` `cyc_delta` `0.9918`、`ins_delta` `0.9994`（`WARM` `0.9988`、`COLD` `1.0000`）だった。
   精読時に `update_consonant_positions` と `final_reordering` への短絡が `pos::BASE_C` のみの入力等で不足しうると判明したため、`initial_reordering_consonant_syllable` 内の短絡のみ残した。
3. `Exp 3A`（採用、`chain_rules` セット添字キャッシュ + 8 要素以下小バッファ）: `Exp 2A` 比で `ALL` `ins_delta` `0.9996`（`WARM` `0.9996`、`COLD` `0.9997`、`NotoSansDuployan-Regular` 初回 `0.9889`）だった。
4. `Exp 4`（採用、冷経路 `hit_mask` 維持 + `ColdBufferUnique::ensure_hashed`）: `Exp 3A` 比で `ALL` `cyc_delta` `0.9904`、`ins_delta` `0.9994`（`WARM` `1.0000`、`COLD` `0.9988`、`Roboto-Regular` 初回 `en-thelittleprince.txt` `0.9779`）だった。
5. `Exp 1A`（不採用、`PARSED_CACHE_SLOTS = 4`）: `ALL` `ins_delta` `0.9994`（`cyc_delta` `1.0090`）だが 4 スロット競合で `NotoSansDuployan-Regular` 初回が `ins_delta` `1.0078` 悪化したため 16 スロットへ戻した。
6. `Exp 2B`（不採用、`Buffer` 並べ替え時の `lc.column` 同期回転）: `ALL` `cyc_delta` `1.0139`、`ins_delta` `1.0002`（`extra/hebrew` `1.0083`、`Gulzar-Regular` `1.0029` 悪化）のため棄却した。
7. `Exp 3B`（不採用、`apply_marks` 連続 base および `base_offset` キャッシュ）: `WARM` `ins_delta` `1.0004`、`NotoNastaliqUrdu-Regular` `fa-thelittleprince.txt` `ins_delta` `1.0035`（`cyc_delta` `1.1298`）、`extra/hebrew` `ins_delta` `1.0078` 悪化のため棄却した。

## 実装すること

以下の行番号は本 ADR 適用後のソースツリーを指す。

### 1. `LazyParsedCache` 遅延初期化、多ワード `collect_words_into`、および空ステージ省略（`Exp 1B`）

[`glyph_lookups.rs`](../../crates/sofel-shape/src/layout/glyph_lookups.rs#L195) に `collect_words_into` を追加し、`words == 2`、`3`、および `>= 4` で `lc.present` 全ワードとワード 0 の `lc.column` を一括収集する。
[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L3079) では `LazyParsedCache::slots` を `Option` 化して `#[cold] #[inline(never)] fn init_slots` で遅延初期化する。
[`collect_present`](../../crates/sofel-shape/src/layout/apply.rs#L2839) で `collect_words_into` を呼び、[`apply_present_inner`](../../crates/sofel-shape/src/layout/apply.rs#L9662) では `!list.is_empty()` のステージのみ処理する。

### 2. Indic `has_reordering_trigger` 短絡（`Exp 2A`）

[`indic.rs`](../../crates/sofel-shape/src/shapers/indic.rs#L460) の `setup_masks` で `cat::H | cat::REPHA | cat::CM | cat::CS | cat::ZWJ | cat::ZWNJ` または `pos::PRE_M` の有無を `buffer.scratch_flags` の `scratch::SHAPER0`（[`buffer.rs`](../../crates/sofel-shape/src/buffer.rs#L185)）に記録する。
このビットが立っていない場合、[`indic.rs`](../../crates/sofel-shape/src/shapers/indic.rs#L615) の `initial_reordering_consonant_syllable` 内の `rphf`、`pref`、`joiner`、および `old_spec` halant 検査を短絡する（`update_consonant_positions` と `final_reordering` は健全性のため短絡しない）。

### 3. `chain_rules` セット添字の直接キャッシュと小バッファ高速経路（`Exp 3A`）

[`buffer.rs`](../../crates/sofel-shape/src/buffer.rs#L1311-L1312) の `LazySubtableCache` に `chain_set_off: u32` と `chain_set_len: u32`、[`LazyLayoutCache`](../../crates/sofel-shape/src/buffer.rs#L1536) に `chain_set_indices: Vec<u32>` を追加する。
[`chain_rules.rs`](../../crates/sofel-shape/src/layout/chain_rules.rs#L891) に `find_set_index_linear` を追加し、`compile_one_lazy` では `insert_sorted = false` とする。
[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L6356) に `LookupSource::CompiledLazy { set_idx, rule_idx, len }` を追加し、[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L7824-L7935) でセット添字をキャッシュする（空や欠落セットは `CHAIN_SET_EMPTY = u32::MAX - 1` で即座に `Some(false)`、コンパイル失敗は `CHAIN_SET_FALLBACK = u32::MAX` で `None` を返して直接イテレータ経路へ落とす）。
また [`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L7512)、[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L8145)、および `8208-8235` 行目で 8 要素以下の小バッファ高速パスと長規則の `#[cold]` フォールバックに分ける。

### 4. 冷経路 `hit_mask` 維持と `ColdBufferUnique::ensure_hashed`（`Exp 4`）

[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L10026) に `ColdBufferUnique::ensure_hashed`（256 スロット開放番地法）を追加し、`N > 32` での重複排除に用いる。
[`apply_forward_cold_gsub`](../../crates/sofel-shape/src/layout/apply.rs#L10486) では `rem.clear_lsb()`（`10505` 行目）で走査し、[`apply_backward_cold_gsub`](../../crates/sofel-shape/src/layout/apply.rs#L10589) を含め、非文脈の置換後に `hit_mask_valid` を維持する（`Context`、`ChainContext`、`ReverseChainSingle` では `hit_mask_valid = false` とする）。

## 実装しないこと

不採用とした `Exp 1A`（`PARSED_CACHE_SLOTS = 4`）、`Exp 2B`（`lc.column` 同期回転）、および `Exp 3B`（`apply_marks` 連続 base キャッシュ）は実装しない。

## 不変条件

- I1: `collect_words_into` は `words >= 2` について従来のワード別走査と同一の `present` ビット集合およびワード 0 の `column` を構築し、`LazyParsedCache::init_slots` は初回アクセス時に 16 スロットすべてを既定値で初期化する。
- I2: `scratch::SHAPER0` が `0` のとき、`cat::H`、`cat::REPHA`、`cat::CM`、`cat::CS`、`cat::ZWJ`、`cat::ZWNJ`、および `pos::PRE_M` は存在しないため、`initial_reordering_consonant_syllable` 内の該当検査は結果を変えない。
- I3: `chain_set_indices` の格納上限（`n <= 8192` かつ合計 `<= 65_536`）を超える場合や未キャッシュ時は従来の `find_set_index_linear` へ落ち、`CHAIN_SET_EMPTY`（空/欠落セット）は `Some(false)`、`CHAIN_SET_FALLBACK`（コンパイル失敗）は `None` を返してフォールバックする。
- I4: `ColdBufferUnique::ensure_hashed` は線形走査と同一のユニーク集合および `min_cp` と `max_cp` を構築し、冷経路 GSUB は非文脈の置換後も未処理ビットを落とさずに `hit_mask` を維持する。
- I5: `sofel-shape` は `#![no_std]`（`extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、および再利用バッファのゼロ確保契約（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)、[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）を維持し、全 43 項目の HB 出力と完全一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `words == 2`、`3`、および `>= 4` のレイアウト表 | ワード別走査と同一の `present` および `column` | I1 |
| `cat::H`/`REPHA`/`CM`/`CS`/`ZWJ`/`ZWNJ` と `pos::PRE_M` を含まない Indic 入力 | `SHAPER0 == 0` のまま従来と同一出力 | I2 |
| `chain_set_indices` が `65_536` 上限に到達、または `compile_one_lazy` が `None` を返したセット | `find_set_index_linear` または直接イテレータ経路に落ち出力一致 | I3 |
| `N > 32` かつ重複グリフ多数の冷入力 | `ensure_hashed` で同一ユニーク集合および `min_cp`/`max_cp` | I4 |
| `Context`、`ChainContext`、`ReverseChainSingle` を含む冷ルックアップ | `hit_mask_valid` を維持せず安全側で HB と一致 | I4 |
| 全 43 項目の HB 出力比較 | 全項目完全一致 | I5 |

## トレードオフ

- `LazyLayoutCache` に `chain_set_indices: Vec<u32>` が加わるが、`LazyLayoutCache::reset_tables`（[`buffer.rs`](../../crates/sofel-shape/src/buffer.rs#L1774)）の `1797` 行目で `clear()` して再利用するため、温経路での追加確保は発生しない（上限 `65_536` 要素）。
- `ColdBufferUnique::ensure_hashed` は `N > 32` のときに 256 スロットの開放番地テーブルを使うためスタック使用量はやや増えるが、全 4 変更の累積計測では `Roboto-Regular` 初回 `en-thelittleprince.txt`（`ins_delta` `0.9748`）と `NotoSansDuployan-Regular` 初回（`0.9863`）で削減を得た（各単体実験値: `Exp 3A` `Duployan` 初回 `0.9889`、`Exp 4` `Roboto` 初回 `0.9779`）。

## 結果

`20f9ffc7` を基準とした `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`、43 項目、ロードアベレージ `413.72 396.88 382.70`）で次の結果を得た。

- 全 43 項目幾何平均: 対 HB サイクル比 `0.4103` から `0.4101`（`cyc_delta` `0.9923`、`ins_delta` `0.9950`）。
- 温状態 22 項目幾何平均: `0.5378` から `0.5387`（`cyc_delta` `0.9897`、`ins_delta` `0.9930`）。
- 初回（冷状態）21 項目幾何平均: `0.3091` から `0.3082`（`cyc_delta` `0.9951`、`ins_delta` `0.9971`）。
- 全 43 項目で最大の命令数増加は `Gulzar-Regular` 初回 `fa-thelittleprince.txt` の `ins_delta` `1.0039`（対 HB 比 `0.6261` → `0.6234`）だった。

主な改善および `0.50` 倍付近の項目の結果を下に示す。

| 対象 | 入力 | 基準 → 試行（対 HB 比） | `cyc_delta` | `ins_delta` |
| --- | --- | --- | ---: | ---: |
| `NotoSansDevanagari-Regular` | `shaping hi-words.txt` | `0.7324` → `0.6690` | `0.9657` | `0.9538` |
| `Amiri-Regular` | `shaping fa-thelittleprince.txt` | `0.4501` → `0.4637` | `0.9876` | `0.9732` |
| `Roboto-Regular` | `first shaping en-thelittleprince.txt` | `0.4248` → `0.4131` | `0.9790` | `0.9748` |
| `extra/devanagari` | `shaping role-default-und` | `0.9593` → `0.9641` | `0.9952` | `0.9862` |
| `NotoSansDuployan-Regular` | `first shaping duployan.txt` | `0.7543` → `0.7377` | `0.9688` | `0.9863` |
| `extra/myanmar` | `shaping role-default-und` | `0.8327` → `0.8163` | `0.9862` | `0.9878` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-words.txt` | `0.6341` → `0.6785` | `0.9790` | `0.9893` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-thelittleprince.txt` | `0.7115` → `0.7042` | `0.9556` | `0.9894` |
| `extra/arabic` | `shaping role-default-und` | `1.0377` → `0.9910` | `0.9876` | `0.9940` |
| `Mplus1p-Regular` | `first shaping ja-runs.txt TTB` | `0.5206` → `0.5174` | `0.9839` | `0.9941` |
| `Roboto-Regular` | `shaping en-words.txt` | `0.5037` → `0.4894` | `0.9517` | `0.9960` |
| `Mplus1p-Regular` | `shaping ja-runs.txt` | `0.4987` → `0.5068` | `0.9902` | `0.9984` |

検証コマンドでは、`cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-read -p sofel-shape --all-targets -- -D warnings`、`cargo +1.99 test -p sofel-read -p sofel-shape`（失敗 0、無視 0）、および `sofel-bench --testdata target/testdata --once --filter "shaping"`（全 43 項目 HB 一致、終了コード 0）を確認した（`SHAPER0` と `CHAIN_SET_FALLBACK` 修正後に `sofel-shape` のテスト、`clippy`、および `fmt` を再実行）。

## テスト設計

新規テストは追加せず、`sofel-read` および `sofel-shape` の既存テスト全スイート（再利用バッファのゼロ確保テスト、`adr0438_cold_dedup`、`shapers` テストを含む）および `sofel-bench --once --filter "shaping"` の全 43 項目 HB 一致検査で I1 から I5 を検証する。
依存、テスト名、skip 0 件、および C API 整合は `sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、および `RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` で確かめる。

## 受けいれ条件

- A1: I1 から I5 を満たし、`sofel-read` と `sofel-shape` の全テストが通過する。
- A2: `sofel-bench --once --filter "shaping"` で全 43 項目が HB と一致する。
- A3: `fat` LTO 対計測の幾何平均が全 43 項目、温状態 22 項目、および初回 21 項目のすべてで `cyc_delta < 1.0000` かつ `ins_delta < 1.0000` である。
- A4: `cargo +1.99 fmt --check`、`clippy -- -D warnings`、`check-deps.sh`、`check-test-names.sh`、`count-test-skips.sh`（`0`）、`check-capi.sh`、および `adr-guard`（`check-status`、`check-numbers`、`links`、`check-range`）がすべて通過する。

## 参考文献

- [ADR 0059](0059-layout-sanitizer-diagnostics.md)
- [ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)
- [ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- [ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)
- [ADR 0460](0460-cold-format3-prefilter-kerx-guard-and-wide-cold-dispatch.md)
