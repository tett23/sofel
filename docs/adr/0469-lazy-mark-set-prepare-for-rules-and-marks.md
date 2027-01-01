# ADR 0469: ルール探索とマークアタッチメントの遅延マークセット事前構築と短期実行仮説の検証

Status: accepted-pending

## 文脈

[ADR 0468](0468-short-run-direct-digest-and-would-subst-memo.md) の導入により、短文シェーピングの命令数およびサイクル数は大幅に削減されたが、HarfBuzz に対する相対比が 0.50 を超えて残るベンチマーク項目はすべて `shaping` および `first shaping` に集中している。
特に `extra/arabic` (`16,541` insns, `ins/HB = 0.9883`)、`extra/devanagari` (`17,553` insns)、`extra/myanmar` (`15,099` insns)、`extra/balinese` (`13,384` insns)、`extra/hebrew` (`12,271` insns)、`extra/khmer` (`8,867` insns)、`extra/source-serif` (`5,664` insns)、`extra/amstelvar` (`4,261` insns) が主要な改善対象として残っていた。

本 ADR では、まず [ADR 0468](0468-short-run-direct-digest-and-would-subst-memo.md) で保留されていた短文ディスパッチ拡張（S1〜S3）およびデータ構造の局所最適化をペア計測で検証し、続いてプロファイリングで特定したマークフィルタリングセット（`USE_MARK_FILTERING_SET`）の遅延ビットページ事前構築漏れを解消する設計を定める。

## 調査した事項

短文 GPOS 直接ダイジェストディスパッチ（`S1a` と `S1c`）、短文 GSUB 対象スクリプト拡大および事前フィルタ（`S2a` と `S2b`）、レイアウト単位のコンパクトダイジェスト配列（`S3a`）、および SOA 列コピーの特化（`SoaColumns::copy_within`）をペア計測（`SOFEL_PAIRED_MS=250`）で評価した結果、いずれも他項目への悪化を伴うため採用しなかった。
また、ベンチマーク対象の GPOS を持つ全 12 フォントを確認したところ、すべて `Type 2 (PairPos)` を含んでおり、`!has_simple_pair_pos` 条件に該当するフォントは存在しなかった。

- **S1a (`apply_short_warm_gpos`, `len <= 8`, `lookups[GPOS] <= 24`, `apply_known_pairs_digest`)**: `extra/source-serif` (`5,664 -> 5,548`, `0.9795`)、`extra/balinese` (`0.9789`)、`SourceSerifVariable` (`0.9959`)、`extra/arabic` (`0.9969`) は改善したが、`extra/khmer` (`1.2992`)、`NotoSansDevanagari` (`1.0796`)、`extra/hebrew` (`1.0746`)、`Roboto en-words` (`1.0121`)、`Mplus1p ja-runs` (`1.0110`) が悪化した。
- **S1c (`apply_short_warm_gpos`, `len <= 6`, `lookups[GPOS] <= 12`, Indic/Khmer/Use/Hebrew 除外)**: `extra/myanmar` (`1.0224`)、`Mplus1p ja-runs` (`1.0121`)、`extra/hebrew` (`1.0090`)、`Roboto en-words` (`1.0064`) が悪化し、`extra/arabic` の命令数 (`16,324`) もマークセット事前構築単体 (`16,175`) より悪かった。
- **S2a (`Hebrew` / `Indic` / `Khmer` / `Use` を `short_warm_gsub` の `len <= 6`, `lookups[GSUB] <= 64` に追加)**: `extra/devanagari` (`1.1038`)、`extra/khmer` (`1.0439`)、`NotoSansDevanagari` (`1.0401`)、`extra/balinese` (`1.0121`) が悪化した。`Hebrew` のみ `len <= 12` にしても `extra/hebrew` (`1.0268`) が悪化した。
- **S2b (`buffer_may_start_lookup` 事前フィルタおよび pause 分岐における `ApplyContext` 遅延生成)**: `extra/arabic` (`1.0156`)、`extra/source-serif` (`1.0078`)、`extra/amstelvar` (`1.0073`)、`extra/myanmar` (`1.0074`) が悪化した。
- **S3a (`LazyLayoutCache` に `layout_serial` 鍵の `gsub_digests: Vec<Digest>` を保持)**: `extra/arabic` (`1.0023`)、`extra/source-serif` (`1.0048`)、`extra/amstelvar` (`1.0042`)、`Mplus1p ja-runs` (`1.0021`) が悪化した。
- **SOA コピー特化 (`SoaColumns::copy_within(<=4)`)**: `extra/amstelvar` (`4,261 -> 4,179`, `0.9808` ins / `0.9421` cyc)、`extra/source-serif` (`5,664 -> 5,597`, `0.9882` / `0.9608`)、`extra/khmer` (`0.9857`)、`extra/balinese` (`0.9845`)、`NotoSansDevanagari` (`0.9976`) は改善したが、`Roboto en-words` (`1.0043`)、`SourceSerifVariable` (`1.0039`)、`Amiri` (`1.0037`) が微悪化した。

