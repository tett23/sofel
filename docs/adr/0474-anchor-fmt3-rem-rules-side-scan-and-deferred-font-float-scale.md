# ADR 0474: `anchor_fmt3` 温化と `marks_fmt1` 予算局所化、ルール隣接走査融合、および浮動小数スケールと `advance` 分岐遅延

Status: accepted-pending

## 文脈

[ADR 0473](0473-cold-multi-subtable-sanitizer-budget-and-map-merge.md) の導入後も、`sofel-bench` の `shaping` 43 項目のうち対 HarfBuzz（以下 HB）サイクル比が `0.50` を超える項目は `19` 件（初回整形 `9` 件、温状態 `10` 件）残っていた。
サンプリングプロファイルに基づく分析の結果、残存固定費の主要因は次の 3 点に絞られた。
第一に、`sofel-read` の `anchor_fmt3`（本 ADR 適用後の [`lookups.rs#L934-L944`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L934-L944)）に付与されていた `#[cold] #[inline(never)]` が、実フォント（`extra/arabic`、`extra/hebrew`、`extra/khmer`、`extra/source-serif`、`SourceSerifVariable-Roman`）に頻出するアンカー形式 `3` で毎要素のコールド呼び出しと `Budget` 往復を生んでいた。
第二に、`sofel-shape` の [`apply_by_rules`](../../crates/sofel-shape/src/layout/apply.rs#L2454-L2544) が `list.len <= 16` の短規則で `lazy_cache` を 3 回再借用した上に `[Option<Side>; 2]` を介して前後両側を先に走査し、[`apply_one_unit`](../../crates/sofel-shape/src/layout/apply.rs#L2623-L2706) が未使用の `Single`、`Whole`、`WholeContext`、`WholeForwardContext`、および `ChainCoverages` に対しても毎回 `rules::rule_bytes` を計算していた。
第三に、[`ShapeFont::new`](../../crates/sofel-shape/src/font.rs#L608-L629) がアンカー座標を使わない整形でも毎回 `x_multf` と `y_multf` の除算を実行し、[`advance_to_next_match`](../../crates/sofel-shape/src/layout/apply.rs#L9400-L9554) が `lc.present` を持たない短文字列や冷経路のループ内でも毎周 `!lc.present.is_empty()` を再判定していた。

本 ADR は、`sofel-read` と `sofel-shape` の `#![no_std]` 維持（`sofel-shape` は `extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、`Font` および `ShapePlan` への内部可変性禁止（[ADR 0003](0003-crate-layers.md)）、[ADR 0059](0059-layout-sanitizer-diagnostics.md) および [ADR 0464](0464-cold-gdef-deferral-single-pass-font-tables-and-extension-sanitize.md) 互換の検証判定と診断維持、再利用バッファでのゼロ割り当て契約、ならびに HB 出力との完全一致を保ったまま、これら 3 群の固定費を削減する設計を定める。

## 調査した事項

以下の `cyc_delta` と `ins_delta` は試行を基準で割ったサイクル比と命令数比であり、`1.0000` 未満が改善を表す。
全試行は `fat` LTO（`CARGO_INCREMENTAL=0`、`RUSTUP_TOOLCHAIN=1.99`、`CARGO_PROFILE_RELEASE_LTO=fat`、`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`、`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`）で `shaping` 43 項目を段階的に対計測した。
まず [ADR 0473](0473-cold-multi-subtable-sanitizer-budget-and-map-merge.md)（`b4a0bc6e`）のペア計測用バイナリを同環境で再計測した `base-0473-fresh.tsv`（ロードアベレージ `7.07 11.98 21.63` → `7.97 11.77 21.22`）を作成したところ、`adr0473-shape.tsv` 比で `ALL` `ins_delta=1.0003`（`WARM` `1.0001`、`COLD` `1.0005`）を確認し、各候補を直前の最良結果へ積み上げて評価した。

1. **C1（採用、`anchor_fmt3` 温化、`anchor_fmt3_devices` 分離、`marks_fmt1` 局所 `rem` 保持および `[0; 4]` 即時通過）**: `base-0473-fresh.tsv` 比（ロードアベレージ `12.35 11.82 19.47` → `10.66 11.48 19.12`）で `ALL` `cyc_delta=0.9988`、`ins_delta=0.9992`、`WARM` `cyc_delta=0.9962`、`ins_delta=0.9999`、`COLD` `cyc_delta=1.0016`、`ins_delta=0.9985` を得た。
   対象であった `extra/arabic` 初回（`192,840 -> 189,368` 命令、`ins_delta=0.9820`、`cyc_delta=0.9839`）、`extra/hebrew` 初回（`0.9891`）、`extra/khmer` 初回（`0.9913`）、`extra/myanmar` 初回（`0.9915`）、`SourceSerifVariable-Roman` 初回（`0.9920`）、`extra/devanagari` 初回（`0.9933`）、および `extra/source-serif` 初回（`0.9938`）をすべて改善した。
   - **C1b（不採用、`marks_fmt1` へ `#[inline(never)]` を付与）**: `base-0473-fresh.tsv` 比（ロードアベレージ `6.31 9.73 17.59` → `6.00 9.33 17.17`）で `ALL` `cyc_delta=1.0022`、`ins_delta=0.9993`、`COLD` `cyc_delta=1.0050` へ悪化したため破棄した。
   - **C1c（不採用、`anchor_fmt3_devices` へ `#[cold]` を付与）**: `base-0473-fresh.tsv` 比（ロードアベレージ `5.30 8.12 15.83` → `5.51 7.95 15.54`）で `ALL` `cyc_delta=1.0051`、`ins_delta=1.0000`、`COLD` `cyc_delta=1.0089` へ悪化したため破棄した。
   - **C1d（不採用、`marks_fmt1` の局所 `rem` 化を行わず `anchor_fmt3` の非コールド化のみ実施）**: `base-0473-fresh.tsv` 比（ロードアベレージ `43.24 18.81 18.68` → `44.37 21.51 19.67`）で `ALL` `cyc_delta=1.0111`、`ins_delta=1.0016`、`extra/arabic` 初回 `1.0093` へ後退したため破棄した。
2. **C2（全案不採用、`u64` 冷マスク `N=64`、`ReverseChainSingle` `LazyParsedCache` 化、および 32 スロット化）**:
   - **C2a（不採用、`COLD_SMALL_LIMIT = 64` および `ColdMask for u64`）**: C1 比（ロードアベレージ `22.34 24.72 21.50` → `17.36 23.29 21.09`）で `ALL` `cyc_delta=1.0064`、`ins_delta=1.0010`、`COLD` `ins_delta=1.0019` となり、`NotoSansDuployan-Regular` 初回も `69,992,363 -> 70,025,028` 命令、`Gulzar-Regular` 初回も `1.0082`、`Amiri-Regular` 初回も `1.0090` へ後退したため差し戻した。
   - **C2b（不採用、`apply_lazy_other_gsub` で `REVERSE_CHAIN_SINGLE` を `LazyParsedCache` 経由へ変更）**: C1 比（ロードアベレージ `14.89 19.76 19.96` → `16.16 19.58 19.89`）で `NotoSansDuployan-Regular` 初回は `69,992,363 -> 69,581,107` 命令（`0.9941`）へ減少したものの、`Ligature` 等を含む他経路（`Roboto-Regular` 初回 `1.0107`、`extra/hebrew` 初回 `1.0048`、`NotoSansDevanagari-Regular` `1.0028`）が膨らみ、`ALL` `cyc_delta=1.0096`、`ins_delta=1.0009` となったため差し戻した。
   - **C2bc（不採用、C2b に `PARSED_CACHE_SLOTS = 32` を追加）**: C1 比（ロードアベレージ `10.09 16.78 18.79` → `10.00 16.10 18.47`）で `NotoSansDuployan-Regular` 初回は `69,441,004` 命令まで減ったが、`ALL` `cyc_delta=1.0080`、`ins_delta=1.0003`、`WARM` `cyc_delta=1.0115` と後退が消えず差し戻した。
3. **C3（C3a を採用、C3b から C3e を不採用、`apply_by_rules` と `apply_one_unit` の軽量化）**:
   - **C3a（採用、`rule_bytes` の 4 腕移動、`scan_next_one` と `scan_prev_one` 導入、単一 `lazy_cache` 借用、および `next_side` 零判定時 `prev_side` 省略）**: C1 比（ロードアベレージ `8.12 13.90 17.32` → `7.86 13.23 16.94`）で `ALL` `cyc_delta=1.0029`、`ins_delta=0.9986`、`WARM` `cyc_delta=0.9995`、`ins_delta=0.9965`（`cyc/HB=0.4967`）を達成した。
     `NotoSansDuployan-Regular` 温（`0.9836`）、`Amiri-Regular` 温（`0.9854`）、`NotoNastaliqUrdu-Regular` 温（`0.9931` と `0.9938`）、`Gulzar-Regular` 温（`0.9946` と `0.9953`）、`extra/devanagari` 温（`0.9951`）、`extra/khmer` 温（`0.9968`）、`NotoSansDevanagari-Regular` 温（`0.9970`）、および `extra/myanmar` 温（`0.9973`）が一斉に改善した。
   - **C3b（不採用、`apply_units_win` へ `#[inline(never)]` 付き分離）**: C3a 比（ロードアベレージ `11.85 12.78 16.29` → `9.84 12.21 15.96`）で `Gulzar-Regular` 温は `0.9679` へ改善した一方、`NotoSansDuployan-Regular` 温が `6,476,995,466 -> 6,735,243,281` 命令（`1.0399`、`cyc_delta=1.0796`）へ後退し `ALL` `cyc_delta=1.0050` となったため破棄した。
   - **C3c（不採用、`C3b` から `#[inline(never)]` を除去）**: C3a 比（ロードアベレージ `7.59 10.74 15.03` → `11.43 11.29 15.05`）で `NotoSansDuployan-Regular` 温が `1.0403`（`cyc_delta=1.0637`）のまま `ALL` `cyc_delta=1.0083` となったため破棄した。
   - **C3d（不採用、`next_unit_in_masks` を使わず `apply_units_win` をインライン展開ループへ変更）**: C3a 比（ロードアベレージ `7.23 10.11 14.25` → `7.67 9.92 14.04`）で `WARM` `ins_delta=0.9934`（`Gulzar` `0.9566`）を得たが、`NotoSansDuployan-Regular` 温が `1.0328` 命令（`cyc_delta=1.0610`）へ後退して `ALL` `cyc_delta=1.0014` となったため破棄した。
   - **C3e（不採用、単一ヒット文脈を `apply_units` 側へ残し 2 件目以降のみ `apply_units_win` へ分岐）**: C3a 比（ロードアベレージ `5.84 8.62 13.11` → `6.65 8.53 12.92`）で `ALL` `cyc_delta=1.0141`、`WARM` `cyc_delta=1.0280`、`NotoSansDuployan-Regular` 温 `1.045` へ悪化したため差し戻し、C3a を採用した。
4. **C4（不採用、`apply_short_warm_gsub` への `LazyParsedCache` 導入）**:
   - **C4a（不採用）**: C3a 比（ロードアベレージ `4.41 7.41 12.08` → `7.92 8.06 12.15`）で `ALL` `cyc_delta=1.0090`、`ins_delta=1.0002`、`WARM` `ins_delta=1.0005`（`extra/amstelvar` `1.0029`、`extra/myanmar` `1.0024`、`extra/source-serif` `1.0022`）へ後退したため差し戻した。
     なお、`apply_short_warm_gpos` による `collect_present` 回避は [ADR 0469](0469-lazy-mark-set-prepare-for-rules-and-marks.md) の `S1a` と `S1c` が棄却済みであり、`collect_present` が `lc.column` を埋めることで `apply_known_pairs` が有効化される構造上、再現しなかった。
5. **C5（C5a と C5b を両方採用、`ShapeFont::new` 浮動小数スケール遅延と `advance_to_next_match` 特殊化）**:
   - **C5a（採用、`ShapeFont` から `x_multf` と `y_multf` 事前除算を除去し `em_fscale_xy` へ遅延）**: C3a 比（ロードアベレージ `5.75 7.33 11.44` → `6.54 7.38 11.34`）で `ALL` `cyc_delta=0.9984`、`ins_delta=0.9964`、`WARM` `cyc_delta=0.9953`、`ins_delta=0.9936`、`COLD` `ins_delta=0.9992` を達成した。
     `extra/source-han` 温 TTB（`0.9770`）、`Mplus1p-Regular` 温（`0.9785` と `0.9811`）、`Roboto-Regular` `en-words.txt` 温（`0.9867`）、`extra/amstelvar` 温（`0.9873`）、`extra/source-serif` 温（`0.9905`）、`extra/khmer` 温（`0.9936`）、および `extra/hebrew` 温（`0.9956`）が改善し、アンカー計算側の後退も生じなかった。
   - **C5b（採用、`advance_to_next_match<const USE_PRESENT: bool>` と `apply_forward` および `apply_string` の `USE_PRESENT` 特殊化）**: C5a 比（ロードアベレージ `8.95 7.88 11.00` → `8.67 7.93 10.93`）で `ALL` `cyc_delta=0.9986`、`ins_delta=0.9994`、`WARM` `cyc_delta=0.9963`、`ins_delta=0.9981` を得て、`NotoNastaliqUrdu-Regular` `fa-words.txt` 温（`0.9852`）、`extra/myanmar` 温（`0.9865`）、`extra/amstelvar` 温（`0.9913`）、`extra/devanagari` 温（`0.9962`）、`extra/khmer` 温（`0.9968`）、および `SourceSerifVariable-Roman` 温（`0.9973`）がさらに改善した。

## 実装すること

以下の行番号は本 ADR 適用後のソースツリーを指す。

### 1. `anchor_fmt3` 温化と `marks_fmt1` 局所予算追跡（C1）

[`Budget`](../../crates/sofel-read/src/layout/sanitize/children.rs#L6-L19) の残余フィールドを `pub(super) struct Budget(pub(super) usize)` とし、同階層 `sanitize` モジュール内から残予算を局所変数へ退避できるようにする。

[`marks_fmt1`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L789-L870) は入口で `let mut rem = budget.0;` を取り、全判定をラベル付きブロック `'check` 内で実行したうえで、`Ok`（`true`）と `Err`（`false`）の双方で必ず末尾の `budget.0 = rem;` を書き戻す。
ループ内では形式 `3` のアンカー先頭 10 バイトを読み出し、`ah[6..10] == [0; 4]`（デバイスオフセットが両方 0）のときは呼び出し無しで即時受理し、`ah[6..10] != [0; 4]` のときだけ [`anchor_fmt3_devices`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L915-L932)（`#[inline(never)]`、非 `#[cold]`）へ `rem` を値渡しして新しい残予算を受け取る。

[`anchor_fmt3`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L934-L944) から `#[cold]` と `#[inline(never)]` を外し、同様に `hdr[6..10] == [0; 4]` の即時受理と `anchor_fmt3_devices` への委譲（`budget.0 = new_rem` 書戻し）に整理する。

### 2. `apply_by_rules` 隣接走査融合と `rule_bytes` 遅延（C3a）

[`scan_next_one`](../../crates/sofel-shape/src/layout/apply.rs#L1971-L2001) と [`scan_prev_one`](../../crates/sofel-shape/src/layout/apply.rs#L2003-L2028) を新設し、1 ステップ隣接走査の結果を `[Option<Side>; 2]` 配列を作らずに直接 `Option<Side>` で返し、既存の [`scan_next_side`](../../crates/sofel-shape/src/layout/apply.rs#L2030-L2074) と [`scan_prev_side`](../../crates/sofel-shape/src/layout/apply.rs#L2076-L2119) の `!DEEP` 分岐も両関数を共有する。

[`apply_by_rules`](../../crates/sofel-shape/src/layout/apply.rs#L2454-L2544) の `list.len <= 16` 分岐（[`apply.rs#L2474-L2523`](../../crates/sofel-shape/src/layout/apply.rs#L2474-L2523)）は `c.buffer` から `lazy_cache` を一度だけ可変借用して `scan_next_one` を呼び、先に `next_side` の規則マスクを引いて `left == 0` なら `scan_prev_one` を呼ばずに `Some(false)` を返し、`left != 0` の場合のみ `scan_prev_one` を実行する。

[`apply_one_unit`](../../crates/sofel-shape/src/layout/apply.rs#L2623-L2706) は先頭で無条件に呼んでいた `rules::rule_bytes(bytes, unit)` を外し、実際にバイト列を参照する `UnitKind::Ligature`、`UnitKind::Rule`、`UnitKind::ChainRule`、および `UnitKind::ChainRulePacked` の 4 腕だけに限定して呼び出す。

### 3. `ShapeFont::new` 浮動小数スケール遅延と `advance_to_next_match` 特殊化（C5a、C5b）

[`ShapeFont`](../../crates/sofel-shape/src/font.rs#L560-L568) と [`ShapeFont::new`](../../crates/sofel-shape/src/font.rs#L608-L629) から `x_multf` と `y_multf` フィールドおよび毎回の除算を除き、内部可変性を持たない不変参照専用メソッド [`ShapeFont::em_fscale_xy`](../../crates/sofel-shape/src/font.rs#L1178-L1185) へ移す。
唯一の呼び出し元である [`get_anchor`](../../crates/sofel-shape/src/layout/gpos.rs#L209-L234) は `Anchor` の形式 `1`、`2`、および `3` の座標取得時のみ `font.em_fscale_xy(x, y)` を呼び出す。

[`advance_to_next_match`](../../crates/sofel-shape/src/layout/apply.rs#L9400-L9554)、[`apply_forward`](../../crates/sofel-shape/src/layout/apply.rs#L9976-L10041)、および [`apply_string`](../../crates/sofel-shape/src/layout/apply.rs#L10099-L10130) に定数ジェネリック `const USE_PRESENT: bool` を導入し、`USE_PRESENT == false` 時は `lazy_cache`、`!lc.present.is_empty()`、および `lc.column` の分岐をコンパイル時に畳み込む。
[`apply_present_inner`](../../crates/sofel-shape/src/layout/apply.rs#L10273-L10423) および `apply_pairs`、`apply_marks`、`apply_cursives` は `USE_PRESENT = true` を用い、[`apply_short_warm_gsub`](../../crates/sofel-shape/src/layout/apply.rs#L10450-L10645)、[`apply_forward_cold_gsub`](../../crates/sofel-shape/src/layout/apply.rs#L11355-L11471)、および [`apply_map_fallback_cold`](../../crates/sofel-shape/src/layout/apply.rs#L12003-L12341) は `USE_PRESENT = false` を用いる。

## 実装しないこと

- `COLD_SMALL_LIMIT = 64` による `u64` 冷マスク拡大（C2a）、`ReverseChainSingle` の `LazyParsedCache` 経由化（C2b）、および `PARSED_CACHE_SLOTS = 32` 拡大（C2bc）は、他項目を含めた全体幾何平均を後退させたため実装しない。
- `apply_units` の `NeighborWindow` 分離（C3b から C3e）は、`NotoSansDuployan-Regular` 温状態のサイクル数と命令数を大きく悪化させたため実装しない。
- `apply_short_warm_gsub` への `LazyParsedCache` 導入（C4a）および `apply_short_warm_gpos`（[ADR 0469](0469-lazy-mark-set-prepare-for-rules-and-marks.md) `S1a`、`S1c` と同系）は、短文字列全体の性能を後退させるため実装しない。
- `Font` と `ShapeFont` と `ShapePlan` への内部可変性導入（[ADR 0003](0003-crate-layers.md) 違反）、`sofel-read` と `sofel-shape` の公開 API 追加、ならびに温状態再利用バッファでのヒープ確保追加は行わない。

## 不変条件

- I1: `marks_fmt1`、`anchor_fmt3`、および `anchor_fmt3_devices` は、アンカー形式 `3` のゼロデバイスオフセット、`x_device` と `y_device`（`Device` 形式 `1..=3`、ならびに `0x8000` や `4` などの非 `1..=3` 形式）、短縮および範囲外デバイス、デバイス予算枯渇、ならびに `second_off` 予算枯渇のすべてにおいて、従来の `Admission` 判定と残 `Budget` 値を `Ok` と `Err` の双方で 1 ビットも変えない。
- I2: `apply_by_rules`（`list.len <= 16` の `need_next` 単独、`need_prev` 単独、両側指定での `left == 0` 早期終了、`props == 0`、および `IGNORE_MARKS` かつ `ZWNJ` 混在下）と `apply_one_unit`（`Single`、`Whole`、`WholeContext`、`WholeForwardContext`、`ChainCoverages`、`Ligature`、`Rule`、`ChainRule`、`ChainRulePacked`）は、温再利用バッファを含む全入力で `ShapePlan::with_eager_lookups()` と同一のグリフ、クラスタ、およびフラグを出力する。
- I3: `ShapeFont::em_fscale_xy` は非既定 `unitsPerEm` と非等方 `Scale` および非ゼロ `ppem`（`Device` 表付きアンカー形式 `3` を含む `MarkToBase` と `Cursive`）で `ShapePlan::with_eager_lookups()` と同一位置を出力し、`advance_to_next_match<false>` と `advance_to_next_match<true>` は冷多サブテーブル、文脈再構築後、短文字列温 `GSUB`、および長文字列温 `GSUB` と `GPOS` のすべてで `ShapePlan::with_eager_lookups()` と一致する。
- I4: `sofel-read` の `#![no_std]` 性、`sofel-shape` の `#![no_std]` 性（`extern crate alloc`）、両クレートの `#![forbid(unsafe_code)]`、公開 CAPI カバレッジ維持、温状態再利用バッファでのゼロ割り当て契約、ならびに `sofel-bench --once --filter "shaping"` 全 43 項目の HB 100% 一致を維持する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `marks_fmt1` と `anchor_fmt3_devices` の `[0; 4]`、形式 `1` と `3` および `0x8000` と `4` の `Device`、短縮または境界外デバイス、行途中と末尾の予算枯渇 | 既存 `Admission` と `Ok` および `Err` の `budget.0` 値に完全一致 | I1 |
| `apply_by_rules`（`need_next`、両側指定、`IGNORE_MARKS` + `ZWNJ`）と `apply_one_unit` 各種規則 | `ShapePlan::with_eager_lookups()` と全出力一致 | I2 |
| `unitsPerEm = 2048` かつ非等方 `Scale` での `Anchor` 形式 `1` から `3`、`len <= 12` 温、`len > 12` 温、および `len > 32` 冷 `MultipleSubst` | `ShapePlan::with_eager_lookups()` と位置とグリフが完全一致 | I3 |
| 温状態再利用ループ（`single_subst`、`chain_glyphs`、`ligature_subst`、`mark_base`）、依存と CAPI 検査、および `sofel-bench --once` 43 項目 | 温確保 0 回、依存と CAPI 異常 0 件、HB 100% 一致 | I4 |

## トレードオフ

- `marks_fmt1` でアンカー形式 `3` の `ah[6..10] == [0; 4]` 判定と `anchor_fmt3` の非コールド化を行ったことで、`extra/arabic` 初回などアンカー形式 `3` を多く持つフォントの初回検証命令数は対 `adr0473-shape.tsv` 比で `-0.39%` から `-1.73%` 削減された一方、インライン化境界の変動により `Roboto-Regular` 初回（`+1.93%` 命令）および `Mplus1p-Regular` 初回（`+0.8%` 命令）が微増した。
- `advance_to_next_match<const USE_PRESENT: bool>` を `apply_forward` および `apply_string` で定数ジェネリック化したことで、`USE_PRESENT == false` 側と `USE_PRESENT == true` 側の 2 系統が展開されるが、各呼び出し経路の分岐と命令列が縮小し、`WARM` と `ALL` の双方でサイクル比と命令数比が純減した。

## 結果

`impl/adr0473`（`b4a0bc6e`、`scratch/adr0473-shape.tsv`）を基準とした最終 `fat` LTO 対計測（`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`、`shaping` 43 項目、計測時ロードアベレージ `6.93 7.56 10.69` → `7.20 7.59 10.59`、`scratch/adr0474-shape.tsv`）で次の結果を得た。
なお、同環境で再計測した `base-0473-fresh.tsv` との比較でも `ALL` `ins_delta=0.9936`（`cyc_delta=1.0070`、直前の同バイナリ計測 `c5b` では `cyc_delta=0.9987`、`ins_delta=0.9936`）、`WARM` `cyc_delta=0.9973`、`ins_delta=0.9883`、`COLD` `ins_delta=0.9991` となった。

- 全 43 項目幾何平均（対 `adr0473-shape.tsv`）: `cyc_delta=0.9975`（`-0.25%`）、`ins_delta=0.9939`（`-0.61%`）、対 HB 比 `cyc/HB = 0.3878 -> 0.3854`、`ins/HB = 0.3956 -> 0.3931`。
- 温状態 22 項目幾何平均（対 `adr0473-shape.tsv`）: `cyc_delta=0.9849`（`-1.51%`）、`ins_delta=0.9884`（`-1.16%`）、対 HB 比 `cyc/HB = 0.5078 -> 0.4963`（再び `0.50` 以下へ到達）、`ins/HB = 0.5270 -> 0.5208`。
- 初回（冷状態）21 項目幾何平均（対 `adr0473-shape.tsv`）: `cyc_delta=1.0109`（`+1.09%`、`Gulzar-Regular` `first shaping fa-words.txt` が命令数 `1.0002` のままサイクル `1.2016` へ振れた影響を含む）、`ins_delta=0.9996`（`-0.04%`）、対 HB 比 `cyc/HB = 0.2924 -> 0.2957`、`ins/HB = 0.2930 -> 0.2927`。
- `cyc/HB > 0.50` の件数は `19` 件（温 `10` 件、冷 `9` 件）から `19` 件（温 `10` 件、冷 `9` 件）であり、`0.50` 以下の跨ぎは発生しなかった。

| 対象 | 入力 | 基準命令数 → 試行命令数 | `cyc_delta` | `ins_delta` | 試行 `cyc/HB` | 試行 `ins/HB` |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `Roboto-Regular` | `shaping en-thelittleprince.txt` | `24,364,690 -> 24,265,288` | `1.0067` | `0.9959` | `0.3996` | `0.3678` |
| `Roboto-Regular` | `first shaping en-thelittleprince.txt` | `333,613 -> 336,521` | `1.0128` | `1.0087` | `0.4027` | `0.3576` |
| `Roboto-Regular` | `shaping en-words.txt` | `48,742,905 -> 48,351,148` | `0.9918` | `0.9920` | `0.4499` | `0.4788` |
| `Roboto-Regular` | `first shaping en-words.txt` | `116,217 -> 118,457` | `1.0614` | `1.0193` | `0.1585` | `0.1359` |
| `SourceSerifVariable-Roman` | `shaping react-dom.txt` | `348,030,268 -> 346,145,838` | `1.0702` | `0.9946` | `0.4461` | `0.3674` |
| `SourceSerifVariable-Roman` | `first shaping react-dom.txt` | `75,661 -> 75,154` | `1.0158` | `0.9933` | `0.3413` | `0.3104` |
| `NotoSansDevanagari-Regular` | `shaping hi-words.txt` | `161,905,509 -> 160,598,526` | `0.9988` | `0.9919` | `0.6914` | `0.7888` |
| `NotoSansDevanagari-Regular` | `first shaping hi-words.txt` | `203,365 -> 204,820` | `1.0081` | `1.0072` | `0.2803` | `0.3291` |
| `Amiri-Regular` | `shaping fa-thelittleprince.txt` | `210,773,941 -> 207,399,878` | `1.0136` | `0.9840` | `0.4221` | `0.5344` |
| `Amiri-Regular` | `first shaping fa-thelittleprince.txt` | `466,398 -> 467,875` | `1.0094` | `1.0032` | `0.7457` | `0.7106` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-thelittleprince.txt` | `493,597,231 -> 489,882,712` | `0.9644` | `0.9925` | `0.6386` | `0.8128` |
| `NotoNastaliqUrdu-Regular` | `first shaping fa-thelittleprince.txt` | `1,104,388 -> 1,105,625` | `1.0016` | `1.0011` | `0.0382` | `0.0548` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-words.txt` | `517,165,432 -> 506,082,911` | `0.9514` | `0.9786` | `0.6841` | `0.7557` |
| `NotoNastaliqUrdu-Regular` | `first shaping fa-words.txt` | `552,203 -> 553,360` | `1.0013` | `1.0021` | `0.0185` | `0.0276` |
| `Gulzar-Regular` | `shaping fa-thelittleprince.txt` | `3,855,214,105 -> 3,835,761,306` | `0.9531` | `0.9950` | `0.3344` | `0.2921` |
| `Gulzar-Regular` | `first shaping fa-thelittleprince.txt` | `11,557,828 -> 11,536,475` | `1.0107` | `0.9982` | `0.5897` | `0.4596` |
| `Gulzar-Regular` | `shaping fa-words.txt` | `2,412,152,743 -> 2,396,797,718` | `0.9687` | `0.9936` | `0.3180` | `0.2646` |
| `Gulzar-Regular` | `first shaping fa-words.txt` | `4,799,738 -> 4,800,756` | `1.2016` | `1.0002` | `0.2634` | `0.2181` |
| `NotoSansDuployan-Regular` | `shaping duployan.txt` | `6,588,499,921 -> 6,476,305,891` | `0.9690` | `0.9830` | `0.2237` | `0.2465` |
| `NotoSansDuployan-Regular` | `first shaping duployan.txt` | `70,053,297 -> 70,007,840` | `0.9774` | `0.9994` | `0.7375` | `0.7328` |
| `Mplus1p-Regular` | `shaping ja-runs.txt` | `107,173,887 -> 104,841,445` | `0.9930` | `0.9782` | `0.4734` | `0.5829` |
| `Mplus1p-Regular` | `first shaping ja-runs.txt` | `66,078 -> 66,603` | `1.0044` | `1.0079` | `0.2921` | `0.2540` |
| `Mplus1p-Regular` | `shaping ja-runs.txt TTB` | `123,504,387 -> 121,168,269` | `0.9720` | `0.9811` | `0.3985` | `0.5257` |
| `Mplus1p-Regular` | `first shaping ja-runs.txt TTB` | `62,282 -> 62,805` | `0.9994` | `1.0084` | `0.4955` | `0.4568` |
| `extra/arabic` | `shaping role-default-und` | `15,761 -> 15,669` | `0.9882` | `0.9942` | `0.8499` | `0.9362` |
| `extra/arabic` | `first shaping role-default-und` | `192,850 -> 189,516` | `0.9872` | `0.9827` | `0.6309` | `0.6769` |
| `extra/devanagari` | `shaping role-default-und` | `16,770 -> 16,572` | `1.0102` | `0.9882` | `0.8958` | `0.8559` |
| `extra/devanagari` | `first shaping role-default-und` | `486,524 -> 482,991` | `1.0098` | `0.9927` | `0.0333` | `0.0328` |
| `extra/khmer` | `shaping role-default-und` | `8,447 -> 8,338` | `0.9656` | `0.9871` | `0.7734` | `0.7757` |
| `extra/khmer` | `first shaping role-default-und` | `197,320 -> 195,602` | `0.9840` | `0.9913` | `0.5396` | `0.5839` |
| `extra/myanmar` | `shaping role-default-und` | `14,485 -> 14,201` | `0.9675` | `0.9804` | `0.7171` | `0.7842` |
| `extra/myanmar` | `first shaping role-default-und` | `354,376 -> 351,937` | `0.9837` | `0.9931` | `0.4415` | `0.4377` |
| `extra/balinese` | `shaping role-default-und` | `12,827 -> 12,747` | `0.9571` | `0.9938` | `0.1541` | `0.1630` |
| `extra/balinese` | `first shaping role-default-und` | `438,958 -> 439,518` | `0.9961` | `1.0013` | `0.6755` | `0.6584` |
| `extra/hebrew` | `shaping role-default-und` | `11,947 -> 12,020` | `0.9935` | `1.0061` | `0.7791` | `0.8271` |
| `extra/hebrew` | `first shaping role-default-und` | `86,731 -> 85,693` | `0.9851` | `0.9880` | `0.5907` | `0.5892` |
| `extra/source-serif` | `shaping role-default-und` | `5,475 -> 5,410` | `0.9869` | `0.9881` | `0.6422` | `0.6808` |
| `extra/source-serif` | `first shaping role-default-und` | `163,017 -> 162,380` | `0.9912` | `0.9961` | `0.5258` | `0.4762` |
| `extra/source-han` | `shaping role-default-und TTB` | `2,306 -> 2,253` | `0.9760` | `0.9770` | `0.4501` | `0.5226` |
| `extra/source-han` | `first shaping role-default-und TTB` | `281,648 -> 281,881` | `0.9987` | `1.0008` | `0.6982` | `0.6423` |
| `extra/amstelvar` | `shaping role-default-und` | `4,106 -> 4,008` | `0.9897` | `0.9761` | `0.6961` | `0.7349` |
| `extra/amstelvar` | `first shaping role-default-und` | `31,652 -> 31,595` | `1.0090` | `0.9982` | `0.1977` | `0.2035` |
| `SourceSerifVariable-Roman` | `shaping react-dom.txt wght=500` | `379,440,373 -> 377,151,889` | `0.9882` | `0.9940` | `0.4326` | `0.3481` |

## テスト設計

1. 単体テスト [`adr0474_i1_marks_fmt1_local_rem_writes_back_on_ok_and_err`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L1014-L1080) と統合テスト [`adr0474_i1_marks_fmt1_anchor_fmt3_devices_and_non_1_to_3_formats`](../../crates/sofel-read/tests/adr0474_sanitizer.rs#L63-L163) で、`marks_fmt1` と `anchor_fmt3_devices` の `[0; 4]`、形式 `1` および `3` と非 `1..=3`（`0x8000`、`4`）の `Device`、短縮または境界外デバイス、行途中および `second_off` 行列での予算枯渇、ならびに `Ok` と `Err` 両経路での `budget.0 = rem` 書戻しを検証する（I1）。なお、両テストは `marks_fmt1` から `anchor_fmt3_devices` を直接通るため `anchor_fmt3` 経由の呼び出し、`Device` 形式 `2`、および `y_device` 失敗経路は同テストに含まれない。
2. 統合テスト [`adr0474_i2_apply_by_rules_side_scan_and_deferred_rule_bytes`](../../crates/sofel-shape/tests/adr0474_fast_paths.rs#L154-L252) で、`apply_by_rules`（`list.len <= 16` の `need_next`、両側指定、`props == 0`、`IGNORE_MARKS` かつ `ZWNJ` 混在下）と `apply_one_unit` 各種規則が `ShapePlan::with_eager_lookups()` と一致することを検証する（I2）。
   なお、`need_prev && !need_next` 単独の規則リストおよび `UnitKind::ChainRulePacked` は同テストの合成小規則表では発動しない。
3. 統合テスト [`adr0474_i3_deferred_em_fscale_xy_and_advance_use_present_match_eager`](../../crates/sofel-shape/tests/adr0474_fast_paths.rs#L255-L391) で、非既定 `unitsPerEm = 2048` かつ非等方 `Scale` 下の `Anchor` 形式 `1` から `3`（`Device` 形式 `1` と `3` を含む）、`USE_PRESENT = false`（短文字列温 `GSUB`、冷 `MultipleSubst` 伸長）、および `USE_PRESENT = true`（長文字列温 `GSUB` と `GPOS`）が `ShapePlan::with_eager_lookups()` と一致することを検証する（I3）。
4. 割り当て計測テスト [`adr0474_i4_warm_reused_buffer_zero_alloc`](../../crates/sofel-shape/tests/adr0474_zero_alloc.rs#L69-L153)（`single_subst`、`chain_glyphs`、`ligature_subst`、`mark_base` をカバー）と `sofel-bench --once --filter "shaping" --testdata target/testdata` で、温状態再利用バッファでのゼロ割り当てと実フォント全 43 項目の HB 100% 一致を検証する（I4）。

## 受けいれ条件

- A1: テスト設計の単体テストおよび統合テストを含む `cargo +1.99 test -p sofel-read -p sofel-shape` と `cargo +1.99 clippy -p sofel-read -p sofel-shape --all-targets -- -D warnings` が失敗および警告ゼロで通過すること。
- A2: `sofel-bench --once --filter "shaping" --testdata target/testdata` が終了コード 0（HB 100% 一致）で通過すること。
- A3: `scratch/adr0473-shape.tsv` に対する `fat` LTO 対計測（`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`）で `ALL` と `WARM` の幾何平均が `cyc_delta < 1.0000` かつ `ins_delta < 1.0000` であり、`COLD` の命令数比が `ins_delta <= 1.0000` であること。
- A4: `cargo +1.99 fmt --check`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`（`2428`）、および `adr-guard`（`check-status`、`check-numbers`、`links`）がすべて通過すること。

## 参考文献

- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0059: シェーピングで破損したレイアウト表を扱う規則を HarfBuzz に合わせ、検証時に結果を報告する](0059-layout-sanitizer-diagnostics.md)
- [ADR 0464: 冷経路 `LazyLayoutCache` 確保と GDEF 展開の遅延、単一走査 `FontTables`、および単一走査 `EXTENSION` 検証](0464-cold-gdef-deferral-single-pass-font-tables-and-extension-sanitize.md)
- [ADR 0469: ルール探索とマークアタッチメントの遅延マークセット事前構築と短期実行仮説の検証](0469-lazy-mark-set-prepare-for-rules-and-marks.md)
- [ADR 0472: 温状態短文字列、`GPOS` 長さ 1 判定、および文脈隣接走査の高速化](0472-warm-short-run-gpos-len1-digest-and-neighbor-fast-paths.md)
- [ADR 0473: 冷多サブテーブル適用維持、検証内側ループと `Budget` 集約、および `MapBuilder` 二方向走査合流](0473-cold-multi-subtable-sanitizer-budget-and-map-merge.md)
