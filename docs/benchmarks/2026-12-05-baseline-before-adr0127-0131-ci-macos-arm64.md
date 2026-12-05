# baseline-before-adr0127-0131 の計測（CI、macos-arm64、2026-12-05）

[ADR 0080](../adr/0080-ci-benchmark-records.md) のワークフローで取った記録である。
時間は1回あたりの中央値（±中央絶対偏差）、単位はマイクロ秒で、比が1未満なら sofel が速い。

## 環境

| 項目 | 値 |
| --- | --- |
| ランナーのイメージと版 | macos26 20261130.0538.1 |
| OS の名前と版 | macOS 26.7.2 |
| CPU の名前 | Apple M2 Pro (Virtual) |
| 論理 CPU の数 | 5 |
| メモリ | 15032385536 bytes |
| 計測の直前の負荷平均 |  4:53  up 5 mins, 1 user, load averages: 20.22 11.79 6.13 |
| Rust の版 | rustc 1.99.1 (58cf8f9c3 2026-10-13) |
| C と C++ のコンパイラの版 | cc: Apple clang version 21.0.0 (clang-2100.1.1.101); c++: Apple clang version 21.0.0 (clang-2100.1.1.101) |
| wasmtime の版 | wasmtime 51.0.1 (af889753a 2026-12-04) |
| wasi-sdk の版 | wasi-sdk-34 |
| FreeType と HarfBuzz の版 | harfbuzz 3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372, freetype 37515cf56ba3349656049edbed89ffc6f6466f2d |
| sofel のコミット | ecac0559a7eed35d2bb5b247a3ea40c65e3a090e |
| 実行の URL | https://github.com/tett23/sofel/actions/runs/47480778658 |

## ネイティブ

