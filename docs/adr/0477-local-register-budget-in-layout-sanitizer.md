# ADR 0477: レイアウト検証の局所レジスタ `rem` 貫通および計画遅延候補の選別

Status: accepted-pending

## 文脈

[ADR 0476](0476-cold-u32-u128-handoff-backward-window-and-cold-chain-rules.md) の導入後、`sofel-bench` の `shaping` 43 項目において対 HarfBuzz（以下 HB）サイクル比 `0.50` を超える冷状態（初回整形）項目は 7 件残っていた。
具体的には `extra/source-serif`（`0.5298`、`162,081` 命令）、`extra/khmer`（`0.5496`、`195,468` 命令）、`extra/hebrew`（`0.5931`、`85,965` 命令）、`extra/arabic`（`0.6374`、`189,400` 命令）、`extra/balinese`（`0.6821`、`439,208` 命令）、`extra/source-han TTB`（`0.7081`、`281,574` 命令）、および `Amiri-Regular`（`0.7539`、`467,007` 命令）が対象である。

これら 7 項目の共通経路には、レイアウト受理検証（`sofel-read::layout::sanitize`）、シェーピング計画構築（`ShapePlan::new_from_layout` および `MapBuilder::compile`）、ならびにフォント初期化（`FontTables::collect`）の 3 領域にまたがる固定費候補が存在した。
[ADR 0474](0474-anchor-fmt3-rem-rules-side-scan-and-deferred-font-float-scale.md) では `marks_fmt1` 内の予算残量だけを局所 `usize` 変数 `rem` へ移したが、`inspect`、`lookup_bytes`、`subtable_body`、`visit_sets`、`single_coverage_budget`、`covers`、`context_body`、`chain_body`、ならびに `lists.rs` 全体には `&mut Budget` 経由の間接参照と `saturating_sub` の飽和減算列が残っていた。

