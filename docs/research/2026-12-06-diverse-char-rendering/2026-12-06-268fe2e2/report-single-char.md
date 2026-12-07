# 単体描画ベンチマークと CPU プロファイル報告

本報告は、`origin/HEAD` (`268fe2e2`) の単体文字描画について、ランダムなフォントおよび文字体系から抽出した全て異なる `1` から `100,000` 文字の描画性能と CPU ボトルネックをまとめたものである。
単体描画の計測では、1 文字ごとにグリフ ID の解決からラスタライズまでを実行し、キャッシュ有無、ヒンティング方式、カラーグリフ形式、シェイプ計画有無の影響を切り分けた。
文字列シェイプからキャンバス合成までを含む計測は [文字列描画ベンチマーク報告](./report-string-rendering.md) に、ヒープ確保量とコールサイト分析は [cargo-instruments プロファイル報告](./report-instruments-alloc-and-cpu.md) にそれぞれ分離して記載した。
さらに、HarfBuzz と FreeType が内部で採用している具体的な高速化手法との対比は [HarfBuzz および FreeType の最適化調査報告](./report-hb-ft-optimizations.md) にまとめた。

## 計測条件とコーパス構成

計測コーパスはシステムおよび [取得スクリプト](../fetch-fonts.sh) が取得した 458 ファイルから抽出した 982 フェイスで構成され、描画不能な 1 フェイスを除いた全フェイスが対象である。
フェイス形式の内訳は `glyf_static` 660、`cff_static` 251、`glyf_var` 58、`cff2_var` 10、`bitmap_or_svg_only` 3 である。
コーパス全体で描画可能な異なる Unicode 符号点は 154,792 個あり、171 種類の文字体系と 1,439 個の異なるカラーグリフ符号点が含まれる。
また、カラーグリフのエントリ総数は `cbdt` 2,869、`colrv1` 2,865、`sbix` 2,795、`colrv0` 2 である。

再現用ハーネスは [run-bench.sh](../run-bench.sh) から一括実行でき、Rust 側の計測本体は [main.rs](../src/main.rs)、C 側比較シムは [ref_shim.c](../c/ref_shim.c) と [build-c.sh](../build-c.sh) にある。
ベンチマークの標準出力は [bench_results.txt](./profiles/bench_results.txt) と [micro_results.txt](./profiles/micro_results.txt) に保存し、入力データセットは [batch_1.tsv](../testdata/batch_1.tsv) から [batch_100000.tsv](../testdata/batch_100000.tsv)、[outline_100000.tsv](../testdata/outline_100000.tsv)、[color_formats.tsv](../testdata/color_formats.tsv) として固定した。
解像度はすべて 32 ppem に統一し、比較対象には FreeType 2.15.0 および HarfBuzz 15.1.0 を用いた。

## 混合ワークロードのスケーリング

![単体描画のスケーリング](./chart-scaling.png)

