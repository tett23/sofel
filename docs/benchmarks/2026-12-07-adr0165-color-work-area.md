# カラー描画の作業領域の再利用の前後比較

[root ADR 0165](../adr/0165-reuse-color-rendering-work-area.md) の受けいれ条件 A2 を確かめるため、変更の前と後の `sofel-bench` を同じ機械で交互に測った。
この記録の結論は、計測の揺れが変化より大きく、A2 を満たしたとも満たさないとも判定できない、である。
同じ機械では、ほかの作業（ほかのエージェントのビルドとテスト）が同時に動いていた。

## 条件

- 機械：Apple M1 Max（10コア）、メモリ64 GB、macOS 27.0。CPU の固定はしていない。
- ツールチェーン：rustc 1.99.1、`cargo build --release --manifest-path bench/Cargo.toml`。
- A（変更の前）：`f7ba9fb0` のソースに、`bench/` の項目 `render_color raster {ppem}px` だけを足したもの。項目は `render_color` を呼ぶ。
- B（変更の後）：`b59b805d`。同じ項目が `render_color_with` を1つの `ColorScratch` で呼ぶ。
- 項目 `render_color raster 32px` と `96px` は、COLRv1、CBDT、sbix のどれかを持つ `COLOR_FONTS` のフォントで、全グリフを描き、画素の和を返す。
- FreeType と HarfBuzz の C ライブラリは両方とも同じ `target/bench-c`（`bench/build-c.sh aarch64-apple-darwin`）を使った。
- 計測は `bench/src/harness.rs` の既定（1回の束は10 ms以上、ウォームアップ3回、計測30回）で、表の値は1回あたりの µs の中央値である。
- 計測の間は、ほかのエージェントとの共有のロック（`/private/tmp/claude-501/bench.lock`）を取り、ほかの計測とは重ねていない。

## 画素が変わらないことの確かめ

A と B の `render_color`、および B の `render_color_with`（1つの `ColorScratch` を持ち回す）で、11個のカラーフォント（COLRv0、COLRv1、CBDT、sbix、SVG を含む）の先頭3000グリフまでを13、32、96 ppem で描いた。
結果の種類、箱、画素のハッシュは、フォントごとに3つとも一致した。

## 1回目：`--filter raster` を A、B、B、A の順に1回ずつ

コマンドは `sofel-bench --filter raster --testdata target/testdata` で、2026-12-07T10:18:01Z から10:37:18Z まで測った。
表の値は各回の中央値 ± 中央絶対偏差（µs）で、B/A は B の2回の平均を A の2回の平均で割った値である。