一方で、`extra/arabic` の `sample` プロファイルおよびコード経路を調査したところ、温まった遅延計画（`ShapePlan::new`、`!gdef.has_eager_mark_index()`）における [ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md) 由来の `MarkSetPages::ensure_prepared` が `split_lazy_for_match` からのみ呼ばれており、ルール探索（`apply_by_rules` 内の `around`）と GPOS マーク配置（`apply_marks` 内の `advance_to_next_match` および `Kept::MarkMark` の `mark_target`）からは一度も呼ばれていなかったことが判明した。

その結果、`USE_MARK_FILTERING_SET` を持つルックアップで上記 2 経路に入った際、`lc.mark_pages` の当該セットが常に `MarkSetState::Unbuilt` のままとなり、`check_glyph_property_soa_ready` が毎回 `gdef.mark_set_covers`（`MarkGlyphSets::covers` から `Coverage::get` の二分探索）へフォールバックしていた。
これを `apply_by_rules`（`list.side_mask != 0` のとき）および `apply_marks` の入口で軽量な `needs_prepare` 判定のうえ一度だけ構築するようにしたところ、`set_lookup_props` へ条件分岐を足さずにフォールバックを解消できた。

## 実装すること

温まった遅延 `LazyLayoutCache` を持つバッファに対し、ルール前後探索とマーク処理の入口でのみ未構築のマークセットページを遅延構築する。

1. `crates/sofel-shape/src/layout/mod.rs:354-383` の `MarkSetPages` に `#[inline(always)] pub(crate) fn needs_prepare(&self, set: u32) -> bool` を追加し、`u16::try_from(set)` が範囲内かつ `budget_left > 0` かつ対象セットが `MarkSetState::Unbuilt` であるかを無アロケーションで高速判定する。
   `ensure_prepared`（`crates/sofel-shape/src/layout/mod.rs:366-383`）と組で使うことで、既に `Ready` または `Fallback` のセットおよび範囲外セットに対して再構築や `budget_left` の重複消費を起こさない（空カバレッジの `Ready` 遷移は予算枯渇時に `needs_prepare` と食い違いうるがフォールバック結果は同じ `false` である）。
2. `crates/sofel-shape/src/layout/apply.rs:608-633` の `ApplyContext` に `#[cold] #[inline(never)] fn ensure_mark_set_prepared(&mut self)` および `#[inline(always)] fn prepare_mark_set_if_needed(&mut self)` を追加する。
   `prepare_mark_set_if_needed` は `lookup_props & USE_MARK_FILTERING_SET != 0`、`!gdef.has_eager_mark_index()`、かつ `lc.warm && lc.mark_pages.needs_prepare(props >> 16)` を満たす場合のみコールド関数を呼び出し、`lc.mark_pages.ensure_prepared` を実行する。
3. `crates/sofel-shape/src/layout/apply.rs:2403`（`apply_by_rules` 内の `if list.side_mask != 0` 分岐、`around` 呼び出し直前）および `crates/sofel-shape/src/layout/apply.rs:9426`（`apply_marks` 入口）から `c.prepare_mark_set_if_needed()` を呼び出す。

## 実装しないこと

- `set_lookup_props` 内でのマークセット事前構築は行わない（`USE_MARK_FILTERING_SET` を持たない全ルックアップにも判定コストが乗るため）。
- `S1a` と `S1c`（短文 GPOS 直接ダイジェストディスパッチ）、`S2a` と `S2b`（`Hebrew`、`Indic`、`Khmer`、および `Use` への `short_warm_gsub` 拡大と `ApplyContext` 遅延化）、`S3a`（`layout_serial` 鍵の `gsub_digests` 配列）、および `SoaColumns::copy_within` 特化は本 ADR では実装しない。
- `crates/sofel-shape` の公開 API、`no_std` + `alloc` 制約、および `#![forbid(unsafe_code)]` の変更は行わない。