キャッシュ済みの `sofel_mixed_cached` は、カラーグリフ約 `1.4%` とヒンティング約 `66%` を含む `100,000` 文字の混合処理において、`31.607 us/ch` を記録し、FreeType 2.15.0 (`17.185 us/ch`) の `1.839` 倍となった。
小規模バッチでは CFF テーブルのキャッシュやフォント面の参照局所性が効くため、`N = 10` から `N = 10,000` までは `16.054` から `21.386 us/ch` の範囲で推移した。
しかし、`N = 100,000` に達すると `895` フェイスへ拡散し、`COLRv1` 496 文字を含むカラーグリフ 1,365 文字とヒンティング比率の高さが重なり、`31.607 us/ch` まで増加した。
一方、1 文字ごとに `Outlines::new` を呼び出す [run_sofel_render_face_cached](../src/main.rs#L1226) (`sofel_render_face_cached`) は、`N = 100,000` で `102.725 us/ch` を要した。

| 文字数 N | `sofel_mixed_cached` | `sofel_render_face_cached` | `freetype_mixed` | `harfbuzz_mixed` (未ヒント) | `sofel / FreeType` |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 4.334 us/ch | 2.937 us/ch | 2.698 us/ch | 2.538 us/ch | 1.606x |
| 10 | 16.054 us/ch | 55.035 us/ch | 6.047 us/ch | 6.659 us/ch | 2.655x |
| 100 | 14.961 us/ch | 38.471 us/ch | 9.159 us/ch | 6.744 us/ch | 1.634x |
| 1,000 | 21.386 us/ch | 37.400 us/ch | 10.308 us/ch | 7.441 us/ch | 2.075x |
| 10,000 | 21.118 us/ch | 37.004 us/ch | 10.644 us/ch | 7.732 us/ch | 1.984x |
| 100,000 | 31.607 us/ch | 102.725 us/ch | 17.185 us/ch | 9.558 us/ch | 1.839x |

`sofel_mixed_cached` の `N = 100,000` 代表バッチの内訳は `faces = 895`、`scripts = 171`、モード別件数は `color` 1,365、`gray_unhinted` 32,905、`hinted_auto` 32,780、`hinted_native` 32,950 である。
また、カラー形式の内訳は `cbdt` 414、`colrv1` 496、`sbix` 455 であり、総画素数は `sofel` が 77,602,593 px、FreeType が 84,418,762 px であった。
なお、HarfBuzz 単体のラスタライザ (`hb-raster`) はヒント処理を行わないため、輪郭文字は未ヒントで描画した参考値となる。

## 輪郭およびヒンティングとカラー形式の 1 対 1 比較

![ヒンティング別およびカラー形式別の比較](./chart-color-hinting-comparison.png)

同一文字集合に対する純粋な 1 対 1 比較では、未ヒント輪郭描画において `sofel` は `N = 1,000` 以降で FreeType を一貫して上回った。
`N = 100,000` の `GrayUnhinted` における 1 文字あたり処理時間は、`sofel_unhinted` が `10.475 us/ch` であるのに対し、FreeType は `11.762 us/ch` (`sofel / FreeType = 0.891x`)、HarfBuzz は `8.693 us/ch` (`sofel / HarfBuzz = 1.205x`) であった。
さらに、`ShapePlan` を事前キャッシュした `sofel_shape_cached_warm` は `11.129 us/ch` に収まり、HarfBuzz のシェイプ込み描画 (`9.566 us/ch`) と比べて `1.163` 倍にとどまった。
ただし、計画を毎文字破棄して構築し直す `sofel_shape_unplanned` は `42.743 us/ch` まで悪化した。

| 比較モード (`N = 100,000`) | `sofel` | FreeType 2.15 | HarfBuzz 15.1 | `sofel` 相対比 |
| --- | ---: | ---: | ---: | ---: |
| 未ヒント輪郭 (`GrayUnhinted`) | 10.475 us/ch | 11.762 us/ch | 8.693 us/ch | FT 比 0.891x / HB 比 1.205x |
| シェイプと輪郭 (`Warm Plan`) | 11.129 us/ch | N/A | 9.566 us/ch | HB 比 1.163x |
| シェイプと輪郭 (`unplanned`) | 42.743 us/ch | N/A | N/A | Warm 比 3.841x |
| Native ヒンティング (`V40 / Default`) | 21.249 us/ch | 13.855 us/ch | 未対応 | FT 比 1.534x |
| Auto ヒンティング | 30.427 us/ch | 24.369 us/ch | 未対応 | FT 比 1.249x |

ヒンティング有効時は、特に `N = 1,000` および `N = 10,000` の中間規模で FreeType との差が開き、`NativeV40` で `2.746` 倍 (`26.013` vs `9.472 us/ch`) および `2.712` 倍、`AutoHint` で `2.482` 倍および `2.158` 倍となった。
その理由は、`N = 1,000` 以上で多様な TrueType フォントを網羅する一方、`N = 100,000` ほどには文字あたりラスタライズ負担が膨らまない帯域で固定オーバーヘッドが顕在化するためである。

カラーグリフ単体の比較では、`COLRv1` が最大の性能差を生んだ。
`colrv1` (`n = 2,000`) において `sofel` は `1834.248 us/ch` (計 `3668.4953 ms`) を要し、HarfBuzz (`38.738 us/ch`) の `47.350` 倍に達した。
なお、FreeType 単体のカラー計測では `ft_colrv1` が `ok = 0` (`fb = 2000`) となり、デフォルトの `FT_Render_Glyph` だけでは `COLRv1` のペイントツリーを描画できなかった。
また、`cbdt` (`n = 2,000`) は `sofel` `223.628 us/ch` に対し FreeType `83.636 us/ch` (`2.674x`) と HarfBuzz `102.378 us/ch` (`2.184x`)、`sbix` (`n = 2,000`) は `sofel` `91.529 us/ch` に対し FreeType `31.981 us/ch` (`2.862x`) と HarfBuzz `45.432 us/ch` (`2.015x`)、`colrv0` (`n = 2`) は `sofel` `12.938 us/ch` に対し FreeType `10.021 us/ch` (`1.291x`) と HarfBuzz `22.730 us/ch` (`0.569x`) であった。

## CPU プロファイルとボトルネック特定

![macOS sample プロファイラの処理内訳](./chart-profiler-breakdown.png)

macOS の `sample` コマンドによる 4 秒間、1 ms 間隔のサンプリング結果 ([profile_summary.txt](./profiles/profile_summary.txt)) から、`sofel` の遅延要因は輪郭ラスタライズ本体ではなく、4 箇所の重複パースおよび都度検証処理に集中していることが判明した。
具体的には、`N = 100,000` の `sofel_mixed_cached` ループ内 (`2,851` サンプル、[profile_sofel_mixed_cached.txt](./profiles/profile_sofel_mixed_cached.txt)) のうち、`1.365%` しか存在しないカラーグリフが CPU 時間の `30.0%` (`856` サンプル) を占め、その `82.0%` にあたる `702` サンプル (全体の `24.6%`) が `paint_any` 内部に費やされた。
さらに `tricky` 判定が全体の `11.0%` (`315` サンプル) を占めた。

### COLRv1 の v1_fits 都度検証

カラーグリフ専用の [profile_sofel_color.txt](./profiles/profile_sofel_color.txt) では、`2,960` サンプルのうち `2,552` サンプル (`86.2%`) が [Colr::v1_fits](../../../../crates/sofel-read/src/colr.rs#L1088) に伴うペイントグラフ全走査で消費された。
[render_color](../../../../crates/sofel-glyph-render/src/lib.rs#L440) から呼ばれる [colr_raster.rs](../../../../crates/sofel-glyph-render/src/colr_raster.rs#L134) は描画ごとに `v1_fits` 経路を含む検証を再実行するため、1 グリフの描画よりもフォント全体の `COLRv1` 検証コストが支配的になっている。
`COLRv1` が全体の 1.4% しかない混合ベンチマークでも `7.78 us/ch` を単独で押し上げているため、`v1_fits` 結果のフェイス単位キャッシュ化が最優先の最適化対象である。

### TrueType tricky 判定の線形走査

ヒンティング処理では、`NativeV40` (`2,873` サンプル、[profile_sofel_hint_native.txt](./profiles/profile_sofel_hint_native.txt)) の `40.3%` (`1,159` サンプル)、および `AutoHint` (`2,881` サンプル、[profile_sofel_hint_auto.txt](./profiles/profile_sofel_hint_auto.txt)) の `35.5%` (`1,022` サンプル) を [tt_policy::tricky](../../../../crates/sofel-outline/src/tt_policy.rs#L125) が消費した。
この関数は TrueType インタプリタ準備 ([tt_hint.rs](../../../../crates/sofel-outline/src/tt_hint.rs#L633)) と自動ヒント入口 ([autofit/mod.rs](../../../../crates/sofel-outline/src/autofit/mod.rs#L837)) の双方から毎グリフ呼び出され、`sfnt` の `name` テーブルを先頭から末尾まで毎回走査している。
この文字列判定を `Outlines` または `AutoHintCache` 構築時に 1 回だけ計算して保持すれば、混合モード全体の `11.0%` (`3.49 us/ch`) を直接削減できる。

### CFF インスタンス構築および ShapePlan 構築

フェイス都度生成を含む API とシェイプ計画のコストは、単体モードのプロファイルおよびマイクロベンチマーク ([micro_results.txt](./profiles/micro_results.txt)) の双方で明確に裏付けられた。
`sofel_render_face_cached` ([profile_sofel_render_face_cached.txt](./profiles/profile_sofel_render_face_cached.txt)) では、`2,918` サンプルのうち `2,568` サンプル (`88.0%`) が [Outlines::new](../../../../crates/sofel-outline/src/lib.rs#L578) と [Cff::new](../../../../crates/sofel-font/src/cff.rs#L298) で占められた。
マイクロベンチマークでも、`Cff::new` の 100,000 回反復は `9047.185 ms` (`90.472 us/ch`) を要したのに対し、`AutoHintCache::new` (895 フェイス) は `228.699 ms` (`255.529 us/face`)、`HbExtents::new` (100,000 回) は `103.582 ms` (`1.036 us/ch`) であった。
一方、計画未キャッシュの `sofel_shape_unplanned` ([profile_sofel_shape_unplanned.txt](./profiles/profile_sofel_shape_unplanned.txt)) では、`2,727` サンプルのうち [Layout::new](../../../../crates/sofel-shape/src/layout/mod.rs#L516) が `30.2%` (`824` サンプル)、AAT 状態表解析が `26.3%` (`716` サンプル) を占め、[ShapePlan::new](../../../../crates/sofel-shape/src/plan.rs#L399) を含む計画構築全体がボトルネックとなっていた。
逆に、計画キャッシュ済みの `GrayUnhinted` ([profile_sofel_outline_cached.txt](./profiles/profile_sofel_outline_cached.txt)) ではラスタライズ (`55.8%`) と CFF ロード (`35.3%`) と `glyf` ロード (`5.0%`) に時間が正しく配分されており、輪郭描画コア自体は非常に高速である。

<details>
<summary>プロファイル生データおよびテストデータ一覧</summary>

- 単体混合プロファイル: [sofel_mixed_cached](./profiles/profile_sofel_mixed_cached.txt)、[freetype_mixed](./profiles/profile_freetype_mixed.txt)、[harfbuzz_mixed](./profiles/profile_harfbuzz_mixed.txt)
- 単体単一モードプロファイル: [outline_cached](./profiles/profile_sofel_outline_cached.txt)、[render_face_cached](./profiles/profile_sofel_render_face_cached.txt)、[shape_unplanned](./profiles/profile_sofel_shape_unplanned.txt)、[hint_native](./profiles/profile_sofel_hint_native.txt)、[hint_auto](./profiles/profile_sofel_hint_auto.txt)、[color](./profiles/profile_sofel_color.txt)
- 保存済みテストデータ: [batch_1](../testdata/batch_1.tsv)、[batch_10](../testdata/batch_10.tsv)、[batch_100](../testdata/batch_100.tsv)、[batch_1000](../testdata/batch_1000.tsv)、[batch_10000](../testdata/batch_10000.tsv)、[batch_100000](../testdata/batch_100000.tsv)、[outline_100000](../testdata/outline_100000.tsv)、[color_formats](../testdata/color_formats.tsv)

</details>
