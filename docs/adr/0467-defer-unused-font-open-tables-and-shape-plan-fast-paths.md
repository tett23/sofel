# ADR 0467: Font::open 未使用テーブルの遅延構築および ShapePlan::new 速径路の統合

Status: accepted-pending

## 文脈

`origin/main`（`8ed5b4ee`）時点の計測対象 19 フォントでは、`BASE` が `SourceSerifVariable-Roman` など 5 フォント、`post` が全フォントに含まれる一方、`MATH` は `extra/stix-math` のみ、`VORG` は `extra/source-han` のみに限られ、AAT 系テーブル（`morx`、`mort`、`kerx`、`kern`、`trak`）は主要フォントには含まれない。さらに `FeatureVariations` v1.0 は `extra/amstelvar` と `AdobeVFPrototype` のみに存在する。

それにもかかわらず、[`Font::open`](../../crates/sofel-font/src/lib.rs#L814) は `open` 時および単発の `first shaping` 時に、シェーピング経路が参照しない `BASE` テーブル全体のサニタイズ（`base_sanitize::sane` と `Base::new`）および `post` テーブルの解析（`Post::new`）を無条件に先行実行していた。また [`Metrics::dual_parsed`](../../crates/sofel-font/src/lib.rs#L181) も `wide.1` が `None` のときに `Metrics::new` を呼び出していた。

一方、[`ShapePlan::new_from_layout`](../../crates/sofel-shape/src/plan.rs#L588) は、`GSUB` と `GPOS` の双方で `variations` が不在でも [`ShapePlan::variations_index_with_tables`](../../crates/sofel-shape/src/plan.rs#L844) へ進み、[`Gdef::from_table`](../../crates/sofel-shape/src/layout/mod.rs#L427) は既に手元にある `GSUB` と `GPOS` の長さを捨てて `font.table` でディレクトリを再走査し、AAT 系 9 タグ（`morx`、`mort`、`ltag`、`feat`、`kerx`、`ankr`、`kern`、`trak`、`STAT`）ごとに個別の SFNT 走査を繰り返していた。
さらに [`MapBuilder::compile`](../../crates/sofel-shape/src/layout/map.rs#L372) 後の `ShapePlan::new_from_layout` は `variations_index` を複製し、[`lookup_bits`](../../crates/sofel-shape/src/layout/map.rs#L602) も空の `lookups` に対して割り当て経路へ入っていた。

本 ADR は、`sofel-font` と `sofel-shape` の `#![no_std]`（`extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、`Font<'a>` の `Send + Sync + Copy` と内部可変性禁止（[ADR 0003](0003-crate-layers.md)）、[ADR 0059](0059-layout-sanitizer-diagnostics.md) I1、公開 API の維持、ならびに HarfBuzz（以下 HB）と FreeType（以下 FT）の出力一致を保ったまま、これらの不要な先行解析と重複走査を取り除く方針を定める。

## 調査した事項

以下の `cyc_delta` と `ins_delta` は各試行 ÷ 基準（`8ed5b4ee`）のサイクル比と命令数比であり、`1.0000` 未満が改善を表す。`fat` LTO 対計測（`SOFEL_PAIRED_MS=250`、55 項目）で 3 段階の仮説とサブ仮説を検証し、効果が確認された変更だけを残した。

1. `L1`（採用、`BASE` と `post` のオンデマンド化）: [`FontTables::collect`](../../crates/sofel-font/src/lib.rs#L296) が単一走査で既に取得している生の `tables.base` と `tables.post` を [`Font`](../../crates/sofel-font/src/lib.rs#L406) 上の `base_data: Option<&'a [u8]>` と `post_data: Option<&'a [u8]>` に保持し、[`Font::base`](../../crates/sofel-font/src/lib.rs#L1188) と [`Font::post`](../../crates/sofel-font/src/lib.rs#L1195) へ解析とサニタイズを移した。
   `L1` 試験段階（一時的に `uvs` 遅延を含めた `adr0467-l1.tsv` のため、`BASE` と `post` 単体効果は分離されていない）は `ctrl` 比で `ALL`（55 項目）`cyc_delta=0.9987`、`ins_delta=0.9965`、`OPEN`（8 項目）`cyc_delta=0.9844`、`ins_delta=0.9809` を得た（`SourceSansPro-Regular` `open (HarfBuzz)` で `cyc_delta=0.9150`、`ins_delta=0.9132`）。
2. `L1` サブ仮説の却下（`MATH`、`VORG`、`MVAR`、および `uvs`）: `MATH` の遅延は [ADR 0261](0261-cache-sanitized-math-table-on-font.md) I2（`adr0261_i2_a2_math_sanitize_runs_once_per_open` が `Font::new` で 1 回だけ `math_sanitize::sane` が走り再実行されないことを検証する）に反するため対象外とした。
   `VORG` と `MVAR`（`has_variable_h_extents`）は `v_origin_scaled` などグリフ単位の縦書き処理で毎グリフ参照されるため先行保持を維持した。
   `uvs`（`cmap` `(0, 5)` サブテーブル選択）の遅延は一度実装して試験したところ、`cargo test -p sofel-font --test adr0220 adr0220_i4`（190 フォント × 各約 524 万回呼出）が `72.93s` から `90s` 超へ大幅に遅延したため取り消した。
3. `L2a`（却下、`FontTables` 47 タグ `present_tables` ビットマスク）: `FontTables::collect` を 47 タグへ広げて `Font::table` の不要走査をビットマスクで早期帰還させる案（`adr0467-l2.tsv`）は、`Font::open` だけを行い `ShapePlan::new` を呼ばない `OPEN` 8 項目で `L1` 比 `cyc_delta=1.0106`、`ins_delta=1.0098`（`ctrl` 比では `ALL` `cyc_delta=1.0040`、`ins_delta=0.9978`）へ悪化したため差し戻した。
4. `L2` 最終版（採用、`variations_index` 省略、`Gdef::from_table` 長さ再利用、`MapBuilder` 戻り値変更と空 `lookup_bits` 早期帰還、および [`AatTables::collect`](../../crates/sofel-shape/src/plan.rs#L501)）: `present_tables` を `Font::open` に置かず、[`ShapePlan::new_from_layout`](../../crates/sofel-shape/src/plan.rs#L588) 内に限定して `AatTables::collect(&font.sfnt())` で AAT 9 タグを単一走査で集める構成に切り替えた。
   `variations_index_with_tables` は `GSUB` と `GPOS` 双方の `variations` が `None` のときに省略し、`Gdef::from_table` へ `ShapingTables` のスライスを渡して `font.table` 走査を除き、`MapBuilder::compile` が `variations_index` を `core::mem::take` で返し（`plan.rs:611,644` の複製を除去）、`lookup_bits` は空 `lookups` で即座に空 `Vec` を返す。
   `OPEN` を悪化させず `ALL` `cyc_delta=0.9933`、`ins_delta=0.9964` を達成した。
5. `L3`（不採用、`GPOS` の `sanitize::assess` 遅延）: 固定版 HarfBuzz の `lazy_some_gpos = true`（`target/testdata/harfbuzz/src/hb-ot-layout-gsubgpos.hh:6712`）を確認したところ、HB が遅延するのは `GPOS` テーブル全体の受理判定ではなく `PairSet`、`AnchorMatrix`、および `Device` 等の入れ子サブテーブル検査である。
   一方、[ADR 0059](0059-layout-sanitizer-diagnostics.md) I1 は `Font::shaping_tables` 時点での受理結果と診断の一致を要求し、`ShapePlan::new` 自身が `layout.gpos.has_data`、`has_gpos_kern`、および `fallback_mark_positioning` の分岐で `GPOS` 受理結果を即座に参照する。
   加えて [ADR 0003](0003-crate-layers.md) が `Font` と `ShapePlan` への内部可変性キャッシュを禁じているため、`GPOS` の `sanitize::assess` 遅延は健全ではないと判断して見送った。

## 実装すること

以下の行番号は本 ADR 適用後のソースツリーを指す。

### 1. `Font::open` における `BASE` と `post` の遅延および `Metrics::dual_parsed` ガード（`L1`）

[`Metrics::dual_parsed`](../../crates/sofel-font/src/lib.rs#L181-L199) は `wide.1.is_some()` の場合のみ上部テーブル用の `Metrics::new` を呼び、不在時の空呼び出しを省く。
[`Font`](../../crates/sofel-font/src/lib.rs#L406) は従来の `post: Option<Post<'a>>` と `base: Option<Base<'a>>` をそれぞれ `post_data: Option<&'a [u8]>`（[`lib.rs#L426`](../../crates/sofel-font/src/lib.rs#L426)）と `base_data: Option<&'a [u8]>`（[`lib.rs#L435`](../../crates/sofel-font/src/lib.rs#L435)）へ置き換え、[`Font::open`](../../crates/sofel-font/src/lib.rs#L959-L963) で `tables.post` と `tables.base` をそのまま格納する。

解析とサニタイズは [`Font::base`](../../crates/sofel-font/src/lib.rs#L1188-L1192)（`base_sanitize::sane` と `Base::new`）および [`Font::post`](../../crates/sofel-font/src/lib.rs#L1195-L1202)（`Post::new` とバージョン `1.0`、`2.0`、および `3.0` フィルタ）へ移す。
呼び出し元の [`base_script`](../../crates/sofel-font/src/layout.rs#L115-L121)、[`base_coord`](../../crates/sofel-font/src/layout.rs#L129-L143)、[`layout_font_extents_using`](../../crates/sofel-font/src/layout.rs#L322-L357)、[`metrics_position_with_var`](../../crates/sofel-font/src/metrics.rs#L501)（`538-539` 行目の `UnderlineSize` と `UnderlineOffset` 分岐のみ）、および [`hb_post`](../../crates/sofel-font/src/names.rs#L699-L701) はそれぞれのアクセサを介して参照し、同一関数内で `Font::base()` を二重呼び出ししない。

### 2. `ShapePlan::new` 速径路と `AatTables::collect`（`L2`）

[`AatTables`](../../crates/sofel-shape/src/plan.rs#L486-L525) を導入し、[`AatTables::collect`](../../crates/sofel-shape/src/plan.rs#L501-L524) が `sfnt.records()` の 1 回の走査と `seen: u16` ビットマスクで `morx`、`mort`、`ltag`、`feat`、`kerx`、`ankr`、`kern`、`trak`、および `STAT` の先頭一致スライスを収集する。
[`ShapePlan::new_from_layout`](../../crates/sofel-shape/src/plan.rs#L588-L700) は `layout.gsub.variations.is_none() && layout.gpos.variations.is_none()` の場合に `variations_index_with_tables` を呼ばずに `[VariationSelection::default(); 2]` を返し、後続の AAT と STAT の参照をすべて `aat.*` スライスに置き換える。

[`Gdef::from_table`](../../crates/sofel-shape/src/layout/mod.rs#L427-L443) は `(font, data, gsub, gpos)` を受け取り、[`Layout::from_shaping_tables`](../../crates/sofel-shape/src/layout/mod.rs#L1355-L1377) および [`Layout::for_planning_with_tables`](../../crates/sofel-shape/src/layout/mod.rs#L1382-L1401) から渡された `tables.gsub()` と `tables.gpos()` のスライス長を優先して `gdef::is_blocklisted` を判定する（未提供時のみ `font.table` へフォールバックする）。
また [`MapBuilder::compile`](../../crates/sofel-shape/src/layout/map.rs#L372-L386) は戻り値型 `(Map, [VariationSelection; 2])` と `core::mem::take(&mut self.variations_index)`（`map.rs:597`）で `plan.rs:611,644` の複製を省き、[`lookup_bits`](../../crates/sofel-shape/src/layout/map.rs#L602-L605) は `lookups.is_empty()` で即座に空 `Vec` を返す。

## 実装しないこと

- `MATH` テーブルの遅延解析・遅延サニタイズは、[ADR 0261](0261-cache-sanitized-math-table-on-font.md) I2（`Font::new` で 1 回のみサニタイズ）に反するため実装しない。
- `uvs`（`cmap` `(0, 5)`）と `VORG` / `MVAR` の遅延は、`variation_glyph` や縦書きメトリクスの高頻度呼出経路を大幅に減速させるため実装しない。
- `FontTables::collect` への 47 タグ `present_tables` ビットマスク追加は、`ShapePlan` を作らない `open` 経路を悪化させるため実装しない。
- `GPOS` の `sanitize::assess` 遅延は、[ADR 0059](0059-layout-sanitizer-diagnostics.md) I1 と [ADR 0003](0003-crate-layers.md)（内部可変性禁止）に反するため実装しない。

## 不変条件

- I1: `base_data` / `post_data` による遅延構文解析およびサニタイズは、`Font::new` と `Font::for_shaping`、不正な `BASE`/`post`、および `BASE`/`post` 不在フォントのすべてで従来と同じベースライン、フォント外延、メトリクス位置、グリフ名を返し、`Font<'a>` の `Send + Sync + Copy` と内部可変性禁止（[ADR 0003](0003-crate-layers.md)）を保つ。
- I2: `AatTables::collect`、`variations.is_none()` の短絡、`Gdef::from_table` のスライス長再利用、および `lookup_bits` 空入力の早期返却は、先頭に範囲外の重複 `trak` レコードを含む SFNT、`FeatureVariations` の有無、および `GPOS` 不在の境界条件で `with_eager_lookups()` および従来の個別 `font.table` 走査と同一のシェーピング結果を返す。
- I3: `sofel-font` と `sofel-shape` は `#![no_std]`（`extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、公開 API 一致、および [ADR 0059](0059-layout-sanitizer-diagnostics.md) I1 を維持し、`sofel-bench --once` の全 55 項目で HB と FT に一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 正常 `BASE`/`post`、不正 `BASE`/`post`、`BASE`/`post` 不在（`Font::new` と `Font::for_shaping`） | ベースライン、外延、下線位置・太さ、グリフ名がすべて従来実装（`None` / フォールバック含む）と一致 | I1 |
| `FeatureVariations` あり（既定座標 0 が `[-0.5, 0.5]` 内に一致）と先頭重複かつ範囲外 `trak` レコード、および `FeatureVariations` なし・`GPOS` なし・`GDEF` あり | `ShapePlan::new` と `with_eager_lookups()` の出力が完全一致 | I2 |
| `sofel-bench --once --filter "shaping|open|MATH|glyph names|vertical"` 全 55 項目および `public-api.sh` | 55 項目すべてが HB/FT に一致し公開 API に差分なし | I3 |

## トレードオフ

- `Font::base` と `Font::post` は呼出のたびに構文解析（`BASE` はサニタイズ含む）を実行するため、`baseline` や `glyph_name` を連続呼出する場合は従来の先行解析よりわずかに作業が増える一方（[`glyph_name_with`](../../crates/sofel-font/src/names.rs#L740-L741) ではカスタム名解決 1 回につき `hb_post()` を 2 回呼ぶ）、`Font<'a>` のサイズを増やさず、内部可変性禁止（[ADR 0003](0003-crate-layers.md)）と `Copy` を維持したまま `open` 経路を大きく削減できる。
  本変更の測定範囲では `glyph names` の命令数比は `1.0001` から `1.0002`、`MATH constants` は `cyc_delta=1.0000` かつ `ins_delta=1.0000`、`vertical advance` は `cyc_delta=0.9991` かつ `ins_delta=1.0000` と中立だった。
- `AatTables::collect` を `Font::open` ではなく `ShapePlan::new_from_layout` に置いたことで、`open` 単体には負担をかけず、`ShapePlan` 生成時の AAT/STAT 走査を 9 回から 1 回へまとめている。

## 結果

`8ed5b4ee` を基準とした `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`、55 項目、基準時ロードアベレージ `40.00 70.20 79.39` → `33.72 63.13 76.17`、最終時 `18.60 24.13 38.75` → `18.51 22.95 37.38`）で次の結果を得た。

- 全 55 項目幾何平均: 対参照サイクル比 `0.3484` → `0.3442`（`cyc_delta=0.9933`、`ins_delta=0.9964`）。
- シェーピング 43 項目幾何平均: 対 HB サイクル比 `0.4068` → `0.4016`（`cyc_delta=0.9935`、`ins_delta=0.9989`）。
- 温状態 22 項目幾何平均: `0.5411` → `0.5301`（`cyc_delta=0.9902`、`ins_delta=1.0002`）。
- 初回（冷状態）21 項目幾何平均: `0.3017` → `0.3002`（`cyc_delta=0.9969`、`ins_delta=0.9975`）。
- `open` 8 項目幾何平均: `0.2305` → `0.2270`（`cyc_delta=0.9847`、`ins_delta=0.9813`）。
- その他 4 項目（`MATH`・縦書き・グリフ名）幾何平均: `cyc_delta=1.0083`、`ins_delta=1.0001`。全 55 項目で最大の命令数増加は `NotoSansDevanagari-Regular` `shaping hi-words.txt` の `ins_delta=1.0013`（`cyc_delta=1.0375`）、最大サイクル増加の次点は `NotoSerifMyanmar-Regular` `glyph names` の `cyc_delta=1.0320`（`ins_delta=1.0001`）だった。

| 対象 | 入力 | 基準 → 試行（対参照比） | `cyc_delta` | `ins_delta` |
| --- | --- | --- | ---: | ---: |
| `SourceSansPro-Regular` | `open (HarfBuzz)` | `0.2942` → `0.2699` | `0.9160` | `0.9171` |
| `AdobeVFPrototype` | `open (HarfBuzz)` | `0.4008` → `0.3817` | `0.9604` | `0.9602` |
| `NotoSerifMyanmar-Regular` | `open (HarfBuzz)` | `0.3002` → `0.2934` | `0.9675` | `0.9800` |
| `SourceHanSans-Regular_subset` | `open (HarfBuzz)` | `0.3107` → `0.3133` | `0.9913` | `0.9951` |
| `SourceSerifVariable-Roman` | `first shaping react-dom.txt` | `0.3467` → `0.3408` | `0.9965` | `0.9887` |
| `extra/amstelvar` | `first shaping role-default-und` | `0.2014` → `0.1950` | `0.9764` | `0.9911` |
| `extra/source-han` | `first shaping role-default-und TTB` | `0.7454` → `0.7341` | `0.9864` | `0.9900` |
| `extra/source-serif` | `first shaping role-default-und` | `0.5353` → `0.5304` | `0.9922` | `0.9945` |
| `Mplus1p-Regular` | `first shaping ja-runs.txt` | `0.2953` → `0.2912` | `0.9878` | `0.9964` |
| `Mplus1p-Regular` | `first shaping ja-runs.txt TTB` | `0.5004` → `0.4951` | `0.9885` | `0.9968` |
| `extra/hebrew` | `first shaping role-default-und` | `0.5939` → `0.5849` | `0.9924` | `0.9983` |
| `Gulzar-Regular` | `first shaping fa-thelittleprince.txt` | `0.6268` → `0.6145` | `0.9694` | `0.9994` |
| `NotoSansDuployan-Regular` | `first shaping duployan.txt` | `0.7430` → `0.7340` | `0.9919` | `0.9999` |
| `extra/stix-math` | `MATH constants` | `0.0521` → `0.0521` | `1.0000` | `1.0000` |
| `extra/source-han` | `vertical advance` | `0.3447` → `0.3417` | `0.9991` | `1.0000` |
| `SourceSansPro-Regular` | `glyph names` | `0.0761` → `0.0757` | `1.0023` | `1.0002` |
| `NotoSerifMyanmar-Regular` | `glyph names` | `0.3737` → `0.3822` | `1.0320` | `1.0001` |

## テスト設計

- `adr0467_i1_deferred_base_and_post_preserve_semantics`（[`adr0467_lazy_tables.rs`](../../crates/sofel-font/tests/adr0467_lazy_tables.rs)）および既存の `adr0261_i2_a2_math_sanitize_runs_once_per_open` で I1 の一部（正常 `BASE` と `post` v2.0 および v4.0 ヘッダ、`MATH` 1 回サニタイズ）を検証する。
  なお `layout_font_extents_using`、不正と不在時の `Font::for_shaping`、および `post` の他バージョンは既存の `sofel-font` テスト群と `sofel-bench --once` の一致検査で担保する。
- `adr0467_i2_plan_fast_paths_match_eager_across_fv_and_aat_boundaries`（[`adr0467_plan_fast_paths.rs`](../../crates/sofel-shape/tests/adr0467_plan_fast_paths.rs)）で I2 を検証する。
- `sofel-bench --once --filter "shaping|open|MATH|glyph names|vertical" --testdata target/testdata`（55 項目 HB/FT 一致）、`cargo +1.99 fmt --check`、`clippy -p sofel-font -p sofel-shape --all-targets -- -D warnings`、`check-deps.sh`、`check-test-names.sh`、`count-test-skips.sh`、および `check-capi.sh` で I3 を検証する。

## 受けいれ条件

- A1: I1 から I3 を満たし、`sofel-font` と `sofel-shape` の全テストが通過する。
- A2: `sofel-bench --once --filter "shaping|open|MATH|glyph names|vertical"` が全 55 項目で HB/FT に一致し終了コード 0 を返す。
- A3: `fat` LTO 対計測の幾何平均が全 55 項目、シェーピング 43 項目、冷状態 21 項目、および `open` 8 項目のすべてで `cyc_delta < 1.0000` かつ `ins_delta < 1.0000` である（本変更は冷経路と `open` 経路を対象とするため、温状態 22 項目とその他 4 項目は極端な退行がないことを確認する）。
- A4: `cargo +1.99 fmt --check`、`clippy -- -D warnings`、`check-deps.sh`、`check-test-names.sh`、`count-test-skips.sh`（`0`）、`check-capi.sh`、および `adr-guard`（`check-status`、`check-numbers`、`links`、`check-range`）がすべて通過する。

## 参考文献

- [ADR 0003](0003-crate-layers.md)
- [ADR 0017](0017-base-baselines.md)
- [ADR 0059](0059-layout-sanitizer-diagnostics.md)
- [ADR 0261](0261-cache-sanitized-math-table-on-font.md)
- [ADR 0464](0464-cold-gdef-deferral-single-pass-font-tables-and-extension-sanitize.md)
