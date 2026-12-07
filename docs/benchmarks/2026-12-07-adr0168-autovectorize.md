# 画素と展開のループの書きかえの前後比較

[root ADR 0168](../adr/0168-autovectorize-pixel-loops.md) の受けいれ条件 A2 を確かめるため、書きかえの項目ごとに、変更の前と後の `sofel-bench` を同じ機械で交互に測った。
この記録の結論は次のとおりである。
6つの項目は、どれも対象の中央値が短くなったので、すべて取り込む。
ただし、計測の揺れが大きく、A2 の後半の「ほかの項目に、繰り返しの揺れを超える退行が無い」は、この機械では判定できない。
同じ機械では、ほかの作業（ほかのエージェントのビルドとテスト）が同時に動いていた。

## 条件

- 機械：Apple M1 Max（10コア）、メモリ64 GB、macOS 27.0。CPU の固定はしていない。
- ツールチェーン：rustc 1.99.1、`cargo build --release --manifest-path bench/Cargo.toml`。
- 版：項目ごとに1つのコミットで書きかえ、その直前のコミットを A（変更の前）、そのコミットを B（変更の後）とした。版ごとに `sofel-bench` をビルドして、別のファイルに写してから測った。

| 項目 | A | B | 書きかえた関数 |
| --- | --- | --- | --- |
| PNG | `e63ca9e8` | `dfc787f5` | `sofel-png` の乗算済みの変換と `Pass::draw` |
| raster | `dfc787f5` | `37bc5993` | `sofel-raster` の `mul_div255` と `blend_layer` |
| render | `37bc5993` | `7b950204` | `sofel-glyph-render` の `intersect_rect` と PopGroup（`composite_span`） |
| bitmap | `7b950204` | `46f413fc` | `sofel-bitmap` の `convert_bitmap` と太字化 |
| inflate | `46f413fc` | `7be60a9c` | `sofel-inflate` の `adler32` と LZ77 の一致のコピー |
| brotli | `7be60a9c` | `408dfa97` | `sofel-brotli` の後方参照のコピー |

- `e63ca9e8` は、`bench/` に [root ADR 0168](../adr/0168-autovectorize-pixel-loops.md) の項目（フォントの列が `ADR 0168` のもの）を足したコミットである。どの版も同じ項目を持つ。
  - "PNG decode" は、wuffs の PNG の試験データと `HarfBuzz.png` を `decode_into` で展開する。"PNG decode strikes" は、NotoColorEmoji.subset と noto_handwriting-sbix の CBDT と sbix の PNG を、`decode_for_paint_into` で展開する。
  - "inflate" は、wuffs の zlib と gzip の試験データと、上の PNG の IDAT を展開する。"WOFF2 decode" は、`spleen-8x16.woff2` を展開する。
  - "bitmap convert" と "bitmap embolden" は、256×256 の Mono、Gray2、Gray4、Gray、Lcd、Bgra のビットマップ（行の間隔の正と負）を変換し、太字化する。
  - COLRv1 の描画は、[root ADR 0165](../adr/0165-reuse-color-rendering-work-area.md) で足した "render_color raster" を使う。
- FreeType と HarfBuzz の C ライブラリは、どの版も同じ `target/bench-c`（`bench/build-c.sh aarch64-apple-darwin`）を使った。
- 計測は `bench/src/harness.rs` の既定（1回の束は10 ms以上、ウォームアップ3回、計測30回）で、1回の実行の値は1回あたりの µs の中央値である。
- 1組は A、B、B、A の順の4回の実行である。計測の間は、ほかのエージェントとの共有のロック（`/private/tmp/claude-501/bench.lock`）を取り、ほかの計測とは重ねていない。

出力が変わらないことは、計測ではなくテストで確かめた。
各項目のコミットは、書きかえる前の関数をテストの中に写し、書きかえた関数と同じ入力で比べるテスト（`adr0168_i1_...`）と、式の入力の全組を比べるテスト（`adr0168_i2_...`）を持つ。

## 1回目：項目ごとに3組

