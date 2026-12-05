# post-compatibility-baseline の計測（CI、linux-x64、2026-12-04）

[ADR 0080](../adr/0080-ci-benchmark-records.md) のワークフローで取った記録である。
時間は1回あたりの中央値（±中央絶対偏差）、単位はマイクロ秒で、比が1未満なら sofel が速い。

## 環境

| 項目 | 値 |
| --- | --- |
| ランナーのイメージと版 | ubuntu26 20261129.15.1 |
| OS の名前と版 | Ubuntu 26.04.1 LTS |
| CPU の名前 | AMD EPYC 7763 64-Core Processor |
| 論理 CPU の数 | 4 |
| メモリ | 16366624 kB |
| 計測の直前の負荷平均 |  15:48:24 up 2 min,  0 users,  load average: 4.27, 1.91, 0.74 |
| Rust の版 | rustc 1.99.1 (58cf8f9c3 2026-10-13) |
| C と C++ のコンパイラの版 | cc: cc (Ubuntu 15.2.0-16ubuntu1) 15.2.0; c++: c++ (Ubuntu 15.2.0-16ubuntu1) 15.2.0 |
| wasmtime の版 | wasmtime 51.0.0 (32656dc48 2026-11-20) |
| wasi-sdk の版 | wasi-sdk-34 |
| FreeType と HarfBuzz の版 | harfbuzz 3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372, freetype 37515cf56ba3349656049edbed89ffc6f6466f2d |
| sofel のコミット | cf5660ad430d03f47fdf7d9cfa9a24dcb160354c |
| 実行の URL | https://github.com/tett23/sofel/actions/runs/47350971500 |

## ネイティブ

