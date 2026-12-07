# 2026-12-06 の計測との比較

この報告は、多様な文字種の描画の計測を main の `a78d9fd0`（2026-12-07）で回し直し、[前回の計測](../2026-12-06-268fe2e2/report-single-char.md)（`268fe2e2`、2026-12-06）と比べたものである。
二つの計測のあいだに、main には root [ADR 0129](../../../adr/0129-shard-conformance-by-test-binary.md)、[0136](../../../adr/0136-index-touched-raster-band-cells.md)、[0144](../../../adr/0144-cache-native-truetype-size-preparation.md)、[0147](../../../adr/0147-key-ci-reference-caches-by-build-inputs.md)、[0157](../../../adr/0157-expose-font-validation-and-damage-summary.md)、[0158](../../../adr/0158-expose-bitmap-strike-and-text-image-apis.md)、[0159](../../../adr/0159-add-grayscale-and-rgba-png-encoder.md)、[0165](../../../adr/0165-reuse-color-rendering-work-area.md)、[0166](../../../adr/0166-decide-truetype-trickiness-once-per-face.md)、[0167](../../../adr/0167-reuse-autohint-face-data-and-work-area.md)、[0168](../../../adr/0168-autovectorize-pixel-loops.md)、[0169](../../../adr/0169-limited-unsafe-for-explicit-simd.md) の実装が入った。
結論を先に書くと、今回の計測は機械の負荷が大きく、時間そのものは前回と比べられない。
同じ回の中で測った FreeType と HarfBuzz に対する比は、TrueType のネイティブのヒンティングとビットマップのカラーグリフで前回より小さくなった。
ただし、その比も負荷で揺れるので、負荷の無い機械で測り直すまでは傾向として扱う。

## 計測の条件

計測は [run-bench.sh](../run-bench.sh) を変えずに一回だけ回し、出力をこのディレクトリの [profiles](./profiles/) に置いた。
`crates` の下に、コミットしていない変更は無かった（[worktree-status.txt](./worktree-status.txt) は空である）。
入力の字とフォントの組は、乱数で選んだ [testdata](../testdata/) で前回と比べ、7つの TSV が前回と同じバイト列になったことを確かめた。
最初の試行では、`target/testdata/gallery-fonts` が無かったためにフォントの集まりが前回と違い、選ばれた字が変わった。
そのため、`scripts/fetch-fonts.sh gallery-fonts.lock conformance/gallery-fonts.tsv target/testdata/gallery-fonts` でフォントを取得してから回し直した。
また、[fetch-fonts.sh](../fetch-fonts.sh) は、zip の中のファイル名の二つの形の片方が合わないと unzip の終了コード 11 で止まっていたので、取り出したファイルがあれば進むように直した。

計測の直後の `uptime` は、load average が 8.81、10.90、17.59 だった。
`ps` では、InDesign、ghc、clang がそれぞれ CPU を 70〜100% 使っていた。
コードを変えていない FreeType と HarfBuzz の行（70行）の中央値の時間は、前回の 0.995〜4.362 倍（中央値 1.227 倍）になった。
これは、機械の負荷による揺れが、比べたい変化と同じ大きさかそれより大きいことを示す。
前回の計測のときの負荷は記録に無い。

## 混合のワークロード

[bench_results.txt](./profiles/bench_results.txt) の1節の、FreeType と HarfBuzz（ヒンティングなし）に対する比を並べた。
`N = 10` から `N = 10,000` までは、対 FreeType の比が前回の 0.54〜0.60 倍になった。
`N = 100,000` では 0.837 倍、対 HarfBuzz では 1.069 倍で、ほかの N より変化が小さい。

