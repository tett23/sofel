# ADR 0473: 冷多サブテーブル適用維持、検証内側ループと `Budget` 集約、および `MapBuilder` 二方向走査合流

Status: accepted-pending

## 文脈

[ADR 0472](0472-warm-short-run-gpos-len1-digest-and-neighbor-fast-paths.md) の導入後も、冷状態（`first shaping`）の固定費として三つの経路が残っていた。
第一に、`apply_map_fallback_cold` が `COLD_SUBTABLE_LIMIT = 64` を超えるサブテーブル数のルックアップを冷経路から外し、加えて `apply_forward_cold_gsub` が `skipped_any && has_context` 下での `Context` または `ChainContext` 成立時に `raw_fallback = true` へ倒していたため、`Gulzar-Regular` の `first shaping fa-thelittleprince.txt`（`12,212,252` 命令、対 HB サイクル比 `0.6322`）などで `16` スロット `LazyParsedCache` のスラッシングや全サブテーブル走査への後退が起きていた。
第二に、`sofel-read` のレイアウト検証（`assess`）が `role-default-und` 初回整形全体の大きい割合を占めており、`subtable_body`、`marks`、アンカー検査、`covers`、および `chain_body` 形式 3 におけるスライス取得と `Budget::take` 往復が毎要素のオーバーヘッドになっていた。
第三に、`Table::features_map` が `LangSys` 特徴添字とタグを 1 件ずつ取り出して事後に `is_sorted_by` と `is_sorted_by_key` を二重走査し、`MapBuilder::compile` が整列済みの `merged` に対しても `feature_indices` へ毎回 `binary_search_by_key` を呼んでいた。

本 ADR は、`sofel-shape` の `#![no_std]`（`extern crate alloc`）、`#![forbid(unsafe_code)]`、`Font` および `ShapePlan` への内部可変性禁止（[ADR 0003](0003-crate-layers.md)）、`sofel-read` の検証判定と [ADR 0059](0059-layout-sanitizer-diagnostics.md) および [ADR 0464](0464-cold-gdef-deferral-single-pass-font-tables-and-extension-sanitize.md) 互換診断の完全維持、再利用バッファでのゼロ割り当て契約、ならびに HarfBuzz（以下 HB）出力との完全一致を保ったまま、これら 3 群の構造的コストを削減する設計を定める。

## 調査した事項

以下の `cyc_delta` と `ins_delta` は試行 ÷ 基準（`impl/adr0472`、`7950a54f`）のサイクル比と命令数比であり、`1.0000` 未満が改善を表す。
`fat` LTO（`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`）で `shaping` 43 項目を段階的に対計測し、採用候補（B1c、B2、B5c）を積み上げて不採用案（B1ab、B2b、B5a、B5b）を棄却した。

1. **B1a（中間土台、冷多サブテーブル制限撤廃と `refresh_cold_gsub_scratch` のインライン展開）**: 基準比で `ALL` `cyc_delta=1.0001`、`ins_delta=0.9995`、`WARM` `cyc_delta=0.9992`、`ins_delta=1.0004`、`COLD` `cyc_delta=1.0010`、`ins_delta=0.9986` だった。
   `Gulzar-Regular` `first shaping fa-thelittleprince.txt` は `12,212,252 -> 11,600,677` 命令（`ins_delta=0.9499`、`cyc_delta=0.9254`）へ大幅改善したが、`apply_forward_cold_gsub` 肥大化により `extra/devanagari` 初回が `500,326 -> 503,528` 命令（`ins_delta=1.0064`）へ後退した。
2. **B1ab（不採用、未温時 `apply_lazy_subtables_with_win` の `candidates` 迂回）**: B1a 比で `ALL` `cyc_delta=1.0028`、`ins_delta=1.0010`、`COLD` `cyc_delta=0.9980`、`ins_delta=1.0019` へ悪化し、`NotoSansDuployan-Regular` `first shaping duployan.txt` が `70,350,861 -> 74,017,023` 命令（基準比 `1.0521`）へ後退したため棄却し差し戻した。
   `duployan.txt` 先頭行は `30` 文字から `MultipleSubst` で `32` 文字超へ伸長して遅延経路へ入るため、候補絞込を外すと多サブテーブル走査が増えて逆効果になった。