| 項目 | フォント | sofel (µs) | FreeType (µs) | sofel ÷ FreeType | HarfBuzz (µs) | sofel ÷ HarfBuzz |
|---|---|---:|---:|---:|---:|---:|
| location wght=500 | RobotoFlex-Variable | 20.2 ±0.9 | 0.0 ±0.0 | 1080.90 | 0.4 ±0.0 | 46.89 |
| box wght=500 | RobotoFlex-Variable | 6233.3 ±10.5 | — | — | 1940.1 ±3.3 | 3.21 |
| location with reference queries wght=499/500 | RobotoFlex-Variable | 21.3 ±0.0 | 1.9 ±0.0 | 11.48 | 3.0 ±0.0 | 7.15 |
| advance wght=500 | RobotoFlex-Variable | 145.7 ±0.1 | 64.9 ±0.1 | 2.25 | 80.0 ±0.1 | 1.82 |
| outline unscaled wght=500 | RobotoFlex-Variable | 5567.7 ±16.3 | 1528.9 ±2.7 | 3.64 | 1236.5 ±1.2 | 4.50 |
| outline 48px wght=500 | RobotoFlex-Variable | 5699.2 ±24.7 | 1668.3 ±3.4 | 3.42 | 1238.7 ±3.5 | 4.60 |
| raster 24px wght=500 | RobotoFlex-Variable | 14499.0 ±15.1 | 9740.1 ±17.9 | 1.49 | — | — |
| location wght=500 | SourceSerifVariable-Roman | 1.3 ±0.0 | 0.0 ±0.0 | 120.98 | 0.1 ±0.0 | 15.93 |
| box wght=500 | SourceSerifVariable-Roman | 4073.1 ±7.8 | — | — | 1219.4 ±0.9 | 3.34 |
| location with reference queries wght=499/500 | SourceSerifVariable-Roman | 1.2 ±0.0 | 0.8 ±0.0 | 1.57 | 1.6 ±0.0 | 0.80 |
| advance wght=500 | SourceSerifVariable-Roman | 117.4 ±0.1 | 43.3 ±0.0 | 2.71 | 56.1 ±0.1 | 2.09 |
| outline unscaled wght=500 | SourceSerifVariable-Roman | 4268.9 ±7.9 | 2087.1 ±2.9 | 2.05 | 1384.1 ±1.4 | 3.08 |
| outline 48px wght=500 | SourceSerifVariable-Roman | 4581.6 ±7.2 | 2343.8 ±3.0 | 1.95 | 1382.8 ±3.9 | 3.31 |
| raster 24px wght=500 | SourceSerifVariable-Roman | 8468.8 ±10.9 | 6329.5 ±18.7 | 1.34 | — | — |
| location wght=500 | AdobeVFPrototype | 18.6 ±0.1 | 0.0 ±0.0 | 1652.41 | 0.1 ±0.0 | 168.05 |
| box wght=500 | AdobeVFPrototype | 1528.3 ±1.6 | — | — | 1542.3 ±1.5 | 0.99 |
| location with reference queries wght=499/500 | AdobeVFPrototype | 18.2 ±0.0 | 7.7 ±0.0 | 2.37 | 4.7 ±0.0 | 3.85 |
| advance wght=500 | AdobeVFPrototype | 25.7 ±0.0 | 10.0 ±0.0 | 2.58 | 7.6 ±0.0 | 3.40 |
| outline unscaled wght=500 | AdobeVFPrototype | 5388.7 ±11.8 | 1819.8 ±1.9 | 2.96 | 1509.2 ±1.5 | 3.57 |
| outline 48px wght=500 | AdobeVFPrototype | 5392.5 ±14.3 | 1858.4 ±1.4 | 2.90 | 1507.3 ±4.3 | 3.58 |
| raster 24px wght=500 | AdobeVFPrototype | 6276.8 ±8.2 | 2733.0 ±3.5 | 2.30 | — | — |
| Unicode properties (1682970 characters) | perf/texts | 14748.5 ±21.6 | — | — | 18344.4 ±12.7 | 0.80 |
| cmap | extra/arabic | 0.2 ±0.0 | 0.1 ±0.0 | 1.14 | 0.2 ±0.0 | 0.99 |
| advance | extra/arabic | 0.1 ±0.0 | 2.6 ±0.0 | 0.05 | 1.1 ±0.0 | 0.12 |
| outline unscaled sampled | extra/arabic | 81.8 ±0.5 | 61.8 ±0.1 | 1.32 | — | — |
| cmap | extra/devanagari | 0.2 ±0.0 | 0.1 ±0.0 | 1.19 | 0.1 ±0.0 | 1.01 |
| advance | extra/devanagari | 0.1 ±0.0 | 2.6 ±0.0 | 0.05 | 1.1 ±0.0 | 0.12 |
| outline unscaled sampled | extra/devanagari | 89.9 ±0.2 | 69.4 ±0.2 | 1.30 | — | — |
| cmap | extra/khmer | 0.2 ±0.0 | 0.1 ±0.0 | 1.19 | 0.1 ±0.0 | 1.18 |
| advance | extra/khmer | 0.1 ±0.0 | 2.6 ±0.0 | 0.05 | 1.1 ±0.0 | 0.12 |
| outline unscaled sampled | extra/khmer | 81.2 ±0.2 | 62.6 ±0.2 | 1.30 | — | — |
| cmap | extra/myanmar | 0.2 ±0.0 | 0.1 ±0.0 | 1.15 | 0.1 ±0.0 | 1.19 |
| advance | extra/myanmar | 0.1 ±0.0 | 2.6 ±0.0 | 0.05 | 1.1 ±0.0 | 0.12 |
| outline unscaled sampled | extra/myanmar | 98.3 ±0.2 | 75.2 ±0.2 | 1.31 | — | — |
| cmap | extra/balinese | 0.2 ±0.0 | 0.1 ±0.0 | 1.18 | 0.1 ±0.0 | 1.15 |
| advance | extra/balinese | 0.1 ±0.0 | 2.6 ±0.0 | 0.05 | 1.1 ±0.0 | 0.12 |
| outline unscaled sampled | extra/balinese | 127.6 ±0.1 | 93.3 ±0.2 | 1.37 | — | — |
| cmap | extra/hebrew | 0.2 ±0.0 | 0.1 ±0.0 | 1.16 | 0.1 ±0.0 | 1.16 |
| advance | extra/hebrew | 0.1 ±0.0 | 2.6 ±0.0 | 0.05 | 1.1 ±0.0 | 0.12 |
| outline unscaled sampled | extra/hebrew | 54.3 ±0.1 | 48.7 ±0.1 | 1.12 | — | — |
| cmap | extra/source-serif | 0.2 ±0.0 | 0.2 ±0.0 | 1.09 | 0.2 ±0.0 | 1.02 |
| advance | extra/source-serif | 0.1 ±0.0 | 2.4 ±0.0 | 0.05 | 1.1 ±0.0 | 0.12 |
| outline unscaled sampled | extra/source-serif | 3434.0 ±31.8 | 1074.5 ±2.0 | 3.20 | — | — |
| cmap | extra/stix-math | 0.2 ±0.0 | 0.2 ±0.0 | 1.16 | 0.2 ±0.0 | 0.89 |
| advance | extra/stix-math | 0.1 ±0.0 | 2.5 ±0.0 | 0.05 | 1.1 ±0.0 | 0.12 |
| outline unscaled sampled | extra/stix-math | 359.2 ±3.2 | 468.8 ±0.6 | 0.77 | — | — |
| MATH constants | extra/stix-math | 0.1 ±0.0 | — | — | 0.4 ±0.0 | 0.38 |
| cmap | extra/source-han | 0.2 ±0.0 | 0.2 ±0.0 | 1.10 | 0.2 ±0.0 | 1.13 |
| advance | extra/source-han | 0.1 ±0.0 | 2.4 ±0.0 | 0.05 | 1.1 ±0.0 | 0.12 |
| outline unscaled sampled | extra/source-han | 372.5 ±1.5 | 282.0 ±0.8 | 1.32 | — | — |
| vertical advance | extra/source-han | 1.0 ±0.0 | — | — | 1.2 ±0.0 | 0.85 |
| cmap | extra/amstelvar | 0.2 ±0.0 | 0.1 ±0.0 | 1.11 | 0.2 ±0.0 | 0.97 |
| advance | extra/amstelvar | 0.1 ±0.0 | 2.6 ±0.0 | 0.05 | 1.1 ±0.0 | 0.12 |
| outline unscaled sampled | extra/amstelvar | 96.9 ±0.2 | 89.1 ±0.2 | 1.09 | — | — |
| cmap | extra/color-cff | 0.1 ±0.0 | 0.1 ±0.0 | 1.52 | 0.1 ±0.0 | 1.16 |
| advance | extra/color-cff | 0.0 ±0.0 | 0.6 ±0.0 | 0.05 | 0.3 ±0.0 | 0.12 |
| outline unscaled sampled | extra/color-cff | 18.9 ±0.0 | 15.7 ±0.0 | 1.21 | — | — |
| cmap | extra/color-sbix | 0.1 ±0.0 | 0.1 ±0.0 | 1.53 | 0.1 ±0.0 | 1.23 |
| advance | extra/color-sbix | 0.0 ±0.0 | 0.6 ±0.0 | 0.05 | 0.2 ±0.0 | 0.12 |
| outline unscaled sampled | extra/color-sbix | 1.8 ±0.0 | 2.7 ±0.0 | 0.66 | — | — |
| cmap | extra/color-svg | 0.1 ±0.0 | 0.1 ±0.0 | 1.52 | 0.1 ±0.0 | 1.23 |
| advance | extra/color-svg | 0.0 ±0.0 | 0.6 ±0.0 | 0.05 | 0.2 ±0.0 | 0.12 |
| outline unscaled sampled | extra/color-svg | 1.8 ±0.0 | 2.7 ±0.0 | 0.66 | — | — |
| outline unscaled | SourceSansPro-Regular | 5868.8 ±10.9 | 5589.2 ±9.3 | 1.05 | 2079.3 ±2.9 | 2.82 |
| outline 48px | SourceSansPro-Regular | 5927.2 ±10.2 | 5806.5 ±8.8 | 1.02 | 2089.6 ±6.3 | 2.84 |
| autohint 16px normal | SourceSansPro-Regular | 14608.5 ±23.7 | 12060.3 ±27.5 | 1.21 | — | — |
| autohint 16px light | SourceSansPro-Regular | 13133.1 ±34.1 | 10855.9 ±35.3 | 1.21 | — | — |
| raster 12px | SourceSansPro-Regular | 8711.9 ±12.5 | 8170.1 ±20.6 | 1.07 | — | — |
| raster 24px | SourceSansPro-Regular | 10303.1 ±11.1 | 9516.5 ±27.2 | 1.08 | — | — |
| raster 48px | SourceSansPro-Regular | 13743.7 ±11.6 | 12533.0 ±23.4 | 1.10 | — | — |
| raster 96px | SourceSansPro-Regular | 21218.7 ±31.0 | 17759.9 ±28.1 | 1.19 | — | — |
| open (FreeType) | SourceSansPro-Regular | 10.2 ±0.1 | 28.9 ±0.1 | 0.35 | — | — |
| glyph extents | SourceSansPro-Regular | 2180.7 ±2.7 | — | — | 2099.2 ±2.0 | 1.04 |
| open (HarfBuzz) | SourceSansPro-Regular | 1.6 ±0.0 | — | — | 2.8 ±0.0 | 0.58 |
| glyph names | SourceSansPro-Regular | 39.8 ±0.0 | — | — | 187.0 ±0.2 | 0.21 |
| glyph from name | SourceSansPro-Regular | 988.1 ±0.8 | — | — | 409.0 ±0.7 | 2.42 |
| outline unscaled | NotoSerifMyanmar-Regular | 2745.7 ±3.1 | 2409.1 ±3.3 | 1.14 | 1143.7 ±6.7 | 2.40 |
| outline 48px | NotoSerifMyanmar-Regular | 2824.3 ±5.0 | 2531.2 ±2.5 | 1.12 | 1149.3 ±2.3 | 2.46 |
| autohint 16px normal | NotoSerifMyanmar-Regular | 7772.6 ±7.8 | 6447.3 ±15.2 | 1.21 | — | — |
| autohint 16px light | NotoSerifMyanmar-Regular | 7312.3 ±10.9 | 6038.7 ±15.0 | 1.21 | — | — |
| raster 12px | NotoSerifMyanmar-Regular | 4684.2 ±9.5 | 4279.4 ±6.8 | 1.09 | — | — |
| raster 24px | NotoSerifMyanmar-Regular | 5806.0 ±3.2 | 5440.8 ±10.6 | 1.07 | — | — |
| raster 48px | NotoSerifMyanmar-Regular | 8431.4 ±14.2 | 8160.3 ±18.5 | 1.03 | — | — |
| raster 96px | NotoSerifMyanmar-Regular | 14493.1 ±23.9 | 13074.1 ±41.5 | 1.11 | — | — |
| open (FreeType) | NotoSerifMyanmar-Regular | 5.7 ±0.0 | 15.2 ±0.1 | 0.37 | — | — |
| glyph extents | NotoSerifMyanmar-Regular | 1193.4 ±4.2 | — | — | 1212.8 ±1.1 | 0.98 |
| open (HarfBuzz) | NotoSerifMyanmar-Regular | 1.1 ±0.0 | — | — | 2.5 ±0.0 | 0.45 |
| glyph names | NotoSerifMyanmar-Regular | 16.2 ±0.0 | — | — | 16.3 ±0.0 | 0.99 |
| glyph from name | NotoSerifMyanmar-Regular | 187.4 ±0.2 | — | — | 53.3 ±0.1 | 3.52 |
| outline unscaled | AdobeVFPrototype | 5441.6 ±19.5 | 1819.7 ±1.5 | 2.99 | 1442.5 ±1.8 | 3.77 |
| outline 48px | AdobeVFPrototype | 5493.6 ±19.5 | 1862.6 ±3.6 | 2.95 | 1442.3 ±0.7 | 3.81 |
| autohint 16px normal | AdobeVFPrototype | 7035.9 ±18.4 | 3129.4 ±17.3 | 2.25 | — | — |
| autohint 16px light | AdobeVFPrototype | 6644.3 ±12.2 | 2800.5 ±3.9 | 2.37 | — | — |
| raster 12px | AdobeVFPrototype | 6030.1 ±20.4 | 2392.6 ±9.7 | 2.52 | — | — |
| raster 24px | AdobeVFPrototype | 6334.0 ±10.0 | 2754.2 ±20.7 | 2.30 | — | — |
| raster 48px | AdobeVFPrototype | 7009.9 ±15.4 | 3444.2 ±21.1 | 2.04 | — | — |
| raster 96px | AdobeVFPrototype | 8348.8 ±15.9 | 4644.4 ±9.5 | 1.80 | — | — |
| open (FreeType) | AdobeVFPrototype | 8.1 ±0.0 | 14.6 ±0.0 | 0.55 | — | — |
| glyph extents | AdobeVFPrototype | 1427.6 ±3.3 | — | — | 1531.8 ±1.4 | 0.93 |
| open (HarfBuzz) | AdobeVFPrototype | 2.5 ±0.0 | — | — | 3.2 ±0.0 | 0.78 |
| outline unscaled | SourceHanSans-Regular_subset | 68764.3 ±197.0 | 72033.5 ±92.5 | 0.95 | 25843.5 ±34.3 | 2.66 |
| outline 48px | SourceHanSans-Regular_subset | 70475.0 ±217.5 | 74427.3 ±63.3 | 0.95 | 25871.6 ±39.5 | 2.72 |
| autohint 16px normal | SourceHanSans-Regular_subset | 217279.5 ±261.9 | 204914.5 ±966.2 | 1.06 | — | — |
| autohint 16px light | SourceHanSans-Regular_subset | 218047.1 ±500.7 | 202581.8 ±234.6 | 1.08 | — | — |
| raster 12px | SourceHanSans-Regular_subset | 103312.7 ±137.5 | 111202.8 ±242.1 | 0.93 | — | — |
| raster 24px | SourceHanSans-Regular_subset | 127224.6 ±140.7 | 137237.6 ±210.1 | 0.93 | — | — |
| raster 48px | SourceHanSans-Regular_subset | 176958.4 ±160.4 | 185311.4 ±179.6 | 0.95 | — | — |
| raster 96px | SourceHanSans-Regular_subset | 288103.2 ±208.8 | 276391.8 ±153.0 | 1.04 | — | — |
| cid | SourceHanSans-Regular_subset | 221.8 ±0.1 | 437.7 ±2.1 | 0.51 | — | — |
| cid (no index) | SourceHanSans-Regular_subset | 204972.0 ±521.1 | 445.5 ±0.3 | 460.13 | — | — |
| open (FreeType) | SourceHanSans-Regular_subset | 68.4 ±0.1 | 114.2 ±0.6 | 0.60 | — | — |
| glyph extents | SourceHanSans-Regular_subset | 30468.5 ±53.8 | — | — | 26668.8 ±58.5 | 1.14 |
| open (HarfBuzz) | SourceHanSans-Regular_subset | 8.0 ±0.0 | — | — | 8.0 ±0.0 | 1.00 |
| glyph color format | extra/color-cff | 2.5 ±0.0 | — | — | 0.4 ±0.0 | 5.62 |
| COLRv1 paint | extra/color-cff | 5.7 ±0.0 | 1.0 ±0.0 | 5.51 | 2.3 ±0.0 | 2.49 |
| COLRv1 recording | extra/color-cff | 6.0 ±0.0 | — | — | — | — |
| color glyph extents | extra/color-cff | 13.0 ±0.0 | — | — | 4.3 ±0.0 | 3.05 |
| glyph color format | extra/color-sbix | 2.0 ±0.0 | — | — | 0.3 ±0.0 | 6.11 |
| bitmap data 16 ppem | extra/color-sbix | 4.8 ±0.0 | — | — | 3.6 ±0.0 | 1.33 |
| bitmap data 109 ppem | extra/color-sbix | 4.8 ±0.0 | — | — | 3.6 ±0.0 | 1.33 |
| bitmap data 136 ppem | extra/color-sbix | 4.9 ±0.0 | — | — | 4.0 ±0.1 | 1.23 |
| bitmap data 0 ppem | extra/color-sbix | 4.9 ±0.0 | — | — | 3.9 ±0.1 | 1.26 |
| color glyph extents | extra/color-sbix | 2.8 ±0.0 | — | — | 2.1 ±0.0 | 1.34 |
| glyph color format | extra/color-svg | 1.5 ±0.0 | — | — | 0.3 ±0.0 | 4.60 |
| SVG documents | extra/color-svg | 1.0 ±0.0 | — | — | 0.5 ±0.0 | 2.17 |
| color glyph extents | extra/color-svg | 2.0 ±0.0 | — | — | 0.9 ±0.0 | 2.17 |
| glyph color format | TwemojiMozilla.subset | 0.6 ±0.0 | — | — | 0.1 ±0.0 | 7.06 |
| COLRv0 layers | TwemojiMozilla.subset | 0.3 ±0.0 | 0.1 ±0.0 | 4.01 | 0.1 ±0.0 | 2.13 |
| COLRv0 raster 12px | TwemojiMozilla.subset | 35.5 ±0.1 | 21.2 ±0.0 | 1.68 | — | — |
| COLRv0 raster 24px | TwemojiMozilla.subset | 53.1 ±0.2 | 33.3 ±0.0 | 1.59 | — | — |
| COLRv0 raster 48px | TwemojiMozilla.subset | 111.8 ±0.3 | 72.1 ±0.1 | 1.55 | — | — |
| COLRv0 paint | TwemojiMozilla.subset | 0.9 ±0.0 | — | — | 0.3 ±0.0 | 3.10 |
| color glyph extents | TwemojiMozilla.subset | 7.1 ±0.0 | — | — | 3.6 ±0.0 | 1.95 |
| glyph color format | test_glyphs-glyf_colr_1 | 17.3 ±0.0 | — | — | 4.4 ±0.0 | 3.97 |
| COLRv0 layers | test_glyphs-glyf_colr_1 | 8.2 ±0.0 | 1.6 ±0.0 | 5.10 | 3.4 ±0.0 | 2.40 |
| COLRv0 raster 12px | test_glyphs-glyf_colr_1 | 167.6 ±0.2 | 142.4 ±1.3 | 1.18 | — | — |
| COLRv0 raster 24px | test_glyphs-glyf_colr_1 | 238.1 ±0.4 | 227.0 ±1.0 | 1.05 | — | — |
| COLRv0 raster 48px | test_glyphs-glyf_colr_1 | 438.7 ±1.0 | 482.6 ±0.9 | 0.91 | — | — |
| COLRv1 paint | test_glyphs-glyf_colr_1 | 74.2 ±0.2 | 18.0 ±0.1 | 4.11 | 34.1 ±0.0 | 2.17 |
| COLRv1 recording | test_glyphs-glyf_colr_1 | 79.2 ±0.1 | — | — | — | — |
| color glyph extents | test_glyphs-glyf_colr_1 | 76.2 ±0.1 | — | — | 39.6 ±0.0 | 1.92 |
| glyph color format | noto_handwriting-glyf_colr_1 | 1.9 ±0.0 | — | — | 0.3 ±0.0 | 6.12 |
| COLRv1 paint | noto_handwriting-glyf_colr_1 | 8.2 ±0.0 | 2.5 ±0.0 | 3.23 | 3.6 ±0.0 | 2.27 |
| COLRv1 recording | noto_handwriting-glyf_colr_1 | 8.8 ±0.0 | — | — | — | — |
| color glyph extents | noto_handwriting-glyf_colr_1 | 9.1 ±0.0 | — | — | 1.8 ±0.0 | 5.06 |
| glyph color format | NotoColorEmoji.subset | 1.8 ±0.0 | — | — | 0.1 ±0.0 | 24.41 |
| bitmap data 16 ppem | NotoColorEmoji.subset | 1.8 ±0.0 | — | — | 0.8 ±0.0 | 2.19 |
| bitmap data 109 ppem | NotoColorEmoji.subset | 1.9 ±0.0 | — | — | 0.8 ±0.0 | 2.26 |
| bitmap data 136 ppem | NotoColorEmoji.subset | 2.0 ±0.0 | — | — | 0.9 ±0.0 | 2.16 |
| bitmap data 0 ppem | NotoColorEmoji.subset | 2.0 ±0.0 | — | — | 0.9 ±0.0 | 2.15 |
| color glyph extents | NotoColorEmoji.subset | 0.8 ±0.0 | — | — | 0.6 ±0.0 | 1.28 |
| glyph color format | noto_handwriting-sbix | 1.0 ±0.0 | — | — | 0.2 ±0.0 | 6.65 |
| bitmap data 16 ppem | noto_handwriting-sbix | 2.6 ±0.0 | — | — | 1.8 ±0.0 | 1.41 |
| bitmap data 109 ppem | noto_handwriting-sbix | 2.6 ±0.0 | — | — | 1.8 ±0.0 | 1.41 |
| bitmap data 136 ppem | noto_handwriting-sbix | 2.6 ±0.0 | — | — | 2.0 ±0.0 | 1.33 |
| bitmap data 0 ppem | noto_handwriting-sbix | 2.6 ±0.0 | — | — | 1.9 ±0.0 | 1.35 |
| color glyph extents | noto_handwriting-sbix | 1.3 ±0.0 | — | — | 1.0 ±0.0 | 1.34 |
| glyph color format | chromacheck-svg | 0.2 ±0.0 | — | — | 0.0 ±0.0 | 4.13 |
| SVG documents | chromacheck-svg | 0.1 ±0.0 | — | — | 0.0 ±0.0 | 2.21 |
| color glyph extents | chromacheck-svg | 0.3 ±0.0 | — | — | 0.1 ±0.0 | 2.32 |
| bitmap pixels 16 ppem | EBDT (built, 200 glyphs) | 90.8 ±0.1 | 60.3 ±0.1 | 1.51 | — | — |
| cmap | Roboto-Regular | 4175.8 ±11.8 | 3840.3 ±8.9 | 1.09 | 4909.6 ±8.8 | 0.85 |
| advance | Roboto-Regular | 3.1 ±0.0 | 70.0 ±0.1 | 0.04 | 28.2 ±0.0 | 0.11 |
| v advance | Roboto-Regular | 129.9 ±0.5 | — | — | 203.9 ±0.2 | 0.64 |
| v origin | Roboto-Regular | 545.7 ±0.7 | — | — | 414.7 ±1.2 | 1.32 |
| outline unscaled | Roboto-Regular | 1952.4 ±6.2 | 1926.1 ±4.8 | 1.01 | 1602.3 ±1.1 | 1.22 |
| outline 48px | Roboto-Regular | 2090.8 ±3.1 | 2196.8 ±5.7 | 0.95 | 1601.7 ±3.4 | 1.31 |
| autohint 16px normal | Roboto-Regular | 29568.1 ±52.7 | 12968.7 ±29.9 | 2.28 | — | — |
| autohint 16px light | Roboto-Regular | 26180.0 ±58.8 | 9988.8 ±16.3 | 2.62 | — | — |
| raster 12px | Roboto-Regular | 6489.2 ±11.3 | 6440.5 ±15.8 | 1.01 | — | — |
| raster 24px | Roboto-Regular | 9627.8 ±24.4 | 9422.8 ±31.1 | 1.02 | — | — |
| raster 48px | Roboto-Regular | 15176.6 ±41.5 | 14494.5 ±85.7 | 1.05 | — | — |
| raster 96px | Roboto-Regular | 28930.7 ±27.3 | 24030.9 ±44.1 | 1.20 | — | — |
| cmap | Comfortaa-Regular-new | 4575.3 ±6.1 | 4094.9 ±8.0 | 1.12 | 4580.1 ±8.5 | 1.00 |
| advance | Comfortaa-Regular-new | 0.8 ±0.0 | 17.5 ±0.0 | 0.05 | 7.4 ±0.0 | 0.11 |
| v advance | Comfortaa-Regular-new | 36.2 ±0.1 | — | — | 41.3 ±0.0 | 0.88 |
| v origin | Comfortaa-Regular-new | 153.5 ±0.2 | — | — | 96.4 ±0.2 | 1.59 |
| outline unscaled | Comfortaa-Regular-new | 747.0 ±1.3 | 639.6 ±1.0 | 1.17 | 568.7 ±1.2 | 1.31 |
| outline 48px | Comfortaa-Regular-new | 818.8 ±0.6 | 759.0 ±1.8 | 1.08 | 567.1 ±0.8 | 1.44 |
| autohint 16px normal | Comfortaa-Regular-new | 11878.3 ±16.5 | 4059.9 ±5.4 | 2.93 | — | — |
| autohint 16px light | Comfortaa-Regular-new | 10832.4 ±16.2 | 3151.9 ±6.0 | 3.44 | — | — |
| raster 12px | Comfortaa-Regular-new | 2309.2 ±4.4 | 2066.6 ±1.9 | 1.12 | — | — |
| raster 24px | Comfortaa-Regular-new | 3273.9 ±11.7 | 3029.0 ±5.6 | 1.08 | — | — |
| raster 48px | Comfortaa-Regular-new | 5231.0 ±5.1 | 4920.3 ±13.5 | 1.06 | — | — |
| raster 96px | Comfortaa-Regular-new | 9960.8 ±16.0 | 8539.2 ±22.6 | 1.17 | — | — |
| cmap | NotoNastaliqUrdu-Regular | 4490.9 ±16.8 | 4018.5 ±10.3 | 1.12 | 4296.5 ±7.5 | 1.05 |
| advance | NotoNastaliqUrdu-Regular | 1.1 ±0.0 | 22.7 ±0.2 | 0.05 | 9.6 ±0.0 | 0.11 |
| v advance | NotoNastaliqUrdu-Regular | 43.8 ±0.2 | — | — | 68.9 ±0.2 | 0.64 |
| v origin | NotoNastaliqUrdu-Regular | 183.3 ±0.3 | — | — | 142.1 ±0.4 | 1.29 |
| outline unscaled | NotoNastaliqUrdu-Regular | 1486.2 ±61.1 | 852.3 ±1.6 | 1.74 | 1163.7 ±4.2 | 1.28 |
| outline 48px | NotoNastaliqUrdu-Regular | 1063.9 ±3.5 | 998.6 ±1.1 | 1.07 | 788.1 ±1.0 | 1.35 |
| autohint 16px normal | NotoNastaliqUrdu-Regular | 12660.8 ±59.6 | 5766.8 ±14.2 | 2.20 | — | — |
| autohint 16px light | NotoNastaliqUrdu-Regular | 12120.5 ±23.0 | 5271.1 ±11.8 | 2.30 | — | — |
| raster 12px | NotoNastaliqUrdu-Regular | 3063.8 ±3.9 | 2889.0 ±2.7 | 1.06 | — | — |
| raster 24px | NotoNastaliqUrdu-Regular | 4201.5 ±9.3 | 4133.5 ±15.6 | 1.02 | — | — |
| raster 48px | NotoNastaliqUrdu-Regular | 6624.9 ±10.7 | 6584.2 ±5.6 | 1.01 | — | — |
| raster 96px | NotoNastaliqUrdu-Regular | 12218.0 ±20.3 | 11289.9 ±19.4 | 1.08 | — | — |
| cmap | RobotoFlex-Variable | 4570.7 ±10.4 | 4035.0 ±6.1 | 1.13 | 4557.2 ±13.8 | 1.00 |
| advance | RobotoFlex-Variable | 0.9 ±0.0 | 18.9 ±0.1 | 0.05 | 8.0 ±0.0 | 0.11 |
| v advance | RobotoFlex-Variable | 39.0 ±0.0 | — | — | 44.5 ±0.0 | 0.88 |
| v origin | RobotoFlex-Variable | 164.8 ±0.3 | — | — | 102.7 ±0.2 | 1.60 |
| outline unscaled | RobotoFlex-Variable | 565.7 ±0.5 | 531.4 ±1.3 | 1.06 | 437.1 ±0.4 | 1.29 |
| outline 48px | RobotoFlex-Variable | 608.0 ±3.6 | 615.7 ±2.0 | 0.99 | 437.5 ±0.8 | 1.39 |
| autohint 16px normal | RobotoFlex-Variable | 315147.3 ±269.6 | 3595.3 ±5.0 | 87.66 | — | — |
| autohint 16px light | RobotoFlex-Variable | 313967.0 ±165.6 | 2800.1 ±5.5 | 112.13 | — | — |
| raster 12px | RobotoFlex-Variable | 4735.6 ±5.1 | 4516.2 ±4.0 | 1.05 | — | — |
| raster 24px | RobotoFlex-Variable | 9052.5 ±10.1 | 8193.7 ±4.6 | 1.10 | — | — |
| raster 48px | RobotoFlex-Variable | 21365.8 ±25.5 | 17258.8 ±36.4 | 1.24 | — | — |
| raster 96px | RobotoFlex-Variable | 60810.7 ±59.1 | 43677.1 ±54.4 | 1.39 | — | — |
| cmap | SourceSerifVariable-Roman | 4351.1 ±11.0 | 4043.8 ±14.1 | 1.08 | 5229.7 ±7.3 | 0.83 |
| advance | SourceSerifVariable-Roman | 1.3 ±0.0 | 28.5 ±0.0 | 0.05 | 12.0 ±0.0 | 0.11 |
| v advance | SourceSerifVariable-Roman | 55.3 ±0.1 | — | — | 89.5 ±0.1 | 0.62 |
| v origin | SourceSerifVariable-Roman | 233.1 ±0.2 | — | — | 188.6 ±0.1 | 1.24 |
| outline unscaled | SourceSerifVariable-Roman | 1231.0 ±2.9 | 1098.4 ±2.0 | 1.12 | 966.0 ±1.5 | 1.27 |
| outline 48px | SourceSerifVariable-Roman | 1328.7 ±1.8 | 1282.4 ±2.0 | 1.04 | 962.8 ±1.3 | 1.38 |
| autohint 16px normal | SourceSerifVariable-Roman | 46251.0 ±96.4 | 7947.0 ±11.9 | 5.82 | — | — |
| autohint 16px light | SourceSerifVariable-Roman | 44679.3 ±64.2 | 6691.4 ±14.0 | 6.68 | — | — |
| raster 12px | SourceSerifVariable-Roman | 3726.2 ±11.7 | 3539.3 ±10.1 | 1.05 | — | — |
| raster 24px | SourceSerifVariable-Roman | 5082.1 ±11.7 | 5120.5 ±6.1 | 0.99 | — | — |
| raster 48px | SourceSerifVariable-Roman | 8003.0 ±8.4 | 8258.4 ±7.7 | 0.97 | — | — |
| raster 96px | SourceSerifVariable-Roman | 14443.7 ±9.4 | 14039.0 ±30.4 | 1.03 | — | — |
| HVAR item delta cached | RobotoFlex-Variable.ttf | 131.1 ±0.1 | — | — | — | — |
| HVAR item delta copied font | RobotoFlex-Variable.ttf | 802.1 ±0.5 | — | — | — | — |
| HVAR item delta different font | RobotoFlex-Variable.ttf | 832.5 ±1.4 | — | — | — | — |
| HVAR item delta cached | SourceSerifVariable-Roman.ttf | 95.0 ±0.1 | — | — | — | — |
| HVAR item delta copied font | SourceSerifVariable-Roman.ttf | 159.0 ±0.2 | — | — | — | — |
| HVAR item delta different font | SourceSerifVariable-Roman.ttf | 158.6 ±0.3 | — | — | — | — |
| MVAR item delta static default | SourceSerifVariable-Roman.ttf | 0.1 ±0.0 | — | — | — | — |
| HVAR item delta cached | AdobeVFPrototype.otf | 21.4 ±0.0 | — | — | — | — |
| HVAR item delta copied font | AdobeVFPrototype.otf | 37.4 ±0.1 | — | — | — | — |
| HVAR item delta different font | AdobeVFPrototype.otf | 37.2 ±0.0 | — | — | — | — |
| MVAR item delta static default | AdobeVFPrototype.otf | 0.2 ±0.0 | — | — | — | — |
| shaping en-thelittleprince.txt | Roboto-Regular | 38990.8 ±78.1 | — | — | 7313.1 ±6.8 | 5.33 |
| first shaping en-thelittleprince.txt | Roboto-Regular | 92.2 ±0.2 | — | — | 77.2 ±0.1 | 1.19 |
| shaping en-words.txt | Roboto-Regular | 49223.3 ±79.7 | — | — | 11578.7 ±19.4 | 4.25 |
| first shaping en-words.txt | Roboto-Regular | 63.0 ±0.3 | — | — | 69.7 ±0.1 | 0.90 |
| shaping react-dom.txt | SourceSerifVariable-Roman | 301073.2 ±703.1 | — | — | 98931.5 ±178.2 | 3.04 |
| first shaping react-dom.txt | SourceSerifVariable-Roman | 27.8 ±0.1 | — | — | 19.5 ±0.1 | 1.43 |
| shaping hi-words.txt | NotoSansDevanagari-Regular | 62553.3 ±136.2 | — | — | 32126.4 ±73.1 | 1.95 |
| first shaping hi-words.txt | NotoSansDevanagari-Regular | 76.0 ±0.3 | — | — | 52.9 ±0.2 | 1.44 |
| shaping fa-thelittleprince.txt | Amiri-Regular | 100515.1 ±136.3 | — | — | 53806.8 ±67.1 | 1.87 |
| first shaping fa-thelittleprince.txt | Amiri-Regular | 156.9 ±0.7 | — | — | 54.7 ±0.2 | 2.87 |
| shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 339148.0 ±905.5 | — | — | 79689.9 ±118.4 | 4.26 |
| first shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 324.6 ±0.8 | — | — | 1786.5 ±6.3 | 0.18 |
| shaping fa-words.txt | NotoNastaliqUrdu-Regular | 382249.2 ±1332.7 | — | — | 100156.8 ±246.9 | 3.82 |
| first shaping fa-words.txt | NotoNastaliqUrdu-Regular | 289.5 ±1.5 | — | — | 1775.4 ±5.9 | 0.16 |
| shaping fa-thelittleprince.txt | Gulzar-Regular | 6737727.3 ±20746.3 | — | — | 1256336.7 ±6242.1 | 5.36 |
| first shaping fa-thelittleprince.txt | Gulzar-Regular | 2444.5 ±7.8 | — | — | 1872.4 ±6.4 | 1.31 |
| shaping fa-words.txt | Gulzar-Regular | 4820706.6 ±21471.6 | — | — | 918554.3 ±3964.7 | 5.25 |
| first shaping fa-words.txt | Gulzar-Regular | 1477.1 ±2.5 | — | — | 1578.6 ±5.4 | 0.94 |
| shaping duployan.txt | NotoSansDuployan-Regular | 11253151.9 ±67280.5 | — | — | 2235305.8 ±13935.1 | 5.03 |
| first shaping duployan.txt | NotoSansDuployan-Regular | 39470.9 ±168.8 | — | — | 8226.9 ±62.7 | 4.80 |
| shaping ja-runs.txt | Mplus1p-Regular | 32646.5 ±42.0 | — | — | 22718.3 ±38.8 | 1.44 |
| first shaping ja-runs.txt | Mplus1p-Regular | 22.3 ±0.1 | — | — | 21.1 ±0.0 | 1.06 |
| shaping ja-runs.txt TTB | Mplus1p-Regular | 43643.0 ±78.9 | — | — | 31099.6 ±36.6 | 1.40 |
| first shaping ja-runs.txt TTB | Mplus1p-Regular | 21.8 ±0.1 | — | — | 10.7 ±0.0 | 2.03 |
| shaping role-default-und | extra/arabic | 2.6 ±0.0 | — | — | 1.7 ±0.0 | 1.51 |
| first shaping role-default-und | extra/arabic | 42.3 ±0.1 | — | — | 23.4 ±0.1 | 1.81 |
| shaping role-default-und | extra/devanagari | 3.3 ±0.0 | — | — | 2.2 ±0.0 | 1.51 |
| first shaping role-default-und | extra/devanagari | 145.8 ±0.4 | — | — | 1014.8 ±3.0 | 0.14 |
| shaping role-default-und | extra/khmer | 1.6 ±0.0 | — | — | 1.2 ±0.0 | 1.36 |
| first shaping role-default-und | extra/khmer | 55.9 ±0.2 | — | — | 28.3 ±0.1 | 1.97 |
| shaping role-default-und | extra/myanmar | 4.3 ±0.0 | — | — | 1.9 ±0.0 | 2.19 |
| first shaping role-default-und | extra/myanmar | 167.9 ±1.0 | — | — | 62.8 ±0.3 | 2.67 |
| shaping role-default-und | extra/balinese | 15.5 ±0.0 | — | — | 7.1 ±0.0 | 2.19 |
| first shaping role-default-und | extra/balinese | 213.0 ±1.7 | — | — | 56.1 ±0.2 | 3.80 |
| shaping role-default-und | extra/hebrew | 2.4 ±0.0 | — | — | 1.5 ±0.0 | 1.53 |
| first shaping role-default-und | extra/hebrew | 17.5 ±0.0 | — | — | 12.5 ±0.0 | 1.39 |
| shaping role-default-und | extra/source-serif | 1.9 ±0.0 | — | — | 0.9 ±0.0 | 2.12 |
| first shaping role-default-und | extra/source-serif | 49.2 ±0.1 | — | — | 26.5 ±0.0 | 1.86 |
| shaping role-default-und TTB | extra/source-han | 0.6 ±0.0 | — | — | 0.5 ±0.0 | 1.23 |
| first shaping role-default-und TTB | extra/source-han | 130.6 ±0.7 | — | — | 32.4 ±0.1 | 4.03 |
| shaping role-default-und | extra/amstelvar | 0.9 ±0.0 | — | — | 0.6 ±0.0 | 1.34 |
| first shaping role-default-und | extra/amstelvar | 4.6 ±0.0 | — | — | 14.1 ±0.0 | 0.33 |
| shaping react-dom.txt wght=500 | SourceSerifVariable-Roman | 382156.1 ±488.8 | — | — | 110874.7 ±285.1 | 3.45 |
| subset (42 glyphs, retain-gids) | Roboto-Regular | 309.3 ±1.2 | — | — | 164.9 ±1.0 | 1.88 |
| subset (2322 characters) | Roboto-Regular | 398.0 ±2.1 | — | — | 175.7 ±1.1 | 2.26 |
| subset prepared (42 glyphs, retain-gids) | Roboto-Regular | 192.9 ±0.9 | — | — | 113.1 ±0.7 | 1.71 |
| subset prepared (2322 characters) | Roboto-Regular | 318.8 ±1.2 | — | — | 132.0 ±0.8 | 2.42 |
| preprocess | Roboto-Regular | 285.8 ±0.6 | — | — | 946.0 ±4.8 | 0.30 |
| subset (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 70684.0 ±190.3 | — | — | 17026.6 ±169.8 | 4.15 |
| subset (2322 characters) | SourceHanSans-Regular_subset | 47718.1 ±298.4 | — | — | 16788.1 ±192.2 | 2.84 |
| subset prepared (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 47652.7 ±278.9 | — | — | 6388.1 ±48.6 | 7.46 |
| subset prepared (2322 characters) | SourceHanSans-Regular_subset | 24380.3 ±212.6 | — | — | 6070.6 ±38.3 | 4.02 |
| preprocess | SourceHanSans-Regular_subset | 76128.3 ±548.0 | — | — | 58312.8 ±484.6 | 1.31 |
| subset (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 117.1 ±0.4 | — | — | 178.3 ±0.6 | 0.66 |
| subset (2322 characters) | NotoNastaliqUrdu-Bold | 206.5 ±0.8 | — | — | 190.5 ±0.9 | 1.08 |
| subset prepared (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 93.0 ±0.3 | — | — | 85.0 ±0.3 | 1.09 |
| subset prepared (2322 characters) | NotoNastaliqUrdu-Bold | 185.5 ±0.8 | — | — | 99.7 ±0.4 | 1.86 |
| preprocess | NotoNastaliqUrdu-Bold | 71.4 ±0.2 | — | — | 17216.3 ±37.8 | 0.00 |
| subset unicode range 10 | Roboto-Regular.ttf | 73.4 ±0.2 | — | — | 49.9 ±0.2 | 1.47 |
| subset unicode range 10, retain-gids | Roboto-Regular.ttf | 73.3 ±0.3 | — | — | 50.3 ±0.2 | 1.46 |
| subset unicode range 64 | Roboto-Regular.ttf | 198.2 ±1.2 | — | — | 123.1 ±0.4 | 1.61 |
| subset unicode range 64, retain-gids | Roboto-Regular.ttf | 206.6 ±0.9 | — | — | 127.8 ±0.6 | 1.62 |
| subset unicode range 512 | Roboto-Regular.ttf | 1098.2 ±3.1 | — | — | 559.3 ±4.0 | 1.96 |
| subset unicode range 512, retain-gids | Roboto-Regular.ttf | 1131.5 ±7.6 | — | — | 568.5 ±2.8 | 1.99 |
| subset unicode range 1000 | Roboto-Regular.ttf | 1557.7 ±6.9 | — | — | 793.0 ±8.6 | 1.96 |
| subset unicode range 1000, retain-gids | Roboto-Regular.ttf | 1576.3 ±6.1 | — | — | 794.0 ±5.6 | 1.99 |
| subset unicode range 10 | Amiri-Regular.ttf | 179.7 ±1.4 | — | — | 92.1 ±0.6 | 1.95 |
| subset unicode range 10, retain-gids | Amiri-Regular.ttf | 171.2 ±1.8 | — | — | 96.7 ±0.3 | 1.77 |
| subset unicode range 64 | Amiri-Regular.ttf | 360.7 ±1.5 | — | — | 180.1 ±1.4 | 2.00 |
| subset unicode range 64, retain-gids | Amiri-Regular.ttf | 468.2 ±2.3 | — | — | 240.8 ±2.0 | 1.94 |
| subset unicode range 512 | Amiri-Regular.ttf | 5254.6 ±17.8 | — | — | 3310.1 ±12.6 | 1.59 |
| subset unicode range 512, retain-gids | Amiri-Regular.ttf | 5429.6 ±15.1 | — | — | 3353.8 ±7.8 | 1.62 |
| subset unicode range 4096 | Amiri-Regular.ttf | 8640.7 ±39.7 | — | — | 5211.7 ±10.2 | 1.66 |
| subset unicode range 4096, retain-gids | Amiri-Regular.ttf | 8689.1 ±27.7 | — | — | 5202.5 ±12.1 | 1.67 |
| subset unicode range 10 | NotoNastaliqUrdu-Regular.ttf | 77.0 ±0.4 | — | — | 73.3 ±0.3 | 1.05 |
| subset unicode range 10, retain-gids | NotoNastaliqUrdu-Regular.ttf | 94.0 ±0.5 | — | — | 83.0 ±0.3 | 1.13 |
| subset unicode range 64 | NotoNastaliqUrdu-Regular.ttf | 20268.0 ±122.4 | — | — | 2774.4 ±11.2 | 7.31 |
| subset unicode range 64, retain-gids | NotoNastaliqUrdu-Regular.ttf | 20271.1 ±152.8 | — | — | 2768.0 ±12.2 | 7.32 |
| subset unicode range 512 | NotoNastaliqUrdu-Regular.ttf | 85522.2 ±470.1 | — | — | 36495.9 ±95.6 | 2.34 |
| subset unicode range 512, retain-gids | NotoNastaliqUrdu-Regular.ttf | 86182.0 ±486.3 | — | — | 37158.4 ±222.0 | 2.32 |
| subset unicode range 1400 | NotoNastaliqUrdu-Regular.ttf | 86137.0 ±716.8 | — | — | 37016.6 ±397.9 | 2.33 |
| subset unicode range 1400, retain-gids | NotoNastaliqUrdu-Regular.ttf | 85696.8 ±421.0 | — | — | 36859.9 ±281.6 | 2.32 |
| subset unicode range 10 | NotoSansDevanagari-Regular.ttf | 82.4 ±0.4 | — | — | 77.2 ±0.3 | 1.07 |
| subset unicode range 10, retain-gids | NotoSansDevanagari-Regular.ttf | 94.8 ±0.6 | — | — | 83.8 ±0.3 | 1.13 |
| subset unicode range 64 | NotoSansDevanagari-Regular.ttf | 233.5 ±1.3 | — | — | 166.0 ±1.2 | 1.41 |
| subset unicode range 64, retain-gids | NotoSansDevanagari-Regular.ttf | 247.1 ±0.9 | — | — | 172.1 ±1.3 | 1.44 |
| subset unicode range 512 | NotoSansDevanagari-Regular.ttf | 4497.1 ±9.2 | — | — | 2097.0 ±7.2 | 2.14 |
| subset unicode range 512, retain-gids | NotoSansDevanagari-Regular.ttf | 4508.6 ±13.8 | — | — | 2079.8 ±5.8 | 2.17 |
| subset unicode range 1000 | NotoSansDevanagari-Regular.ttf | 4543.0 ±24.3 | — | — | 2097.4 ±7.6 | 2.17 |
| subset unicode range 1000, retain-gids | NotoSansDevanagari-Regular.ttf | 4505.7 ±9.9 | — | — | 2080.3 ±4.5 | 2.17 |
| subset unicode range 10 | Mplus1p-Regular.ttf | 69.7 ±0.5 | — | — | 51.7 ±0.2 | 1.35 |
| subset unicode range 10, retain-gids | Mplus1p-Regular.ttf | 70.2 ±0.5 | — | — | 52.1 ±0.2 | 1.35 |
| subset unicode range 64 | Mplus1p-Regular.ttf | 187.5 ±0.4 | — | — | 112.9 ±0.5 | 1.66 |
| subset unicode range 64, retain-gids | Mplus1p-Regular.ttf | 188.3 ±0.6 | — | — | 113.7 ±0.4 | 1.66 |
| subset unicode range 512 | Mplus1p-Regular.ttf | 665.5 ±4.1 | — | — | 331.5 ±2.2 | 2.01 |
| subset unicode range 512, retain-gids | Mplus1p-Regular.ttf | 860.8 ±3.3 | — | — | 434.4 ±2.2 | 1.98 |
| subset unicode range 4096 | Mplus1p-Regular.ttf | 4725.4 ±11.9 | — | — | 2121.3 ±7.2 | 2.23 |
| subset unicode range 4096, retain-gids | Mplus1p-Regular.ttf | 4849.5 ±9.9 | — | — | 2178.9 ±6.5 | 2.23 |
| subset unicode range 10000 | Mplus1p-Regular.ttf | 10219.7 ±100.2 | — | — | 4468.9 ±16.6 | 2.29 |
| subset unicode range 10000, retain-gids | Mplus1p-Regular.ttf | 10021.2 ±54.9 | — | — | 4494.8 ±14.9 | 2.23 |
| subset unicode range 10 | SourceHanSans-Regular_subset.otf | 194.7 ±0.6 | — | — | 80.3 ±0.3 | 2.42 |
| subset unicode range 10, retain-gids | SourceHanSans-Regular_subset.otf | 32807.1 ±83.1 | — | — | 343.4 ±1.8 | 95.55 |
| subset unicode range 64 | SourceHanSans-Regular_subset.otf | 370.7 ±2.6 | — | — | 142.8 ±0.7 | 2.60 |
| subset unicode range 64, retain-gids | SourceHanSans-Regular_subset.otf | 32801.0 ±30.0 | — | — | 403.2 ±2.5 | 81.35 |
| subset unicode range 512 | SourceHanSans-Regular_subset.otf | 1870.4 ±10.6 | — | — | 867.1 ±5.0 | 2.16 |
| subset unicode range 512, retain-gids | SourceHanSans-Regular_subset.otf | 34198.2 ±73.8 | — | — | 1128.7 ±7.1 | 30.30 |
| subset unicode range 4096 | SourceHanSans-Regular_subset.otf | 42123.6 ±723.6 | — | — | 10242.5 ±254.8 | 4.11 |
| subset unicode range 4096, retain-gids | SourceHanSans-Regular_subset.otf | 57443.7 ±1028.7 | — | — | 10959.2 ±205.4 | 5.24 |
| subset unicode range 10000 | SourceHanSans-Regular_subset.otf | 58992.7 ±2140.3 | — | — | 12983.9 ±562.3 | 4.54 |
| subset unicode range 10000, retain-gids | SourceHanSans-Regular_subset.otf | 60752.6 ±984.9 | — | — | 12339.1 ±54.7 | 4.92 |
| subset unicode range 10 | SourceSansPro-Regular.otf | 143.8 ±0.4 | — | — | 83.1 ±0.3 | 1.73 |
| subset unicode range 10, retain-gids | SourceSansPro-Regular.otf | 885.7 ±3.5 | — | — | 169.0 ±0.9 | 5.24 |
| subset unicode range 64 | SourceSansPro-Regular.otf | 338.9 ±1.7 | — | — | 178.6 ±1.4 | 1.90 |
| subset unicode range 64, retain-gids | SourceSansPro-Regular.otf | 1209.0 ±3.5 | — | — | 273.0 ±1.2 | 4.43 |
| subset unicode range 512 | SourceSansPro-Regular.otf | 1761.8 ±3.0 | — | — | 792.1 ±2.8 | 2.22 |
| subset unicode range 512, retain-gids | SourceSansPro-Regular.otf | 2412.0 ±8.6 | — | — | 873.0 ±2.7 | 2.76 |
| subset unicode range 2000 | SourceSansPro-Regular.otf | 3784.4 ±12.1 | — | — | 1611.9 ±7.1 | 2.35 |
| subset unicode range 2000, retain-gids | SourceSansPro-Regular.otf | 4031.8 ±13.8 | — | — | 1654.6 ±13.0 | 2.44 |

## wasm

| 項目 | フォント | sofel (µs) | FreeType (µs) | sofel ÷ FreeType | HarfBuzz (µs) | sofel ÷ HarfBuzz |
|---|---|---:|---:|---:|---:|---:|
| location wght=500 | RobotoFlex-Variable | 31.8 ±0.0 | 0.0 ±0.0 | 1040.43 | 0.4 ±0.0 | 74.90 |
| box wght=500 | RobotoFlex-Variable | 7284.3 ±13.8 | — | — | 3442.6 ±4.0 | 2.12 |
| location with reference queries wght=499/500 | RobotoFlex-Variable | 31.9 ±0.0 | 3.1 ±0.0 | 10.33 | 4.5 ±0.0 | 7.17 |
| advance wght=500 | RobotoFlex-Variable | 249.1 ±0.3 | 144.7 ±0.4 | 1.72 | 131.1 ±0.5 | 1.90 |
| outline unscaled wght=500 | RobotoFlex-Variable | 8680.8 ±13.5 | 2577.6 ±6.5 | 3.37 | 2519.5 ±4.2 | 3.45 |
| outline 48px wght=500 | RobotoFlex-Variable | 8793.8 ±15.7 | 2756.3 ±2.5 | 3.19 | 2515.2 ±2.5 | 3.50 |
| raster 24px wght=500 | RobotoFlex-Variable | 21419.0 ±32.5 | 12556.2 ±15.9 | 1.71 | — | — |
| location wght=500 | SourceSerifVariable-Roman | 2.0 ±0.0 | 0.0 ±0.0 | 98.35 | 0.1 ±0.0 | 15.88 |
| box wght=500 | SourceSerifVariable-Roman | 6126.3 ±9.0 | — | — | 2089.1 ±1.4 | 2.93 |
| location with reference queries wght=499/500 | SourceSerifVariable-Roman | 2.2 ±0.0 | 1.5 ±0.0 | 1.45 | 2.4 ±0.0 | 0.91 |
| advance wght=500 | SourceSerifVariable-Roman | 173.4 ±0.3 | 92.7 ±0.2 | 1.87 | 96.7 ±0.1 | 1.79 |
| outline unscaled wght=500 | SourceSerifVariable-Roman | 7359.1 ±36.6 | 3538.6 ±1.9 | 2.08 | 2554.3 ±2.0 | 2.88 |
| outline 48px wght=500 | SourceSerifVariable-Roman | 7595.8 ±13.4 | 3921.5 ±2.7 | 1.94 | 2555.8 ±3.2 | 2.97 |
| raster 24px wght=500 | SourceSerifVariable-Roman | 13341.4 ±60.3 | 8563.9 ±8.7 | 1.56 | — | — |
| location wght=500 | AdobeVFPrototype | 29.3 ±0.1 | 0.0 ±0.0 | 1003.38 | 0.2 ±0.0 | 189.08 |
| box wght=500 | AdobeVFPrototype | 2622.1 ±8.8 | — | — | 2883.4 ±10.1 | 0.91 |
| location with reference queries wght=499/500 | AdobeVFPrototype | 29.6 ±0.2 | 10.4 ±0.0 | 2.84 | 9.0 ±0.0 | 3.28 |
| advance wght=500 | AdobeVFPrototype | 38.9 ±0.1 | 21.2 ±0.0 | 1.83 | 13.8 ±0.0 | 2.81 |
| outline unscaled wght=500 | AdobeVFPrototype | 8493.1 ±36.2 | 2822.7 ±6.7 | 3.01 | 2956.4 ±5.8 | 2.87 |
| outline 48px wght=500 | AdobeVFPrototype | 8618.8 ±43.5 | 2883.7 ±4.6 | 2.99 | 2979.9 ±28.4 | 2.89 |
| raster 24px wght=500 | AdobeVFPrototype | 10126.2 ±32.6 | 3864.8 ±6.0 | 2.62 | — | — |
| Unicode properties (1682970 characters) | perf/texts | 16764.1 ±133.1 | — | — | 46192.2 ±116.0 | 0.36 |
| cmap | extra/arabic | 0.4 ±0.0 | 0.4 ±0.0 | 1.04 | 0.4 ±0.0 | 0.85 |
| advance | extra/arabic | 0.4 ±0.0 | 5.2 ±0.0 | 0.08 | 3.3 ±0.0 | 0.12 |
| outline unscaled sampled | extra/arabic | 124.5 ±0.7 | 113.4 ±0.3 | 1.10 | — | — |
| cmap | extra/devanagari | 0.3 ±0.0 | 0.3 ±0.0 | 0.98 | 0.4 ±0.0 | 0.79 |
| advance | extra/devanagari | 0.4 ±0.0 | 5.2 ±0.0 | 0.08 | 3.3 ±0.0 | 0.12 |
| outline unscaled sampled | extra/devanagari | 143.8 ±2.0 | 126.8 ±1.0 | 1.13 | — | — |
| cmap | extra/khmer | 0.3 ±0.0 | 0.3 ±0.0 | 0.90 | 0.3 ±0.0 | 0.97 |
| advance | extra/khmer | 0.4 ±0.0 | 5.2 ±0.0 | 0.08 | 3.3 ±0.0 | 0.12 |
| outline unscaled sampled | extra/khmer | 129.0 ±0.9 | 115.5 ±0.3 | 1.12 | — | — |
| cmap | extra/myanmar | 0.3 ±0.0 | 0.4 ±0.0 | 0.91 | 0.3 ±0.0 | 0.99 |
| advance | extra/myanmar | 0.4 ±0.0 | 5.3 ±0.0 | 0.08 | 3.3 ±0.0 | 0.12 |
| outline unscaled sampled | extra/myanmar | 152.7 ±0.3 | 133.9 ±0.3 | 1.14 | — | — |
| cmap | extra/balinese | 0.3 ±0.0 | 0.3 ±0.0 | 0.90 | 0.3 ±0.0 | 0.96 |
| advance | extra/balinese | 0.4 ±0.0 | 5.2 ±0.0 | 0.08 | 3.3 ±0.0 | 0.12 |
| outline unscaled sampled | extra/balinese | 211.8 ±1.1 | 170.2 ±0.3 | 1.24 | — | — |
| cmap | extra/hebrew | 0.3 ±0.0 | 0.3 ±0.0 | 0.91 | 0.3 ±0.0 | 0.96 |
| advance | extra/hebrew | 0.4 ±0.0 | 5.2 ±0.0 | 0.08 | 3.3 ±0.0 | 0.12 |
| outline unscaled sampled | extra/hebrew | 84.9 ±0.6 | 85.3 ±0.2 | 1.00 | — | — |
| cmap | extra/source-serif | 0.4 ±0.0 | 0.3 ±0.0 | 1.03 | 0.4 ±0.0 | 0.82 |
| advance | extra/source-serif | 0.4 ±0.0 | 5.3 ±0.0 | 0.08 | 3.3 ±0.0 | 0.12 |
| outline unscaled sampled | extra/source-serif | 5500.2 ±27.5 | 1974.4 ±2.7 | 2.79 | — | — |
| cmap | extra/stix-math | 0.4 ±0.0 | 0.4 ±0.0 | 1.01 | 0.5 ±0.0 | 0.80 |
| advance | extra/stix-math | 0.4 ±0.0 | 5.3 ±0.0 | 0.08 | 3.3 ±0.0 | 0.12 |
| outline unscaled sampled | extra/stix-math | 639.5 ±1.5 | 730.7 ±1.0 | 0.88 | — | — |
| MATH constants | extra/stix-math | 0.4 ±0.0 | — | — | 1.2 ±0.0 | 0.32 |
| cmap | extra/source-han | 0.4 ±0.0 | 0.4 ±0.0 | 1.08 | 0.5 ±0.0 | 0.96 |
| advance | extra/source-han | 0.4 ±0.0 | 5.3 ±0.0 | 0.08 | 3.3 ±0.0 | 0.12 |
| outline unscaled sampled | extra/source-han | 581.1 ±2.4 | 433.0 ±0.6 | 1.34 | — | — |
| vertical advance | extra/source-han | 1.5 ±0.0 | — | — | 3.5 ±0.0 | 0.43 |
| cmap | extra/amstelvar | 0.3 ±0.0 | 0.4 ±0.0 | 0.87 | 0.4 ±0.0 | 0.88 |
| advance | extra/amstelvar | 0.4 ±0.0 | 5.2 ±0.0 | 0.08 | 3.3 ±0.0 | 0.12 |
| outline unscaled sampled | extra/amstelvar | 157.0 ±1.1 | 158.2 ±0.3 | 0.99 | — | — |
| cmap | extra/color-cff | 0.3 ±0.0 | 0.3 ±0.0 | 0.91 | 0.3 ±0.0 | 0.81 |
| advance | extra/color-cff | 0.1 ±0.0 | 1.3 ±0.0 | 0.08 | 0.8 ±0.0 | 0.13 |
| outline unscaled sampled | extra/color-cff | 23.6 ±0.0 | 19.5 ±0.0 | 1.21 | — | — |
| cmap | extra/color-sbix | 0.3 ±0.0 | 0.3 ±0.0 | 0.91 | 0.3 ±0.0 | 0.81 |
| advance | extra/color-sbix | 0.1 ±0.0 | 1.2 ±0.0 | 0.08 | 0.7 ±0.0 | 0.13 |
| outline unscaled sampled | extra/color-sbix | 3.4 ±0.0 | 3.6 ±0.0 | 0.96 | — | — |
| cmap | extra/color-svg | 0.3 ±0.0 | 0.3 ±0.0 | 0.91 | 0.3 ±0.0 | 0.81 |
| advance | extra/color-svg | 0.1 ±0.0 | 1.2 ±0.0 | 0.08 | 0.7 ±0.0 | 0.13 |
| outline unscaled sampled | extra/color-svg | 3.5 ±0.0 | 3.6 ±0.0 | 0.95 | — | — |
| outline unscaled | SourceSansPro-Regular | 9919.8 ±11.9 | 8462.1 ±16.5 | 1.17 | 3969.6 ±6.2 | 2.50 |
| outline 48px | SourceSansPro-Regular | 10041.6 ±17.4 | 8751.4 ±12.1 | 1.15 | 3958.7 ±6.1 | 2.54 |
| autohint 16px normal | SourceSansPro-Regular | 21645.2 ±68.8 | 16399.8 ±36.2 | 1.32 | — | — |
| autohint 16px light | SourceSansPro-Regular | 19970.7 ±131.1 | 14849.2 ±23.8 | 1.34 | — | — |
| raster 12px | SourceSansPro-Regular | 13949.8 ±42.3 | 11521.5 ±22.6 | 1.21 | — | — |
| raster 24px | SourceSansPro-Regular | 16152.0 ±49.1 | 13052.4 ±33.4 | 1.24 | — | — |
| raster 48px | SourceSansPro-Regular | 21550.1 ±67.2 | 16336.7 ±48.7 | 1.32 | — | — |
| raster 96px | SourceSansPro-Regular | 33840.1 ±242.2 | 22935.1 ±53.2 | 1.48 | — | — |
| open (FreeType) | SourceSansPro-Regular | 14.7 ±0.0 | 47.3 ±0.2 | 0.31 | — | — |
| glyph extents | SourceSansPro-Regular | 3666.9 ±26.9 | — | — | 3903.0 ±27.4 | 0.94 |
| open (HarfBuzz) | SourceSansPro-Regular | 3.3 ±0.0 | — | — | 4.6 ±0.0 | 0.71 |
| glyph names | SourceSansPro-Regular | 69.6 ±0.1 | — | — | 323.3 ±4.8 | 0.22 |
| glyph from name | SourceSansPro-Regular | 1560.8 ±5.5 | — | — | 581.7 ±3.9 | 2.68 |
| outline unscaled | NotoSerifMyanmar-Regular | 4744.8 ±4.0 | 3913.6 ±4.2 | 1.21 | 2307.8 ±3.4 | 2.06 |
| outline 48px | NotoSerifMyanmar-Regular | 4865.3 ±19.7 | 4115.7 ±3.9 | 1.18 | 2307.9 ±4.1 | 2.11 |
| autohint 16px normal | NotoSerifMyanmar-Regular | 11759.4 ±27.6 | 8933.6 ±15.2 | 1.32 | — | — |
| autohint 16px light | NotoSerifMyanmar-Regular | 11171.6 ±37.6 | 8433.0 ±14.9 | 1.32 | — | — |
| raster 12px | NotoSerifMyanmar-Regular | 7854.0 ±48.9 | 6249.2 ±43.5 | 1.26 | — | — |
| raster 24px | NotoSerifMyanmar-Regular | 9357.8 ±33.7 | 7474.1 ±18.1 | 1.25 | — | — |
| raster 48px | NotoSerifMyanmar-Regular | 13508.1 ±71.1 | 10543.9 ±69.6 | 1.28 | — | — |
| raster 96px | NotoSerifMyanmar-Regular | 22853.6 ±85.2 | 16390.3 ±35.0 | 1.39 | — | — |
| open (FreeType) | NotoSerifMyanmar-Regular | 8.4 ±0.2 | 22.7 ±0.1 | 0.37 | — | — |
| glyph extents | NotoSerifMyanmar-Regular | 2146.0 ±4.1 | — | — | 2146.4 ±4.8 | 1.00 |
| open (HarfBuzz) | NotoSerifMyanmar-Regular | 2.2 ±0.0 | — | — | 4.1 ±0.0 | 0.53 |
| glyph names | NotoSerifMyanmar-Regular | 28.9 ±0.1 | — | — | 42.7 ±0.3 | 0.68 |
| glyph from name | NotoSerifMyanmar-Regular | 295.8 ±4.6 | — | — | 98.2 ±1.8 | 3.01 |
| outline unscaled | AdobeVFPrototype | 8647.3 ±54.2 | 2817.3 ±4.9 | 3.07 | 2738.4 ±4.4 | 3.16 |
| outline 48px | AdobeVFPrototype | 8773.6 ±51.0 | 2868.2 ±3.6 | 3.06 | 2821.0 ±7.0 | 3.11 |
| autohint 16px normal | AdobeVFPrototype | 11007.8 ±109.0 | 4340.4 ±10.6 | 2.54 | — | — |
| autohint 16px light | AdobeVFPrototype | 10368.7 ±42.5 | 3960.5 ±9.8 | 2.62 | — | — |
| raster 12px | AdobeVFPrototype | 9309.8 ±62.2 | 3455.1 ±5.0 | 2.69 | — | — |
| raster 24px | AdobeVFPrototype | 9831.1 ±103.6 | 3826.8 ±4.2 | 2.57 | — | — |
| raster 48px | AdobeVFPrototype | 10766.8 ±89.8 | 4574.8 ±7.4 | 2.35 | — | — |
| raster 96px | AdobeVFPrototype | 12961.3 ±59.1 | 6001.7 ±11.4 | 2.16 | — | — |
| open (FreeType) | AdobeVFPrototype | 13.5 ±0.2 | 22.4 ±0.1 | 0.60 | — | — |
| glyph extents | AdobeVFPrototype | 2460.0 ±7.0 | — | — | 2936.8 ±3.1 | 0.84 |
| open (HarfBuzz) | AdobeVFPrototype | 4.8 ±0.0 | — | — | 6.3 ±0.0 | 0.76 |
| outline unscaled | SourceHanSans-Regular_subset | 109954.9 ±941.8 | 111267.0 ±219.9 | 0.99 | 50241.2 ±87.4 | 2.19 |
| outline 48px | SourceHanSans-Regular_subset | 111744.4 ±707.3 | 112314.0 ±97.4 | 0.99 | 50891.7 ±54.3 | 2.20 |
| autohint 16px normal | SourceHanSans-Regular_subset | 311242.0 ±1282.8 | 267975.8 ±724.7 | 1.16 | — | — |
| autohint 16px light | SourceHanSans-Regular_subset | 308110.4 ±391.8 | 268935.2 ±941.1 | 1.15 | — | — |
| raster 12px | SourceHanSans-Regular_subset | 161810.0 ±136.5 | 153537.7 ±251.2 | 1.05 | — | — |
| raster 24px | SourceHanSans-Regular_subset | 195301.0 ±116.1 | 184397.1 ±82.5 | 1.06 | — | — |
| raster 48px | SourceHanSans-Regular_subset | 271949.4 ±411.0 | 237274.0 ±93.2 | 1.15 | — | — |
| raster 96px | SourceHanSans-Regular_subset | 449810.3 ±701.2 | 348011.4 ±404.6 | 1.29 | — | — |
| cid | SourceHanSans-Regular_subset | 310.9 ±0.2 | 428.1 ±3.3 | 0.73 | — | — |
| cid (no index) | SourceHanSans-Regular_subset | 381212.2 ±37984.2 | 433.9 ±5.2 | 878.51 | — | — |
| open (FreeType) | SourceHanSans-Regular_subset | 99.0 ±0.5 | 166.5 ±0.3 | 0.59 | — | — |
| glyph extents | SourceHanSans-Regular_subset | 50403.4 ±113.9 | — | — | 49209.5 ±86.1 | 1.02 |
| open (HarfBuzz) | SourceHanSans-Regular_subset | 14.4 ±0.0 | — | — | 11.7 ±0.1 | 1.23 |
| glyph color format | extra/color-cff | 5.0 ±0.0 | — | — | 0.8 ±0.0 | 6.25 |
| COLRv1 paint | extra/color-cff | 11.6 ±0.0 | 2.5 ±0.0 | 4.73 | 5.5 ±0.0 | 2.12 |
| COLRv1 recording | extra/color-cff | 12.1 ±0.0 | — | — | — | — |
| color glyph extents | extra/color-cff | 17.0 ±0.0 | — | — | 7.1 ±0.0 | 2.40 |
| glyph color format | extra/color-sbix | 4.3 ±0.0 | — | — | 0.5 ±0.0 | 7.76 |
| bitmap data 16 ppem | extra/color-sbix | 7.8 ±0.0 | — | — | 6.9 ±0.0 | 1.13 |
| bitmap data 109 ppem | extra/color-sbix | 7.6 ±0.0 | — | — | 6.8 ±0.0 | 1.11 |
| bitmap data 136 ppem | extra/color-sbix | 8.5 ±0.0 | — | — | 7.6 ±0.0 | 1.12 |
| bitmap data 0 ppem | extra/color-sbix | 8.5 ±0.0 | — | — | 7.4 ±0.0 | 1.15 |
| color glyph extents | extra/color-sbix | 4.6 ±0.0 | — | — | 3.4 ±0.0 | 1.37 |
| glyph color format | extra/color-svg | 2.9 ±0.0 | — | — | 0.5 ±0.0 | 5.24 |
| SVG documents | extra/color-svg | 1.5 ±0.0 | — | — | 0.9 ±0.0 | 1.62 |
| color glyph extents | extra/color-svg | 3.6 ±0.0 | — | — | 1.8 ±0.0 | 2.02 |
| glyph color format | TwemojiMozilla.subset | 1.0 ±0.0 | — | — | 0.2 ±0.0 | 6.50 |
| COLRv0 layers | TwemojiMozilla.subset | 0.3 ±0.0 | 0.2 ±0.0 | 1.41 | 0.3 ±0.0 | 1.24 |
| COLRv0 raster 12px | TwemojiMozilla.subset | 51.4 ±0.1 | 32.3 ±0.0 | 1.59 | — | — |
| COLRv0 raster 24px | TwemojiMozilla.subset | 75.1 ±0.1 | 52.4 ±0.1 | 1.43 | — | — |
| COLRv0 raster 48px | TwemojiMozilla.subset | 153.7 ±0.1 | 116.7 ±0.4 | 1.32 | — | — |
| COLRv0 paint | TwemojiMozilla.subset | 1.3 ±0.0 | — | — | 0.7 ±0.0 | 2.01 |
| color glyph extents | TwemojiMozilla.subset | 9.1 ±0.0 | — | — | 7.8 ±0.0 | 1.16 |
| glyph color format | test_glyphs-glyf_colr_1 | 34.8 ±0.1 | — | — | 7.9 ±0.0 | 4.42 |
| COLRv0 layers | test_glyphs-glyf_colr_1 | 12.8 ±0.1 | 5.1 ±0.0 | 2.54 | 8.1 ±0.0 | 1.57 |
| COLRv0 raster 12px | test_glyphs-glyf_colr_1 | 306.7 ±0.7 | 206.5 ±0.5 | 1.49 | — | — |
| COLRv0 raster 24px | test_glyphs-glyf_colr_1 | 439.9 ±1.0 | 300.3 ±0.7 | 1.46 | — | — |
| COLRv0 raster 48px | test_glyphs-glyf_colr_1 | 788.9 ±1.1 | 531.6 ±0.6 | 1.48 | — | — |
| COLRv1 paint | test_glyphs-glyf_colr_1 | 146.9 ±0.3 | 40.7 ±0.1 | 3.61 | 79.7 ±0.2 | 1.84 |
| COLRv1 recording | test_glyphs-glyf_colr_1 | 156.0 ±0.2 | — | — | — | — |
| color glyph extents | test_glyphs-glyf_colr_1 | 117.7 ±0.1 | — | — | 85.2 ±0.1 | 1.38 |
| glyph color format | noto_handwriting-glyf_colr_1 | 3.9 ±0.0 | — | — | 0.6 ±0.0 | 6.54 |
| COLRv1 paint | noto_handwriting-glyf_colr_1 | 16.2 ±0.0 | 6.4 ±0.0 | 2.53 | 8.5 ±0.0 | 1.90 |
| COLRv1 recording | noto_handwriting-glyf_colr_1 | 17.2 ±0.0 | — | — | — | — |
| color glyph extents | noto_handwriting-glyf_colr_1 | 10.7 ±0.0 | — | — | 3.3 ±0.0 | 3.23 |
| glyph color format | NotoColorEmoji.subset | 3.2 ±0.0 | — | — | 0.1 ±0.0 | 27.34 |
| bitmap data 16 ppem | NotoColorEmoji.subset | 3.2 ±0.0 | — | — | 1.7 ±0.0 | 1.92 |
| bitmap data 109 ppem | NotoColorEmoji.subset | 3.2 ±0.0 | — | — | 1.7 ±0.0 | 1.89 |
| bitmap data 136 ppem | NotoColorEmoji.subset | 3.3 ±0.0 | — | — | 1.8 ±0.0 | 1.86 |
| bitmap data 0 ppem | NotoColorEmoji.subset | 3.3 ±0.0 | — | — | 1.7 ±0.0 | 1.89 |
| color glyph extents | NotoColorEmoji.subset | 1.4 ±0.0 | — | — | 1.1 ±0.0 | 1.29 |
| glyph color format | noto_handwriting-sbix | 2.1 ±0.0 | — | — | 0.3 ±0.0 | 8.13 |
| bitmap data 16 ppem | noto_handwriting-sbix | 3.8 ±0.0 | — | — | 3.3 ±0.0 | 1.14 |
| bitmap data 109 ppem | noto_handwriting-sbix | 3.9 ±0.0 | — | — | 3.3 ±0.0 | 1.16 |
| bitmap data 136 ppem | noto_handwriting-sbix | 4.3 ±0.0 | — | — | 3.7 ±0.0 | 1.15 |
| bitmap data 0 ppem | noto_handwriting-sbix | 4.3 ±0.0 | — | — | 3.6 ±0.0 | 1.20 |
| color glyph extents | noto_handwriting-sbix | 2.2 ±0.0 | — | — | 1.6 ±0.0 | 1.38 |
| glyph color format | chromacheck-svg | 0.3 ±0.0 | — | — | 0.1 ±0.0 | 4.86 |
| SVG documents | chromacheck-svg | 0.2 ±0.0 | — | — | 0.1 ±0.0 | 1.78 |
| color glyph extents | chromacheck-svg | 0.4 ±0.0 | — | — | 0.2 ±0.0 | 1.88 |
| bitmap pixels 16 ppem | EBDT (built, 200 glyphs) | 159.4 ±0.4 | 91.0 ±0.9 | 1.75 | — | — |
| cmap | Roboto-Regular | 8005.7 ±16.2 | 8185.8 ±13.2 | 0.98 | 11073.7 ±21.4 | 0.72 |
| advance | Roboto-Regular | 10.5 ±0.0 | 136.8 ±0.3 | 0.08 | 86.1 ±0.1 | 0.12 |
| v advance | Roboto-Regular | 199.3 ±0.4 | — | — | 301.5 ±0.7 | 0.66 |
| v origin | Roboto-Regular | 615.7 ±0.7 | — | — | 673.7 ±1.0 | 0.91 |
| outline unscaled | Roboto-Regular | 2880.9 ±4.4 | 3000.5 ±3.6 | 0.96 | 2857.6 ±3.0 | 1.01 |
| outline 48px | Roboto-Regular | 3018.3 ±3.6 | 3463.5 ±1.9 | 0.87 | 2858.0 ±4.5 | 1.06 |
| autohint 16px normal | Roboto-Regular | 43633.7 ±62.9 | 16582.3 ±23.3 | 2.63 | — | — |
| autohint 16px light | Roboto-Regular | 39448.9 ±53.8 | 13008.6 ±13.0 | 3.03 | — | — |
| raster 12px | Roboto-Regular | 9594.7 ±13.3 | 8659.5 ±17.0 | 1.11 | — | — |
| raster 24px | Roboto-Regular | 14142.0 ±19.8 | 11938.4 ±18.5 | 1.18 | — | — |
| raster 48px | Roboto-Regular | 23217.5 ±46.9 | 17566.7 ±30.1 | 1.32 | — | — |
| raster 96px | Roboto-Regular | 45039.6 ±51.1 | 29722.4 ±45.3 | 1.52 | — | — |
| cmap | Comfortaa-Regular-new | 8208.7 ±10.1 | 9444.3 ±15.1 | 0.87 | 9235.3 ±18.3 | 0.89 |
| advance | Comfortaa-Regular-new | 2.7 ±0.0 | 35.8 ±0.1 | 0.08 | 22.5 ±0.0 | 0.12 |
| v advance | Comfortaa-Regular-new | 61.4 ±0.1 | — | — | 61.5 ±0.1 | 1.00 |
| v origin | Comfortaa-Regular-new | 182.2 ±0.4 | — | — | 156.3 ±0.2 | 1.17 |
| outline unscaled | Comfortaa-Regular-new | 1147.8 ±1.0 | 1081.3 ±1.4 | 1.06 | 1079.6 ±1.1 | 1.06 |
| outline 48px | Comfortaa-Regular-new | 1223.9 ±4.3 | 1265.1 ±1.1 | 0.97 | 1080.1 ±0.8 | 1.13 |
| autohint 16px normal | Comfortaa-Regular-new | 18673.1 ±15.8 | 5508.0 ±6.3 | 3.39 | — | — |
| autohint 16px light | Comfortaa-Regular-new | 17149.9 ±12.4 | 4298.4 ±2.2 | 3.99 | — | — |
| raster 12px | Comfortaa-Regular-new | 3445.4 ±4.1 | 2899.1 ±3.8 | 1.19 | — | — |
| raster 24px | Comfortaa-Regular-new | 4868.0 ±6.0 | 4020.0 ±6.4 | 1.21 | — | — |
| raster 48px | Comfortaa-Regular-new | 7973.5 ±11.4 | 6088.7 ±20.3 | 1.31 | — | — |
| raster 96px | Comfortaa-Regular-new | 15483.8 ±12.9 | 10594.4 ±9.5 | 1.46 | — | — |
| cmap | NotoNastaliqUrdu-Regular | 8074.0 ±13.0 | 9282.3 ±15.2 | 0.87 | 8885.9 ±13.7 | 0.91 |
| advance | NotoNastaliqUrdu-Regular | 3.5 ±0.0 | 46.2 ±0.2 | 0.08 | 29.0 ±0.0 | 0.12 |
| v advance | NotoNastaliqUrdu-Regular | 67.3 ±0.1 | — | — | 101.6 ±0.2 | 0.66 |
| v origin | NotoNastaliqUrdu-Regular | 203.1 ±0.4 | — | — | 226.9 ±0.3 | 0.90 |
| outline unscaled | NotoNastaliqUrdu-Regular | 1429.9 ±1.4 | 1326.0 ±1.5 | 1.08 | 1375.0 ±1.9 | 1.04 |
| outline 48px | NotoNastaliqUrdu-Regular | 1510.3 ±2.2 | 1553.5 ±2.3 | 0.97 | 1374.9 ±1.1 | 1.10 |
| autohint 16px normal | NotoNastaliqUrdu-Regular | 18171.1 ±20.4 | 7287.4 ±5.3 | 2.49 | — | — |
| autohint 16px light | NotoNastaliqUrdu-Regular | 17536.1 ±27.7 | 6757.6 ±8.2 | 2.60 | — | — |
| raster 12px | NotoNastaliqUrdu-Regular | 4453.0 ±4.7 | 3900.5 ±8.9 | 1.14 | — | — |
| raster 24px | NotoNastaliqUrdu-Regular | 6092.6 ±5.9 | 5296.8 ±3.7 | 1.15 | — | — |
| raster 48px | NotoNastaliqUrdu-Regular | 9735.6 ±5.8 | 8105.6 ±6.0 | 1.20 | — | — |
| raster 96px | NotoNastaliqUrdu-Regular | 18307.0 ±16.1 | 13913.7 ±13.7 | 1.32 | — | — |
| cmap | RobotoFlex-Variable | 8144.8 ±9.5 | 9428.2 ±15.4 | 0.86 | 9284.8 ±15.3 | 0.88 |
| advance | RobotoFlex-Variable | 3.0 ±0.0 | 38.6 ±0.1 | 0.08 | 24.3 ±0.0 | 0.12 |
| v advance | RobotoFlex-Variable | 67.0 ±0.1 | — | — | 66.2 ±0.1 | 1.01 |
| v origin | RobotoFlex-Variable | 196.7 ±0.3 | — | — | 169.5 ±0.1 | 1.16 |
| outline unscaled | RobotoFlex-Variable | 849.6 ±1.6 | 870.9 ±1.3 | 0.98 | 834.4 ±1.3 | 1.02 |
| outline 48px | RobotoFlex-Variable | 897.6 ±2.6 | 1012.9 ±1.6 | 0.89 | 834.5 ±0.6 | 1.08 |
| autohint 16px normal | RobotoFlex-Variable | 620385.0 ±1016.8 | 4714.6 ±4.2 | 131.59 | — | — |
| autohint 16px light | RobotoFlex-Variable | 618442.3 ±669.4 | 3721.1 ±4.6 | 166.20 | — | — |
| raster 12px | RobotoFlex-Variable | 6871.7 ±10.4 | 5827.5 ±6.1 | 1.18 | — | — |
| raster 24px | RobotoFlex-Variable | 13213.2 ±19.0 | 10464.4 ±20.9 | 1.26 | — | — |
| raster 48px | RobotoFlex-Variable | 32117.9 ±49.4 | 21290.2 ±36.9 | 1.51 | — | — |
| raster 96px | RobotoFlex-Variable | 96099.7 ±109.4 | 52842.6 ±118.2 | 1.82 | — | — |
| cmap | SourceSerifVariable-Roman | 8597.3 ±18.5 | 8710.6 ±12.3 | 0.99 | 11696.2 ±25.2 | 0.74 |
| advance | SourceSerifVariable-Roman | 4.5 ±0.0 | 58.2 ±0.1 | 0.08 | 36.7 ±0.1 | 0.12 |
| v advance | SourceSerifVariable-Roman | 84.9 ±0.1 | — | — | 131.7 ±0.2 | 0.64 |
| v origin | SourceSerifVariable-Roman | 262.7 ±0.6 | — | — | 294.2 ±0.3 | 0.89 |
| outline unscaled | SourceSerifVariable-Roman | 1876.9 ±4.8 | 1824.7 ±1.7 | 1.03 | 1820.7 ±2.3 | 1.03 |
| outline 48px | SourceSerifVariable-Roman | 1979.2 ±2.5 | 2125.5 ±3.7 | 0.93 | 1820.1 ±2.5 | 1.09 |
| autohint 16px normal | SourceSerifVariable-Roman | 77811.9 ±80.1 | 10309.5 ±14.2 | 7.55 | — | — |
| autohint 16px light | SourceSerifVariable-Roman | 75913.4 ±105.3 | 8676.4 ±5.3 | 8.75 | — | — |
| raster 12px | SourceSerifVariable-Roman | 5513.2 ±8.2 | 4870.5 ±6.1 | 1.13 | — | — |
| raster 24px | SourceSerifVariable-Roman | 7557.4 ±6.9 | 6673.1 ±16.3 | 1.13 | — | — |
| raster 48px | SourceSerifVariable-Roman | 12058.0 ±21.0 | 10095.6 ±18.7 | 1.19 | — | — |
| raster 96px | SourceSerifVariable-Roman | 22254.8 ±27.1 | 17130.6 ±25.2 | 1.30 | — | — |
| HVAR item delta cached | RobotoFlex-Variable.ttf | 227.9 ±0.6 | — | — | — | — |
| HVAR item delta copied font | RobotoFlex-Variable.ttf | 1093.0 ±1.5 | — | — | — | — |
| HVAR item delta different font | RobotoFlex-Variable.ttf | 1095.6 ±2.3 | — | — | — | — |
| HVAR item delta cached | SourceSerifVariable-Roman.ttf | 130.2 ±0.3 | — | — | — | — |
| HVAR item delta copied font | SourceSerifVariable-Roman.ttf | 208.3 ±0.3 | — | — | — | — |
| HVAR item delta different font | SourceSerifVariable-Roman.ttf | 208.6 ±0.4 | — | — | — | — |
| MVAR item delta static default | SourceSerifVariable-Roman.ttf | 0.1 ±0.0 | — | — | — | — |
| HVAR item delta cached | AdobeVFPrototype.otf | 29.2 ±0.1 | — | — | — | — |
| HVAR item delta copied font | AdobeVFPrototype.otf | 50.8 ±0.1 | — | — | — | — |
| HVAR item delta different font | AdobeVFPrototype.otf | 50.9 ±0.1 | — | — | — | — |
| MVAR item delta static default | AdobeVFPrototype.otf | 0.3 ±0.0 | — | — | — | — |
| shaping en-thelittleprince.txt | Roboto-Regular | 70692.2 ±123.7 | — | — | 10669.2 ±13.7 | 6.63 |
| first shaping en-thelittleprince.txt | Roboto-Regular | 134.9 ±0.6 | — | — | 101.7 ±0.4 | 1.33 |
| shaping en-words.txt | Roboto-Regular | 90706.1 ±100.0 | — | — | 19023.2 ±14.5 | 4.77 |
| first shaping en-words.txt | Roboto-Regular | 80.4 ±0.2 | — | — | 91.1 ±0.1 | 0.88 |
| shaping react-dom.txt | SourceSerifVariable-Roman | 560050.0 ±542.3 | — | — | 148507.4 ±102.6 | 3.77 |
| first shaping react-dom.txt | SourceSerifVariable-Roman | 38.9 ±0.1 | — | — | 28.5 ±0.0 | 1.37 |
| shaping hi-words.txt | NotoSansDevanagari-Regular | 97540.9 ±170.6 | — | — | 47143.9 ±117.2 | 2.07 |
| first shaping hi-words.txt | NotoSansDevanagari-Regular | 104.8 ±0.3 | — | — | 78.3 ±0.1 | 1.34 |
| shaping fa-thelittleprince.txt | Amiri-Regular | 159123.8 ±248.4 | — | — | 74381.6 ±80.1 | 2.14 |
| first shaping fa-thelittleprince.txt | Amiri-Regular | 216.1 ±0.5 | — | — | 89.5 ±0.3 | 2.41 |
| shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 469193.7 ±1663.9 | — | — | 118281.3 ±207.8 | 3.97 |
| first shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 409.2 ±1.0 | — | — | 3212.8 ±5.1 | 0.13 |
| shaping fa-words.txt | NotoNastaliqUrdu-Regular | 517850.9 ±606.5 | — | — | 150690.5 ±227.7 | 3.44 |
| first shaping fa-words.txt | NotoNastaliqUrdu-Regular | 344.4 ±0.8 | — | — | 3193.3 ±3.3 | 0.11 |
| shaping fa-thelittleprince.txt | Gulzar-Regular | 9038423.6 ±11019.9 | — | — | 1935424.1 ±3404.0 | 4.67 |
| first shaping fa-thelittleprince.txt | Gulzar-Regular | 3458.1 ±9.7 | — | — | 3129.0 ±8.1 | 1.11 |
| shaping fa-words.txt | Gulzar-Regular | 6282789.7 ±12118.4 | — | — | 1411480.7 ±3210.0 | 4.45 |
| first shaping fa-words.txt | Gulzar-Regular | 2148.2 ±4.9 | — | — | 2778.6 ±19.5 | 0.77 |
| shaping duployan.txt | NotoSansDuployan-Regular | 22231455.7 ±48027.9 | — | — | 3392601.6 ±6734.1 | 6.55 |
| first shaping duployan.txt | NotoSansDuployan-Regular | 76415.5 ±119.8 | — | — | 12499.3 ±18.0 | 6.11 |
| shaping ja-runs.txt | Mplus1p-Regular | 56890.6 ±59.1 | — | — | 36907.1 ±81.3 | 1.54 |
| first shaping ja-runs.txt | Mplus1p-Regular | 32.6 ±0.0 | — | — | 28.9 ±0.0 | 1.13 |
| shaping ja-runs.txt TTB | Mplus1p-Regular | 79312.9 ±208.7 | — | — | 49862.9 ±78.9 | 1.59 |
| first shaping ja-runs.txt TTB | Mplus1p-Regular | 32.1 ±0.0 | — | — | 18.2 ±0.0 | 1.76 |
| shaping role-default-und | extra/arabic | 5.0 ±0.0 | — | — | 3.0 ±0.0 | 1.67 |
| first shaping role-default-und | extra/arabic | 62.8 ±0.2 | — | — | 40.9 ±0.2 | 1.54 |
| shaping role-default-und | extra/devanagari | 6.0 ±0.0 | — | — | 3.6 ±0.0 | 1.69 |
| first shaping role-default-und | extra/devanagari | 204.8 ±0.6 | — | — | 1507.4 ±3.8 | 0.14 |
| shaping role-default-und | extra/khmer | 3.0 ±0.0 | — | — | 2.1 ±0.0 | 1.47 |
| first shaping role-default-und | extra/khmer | 80.2 ±0.3 | — | — | 45.9 ±0.2 | 1.75 |
| shaping role-default-und | extra/myanmar | 6.8 ±0.0 | — | — | 3.4 ±0.0 | 2.00 |
| first shaping role-default-und | extra/myanmar | 204.7 ±0.9 | — | — | 102.2 ±0.5 | 2.00 |
| shaping role-default-und | extra/balinese | 26.1 ±0.1 | — | — | 12.6 ±0.0 | 2.08 |
| first shaping role-default-und | extra/balinese | 268.1 ±1.1 | — | — | 92.4 ±0.4 | 2.90 |
| shaping role-default-und | extra/hebrew | 4.3 ±0.0 | — | — | 2.6 ±0.0 | 1.68 |
| first shaping role-default-und | extra/hebrew | 26.7 ±0.1 | — | — | 20.7 ±0.1 | 1.29 |
| shaping role-default-und | extra/source-serif | 3.9 ±0.0 | — | — | 1.5 ±0.0 | 2.66 |
| first shaping role-default-und | extra/source-serif | 71.0 ±0.2 | — | — | 38.4 ±0.1 | 1.85 |
| shaping role-default-und TTB | extra/source-han | 1.3 ±0.0 | — | — | 0.9 ±0.0 | 1.47 |
| first shaping role-default-und TTB | extra/source-han | 149.8 ±0.3 | — | — | 55.6 ±0.1 | 2.69 |
| shaping role-default-und | extra/amstelvar | 1.7 ±0.0 | — | — | 1.0 ±0.0 | 1.69 |
| first shaping role-default-und | extra/amstelvar | 8.1 ±0.0 | — | — | 20.3 ±0.0 | 0.40 |
| shaping react-dom.txt wght=500 | SourceSerifVariable-Roman | 682689.6 ±1412.9 | — | — | 167578.4 ±94.7 | 4.07 |
| subset (42 glyphs, retain-gids) | Roboto-Regular | 450.0 ±2.7 | — | — | 235.8 ±0.9 | 1.91 |
| subset (2322 characters) | Roboto-Regular | 538.0 ±1.1 | — | — | 258.3 ±1.0 | 2.08 |
| subset prepared (42 glyphs, retain-gids) | Roboto-Regular | 279.0 ±1.6 | — | — | 160.9 ±0.7 | 1.73 |
| subset prepared (2322 characters) | Roboto-Regular | 422.2 ±2.3 | — | — | 192.6 ±0.5 | 2.19 |
| preprocess | Roboto-Regular | 344.2 ±0.5 | — | — | 1273.3 ±4.3 | 0.27 |
| subset (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 106827.0 ±342.1 | — | — | 27906.1 ±650.9 | 3.83 |
| subset (2322 characters) | SourceHanSans-Regular_subset | 67707.0 ±275.7 | — | — | 26861.9 ±263.8 | 2.52 |
| subset prepared (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 75196.2 ±406.4 | — | — | 8171.3 ±74.2 | 9.20 |
| subset prepared (2322 characters) | SourceHanSans-Regular_subset | 36561.0 ±404.0 | — | — | 7914.3 ±85.2 | 4.62 |
| preprocess | SourceHanSans-Regular_subset | 109606.4 ±1219.4 | — | — | 102207.1 ±806.2 | 1.07 |
| subset (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 183.8 ±0.6 | — | — | 278.8 ±1.3 | 0.66 |
| subset (2322 characters) | NotoNastaliqUrdu-Bold | 290.7 ±2.3 | — | — | 296.2 ±1.1 | 0.98 |
| subset prepared (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 150.3 ±0.3 | — | — | 116.2 ±0.2 | 1.29 |
| subset prepared (2322 characters) | NotoNastaliqUrdu-Bold | 258.0 ±0.4 | — | — | 138.5 ±0.6 | 1.86 |
| preprocess | NotoNastaliqUrdu-Bold | 88.0 ±0.2 | — | — | 24981.2 ±63.4 | 0.00 |
| subset unicode range 10 | Roboto-Regular.ttf | 112.4 ±0.3 | — | — | 76.2 ±0.3 | 1.47 |
| subset unicode range 10, retain-gids | Roboto-Regular.ttf | 112.6 ±0.4 | — | — | 76.5 ±0.3 | 1.47 |
| subset unicode range 64 | Roboto-Regular.ttf | 292.4 ±1.0 | — | — | 176.3 ±0.5 | 1.66 |
| subset unicode range 64, retain-gids | Roboto-Regular.ttf | 307.1 ±1.2 | — | — | 181.7 ±0.6 | 1.69 |
| subset unicode range 512 | Roboto-Regular.ttf | 1497.6 ±3.9 | — | — | 730.7 ±3.0 | 2.05 |
| subset unicode range 512, retain-gids | Roboto-Regular.ttf | 1537.1 ±7.9 | — | — | 742.8 ±4.0 | 2.07 |
| subset unicode range 1000 | Roboto-Regular.ttf | 2159.3 ±5.6 | — | — | 1044.8 ±6.4 | 2.07 |
| subset unicode range 1000, retain-gids | Roboto-Regular.ttf | 2191.7 ±3.9 | — | — | 1048.8 ±4.4 | 2.09 |
| subset unicode range 10 | Amiri-Regular.ttf | 253.8 ±1.0 | — | — | 134.3 ±0.5 | 1.89 |
| subset unicode range 10, retain-gids | Amiri-Regular.ttf | 259.5 ±1.7 | — | — | 134.1 ±0.3 | 1.94 |
| subset unicode range 64 | Amiri-Regular.ttf | 516.5 ±1.5 | — | — | 256.6 ±0.7 | 2.01 |
| subset unicode range 64, retain-gids | Amiri-Regular.ttf | 680.9 ±1.8 | — | — | 326.3 ±1.1 | 2.09 |
| subset unicode range 512 | Amiri-Regular.ttf | 7227.3 ±17.7 | — | — | 4341.1 ±7.8 | 1.66 |
| subset unicode range 512, retain-gids | Amiri-Regular.ttf | 7428.2 ±9.8 | — | — | 4363.0 ±9.0 | 1.70 |
| subset unicode range 4096 | Amiri-Regular.ttf | 11945.1 ±19.7 | — | — | 6900.4 ±25.0 | 1.73 |
| subset unicode range 4096, retain-gids | Amiri-Regular.ttf | 11905.2 ±10.1 | — | — | 6909.1 ±17.0 | 1.72 |
| subset unicode range 10 | NotoNastaliqUrdu-Regular.ttf | 129.8 ±0.5 | — | — | 100.3 ±0.3 | 1.29 |
| subset unicode range 10, retain-gids | NotoNastaliqUrdu-Regular.ttf | 155.6 ±0.5 | — | — | 111.1 ±0.5 | 1.40 |
| subset unicode range 64 | NotoNastaliqUrdu-Regular.ttf | 41659.5 ±71.7 | — | — | 4335.2 ±7.7 | 9.61 |
| subset unicode range 64, retain-gids | NotoNastaliqUrdu-Regular.ttf | 41688.8 ±76.8 | — | — | 4353.8 ±6.7 | 9.58 |
| subset unicode range 512 | NotoNastaliqUrdu-Regular.ttf | 142031.9 ±280.2 | — | — | 55458.0 ±155.6 | 2.56 |
| subset unicode range 512, retain-gids | NotoNastaliqUrdu-Regular.ttf | 141348.0 ±254.2 | — | — | 55433.6 ±173.5 | 2.55 |
| subset unicode range 1400 | NotoNastaliqUrdu-Regular.ttf | 142088.6 ±248.8 | — | — | 55284.6 ±181.9 | 2.57 |
| subset unicode range 1400, retain-gids | NotoNastaliqUrdu-Regular.ttf | 141444.4 ±393.1 | — | — | 55490.3 ±143.8 | 2.55 |
| subset unicode range 10 | NotoSansDevanagari-Regular.ttf | 124.6 ±0.2 | — | — | 95.7 ±0.2 | 1.30 |
| subset unicode range 10, retain-gids | NotoSansDevanagari-Regular.ttf | 143.5 ±0.4 | — | — | 103.9 ±0.3 | 1.38 |
| subset unicode range 64 | NotoSansDevanagari-Regular.ttf | 326.1 ±1.0 | — | — | 219.2 ±1.0 | 1.49 |
| subset unicode range 64, retain-gids | NotoSansDevanagari-Regular.ttf | 345.2 ±1.4 | — | — | 222.3 ±0.4 | 1.55 |
| subset unicode range 512 | NotoSansDevanagari-Regular.ttf | 6028.5 ±7.3 | — | — | 2838.8 ±4.6 | 2.12 |
| subset unicode range 512, retain-gids | NotoSansDevanagari-Regular.ttf | 6041.9 ±12.3 | — | — | 2841.4 ±6.1 | 2.13 |
| subset unicode range 1000 | NotoSansDevanagari-Regular.ttf | 6031.2 ±7.0 | — | — | 2843.2 ±6.5 | 2.12 |
| subset unicode range 1000, retain-gids | NotoSansDevanagari-Regular.ttf | 6041.6 ±11.0 | — | — | 2840.5 ±8.8 | 2.13 |
| subset unicode range 10 | Mplus1p-Regular.ttf | 99.9 ±0.5 | — | — | 73.4 ±0.2 | 1.36 |
| subset unicode range 10, retain-gids | Mplus1p-Regular.ttf | 99.3 ±0.3 | — | — | 73.4 ±0.2 | 1.35 |
| subset unicode range 64 | Mplus1p-Regular.ttf | 266.1 ±1.0 | — | — | 160.9 ±0.3 | 1.65 |
| subset unicode range 64, retain-gids | Mplus1p-Regular.ttf | 265.9 ±0.5 | — | — | 161.2 ±0.7 | 1.65 |
| subset unicode range 512 | Mplus1p-Regular.ttf | 916.6 ±4.0 | — | — | 456.5 ±1.1 | 2.01 |
| subset unicode range 512, retain-gids | Mplus1p-Regular.ttf | 1200.0 ±4.0 | — | — | 577.7 ±1.8 | 2.08 |
| subset unicode range 4096 | Mplus1p-Regular.ttf | 6424.0 ±35.0 | — | — | 2890.7 ±9.9 | 2.22 |
| subset unicode range 4096, retain-gids | Mplus1p-Regular.ttf | 6601.8 ±23.1 | — | — | 2964.0 ±10.6 | 2.23 |
| subset unicode range 10000 | Mplus1p-Regular.ttf | 13870.8 ±51.2 | — | — | 5978.4 ±52.7 | 2.32 |
| subset unicode range 10000, retain-gids | Mplus1p-Regular.ttf | 13882.9 ±81.7 | — | — | 5929.0 ±41.5 | 2.34 |
| subset unicode range 10 | SourceHanSans-Regular_subset.otf | 294.3 ±1.0 | — | — | 117.4 ±0.4 | 2.51 |
| subset unicode range 10, retain-gids | SourceHanSans-Regular_subset.otf | 56387.4 ±236.5 | — | — | 402.9 ±1.8 | 139.97 |
| subset unicode range 64 | SourceHanSans-Regular_subset.otf | 575.0 ±2.8 | — | — | 202.9 ±0.9 | 2.83 |
| subset unicode range 64, retain-gids | SourceHanSans-Regular_subset.otf | 56503.9 ±87.2 | — | — | 483.7 ±2.3 | 116.82 |
| subset unicode range 512 | SourceHanSans-Regular_subset.otf | 2756.1 ±8.0 | — | — | 1299.2 ±5.3 | 2.12 |
| subset unicode range 512, retain-gids | SourceHanSans-Regular_subset.otf | 59244.9 ±391.8 | — | — | 1568.1 ±4.8 | 37.78 |
| subset unicode range 4096 | SourceHanSans-Regular_subset.otf | 63977.0 ±518.5 | — | — | 14692.3 ±612.2 | 4.35 |
| subset unicode range 4096, retain-gids | SourceHanSans-Regular_subset.otf | 88932.0 ±434.5 | — | — | 14918.0 ±261.2 | 5.96 |
| subset unicode range 10000 | SourceHanSans-Regular_subset.otf | 90183.8 ±868.3 | — | — | 19542.1 ±632.0 | 4.61 |
| subset unicode range 10000, retain-gids | SourceHanSans-Regular_subset.otf | 96577.2 ±485.5 | — | — | 20173.7 ±479.9 | 4.79 |
| subset unicode range 10 | SourceSansPro-Regular.otf | 223.8 ±0.8 | — | — | 127.2 ±0.4 | 1.76 |
| subset unicode range 10, retain-gids | SourceSansPro-Regular.otf | 1323.7 ±5.1 | — | — | 245.6 ±1.1 | 5.39 |
| subset unicode range 64 | SourceSansPro-Regular.otf | 511.2 ±3.4 | — | — | 274.6 ±1.3 | 1.86 |
| subset unicode range 64, retain-gids | SourceSansPro-Regular.otf | 1812.4 ±17.4 | — | — | 405.2 ±2.5 | 4.47 |
| subset unicode range 512 | SourceSansPro-Regular.otf | 2405.0 ±5.7 | — | — | 1086.6 ±6.0 | 2.21 |
| subset unicode range 512, retain-gids | SourceSansPro-Regular.otf | 3343.4 ±7.0 | — | — | 1200.9 ±4.4 | 2.78 |
| subset unicode range 2000 | SourceSansPro-Regular.otf | 5188.2 ±29.3 | — | — | 2202.0 ±10.5 | 2.36 |
| subset unicode range 2000, retain-gids | SourceSansPro-Regular.otf | 5558.6 ±13.0 | — | — | 2282.9 ±14.7 | 2.43 |