| 項目 | フォント | A1 | B1 | B2 | A2 | B/A |
|---|---|---:|---:|---:|---:|---:|
| raster 12px | SourceSansPro-Regular | 20661.0 ±2817.7 | 10642.3 ±2250.8 | 76414.1 ±42055.7 | 11709.1 ±2580.4 | 2.689 |
| raster 24px | SourceSansPro-Regular | 23218.1 ±1994.3 | 15904.7 ±6090.6 | 35008.1 ±21616.2 | 16868.3 ±6217.6 | 1.270 |
| raster 48px | SourceSansPro-Regular | 24333.0 ±1919.4 | 29326.1 ±16204.1 | 45384.1 ±15716.5 | 19372.7 ±6247.7 | 1.709 |
| raster 96px | SourceSansPro-Regular | 44054.0 ±6061.8 | 25613.0 ±2242.2 | 55666.0 ±9863.3 | 36971.0 ±9642.7 | 1.003 |
| render_color raster 32px | extra/color-cff | 2232.6 ±1468.8 | 1032.7 ±410.5 | 763.0 ±71.3 | 916.0 ±180.3 | 0.570 |
| render_color raster 96px | extra/color-cff | 17121.0 ±11032.1 | 18915.0 ±13404.7 | 7814.1 ±1577.0 | 10921.7 ±4549.5 | 0.953 |
| render_color raster 32px | extra/color-sbix | 7459.4 ±4667.7 | 10799.4 ±8189.8 | 4109.6 ±969.8 | 5959.2 ±2899.4 | 1.111 |
| render_color raster 96px | extra/color-sbix | 15849.3 ±11093.6 | 12818.3 ±9094.4 | 7638.6 ±1834.3 | 3805.5 ±31.5 | 1.041 |
| COLRv0 raster 12px | TwemojiMozilla.subset | 44.1 ±24.2 | 67.7 ±48.0 | 29.8 ±7.7 | 23.4 ±3.8 | 1.444 |
| COLRv0 raster 24px | TwemojiMozilla.subset | 32.0 ±0.1 | 37.4 ±11.3 | 43.7 ±9.6 | 72.8 ±40.8 | 0.774 |
| COLRv0 raster 48px | TwemojiMozilla.subset | 185.0 ±123.2 | 166.5 ±111.5 | 78.6 ±15.6 | 156.7 ±89.5 | 0.717 |
| COLRv0 raster 12px | test_glyphs-glyf_colr_1 | 113.7 ±1.8 | 97.0 ±6.1 | 113.1 ±1.2 | 439.2 ±268.8 | 0.380 |
| COLRv0 raster 24px | test_glyphs-glyf_colr_1 | 262.5 ±74.6 | 168.3 ±1.8 | 284.2 ±74.0 | 410.3 ±222.3 | 0.673 |
| COLRv0 raster 48px | test_glyphs-glyf_colr_1 | 798.5 ±292.5 | 879.7 ±563.3 | 480.2 ±107.0 | 375.2 ±1.9 | 1.159 |
| render_color raster 32px | test_glyphs-glyf_colr_1 | 9509.6 ±1033.9 | 5021.2 ±505.6 | 8628.8 ±2371.7 | 17974.6 ±9451.2 | 0.497 |
| render_color raster 96px | test_glyphs-glyf_colr_1 | 98356.2 ±19951.0 | 100411.9 ±22438.6 | 91925.5 ±9803.0 | 177582.9 ±31530.4 | 0.697 |
| render_color raster 32px | noto_handwriting-glyf_colr_1 | 2102.0 ±797.5 | 2034.9 ±964.0 | 1786.5 ±583.7 | 3759.4 ±2329.6 | 0.652 |
| render_color raster 96px | noto_handwriting-glyf_colr_1 | 12133.7 ±1747.6 | 17553.8 ±6291.6 | 14315.9 ±2840.6 | 42937.3 ±21667.5 | 0.579 |
| render_color raster 32px | NotoColorEmoji.subset | 2185.7 ±226.9 | 3099.8 ±1144.3 | 2342.5 ±586.6 | 4565.4 ±2787.3 | 0.806 |
| render_color raster 96px | NotoColorEmoji.subset | 3157.5 ±737.3 | 2743.8 ±582.3 | 3331.6 ±915.4 | 10379.8 ±2587.1 | 0.449 |
| render_color raster 32px | noto_handwriting-sbix | 2363.9 ±264.8 | 2386.7 ±465.5 | 3358.5 ±802.9 | 5506.5 ±3127.4 | 0.730 |
| render_color raster 96px | noto_handwriting-sbix | 3201.7 ±344.9 | 2620.4 ±12.4 | 4162.7 ±1226.0 | 5446.2 ±2208.4 | 0.784 |

輪郭の描画（`raster`）は変更していない経路だが、同じ実行の輪郭の項目の B/A は0.391〜2.689に散らばった。

## 2回目：項目を絞った A、B、B、A を3組

`--filter render_color`、`--filter COLRv0`、`--filter SourceSansPro` のそれぞれで、A、B、B、A を3組（合わせて A と B を6回ずつ）測った。
2026-12-07T10:37:39Z から10:56:03Z まで測った。
表の値は、各回の中央値の、6回の中央値である。範囲は6回の中央値の最小と最大である。