| 節 | 比 | 前回 | 今回 | 今回÷前回 |
| --- | --- | ---: | ---: | ---: |
| N = 1 | mixed: sofel/FreeType | 1.606 | 1.281 | 0.798 |
| N = 1 | mixed: sofel/HarfBuzz(unhint) | 1.708 | 1.319 | 0.772 |
| N = 10 | mixed: sofel/FreeType | 2.655 | 1.524 | 0.574 |
| N = 10 | mixed: sofel/HarfBuzz(unhint) | 2.411 | 1.503 | 0.623 |
| N = 100 | mixed: sofel/FreeType | 1.634 | 0.987 | 0.604 |
| N = 100 | mixed: sofel/HarfBuzz(unhint) | 2.218 | 1.476 | 0.665 |
| N = 1000 | mixed: sofel/FreeType | 2.075 | 1.172 | 0.565 |
| N = 1000 | mixed: sofel/HarfBuzz(unhint) | 2.874 | 1.673 | 0.582 |
| N = 10000 | mixed: sofel/FreeType | 1.984 | 1.072 | 0.540 |
| N = 10000 | mixed: sofel/HarfBuzz(unhint) | 2.731 | 1.651 | 0.605 |
| N = 100000 | mixed: sofel/FreeType | 1.839 | 1.539 | 0.837 |
| N = 100000 | mixed: sofel/HarfBuzz(unhint) | 3.307 | 3.535 | 1.069 |

## エンジンごとの比較

2節の、ヒンティングの方式ごとの比を並べた。
ネイティブのヒンティングの対 FreeType の比は、すべての N で前回より小さくなり、`N = 1,000` と `N = 10,000` で前回の 0.258 倍になった。
これは、サイズごとの準備を使い回す root [ADR 0144](../../../adr/0144-cache-native-truetype-size-preparation.md) と、tricky の判定を一度にする root [ADR 0166](../../../adr/0166-decide-truetype-trickiness-once-per-face.md) の変更に合う向きである。
オートヒンティングの比は、`N = 10,000` までは前回の 0.41〜0.78 倍だったが、`N = 100,000` では 1.502 倍になった。
同じ `N = 100,000` で、`freetype_hint_default` の時間が前回の 4.362 倍、`sofel_hint_auto` が 2.151 倍になっており、この行は負荷の揺れを強く受けている。
ヒンティングなしの比は 0.79〜1.00 倍、シェイプと描画の比は 0.85〜1.17 倍で、はっきりした向きは無い。

| 節 | 比 | 前回 | 今回 | 今回÷前回 |
| --- | --- | ---: | ---: | ---: |
| Outline N = 1 | unhinted: sofel/FreeType | 1.633 | 1.573 | 0.963 |
| Outline N = 1 | shape+render (warm): sofel/HarfBuzz | 0.901 | 1.009 | 1.120 |
| Outline N = 1 | native hint: sofel/FreeType | 1.851 | 1.325 | 0.716 |
| Outline N = 1 | auto hint: sofel/FreeType | 2.069 | 1.607 | 0.777 |
| Outline N = 10 | unhinted: sofel/FreeType | 1.251 | 1.182 | 0.945 |
| Outline N = 10 | shape+render (warm): sofel/HarfBuzz | 1.127 | 1.255 | 1.114 |
| Outline N = 10 | native hint: sofel/FreeType | 1.786 | 0.948 | 0.531 |
| Outline N = 10 | auto hint: sofel/FreeType | 1.815 | 1.229 | 0.677 |
| Outline N = 100 | unhinted: sofel/FreeType | 1.004 | 0.918 | 0.914 |
| Outline N = 100 | shape+render (warm): sofel/HarfBuzz | 1.217 | 1.24 | 1.019 |
| Outline N = 100 | native hint: sofel/FreeType | 1.596 | 0.642 | 0.402 |
| Outline N = 100 | auto hint: sofel/FreeType | 1.732 | 1.052 | 0.607 |
| Outline N = 1000 | unhinted: sofel/FreeType | 0.878 | 0.693 | 0.789 |
| Outline N = 1000 | shape+render (warm): sofel/HarfBuzz | 1.093 | 1.277 | 1.168 |
| Outline N = 1000 | native hint: sofel/FreeType | 2.746 | 0.709 | 0.258 |
| Outline N = 1000 | auto hint: sofel/FreeType | 2.482 | 1.021 | 0.411 |
| Outline N = 10000 | unhinted: sofel/FreeType | 0.912 | 0.87 | 0.954 |
| Outline N = 10000 | shape+render (warm): sofel/HarfBuzz | 1.034 | 0.945 | 0.914 |
| Outline N = 10000 | native hint: sofel/FreeType | 2.712 | 0.7 | 0.258 |
| Outline N = 10000 | auto hint: sofel/FreeType | 2.158 | 1.188 | 0.551 |
| Outline N = 100000 | unhinted: sofel/FreeType | 0.891 | 0.889 | 0.998 |
| Outline N = 100000 | shape+render (warm): sofel/HarfBuzz | 1.163 | 0.991 | 0.852 |
| Outline N = 100000 | native hint: sofel/FreeType | 1.534 | 0.492 | 0.321 |
| Outline N = 100000 | auto hint: sofel/FreeType | 1.249 | 1.876 | 1.502 |

