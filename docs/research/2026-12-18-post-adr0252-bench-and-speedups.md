# [ADR 0242](../adr/0242-include-nested-lookups-in-prepared-chain-rules.md)〜[0252](../adr/0252-fast-validation-charstring-check-and-selective-layout-accel.md) 実装後のベンチマーク比較とさらなる高速化提案（2026-12-18）

## 概要

本調査では、[ADR 0242](../adr/0242-include-nested-lookups-in-prepared-chain-rules.md) から [ADR 0252](../adr/0252-fast-validation-charstring-check-and-selective-layout-accel.md) までの高速化施策がすべて `main`（`fc6a7684`）に入った状態で、改善前後の性能差と HarfBuzz および FreeType に対する位置づけを計測した。

実装前（[2a2da46e のプロファイル報告](2026-12-17-allocations-and-hot-functions.md)）と比べると、主要な定常経路のヒープ確保はゼロまたは数百分の一へ減り、時間を比較した 44 ケースはいずれも `2.01x` から `80.66x` 短くなった。
特に `shape/gulzar/full_planned`（`10.48x`、`0 B`）、`shape/sourceserif/full_planned`（`10.51x`、`0 B`）、`color/cbdt_noto_full/render_color_with_32px`（`6.75x`、`0 B`）、`hint_other/tt_hint_warm_16px/roboto`（`18.13x`、`34 ev`）、`hint_other/location_new/robotoflex`（`80.66x`、`15 ev`）、`ktav/validate/sourcehansans`（`31.83x`、`320 B`）が大幅に改善した。

一方で、HarfBuzz 15.1.0 と FreeType 2.15.0 の比較では勝敗が二分した。
`advance`（`0.03x` から `0.21x`）、`RobotoFlex` の `raster 96px`（FreeType 比 `0.42x`）、`CBDT` と `COLRv0` のカラー描画（HarfBuzz 比 `0.636x` と `0.653x`）、および `N=1000..100000` のヒンティングなしとネイティブヒンティングのアウトライン群（FreeType 比 `0.583x` から `0.840x`）では `sofel` が上回る。
しかし、複数フォントを切り替える `COLRv1`（`47.115x`）、`NotoNastaliqUrdu` の小規模サブセット（`8.60x`）、`Gulzar` と `NotoSansDuployan` の長文シェーピング（`4.46x` と `2.45x`）、`Roboto` の標準シェーピング（`3.04x` から `3.79x`）、および `glyph color format` と `color glyph extents`（最大 `28.00x` と `7.99x`）は HarfBuzz より遅いままである。