| 項目 | フォント | A の中央値 µs（6回） | B の中央値 µs（6回） | B÷A | A の範囲 | B の範囲 |
| --- | --- | ---: | ---: | ---: | --- | --- |
| COLRv0 raster 12px | TwemojiMozilla.subset | 27.7 | 28.3 | 1.022 | 23.7〜44.6 | 21.7〜46.4 |
| COLRv0 raster 24px | TwemojiMozilla.subset | 38.4 | 45.3 | 1.180 | 28.6〜91.6 | 32.0〜129.8 |
| COLRv0 raster 48px | TwemojiMozilla.subset | 97.5 | 91.1 | 0.934 | 61.6〜121.8 | 61.4〜162.8 |
| COLRv0 raster 12px | test_glyphs-glyf_colr_1 | 129.5 | 119.4 | 0.922 | 101.0〜158.0 | 100.4〜132.2 |
| COLRv0 raster 24px | test_glyphs-glyf_colr_1 | 254.2 | 276.0 | 1.086 | 178.9〜861.8 | 178.1〜549.3 |
| COLRv0 raster 48px | test_glyphs-glyf_colr_1 | 520.6 | 557.2 | 1.070 | 380.5〜1601.8 | 372.9〜750.1 |
| outline unscaled | SourceSansPro-Regular | 11939.0 | 16750.3 | 1.403 | 7692.3〜47533.6 | 7507.8〜29892.4 |
| outline 48px | SourceSansPro-Regular | 16422.0 | 21498.9 | 1.309 | 12364.2〜25631.3 | 14308.3〜37045.9 |
| raster 12px | SourceSansPro-Regular | 42366.7 | 29685.9 | 0.701 | 18928.3〜48959.8 | 13665.4〜41323.7 |
| raster 24px | SourceSansPro-Regular | 26740.4 | 33924.3 | 1.269 | 11422.5〜84038.4 | 25174.8〜44852.4 |
| raster 48px | SourceSansPro-Regular | 44870.9 | 42739.2 | 0.952 | 19467.6〜98284.4 | 31203.6〜65460.5 |
| raster 96px | SourceSansPro-Regular | 59071.9 | 89187.7 | 1.510 | 44151.5〜156638.5 | 44088.2〜191390.9 |
| render_color raster 32px | extra/color-cff | 2241.9 | 1273.0 | 0.568 | 1546.6〜2438.3 | 624.7〜2750.4 |
| render_color raster 96px | extra/color-cff | 15779.9 | 14415.5 | 0.914 | 10351.5〜20816.5 | 9470.0〜32206.8 |
| render_color raster 32px | extra/color-sbix | 8394.0 | 4726.3 | 0.563 | 2739.8〜17404.3 | 3815.4〜15747.5 |
| render_color raster 96px | extra/color-sbix | 12753.8 | 11859.9 | 0.930 | 4202.3〜23090.1 | 5495.0〜19917.8 |
| render_color raster 32px | test_glyphs-glyf_colr_1 | 24676.2 | 9701.0 | 0.393 | 8517.8〜56864.6 | 5586.3〜36900.7 |
| render_color raster 96px | test_glyphs-glyf_colr_1 | 195097.0 | 196784.9 | 1.009 | 151748.8〜448083.6 | 76838.6〜286328.2 |
| render_color raster 32px | noto_handwriting-glyf_colr_1 | 3859.9 | 1997.5 | 0.517 | 1528.1〜7414.7 | 968.9〜3934.9 |
| render_color raster 96px | noto_handwriting-glyf_colr_1 | 25903.0 | 18588.8 | 0.718 | 10022.5〜68782.5 | 7261.3〜46896.7 |
| render_color raster 32px | NotoColorEmoji.subset | 2274.4 | 2653.9 | 1.167 | 1654.4〜8824.9 | 2337.8〜8968.6 |
| render_color raster 96px | NotoColorEmoji.subset | 6029.6 | 9163.8 | 1.520 | 3546.2〜10210.9 | 4947.4〜10442.3 |
| render_color raster 32px | noto_handwriting-sbix | 5822.4 | 6033.4 | 1.036 | 2556.2〜8608.0 | 1920.5〜17211.5 |
| render_color raster 96px | noto_handwriting-sbix | 6072.8 | 7952.6 | 1.310 | 3651.6〜13725.6 | 4152.4〜20882.1 |

## 読み方

COLRv1 の4項目（color-cff 32px、test_glyphs-glyf_colr_1 32px、noto_handwriting-glyf_colr_1 の32px と96px）は、1回目と2回目の両方で B が短く、B÷A は0.39〜0.72だった。
一方で、CBDT と sbix（NotoColorEmoji.subset、noto_handwriting-sbix）は2回目で B が長く（1.04〜1.52）、1回目では短かった（0.45〜0.81）。
同じ版どうしの6回の範囲は、多くの項目で2倍から5倍に開いている。
変更していない輪郭の描画（SourceSansPro の `raster`、`outline`）でも B÷A は0.70〜1.51に散らばった。
そのため、この機械のこの時間の計測では、A2 の「短くなる」と「繰り返しの揺れを超える退行が無い」のどちらも判定できない。
[root ADR 0165](../adr/0165-reuse-color-rendering-work-area.md) の状態は `accepted-pending` のままとし、A2 は負荷の無い機械か CI のランナーで測り直す。