3. **B1c（採用、`refresh_cold_gsub_scratch` を `#[cold] #[inline(never)]` で外出し）**: 基準比で `ALL` `cyc_delta=0.9924`、`ins_delta=0.9998`、`WARM` `cyc_delta=0.9882`、`ins_delta=1.0003`、`COLD` `cyc_delta=0.9968`、`ins_delta=0.9992` となった。
   `Gulzar-Regular` `first shaping fa-thelittleprince.txt` は `12,212,252 -> 11,573,036` 命令（`ins_delta=0.9477`、`cyc/HB=0.5775`）へ向上し、B1a で見られた `extra/devanagari` 初回のサイクル後退も解消した（`cyc_delta=0.9974`）。
4. **B2（採用、`sofel-read` 検証内側ループ、`marks_fmt1`、`anchor_fmt3`、`covers_u16_rem` `#[inline(always)]`、および `chain_body` 形式 3 統合）**: B1c 比で `ALL` `cyc_delta=1.0051`、`ins_delta=0.9944`、`WARM` `ins_delta=1.0000`、`COLD` `cyc_delta=0.9921`、`ins_delta=0.9886` だった。
   `extra/source-han` 初回 TTB（`-6.40%` 命令）、`extra/balinese` 初回（`-5.10%` 命令）、`Amiri-Regular` 初回（`-4.06%` 命令）、`Roboto-Regular` `first shaping en-words.txt`（`-3.61%` 命令）、および `extra/khmer` 初回（`-2.96%` 命令）を縮減し、基準比でも `COLD` `ins_delta=0.9878` となった。
5. **B2b（不採用、`covers_u16_rem` の `#[inline]` 化と `subtable_body` 統合）**: B2 比で `ALL` `cyc_delta=0.9947`、`ins_delta=1.0062`、`COLD` `cyc_delta=1.0015`、`ins_delta=1.0130` へ悪化したため棄却し、`#[inline(always)]` の `covers_u16_rem` へ戻した。
6. **B5a（不採用、`features_map` 1 パス化と 8 段線形探索付き `find_feature_cursor` および `merged_sorted` 分岐）**: B2 比で `ALL` `cyc_delta=0.9941`、`ins_delta=1.0032`、`COLD` `cyc_delta=0.9900`、`ins_delta=1.0069` となった。
   `!self.is_simple` 側では全項目が改善した一方、`is_simple` 側の `compile` へコード膨張を招いて `COLD` 命令数が悪化したため棄却した。
7. **B5b（不採用、`is_simple` 時 `merged.sort_by_key` 追加）**: B5a 比で `ALL` `cyc_delta=1.0014`、`ins_delta=1.0045`、`COLD` `cyc_delta=1.0089`、`ins_delta=1.0091`（`extra/amstelvar` 初回 `+10.71%` 命令）へ後退したため棄却した。
8. **B5c（採用、`features_map` 1 パス単調判定と `!self.is_simple` 時のみの軽量二方向カーソル合流）**: B2 比で `ALL` `cyc_delta=0.9944`、`ins_delta=0.9974`、`WARM` `cyc_delta=0.9983`、`ins_delta=0.9997`、`COLD` `cyc_delta=0.9903`、`ins_delta=0.9951` を達成した。
   `NotoSansDevanagari-Regular` 初回（`-3.73%` 命令）、`extra/khmer` 初回（`-2.33%` 命令）、`extra/arabic` 初回（`-2.06%` 命令）、`Amiri-Regular` 初回（`-1.49%` 命令）を縮減し、`B1c + B2 + B5c` 全体で基準比 `ALL` `cyc_delta=0.9918`、`ins_delta=0.9916`、`COLD` `cyc_delta=0.9793`、`ins_delta=0.9829` を得た。

## 実装すること

以下の行番号は本 ADR 適用後のソースツリーを指す。

### 1. 冷多サブテーブル適用維持と `raw_fallback` バイパス（B1c）