なお、専用 CI ランナー上の `Benchmark records` 実行（[50100286502](https://github.com/tett23/sofel/actions/runs/50100286502)）は `macos-arm64` と `linux-x64` の両環境で完了し、ローカル計測と同じ傾向を確かめた。

他方、`NotoNastaliqUrdu-Regular.ttf` のサブセット（64 文字）に対する `sample` 採取は対象プロセスへの接続失敗により未取得であるため、当該ケースの CPU ホットスポット実測は未確認として切り分けた。

## 測定経路

```mermaid
flowchart TD
  Commit["対象 fc6a7684 (ADR 0242〜0252 完了後)"] --> Suite1["sofel-alloc-hot-profile (同一実機 前後比較)"]
  Commit --> Suite2["sofel-bench (387 項目 vs HB / FT)"]
  Commit --> Suite3["sofel-diverse-char-rendering (多書記系とカラー文字群 vs HB / FT)"]
  Suite1 --> Sample["macOS sample CPU 採取 (5 ケース、観測済)"]
  Suite3 --> Sample
  Suite2 --> Proposals["残存ボトルネック特定と優先度付き改善案"]
  Sample --> Proposals
  Commit --> CI["CI Benchmark records 50100286502 (macos-arm64、linux-x64 完了)"]
  CI --> Proposals
  Suite2 -.-> UrduSample["NotoNastaliqUrdu subset sample (接続不可、ソース解析で補完)"]
```

## 環境と方法

計測対象は `fc6a768449500c1f08a2b1e190d3ed6289605fe6`（`main`）である。
比較に用いた C ライブラリの版は [testdata.lock](../../testdata.lock#L3-L4) が固定する HarfBuzz `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`（15.1.0 系）と FreeType `37515cf56ba3349656049edbed89ffc6f6466f2d`（2.15.0 系）であり、
本計測では [scripts/fetch-testdata.sh](../../scripts/fetch-testdata.sh) と [scripts/bench-record.sh](../../scripts/bench-record.sh) を取得と集計に用いた。

実行環境は、ローカルの Apple M1 Max（macOS 27.0、論理 CPU 数 10、物理メモリ 64 GiB）と Rust ツールチェイン `rustc 1.100.1 (20ddd0171 2026-11-25)` である。

この環境で 3 つの計測スイートをいずれも release ビルドで実行し、さらに残存コストが大きい 5 ケースについて macOS の `sample` コマンドでコールスタックを採取した。

| スイート | 対象と指標 | 反復とウォームアップ条件 | コマンド |
| --- | --- | --- | --- |
| `sofel-alloc-hot-profile` | 全 264 ケースのヒープ確保（`alloc-summary`）、抜粋した 44 ケースの時間（`timing`、MAD 1% 前後）、残存確保 4 ケースのスタック | 各ケースで事前ウォームアップ後、`timing` は 3〜15 サンプル × バッチ反復の中央値 | `cargo run --manifest-path docs/research/2026-12-17-alloc-hot-profile/Cargo.toml --release -- alloc-summary` ほか |
| `sofel-bench` | 全 387 項目の `sofel` 対 HarfBuzz と FreeType の比較（`µs`） | 既定のウォームアップと各テスト項目のバッチ中央値 ± MAD | `bench/target/release/sofel-bench --testdata target/testdata` |
| `sofel-diverse-char-rendering` | 混合描画（1〜100k）、アウトラインとヒント（1〜100k）、カラー形式別（`colrv0`、`colrv1`、`cbdt`、`sbix`）、文字列ラン（1〜100k） | スケール別に 3〜25 バッチの中央値と `ch/s`（大規模バッチは 1 回を含む） | `target/diverse-bench/release/sofel-diverse-char-research --all` および `--micro` |

また、前後比較のベースラインには同一マシン上の既存報告である [2026-12-17 調査（2a2da46e）](2026-12-17-allocations-and-hot-functions.md) の [集計 TSV](2026-12-17-alloc-hot-profile/raw/joined-metrics.tsv) と [2026-12-07 多様文字調査（a78d9fd0）](2026-12-06-diverse-char-rendering/2026-12-07-a78d9fd0/profiles/bench_results.txt) を用いた。
一方で CI 比較用のベースラインには、`7844816f` の [macOS CI 記録](../benchmarks/2026-12-15-adr0118-baseline-ci-macos-arm64.md) と [Linux CI 記録](../benchmarks/2026-12-15-adr0118-baseline-ci-linux-x64.md) を参照している。

## 結果

### [ADR 0242](../adr/0242-include-nested-lookups-in-prepared-chain-rules.md)〜[0252](../adr/0252-fast-validation-charstring-check-and-selective-layout-accel.md) 実装前後の比較

[2a2da46e](2026-12-17-allocations-and-hot-functions.md) と `fc6a7684` を同一スイートの `sofel-alloc-hot-profile` で比べると、全 264 ケースのうち 112 ケースで定常状態または単発処理の確保回数と確保バイト数が `0` になった。
時間を比較した 44 ケースのうち代表的な 30 ケースを下図と下表に示す（全体の最小速度比は `ktav/validate/roboto` の `2.01x`、最大は `hint_other/location_new/robotoflex` の `80.66x` である）。

![高速化施策（0242〜0252）実装前後の高速化倍率とヒープ確保量の変化](2026-12-18-post-adr0252-bench/chart-adr0242-0252-before-after.png)

| ケース | 改善前 確保回数 / 量 | 改善前 時間 | 改善後 確保回数 / 量 | 改善後 時間 | 速度比 | 生ログと根拠 |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| `shape/gulzar/full_planned` | 2,167,438 / 19.72 GB | 36.15 s | 0 / 0 B | 3.45 s | 10.48x | [P1]、[P7] |
| `shape/gulzar/full_planned_chain` | 393,132 / 10.98 GB | 23.86 s | 0 / 0 B | 1.46 s | 16.38x | 同上 |
| `shape/duployan/full_planned` | 941,167 / 221.95 MB | 21.79 s | 133 / 194 KB | 3.91 s | 5.58x | 同上 |
| `shape/sourceserif/full_planned` | 160,108 / 76.36 MB | 1,789.62 ms | 0 / 0 B | 170.33 ms | 10.51x | 同上 |
| `shape/sourceserif/full_planned_wght500` | 189,977 / 107.43 MB | 2,356.28 ms | 56,193 / 19.93 MB | 223.22 ms | 10.56x | 同上 |
| `shape/mplus1p_lines/full_planned` | 140,951 / 6.46 MB | 175.54 ms | 0 / 0 B | 23.26 ms | 7.55x | 同上 |
| `subset/shs/prepare_new` | 188,195 / 242.94 MB | 658.81 ms | 84,160 / 87.14 MB | 41.29 ms | 15.96x | 同上 |
| `subset/shs/1918g_retain_prepared/full` | 3,145 / 7.79 MB | 24.55 ms | 3,087 / 6.37 MB | 4.65 ms | 5.28x | 同上 |
| `subset/shs/1918g_retain_unprepared/full` | 67,372 / 78.11 MB | 216.25 ms | 35,086 / 40.48 MB | 19.11 ms | 11.32x | 同上 |
| `color/colrv1_noto_emoji/render_color_with_32px` | 37,179 / 28.40 MB | 617.25 ms | 1,641 / 66.7 KB | 65.93 ms | 9.36x | 同上 |
| `color/colrv1_noto_emoji/render_color_with_96px` | 43,450 / 46.87 MB | 4,264.00 ms | 1,641 / 66.7 KB | 509.13 ms | 8.38x | 同上 |
| `color/cbdt_noto_full/render_color_with_32px` | 15,509 / 2.14 MB | 230.13 ms | 0 / 0 B | 34.11 ms | 6.75x | 同上 |
| `raster/robotoflex/full_96px` | 0 / 0 B | 420.65 ms | 0 / 0 B | 24.58 ms | 17.11x | 同上 |
| `hint_other/tt_hint_warm_16px/roboto` | 29,847 / 16.95 MB | 50.11 ms | 34 / 41.9 KB | 2.76 ms | 18.13x | 同上 |
| `hint_other/tt_hint_warm_16px/robotoflex_wght500` | 16,652 / 5.63 MB | 57.77 ms | 3,005 / 346.7 KB | 3.53 ms | 16.36x | 同上 |
| `hint_other/location_new/robotoflex` | 190 / 6.87 KB | 104.29 µs | 15 / 560 B | 1.29 µs | 80.66x | 同上 |
| `ktav/validate/roboto` | 2 / 305.9 KB | 564.42 µs | 1 / 320 B | 280.74 µs | 2.01x | 同上 |
| `ktav/validate/gulzar` | 2 / 990.2 KB | 6,164.15 µs | 1 / 320 B | 2,268.82 µs | 2.72x | 同上 |
| `ktav/validate/sourcehansans` | 2 / 2.71 MB | 369.04 ms | 1 / 320 B | 11.59 ms | 31.83x | 同上 |
| `ktav/validate/colrv1_noto` | 2 / 4.81 MB | 100.00 ms | 1 / 320 B | 4.84 ms | 20.66x | 同上 |
| `ktav/validate/spleen_woff2` | 372 / 442.9 KB | 19.27 ms | 371 / 428.0 KB | 0.93 ms | 20.67x | 同上 |
| `ktav/shape_probe/gulzar_line` | 1,426 / 10.93 MB | 54.73 ms | 1,607 / 4.45 MB | 5.85 ms | 9.36x | 同上 |
| `ktav/render_text_gray/gulzar_line_plus_png` | 1,357 / 10.38 MB | 22.15 ms | 1,603 / 4.52 MB | 3.52 ms | 6.29x | 同上 |
| `ktav/render_text_color/noto_colrv1_seq` | 352 / 359.9 KB | 32.49 ms | 104 / 185.8 KB | 2.52 ms | 12.90x | 同上 |
| `ktav/render_glyph_color/noto_colrv1_200_cached` | 1,841 / 1.66 MB | 25.09 ms | 366 / 366.3 KB | 3.30 ms | 7.61x | 同上 |
| `ktav/render_glyph_color/noto_colrv1_200_uncached` | 1,977 / 1.98 MB | 433.97 ms | 730 / 1.08 MB | 36.99 ms | 11.73x | 同上 |
| `ktav/render_face/roboto_200_32px` | 222 / 93.9 KB | 5.84 ms | 222 / 93.9 KB | 0.443 ms | 13.17x | 同上 |
| `ktav/png_encode/rgba_256x256` | 19 / 1.33 MB | 10.33 ms | 1 / 295.3 KB | 0.657 ms | 15.72x | 同上 |
| `ktav/png_encode/gray_256x256` | 17 / 331.6 KB | 4.62 ms | 1 / 74.1 KB | 0.161 ms | 28.60x | 同上 |
| `ktav/inflate/svgz_noto_picosvg` | 27 / 67.2 KB | 581.29 µs | 1 / 19.7 KB | 78.94 µs | 7.36x | 同上 |

### HarfBuzz と FreeType に対する位置づけ（`sofel-bench` と `sofel-diverse-char-rendering`）

`sofel-bench`（387 項目）、`sofel-diverse-char-rendering`、および完了した CI `Benchmark records`（[50100286502](https://github.com/tett23/sofel/actions/runs/50100286502)）の結果から、すでに `sofel` が両ライブラリを上回った領域と依然として差が残る領域が明確に分かれた。

具体的に CI 環境（`macos-arm64` と `linux-x64`）を比べると、両環境とも `advance`（`0.08x`〜`0.17x`）、`raster 96px`（FreeType 比 `0.43x`〜`0.87x`）、および `location with reference queries`（HarfBuzz 比 `0.83x`〜`0.95x`）では `sofel` が上回る。
一方で、`glyph color format`（`28.44x`〜`30.02x`）、`NotoNastaliqUrdu` サブセット 64 文字（`7.08x`〜`8.34x`）、`color glyph extents`（`6.56x`〜`8.04x`）、および主要シェーピング群（`2.23x`〜`5.37x`）では依然として HarfBuzz が速い。

![CI Benchmark records（50100286502）における HarfBuzz と FreeType の所要時間比](2026-12-18-post-adr0252-bench/chart-vs-hb-ft-ratios.png)

さらに、`sofel-diverse-char-rendering` による多書記系とカラー形式別の計測では、`cbdt`（`0.636x` / `0.806x`）、`colrv0`（`0.653x` / `0.879x`）、アウトライン群が高速である一方、複数フォントを切り替える `colrv1`（`47.115x`）の遅延が際立っている。
ローカル実測値の代表的な指標を次の図と表にまとめる（比率が 1 未満なら `sofel` が速く、ハイフン `-` は比較対象外の項目を表す）。

![多様文字ベンチマークの比較と残存遅延ケースの CPU ホットスポット内訳](2026-12-18-post-adr0252-bench/chart-diverse-and-hotspots.png)

| カテゴリとケース | 入力または条件 | `sofel` 値 | FreeType と比 | HarfBuzz と比 | 傾向と補足 |
| --- | --- | ---: | ---: | ---: | --- |
| `advance`（静的フォント群） | `Roboto`、`NotoNastaliqUrdu`、`extra/*` | 0.0〜4.0 µs | 0.4〜41.5 µs (0.03x〜0.21x) | 0.3〜31.1 µs (0.04x〜0.34x) | 全般で大幅優位 |
| `location with reference queries` | `AdobeVFPrototype` / `SourceSerif` `wght=499/500` | 0.4 / 0.7 µs | 19.9 / 1.3 µs (0.02x / 0.53x) | 21.2 / 2.7 µs (0.02x / 0.26x) | [ADR 0248](../adr/0248-defer-variation-store-and-gvar-scalars-in-location.md) 前は `13.6x`〜`97.9x` |
| `location wght=500`（`Location::new`） | `RobotoFlex` / `SourceSerif` / `AdobeVF` | 2.1 / 0.4 / 0.6 µs | 0.0 µs (15.4x〜101.7x) | 0.4 / 0.1 / 0.1 µs (3.04x〜5.08x) | 改善前の `1732.64x` から急減 |
| `preprocess` | `NotoNastaliqUrdu-Bold` / `Roboto` | 81.6 / 339.9 µs | - | 18,405.7 / 1,771.2 µs (0.004x / 0.19x) | サブセット計画生成は高速 |
| `raster 96px` | `RobotoFlex-Variable` / `Roboto` / `NotoSerifMyanmar` | 26.1 / 19.0 / 16.8 ms | 62.1 / 22.5 / 27.6 ms (0.42x / 0.84x / 0.61x) | - | 大サイズラスタライズで優位 |
| `diverse` `colrv0`（`ppem=32`） | `N=2` | 21.7 µs | 24.7 µs (0.879x) | 33.3 µs (0.653x) | HB と FT の両方より高速 |
| `diverse` `cbdt`（`ppem=32`） | `N=2000` | 140.01 ms | 173.64 ms (0.806x) | 220.17 ms (0.636x) | 改善前 `1.377x` / `1.727x` から逆転 |
| `diverse` `sbix`（`ppem=32`） | `N=2000` | 103.19 ms | 65.67 ms (1.571x) | 94.55 ms (1.091x) | HB とほぼ同等、FT より遅い |
| `diverse` `colrv1`（`ppem=32`、複数フォント混在） | `N=2000` | 3,841.52 ms | 0.26 ms (fallback 2000) | 81.53 ms (47.115x) | 改善前 `46.844x` から未解消 |
| `diverse` `outline unhinted` / `native_hint_v40` | `N=1000..100000` | 4.8〜1,077.5 ms | 0.583x〜0.840x | 0.942x〜1.053x（unhinted） | `native_hint_v40` は FT 比 `0.648x`〜`0.807x`（約 19〜35% 高速） |
| `diverse` `hint_auto` | `N=1000` / `N=10000` / `N=100000` | 10.8 / 119.5 / 2,521.4 ms | 11.6 / 131.2 / 2,504.5 ms (0.934x / 0.911x / 1.007x) | - | 改善前の最大 `1.88x` 差をほぼ解消 |
| `diverse` `String Outline warm` | `N=1000` / `N=10000` / `N=100000` | 5.07 / 53.03 / 1,029.99 ms | HB+FT: 0.818x / 0.850x / 0.825x | HB 単独: 0.880x / 0.940x / 1.066x | 文字列全体でも競合 |
| `glyph color format` | `NotoColorEmoji.subset` / `noto_handwriting-sbix` | 1.1 / 0.7 µs | - | 0.0 / 0.1 µs (28.00x / 6.57x) | 単発判定が重い |
| `color glyph extents` | `noto_handwriting-glyf_colr_1` | 11.2 µs | - | 1.4 µs (7.99x) | `COLR` 境界計算が重い |
| `subset unicode range 64` | `NotoNastaliqUrdu-Regular.ttf` | 25.02 ms | - | 2.91 ms (8.60x) | 小文字数での GSUB と GPOS の閉包が最遅比 |
| `shaping` | `Gulzar` (`fa-words` / `fa-thelittleprince`) | 2.83 / 4.38 s | - | 0.63 / 0.98 s (4.50x / 4.46x) | シェーピング最大の差（`sofel-bench` は準備なし） |
| `shaping` | `NotoSansDuployan` (`duployan.txt`) | 4.55 s | - | 1.86 s (2.45x) | `iter_match` 集中 |
| `shaping` | `Roboto` (`en-thelittleprince` / `en-words`) | 23.0 / 29.6 ms | - | 7.6 / 7.8 ms (3.04x / 3.79x) | 汎用ラテンでも 3 倍超の差 |
| `shaping wght=500` | `SourceSerifVariable-Roman` (`react-dom.txt`) | 439.1 ms | - | 104.1 ms (4.22x) | `AdvanceCache` と `StoreScalars` が 16 クエリ以上の行ごとに発生 |
| `cid (no index)` | `SourceHanSans-Regular_subset` | 220.27 ms | 0.25 ms (896.29x) | - | 索引なしの線形走査による意図的対象 |

### CPU プロファイル（macOS `sample`）と残存確保スタック

`sofel` が依然として HarfBuzz より遅い上位領域の理由を確かめるため、5 ケースで `sample` による CPU サンプリングを行い、同時に残存確保が多い 4 ケースのコールスタックを計測した。

| プロファイル対象 | 上位関数（サンプルトップまたは確保順位と割合） | 観察した箇所と要因 |
| --- | --- | --- |
| `diverse` `sofel_color` | `Colr::paint` とクロージャ（1383、64.9%）、`Colr::v1_fits`（622、29.2%）で合計約 94.1%（`composite_pixel` は 55） | [crates/sofel-color/src/lib.rs#L87](../../crates/sofel-color/src/lib.rs#L87) の `colr_fits` が 1 テーブルしか記憶せず、複数フォント混在時に毎回テーブル全体走査が走る |
| `shape/gulzar/full_planned_chain` | `RuleMatch::chain_value`（569）、`chain_rule_set_apply`（352）、`GlyphArray::get`（298）、`ApplyContext::iter_match`（227）、`accel_apply`（165） | [crates/sofel-shape/src/layout/apply.rs#L1334-L1364](../../crates/sofel-shape/src/layout/apply.rs#L1334-L1364) で先頭 2 要素の照合にバケット索引がなく、`RuleMatch::chain_value` と `GlyphArray::get` を呼んでルール列を線形走査する |
| `shape/duployan/full_planned` | `ApplyContext::iter_match`（1491、68.6%）、`chain_context_apply_lookup`（298）、`match_input`（139）、`MatchFn::matches`（95） | [crates/sofel-shape/src/layout/apply.rs#L359-L383](../../crates/sofel-shape/src/layout/apply.rs#L359-L383) で `may_skip` と属性検査がスキップ対象のグリフごとに毎回汎用分岐を通る |
| `shape/roboto/full_planned` | `Coverage::get`（339）、`gsub::apply`（277）、`LigatureSet::get`（231）、`apply_forward`（227）、`gpos::apply`（144）、`PairSet::find`（92） | [crates/sofel-shape/src/layout/gsub.rs#L88](../../crates/sofel-shape/src/layout/gsub.rs#L88) の合字セット走査と、[crates/sofel-shape/src/layout/gpos.rs#L195](../../crates/sofel-shape/src/layout/gpos.rs#L195) から呼ばれる [crates/sofel-read/src/gpos.rs#L459-L462](../../crates/sofel-read/src/gpos.rs#L459-L462) のビッグエンディアン二分探索が高頻度で呼ばれる |
| `subset/shs/1918g_retain_prepared/full` | `_platform_memmove`（303）、`collect_subr_refs::enqueue`（221）、`Subrs::encoded_len`（207）、`Subrs::encode`（127）、`HbFdSelect::fd`（122） | CFF サブルーチン閉包後の再計算とバイト移動が大半を占める |
| `subset/shs/1918g_retain_unprepared/full`（確保） | 1 位 `parse_glyph`（3,981 回、26.18 MB、64.68%）、2 位 `SubrSubset::call`（7,447 回、3.31 MB、8.19%） | [crates/sofel-subset/src/tables/cff/mod.rs](../../crates/sofel-subset/src/tables/cff/mod.rs) で非準備時に毎回 CharString 解析のベクタを確保する |
| `shape/sourceserif/full_planned_wght500`（確保） | 1 位 `base_h_advance` 内の `Box<AdvanceCache>`（18,731 回、19.48 MB、97.74%）、2〜3 位 `advance_with_delta` 内の `Vec` と `StoreScalars::from_store`（各 18,731 回） | [crates/sofel-shape/src/font.rs#L565-L600](../../crates/sofel-shape/src/font.rs#L565-L600) の `DeferredAdvanceCache` が `shape()` 呼び出し終了ごとに破棄される |
| `ktav/shape_probe/gulzar_line`（確保） | 1 位 `Table::build_lookup` 内の `Vec` 拡張（25 回、2.97 MB、66.73%）、2 位と 4 位の `gpos::Table::build_lookup`、3 位と 5 位の `ContextCoverages::prepare_with_budget` | 単発シェーピングの `ShapePlan::new` が対象文字に使われないルックアップも含めて初期構築する |
| `ktav/render_glyph_color/noto_colrv1_200_cached`（確保） | 1 位 `write_unpremultiplied_rgba`（19 回、93.1 KB、25.41%）、2 位と 4 位の `PaintMask::intersect`（62.2 KB）、3 位 `PaintMask::edge` | [crates/sofel-glyph-render/src/text.rs#L76-L113](../../crates/sofel-glyph-render/src/text.rs#L76-L113) でのバッファ再拡張と画素ごとの除算 |

なお、`sofel-alloc-hot-profile` の `shape/gulzar/full_planned_chain` は `with_prepared_chain_rules()` を有効にして 1.46 s となる一方、`sofel-bench` の [bench/src/shape.rs#L257](../../bench/src/shape.rs#L257) は `ShapePlan::new` を直接呼び出して準備済みチェーン規則を使っていない。
したがって、`Gulzar` ではアルゴリズム上の線形走査と、ベンチマーク設定上の準備有無の双方が HarfBuzz 比 `4.46x` から `4.50x` の差に寄与している。

## 詳細と提案

以上の実測とコード解析から、今後の高速化候補を効果と実装難易度の順に 7 件整理する。
なお、SIMD については [2026-12-07 SIMD 調査](2026-12-07-simd-opportunities.md) で特定された `mul_div255`、`intersect_rect`、`convert_bitmap` の自動ベクトル化および `sofel-simd`（`crc32`、`adler32`）がすでに完了済みである。
そのため重複提案を避け、残余の非 `unsafe` 改善と組み合わせて扱う。

| 優先 | 対象と現象（実測根拠） | 変更の仕組み | 対象箇所 | 期待効果（仮説を含む） | 制約と注意点 |
| ---: | --- | --- | --- | --- | --- |
| 1 | 複数フォント `COLRv1`（`diverse` `47.1x`、CPU 94.1% が `v1_fits` と `paint`）と `colr_extents`（`7.99x`）、`glyph_color_format`（`28.0x`） | `Scratch::colr_fits` を単一スロットから N エントリ（例: 16 スロット）の固定長配列キャッシュへ拡張し、`colr_extents` 内の `GlyphScratch` を `Scratch` に保持させ、`glyph_color_format` の重複テーブル探索をまとめる | [sofel-color/src/lib.rs](../../crates/sofel-color/src/lib.rs#L87-L110)、[#L319-L445](../../crates/sofel-color/src/lib.rs#L319-L445) | 混在ワークロードの `v1_fits` 再走査（29.2%）と `GlyphScratch` 初期化をほぼ解消（実機で `sofel_colrv1` の一桁台倍率改善を狙う） | ヒープ確保ゼロを維持し、配列キャッシュでも `Scratch::clear` でリセット可能にする |
| 2 | `NotoNastaliqUrdu` 小規模サブセット（`subset unicode range 64` で HB 比 `8.60x`） | レイアウト閉包の `offsets()` と `chain_rule()` と `rule()` が候補ごとに作る `Vec` をゼロ確保のスライス反復子へ置き換え、`Closure` の `BTreeMap` を密配列化する | [sofel-subset/src/layout/context.rs](../../crates/sofel-subset/src/layout/context.rs#L212-L250)、[#L406-L700](../../crates/sofel-subset/src/layout/context.rs#L406-L700)、[closure.rs](../../crates/sofel-subset/src/layout/closure.rs#L17-L40) | 小文字数から中文字数のサブセット（複雑スクリプト）の割り当てと分岐遅延を大幅に削減 | `Closure` の境界検査（悪意あるオフセット循環や回数上限）を落とさないこと |
| 3 | `SourceSerifVariable` の `wght=500` シェーピング（16 クエリ以上の行ごとに確保、総 `56,193` 回、`HB` 比 `4.22x`） | `UnicodeBuffer` または `GlyphBuffer` の再利用可能領域や共有呼び出しコンテキストに `AdvanceCache` と `StoreScalars` の作業領域を退避し、同一フォント座標での行またぎ再利用を可能にする | [sofel-shape/src/font.rs](../../crates/sofel-shape/src/font.rs#L561-L632) | `shape/sourceserif/full_planned_wght500` の残存 `19.93 MB`（16 クエリ以上の `18,731` 行分の `AdvanceCache` と `StoreScalars`）をゼロ確保へ近づける | 公開 API のスレッド安全性や `Buffer::clear` の意味論を変えず、ポインタと座標キーの一致時のみ再利用する |
| 4 | `Gulzar` シェーピング（`chain_prep` 付きでも `1.46 s`、HB 比 `4.46x`） | `apply_chain_rules` の線形走査をやめ、`PreparedChainRules` に第 1 後続（または入力）グリフまたはクラス別のバケット索引とフラット配列を持たせて `GlyphArray::get` のビッグエンディアン復号を除く | [sofel-shape/src/layout/apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L1301-L1363) | `RuleMatch::chain_value`（569 サンプル）と `GlyphArray::get`（298 サンプル）を削減し、HB 水準へ接近 | `bench` でも計画準備が重い場合はオンデマンド準備化を検討 |
| 5 | `NotoSansDuployan` シェーピング（`iter_match` が CPU の 68%、HB 比 `2.45x`） | `lookup_props == 0` かつ無視対象フラグがない平坦なランに対し、`iter_match` の `may_skip` と属性判定を省いた専用高速ループ（前向きと後ろ向き）を設ける | [crates/sofel-shape/src/layout/apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L359-L383) | `Duployan` 全体の過半を占めるスキップ判定のコールと分岐のコストを削減 | `use_mark_filtering_set` と `ignore_marks` の条件分岐を誤らないよう境界テストを必須にする |
| 6 | `Roboto` などの標準ラテンシェーピング（HB 比 `3.04x`〜`3.79x`） | `LigatureSet::get` の都度走査と [PairSet::find](../../crates/sofel-read/src/gpos.rs#L459-L462) のビッグエンディアン二分探索に準備済みフラット索引または先頭 2 文字ダイジェストを導入し、`Coverage::get` の呼び出しを減らす | [sofel-shape/src/layout/gsub.rs#L88](../../crates/sofel-shape/src/layout/gsub.rs#L88)、[gpos.rs#L195](../../crates/sofel-shape/src/layout/gpos.rs#L195) | `Coverage::get`（339）と `LigatureSet::get`（231）と `PairSet::find`（92）の削減により通常文字列も短縮 | 準備メモリと初回構築時間（`first shaping`）の増分を `ShapePlan` 予算内で抑える |
| 7 | カラーピクセル逆乗算、初回シェーピング構築、非準備 CFF | `write_unpremultiplied_rgba` のチャネル除算を 255/a 固定小数点乗算と `_into` 共有ヘルパ化で除き、`ShapePlan::new` は到達ルックアップのみ構築し、非準備 CFF の `parse_glyph` バッファを再利用する | [sofel-glyph-render/src/text.rs](../../crates/sofel-glyph-render/src/text.rs#L76-L113)、[sofel-raster/src/blend.rs](../../crates/sofel-raster/src/blend.rs#L75)、[sofel-subset/src/tables/cff/mod.rs](../../crates/sofel-subset/src/tables/cff/mod.rs) | `ktav/render_glyph_color` と `ktav/shape_probe`、非準備サブセットの残存確保と除算遅延を低減 | `sofel_raster::blend::unpremultiply_bgra_to_rgba` と `text.rs` の計算を共通化し重複をなくす |

なお、`diverse-bench --micro` が示した `Cff::new (100k items): 9,275.110 ms`（`92.751 µs/ch`）は `Outlines::new` を文字ごとに作り直す非キャッシュ経路のコストである。
したがって、`ktav` などの呼び出し側が `Outlines` や `ShapePlan` と [ADR 0244](../adr/0244-zero-copy-container-shaping-table-and-text-work-reuse.md) の `ShapingTables` を再利用すればこの構築コストを防げ、API 利用側の移行と合わせて効果が最大化する。

## 限界

本報告のローカル `sofel-bench`（387 項目）は背景負荷を含む端末で採取したため、実行時の負荷や経過時間は記録しておらず、微小時間の一部の項目で MAD が大きい。
ただし、静かな専用環境で完了した CI `Benchmark records`（[50100286502](https://github.com/tett23/sofel/actions/runs/50100286502)）の `macos-arm64` と `linux-x64` の両結果でも、優位領域と残存遅延領域の順位と倍率傾向は一致している。

一方、`diverse-bench` の `ft_colrv1` 行は FreeType が単体で `COLR` v1 を描画せず全 2000 件がフォールバック（`ok=0 fb=2000`）した。
したがって、この行では FreeType との実描画時間比は意味を持たず HarfBuzz 比のみが有効である。

また、`NotoNastaliqUrdu-Regular.ttf` のサブセット（`8.60x`）については、`sample` が対象プロセスへ接続できなかったため実測のプロファイルは未取得である。
そのため、提案 2 におけるボトルネックの特定は [crates/sofel-subset/src/layout/context.rs](../../crates/sofel-subset/src/layout/context.rs) と [closure.rs](../../crates/sofel-subset/src/layout/closure.rs) のコード精査に基づく推定を含む。

さらに、詳細と提案の表に挙げた各「期待効果」欄の数値見込みは、いずれも実装前の仮説である。
実際の採用に当たっては、変更ごとに個別ベンチマークを回し実測で効果を確かめる必要がある。

## 参考文献

- [P1] 本調査のベースラインプロファイルと生メトリクス：`docs/research/2026-12-17-allocations-and-hot-functions.md`（コミット `2a2da46e` 基準）および `docs/research/2026-12-17-alloc-hot-profile/raw/joined-metrics.tsv`（2026-12-18 参照）。
- [P2] 既存多様文字ベンチマーク記録：`docs/research/2026-12-06-diverse-char-rendering/2026-12-07-a78d9fd0/profiles/bench_results.txt`（コミット `a78d9fd0`、2026-12-18 参照）。
- [P3] 既実装 SIMD 最適化記録：`docs/research/2026-12-07-simd-opportunities.md`（2026-12-18 参照）。
- [P4] CI ベースライン記録：`docs/benchmarks/2026-12-15-adr0118-baseline-ci-macos-arm64.md` および `docs/benchmarks/2026-12-15-adr0118-baseline-ci-linux-x64.md`（`sofel` コミット `7844816f`、HarfBuzz `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`、FreeType `37515cf56ba3349656049edbed89ffc6f6466f2d`、2026-12-18 参照）。
- [P5] `fc6a7684` CI `Benchmark records` 完了記録（`macos-arm64`、`linux-x64`）：https://github.com/tett23/sofel/actions/runs/50100286502 （2026-12-18 参照）。
- [P6] 関連 ADR 群：`docs/adr/0242-include-nested-lookups-in-prepared-chain-rules.md` 〜 `docs/adr/0252-fast-validation-charstring-check-and-selective-layout-accel.md`（2026-12-18 参照）。
- [P7] `fc6a7684` 計測生データ一式：[2026-12-18-post-adr0252-bench/raw/](2026-12-18-post-adr0252-bench/raw/) 配下の `bench-post-adr0252.tsv`、`diverse-post-adr0252.txt`、`diverse-micro-post-adr0252.txt`、`post-adr0252-alloc-summary.tsv`、`post-adr0252-alloc-stacks.tsv`、`post-adr0252-key-timings.tsv`（2026-12-18 採取）。