## 不変条件

- I1: 温まった遅延計画（`ShapePlan::new`）で `USE_MARK_FILTERING_SET` を持つルックアップを `apply_by_rules`（`list.side_mask != 0`）または `apply_marks` で処理したとき、`MarkSetPages::needs_prepare` が示す未構築セットのみ一度構築され、対象範囲内および範囲外セット、一致および非一致マーク、`PRODUCE_UNSAFE_TO_CONCAT`、ならびに長文および短文のすべての組で出力グリフ列、位置、クラスタ、フラグが `ShapePlan::with_eager_lookups()` と完全に一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `MarkSetPages` 初期状態 (`set = 0`) -> `ensure_prepared(Some(marks), 0)` | `needs_prepare(0)` が `true` から `false` に遷移し、`covers_prepared(0, g)` が元カバレッジと一致する | I1 |
| 不正カバレッジまたは `budget_left == 0` 時の `MarkSetPages` | `Fallback` 遷移後および予算枯渇後の `needs_prepare` が `false` を返し、パニックや過剰確保を起こさない | I1 |
| 範囲外マークセット (`set = u32::MAX` または `2`) | `needs_prepare` が `false` を返し、`ensure_prepared` も無操作でパニックしない | I1 |
| 温まったバッファ（`len > 12` 実行後および `len <= 12`）での `ChainContext` (`side_mask != 0`) と `MarkToBase` (`mark_set` 一致および不一致混在) | `DEFAULT` と `PRODUCE_UNSAFE_TO_CONCAT` の双方で `with_eager_lookups()` と 100% 一致する（なお `PRODUCE_UNSAFE_TO_CONCAT` は従来経路を通る） | I1 |

## トレードオフ

- `apply_by_rules`（`side_mask != 0`）と `apply_marks` の 2 箇所に限定して事前構築を差し込むことで、全ルックアップで実行される `set_lookup_props` や `PairPos` 高速経路への分岐追加を避けられる。
  一方で、`USE_MARK_FILTERING_SET` を使わない `apply_marks` および `apply_by_rules` 呼び出しでは `lookup_props & USE_MARK_FILTERING_SET != 0` の 1 ビット判定が追加される（実測では `extra/hebrew` のみ `+25` 命令および `+0.20%` の微増で、全 43 項目の幾何平均は改善している）。
- `MarkSetPages` には既に [ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md) の `MARK_SET_PAGE_BUDGET`（256 KiB）上限があり、`apply_by_rules` および `apply_marks` からの構築もその予算内に収まるため、ウォーム状態での過剰メモリ消費は発生しない。

## 結果

[ADR 0468](0468-short-run-direct-digest-and-would-subst-memo.md) 適用直後（`impl/adr0468`）と本実装を、`SOFEL_PAIRED_MS=250` で 43 項目ペア計測した結果を以下に示す（開始時ロードアベレージ `11.66 14.86 16.60`、終了時 `12.17 14.35 16.30`）。

| 項目 | ベース (cyc / ins) | 本実装 (cyc / ins) | `cyc_delta` | `ins_delta` | `cyc/HB` | `ins/HB` |
| --- | --- | --- | --- | --- | --- | --- |
| `extra/arabic shaping` | `2,730` / `16,541` | `2,615` / `16,086` | `0.9579` (`-4.21%`) | `0.9725` (`-2.75%`) | `0.8691` | `0.9612` |
| `extra/balinese shaping` | `2,373` / `13,384` | `2,300` / `13,250` | `0.9692` (`-3.08%`) | `0.9900` (`-1.00%`) | `0.1570` | `0.1695` |
| `Amiri-Regular shaping fa-thelittleprince.txt` | `60,520,618` / `228,653,007` | `61,593,970` / `227,788,781` | `1.0177` | `0.9962` (`-0.38%`) | `0.4720` | `0.5872` |
| `NotoNastaliqUrdu-Regular shaping fa-thelittleprince.txt` | `142,368,550` / `545,862,377` | `146,052,047` / `544,979,788` | `1.0259` | `0.9984` | `0.7241` | `0.9049` |
| `NotoNastaliqUrdu-Regular shaping fa-words.txt` | `178,274,007` / `570,283,350` | `170,807,679` / `569,427,902` | `0.9581` | `0.9985` | `0.7640` | `0.8508` |
| `extra/devanagari shaping` | `3,256` / `17,553` | `3,233` / `17,535` | `0.9929` | `0.9990` | `0.9514` | `0.9056` |
| `extra/myanmar shaping` | `2,514` / `15,099` | `2,498` / `15,083` | `0.9936` | `0.9989` | `0.7504` | `0.8330` |
| `extra/khmer shaping` | `1,555` / `8,867` | `1,570` / `8,862` | `1.0096` | `0.9994` | `0.8093` | `0.8244` |
| `extra/hebrew shaping` | `2,051` / `12,271` | `2,058` / `12,296` | `1.0034` | `1.0020` | `0.8008` | `0.8461` |
| `extra/source-serif shaping` | `943` / `5,664` | `933` / `5,662` | `0.9894` | `0.9996` | `0.6674` | `0.7124` |
| `extra/amstelvar shaping` | `691` / `4,261` | `698` / `4,259` | `1.0101` | `0.9995` | `0.7347` | `0.7809` |
| WARM 22 項目 幾何平均 | N/A | N/A | `1.0003` | `0.9980` | `0.5242` | `0.5489` |
| COLD 21 項目 幾何平均 | N/A | N/A | `0.9929` | `0.9999` | `0.3003` | `0.2988` |
| ALL 43 項目 幾何平均 | N/A | N/A | `0.9967` | `0.9989` | `0.3993` | `0.4079` |

