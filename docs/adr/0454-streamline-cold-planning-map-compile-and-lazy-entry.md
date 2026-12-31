# ADR 0454: 初回シェーピングの計画構築、マップ統合、遅延エントリ生成、および短尺冷経路の整理

Status: accepted-pending

## 文脈

[ADR 0453](0453-keep-column-word-on-noop-pause-and-streamline-pair-fallback.md) を取り込んだ `c9daed5f` 基準の `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`）において、初回シェーピング（`first shaping`）の 12 項目が対 HarfBuzz（以下 HB）サイクル比 `0.50` 倍を超えている。
この経路は、`Font::new`、`HbExtents::new`、`UnicodeBuffer::new`、`ShapePlan::new`、および最初の `shape_with_extents` をすべて含む。

| 対象 | 入力 | 対 HB サイクル比（`c9daed5f`） |
| --- | --- | --- |
| `Amiri-Regular` | `fa-thelittleprince.txt` | `1.1892` |
| `NotoSansDuployan-Regular` | `duployan.txt` | `1.1145` |
| `extra/balinese` | `role-default-und` | `0.9699` |
| `extra/arabic` | `role-default-und` | `0.9524` |
| `extra/source-han` 縦書き | `role-default-und` | `0.9384` |
| `extra/khmer` | `role-default-und` | `0.7818` |
| `extra/hebrew` | `role-default-und` | `0.7543` |
| `Mplus1p-Regular` 縦書き | `ja-runs.txt` | `0.7180` |
| `Gulzar-Regular` | `fa-thelittleprince.txt` | `0.6969` |
| `extra/source-serif` | `role-default-und` | `0.6639` |
| `Roboto-Regular` | `en-thelittleprince.txt` | `0.5997` |
| `extra/myanmar` | `role-default-und` | `0.5599` |

本 ADR は、[ADR 0059](0059-layout-sanitizer-diagnostics.md) I1（`GSUB`、`GPOS`、および `GDEF` の採否を HB 15.1.0 と一致させる制約）および再利用バッファの 2 回目以降ゼロ確保契約（[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)、[ADR 0438](0438-deduplicate-cold-shaping-and-sanitize-lookups.md) I4）を維持したまま、初回シェーピングの重複パース、余計な動的確保、および短尺冷経路からの不要な脱落を削減する方針を決める。
`sofel-shape` の `#![no_std]`（`extern crate alloc` 範囲）および `#![forbid(unsafe_code)]` と、HB との完全一致出力を維持する。
また本 ADR は、[ADR 0438](0438-deduplicate-cold-shaping-and-sanitize-lookups.md) I3 が `len = 17..=32` に対して定めていた 1 部分表上限を `COLD_SUBTABLE_LIMIT`（`64`）へ置換する。

## 調査した事項

以下の行番号は `c9daed5f` を指す。
また、本節の `cyc_delta` と `ins_delta` は試行側 ÷ 基準側のサイクル比と命令数比であり、`1.0000` 未満が改善を表す。
初回シェーピングの重複作業を 6 項目調べ、`fat` LTO 対計測（`SOFEL_PAIRED_MS=250`）で採用可否を切り分けた。

1. `ShapePlan` の重複解析（採用、以下 2b と 2c）: [`ShapePlan::variations_index_with_gdef`](../../crates/sofel-shape/src/plan.rs#L781) は、`Layout::for_planning_with_tables` が既に解析済みの `layout.{gsub,gpos}.variations` を使わず、`font.table(tag)` から `LayoutTable::new` と `feature_variations()` を再解析している。
   さらに `lookup_record_count() == 0` でも `collect_lookup_conditions` を呼んでいる（以上 2b）。
   [`plan.rs`](../../crates/sofel-shape/src/plan.rs#L643) では `trak` の有無を調べる前に `Stat::new` を呼んでいる（以上 2c）。
2. `build_lazy_*_entry` と `ensure_lazy_lookup_accel` の重複パース（採用）: `build_lazy_gsub_entry`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L1391)）と `build_lazy_gpos_entry`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L1476)）はダイジェスト `d1` を得るためだけに `gsub_view::parse` と `gpos_view::parse` で部分表全体を読み直している。
   また `ensure_lazy_lookup_accel`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L1545)）は全部分表がキャッシュ済みでも先に `raw_lookup(index)` を取得していた。
