# baseline-before-adr0127-0131 の計測（CI、linux-x64、2026-12-05）

[ADR 0080](../adr/0080-ci-benchmark-records.md) のワークフローで取った記録である。
時間は1回あたりの中央値（±中央絶対偏差）、単位はマイクロ秒で、比が1未満なら sofel が速い。

## 環境

| 項目 | 値 |
| --- | --- |
| ランナーのイメージと版 | ubuntu26 20261129.15.1 |
| OS の名前と版 | Ubuntu 26.04.1 LTS |
| CPU の名前 | AMD EPYC 7763 64-Core Processor |
| 論理 CPU の数 | 4 |
| メモリ | 16366632 kB |
| 計測の直前の負荷平均 |  04:56:02 up 6 min,  0 users,  load average: 3.99, 2.14, 0.92 |
| Rust の版 | rustc 1.99.1 (58cf8f9c3 2026-10-13) |
| C と C++ のコンパイラの版 | cc: cc (Ubuntu 15.2.0-16ubuntu1) 15.2.0; c++: c++ (Ubuntu 15.2.0-16ubuntu1) 15.2.0 |
| wasmtime の版 | wasmtime 51.0.1 (af889753a 2026-12-04) |
| wasi-sdk の版 | wasi-sdk-34 |
| FreeType と HarfBuzz の版 | harfbuzz 3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372, freetype 37515cf56ba3349656049edbed89ffc6f6466f2d |
| sofel のコミット | ecac0559a7eed35d2bb5b247a3ea40c65e3a090e |
| 実行の URL | https://github.com/tett23/sofel/actions/runs/47480778658 |

## ネイティブ