各項目を3組（A と B を6回ずつ）測った。
2026-12-07T11:23:22Z から11:36:22Z まで測った。
表の値は、各回の中央値の、6回の中央値である。
範囲は、6回の中央値の最小と最大である。
表には、各項目の対象の行だけを載せた。

| 項目 | 対象 | フォント | A µs | B µs | B÷A | A の範囲 | B の範囲 |
| --- | --- | --- | ---: | ---: | ---: | --- | --- |
| PNG | PNG decode | `ADR 0168` | 30840.2 | 32949.1 | 1.068 | 27157.4〜57250.0 | 23617.2〜67854.8 |
| PNG | PNG decode strikes | `ADR 0168` | 8182.1 | 6957.4 | 0.850 | 6840.5〜8626.5 | 6264.9〜11573.2 |
| raster | COLRv0 raster 12px | TwemojiMozilla.subset | 33.6 | 35.0 | 1.043 | 22.9〜73.1 | 24.9〜36.6 |
| raster | COLRv0 raster 24px | TwemojiMozilla.subset | 47.2 | 46.2 | 0.980 | 34.8〜76.5 | 40.5〜55.8 |
| raster | COLRv0 raster 48px | TwemojiMozilla.subset | 102.3 | 89.0 | 0.869 | 79.6〜184.2 | 63.3〜100.1 |
| raster | COLRv0 raster 12px | test_glyphs-glyf_colr_1 | 179.1 | 176.2 | 0.984 | 148.9〜215.8 | 126.2〜203.3 |
| raster | COLRv0 raster 24px | test_glyphs-glyf_colr_1 | 290.5 | 277.6 | 0.956 | 188.2〜771.6 | 211.9〜411.7 |
| raster | COLRv0 raster 48px | test_glyphs-glyf_colr_1 | 695.2 | 559.2 | 0.804 | 374.5〜1158.5 | 418.5〜639.5 |
| render | render_color raster 32px | extra/color-cff | 744.5 | 762.4 | 1.024 | 481.1〜1562.1 | 616.3〜943.2 |
| render | render_color raster 96px | extra/color-cff | 6417.6 | 5510.9 | 0.859 | 4236.2〜13000.4 | 5151.8〜10478.6 |
| render | render_color raster 32px | test_glyphs-glyf_colr_1 | 5425.3 | 5446.9 | 1.004 | 4193.7〜10008.4 | 4209.0〜20921.0 |
| render | render_color raster 96px | test_glyphs-glyf_colr_1 | 45905.4 | 41774.7 | 0.910 | 32903.8〜64513.9 | 29411.6〜167981.3 |
| render | render_color raster 32px | noto_handwriting-glyf_colr_1 | 1225.5 | 1266.8 | 1.034 | 1005.5〜1820.3 | 908.9〜1776.7 |
| render | render_color raster 96px | noto_handwriting-glyf_colr_1 | 8844.0 | 9107.3 | 1.030 | 7093.6〜11397.2 | 6367.7〜11519.6 |
| bitmap | bitmap convert | `ADR 0168` | 1213.5 | 331.9 | 0.273 | 1052.7〜2706.0 | 250.7〜486.8 |
| bitmap | bitmap embolden | `ADR 0168` | 7821.7 | 355.0 | 0.045 | 6799.3〜14187.3 | 270.0〜605.1 |
| inflate | inflate | `ADR 0168` | 91717.8 | 86959.1 | 0.948 | 79439.0〜115119.4 | 79098.5〜96395.0 |
| inflate | PNG decode | `ADR 0168` | 22322.0 | 19828.0 | 0.888 | 21144.7〜26189.1 | 15855.9〜20781.3 |
| inflate | PNG decode strikes | `ADR 0168` | 5913.4 | 4658.9 | 0.788 | 5125.9〜6896.1 | 3989.6〜4867.1 |
| brotli | WOFF2 decode | `ADR 0168` | 1139.9 | 908.6 | 0.797 | 979.1〜3934.8 | 785.4〜1258.4 |