[`apply_map_fallback_cold`](../../crates/sofel-shape/src/layout/apply.rs#L11942-L12280) の `GSUB` 経路（[`apply.rs#L12009-L12025`](../../crates/sofel-shape/src/layout/apply.rs#L12009-L12025)）および `GPOS` 経路（[`apply.rs#L12144-L12157`](../../crates/sofel-shape/src/layout/apply.rs#L12144-L12157)）から `COLD_SUBTABLE_LIMIT = 64` の制限を外し、`!is_warm && len <= N` の範囲ではサブテーブル数にかかわらず [`apply_cold_gsub_lookup`](../../crates/sofel-shape/src/layout/apply.rs#L11625-L11694) と [`apply_cold_gpos_lookup`](../../crates/sofel-shape/src/layout/apply.rs#L11698-L11795) へ渡す。
サブテーブル収集を [`collect_cold_gsub_subtables`](../../crates/sofel-shape/src/layout/apply.rs#L11543-L11621) へ切り出し、`apply_cold_gsub_lookup` が共有する。

[`apply_forward_cold_gsub`](../../crates/sofel-shape/src/layout/apply.rs#L11295-L11410) では、文脈適用成立時の状態分岐（[`apply.rs#L11369-L11401`](../../crates/sofel-shape/src/layout/apply.rs#L11369-L11401)）で `Context` または `ChainContext` かつ `skipped_any && has_context` のとき、`c.buffer.len <= N` であれば `raw_fallback = true` へ倒さず [`refresh_cold_gsub_scratch`](../../crates/sofel-shape/src/layout/apply.rs#L11261-L11292)（`#[cold] #[inline(never)]`）を呼ぶ。
`refresh_cold_gsub_scratch` は残り範囲 `c.buffer.idx..len` の有効グリフマスク `rem_active` を組み直し、`cold_unique` を無効化したうえで `can_prefilter = !c.buffer.have_separate_output && c.buffer.out_len == c.buffer.idx` を渡して `collect_cold_gsub_subtables` を再実行し、`c.buffer.len > N` の場合のみ従来の `raw_fallback = true` へ移る。

### 2. `sofel-read` 検証内側ループと `Budget` 集約（B2）

[`subtable_body`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L117-L121) は先頭 2 バイト読取を `data.first_chunk::<2>()` へ変更し、`PairPos` 形式 2 のヘッダ読取（[`lookups.rs#L247-L253`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L247-L253)）も `data.first_chunk::<16>()` へ統合する。
[`lookup_bytes`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L655-L757) の拡張サブテーブル検査（[`lookups.rs#L703-L715`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L703-L715)）は `d.first_chunk::<8>()` で形式、内部型、および 32 ビットオフセットを一括読み出しし、`8` バイト未満については従来どおり形式 `!= 1` を `(0, None)` として受理しつつ形式 `1` だけを拒否し、[ADR 0464](0464-cold-gdef-deferral-single-pass-font-tables-and-extension-sanitize.md) の `Option<u16>` センチネルと型不一致時 `*budget = saved` 復元を保つ。
[`marks`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L851-L892) は `!wide` 経路を [`marks_fmt1`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L789-L849) へ分離してアンカー形式 `1` と `2` をインライン比較し、形式 `3` のみを `#[cold] #[inline(never)]` の [`anchor_fmt3`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L896-L910) へ委譲する。

[`covers`](../../crates/sofel-read/src/layout/sanitize/children.rs#L63-L77) の `width == 2` 経路はローカル変数 `rem` で残予算を保持する `#[inline(always)]` 関数 [`covers_u16_rem`](../../crates/sofel-read/src/layout/sanitize/children.rs#L22-L61) へまとめ、終了時に `budget.0 = rem` を 1 回だけ書き戻す。
[`chain_body`](../../crates/sofel-read/src/layout/sanitize/children.rs#L305-L379) の形式 `3`（[`children.rs#L334-L376`](../../crates/sofel-read/src/layout/sanitize/children.rs#L334-L376)）は `split_first_chunk` と `split_at_checked` で後退文脈、入力、後続文脈、および検索レコード長を切り出した後、空の `backtrack` と `lookahead` を飛ばして単一の `rem` で全 `covers_u16_rem` と `rec_len` の課金を完了し、`rem == 0` を含む予算枯渇条件と最終 `budget.0` 値を従来の `Budget::take` 連続呼び出しと一致させる。

### 3. `features_map` 単調判定と `MapBuilder::compile` 二方向カーソル合流（B5c）

[`Table::features_map`](../../crates/sofel-shape/src/layout/mod.rs#L1258-L1310) は `l.data()` から `raw_indices` スライスと `self.features` の 6 バイト特徴レコード列を直接参照してタグを取得し、単一ループ内で隣接タグ比較により `strictly_sorted` と `weakly_sorted` を判定して、厳密昇順時は事後検査、`sort_by_key`、および `dedup_by_key` をすべて省略する（重複のみ時は `dedup_by_key` のみ実行、逆順あり時のみ安定整列 `sort_by_key` と `dedup_by_key` を実行し先勝ち規約と範囲外添字 `Tag([0; 4])` を維持する）。
[`MapBuilder::compile`](../../crates/sofel-shape/src/layout/map.rs#L391-L645)（[`map.rs#L451-L503`](../../crates/sofel-shape/src/layout/map.rs#L451-L503)）では、既に `tag` 昇順へ整列済みの `!self.is_simple` 経路に限り `cursors = [0usize; 2]` の単調前進二方向走査で `feature_indices` を引き当て、`self.is_simple` の場合は従来の `binary_search_by_key` と `m.features` 整列をそのまま保つ。

## 実装しないこと

- 未温状態の `apply_lazy_subtables_with_win` における `candidates` 迂回（B1ab）は、`NotoSansDuployan-Regular` の初回整形を大きく後退させるため実装しない。
- `covers_u16_rem` の非インライン化（B2b）および `MapBuilder::compile` の `is_simple` 側への `sort_by_key` 追加や 8 段線形探索追加（B5a、B5b）は、`COLD` 命令数増加を招くため実装しない。
- `LazyLayoutCache` のさらなる生成遅延（[ADR 0466](0466-cold-lazy-cache-deferral-and-cold-apply-dedup.md) と同系）、`Font` や `ShapePlan` への内部可変性導入（[ADR 0003](0003-crate-layers.md) 違反）、`sofel-read` と `sofel-shape` の公開 API 追加、ならびに温状態再利用バッファでのヒープ確保追加は行わない。

## 不変条件

- I1: `COLD_SUBTABLE_LIMIT` を超える多サブテーブル（72 サブテーブルなど）を持つ冷状態 `GSUB` ルックアップ（タイプ 1）と `GPOS` ルックアップ（タイプ 1）の適用、ならびに `apply_forward_cold_gsub` での `skipped_any && has_context` 下の `ChainContext` 発火（インプレース変異、`MultipleSubst` 分離出力展開で `can_prefilter == false` となる場合、および `len > N` へ伸長して `raw_fallback` へ移る場合のすべて）は、常に `ShapePlan::with_eager_lookups()` と同一のグリフ、クラスタ、フラグ、および位置を出力する。
- I2: `sofel-read` の `Extension` 先頭 `8` バイト一括読取（`8` バイト未満かつ形式 `!= 1` 許容と形式 `1` 拒否、`inner == 0` と `inner == extension` 拒否、ならびに OpenType レイアウト表 v1.2 での不一致時 `*budget = saved` 復元）、`marks_fmt1` と `anchor_fmt3` の形式 `1..=4` 判定、`covers_u16_rem` の零オフセット、重複オフセット、範囲外オフセット、未知形式、および予算枯渇処理、ならびに `chain_body` 形式 `3` の空隣接列と `inputCount == 0` 境界は、既存の `Admission` 判定と残 `Budget` 値を 1 ビットも変えない。
- I3: `Table::features_map` の単一走査化は厳密昇順、重複タグ先勝ち、逆順混在、範囲外特徴添字（`Tag([0; 4])`）、および空 `LangSys` のすべてで同一の `(Tag, u16)` 列を返し、`MapBuilder::compile` の `!self.is_simple` 二方向カーソル走査は先頭、中間、末尾、空白区間、および `is_simple` のすべてで `binary_search_by_key` および `ShapePlan::with_eager_lookups()` と一致する。
- I4: `sofel-read` の `#![no_std]` 性と `sofel-shape` の `#![no_std]`（`extern crate alloc`）、両クレートの `#![forbid(unsafe_code)]`、公開 API 数維持、温状態再利用バッファでのゼロ割り当て契約、ならびに `sofel-bench --once --filter "shaping"` 全 43 項目の HB 出力完全一致を維持する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 72 サブテーブル冷 `GSUB` と `GPOS`、ならびに `skipped_any && has_context` 下の `ChainContext` 変異と伸長 | `ShapePlan::with_eager_lookups()` と全出力一致 | I1 |
| 短縮 `Extension`、`v1.2` 不一致予算復元、形式 `1..=4` アンカー、`covers_u16_rem`、および `chain_body` 形式 3 境界 | 既存 `Admission` 判定と残 `Budget` 値に完全一致 | I2 |
| 厳密昇順、重複先勝ち、逆順、範囲外添字の `features_map`、ならびに `Arab` と `Latn` 多特徴計画 | 全特徴索引とシェーピング出力が完全一致 | I3 |
| 72 サブテーブル冷状態実行に続く温状態再利用整形、依存と CAPI の検査、および `sofel-bench --once` 全 43 項目 | 温確保ゼロ回、依存と CAPI 異常ゼロ、HB 100% 一致 | I4 |

## トレードオフ

- `apply_map_fallback_cold` で `COLD_SUBTABLE_LIMIT` を外したことにより、非常に大きいサブテーブル数（数百から数千件）のルックアップを初回整形する際には `ColdScratch` の収集ループが全サブテーブルの主カバレッジを走査し、`ColdScratch::overflow` は上限なく `raw.num_subtables()`（最大 `65535`）までヒープ伸長し得るほか、`skipped_any && has_context` 下の文脈適用成立ごとに `refresh_cold_gsub_scratch` が全サブテーブルを再走査するため最悪 `O(buf_len * num_subtables)` となる。実フォントでは `LazyParsedCache` の `16` スロットスラッシングを回避できるため、`Gulzar-Regular` 初回で命令数が `-5.23%` 純減している。
- `covers_u16_rem` へ `#[inline(always)]` を付与したことで `sofel-read` の展開サイズはわずかに増えるものの、`chain_body` 形式 `3` と `covers` で毎呼び出しの `Budget::take` 境界検査とレジスタ退避を省けるため、`COLD` 全体の命令数とサイクル数の双方で純益となった。

## 結果

`impl/adr0472`（`7950a54f`）を基準とした `fat` LTO 対計測（`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`、`shaping` 43 項目、最終試行計測時ロードアベレージ `9.89 12.07 15.66` → `13.09 12.35 15.54`）で次の結果を得た。

- 全 43 項目幾何平均: `cyc_delta=0.9918`（`-0.82%`）、`ins_delta=0.9916`（`-0.84%`）、対 HB 比 `cyc/HB = 0.3927 -> 0.3878`、`ins/HB = 0.3991 -> 0.3956`。
- 温状態 22 項目幾何平均: `cyc_delta=1.0039`（`+0.39%`）、`ins_delta=1.0000`（`0.00%`）、対 HB 比 `cyc/HB = 0.5062 -> 0.5078`、`ins/HB = 0.5270 -> 0.5270`。
- 初回（冷状態）21 項目幾何平均: `cyc_delta=0.9793`（`-2.07%`）、`ins_delta=0.9829`（`-1.71%`）、対 HB 比 `cyc/HB = 0.3009 -> 0.2924`、`ins/HB = 0.2982 -> 0.2930`。
- `cyc/HB > 0.50` の件数は全 43 項目中 `19` 件（冷 `9` 件、温 `10` 件）から `19` 件（冷 `9` 件、温 `10` 件）であり、`0.50` 以下の跨ぎは発生しなかった（`extra/source-serif` 初回は `cyc/HB=0.5335`、`ins/HB=0.4794`）。

| 対象 | 入力 | 基準命令数 → 試行命令数 | `cyc_delta` | `ins_delta` | 試行 `cyc/HB` | 試行 `ins/HB` |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `Roboto-Regular` | `shaping en-thelittleprince.txt` | `24,367,733 -> 24,364,690` | `0.9926` | `0.9999` | `0.4013` | `0.3693` |
| `Roboto-Regular` | `first shaping en-thelittleprince.txt` | `337,283 -> 333,613` | `0.9925` | `0.9891` | `0.3891` | `0.3544` |
| `Roboto-Regular` | `shaping en-words.txt` | `48,742,930 -> 48,742,905` | `1.0049` | `1.0000` | `0.4666` | `0.4827` |
| `Roboto-Regular` | `first shaping en-words.txt` | `120,022 -> 116,217` | `0.9630` | `0.9683` | `0.1501` | `0.1332` |
| `SourceSerifVariable-Roman` | `shaping react-dom.txt` | `347,953,709 -> 348,030,268` | `1.0000` | `1.0002` | `0.4377` | `0.3697` |
| `SourceSerifVariable-Roman` | `first shaping react-dom.txt` | `74,883 -> 75,661` | `1.0057` | `1.0104` | `0.3415` | `0.3107` |
| `NotoSansDevanagari-Regular` | `shaping hi-words.txt` | `162,005,089 -> 161,905,509` | `1.0153` | `0.9994` | `0.6995` | `0.7951` |
| `NotoSansDevanagari-Regular` | `first shaping hi-words.txt` | `211,235 -> 203,365` | `0.9523` | `0.9627` | `0.2793` | `0.3274` |
| `Amiri-Regular` | `shaping fa-thelittleprince.txt` | `211,196,183 -> 210,773,941` | `1.0125` | `0.9980` | `0.4087` | `0.5432` |
| `Amiri-Regular` | `first shaping fa-thelittleprince.txt` | `493,065 -> 466,398` | `0.9538` | `0.9459` | `0.7539` | `0.7099` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-thelittleprince.txt` | `493,382,748 -> 493,597,231` | `1.0271` | `1.0004` | `0.6634` | `0.8195` |
| `NotoNastaliqUrdu-Regular` | `first shaping fa-thelittleprince.txt` | `1,111,355 -> 1,104,388` | `0.9982` | `0.9937` | `0.0387` | `0.0548` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-words.txt` | `517,086,130 -> 517,165,432` | `1.0037` | `1.0002` | `0.7212` | `0.7728` |
| `NotoNastaliqUrdu-Regular` | `first shaping fa-words.txt` | `558,134 -> 552,203` | `0.9840` | `0.9894` | `0.0183` | `0.0275` |
| `Gulzar-Regular` | `shaping fa-thelittleprince.txt` | `3,853,866,243 -> 3,855,214,105` | `0.9313` | `1.0003` | `0.3485` | `0.2936` |
| `Gulzar-Regular` | `first shaping fa-thelittleprince.txt` | `12,212,252 -> 11,557,828` | `0.9207` | `0.9464` | `0.5786` | `0.4604` |
| `Gulzar-Regular` | `shaping fa-words.txt` | `2,412,593,885 -> 2,412,152,743` | `0.8782` | `0.9998` | `0.3272` | `0.2664` |
| `Gulzar-Regular` | `first shaping fa-words.txt` | `4,832,565 -> 4,799,738` | `0.9864` | `0.9932` | `0.2135` | `0.2180` |
| `NotoSansDuployan-Regular` | `shaping duployan.txt` | `6,582,759,727 -> 6,588,499,921` | `1.0288` | `1.0009` | `0.2236` | `0.2507` |
| `NotoSansDuployan-Regular` | `first shaping duployan.txt` | `70,350,861 -> 70,053,297` | `1.0231` | `0.9958` | `0.7482` | `0.7329` |
| `Mplus1p-Regular` | `shaping ja-runs.txt` | `107,173,861 -> 107,173,887` | `1.0133` | `1.0000` | `0.4840` | `0.5959` |
| `Mplus1p-Regular` | `first shaping ja-runs.txt` | `66,426 -> 66,078` | `1.0095` | `0.9948` | `0.2930` | `0.2524` |
| `Mplus1p-Regular` | `shaping ja-runs.txt TTB` | `123,504,387 -> 123,504,387` | `1.0437` | `1.0000` | `0.4368` | `0.5359` |
| `Mplus1p-Regular` | `first shaping ja-runs.txt TTB` | `62,713 -> 62,282` | `1.0162` | `0.9931` | `0.4897` | `0.4516` |
| `extra/arabic` | `shaping role-default-und` | `15,761 -> 15,761` | `1.0249` | `1.0000` | `0.8694` | `0.9417` |
| `extra/arabic` | `first shaping role-default-und` | `189,161 -> 192,850` | `0.9566` | `1.0195` | `0.6349` | `0.6957` |
| `extra/devanagari` | `shaping role-default-und` | `16,770 -> 16,770` | `1.0059` | `1.0000` | `0.9020` | `0.8661` |
| `extra/devanagari` | `first shaping role-default-und` | `500,326 -> 486,524` | `0.9412` | `0.9724` | `0.0333` | `0.0331` |
| `extra/khmer` | `shaping role-default-und` | `8,446 -> 8,447` | `1.0446` | `1.0001` | `0.8254` | `0.7858` |
| `extra/khmer` | `first shaping role-default-und` | `207,155 -> 197,320` | `0.9262` | `0.9525` | `0.5521` | `0.5899` |
| `extra/myanmar` | `shaping role-default-und` | `14,485 -> 14,485` | `1.0045` | `1.0000` | `0.7478` | `0.8000` |
| `extra/myanmar` | `first shaping role-default-und` | `353,675 -> 354,376` | `0.9789` | `1.0020` | `0.4461` | `0.4409` |
| `extra/balinese` | `shaping role-default-und` | `12,827 -> 12,827` | `1.0275` | `1.0000` | `0.1606` | `0.1641` |
| `extra/balinese` | `first shaping role-default-und` | `467,016 -> 438,958` | `0.9673` | `0.9399` | `0.6800` | `0.6595` |
| `extra/hebrew` | `shaping role-default-und` | `11,947 -> 11,947` | `1.0090` | `1.0000` | `0.7860` | `0.8221` |
| `extra/hebrew` | `first shaping role-default-und` | `84,277 -> 86,731` | `1.0296` | `1.0291` | `0.5969` | `0.5964` |
| `extra/source-serif` | `shaping role-default-und` | `5,475 -> 5,475` | `1.0044` | `1.0000` | `0.6512` | `0.6889` |
| `extra/source-serif` | `first shaping role-default-und` | `161,869 -> 163,017` | `1.0058` | `1.0071` | `0.5335` | `0.4794` |
| `extra/source-han` | `shaping role-default-und TTB` | `2,306 -> 2,306` | `1.0000` | `1.0000` | `0.4506` | `0.5349` |
| `extra/source-han` | `first shaping role-default-und TTB` | `299,947 -> 281,648` | `0.9608` | `0.9390` | `0.7005` | `0.6425` |
| `extra/amstelvar` | `shaping role-default-und` | `4,106 -> 4,106` | `1.0089` | `1.0000` | `0.7048` | `0.7528` |
| `extra/amstelvar` | `first shaping role-default-und` | `31,518 -> 31,652` | `1.0037` | `1.0043` | `0.1962` | `0.2038` |
| `SourceSerifVariable-Roman` | `shaping react-dom.txt wght=500` | `379,175,933 -> 379,440,373` | `1.0188` | `1.0007` | `0.4387` | `0.3503` |

## テスト設計

1. 統合テスト [`adr0473_i1_cold_multi_subtable_over_64_gsub_and_gpos_match_eager`](../../crates/sofel-shape/tests/adr0473_fast_paths.rs#L103-L132) と [`adr0473_i1_cold_gsub_chain_mutation_refresh_and_growth_fallback`](../../crates/sofel-shape/tests/adr0473_fast_paths.rs#L135-L185) で、`72` サブテーブル冷状態 `GSUB` と `GPOS` の適用、インプレース変異と分離出力展開に対する `refresh_cold_gsub_scratch` 再構築、ならびに `MultipleSubst` 伸長時の出力が `with_eager_lookups()` と一致することを検証する（I1）。Case C は初期長 `30` の `MultipleSubst` が `out_len` のみを増やすため、ループ内の `c.buffer.len > N` による `raw_fallback` 分岐自体は同テストで到達しない。
2. 単体テスト [`adr0473_i2_covers_u16_rem_budget_dedup_null_and_exhaustion`](../../crates/sofel-read/src/layout/sanitize/children.rs#L390-L416) と [`adr0473_i2_chain_body_fmt3_slices_and_budget`](../../crates/sofel-read/src/layout/sanitize/children.rs#L419-L445)、ならびに統合テスト [`adr0473_i2_extension_first_chunk_and_v12_budget_restore`](../../crates/sofel-read/tests/adr0473_sanitizer.rs#L92-L163) と [`adr0473_i2_marks_fmt1_anchors_and_chain_body_fmt3`](../../crates/sofel-read/tests/adr0473_sanitizer.rs#L166-L231) で、短縮拡張表、v1.2 不一致予算復元、形式 `1..=4` アンカー（`Device` 形式 `1` 受理と 9 バイト短縮拒否のみを含み、非 `1..=3` の `Device` 形式と `anchor_fmt3` の予算枯渇は未検証）、`covers_u16_rem` 重複課金、および `chain_body` 形式 `3` 境界を検証する（I2）。
3. 単体テスト [`adr0473_i3_features_map_single_pass_sort_dedup_and_oob`](../../crates/sofel-shape/src/layout/map.rs#L794-L851) と [`adr0473_i3_compile_two_pointer_merge_matches_binary_search`](../../crates/sofel-shape/src/layout/map.rs#L854-L882)、ならびに統合テスト [`adr0473_i3_map_builder_two_pointer_merge_complex_and_simple_match_eager`](../../crates/sofel-shape/tests/adr0473_fast_paths.rs#L188-L226) で、`features_map` 1 パス判定と `Arab` ならびに `Latn` 多特徴計画の一致を検証する（I3）。
4. 統合テスト [`adr0473_i4_warm_reused_buffer_zero_alloc`](../../crates/sofel-shape/tests/adr0473_zero_alloc.rs#L65-L118) と `sofel-bench --once --filter "shaping" --testdata target/testdata` で、温状態再利用バッファでのゼロ割り当てと実フォント全 43 項目の HB 100% 一致を検証する（I4）。

## 受けいれ条件

- A1: テスト設計の単体テストおよび統合テストを含む `cargo +1.99 test -p sofel-read -p sofel-shape` と `cargo +1.99 clippy -p sofel-read -p sofel-shape --all-targets -- -D warnings` が失敗および警告ゼロで通過すること。
- A2: `sofel-bench --once --filter "shaping" --testdata target/testdata` が終了コード 0（HB 100% 一致）で通過すること。
- A3: `fat` LTO 対計測（`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`）で `ALL` と `COLD` の幾何平均が `cyc_delta < 1.0000` かつ `ins_delta < 1.0000` であり、`WARM` の命令数比が `ins_delta <= 1.0000` であること。
- A4: `cargo +1.99 fmt --check`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`（`2428`）、および `adr-guard`（`check-status`、`check-numbers`、`links`）がすべて通過すること。

## 参考文献

- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0059: シェーピングで破損したレイアウト表を扱う規則を HarfBuzz に合わせ、検証時に結果を報告する](0059-layout-sanitizer-diagnostics.md)
- [ADR 0464: 冷経路 `LazyLayoutCache` 確保と GDEF 展開の遅延、単一走査 `FontTables`、および単一走査 `EXTENSION` 検証](0464-cold-gdef-deferral-single-pass-font-tables-and-extension-sanitize.md)
- [ADR 0466: 冷経路 `LazyLayoutCache` 遅延閾値引き上げと冷適用重複探索の削減](0466-cold-lazy-cache-deferral-and-cold-apply-dedup.md)
- [ADR 0472: 温状態短文字列、`GPOS` 長さ 1 判定、および文脈隣接走査の高速化](0472-warm-short-run-gpos-len1-digest-and-neighbor-fast-paths.md)