## カラーグリフ

3節の、カラーグリフの形式ごとの比を並べた。
CBDT と sbix の比は、FreeType と HarfBuzz のどちらに対しても前回の 0.57〜0.65 倍になった。
これは、PNG の展開とビットマップの変換を書きかえた root [ADR 0168](../../../adr/0168-autovectorize-pixel-loops.md) と、作業域を使い回す root [ADR 0165](../../../adr/0165-reuse-color-rendering-work-area.md) の変更に合う向きである。
COLRv1 の比は前回の 0.965〜0.989 倍で、ほとんど変わらなかった。
COLRv1 の対 FreeType の比が 14,522 倍と大きいのは、FreeType の `FT_Render_Glyph` が COLRv1 のペイントツリーを描けず、すべて代わりの経路に落ちる（`ok = 0`）ためで、前回の報告と同じである。

| 節 | 比 | 前回 | 今回 | 今回÷前回 |
| --- | --- | ---: | ---: | ---: |
| Color format: colrv0 | color colrv0: sofel/HarfBuzz | 0.569 | 0.489 | 0.859 |
| Color format: colrv0 | color colrv0: sofel/FreeType | 1.291 | 0.736 | 0.570 |
| Color format: colrv1 | color colrv1: sofel/HarfBuzz | 47.35 | 46.844 | 0.989 |
| Color format: colrv1 | color colrv1: sofel/FreeType | 15045.1 | 14522.4 | 0.965 |
| Color format: cbdt | color cbdt: sofel/HarfBuzz | 2.184 | 1.377 | 0.630 |
| Color format: cbdt | color cbdt: sofel/FreeType | 2.674 | 1.727 | 0.646 |
| Color format: sbix | color sbix: sofel/HarfBuzz | 2.015 | 1.15 | 0.571 |
| Color format: sbix | color sbix: sofel/FreeType | 2.862 | 1.637 | 0.572 |

## 文字列の描画

4節（アウトラインの文字列）の比は、前回の 0.90〜1.15 倍で、はっきりした向きは無い。
5節（ヒンティングとカラーを混ぜた文字列）の比は、`N = 10` 以上で前回の 0.54〜0.83 倍になった。
5節の文字列にはネイティブのヒンティングとビットマップのカラーグリフが含まれるので、上の二つの節と同じ向きである。