同じ実行の、書きかえていない経路の項目は、揺れの大きさを示す。
bitmap の組では、変えていない "PNG decode"、"PNG decode strikes"、"inflate" の B÷A が1.215〜1.268だった。
PNG の組では、変えていない "inflate" の B÷A が1.490で、PNG を展開しない "bitmap data"（CBDT と sbix の12項目、2〜8 µs）の B÷A は0.983〜1.482だった。

## 2回目：揺れの大きい項目を8組

1回目で B÷A が1に近いか1を超えた項目（PNG、raster、render）と、inflate と brotli の対象を、8組（A と B を16回ずつ）測りなおした。
フィルタは順に "PNG decode"、"COLRv0 raster"、"render_color"、"inflate"、"WOFF2" である。
2026-12-07T12:26:14Z から12:39:12Z まで測った。

表の B÷A は、16回の中央値どうしの比である。
組ごとの B÷A は、1組の中の B の2回の和を A の2回の和で割った値で、表にはその8組の中央値と範囲と、1を下回った組の数を載せた。
組ごとの比は、組の間で機械の負荷が変わっても、組の中の A と B は近い時刻に測っているので、負荷の変化の影響を受けにくい。

| 項目 | 対象 | フォント | A µs | B µs | B÷A | A の範囲 | B の範囲 | 組ごとの B÷A | その範囲 | B が短い組 |
| --- | --- | --- | ---: | ---: | ---: | --- | --- | ---: | --- | ---: |
| PNG | PNG decode | `ADR 0168` | 51579.8 | 53194.7 | 1.031 | 40392.2〜99071.4 | 38516.0〜142815.5 | 0.976 | 0.663〜1.427 | 6/8 |
| PNG | PNG decode strikes | `ADR 0168` | 14457.5 | 13470.0 | 0.932 | 11189.1〜23634.8 | 8221.2〜29548.8 | 0.883 | 0.704〜1.738 | 6/8 |
| raster | COLRv0 raster 12px | TwemojiMozilla.subset | 29.5 | 27.7 | 0.939 | 15.2〜46.8 | 16.2〜49.4 | 0.949 | 0.742〜1.090 | 4/8 |
| raster | COLRv0 raster 24px | TwemojiMozilla.subset | 43.7 | 39.0 | 0.891 | 23.8〜75.9 | 22.2〜60.3 | 0.910 | 0.736〜1.021 | 7/8 |
| raster | COLRv0 raster 48px | TwemojiMozilla.subset | 92.8 | 65.5 | 0.705 | 50.2〜217.9 | 38.8〜137.4 | 0.802 | 0.346〜1.308 | 6/8 |
| raster | COLRv0 raster 12px | test_glyphs-glyf_colr_1 | 151.1 | 149.6 | 0.990 | 84.1〜390.2 | 77.6〜302.2 | 0.935 | 0.781〜1.203 | 4/8 |
| raster | COLRv0 raster 24px | test_glyphs-glyf_colr_1 | 262.8 | 238.9 | 0.909 | 140.1〜408.5 | 132.7〜603.6 | 0.997 | 0.745〜1.324 | 4/8 |
| raster | COLRv0 raster 48px | test_glyphs-glyf_colr_1 | 500.6 | 512.0 | 1.023 | 281.2〜821.7 | 277.2〜982.7 | 1.026 | 0.822〜1.313 | 4/8 |
| render | render_color raster 32px | extra/color-cff | 718.2 | 668.7 | 0.931 | 455.6〜3029.5 | 443.5〜1958.5 | 0.948 | 0.634〜2.095 | 4/8 |
| render | render_color raster 96px | extra/color-cff | 6153.6 | 5596.8 | 0.910 | 4019.1〜13567.4 | 3790.9〜14666.1 | 0.944 | 0.586〜1.450 | 6/8 |
| render | render_color raster 32px | test_glyphs-glyf_colr_1 | 5386.8 | 5032.8 | 0.934 | 3614.5〜14335.8 | 3353.7〜30842.5 | 0.903 | 0.500〜1.894 | 7/8 |
| render | render_color raster 96px | test_glyphs-glyf_colr_1 | 41102.4 | 36357.4 | 0.885 | 28735.1〜114990.4 | 25817.4〜273125.5 | 0.921 | 0.648〜1.700 | 6/8 |
| render | render_color raster 32px | noto_handwriting-glyf_colr_1 | 1109.5 | 1162.2 | 1.047 | 785.8〜2952.7 | 795.4〜6193.5 | 1.022 | 0.837〜1.827 | 4/8 |
| render | render_color raster 96px | noto_handwriting-glyf_colr_1 | 8177.4 | 8133.4 | 0.995 | 5685.6〜22741.3 | 5537.4〜61636.2 | 1.012 | 0.725〜2.596 | 4/8 |
| inflate | inflate | `ADR 0168` | 90380.4 | 85643.8 | 0.948 | 82792.6〜138065.1 | 78293.6〜117831.6 | 0.942 | 0.902〜0.993 | 8/8 |
| brotli | WOFF2 decode | `ADR 0168` | 1113.6 | 949.3 | 0.853 | 969.8〜1410.7 | 783.0〜1130.9 | 0.852 | 0.809〜0.885 | 8/8 |