3. 短尺冷経路の部分表上限（採用）: `apply_map_fallback`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L8967)、[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L9109)）は `len = 17..=32` で `max_subs = 1` に絞るため、2 部分表以上のルックアップが `ensure_lazy_*_entry` へ落ちる。
   一方で `ColdBufferUnique` のビット集合は `32` グリフまで対応しており、`len = 1..=32` 全体で `COLD_SUBTABLE_LIMIT`（`64`）を使える。
4. `MapBuilder::compile` と `features_map` の確保（採用）: `MapBuilder::feature_lookups`（[`map.rs`](../../crates/sofel-shape/src/layout/map.rs#L282)）が機能ごとに一時 `Vec<u16>` を確保しており、`features_map`（[`mod.rs`](../../crates/sofel-shape/src/layout/mod.rs#L1235)）も再確保と整列を伴っていた。
   また `compile` が `feature_infos` を別 `Vec` へ統合していた。
5. `TableMemo` の非文脈ルックアップ拡張（不採用）: `crates/sofel-read/src/layout/sanitize/lookups.rs` で `PairPos` および `Mark*` の検査にも `TableMemo` を広げる試行は、`ALL` で `ins_delta` `1.0040`（`cyc_delta` `0.9762`）、`COLD` で `ins_delta` `1.0091`（`cyc_delta` `0.9911`）、`WARM` で `ins_delta` `0.9991`（`cyc_delta` `0.9623`）だった。
   共有の少ないフォントで 4 KiB の `slots` 初期化が命令数の純増になったため取りやめた。
6. `ShapePlan::new` の `gdef::is_blocklisted` 先行判定（不採用、以下 2a）: 2a を含めた 2a+2b+2c は `ALL` `ins_delta` `0.9992`、`COLD` `0.9992` だったのに対し、2a を外した 2b+2c は `ALL` `ins_delta` `0.9990`、`COLD` `0.9988` と優位だった。
   対象フォントにブロックリスト該当の `GDEF` が無く余分なテーブル検索となったため取りやめた。

## 実装すること

### 1. `ShapePlan` の `variations` 再利用

[`ShapePlan::new_from_layout`](../../crates/sofel-shape/src/plan.rs#L555) で `variations_index_with_gdef` を `variations_index_with_tables` へ改め、`[layout.gsub.variations, layout.gpos.variations]` を直接渡す。
`variations_index_for` は従来どおり生の `font.table(tag)` から `feature_variations()` を取得して同じ補助関数を呼ぶ。
そのため、`GSUB` または `GPOS` がサニタイズで棄却されたフォントでは、`new_from_layout` は棄却後の空テーブルを使うのに対し、`variations_index_for` は生の `font.table(tag)` を参照する点が従来どおり残る。
`variations` が `None` なら `VariationSelection::default()` を即座に返し、`variations.lookup_record_count() == 0` なら `collect_lookup_conditions` を呼ばずに空 `Vec` を返す。

### 2. `trak` の先行判定

`tracking` 算出（[`plan.rs`](../../crates/sofel-shape/src/plan.rs#L648)）では先に `font.table(Tag(*b"trak"))` を引き、`trak` があるときだけ `STAT` を `Stat::new` で解析する。

### 3. 遅延エントリの軽量ダイジェスト化、`ensure_lazy_lookup_accel` 整理、および冷経路部分表上限の統一

`build_lazy_gsub_entry` と `build_lazy_gpos_entry` では `gsub_view::parse` と `gpos_view::parse` の代わりに `primary_coverage` だけを呼び、先頭カバレッジから `d1` を求める。
`ensure_lazy_lookup_accel` では `lookup` を `None` から `get_or_insert_with` で遅延取得し、解析済み部分表の `match &table` において `context_id`、`recs`、`rule_meta`、`is_fmt2`、`pair_index`、および `pair_cov_map` の算出を単一のタプル束ねにまとめる。
`apply_map_fallback` では `COLD_MULTI_LEN_LIMIT` を削除し、GSUB と GPOS の双方で `len = 1..=COLD_LEN_LIMIT`（`32`）の全体に対して `COLD_SUBTABLE_LIMIT`（`64`）を使う。

### 4. `push_feature_lookups` の導入

[`mod.rs`](../../crates/sofel-shape/src/layout/mod.rs#L1287) の `feature_lookups` を呼び出し側のバッファへ追記する `push_feature_lookups` へ改め、機能ごとの一時 `Vec<u16>` 確保を省く。
これに伴い、`MapBuilder::feature_lookups` 内の機能単位の `sort_unstable` と `dedup` を廃止してステージ末尾の整列と重複統合へ遅延し、`fv.lookup_record_count() > 0` の確認も加える（[`map.rs`](../../crates/sofel-shape/src/layout/map.rs#L332)）。

### 5. `features_map` と `MapBuilder::compile` の確保および整列省略

`features_map` では出力 `Vec` に `with_capacity` を与え、狭義整列済み（`a.0 < b.0`）のときはソートと `dedup_by_key` の双方を省略する（[`mod.rs`](../../crates/sofel-shape/src/layout/mod.rs#L1255)）。
[`MapBuilder::compile`](../../crates/sofel-shape/src/layout/map.rs#L362) では `feature_infos` を `375` 行目でインプレース統合する。
`m.features` は `!is_sorted_by_key` のときに `sort_unstable_by_key` を呼び（[`map.rs`](../../crates/sofel-shape/src/layout/map.rs#L483)）、ステージ末尾のルックアップ列は `!tail.is_sorted_by(|a, b| a.index < b.index)` のときだけ `!tail.is_sorted_by_key(|l| l.index)` を確かめて安定ソート `tail.sort_by_key(|l| l.index)` を呼ぶ（[`map.rs`](../../crates/sofel-shape/src/layout/map.rs#L533)）。

## 実装しないこと

不採用とした `TableMemo` の非文脈ルックアップ拡張および `gdef::is_blocklisted` 先行判定は実装しない。
`sanitize::assess` の遅延化、および `!lc.warm` 時の先行 `.reserve()` の撤去（[ADR 0438](0438-deduplicate-cold-shaping-and-sanitize-lookups.md) I4 の変更を伴うもの）は本 ADR の対象外とする。

## 不変条件

- I1: `ShapePlan::new_from_layout` は `layout.{gsub,gpos}.variations` をそのまま用い、`Font::shaping_tables()` が返す `GSUB`、`GPOS`、および `GDEF` の採否（[ADR 0059](0059-layout-sanitizer-diagnostics.md) I1）を変えない。
- I2: `variations.lookup_record_count() == 0` のとき、`collect_lookup_conditions` の結果が空 `Vec` になることと一致する。
- I3: `primary_coverage` による `d1` は、`parse` が成功する各部分表について `parse` 後に `subst_coverage` または `pos_coverage` から得るダイジェストと一致する。
- I4: `apply_map_fallback` で `len = 17..=32` に `COLD_SUBTABLE_LIMIT` を適用しても、`ColdBufferUnique` の 32 ビット集合と互換であり、出力結果は変わらない（[ADR 0438](0438-deduplicate-cold-shaping-and-sanitize-lookups.md) I3 の `len = 17..=32` 上限を置換する）。
- I5: `MapBuilder::compile`、`features_map`、および `push_feature_lookups` の変更は、機能フラグ、ステージ順序、およびルックアップビット集合を変えない。
- I6: すべての変更は `sofel-shape` の `#![no_std]`（`extern crate alloc` 範囲）および `#![forbid(unsafe_code)]`、ならびに再利用バッファの 2 回目以降ゼロ確保契約（[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)、[ADR 0438](0438-deduplicate-cold-shaping-and-sanitize-lookups.md) I4）を維持する。

## トレードオフ

- `build_lazy_*_entry` が `parse` を省いて `primary_coverage` だけを見るため、先頭カバレッジ以外が壊れた部分表は実際にその部分表へ到達した時点まで検出がずれる。
  ただし、`sanitize::assess` が計画時に全ルックアップを検証済み（[ADR 0059](0059-layout-sanitizer-diagnostics.md) I1）であるため、受理済みテーブルの安全性は保たれる。
- `COLD_SUBTABLE_LIMIT` を `len = 17..=32` まで広げるため、2〜64 個の部分表を持つルックアップが初回冷実行で都度走る場合がある。
  一方で `ensure_lazy_*_entry` と候補表確保の固定費を避けられる。

## 結果

`c9daed5f` を基準とした `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`、43 項目）では、計測前後のロードアベレージが `86.26 128.54 145.37` から `55.34 103.85 133.51` だった。
サイクル比とあわせて決定論的な命令数比（`ins_delta`）で評価し、次の結果を得た。

- 全 43 項目幾何平均: 対 HB サイクル比 `0.4950` から `0.4830`（`cyc_delta` `0.9627`、`ins_delta` `0.9868`）。
- 初回（冷状態）21 項目幾何平均: `0.3934` から `0.3782`（`cyc_delta` `0.9523`、`ins_delta` `0.9735`）。
  冷状態 21 項目のすべてで命令数が減少した。
- 温状態 22 項目幾何平均: `0.6164` から `0.6098`（`cyc_delta` `0.9728`、`ins_delta` `0.9997`）。
- 全 43 項目で最大の命令数増加は `NotoNastaliqUrdu-Regular` の `fa-thelittleprince.txt`（温状態）の `ins_delta` `1.0011` だった。

対象とした初回シェーピング 12 項目の結果を下に示す。

| 対象 | 入力 | 基準 → 試行（対 HB 比） | `cyc_delta` | `ins_delta` |
| --- | --- | --- | --- | --- |
| `Amiri-Regular` | `fa-thelittleprince.txt` | `1.1892` → `1.0810` | `0.8788` | `0.9717` |
| `NotoSansDuployan-Regular` | `duployan.txt` | `1.1145` → `1.0521` | `0.9412` | `0.9952` |
| `extra/balinese` | `role-default-und` | `0.9699` → `0.9595` | `0.9868` | `0.9895` |
| `extra/arabic` | `role-default-und` | `0.9524` → `0.9246` | `0.9637` | `0.9711` |
| `extra/source-han` 縦書き | `role-default-und` | `0.9384` → `0.8943` | `0.9735` | `0.9863` |
| `extra/khmer` | `role-default-und` | `0.7818` → `0.7420` | `0.9438` | `0.9638` |
| `extra/hebrew` | `role-default-und` | `0.7543` → `0.7197` | `0.9578` | `0.9730` |
| `Mplus1p-Regular` 縦書き | `ja-runs.txt` | `0.7180` → `0.6986` | `0.9494` | `0.9781` |
| `Gulzar-Regular` | `fa-thelittleprince.txt` | `0.6969` → `0.6694` | `0.9662` | `0.9646` |
| `extra/source-serif` | `role-default-und` | `0.6639` → `0.6222` | `0.9315` | `0.9651` |
| `Roboto-Regular` | `en-thelittleprince.txt` | `0.5997` → `0.5858` | `0.9624` | `0.9673` |
| `extra/myanmar` | `role-default-und` | `0.5599` → `0.5324` | `0.9682` | `0.9816` |

さらに `SourceSerifVariable-Roman` 初回（`ins_delta` `0.9389`）、`Roboto-Regular` 初回 `en-words.txt`（`0.9497`）、および `extra/amstelvar` 初回（`0.9559`）でも大きな命令数削減を得た。

検証コマンドでは、`cargo +1.99 fmt --check` が終了コード 0、`cargo +1.99 clippy -p sofel-read -p sofel-shape --all-targets -- -D warnings` が終了コード 0、`cargo +1.99 test -p sofel-read -p sofel-shape` が 91 ターゲット計 801 件通過（失敗 0、無視 0）、`sofel-bench --testdata target/testdata --once --filter "shaping"` が全件 HB 一致（終了コード 0）だった。

## テスト設計

- `crates/sofel-shape/tests/adr0438_cold_dedup.rs` の冒頭コメントを更新し、I3 および I4（`len = 17..=32` での複数部分表適用と冷経路から温経路への再利用一致）を検証対象として維持する。
- `sofel-read` および `sofel-shape` の既存テスト 801 件（ゼロ確保テストと `sanitize` テストを含む）および `sofel-bench --once --filter "shaping"` の全 43 項目一致で、I1 から I6（特に `primary_coverage` 経由の `d1` 一致を含む）の退行が無いことを確かめる。
- `sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`、および `RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` で依存、テスト名、skip 0 件、および C API 整合を確かめる。

## 受けいれ条件

- I1 から I6 を満たし、`sofel-read` と `sofel-shape` の全テストが通過する。
- `sofel-bench --once --filter "shaping"` で全 43 項目が HB と一致する。
- `fat` LTO 対計測の命令数幾何平均（`ins_delta`）が全 43 項目と冷状態 21 項目の双方で `1.0000` 未満であり、冷状態 21 項目で悪化が無い。
- `cargo +1.99 fmt --check`、`clippy -- -D warnings`、`check-deps.sh`、`check-test-names.sh`、`count-test-skips.sh`（`0`）、`check-capi.sh`、および `adr-guard`（`check-status`、`check-numbers`、`links`、`check-range`）がすべて通過する。

## 参考文献

- [ADR 0059](0059-layout-sanitizer-diagnostics.md)
- [ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)
- [ADR 0438](0438-deduplicate-cold-shaping-and-sanitize-lookups.md)
- [ADR 0453](0453-keep-column-word-on-noop-pause-and-streamline-pair-fallback.md)