| 節 | 比 | 前回 | 今回 | 今回÷前回 |
| --- | --- | ---: | ---: | ---: |
| String Outline N = 1 | string outline: sofel(warm)/HB+FT | 1.259 | 1.451 | 1.153 |
| String Outline N = 1 | string outline: sofel(warm)/HB | 1.064 | 1.098 | 1.032 |
| String Outline N = 1 | string outline: sofel(unplan)/warm | 2.109 | 1.905 | 0.903 |
| String Outline N = 10 | string outline: sofel(warm)/HB+FT | 1.034 | 1.076 | 1.041 |
| String Outline N = 10 | string outline: sofel(warm)/HB | 0.792 | 0.871 | 1.100 |
| String Outline N = 10 | string outline: sofel(unplan)/warm | 1.193 | 1.12 | 0.939 |
| String Outline N = 100 | string outline: sofel(warm)/HB+FT | 1.143 | 1.134 | 0.992 |
| String Outline N = 100 | string outline: sofel(warm)/HB | 1.355 | 1.245 | 0.919 |
| String Outline N = 100 | string outline: sofel(unplan)/warm | 1.185 | 1.252 | 1.057 |
| String Outline N = 1000 | string outline: sofel(warm)/HB+FT | 0.898 | 0.85 | 0.947 |
| String Outline N = 1000 | string outline: sofel(warm)/HB | 0.955 | 0.915 | 0.958 |
| String Outline N = 1000 | string outline: sofel(unplan)/warm | 1.299 | 1.339 | 1.031 |
| String Outline N = 10000 | string outline: sofel(warm)/HB+FT | 0.941 | 0.965 | 1.026 |
| String Outline N = 10000 | string outline: sofel(warm)/HB | 1.011 | 1.059 | 1.047 |
| String Outline N = 10000 | string outline: sofel(unplan)/warm | 1.177 | 1.162 | 0.987 |
| String Outline N = 100000 | string outline: sofel(warm)/HB+FT | 0.911 | 0.919 | 1.009 |
| String Outline N = 100000 | string outline: sofel(warm)/HB | 1.146 | 1.244 | 1.086 |
| String Outline N = 100000 | string outline: sofel(unplan)/warm | 1.256 | 1.271 | 1.012 |

| 節 | 比 | 前回 | 今回 | 今回÷前回 |
| --- | --- | ---: | ---: | ---: |
| String Mixed N = 1 | string mixed: sofel/HB+FT | 1.383 | 1.427 | 1.032 |
| String Mixed N = 1 | string mixed: sofel/HB(unhint) | 1.198 | 1.098 | 0.917 |
| String Mixed N = 10 | string mixed: sofel/HB+FT | 1.777 | 1.348 | 0.759 |
| String Mixed N = 10 | string mixed: sofel/HB(unhint) | 2.101 | 1.624 | 0.773 |
| String Mixed N = 100 | string mixed: sofel/HB+FT | 1.907 | 1.023 | 0.536 |
| String Mixed N = 100 | string mixed: sofel/HB(unhint) | 2.67 | 1.444 | 0.541 |
| String Mixed N = 1000 | string mixed: sofel/HB+FT | 6.014 | 4.759 | 0.791 |
| String Mixed N = 1000 | string mixed: sofel/HB(unhint) | 7.615 | 5.812 | 0.763 |
| String Mixed N = 10000 | string mixed: sofel/HB+FT | 6.439 | 4.443 | 0.690 |
| String Mixed N = 10000 | string mixed: sofel/HB(unhint) | 8.068 | 5.475 | 0.679 |
| String Mixed N = 100000 | string mixed: sofel/HB+FT | 1.776 | 1.468 | 0.827 |
| String Mixed N = 100000 | string mixed: sofel/HB(unhint) | 3.002 | 2.469 | 0.822 |

## 細かい内訳

[micro_results.txt](./profiles/micro_results.txt) の値は、`AutoHintCache::new` が 255.529 から 267.817 us/face に、`Cff::new` が 90.472 から 95.236 us/ch に、`HbExtents::new` が 1.036 から 1.030 us/ch になった。
どれも 6% 以内の変化で、上の負荷の揺れより小さいので、変わったとは言えない。

## 時間の表

各行の中央値の時間を、前回と並べた。
単位は bench_results.txt と同じ ms である。
上に書いたとおり、この表の「今回÷前回」は負荷の揺れを含むので、FreeType と HarfBuzz の行と見比べて読む。

