# ADR 0464: 冷経路 `LazyLayoutCache` 確保と GDEF 展開の遅延、単一走査 `FontTables`、および単一走査 `EXTENSION` 検証

Status: accepted-pending

## 文脈

`origin/main`（`029ccb8c`）時点の Wave 8 対計測では、`Amiri-Regular` 初回（対 HarfBuzz サイクル比 `0.8310`）、`extra/source-han` TTB 初回（`0.7453`）、`NotoSansDuployan-Regular` 初回（`0.7379`）、`extra/balinese` 初回（`0.7213`）、`extra/arabic` 初回（`0.6882`）、`extra/khmer` 初回（`0.6138`）、`Gulzar-Regular` 初回（`0.6292`）、`extra/hebrew` 初回（`0.6101`）、`extra/source-serif` 初回（`0.5429`）、および `Mplus1p-Regular` TTB 初回（`0.5168`）の 10 項目を含む冷経路 `first shaping` と `open` に 3 つの構造的オーバーヘッドが残っていた。

第一に、`shape_count == 0` かつ `len < WARM_RUN`（`128`）の初回実行では [`apply_map`](../../crates/sofel-shape/src/layout/apply.rs#L10962) が冷経路 `apply_map_fallback_cold` へ落ち、`candidates`、`rules`、`glyph_lookups`、`present`、`row`、`column`、および `subtables` を読まない。
それにもかかわらず、[`apply_map`](../../crates/sofel-shape/src/layout/apply.rs#L10984-L10999) が温経路用の 7 領域（`candidates`、`rules`、`glyph_lookups`、`present`、`row`、`column`、および `subtables`）を先行予約し、[`substitute_pre`](../../crates/sofel-shape/src/shape.rs#L725)（`749` 行目、`len >= 16`）と [`set_glyph_class`](../../crates/sofel-shape/src/layout/apply.rs#L958)（`967` 行目）が GDEF `ClassValues` を毎回展開していた。

第二に、[`Font::open`](../../crates/sofel-font/src/lib.rs#L813)、[`FtMetrics`](../../crates/sofel-font/src/lib.rs#L351)、[`Glyf`](../../crates/sofel-font/src/glyf_data.rs#L66)、および [`VarTables`](../../crates/sofel-font/src/var.rs#L229) が SFNT テーブルディレクトリを約 30 回線形走査していた。

第三に、[`lookup_bytes`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L654)（`688` 行目）の `EXTENSION` サブテーブル検査が `ext_type_of` による型一致確認と `subtable_body` 検査で `chunks` を 2 回走査していた。

本 ADR は、[ADR 0059](0059-layout-sanitizer-diagnostics.md) I1、再利用バッファのゼロ確保契約（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)、[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）、`sofel-shape` の `#![no_std]`（`extern crate alloc` 範囲）および `#![forbid(unsafe_code)]`、ならびに HarfBuzz（以下 HB）および FreeType（以下 FT）との完全一致を維持したまま、これら 3 箇所を削減する方針を決める。

## 調査した事項

以下の `cyc_delta` と `ins_delta` は試行側 ÷ 基準側のサイクル比と命令数比であり、`1.0000` 未満が改善を表す。
3 つの仮説（`C1`、`C2`、`C3`）を `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`、51 項目）で段階的に検証し、すべてを採用した。

まず、[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md) のテスト `adr0247_i3_empty_line_variable_font_skips_advance_cache` は、初回 64 グリフ行（`shape_count == 0`、`len == 64`）で `RecycledAdvanceCache`（`1,040 B`）と `LazyLayoutCache` の容量を確立した直後に 1〜15 グリフ行（`shape_count > 0`）をゼロ確保で走らせる契約を持つ。
もし `len == 64` でも `.reserve()` を省き、あるいは [`ensure_advance_cache`](../../crates/sofel-shape/src/font.rs#L645) の `len >= 16` 閾値を `128` へ上げると、後続の 1〜15 グリフ行で初回確保が起きるため同テストが失敗する（実測で 15 回、`38,288 B` 確保を確認）。
そのため、`C1` では `.reserve()` 抑止の境界を `buffer.len < 64` とし、`ensure_advance_cache` の閾値は維持した（対象 10 項目の初回行長はいずれも 1〜30 文字で `64` 未満に収まる）。

次に、`C2` の `MVAR` について固定版 HB（`src/hb-ot-metrics.cc`）と既存テスト `i03_mvar_static_default_region_still_applies` を確認したところ、HB は `fvar` の有無ではなく `MVAR` の有無と既定リージョン（`peak == 0`）を直接参照する。
単一走査で既に `tables.mvar` を取得済みであるため、`fvar` 不在でも `tables.mvar` を直接確認すれば、通常の非可変フォントでは追加走査も構文解析も発生せず、かつ `fvar` なしの `MVAR` でも HB と一致する。

各段階の計測結果は次のとおりである。

1. `C1`（採用、冷経路 `LazyLayoutCache` 予約抑止と GDEF 展開遅延）: `ctrl`（`029ccb8c`）比で `ALL`（51 項目）`cyc_delta` `0.9971`、`ins_delta` `0.9991`、`WARM`（22 項目）`cyc_delta` `0.9944`、`ins_delta` `0.9999`、`COLD`（21 項目）`cyc_delta` `0.9961`、`ins_delta` `0.9979` だった。
   `Amiri-Regular` 初回は `0.8310` → `0.7969`（`cyc_delta` `0.9635`、`ins_delta` `0.9763`）、`Roboto-Regular` 初回 `en-thelittleprince.txt` は `0.4144` → `0.4079`（`ins_delta` `0.9839`）へ改善した。
   一方、`NotoSansDuployan-Regular` 初回は `set_glyph_class` 内で未展開の `ClassDef` を多数回二分探索したため `ins_delta` `1.0050` となったが、`cyc_delta` は `0.9877` と改善した。
2. `C2`（採用、単一走査 `FontTables::collect` とテーブル再利用）: `C1` 比で `ALL` `cyc_delta` `0.9843`、`ins_delta` `0.9840`、`COLD` `cyc_delta` `0.9867`、`ins_delta` `0.9861`、`OPEN`（8 項目）`cyc_delta` `0.9283`、`ins_delta` `0.9364` だった。
   `AdobeVFPrototype` `open (HarfBuzz)` は `ins_delta` `0.8450`、`NotoSerifMyanmar-Regular` `open (HarfBuzz)` は `0.8538`、`SourceSansPro-Regular` `open (HarfBuzz)` は `0.8569`、`Mplus1p-Regular` TTB 初回は `0.5181` → `0.5019`（`ins_delta` `0.9694`）へ改善した。
3. `C3`（採用、単一走査 `EXTENSION` 検査）: `C1+C2` 比で `ALL` `cyc_delta` `0.9940`、`ins_delta` `0.9987`、`SHAPING`（43 項目）`cyc_delta` `0.9941`、`ins_delta` `0.9985`、`COLD` `cyc_delta` `0.9937`、`ins_delta` `0.9969` だった。
   `extra/myanmar` 初回は `ins_delta` `0.9896`、`extra/balinese` 初回は `ins_delta` `0.9906` へ改善し、`NotoNastaliqUrdu-Regular` 初回 `fa-words.txt` のみ `ins_delta` `1.0130` 増加した。

## 実装すること

以下の行番号は本 ADR 適用後のソースツリーを指す。

### 1. 冷経路 `LazyLayoutCache` 予約抑止と GDEF 展開遅延（`C1`）

[`apply_map`](../../crates/sofel-shape/src/layout/apply.rs#L10978-L10999) では `!lc.warm` 分岐の条件を `else if buffer.len >= 64` へ絞り、`shape_count == 0 && buffer.len < 64` の初回実行で `candidates`、`rules`、`glyph_lookups`、`present`、`row`、`column`、および `subtables` の先行 `.reserve()` を実行しない。

[`substitute_pre`](../../crates/sofel-shape/src/shape.rs#L725)（`749-759` 行目）では GDEF 展開の条件を `buffer.shape_count > 0 || len >= 128 || buffer.lazy_cache.as_deref().is_some_and(|lc| lc.warm)` とし、冷経路での `Box<LazyLayoutCache>` 確保と `ensure_gdef_classes` 呼び出しを抑止する。
同様に [`set_glyph_class`](../../crates/sofel-shape/src/layout/apply.rs#L958)（`967-969` 行目）でも `if lc.warm { lc.ensure_gdef_classes(gdef); }` とし、`!lc.warm` 時は `gdef.glyph_class_index` 優先の未展開参照へ落とす。

### 2. 単一走査 `FontTables` と `FtMetrics`、`Glyf`、および `VarTables` のテーブル再利用（`C2`）

[`FontTables`](../../crates/sofel-font/src/lib.rs#L257-L345) と [`FontTables::collect`](../../crates/sofel-font/src/lib.rs#L295-L340) を追加し、`Font::open` が必要とする 31 個のタグ（`head`、`bhed`、`maxp`/`MAXP`、`hhea`/`HHEA`、`hmtx`/`HMTX`、`vhea`/`VHEA`、`vmtx`/`VMTX`、`cmap`、`OS/2`、`post`、`VORG`、`BASE`、`MATH`、`glyf`/`GLYF`、`loca`/`LOCA`、`CFF `、`CFF2`、`sbix`、`fvar`、`MVAR`、`HVAR`、`VVAR`、`gvar`/`GVAR`）を `sfnt.records()` の 1 回の走査で収集する。
各タグの一致判定では `seen: u32` ビットマスクを用い、先頭一致のレコードのみ記録することで、未整列ディレクトリおよび先頭レコードが範囲外となる重複タグでも `sfnt.table` と同一の挙動を保つ。

[`Font::open`](../../crates/sofel-font/src/lib.rs#L813) は `FontTables::collect` の結果と構文解析済みの `Hhea` を [`Metrics::dual_parsed`](../../crates/sofel-font/src/lib.rs#L181)、[`FtMetrics::from_tables`](../../crates/sofel-font/src/lib.rs#L361)、[`Glyf::from_tables`](../../crates/sofel-font/src/glyf_data.rs#L66)、および [`VarTables::open_from_tables`](../../crates/sofel-font/src/var.rs#L229) へ渡し、`sfnt.table` の重複走査をなくす。
`has_variable_h_extents`（[`lib.rs`](../../crates/sofel-font/src/lib.rs#L895-L902)）は `tables.mvar` を直接参照し、`fvar` 不在かつ `MVAR` 不在の場合は走査なしで `false`、非可変フォントに `MVAR` が混在する場合も HB と一致する。

### 3. 単一走査 `EXTENSION` 検査（`C3`）

[`lookup_bytes`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L654)（`688` 行目）の `ty == extension` 分岐で `ext_type_of` と `extension_subtable` を廃し、`chunks` の単一走査に統合する。
`first: Option<u16>` を使って未確定（`None`）、`off == 0` または `fmt != 1`（`Some(0)`）、および `fmt == 1` かつ `inner != 0 && inner != extension`（`Some(inner)`）を明確に分離し、`inner == 0` の番兵衝突を防ぐ。
さらに走査前の `budget` を `saved` に退避し、ヘッダーまたは型の不一致で失敗した場合や、`subtable_body` 失敗後に後続チャンクにヘッダー不整合が見つかった場合に `*budget = saved` へ戻すことで、v1.2 の狭幅および広幅 `LookupList` 間での予算共有挙動を従来の 2 回走査と完全に一致させる。

## 実装しないこと

- [`ensure_advance_cache`](../../crates/sofel-shape/src/font.rs#L645-L670) の閾値変更および `buffer.len >= 64` での先行 `.reserve()` 抑止は、[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md) の 64 グリフウォームアップ契約を破るため実装しない。
- `fvar` 不在時に `MVAR` を無視する変更は、HB の `hb-ot-metrics.cc` と異なる結果になるため実装しない。
- `Font` 構造体へ `GDEF`、`GSUB`、`GPOS` スライスを事前キャッシュする変更は `Font` のサイズと `open` の負荷を増やさないため対象外とする。

## 不変条件

- I1: `shape_count == 0 && len < 128` で `LazyLayoutCache` の GDEF `ClassValues` 展開を遅延し、`len < 64` で温経路 `Vec` の先行 `.reserve()` を抑止しても、すべての入力長と冷温遷移で `with_eager_lookups()` と出力が一致し、温状態再利用のゼロ確保契約を維持する。
- I2: `FontTables::collect` は未整列ディレクトリおよび範囲外レコードを含む重複タグで `sfnt.table` の先頭一致と同一のスライス集合を返し、`FtMetrics::from_tables`、`Glyf::from_tables`、`VarTables::open_from_tables`、および `has_variable_h_extents` は従来のテーブル走査結果および HB の `MVAR` 規則と一致する。
- I3: 単一走査 `EXTENSION` 検査は、空（`n == 0`）、単一（`n == 1`）、複数同型、異型混在、null オフセット、非形式 1（`fmt != 1`）、入れ子拡張、未知内側型、およびバージョン 1.2 の狭幅 `LookupList` から広幅 `LookupList` へのフォールバックを含む境界入力で [ADR 0059](0059-layout-sanitizer-diagnostics.md) I1 を満たす。
- I4: `sofel-shape` は `#![no_std]`（`extern crate alloc` 範囲）および `#![forbid(unsafe_code)]` を維持し、ベンチマークの全 `shaping` および `open` 項目で HB と FT 出力に完全一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `len = 0, 1, 8, 9, 13, 16, 30, 63, 64, 127, 128, 129` の冷入力および `len = 13, 30` から温再利用への遷移 | `with_eager_lookups()` と同一出力（64 文字ウォームアップ後の `len < 16` 再利用ゼロ確保は既存 `adr0247_i3_empty_line_variable_font_skips_advance_cache` が検証） | I1 |
| 未整列 SFNT、先頭レコードが範囲外の重複 `hhea`、`fvar` なしの `MVAR` (`peak == 0`) | 整列時と同一メトリクス、重複 `hhea` は `None`、`MVAR` (`peak == 0`) は反映 | I2 |
| `EXTENSION` `n = 0`、`n = 1`、複数同型、異型混在、`null` と `fmt != 1`、`fmt == 1` かつ `inner == 0`、入れ子、未知型、v1.2 広幅フォールバック | `n = 0`、`n = 1` 健全、複数同型、`null` 単体または `fmt != 1` のみ、未知同型、v1.2 広幅成功は `Accepted`、異型、`inner == 0`、入れ子、および `fmt == 1` との混合は `Discarded` | I3 |
| 全 `shaping` 43 項目および `open` 8 項目 | HB と FT に全件一致 | I4 |

## トレードオフ

- `C1` で `set_glyph_class` の `ClassValues` 展開を抑止したため、置換回数が極めて多い `NotoSansDuployan-Regular` 初回（`30` 文字）では命令数が `0.46%` 増えたが、サイクル比は `0.9957` と短縮した。
- `C2` では `Font::open` のスタック上に 31 個の `Option<&[u8]>`（`496 B`）を置くが、ヒープ確保は増えず、`Font` 構造体のサイズも変わらない。
- `C3` では正常な `EXTENSION` テーブルを単一走査で完了し、ヘッダーまたは型の不整合時のみ退避した `saved` 予算を復元して v1.2 広幅フォールバック時の予算共有を従来の 2 回走査と完全に一致させる。

## 結果

`029ccb8c` を基準とした `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`、51 項目、基準時ロードアベレージ `34.76 46.63 66.98`、最終時 `33.70 36.67 48.07`）で次の結果を得た。

- 全 51 項目幾何平均: 対参照サイクル比 `0.3791` → `0.3711`（`cyc_delta` `0.9755`、`ins_delta` `0.9819`）。
- シェーピング 43 項目幾何平均: 対 HB サイクル比 `0.4105` → `0.4058`（`cyc_delta` `0.9845`、`ins_delta` `0.9906`）。
- 温状態 22 項目幾何平均: `0.5406` → `0.5395`（`cyc_delta` `0.9920`、`ins_delta` `0.9998`）。
- 初回（冷状態）21 項目幾何平均: `0.3077` → `0.3012`（`cyc_delta` `0.9766`、`ins_delta` `0.9810`）。
- `open` 8 項目幾何平均: `0.2471` → `0.2293`（`cyc_delta` `0.9290`、`ins_delta` `0.9366`）。
- 全 51 項目で最大の命令数増加は `NotoNastaliqUrdu-Regular` 初回 `fa-words.txt` の `ins_delta` `1.0105`（対 HB 比 `0.0186` → `0.0188`）、最大の比率側の懸念対象だった `Amiri-Regular` 初回は `0.8310` → `0.7934`（`cyc_delta` `0.9501`、`ins_delta` `0.9660`）だった。

| 対象 | 入力 | 基準 → 試行（対参照比） | `cyc_delta` | `ins_delta` |
| --- | --- | --- | ---: | ---: |
| `Amiri-Regular` | `first shaping fa-thelittleprince.txt` | `0.8310` → `0.7934` | `0.9501` | `0.9660` |
| `NotoSansDuployan-Regular` | `first shaping duployan.txt` | `0.7379` → `0.7405` | `0.9957` | `1.0046` |
| `extra/source-han` | `first shaping role-default-und TTB` | `0.7453` → `0.7385` | `0.9861` | `0.9917` |
| `extra/balinese` | `first shaping role-default-und` | `0.7213` → `0.7047` | `0.9745` | `0.9859` |
| `extra/arabic` | `first shaping role-default-und` | `0.6882` → `0.6865` | `0.9981` | `0.9825` |
| `Gulzar-Regular` | `first shaping fa-thelittleprince.txt` | `0.6292` → `0.6284` | `0.9985` | `0.9985` |
| `extra/khmer` | `first shaping role-default-und` | `0.6138` → `0.6041` | `0.9752` | `0.9840` |
| `extra/hebrew` | `first shaping role-default-und` | `0.6101` → `0.5889` | `0.9602` | `0.9709` |
| `extra/source-serif` | `first shaping role-default-und` | `0.5429` → `0.5295` | `0.9685` | `0.9777` |
| `Mplus1p-Regular` | `first shaping ja-runs.txt TTB` | `0.5168` → `0.5042` | `0.9633` | `0.9673` |
| `SourceSerifVariable-Roman` | `first shaping react-dom.txt` | `0.3564` → `0.3417` | `0.9546` | `0.9597` |
| `extra/amstelvar` | `first shaping role-default-und` | `0.2119` → `0.1969` | `0.9320` | `0.9312` |
| `AdobeVFPrototype` | `open (HarfBuzz)` | `0.4597` → `0.3941` | `0.8480` | `0.8449` |
| `NotoSerifMyanmar-Regular` | `open (HarfBuzz)` | `0.3508` → `0.2948` | `0.8516` | `0.8537` |
| `SourceSansPro-Regular` | `open (HarfBuzz)` | `0.3401` → `0.2856` | `0.8419` | `0.8568` |
| `SourceHanSans-Regular_subset` | `open (HarfBuzz)` | `0.3277` → `0.3141` | `0.9592` | `0.9580` |

## テスト設計

- `adr0464_i1_cold_run_gdef_and_reserve_deferral_matches_eager`（[`adr0464_cold_paths.rs`](../../crates/sofel-shape/tests/adr0464_cold_paths.rs)）および既存テスト（`adr0247_i3_empty_line_variable_font_skips_advance_cache`、`adr0438_i4_cold_multi_subtable_keeps_warm_reuse_parity` 等）で I1 を検証する。
- `adr0464_i2_single_pass_font_tables_unsorted_duplicate_and_stray_mvar`（[`adr0464_font_tables.rs`](../../crates/sofel-font/tests/adr0464_font_tables.rs)）で I2 を検証する。
- `adr0464_i3_single_pass_extension_sanitize_boundaries`（[`adr0464_extension_sanitize.rs`](../../crates/sofel-read/tests/adr0464_extension_sanitize.rs)）で I3 を検証する。
- `sofel-bench --once --filter "shaping|open" --testdata target/testdata`（全項目 HB/FT 一致）、`cargo +1.99 fmt --check`、`clippy -p sofel-read -p sofel-font -p sofel-shape --all-targets -- -D warnings`、`check-deps.sh`、`check-test-names.sh`、`count-test-skips.sh`（`0`）、および `check-capi.sh` で I4 を検証する。

## 受けいれ条件

- A1: I1 から I4 を満たし、`sofel-read`、`sofel-font`、および `sofel-shape` の全テストが通過する。
- A2: `sofel-bench --once --filter "shaping|open"` で全項目が HB と FT に一致し終了コード 0 を返す。
- A3: `fat` LTO 対計測の幾何平均が全 51 項目、冷状態 21 項目、および `open` 8 項目のすべてで `cyc_delta < 1.0000` かつ `ins_delta < 1.0000` である。
- A4: `cargo +1.99 fmt --check`、`clippy -- -D warnings`、`check-deps.sh`、`check-test-names.sh`、`count-test-skips.sh`（`0`）、`check-capi.sh`、および `adr-guard`（`check-status`、`check-numbers`、`links`、`check-range`）がすべて通過する。

## 参考文献

- [ADR 0059](0059-layout-sanitizer-diagnostics.md)
- [ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)
- [ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- [ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)
- [ADR 0461](0461-lazy-parsed-cache-multi-word-collect-indic-trigger-and-chain-set-cache.md)