## テスト設計

1. ユニットテスト `crates/sofel-shape/src/layout/mod.rs:1862` (`adr0469_i1_mark_set_pages_needs_prepare_and_ensure_prepared_boundaries`) で、`MarkSetPages::needs_prepare` の状態遷移（未構築から `Ready` で `false`、不正カバレッジから `Fallback` で `false`、`u32::MAX` および範囲外 `2` で `false`、`budget_left == 0` で `false`）と `covers_prepared` の正確性を検証する（I1）。
2. 結合テスト `crates/sofel-shape/tests/adr0469_mark_set_prepare.rs:112` (`adr0469_i1_mark_set_prepare_matches_eager_for_rules_and_marks`) で、`ChainContext`（`side_mask != 0` かつ `mark_set: Some(0)`）と `MarkToBase`（`mark_set` `0`、`1`、および `sanitize_lookup_props` で落とされる範囲外 `9`）を備えるフォントを温まったバッファへ適用し、長文、短文、および `PRODUCE_UNSAFE_TO_CONCAT`（従来経路確認）の全条件で `with_eager_lookups()` との一致を検証する（I1）。
3. `sofel-bench --once --filter "shaping" --testdata target/testdata` で実フォント群全体の HarfBuzz 100% パリティ（終了コード 0）を検証する（A3）。

## 受けいれ条件

- A1: 温まった遅延 `ShapePlan` における `apply_by_rules`（`list.side_mask != 0`）と `apply_marks` が、`USE_MARK_FILTERING_SET` 使用時に `MarkSetPages::ensure_prepared` 経由でページを構築および参照し、既存ベンチマークのうち `extra/arabic` および `extra/balinese` で命令数とサイクル数の双方を削減していること。
- A2: `crates/sofel-shape` の `cargo +1.99 test -p sofel-shape` および `cargo +1.99 clippy -p sofel-shape --all-targets -- -D warnings` が警告および失敗ゼロで通過すること。
- A3: `./target/lto/release/sofel-bench --once --filter "shaping" --testdata target/testdata` が終了コード 0（HarfBuzz 100% 一致）で通過すること。
- A4: `scripts/check-deps.sh`、`scripts/check-test-names.sh`、`scripts/ci/count-test-skips.sh`、`scripts/check-capi.sh`、`cargo +1.99 fmt --check`、および `adr-guard`（`check-status`、`check-numbers`、`links`、`check-range`）がすべて通過すること。

## 参考文献

- [ADR 0122: シェーピングのマーク集合を索引化する](0122-index-mark-filtering-sets.md)
- [ADR 0256: AOT シェーピング加速器、文脈 DFA、SoA バッファ、および遅延構築による HarfBuzz 比 0.50x 以下への高速化](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- [ADR 0443: 温状態シェーピングの適用経路固定費、バッファ再初期化、ペア連続走査、および縦書き指標キャッシュの整理](0443-streamline-warm-shaping-dispatch-buffer-pairs-and-vertical-cache.md)
- [ADR 0468: 温状態短文字列の直接ダイジェスト適用と would_substitute メモ化](0468-short-run-direct-digest-and-would-subst-memo.md)