| 節 | 区分 | 行 | 前回 | 今回 | 今回÷前回 |
| --- | --- | --- | ---: | ---: | ---: |
| 1 | N = 1 | sofel_mixed_cached | 0.0043 | 0.0073 | 1.698 |
| 1 | N = 1 | freetype_mixed | 0.0027 | 0.0057 | 2.111 |
| 1 | N = 1 | harfbuzz_mixed(unhint) | 0.0025 | 0.0055 | 2.200 |
| 1 | N = 1 | sofel_render_face_cached | 0.0029 | 0.0079 | 2.724 |
| 1 | N = 10 | sofel_mixed_cached | 0.1605 | 0.2077 | 1.294 |
| 1 | N = 10 | freetype_mixed | 0.0605 | 0.1363 | 2.253 |
| 1 | N = 10 | harfbuzz_mixed(unhint) | 0.0666 | 0.1382 | 2.075 |
| 1 | N = 10 | sofel_render_face_cached | 0.5504 | 1.266 | 2.300 |
| 1 | N = 100 | sofel_mixed_cached | 1.4961 | 2.0713 | 1.384 |
| 1 | N = 100 | freetype_mixed | 0.9159 | 2.0978 | 2.290 |
| 1 | N = 100 | harfbuzz_mixed(unhint) | 0.6744 | 1.4034 | 2.081 |
| 1 | N = 100 | sofel_render_face_cached | 3.8471 | 8.3137 | 2.161 |
| 1 | N = 1000 | sofel_mixed_cached | 21.3856 | 26.2699 | 1.228 |
| 1 | N = 1000 | freetype_mixed | 10.3078 | 22.4081 | 2.174 |
| 1 | N = 1000 | harfbuzz_mixed(unhint) | 7.4409 | 15.7002 | 2.110 |
| 1 | N = 1000 | sofel_render_face_cached | 37.3997 | 74.4147 | 1.990 |
| 1 | N = 10000 | sofel_mixed_cached | 211.183 | 200.238 | 0.948 |
| 1 | N = 10000 | freetype_mixed | 106.445 | 186.753 | 1.754 |
| 1 | N = 10000 | harfbuzz_mixed(unhint) | 77.3218 | 121.25 | 1.568 |
| 1 | N = 10000 | sofel_render_face_cached | 370.043 | 550.622 | 1.488 |
| 1 | N = 100000 | sofel_mixed_cached | 3160.74 | 3829.27 | 1.212 |
| 1 | N = 100000 | freetype_mixed | 1718.5 | 2488.25 | 1.448 |
| 1 | N = 100000 | harfbuzz_mixed(unhint) | 955.793 | 1083.29 | 1.133 |
| 1 | N = 100000 | sofel_render_face_cached | 10272.5 | 13318 | 1.296 |
| 2 | Outline N = 1 | sofel_unhinted | 0.003 | 0.0036 | 1.200 |
| 2 | Outline N = 1 | freetype_unhinted | 0.0018 | 0.0023 | 1.278 |
| 2 | Outline N = 1 | harfbuzz_unhinted | 0.0032 | 0.0042 | 1.312 |
| 2 | Outline N = 1 | sofel_shape_cached_warm | 0.0032 | 0.0046 | 1.438 |
| 2 | Outline N = 1 | sofel_shape_unplanned | 0.0068 | 0.0086 | 1.265 |
| 2 | Outline N = 1 | harfbuzz_shape_render | 0.0036 | 0.0046 | 1.278 |
| 2 | Outline N = 1 | sofel_hint_native_v40 | 0.0053 | 0.0045 | 0.849 |
| 2 | Outline N = 1 | freetype_hint_default | 0.0028 | 0.0034 | 1.214 |
| 2 | Outline N = 1 | sofel_hint_auto | 0.0065 | 0.0059 | 0.908 |
| 2 | Outline N = 1 | freetype_hint_auto | 0.0031 | 0.0037 | 1.194 |
| 2 | Outline N = 10 | sofel_unhinted | 0.0288 | 0.035 | 1.215 |
| 2 | Outline N = 10 | freetype_unhinted | 0.023 | 0.0296 | 1.287 |
| 2 | Outline N = 10 | harfbuzz_unhinted | 0.0303 | 0.0382 | 1.261 |
| 2 | Outline N = 10 | sofel_shape_cached_warm | 0.0406 | 0.0579 | 1.426 |
| 2 | Outline N = 10 | sofel_shape_unplanned | 0.1458 | 0.1738 | 1.192 |
| 2 | Outline N = 10 | harfbuzz_shape_render | 0.036 | 0.0462 | 1.283 |
| 2 | Outline N = 10 | sofel_hint_native_v40 | 0.0965 | 0.0511 | 0.530 |
| 2 | Outline N = 10 | freetype_hint_default | 0.054 | 0.0539 | 0.998 |
| 2 | Outline N = 10 | sofel_hint_auto | 0.0852 | 0.0689 | 0.809 |
| 2 | Outline N = 10 | freetype_hint_auto | 0.0469 | 0.0561 | 1.196 |
| 2 | Outline N = 100 | sofel_unhinted | 0.4607 | 0.5157 | 1.119 |
| 2 | Outline N = 100 | freetype_unhinted | 0.459 | 0.5618 | 1.224 |
| 2 | Outline N = 100 | harfbuzz_unhinted | 0.4307 | 0.5102 | 1.185 |
| 2 | Outline N = 100 | sofel_shape_cached_warm | 0.6248 | 0.7665 | 1.227 |
| 2 | Outline N = 100 | sofel_shape_unplanned | 1.8027 | 2.2263 | 1.235 |
| 2 | Outline N = 100 | harfbuzz_shape_render | 0.5132 | 0.6181 | 1.204 |
| 2 | Outline N = 100 | sofel_hint_native_v40 | 1.3468 | 0.6856 | 0.509 |
| 2 | Outline N = 100 | freetype_hint_default | 0.844 | 1.0683 | 1.266 |
| 2 | Outline N = 100 | sofel_hint_auto | 1.4097 | 1.0914 | 0.774 |
| 2 | Outline N = 100 | freetype_hint_auto | 0.8138 | 1.0371 | 1.274 |
| 2 | Outline N = 1000 | sofel_unhinted | 4.9714 | 5.9285 | 1.193 |
| 2 | Outline N = 1000 | freetype_unhinted | 5.6631 | 8.5586 | 1.511 |
| 2 | Outline N = 1000 | harfbuzz_unhinted | 4.8108 | 6.1638 | 1.281 |
| 2 | Outline N = 1000 | sofel_shape_cached_warm | 6.6074 | 10.3552 | 1.567 |
| 2 | Outline N = 1000 | sofel_shape_unplanned | 20.6129 | 32.0929 | 1.557 |
| 2 | Outline N = 1000 | harfbuzz_shape_render | 6.0469 | 8.1094 | 1.341 |
| 2 | Outline N = 1000 | sofel_hint_native_v40 | 26.0131 | 8.2342 | 0.317 |
| 2 | Outline N = 1000 | freetype_hint_default | 9.4716 | 11.6217 | 1.227 |
| 2 | Outline N = 1000 | sofel_hint_auto | 25.8117 | 13.8403 | 0.536 |
| 2 | Outline N = 1000 | freetype_hint_auto | 10.3993 | 13.5518 | 1.303 |
| 2 | Outline N = 10000 | sofel_unhinted | 54.3593 | 68.2996 | 1.256 |
| 2 | Outline N = 10000 | freetype_unhinted | 59.595 | 78.5239 | 1.318 |
| 2 | Outline N = 10000 | harfbuzz_unhinted | 53.0503 | 71.9982 | 1.357 |
| 2 | Outline N = 10000 | sofel_shape_cached_warm | 70.1795 | 107.102 | 1.526 |
| 2 | Outline N = 10000 | sofel_shape_unplanned | 238.905 | 341.793 | 1.431 |
| 2 | Outline N = 10000 | harfbuzz_shape_render | 67.8988 | 113.362 | 1.670 |
| 2 | Outline N = 10000 | sofel_hint_native_v40 | 236.732 | 109.662 | 0.463 |
| 2 | Outline N = 10000 | freetype_hint_default | 87.2756 | 156.604 | 1.794 |
| 2 | Outline N = 10000 | sofel_hint_auto | 238.22 | 194.276 | 0.816 |
| 2 | Outline N = 10000 | freetype_hint_auto | 110.41 | 163.465 | 1.481 |
| 2 | Outline N = 100000 | sofel_unhinted | 1047.52 | 1512.4 | 1.444 |
| 2 | Outline N = 100000 | freetype_unhinted | 1176.22 | 1700.91 | 1.446 |
| 2 | Outline N = 100000 | harfbuzz_unhinted | 869.269 | 1350.86 | 1.554 |
| 2 | Outline N = 100000 | sofel_shape_cached_warm | 1112.87 | 1741.65 | 1.565 |
| 2 | Outline N = 100000 | sofel_shape_unplanned(1) | 4274.28 | 7855.16 | 1.838 |
| 2 | Outline N = 100000 | harfbuzz_shape_render | 956.559 | 1756.91 | 1.837 |
| 2 | Outline N = 100000 | sofel_hint_native_v40 | 2124.89 | 2971.29 | 1.398 |
| 2 | Outline N = 100000 | freetype_hint_default | 1385.54 | 6043.1 | 4.362 |
| 2 | Outline N = 100000 | sofel_hint_auto | 3042.75 | 6545.22 | 2.151 |
| 2 | Outline N = 100000 | freetype_hint_auto | 2436.95 | 3489.03 | 1.432 |
| 3 | Color format: colrv0 | sofel_colrv0 | 0.0259 | 0.0241 | 0.931 |
| 3 | Color format: colrv0 | hb_colrv0 | 0.0455 | 0.0493 | 1.084 |
| 3 | Color format: colrv0 | ft_colrv0 | 0.02 | 0.0328 | 1.640 |
| 3 | Color format: colrv1 | sofel_colrv1 | 3668.5 | 4354.28 | 1.187 |
| 3 | Color format: colrv1 | hb_colrv1 | 77.4753 | 92.9534 | 1.200 |
| 3 | Color format: colrv1 | ft_colrv1 | 0.2438 | 0.2998 | 1.230 |
| 3 | Color format: cbdt | sofel_cbdt | 447.256 | 328.841 | 0.735 |
| 3 | Color format: cbdt | hb_cbdt | 204.757 | 238.778 | 1.166 |
| 3 | Color format: cbdt | ft_cbdt | 167.271 | 190.358 | 1.138 |
| 3 | Color format: sbix | sofel_sbix | 183.058 | 121.344 | 0.663 |
| 3 | Color format: sbix | hb_sbix | 90.8647 | 105.509 | 1.161 |
| 3 | Color format: sbix | ft_sbix | 63.9615 | 74.146 | 1.159 |
| 4 | String Outline N = 1 | sofel_string_unhint_warm | 0.0041 | 0.0053 | 1.293 |
| 4 | String Outline N = 1 | sofel_string_unplanned | 0.0086 | 0.0101 | 1.174 |
| 4 | String Outline N = 1 | hb_ft_string_unhinted | 0.0032 | 0.0036 | 1.125 |
| 4 | String Outline N = 1 | hb_string_unhinted | 0.0038 | 0.0048 | 1.263 |
| 4 | String Outline N = 10 | sofel_string_unhint_warm | 0.0239 | 0.0315 | 1.318 |
| 4 | String Outline N = 10 | sofel_string_unplanned | 0.0285 | 0.0353 | 1.239 |
| 4 | String Outline N = 10 | hb_ft_string_unhinted | 0.0231 | 0.0293 | 1.268 |
| 4 | String Outline N = 10 | hb_string_unhinted | 0.0302 | 0.0362 | 1.199 |
| 4 | String Outline N = 100 | sofel_string_unhint_warm | 0.6138 | 0.6605 | 1.076 |
| 4 | String Outline N = 100 | sofel_string_unplanned | 0.7273 | 0.8267 | 1.137 |
| 4 | String Outline N = 100 | hb_ft_string_unhinted | 0.5371 | 0.5822 | 1.084 |
| 4 | String Outline N = 100 | hb_string_unhinted | 0.4531 | 0.5307 | 1.171 |
| 4 | String Outline N = 1000 | sofel_string_unhint_warm | 5.224 | 5.8251 | 1.115 |
| 4 | String Outline N = 1000 | sofel_string_unplanned | 6.7853 | 7.8023 | 1.150 |
| 4 | String Outline N = 1000 | hb_ft_string_unhinted | 5.82 | 6.8508 | 1.177 |
| 4 | String Outline N = 1000 | hb_string_unhinted | 5.47 | 6.3689 | 1.164 |
| 4 | String Outline N = 10000 | sofel_string_unhint_warm | 55.6229 | 63.2941 | 1.138 |
| 4 | String Outline N = 10000 | sofel_string_unplanned | 65.4952 | 73.5705 | 1.123 |
| 4 | String Outline N = 10000 | hb_ft_string_unhinted | 59.11 | 65.5985 | 1.110 |
| 4 | String Outline N = 10000 | hb_string_unhinted | 55.0006 | 59.7571 | 1.086 |
| 4 | String Outline N = 100000 | sofel_string_unhint_warm | 1088.95 | 1217.29 | 1.118 |
| 4 | String Outline N = 100000 | sofel_string_unplanned(1) | 1367.43 | 1547.25 | 1.132 |
| 4 | String Outline N = 100000 | hb_ft_string_unhinted | 1195.6 | 1324.23 | 1.108 |
| 4 | String Outline N = 100000 | hb_string_unhinted | 950.152 | 978.499 | 1.030 |
| 5 | String Mixed N = 1 | sofel_string_mixed_warm | 0.0046 | 0.0048 | 1.043 |
| 5 | String Mixed N = 1 | hb_ft_string_mixed | 0.0033 | 0.0034 | 1.030 |
| 5 | String Mixed N = 1 | hb_string_mixed(unhint) | 0.0038 | 0.0044 | 1.158 |
| 5 | String Mixed N = 10 | sofel_string_mixed_warm | 0.2562 | 0.1971 | 0.769 |
| 5 | String Mixed N = 10 | hb_ft_string_mixed | 0.1442 | 0.1462 | 1.014 |
| 5 | String Mixed N = 10 | hb_string_mixed(unhint) | 0.122 | 0.1214 | 0.995 |
| 5 | String Mixed N = 100 | sofel_string_mixed_warm | 2.4812 | 1.4064 | 0.567 |
| 5 | String Mixed N = 100 | hb_ft_string_mixed | 1.3008 | 1.3749 | 1.057 |
| 5 | String Mixed N = 100 | hb_string_mixed(unhint) | 0.9291 | 0.9737 | 1.048 |
| 5 | String Mixed N = 1000 | sofel_string_mixed_warm | 63.265 | 50.9879 | 0.806 |
| 5 | String Mixed N = 1000 | hb_ft_string_mixed | 10.5191 | 10.7131 | 1.018 |
| 5 | String Mixed N = 1000 | hb_string_mixed(unhint) | 8.3077 | 8.7732 | 1.056 |
| 5 | String Mixed N = 10000 | sofel_string_mixed_warm | 683.959 | 480.203 | 0.702 |
| 5 | String Mixed N = 10000 | hb_ft_string_mixed | 106.218 | 108.07 | 1.017 |
| 5 | String Mixed N = 10000 | hb_string_mixed(unhint) | 84.771 | 87.7144 | 1.035 |
| 5 | String Mixed N = 100000 | sofel_string_mixed_warm | 3096.65 | 2660.86 | 0.859 |
| 5 | String Mixed N = 100000 | hb_ft_string_mixed | 1743.69 | 1812.42 | 1.039 |
| 5 | String Mixed N = 100000 | hb_string_mixed(unhint) | 1031.5 | 1077.54 | 1.045 |

## 残ったこと

負荷の無い機械で、同じ手順を回し直す。
回し直すときは、`target/testdata` に `extra-fonts`、`gallery-fonts`、`diverse-extra-fonts`、`harfbuzz` があることを確かめ、testdata が前回と同じバイト列になることを確かめてから比べる。
前回の計測の [profiles](../2026-12-06-268fe2e2/profiles/) にあった `profile_summary.txt`、`xctrace_alloc_summary.tsv`、`xctrace_time_*.txt` は、run-bench.sh が作るものではなく、前回の報告を書くときに手でまとめたものなので、今回は作っていない。
