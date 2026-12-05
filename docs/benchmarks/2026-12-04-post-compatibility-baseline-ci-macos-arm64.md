# post-compatibility-baseline の計測（CI、macos-arm64、2026-12-04）

[ADR 0080](../adr/0080-ci-benchmark-records.md) のワークフローで取った記録である。
時間は1回あたりの中央値（±中央絶対偏差）、単位はマイクロ秒で、比が1未満なら sofel が速い。

## 環境

| 項目 | 値 |
| --- | --- |
| ランナーのイメージと版 | macos26 20261123.0526.1 |
| OS の名前と版 | macOS 26.7.2 |
| CPU の名前 | Apple M1 (Virtual) |
| 論理 CPU の数 | 3 |
| メモリ | 7516192768 bytes |
| 計測の直前の負荷平均 | 15:51  up 7 mins, 1 user, load averages: 35.83 35.30 21.27 |
| Rust の版 | rustc 1.99.1 (58cf8f9c3 2026-10-13) |
| C と C++ のコンパイラの版 | cc: Apple clang version 21.0.0 (clang-2100.1.1.101); c++: Apple clang version 21.0.0 (clang-2100.1.1.101) |
| wasmtime の版 | wasmtime 51.0.0 (32656dc48 2026-11-20) |
| wasi-sdk の版 | wasi-sdk-34 |
| FreeType と HarfBuzz の版 | harfbuzz 3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372, freetype 37515cf56ba3349656049edbed89ffc6f6466f2d |
| sofel のコミット | cf5660ad430d03f47fdf7d9cfa9a24dcb160354c |
| 実行の URL | https://github.com/tett23/sofel/actions/runs/47350971500 |

## ネイティブ