| 項目 | フォント | sofel (µs) | FreeType (µs) | sofel ÷ FreeType | HarfBuzz (µs) | sofel ÷ HarfBuzz |
|---|---|---:|---:|---:|---:|---:|
| location wght=500 | RobotoFlex-Variable | 21.9 ±0.0 | 0.0 ±0.0 | 1237.08 | 0.4 ±0.0 | 51.01 |
| box wght=500 | RobotoFlex-Variable | 6230.4 ±12.0 | — | — | 1931.6 ±3.4 | 3.23 |
| location with reference queries wght=499/500 | RobotoFlex-Variable | 20.1 ±0.2 | 1.8 ±0.0 | 10.91 | 3.0 ±0.0 | 6.80 |
| advance wght=500 | RobotoFlex-Variable | 163.1 ±0.2 | 65.0 ±0.0 | 2.51 | 81.4 ±0.2 | 2.00 |
| outline unscaled wght=500 | RobotoFlex-Variable | 5642.6 ±13.0 | 1525.8 ±3.5 | 3.70 | 1244.6 ±1.7 | 4.53 |
| outline 48px wght=500 | RobotoFlex-Variable | 5730.5 ±2.1 | 1631.1 ±1.8 | 3.51 | 1246.9 ±3.3 | 4.60 |
| raster 24px wght=500 | RobotoFlex-Variable | 14487.3 ±17.3 | 9650.3 ±7.8 | 1.50 | — | — |
| location wght=500 | SourceSerifVariable-Roman | 1.3 ±0.0 | 0.0 ±0.0 | 120.17 | 0.1 ±0.0 | 15.54 |
| box wght=500 | SourceSerifVariable-Roman | 4084.7 ±11.3 | — | — | 1228.7 ±1.0 | 3.32 |
| location with reference queries wght=499/500 | SourceSerifVariable-Roman | 1.3 ±0.0 | 0.8 ±0.0 | 1.56 | 1.5 ±0.0 | 0.82 |
| advance wght=500 | SourceSerifVariable-Roman | 118.3 ±0.3 | 43.3 ±0.1 | 2.73 | 56.0 ±0.1 | 2.11 |
| outline unscaled wght=500 | SourceSerifVariable-Roman | 4265.7 ±10.2 | 2066.5 ±2.1 | 2.06 | 1382.8 ±2.1 | 3.08 |
| outline 48px wght=500 | SourceSerifVariable-Roman | 4555.1 ±10.4 | 2297.2 ±2.7 | 1.98 | 1384.1 ±1.8 | 3.29 |
| raster 24px wght=500 | SourceSerifVariable-Roman | 8417.6 ±6.4 | 6329.6 ±4.5 | 1.33 | — | — |
| location wght=500 | AdobeVFPrototype | 17.9 ±0.0 | 0.0 ±0.0 | 1605.13 | 0.1 ±0.0 | 163.29 |
| box wght=500 | AdobeVFPrototype | 1594.4 ±7.4 | — | — | 1598.6 ±2.4 | 1.00 |
| location with reference queries wght=499/500 | AdobeVFPrototype | 18.1 ±0.0 | 6.9 ±0.0 | 2.61 | 4.9 ±0.0 | 3.66 |
| advance wght=500 | AdobeVFPrototype | 25.7 ±0.0 | 9.9 ±0.0 | 2.59 | 7.6 ±0.0 | 3.39 |
| outline unscaled wght=500 | AdobeVFPrototype | 5339.1 ±4.9 | 1805.7 ±3.3 | 2.96 | 1510.3 ±2.4 | 3.54 |
| outline 48px wght=500 | AdobeVFPrototype | 5362.7 ±5.0 | 1851.6 ±1.7 | 2.90 | 1501.6 ±1.9 | 3.57 |
| raster 24px wght=500 | AdobeVFPrototype | 6237.3 ±7.8 | 2753.9 ±5.9 | 2.26 | — | — |
| Unicode properties (1682970 characters) | perf/texts | 15120.4 ±28.9 | — | — | 18350.3 ±21.0 | 0.82 |
| cmap | extra/arabic | 0.2 ±0.0 | 0.1 ±0.0 | 1.13 | 0.2 ±0.0 | 0.99 |
| advance | extra/arabic | 0.1 ±0.0 | 2.6 ±0.0 | 0.05 | 1.1 ±0.0 | 0.12 |
| outline unscaled sampled | extra/arabic | 77.9 ±0.1 | 61.9 ±0.1 | 1.26 | — | — |
| cmap | extra/devanagari | 0.2 ±0.0 | 0.1 ±0.0 | 1.19 | 0.2 ±0.0 | 0.99 |
| advance | extra/devanagari | 0.1 ±0.0 | 2.6 ±0.0 | 0.05 | 1.1 ±0.0 | 0.12 |
| outline unscaled sampled | extra/devanagari | 88.1 ±0.2 | 69.2 ±0.2 | 1.27 | — | — |
| cmap | extra/khmer | 0.2 ±0.0 | 0.1 ±0.0 | 1.19 | 0.1 ±0.0 | 1.18 |
| advance | extra/khmer | 0.1 ±0.0 | 2.6 ±0.0 | 0.05 | 1.1 ±0.0 | 0.12 |
| outline unscaled sampled | extra/khmer | 80.5 ±0.1 | 62.3 ±0.2 | 1.29 | — | — |
| cmap | extra/myanmar | 0.2 ±0.0 | 0.1 ±0.0 | 1.15 | 0.1 ±0.0 | 1.19 |
| advance | extra/myanmar | 0.1 ±0.0 | 2.6 ±0.0 | 0.05 | 1.1 ±0.0 | 0.12 |
| outline unscaled sampled | extra/myanmar | 95.4 ±0.1 | 75.0 ±0.1 | 1.27 | — | — |
| cmap | extra/balinese | 0.2 ±0.0 | 0.1 ±0.0 | 1.18 | 0.1 ±0.0 | 1.15 |
| advance | extra/balinese | 0.1 ±0.0 | 2.6 ±0.0 | 0.05 | 1.1 ±0.0 | 0.12 |
| outline unscaled sampled | extra/balinese | 124.2 ±0.2 | 93.5 ±0.2 | 1.33 | — | — |
| cmap | extra/hebrew | 0.2 ±0.0 | 0.1 ±0.0 | 1.16 | 0.1 ±0.0 | 1.16 |
| advance | extra/hebrew | 0.1 ±0.0 | 2.6 ±0.0 | 0.05 | 1.1 ±0.0 | 0.12 |
| outline unscaled sampled | extra/hebrew | 52.7 ±0.1 | 48.1 ±0.1 | 1.10 | — | — |
| cmap | extra/source-serif | 0.2 ±0.0 | 0.2 ±0.0 | 1.09 | 0.2 ±0.0 | 1.02 |
| advance | extra/source-serif | 0.1 ±0.0 | 2.4 ±0.0 | 0.05 | 1.1 ±0.0 | 0.12 |
| outline unscaled sampled | extra/source-serif | 3383.4 ±4.7 | 1090.7 ±1.3 | 3.10 | — | — |
| cmap | extra/stix-math | 0.2 ±0.0 | 0.2 ±0.0 | 1.16 | 0.2 ±0.0 | 0.89 |
| advance | extra/stix-math | 0.1 ±0.0 | 2.4 ±0.0 | 0.05 | 1.1 ±0.0 | 0.12 |
| outline unscaled sampled | extra/stix-math | 351.4 ±0.8 | 479.3 ±0.9 | 0.73 | — | — |
| MATH constants | extra/stix-math | 0.1 ±0.0 | — | — | 0.4 ±0.0 | 0.36 |
| cmap | extra/source-han | 0.2 ±0.0 | 0.2 ±0.0 | 1.10 | 0.2 ±0.0 | 1.13 |
| advance | extra/source-han | 0.1 ±0.0 | 2.4 ±0.0 | 0.05 | 1.1 ±0.0 | 0.12 |
| outline unscaled sampled | extra/source-han | 373.8 ±1.3 | 288.4 ±0.8 | 1.30 | — | — |
| vertical advance | extra/source-han | 1.0 ±0.0 | — | — | 1.2 ±0.0 | 0.86 |
| cmap | extra/amstelvar | 0.2 ±0.0 | 0.1 ±0.0 | 1.11 | 0.2 ±0.0 | 0.97 |
| advance | extra/amstelvar | 0.1 ±0.0 | 2.6 ±0.0 | 0.05 | 1.2 ±0.0 | 0.11 |
| outline unscaled sampled | extra/amstelvar | 96.5 ±0.1 | 86.9 ±0.2 | 1.11 | — | — |
| cmap | extra/color-cff | 0.1 ±0.0 | 0.1 ±0.0 | 1.49 | 0.1 ±0.0 | 1.23 |
| advance | extra/color-cff | 0.0 ±0.0 | 0.6 ±0.0 | 0.05 | 0.3 ±0.0 | 0.12 |
| outline unscaled sampled | extra/color-cff | 19.0 ±0.0 | 15.7 ±0.0 | 1.21 | — | — |
| cmap | extra/color-sbix | 0.1 ±0.0 | 0.1 ±0.0 | 1.52 | 0.1 ±0.0 | 1.23 |
| advance | extra/color-sbix | 0.0 ±0.0 | 0.6 ±0.0 | 0.05 | 0.2 ±0.0 | 0.12 |
| outline unscaled sampled | extra/color-sbix | 1.9 ±0.0 | 2.7 ±0.0 | 0.69 | — | — |
| cmap | extra/color-svg | 0.1 ±0.0 | 0.1 ±0.0 | 1.49 | 0.1 ±0.0 | 1.23 |
| advance | extra/color-svg | 0.0 ±0.0 | 0.6 ±0.0 | 0.05 | 0.2 ±0.0 | 0.12 |
| outline unscaled sampled | extra/color-svg | 1.9 ±0.0 | 2.9 ±0.0 | 0.65 | — | — |
| outline unscaled | SourceSansPro-Regular | 5801.6 ±12.8 | 5648.1 ±7.0 | 1.03 | 2043.9 ±3.4 | 2.84 |
| outline 48px | SourceSansPro-Regular | 5850.3 ±6.9 | 5818.3 ±9.5 | 1.01 | 2061.8 ±3.3 | 2.84 |
| autohint 16px normal | SourceSansPro-Regular | 14583.3 ±31.7 | 12151.9 ±15.0 | 1.20 | — | — |
| autohint 16px light | SourceSansPro-Regular | 13535.2 ±22.6 | 10923.8 ±13.6 | 1.24 | — | — |
| raster 12px | SourceSansPro-Regular | 8704.1 ±15.4 | 8429.0 ±27.7 | 1.03 | — | — |
| raster 24px | SourceSansPro-Regular | 10247.2 ±17.0 | 9516.5 ±24.8 | 1.08 | — | — |
| raster 48px | SourceSansPro-Regular | 13723.5 ±32.6 | 12516.4 ±33.7 | 1.10 | — | — |
| raster 96px | SourceSansPro-Regular | 21283.8 ±36.7 | 17799.9 ±36.0 | 1.20 | — | — |
| open (FreeType) | SourceSansPro-Regular | 10.2 ±0.0 | 28.8 ±0.1 | 0.35 | — | — |
| glyph extents | SourceSansPro-Regular | 2156.1 ±2.1 | — | — | 2100.9 ±5.3 | 1.03 |
| open (HarfBuzz) | SourceSansPro-Regular | 1.7 ±0.0 | — | — | 2.8 ±0.0 | 0.59 |
| glyph names | SourceSansPro-Regular | 39.5 ±0.1 | — | — | 184.5 ±0.2 | 0.21 |
| glyph from name | SourceSansPro-Regular | 988.9 ±0.7 | — | — | 408.8 ±0.5 | 2.42 |
| outline unscaled | NotoSerifMyanmar-Regular | 2709.0 ±3.0 | 2427.8 ±3.5 | 1.12 | 1131.8 ±7.4 | 2.39 |
| outline 48px | NotoSerifMyanmar-Regular | 2763.7 ±3.4 | 2550.1 ±2.6 | 1.08 | 1118.9 ±9.5 | 2.47 |
| autohint 16px normal | NotoSerifMyanmar-Regular | 7765.1 ±9.6 | 6495.4 ±19.9 | 1.20 | — | — |
| autohint 16px light | NotoSerifMyanmar-Regular | 7291.1 ±13.8 | 6069.5 ±13.6 | 1.20 | — | — |
| raster 12px | NotoSerifMyanmar-Regular | 4637.8 ±6.5 | 4283.2 ±7.2 | 1.08 | — | — |
| raster 24px | NotoSerifMyanmar-Regular | 5772.0 ±7.6 | 5424.1 ±5.6 | 1.06 | — | — |
| raster 48px | NotoSerifMyanmar-Regular | 8411.7 ±10.2 | 8080.9 ±11.6 | 1.04 | — | — |
| raster 96px | NotoSerifMyanmar-Regular | 14424.9 ±19.6 | 12941.2 ±21.8 | 1.11 | — | — |
| open (FreeType) | NotoSerifMyanmar-Regular | 5.6 ±0.0 | 15.1 ±0.0 | 0.37 | — | — |
| glyph extents | NotoSerifMyanmar-Regular | 1188.1 ±2.8 | — | — | 1213.8 ±2.4 | 0.98 |
| open (HarfBuzz) | NotoSerifMyanmar-Regular | 1.2 ±0.0 | — | — | 2.5 ±0.0 | 0.47 |
| glyph names | NotoSerifMyanmar-Regular | 16.2 ±0.0 | — | — | 16.8 ±0.0 | 0.96 |
| glyph from name | NotoSerifMyanmar-Regular | 187.1 ±0.4 | — | — | 52.9 ±0.1 | 3.54 |
| outline unscaled | AdobeVFPrototype | 5369.6 ±6.7 | 1803.4 ±2.8 | 2.98 | 1440.8 ±4.0 | 3.73 |
| outline 48px | AdobeVFPrototype | 5375.9 ±6.2 | 1845.3 ±2.9 | 2.91 | 1444.7 ±6.0 | 3.72 |
| autohint 16px normal | AdobeVFPrototype | 7008.9 ±12.8 | 3103.0 ±8.6 | 2.26 | — | — |
| autohint 16px light | AdobeVFPrototype | 6622.1 ±14.0 | 2775.9 ±7.3 | 2.39 | — | — |
| raster 12px | AdobeVFPrototype | 5923.8 ±5.7 | 2382.7 ±4.6 | 2.49 | — | — |
| raster 24px | AdobeVFPrototype | 6251.8 ±8.3 | 2725.0 ±4.7 | 2.29 | — | — |
| raster 48px | AdobeVFPrototype | 6912.0 ±7.2 | 3412.5 ±17.6 | 2.03 | — | — |
| raster 96px | AdobeVFPrototype | 8328.2 ±11.2 | 4620.3 ±6.3 | 1.80 | — | — |
| open (FreeType) | AdobeVFPrototype | 7.9 ±0.0 | 14.2 ±0.1 | 0.56 | — | — |
| glyph extents | AdobeVFPrototype | 1427.0 ±2.6 | — | — | 1534.3 ±3.1 | 0.93 |
| open (HarfBuzz) | AdobeVFPrototype | 2.6 ±0.0 | — | — | 3.2 ±0.0 | 0.79 |
| outline unscaled | SourceHanSans-Regular_subset | 66740.1 ±117.3 | 72455.9 ±113.5 | 0.92 | 25711.6 ±74.7 | 2.60 |
| outline 48px | SourceHanSans-Regular_subset | 67590.1 ±74.9 | 74765.4 ±85.4 | 0.90 | 25746.7 ±33.5 | 2.63 |
| autohint 16px normal | SourceHanSans-Regular_subset | 218145.9 ±278.0 | 203609.0 ±382.6 | 1.07 | — | — |
| autohint 16px light | SourceHanSans-Regular_subset | 216118.1 ±280.3 | 203459.4 ±346.6 | 1.06 | — | — |
| raster 12px | SourceHanSans-Regular_subset | 102496.6 ±226.9 | 110961.1 ±81.2 | 0.92 | — | — |
| raster 24px | SourceHanSans-Regular_subset | 126492.5 ±178.9 | 137247.3 ±206.6 | 0.92 | — | — |
| raster 48px | SourceHanSans-Regular_subset | 175037.7 ±125.8 | 184836.1 ±149.7 | 0.95 | — | — |
| raster 96px | SourceHanSans-Regular_subset | 288067.5 ±335.2 | 276001.4 ±129.3 | 1.04 | — | — |
| cid | SourceHanSans-Regular_subset | 220.1 ±0.2 | 468.3 ±0.4 | 0.47 | — | — |
| cid (no index) | SourceHanSans-Regular_subset | 205054.3 ±395.1 | 442.3 ±0.3 | 463.61 | — | — |
| open (FreeType) | SourceHanSans-Regular_subset | 67.5 ±0.1 | 112.9 ±0.3 | 0.60 | — | — |
| glyph extents | SourceHanSans-Regular_subset | 29619.4 ±37.6 | — | — | 26543.6 ±51.9 | 1.12 |
| open (HarfBuzz) | SourceHanSans-Regular_subset | 8.2 ±0.0 | — | — | 8.0 ±0.0 | 1.02 |
| glyph color format | extra/color-cff | 2.4 ±0.0 | — | — | 0.4 ±0.0 | 5.92 |
| COLRv1 paint | extra/color-cff | 5.6 ±0.0 | 1.1 ±0.0 | 5.29 | 2.3 ±0.0 | 2.46 |
| COLRv1 recording | extra/color-cff | 6.0 ±0.0 | — | — | — | — |
| color glyph extents | extra/color-cff | 12.9 ±0.0 | — | — | 4.3 ±0.0 | 3.01 |
| glyph color format | extra/color-sbix | 2.0 ±0.0 | — | — | 0.3 ±0.0 | 6.19 |
| bitmap data 16 ppem | extra/color-sbix | 4.8 ±0.0 | — | — | 3.6 ±0.0 | 1.34 |
| bitmap data 109 ppem | extra/color-sbix | 4.8 ±0.0 | — | — | 3.6 ±0.0 | 1.34 |
| bitmap data 136 ppem | extra/color-sbix | 4.9 ±0.0 | — | — | 4.1 ±0.0 | 1.19 |
| bitmap data 0 ppem | extra/color-sbix | 4.9 ±0.0 | — | — | 4.0 ±0.0 | 1.24 |
| color glyph extents | extra/color-sbix | 2.8 ±0.0 | — | — | 2.1 ±0.0 | 1.36 |
| glyph color format | extra/color-svg | 1.5 ±0.0 | — | — | 0.3 ±0.0 | 4.44 |
| SVG documents | extra/color-svg | 1.0 ±0.0 | — | — | 0.5 ±0.0 | 2.17 |
| color glyph extents | extra/color-svg | 2.0 ±0.0 | — | — | 0.9 ±0.0 | 2.18 |
| glyph color format | TwemojiMozilla.subset | 0.6 ±0.0 | — | — | 0.1 ±0.0 | 6.95 |
| COLRv0 layers | TwemojiMozilla.subset | 0.3 ±0.0 | 0.1 ±0.0 | 4.00 | 0.1 ±0.0 | 2.14 |
| COLRv0 raster 12px | TwemojiMozilla.subset | 36.5 ±0.1 | 21.3 ±0.0 | 1.72 | — | — |
| COLRv0 raster 24px | TwemojiMozilla.subset | 53.3 ±0.1 | 33.2 ±0.1 | 1.61 | — | — |
| COLRv0 raster 48px | TwemojiMozilla.subset | 111.0 ±0.2 | 72.3 ±0.1 | 1.54 | — | — |
| COLRv0 paint | TwemojiMozilla.subset | 0.8 ±0.0 | — | — | 0.3 ±0.0 | 3.04 |
| color glyph extents | TwemojiMozilla.subset | 7.1 ±0.0 | — | — | 3.6 ±0.0 | 1.99 |
| glyph color format | test_glyphs-glyf_colr_1 | 17.2 ±0.0 | — | — | 4.4 ±0.0 | 3.95 |
| COLRv0 layers | test_glyphs-glyf_colr_1 | 8.3 ±0.0 | 1.6 ±0.0 | 5.13 | 3.6 ±0.0 | 2.28 |
| COLRv0 raster 12px | test_glyphs-glyf_colr_1 | 169.8 ±0.3 | 141.9 ±1.1 | 1.20 | — | — |
| COLRv0 raster 24px | test_glyphs-glyf_colr_1 | 241.5 ±0.2 | 224.3 ±1.5 | 1.08 | — | — |
| COLRv0 raster 48px | test_glyphs-glyf_colr_1 | 433.0 ±0.6 | 484.5 ±1.2 | 0.89 | — | — |
| COLRv1 paint | test_glyphs-glyf_colr_1 | 74.3 ±0.2 | 19.4 ±0.1 | 3.84 | 34.0 ±0.0 | 2.18 |
| COLRv1 recording | test_glyphs-glyf_colr_1 | 79.4 ±0.2 | — | — | — | — |
| color glyph extents | test_glyphs-glyf_colr_1 | 75.8 ±0.1 | — | — | 39.6 ±0.0 | 1.91 |
| glyph color format | noto_handwriting-glyf_colr_1 | 1.9 ±0.0 | — | — | 0.3 ±0.0 | 6.07 |
| COLRv1 paint | noto_handwriting-glyf_colr_1 | 8.2 ±0.0 | 2.5 ±0.0 | 3.26 | 3.6 ±0.0 | 2.28 |
| COLRv1 recording | noto_handwriting-glyf_colr_1 | 8.8 ±0.0 | — | — | — | — |
| color glyph extents | noto_handwriting-glyf_colr_1 | 9.1 ±0.0 | — | — | 1.8 ±0.0 | 5.12 |
| glyph color format | NotoColorEmoji.subset | 1.9 ±0.0 | — | — | 0.1 ±0.0 | 26.05 |
| bitmap data 16 ppem | NotoColorEmoji.subset | 1.7 ±0.0 | — | — | 0.8 ±0.0 | 2.06 |
| bitmap data 109 ppem | NotoColorEmoji.subset | 1.7 ±0.0 | — | — | 0.8 ±0.0 | 2.09 |
| bitmap data 136 ppem | NotoColorEmoji.subset | 2.1 ±0.0 | — | — | 0.9 ±0.0 | 2.23 |
| bitmap data 0 ppem | NotoColorEmoji.subset | 2.1 ±0.0 | — | — | 0.9 ±0.0 | 2.25 |
| color glyph extents | NotoColorEmoji.subset | 0.9 ±0.0 | — | — | 0.6 ±0.0 | 1.38 |
| glyph color format | noto_handwriting-sbix | 1.0 ±0.0 | — | — | 0.2 ±0.0 | 6.73 |
| bitmap data 16 ppem | noto_handwriting-sbix | 2.6 ±0.0 | — | — | 1.8 ±0.0 | 1.45 |
| bitmap data 109 ppem | noto_handwriting-sbix | 2.6 ±0.0 | — | — | 1.8 ±0.0 | 1.46 |
| bitmap data 136 ppem | noto_handwriting-sbix | 2.6 ±0.0 | — | — | 2.0 ±0.0 | 1.33 |
| bitmap data 0 ppem | noto_handwriting-sbix | 2.6 ±0.0 | — | — | 2.0 ±0.0 | 1.32 |
| color glyph extents | noto_handwriting-sbix | 1.4 ±0.0 | — | — | 1.0 ±0.0 | 1.34 |
| glyph color format | chromacheck-svg | 0.1 ±0.0 | — | — | 0.0 ±0.0 | 4.01 |
| SVG documents | chromacheck-svg | 0.1 ±0.0 | — | — | 0.0 ±0.0 | 2.18 |
| color glyph extents | chromacheck-svg | 0.3 ±0.0 | — | — | 0.1 ±0.0 | 2.24 |
| bitmap pixels 16 ppem | EBDT (built, 200 glyphs) | 93.1 ±0.1 | 60.9 ±0.2 | 1.53 | — | — |
| cmap | Roboto-Regular | 4127.1 ±7.8 | 3703.4 ±5.8 | 1.11 | 4962.5 ±8.2 | 0.83 |
| advance | Roboto-Regular | 3.1 ±0.0 | 66.8 ±0.1 | 0.05 | 29.5 ±0.1 | 0.11 |
| v advance | Roboto-Regular | 129.7 ±0.3 | — | — | 205.0 ±0.3 | 0.63 |
| v origin | Roboto-Regular | 547.3 ±1.0 | — | — | 427.0 ±1.3 | 1.28 |
| outline unscaled | Roboto-Regular | 1967.5 ±3.3 | 1912.5 ±2.9 | 1.03 | 1605.4 ±2.8 | 1.23 |
| outline 48px | Roboto-Regular | 2090.3 ±3.4 | 2180.3 ±5.3 | 0.96 | 1601.1 ±1.6 | 1.31 |
| autohint 16px normal | Roboto-Regular | 29645.5 ±55.9 | 12993.2 ±15.8 | 2.28 | — | — |
| autohint 16px light | Roboto-Regular | 26160.6 ±25.0 | 10039.0 ±10.2 | 2.61 | — | — |
| raster 12px | Roboto-Regular | 6458.0 ±8.0 | 6299.6 ±8.7 | 1.03 | — | — |
| raster 24px | Roboto-Regular | 9486.4 ±10.9 | 9229.2 ±12.0 | 1.03 | — | — |
| raster 48px | Roboto-Regular | 15153.1 ±20.9 | 14268.0 ±11.3 | 1.06 | — | — |
| raster 96px | Roboto-Regular | 28894.5 ±40.2 | 23895.3 ±33.6 | 1.21 | — | — |
| cmap | Comfortaa-Regular-new | 4558.2 ±5.1 | 3968.9 ±6.5 | 1.15 | 4562.8 ±7.3 | 1.00 |
| advance | Comfortaa-Regular-new | 0.8 ±0.0 | 17.5 ±0.0 | 0.05 | 7.4 ±0.0 | 0.11 |
| v advance | Comfortaa-Regular-new | 36.1 ±0.1 | — | — | 41.5 ±0.0 | 0.87 |
| v origin | Comfortaa-Regular-new | 158.0 ±0.2 | — | — | 99.5 ±0.1 | 1.59 |
| outline unscaled | Comfortaa-Regular-new | 755.2 ±1.6 | 635.7 ±1.0 | 1.19 | 567.3 ±0.9 | 1.33 |
| outline 48px | Comfortaa-Regular-new | 808.8 ±1.0 | 746.3 ±1.6 | 1.08 | 569.4 ±0.8 | 1.42 |
| autohint 16px normal | Comfortaa-Regular-new | 11939.4 ±29.9 | 4075.8 ±7.9 | 2.93 | — | — |
| autohint 16px light | Comfortaa-Regular-new | 10876.7 ±24.8 | 3156.1 ±3.9 | 3.45 | — | — |
| raster 12px | Comfortaa-Regular-new | 2301.6 ±2.2 | 2058.2 ±3.3 | 1.12 | — | — |
| raster 24px | Comfortaa-Regular-new | 3256.8 ±5.5 | 3017.4 ±6.3 | 1.08 | — | — |
| raster 48px | Comfortaa-Regular-new | 5214.3 ±4.0 | 4874.9 ±11.0 | 1.07 | — | — |
| raster 96px | Comfortaa-Regular-new | 9919.0 ±13.5 | 8398.3 ±7.5 | 1.18 | — | — |
| cmap | NotoNastaliqUrdu-Regular | 4444.4 ±8.4 | 3933.0 ±4.9 | 1.13 | 4481.3 ±9.2 | 0.99 |
| advance | NotoNastaliqUrdu-Regular | 1.1 ±0.0 | 22.5 ±0.0 | 0.05 | 9.5 ±0.0 | 0.11 |
| v advance | NotoNastaliqUrdu-Regular | 43.5 ±0.1 | — | — | 69.1 ±0.1 | 0.63 |
| v origin | NotoNastaliqUrdu-Regular | 183.5 ±0.2 | — | — | 146.4 ±0.3 | 1.25 |
| outline unscaled | NotoNastaliqUrdu-Regular | 980.1 ±1.6 | 848.0 ±1.0 | 1.16 | 787.3 ±0.6 | 1.24 |
| outline 48px | NotoNastaliqUrdu-Regular | 1049.7 ±1.2 | 982.9 ±1.7 | 1.07 | 787.7 ±1.5 | 1.33 |
| autohint 16px normal | NotoNastaliqUrdu-Regular | 12552.4 ±23.2 | 5709.9 ±8.4 | 2.20 | — | — |
| autohint 16px light | NotoNastaliqUrdu-Regular | 12083.8 ±24.5 | 5273.7 ±6.9 | 2.29 | — | — |
| raster 12px | NotoNastaliqUrdu-Regular | 3055.9 ±3.7 | 2869.4 ±3.6 | 1.06 | — | — |
| raster 24px | NotoNastaliqUrdu-Regular | 4186.5 ±3.5 | 4105.3 ±4.5 | 1.02 | — | — |
| raster 48px | NotoNastaliqUrdu-Regular | 6613.3 ±6.9 | 6552.2 ±5.5 | 1.01 | — | — |
| raster 96px | NotoNastaliqUrdu-Regular | 12216.0 ±11.4 | 11192.2 ±10.6 | 1.09 | — | — |
| cmap | RobotoFlex-Variable | 4544.1 ±6.2 | 4014.8 ±7.7 | 1.13 | 5088.3 ±13.8 | 0.89 |
| advance | RobotoFlex-Variable | 0.9 ±0.0 | 18.9 ±0.0 | 0.05 | 8.3 ±0.0 | 0.11 |
| v advance | RobotoFlex-Variable | 40.7 ±0.1 | — | — | 45.8 ±0.1 | 0.89 |
| v origin | RobotoFlex-Variable | 169.5 ±0.3 | — | — | 106.2 ±0.2 | 1.60 |
| outline unscaled | RobotoFlex-Variable | 570.5 ±0.6 | 521.2 ±0.8 | 1.09 | 439.1 ±1.3 | 1.30 |
| outline 48px | RobotoFlex-Variable | 611.5 ±1.0 | 602.5 ±1.2 | 1.02 | 440.4 ±0.7 | 1.39 |
| autohint 16px normal | RobotoFlex-Variable | 324639.3 ±2239.6 | 3608.1 ±4.7 | 89.98 | — | — |
| autohint 16px light | RobotoFlex-Variable | 313628.9 ±259.2 | 2814.6 ±9.5 | 111.43 | — | — |
| raster 12px | RobotoFlex-Variable | 4626.7 ±5.8 | 4507.8 ±5.0 | 1.03 | — | — |
| raster 24px | RobotoFlex-Variable | 8869.1 ±13.4 | 8173.3 ±7.7 | 1.09 | — | — |
| raster 48px | RobotoFlex-Variable | 21020.3 ±21.0 | 17186.3 ±17.9 | 1.22 | — | — |
| raster 96px | RobotoFlex-Variable | 60182.5 ±91.9 | 43403.9 ±57.4 | 1.39 | — | — |
| cmap | SourceSerifVariable-Roman | 4355.3 ±9.6 | 3935.6 ±6.6 | 1.11 | 5219.1 ±12.1 | 0.83 |
| advance | SourceSerifVariable-Roman | 1.3 ±0.0 | 28.5 ±0.0 | 0.05 | 12.5 ±0.0 | 0.11 |
| v advance | SourceSerifVariable-Roman | 55.3 ±0.2 | — | — | 89.9 ±0.1 | 0.62 |
| v origin | SourceSerifVariable-Roman | 234.3 ±0.4 | — | — | 193.3 ±0.3 | 1.21 |
| outline unscaled | SourceSerifVariable-Roman | 1229.5 ±0.7 | 1078.9 ±1.0 | 1.14 | 966.7 ±1.1 | 1.27 |
| outline 48px | SourceSerifVariable-Roman | 1329.5 ±1.2 | 1254.3 ±1.3 | 1.06 | 966.4 ±1.0 | 1.38 |
| autohint 16px normal | SourceSerifVariable-Roman | 46110.2 ±54.2 | 7954.0 ±9.3 | 5.80 | — | — |
| autohint 16px light | SourceSerifVariable-Roman | 44657.3 ±57.1 | 6668.1 ±10.5 | 6.70 | — | — |
| raster 12px | SourceSerifVariable-Roman | 3665.8 ±2.9 | 3510.9 ±3.0 | 1.04 | — | — |
| raster 24px | SourceSerifVariable-Roman | 5020.5 ±5.0 | 5092.5 ±5.7 | 0.99 | — | — |
| raster 48px | SourceSerifVariable-Roman | 7983.1 ±11.7 | 8224.9 ±4.9 | 0.97 | — | — |
| raster 96px | SourceSerifVariable-Roman | 14412.9 ±17.1 | 13927.9 ±19.1 | 1.03 | — | — |
| HVAR item delta cached | RobotoFlex-Variable.ttf | 132.0 ±0.2 | — | — | — | — |
| HVAR item delta copied font | RobotoFlex-Variable.ttf | 809.2 ±1.4 | — | — | — | — |
| HVAR item delta different font | RobotoFlex-Variable.ttf | 820.1 ±0.7 | — | — | — | — |
| HVAR item delta cached | SourceSerifVariable-Roman.ttf | 95.0 ±0.1 | — | — | — | — |
| HVAR item delta copied font | SourceSerifVariable-Roman.ttf | 158.7 ±0.3 | — | — | — | — |
| HVAR item delta different font | SourceSerifVariable-Roman.ttf | 158.3 ±0.3 | — | — | — | — |
| MVAR item delta static default | SourceSerifVariable-Roman.ttf | 0.1 ±0.0 | — | — | — | — |
| HVAR item delta cached | AdobeVFPrototype.otf | 21.4 ±0.0 | — | — | — | — |
| HVAR item delta copied font | AdobeVFPrototype.otf | 37.4 ±0.1 | — | — | — | — |
| HVAR item delta different font | AdobeVFPrototype.otf | 37.3 ±0.1 | — | — | — | — |
| MVAR item delta static default | AdobeVFPrototype.otf | 0.2 ±0.0 | — | — | — | — |
| shaping en-thelittleprince.txt | Roboto-Regular | 40154.0 ±33.2 | — | — | 7262.4 ±10.9 | 5.53 |
| first shaping en-thelittleprince.txt | Roboto-Regular | 97.1 ±0.2 | — | — | 76.8 ±0.2 | 1.27 |
| shaping en-words.txt | Roboto-Regular | 51529.3 ±58.9 | — | — | 11344.5 ±43.4 | 4.54 |
| first shaping en-words.txt | Roboto-Regular | 65.6 ±0.1 | — | — | 69.2 ±0.1 | 0.95 |
| shaping react-dom.txt | SourceSerifVariable-Roman | 303058.6 ±396.8 | — | — | 97388.8 ±60.0 | 3.11 |
| first shaping react-dom.txt | SourceSerifVariable-Roman | 28.4 ±0.1 | — | — | 19.4 ±0.0 | 1.47 |
| shaping hi-words.txt | NotoSansDevanagari-Regular | 64261.9 ±79.8 | — | — | 31655.6 ±69.7 | 2.03 |
| first shaping hi-words.txt | NotoSansDevanagari-Regular | 77.6 ±0.3 | — | — | 52.1 ±0.1 | 1.49 |
| shaping fa-thelittleprince.txt | Amiri-Regular | 104778.0 ±110.9 | — | — | 53674.0 ±55.4 | 1.95 |
| first shaping fa-thelittleprince.txt | Amiri-Regular | 165.1 ±0.7 | — | — | 54.0 ±0.1 | 3.06 |
| shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 340836.2 ±500.5 | — | — | 79204.9 ±77.1 | 4.30 |
| first shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 325.3 ±1.1 | — | — | 1777.8 ±4.0 | 0.18 |
| shaping fa-words.txt | NotoNastaliqUrdu-Regular | 379001.2 ±530.3 | — | — | 99064.6 ±88.7 | 3.83 |
| first shaping fa-words.txt | NotoNastaliqUrdu-Regular | 286.4 ±0.6 | — | — | 1770.5 ±4.0 | 0.16 |
| shaping fa-thelittleprince.txt | Gulzar-Regular | 5529588.8 ±3101.0 | — | — | 1204535.7 ±1160.9 | 4.59 |
| first shaping fa-thelittleprince.txt | Gulzar-Regular | 2275.7 ±5.0 | — | — | 1862.6 ±7.5 | 1.22 |
| shaping fa-words.txt | Gulzar-Regular | 4170632.5 ±3088.9 | — | — | 897082.7 ±1655.1 | 4.65 |
| first shaping fa-words.txt | Gulzar-Regular | 1477.5 ±3.1 | — | — | 1574.1 ±3.6 | 0.94 |
| shaping duployan.txt | NotoSansDuployan-Regular | 6845792.7 ±4521.2 | — | — | 2231996.5 ±4105.4 | 3.07 |
| first shaping duployan.txt | NotoSansDuployan-Regular | 24740.1 ±51.4 | — | — | 8216.5 ±25.9 | 3.01 |
| shaping ja-runs.txt | Mplus1p-Regular | 35012.1 ±67.4 | — | — | 21151.7 ±24.4 | 1.66 |
| first shaping ja-runs.txt | Mplus1p-Regular | 21.8 ±0.1 | — | — | 20.6 ±0.0 | 1.06 |
| shaping ja-runs.txt TTB | Mplus1p-Regular | 45662.4 ±128.1 | — | — | 29531.4 ±57.7 | 1.55 |
| first shaping ja-runs.txt TTB | Mplus1p-Regular | 21.6 ±0.0 | — | — | 10.6 ±0.0 | 2.04 |
| shaping role-default-und | extra/arabic | 2.6 ±0.0 | — | — | 1.7 ±0.0 | 1.51 |
| first shaping role-default-und | extra/arabic | 42.4 ±0.1 | — | — | 23.0 ±0.1 | 1.84 |
| shaping role-default-und | extra/devanagari | 3.4 ±0.0 | — | — | 2.1 ±0.0 | 1.60 |
| first shaping role-default-und | extra/devanagari | 150.2 ±0.7 | — | — | 1024.9 ±2.7 | 0.15 |
| shaping role-default-und | extra/khmer | 1.7 ±0.0 | — | — | 1.2 ±0.0 | 1.47 |
| first shaping role-default-und | extra/khmer | 57.6 ±0.2 | — | — | 28.1 ±0.1 | 2.05 |
| shaping role-default-und | extra/myanmar | 4.3 ±0.0 | — | — | 1.9 ±0.0 | 2.27 |
| first shaping role-default-und | extra/myanmar | 166.8 ±0.6 | — | — | 59.3 ±0.1 | 2.81 |
| shaping role-default-und | extra/balinese | 16.9 ±0.0 | — | — | 7.0 ±0.0 | 2.41 |
| first shaping role-default-und | extra/balinese | 229.4 ±0.3 | — | — | 56.1 ±0.2 | 4.09 |
| shaping role-default-und | extra/hebrew | 2.4 ±0.0 | — | — | 1.5 ±0.0 | 1.53 |
| first shaping role-default-und | extra/hebrew | 18.0 ±0.0 | — | — | 12.5 ±0.0 | 1.44 |
| shaping role-default-und | extra/source-serif | 2.1 ±0.0 | — | — | 0.9 ±0.0 | 2.38 |
| first shaping role-default-und | extra/source-serif | 50.7 ±0.1 | — | — | 26.0 ±0.1 | 1.95 |
| shaping role-default-und TTB | extra/source-han | 0.6 ±0.0 | — | — | 0.5 ±0.0 | 1.34 |
| first shaping role-default-und TTB | extra/source-han | 133.7 ±0.2 | — | — | 32.3 ±0.1 | 4.14 |
| shaping role-default-und | extra/amstelvar | 0.9 ±0.0 | — | — | 0.6 ±0.0 | 1.56 |
| first shaping role-default-und | extra/amstelvar | 4.6 ±0.0 | — | — | 14.1 ±0.0 | 0.32 |
| shaping react-dom.txt wght=500 | SourceSerifVariable-Roman | 385498.1 ±548.8 | — | — | 109593.9 ±238.1 | 3.52 |
| subset (42 glyphs, retain-gids) | Roboto-Regular | 305.0 ±1.6 | — | — | 161.5 ±0.7 | 1.89 |
| subset (2322 characters) | Roboto-Regular | 392.1 ±2.0 | — | — | 172.6 ±1.2 | 2.27 |
| subset prepared (42 glyphs, retain-gids) | Roboto-Regular | 189.7 ±0.5 | — | — | 110.3 ±0.5 | 1.72 |
| subset prepared (2322 characters) | Roboto-Regular | 312.5 ±1.3 | — | — | 128.1 ±0.6 | 2.44 |
| preprocess | Roboto-Regular | 284.8 ±0.3 | — | — | 941.0 ±4.3 | 0.30 |
| subset (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 36792.1 ±298.0 | — | — | 16856.5 ±149.5 | 2.18 |
| subset (2322 characters) | SourceHanSans-Regular_subset | 36015.4 ±350.7 | — | — | 16683.9 ±357.1 | 2.16 |
| subset prepared (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 12527.9 ±369.3 | — | — | 6566.2 ±182.4 | 1.91 |
| subset prepared (2322 characters) | SourceHanSans-Regular_subset | 10776.4 ±211.2 | — | — | 6020.2 ±145.5 | 1.79 |
| preprocess | SourceHanSans-Regular_subset | 78454.2 ±283.4 | — | — | 60679.0 ±287.2 | 1.29 |
| subset (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 115.3 ±0.4 | — | — | 175.5 ±0.4 | 0.66 |
| subset (2322 characters) | NotoNastaliqUrdu-Bold | 205.7 ±0.8 | — | — | 187.0 ±0.6 | 1.10 |
| subset prepared (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 92.4 ±0.3 | — | — | 81.9 ±0.2 | 1.13 |
| subset prepared (2322 characters) | NotoNastaliqUrdu-Bold | 185.9 ±0.7 | — | — | 96.9 ±0.3 | 1.92 |
| preprocess | NotoNastaliqUrdu-Bold | 72.3 ±0.4 | — | — | 17172.2 ±65.0 | 0.00 |
| subset unicode range 10 | Roboto-Regular.ttf | 72.6 ±0.3 | — | — | 48.4 ±0.2 | 1.50 |
| subset unicode range 10, retain-gids | Roboto-Regular.ttf | 73.4 ±0.3 | — | — | 48.3 ±0.1 | 1.52 |
| subset unicode range 64 | Roboto-Regular.ttf | 194.7 ±0.7 | — | — | 121.6 ±0.5 | 1.60 |
| subset unicode range 64, retain-gids | Roboto-Regular.ttf | 204.6 ±0.8 | — | — | 126.0 ±0.4 | 1.62 |
| subset unicode range 512 | Roboto-Regular.ttf | 1088.8 ±2.9 | — | — | 543.6 ±2.2 | 2.00 |
| subset unicode range 512, retain-gids | Roboto-Regular.ttf | 1110.5 ±4.6 | — | — | 551.9 ±2.1 | 2.01 |
| subset unicode range 1000 | Roboto-Regular.ttf | 1545.5 ±3.0 | — | — | 774.2 ±2.4 | 2.00 |
| subset unicode range 1000, retain-gids | Roboto-Regular.ttf | 1567.0 ±3.4 | — | — | 781.4 ±4.7 | 2.01 |
| subset unicode range 10 | Amiri-Regular.ttf | 166.6 ±0.7 | — | — | 89.6 ±0.2 | 1.86 |
| subset unicode range 10, retain-gids | Amiri-Regular.ttf | 166.7 ±0.8 | — | — | 89.4 ±0.3 | 1.86 |
| subset unicode range 64 | Amiri-Regular.ttf | 351.4 ±1.6 | — | — | 176.7 ±0.6 | 1.99 |
| subset unicode range 64, retain-gids | Amiri-Regular.ttf | 455.0 ±1.5 | — | — | 233.6 ±0.7 | 1.95 |
| subset unicode range 512 | Amiri-Regular.ttf | 5367.3 ±30.3 | — | — | 3275.4 ±5.9 | 1.64 |
| subset unicode range 512, retain-gids | Amiri-Regular.ttf | 5518.7 ±39.9 | — | — | 3420.6 ±7.4 | 1.61 |
| subset unicode range 4096 | Amiri-Regular.ttf | 8574.4 ±14.2 | — | — | 5194.6 ±14.4 | 1.65 |
| subset unicode range 4096, retain-gids | Amiri-Regular.ttf | 8601.9 ±15.7 | — | — | 5171.8 ±13.3 | 1.66 |
| subset unicode range 10 | NotoNastaliqUrdu-Regular.ttf | 76.4 ±0.3 | — | — | 72.7 ±0.2 | 1.05 |
| subset unicode range 10, retain-gids | NotoNastaliqUrdu-Regular.ttf | 93.4 ±0.3 | — | — | 81.9 ±0.4 | 1.14 |
| subset unicode range 64 | NotoNastaliqUrdu-Regular.ttf | 19993.3 ±63.7 | — | — | 2748.6 ±10.3 | 7.27 |
| subset unicode range 64, retain-gids | NotoNastaliqUrdu-Regular.ttf | 19978.0 ±23.2 | — | — | 2751.9 ±5.6 | 7.26 |
| subset unicode range 512 | NotoNastaliqUrdu-Regular.ttf | 85117.5 ±417.8 | — | — | 36652.0 ±103.5 | 2.32 |
| subset unicode range 512, retain-gids | NotoNastaliqUrdu-Regular.ttf | 84866.8 ±454.0 | — | — | 36345.1 ±93.3 | 2.34 |
| subset unicode range 1400 | NotoNastaliqUrdu-Regular.ttf | 84388.6 ±345.0 | — | — | 36221.5 ±111.5 | 2.33 |
| subset unicode range 1400, retain-gids | NotoNastaliqUrdu-Regular.ttf | 85126.5 ±366.0 | — | — | 36489.4 ±141.6 | 2.33 |
| subset unicode range 10 | NotoSansDevanagari-Regular.ttf | 80.3 ±0.2 | — | — | 76.5 ±0.3 | 1.05 |
| subset unicode range 10, retain-gids | NotoSansDevanagari-Regular.ttf | 92.5 ±0.3 | — | — | 82.6 ±0.2 | 1.12 |
| subset unicode range 64 | NotoSansDevanagari-Regular.ttf | 232.1 ±1.2 | — | — | 164.1 ±0.7 | 1.41 |
| subset unicode range 64, retain-gids | NotoSansDevanagari-Regular.ttf | 245.7 ±1.6 | — | — | 169.2 ±0.7 | 1.45 |
| subset unicode range 512 | NotoSansDevanagari-Regular.ttf | 4515.8 ±18.9 | — | — | 2082.3 ±5.9 | 2.17 |
| subset unicode range 512, retain-gids | NotoSansDevanagari-Regular.ttf | 4504.3 ±14.0 | — | — | 2083.9 ±9.3 | 2.16 |
| subset unicode range 1000 | NotoSansDevanagari-Regular.ttf | 4475.6 ±6.4 | — | — | 2081.2 ±7.4 | 2.15 |
| subset unicode range 1000, retain-gids | NotoSansDevanagari-Regular.ttf | 4471.1 ±7.6 | — | — | 2064.4 ±4.3 | 2.17 |
| subset unicode range 10 | Mplus1p-Regular.ttf | 68.7 ±0.2 | — | — | 51.1 ±0.2 | 1.34 |
| subset unicode range 10, retain-gids | Mplus1p-Regular.ttf | 68.6 ±0.2 | — | — | 50.5 ±0.1 | 1.36 |
| subset unicode range 64 | Mplus1p-Regular.ttf | 185.7 ±1.0 | — | — | 111.2 ±0.2 | 1.67 |
| subset unicode range 64, retain-gids | Mplus1p-Regular.ttf | 186.3 ±0.7 | — | — | 111.1 ±0.2 | 1.68 |
| subset unicode range 512 | Mplus1p-Regular.ttf | 654.9 ±1.9 | — | — | 322.2 ±0.7 | 2.03 |
| subset unicode range 512, retain-gids | Mplus1p-Regular.ttf | 836.5 ±2.9 | — | — | 425.6 ±1.3 | 1.97 |
| subset unicode range 4096 | Mplus1p-Regular.ttf | 4704.4 ±6.7 | — | — | 2118.5 ±6.7 | 2.22 |
| subset unicode range 4096, retain-gids | Mplus1p-Regular.ttf | 4806.1 ±13.3 | — | — | 2180.7 ±5.2 | 2.20 |
| subset unicode range 10000 | Mplus1p-Regular.ttf | 10040.6 ±52.1 | — | — | 4484.0 ±18.2 | 2.24 |
| subset unicode range 10000, retain-gids | Mplus1p-Regular.ttf | 10038.2 ±75.6 | — | — | 4443.0 ±15.7 | 2.26 |
| subset unicode range 10 | SourceHanSans-Regular_subset.otf | 158.2 ±0.9 | — | — | 79.6 ±0.3 | 1.99 |
| subset unicode range 10, retain-gids | SourceHanSans-Regular_subset.otf | 1193.0 ±3.6 | — | — | 332.2 ±1.5 | 3.59 |
| subset unicode range 64 | SourceHanSans-Regular_subset.otf | 273.7 ±1.3 | — | — | 141.5 ±0.4 | 1.94 |
| subset unicode range 64, retain-gids | SourceHanSans-Regular_subset.otf | 1319.3 ±7.1 | — | — | 393.2 ±2.5 | 3.35 |
| subset unicode range 512 | SourceHanSans-Regular_subset.otf | 1460.3 ±7.2 | — | — | 872.0 ±3.5 | 1.67 |
| subset unicode range 512, retain-gids | SourceHanSans-Regular_subset.otf | 2429.8 ±8.3 | — | — | 1115.3 ±6.6 | 2.18 |
| subset unicode range 4096 | SourceHanSans-Regular_subset.otf | 22242.5 ±566.2 | — | — | 10251.7 ±131.9 | 2.17 |
| subset unicode range 4096, retain-gids | SourceHanSans-Regular_subset.otf | 21911.8 ±259.1 | — | — | 10240.5 ±78.8 | 2.14 |
| subset unicode range 10000 | SourceHanSans-Regular_subset.otf | 29161.4 ±512.8 | — | — | 12959.7 ±174.3 | 2.25 |
| subset unicode range 10000, retain-gids | SourceHanSans-Regular_subset.otf | 30165.7 ±568.4 | — | — | 13244.3 ±587.9 | 2.28 |
| subset unicode range 10 | SourceSansPro-Regular.otf | 138.7 ±0.4 | — | — | 81.1 ±0.3 | 1.71 |
| subset unicode range 10, retain-gids | SourceSansPro-Regular.otf | 510.0 ±1.6 | — | — | 165.7 ±0.8 | 3.08 |
| subset unicode range 64 | SourceSansPro-Regular.otf | 316.5 ±1.3 | — | — | 178.9 ±0.8 | 1.77 |
| subset unicode range 64, retain-gids | SourceSansPro-Regular.otf | 748.8 ±1.9 | — | — | 271.9 ±1.2 | 2.75 |
| subset unicode range 512 | SourceSansPro-Regular.otf | 1619.5 ±1.9 | — | — | 791.8 ±2.3 | 2.05 |
| subset unicode range 512, retain-gids | SourceSansPro-Regular.otf | 1944.9 ±21.1 | — | — | 873.3 ±2.2 | 2.23 |
| subset unicode range 2000 | SourceSansPro-Regular.otf | 3470.4 ±52.9 | — | — | 1671.8 ±8.5 | 2.08 |
| subset unicode range 2000, retain-gids | SourceSansPro-Regular.otf | 3565.0 ±5.9 | — | — | 1629.9 ±4.0 | 2.19 |

## wasm

| 項目 | フォント | sofel (µs) | FreeType (µs) | sofel ÷ FreeType | HarfBuzz (µs) | sofel ÷ HarfBuzz |
|---|---|---:|---:|---:|---:|---:|
| location wght=500 | RobotoFlex-Variable | 31.8 ±0.1 | 0.0 ±0.0 | 1075.41 | 0.4 ±0.0 | 76.75 |
| box wght=500 | RobotoFlex-Variable | 7302.5 ±20.3 | — | — | 3342.9 ±7.9 | 2.18 |
| location with reference queries wght=499/500 | RobotoFlex-Variable | 32.2 ±0.1 | 3.1 ±0.0 | 10.37 | 4.4 ±0.0 | 7.29 |
| advance wght=500 | RobotoFlex-Variable | 239.6 ±0.4 | 144.7 ±0.4 | 1.66 | 133.0 ±0.3 | 1.80 |
| outline unscaled wght=500 | RobotoFlex-Variable | 8722.5 ±18.5 | 2604.8 ±3.4 | 3.35 | 2494.7 ±3.7 | 3.50 |
| outline 48px wght=500 | RobotoFlex-Variable | 8828.2 ±12.6 | 2804.5 ±3.5 | 3.15 | 2494.9 ±4.0 | 3.54 |
| raster 24px wght=500 | RobotoFlex-Variable | 21491.9 ±31.1 | 12644.9 ±17.1 | 1.70 | — | — |
| location wght=500 | SourceSerifVariable-Roman | 1.9 ±0.0 | 0.0 ±0.0 | 97.70 | 0.1 ±0.0 | 15.65 |
| box wght=500 | SourceSerifVariable-Roman | 6202.5 ±6.5 | — | — | 2107.7 ±3.7 | 2.94 |
| location with reference queries wght=499/500 | SourceSerifVariable-Roman | 2.2 ±0.0 | 1.5 ±0.0 | 1.43 | 2.5 ±0.0 | 0.88 |
| advance wght=500 | SourceSerifVariable-Roman | 169.8 ±0.2 | 92.7 ±0.1 | 1.83 | 96.4 ±0.1 | 1.76 |
| outline unscaled wght=500 | SourceSerifVariable-Roman | 7128.2 ±6.6 | 3582.6 ±3.6 | 1.99 | 2631.5 ±3.2 | 2.71 |
| outline 48px wght=500 | SourceSerifVariable-Roman | 7382.5 ±10.3 | 4005.2 ±4.9 | 1.84 | 2631.3 ±1.9 | 2.81 |
| raster 24px wght=500 | SourceSerifVariable-Roman | 12979.6 ±22.6 | 8662.7 ±11.8 | 1.50 | — | — |
| location wght=500 | AdobeVFPrototype | 29.5 ±0.0 | 0.0 ±0.0 | 1013.17 | 0.1 ±0.0 | 198.58 |
| box wght=500 | AdobeVFPrototype | 2623.3 ±6.5 | — | — | 3097.4 ±24.5 | 0.85 |
| location with reference queries wght=499/500 | AdobeVFPrototype | 29.7 ±0.0 | 11.2 ±0.0 | 2.66 | 9.3 ±0.0 | 3.19 |
| advance wght=500 | AdobeVFPrototype | 38.1 ±0.0 | 21.3 ±0.0 | 1.79 | 13.7 ±0.0 | 2.79 |
| outline unscaled wght=500 | AdobeVFPrototype | 8418.9 ±8.5 | 2994.1 ±3.8 | 2.81 | 3081.6 ±4.1 | 2.73 |
| outline 48px wght=500 | AdobeVFPrototype | 8433.6 ±6.2 | 3054.1 ±3.3 | 2.76 | 3108.8 ±5.2 | 2.71 |
| raster 24px wght=500 | AdobeVFPrototype | 9745.4 ±9.1 | 4059.4 ±3.6 | 2.40 | — | — |
| Unicode properties (1682970 characters) | perf/texts | 17090.0 ±23.2 | — | — | 46389.1 ±115.9 | 0.37 |
| cmap | extra/arabic | 0.4 ±0.0 | 0.3 ±0.0 | 1.03 | 0.5 ±0.0 | 0.72 |
| advance | extra/arabic | 0.4 ±0.0 | 5.2 ±0.0 | 0.08 | 3.2 ±0.0 | 0.13 |
| outline unscaled sampled | extra/arabic | 127.7 ±0.4 | 115.3 ±0.1 | 1.11 | — | — |
| cmap | extra/devanagari | 0.3 ±0.0 | 0.3 ±0.0 | 0.98 | 0.5 ±0.0 | 0.67 |
| advance | extra/devanagari | 0.4 ±0.0 | 5.2 ±0.0 | 0.08 | 3.2 ±0.0 | 0.13 |
| outline unscaled sampled | extra/devanagari | 145.6 ±0.2 | 127.8 ±0.2 | 1.14 | — | — |
| cmap | extra/khmer | 0.3 ±0.0 | 0.3 ±0.0 | 0.92 | 0.3 ±0.0 | 0.95 |
| advance | extra/khmer | 0.4 ±0.0 | 5.2 ±0.0 | 0.08 | 3.2 ±0.0 | 0.13 |
| outline unscaled sampled | extra/khmer | 138.3 ±0.4 | 117.8 ±0.2 | 1.17 | — | — |
| cmap | extra/myanmar | 0.3 ±0.0 | 0.3 ±0.0 | 0.91 | 0.3 ±0.0 | 0.96 |
| advance | extra/myanmar | 0.4 ±0.0 | 5.2 ±0.0 | 0.08 | 3.2 ±0.0 | 0.13 |
| outline unscaled sampled | extra/myanmar | 164.4 ±0.6 | 134.5 ±0.2 | 1.22 | — | — |
| cmap | extra/balinese | 0.3 ±0.0 | 0.3 ±0.0 | 0.90 | 0.3 ±0.0 | 0.94 |
| advance | extra/balinese | 0.4 ±0.0 | 5.2 ±0.0 | 0.08 | 3.2 ±0.0 | 0.13 |
| outline unscaled sampled | extra/balinese | 207.8 ±0.2 | 171.8 ±0.1 | 1.21 | — | — |
| cmap | extra/hebrew | 0.3 ±0.0 | 0.3 ±0.0 | 0.91 | 0.3 ±0.0 | 0.94 |
| advance | extra/hebrew | 0.4 ±0.0 | 5.2 ±0.0 | 0.08 | 3.2 ±0.0 | 0.13 |
| outline unscaled sampled | extra/hebrew | 86.6 ±0.1 | 87.9 ±0.1 | 0.98 | — | — |
| cmap | extra/source-serif | 0.4 ±0.0 | 0.3 ±0.0 | 1.04 | 0.4 ±0.0 | 0.84 |
| advance | extra/source-serif | 0.4 ±0.0 | 5.3 ±0.0 | 0.08 | 3.3 ±0.0 | 0.13 |
| outline unscaled sampled | extra/source-serif | 5529.2 ±7.5 | 2101.8 ±3.8 | 2.63 | — | — |
| cmap | extra/stix-math | 0.4 ±0.0 | 0.4 ±0.0 | 0.99 | 0.5 ±0.0 | 0.78 |
| advance | extra/stix-math | 0.4 ±0.0 | 5.3 ±0.0 | 0.08 | 3.2 ±0.0 | 0.13 |
| outline unscaled sampled | extra/stix-math | 646.4 ±0.8 | 752.2 ±0.9 | 0.86 | — | — |
| MATH constants | extra/stix-math | 0.4 ±0.0 | — | — | 1.1 ±0.0 | 0.35 |
| cmap | extra/source-han | 0.4 ±0.0 | 0.4 ±0.0 | 1.03 | 0.4 ±0.0 | 0.94 |
| advance | extra/source-han | 0.4 ±0.0 | 5.3 ±0.0 | 0.08 | 3.2 ±0.0 | 0.13 |
| outline unscaled sampled | extra/source-han | 591.2 ±1.2 | 448.0 ±0.7 | 1.32 | — | — |
| vertical advance | extra/source-han | 1.5 ±0.0 | — | — | 3.4 ±0.0 | 0.43 |
| cmap | extra/amstelvar | 0.3 ±0.0 | 0.4 ±0.0 | 0.88 | 0.4 ±0.0 | 0.87 |
| advance | extra/amstelvar | 0.4 ±0.0 | 5.2 ±0.0 | 0.08 | 3.2 ±0.0 | 0.13 |
| outline unscaled sampled | extra/amstelvar | 158.9 ±0.4 | 161.1 ±0.4 | 0.99 | — | — |
| cmap | extra/color-cff | 0.2 ±0.0 | 0.3 ±0.0 | 0.93 | 0.3 ±0.0 | 0.80 |
| advance | extra/color-cff | 0.1 ±0.0 | 1.3 ±0.0 | 0.08 | 0.8 ±0.0 | 0.13 |
| outline unscaled sampled | extra/color-cff | 24.7 ±0.0 | 20.3 ±0.0 | 1.22 | — | — |
| cmap | extra/color-sbix | 0.2 ±0.0 | 0.3 ±0.0 | 0.93 | 0.3 ±0.0 | 0.80 |
| advance | extra/color-sbix | 0.1 ±0.0 | 1.2 ±0.0 | 0.08 | 0.7 ±0.0 | 0.13 |
| outline unscaled sampled | extra/color-sbix | 3.2 ±0.0 | 3.7 ±0.0 | 0.87 | — | — |
| cmap | extra/color-svg | 0.2 ±0.0 | 0.3 ±0.0 | 0.93 | 0.3 ±0.0 | 0.80 |
| advance | extra/color-svg | 0.1 ±0.0 | 1.2 ±0.0 | 0.08 | 0.7 ±0.0 | 0.13 |
| outline unscaled sampled | extra/color-svg | 3.2 ±0.0 | 3.7 ±0.0 | 0.86 | — | — |
| outline unscaled | SourceSansPro-Regular | 9967.7 ±8.6 | 8836.0 ±82.2 | 1.13 | 4093.6 ±5.7 | 2.43 |
| outline 48px | SourceSansPro-Regular | 10071.1 ±8.4 | 9037.1 ±12.8 | 1.11 | 4053.7 ±3.6 | 2.48 |
| autohint 16px normal | SourceSansPro-Regular | 21913.5 ±16.9 | 16521.1 ±14.4 | 1.33 | — | — |
| autohint 16px light | SourceSansPro-Regular | 19764.0 ±21.8 | 15133.3 ±11.3 | 1.31 | — | — |
| raster 12px | SourceSansPro-Regular | 14026.5 ±9.7 | 11841.8 ±11.8 | 1.18 | — | — |
| raster 24px | SourceSansPro-Regular | 16432.8 ±13.3 | 13352.2 ±19.2 | 1.23 | — | — |
| raster 48px | SourceSansPro-Regular | 21840.9 ±28.3 | 16621.0 ±16.5 | 1.31 | — | — |
| raster 96px | SourceSansPro-Regular | 33828.5 ±68.9 | 23425.1 ±29.7 | 1.44 | — | — |
| open (FreeType) | SourceSansPro-Regular | 13.9 ±0.0 | 45.8 ±0.0 | 0.30 | — | — |
| glyph extents | SourceSansPro-Regular | 3716.7 ±3.8 | — | — | 3770.8 ±5.0 | 0.99 |
| open (HarfBuzz) | SourceSansPro-Regular | 3.0 ±0.0 | — | — | 4.7 ±0.0 | 0.64 |
| glyph names | SourceSansPro-Regular | 68.3 ±0.1 | — | — | 268.5 ±0.8 | 0.25 |
| glyph from name | SourceSansPro-Regular | 1580.5 ±0.9 | — | — | 542.7 ±0.5 | 2.91 |
| outline unscaled | NotoSerifMyanmar-Regular | 4693.7 ±3.6 | 4172.0 ±9.7 | 1.13 | 2509.0 ±5.3 | 1.87 |
| outline 48px | NotoSerifMyanmar-Regular | 4776.7 ±3.5 | 4429.4 ±4.4 | 1.08 | 2508.2 ±22.7 | 1.90 |
| autohint 16px normal | NotoSerifMyanmar-Regular | 11771.5 ±17.3 | 9148.0 ±14.1 | 1.29 | — | — |
| autohint 16px light | NotoSerifMyanmar-Regular | 11099.7 ±6.8 | 8622.2 ±5.7 | 1.29 | — | — |
| raster 12px | NotoSerifMyanmar-Regular | 7663.5 ±5.7 | 6409.5 ±28.6 | 1.20 | — | — |
| raster 24px | NotoSerifMyanmar-Regular | 9370.2 ±12.8 | 7626.9 ±15.6 | 1.23 | — | — |
| raster 48px | NotoSerifMyanmar-Regular | 13464.9 ±16.5 | 10647.7 ±20.1 | 1.26 | — | — |
| raster 96px | NotoSerifMyanmar-Regular | 22879.6 ±14.5 | 16649.8 ±19.0 | 1.37 | — | — |
| open (FreeType) | NotoSerifMyanmar-Regular | 7.9 ±0.0 | 22.4 ±0.0 | 0.35 | — | — |
| glyph extents | NotoSerifMyanmar-Regular | 2056.2 ±4.1 | — | — | 2117.9 ±1.9 | 0.97 |
| open (HarfBuzz) | NotoSerifMyanmar-Regular | 2.0 ±0.0 | — | — | 4.2 ±0.0 | 0.48 |
| glyph names | NotoSerifMyanmar-Regular | 28.1 ±0.0 | — | — | 42.3 ±0.0 | 0.67 |
| glyph from name | NotoSerifMyanmar-Regular | 287.2 ±0.4 | — | — | 93.6 ±0.3 | 3.07 |
| outline unscaled | AdobeVFPrototype | 8514.0 ±9.1 | 2979.7 ±1.5 | 2.86 | 2888.7 ±9.5 | 2.95 |
| outline 48px | AdobeVFPrototype | 8524.2 ±10.2 | 3089.1 ±3.6 | 2.76 | 2923.7 ±7.3 | 2.92 |
| autohint 16px normal | AdobeVFPrototype | 11005.7 ±29.2 | 4525.0 ±12.2 | 2.43 | — | — |
| autohint 16px light | AdobeVFPrototype | 10534.9 ±18.1 | 4151.0 ±9.9 | 2.54 | — | — |
| raster 12px | AdobeVFPrototype | 9211.1 ±9.5 | 3637.3 ±5.6 | 2.53 | — | — |
| raster 24px | AdobeVFPrototype | 9670.9 ±10.4 | 4009.6 ±5.2 | 2.41 | — | — |
| raster 48px | AdobeVFPrototype | 10681.4 ±9.3 | 4768.9 ±3.5 | 2.24 | — | — |
| raster 96px | AdobeVFPrototype | 12822.7 ±11.8 | 6209.6 ±7.4 | 2.06 | — | — |
| open (FreeType) | AdobeVFPrototype | 13.3 ±0.0 | 22.6 ±0.1 | 0.59 | — | — |
| glyph extents | AdobeVFPrototype | 2477.2 ±3.4 | — | — | 3004.9 ±3.1 | 0.82 |
| open (HarfBuzz) | AdobeVFPrototype | 4.5 ±0.0 | — | — | 6.3 ±0.0 | 0.71 |
| outline unscaled | SourceHanSans-Regular_subset | 107963.6 ±209.8 | 111869.8 ±266.7 | 0.97 | 52657.7 ±256.3 | 2.05 |
| outline 48px | SourceHanSans-Regular_subset | 109675.2 ±130.5 | 116668.8 ±156.9 | 0.94 | 51694.8 ±76.5 | 2.12 |
| autohint 16px normal | SourceHanSans-Regular_subset | 310258.1 ±473.8 | 267784.9 ±253.2 | 1.16 | — | — |
| autohint 16px light | SourceHanSans-Regular_subset | 310843.5 ±264.6 | 268378.8 ±284.5 | 1.16 | — | — |
| raster 12px | SourceHanSans-Regular_subset | 161021.6 ±152.9 | 157258.1 ±229.2 | 1.02 | — | — |
| raster 24px | SourceHanSans-Regular_subset | 197149.1 ±183.0 | 188688.5 ±161.7 | 1.04 | — | — |
| raster 48px | SourceHanSans-Regular_subset | 272798.2 ±557.8 | 242509.1 ±380.4 | 1.12 | — | — |
| raster 96px | SourceHanSans-Regular_subset | 450055.8 ±606.9 | 354774.5 ±475.4 | 1.27 | — | — |
| cid | SourceHanSans-Regular_subset | 319.2 ±0.3 | 459.5 ±4.0 | 0.69 | — | — |
| cid (no index) | SourceHanSans-Regular_subset | 331935.1 ±1241.3 | 452.3 ±3.4 | 733.80 | — | — |
| open (FreeType) | SourceHanSans-Regular_subset | 87.8 ±0.1 | 168.3 ±0.8 | 0.52 | — | — |
| glyph extents | SourceHanSans-Regular_subset | 50324.4 ±71.8 | — | — | 48002.9 ±52.3 | 1.05 |
| open (HarfBuzz) | SourceHanSans-Regular_subset | 16.7 ±0.2 | — | — | 11.7 ±0.0 | 1.43 |
| glyph color format | extra/color-cff | 5.2 ±0.0 | — | — | 0.8 ±0.0 | 6.43 |
| COLRv1 paint | extra/color-cff | 11.4 ±0.0 | 2.4 ±0.0 | 4.71 | 5.5 ±0.0 | 2.08 |
| COLRv1 recording | extra/color-cff | 12.0 ±0.0 | — | — | — | — |
| color glyph extents | extra/color-cff | 16.4 ±0.1 | — | — | 7.2 ±0.0 | 2.28 |
| glyph color format | extra/color-sbix | 4.2 ±0.0 | — | — | 0.5 ±0.0 | 7.59 |
| bitmap data 16 ppem | extra/color-sbix | 7.5 ±0.0 | — | — | 6.7 ±0.0 | 1.12 |
| bitmap data 109 ppem | extra/color-sbix | 7.4 ±0.0 | — | — | 6.7 ±0.0 | 1.11 |
| bitmap data 136 ppem | extra/color-sbix | 8.1 ±0.0 | — | — | 7.3 ±0.0 | 1.12 |
| bitmap data 0 ppem | extra/color-sbix | 8.1 ±0.0 | — | — | 7.1 ±0.0 | 1.15 |
| color glyph extents | extra/color-sbix | 4.6 ±0.0 | — | — | 3.4 ±0.0 | 1.35 |
| glyph color format | extra/color-svg | 2.9 ±0.0 | — | — | 0.5 ±0.0 | 5.28 |
| SVG documents | extra/color-svg | 1.5 ±0.0 | — | — | 0.9 ±0.0 | 1.62 |
| color glyph extents | extra/color-svg | 3.6 ±0.0 | — | — | 1.8 ±0.0 | 2.03 |
| glyph color format | TwemojiMozilla.subset | 1.0 ±0.0 | — | — | 0.2 ±0.0 | 6.72 |
| COLRv0 layers | TwemojiMozilla.subset | 0.3 ±0.0 | 0.2 ±0.0 | 1.40 | 0.3 ±0.0 | 1.23 |
| COLRv0 raster 12px | TwemojiMozilla.subset | 52.9 ±0.1 | 32.9 ±0.0 | 1.61 | — | — |
| COLRv0 raster 24px | TwemojiMozilla.subset | 81.0 ±0.2 | 53.0 ±0.1 | 1.53 | — | — |
| COLRv0 raster 48px | TwemojiMozilla.subset | 165.0 ±0.2 | 117.9 ±0.2 | 1.40 | — | — |
| COLRv0 paint | TwemojiMozilla.subset | 1.3 ±0.0 | — | — | 0.7 ±0.0 | 1.96 |
| color glyph extents | TwemojiMozilla.subset | 9.3 ±0.0 | — | — | 7.3 ±0.0 | 1.28 |
| glyph color format | test_glyphs-glyf_colr_1 | 35.4 ±0.1 | — | — | 7.9 ±0.0 | 4.50 |
| COLRv0 layers | test_glyphs-glyf_colr_1 | 12.9 ±0.0 | 5.0 ±0.0 | 2.56 | 8.1 ±0.0 | 1.59 |
| COLRv0 raster 12px | test_glyphs-glyf_colr_1 | 302.2 ±0.2 | 208.4 ±0.4 | 1.45 | — | — |
| COLRv0 raster 24px | test_glyphs-glyf_colr_1 | 436.7 ±0.6 | 305.2 ±0.5 | 1.43 | — | — |
| COLRv0 raster 48px | test_glyphs-glyf_colr_1 | 787.9 ±0.9 | 538.4 ±0.5 | 1.46 | — | — |
| COLRv1 paint | test_glyphs-glyf_colr_1 | 145.9 ±0.2 | 39.7 ±0.0 | 3.67 | 80.1 ±0.2 | 1.82 |
| COLRv1 recording | test_glyphs-glyf_colr_1 | 152.3 ±0.2 | — | — | — | — |
| color glyph extents | test_glyphs-glyf_colr_1 | 117.4 ±0.2 | — | — | 80.9 ±0.1 | 1.45 |
| glyph color format | noto_handwriting-glyf_colr_1 | 3.9 ±0.0 | — | — | 0.6 ±0.0 | 6.67 |
| COLRv1 paint | noto_handwriting-glyf_colr_1 | 15.6 ±0.0 | 6.3 ±0.0 | 2.49 | 8.4 ±0.0 | 1.86 |
| COLRv1 recording | noto_handwriting-glyf_colr_1 | 16.6 ±0.0 | — | — | — | — |
| color glyph extents | noto_handwriting-glyf_colr_1 | 10.8 ±0.0 | — | — | 3.4 ±0.0 | 3.21 |
| glyph color format | NotoColorEmoji.subset | 3.1 ±0.0 | — | — | 0.1 ±0.0 | 26.47 |
| bitmap data 16 ppem | NotoColorEmoji.subset | 3.1 ±0.0 | — | — | 1.7 ±0.0 | 1.86 |
| bitmap data 109 ppem | NotoColorEmoji.subset | 3.1 ±0.0 | — | — | 1.7 ±0.0 | 1.85 |
| bitmap data 136 ppem | NotoColorEmoji.subset | 3.3 ±0.0 | — | — | 1.8 ±0.0 | 1.80 |
| bitmap data 0 ppem | NotoColorEmoji.subset | 3.3 ±0.0 | — | — | 1.8 ±0.0 | 1.85 |
| color glyph extents | NotoColorEmoji.subset | 1.4 ±0.0 | — | — | 1.1 ±0.0 | 1.32 |
| glyph color format | noto_handwriting-sbix | 2.0 ±0.0 | — | — | 0.3 ±0.0 | 7.95 |
| bitmap data 16 ppem | noto_handwriting-sbix | 3.8 ±0.0 | — | — | 3.3 ±0.0 | 1.13 |
| bitmap data 109 ppem | noto_handwriting-sbix | 3.8 ±0.0 | — | — | 3.3 ±0.0 | 1.13 |
| bitmap data 136 ppem | noto_handwriting-sbix | 4.1 ±0.0 | — | — | 3.6 ±0.0 | 1.14 |
| bitmap data 0 ppem | noto_handwriting-sbix | 4.1 ±0.0 | — | — | 3.5 ±0.0 | 1.16 |
| color glyph extents | noto_handwriting-sbix | 2.1 ±0.0 | — | — | 1.6 ±0.0 | 1.32 |
| glyph color format | chromacheck-svg | 0.3 ±0.0 | — | — | 0.1 ±0.0 | 4.78 |
| SVG documents | chromacheck-svg | 0.2 ±0.0 | — | — | 0.1 ±0.0 | 1.79 |
| color glyph extents | chromacheck-svg | 0.4 ±0.0 | — | — | 0.2 ±0.0 | 1.87 |
| bitmap pixels 16 ppem | EBDT (built, 200 glyphs) | 159.9 ±0.3 | 87.7 ±0.7 | 1.82 | — | — |
| cmap | Roboto-Regular | 8181.6 ±20.5 | 8203.3 ±13.8 | 1.00 | 11041.4 ±21.4 | 0.74 |
| advance | Roboto-Regular | 10.4 ±0.0 | 136.9 ±0.3 | 0.08 | 84.7 ±0.2 | 0.12 |
| v advance | Roboto-Regular | 199.4 ±0.4 | — | — | 291.8 ±0.6 | 0.68 |
| v origin | Roboto-Regular | 608.2 ±0.8 | — | — | 672.6 ±1.0 | 0.90 |
| outline unscaled | Roboto-Regular | 2961.9 ±3.3 | 3035.1 ±3.3 | 0.98 | 2923.2 ±4.0 | 1.01 |
| outline 48px | Roboto-Regular | 3090.2 ±2.9 | 3604.0 ±4.0 | 0.86 | 2926.2 ±2.6 | 1.06 |
| autohint 16px normal | Roboto-Regular | 44032.0 ±51.0 | 16571.9 ±24.6 | 2.66 | — | — |
| autohint 16px light | Roboto-Regular | 39794.2 ±53.8 | 12984.7 ±10.3 | 3.06 | — | — |
| raster 12px | Roboto-Regular | 9501.0 ±8.4 | 8752.7 ±14.7 | 1.09 | — | — |
| raster 24px | Roboto-Regular | 14133.9 ±17.4 | 12020.6 ±21.5 | 1.18 | — | — |
| raster 48px | Roboto-Regular | 23059.2 ±17.3 | 17646.4 ±24.2 | 1.31 | — | — |
| raster 96px | Roboto-Regular | 44825.0 ±62.0 | 29990.9 ±16.1 | 1.49 | — | — |
| cmap | Comfortaa-Regular-new | 8008.3 ±15.8 | 9475.7 ±8.9 | 0.85 | 9113.3 ±13.1 | 0.88 |
| advance | Comfortaa-Regular-new | 2.7 ±0.0 | 35.8 ±0.1 | 0.08 | 22.2 ±0.0 | 0.12 |
| v advance | Comfortaa-Regular-new | 60.3 ±0.2 | — | — | 59.9 ±0.1 | 1.01 |
| v origin | Comfortaa-Regular-new | 176.6 ±0.6 | — | — | 161.2 ±0.3 | 1.10 |
| outline unscaled | Comfortaa-Regular-new | 1190.0 ±1.7 | 1090.7 ±1.1 | 1.09 | 1105.4 ±1.5 | 1.08 |
| outline 48px | Comfortaa-Regular-new | 1247.9 ±1.3 | 1325.1 ±2.4 | 0.94 | 1105.9 ±1.3 | 1.13 |
| autohint 16px normal | Comfortaa-Regular-new | 19690.3 ±35.9 | 5497.6 ±5.4 | 3.58 | — | — |
| autohint 16px light | Comfortaa-Regular-new | 17637.8 ±27.2 | 4416.1 ±20.8 | 3.99 | — | — |
| raster 12px | Comfortaa-Regular-new | 3408.6 ±3.9 | 2929.2 ±5.5 | 1.16 | — | — |
| raster 24px | Comfortaa-Regular-new | 4847.1 ±3.9 | 4040.2 ±4.8 | 1.20 | — | — |
| raster 48px | Comfortaa-Regular-new | 7973.3 ±4.9 | 6114.4 ±7.3 | 1.30 | — | — |
| raster 96px | Comfortaa-Regular-new | 15421.5 ±18.7 | 10684.9 ±12.8 | 1.44 | — | — |
| cmap | NotoNastaliqUrdu-Regular | 7881.7 ±12.5 | 9285.5 ±9.1 | 0.85 | 8732.4 ±11.5 | 0.90 |
| advance | NotoNastaliqUrdu-Regular | 3.5 ±0.0 | 46.1 ±0.1 | 0.08 | 28.6 ±0.0 | 0.12 |
| v advance | NotoNastaliqUrdu-Regular | 67.3 ±0.1 | — | — | 98.6 ±0.2 | 0.68 |
| v origin | NotoNastaliqUrdu-Regular | 200.5 ±0.2 | — | — | 226.8 ±0.4 | 0.88 |
| outline unscaled | NotoNastaliqUrdu-Regular | 1475.3 ±1.9 | 1328.9 ±2.2 | 1.11 | 1401.7 ±2.0 | 1.05 |
| outline 48px | NotoNastaliqUrdu-Regular | 1535.1 ±1.6 | 1615.9 ±1.7 | 0.95 | 1402.5 ±1.2 | 1.09 |
| autohint 16px normal | NotoNastaliqUrdu-Regular | 18243.1 ±40.4 | 7272.8 ±6.2 | 2.51 | — | — |
| autohint 16px light | NotoNastaliqUrdu-Regular | 17591.3 ±20.1 | 6740.8 ±4.0 | 2.61 | — | — |
| raster 12px | NotoNastaliqUrdu-Regular | 4424.7 ±3.3 | 3940.8 ±8.6 | 1.12 | — | — |
| raster 24px | NotoNastaliqUrdu-Regular | 6044.6 ±9.5 | 5350.5 ±5.8 | 1.13 | — | — |
| raster 48px | NotoNastaliqUrdu-Regular | 9652.7 ±16.0 | 8150.5 ±11.3 | 1.18 | — | — |
| raster 96px | NotoNastaliqUrdu-Regular | 18271.6 ±14.5 | 13990.8 ±14.4 | 1.31 | — | — |
| cmap | RobotoFlex-Variable | 7963.6 ±8.8 | 9435.9 ±14.8 | 0.84 | 9152.6 ±7.2 | 0.87 |
| advance | RobotoFlex-Variable | 3.0 ±0.0 | 38.5 ±0.1 | 0.08 | 23.9 ±0.0 | 0.12 |
| v advance | RobotoFlex-Variable | 65.1 ±0.1 | — | — | 64.4 ±0.1 | 1.01 |
| v origin | RobotoFlex-Variable | 190.6 ±0.4 | — | — | 173.3 ±0.2 | 1.10 |
| outline unscaled | RobotoFlex-Variable | 869.2 ±1.4 | 888.0 ±1.1 | 0.98 | 862.5 ±0.9 | 1.01 |
| outline 48px | RobotoFlex-Variable | 912.8 ±0.9 | 1057.3 ±1.1 | 0.86 | 863.0 ±0.8 | 1.06 |
| autohint 16px normal | RobotoFlex-Variable | 643821.4 ±843.5 | 4713.3 ±4.3 | 136.60 | — | — |
| autohint 16px light | RobotoFlex-Variable | 642452.6 ±373.0 | 3717.3 ±4.0 | 172.83 | — | — |
| raster 12px | RobotoFlex-Variable | 6785.3 ±12.0 | 5830.0 ±11.8 | 1.16 | — | — |
| raster 24px | RobotoFlex-Variable | 13260.3 ±29.0 | 10458.7 ±18.9 | 1.27 | — | — |
| raster 48px | RobotoFlex-Variable | 32529.6 ±55.9 | 21224.2 ±24.8 | 1.53 | — | — |
| raster 96px | RobotoFlex-Variable | 97402.9 ±65.6 | 52674.8 ±55.4 | 1.85 | — | — |
| cmap | SourceSerifVariable-Roman | 8742.2 ±22.8 | 8685.0 ±4.6 | 1.01 | 11659.5 ±25.1 | 0.75 |
| advance | SourceSerifVariable-Roman | 4.5 ±0.0 | 58.2 ±0.1 | 0.08 | 36.1 ±0.0 | 0.12 |
| v advance | SourceSerifVariable-Roman | 85.1 ±0.2 | — | — | 129.3 ±0.3 | 0.66 |
| v origin | SourceSerifVariable-Roman | 259.5 ±0.3 | — | — | 289.5 ±0.6 | 0.90 |
| outline unscaled | SourceSerifVariable-Roman | 1914.4 ±2.2 | 1843.2 ±3.6 | 1.04 | 1860.7 ±3.5 | 1.03 |
| outline 48px | SourceSerifVariable-Roman | 2015.8 ±4.5 | 2215.6 ±3.7 | 0.91 | 1860.6 ±3.1 | 1.08 |
| autohint 16px normal | SourceSerifVariable-Roman | 80124.9 ±61.2 | 10305.6 ±15.9 | 7.77 | — | — |
| autohint 16px light | SourceSerifVariable-Roman | 78215.3 ±117.7 | 8677.5 ±11.6 | 9.01 | — | — |
| raster 12px | SourceSerifVariable-Roman | 5463.8 ±5.6 | 4926.8 ±5.7 | 1.11 | — | — |
| raster 24px | SourceSerifVariable-Roman | 7502.0 ±7.7 | 6714.1 ±11.4 | 1.12 | — | — |
| raster 48px | SourceSerifVariable-Roman | 12059.1 ±22.8 | 10152.3 ±16.8 | 1.19 | — | — |
| raster 96px | SourceSerifVariable-Roman | 22227.6 ±35.7 | 17109.4 ±33.2 | 1.30 | — | — |
| HVAR item delta cached | RobotoFlex-Variable.ttf | 205.6 ±0.5 | — | — | — | — |
| HVAR item delta copied font | RobotoFlex-Variable.ttf | 1103.5 ±2.2 | — | — | — | — |
| HVAR item delta different font | RobotoFlex-Variable.ttf | 1111.8 ±2.0 | — | — | — | — |
| HVAR item delta cached | SourceSerifVariable-Roman.ttf | 131.3 ±0.2 | — | — | — | — |
| HVAR item delta copied font | SourceSerifVariable-Roman.ttf | 207.4 ±0.3 | — | — | — | — |
| HVAR item delta different font | SourceSerifVariable-Roman.ttf | 207.4 ±0.6 | — | — | — | — |
| MVAR item delta static default | SourceSerifVariable-Roman.ttf | 0.1 ±0.0 | — | — | — | — |
| HVAR item delta cached | AdobeVFPrototype.otf | 29.1 ±0.0 | — | — | — | — |
| HVAR item delta copied font | AdobeVFPrototype.otf | 50.7 ±0.1 | — | — | — | — |
| HVAR item delta different font | AdobeVFPrototype.otf | 50.8 ±0.1 | — | — | — | — |
| MVAR item delta static default | AdobeVFPrototype.otf | 0.3 ±0.0 | — | — | — | — |
| shaping en-thelittleprince.txt | Roboto-Regular | 72023.1 ±76.6 | — | — | 11049.2 ±24.1 | 6.52 |
| first shaping en-thelittleprince.txt | Roboto-Regular | 135.2 ±0.2 | — | — | 101.5 ±0.2 | 1.33 |
| shaping en-words.txt | Roboto-Regular | 93736.4 ±162.4 | — | — | 19151.8 ±23.6 | 4.89 |
| first shaping en-words.txt | Roboto-Regular | 80.8 ±0.1 | — | — | 90.6 ±0.1 | 0.89 |
| shaping react-dom.txt | SourceSerifVariable-Roman | 554381.5 ±1092.3 | — | — | 149210.5 ±265.6 | 3.72 |
| first shaping react-dom.txt | SourceSerifVariable-Roman | 38.1 ±0.1 | — | — | 28.6 ±0.1 | 1.33 |
| shaping hi-words.txt | NotoSansDevanagari-Regular | 100143.8 ±171.0 | — | — | 47631.2 ±54.6 | 2.10 |
| first shaping hi-words.txt | NotoSansDevanagari-Regular | 104.4 ±0.2 | — | — | 78.4 ±0.1 | 1.33 |
| shaping fa-thelittleprince.txt | Amiri-Regular | 164010.2 ±155.3 | — | — | 73928.7 ±82.0 | 2.22 |
| first shaping fa-thelittleprince.txt | Amiri-Regular | 217.2 ±0.7 | — | — | 89.8 ±0.2 | 2.42 |
| shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 471697.6 ±487.3 | — | — | 117808.2 ±165.6 | 4.00 |
| first shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 405.9 ±1.0 | — | — | 3215.3 ±5.2 | 0.13 |
| shaping fa-words.txt | NotoNastaliqUrdu-Regular | 520248.9 ±741.2 | — | — | 150130.9 ±181.5 | 3.47 |
| first shaping fa-words.txt | NotoNastaliqUrdu-Regular | 339.0 ±0.7 | — | — | 3190.5 ±3.0 | 0.11 |
| shaping fa-thelittleprince.txt | Gulzar-Regular | 7405407.4 ±7693.3 | — | — | 1934641.7 ±3578.2 | 3.83 |
| first shaping fa-thelittleprince.txt | Gulzar-Regular | 3208.5 ±6.7 | — | — | 3135.0 ±9.9 | 1.02 |
| shaping fa-words.txt | Gulzar-Regular | 5349686.9 ±6875.9 | — | — | 1404323.1 ±2756.8 | 3.81 |
| first shaping fa-words.txt | Gulzar-Regular | 2146.1 ±7.3 | — | — | 2742.3 ±10.2 | 0.78 |
| shaping duployan.txt | NotoSansDuployan-Regular | 10917810.5 ±8925.8 | — | — | 3221032.1 ±4788.5 | 3.39 |
| first shaping duployan.txt | NotoSansDuployan-Regular | 38563.0 ±70.7 | — | — | 11997.1 ±30.9 | 3.21 |
| shaping ja-runs.txt | Mplus1p-Regular | 58706.7 ±69.8 | — | — | 36851.4 ±52.7 | 1.59 |
| first shaping ja-runs.txt | Mplus1p-Regular | 32.5 ±0.1 | — | — | 28.8 ±0.1 | 1.13 |
| shaping ja-runs.txt TTB | Mplus1p-Regular | 80037.1 ±167.1 | — | — | 50132.2 ±126.6 | 1.60 |
| first shaping ja-runs.txt TTB | Mplus1p-Regular | 32.2 ±0.1 | — | — | 18.3 ±0.1 | 1.76 |
| shaping role-default-und | extra/arabic | 5.0 ±0.0 | — | — | 3.0 ±0.0 | 1.67 |
| first shaping role-default-und | extra/arabic | 63.6 ±0.2 | — | — | 41.0 ±0.1 | 1.55 |
| shaping role-default-und | extra/devanagari | 6.1 ±0.0 | — | — | 3.6 ±0.0 | 1.71 |
| first shaping role-default-und | extra/devanagari | 203.7 ±0.6 | — | — | 1513.2 ±6.0 | 0.13 |
| shaping role-default-und | extra/khmer | 3.2 ±0.0 | — | — | 2.1 ±0.0 | 1.52 |
| first shaping role-default-und | extra/khmer | 79.7 ±0.2 | — | — | 46.7 ±0.1 | 1.70 |
| shaping role-default-und | extra/myanmar | 6.8 ±0.0 | — | — | 3.4 ±0.0 | 2.01 |
| first shaping role-default-und | extra/myanmar | 202.7 ±0.6 | — | — | 102.2 ±0.2 | 1.98 |
| shaping role-default-und | extra/balinese | 28.0 ±0.0 | — | — | 12.2 ±0.0 | 2.30 |
| first shaping role-default-und | extra/balinese | 266.2 ±0.9 | — | — | 92.0 ±0.2 | 2.89 |
| shaping role-default-und | extra/hebrew | 4.3 ±0.0 | — | — | 2.6 ±0.0 | 1.66 |
| first shaping role-default-und | extra/hebrew | 27.4 ±0.1 | — | — | 21.2 ±0.1 | 1.29 |
| shaping role-default-und | extra/source-serif | 4.0 ±0.0 | — | — | 1.4 ±0.0 | 2.78 |
| first shaping role-default-und | extra/source-serif | 69.2 ±0.2 | — | — | 39.7 ±0.1 | 1.74 |
| shaping role-default-und TTB | extra/source-han | 1.3 ±0.0 | — | — | 0.9 ±0.0 | 1.48 |
| first shaping role-default-und TTB | extra/source-han | 148.1 ±0.3 | — | — | 55.7 ±0.2 | 2.66 |
| shaping role-default-und | extra/amstelvar | 1.7 ±0.0 | — | — | 1.0 ±0.0 | 1.74 |
| first shaping role-default-und | extra/amstelvar | 8.0 ±0.0 | — | — | 20.3 ±0.0 | 0.39 |
| shaping react-dom.txt wght=500 | SourceSerifVariable-Roman | 765407.4 ±888.4 | — | — | 166961.6 ±135.5 | 4.58 |
| subset (42 glyphs, retain-gids) | Roboto-Regular | 447.2 ±1.2 | — | — | 231.5 ±1.8 | 1.93 |
| subset (2322 characters) | Roboto-Regular | 544.3 ±1.8 | — | — | 254.9 ±1.1 | 2.14 |
| subset prepared (42 glyphs, retain-gids) | Roboto-Regular | 285.5 ±1.3 | — | — | 160.0 ±0.9 | 1.78 |
| subset prepared (2322 characters) | Roboto-Regular | 429.3 ±1.7 | — | — | 190.3 ±0.6 | 2.26 |
| preprocess | Roboto-Regular | 348.5 ±0.5 | — | — | 1302.4 ±3.6 | 0.27 |
| subset (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 49190.1 ±194.7 | — | — | 26498.0 ±378.0 | 1.86 |
| subset (2322 characters) | SourceHanSans-Regular_subset | 47650.1 ±178.0 | — | — | 26487.5 ±204.5 | 1.80 |
| subset prepared (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 16142.4 ±304.0 | — | — | 8536.7 ±219.2 | 1.89 |
| subset prepared (2322 characters) | SourceHanSans-Regular_subset | 14456.5 ±310.6 | — | — | 8001.2 ±137.0 | 1.81 |
| preprocess | SourceHanSans-Regular_subset | 106119.4 ±843.9 | — | — | 99675.0 ±821.4 | 1.06 |
| subset (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 182.3 ±0.4 | — | — | 281.8 ±0.6 | 0.65 |
| subset (2322 characters) | NotoNastaliqUrdu-Bold | 284.7 ±0.8 | — | — | 298.0 ±0.8 | 0.96 |
| subset prepared (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 149.0 ±0.5 | — | — | 112.8 ±0.2 | 1.32 |
| subset prepared (2322 characters) | NotoNastaliqUrdu-Bold | 256.4 ±0.4 | — | — | 133.5 ±0.4 | 1.92 |
| preprocess | NotoNastaliqUrdu-Bold | 87.3 ±0.1 | — | — | 24890.7 ±149.1 | 0.00 |
| subset unicode range 10 | Roboto-Regular.ttf | 112.6 ±0.3 | — | — | 75.5 ±0.2 | 1.49 |
| subset unicode range 10, retain-gids | Roboto-Regular.ttf | 112.7 ±0.3 | — | — | 75.5 ±0.2 | 1.49 |
| subset unicode range 64 | Roboto-Regular.ttf | 292.8 ±0.6 | — | — | 172.8 ±0.5 | 1.69 |
| subset unicode range 64, retain-gids | Roboto-Regular.ttf | 307.1 ±0.9 | — | — | 178.2 ±0.4 | 1.72 |
| subset unicode range 512 | Roboto-Regular.ttf | 1507.9 ±10.2 | — | — | 729.0 ±1.9 | 2.07 |
| subset unicode range 512, retain-gids | Roboto-Regular.ttf | 1521.5 ±3.4 | — | — | 742.0 ±1.6 | 2.05 |
| subset unicode range 1000 | Roboto-Regular.ttf | 2169.2 ±9.7 | — | — | 1047.7 ±2.3 | 2.07 |
| subset unicode range 1000, retain-gids | Roboto-Regular.ttf | 2203.8 ±3.4 | — | — | 1055.8 ±2.3 | 2.09 |
| subset unicode range 10 | Amiri-Regular.ttf | 265.5 ±0.8 | — | — | 132.7 ±0.5 | 2.00 |
| subset unicode range 10, retain-gids | Amiri-Regular.ttf | 259.9 ±1.0 | — | — | 132.7 ±0.4 | 1.96 |
| subset unicode range 64 | Amiri-Regular.ttf | 516.5 ±2.3 | — | — | 254.4 ±1.1 | 2.03 |
| subset unicode range 64, retain-gids | Amiri-Regular.ttf | 673.7 ±1.2 | — | — | 315.5 ±0.7 | 2.14 |
| subset unicode range 512 | Amiri-Regular.ttf | 7344.8 ±15.8 | — | — | 4386.6 ±15.6 | 1.67 |
| subset unicode range 512, retain-gids | Amiri-Regular.ttf | 7557.7 ±19.5 | — | — | 4383.4 ±7.6 | 1.72 |
| subset unicode range 4096 | Amiri-Regular.ttf | 12012.6 ±17.3 | — | — | 6979.3 ±15.0 | 1.72 |
| subset unicode range 4096, retain-gids | Amiri-Regular.ttf | 12023.2 ±14.2 | — | — | 7010.0 ±11.4 | 1.72 |
| subset unicode range 10 | NotoNastaliqUrdu-Regular.ttf | 126.5 ±0.2 | — | — | 97.4 ±0.3 | 1.30 |
| subset unicode range 10, retain-gids | NotoNastaliqUrdu-Regular.ttf | 153.1 ±0.4 | — | — | 108.0 ±0.3 | 1.42 |
| subset unicode range 64 | NotoNastaliqUrdu-Regular.ttf | 40905.0 ±59.4 | — | — | 4264.9 ±3.9 | 9.59 |
| subset unicode range 64, retain-gids | NotoNastaliqUrdu-Regular.ttf | 40994.6 ±71.6 | — | — | 4278.4 ±4.1 | 9.58 |
| subset unicode range 512 | NotoNastaliqUrdu-Regular.ttf | 141467.6 ±282.9 | — | — | 55182.3 ±151.0 | 2.56 |
| subset unicode range 512, retain-gids | NotoNastaliqUrdu-Regular.ttf | 141689.8 ±325.9 | — | — | 54992.6 ±192.7 | 2.58 |
| subset unicode range 1400 | NotoNastaliqUrdu-Regular.ttf | 141669.0 ±315.3 | — | — | 54907.6 ±171.9 | 2.58 |
| subset unicode range 1400, retain-gids | NotoNastaliqUrdu-Regular.ttf | 141438.1 ±247.6 | — | — | 55006.4 ±212.8 | 2.57 |
| subset unicode range 10 | NotoSansDevanagari-Regular.ttf | 124.1 ±0.2 | — | — | 94.9 ±0.2 | 1.31 |
| subset unicode range 10, retain-gids | NotoSansDevanagari-Regular.ttf | 143.3 ±0.4 | — | — | 102.6 ±0.2 | 1.40 |
| subset unicode range 64 | NotoSansDevanagari-Regular.ttf | 323.6 ±0.7 | — | — | 212.3 ±0.4 | 1.52 |
| subset unicode range 64, retain-gids | NotoSansDevanagari-Regular.ttf | 342.5 ±0.8 | — | — | 219.5 ±0.4 | 1.56 |
| subset unicode range 512 | NotoSansDevanagari-Regular.ttf | 6022.4 ±9.0 | — | — | 2817.0 ±2.3 | 2.14 |
| subset unicode range 512, retain-gids | NotoSansDevanagari-Regular.ttf | 6017.0 ±5.5 | — | — | 2824.8 ±4.9 | 2.13 |
| subset unicode range 1000 | NotoSansDevanagari-Regular.ttf | 6017.8 ±7.5 | — | — | 2819.0 ±4.3 | 2.13 |
| subset unicode range 1000, retain-gids | NotoSansDevanagari-Regular.ttf | 6021.2 ±6.7 | — | — | 2819.4 ±3.7 | 2.14 |
| subset unicode range 10 | Mplus1p-Regular.ttf | 99.6 ±0.3 | — | — | 74.4 ±0.1 | 1.34 |
| subset unicode range 10, retain-gids | Mplus1p-Regular.ttf | 99.5 ±0.3 | — | — | 72.8 ±0.2 | 1.37 |
| subset unicode range 64 | Mplus1p-Regular.ttf | 264.7 ±0.7 | — | — | 159.9 ±0.2 | 1.66 |
| subset unicode range 64, retain-gids | Mplus1p-Regular.ttf | 264.7 ±0.6 | — | — | 160.4 ±0.4 | 1.65 |
| subset unicode range 512 | Mplus1p-Regular.ttf | 944.0 ±3.0 | — | — | 456.1 ±1.3 | 2.07 |
| subset unicode range 512, retain-gids | Mplus1p-Regular.ttf | 1207.2 ±5.1 | — | — | 572.1 ±1.2 | 2.11 |
| subset unicode range 4096 | Mplus1p-Regular.ttf | 6432.7 ±16.0 | — | — | 2901.4 ±8.3 | 2.22 |
| subset unicode range 4096, retain-gids | Mplus1p-Regular.ttf | 6596.7 ±14.6 | — | — | 2970.2 ±7.1 | 2.22 |
| subset unicode range 10000 | Mplus1p-Regular.ttf | 14009.0 ±56.0 | — | — | 5941.2 ±8.7 | 2.36 |
| subset unicode range 10000, retain-gids | Mplus1p-Regular.ttf | 13944.8 ±64.3 | — | — | 5895.0 ±17.4 | 2.37 |
| subset unicode range 10 | SourceHanSans-Regular_subset.otf | 228.1 ±1.0 | — | — | 115.7 ±0.3 | 1.97 |
| subset unicode range 10, retain-gids | SourceHanSans-Regular_subset.otf | 1535.9 ±9.9 | — | — | 395.1 ±1.0 | 3.89 |
| subset unicode range 64 | SourceHanSans-Regular_subset.otf | 405.6 ±1.5 | — | — | 200.4 ±0.5 | 2.02 |
| subset unicode range 64, retain-gids | SourceHanSans-Regular_subset.otf | 1722.1 ±8.8 | — | — | 478.0 ±1.1 | 3.60 |
| subset unicode range 512 | SourceHanSans-Regular_subset.otf | 2058.4 ±4.9 | — | — | 1287.6 ±5.9 | 1.60 |
| subset unicode range 512, retain-gids | SourceHanSans-Regular_subset.otf | 3335.8 ±10.4 | — | — | 1559.1 ±5.4 | 2.14 |
| subset unicode range 4096 | SourceHanSans-Regular_subset.otf | 29362.3 ±585.5 | — | — | 13986.7 ±229.3 | 2.10 |
| subset unicode range 4096, retain-gids | SourceHanSans-Regular_subset.otf | 29564.9 ±650.3 | — | — | 15082.8 ±495.7 | 1.96 |
| subset unicode range 10000 | SourceHanSans-Regular_subset.otf | 37335.7 ±338.4 | — | — | 18361.7 ±667.1 | 2.03 |
| subset unicode range 10000, retain-gids | SourceHanSans-Regular_subset.otf | 35454.7 ±728.2 | — | — | 18364.3 ±624.5 | 1.93 |
| subset unicode range 10 | SourceSansPro-Regular.otf | 215.3 ±0.5 | — | — | 124.8 ±0.3 | 1.73 |
| subset unicode range 10, retain-gids | SourceSansPro-Regular.otf | 690.0 ±2.0 | — | — | 243.2 ±0.6 | 2.84 |
| subset unicode range 64 | SourceSansPro-Regular.otf | 477.1 ±1.9 | — | — | 270.2 ±0.9 | 1.77 |
| subset unicode range 64, retain-gids | SourceSansPro-Regular.otf | 1009.6 ±1.5 | — | — | 398.2 ±0.9 | 2.54 |
| subset unicode range 512 | SourceSansPro-Regular.otf | 2181.4 ±4.9 | — | — | 1080.6 ±1.9 | 2.02 |
| subset unicode range 512, retain-gids | SourceSansPro-Regular.otf | 2581.6 ±7.0 | — | — | 1192.7 ±2.5 | 2.16 |
| subset unicode range 2000 | SourceSansPro-Regular.otf | 4653.0 ±8.6 | — | — | 2189.6 ±2.6 | 2.13 |
| subset unicode range 2000, retain-gids | SourceSansPro-Regular.otf | 4815.2 ±8.9 | — | — | 2235.8 ±3.8 | 2.15 |