| 項目 | フォント | sofel (µs) | FreeType (µs) | sofel ÷ FreeType | HarfBuzz (µs) | sofel ÷ HarfBuzz |
|---|---|---:|---:|---:|---:|---:|
| location wght=500 | RobotoFlex-Variable | 16.4 ±0.4 | 0.0 ±0.0 | 1289.58 | 0.2 ±0.0 | 92.43 |
| box wght=500 | RobotoFlex-Variable | 3633.6 ±110.5 | — | — | 1421.8 ±43.7 | 2.56 |
| location with reference queries wght=499/500 | RobotoFlex-Variable | 15.1 ±0.6 | 1.2 ±0.0 | 12.25 | 2.0 ±0.0 | 7.39 |
| advance wght=500 | RobotoFlex-Variable | 78.9 ±1.5 | 43.9 ±1.9 | 1.80 | 62.7 ±1.9 | 1.26 |
| outline unscaled wght=500 | RobotoFlex-Variable | 2734.9 ±43.3 | 922.8 ±51.1 | 2.96 | 813.4 ±43.2 | 3.36 |
| outline 48px wght=500 | RobotoFlex-Variable | 3019.7 ±84.8 | 1025.5 ±36.5 | 2.94 | 847.6 ±14.0 | 3.56 |
| raster 24px wght=500 | RobotoFlex-Variable | 9637.8 ±211.9 | 7444.6 ±236.8 | 1.29 | — | — |
| location wght=500 | SourceSerifVariable-Roman | 0.7 ±0.0 | 0.0 ±0.0 | 97.85 | 0.1 ±0.0 | 11.29 |
| box wght=500 | SourceSerifVariable-Roman | 2535.6 ±10.1 | — | — | 945.8 ±44.7 | 2.68 |
| location with reference queries wght=499/500 | SourceSerifVariable-Roman | 0.7 ±0.0 | 0.5 ±0.0 | 1.60 | 0.9 ±0.0 | 0.82 |
| advance wght=500 | SourceSerifVariable-Roman | 48.2 ±0.3 | 24.8 ±0.2 | 1.94 | 46.8 ±1.0 | 1.03 |
| outline unscaled wght=500 | SourceSerifVariable-Roman | 2259.1 ±35.9 | 1359.9 ±69.4 | 1.66 | 909.8 ±7.9 | 2.48 |
| outline 48px wght=500 | SourceSerifVariable-Roman | 2398.9 ±32.6 | 1409.7 ±5.6 | 1.70 | 903.1 ±5.2 | 2.66 |
| raster 24px wght=500 | SourceSerifVariable-Roman | 4999.7 ±81.4 | 4077.4 ±27.9 | 1.23 | — | — |
| location wght=500 | AdobeVFPrototype | 14.2 ±0.3 | 0.0 ±0.0 | 1787.23 | 0.1 ±0.0 | 219.71 |
| box wght=500 | AdobeVFPrototype | 1206.0 ±35.2 | — | — | 1413.3 ±78.0 | 0.85 |
| location with reference queries wght=499/500 | AdobeVFPrototype | 13.9 ±0.3 | 5.0 ±0.2 | 2.80 | 4.3 ±0.2 | 3.27 |
| advance wght=500 | AdobeVFPrototype | 12.5 ±0.3 | 6.4 ±0.3 | 1.94 | 7.7 ±0.3 | 1.62 |
| outline unscaled wght=500 | AdobeVFPrototype | 2901.2 ±22.7 | 1187.0 ±9.5 | 2.44 | 1222.7 ±17.7 | 2.37 |
| outline 48px wght=500 | AdobeVFPrototype | 3065.5 ±85.1 | 1175.9 ±32.2 | 2.61 | 1306.5 ±14.7 | 2.35 |
| raster 24px wght=500 | AdobeVFPrototype | 3874.3 ±149.7 | 1772.4 ±48.2 | 2.19 | — | — |
| Unicode properties (1682970 characters) | perf/texts | 10101.5 ±255.2 | — | — | 9971.1 ±372.8 | 1.01 |
| cmap | extra/arabic | 0.1 ±0.0 | 0.1 ±0.0 | 1.18 | 0.1 ±0.0 | 0.92 |
| advance | extra/arabic | 0.1 ±0.0 | 1.4 ±0.1 | 0.07 | 0.7 ±0.0 | 0.12 |
| outline unscaled sampled | extra/arabic | 51.2 ±0.7 | 40.5 ±1.2 | 1.26 | — | — |
| cmap | extra/devanagari | 0.1 ±0.0 | 0.1 ±0.0 | 1.09 | 0.1 ±0.0 | 1.06 |
| advance | extra/devanagari | 0.1 ±0.0 | 1.3 ±0.0 | 0.07 | 0.7 ±0.0 | 0.13 |
| outline unscaled sampled | extra/devanagari | 57.5 ±0.8 | 43.7 ±0.7 | 1.32 | — | — |
| cmap | extra/khmer | 0.1 ±0.0 | 0.1 ±0.0 | 1.17 | 0.1 ±0.0 | 1.09 |
| advance | extra/khmer | 0.1 ±0.0 | 1.4 ±0.1 | 0.07 | 0.7 ±0.0 | 0.13 |
| outline unscaled sampled | extra/khmer | 52.8 ±0.8 | 40.6 ±0.8 | 1.30 | — | — |
| cmap | extra/myanmar | 0.1 ±0.0 | 0.1 ±0.0 | 1.26 | 0.1 ±0.0 | 1.28 |
| advance | extra/myanmar | 0.1 ±0.0 | 1.6 ±0.0 | 0.07 | 0.8 ±0.0 | 0.13 |
| outline unscaled sampled | extra/myanmar | 69.9 ±1.9 | 51.0 ±1.5 | 1.37 | — | — |
| cmap | extra/balinese | 0.1 ±0.0 | 0.1 ±0.0 | 1.11 | 0.1 ±0.0 | 1.04 |
| advance | extra/balinese | 0.1 ±0.0 | 1.4 ±0.0 | 0.07 | 0.8 ±0.0 | 0.13 |
| outline unscaled sampled | extra/balinese | 89.0 ±2.8 | 66.1 ±2.6 | 1.35 | — | — |
| cmap | extra/hebrew | 0.1 ±0.0 | 0.1 ±0.0 | 1.13 | 0.1 ±0.0 | 1.05 |
| advance | extra/hebrew | 0.1 ±0.0 | 1.5 ±0.0 | 0.06 | 0.8 ±0.0 | 0.12 |
| outline unscaled sampled | extra/hebrew | 33.6 ±1.0 | 31.2 ±1.4 | 1.08 | — | — |
| cmap | extra/source-serif | 0.1 ±0.0 | 0.1 ±0.0 | 1.05 | 0.1 ±0.0 | 0.91 |
| advance | extra/source-serif | 0.1 ±0.0 | 1.4 ±0.0 | 0.07 | 0.7 ±0.0 | 0.13 |
| outline unscaled sampled | extra/source-serif | 1784.7 ±41.6 | 848.8 ±89.6 | 2.10 | — | — |
| cmap | extra/stix-math | 0.1 ±0.0 | 0.1 ±0.0 | 1.19 | 0.1 ±0.0 | 1.07 |
| advance | extra/stix-math | 0.1 ±0.0 | 1.4 ±0.1 | 0.07 | 0.7 ±0.0 | 0.14 |
| outline unscaled sampled | extra/stix-math | 277.2 ±6.8 | 322.8 ±9.2 | 0.86 | — | — |
| MATH constants | extra/stix-math | 0.1 ±0.0 | — | — | 0.4 ±0.0 | 0.21 |
| cmap | extra/source-han | 0.2 ±0.0 | 0.2 ±0.0 | 0.99 | 0.1 ±0.0 | 1.03 |
| advance | extra/source-han | 0.1 ±0.0 | 1.5 ±0.1 | 0.06 | 0.7 ±0.0 | 0.13 |
| outline unscaled sampled | extra/source-han | 323.6 ±10.0 | 209.0 ±7.5 | 1.55 | — | — |
| vertical advance | extra/source-han | 0.5 ±0.0 | — | — | 0.7 ±0.0 | 0.63 |
| cmap | extra/amstelvar | 0.1 ±0.0 | 0.1 ±0.0 | 1.10 | 0.1 ±0.0 | 0.84 |
| advance | extra/amstelvar | 0.1 ±0.0 | 1.3 ±0.0 | 0.07 | 0.7 ±0.0 | 0.13 |
| outline unscaled sampled | extra/amstelvar | 59.7 ±0.5 | 59.3 ±1.8 | 1.01 | — | — |
| cmap | extra/color-cff | 0.1 ±0.0 | 0.1 ±0.0 | 1.35 | 0.1 ±0.0 | 1.07 |
| advance | extra/color-cff | 0.0 ±0.0 | 0.3 ±0.0 | 0.06 | 0.2 ±0.0 | 0.12 |
| outline unscaled sampled | extra/color-cff | 17.5 ±0.7 | 15.1 ±0.5 | 1.16 | — | — |
| cmap | extra/color-sbix | 0.1 ±0.0 | 0.1 ±0.0 | 1.29 | 0.1 ±0.0 | 1.07 |
| advance | extra/color-sbix | 0.0 ±0.0 | 0.3 ±0.0 | 0.06 | 0.2 ±0.0 | 0.12 |
| outline unscaled sampled | extra/color-sbix | 1.0 ±0.0 | 1.1 ±0.0 | 0.94 | — | — |
| cmap | extra/color-svg | 0.1 ±0.0 | 0.1 ±0.0 | 1.41 | 0.1 ±0.0 | 1.12 |
| advance | extra/color-svg | 0.0 ±0.0 | 0.3 ±0.0 | 0.06 | 0.1 ±0.0 | 0.12 |
| outline unscaled sampled | extra/color-svg | 1.1 ±0.0 | 1.2 ±0.0 | 0.93 | — | — |
| outline unscaled | SourceSansPro-Regular | 3765.5 ±34.1 | 3594.9 ±38.3 | 1.05 | 1431.5 ±2.4 | 2.63 |
| outline 48px | SourceSansPro-Regular | 3797.6 ±18.8 | 3654.9 ±57.3 | 1.04 | 1440.0 ±3.6 | 2.64 |
| autohint 16px normal | SourceSansPro-Regular | 8739.6 ±19.2 | 7035.8 ±13.2 | 1.24 | — | — |
| autohint 16px light | SourceSansPro-Regular | 7890.8 ±10.3 | 6285.2 ±9.4 | 1.26 | — | — |
| raster 12px | SourceSansPro-Regular | 5353.4 ±11.2 | 5095.4 ±33.4 | 1.05 | — | — |
| raster 24px | SourceSansPro-Regular | 6295.5 ±26.4 | 6223.3 ±219.5 | 1.01 | — | — |
| raster 48px | SourceSansPro-Regular | 8653.1 ±351.8 | 8302.4 ±271.1 | 1.04 | — | — |
| raster 96px | SourceSansPro-Regular | 12734.4 ±22.9 | 11595.6 ±25.2 | 1.10 | — | — |
| open (FreeType) | SourceSansPro-Regular | 6.8 ±0.0 | 19.4 ±0.0 | 0.35 | — | — |
| glyph extents | SourceSansPro-Regular | 1547.7 ±12.1 | — | — | 1488.4 ±21.8 | 1.04 |
| open (HarfBuzz) | SourceSansPro-Regular | 1.0 ±0.0 | — | — | 2.1 ±0.1 | 0.50 |
| glyph names | SourceSansPro-Regular | 21.9 ±0.1 | — | — | 182.0 ±0.5 | 0.12 |
| glyph from name | SourceSansPro-Regular | 863.3 ±1.2 | — | — | 339.6 ±0.4 | 2.54 |
| outline unscaled | NotoSerifMyanmar-Regular | 1812.4 ±7.4 | 1466.3 ±19.2 | 1.24 | 790.1 ±2.2 | 2.29 |
| outline 48px | NotoSerifMyanmar-Regular | 1841.0 ±7.0 | 1527.3 ±18.9 | 1.21 | 791.1 ±1.7 | 2.33 |
| autohint 16px normal | NotoSerifMyanmar-Regular | 5906.3 ±451.9 | 3901.4 ±50.6 | 1.51 | — | — |
| autohint 16px light | NotoSerifMyanmar-Regular | 4582.4 ±7.8 | 3636.2 ±92.9 | 1.26 | — | — |
| raster 12px | NotoSerifMyanmar-Regular | 2938.8 ±8.5 | 2563.8 ±7.3 | 1.15 | — | — |
| raster 24px | NotoSerifMyanmar-Regular | 4762.2 ±56.8 | 3305.2 ±13.2 | 1.44 | — | — |
| raster 48px | NotoSerifMyanmar-Regular | 6313.2 ±348.7 | 6021.3 ±563.1 | 1.05 | — | — |
| raster 96px | NotoSerifMyanmar-Regular | 10631.5 ±565.8 | 10179.4 ±263.5 | 1.04 | — | — |
| open (FreeType) | NotoSerifMyanmar-Regular | 4.7 ±0.2 | 10.1 ±0.5 | 0.46 | — | — |
| glyph extents | NotoSerifMyanmar-Regular | 890.1 ±39.6 | — | — | 1027.4 ±51.3 | 0.87 |
| open (HarfBuzz) | NotoSerifMyanmar-Regular | 0.8 ±0.0 | — | — | 2.0 ±0.0 | 0.40 |
| glyph names | NotoSerifMyanmar-Regular | 12.5 ±0.2 | — | — | 20.6 ±0.2 | 0.61 |
| glyph from name | NotoSerifMyanmar-Regular | 199.5 ±5.0 | — | — | 56.3 ±2.6 | 3.54 |
| outline unscaled | AdobeVFPrototype | 3678.1 ±61.6 | 1346.2 ±38.8 | 2.73 | 1399.6 ±31.3 | 2.63 |
| outline 48px | AdobeVFPrototype | 3546.1 ±124.3 | 1241.4 ±21.0 | 2.86 | 1327.4 ±29.0 | 2.67 |
| autohint 16px normal | AdobeVFPrototype | 4826.9 ±48.4 | 2216.1 ±41.6 | 2.18 | — | — |
| autohint 16px light | AdobeVFPrototype | 4137.6 ±67.1 | 1827.1 ±39.4 | 2.26 | — | — |
| raster 12px | AdobeVFPrototype | 4058.3 ±114.9 | 1685.4 ±45.2 | 2.41 | — | — |
| raster 24px | AdobeVFPrototype | 4091.3 ±154.6 | 1772.3 ±118.2 | 2.31 | — | — |
| raster 48px | AdobeVFPrototype | 4775.4 ±74.8 | 2373.2 ±240.0 | 2.01 | — | — |
| raster 96px | AdobeVFPrototype | 5544.7 ±174.6 | 3019.5 ±17.0 | 1.84 | — | — |
| open (FreeType) | AdobeVFPrototype | 6.7 ±0.1 | 10.7 ±0.2 | 0.63 | — | — |
| glyph extents | AdobeVFPrototype | 1155.2 ±28.2 | — | — | 1464.2 ±46.5 | 0.79 |
| open (HarfBuzz) | AdobeVFPrototype | 1.5 ±0.0 | — | — | 2.8 ±0.1 | 0.56 |
| outline unscaled | SourceHanSans-Regular_subset | 57817.7 ±545.8 | 51709.1 ±3178.0 | 1.12 | 19489.9 ±1484.7 | 2.97 |
| outline 48px | SourceHanSans-Regular_subset | 50120.5 ±1035.3 | 50036.5 ±1271.8 | 1.00 | 22324.4 ±658.0 | 2.25 |
| autohint 16px normal | SourceHanSans-Regular_subset | 161663.9 ±2964.4 | 140809.9 ±723.1 | 1.15 | — | — |
| autohint 16px light | SourceHanSans-Regular_subset | 149103.0 ±233.7 | 142067.8 ±3021.2 | 1.05 | — | — |
| raster 12px | SourceHanSans-Regular_subset | 66665.1 ±166.4 | 68048.9 ±453.5 | 0.98 | — | — |
| raster 24px | SourceHanSans-Regular_subset | 82705.4 ±930.4 | 84804.4 ±185.1 | 0.98 | — | — |
| raster 48px | SourceHanSans-Regular_subset | 121200.6 ±4872.6 | 119135.1 ±184.0 | 1.02 | — | — |
| raster 96px | SourceHanSans-Regular_subset | 181555.4 ±997.3 | 194622.0 ±7947.5 | 0.93 | — | — |
| cid | SourceHanSans-Regular_subset | 120.9 ±0.1 | 202.1 ±1.6 | 0.60 | — | — |
| cid (no index) | SourceHanSans-Regular_subset | 166315.9 ±1590.1 | 201.0 ±0.2 | 827.56 | — | — |
| open (FreeType) | SourceHanSans-Regular_subset | 49.9 ±0.2 | 67.8 ±0.3 | 0.74 | — | — |
| glyph extents | SourceHanSans-Regular_subset | 18659.1 ±20.9 | — | — | 18844.5 ±86.7 | 0.99 |
| open (HarfBuzz) | SourceHanSans-Regular_subset | 6.8 ±0.3 | — | — | 5.9 ±0.0 | 1.14 |
| glyph color format | extra/color-cff | 1.2 ±0.0 | — | — | 0.3 ±0.0 | 4.65 |
| COLRv1 paint | extra/color-cff | 3.3 ±0.2 | 0.7 ±0.0 | 4.37 | 1.6 ±0.0 | 2.06 |
| COLRv1 recording | extra/color-cff | 3.6 ±0.0 | — | — | — | — |
| color glyph extents | extra/color-cff | 11.1 ±0.2 | — | — | 3.2 ±0.1 | 3.46 |
| glyph color format | extra/color-sbix | 1.1 ±0.0 | — | — | 0.1 ±0.0 | 7.11 |
| bitmap data 16 ppem | extra/color-sbix | 2.4 ±0.0 | — | — | 2.8 ±0.1 | 0.84 |
| bitmap data 109 ppem | extra/color-sbix | 2.8 ±0.2 | — | — | 2.7 ±0.1 | 1.04 |
| bitmap data 136 ppem | extra/color-sbix | 3.1 ±0.1 | — | — | 3.6 ±0.1 | 0.86 |
| bitmap data 0 ppem | extra/color-sbix | 3.3 ±0.1 | — | — | 3.4 ±0.0 | 0.95 |
| color glyph extents | extra/color-sbix | 2.0 ±0.1 | — | — | 1.7 ±0.1 | 1.14 |
| glyph color format | extra/color-svg | 0.9 ±0.0 | — | — | 0.2 ±0.0 | 5.70 |
| SVG documents | extra/color-svg | 0.4 ±0.0 | — | — | 0.5 ±0.0 | 0.80 |
| color glyph extents | extra/color-svg | 1.2 ±0.0 | — | — | 0.6 ±0.0 | 2.14 |
| glyph color format | TwemojiMozilla.subset | 0.3 ±0.0 | — | — | 0.0 ±0.0 | 5.95 |
| COLRv0 layers | TwemojiMozilla.subset | 0.1 ±0.0 | 0.0 ±0.0 | 2.65 | 0.1 ±0.0 | 1.51 |
| COLRv0 raster 12px | TwemojiMozilla.subset | 18.9 ±0.4 | 12.5 ±0.1 | 1.51 | — | — |
| COLRv0 raster 24px | TwemojiMozilla.subset | 24.3 ±0.5 | 18.2 ±0.1 | 1.33 | — | — |
| COLRv0 raster 48px | TwemojiMozilla.subset | 46.3 ±0.9 | 39.5 ±1.3 | 1.17 | — | — |
| COLRv0 paint | TwemojiMozilla.subset | 0.4 ±0.0 | — | — | 0.2 ±0.0 | 2.12 |
| color glyph extents | TwemojiMozilla.subset | 5.4 ±0.2 | — | — | 3.0 ±0.1 | 1.79 |
| glyph color format | test_glyphs-glyf_colr_1 | 10.3 ±0.4 | — | — | 2.8 ±0.1 | 3.72 |
| COLRv0 layers | test_glyphs-glyf_colr_1 | 4.0 ±0.1 | 0.8 ±0.1 | 4.69 | 1.8 ±0.1 | 2.21 |
| COLRv0 raster 12px | test_glyphs-glyf_colr_1 | 86.6 ±1.5 | 88.5 ±0.2 | 0.98 | — | — |
| COLRv0 raster 24px | test_glyphs-glyf_colr_1 | 139.8 ±0.6 | 149.2 ±3.2 | 0.94 | — | — |
| COLRv0 raster 48px | test_glyphs-glyf_colr_1 | 248.5 ±3.9 | 352.7 ±0.5 | 0.70 | — | — |
| COLRv1 paint | test_glyphs-glyf_colr_1 | 50.8 ±1.0 | 13.6 ±0.4 | 3.75 | 28.1 ±0.6 | 1.80 |
| COLRv1 recording | test_glyphs-glyf_colr_1 | 54.3 ±1.4 | — | — | — | — |
| color glyph extents | test_glyphs-glyf_colr_1 | 58.0 ±2.6 | — | — | 29.1 ±0.9 | 1.99 |
| glyph color format | noto_handwriting-glyf_colr_1 | 1.0 ±0.0 | — | — | 0.2 ±0.0 | 4.76 |
| COLRv1 paint | noto_handwriting-glyf_colr_1 | 5.4 ±0.1 | 2.0 ±0.0 | 2.69 | 2.8 ±0.1 | 1.92 |
| COLRv1 recording | noto_handwriting-glyf_colr_1 | 5.6 ±0.2 | — | — | — | — |
| color glyph extents | noto_handwriting-glyf_colr_1 | 8.7 ±0.1 | — | — | 1.1 ±0.0 | 7.69 |
| glyph color format | NotoColorEmoji.subset | 1.0 ±0.0 | — | — | 0.0 ±0.0 | 29.49 |
| bitmap data 16 ppem | NotoColorEmoji.subset | 1.0 ±0.0 | — | — | 0.6 ±0.0 | 1.55 |
| bitmap data 109 ppem | NotoColorEmoji.subset | 1.0 ±0.0 | — | — | 0.7 ±0.0 | 1.52 |
| bitmap data 136 ppem | NotoColorEmoji.subset | 1.0 ±0.0 | — | — | 0.7 ±0.0 | 1.41 |
| bitmap data 0 ppem | NotoColorEmoji.subset | 1.0 ±0.0 | — | — | 0.7 ±0.0 | 1.44 |
| color glyph extents | NotoColorEmoji.subset | 0.6 ±0.0 | — | — | 0.4 ±0.0 | 1.40 |
| glyph color format | noto_handwriting-sbix | 0.5 ±0.0 | — | — | 0.1 ±0.0 | 6.54 |
| bitmap data 16 ppem | noto_handwriting-sbix | 1.5 ±0.0 | — | — | 1.4 ±0.0 | 1.04 |
| bitmap data 109 ppem | noto_handwriting-sbix | 1.4 ±0.0 | — | — | 1.4 ±0.0 | 1.03 |
| bitmap data 136 ppem | noto_handwriting-sbix | 1.5 ±0.0 | — | — | 1.6 ±0.0 | 0.92 |
| bitmap data 0 ppem | noto_handwriting-sbix | 1.5 ±0.0 | — | — | 1.6 ±0.1 | 0.92 |
| color glyph extents | noto_handwriting-sbix | 0.8 ±0.0 | — | — | 0.8 ±0.0 | 1.10 |
| glyph color format | chromacheck-svg | 0.1 ±0.0 | — | — | 0.0 ±0.0 | 5.72 |
| SVG documents | chromacheck-svg | 0.0 ±0.0 | — | — | 0.1 ±0.0 | 0.82 |
| color glyph extents | chromacheck-svg | 0.2 ±0.0 | — | — | 0.1 ±0.0 | 2.54 |
| bitmap pixels 16 ppem | EBDT (built, 200 glyphs) | 65.8 ±1.6 | 54.1 ±1.5 | 1.21 | — | — |
| cmap | Roboto-Regular | 2970.3 ±29.3 | 2811.7 ±22.3 | 1.06 | 3743.4 ±87.1 | 0.79 |
| advance | Roboto-Regular | 2.2 ±0.1 | 35.5 ±0.4 | 0.06 | 19.5 ±0.5 | 0.11 |
| v advance | Roboto-Regular | 61.9 ±0.7 | — | — | 107.3 ±1.3 | 0.58 |
| v origin | Roboto-Regular | 376.7 ±8.7 | — | — | 252.1 ±8.4 | 1.49 |
| outline unscaled | Roboto-Regular | 1319.5 ±32.5 | 1270.0 ±22.3 | 1.04 | 1262.6 ±35.7 | 1.05 |
| outline 48px | Roboto-Regular | 1329.0 ±20.1 | 1417.6 ±18.5 | 0.94 | 1211.8 ±30.8 | 1.10 |
| autohint 16px normal | Roboto-Regular | 17665.1 ±258.2 | 8239.4 ±136.9 | 2.14 | — | — |
| autohint 16px light | Roboto-Regular | 15080.2 ±192.0 | 6314.4 ±91.4 | 2.39 | — | — |
| raster 12px | Roboto-Regular | 4002.9 ±172.8 | 4288.4 ±59.3 | 0.93 | — | — |
| raster 24px | Roboto-Regular | 6442.9 ±166.8 | 6447.2 ±78.0 | 1.00 | — | — |
| raster 48px | Roboto-Regular | 9843.9 ±122.7 | 10318.0 ±204.9 | 0.95 | — | — |
| raster 96px | Roboto-Regular | 17882.6 ±503.6 | 17906.0 ±311.4 | 1.00 | — | — |
| cmap | Comfortaa-Regular-new | 2966.5 ±88.9 | 2556.6 ±80.7 | 1.16 | 3248.7 ±162.9 | 0.91 |
| advance | Comfortaa-Regular-new | 0.5 ±0.0 | 8.7 ±0.0 | 0.06 | 4.7 ±0.0 | 0.12 |
| v advance | Comfortaa-Regular-new | 18.3 ±0.1 | — | — | 16.3 ±0.0 | 1.12 |
| v origin | Comfortaa-Regular-new | 93.5 ±1.1 | — | — | 53.7 ±0.3 | 1.74 |
| outline unscaled | Comfortaa-Regular-new | 449.5 ±1.3 | 380.7 ±0.9 | 1.18 | 391.1 ±2.3 | 1.15 |
| outline 48px | Comfortaa-Regular-new | 465.3 ±1.0 | 455.0 ±1.6 | 1.02 | 390.4 ±0.9 | 1.19 |
| autohint 16px normal | Comfortaa-Regular-new | 7197.2 ±317.4 | 2662.1 ±104.7 | 2.70 | — | — |
| autohint 16px light | Comfortaa-Regular-new | 6438.4 ±134.2 | 2098.0 ±22.4 | 3.07 | — | — |
| raster 12px | Comfortaa-Regular-new | 1464.0 ±48.0 | 1442.6 ±34.0 | 1.01 | — | — |
| raster 24px | Comfortaa-Regular-new | 2145.1 ±105.6 | 2312.2 ±135.6 | 0.93 | — | — |
| raster 48px | Comfortaa-Regular-new | 3415.4 ±180.6 | 3558.0 ±237.6 | 0.96 | — | — |
| raster 96px | Comfortaa-Regular-new | 6695.5 ±351.8 | 6114.6 ±427.2 | 1.10 | — | — |
| cmap | NotoNastaliqUrdu-Regular | 2698.3 ±50.0 | 2705.6 ±82.0 | 1.00 | 2888.5 ±168.1 | 0.93 |
| advance | NotoNastaliqUrdu-Regular | 0.7 ±0.0 | 11.9 ±0.4 | 0.06 | 6.3 ±0.1 | 0.11 |
| v advance | NotoNastaliqUrdu-Regular | 19.1 ±0.2 | — | — | 33.6 ±0.5 | 0.57 |
| v origin | NotoNastaliqUrdu-Regular | 124.4 ±3.4 | — | — | 76.6 ±1.7 | 1.62 |
| outline unscaled | NotoNastaliqUrdu-Regular | 644.4 ±15.7 | 548.1 ±31.3 | 1.18 | 536.5 ±12.3 | 1.20 |
| outline 48px | NotoNastaliqUrdu-Regular | 663.6 ±3.1 | 649.4 ±21.1 | 1.02 | 559.6 ±10.6 | 1.19 |
| autohint 16px normal | NotoNastaliqUrdu-Regular | 7170.5 ±208.3 | 3456.4 ±85.4 | 2.07 | — | — |
| autohint 16px light | NotoNastaliqUrdu-Regular | 7111.9 ±174.7 | 3173.3 ±56.8 | 2.24 | — | — |
| raster 12px | NotoNastaliqUrdu-Regular | 2016.4 ±83.3 | 2022.2 ±61.4 | 1.00 | — | — |
| raster 24px | NotoNastaliqUrdu-Regular | 2974.7 ±167.4 | 3093.7 ±143.3 | 0.96 | — | — |
| raster 48px | NotoNastaliqUrdu-Regular | 4240.7 ±42.9 | 4784.7 ±181.2 | 0.89 | — | — |
| raster 96px | NotoNastaliqUrdu-Regular | 7683.2 ±41.3 | 8169.0 ±99.1 | 0.94 | — | — |
| cmap | RobotoFlex-Variable | 3081.2 ±163.9 | 2630.9 ±22.2 | 1.17 | 3161.9 ±22.3 | 0.97 |
| advance | RobotoFlex-Variable | 0.7 ±0.0 | 10.2 ±0.2 | 0.07 | 5.7 ±0.3 | 0.12 |
| v advance | RobotoFlex-Variable | 21.0 ±0.6 | — | — | 20.2 ±1.9 | 1.04 |
| v origin | RobotoFlex-Variable | 112.9 ±6.2 | — | — | 65.9 ±4.6 | 1.71 |
| outline unscaled | RobotoFlex-Variable | 369.0 ±24.1 | 348.6 ±29.3 | 1.06 | 350.2 ±17.6 | 1.05 |
| outline 48px | RobotoFlex-Variable | 362.6 ±12.1 | 411.3 ±29.0 | 0.88 | 349.3 ±21.5 | 1.04 |
| autohint 16px normal | RobotoFlex-Variable | 182629.9 ±3373.6 | 2467.6 ±138.8 | 74.01 | — | — |
| autohint 16px light | RobotoFlex-Variable | 168088.4 ±3953.9 | 1983.8 ±51.4 | 84.73 | — | — |
| raster 12px | RobotoFlex-Variable | 3070.8 ±86.8 | 2959.8 ±52.3 | 1.04 | — | — |
| raster 24px | RobotoFlex-Variable | 6281.2 ±177.4 | 5709.2 ±107.0 | 1.10 | — | — |
| raster 48px | RobotoFlex-Variable | 15759.0 ±402.8 | 14440.2 ±629.4 | 1.09 | — | — |
| raster 96px | RobotoFlex-Variable | 48148.2 ±1614.8 | 43954.4 ±1498.2 | 1.10 | — | — |
| cmap | SourceSerifVariable-Roman | 3382.5 ±199.6 | 3275.8 ±140.5 | 1.03 | 3999.4 ±197.8 | 0.85 |
| advance | SourceSerifVariable-Roman | 1.0 ±0.0 | 16.3 ±0.7 | 0.06 | 8.6 ±0.5 | 0.12 |
| v advance | SourceSerifVariable-Roman | 26.4 ±0.6 | — | — | 45.1 ±1.3 | 0.59 |
| v origin | SourceSerifVariable-Roman | 161.8 ±6.5 | — | — | 103.9 ±3.9 | 1.56 |
| outline unscaled | SourceSerifVariable-Roman | 831.0 ±15.0 | 679.3 ±41.7 | 1.22 | 771.5 ±47.1 | 1.08 |
| outline 48px | SourceSerifVariable-Roman | 801.0 ±6.9 | 871.9 ±18.4 | 0.92 | 721.0 ±21.0 | 1.11 |
| autohint 16px normal | SourceSerifVariable-Roman | 26113.0 ±181.5 | 5187.3 ±35.1 | 5.03 | — | — |
| autohint 16px light | SourceSerifVariable-Roman | 26038.9 ±1730.5 | 4287.2 ±29.9 | 6.07 | — | — |
| raster 12px | SourceSerifVariable-Roman | 2179.1 ±13.8 | 2329.3 ±18.6 | 0.94 | — | — |
| raster 24px | SourceSerifVariable-Roman | 3010.0 ±19.0 | 3350.0 ±25.5 | 0.90 | — | — |
| raster 48px | SourceSerifVariable-Roman | 5300.0 ±121.3 | 5390.3 ±56.0 | 0.98 | — | — |
| raster 96px | SourceSerifVariable-Roman | 8293.7 ±11.5 | 9064.1 ±15.7 | 0.92 | — | — |
| HVAR item delta cached | RobotoFlex-Variable.ttf | 62.6 ±0.1 | — | — | — | — |
| HVAR item delta copied font | RobotoFlex-Variable.ttf | 443.6 ±0.6 | — | — | — | — |
| HVAR item delta different font | RobotoFlex-Variable.ttf | 446.5 ±0.4 | — | — | — | — |
| HVAR item delta cached | SourceSerifVariable-Roman.ttf | 30.7 ±1.0 | — | — | — | — |
| HVAR item delta copied font | SourceSerifVariable-Roman.ttf | 59.5 ±0.1 | — | — | — | — |
| HVAR item delta different font | SourceSerifVariable-Roman.ttf | 59.7 ±0.1 | — | — | — | — |
| MVAR item delta static default | SourceSerifVariable-Roman.ttf | 0.0 ±0.0 | — | — | — | — |
| HVAR item delta cached | AdobeVFPrototype.otf | 7.4 ±0.0 | — | — | — | — |
| HVAR item delta copied font | AdobeVFPrototype.otf | 15.9 ±0.0 | — | — | — | — |
| HVAR item delta different font | AdobeVFPrototype.otf | 15.9 ±0.0 | — | — | — | — |
| MVAR item delta static default | AdobeVFPrototype.otf | 0.1 ±0.0 | — | — | — | — |
| shaping en-thelittleprince.txt | Roboto-Regular | 20635.4 ±14.2 | — | — | 4859.1 ±7.0 | 4.25 |
| first shaping en-thelittleprince.txt | Roboto-Regular | 40.1 ±0.2 | — | — | 44.2 ±0.1 | 0.91 |
| shaping en-words.txt | Roboto-Regular | 26646.9 ±121.2 | — | — | 6546.7 ±33.7 | 4.07 |
| first shaping en-words.txt | Roboto-Regular | 25.9 ±0.1 | — | — | 40.0 ±0.1 | 0.65 |
| shaping react-dom.txt | SourceSerifVariable-Roman | 187112.9 ±915.9 | — | — | 62089.0 ±24.8 | 3.01 |
| first shaping react-dom.txt | SourceSerifVariable-Roman | 12.3 ±0.1 | — | — | 13.8 ±1.2 | 0.90 |
| shaping hi-words.txt | NotoSansDevanagari-Regular | 36177.4 ±54.4 | — | — | 17189.6 ±24.3 | 2.10 |
| first shaping hi-words.txt | NotoSansDevanagari-Regular | 35.8 ±0.0 | — | — | 42.9 ±0.2 | 0.83 |
| shaping fa-thelittleprince.txt | Amiri-Regular | 60915.2 ±554.3 | — | — | 37098.3 ±44.8 | 1.64 |
| first shaping fa-thelittleprince.txt | Amiri-Regular | 87.2 ±0.4 | — | — | 33.4 ±0.1 | 2.61 |
| shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 227057.6 ±8439.4 | — | — | 66648.6 ±3760.7 | 3.41 |
| first shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 179.4 ±2.9 | — | — | 1913.5 ±20.2 | 0.09 |
| shaping fa-words.txt | NotoNastaliqUrdu-Regular | 257601.4 ±3616.0 | — | — | 72994.9 ±1326.2 | 3.53 |
| first shaping fa-words.txt | NotoNastaliqUrdu-Regular | 145.2 ±5.8 | — | — | 1768.9 ±58.5 | 0.08 |
| shaping fa-thelittleprince.txt | Gulzar-Regular | 2983695.9 ±127218.8 | — | — | 716665.5 ±2704.1 | 4.16 |
| first shaping fa-thelittleprince.txt | Gulzar-Regular | 1380.0 ±73.6 | — | — | 1604.7 ±51.0 | 0.86 |
| shaping fa-words.txt | Gulzar-Regular | 2303925.4 ±49773.6 | — | — | 581686.6 ±7227.8 | 3.96 |
| first shaping fa-words.txt | Gulzar-Regular | 980.8 ±17.4 | — | — | 1459.3 ±35.7 | 0.67 |
| shaping duployan.txt | NotoSansDuployan-Regular | 4259201.5 ±101520.6 | — | — | 1804433.4 ±38413.3 | 2.36 |
| first shaping duployan.txt | NotoSansDuployan-Regular | 17844.9 ±212.7 | — | — | 6640.6 ±318.5 | 2.69 |
| shaping ja-runs.txt | Mplus1p-Regular | 30297.2 ±1378.2 | — | — | 15007.7 ±508.5 | 2.02 |
| first shaping ja-runs.txt | Mplus1p-Regular | 12.9 ±0.7 | — | — | 15.2 ±0.6 | 0.85 |
| shaping ja-runs.txt TTB | Mplus1p-Regular | 37463.4 ±553.6 | — | — | 21469.8 ±697.1 | 1.74 |
| first shaping ja-runs.txt TTB | Mplus1p-Regular | 12.4 ±0.8 | — | — | 9.1 ±0.4 | 1.37 |
| shaping role-default-und | extra/arabic | 1.7 ±0.1 | — | — | 1.1 ±0.0 | 1.62 |
| first shaping role-default-und | extra/arabic | 28.3 ±1.2 | — | — | 21.6 ±0.7 | 1.31 |
| shaping role-default-und | extra/devanagari | 2.3 ±0.1 | — | — | 1.2 ±0.1 | 1.88 |
| first shaping role-default-und | extra/devanagari | 101.8 ±7.7 | — | — | 993.2 ±59.8 | 0.10 |
| shaping role-default-und | extra/khmer | 1.2 ±0.0 | — | — | 0.7 ±0.0 | 1.75 |
| first shaping role-default-und | extra/khmer | 37.9 ±2.1 | — | — | 25.2 ±0.5 | 1.50 |
| shaping role-default-und | extra/myanmar | 3.1 ±0.2 | — | — | 1.2 ±0.0 | 2.63 |
| first shaping role-default-und | extra/myanmar | 101.0 ±3.4 | — | — | 50.4 ±2.8 | 2.00 |
| shaping role-default-und | extra/balinese | 11.3 ±0.3 | — | — | 5.1 ±0.4 | 2.24 |
| first shaping role-default-und | extra/balinese | 134.3 ±3.9 | — | — | 44.8 ±2.9 | 3.00 |
| shaping role-default-und | extra/hebrew | 1.6 ±0.1 | — | — | 1.0 ±0.0 | 1.70 |
| first shaping role-default-und | extra/hebrew | 11.9 ±0.2 | — | — | 10.4 ±0.5 | 1.15 |
| shaping role-default-und | extra/source-serif | 1.5 ±0.0 | — | — | 0.5 ±0.0 | 2.90 |
| first shaping role-default-und | extra/source-serif | 32.2 ±1.9 | — | — | 22.0 ±1.3 | 1.46 |
| shaping role-default-und TTB | extra/source-han | 0.5 ±0.0 | — | — | 0.3 ±0.0 | 1.73 |
| first shaping role-default-und TTB | extra/source-han | 71.2 ±3.8 | — | — | 29.5 ±0.7 | 2.41 |
| shaping role-default-und | extra/amstelvar | 0.7 ±0.0 | — | — | 0.4 ±0.0 | 1.97 |
| first shaping role-default-und | extra/amstelvar | 3.7 ±0.2 | — | — | 10.8 ±0.7 | 0.34 |
| shaping react-dom.txt wght=500 | SourceSerifVariable-Roman | 303619.5 ±8827.0 | — | — | 87642.5 ±2142.5 | 3.46 |
| subset (42 glyphs, retain-gids) | Roboto-Regular | 270.1 ±9.0 | — | — | 130.5 ±5.0 | 2.07 |
| subset (2322 characters) | Roboto-Regular | 411.5 ±6.8 | — | — | 140.0 ±4.9 | 2.94 |
| subset prepared (42 glyphs, retain-gids) | Roboto-Regular | 164.0 ±7.2 | — | — | 96.3 ±5.0 | 1.70 |
| subset prepared (2322 characters) | Roboto-Regular | 294.3 ±8.3 | — | — | 110.3 ±4.6 | 2.67 |
| preprocess | Roboto-Regular | 261.3 ±14.1 | — | — | 716.3 ±32.0 | 0.36 |
| subset (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 31666.7 ±1316.6 | — | — | 16249.5 ±795.6 | 1.95 |
| subset (2322 characters) | SourceHanSans-Regular_subset | 30133.2 ±1041.7 | — | — | 16619.4 ±687.8 | 1.81 |
| subset prepared (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 12415.4 ±623.8 | — | — | 6938.4 ±418.7 | 1.79 |
| subset prepared (2322 characters) | SourceHanSans-Regular_subset | 10992.6 ±290.4 | — | — | 6329.4 ±248.7 | 1.74 |
| preprocess | SourceHanSans-Regular_subset | 55864.2 ±2744.4 | — | — | 53909.5 ±2339.1 | 1.04 |
| subset (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 97.6 ±4.6 | — | — | 134.8 ±5.9 | 0.72 |
| subset (2322 characters) | NotoNastaliqUrdu-Bold | 188.4 ±8.0 | — | — | 146.2 ±4.8 | 1.29 |
| subset prepared (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 73.5 ±4.0 | — | — | 59.8 ±2.2 | 1.23 |
| subset prepared (2322 characters) | NotoNastaliqUrdu-Bold | 171.3 ±4.3 | — | — | 73.1 ±1.7 | 2.34 |
| preprocess | NotoNastaliqUrdu-Bold | 56.1 ±2.8 | — | — | 13631.0 ±772.4 | 0.00 |
| subset unicode range 10 | Roboto-Regular.ttf | 50.2 ±1.4 | — | — | 35.1 ±2.0 | 1.43 |
| subset unicode range 10, retain-gids | Roboto-Regular.ttf | 47.9 ±1.7 | — | — | 31.5 ±0.8 | 1.52 |
| subset unicode range 64 | Roboto-Regular.ttf | 153.1 ±10.0 | — | — | 96.2 ±6.6 | 1.59 |
| subset unicode range 64, retain-gids | Roboto-Regular.ttf | 171.3 ±3.1 | — | — | 102.1 ±6.0 | 1.68 |
| subset unicode range 512 | Roboto-Regular.ttf | 836.9 ±46.6 | — | — | 440.0 ±2.7 | 1.90 |
| subset unicode range 512, retain-gids | Roboto-Regular.ttf | 751.4 ±3.2 | — | — | 422.1 ±17.3 | 1.78 |
| subset unicode range 1000 | Roboto-Regular.ttf | 1133.1 ±27.8 | — | — | 538.7 ±7.0 | 2.10 |
| subset unicode range 1000, retain-gids | Roboto-Regular.ttf | 1105.2 ±15.3 | — | — | 519.8 ±14.4 | 2.13 |
| subset unicode range 10 | Amiri-Regular.ttf | 122.1 ±5.4 | — | — | 61.6 ±3.1 | 1.98 |
| subset unicode range 10, retain-gids | Amiri-Regular.ttf | 128.4 ±4.8 | — | — | 59.3 ±2.8 | 2.17 |
| subset unicode range 64 | Amiri-Regular.ttf | 256.9 ±9.5 | — | — | 136.5 ±3.6 | 1.88 |
| subset unicode range 64, retain-gids | Amiri-Regular.ttf | 351.1 ±5.6 | — | — | 184.4 ±5.3 | 1.90 |
| subset unicode range 512 | Amiri-Regular.ttf | 3808.0 ±48.0 | — | — | 2805.9 ±21.5 | 1.36 |
| subset unicode range 512, retain-gids | Amiri-Regular.ttf | 3993.6 ±99.4 | — | — | 2839.5 ±28.0 | 1.41 |
| subset unicode range 4096 | Amiri-Regular.ttf | 6466.2 ±60.4 | — | — | 4502.4 ±45.4 | 1.44 |
| subset unicode range 4096, retain-gids | Amiri-Regular.ttf | 6558.3 ±89.9 | — | — | 4520.6 ±56.2 | 1.45 |
| subset unicode range 10 | NotoNastaliqUrdu-Regular.ttf | 59.8 ±1.6 | — | — | 48.7 ±0.7 | 1.23 |
| subset unicode range 10, retain-gids | NotoNastaliqUrdu-Regular.ttf | 74.6 ±1.1 | — | — | 58.6 ±0.8 | 1.27 |
| subset unicode range 64 | NotoNastaliqUrdu-Regular.ttf | 16200.3 ±329.9 | — | — | 1995.2 ±48.7 | 8.12 |
| subset unicode range 64, retain-gids | NotoNastaliqUrdu-Regular.ttf | 17971.3 ±311.7 | — | — | 2342.5 ±39.7 | 7.67 |
| subset unicode range 512 | NotoNastaliqUrdu-Regular.ttf | 69890.1 ±1367.1 | — | — | 33287.0 ±1031.7 | 2.10 |
| subset unicode range 512, retain-gids | NotoNastaliqUrdu-Regular.ttf | 69590.4 ±1692.4 | — | — | 31636.1 ±916.5 | 2.20 |
| subset unicode range 1400 | NotoNastaliqUrdu-Regular.ttf | 66786.8 ±1584.0 | — | — | 32144.5 ±1718.5 | 2.08 |
| subset unicode range 1400, retain-gids | NotoNastaliqUrdu-Regular.ttf | 64859.5 ±1725.2 | — | — | 29316.1 ±847.5 | 2.21 |
| subset unicode range 10 | NotoSansDevanagari-Regular.ttf | 62.3 ±1.7 | — | — | 47.7 ±0.7 | 1.31 |
| subset unicode range 10, retain-gids | NotoSansDevanagari-Regular.ttf | 74.9 ±3.2 | — | — | 58.9 ±4.4 | 1.27 |
| subset unicode range 64 | NotoSansDevanagari-Regular.ttf | 171.9 ±8.5 | — | — | 113.1 ±5.1 | 1.52 |
| subset unicode range 64, retain-gids | NotoSansDevanagari-Regular.ttf | 181.4 ±7.8 | — | — | 121.1 ±6.9 | 1.50 |
| subset unicode range 512 | NotoSansDevanagari-Regular.ttf | 3470.6 ±164.9 | — | — | 1583.9 ±87.8 | 2.19 |
| subset unicode range 512, retain-gids | NotoSansDevanagari-Regular.ttf | 3688.1 ±80.4 | — | — | 1627.7 ±95.2 | 2.27 |
| subset unicode range 1000 | NotoSansDevanagari-Regular.ttf | 3602.9 ±123.0 | — | — | 1512.5 ±80.1 | 2.38 |
| subset unicode range 1000, retain-gids | NotoSansDevanagari-Regular.ttf | 3225.9 ±70.1 | — | — | 1499.1 ±70.2 | 2.15 |
| subset unicode range 10 | Mplus1p-Regular.ttf | 52.1 ±2.1 | — | — | 32.3 ±1.1 | 1.61 |
| subset unicode range 10, retain-gids | Mplus1p-Regular.ttf | 48.9 ±1.4 | — | — | 32.5 ±1.7 | 1.50 |
| subset unicode range 64 | Mplus1p-Regular.ttf | 142.5 ±4.9 | — | — | 75.2 ±3.2 | 1.90 |
| subset unicode range 64, retain-gids | Mplus1p-Regular.ttf | 141.4 ±7.7 | — | — | 74.5 ±1.1 | 1.90 |
| subset unicode range 512 | Mplus1p-Regular.ttf | 520.6 ±21.9 | — | — | 222.5 ±5.5 | 2.34 |
| subset unicode range 512, retain-gids | Mplus1p-Regular.ttf | 664.8 ±9.8 | — | — | 336.8 ±5.1 | 1.97 |
| subset unicode range 4096 | Mplus1p-Regular.ttf | 3674.3 ±22.9 | — | — | 1641.5 ±32.9 | 2.24 |
| subset unicode range 4096, retain-gids | Mplus1p-Regular.ttf | 4226.5 ±117.3 | — | — | 1671.1 ±13.6 | 2.53 |
| subset unicode range 10000 | Mplus1p-Regular.ttf | 8255.8 ±43.6 | — | — | 3710.0 ±114.6 | 2.23 |
| subset unicode range 10000, retain-gids | Mplus1p-Regular.ttf | 7745.1 ±13.7 | — | — | 3608.2 ±11.9 | 2.15 |
| subset unicode range 10 | SourceHanSans-Regular_subset.otf | 96.6 ±3.6 | — | — | 44.3 ±0.1 | 2.18 |
| subset unicode range 10, retain-gids | SourceHanSans-Regular_subset.otf | 651.3 ±0.9 | — | — | 246.6 ±5.0 | 2.64 |
| subset unicode range 64 | SourceHanSans-Regular_subset.otf | 167.2 ±0.3 | — | — | 82.5 ±0.1 | 2.03 |
| subset unicode range 64, retain-gids | SourceHanSans-Regular_subset.otf | 726.3 ±0.8 | — | — | 277.4 ±0.4 | 2.62 |
| subset unicode range 512 | SourceHanSans-Regular_subset.otf | 957.3 ±1.6 | — | — | 661.4 ±1.0 | 1.45 |
| subset unicode range 512, retain-gids | SourceHanSans-Regular_subset.otf | 1503.2 ±2.9 | — | — | 850.4 ±2.2 | 1.77 |
| subset unicode range 4096 | SourceHanSans-Regular_subset.otf | 13880.8 ±18.6 | — | — | 7542.1 ±37.1 | 1.84 |
| subset unicode range 4096, retain-gids | SourceHanSans-Regular_subset.otf | 14122.8 ±35.8 | — | — | 7580.9 ±13.7 | 1.86 |
| subset unicode range 10000 | SourceHanSans-Regular_subset.otf | 18493.4 ±636.6 | — | — | 9339.6 ±23.9 | 1.98 |
| subset unicode range 10000, retain-gids | SourceHanSans-Regular_subset.otf | 17792.7 ±26.0 | — | — | 9365.5 ±17.7 | 1.90 |
| subset unicode range 10 | SourceSansPro-Regular.otf | 98.2 ±4.9 | — | — | 45.2 ±0.2 | 2.17 |
| subset unicode range 10, retain-gids | SourceSansPro-Regular.otf | 311.2 ±0.6 | — | — | 107.0 ±0.2 | 2.91 |
| subset unicode range 64 | SourceSansPro-Regular.otf | 204.8 ±0.4 | — | — | 115.8 ±0.2 | 1.77 |
| subset unicode range 64, retain-gids | SourceSansPro-Regular.otf | 470.1 ±1.4 | — | — | 189.5 ±2.3 | 2.48 |
| subset unicode range 512 | SourceSansPro-Regular.otf | 1073.6 ±1.4 | — | — | 500.5 ±1.8 | 2.14 |
| subset unicode range 512, retain-gids | SourceSansPro-Regular.otf | 1380.8 ±26.4 | — | — | 554.5 ±0.8 | 2.49 |
| subset unicode range 2000 | SourceSansPro-Regular.otf | 2426.5 ±68.8 | — | — | 1112.2 ±32.3 | 2.18 |
| subset unicode range 2000, retain-gids | SourceSansPro-Regular.otf | 2808.8 ±60.5 | — | — | 1137.1 ±13.0 | 2.47 |

## wasm

| 項目 | フォント | sofel (µs) | FreeType (µs) | sofel ÷ FreeType | HarfBuzz (µs) | sofel ÷ HarfBuzz |
|---|---|---:|---:|---:|---:|---:|
| location wght=500 | RobotoFlex-Variable | 19.3 ±0.2 | 0.0 ±0.0 | 1097.62 | 0.2 ±0.0 | 83.70 |
| box wght=500 | RobotoFlex-Variable | 4081.9 ±25.4 | — | — | 2054.3 ±23.7 | 1.99 |
| location with reference queries wght=499/500 | RobotoFlex-Variable | 19.3 ±0.1 | 1.7 ±0.0 | 11.06 | 2.3 ±0.0 | 8.24 |
| advance wght=500 | RobotoFlex-Variable | 132.0 ±1.0 | 75.9 ±0.7 | 1.74 | 79.8 ±0.9 | 1.65 |
| outline unscaled wght=500 | RobotoFlex-Variable | 4613.2 ±40.2 | 1507.2 ±22.2 | 3.06 | 1548.2 ±35.0 | 2.98 |
| outline 48px wght=500 | RobotoFlex-Variable | 4719.7 ±48.7 | 1639.1 ±16.6 | 2.88 | 1584.6 ±29.2 | 2.98 |
| raster 24px wght=500 | RobotoFlex-Variable | 13738.2 ±265.6 | 9646.2 ±217.1 | 1.42 | — | — |
| location wght=500 | SourceSerifVariable-Roman | 1.1 ±0.0 | 0.0 ±0.0 | 100.57 | 0.1 ±0.0 | 13.17 |
| box wght=500 | SourceSerifVariable-Roman | 3759.8 ±95.9 | — | — | 1262.5 ±27.4 | 2.98 |
| location with reference queries wght=499/500 | SourceSerifVariable-Roman | 1.2 ±0.0 | 0.8 ±0.0 | 1.50 | 1.3 ±0.0 | 0.91 |
| advance wght=500 | SourceSerifVariable-Roman | 96.3 ±2.7 | 57.8 ±1.0 | 1.67 | 65.2 ±2.5 | 1.48 |
| outline unscaled wght=500 | SourceSerifVariable-Roman | 4169.3 ±85.2 | 2263.2 ±43.8 | 1.84 | 1656.2 ±38.5 | 2.52 |
| outline 48px wght=500 | SourceSerifVariable-Roman | 4055.3 ±127.7 | 2527.2 ±85.5 | 1.60 | 1592.9 ±32.2 | 2.55 |
| raster 24px wght=500 | SourceSerifVariable-Roman | 7691.4 ±266.9 | 6174.8 ±201.5 | 1.25 | — | — |
| location wght=500 | AdobeVFPrototype | 18.9 ±0.6 | 0.0 ±0.0 | 1359.26 | 0.1 ±0.0 | 237.64 |
| box wght=500 | AdobeVFPrototype | 1494.4 ±26.5 | — | — | 1833.4 ±64.4 | 0.82 |
| location with reference queries wght=499/500 | AdobeVFPrototype | 17.7 ±0.2 | 6.5 ±0.2 | 2.72 | 5.6 ±0.1 | 3.15 |
| advance wght=500 | AdobeVFPrototype | 19.8 ±0.8 | 13.6 ±1.0 | 1.46 | 8.6 ±0.4 | 2.29 |
| outline unscaled wght=500 | AdobeVFPrototype | 5291.6 ±283.2 | 1662.2 ±44.5 | 3.18 | 1891.3 ±89.6 | 2.80 |
| outline 48px wght=500 | AdobeVFPrototype | 5153.4 ±83.1 | 1775.5 ±79.4 | 2.90 | 1855.6 ±58.7 | 2.78 |
| raster 24px wght=500 | AdobeVFPrototype | 5855.2 ±382.1 | 2497.7 ±65.3 | 2.34 | — | — |
| Unicode properties (1682970 characters) | perf/texts | 16232.1 ±1105.5 | — | — | 29736.1 ±1021.5 | 0.55 |
| cmap | extra/arabic | 0.2 ±0.0 | 0.2 ±0.0 | 1.07 | 0.2 ±0.0 | 0.93 |
| advance | extra/arabic | 0.2 ±0.0 | 3.3 ±0.1 | 0.06 | 1.6 ±0.0 | 0.12 |
| outline unscaled sampled | extra/arabic | 73.4 ±2.3 | 74.5 ±2.4 | 0.99 | — | — |
| cmap | extra/devanagari | 0.2 ±0.0 | 0.2 ±0.0 | 1.09 | 0.2 ±0.0 | 0.77 |
| advance | extra/devanagari | 0.2 ±0.0 | 3.3 ±0.0 | 0.06 | 1.7 ±0.0 | 0.11 |
| outline unscaled sampled | extra/devanagari | 80.8 ±1.8 | 77.2 ±0.8 | 1.05 | — | — |
| cmap | extra/khmer | 0.2 ±0.0 | 0.1 ±0.0 | 1.11 | 0.2 ±0.0 | 0.85 |
| advance | extra/khmer | 0.2 ±0.0 | 3.1 ±0.0 | 0.06 | 1.7 ±0.0 | 0.11 |
| outline unscaled sampled | extra/khmer | 71.8 ±1.4 | 70.6 ±1.4 | 1.02 | — | — |
| cmap | extra/myanmar | 0.2 ±0.0 | 0.2 ±0.0 | 1.01 | 0.2 ±0.0 | 0.98 |
| advance | extra/myanmar | 0.2 ±0.0 | 3.0 ±0.0 | 0.06 | 1.6 ±0.0 | 0.11 |
| outline unscaled sampled | extra/myanmar | 79.7 ±0.1 | 74.4 ±0.2 | 1.07 | — | — |
| cmap | extra/balinese | 0.1 ±0.0 | 0.1 ±0.0 | 1.09 | 0.2 ±0.0 | 0.95 |
| advance | extra/balinese | 0.2 ±0.0 | 3.0 ±0.0 | 0.06 | 1.6 ±0.0 | 0.11 |
| outline unscaled sampled | extra/balinese | 104.0 ±0.1 | 94.0 ±0.1 | 1.11 | — | — |
| cmap | extra/hebrew | 0.2 ±0.0 | 0.1 ±0.0 | 1.10 | 0.2 ±0.0 | 0.97 |
| advance | extra/hebrew | 0.2 ±0.0 | 3.0 ±0.0 | 0.06 | 1.6 ±0.0 | 0.11 |
| outline unscaled sampled | extra/hebrew | 49.4 ±0.2 | 47.0 ±0.1 | 1.05 | — | — |
| cmap | extra/source-serif | 0.2 ±0.0 | 0.2 ±0.0 | 1.10 | 0.2 ±0.0 | 0.83 |
| advance | extra/source-serif | 0.2 ±0.0 | 3.0 ±0.0 | 0.06 | 1.6 ±0.0 | 0.11 |
| outline unscaled sampled | extra/source-serif | 2824.8 ±12.2 | 932.1 ±1.3 | 3.03 | — | — |
| cmap | extra/stix-math | 0.2 ±0.0 | 0.2 ±0.0 | 1.14 | 0.2 ±0.0 | 0.81 |
| advance | extra/stix-math | 0.2 ±0.0 | 3.0 ±0.0 | 0.06 | 1.6 ±0.0 | 0.11 |
| outline unscaled sampled | extra/stix-math | 363.6 ±2.7 | 365.0 ±0.7 | 1.00 | — | — |
| MATH constants | extra/stix-math | 0.2 ±0.0 | — | — | 0.6 ±0.0 | 0.34 |
| cmap | extra/source-han | 0.2 ±0.0 | 0.2 ±0.0 | 0.96 | 0.2 ±0.0 | 0.91 |
| advance | extra/source-han | 0.2 ±0.0 | 3.5 ±0.1 | 0.05 | 1.9 ±0.1 | 0.09 |
| outline unscaled sampled | extra/source-han | 388.5 ±5.9 | 231.5 ±9.3 | 1.68 | — | — |
| vertical advance | extra/source-han | 0.7 ±0.0 | — | — | 1.7 ±0.1 | 0.44 |
| cmap | extra/amstelvar | 0.2 ±0.0 | 0.2 ±0.0 | 1.09 | 0.2 ±0.0 | 0.92 |
| advance | extra/amstelvar | 0.2 ±0.0 | 3.0 ±0.0 | 0.06 | 1.6 ±0.0 | 0.12 |
| outline unscaled sampled | extra/amstelvar | 88.1 ±1.3 | 95.1 ±1.7 | 0.93 | — | — |
| cmap | extra/color-cff | 0.1 ±0.0 | 0.1 ±0.0 | 1.12 | 0.2 ±0.0 | 0.80 |
| advance | extra/color-cff | 0.0 ±0.0 | 0.8 ±0.0 | 0.06 | 0.4 ±0.0 | 0.12 |
| outline unscaled sampled | extra/color-cff | 18.4 ±0.7 | 13.4 ±0.6 | 1.37 | — | — |
| cmap | extra/color-sbix | 0.1 ±0.0 | 0.1 ±0.0 | 1.07 | 0.2 ±0.0 | 0.82 |
| advance | extra/color-sbix | 0.0 ±0.0 | 0.8 ±0.0 | 0.06 | 0.4 ±0.0 | 0.12 |
| outline unscaled sampled | extra/color-sbix | 1.9 ±0.0 | 2.6 ±0.1 | 0.76 | — | — |
| cmap | extra/color-svg | 0.1 ±0.0 | 0.1 ±0.0 | 1.08 | 0.2 ±0.0 | 0.82 |
| advance | extra/color-svg | 0.0 ±0.0 | 0.8 ±0.0 | 0.06 | 0.4 ±0.0 | 0.12 |
| outline unscaled sampled | extra/color-svg | 2.0 ±0.0 | 2.7 ±0.0 | 0.77 | — | — |
| outline unscaled | SourceSansPro-Regular | 6200.4 ±224.5 | 5031.0 ±242.8 | 1.23 | 2607.1 ±121.5 | 2.38 |
| outline 48px | SourceSansPro-Regular | 6379.2 ±334.2 | 4845.9 ±44.7 | 1.32 | 2544.8 ±56.9 | 2.51 |
| autohint 16px normal | SourceSansPro-Regular | 12987.9 ±868.9 | 9705.0 ±361.1 | 1.34 | — | — |
| autohint 16px light | SourceSansPro-Regular | 11201.4 ±332.9 | 9204.6 ±53.9 | 1.22 | — | — |
| raster 12px | SourceSansPro-Regular | 7742.2 ±16.4 | 6234.2 ±24.1 | 1.24 | — | — |
| raster 24px | SourceSansPro-Regular | 10403.7 ±1028.3 | 7166.7 ±10.7 | 1.45 | — | — |
| raster 48px | SourceSansPro-Regular | 14532.6 ±422.1 | 12268.4 ±211.5 | 1.18 | — | — |
| raster 96px | SourceSansPro-Regular | 20319.6 ±545.4 | 16302.2 ±867.3 | 1.25 | — | — |
| open (FreeType) | SourceSansPro-Regular | 8.7 ±0.1 | 30.1 ±0.2 | 0.29 | — | — |
| glyph extents | SourceSansPro-Regular | 1909.5 ±46.9 | — | — | 2211.2 ±31.9 | 0.86 |
| open (HarfBuzz) | SourceSansPro-Regular | 2.0 ±0.1 | — | — | 2.5 ±0.0 | 0.81 |
| glyph names | SourceSansPro-Regular | 51.4 ±1.7 | — | — | 174.0 ±3.2 | 0.30 |
| glyph from name | SourceSansPro-Regular | 1479.1 ±20.3 | — | — | 433.8 ±16.6 | 3.41 |
| outline unscaled | NotoSerifMyanmar-Regular | 2912.5 ±29.8 | 2145.9 ±68.2 | 1.36 | 1511.8 ±18.1 | 1.93 |
| outline 48px | NotoSerifMyanmar-Regular | 2964.7 ±22.1 | 2245.0 ±16.3 | 1.32 | 1495.1 ±9.6 | 1.98 |
| autohint 16px normal | NotoSerifMyanmar-Regular | 7354.3 ±88.2 | 5375.7 ±57.1 | 1.37 | — | — |
| autohint 16px light | NotoSerifMyanmar-Regular | 6912.4 ±73.2 | 5080.0 ±99.2 | 1.36 | — | — |
| raster 12px | NotoSerifMyanmar-Regular | 4709.9 ±34.3 | 3767.6 ±39.9 | 1.25 | — | — |
| raster 24px | NotoSerifMyanmar-Regular | 5761.9 ±70.5 | 4705.9 ±62.5 | 1.22 | — | — |
| raster 48px | NotoSerifMyanmar-Regular | 8335.0 ±79.5 | 7008.5 ±118.5 | 1.19 | — | — |
| raster 96px | NotoSerifMyanmar-Regular | 14604.8 ±113.6 | 11733.0 ±132.6 | 1.24 | — | — |
| open (FreeType) | NotoSerifMyanmar-Regular | 5.4 ±0.3 | 14.2 ±0.3 | 0.38 | — | — |
| glyph extents | NotoSerifMyanmar-Regular | 1287.4 ±31.1 | — | — | 1562.4 ±48.1 | 0.82 |
| open (HarfBuzz) | NotoSerifMyanmar-Regular | 1.3 ±0.0 | — | — | 2.5 ±0.1 | 0.53 |
| glyph names | NotoSerifMyanmar-Regular | 24.0 ±0.4 | — | — | 30.2 ±0.4 | 0.79 |
| glyph from name | NotoSerifMyanmar-Regular | 276.9 ±10.2 | — | — | 87.4 ±2.3 | 3.17 |
| outline unscaled | AdobeVFPrototype | 5493.6 ±160.7 | 1769.1 ±61.9 | 3.11 | 1798.7 ±67.6 | 3.05 |
| outline 48px | AdobeVFPrototype | 5184.6 ±192.2 | 1827.0 ±77.5 | 2.84 | 1782.3 ±54.3 | 2.91 |
| autohint 16px normal | AdobeVFPrototype | 7013.9 ±203.3 | 2750.6 ±66.3 | 2.55 | — | — |
| autohint 16px light | AdobeVFPrototype | 6516.9 ±266.1 | 2626.7 ±105.7 | 2.48 | — | — |
| raster 12px | AdobeVFPrototype | 5621.8 ±99.9 | 2170.3 ±42.0 | 2.59 | — | — |
| raster 24px | AdobeVFPrototype | 6381.8 ±272.8 | 2523.0 ±48.5 | 2.53 | — | — |
| raster 48px | AdobeVFPrototype | 6583.4 ±236.1 | 3037.4 ±96.5 | 2.17 | — | — |
| raster 96px | AdobeVFPrototype | 8011.9 ±329.0 | 3966.0 ±56.9 | 2.02 | — | — |
| open (FreeType) | AdobeVFPrototype | 8.1 ±0.2 | 11.3 ±0.3 | 0.72 | — | — |
| glyph extents | AdobeVFPrototype | 1391.6 ±32.9 | — | — | 1859.0 ±68.0 | 0.75 |
| open (HarfBuzz) | AdobeVFPrototype | 2.5 ±0.0 | — | — | 3.4 ±0.1 | 0.74 |
| outline unscaled | SourceHanSans-Regular_subset | 78082.0 ±2059.5 | 64813.3 ±1531.9 | 1.20 | 33708.4 ±1874.8 | 2.32 |
| outline 48px | SourceHanSans-Regular_subset | 69725.2 ±4678.1 | 66011.7 ±2161.5 | 1.06 | 31187.3 ±675.9 | 2.24 |
| autohint 16px normal | SourceHanSans-Regular_subset | 187945.3 ±838.6 | 155431.6 ±210.7 | 1.21 | — | — |
| autohint 16px light | SourceHanSans-Regular_subset | 187837.0 ±647.3 | 155909.4 ±98.9 | 1.20 | — | — |
| raster 12px | SourceHanSans-Regular_subset | 94014.4 ±671.6 | 85170.8 ±144.2 | 1.10 | — | — |
| raster 24px | SourceHanSans-Regular_subset | 140785.8 ±1462.2 | 128149.7 ±6078.9 | 1.10 | — | — |
| raster 48px | SourceHanSans-Regular_subset | 192097.0 ±2237.9 | 171085.5 ±5563.5 | 1.12 | — | — |
| raster 96px | SourceHanSans-Regular_subset | 281601.3 ±1827.0 | 254408.5 ±12327.7 | 1.11 | — | — |
| cid | SourceHanSans-Regular_subset | 197.9 ±1.3 | 255.1 ±1.9 | 0.78 | — | — |
| cid (no index) | SourceHanSans-Regular_subset | 236978.1 ±779.0 | 258.9 ±2.4 | 915.42 | — | — |
| open (FreeType) | SourceHanSans-Regular_subset | 58.3 ±0.1 | 101.3 ±0.3 | 0.58 | — | — |
| glyph extents | SourceHanSans-Regular_subset | 26615.7 ±33.5 | — | — | 25934.0 ±22.6 | 1.03 |
| open (HarfBuzz) | SourceHanSans-Regular_subset | 10.5 ±0.2 | — | — | 7.1 ±0.0 | 1.47 |
| glyph color format | extra/color-cff | 2.4 ±0.0 | — | — | 0.4 ±0.0 | 6.15 |
| COLRv1 paint | extra/color-cff | 6.3 ±0.0 | 1.3 ±0.0 | 4.84 | 3.2 ±0.0 | 1.95 |
| COLRv1 recording | extra/color-cff | 6.7 ±0.0 | — | — | — | — |
| color glyph extents | extra/color-cff | 12.2 ±0.0 | — | — | 4.5 ±0.0 | 2.72 |
| glyph color format | extra/color-sbix | 1.8 ±0.0 | — | — | 0.3 ±0.0 | 5.54 |
| bitmap data 16 ppem | extra/color-sbix | 4.0 ±0.0 | — | — | 3.8 ±0.0 | 1.06 |
| bitmap data 109 ppem | extra/color-sbix | 4.1 ±0.0 | — | — | 3.8 ±0.0 | 1.05 |
| bitmap data 136 ppem | extra/color-sbix | 4.2 ±0.0 | — | — | 4.2 ±0.0 | 1.01 |
| bitmap data 0 ppem | extra/color-sbix | 4.2 ±0.0 | — | — | 4.1 ±0.0 | 1.04 |
| color glyph extents | extra/color-sbix | 2.4 ±0.0 | — | — | 2.2 ±0.1 | 1.07 |
| glyph color format | extra/color-svg | 1.4 ±0.0 | — | — | 0.3 ±0.0 | 4.26 |
| SVG documents | extra/color-svg | 0.7 ±0.0 | — | — | 0.6 ±0.0 | 1.28 |
| color glyph extents | extra/color-svg | 1.7 ±0.0 | — | — | 1.2 ±0.0 | 1.42 |
| glyph color format | TwemojiMozilla.subset | 0.5 ±0.0 | — | — | 0.1 ±0.0 | 6.38 |
| COLRv0 layers | TwemojiMozilla.subset | 0.2 ±0.0 | 0.1 ±0.0 | 2.05 | 0.1 ±0.0 | 1.22 |
| COLRv0 raster 12px | TwemojiMozilla.subset | 27.9 ±0.5 | 18.5 ±0.0 | 1.51 | — | — |
| COLRv0 raster 24px | TwemojiMozilla.subset | 44.4 ±1.1 | 29.7 ±0.0 | 1.50 | — | — |
| COLRv0 raster 48px | TwemojiMozilla.subset | 88.4 ±1.7 | 72.5 ±0.4 | 1.22 | — | — |
| COLRv0 paint | TwemojiMozilla.subset | 0.8 ±0.0 | — | — | 0.4 ±0.0 | 1.84 |
| color glyph extents | TwemojiMozilla.subset | 6.6 ±0.2 | — | — | 4.7 ±0.1 | 1.39 |
| glyph color format | test_glyphs-glyf_colr_1 | 21.5 ±0.8 | — | — | 4.8 ±0.1 | 4.44 |
| COLRv0 layers | test_glyphs-glyf_colr_1 | 5.8 ±0.0 | 1.9 ±0.0 | 3.05 | 3.7 ±0.0 | 1.57 |
| COLRv0 raster 12px | test_glyphs-glyf_colr_1 | 144.4 ±0.2 | 101.9 ±0.1 | 1.42 | — | — |
| COLRv0 raster 24px | test_glyphs-glyf_colr_1 | 229.0 ±0.3 | 174.2 ±0.2 | 1.31 | — | — |
| COLRv0 raster 48px | test_glyphs-glyf_colr_1 | 464.5 ±0.4 | 370.8 ±0.3 | 1.25 | — | — |
| COLRv1 paint | test_glyphs-glyf_colr_1 | 82.9 ±0.2 | 22.8 ±0.0 | 3.64 | 43.9 ±0.1 | 1.89 |
| COLRv1 recording | test_glyphs-glyf_colr_1 | 88.7 ±0.1 | — | — | — | — |
| color glyph extents | test_glyphs-glyf_colr_1 | 70.3 ±0.1 | — | — | 43.5 ±0.1 | 1.62 |
| glyph color format | noto_handwriting-glyf_colr_1 | 1.9 ±0.0 | — | — | 0.3 ±0.0 | 6.60 |
| COLRv1 paint | noto_handwriting-glyf_colr_1 | 8.4 ±0.0 | 3.8 ±0.2 | 2.21 | 5.3 ±0.0 | 1.57 |
| COLRv1 recording | noto_handwriting-glyf_colr_1 | 9.1 ±0.1 | — | — | — | — |
| color glyph extents | noto_handwriting-glyf_colr_1 | 8.4 ±0.0 | — | — | 2.1 ±0.0 | 4.03 |
| glyph color format | NotoColorEmoji.subset | 1.4 ±0.0 | — | — | 0.1 ±0.0 | 20.43 |
| bitmap data 16 ppem | NotoColorEmoji.subset | 1.5 ±0.0 | — | — | 1.0 ±0.0 | 1.54 |
| bitmap data 109 ppem | NotoColorEmoji.subset | 1.5 ±0.0 | — | — | 1.0 ±0.0 | 1.53 |
| bitmap data 136 ppem | NotoColorEmoji.subset | 1.6 ±0.0 | — | — | 1.1 ±0.0 | 1.47 |
| bitmap data 0 ppem | NotoColorEmoji.subset | 1.6 ±0.0 | — | — | 1.0 ±0.0 | 1.52 |
| color glyph extents | NotoColorEmoji.subset | 0.7 ±0.0 | — | — | 0.7 ±0.0 | 1.09 |
| glyph color format | noto_handwriting-sbix | 0.9 ±0.0 | — | — | 0.2 ±0.0 | 5.77 |
| bitmap data 16 ppem | noto_handwriting-sbix | 2.1 ±0.1 | — | — | 2.0 ±0.0 | 1.09 |
| bitmap data 109 ppem | noto_handwriting-sbix | 2.1 ±0.0 | — | — | 1.9 ±0.0 | 1.08 |
| bitmap data 136 ppem | noto_handwriting-sbix | 2.2 ±0.0 | — | — | 2.1 ±0.0 | 1.01 |
| bitmap data 0 ppem | noto_handwriting-sbix | 2.1 ±0.0 | — | — | 2.1 ±0.0 | 1.04 |
| color glyph extents | noto_handwriting-sbix | 1.1 ±0.0 | — | — | 0.9 ±0.0 | 1.18 |
| glyph color format | chromacheck-svg | 0.1 ±0.0 | — | — | 0.0 ±0.0 | 3.81 |
| SVG documents | chromacheck-svg | 0.1 ±0.0 | — | — | 0.1 ±0.0 | 1.21 |
| color glyph extents | chromacheck-svg | 0.2 ±0.0 | — | — | 0.1 ±0.0 | 1.70 |
| bitmap pixels 16 ppem | EBDT (built, 200 glyphs) | 91.0 ±0.6 | 55.8 ±0.1 | 1.63 | — | — |
| cmap | Roboto-Regular | 4500.5 ±7.1 | 4718.0 ±146.2 | 0.95 | 5381.4 ±11.3 | 0.84 |
| advance | Roboto-Regular | 4.7 ±0.1 | 77.3 ±0.1 | 0.06 | 40.9 ±0.0 | 0.12 |
| v advance | Roboto-Regular | 86.8 ±0.1 | — | — | 144.7 ±0.2 | 0.60 |
| v origin | Roboto-Regular | 391.6 ±1.3 | — | — | 404.5 ±0.6 | 0.97 |
| outline unscaled | Roboto-Regular | 1599.2 ±2.0 | 1709.3 ±2.3 | 0.94 | 1746.0 ±2.2 | 0.92 |
| outline 48px | Roboto-Regular | 1663.5 ±4.6 | 1944.0 ±2.1 | 0.86 | 1748.7 ±1.5 | 0.95 |
| autohint 16px normal | Roboto-Regular | 22789.6 ±39.1 | 9367.5 ±9.2 | 2.43 | — | — |
| autohint 16px light | Roboto-Regular | 20396.4 ±50.5 | 7243.6 ±7.9 | 2.82 | — | — |
| raster 12px | Roboto-Regular | 5015.4 ±10.4 | 5820.4 ±48.9 | 0.86 | — | — |
| raster 24px | Roboto-Regular | 7490.2 ±7.4 | 7218.6 ±11.1 | 1.04 | — | — |
| raster 48px | Roboto-Regular | 12575.4 ±16.1 | 10945.3 ±16.5 | 1.15 | — | — |
| raster 96px | Roboto-Regular | 25152.2 ±97.5 | 19672.0 ±29.6 | 1.28 | — | — |
| cmap | Comfortaa-Regular-new | 4392.3 ±7.2 | 4185.0 ±11.5 | 1.05 | 4415.8 ±5.3 | 0.99 |
| advance | Comfortaa-Regular-new | 1.1 ±0.0 | 20.3 ±0.0 | 0.05 | 10.7 ±0.0 | 0.10 |
| v advance | Comfortaa-Regular-new | 25.3 ±0.1 | — | — | 29.6 ±0.0 | 0.86 |
| v origin | Comfortaa-Regular-new | 110.4 ±0.3 | — | — | 92.3 ±0.1 | 1.20 |
| outline unscaled | Comfortaa-Regular-new | 684.6 ±21.5 | 598.2 ±1.2 | 1.14 | 650.5 ±1.3 | 1.05 |
| outline 48px | Comfortaa-Regular-new | 640.2 ±1.0 | 694.3 ±1.0 | 0.92 | 652.4 ±0.8 | 0.98 |
| autohint 16px normal | Comfortaa-Regular-new | 9438.8 ±8.2 | 3080.5 ±3.2 | 3.06 | — | — |
| autohint 16px light | Comfortaa-Regular-new | 8630.2 ±9.7 | 2375.4 ±3.8 | 3.63 | — | — |
| raster 12px | Comfortaa-Regular-new | 1796.0 ±2.3 | 1718.4 ±1.5 | 1.05 | — | — |
| raster 24px | Comfortaa-Regular-new | 2586.3 ±1.8 | 2451.5 ±2.1 | 1.05 | — | — |
| raster 48px | Comfortaa-Regular-new | 4311.7 ±4.1 | 3795.2 ±3.0 | 1.14 | — | — |
| raster 96px | Comfortaa-Regular-new | 8686.8 ±15.0 | 7116.2 ±177.5 | 1.22 | — | — |
| cmap | NotoNastaliqUrdu-Regular | 4332.6 ±6.7 | 4459.0 ±145.5 | 0.97 | 4238.0 ±13.5 | 1.02 |
| advance | NotoNastaliqUrdu-Regular | 1.4 ±0.0 | 26.4 ±0.3 | 0.05 | 15.6 ±0.3 | 0.09 |
| v advance | NotoNastaliqUrdu-Regular | 29.0 ±0.0 | — | — | 49.6 ±0.1 | 0.58 |
| v origin | NotoNastaliqUrdu-Regular | 130.8 ±0.2 | — | — | 136.5 ±0.2 | 0.96 |
| outline unscaled | NotoNastaliqUrdu-Regular | 786.3 ±1.0 | 772.6 ±1.8 | 1.02 | 851.0 ±1.0 | 0.92 |
| outline 48px | NotoNastaliqUrdu-Regular | 823.1 ±0.7 | 891.2 ±0.8 | 0.92 | 850.4 ±1.1 | 0.97 |
| autohint 16px normal | NotoNastaliqUrdu-Regular | 9719.5 ±11.0 | 4201.6 ±6.0 | 2.31 | — | — |
| autohint 16px light | NotoNastaliqUrdu-Regular | 9368.5 ±13.7 | 3881.2 ±4.4 | 2.41 | — | — |
| raster 12px | NotoNastaliqUrdu-Regular | 2813.8 ±78.7 | 2434.9 ±3.1 | 1.16 | — | — |
| raster 24px | NotoNastaliqUrdu-Regular | 3433.1 ±21.9 | 3629.8 ±188.4 | 0.95 | — | — |
| raster 48px | NotoNastaliqUrdu-Regular | 5540.8 ±10.4 | 5860.6 ±58.4 | 0.95 | — | — |
| raster 96px | NotoNastaliqUrdu-Regular | 10927.5 ±11.9 | 9504.1 ±21.2 | 1.15 | — | — |
| cmap | RobotoFlex-Variable | 4434.0 ±4.9 | 4320.1 ±4.7 | 1.03 | 4405.3 ±3.5 | 1.01 |
| advance | RobotoFlex-Variable | 1.2 ±0.0 | 21.8 ±0.0 | 0.05 | 11.6 ±0.0 | 0.10 |
| v advance | RobotoFlex-Variable | 27.6 ±0.0 | — | — | 32.4 ±0.4 | 0.85 |
| v origin | RobotoFlex-Variable | 120.1 ±1.2 | — | — | 101.2 ±2.0 | 1.19 |
| outline unscaled | RobotoFlex-Variable | 472.1 ±20.3 | 488.6 ±0.6 | 0.97 | 499.1 ±0.6 | 0.95 |
| outline 48px | RobotoFlex-Variable | 531.6 ±5.9 | 564.2 ±3.2 | 0.94 | 500.1 ±0.8 | 1.06 |
| autohint 16px normal | RobotoFlex-Variable | 280880.5 ±2875.6 | 2637.1 ±5.5 | 106.51 | — | — |
| autohint 16px light | RobotoFlex-Variable | 277436.9 ±391.4 | 2049.7 ±1.8 | 135.35 | — | — |
| raster 12px | RobotoFlex-Variable | 3637.3 ±4.2 | 3946.0 ±76.9 | 0.92 | — | — |
| raster 24px | RobotoFlex-Variable | 7078.0 ±5.1 | 6500.1 ±8.2 | 1.09 | — | — |
| raster 48px | RobotoFlex-Variable | 17085.4 ±14.5 | 15247.9 ±18.0 | 1.12 | — | — |
| raster 96px | RobotoFlex-Variable | 51129.5 ±21.0 | 44512.2 ±46.9 | 1.15 | — | — |
| cmap | SourceSerifVariable-Roman | 4922.5 ±70.0 | 4419.7 ±11.4 | 1.11 | 5593.5 ±7.2 | 0.88 |
| advance | SourceSerifVariable-Roman | 1.8 ±0.0 | 33.0 ±0.0 | 0.05 | 17.4 ±0.0 | 0.10 |
| v advance | SourceSerifVariable-Roman | 36.6 ±0.0 | — | — | 72.3 ±5.0 | 0.51 |
| v origin | SourceSerifVariable-Roman | 165.4 ±0.5 | — | — | 170.4 ±0.2 | 0.97 |
| outline unscaled | SourceSerifVariable-Roman | 997.5 ±0.9 | 1013.5 ±0.9 | 0.98 | 1087.3 ±1.3 | 0.92 |
| outline 48px | SourceSerifVariable-Roman | 1050.4 ±0.9 | 1169.8 ±1.2 | 0.90 | 1129.3 ±43.0 | 0.93 |
| autohint 16px normal | SourceSerifVariable-Roman | 38281.9 ±53.3 | 5991.3 ±8.1 | 6.39 | — | — |
| autohint 16px light | SourceSerifVariable-Roman | 37169.0 ±51.9 | 5003.6 ±8.0 | 7.43 | — | — |
| raster 12px | SourceSerifVariable-Roman | 2907.4 ±3.1 | 2922.6 ±6.0 | 0.99 | — | — |
| raster 24px | SourceSerifVariable-Roman | 3984.8 ±3.0 | 4542.0 ±57.8 | 0.88 | — | — |
| raster 48px | SourceSerifVariable-Roman | 6536.0 ±6.5 | 6342.9 ±5.4 | 1.03 | — | — |
| raster 96px | SourceSerifVariable-Roman | 12575.6 ±154.8 | 11089.9 ±18.3 | 1.13 | — | — |
| HVAR item delta cached | RobotoFlex-Variable.ttf | 114.9 ±2.7 | — | — | — | — |
| HVAR item delta copied font | RobotoFlex-Variable.ttf | 782.3 ±8.2 | — | — | — | — |
| HVAR item delta different font | RobotoFlex-Variable.ttf | 787.5 ±11.8 | — | — | — | — |
| HVAR item delta cached | SourceSerifVariable-Roman.ttf | 50.7 ±0.8 | — | — | — | — |
| HVAR item delta copied font | SourceSerifVariable-Roman.ttf | 109.3 ±1.4 | — | — | — | — |
| HVAR item delta different font | SourceSerifVariable-Roman.ttf | 110.4 ±2.6 | — | — | — | — |
| MVAR item delta static default | SourceSerifVariable-Roman.ttf | 0.0 ±0.0 | — | — | — | — |
| HVAR item delta cached | AdobeVFPrototype.otf | 12.5 ±0.1 | — | — | — | — |
| HVAR item delta copied font | AdobeVFPrototype.otf | 25.9 ±0.0 | — | — | — | — |
| HVAR item delta different font | AdobeVFPrototype.otf | 28.8 ±2.4 | — | — | — | — |
| MVAR item delta static default | AdobeVFPrototype.otf | 0.1 ±0.0 | — | — | — | — |
| shaping en-thelittleprince.txt | Roboto-Regular | 38343.5 ±49.6 | — | — | 6387.7 ±13.2 | 6.00 |
| first shaping en-thelittleprince.txt | Roboto-Regular | 65.6 ±0.1 | — | — | 67.9 ±0.9 | 0.97 |
| shaping en-words.txt | Roboto-Regular | 47935.1 ±23.8 | — | — | 10718.6 ±18.4 | 4.47 |
| first shaping en-words.txt | Roboto-Regular | 37.2 ±0.0 | — | — | 55.2 ±0.2 | 0.67 |
| shaping react-dom.txt | SourceSerifVariable-Roman | 318898.1 ±542.7 | — | — | 87462.0 ±2336.5 | 3.65 |
| first shaping react-dom.txt | SourceSerifVariable-Roman | 18.0 ±0.0 | — | — | 15.5 ±0.0 | 1.16 |
| shaping hi-words.txt | NotoSansDevanagari-Regular | 56564.2 ±502.3 | — | — | 26976.3 ±1756.1 | 2.10 |
| first shaping hi-words.txt | NotoSansDevanagari-Regular | 58.3 ±2.7 | — | — | 43.3 ±3.0 | 1.35 |
| shaping fa-thelittleprince.txt | Amiri-Regular | 107001.9 ±1310.2 | — | — | 51216.1 ±2007.2 | 2.09 |
| first shaping fa-thelittleprince.txt | Amiri-Regular | 116.0 ±0.3 | — | — | 45.9 ±0.1 | 2.53 |
| shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 278764.8 ±11900.1 | — | — | 72928.5 ±52.6 | 3.82 |
| first shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 214.0 ±0.3 | — | — | 1701.2 ±5.6 | 0.13 |
| shaping fa-words.txt | NotoNastaliqUrdu-Regular | 300162.8 ±861.1 | — | — | 88898.4 ±148.3 | 3.38 |
| first shaping fa-words.txt | NotoNastaliqUrdu-Regular | 186.2 ±7.3 | — | — | 1754.7 ±4.1 | 0.11 |
| shaping fa-thelittleprince.txt | Gulzar-Regular | 3968426.5 ±14791.4 | — | — | 1086164.3 ±7188.4 | 3.65 |
| first shaping fa-thelittleprince.txt | Gulzar-Regular | 1573.8 ±8.9 | — | — | 1560.4 ±1.9 | 1.01 |
| shaping fa-words.txt | Gulzar-Regular | 2891773.6 ±33146.4 | — | — | 778132.6 ±1170.4 | 3.72 |
| first shaping fa-words.txt | Gulzar-Regular | 1023.6 ±1.2 | — | — | 1356.0 ±1.8 | 0.75 |
| shaping duployan.txt | NotoSansDuployan-Regular | 7217128.5 ±295660.4 | — | — | 1982872.4 ±13639.2 | 3.64 |
| first shaping duployan.txt | NotoSansDuployan-Regular | 24156.4 ±184.5 | — | — | 7777.7 ±60.4 | 3.11 |
| shaping ja-runs.txt | Mplus1p-Regular | 32536.0 ±1339.6 | — | — | 21558.2 ±301.5 | 1.51 |
| first shaping ja-runs.txt | Mplus1p-Regular | 16.9 ±0.4 | — | — | 16.8 ±0.2 | 1.01 |
| shaping ja-runs.txt TTB | Mplus1p-Regular | 45865.0 ±798.0 | — | — | 27055.2 ±598.1 | 1.70 |
| first shaping ja-runs.txt TTB | Mplus1p-Regular | 16.0 ±0.2 | — | — | 10.6 ±0.1 | 1.51 |
| shaping role-default-und | extra/arabic | 2.6 ±0.0 | — | — | 1.6 ±0.0 | 1.68 |
| first shaping role-default-und | extra/arabic | 36.1 ±0.8 | — | — | 21.4 ±0.4 | 1.69 |
| shaping role-default-und | extra/devanagari | 3.5 ±0.1 | — | — | 1.9 ±0.0 | 1.81 |
| first shaping role-default-und | extra/devanagari | 112.8 ±1.9 | — | — | 1140.5 ±20.1 | 0.10 |
| shaping role-default-und | extra/khmer | 1.6 ±0.0 | — | — | 1.1 ±0.0 | 1.49 |
| first shaping role-default-und | extra/khmer | 51.3 ±1.4 | — | — | 26.6 ±0.5 | 1.93 |
| shaping role-default-und | extra/myanmar | 4.4 ±0.1 | — | — | 2.1 ±0.1 | 2.14 |
| first shaping role-default-und | extra/myanmar | 126.5 ±2.7 | — | — | 69.0 ±1.7 | 1.84 |
| shaping role-default-und | extra/balinese | 20.3 ±0.2 | — | — | 7.5 ±0.3 | 2.70 |
| first shaping role-default-und | extra/balinese | 176.2 ±7.9 | — | — | 55.7 ±1.8 | 3.17 |
| shaping role-default-und | extra/hebrew | 2.8 ±0.0 | — | — | 1.5 ±0.1 | 1.78 |
| first shaping role-default-und | extra/hebrew | 16.1 ±0.2 | — | — | 12.7 ±0.4 | 1.27 |
| shaping role-default-und | extra/source-serif | 2.6 ±0.1 | — | — | 0.8 ±0.0 | 3.11 |
| first shaping role-default-und | extra/source-serif | 43.5 ±1.2 | — | — | 25.8 ±0.8 | 1.69 |
| shaping role-default-und TTB | extra/source-han | 0.7 ±0.0 | — | — | 0.5 ±0.0 | 1.45 |
| first shaping role-default-und TTB | extra/source-han | 94.7 ±3.2 | — | — | 37.9 ±1.2 | 2.50 |
| shaping role-default-und | extra/amstelvar | 1.0 ±0.0 | — | — | 0.5 ±0.0 | 1.80 |
| first shaping role-default-und | extra/amstelvar | 4.7 ±0.2 | — | — | 12.2 ±0.6 | 0.38 |
| shaping react-dom.txt wght=500 | SourceSerifVariable-Roman | 449782.2 ±8588.9 | — | — | 112196.8 ±1581.5 | 4.01 |
| subset (42 glyphs, retain-gids) | Roboto-Regular | 337.5 ±16.6 | — | — | 177.6 ±7.9 | 1.90 |
| subset (2322 characters) | Roboto-Regular | 432.3 ±8.3 | — | — | 174.5 ±9.6 | 2.48 |
| subset prepared (42 glyphs, retain-gids) | Roboto-Regular | 195.9 ±5.0 | — | — | 105.5 ±2.3 | 1.86 |
| subset prepared (2322 characters) | Roboto-Regular | 355.0 ±9.2 | — | — | 124.5 ±3.0 | 2.85 |
| preprocess | Roboto-Regular | 285.2 ±7.7 | — | — | 867.2 ±12.3 | 0.33 |
| subset (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 33531.6 ±746.4 | — | — | 18825.0 ±665.6 | 1.78 |
| subset (2322 characters) | SourceHanSans-Regular_subset | 32067.7 ±575.1 | — | — | 18353.6 ±480.4 | 1.75 |
| subset prepared (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 11937.1 ±662.3 | — | — | 6841.3 ±427.5 | 1.74 |
| subset prepared (2322 characters) | SourceHanSans-Regular_subset | 11416.3 ±922.2 | — | — | 6193.6 ±246.0 | 1.84 |
| preprocess | SourceHanSans-Regular_subset | 69628.8 ±1210.2 | — | — | 65860.2 ±1552.1 | 1.06 |
| subset (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 125.7 ±5.4 | — | — | 184.0 ±7.5 | 0.68 |
| subset (2322 characters) | NotoNastaliqUrdu-Bold | 242.2 ±6.5 | — | — | 183.8 ±6.2 | 1.32 |
| subset prepared (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 96.7 ±4.3 | — | — | 67.7 ±1.3 | 1.43 |
| subset prepared (2322 characters) | NotoNastaliqUrdu-Bold | 216.3 ±5.8 | — | — | 87.1 ±2.3 | 2.48 |
| preprocess | NotoNastaliqUrdu-Bold | 71.0 ±2.7 | — | — | 17907.6 ±256.8 | 0.00 |
| subset unicode range 10 | Roboto-Regular.ttf | 71.2 ±1.6 | — | — | 44.0 ±1.0 | 1.62 |
| subset unicode range 10, retain-gids | Roboto-Regular.ttf | 70.2 ±1.7 | — | — | 44.6 ±1.2 | 1.57 |
| subset unicode range 64 | Roboto-Regular.ttf | 188.6 ±9.7 | — | — | 101.4 ±2.3 | 1.86 |
| subset unicode range 64, retain-gids | Roboto-Regular.ttf | 209.3 ±7.8 | — | — | 111.1 ±5.4 | 1.88 |
| subset unicode range 512 | Roboto-Regular.ttf | 1008.5 ±24.2 | — | — | 505.0 ±12.0 | 2.00 |
| subset unicode range 512, retain-gids | Roboto-Regular.ttf | 1010.4 ±27.1 | — | — | 523.8 ±17.8 | 1.93 |
| subset unicode range 1000 | Roboto-Regular.ttf | 1432.1 ±28.7 | — | — | 724.1 ±35.6 | 1.98 |
| subset unicode range 1000, retain-gids | Roboto-Regular.ttf | 1499.7 ±38.6 | — | — | 716.5 ±15.3 | 2.09 |
| subset unicode range 10 | Amiri-Regular.ttf | 158.8 ±5.5 | — | — | 78.5 ±2.2 | 2.02 |
| subset unicode range 10, retain-gids | Amiri-Regular.ttf | 145.3 ±1.0 | — | — | 89.2 ±2.0 | 1.63 |
| subset unicode range 64 | Amiri-Regular.ttf | 315.2 ±7.2 | — | — | 155.5 ±6.0 | 2.03 |
| subset unicode range 64, retain-gids | Amiri-Regular.ttf | 451.0 ±13.2 | — | — | 217.7 ±5.4 | 2.07 |
| subset unicode range 512 | Amiri-Regular.ttf | 5056.9 ±248.7 | — | — | 3069.2 ±156.5 | 1.65 |
| subset unicode range 512, retain-gids | Amiri-Regular.ttf | 4746.3 ±60.0 | — | — | 2932.1 ±35.4 | 1.62 |
| subset unicode range 4096 | Amiri-Regular.ttf | 8631.7 ±191.7 | — | — | 4709.8 ±170.0 | 1.83 |
| subset unicode range 4096, retain-gids | Amiri-Regular.ttf | 8506.3 ±241.8 | — | — | 4758.5 ±205.1 | 1.79 |
| subset unicode range 10 | NotoNastaliqUrdu-Regular.ttf | 83.2 ±1.2 | — | — | 61.2 ±1.2 | 1.36 |
| subset unicode range 10, retain-gids | NotoNastaliqUrdu-Regular.ttf | 103.2 ±4.2 | — | — | 72.5 ±1.9 | 1.42 |
| subset unicode range 64 | NotoNastaliqUrdu-Regular.ttf | 28342.1 ±1438.0 | — | — | 2898.0 ±59.8 | 9.78 |
| subset unicode range 64, retain-gids | NotoNastaliqUrdu-Regular.ttf | 28938.7 ±860.1 | — | — | 2692.1 ±213.7 | 10.75 |
| subset unicode range 512 | NotoNastaliqUrdu-Regular.ttf | 92018.7 ±4606.8 | — | — | 39980.6 ±1412.7 | 2.30 |
| subset unicode range 512, retain-gids | NotoNastaliqUrdu-Regular.ttf | 81798.6 ±303.9 | — | — | 34884.0 ±1263.5 | 2.34 |
| subset unicode range 1400 | NotoNastaliqUrdu-Regular.ttf | 82074.3 ±905.8 | — | — | 32370.4 ±23.9 | 2.54 |
| subset unicode range 1400, retain-gids | NotoNastaliqUrdu-Regular.ttf | 90327.0 ±3437.3 | — | — | 35526.1 ±2241.6 | 2.54 |
| subset unicode range 10 | NotoSansDevanagari-Regular.ttf | 77.7 ±4.8 | — | — | 55.9 ±0.7 | 1.39 |
| subset unicode range 10, retain-gids | NotoSansDevanagari-Regular.ttf | 104.3 ±2.6 | — | — | 66.3 ±7.1 | 1.57 |
| subset unicode range 64 | NotoSansDevanagari-Regular.ttf | 189.6 ±1.0 | — | — | 117.6 ±1.6 | 1.61 |
| subset unicode range 64, retain-gids | NotoSansDevanagari-Regular.ttf | 205.5 ±0.7 | — | — | 130.5 ±7.3 | 1.57 |
| subset unicode range 512 | NotoSansDevanagari-Regular.ttf | 3640.1 ±8.5 | — | — | 1977.4 ±50.5 | 1.84 |
| subset unicode range 512, retain-gids | NotoSansDevanagari-Regular.ttf | 4503.6 ±91.5 | — | — | 2160.9 ±56.8 | 2.08 |
| subset unicode range 1000 | NotoSansDevanagari-Regular.ttf | 3825.2 ±85.1 | — | — | 1835.2 ±23.6 | 2.08 |
| subset unicode range 1000, retain-gids | NotoSansDevanagari-Regular.ttf | 4115.5 ±256.2 | — | — | 1787.8 ±54.1 | 2.30 |
| subset unicode range 10 | Mplus1p-Regular.ttf | 60.3 ±1.8 | — | — | 39.7 ±1.3 | 1.52 |
| subset unicode range 10, retain-gids | Mplus1p-Regular.ttf | 63.9 ±2.8 | — | — | 36.5 ±0.4 | 1.75 |
| subset unicode range 64 | Mplus1p-Regular.ttf | 196.2 ±5.0 | — | — | 102.4 ±3.7 | 1.91 |
| subset unicode range 64, retain-gids | Mplus1p-Regular.ttf | 174.3 ±8.3 | — | — | 99.3 ±2.6 | 1.76 |
| subset unicode range 512 | Mplus1p-Regular.ttf | 619.1 ±7.6 | — | — | 301.9 ±4.0 | 2.05 |
| subset unicode range 512, retain-gids | Mplus1p-Regular.ttf | 842.8 ±11.4 | — | — | 411.7 ±3.1 | 2.05 |
| subset unicode range 4096 | Mplus1p-Regular.ttf | 4808.7 ±81.8 | — | — | 2025.8 ±42.3 | 2.37 |
| subset unicode range 4096, retain-gids | Mplus1p-Regular.ttf | 4771.7 ±68.2 | — | — | 2095.7 ±19.2 | 2.28 |
| subset unicode range 10000 | Mplus1p-Regular.ttf | 10250.7 ±72.6 | — | — | 4501.5 ±54.9 | 2.28 |
| subset unicode range 10000, retain-gids | Mplus1p-Regular.ttf | 10373.8 ±94.4 | — | — | 4516.1 ±103.4 | 2.30 |
| subset unicode range 10 | SourceHanSans-Regular_subset.otf | 137.5 ±2.0 | — | — | 58.7 ±0.8 | 2.34 |
| subset unicode range 10, retain-gids | SourceHanSans-Regular_subset.otf | 961.0 ±30.4 | — | — | 306.1 ±3.3 | 3.14 |
| subset unicode range 64 | SourceHanSans-Regular_subset.otf | 295.4 ±6.2 | — | — | 129.3 ±8.0 | 2.28 |
| subset unicode range 64, retain-gids | SourceHanSans-Regular_subset.otf | 1210.0 ±51.3 | — | — | 407.3 ±11.2 | 2.97 |
| subset unicode range 512 | SourceHanSans-Regular_subset.otf | 1643.0 ±57.5 | — | — | 883.7 ±20.9 | 1.86 |
| subset unicode range 512, retain-gids | SourceHanSans-Regular_subset.otf | 2599.5 ±136.7 | — | — | 1137.7 ±21.3 | 2.28 |
| subset unicode range 4096 | SourceHanSans-Regular_subset.otf | 23618.6 ±1023.1 | — | — | 12215.6 ±397.1 | 1.93 |
| subset unicode range 4096, retain-gids | SourceHanSans-Regular_subset.otf | 23468.6 ±784.6 | — | — | 11347.1 ±525.0 | 2.07 |
| subset unicode range 10000 | SourceHanSans-Regular_subset.otf | 28073.1 ±1304.9 | — | — | 15354.6 ±468.3 | 1.83 |
| subset unicode range 10000, retain-gids | SourceHanSans-Regular_subset.otf | 30327.4 ±1058.4 | — | — | 14540.4 ±382.0 | 2.09 |
| subset unicode range 10 | SourceSansPro-Regular.otf | 118.6 ±2.4 | — | — | 62.7 ±1.3 | 1.89 |
| subset unicode range 10, retain-gids | SourceSansPro-Regular.otf | 451.9 ±18.7 | — | — | 150.4 ±4.5 | 3.01 |
| subset unicode range 64 | SourceSansPro-Regular.otf | 303.3 ±12.0 | — | — | 157.9 ±5.2 | 1.92 |
| subset unicode range 64, retain-gids | SourceSansPro-Regular.otf | 681.2 ±33.5 | — | — | 250.1 ±7.6 | 2.72 |
| subset unicode range 512 | SourceSansPro-Regular.otf | 1511.1 ±38.5 | — | — | 725.8 ±25.1 | 2.08 |
| subset unicode range 512, retain-gids | SourceSansPro-Regular.otf | 1919.6 ±136.9 | — | — | 848.6 ±34.4 | 2.26 |
| subset unicode range 2000 | SourceSansPro-Regular.otf | 3300.3 ±114.4 | — | — | 1541.3 ±64.4 | 2.14 |
| subset unicode range 2000, retain-gids | SourceSansPro-Regular.otf | 3417.7 ±92.0 | — | — | 1601.6 ±57.2 | 2.13 |
