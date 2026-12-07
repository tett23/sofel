# 文字列描画ベンチマークと HarfBuzz および FreeType 連携比較

本報告は、`origin/HEAD` (`268fe2e2`) を用いて、複数文字からなる文字列をシェイプからラスタライズおよび行キャンバス合成まで一貫処理したときの性能を比較したものである。
単体文字の計測は [単体描画報告](./report-single-char.md) に、ヒープ確保と関数別時間は [cargo-instruments プロファイル報告](./report-instruments-alloc-and-cpu.md) に、上流の最適化機構調査は [HarfBuzz および FreeType の最適化調査報告](./report-hb-ft-optimizations.md) にまとめた。
結論として、未ヒント文字列描画の `N = 100,000` において、`sofel` は `10.890 us/ch` を達成し、実運用標準の組合わせである HarfBuzz 15.1.0 + FreeType 2.15.0 (`HB + FT` の `11.956 us/ch`) より約 `9%` 高速に動作した。

## 文字列ベンチマークの設計とテストデータ

文字列テストデータは [sample_string_runs](../src/main.rs#L721) の前段処理として、(文字体系 `script`, フォントフェイス `face`) ペアのプールから 1 ランあたり `8` から `32` 文字を無作為抽出し、バッチ全体で全ての符号点が重複しないように生成した。
未ヒント輪郭専用のデータセットは [string_outline_100000.tsv](../testdata/string_outline_100000.tsv)、ヒントとカラーグリフを混在させたデータセットは [string_mixed_100000.tsv](../testdata/string_mixed_100000.tsv) として保存した。

`sofel` 側の計測関数 [run_sofel_string](../src/main.rs#L1766) は、`sofel-cli` の [text_image.rs](../../../../crates/sofel-cli/src/text_image.rs) と同一の手順で `UnicodeBuffer` 構築、`SegmentProperties::default().guess`、`ShapePlan::new`、`shape_with_extents`、グリフ描画、およびベースライン合わせアルファ合成を共通行キャンバスへ実行する。
比較用の `HB + FT` 連携 [run_hb_ft_string](../src/main.rs#L1922) は [ref_shim.c](../c/ref_shim.c#L451) にて `hb_ft_font_create_referenced` と FreeType グリフ描画を呼び出し、HarfBuzz 単体 [run_hb_string](../src/main.rs#L1977) は [ref_shim.c](../c/ref_shim.c#L524) にて `hb-raster` で同じ行キャンバスへ合成する。
ビルドスクリプト [build-c.sh](../build-c.sh) には `-DHAVE_FREETYPE` を有効化し、`hb-ft` 連携を含めて静的リンクした。

## 未ヒント文字列と混合文字列の計測結果

![文字列描画のスケーリングと処理段階内訳](./chart-string-comparison.png)

未ヒント文字列 (`4. String Outline Runs`) では、`N = 1,000` 以降で計画キャッシュ済みの `sofel_string_unhint_warm` が `HB + FT` 組合せを継続的に上回った。
具体的には、`N = 100,000` (`5,295` ラン、`641` フェイス、`171` 文字体系) において `sofel` が `10.890 us/ch` (計 `1088.9541 ms`、`91,831.2 ch/s`) を記録し、`HB + FT` の `11.956 us/ch` (`1195.6037 ms`) に対して `0.911` 倍となった。
さらに、ランごとに計画を作り直す `sofel_string_unplanned` でも `13.674 us/ch` (`warm` 比 `1.256` 倍) にとどまり、単体描画の `42.743 us/ch` から大幅に平準化された。
これは、`8` から `32` 文字のラン単位で `ShapePlan::new` のコストが償却されるためである。

| 文字数 N | `sofel` 未ヒント (Warm) | `sofel` 未ヒント (未計画) | `HB + FT` 未ヒント | `HB` 単体 未ヒント | `sofel(Warm) / HB+FT` |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 4.081 us/ch | 8.606 us/ch | 3.242 us/ch | 3.836 us/ch | 1.259x |
| 10 | 2.391 us/ch | 2.852 us/ch | 2.313 us/ch | 3.018 us/ch | 1.034x |
| 100 | 6.138 us/ch | 7.273 us/ch | 5.371 us/ch | 4.531 us/ch | 1.143x |
| 1,000 | 5.224 us/ch | 6.785 us/ch | 5.820 us/ch | 5.470 us/ch | 0.898x |
| 10,000 | 5.562 us/ch | 6.550 us/ch | 5.911 us/ch | 5.500 us/ch | 0.941x |
| 100,000 | 10.890 us/ch | 13.674 us/ch | 11.956 us/ch | 9.502 us/ch | 0.911x |

一方、混合文字列 (`5. Mixed String Run`) では `sofel` が `N = 100,000` で `30.967 us/ch` (計 `3096.6542 ms`) を記録し、`HB + FT` (`17.437 us/ch`) の `1.776` 倍、HarfBuzz 単体 (`10.315 us/ch`、ただし輪郭は未ヒント) の `3.002` 倍となった。
注目すべき点は中間規模バッチの急峻な悪化であり、`N = 1,000` で `63.265 us/ch` (`HB + FT` 比 `6.014` 倍)、`N = 10,000` で `68.396 us/ch` (`HB + FT` 比 `6.439` 倍) まで跳ね上がった。
このスパイクは、`N = 10,000` バッチにおいて `color` 500 文字の中に `colrv1` が `193` 文字 (`1.93%`) 含まれた結果であり、`N = 100,000` (`5,331` ラン、`633` フェイス、`colrv1` `437` 文字 = `0.44%`) よりも `COLRv1` 比率が高かったためである。

| 文字数 N | `sofel` 混合 (Warm) | `HB + FT` 混合 | `HB` 単体 混合 (未ヒント) | `sofel / HB+FT` | 代表バッチの `colrv1` 件数 |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 4.600 us/ch | 3.326 us/ch | 3.839 us/ch | 1.383x | 0 |
| 10 | 25.625 us/ch | 14.423 us/ch | 12.197 us/ch | 1.777x | 0 (`cbdt: 1`) |
| 100 | 24.812 us/ch | 13.008 us/ch | 9.291 us/ch | 1.907x | 0 (`cbdt: 5`) |
| 1,000 | 63.265 us/ch | 10.519 us/ch | 8.308 us/ch | 6.014x | 1 (`cbdt: 49`) |
| 10,000 | 68.396 us/ch | 10.622 us/ch | 8.477 us/ch | 6.439x | 193 (`591` ラン中) |
| 100,000 | 30.967 us/ch | 17.437 us/ch | 10.315 us/ch | 1.776x | 437 (`5,331` ラン中) |

出力ピクセル数を確認すると、`N = 100,000` 未ヒント文字列で `sofel` は 94,069,177 px、`HB + FT` は 94,064,986 px (`ok = 99,483` vs `99,470`) であり、シェイプされたグリフ系列とラスタ面積は高い一致を示した。
混合文字列の `N = 100,000` では、FreeType 側が `COLRv1` 非対応でフォールバックが増えたため `HB + FT` が `ok = 99,034` (`fb = 1,254`)、これに対し `sofel` と `HB` 単体はともに `ok = 99,506` (`fb = 782`) を描画した。

## 文字列処理内の CPU 内訳比較

`N = 100,000` の文字列モードを macOS `sample` で 4 秒間計測した結果は、上記の性能差を処理段階ごとに正確に説明している。
未ヒント文字列の [profile_sofel_string_unhinted.txt](./profiles/profile_sofel_string_unhinted.txt) (`3,127` サンプル) では、ラスタライズが `51.4%` (`5.59 us/ch`)、輪郭ロードが `36.1%` (`3.94 us/ch`)、`ShapePlan` 構築が `6.1%` (`0.66 us/ch`)、シェイプ実行が `3.4%` (`0.37 us/ch`)、キャンバス合成とループ制御が `3.1%` (`0.33 us/ch`) であった。
対する [profile_hb_ft_string_unhinted.txt](./profiles/profile_hb_ft_string_unhinted.txt) (`3,083` サンプル) では、FreeType ラスタライズ (`ft_smooth`) が `55.4%` (`6.63 us/ch`)、輪郭ロード (`FT_Load_Glyph`) が `31.9%` (`3.82 us/ch`)、HarfBuzz シェイプが `5.6%` (`0.67 us/ch`)、キャンバス合成が `7.0%` (`0.84 us/ch`) であった。
輪郭ロード時間は両者ほぼ同等 (`3.94` vs `3.82 us/ch`) である一方、ラスタライズと合成の合計で `sofel` が約 `1.55 us/ch` 有利であり、これが総合 `9%` の優位につながった。

一方、混合文字列の [profile_sofel_string_mixed.txt](./profiles/profile_sofel_string_mixed.txt) (`3,155` サンプル) では、ここでも単体描画と同じボトルネックが支配した。
カラー全体の `paint_any` 検証が `22.8%` (`7.07 us/ch`) と Color PNG ほかが `6.2%` (`1.93 us/ch`) を占め、ヒンティングの `tricky` 判定が `9.8%` (`3.04 us/ch`)、`AutoHint` 本体が `23.3%` (`7.22 us/ch`)、`NativeHint` 本体が `8.9%` (`2.75 us/ch`) となった。
それ以外の輪郭ロード (`6.1%` = `1.89 us/ch`)、ラスタライズ (`18.2%` = `5.62 us/ch`)、シェイプ計画と実行 (`3.3%` = `1.01 us/ch`)、合成 (`1.4%` = `0.42 us/ch`) の合計は `8.94 us/ch` に過ぎず、`COLRv1` の再検証と `tricky` 判定だけで `10.11 us/ch` を浪費している。
[profile_hb_ft_string_mixed.txt](./profiles/profile_hb_ft_string_mixed.txt) (`3,082` サンプル) の `AutoHint` (`35.1%` = `6.12 us/ch`)、ラスタライズ (`37.2%` = `6.48 us/ch`)、輪郭ロード (`15.2%` = `2.66 us/ch`)、HarfBuzz シェイプ (`3.4%` = `0.60 us/ch`) と比較すると、シェイプおよびラスタライズの基盤を維持したままカラー検証と `tricky` 判定を取り除けば、`HB + FT` と対等以上の水準に到達する見込みが高い。

<details>
<summary>文字列プロファイル生データおよび参照ファイル一覧</summary>

- `sample` プロファイル: [sofel_string_unhinted](./profiles/profile_sofel_string_unhinted.txt)、[sofel_string_mixed](./profiles/profile_sofel_string_mixed.txt)、[hb_ft_string_unhinted](./profiles/profile_hb_ft_string_unhinted.txt)、[hb_ft_string_mixed](./profiles/profile_hb_ft_string_mixed.txt)、[hb_string_mixed](./profiles/profile_hb_string_mixed.txt)
- 文字列ベンチマーク実装: [run_sofel_string](../src/main.rs#L1766)、[run_hb_ft_string](../src/main.rs#L1922)、[run_hb_string](../src/main.rs#L1977)、[rhb_ft_render_string](../c/ref_shim.c#L451)、[rhb_render_string](../c/ref_shim.c#L524)
- 保存済みテストデータ: [string_outline_100000.tsv](../testdata/string_outline_100000.tsv)、[string_mixed_100000.tsv](../testdata/string_mixed_100000.tsv)

</details>