本 ADR は、`sofel-read`、`sofel-font`、および `sofel-shape` の `#![no_std]` 維持（`extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、`Font` と `ShapePlan` への内部可変性禁止（[ADR 0003](0003-crate-layers.md)）、[ADR 0059](0059-layout-sanitizer-diagnostics.md) と [ADR 0464](0464-cold-gdef-deferral-single-pass-font-tables-and-extension-sanitize.md) の検証受理と `EXTENSION` 不一致時の予算復元規約、温状態再利用バッファでのゼロ割り当て契約、ならびに HB 出力との完全一致を保ったまま、これら 4 候補を実測で選別し勝者のみを採用する設計を定める。

## 調査した事項

以下の `cyc_delta` と `ins_delta` は各試行を `a67cf0a1`（[ADR 0476](0476-cold-u32-u128-handoff-backward-window-and-cold-chain-rules.md)）または直前試行で割ったサイクル比と命令数比であり、`1.0000` 未満が改善を表す。
全試行は `fat` LTO（`CARGO_INCREMENTAL=0`、`RUSTUP_TOOLCHAIN=1.99`、`CARGO_PROFILE_RELEASE_LTO=fat`、`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`、`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`）で `shaping` 43 項目を段階的に対計測した。
初期基準には `a67cf0a1` に同時計測パッチのみを当てた `sofel-bench-0476-paired` の実行結果 `base-0476.tsv`（ロードアベレージ `4.94 4.63 4.67` から `5.98 4.92 4.77`）を用い、最終確定値には同時再計測した `base-0476-fresh.tsv`（ロードアベレージ `20.35 35.06 56.26` から `19.78 32.21 53.64`）を用いた。

| 試行 | 比較対象 | 内容 | 採否 | `ALL cyc` | `ALL ins` | `WARM cyc` | `WARM ins` | `COLD cyc` | `COLD ins` | ロードアベレージ（前後） |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| E1 | 対 `base-0476` | `rem: &mut usize` 貫通、`covers` ほか `#[inline]` 付与、および `lookup_bytes` ラッパ | 不採用（E1c へ置換） | `0.9950` | `0.9989` | `0.9954` | `1.0000` | `0.9947` | `0.9977` | `8.55 6.23 5.31` → `7.52 6.22 5.34` |
| E1b | 対 `base-0476` | E1 から `#[inline]` 過剰展開を除去（中間ラッパ残存） | 不採用（E1c へ置換） | `1.0105` | `0.9992` | `1.0182` | `1.0004` | `1.0026` | `0.9979` | `28.83 13.38 8.16` → `63.45 24.23 12.43` |
| E1c | 対 `base-0476-fresh` | `inspect` と `scripts` と `features` 入口の局所 `rem` 保持と中間ラッパ除去、分岐型 `take_rem` | 採用 | `0.9942` | `0.9958` | `0.9987` | `1.0000` | `0.9894` | `0.9914` | `19.82 39.29 59.59` → `19.25 35.09 56.40` |
| E2 | 対 `e1c` | `Map::lookup_bits` を廃止し `LazyLayoutCache` へ遅延構築を移設 | 不採用（破棄） | `1.0055` | `1.0017` | `1.0187` | `1.0085` | `0.9919` | `0.9947` | `124.15 127.59 81.54` → `77.43 113.44 79.12` |
| E3 | 対 `e1c` | `FontTables::collect` へ AAT 9 表を集約し `AatTables::collect` の再走査を除去 | 不採用（破棄） | `1.0072` | `1.0007` | `1.0096` | `1.0006` | `1.0046` | `1.0007` | `102.87 99.79 84.54` → `61.92 89.16 82.14` |
| E4 | 対 `e1c` | `MapBuilder::feature_infos` を `[FeatureInfo; 40]` スタック配列化し `Metrics::dual_parsed` 早期返却追加 | 不採用（破棄） | `1.0225` | `1.0060` | `1.0284` | `1.0005` | `1.0164` | `1.0119` | `23.76 59.09 71.13` → `21.49 50.88 67.07` |

各試行の判断根拠は次のとおりである。