| 項目 | フォント | sofel (µs) | FreeType (µs) | sofel ÷ FreeType | HarfBuzz (µs) | sofel ÷ HarfBuzz |
|---|---|---:|---:|---:|---:|---:|
| location wght=500 | RobotoFlex-Variable | 27.0 ±6.0 | 0.0 ±0.0 | 1169.93 | 0.4 ±0.1 | 74.01 |
| box wght=500 | RobotoFlex-Variable | 5499.2 ±1374.2 | — | — | 2959.4 ±637.4 | 1.86 |
| location with reference queries wght=499/500 | RobotoFlex-Variable | 24.2 ±5.8 | 2.1 ±0.4 | 11.51 | 4.1 ±0.9 | 5.96 |
| advance wght=500 | RobotoFlex-Variable | 129.5 ±13.3 | 64.1 ±13.2 | 2.02 | 118.5 ±21.7 | 1.09 |
| outline unscaled wght=500 | RobotoFlex-Variable | 5538.7 ±895.9 | 1683.4 ±395.2 | 3.29 | 1280.7 ±153.9 | 4.32 |
| outline 48px wght=500 | RobotoFlex-Variable | 3951.5 ±423.9 | 2049.5 ±623.5 | 1.93 | 1710.7 ±405.2 | 2.31 |
| raster 24px wght=500 | RobotoFlex-Variable | 17116.8 ±2900.4 | 12355.0 ±2603.1 | 1.39 | — | — |
| location wght=500 | SourceSerifVariable-Roman | 1.2 ±0.1 | 0.0 ±0.0 | 105.68 | 0.1 ±0.0 | 13.19 |
| box wght=500 | SourceSerifVariable-Roman | 4428.0 ±718.1 | — | — | 1093.5 ±127.4 | 4.05 |
| location with reference queries wght=499/500 | SourceSerifVariable-Roman | 1.3 ±0.3 | 0.7 ±0.1 | 1.91 | 1.6 ±0.3 | 0.79 |
| advance wght=500 | SourceSerifVariable-Roman | 123.3 ±18.7 | 64.7 ±8.9 | 1.91 | 108.9 ±26.3 | 1.13 |
| outline unscaled wght=500 | SourceSerifVariable-Roman | 4911.0 ±747.8 | 3118.0 ±214.9 | 1.58 | 1940.1 ±373.0 | 2.53 |
| outline 48px wght=500 | SourceSerifVariable-Roman | 5614.8 ±1335.0 | 3282.6 ±578.8 | 1.71 | 2260.4 ±365.3 | 2.48 |
| raster 24px wght=500 | SourceSerifVariable-Roman | 7745.3 ±908.3 | 7858.5 ±1840.8 | 0.99 | — | — |
| location wght=500 | AdobeVFPrototype | 26.5 ±6.2 | 0.0 ±0.0 | 1919.66 | 0.1 ±0.0 | 179.57 |
| box wght=500 | AdobeVFPrototype | 2006.5 ±352.2 | — | — | 2214.2 ±467.9 | 0.91 |
| location with reference queries wght=499/500 | AdobeVFPrototype | 26.2 ±4.8 | 12.4 ±2.1 | 2.12 | 9.4 ±1.4 | 2.79 |
| advance wght=500 | AdobeVFPrototype | 23.4 ±5.1 | 11.5 ±2.3 | 2.04 | 14.2 ±2.0 | 1.65 |
| outline unscaled wght=500 | AdobeVFPrototype | 5670.1 ±1081.5 | 1827.0 ±359.8 | 3.10 | 2526.1 ±525.4 | 2.24 |
| outline 48px wght=500 | AdobeVFPrototype | 5941.4 ±1469.4 | 2254.4 ±588.0 | 2.64 | 2300.0 ±329.5 | 2.58 |
| raster 24px wght=500 | AdobeVFPrototype | 6794.8 ±1126.5 | 3483.3 ±563.1 | 1.95 | — | — |
| Unicode properties (1682970 characters) | perf/texts | 16970.5 ±1683.9 | — | — | 19161.3 ±3574.1 | 0.89 |
| cmap | extra/arabic | 0.3 ±0.1 | 0.2 ±0.0 | 1.93 | 0.2 ±0.0 | 1.42 |
| advance | extra/arabic | 0.2 ±0.0 | 4.1 ±1.7 | 0.04 | 1.5 ±0.3 | 0.10 |
| outline unscaled sampled | extra/arabic | 78.3 ±18.7 | 81.2 ±14.7 | 0.96 | — | — |
| cmap | extra/devanagari | 0.1 ±0.0 | 0.1 ±0.0 | 0.93 | 0.2 ±0.0 | 0.82 |
| advance | extra/devanagari | 0.1 ±0.0 | 2.1 ±0.6 | 0.06 | 1.2 ±0.1 | 0.10 |
| outline unscaled sampled | extra/devanagari | 83.1 ±11.3 | 70.5 ±12.1 | 1.18 | — | — |
| cmap | extra/khmer | 0.1 ±0.0 | 0.1 ±0.0 | 1.26 | 0.1 ±0.0 | 1.09 |
| advance | extra/khmer | 0.1 ±0.0 | 1.5 ±0.1 | 0.09 | 1.5 ±0.2 | 0.09 |
| outline unscaled sampled | extra/khmer | 123.4 ±27.0 | 74.3 ±22.0 | 1.66 | — | — |
| cmap | extra/myanmar | 0.2 ±0.0 | 0.1 ±0.0 | 1.16 | 0.1 ±0.0 | 1.62 |
| advance | extra/myanmar | 0.1 ±0.0 | 1.9 ±0.2 | 0.07 | 1.5 ±0.2 | 0.09 |
| outline unscaled sampled | extra/myanmar | 101.5 ±15.3 | 73.1 ±10.6 | 1.39 | — | — |
| cmap | extra/balinese | 0.1 ±0.0 | 0.1 ±0.0 | 1.07 | 0.1 ±0.0 | 1.04 |
| advance | extra/balinese | 0.1 ±0.0 | 1.8 ±0.2 | 0.08 | 1.4 ±0.2 | 0.11 |
| outline unscaled sampled | extra/balinese | 126.3 ±22.2 | 103.0 ±21.6 | 1.23 | — | — |
| cmap | extra/hebrew | 0.1 ±0.0 | 0.2 ±0.0 | 0.81 | 0.2 ±0.1 | 0.82 |
| advance | extra/hebrew | 0.1 ±0.0 | 2.3 ±0.4 | 0.06 | 1.4 ±0.2 | 0.11 |
| outline unscaled sampled | extra/hebrew | 55.6 ±10.5 | 47.8 ±7.2 | 1.16 | — | — |
| cmap | extra/source-serif | 0.2 ±0.0 | 0.2 ±0.0 | 1.38 | 0.2 ±0.0 | 1.30 |
| advance | extra/source-serif | 0.2 ±0.0 | 2.3 ±0.7 | 0.07 | 1.7 ±0.3 | 0.09 |
| outline unscaled sampled | extra/source-serif | 2880.0 ±357.7 | 1233.7 ±208.9 | 2.33 | — | — |
| cmap | extra/stix-math | 0.2 ±0.0 | 0.2 ±0.0 | 1.04 | 0.2 ±0.1 | 0.91 |
| advance | extra/stix-math | 0.1 ±0.0 | 2.0 ±0.5 | 0.07 | 1.4 ±0.2 | 0.10 |
| outline unscaled sampled | extra/stix-math | 482.4 ±126.3 | 578.7 ±99.2 | 0.83 | — | — |
| MATH constants | extra/stix-math | 0.1 ±0.0 | — | — | 0.7 ±0.2 | 0.15 |
| cmap | extra/source-han | 0.3 ±0.1 | 0.3 ±0.1 | 0.74 | 0.2 ±0.1 | 1.03 |
| advance | extra/source-han | 0.1 ±0.0 | 2.2 ±0.3 | 0.07 | 1.6 ±0.3 | 0.09 |
| outline unscaled sampled | extra/source-han | 556.9 ±166.1 | 360.3 ±58.2 | 1.55 | — | — |
| vertical advance | extra/source-han | 0.8 ±0.2 | — | — | 1.5 ±0.2 | 0.56 |
| cmap | extra/amstelvar | 0.2 ±0.0 | 0.1 ±0.0 | 1.29 | 0.2 ±0.0 | 0.99 |
| advance | extra/amstelvar | 0.2 ±0.0 | 2.5 ±0.5 | 0.07 | 1.5 ±0.3 | 0.11 |
| outline unscaled sampled | extra/amstelvar | 115.5 ±18.3 | 124.3 ±23.5 | 0.93 | — | — |
| cmap | extra/color-cff | 0.2 ±0.0 | 0.1 ±0.0 | 2.03 | 0.1 ±0.0 | 1.44 |
| advance | extra/color-cff | 0.0 ±0.0 | 0.7 ±0.1 | 0.06 | 0.5 ±0.1 | 0.09 |
| outline unscaled sampled | extra/color-cff | 27.4 ±5.2 | 27.8 ±6.4 | 0.99 | — | — |
| cmap | extra/color-sbix | 0.1 ±0.0 | 0.1 ±0.1 | 1.11 | 0.1 ±0.0 | 1.20 |
| advance | extra/color-sbix | 0.0 ±0.0 | 0.5 ±0.1 | 0.05 | 0.3 ±0.0 | 0.08 |
| outline unscaled sampled | extra/color-sbix | 1.9 ±0.2 | 1.7 ±0.3 | 1.07 | — | — |
| cmap | extra/color-svg | 0.1 ±0.0 | 0.1 ±0.0 | 1.45 | 0.1 ±0.0 | 1.13 |
| advance | extra/color-svg | 0.0 ±0.0 | 0.6 ±0.1 | 0.06 | 0.4 ±0.1 | 0.09 |
| outline unscaled sampled | extra/color-svg | 3.0 ±0.7 | 3.0 ±0.7 | 1.02 | — | — |
| outline unscaled | SourceSansPro-Regular | 7347.3 ±909.1 | 7329.8 ±1942.1 | 1.00 | 3322.3 ±505.4 | 2.21 |
| outline 48px | SourceSansPro-Regular | 7005.9 ±1879.3 | 7141.4 ±1322.1 | 0.98 | 2684.2 ±236.4 | 2.61 |
| autohint 16px normal | SourceSansPro-Regular | 14534.8 ±3095.3 | 12480.8 ±2454.7 | 1.16 | — | — |
| autohint 16px light | SourceSansPro-Regular | 14118.2 ±1959.9 | 11334.8 ±1450.7 | 1.25 | — | — |
| raster 12px | SourceSansPro-Regular | 9865.9 ±1564.2 | 8147.5 ±1738.4 | 1.21 | — | — |
| raster 24px | SourceSansPro-Regular | 8993.2 ±1505.9 | 10087.1 ±1102.7 | 0.89 | — | — |
| raster 48px | SourceSansPro-Regular | 12834.5 ±1884.4 | 12075.1 ±1466.3 | 1.06 | — | — |
| raster 96px | SourceSansPro-Regular | 24461.1 ±3757.0 | 18411.8 ±1837.2 | 1.33 | — | — |
| open (FreeType) | SourceSansPro-Regular | 11.4 ±2.3 | 35.8 ±4.9 | 0.32 | — | — |
| glyph extents | SourceSansPro-Regular | 2456.7 ±329.3 | — | — | 2964.1 ±374.9 | 0.83 |
| open (HarfBuzz) | SourceSansPro-Regular | 1.8 ±0.2 | — | — | 2.8 ±0.5 | 0.66 |
| glyph names | SourceSansPro-Regular | 39.3 ±10.9 | — | — | 352.0 ±30.8 | 0.11 |
| glyph from name | SourceSansPro-Regular | 1594.9 ±289.7 | — | — | 593.8 ±79.2 | 2.69 |
| outline unscaled | NotoSerifMyanmar-Regular | 2680.6 ±478.3 | 2322.2 ±574.0 | 1.15 | 1164.8 ±242.2 | 2.30 |
| outline 48px | NotoSerifMyanmar-Regular | 2989.3 ±446.9 | 2806.7 ±471.7 | 1.07 | 1320.8 ±367.4 | 2.26 |
| autohint 16px normal | NotoSerifMyanmar-Regular | 7437.7 ±966.7 | 5973.1 ±1225.7 | 1.25 | — | — |
| autohint 16px light | NotoSerifMyanmar-Regular | 9689.7 ±1850.0 | 6784.2 ±1425.5 | 1.43 | — | — |
| raster 12px | NotoSerifMyanmar-Regular | 4933.3 ±807.2 | 4000.6 ±594.2 | 1.23 | — | — |
| raster 24px | NotoSerifMyanmar-Regular | 5298.8 ±972.3 | 4948.0 ±903.8 | 1.07 | — | — |
| raster 48px | NotoSerifMyanmar-Regular | 7277.8 ±849.4 | 6656.8 ±613.8 | 1.09 | — | — |
| raster 96px | NotoSerifMyanmar-Regular | 17042.9 ±4973.1 | 11518.2 ±1506.3 | 1.48 | — | — |
| open (FreeType) | NotoSerifMyanmar-Regular | 6.1 ±0.7 | 15.0 ±2.5 | 0.41 | — | — |
| glyph extents | NotoSerifMyanmar-Regular | 1087.5 ±114.9 | — | — | 1511.5 ±314.9 | 0.72 |
| open (HarfBuzz) | NotoSerifMyanmar-Regular | 0.9 ±0.1 | — | — | 3.1 ±0.5 | 0.31 |
| glyph names | NotoSerifMyanmar-Regular | 17.4 ±1.9 | — | — | 33.7 ±4.4 | 0.52 |
| glyph from name | NotoSerifMyanmar-Regular | 239.5 ±25.9 | — | — | 75.3 ±8.8 | 3.18 |
| outline unscaled | AdobeVFPrototype | 4783.5 ±726.1 | 1376.3 ±41.0 | 3.48 | 2057.6 ±242.6 | 2.32 |
| outline 48px | AdobeVFPrototype | 4611.5 ±828.4 | 1477.2 ±106.8 | 3.12 | 1555.3 ±170.6 | 2.97 |
| autohint 16px normal | AdobeVFPrototype | 6283.3 ±494.2 | 2998.3 ±423.6 | 2.10 | — | — |
| autohint 16px light | AdobeVFPrototype | 5685.4 ±813.8 | 2794.7 ±463.2 | 2.03 | — | — |
| raster 12px | AdobeVFPrototype | 5124.5 ±501.3 | 2471.6 ±218.1 | 2.07 | — | — |
| raster 24px | AdobeVFPrototype | 5660.7 ±1140.0 | 2650.9 ±510.5 | 2.14 | — | — |
| raster 48px | AdobeVFPrototype | 6461.0 ±604.8 | 3386.1 ±540.4 | 1.91 | — | — |
| raster 96px | AdobeVFPrototype | 6965.2 ±1113.8 | 3940.1 ±316.3 | 1.77 | — | — |
| open (FreeType) | AdobeVFPrototype | 7.9 ±0.7 | 16.3 ±2.7 | 0.48 | — | — |
| glyph extents | AdobeVFPrototype | 1255.3 ±69.8 | — | — | 2091.0 ±312.6 | 0.60 |
| open (HarfBuzz) | AdobeVFPrototype | 2.0 ±0.3 | — | — | 3.0 ±0.2 | 0.67 |
| outline unscaled | SourceHanSans-Regular_subset | 88591.3 ±10849.2 | 65918.0 ±6240.6 | 1.34 | 24913.1 ±2449.6 | 3.56 |
| outline 48px | SourceHanSans-Regular_subset | 61566.6 ±3904.4 | 56489.3 ±2806.9 | 1.09 | 22998.3 ±523.9 | 2.68 |
| autohint 16px normal | SourceHanSans-Regular_subset | 272219.2 ±13640.9 | 215522.6 ±8372.6 | 1.26 | — | — |
| autohint 16px light | SourceHanSans-Regular_subset | 305988.7 ±11464.2 | 250627.1 ±14966.4 | 1.22 | — | — |
| raster 12px | SourceHanSans-Regular_subset | 120239.2 ±9209.0 | 127022.5 ±13276.4 | 0.95 | — | — |
| raster 24px | SourceHanSans-Regular_subset | 112810.8 ±3860.8 | 136276.8 ±10503.2 | 0.83 | — | — |
| raster 48px | SourceHanSans-Regular_subset | 196493.4 ±36438.5 | 176217.5 ±10963.4 | 1.12 | — | — |
| raster 96px | SourceHanSans-Regular_subset | 303660.7 ±72885.4 | 300527.7 ±44269.2 | 1.01 | — | — |
| cid | SourceHanSans-Regular_subset | 169.7 ±9.7 | 253.6 ±11.1 | 0.67 | — | — |
| cid (no index) | SourceHanSans-Regular_subset | 208112.1 ±8432.8 | 251.7 ±4.3 | 826.98 | — | — |
| open (FreeType) | SourceHanSans-Regular_subset | 61.0 ±2.8 | 84.7 ±0.7 | 0.72 | — | — |
| glyph extents | SourceHanSans-Regular_subset | 28147.9 ±4700.6 | — | — | 22585.1 ±422.4 | 1.25 |
| open (HarfBuzz) | SourceHanSans-Regular_subset | 8.4 ±0.3 | — | — | 8.6 ±0.9 | 0.97 |
| glyph color format | extra/color-cff | 1.7 ±0.2 | — | — | 0.4 ±0.0 | 4.42 |
| COLRv1 paint | extra/color-cff | 3.7 ±0.2 | 0.9 ±0.0 | 3.99 | 2.3 ±0.2 | 1.62 |
| COLRv1 recording | extra/color-cff | 4.3 ±0.4 | — | — | — | — |
| color glyph extents | extra/color-cff | 14.5 ±0.9 | — | — | 3.5 ±0.2 | 4.17 |
| glyph color format | extra/color-sbix | 1.7 ±0.2 | — | — | 0.2 ±0.0 | 8.06 |
| bitmap data 16 ppem | extra/color-sbix | 3.7 ±0.4 | — | — | 3.2 ±0.3 | 1.14 |
| bitmap data 109 ppem | extra/color-sbix | 3.7 ±0.4 | — | — | 3.9 ±0.6 | 0.95 |
| bitmap data 136 ppem | extra/color-sbix | 3.8 ±0.5 | — | — | 4.6 ±0.9 | 0.84 |
| bitmap data 0 ppem | extra/color-sbix | 3.3 ±0.1 | — | — | 3.7 ±0.2 | 0.90 |
| color glyph extents | extra/color-sbix | 1.8 ±0.1 | — | — | 1.8 ±0.2 | 1.00 |
| glyph color format | extra/color-svg | 0.9 ±0.0 | — | — | 0.2 ±0.0 | 4.58 |
| SVG documents | extra/color-svg | 0.4 ±0.0 | — | — | 0.5 ±0.0 | 0.86 |
| color glyph extents | extra/color-svg | 1.4 ±0.0 | — | — | 0.7 ±0.0 | 2.08 |
| glyph color format | TwemojiMozilla.subset | 0.4 ±0.0 | — | — | 0.1 ±0.0 | 5.40 |
| COLRv0 layers | TwemojiMozilla.subset | 0.1 ±0.0 | 0.0 ±0.0 | 2.51 | 0.1 ±0.0 | 1.30 |
| COLRv0 raster 12px | TwemojiMozilla.subset | 26.0 ±3.3 | 15.0 ±1.3 | 1.74 | — | — |
| COLRv0 raster 24px | TwemojiMozilla.subset | 29.7 ±1.3 | 24.6 ±2.3 | 1.20 | — | — |
| COLRv0 raster 48px | TwemojiMozilla.subset | 60.2 ±8.8 | 49.1 ±6.8 | 1.23 | — | — |
| COLRv0 paint | TwemojiMozilla.subset | 0.6 ±0.1 | — | — | 0.3 ±0.0 | 2.08 |
| color glyph extents | TwemojiMozilla.subset | 6.9 ±0.6 | — | — | 3.5 ±0.3 | 1.96 |
| glyph color format | test_glyphs-glyf_colr_1 | 12.7 ±1.2 | — | — | 5.0 ±0.8 | 2.54 |
| COLRv0 layers | test_glyphs-glyf_colr_1 | 4.9 ±0.5 | 0.8 ±0.0 | 6.09 | 2.4 ±0.1 | 2.06 |
| COLRv0 raster 12px | test_glyphs-glyf_colr_1 | 118.9 ±11.2 | 112.0 ±12.2 | 1.06 | — | — |
| COLRv0 raster 24px | test_glyphs-glyf_colr_1 | 266.5 ±44.7 | 215.5 ±31.0 | 1.24 | — | — |
| COLRv0 raster 48px | test_glyphs-glyf_colr_1 | 391.0 ±41.6 | 687.0 ±70.2 | 0.57 | — | — |
| COLRv1 paint | test_glyphs-glyf_colr_1 | 87.5 ±11.8 | 21.8 ±3.1 | 4.02 | 52.4 ±9.6 | 1.67 |
| COLRv1 recording | test_glyphs-glyf_colr_1 | 88.9 ±14.5 | — | — | — | — |
| color glyph extents | test_glyphs-glyf_colr_1 | 94.3 ±13.4 | — | — | 56.0 ±13.2 | 1.68 |
| glyph color format | noto_handwriting-glyf_colr_1 | 2.3 ±0.2 | — | — | 0.4 ±0.1 | 5.13 |
| COLRv1 paint | noto_handwriting-glyf_colr_1 | 9.8 ±1.3 | 3.8 ±0.6 | 2.54 | 5.6 ±0.6 | 1.75 |
| COLRv1 recording | noto_handwriting-glyf_colr_1 | 11.4 ±1.5 | — | — | — | — |
| color glyph extents | noto_handwriting-glyf_colr_1 | 19.7 ±2.8 | — | — | 2.8 ±0.3 | 7.14 |
| glyph color format | NotoColorEmoji.subset | 2.0 ±0.4 | — | — | 0.1 ±0.0 | 27.98 |
| bitmap data 16 ppem | NotoColorEmoji.subset | 1.9 ±0.3 | — | — | 1.2 ±0.2 | 1.61 |
| bitmap data 109 ppem | NotoColorEmoji.subset | 1.6 ±0.1 | — | — | 1.1 ±0.3 | 1.45 |
| bitmap data 136 ppem | NotoColorEmoji.subset | 1.7 ±0.2 | — | — | 1.5 ±0.2 | 1.14 |
| bitmap data 0 ppem | NotoColorEmoji.subset | 1.9 ±0.2 | — | — | 1.0 ±0.2 | 1.82 |
| color glyph extents | NotoColorEmoji.subset | 1.0 ±0.2 | — | — | 0.8 ±0.2 | 1.26 |
| glyph color format | noto_handwriting-sbix | 1.0 ±0.1 | — | — | 0.1 ±0.0 | 6.89 |
| bitmap data 16 ppem | noto_handwriting-sbix | 2.4 ±0.3 | — | — | 2.7 ±0.4 | 0.90 |
| bitmap data 109 ppem | noto_handwriting-sbix | 2.5 ±0.3 | — | — | 2.4 ±0.3 | 1.03 |
| bitmap data 136 ppem | noto_handwriting-sbix | 2.6 ±0.3 | — | — | 3.0 ±0.4 | 0.87 |
| bitmap data 0 ppem | noto_handwriting-sbix | 2.8 ±0.4 | — | — | 2.9 ±0.6 | 0.97 |
| color glyph extents | noto_handwriting-sbix | 1.4 ±0.2 | — | — | 1.4 ±0.2 | 0.99 |
| glyph color format | chromacheck-svg | 0.2 ±0.0 | — | — | 0.0 ±0.0 | 4.79 |
| SVG documents | chromacheck-svg | 0.1 ±0.0 | — | — | 0.1 ±0.0 | 1.10 |
| color glyph extents | chromacheck-svg | 0.3 ±0.0 | — | — | 0.2 ±0.0 | 2.02 |
| bitmap pixels 16 ppem | EBDT (built, 200 glyphs) | 120.9 ±14.0 | 100.4 ±10.3 | 1.20 | — | — |
| cmap | Roboto-Regular | 4135.7 ±442.0 | 5011.5 ±623.3 | 0.83 | 5723.6 ±590.5 | 0.72 |
| advance | Roboto-Regular | 3.4 ±0.5 | 67.0 ±8.3 | 0.05 | 37.0 ±2.6 | 0.09 |
| v advance | Roboto-Regular | 107.7 ±18.9 | — | — | 157.7 ±7.5 | 0.68 |
| v origin | Roboto-Regular | 500.7 ±35.1 | — | — | 466.1 ±45.2 | 1.07 |
| outline unscaled | Roboto-Regular | 2042.6 ±249.2 | 1739.5 ±247.9 | 1.17 | 1672.7 ±173.9 | 1.22 |
| outline 48px | Roboto-Regular | 1835.1 ±194.6 | 2054.3 ±162.3 | 0.89 | 1722.4 ±175.5 | 1.07 |
| autohint 16px normal | Roboto-Regular | 23343.4 ±1533.8 | 12624.5 ±2995.2 | 1.85 | — | — |
| autohint 16px light | Roboto-Regular | 18994.6 ±521.1 | 8094.5 ±587.6 | 2.35 | — | — |
| raster 12px | Roboto-Regular | 6171.0 ±630.8 | 5586.3 ±441.8 | 1.10 | — | — |
| raster 24px | Roboto-Regular | 7387.6 ±564.2 | 8608.8 ±579.1 | 0.86 | — | — |
| raster 48px | Roboto-Regular | 11607.9 ±394.9 | 13253.3 ±1603.0 | 0.88 | — | — |
| raster 96px | Roboto-Regular | 24255.3 ±3186.8 | 21909.9 ±2195.9 | 1.11 | — | — |
| cmap | Comfortaa-Regular-new | 4082.4 ±485.4 | 3567.0 ±495.1 | 1.14 | 4997.6 ±379.1 | 0.82 |
| advance | Comfortaa-Regular-new | 0.7 ±0.0 | 11.9 ±0.7 | 0.06 | 9.9 ±0.7 | 0.07 |
| v advance | Comfortaa-Regular-new | 24.0 ±0.8 | — | — | 24.4 ±1.2 | 0.98 |
| v origin | Comfortaa-Regular-new | 125.4 ±7.3 | — | — | 77.3 ±5.1 | 1.62 |
| outline unscaled | Comfortaa-Regular-new | 594.2 ±46.4 | 489.6 ±32.3 | 1.21 | 479.0 ±26.3 | 1.24 |
| outline 48px | Comfortaa-Regular-new | 588.3 ±9.8 | 647.6 ±61.4 | 0.91 | 492.6 ±10.1 | 1.19 |
| autohint 16px normal | Comfortaa-Regular-new | 7868.2 ±235.1 | 2894.3 ±140.9 | 2.72 | — | — |
| autohint 16px light | Comfortaa-Regular-new | 7303.9 ±526.8 | 2232.7 ±139.0 | 3.27 | — | — |
| raster 12px | Comfortaa-Regular-new | 1517.7 ±48.0 | 1782.8 ±205.7 | 0.85 | — | — |
| raster 24px | Comfortaa-Regular-new | 2769.3 ±450.9 | 2230.8 ±67.7 | 1.24 | — | — |
| raster 48px | Comfortaa-Regular-new | 3816.0 ±260.0 | 4101.4 ±389.1 | 0.93 | — | — |
| raster 96px | Comfortaa-Regular-new | 7424.8 ±491.8 | 6674.1 ±472.2 | 1.11 | — | — |
| cmap | NotoNastaliqUrdu-Regular | 3142.9 ±74.9 | 3355.6 ±170.3 | 0.94 | 3761.7 ±127.7 | 0.84 |
| advance | NotoNastaliqUrdu-Regular | 0.9 ±0.0 | 13.6 ±0.2 | 0.06 | 9.6 ±0.2 | 0.09 |
| v advance | NotoNastaliqUrdu-Regular | 33.2 ±7.8 | — | — | 55.9 ±8.0 | 0.59 |
| v origin | NotoNastaliqUrdu-Regular | 165.7 ±26.4 | — | — | 133.2 ±16.9 | 1.24 |
| outline unscaled | NotoNastaliqUrdu-Regular | 763.7 ±42.2 | 757.4 ±67.6 | 1.01 | 834.2 ±88.0 | 0.92 |
| outline 48px | NotoNastaliqUrdu-Regular | 1343.0 ±396.7 | 829.6 ±115.1 | 1.62 | 1277.6 ±222.2 | 1.05 |
| autohint 16px normal | NotoNastaliqUrdu-Regular | 10681.2 ±2037.9 | 4712.2 ±612.7 | 2.27 | — | — |
| autohint 16px light | NotoNastaliqUrdu-Regular | 8706.0 ±904.6 | 3875.2 ±256.3 | 2.25 | — | — |
| raster 12px | NotoNastaliqUrdu-Regular | 2142.2 ±61.7 | 2247.3 ±66.8 | 0.95 | — | — |
| raster 24px | NotoNastaliqUrdu-Regular | 3444.8 ±381.5 | 3419.1 ±275.6 | 1.01 | — | — |
| raster 48px | NotoNastaliqUrdu-Regular | 6290.9 ±939.3 | 6419.2 ±656.3 | 0.98 | — | — |
| raster 96px | NotoNastaliqUrdu-Regular | 9308.1 ±137.5 | 9781.7 ±287.9 | 0.95 | — | — |
| cmap | RobotoFlex-Variable | 3619.8 ±507.1 | 3285.2 ±58.2 | 1.10 | 4069.9 ±115.2 | 0.89 |
| advance | RobotoFlex-Variable | 0.9 ±0.2 | 22.4 ±3.2 | 0.04 | 13.9 ±2.7 | 0.06 |
| v advance | RobotoFlex-Variable | 42.4 ±7.8 | — | — | 46.0 ±12.2 | 0.92 |
| v origin | RobotoFlex-Variable | 155.9 ±37.7 | — | — | 119.4 ±15.6 | 1.31 |
| outline unscaled | RobotoFlex-Variable | 484.0 ±34.1 | 548.9 ±103.9 | 0.88 | 474.5 ±62.3 | 1.02 |
| outline 48px | RobotoFlex-Variable | 447.0 ±17.0 | 489.4 ±41.2 | 0.91 | 405.3 ±24.5 | 1.10 |
| autohint 16px normal | RobotoFlex-Variable | 252416.6 ±22582.6 | 2880.9 ±255.9 | 87.62 | — | — |
| autohint 16px light | RobotoFlex-Variable | 209610.3 ±8451.1 | 2214.7 ±183.0 | 94.65 | — | — |
| raster 12px | RobotoFlex-Variable | 3554.6 ±77.7 | 3672.7 ±96.6 | 0.97 | — | — |
| raster 24px | RobotoFlex-Variable | 6763.9 ±161.0 | 6889.3 ±79.1 | 0.98 | — | — |
| raster 48px | RobotoFlex-Variable | 16778.0 ±314.3 | 18127.2 ±325.1 | 0.93 | — | — |
| raster 96px | RobotoFlex-Variable | 51174.1 ±615.2 | 61803.2 ±2256.6 | 0.83 | — | — |
| cmap | SourceSerifVariable-Roman | 3480.8 ±19.2 | 3458.1 ±21.3 | 1.01 | 4387.6 ±29.2 | 0.79 |
| advance | SourceSerifVariable-Roman | 1.0 ±0.0 | 16.6 ±0.4 | 0.06 | 12.0 ±0.1 | 0.08 |
| v advance | SourceSerifVariable-Roman | 28.7 ±0.1 | — | — | 53.7 ±0.4 | 0.53 |
| v origin | SourceSerifVariable-Roman | 170.7 ±1.5 | — | — | 133.2 ±0.6 | 1.28 |
| outline unscaled | SourceSerifVariable-Roman | 839.8 ±11.0 | 758.7 ±12.1 | 1.11 | 762.1 ±3.8 | 1.10 |
| outline 48px | SourceSerifVariable-Roman | 912.8 ±21.6 | 878.2 ±14.1 | 1.04 | 729.7 ±5.2 | 1.25 |
| autohint 16px normal | SourceSerifVariable-Roman | 27898.9 ±347.0 | 5742.4 ±141.5 | 4.86 | — | — |
| autohint 16px light | SourceSerifVariable-Roman | 26215.7 ±133.3 | 4460.1 ±30.1 | 5.88 | — | — |
| raster 12px | SourceSerifVariable-Roman | 2423.9 ±75.5 | 2494.3 ±12.8 | 0.97 | — | — |
| raster 24px | SourceSerifVariable-Roman | 3288.9 ±28.2 | 3679.2 ±60.6 | 0.89 | — | — |
| raster 48px | SourceSerifVariable-Roman | 5443.9 ±125.4 | 5877.5 ±58.8 | 0.93 | — | — |
| raster 96px | SourceSerifVariable-Roman | 9829.1 ±408.2 | 10347.1 ±116.9 | 0.95 | — | — |
| HVAR item delta cached | RobotoFlex-Variable.ttf | 80.6 ±3.0 | — | — | — | — |
| HVAR item delta copied font | RobotoFlex-Variable.ttf | 549.6 ±7.3 | — | — | — | — |
| HVAR item delta different font | RobotoFlex-Variable.ttf | 557.9 ±19.7 | — | — | — | — |
| HVAR item delta cached | SourceSerifVariable-Roman.ttf | 46.5 ±3.7 | — | — | — | — |
| HVAR item delta copied font | SourceSerifVariable-Roman.ttf | 100.9 ±14.0 | — | — | — | — |
| HVAR item delta different font | SourceSerifVariable-Roman.ttf | 97.9 ±9.6 | — | — | — | — |
| MVAR item delta static default | SourceSerifVariable-Roman.ttf | 0.0 ±0.0 | — | — | — | — |
| HVAR item delta cached | AdobeVFPrototype.otf | 10.8 ±0.9 | — | — | — | — |
| HVAR item delta copied font | AdobeVFPrototype.otf | 23.1 ±2.3 | — | — | — | — |
| HVAR item delta different font | AdobeVFPrototype.otf | 24.4 ±3.0 | — | — | — | — |
| MVAR item delta static default | AdobeVFPrototype.otf | 0.1 ±0.0 | — | — | — | — |
| shaping en-thelittleprince.txt | Roboto-Regular | 30888.2 ±2252.8 | — | — | 7154.1 ±696.5 | 4.32 |
| first shaping en-thelittleprince.txt | Roboto-Regular | 51.0 ±1.7 | — | — | 68.9 ±8.2 | 0.74 |
| shaping en-words.txt | Roboto-Regular | 39886.5 ±5266.1 | — | — | 9593.2 ±939.4 | 4.16 |
| first shaping en-words.txt | Roboto-Regular | 30.8 ±0.6 | — | — | 52.4 ±3.5 | 0.59 |
| shaping react-dom.txt | SourceSerifVariable-Roman | 218245.9 ±4545.8 | — | — | 84602.7 ±7134.3 | 2.58 |
| first shaping react-dom.txt | SourceSerifVariable-Roman | 15.8 ±1.2 | — | — | 14.8 ±1.0 | 1.07 |
| shaping hi-words.txt | NotoSansDevanagari-Regular | 50647.2 ±5839.2 | — | — | 25229.1 ±2648.2 | 2.01 |
| first shaping hi-words.txt | NotoSansDevanagari-Regular | 44.9 ±2.1 | — | — | 45.2 ±2.0 | 0.99 |
| shaping fa-thelittleprince.txt | Amiri-Regular | 75082.4 ±1584.8 | — | — | 48331.5 ±1249.9 | 1.55 |
| first shaping fa-thelittleprince.txt | Amiri-Regular | 112.2 ±4.4 | — | — | 43.3 ±2.0 | 2.59 |
| shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 254505.6 ±8518.6 | — | — | 73662.8 ±5955.7 | 3.46 |
| first shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 196.2 ±26.3 | — | — | 1825.2 ±38.4 | 0.11 |
| shaping fa-words.txt | NotoNastaliqUrdu-Regular | 296862.2 ±16655.2 | — | — | 77599.1 ±2644.9 | 3.83 |
| first shaping fa-words.txt | NotoNastaliqUrdu-Regular | 153.6 ±5.4 | — | — | 1947.5 ±71.6 | 0.08 |
| shaping fa-thelittleprince.txt | Gulzar-Regular | 4940253.5 ±151233.0 | — | — | 908720.2 ±38356.5 | 5.44 |
| first shaping fa-thelittleprince.txt | Gulzar-Regular | 1758.9 ±45.4 | — | — | 1677.7 ±86.2 | 1.05 |
| shaping fa-words.txt | Gulzar-Regular | 3436100.0 ±117497.8 | — | — | 690116.3 ±29534.2 | 4.98 |
| first shaping fa-words.txt | Gulzar-Regular | 897.0 ±6.8 | — | — | 1402.0 ±42.7 | 0.64 |
| shaping duployan.txt | NotoSansDuployan-Regular | 7697513.8 ±198801.6 | — | — | 1812380.8 ±45043.7 | 4.25 |
| first shaping duployan.txt | NotoSansDuployan-Regular | 25924.6 ±808.7 | — | — | 6911.8 ±209.6 | 3.75 |
| shaping ja-runs.txt | Mplus1p-Regular | 23327.1 ±855.8 | — | — | 14871.7 ±355.7 | 1.57 |
| first shaping ja-runs.txt | Mplus1p-Regular | 13.5 ±0.7 | — | — | 15.2 ±1.0 | 0.89 |
| shaping ja-runs.txt TTB | Mplus1p-Regular | 29078.6 ±404.9 | — | — | 18027.6 ±855.1 | 1.61 |
| first shaping ja-runs.txt TTB | Mplus1p-Regular | 12.0 ±0.1 | — | — | 7.7 ±0.1 | 1.56 |
| shaping role-default-und | extra/arabic | 1.5 ±0.0 | — | — | 1.0 ±0.0 | 1.56 |
| first shaping role-default-und | extra/arabic | 24.8 ±0.3 | — | — | 17.3 ±0.1 | 1.44 |
| shaping role-default-und | extra/devanagari | 2.0 ±0.0 | — | — | 1.1 ±0.0 | 1.74 |
| first shaping role-default-und | extra/devanagari | 92.6 ±3.5 | — | — | 1348.1 ±48.1 | 0.07 |
| shaping role-default-und | extra/khmer | 0.9 ±0.0 | — | — | 0.6 ±0.0 | 1.57 |
| first shaping role-default-und | extra/khmer | 39.6 ±2.9 | — | — | 19.9 ±0.7 | 1.99 |
| shaping role-default-und | extra/myanmar | 2.6 ±0.0 | — | — | 1.3 ±0.1 | 2.03 |
| first shaping role-default-und | extra/myanmar | 84.3 ±0.1 | — | — | 47.2 ±1.1 | 1.78 |
| shaping role-default-und | extra/balinese | 8.2 ±0.0 | — | — | 4.6 ±0.0 | 1.80 |
| first shaping role-default-und | extra/balinese | 140.4 ±3.4 | — | — | 41.2 ±3.4 | 3.41 |
| shaping role-default-und | extra/hebrew | 1.5 ±0.1 | — | — | 1.0 ±0.0 | 1.57 |
| first shaping role-default-und | extra/hebrew | 10.7 ±0.2 | — | — | 10.1 ±0.3 | 1.06 |
| shaping role-default-und | extra/source-serif | 1.4 ±0.1 | — | — | 0.5 ±0.0 | 2.88 |
| first shaping role-default-und | extra/source-serif | 28.2 ±0.4 | — | — | 22.6 ±0.8 | 1.25 |
| shaping role-default-und TTB | extra/source-han | 0.4 ±0.0 | — | — | 0.3 ±0.0 | 1.46 |
| first shaping role-default-und TTB | extra/source-han | 67.5 ±5.1 | — | — | 25.9 ±0.9 | 2.61 |
| shaping role-default-und | extra/amstelvar | 0.6 ±0.0 | — | — | 0.4 ±0.0 | 1.54 |
| first shaping role-default-und | extra/amstelvar | 3.2 ±0.2 | — | — | 11.4 ±0.9 | 0.28 |
| shaping react-dom.txt wght=500 | SourceSerifVariable-Roman | 287358.3 ±11393.5 | — | — | 87559.0 ±3422.2 | 3.28 |
| subset (42 glyphs, retain-gids) | Roboto-Regular | 291.9 ±15.4 | — | — | 137.4 ±4.6 | 2.12 |
| subset (2322 characters) | Roboto-Regular | 385.3 ±17.4 | — | — | 132.3 ±5.1 | 2.91 |
| subset prepared (42 glyphs, retain-gids) | Roboto-Regular | 166.1 ±4.2 | — | — | 123.7 ±22.2 | 1.34 |
| subset prepared (2322 characters) | Roboto-Regular | 293.6 ±17.6 | — | — | 99.6 ±4.0 | 2.95 |
| preprocess | Roboto-Regular | 208.1 ±0.8 | — | — | 697.8 ±30.7 | 0.30 |
| subset (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 58523.3 ±2422.3 | — | — | 14138.4 ±1331.1 | 4.14 |
| subset (2322 characters) | SourceHanSans-Regular_subset | 38639.8 ±804.8 | — | — | 13873.3 ±107.8 | 2.79 |
| subset prepared (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 42251.6 ±698.8 | — | — | 5658.4 ±157.9 | 7.47 |
| subset prepared (2322 characters) | SourceHanSans-Regular_subset | 21461.0 ±755.7 | — | — | 5878.9 ±143.3 | 3.65 |
| preprocess | SourceHanSans-Regular_subset | 59483.2 ±2424.6 | — | — | 52294.8 ±3646.8 | 1.14 |
| subset (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 114.2 ±3.1 | — | — | 146.4 ±6.3 | 0.78 |
| subset (2322 characters) | NotoNastaliqUrdu-Bold | 225.5 ±10.3 | — | — | 158.3 ±4.8 | 1.42 |
| subset prepared (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 90.2 ±6.4 | — | — | 66.4 ±1.6 | 1.36 |
| subset prepared (2322 characters) | NotoNastaliqUrdu-Bold | 199.7 ±4.9 | — | — | 84.9 ±7.2 | 2.35 |
| preprocess | NotoNastaliqUrdu-Bold | 67.7 ±4.4 | — | — | 14536.2 ±362.9 | 0.00 |
| subset unicode range 10 | Roboto-Regular.ttf | 62.6 ±3.7 | — | — | 39.0 ±1.2 | 1.61 |
| subset unicode range 10, retain-gids | Roboto-Regular.ttf | 67.3 ±8.1 | — | — | 41.9 ±1.8 | 1.60 |
| subset unicode range 64 | Roboto-Regular.ttf | 218.6 ±29.6 | — | — | 106.9 ±4.5 | 2.04 |
| subset unicode range 64, retain-gids | Roboto-Regular.ttf | 204.3 ±12.0 | — | — | 151.8 ±20.5 | 1.35 |
| subset unicode range 512 | Roboto-Regular.ttf | 1111.1 ±56.3 | — | — | 509.8 ±17.0 | 2.18 |
| subset unicode range 512, retain-gids | Roboto-Regular.ttf | 1194.9 ±70.1 | — | — | 600.4 ±73.0 | 1.99 |
| subset unicode range 1000 | Roboto-Regular.ttf | 1595.9 ±94.6 | — | — | 845.8 ±98.3 | 1.89 |
| subset unicode range 1000, retain-gids | Roboto-Regular.ttf | 1532.4 ±56.9 | — | — | 694.2 ±59.2 | 2.21 |
| subset unicode range 10 | Amiri-Regular.ttf | 152.2 ±3.7 | — | — | 84.6 ±13.0 | 1.80 |
| subset unicode range 10, retain-gids | Amiri-Regular.ttf | 187.5 ±26.2 | — | — | 74.5 ±2.6 | 2.52 |
| subset unicode range 64 | Amiri-Regular.ttf | 412.0 ±50.3 | — | — | 233.1 ±42.9 | 1.77 |
| subset unicode range 64, retain-gids | Amiri-Regular.ttf | 489.0 ±45.8 | — | — | 248.7 ±22.0 | 1.97 |
| subset unicode range 512 | Amiri-Regular.ttf | 4673.1 ±286.0 | — | — | 3390.1 ±165.2 | 1.38 |
| subset unicode range 512, retain-gids | Amiri-Regular.ttf | 6103.1 ±932.4 | — | — | 3943.1 ±376.2 | 1.55 |
| subset unicode range 4096 | Amiri-Regular.ttf | 8076.9 ±572.2 | — | — | 5465.2 ±442.5 | 1.48 |
| subset unicode range 4096, retain-gids | Amiri-Regular.ttf | 9529.5 ±1425.6 | — | — | 5255.4 ±276.9 | 1.81 |
| subset unicode range 10 | NotoNastaliqUrdu-Regular.ttf | 75.6 ±8.0 | — | — | 75.4 ±16.0 | 1.00 |
| subset unicode range 10, retain-gids | NotoNastaliqUrdu-Regular.ttf | 103.4 ±15.7 | — | — | 82.5 ±10.8 | 1.25 |
| subset unicode range 64 | NotoNastaliqUrdu-Regular.ttf | 23698.4 ±3196.7 | — | — | 3524.8 ±529.4 | 6.72 |
| subset unicode range 64, retain-gids | NotoNastaliqUrdu-Regular.ttf | 22854.7 ±2000.5 | — | — | 2612.6 ±179.4 | 8.75 |
| subset unicode range 512 | NotoNastaliqUrdu-Regular.ttf | 84860.8 ±8523.2 | — | — | 43536.4 ±4251.3 | 1.95 |
| subset unicode range 512, retain-gids | NotoNastaliqUrdu-Regular.ttf | 75357.2 ±3073.1 | — | — | 40100.9 ±2195.7 | 1.88 |
| subset unicode range 1400 | NotoNastaliqUrdu-Regular.ttf | 70249.6 ±4440.3 | — | — | 33141.4 ±1983.2 | 2.12 |
| subset unicode range 1400, retain-gids | NotoNastaliqUrdu-Regular.ttf | 85438.4 ±10529.9 | — | — | 36926.9 ±4996.3 | 2.31 |
| subset unicode range 10 | NotoSansDevanagari-Regular.ttf | 70.4 ±2.0 | — | — | 70.0 ±12.4 | 1.01 |
| subset unicode range 10, retain-gids | NotoSansDevanagari-Regular.ttf | 88.0 ±4.1 | — | — | 62.8 ±3.4 | 1.40 |
| subset unicode range 64 | NotoSansDevanagari-Regular.ttf | 191.2 ±9.9 | — | — | 152.0 ±12.7 | 1.26 |
| subset unicode range 64, retain-gids | NotoSansDevanagari-Regular.ttf | 223.4 ±14.5 | — | — | 131.7 ±4.7 | 1.70 |
| subset unicode range 512 | NotoSansDevanagari-Regular.ttf | 4299.0 ±378.0 | — | — | 1842.4 ±98.4 | 2.33 |
| subset unicode range 512, retain-gids | NotoSansDevanagari-Regular.ttf | 4337.6 ±384.1 | — | — | 2035.1 ±217.6 | 2.13 |
| subset unicode range 1000 | NotoSansDevanagari-Regular.ttf | 4411.1 ±340.3 | — | — | 2000.0 ±131.5 | 2.21 |
| subset unicode range 1000, retain-gids | NotoSansDevanagari-Regular.ttf | 4228.5 ±199.5 | — | — | 1831.6 ±186.6 | 2.31 |
| subset unicode range 10 | Mplus1p-Regular.ttf | 61.2 ±4.1 | — | — | 42.2 ±4.7 | 1.45 |
| subset unicode range 10, retain-gids | Mplus1p-Regular.ttf | 58.3 ±4.2 | — | — | 34.0 ±0.8 | 1.72 |
| subset unicode range 64 | Mplus1p-Regular.ttf | 204.6 ±45.1 | — | — | 86.8 ±4.1 | 2.36 |
| subset unicode range 64, retain-gids | Mplus1p-Regular.ttf | 179.4 ±13.6 | — | — | 96.5 ±15.0 | 1.86 |
| subset unicode range 512 | Mplus1p-Regular.ttf | 634.4 ±30.5 | — | — | 268.9 ±14.7 | 2.36 |
| subset unicode range 512, retain-gids | Mplus1p-Regular.ttf | 927.6 ±125.5 | — | — | 432.4 ±46.9 | 2.15 |
| subset unicode range 4096 | Mplus1p-Regular.ttf | 4568.9 ±188.7 | — | — | 1846.0 ±70.2 | 2.47 |
| subset unicode range 4096, retain-gids | Mplus1p-Regular.ttf | 5254.5 ±655.1 | — | — | 2044.1 ±88.8 | 2.57 |
| subset unicode range 10000 | Mplus1p-Regular.ttf | 10105.9 ±372.1 | — | — | 4528.2 ±226.3 | 2.23 |
| subset unicode range 10000, retain-gids | Mplus1p-Regular.ttf | 10633.7 ±205.7 | — | — | 4529.2 ±214.9 | 2.35 |
| subset unicode range 10 | SourceHanSans-Regular_subset.otf | 159.1 ±3.4 | — | — | 63.4 ±3.8 | 2.51 |
| subset unicode range 10, retain-gids | SourceHanSans-Regular_subset.otf | 37610.6 ±3181.1 | — | — | 339.4 ±9.2 | 110.81 |
| subset unicode range 64 | SourceHanSans-Regular_subset.otf | 407.3 ±71.1 | — | — | 104.6 ±5.4 | 3.89 |
| subset unicode range 64, retain-gids | SourceHanSans-Regular_subset.otf | 38495.4 ±866.0 | — | — | 403.0 ±31.6 | 95.52 |
| subset unicode range 512 | SourceHanSans-Regular_subset.otf | 1611.1 ±56.5 | — | — | 763.4 ±27.4 | 2.11 |
| subset unicode range 512, retain-gids | SourceHanSans-Regular_subset.otf | 39426.3 ±2789.4 | — | — | 1157.5 ±117.6 | 34.06 |
| subset unicode range 4096 | SourceHanSans-Regular_subset.otf | 43307.5 ±2681.9 | — | — | 11281.8 ±535.5 | 3.84 |
| subset unicode range 4096, retain-gids | SourceHanSans-Regular_subset.otf | 56458.5 ±768.7 | — | — | 12023.4 ±712.7 | 4.70 |
| subset unicode range 10000 | SourceHanSans-Regular_subset.otf | 58949.1 ±1229.9 | — | — | 13149.1 ±301.8 | 4.48 |
| subset unicode range 10000, retain-gids | SourceHanSans-Regular_subset.otf | 69123.7 ±1688.3 | — | — | 14401.8 ±669.9 | 4.80 |
| subset unicode range 10 | SourceSansPro-Regular.otf | 119.7 ±6.4 | — | — | 60.9 ±1.3 | 1.97 |
| subset unicode range 10, retain-gids | SourceSansPro-Regular.otf | 838.2 ±33.3 | — | — | 138.8 ±3.7 | 6.04 |
| subset unicode range 64 | SourceSansPro-Regular.otf | 343.9 ±34.3 | — | — | 156.1 ±11.2 | 2.20 |
| subset unicode range 64, retain-gids | SourceSansPro-Regular.otf | 1181.2 ±82.1 | — | — | 275.5 ±16.5 | 4.29 |
| subset unicode range 512 | SourceSansPro-Regular.otf | 1549.9 ±59.4 | — | — | 667.2 ±23.7 | 2.32 |
| subset unicode range 512, retain-gids | SourceSansPro-Regular.otf | 2277.2 ±43.5 | — | — | 729.8 ±24.2 | 3.12 |
| subset unicode range 2000 | SourceSansPro-Regular.otf | 4206.2 ±641.2 | — | — | 1420.0 ±33.0 | 2.96 |
| subset unicode range 2000, retain-gids | SourceSansPro-Regular.otf | 3790.4 ±100.0 | — | — | 1514.7 ±127.6 | 2.50 |

## wasm

| 項目 | フォント | sofel (µs) | FreeType (µs) | sofel ÷ FreeType | HarfBuzz (µs) | sofel ÷ HarfBuzz |
|---|---|---:|---:|---:|---:|---:|
| location wght=500 | RobotoFlex-Variable | 23.4 ±0.6 | 0.0 ±0.0 | 655.03 | 0.3 ±0.0 | 86.53 |
| box wght=500 | RobotoFlex-Variable | 4711.9 ±120.6 | — | — | 2361.5 ±67.3 | 2.00 |
| location with reference queries wght=499/500 | RobotoFlex-Variable | 25.2 ±1.0 | 2.1 ±0.0 | 12.25 | 3.0 ±0.3 | 8.46 |
| advance wght=500 | RobotoFlex-Variable | 157.4 ±5.7 | 113.9 ±5.5 | 1.38 | 123.8 ±11.8 | 1.27 |
| outline unscaled wght=500 | RobotoFlex-Variable | 5412.1 ±94.1 | 1761.2 ±48.4 | 3.07 | 1828.3 ±51.5 | 2.96 |
| outline 48px wght=500 | RobotoFlex-Variable | 5819.4 ±156.6 | 1899.0 ±39.3 | 3.06 | 1812.9 ±51.0 | 3.21 |
| raster 24px wght=500 | RobotoFlex-Variable | 15008.0 ±482.9 | 11032.3 ±142.9 | 1.36 | — | — |
| location wght=500 | SourceSerifVariable-Roman | 1.2 ±0.0 | 0.0 ±0.0 | 73.15 | 0.1 ±0.0 | 13.91 |
| box wght=500 | SourceSerifVariable-Roman | 3856.0 ±59.3 | — | — | 1316.7 ±33.5 | 2.93 |
| location with reference queries wght=499/500 | SourceSerifVariable-Roman | 1.3 ±0.0 | 0.9 ±0.0 | 1.52 | 1.4 ±0.0 | 0.93 |
| advance wght=500 | SourceSerifVariable-Roman | 112.1 ±2.0 | 89.4 ±1.7 | 1.25 | 93.9 ±1.3 | 1.19 |
| outline unscaled wght=500 | SourceSerifVariable-Roman | 4669.1 ±188.6 | 2343.9 ±35.8 | 1.99 | 1807.5 ±32.9 | 2.58 |
| outline 48px wght=500 | SourceSerifVariable-Roman | 4907.9 ±82.5 | 2809.8 ±74.7 | 1.75 | 1903.3 ±24.4 | 2.58 |
| raster 24px wght=500 | SourceSerifVariable-Roman | 9223.7 ±691.7 | 6943.8 ±190.3 | 1.33 | — | — |
| location wght=500 | AdobeVFPrototype | 20.1 ±0.2 | 0.0 ±0.0 | 826.93 | 0.1 ±0.0 | 206.65 |
| box wght=500 | AdobeVFPrototype | 1670.6 ±17.1 | — | — | 2048.9 ±20.2 | 0.82 |
| location with reference queries wght=499/500 | AdobeVFPrototype | 20.5 ±0.3 | 7.5 ±0.1 | 2.73 | 6.7 ±0.2 | 3.06 |
| advance wght=500 | AdobeVFPrototype | 25.4 ±0.7 | 20.5 ±0.5 | 1.24 | 13.8 ±0.1 | 1.84 |
| outline unscaled wght=500 | AdobeVFPrototype | 5885.6 ±75.2 | 1949.6 ±23.7 | 3.02 | 2058.3 ±23.4 | 2.86 |
| outline 48px wght=500 | AdobeVFPrototype | 6392.5 ±198.1 | 1991.3 ±25.4 | 3.21 | 2046.8 ±30.1 | 3.12 |
| raster 24px wght=500 | AdobeVFPrototype | 6883.8 ±156.1 | 2863.1 ±72.8 | 2.40 | — | — |
| Unicode properties (1682970 characters) | perf/texts | 16766.7 ±300.6 | — | — | 32129.7 ±566.2 | 0.52 |
| cmap | extra/arabic | 0.2 ±0.0 | 0.4 ±0.0 | 0.70 | 0.4 ±0.0 | 0.57 |
| advance | extra/arabic | 0.2 ±0.0 | 4.9 ±0.1 | 0.04 | 2.8 ±0.0 | 0.07 |
| outline unscaled sampled | extra/arabic | 80.1 ±1.1 | 73.8 ±0.8 | 1.09 | — | — |
| cmap | extra/devanagari | 0.2 ±0.0 | 0.3 ±0.0 | 0.73 | 0.4 ±0.0 | 0.54 |
| advance | extra/devanagari | 0.2 ±0.0 | 5.0 ±0.1 | 0.04 | 2.8 ±0.1 | 0.07 |
| outline unscaled sampled | extra/devanagari | 89.5 ±2.1 | 83.6 ±1.6 | 1.07 | — | — |
| cmap | extra/khmer | 0.2 ±0.0 | 0.3 ±0.0 | 0.73 | 0.3 ±0.0 | 0.76 |
| advance | extra/khmer | 0.2 ±0.0 | 4.9 ±0.0 | 0.04 | 2.8 ±0.1 | 0.07 |
| outline unscaled sampled | extra/khmer | 84.7 ±2.0 | 80.3 ±1.3 | 1.05 | — | — |
| cmap | extra/myanmar | 0.2 ±0.0 | 0.3 ±0.0 | 0.75 | 0.3 ±0.0 | 0.75 |
| advance | extra/myanmar | 0.2 ±0.0 | 5.0 ±0.1 | 0.04 | 2.9 ±0.1 | 0.07 |
| outline unscaled sampled | extra/myanmar | 102.0 ±3.5 | 90.3 ±1.6 | 1.13 | — | — |
| cmap | extra/balinese | 0.2 ±0.0 | 0.3 ±0.0 | 0.84 | 0.3 ±0.0 | 0.78 |
| advance | extra/balinese | 0.2 ±0.0 | 5.6 ±0.2 | 0.04 | 3.2 ±0.0 | 0.07 |
| outline unscaled sampled | extra/balinese | 137.5 ±4.0 | 124.3 ±5.9 | 1.11 | — | — |
| cmap | extra/hebrew | 0.2 ±0.0 | 0.3 ±0.0 | 0.72 | 0.3 ±0.0 | 0.72 |
| advance | extra/hebrew | 0.2 ±0.0 | 5.0 ±0.1 | 0.04 | 3.0 ±0.1 | 0.07 |
| outline unscaled sampled | extra/hebrew | 54.9 ±2.0 | 57.2 ±1.7 | 0.96 | — | — |
| cmap | extra/source-serif | 0.2 ±0.0 | 0.3 ±0.0 | 0.71 | 0.4 ±0.0 | 0.55 |
| advance | extra/source-serif | 0.2 ±0.0 | 5.0 ±0.1 | 0.04 | 2.9 ±0.1 | 0.07 |
| outline unscaled sampled | extra/source-serif | 3705.0 ±68.8 | 1235.7 ±31.5 | 3.00 | — | — |
| cmap | extra/stix-math | 0.3 ±0.0 | 0.4 ±0.0 | 0.71 | 0.5 ±0.0 | 0.54 |
| advance | extra/stix-math | 0.2 ±0.0 | 5.3 ±0.1 | 0.04 | 3.0 ±0.0 | 0.07 |
| outline unscaled sampled | extra/stix-math | 448.2 ±8.9 | 479.7 ±5.7 | 0.93 | — | — |
| MATH constants | extra/stix-math | 0.3 ±0.0 | — | — | 0.9 ±0.0 | 0.29 |
| cmap | extra/source-han | 0.3 ±0.0 | 0.4 ±0.0 | 0.70 | 0.4 ±0.0 | 0.68 |
| advance | extra/source-han | 0.2 ±0.0 | 5.1 ±0.1 | 0.04 | 3.0 ±0.2 | 0.07 |
| outline unscaled sampled | extra/source-han | 423.0 ±13.6 | 303.4 ±8.8 | 1.39 | — | — |
| vertical advance | extra/source-han | 1.0 ±0.0 | — | — | 3.0 ±0.1 | 0.33 |
| cmap | extra/amstelvar | 0.2 ±0.0 | 0.3 ±0.0 | 0.73 | 0.3 ±0.0 | 0.68 |
| advance | extra/amstelvar | 0.2 ±0.0 | 5.1 ±0.1 | 0.04 | 3.0 ±0.1 | 0.07 |
| outline unscaled sampled | extra/amstelvar | 100.1 ±2.9 | 107.5 ±2.8 | 0.93 | — | — |
| cmap | extra/color-cff | 0.2 ±0.0 | 0.2 ±0.0 | 0.74 | 0.2 ±0.0 | 0.67 |
| advance | extra/color-cff | 0.1 ±0.0 | 1.3 ±0.0 | 0.04 | 0.8 ±0.0 | 0.07 |
| outline unscaled sampled | extra/color-cff | 19.8 ±0.5 | 15.5 ±0.2 | 1.28 | — | — |
| cmap | extra/color-sbix | 0.2 ±0.0 | 0.2 ±0.0 | 0.75 | 0.3 ±0.0 | 0.66 |
| advance | extra/color-sbix | 0.1 ±0.0 | 1.2 ±0.0 | 0.04 | 0.7 ±0.0 | 0.07 |
| outline unscaled sampled | extra/color-sbix | 2.4 ±0.0 | 3.0 ±0.0 | 0.81 | — | — |
| cmap | extra/color-svg | 0.2 ±0.0 | 0.2 ±0.0 | 0.82 | 0.2 ±0.0 | 0.71 |
| advance | extra/color-svg | 0.1 ±0.0 | 1.4 ±0.1 | 0.04 | 0.7 ±0.0 | 0.07 |
| outline unscaled sampled | extra/color-svg | 2.3 ±0.1 | 2.8 ±0.1 | 0.81 | — | — |
| outline unscaled | SourceSansPro-Regular | 7059.7 ±246.1 | 5893.2 ±90.8 | 1.20 | 3195.0 ±66.1 | 2.21 |
| outline 48px | SourceSansPro-Regular | 7225.2 ±175.0 | 6099.1 ±107.9 | 1.18 | 3215.9 ±39.0 | 2.25 |
| autohint 16px normal | SourceSansPro-Regular | 14176.5 ±1094.6 | 11607.5 ±89.6 | 1.22 | — | — |
| autohint 16px light | SourceSansPro-Regular | 13863.3 ±1419.7 | 9107.3 ±274.3 | 1.52 | — | — |
| raster 12px | SourceSansPro-Regular | 10087.0 ±459.4 | 7838.6 ±424.0 | 1.29 | — | — |
| raster 24px | SourceSansPro-Regular | 12980.3 ±997.0 | 9972.1 ±760.0 | 1.30 | — | — |
| raster 48px | SourceSansPro-Regular | 13905.0 ±589.2 | 15811.8 ±2457.8 | 0.88 | — | — |
| raster 96px | SourceSansPro-Regular | 23630.2 ±441.9 | 16573.5 ±514.7 | 1.43 | — | — |
| open (FreeType) | SourceSansPro-Regular | 9.7 ±0.3 | 30.2 ±0.7 | 0.32 | — | — |
| glyph extents | SourceSansPro-Regular | 2184.7 ±45.0 | — | — | 2702.3 ±55.1 | 0.81 |
| open (HarfBuzz) | SourceSansPro-Regular | 2.3 ±0.0 | — | — | 3.1 ±0.0 | 0.73 |
| glyph names | SourceSansPro-Regular | 52.0 ±1.0 | — | — | 247.0 ±6.6 | 0.21 |
| glyph from name | SourceSansPro-Regular | 1643.8 ±40.9 | — | — | 500.7 ±13.5 | 3.28 |
| outline unscaled | NotoSerifMyanmar-Regular | 3514.4 ±122.6 | 2828.7 ±62.6 | 1.24 | 1844.1 ±38.2 | 1.91 |
| outline 48px | NotoSerifMyanmar-Regular | 3419.8 ±114.2 | 2893.5 ±40.5 | 1.18 | 1825.1 ±51.4 | 1.87 |
| autohint 16px normal | NotoSerifMyanmar-Regular | 8748.0 ±343.5 | 7993.7 ±877.0 | 1.09 | — | — |
| autohint 16px light | NotoSerifMyanmar-Regular | 8290.1 ±461.8 | 6173.8 ±141.5 | 1.34 | — | — |
| raster 12px | NotoSerifMyanmar-Regular | 6327.1 ±920.9 | 5137.4 ±441.6 | 1.23 | — | — |
| raster 24px | NotoSerifMyanmar-Regular | 7731.5 ±902.1 | 5928.9 ±86.1 | 1.30 | — | — |
| raster 48px | NotoSerifMyanmar-Regular | 12129.6 ±1496.5 | 9809.8 ±1087.4 | 1.24 | — | — |
| raster 96px | NotoSerifMyanmar-Regular | 18778.8 ±978.1 | 17744.9 ±1783.5 | 1.06 | — | — |
| open (FreeType) | NotoSerifMyanmar-Regular | 6.8 ±0.6 | 17.9 ±1.0 | 0.38 | — | — |
| glyph extents | NotoSerifMyanmar-Regular | 1440.1 ±111.8 | — | — | 1759.1 ±51.3 | 0.82 |
| open (HarfBuzz) | NotoSerifMyanmar-Regular | 1.5 ±0.1 | — | — | 3.1 ±0.3 | 0.49 |
| glyph names | NotoSerifMyanmar-Regular | 27.4 ±0.8 | — | — | 41.9 ±1.9 | 0.65 |
| glyph from name | NotoSerifMyanmar-Regular | 349.1 ±12.6 | — | — | 99.6 ±5.4 | 3.51 |
| outline unscaled | AdobeVFPrototype | 7570.8 ±973.5 | 2664.5 ±269.5 | 2.84 | 2324.9 ±222.8 | 3.26 |
| outline 48px | AdobeVFPrototype | 7194.7 ±184.3 | 2680.3 ±337.6 | 2.68 | 2737.4 ±324.7 | 2.63 |
| autohint 16px normal | AdobeVFPrototype | 10347.2 ±663.4 | 3592.8 ±538.5 | 2.88 | — | — |
| autohint 16px light | AdobeVFPrototype | 9009.9 ±507.1 | 3485.3 ±392.2 | 2.59 | — | — |
| raster 12px | AdobeVFPrototype | 8341.5 ±730.4 | 3495.3 ±566.9 | 2.39 | — | — |
| raster 24px | AdobeVFPrototype | 8431.3 ±762.3 | 3308.5 ±74.7 | 2.55 | — | — |
| raster 48px | AdobeVFPrototype | 9722.1 ±726.1 | 4212.9 ±384.2 | 2.31 | — | — |
| raster 96px | AdobeVFPrototype | 11505.8 ±1572.9 | 5097.4 ±243.0 | 2.26 | — | — |
| open (FreeType) | AdobeVFPrototype | 11.3 ±1.3 | 15.2 ±2.4 | 0.74 | — | — |
| glyph extents | AdobeVFPrototype | 1839.2 ±153.2 | — | — | 2358.8 ±111.9 | 0.78 |
| open (HarfBuzz) | AdobeVFPrototype | 3.8 ±0.6 | — | — | 4.2 ±0.2 | 0.91 |
| outline unscaled | SourceHanSans-Regular_subset | 88279.5 ±4108.4 | 94406.5 ±7006.2 | 0.94 | 44653.4 ±4522.0 | 1.98 |
| outline 48px | SourceHanSans-Regular_subset | 78136.5 ±1878.4 | 88532.5 ±7305.4 | 0.88 | 41472.1 ±2762.6 | 1.88 |
| autohint 16px normal | SourceHanSans-Regular_subset | 318452.8 ±26088.0 | 245586.8 ±21338.6 | 1.30 | — | — |
| autohint 16px light | SourceHanSans-Regular_subset | 288145.5 ±14569.4 | 282906.5 ±25789.4 | 1.02 | — | — |
| raster 12px | SourceHanSans-Regular_subset | 137653.1 ±5578.7 | 148912.6 ±6307.2 | 0.92 | — | — |
| raster 24px | SourceHanSans-Regular_subset | 178776.1 ±10947.9 | 165855.7 ±9449.5 | 1.08 | — | — |
| raster 48px | SourceHanSans-Regular_subset | 230244.2 ±10234.4 | 232038.2 ±13926.6 | 0.99 | — | — |
| raster 96px | SourceHanSans-Regular_subset | 415294.7 ±21408.6 | 341331.7 ±17744.5 | 1.22 | — | — |
| cid | SourceHanSans-Regular_subset | 289.1 ±47.7 | 390.3 ±72.5 | 0.74 | — | — |
| cid (no index) | SourceHanSans-Regular_subset | 372463.2 ±23328.5 | 315.7 ±20.0 | 1179.65 | — | — |
| open (FreeType) | SourceHanSans-Regular_subset | 92.0 ±17.0 | 143.9 ±9.6 | 0.64 | — | — |
| glyph extents | SourceHanSans-Regular_subset | 37617.0 ±2618.6 | — | — | 38239.2 ±2172.8 | 0.98 |
| open (HarfBuzz) | SourceHanSans-Regular_subset | 17.6 ±1.1 | — | — | 9.4 ±0.3 | 1.87 |
| glyph color format | extra/color-cff | 3.5 ±0.2 | — | — | 0.7 ±0.1 | 5.13 |
| COLRv1 paint | extra/color-cff | 8.4 ±0.4 | 2.5 ±0.4 | 3.38 | 5.7 ±1.1 | 1.49 |
| COLRv1 recording | extra/color-cff | 7.8 ±0.2 | — | — | — | — |
| color glyph extents | extra/color-cff | 17.3 ±1.3 | — | — | 6.5 ±0.4 | 2.65 |
| glyph color format | extra/color-sbix | 2.8 ±0.1 | — | — | 0.7 ±0.1 | 3.77 |
| bitmap data 16 ppem | extra/color-sbix | 5.6 ±0.2 | — | — | 6.2 ±0.5 | 0.90 |
| bitmap data 109 ppem | extra/color-sbix | 7.9 ±1.2 | — | — | 6.3 ±0.6 | 1.24 |
| bitmap data 136 ppem | extra/color-sbix | 5.9 ±0.4 | — | — | 7.8 ±1.2 | 0.76 |
| bitmap data 0 ppem | extra/color-sbix | 8.1 ±0.9 | — | — | 6.8 ±0.5 | 1.19 |
| color glyph extents | extra/color-sbix | 4.5 ±0.7 | — | — | 3.8 ±0.3 | 1.19 |
| glyph color format | extra/color-svg | 3.1 ±0.9 | — | — | 0.8 ±0.1 | 3.82 |
| SVG documents | extra/color-svg | 1.2 ±0.1 | — | — | 1.0 ±0.2 | 1.25 |
| color glyph extents | extra/color-svg | 2.5 ±0.2 | — | — | 2.1 ±0.3 | 1.23 |
| glyph color format | TwemojiMozilla.subset | 1.0 ±0.2 | — | — | 0.1 ±0.0 | 6.73 |
| COLRv0 layers | TwemojiMozilla.subset | 0.2 ±0.0 | 0.1 ±0.0 | 1.48 | 0.3 ±0.0 | 0.79 |
| COLRv0 raster 12px | TwemojiMozilla.subset | 47.4 ±10.1 | 40.5 ±14.2 | 1.17 | — | — |
| COLRv0 raster 24px | TwemojiMozilla.subset | 59.6 ±3.6 | 55.6 ±11.7 | 1.07 | — | — |
| COLRv0 raster 48px | TwemojiMozilla.subset | 117.9 ±2.0 | 96.6 ±3.5 | 1.22 | — | — |
| COLRv0 paint | TwemojiMozilla.subset | 1.0 ±0.0 | — | — | 0.5 ±0.0 | 1.93 |
| color glyph extents | TwemojiMozilla.subset | 8.3 ±0.4 | — | — | 6.2 ±0.2 | 1.33 |
| glyph color format | test_glyphs-glyf_colr_1 | 30.0 ±1.2 | — | — | 10.7 ±1.6 | 2.80 |
| COLRv0 layers | test_glyphs-glyf_colr_1 | 10.5 ±1.2 | 3.6 ±0.6 | 2.94 | 7.0 ±0.6 | 1.50 |
| COLRv0 raster 12px | test_glyphs-glyf_colr_1 | 200.4 ±12.0 | 160.1 ±20.8 | 1.25 | — | — |
| COLRv0 raster 24px | test_glyphs-glyf_colr_1 | 320.5 ±26.7 | 233.8 ±12.1 | 1.37 | — | — |
| COLRv0 raster 48px | test_glyphs-glyf_colr_1 | 617.8 ±59.3 | 516.2 ±36.3 | 1.20 | — | — |
| COLRv1 paint | test_glyphs-glyf_colr_1 | 102.0 ±5.7 | 39.5 ±4.1 | 2.58 | 68.7 ±11.6 | 1.48 |
| COLRv1 recording | test_glyphs-glyf_colr_1 | 104.2 ±1.8 | — | — | — | — |
| color glyph extents | test_glyphs-glyf_colr_1 | 97.5 ±10.9 | — | — | 71.1 ±12.4 | 1.37 |
| glyph color format | noto_handwriting-glyf_colr_1 | 3.3 ±0.6 | — | — | 0.5 ±0.0 | 6.94 |
| COLRv1 paint | noto_handwriting-glyf_colr_1 | 10.3 ±0.4 | 6.3 ±1.0 | 1.64 | 6.2 ±0.3 | 1.68 |
| COLRv1 recording | noto_handwriting-glyf_colr_1 | 16.1 ±2.0 | — | — | — | — |
| color glyph extents | noto_handwriting-glyf_colr_1 | 14.7 ±1.9 | — | — | 3.3 ±0.3 | 4.41 |
| glyph color format | NotoColorEmoji.subset | 2.6 ±0.6 | — | — | 0.1 ±0.0 | 18.26 |
| bitmap data 16 ppem | NotoColorEmoji.subset | 2.6 ±0.3 | — | — | 1.7 ±0.2 | 1.51 |
| bitmap data 109 ppem | NotoColorEmoji.subset | 2.4 ±0.3 | — | — | 1.5 ±0.1 | 1.58 |
| bitmap data 136 ppem | NotoColorEmoji.subset | 2.3 ±0.3 | — | — | 1.7 ±0.1 | 1.33 |
| bitmap data 0 ppem | NotoColorEmoji.subset | 2.2 ±0.3 | — | — | 1.7 ±0.2 | 1.29 |
| color glyph extents | NotoColorEmoji.subset | 0.9 ±0.0 | — | — | 0.9 ±0.0 | 0.98 |
| glyph color format | noto_handwriting-sbix | 1.2 ±0.0 | — | — | 0.3 ±0.0 | 4.24 |
| bitmap data 16 ppem | noto_handwriting-sbix | 2.6 ±0.0 | — | — | 2.8 ±0.0 | 0.95 |
| bitmap data 109 ppem | noto_handwriting-sbix | 2.6 ±0.0 | — | — | 2.7 ±0.0 | 0.95 |
| bitmap data 136 ppem | noto_handwriting-sbix | 2.8 ±0.0 | — | — | 3.0 ±0.0 | 0.90 |
| bitmap data 0 ppem | noto_handwriting-sbix | 2.7 ±0.0 | — | — | 3.0 ±0.0 | 0.90 |
| color glyph extents | noto_handwriting-sbix | 1.3 ±0.0 | — | — | 1.4 ±0.0 | 0.96 |
| glyph color format | chromacheck-svg | 0.2 ±0.0 | — | — | 0.1 ±0.0 | 3.59 |
| SVG documents | chromacheck-svg | 0.1 ±0.0 | — | — | 0.1 ±0.0 | 1.54 |
| color glyph extents | chromacheck-svg | 0.3 ±0.0 | — | — | 0.2 ±0.0 | 1.48 |
| bitmap pixels 16 ppem | EBDT (built, 200 glyphs) | 110.6 ±2.5 | 68.6 ±0.5 | 1.61 | — | — |
| cmap | Roboto-Regular | 5956.5 ±48.9 | 8174.1 ±125.1 | 0.73 | 11578.5 ±69.7 | 0.51 |
| advance | Roboto-Regular | 5.0 ±0.0 | 131.4 ±0.8 | 0.04 | 74.1 ±0.7 | 0.07 |
| v advance | Roboto-Regular | 109.4 ±0.4 | — | — | 255.3 ±1.5 | 0.43 |
| v origin | Roboto-Regular | 454.7 ±3.1 | — | — | 526.1 ±5.6 | 0.86 |
| outline unscaled | Roboto-Regular | 1998.1 ±61.7 | 2067.6 ±10.2 | 0.97 | 2129.2 ±15.9 | 0.94 |
| outline 48px | Roboto-Regular | 2002.6 ±10.6 | 2428.2 ±82.3 | 0.82 | 2130.3 ±12.5 | 0.94 |
| autohint 16px normal | Roboto-Regular | 28756.4 ±500.0 | 11429.0 ±88.3 | 2.52 | — | — |
| autohint 16px light | Roboto-Regular | 27193.9 ±1889.4 | 8883.3 ±96.7 | 3.06 | — | — |
| raster 12px | Roboto-Regular | 6214.5 ±95.0 | 6646.8 ±104.6 | 0.93 | — | — |
| raster 24px | Roboto-Regular | 9584.1 ±118.1 | 9631.6 ±164.3 | 1.00 | — | — |
| raster 48px | Roboto-Regular | 15282.4 ±91.0 | 13552.9 ±87.4 | 1.13 | — | — |
| raster 96px | Roboto-Regular | 30629.7 ±345.7 | 24423.0 ±128.1 | 1.25 | — | — |
| cmap | Comfortaa-Regular-new | 5737.6 ±107.7 | 7872.6 ±46.6 | 0.73 | 8466.9 ±149.0 | 0.68 |
| advance | Comfortaa-Regular-new | 1.3 ±0.0 | 36.1 ±1.5 | 0.04 | 19.1 ±0.0 | 0.07 |
| v advance | Comfortaa-Regular-new | 38.2 ±0.2 | — | — | 53.3 ±0.6 | 0.72 |
| v origin | Comfortaa-Regular-new | 130.5 ±1.6 | — | — | 125.0 ±2.5 | 1.04 |
| outline unscaled | Comfortaa-Regular-new | 762.0 ±21.8 | 784.6 ±71.5 | 0.97 | 842.2 ±36.2 | 0.90 |
| outline 48px | Comfortaa-Regular-new | 936.8 ±97.4 | 910.2 ±50.1 | 1.03 | 859.4 ±38.1 | 1.09 |
| autohint 16px normal | Comfortaa-Regular-new | 11984.7 ±46.5 | 4102.9 ±326.0 | 2.92 | — | — |
| autohint 16px light | Comfortaa-Regular-new | 11213.4 ±69.8 | 2936.5 ±46.7 | 3.82 | — | — |
| raster 12px | Comfortaa-Regular-new | 2212.3 ±14.2 | 2222.1 ±32.2 | 1.00 | — | — |
| raster 24px | Comfortaa-Regular-new | 3184.9 ±25.0 | 3109.9 ±28.5 | 1.02 | — | — |
| raster 48px | Comfortaa-Regular-new | 6028.2 ±638.5 | 4831.1 ±65.9 | 1.25 | — | — |
| raster 96px | Comfortaa-Regular-new | 10799.5 ±297.1 | 9008.1 ±405.5 | 1.20 | — | — |
| cmap | NotoNastaliqUrdu-Regular | 5636.1 ±127.5 | 7780.9 ±76.4 | 0.72 | 7998.0 ±65.7 | 0.70 |
| advance | NotoNastaliqUrdu-Regular | 1.7 ±0.0 | 44.4 ±0.4 | 0.04 | 25.1 ±0.3 | 0.07 |
| v advance | NotoNastaliqUrdu-Regular | 36.9 ±0.1 | — | — | 85.8 ±0.3 | 0.43 |
| v origin | NotoNastaliqUrdu-Regular | 148.7 ±0.8 | — | — | 175.5 ±0.8 | 0.85 |
| outline unscaled | NotoNastaliqUrdu-Regular | 958.1 ±5.9 | 923.5 ±4.0 | 1.04 | 1070.5 ±4.1 | 0.90 |
| outline 48px | NotoNastaliqUrdu-Regular | 997.2 ±4.9 | 1097.4 ±10.6 | 0.91 | 1074.8 ±6.1 | 0.93 |
| autohint 16px normal | NotoNastaliqUrdu-Regular | 12007.4 ±53.7 | 5072.9 ±15.1 | 2.37 | — | — |
| autohint 16px light | NotoNastaliqUrdu-Regular | 11576.0 ±44.2 | 4713.7 ±30.8 | 2.46 | — | — |
| raster 12px | NotoNastaliqUrdu-Regular | 3297.2 ±191.8 | 3347.7 ±195.3 | 0.98 | — | — |
| raster 24px | NotoNastaliqUrdu-Regular | 4219.4 ±20.8 | 4373.7 ±84.2 | 0.96 | — | — |
| raster 48px | NotoNastaliqUrdu-Regular | 7570.5 ±731.6 | 6574.4 ±46.8 | 1.15 | — | — |
| raster 96px | NotoNastaliqUrdu-Regular | 13909.0 ±630.9 | 11673.2 ±65.3 | 1.19 | — | — |
| cmap | RobotoFlex-Variable | 5806.9 ±122.5 | 7935.3 ±38.2 | 0.73 | 8428.3 ±70.0 | 0.69 |
| advance | RobotoFlex-Variable | 1.4 ±0.0 | 37.5 ±0.6 | 0.04 | 20.7 ±0.1 | 0.07 |
| v advance | RobotoFlex-Variable | 42.4 ±0.5 | — | — | 58.5 ±0.8 | 0.73 |
| v origin | RobotoFlex-Variable | 139.2 ±1.0 | — | — | 138.7 ±4.9 | 1.00 |
| outline unscaled | RobotoFlex-Variable | 588.2 ±24.9 | 591.3 ±5.7 | 0.99 | 633.6 ±21.7 | 0.93 |
| outline 48px | RobotoFlex-Variable | 677.5 ±67.2 | 724.1 ±16.8 | 0.94 | 663.7 ±37.1 | 1.02 |
| autohint 16px normal | RobotoFlex-Variable | 408128.2 ±7929.3 | 3249.4 ±69.1 | 125.60 | — | — |
| autohint 16px light | RobotoFlex-Variable | 398061.8 ±2191.5 | 2539.6 ±43.8 | 156.74 | — | — |
| raster 12px | RobotoFlex-Variable | 4476.9 ±51.2 | 4479.1 ±45.6 | 1.00 | — | — |
| raster 24px | RobotoFlex-Variable | 8827.8 ±100.1 | 9130.2 ±259.0 | 0.97 | — | — |
| raster 48px | RobotoFlex-Variable | 22619.2 ±1254.0 | 25955.9 ±2182.5 | 0.87 | — | — |
| raster 96px | RobotoFlex-Variable | 64117.4 ±1726.7 | 65948.8 ±807.9 | 0.97 | — | — |
| cmap | SourceSerifVariable-Roman | 6398.3 ±50.8 | 10220.2 ±1271.0 | 0.63 | 12439.1 ±802.9 | 0.51 |
| advance | SourceSerifVariable-Roman | 2.2 ±0.1 | 58.5 ±0.7 | 0.04 | 32.9 ±0.3 | 0.07 |
| v advance | SourceSerifVariable-Roman | 49.4 ±1.3 | — | — | 121.8 ±4.7 | 0.41 |
| v origin | SourceSerifVariable-Roman | 212.3 ±9.3 | — | — | 247.9 ±15.4 | 0.86 |
| outline unscaled | SourceSerifVariable-Roman | 1335.4 ±100.0 | 1331.2 ±86.4 | 1.00 | 1377.2 ±31.9 | 0.97 |
| outline 48px | SourceSerifVariable-Roman | 1387.1 ±58.2 | 1517.6 ±33.9 | 0.91 | 1474.0 ±45.5 | 0.94 |
| autohint 16px normal | SourceSerifVariable-Roman | 54164.7 ±1546.5 | 7347.7 ±172.6 | 7.37 | — | — |
| autohint 16px light | SourceSerifVariable-Roman | 54832.0 ±5355.1 | 6632.4 ±475.9 | 8.27 | — | — |
| raster 12px | SourceSerifVariable-Roman | 3798.7 ±127.9 | 3832.2 ±209.4 | 0.99 | — | — |
| raster 24px | SourceSerifVariable-Roman | 5054.9 ±184.0 | 5533.1 ±335.6 | 0.91 | — | — |
| raster 48px | SourceSerifVariable-Roman | 9689.3 ±1147.0 | 8434.6 ±392.1 | 1.15 | — | — |
| raster 96px | SourceSerifVariable-Roman | 20123.3 ±2973.3 | 16920.4 ±2086.3 | 1.19 | — | — |
| HVAR item delta cached | RobotoFlex-Variable.ttf | 130.7 ±4.5 | — | — | — | — |
| HVAR item delta copied font | RobotoFlex-Variable.ttf | 1005.5 ±87.6 | — | — | — | — |
| HVAR item delta different font | RobotoFlex-Variable.ttf | 958.8 ±78.7 | — | — | — | — |
| HVAR item delta cached | SourceSerifVariable-Roman.ttf | 81.9 ±3.2 | — | — | — | — |
| HVAR item delta copied font | SourceSerifVariable-Roman.ttf | 145.9 ±6.1 | — | — | — | — |
| HVAR item delta different font | SourceSerifVariable-Roman.ttf | 143.5 ±12.7 | — | — | — | — |
| MVAR item delta static default | SourceSerifVariable-Roman.ttf | 0.1 ±0.0 | — | — | — | — |
| HVAR item delta cached | AdobeVFPrototype.otf | 18.7 ±0.6 | — | — | — | — |
| HVAR item delta copied font | AdobeVFPrototype.otf | 35.2 ±1.4 | — | — | — | — |
| HVAR item delta different font | AdobeVFPrototype.otf | 35.7 ±1.1 | — | — | — | — |
| MVAR item delta static default | AdobeVFPrototype.otf | 0.2 ±0.0 | — | — | — | — |
| shaping en-thelittleprince.txt | Roboto-Regular | 46004.7 ±880.1 | — | — | 8539.1 ±156.0 | 5.39 |
| first shaping en-thelittleprince.txt | Roboto-Regular | 78.7 ±1.6 | — | — | 80.0 ±2.8 | 0.98 |
| shaping en-words.txt | Roboto-Regular | 60774.1 ±1913.5 | — | — | 13999.5 ±273.1 | 4.34 |
| first shaping en-words.txt | Roboto-Regular | 45.8 ±1.1 | — | — | 69.7 ±1.7 | 0.66 |
| shaping react-dom.txt | SourceSerifVariable-Roman | 421295.9 ±20808.2 | — | — | 124137.6 ±9667.9 | 3.39 |
| first shaping react-dom.txt | SourceSerifVariable-Roman | 23.1 ±0.8 | — | — | 19.3 ±0.3 | 1.20 |
| shaping hi-words.txt | NotoSansDevanagari-Regular | 70262.8 ±1459.2 | — | — | 32785.8 ±373.9 | 2.14 |
| first shaping hi-words.txt | NotoSansDevanagari-Regular | 66.7 ±1.7 | — | — | 55.0 ±5.0 | 1.21 |
| shaping fa-thelittleprince.txt | Amiri-Regular | 144718.5 ±9965.9 | — | — | 66621.4 ±3280.2 | 2.17 |
| first shaping fa-thelittleprince.txt | Amiri-Regular | 133.1 ±2.1 | — | — | 60.0 ±1.7 | 2.22 |
| shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 351008.7 ±6854.3 | — | — | 100584.2 ±977.6 | 3.49 |
| first shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 255.7 ±3.0 | — | — | 1930.6 ±31.8 | 0.13 |
| shaping fa-words.txt | NotoNastaliqUrdu-Regular | 371613.3 ±7793.4 | — | — | 107070.8 ±1349.3 | 3.47 |
| first shaping fa-words.txt | NotoNastaliqUrdu-Regular | 219.0 ±4.3 | — | — | 1951.3 ±57.5 | 0.11 |
| shaping fa-thelittleprince.txt | Gulzar-Regular | 7660792.4 ±103999.7 | — | — | 1615156.8 ±51529.8 | 4.74 |
| first shaping fa-thelittleprince.txt | Gulzar-Regular | 2471.2 ±32.0 | — | — | 2034.5 ±25.5 | 1.21 |
| shaping fa-words.txt | Gulzar-Regular | 5228734.1 ±126262.5 | — | — | 1116681.1 ±30344.6 | 4.68 |
| first shaping fa-words.txt | Gulzar-Regular | 1642.7 ±162.5 | — | — | 1750.0 ±72.3 | 0.94 |
| shaping duployan.txt | NotoSansDuployan-Regular | 18460236.5 ±384555.7 | — | — | 2875095.7 ±117085.6 | 6.42 |
| first shaping duployan.txt | NotoSansDuployan-Regular | 61583.4 ±1481.0 | — | — | 9806.0 ±102.3 | 6.28 |
| shaping ja-runs.txt | Mplus1p-Regular | 37020.1 ±523.8 | — | — | 24544.0 ±414.8 | 1.51 |
| first shaping ja-runs.txt | Mplus1p-Regular | 18.3 ±0.1 | — | — | 20.6 ±0.2 | 0.89 |
| shaping ja-runs.txt TTB | Mplus1p-Regular | 54115.7 ±1009.1 | — | — | 38468.8 ±2257.4 | 1.41 |
| first shaping ja-runs.txt TTB | Mplus1p-Regular | 18.7 ±0.3 | — | — | 12.4 ±0.2 | 1.51 |
| shaping role-default-und | extra/arabic | 3.4 ±0.3 | — | — | 2.1 ±0.2 | 1.65 |
| first shaping role-default-und | extra/arabic | 38.7 ±0.6 | — | — | 28.8 ±2.8 | 1.34 |
| shaping role-default-und | extra/devanagari | 4.3 ±0.5 | — | — | 2.2 ±0.0 | 1.91 |
| first shaping role-default-und | extra/devanagari | 123.0 ±1.1 | — | — | 1232.6 ±3.8 | 0.10 |
| shaping role-default-und | extra/khmer | 1.8 ±0.0 | — | — | 1.2 ±0.0 | 1.51 |
| first shaping role-default-und | extra/khmer | 47.8 ±0.2 | — | — | 29.7 ±0.2 | 1.61 |
| shaping role-default-und | extra/myanmar | 4.3 ±0.2 | — | — | 1.9 ±0.0 | 2.22 |
| first shaping role-default-und | extra/myanmar | 136.3 ±6.3 | — | — | 68.6 ±1.4 | 1.99 |
| shaping role-default-und | extra/balinese | 19.4 ±0.1 | — | — | 8.6 ±0.1 | 2.26 |
| first shaping role-default-und | extra/balinese | 167.9 ±1.3 | — | — | 66.1 ±1.5 | 2.54 |
| shaping role-default-und | extra/hebrew | 2.7 ±0.0 | — | — | 1.5 ±0.0 | 1.78 |
| first shaping role-default-und | extra/hebrew | 15.2 ±0.1 | — | — | 12.7 ±0.1 | 1.20 |
| shaping role-default-und | extra/source-serif | 2.5 ±0.0 | — | — | 0.8 ±0.0 | 3.01 |
| first shaping role-default-und | extra/source-serif | 42.4 ±0.7 | — | — | 25.9 ±0.1 | 1.64 |
| shaping role-default-und TTB | extra/source-han | 0.6 ±0.0 | — | — | 0.5 ±0.0 | 1.35 |
| first shaping role-default-und TTB | extra/source-han | 94.8 ±2.0 | — | — | 39.1 ±0.8 | 2.42 |
| shaping role-default-und | extra/amstelvar | 0.9 ±0.0 | — | — | 0.6 ±0.0 | 1.58 |
| first shaping role-default-und | extra/amstelvar | 4.6 ±0.1 | — | — | 12.3 ±0.1 | 0.37 |
| shaping react-dom.txt wght=500 | SourceSerifVariable-Roman | 497515.5 ±20046.8 | — | — | 127568.1 ±2769.6 | 3.90 |
| subset (42 glyphs, retain-gids) | Roboto-Regular | 343.8 ±6.3 | — | — | 176.6 ±11.1 | 1.95 |
| subset (2322 characters) | Roboto-Regular | 531.4 ±13.4 | — | — | 179.6 ±2.2 | 2.96 |
| subset prepared (42 glyphs, retain-gids) | Roboto-Regular | 190.4 ±2.0 | — | — | 107.5 ±4.3 | 1.77 |
| subset prepared (2322 characters) | Roboto-Regular | 355.6 ±10.4 | — | — | 128.0 ±5.8 | 2.78 |
| preprocess | Roboto-Regular | 305.8 ±3.0 | — | — | 893.2 ±6.7 | 0.34 |
| subset (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 79828.8 ±1810.0 | — | — | 19766.8 ±392.9 | 4.04 |
| subset (2322 characters) | SourceHanSans-Regular_subset | 52031.1 ±3312.5 | — | — | 20188.8 ±848.7 | 2.58 |
| subset prepared (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 57559.1 ±348.5 | — | — | 7780.6 ±100.0 | 7.40 |
| subset prepared (2322 characters) | SourceHanSans-Regular_subset | 28960.1 ±461.0 | — | — | 7493.9 ±94.6 | 3.86 |
| preprocess | SourceHanSans-Regular_subset | 80074.6 ±2931.0 | — | — | 71497.3 ±1513.3 | 1.12 |
| subset (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 158.8 ±25.1 | — | — | 223.0 ±28.6 | 0.71 |
| subset (2322 characters) | NotoNastaliqUrdu-Bold | 258.6 ±7.6 | — | — | 220.1 ±20.3 | 1.17 |
| subset prepared (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 108.6 ±3.7 | — | — | 75.6 ±3.6 | 1.44 |
| subset prepared (2322 characters) | NotoNastaliqUrdu-Bold | 237.8 ±8.2 | — | — | 102.7 ±10.3 | 2.32 |
| preprocess | NotoNastaliqUrdu-Bold | 83.0 ±1.3 | — | — | 19310.1 ±523.7 | 0.00 |
| subset unicode range 10 | Roboto-Regular.ttf | 75.1 ±1.8 | — | — | 44.2 ±0.4 | 1.70 |
| subset unicode range 10, retain-gids | Roboto-Regular.ttf | 77.1 ±2.6 | — | — | 46.9 ±1.5 | 1.65 |
| subset unicode range 64 | Roboto-Regular.ttf | 234.8 ±21.8 | — | — | 121.4 ±5.2 | 1.93 |
| subset unicode range 64, retain-gids | Roboto-Regular.ttf | 279.6 ±38.8 | — | — | 132.7 ±5.8 | 2.11 |
| subset unicode range 512 | Roboto-Regular.ttf | 1194.2 ±80.2 | — | — | 706.0 ±87.2 | 1.69 |
| subset unicode range 512, retain-gids | Roboto-Regular.ttf | 1237.1 ±57.7 | — | — | 573.5 ±26.6 | 2.16 |
| subset unicode range 1000 | Roboto-Regular.ttf | 2223.3 ±260.7 | — | — | 915.4 ±59.2 | 2.43 |
| subset unicode range 1000, retain-gids | Roboto-Regular.ttf | 1634.8 ±35.5 | — | — | 822.7 ±59.5 | 1.99 |
| subset unicode range 10 | Amiri-Regular.ttf | 168.8 ±5.5 | — | — | 107.0 ±5.2 | 1.58 |
| subset unicode range 10, retain-gids | Amiri-Regular.ttf | 164.3 ±10.4 | — | — | 90.0 ±2.4 | 1.82 |
| subset unicode range 64 | Amiri-Regular.ttf | 349.2 ±18.4 | — | — | 179.4 ±7.7 | 1.95 |
| subset unicode range 64, retain-gids | Amiri-Regular.ttf | 455.2 ±17.3 | — | — | 233.2 ±9.0 | 1.95 |
| subset unicode range 512 | Amiri-Regular.ttf | 5219.9 ±190.3 | — | — | 3583.9 ±283.8 | 1.46 |
| subset unicode range 512, retain-gids | Amiri-Regular.ttf | 5614.6 ±132.8 | — | — | 3287.6 ±73.8 | 1.71 |
| subset unicode range 4096 | Amiri-Regular.ttf | 8999.4 ±308.9 | — | — | 4858.4 ±129.2 | 1.85 |
| subset unicode range 4096, retain-gids | Amiri-Regular.ttf | 9376.7 ±490.5 | — | — | 5027.8 ±196.9 | 1.86 |
| subset unicode range 10 | NotoNastaliqUrdu-Regular.ttf | 95.7 ±6.1 | — | — | 64.4 ±6.0 | 1.49 |
| subset unicode range 10, retain-gids | NotoNastaliqUrdu-Regular.ttf | 120.1 ±4.8 | — | — | 85.6 ±5.5 | 1.40 |
| subset unicode range 64 | NotoNastaliqUrdu-Regular.ttf | 30916.9 ±2115.8 | — | — | 3250.2 ±193.7 | 9.51 |
| subset unicode range 64, retain-gids | NotoNastaliqUrdu-Regular.ttf | 31617.8 ±2583.0 | — | — | 3519.1 ±324.0 | 8.98 |
| subset unicode range 512 | NotoNastaliqUrdu-Regular.ttf | 111643.2 ±6260.8 | — | — | 42407.6 ±3840.4 | 2.63 |
| subset unicode range 512, retain-gids | NotoNastaliqUrdu-Regular.ttf | 98799.8 ±5725.9 | — | — | 40482.2 ±1177.0 | 2.44 |
| subset unicode range 1400 | NotoNastaliqUrdu-Regular.ttf | 107583.7 ±3217.8 | — | — | 43792.9 ±553.1 | 2.46 |
| subset unicode range 1400, retain-gids | NotoNastaliqUrdu-Regular.ttf | 114026.9 ±5713.2 | — | — | 46353.1 ±3575.0 | 2.46 |
| subset unicode range 10 | NotoSansDevanagari-Regular.ttf | 113.2 ±18.2 | — | — | 73.0 ±2.6 | 1.55 |
| subset unicode range 10, retain-gids | NotoSansDevanagari-Regular.ttf | 138.7 ±20.9 | — | — | 81.7 ±2.5 | 1.70 |
| subset unicode range 64 | NotoSansDevanagari-Regular.ttf | 314.3 ±21.3 | — | — | 181.3 ±8.7 | 1.73 |
| subset unicode range 64, retain-gids | NotoSansDevanagari-Regular.ttf | 312.6 ±8.4 | — | — | 187.2 ±11.7 | 1.67 |
| subset unicode range 512 | NotoSansDevanagari-Regular.ttf | 5199.6 ±425.2 | — | — | 2539.0 ±161.5 | 2.05 |
| subset unicode range 512, retain-gids | NotoSansDevanagari-Regular.ttf | 5088.7 ±298.7 | — | — | 2433.0 ±118.1 | 2.09 |
| subset unicode range 1000 | NotoSansDevanagari-Regular.ttf | 6322.6 ±861.7 | — | — | 3655.2 ±681.3 | 1.73 |
| subset unicode range 1000, retain-gids | NotoSansDevanagari-Regular.ttf | 5969.8 ±843.0 | — | — | 3055.2 ±383.9 | 1.95 |
| subset unicode range 10 | Mplus1p-Regular.ttf | 78.4 ±5.7 | — | — | 53.9 ±7.1 | 1.46 |
| subset unicode range 10, retain-gids | Mplus1p-Regular.ttf | 90.0 ±8.0 | — | — | 54.0 ±6.6 | 1.67 |
| subset unicode range 64 | Mplus1p-Regular.ttf | 239.6 ±20.6 | — | — | 149.6 ±12.7 | 1.60 |
| subset unicode range 64, retain-gids | Mplus1p-Regular.ttf | 268.4 ±47.9 | — | — | 137.4 ±14.5 | 1.95 |
| subset unicode range 512 | Mplus1p-Regular.ttf | 834.4 ±55.3 | — | — | 467.1 ±65.0 | 1.79 |
| subset unicode range 512, retain-gids | Mplus1p-Regular.ttf | 1224.7 ±125.0 | — | — | 631.0 ±89.1 | 1.94 |
| subset unicode range 4096 | Mplus1p-Regular.ttf | 7814.3 ±1376.7 | — | — | 3320.0 ±286.6 | 2.35 |
| subset unicode range 4096, retain-gids | Mplus1p-Regular.ttf | 6240.1 ±583.1 | — | — | 2962.7 ±434.2 | 2.11 |
| subset unicode range 10000 | Mplus1p-Regular.ttf | 15516.1 ±2655.8 | — | — | 7287.3 ±1318.3 | 2.13 |
| subset unicode range 10000, retain-gids | Mplus1p-Regular.ttf | 14606.5 ±1861.4 | — | — | 7696.9 ±1483.3 | 1.90 |
| subset unicode range 10 | SourceHanSans-Regular_subset.otf | 249.1 ±38.4 | — | — | 89.0 ±12.1 | 2.80 |
| subset unicode range 10, retain-gids | SourceHanSans-Regular_subset.otf | 53105.7 ±6401.0 | — | — | 374.2 ±21.3 | 141.92 |
| subset unicode range 64 | SourceHanSans-Regular_subset.otf | 507.9 ±54.0 | — | — | 126.6 ±5.8 | 4.01 |
| subset unicode range 64, retain-gids | SourceHanSans-Regular_subset.otf | 49043.9 ±2539.9 | — | — | 408.5 ±22.8 | 120.05 |
| subset unicode range 512 | SourceHanSans-Regular_subset.otf | 2550.5 ±160.0 | — | — | 1002.4 ±128.4 | 2.54 |
| subset unicode range 512, retain-gids | SourceHanSans-Regular_subset.otf | 47265.2 ±2996.5 | — | — | 1236.5 ±98.9 | 38.22 |
| subset unicode range 4096 | SourceHanSans-Regular_subset.otf | 46006.0 ±3448.9 | — | — | 12796.1 ±893.9 | 3.60 |
| subset unicode range 4096, retain-gids | SourceHanSans-Regular_subset.otf | 69160.4 ±2891.1 | — | — | 12041.7 ±885.5 | 5.74 |
| subset unicode range 10000 | SourceHanSans-Regular_subset.otf | 76009.3 ±3295.1 | — | — | 16171.3 ±703.7 | 4.70 |
| subset unicode range 10000, retain-gids | SourceHanSans-Regular_subset.otf | 81051.1 ±3606.0 | — | — | 16221.6 ±2159.6 | 5.00 |
| subset unicode range 10 | SourceSansPro-Regular.otf | 135.9 ±8.3 | — | — | 62.3 ±1.3 | 2.18 |
| subset unicode range 10, retain-gids | SourceSansPro-Regular.otf | 1075.1 ±85.4 | — | — | 171.9 ±20.3 | 6.25 |
| subset unicode range 64 | SourceSansPro-Regular.otf | 414.1 ±35.6 | — | — | 184.1 ±28.5 | 2.25 |
| subset unicode range 64, retain-gids | SourceSansPro-Regular.otf | 1393.0 ±51.2 | — | — | 319.0 ±32.3 | 4.37 |
| subset unicode range 512 | SourceSansPro-Regular.otf | 1903.9 ±91.0 | — | — | 806.8 ±32.3 | 2.36 |
| subset unicode range 512, retain-gids | SourceSansPro-Regular.otf | 2687.5 ±204.8 | — | — | 854.7 ±44.6 | 3.14 |
| subset unicode range 2000 | SourceSansPro-Regular.otf | 5405.3 ±1272.8 | — | — | 1677.5 ±110.4 | 3.22 |
| subset unicode range 2000, retain-gids | SourceSansPro-Regular.otf | 4490.2 ±344.3 | — | — | 1843.3 ±211.8 | 2.44 |