render の組の、書きかえた経路を通らない CBDT と sbix のフォント（extra/color-sbix、NotoColorEmoji.subset、noto_handwriting-sbix）の6項目は、B÷A が0.932〜1.039、組ごとの B÷A が0.993〜1.059だった。
このうち noto_handwriting-sbix の96px は、8組のどれでも B が短くならなかった（組ごとの B÷A は1.010〜2.066）。

## 読み方

bitmap、inflate、brotli の3項目は、はっきり短くなった。
bitmap の変換は0.27倍、太字化は0.045倍で、A と B の範囲が重ならない。
inflate と brotli は、2回目の8組のすべてで B が短く、組ごとの B÷A の範囲（0.902〜0.993、0.809〜0.885）は1を含まない。
inflate の書きかえは PNG の展開も短くした（1回目の B÷A は0.888と0.788）。

PNG、raster、render の3項目は、変化が揺れと同じ程度に小さく、短くなったと言えるのは対象の一部である。
PNG の "PNG decode strikes" は、1回目と2回目の両方で短くなった（0.850、0.932）。
"PNG decode" は1.068と1.031で、組ごとの比の中央値（0.976）だけが1を下回った。
この項目の大きな画像では inflate が時間の大半を占め、書きかえた画素の処理の割合が小さいためと考える。
raster は、TwemojiMozilla.subset の3項目が2回とも短くなり、48px では0.705だった。
test_glyphs-glyf_colr_1 の48px は、2回目に1.023だった。
render は、extra/color-cff と test_glyphs-glyf_colr_1 の4項目が2回目にどれも短くなった（0.885〜0.934）。
noto_handwriting-glyf_colr_1 の2項目は、1回目も2回目も1に近かった（0.995〜1.047）。

項目ごとの判断は次のとおりである。
どの項目も、対象の半分以上で、最後に測った回（bitmap は1回目、ほかは2回目）の中央値の B÷A が1を下回ったので、6項目のすべてを取り込む。
PNG、raster、render は、対象のうち1に近い行を含む。
これらは、負荷の無い機械で測りなおすときに、書きかえを残すかを確かめなおす。

A2 の後半は、この機械では判定できない。
書きかえていない経路の項目でも、1回目の B÷A は0.820〜1.490の間で揺れた（brotli の組の "PNG decode" が0.820、PNG の組の "inflate" が1.490）。
noto_handwriting-sbix の96px の組ごとの比が8組とも1を超えたのは、この揺れの中では退行と断定できない。
この項目は、render の書きかえた関数（`intersect_rect` と PopGroup）を通らない。
そのため、[root ADR 0168](../adr/0168-autovectorize-pixel-loops.md) の状態は `accepted-pending` のままとし、A2 は負荷の無い機械か CI のランナーで測りなおす。