1. **E1 と E1b（置換）ならびに E1c（採用）**: E1 と E1b では `lookup_bytes` や `subtable_body` ごとに `*budget_rem` を局所変数へコピーし直していたため、小さなサブテーブルごとにスタック退避と再読込が増え、`Amiri-Regular` や `extra/balinese` で命令数が微増した。
   これらの中間コピーを廃し、[`inspect`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L778-L807)、[`scripts`](../../crates/sofel-read/src/layout/sanitize/lists.rs#L49-L69)、および [`features`](../../crates/sofel-read/src/layout/sanitize/lists.rs#L109-L117) の入口で `let mut rem = budget.0` を作り終了時に必ず `budget.0 = rem` を書き戻す形（E1c）へ整理した結果、`WARM` 命令比 `1.0000` を保ったまま `COLD` 命令比 `0.9914`（`-0.86%`）および `COLD` サイクル比 `0.9894`（`-1.06%`）へ改善し、21 件すべての初回整形項目で命令数を削減した。
   特に `extra/source-han TTB` は `281,574 -> 269,058` 命令（`ins_delta = 0.9555`、`cyc/HB = 0.7081 -> 0.6389`）となり、`extra/khmer` は `0.5496 -> 0.5359` `cyc/HB`、`Amiri-Regular` は `0.7539 -> 0.7488` `cyc/HB` へ改善した。
2. **E2（不採用）**: `lookup_bits` を `Map` から `LazyLayoutCache` へ移すと、冷状態命令比は対 E1c で `0.9947`（`-0.53%`）改善したものの、`ShapePlan`（不変参照）と `Buffer`（可変参照）の分割借用が崩れる。
   その結果、温状態最頻ループの `apply_present_inner` がステージおよびワードごとに `c.buffer.lazy_cache` からビット列を再取得する羽目になり、45,245 行を処理する `Mplus1p-Regular` `ja-runs.txt TTB` が `+9.55%`（`+11.57M` 命令）、同 LTR が `+3.35%`（`+3.51M` 命令）、`SourceSerifVariable-Roman` が `+0.83%`（`+2.88M` 命令）悪化し、`WARM` 命令平均が `1.0085`、`ALL` 命令平均が `1.0017` へ後退したため破棄した。
3. **E3（不採用）**: `FontTables::collect` に AAT 9 表（`morx`、`mort`、`ltag`、`feat`、`kerx`、`ankr`、`kern`、`trak`、`STAT`）を加えると `Font<'a>`（`Copy` 値）が `144` バイト肥大化し、[`Font::open`](../../crates/sofel-font/src/lib.rs#L814-L970) と `Font::with_shaping_tables` の値移動負荷および `FontTables::collect` 分岐数が増えた。
   結果として `Roboto-Regular` の初回整形が `+1.51%`、`NotoSansDevanagari-Regular` が `+0.78%` 悪化し、`COLD` 命令比も対 E1c で `1.0007`、`COLD cyc/HB` 比も後退したため破棄した。
4. **E4（不採用）**: `MapBuilder::feature_infos` を `40` 要素（`1,600` バイト）のスタック配列へ置くと、`MapBuilder::new`、[`Planner` 生成箇所](../../crates/sofel-shape/src/plan.rs#L639-L645)、および `MapBuilder::compile` の間で `1,600` バイトのゼロ初期化と値渡しが毎回発生し、さらに `add_feature` ごとにスピル分岐が増えた。
   その結果、全 21 件の冷状態項目が軒並み悪化（`extra/amstelvar +4.74%`、`SourceSerifVariable +2.73%`、`Mplus1p +2.38%`、`COLD` 命令比 `1.0119`）したため破棄した。

## 実装すること

以下の行番号は本 ADR 適用後のソースツリーを指す。

### 1. `sofel-read` レイアウト検証への `rem: &mut usize` 貫通と `take_rem` 分岐化（E1c）

[`children.rs`](../../crates/sofel-read/src/layout/sanitize/children.rs#L13-L27) の [`Budget::take`](../../crates/sofel-read/src/layout/sanitize/children.rs#L13-L16) を補助関数 [`take_rem`](../../crates/sofel-read/src/layout/sanitize/children.rs#L19-L27) へ集約する。
`take_rem` は `*rem > n` のとき `*rem = rem.wrapping_sub(n)` で `true` を返し、それ以外では `*rem = 0` で `false` を返すため、従来の `saturating_sub(n)` と `> 0` の 2 段比較と同じ境界動作を保ちつつ分岐予測しやすい命令列を生成する。

[`children.rs`](../../crates/sofel-read/src/layout/sanitize/children.rs#L68-L398) の [`covers`](../../crates/sofel-read/src/layout/sanitize/children.rs#L68-L82)、[`visit_sets`](../../crates/sofel-read/src/layout/sanitize/children.rs#L84-L147)、[`single_coverage_budget`](../../crates/sofel-read/src/layout/sanitize/children.rs#L190-L264)、[`context_body`](../../crates/sofel-read/src/layout/sanitize/children.rs#L266-L325)、および [`chain_body`](../../crates/sofel-read/src/layout/sanitize/children.rs#L327-L398) の引数を `&mut Budget` から `rem: &mut usize` へ改め、内部で `take_rem` を使う。
`covers`、`visit_sets`、`single_coverage_budget` では入口で `let mut local = *rem` へ取り込み、成功時と失敗時の双方で戻り直前に `*rem = local` を書き戻す。

[`lists.rs`](../../crates/sofel-read/src/layout/sanitize/lists.rs#L36-L117) の [`scripts`](../../crates/sofel-read/src/layout/sanitize/lists.rs#L49-L69) と [`features`](../../crates/sofel-read/src/layout/sanitize/lists.rs#L109-L117) も同様に入口で `let mut rem = budget.0` を作り、内部補助関数 `take_array`、`lang_sys`、`feature_rem` へ `&mut rem` を通して終了時に `budget.0 = rem` を書き戻す。

[`lookups.rs`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L127-L972) では [`inspect`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L778-L807) の入口で `let mut rem = budget.0` を作り、`lookup_bytes`、`subtable_body`、`marks`、`marks_fmt1`、`anchor_fmt3`、`anchor` へ `&mut rem` を中間コピーなしでそのまま通す。
`inspect` は末尾で正常完了と失敗の双方について `budget.0 = rem` を書き戻し、[`lookup_bytes`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L670-L772) 内の `EXTENSION` 不一致時は従来どおり `let saved = *rem` へ巻き戻す（[ADR 0464](0464-cold-gdef-deferral-single-pass-font-tables-and-extension-sanitize.md)）。

## 実装しないこと

- E2（`lookup_bits` の `LazyLayoutCache` 移設）は温状態の分割借用を壊し `WARM` 命令比 `+0.85%`（`Mplus1p-Regular TTB +9.55%`）を招くため実装しない。
- E3（`FontTables` への AAT 9 表統合）は `Font` サイズ `+144` バイト化により `COLD` 命令比を悪化させるため実装しない。
- E4（`MapBuilder::feature_infos` の `[FeatureInfo; 40]` スタック配列化と `Metrics::dual_parsed` 早期返却）は `1,600` バイト値渡しにより `COLD` 命令比 `+1.19%` を招くため実装しない。
- E1 と E1b の過剰な `#[inline]` 付与および中間ラッパのコピー書き戻しは採用しない。

## 不変条件

- I1: `take_rem` が `*rem > n` で `rem.wrapping_sub(n)` を保持して `true` を返し `*rem <= n` で `0` へ飽和して `false` を返すこと、ならびに `lookup_bytes` が `EXTENSION` の型不一致および不正形式時に先行サブテーブルの消費分を含めて `budget.0` を `saved` へ復元し、同一型での後続失敗時は復元しないこと。
- I2: `subtable_body` が `GPOS` `SINGLE` 形式 `2`（`single_coverage_budget` と `covers`）および `GSUB` `CONTEXT` 形式 `1`（`visit_sets` と `context_body`）の正常完了、失敗途中終了、および残量ちょうど枯渇の全条件で `rem` へ正確な残量を書き戻すこと。
- I3: `assess` が `GSUB` `CONTEXT` 形式 `1`、`ChainContext` 形式 `3` の範囲外オフセット、バージョン `1.2` で狭小 `LookupList` が `EXTENSION` 不一致を起こし復元済み予算で広幅 `LookupList` へフォールバックする入力、`LookupList` 繰返し参照による予算枯渇、ならびに `GPOS` `SINGLE` 形式 `1` について従来の受理判定と一致すること。
- I4: `sofel-read`、`sofel-font`、および `sofel-shape` の `#![no_std]` 性（`extern crate alloc`）、`#![forbid(unsafe_code)]`、公開 CAPI カバレッジ（`2428` 件）、および `sofel-bench --once --filter "shaping"` 全 43 項目の HB 100% 一致を維持する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `take_rem` の残量境界および `EXTENSION` 型不一致と同一型エラーを含む `LookupList` | 型不一致で `saved` へ復元し同一型エラーでは消費を保持 | I1 |
| `GPOS` `SINGLE` 形式 `2` と `GSUB` `CONTEXT` 形式 `1` の成功、失敗、および枯渇境界 | `rem` に正確な減算残量または `0` を書き戻す | I2 |
| `GSUB` 文脈、破損連鎖、バージョン `1.2` `EXTENSION` 復元、繰返し枯渇、および `GPOS` 単一表 | 従来と同じ `Admission` を返す | I3 |
| `check-deps.sh`、`check-capi.sh`、および `sofel-bench --once --filter "shaping"` | 依存違反 0 件、CAPI `2428` 件維持、HB 43 項目 100% 一致 | I4 |

## トレードオフ

- `sofel-read` のレイアウト検証のみで冷状態 21 項目の全件で命令数を減らし（`COLD` 幾何平均 `-0.86%`）、`extra/source-han TTB` を `-4.45%` 削減できた一方、冷状態 `cyc/HB > 0.50` の残存 7 件（`extra/source-serif` `0.5257`、`extra/khmer` `0.5359`、`extra/hebrew` `0.5850`、`extra/arabic` `0.6334`、`extra/source-han TTB` `0.6389`、`extra/balinese` `0.6788`、`Amiri-Regular` `0.7488`）はいずれも `0.50` 以下へは反転せず、総計 17 件（温状態 10 件、冷状態 7 件）が `0.50` 超として残る。
- これら 7 項目の大半の残差は `Font::new` と `ShapePlan::new` と初回単発シェーピング本体にあるため、計画共有不可の単発呼び出しの根本削減は後続 ADR で扱う。

## 結果

`a67cf0a1`（`sofel-bench-0476-paired`、同時計測 `base-0476-fresh.tsv`）を基準とした最終 `fat` LTO 対計測（`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`、`shaping` 43 項目、計測時ロードアベレージ 試行側 `19.82 39.29 59.59` → `19.25 35.09 56.40`、基準側 `20.35 35.06 56.26` → `19.78 32.21 53.64`、`scratch/adr0477-shape.tsv`）で次の結果を得た。

- 全 43 項目幾何平均: `cyc_delta=0.9942`（`-0.58%`）、`ins_delta=0.9958`（`-0.42%`）、下表の対 HB 比 `cyc/HB = 0.3631 -> 0.3619`、`ins/HB = 0.3718 -> 0.3700`。
- 温状態 22 項目幾何平均: `cyc_delta=0.9987`（`-0.13%`）、`ins_delta=1.0000`（`0.00%`）、下表の対 HB 比 `cyc/HB = 0.4675 -> 0.4696`（基準と試行で参照 HB 側の負荷変動を含むため、`cyc_delta` 基準では微減）、`ins/HB = 0.4824 -> 0.4823`。
- 初回（冷状態）21 項目幾何平均: `cyc_delta=0.9894`（`-1.06%`）、`ins_delta=0.9914`（`-0.86%`）、下表の対 HB 比 `cyc/HB = 0.2786 -> 0.2754`、`ins/HB = 0.2831 -> 0.2803`。
- `cyc/HB <= 0.50` への新規反転は `0` 件であり、`cyc/HB > 0.50` 残存は `17` 件である。

| 対象 | 入力 | 基準 `cyc/HB` | 試行 `cyc/HB` | `cyc_delta` | 基準 `ins/HB` | 試行 `ins/HB` | `ins_delta` |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `Roboto-Regular` | `shaping en-thelittleprince.txt` | `0.4006` | `0.4019` | `1.0011` | `0.3680` | `0.3680` | `1.0000` |
| `Roboto-Regular` | `first shaping en-thelittleprince.txt` | `0.4004` | `0.3997` | `1.0046` | `0.3582` | `0.3561` | `0.9972` |
| `Roboto-Regular` | `shaping en-words.txt` | `0.4639` | `0.4421` | `1.0034` | `0.4789` | `0.4789` | `1.0000` |
| `Roboto-Regular` | `first shaping en-words.txt` | `0.1584` | `0.1560` | `0.9931` | `0.1366` | `0.1355` | `0.9934` |
| `SourceSerifVariable-Roman` | `shaping react-dom.txt` | `0.4415` | `0.4392` | `0.9990` | `0.3672` | `0.3673` | `1.0003` |
| `SourceSerifVariable-Roman` | `first shaping react-dom.txt` | `0.3440` | `0.3386` | `0.9877` | `0.3108` | `0.3079` | `0.9912` |
| `NotoSansDevanagari-Regular` | `shaping hi-words.txt` | `0.7142` | `0.7073` | `0.9951` | `0.7912` | `0.7901` | `0.9987` |
| `NotoSansDevanagari-Regular` | `first shaping hi-words.txt` | `0.2804` | `0.2778` | `0.9928` | `0.3273` | `0.3256` | `0.9935` |
| `Amiri-Regular` | `shaping fa-thelittleprince.txt` | `0.4251` | `0.4071` | `1.0252` | `0.5335` | `0.5321` | `1.0005` |
| `Amiri-Regular` | `first shaping fa-thelittleprince.txt` | `0.7539` | `0.7488` | `1.0095` | `0.7103` | `0.7057` | `0.9945` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-thelittleprince.txt` | `0.6943` | `0.7115` | `1.0610` | `0.7861` | `0.7848` | `1.0000` |
| `NotoNastaliqUrdu-Regular` | `first shaping fa-thelittleprince.txt` | `0.0337` | `0.0336` | `0.9829` | `0.0483` | `0.0478` | `0.9897` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-words.txt` | `0.6807` | `0.6856` | `0.9967` | `0.7239` | `0.7242` | `0.9999` |
| `NotoNastaliqUrdu-Regular` | `first shaping fa-words.txt` | `0.0183` | `0.0184` | `0.9952` | `0.0275` | `0.0270` | `0.9812` |
| `Gulzar-Regular` | `shaping fa-thelittleprince.txt` | `0.1680` | `0.1667` | `1.0234` | `0.1379` | `0.1381` | `1.0018` |
| `Gulzar-Regular` | `first shaping fa-thelittleprince.txt` | `0.4824` | `0.4865` | `1.0262` | `0.4085` | `0.4056` | `0.9930` |
| `Gulzar-Regular` | `shaping fa-words.txt` | `0.1668` | `0.1609` | `0.9897` | `0.1131` | `0.1130` | `0.9999` |
| `Gulzar-Regular` | `first shaping fa-words.txt` | `0.2165` | `0.2161` | `0.9874` | `0.2180` | `0.2148` | `0.9851` |
| `NotoSansDuployan-Regular` | `shaping duployan.txt` | `0.2417` | `0.2369` | `0.9716` | `0.2565` | `0.2565` | `0.9990` |
| `NotoSansDuployan-Regular` | `first shaping duployan.txt` | `0.4915` | `0.4808` | `0.9653` | `0.4589` | `0.4585` | `0.9990` |
| `Mplus1p-Regular` | `shaping ja-runs.txt` | `0.4742` | `0.4819` | `0.9270` | `0.5833` | `0.5830` | `0.9980` |
| `Mplus1p-Regular` | `first shaping ja-runs.txt` | `0.2897` | `0.2905` | `0.9865` | `0.2536` | `0.2526` | `0.9960` |
| `Mplus1p-Regular` | `shaping ja-runs.txt TTB` | `0.4028` | `0.4250` | `0.9878` | `0.5256` | `0.5258` | `1.0000` |
| `Mplus1p-Regular` | `first shaping ja-runs.txt TTB` | `0.4900` | `0.4870` | `0.9938` | `0.4558` | `0.4537` | `0.9973` |
| `extra/arabic` | `shaping role-default-und` | `0.8344` | `0.8439` | `1.0054` | `0.9362` | `0.9362` | `1.0000` |
| `extra/arabic` | `first shaping role-default-und` | `0.6374` | `0.6334` | `0.9988` | `0.6814` | `0.6765` | `0.9956` |
| `extra/devanagari` | `shaping role-default-und` | `0.8895` | `0.9067` | `0.9916` | `0.8539` | `0.8539` | `1.0000` |
| `extra/devanagari` | `first shaping role-default-und` | `0.0237` | `0.0237` | `0.9955` | `0.0328` | `0.0325` | `0.9907` |
| `extra/khmer` | `shaping role-default-und` | `0.7729` | `0.7783` | `0.9719` | `0.7739` | `0.7739` | `1.0000` |
| `extra/khmer` | `first shaping role-default-und` | `0.5496` | `0.5359` | `0.9674` | `0.5835` | `0.5773` | `0.9923` |
| `extra/myanmar` | `shaping role-default-und` | `0.7083` | `0.7232` | `0.9971` | `0.7754` | `0.7754` | `1.0000` |
| `extra/myanmar` | `first shaping role-default-und` | `0.4263` | `0.4199` | `0.9827` | `0.4372` | `0.4337` | `0.9934` |
| `extra/balinese` | `shaping role-default-und` | `0.1526` | `0.1538` | `0.9956` | `0.1589` | `0.1588` | `0.9994` |
| `extra/balinese` | `first shaping role-default-und` | `0.6821` | `0.6788` | `0.9850` | `0.6596` | `0.6524` | `0.9908` |
| `extra/hebrew` | `shaping role-default-und` | `0.7786` | `0.7707` | `0.9985` | `0.8271` | `0.8271` | `1.0000` |
| `extra/hebrew` | `first shaping role-default-und` | `0.5931` | `0.5850` | `0.9990` | `0.5920` | `0.5868` | `0.9956` |
| `extra/source-serif` | `shaping role-default-und` | `0.6540` | `0.6580` | `1.0011` | `0.6784` | `0.6785` | `1.0002` |
| `extra/source-serif` | `first shaping role-default-und` | `0.5298` | `0.5257` | `1.0069` | `0.4774` | `0.4752` | `0.9975` |
| `extra/source-han` | `shaping role-default-und TTB` | `0.3926` | `0.4355` | `1.0214` | `0.5226` | `0.5226` | `1.0000` |
| `extra/source-han` | `first shaping role-default-und TTB` | `0.7081` | `0.6389` | `0.9312` | `0.6425` | `0.6136` | `0.9555` |
| `extra/amstelvar` | `shaping role-default-und` | `0.6918` | `0.6881` | `1.0030` | `0.7316` | `0.7316` | `1.0003` |
| `extra/amstelvar` | `first shaping role-default-und` | `0.1992` | `0.1986` | `0.9903` | `0.2036` | `0.2029` | `0.9972` |
| `SourceSerifVariable-Roman` | `shaping react-dom.txt wght=500` | `0.4165` | `0.4170` | `1.0118` | `0.3476` | `0.3480` | `1.0010` |

## テスト設計

1. 単体テスト [`adr0477_i1_take_rem_and_extension_mismatch_budget_restore`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L1103-L1176) で、`take_rem` の残量境界動作（`n == 0` および `usize::MAX` 境界は未収録）、`EXTENSION` 型不一致時の先行サブテーブル消費を含めた `saved` 復元、先行サブテーブル失敗と後続 `EXTENSION` 型不一致が重なる場合の復元、および同一型後続エラー時に先行消費を維持する挙動を検証する（I1）。
2. 単体テスト [`adr0477_i2_subtable_rem_writeback_on_ok_and_exhaust`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L1179-L1241) で、`GPOS` `SINGLE` 形式 `2`（`take_rem` と `coverage_rem` を経由）の正常減算とちょうど枯渇（`0`）、および `GSUB` `CONTEXT` 形式 `1`（`visit_sets` と `context_body` を経由）のエラー途中減算と正常完了時の `rem` 書き戻しを検証する（I2）。`single_coverage_budget` と `covers` は同テストで直接経由しない。
3. 統合テスト [`adr0477_i3_context_chain_and_extension_restore_admission_parity`](../../crates/sofel-read/tests/adr0477_sanitizer.rs#L35-L168) で、`GSUB` 文脈形式 `1`、範囲外先読みを持つ連鎖文脈形式 `3`、バージョン `1.2` で狭小 `LookupList` の `EXTENSION` 不一致後に広幅 `LookupList` が受理される入力（予算余裕が大きく `*rem = saved` 復元の有無だけでは結果が変わらない）、`LookupList` 繰返し参照による予算枯渇、ならびに `GSUB` `SingleSubst` 形式 `1` の受理と切り詰め拒否を検証する（I3）。
4. `sh scripts/check-deps.sh`、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `sofel-bench --once --filter "shaping" --testdata target/testdata` で依存向き、公開 CAPI、および実フォント 43 項目の HB 100% 一致を検証する（I4）。

## 受けいれ条件

- A1: `adr0477` の単体および統合テストを含む `cargo +1.99 test -p sofel-read -p sofel-font -p sofel-shape` と `cargo +1.99 clippy -p sofel-read -p sofel-font -p sofel-shape --all-targets -- -D warnings` が失敗および警告ゼロで通過すること。
- A2: `sofel-bench --once --filter "shaping" --testdata target/testdata` が終了コード 0（HB 100% 一致）で通過すること。
- A3: `fat` LTO 対計測（`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`）で `ALL` と `WARM` と `COLD` の幾何平均が `cyc_delta < 1.0000` かつ `ins_delta <= 1.0000` となること。
- A4: `cargo +1.99 fmt --check`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`（`2428`）、および `adr-guard`（`check-status`、`check-numbers`、`links`）がすべて通過すること。

## 参考文献

- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0059: シェーピングで破損したレイアウト表を扱う規則を HarfBuzz に合わせ、検証時に結果を報告する](0059-layout-sanitizer-diagnostics.md)
- [ADR 0426: 短尺初回シェーピングの作業領域再利用、飽和ダイジェスト早期終了、および表受理検証の軽量化](0426-streamline-cold-shaping-scratch-and-sanitize.md)
- [ADR 0438: 表受理検証のカバレッジ参照メモ化および冷間シェーピングの直接適用拡張](0438-deduplicate-cold-shaping-and-sanitize-lookups.md)
- [ADR 0447: 適用経路分岐、スキップ反復子、および冷間カバレッジ探索の軽量化](0447-streamline-present-dispatch-skip-iters-and-cold-coverage.md)
- [ADR 0464: 冷経路 `LazyLayoutCache` 確保と GDEF 展開の遅延、単一走査 `FontTables`、および単一走査 `EXTENSION` 検証](0464-cold-gdef-deferral-single-pass-font-tables-and-extension-sanitize.md)
- [ADR 0467: Font::open 未使用テーブルの遅延構築および ShapePlan::new 速径路の統合](0467-defer-unused-font-open-tables-and-shape-plan-fast-paths.md)
- [ADR 0473: 冷多サブテーブル適用維持、検証内側ループと `Budget` 集約、および `MapBuilder` 二方向走査合流](0473-cold-multi-subtable-sanitizer-budget-and-map-merge.md)
- [ADR 0474: `anchor_fmt3` 温化と `marks_fmt1` 予算局所化、ルール隣接走査融合、および浮動小数スケールと `advance` 分岐遅延](0474-anchor-fmt3-rem-rules-side-scan-and-deferred-font-float-scale.md)
- [ADR 0475: `ChainRulePacked` 位置別クラスキャッシュ直評価と `apply_by_rules` 遅延隣接走査](0475-direct-chain-rule-packed-evaluator-and-lazy-side-scan.md)
- [ADR 0476: 冷状態 `u32 -> u128` 引き継ぎ、逆連鎖単一ウィンドウ共有、および冷文脈規則列の事前解決](0476-cold-u32-u128-handoff-backward-window-and-cold-chain-rules.md)
