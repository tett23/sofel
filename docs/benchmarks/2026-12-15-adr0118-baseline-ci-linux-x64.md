# adr0118-baseline の計測（CI、linux-x64、2026-12-15）

[ADR 0080](../adr/0080-ci-benchmark-records.md) のワークフローで取った記録である。
時間は1回あたりの中央値（±中央絶対偏差）、単位はマイクロ秒で、比が1未満なら sofel が速い。

## 環境

| 項目 | 値 |
| --- | --- |
| ランナーのイメージと版 | ubuntu26 20261129.15.1 |
| OS の名前と版 | Ubuntu 26.04.1 LTS |
| CPU の名前 | Intel(R) Xeon(R) 6975P-C |
| 論理 CPU の数 | 4 |
| メモリ | 16077520 kB |
| 計測の直前の負荷平均 |  01:46:18 up 10 min,  0 users,  load average: 3.20, 1.22, 0.48 |
| Rust の版 | rustc 1.99.1 (58cf8f9c3 2026-10-13) |
| C と C++ のコンパイラの版 | cc: cc (Ubuntu 15.2.0-16ubuntu1) 15.2.0; c++: c++ (Ubuntu 15.2.0-16ubuntu1) 15.2.0 |
| wasmtime の版 | wasmtime 48.0.11 (4a166e807 2026-12-04) |
| wasi-sdk の版 | wasi-sdk-34 |
| FreeType と HarfBuzz の版 | harfbuzz 3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372, freetype 37515cf56ba3349656049edbed89ffc6f6466f2d |
| sofel のコミット | 7844816fb59896dbdf66e008fe03bb61069664c3 |
| 実行の URL | https://github.com/tett23/sofel/actions/runs/49440631363 |

## ネイティブ

| 項目 | フォント | sofel (µs) | FreeType (µs) | sofel ÷ FreeType | HarfBuzz (µs) | sofel ÷ HarfBuzz |
|---|---|---:|---:|---:|---:|---:|
| location wght=500 | RobotoFlex-Variable | 14.4 ±0.0 | 0.0 ±0.0 | 1025.65 | 0.4 ±0.0 | 35.69 |
| box wght=500 | RobotoFlex-Variable | 4418.8 ±4.5 | — | — | 1570.8 ±1.3 | 2.81 |
| location with reference queries wght=499/500 | RobotoFlex-Variable | 14.6 ±0.0 | 1.3 ±0.0 | 10.95 | 2.2 ±0.0 | 6.52 |
| advance wght=500 | RobotoFlex-Variable | 112.3 ±0.1 | 48.9 ±0.1 | 2.29 | 81.2 ±0.1 | 1.38 |
| outline unscaled wght=500 | RobotoFlex-Variable | 4380.0 ±5.8 | 1208.6 ±2.1 | 3.62 | 1014.3 ±1.1 | 4.32 |
| outline 48px wght=500 | RobotoFlex-Variable | 4458.8 ±3.7 | 1315.0 ±2.3 | 3.39 | 1014.6 ±1.5 | 4.39 |
| raster 24px wght=500 | RobotoFlex-Variable | 10613.6 ±7.6 | 8369.6 ±11.1 | 1.27 | — | — |
| location wght=500 | SourceSerifVariable-Roman | 0.8 ±0.0 | 0.0 ±0.0 | 106.18 | 0.1 ±0.0 | 13.93 |
| box wght=500 | SourceSerifVariable-Roman | 2939.6 ±8.1 | — | — | 1025.4 ±1.6 | 2.87 |
| location with reference queries wght=499/500 | SourceSerifVariable-Roman | 0.8 ±0.0 | 0.5 ±0.0 | 1.56 | 0.9 ±0.0 | 0.88 |
| advance wght=500 | SourceSerifVariable-Roman | 97.3 ±0.1 | 28.6 ±0.1 | 3.40 | 52.1 ±0.0 | 1.87 |
| outline unscaled wght=500 | SourceSerifVariable-Roman | 3065.7 ±3.4 | 1688.7 ±1.7 | 1.82 | 1089.8 ±1.0 | 2.81 |
| outline 48px wght=500 | SourceSerifVariable-Roman | 3301.4 ±3.8 | 1933.5 ±2.8 | 1.71 | 1088.5 ±1.4 | 3.03 |
| raster 24px wght=500 | SourceSerifVariable-Roman | 6533.4 ±7.9 | 5635.8 ±5.2 | 1.16 | — | — |
| location wght=500 | AdobeVFPrototype | 12.4 ±0.0 | 0.0 ±0.0 | 1417.91 | 0.1 ±0.0 | 141.83 |
| box wght=500 | AdobeVFPrototype | 1211.4 ±1.1 | — | — | 1214.4 ±2.1 | 1.00 |
| location with reference queries wght=499/500 | AdobeVFPrototype | 12.5 ±0.1 | 4.5 ±0.0 | 2.75 | 3.2 ±0.0 | 3.91 |
| advance wght=500 | AdobeVFPrototype | 21.4 ±0.0 | 6.8 ±0.0 | 3.17 | 9.0 ±0.0 | 2.37 |
| outline unscaled wght=500 | AdobeVFPrototype | 4075.3 ±7.8 | 1219.2 ±3.0 | 3.34 | 1192.3 ±3.0 | 3.42 |
| outline 48px wght=500 | AdobeVFPrototype | 4025.8 ±7.3 | 1256.1 ±3.6 | 3.20 | 1191.9 ±3.2 | 3.38 |
| raster 24px wght=500 | AdobeVFPrototype | 4786.7 ±6.3 | 2111.5 ±2.9 | 2.27 | — | — |
| Unicode properties (1682970 characters) | perf/texts | 11021.1 ±9.3 | — | — | 11359.0 ±9.1 | 0.97 |
| cmap | extra/arabic | 0.1 ±0.0 | 0.1 ±0.0 | 0.98 | 0.1 ±0.0 | 0.72 |
| advance | extra/arabic | 0.1 ±0.0 | 1.6 ±0.0 | 0.09 | 0.9 ±0.0 | 0.16 |
| outline unscaled sampled | extra/arabic | 51.1 ±0.1 | 46.9 ±0.2 | 1.09 | — | — |
| cmap | extra/devanagari | 0.1 ±0.0 | 0.1 ±0.0 | 1.11 | 0.1 ±0.0 | 0.81 |
| advance | extra/devanagari | 0.1 ±0.0 | 1.7 ±0.0 | 0.09 | 0.9 ±0.0 | 0.16 |
| outline unscaled sampled | extra/devanagari | 62.9 ±0.2 | 54.5 ±0.1 | 1.15 | — | — |
| cmap | extra/khmer | 0.1 ±0.0 | 0.1 ±0.0 | 1.08 | 0.1 ±0.0 | 1.01 |
| advance | extra/khmer | 0.1 ±0.0 | 1.6 ±0.0 | 0.09 | 0.9 ±0.0 | 0.16 |
| outline unscaled sampled | extra/khmer | 62.0 ±0.1 | 50.0 ±0.2 | 1.24 | — | — |
| cmap | extra/myanmar | 0.1 ±0.0 | 0.1 ±0.0 | 1.08 | 0.1 ±0.0 | 1.05 |
| advance | extra/myanmar | 0.1 ±0.0 | 1.7 ±0.0 | 0.09 | 0.8 ±0.0 | 0.17 |
| outline unscaled sampled | extra/myanmar | 69.5 ±0.2 | 58.7 ±0.1 | 1.18 | — | — |
| cmap | extra/balinese | 0.1 ±0.0 | 0.1 ±0.0 | 1.06 | 0.1 ±0.0 | 1.01 |
| advance | extra/balinese | 0.1 ±0.0 | 1.7 ±0.0 | 0.09 | 0.9 ±0.0 | 0.16 |
| outline unscaled sampled | extra/balinese | 97.8 ±0.2 | 80.0 ±0.3 | 1.22 | — | — |
| cmap | extra/hebrew | 0.1 ±0.0 | 0.1 ±0.0 | 1.05 | 0.1 ±0.0 | 0.96 |
| advance | extra/hebrew | 0.1 ±0.0 | 1.7 ±0.0 | 0.09 | 0.9 ±0.0 | 0.16 |
| outline unscaled sampled | extra/hebrew | 35.5 ±0.1 | 35.1 ±0.1 | 1.01 | — | — |
| cmap | extra/source-serif | 0.1 ±0.0 | 0.1 ±0.0 | 1.00 | 0.1 ±0.0 | 0.74 |
| advance | extra/source-serif | 0.1 ±0.0 | 1.4 ±0.0 | 0.10 | 0.9 ±0.0 | 0.16 |
| outline unscaled sampled | extra/source-serif | 2573.4 ±5.6 | 712.5 ±2.8 | 3.61 | — | — |
| cmap | extra/stix-math | 0.1 ±0.0 | 0.1 ±0.0 | 0.98 | 0.1 ±0.0 | 0.79 |
| advance | extra/stix-math | 0.1 ±0.0 | 1.4 ±0.0 | 0.10 | 0.8 ±0.0 | 0.17 |
| outline unscaled sampled | extra/stix-math | 258.1 ±0.5 | 308.6 ±0.8 | 0.84 | — | — |
| MATH constants | extra/stix-math | 0.1 ±0.0 | — | — | 0.3 ±0.0 | 0.28 |
| cmap | extra/source-han | 0.1 ±0.0 | 0.1 ±0.0 | 0.87 | 0.2 ±0.0 | 0.76 |
| advance | extra/source-han | 0.1 ±0.0 | 1.4 ±0.0 | 0.10 | 0.9 ±0.0 | 0.16 |
| outline unscaled sampled | extra/source-han | 267.6 ±0.4 | 178.3 ±0.5 | 1.50 | — | — |
| vertical advance | extra/source-han | 0.7 ±0.0 | — | — | 0.8 ±0.0 | 0.98 |
| cmap | extra/amstelvar | 0.1 ±0.0 | 0.1 ±0.0 | 0.97 | 0.1 ±0.0 | 0.82 |
| advance | extra/amstelvar | 0.1 ±0.0 | 1.6 ±0.0 | 0.09 | 0.8 ±0.0 | 0.17 |
| outline unscaled sampled | extra/amstelvar | 67.5 ±0.2 | 67.2 ±0.1 | 1.00 | — | — |
| cmap | extra/color-cff | 0.1 ±0.0 | 0.1 ±0.0 | 1.25 | 0.1 ±0.0 | 0.95 |
| advance | extra/color-cff | 0.0 ±0.0 | 0.4 ±0.0 | 0.11 | 0.2 ±0.0 | 0.20 |
| outline unscaled sampled | extra/color-cff | 12.0 ±0.0 | 7.7 ±0.0 | 1.55 | — | — |
| cmap | extra/color-sbix | 0.1 ±0.0 | 0.1 ±0.0 | 1.25 | 0.1 ±0.0 | 0.95 |
| advance | extra/color-sbix | 0.0 ±0.0 | 0.4 ±0.0 | 0.10 | 0.2 ±0.0 | 0.20 |
| outline unscaled sampled | extra/color-sbix | 1.3 ±0.0 | 1.5 ±0.0 | 0.91 | — | — |
| cmap | extra/color-svg | 0.1 ±0.0 | 0.1 ±0.0 | 1.26 | 0.1 ±0.0 | 0.96 |
| advance | extra/color-svg | 0.0 ±0.0 | 0.4 ±0.0 | 0.10 | 0.2 ±0.0 | 0.20 |
| outline unscaled sampled | extra/color-svg | 1.4 ±0.0 | 1.5 ±0.0 | 0.92 | — | — |
| outline unscaled | SourceSansPro-Regular | 4308.2 ±6.2 | 3830.4 ±7.8 | 1.12 | 1610.9 ±4.3 | 2.67 |
| outline 48px | SourceSansPro-Regular | 4392.0 ±7.4 | 4018.2 ±5.9 | 1.09 | 1612.1 ±4.7 | 2.72 |
| autohint 16px normal | SourceSansPro-Regular | 10963.3 ±10.0 | 9356.2 ±8.1 | 1.17 | — | — |
| autohint 16px light | SourceSansPro-Regular | 9599.7 ±11.2 | 8259.6 ±5.9 | 1.16 | — | — |
| outlines new | SourceSansPro-Regular | 8.5 ±0.0 | — | — | — | — |
| raster 12px | SourceSansPro-Regular | 6755.0 ±11.5 | 6185.9 ±9.1 | 1.09 | — | — |
| raster 24px | SourceSansPro-Regular | 7977.9 ±7.2 | 7390.0 ±10.6 | 1.08 | — | — |
| raster 48px | SourceSansPro-Regular | 10364.8 ±19.2 | 9920.7 ±15.2 | 1.04 | — | — |
| raster 96px | SourceSansPro-Regular | 14904.2 ±8.2 | 14209.2 ±13.7 | 1.05 | — | — |
| open (FreeType) | SourceSansPro-Regular | 7.7 ±0.0 | 17.8 ±0.0 | 0.43 | — | — |
| glyph extents | SourceSansPro-Regular | 1685.2 ±1.9 | — | — | 1668.6 ±1.8 | 1.01 |
| open (HarfBuzz) | SourceSansPro-Regular | 1.2 ±0.0 | — | — | 1.9 ±0.0 | 0.63 |
| glyph names | SourceSansPro-Regular | 29.7 ±0.0 | — | — | 163.7 ±0.1 | 0.18 |
| glyph from name | SourceSansPro-Regular | 871.9 ±1.1 | — | — | 358.1 ±0.4 | 2.43 |
| outline unscaled | NotoSerifMyanmar-Regular | 2040.8 ±4.3 | 1605.3 ±5.2 | 1.27 | 879.1 ±2.5 | 2.32 |
| outline 48px | NotoSerifMyanmar-Regular | 2084.1 ±3.0 | 1736.3 ±3.6 | 1.20 | 879.8 ±2.5 | 2.37 |
| autohint 16px normal | NotoSerifMyanmar-Regular | 6227.9 ±8.3 | 5191.1 ±7.4 | 1.20 | — | — |
| autohint 16px light | NotoSerifMyanmar-Regular | 5826.2 ±7.5 | 4821.8 ±6.0 | 1.21 | — | — |
| outlines new | NotoSerifMyanmar-Regular | 4.8 ±0.0 | — | — | — | — |
| raster 12px | NotoSerifMyanmar-Regular | 3649.3 ±5.8 | 3347.1 ±6.5 | 1.09 | — | — |
| raster 24px | NotoSerifMyanmar-Regular | 4509.9 ±4.3 | 4386.6 ±5.5 | 1.03 | — | — |
| raster 48px | NotoSerifMyanmar-Regular | 6653.7 ±7.5 | 6731.5 ±10.9 | 0.99 | — | — |
| raster 96px | NotoSerifMyanmar-Regular | 10336.0 ±14.0 | 11093.6 ±19.3 | 0.93 | — | — |
| open (FreeType) | NotoSerifMyanmar-Regular | 4.1 ±0.0 | 9.4 ±0.0 | 0.44 | — | — |
| glyph extents | NotoSerifMyanmar-Regular | 941.1 ±0.6 | — | — | 962.3 ±1.4 | 0.98 |
| open (HarfBuzz) | NotoSerifMyanmar-Regular | 0.8 ±0.0 | — | — | 1.6 ±0.0 | 0.49 |
| glyph names | NotoSerifMyanmar-Regular | 12.7 ±0.0 | — | — | 12.7 ±0.0 | 1.00 |
| glyph from name | NotoSerifMyanmar-Regular | 161.9 ±0.3 | — | — | 55.1 ±0.2 | 2.94 |
| outline unscaled | AdobeVFPrototype | 4036.7 ±6.0 | 1207.2 ±2.0 | 3.34 | 1129.6 ±1.7 | 3.57 |
| outline 48px | AdobeVFPrototype | 4046.6 ±6.6 | 1242.7 ±2.0 | 3.26 | 1129.8 ±1.4 | 3.58 |
| autohint 16px normal | AdobeVFPrototype | 5624.0 ±14.9 | 2369.5 ±2.5 | 2.37 | — | — |
| autohint 16px light | AdobeVFPrototype | 5273.9 ±11.5 | 2082.2 ±3.3 | 2.53 | — | — |
| outlines new | AdobeVFPrototype | 6.8 ±0.0 | — | — | — | — |
| raster 12px | AdobeVFPrototype | 4529.7 ±8.2 | 1747.2 ±2.8 | 2.59 | — | — |
| raster 24px | AdobeVFPrototype | 4798.1 ±7.8 | 2071.3 ±2.4 | 2.32 | — | — |
| raster 48px | AdobeVFPrototype | 5290.0 ±9.4 | 2700.9 ±3.7 | 1.96 | — | — |
| raster 96px | AdobeVFPrototype | 6167.5 ±7.7 | 3800.9 ±3.2 | 1.62 | — | — |
| open (FreeType) | AdobeVFPrototype | 5.6 ±0.0 | 9.2 ±0.0 | 0.61 | — | — |
| glyph extents | AdobeVFPrototype | 1077.9 ±2.0 | — | — | 1208.0 ±1.1 | 0.89 |
| open (HarfBuzz) | AdobeVFPrototype | 1.5 ±0.0 | — | — | 2.1 ±0.0 | 0.74 |
| outline unscaled | SourceHanSans-Regular_subset | 50363.9 ±78.4 | 49818.4 ±44.2 | 1.01 | 20155.5 ±39.5 | 2.50 |
| outline 48px | SourceHanSans-Regular_subset | 51285.7 ±48.2 | 52779.4 ±67.0 | 0.97 | 20168.6 ±31.4 | 2.54 |
| autohint 16px normal | SourceHanSans-Regular_subset | 181902.3 ±107.1 | 170948.8 ±57.5 | 1.06 | — | — |
| autohint 16px light | SourceHanSans-Regular_subset | 181248.3 ±123.3 | 170521.5 ±84.2 | 1.06 | — | — |
| outlines new | SourceHanSans-Regular_subset | 53.5 ±0.1 | — | — | — | — |
| raster 12px | SourceHanSans-Regular_subset | 80315.8 ±64.7 | 86550.2 ±71.9 | 0.93 | — | — |
| raster 24px | SourceHanSans-Regular_subset | 98424.7 ±51.5 | 111991.9 ±55.9 | 0.88 | — | — |
| raster 48px | SourceHanSans-Regular_subset | 127871.3 ±71.2 | 155161.3 ±111.4 | 0.82 | — | — |
| raster 96px | SourceHanSans-Regular_subset | 190126.0 ±86.8 | 232365.4 ±75.5 | 0.82 | — | — |
| cid | SourceHanSans-Regular_subset | 178.5 ±0.1 | 194.3 ±2.0 | 0.92 | — | — |
| cid (no index) | SourceHanSans-Regular_subset | 141235.5 ±389.9 | 200.5 ±2.0 | 704.36 | — | — |
| open (FreeType) | SourceHanSans-Regular_subset | 51.7 ±0.0 | 83.0 ±0.2 | 0.62 | — | — |
| glyph extents | SourceHanSans-Regular_subset | 23199.7 ±28.6 | — | — | 20965.6 ±24.8 | 1.11 |
| open (HarfBuzz) | SourceHanSans-Regular_subset | 6.7 ±0.0 | — | — | 6.2 ±0.0 | 1.09 |
| glyph color format | extra/color-cff | 1.6 ±0.0 | — | — | 0.3 ±0.0 | 5.42 |
| COLRv1 paint | extra/color-cff | 3.9 ±0.0 | 0.7 ±0.0 | 5.69 | 2.0 ±0.0 | 1.97 |
| COLRv1 recording | extra/color-cff | 4.2 ±0.0 | — | — | — | — |
| render_color raster 32px | extra/color-cff | 514.5 ±0.3 | — | — | — | — |
| render_color raster 96px | extra/color-cff | 4750.5 ±4.8 | — | — | — | — |
| color glyph extents | extra/color-cff | 7.3 ±0.0 | — | — | 2.8 ±0.0 | 2.66 |
| glyph color format | extra/color-sbix | 1.6 ±0.0 | — | — | 0.2 ±0.0 | 7.98 |
| render_color raster 32px | extra/color-sbix | 1555.0 ±1.8 | — | — | — | — |
| render_color raster 96px | extra/color-sbix | 3368.2 ±2.8 | — | — | — | — |
| bitmap data 16 ppem | extra/color-sbix | 3.8 ±0.0 | — | — | 2.5 ±0.0 | 1.52 |
| bitmap data 109 ppem | extra/color-sbix | 3.8 ±0.0 | — | — | 2.4 ±0.0 | 1.54 |
| bitmap data 136 ppem | extra/color-sbix | 3.9 ±0.0 | — | — | 2.8 ±0.0 | 1.39 |
| bitmap data 0 ppem | extra/color-sbix | 3.9 ±0.0 | — | — | 2.7 ±0.0 | 1.42 |
| color glyph extents | extra/color-sbix | 2.1 ±0.0 | — | — | 1.5 ±0.0 | 1.41 |
| glyph color format | extra/color-svg | 1.2 ±0.0 | — | — | 0.2 ±0.0 | 5.92 |
| SVG documents | extra/color-svg | 0.7 ±0.0 | — | — | 0.4 ±0.0 | 1.86 |
| color glyph extents | extra/color-svg | 1.5 ±0.0 | — | — | 0.6 ±0.0 | 2.55 |
| glyph color format | TwemojiMozilla.subset | 0.4 ±0.0 | — | — | 0.1 ±0.0 | 6.11 |
| COLRv0 layers | TwemojiMozilla.subset | 0.2 ±0.0 | 0.1 ±0.0 | 3.56 | 0.1 ±0.0 | 1.97 |
| COLRv0 raster 12px | TwemojiMozilla.subset | 17.4 ±0.0 | 15.9 ±0.0 | 1.10 | — | — |
| COLRv0 raster 24px | TwemojiMozilla.subset | 24.9 ±0.0 | 24.9 ±0.0 | 1.00 | — | — |
| COLRv0 raster 48px | TwemojiMozilla.subset | 43.7 ±0.1 | 52.1 ±0.1 | 0.84 | — | — |
| COLRv0 paint | TwemojiMozilla.subset | 0.6 ±0.0 | — | — | 0.3 ±0.0 | 2.03 |
| color glyph extents | TwemojiMozilla.subset | 4.2 ±0.0 | — | — | 3.0 ±0.0 | 1.40 |
| glyph color format | test_glyphs-glyf_colr_1 | 12.3 ±0.0 | — | — | 3.2 ±0.0 | 3.81 |
| COLRv0 layers | test_glyphs-glyf_colr_1 | 5.6 ±0.0 | 1.1 ±0.0 | 5.10 | 2.6 ±0.0 | 2.21 |
| COLRv0 raster 12px | test_glyphs-glyf_colr_1 | 94.1 ±0.2 | 93.0 ±0.1 | 1.01 | — | — |
| COLRv0 raster 24px | test_glyphs-glyf_colr_1 | 153.4 ±0.2 | 148.3 ±0.2 | 1.03 | — | — |
| COLRv0 raster 48px | test_glyphs-glyf_colr_1 | 284.1 ±0.2 | 252.2 ±0.3 | 1.13 | — | — |
| COLRv1 paint | test_glyphs-glyf_colr_1 | 52.0 ±0.1 | 11.0 ±0.0 | 4.73 | 29.4 ±0.1 | 1.77 |
| COLRv1 recording | test_glyphs-glyf_colr_1 | 54.9 ±0.1 | — | — | — | — |
| render_color raster 32px | test_glyphs-glyf_colr_1 | 3843.6 ±4.2 | — | — | — | — |
| render_color raster 96px | test_glyphs-glyf_colr_1 | 30577.2 ±19.9 | — | — | — | — |
| color glyph extents | test_glyphs-glyf_colr_1 | 49.2 ±0.1 | — | — | 28.5 ±0.1 | 1.73 |
| glyph color format | noto_handwriting-glyf_colr_1 | 1.2 ±0.0 | — | — | 0.2 ±0.0 | 5.69 |
| COLRv1 paint | noto_handwriting-glyf_colr_1 | 5.5 ±0.0 | 1.6 ±0.0 | 3.35 | 3.2 ±0.0 | 1.70 |
| COLRv1 recording | noto_handwriting-glyf_colr_1 | 5.9 ±0.0 | — | — | — | — |
| render_color raster 32px | noto_handwriting-glyf_colr_1 | 859.6 ±2.1 | — | — | — | — |
| render_color raster 96px | noto_handwriting-glyf_colr_1 | 6294.4 ±5.5 | — | — | — | — |
| color glyph extents | noto_handwriting-glyf_colr_1 | 5.0 ±0.0 | — | — | 1.5 ±0.0 | 3.39 |
| glyph color format | NotoColorEmoji.subset | 1.2 ±0.0 | — | — | 0.0 ±0.0 | 25.82 |
| render_color raster 32px | NotoColorEmoji.subset | 891.8 ±1.5 | — | — | — | — |
| render_color raster 96px | NotoColorEmoji.subset | 1954.7 ±2.3 | — | — | — | — |
| bitmap data 16 ppem | NotoColorEmoji.subset | 1.2 ±0.0 | — | — | 0.7 ±0.0 | 1.76 |
| bitmap data 109 ppem | NotoColorEmoji.subset | 1.2 ±0.0 | — | — | 0.7 ±0.0 | 1.75 |
| bitmap data 136 ppem | NotoColorEmoji.subset | 1.2 ±0.0 | — | — | 0.8 ±0.0 | 1.59 |
| bitmap data 0 ppem | NotoColorEmoji.subset | 1.2 ±0.0 | — | — | 0.7 ±0.0 | 1.65 |
| color glyph extents | NotoColorEmoji.subset | 0.6 ±0.0 | — | — | 0.4 ±0.0 | 1.30 |
| glyph color format | noto_handwriting-sbix | 0.8 ±0.0 | — | — | 0.1 ±0.0 | 7.84 |
| render_color raster 32px | noto_handwriting-sbix | 1104.5 ±1.7 | — | — | — | — |
| render_color raster 96px | noto_handwriting-sbix | 2316.2 ±2.0 | — | — | — | — |
| bitmap data 16 ppem | noto_handwriting-sbix | 2.0 ±0.0 | — | — | 1.3 ±0.0 | 1.56 |
| bitmap data 109 ppem | noto_handwriting-sbix | 2.0 ±0.0 | — | — | 1.3 ±0.0 | 1.57 |
| bitmap data 136 ppem | noto_handwriting-sbix | 2.1 ±0.0 | — | — | 1.5 ±0.0 | 1.41 |
| bitmap data 0 ppem | noto_handwriting-sbix | 2.1 ±0.0 | — | — | 1.4 ±0.0 | 1.44 |
| color glyph extents | noto_handwriting-sbix | 1.0 ±0.0 | — | — | 0.7 ±0.0 | 1.39 |
| glyph color format | chromacheck-svg | 0.1 ±0.0 | — | — | 0.0 ±0.0 | 4.95 |
| SVG documents | chromacheck-svg | 0.1 ±0.0 | — | — | 0.0 ±0.0 | 2.06 |
| color glyph extents | chromacheck-svg | 0.2 ±0.0 | — | — | 0.1 ±0.0 | 2.51 |
| bitmap pixels 16 ppem | EBDT (built, 200 glyphs) | 70.1 ±0.0 | 50.8 ±0.2 | 1.38 | — | — |
| PNG decode | pixel loops | 13723.3 ±11.1 | — | — | — | — |
| PNG decode strikes | pixel loops | 3643.2 ±3.0 | — | — | — | — |
| inflate | pixel loops | 45430.6 ±63.1 | — | — | — | — |
| WOFF2 decode | pixel loops | 679.9 ±1.5 | — | — | — | — |
| bitmap convert | pixel loops | 562.3 ±0.3 | — | — | — | — |
| bitmap embolden | pixel loops | 342.7 ±0.3 | — | — | — | — |
| cmap | Roboto-Regular | 2831.5 ±6.3 | 2833.4 ±3.2 | 1.00 | 3978.2 ±7.0 | 0.71 |
| advance | Roboto-Regular | 3.5 ±0.0 | 43.5 ±0.2 | 0.08 | 22.1 ±0.2 | 0.16 |
| v advance | Roboto-Regular | 87.0 ±0.1 | — | — | 150.2 ±1.6 | 0.58 |
| v origin | Roboto-Regular | 405.2 ±0.4 | — | — | 286.6 ±0.3 | 1.41 |
| outline unscaled | Roboto-Regular | 1550.9 ±4.1 | 1580.8 ±1.5 | 0.98 | 1311.4 ±2.7 | 1.18 |
| outline 48px | Roboto-Regular | 1627.8 ±2.8 | 1877.3 ±2.0 | 0.87 | 1312.8 ±1.8 | 1.24 |
| autohint 16px normal | Roboto-Regular | 12664.1 ±14.6 | 11192.0 ±7.4 | 1.13 | — | — |
| autohint 16px light | Roboto-Regular | 9633.3 ±9.2 | 8545.0 ±5.6 | 1.13 | — | — |
| native hint 16px normal | Roboto-Regular | 5104.5 ±4.4 | — | — | — | — |
| native hint 16px first load | Roboto-Regular | 2.3 ±0.0 | — | — | — | — |
| outlines new | Roboto-Regular | 0.6 ±0.0 | — | — | — | — |
| raster 12px | Roboto-Regular | 5276.4 ±8.8 | 5632.2 ±7.3 | 0.94 | — | — |
| raster 24px | Roboto-Regular | 7544.3 ±6.8 | 8240.8 ±9.1 | 0.92 | — | — |
| raster 48px | Roboto-Regular | 11165.7 ±11.4 | 12579.3 ±12.5 | 0.89 | — | — |
| raster 96px | Roboto-Regular | 18658.2 ±22.8 | 20269.1 ±19.2 | 0.92 | — | — |
| cmap | Comfortaa-Regular-new | 2946.7 ±4.2 | 3121.2 ±3.4 | 0.94 | 3482.5 ±6.5 | 0.85 |
| advance | Comfortaa-Regular-new | 0.9 ±0.0 | 11.4 ±0.1 | 0.08 | 5.9 ±0.1 | 0.16 |
| v advance | Comfortaa-Regular-new | 24.9 ±0.1 | — | — | 30.5 ±0.2 | 0.82 |
| v origin | Comfortaa-Regular-new | 108.3 ±0.1 | — | — | 74.4 ±0.1 | 1.45 |
| outline unscaled | Comfortaa-Regular-new | 576.8 ±1.3 | 537.6 ±0.8 | 1.07 | 436.9 ±0.9 | 1.32 |
| outline 48px | Comfortaa-Regular-new | 593.3 ±1.1 | 667.0 ±1.1 | 0.89 | 437.0 ±0.6 | 1.36 |
| autohint 16px normal | Comfortaa-Regular-new | 4123.0 ±6.0 | 3502.5 ±4.1 | 1.18 | — | — |
| autohint 16px light | Comfortaa-Regular-new | 3173.6 ±5.1 | 2713.3 ±3.2 | 1.17 | — | — |
| native hint 16px normal | Comfortaa-Regular-new | 14805.6 ±23.7 | — | — | — | — |
| native hint 16px first load | Comfortaa-Regular-new | 43.2 ±0.1 | — | — | — | — |
| outlines new | Comfortaa-Regular-new | 0.8 ±0.0 | — | — | — | — |
| raster 12px | Comfortaa-Regular-new | 1792.4 ±2.6 | 1839.8 ±2.2 | 0.97 | — | — |
| raster 24px | Comfortaa-Regular-new | 2533.9 ±2.9 | 2699.1 ±4.2 | 0.94 | — | — |
| raster 48px | Comfortaa-Regular-new | 3838.3 ±5.9 | 4264.7 ±3.8 | 0.90 | — | — |
| raster 96px | Comfortaa-Regular-new | 6522.3 ±7.7 | 7157.0 ±8.6 | 0.91 | — | — |
| cmap | NotoNastaliqUrdu-Regular | 2949.8 ±8.0 | 3080.3 ±4.6 | 0.96 | 3305.1 ±6.7 | 0.89 |
| advance | NotoNastaliqUrdu-Regular | 1.2 ±0.0 | 14.7 ±0.1 | 0.08 | 7.6 ±0.0 | 0.16 |
| v advance | NotoNastaliqUrdu-Regular | 29.3 ±0.0 | — | — | 50.3 ±0.2 | 0.58 |
| v origin | NotoNastaliqUrdu-Regular | 138.1 ±0.1 | — | — | 98.0 ±0.2 | 1.41 |
| outline unscaled | NotoNastaliqUrdu-Regular | 759.3 ±1.4 | 752.9 ±1.0 | 1.01 | 649.0 ±1.1 | 1.17 |
| outline 48px | NotoNastaliqUrdu-Regular | 803.1 ±1.5 | 912.1 ±1.5 | 0.88 | 650.5 ±1.3 | 1.23 |
| autohint 16px normal | NotoNastaliqUrdu-Regular | 5723.0 ±8.7 | 5038.9 ±6.2 | 1.14 | — | — |
| autohint 16px light | NotoNastaliqUrdu-Regular | 5278.3 ±7.7 | 4644.8 ±3.6 | 1.14 | — | — |
| native hint 16px normal | NotoNastaliqUrdu-Regular | 2258.5 ±2.1 | — | — | — | — |
| native hint 16px first load | NotoNastaliqUrdu-Regular | 1.2 ±0.0 | — | — | — | — |
| outlines new | NotoNastaliqUrdu-Regular | 0.8 ±0.0 | — | — | — | — |
| raster 12px | NotoNastaliqUrdu-Regular | 2539.5 ±3.5 | 2645.5 ±2.8 | 0.96 | — | — |
| raster 24px | NotoNastaliqUrdu-Regular | 3518.4 ±5.1 | 3751.9 ±2.8 | 0.94 | — | — |
| raster 48px | NotoNastaliqUrdu-Regular | 5305.3 ±8.9 | 5863.6 ±6.4 | 0.90 | — | — |
| raster 96px | NotoNastaliqUrdu-Regular | 9155.2 ±11.9 | 9744.9 ±8.9 | 0.94 | — | — |
| cmap | RobotoFlex-Variable | 2918.5 ±4.3 | 3089.6 ±3.1 | 0.94 | 3558.5 ±3.3 | 0.82 |
| advance | RobotoFlex-Variable | 1.0 ±0.0 | 12.0 ±0.1 | 0.08 | 6.2 ±0.1 | 0.16 |
| v advance | RobotoFlex-Variable | 26.9 ±0.1 | — | — | 32.6 ±0.1 | 0.83 |
| v origin | RobotoFlex-Variable | 116.3 ±0.1 | — | — | 73.5 ±0.1 | 1.58 |
| outline unscaled | RobotoFlex-Variable | 437.3 ±1.0 | 431.1 ±0.7 | 1.01 | 337.1 ±0.8 | 1.30 |
| outline 48px | RobotoFlex-Variable | 452.7 ±0.5 | 522.0 ±0.6 | 0.87 | 336.9 ±1.2 | 1.34 |
| autohint 16px normal | RobotoFlex-Variable | 3612.1 ±4.1 | 3123.7 ±2.5 | 1.16 | — | — |
| autohint 16px light | RobotoFlex-Variable | 2761.0 ±5.4 | 2404.7 ±1.5 | 1.15 | — | — |
| native hint 16px normal | RobotoFlex-Variable | 1608.6 ±2.7 | — | — | — | — |
| native hint 16px first load | RobotoFlex-Variable | 5.7 ±0.0 | — | — | — | — |
| outlines new | RobotoFlex-Variable | 3.6 ±0.0 | — | — | — | — |
| raster 12px | RobotoFlex-Variable | 3652.0 ±4.0 | 4051.6 ±3.9 | 0.90 | — | — |
| raster 24px | RobotoFlex-Variable | 6285.5 ±8.8 | 7184.6 ±8.5 | 0.87 | — | — |
| raster 48px | RobotoFlex-Variable | 12648.4 ±12.8 | 14270.4 ±16.0 | 0.89 | — | — |
| raster 96px | RobotoFlex-Variable | 29603.3 ±31.3 | 34215.0 ±35.1 | 0.87 | — | — |
| cmap | SourceSerifVariable-Roman | 3056.5 ±9.7 | 2996.1 ±4.0 | 1.02 | 4155.2 ±4.9 | 0.74 |
| advance | SourceSerifVariable-Roman | 1.5 ±0.0 | 18.3 ±0.1 | 0.08 | 9.5 ±0.1 | 0.16 |
| v advance | SourceSerifVariable-Roman | 37.0 ±0.1 | — | — | 67.1 ±0.4 | 0.55 |
| v origin | SourceSerifVariable-Roman | 174.7 ±0.1 | — | — | 126.6 ±0.1 | 1.38 |
| outline unscaled | SourceSerifVariable-Roman | 935.5 ±2.1 | 927.2 ±1.3 | 1.01 | 765.3 ±1.2 | 1.22 |
| outline 48px | SourceSerifVariable-Roman | 985.0 ±1.4 | 1131.0 ±1.3 | 0.87 | 764.8 ±1.4 | 1.29 |
| autohint 16px normal | SourceSerifVariable-Roman | 8117.4 ±9.2 | 7049.1 ±7.9 | 1.15 | — | — |
| autohint 16px light | SourceSerifVariable-Roman | 6747.6 ±9.6 | 5870.0 ±4.4 | 1.15 | — | — |
| native hint 16px normal | SourceSerifVariable-Roman | 3239.8 ±3.1 | — | — | — | — |
| native hint 16px first load | SourceSerifVariable-Roman | 3.9 ±0.0 | — | — | — | — |
| outlines new | SourceSerifVariable-Roman | 1.4 ±0.0 | — | — | — | — |
| raster 12px | SourceSerifVariable-Roman | 2942.6 ±4.2 | 3219.8 ±3.4 | 0.91 | — | — |
| raster 24px | SourceSerifVariable-Roman | 4031.3 ±5.9 | 4713.6 ±4.8 | 0.86 | — | — |
| raster 48px | SourceSerifVariable-Roman | 6104.1 ±5.7 | 7469.2 ±8.5 | 0.82 | — | — |
| raster 96px | SourceSerifVariable-Roman | 9918.2 ±15.3 | 12349.7 ±13.1 | 0.80 | — | — |
| HVAR item delta cached | RobotoFlex-Variable.ttf | 99.4 ±0.1 | — | — | — | — |
| HVAR item delta copied font | RobotoFlex-Variable.ttf | 618.2 ±0.4 | — | — | — | — |
| HVAR item delta different font | RobotoFlex-Variable.ttf | 617.5 ±0.5 | — | — | — | — |
| HVAR item delta cached | SourceSerifVariable-Roman.ttf | 71.0 ±0.0 | — | — | — | — |
| HVAR item delta copied font | SourceSerifVariable-Roman.ttf | 117.1 ±0.1 | — | — | — | — |
| HVAR item delta different font | SourceSerifVariable-Roman.ttf | 117.0 ±0.1 | — | — | — | — |
| MVAR item delta static default | SourceSerifVariable-Roman.ttf | 0.0 ±0.0 | — | — | — | — |
| HVAR item delta cached | AdobeVFPrototype.otf | 16.2 ±0.0 | — | — | — | — |
| HVAR item delta copied font | AdobeVFPrototype.otf | 28.6 ±0.0 | — | — | — | — |
| HVAR item delta different font | AdobeVFPrototype.otf | 28.0 ±0.0 | — | — | — | — |
| MVAR item delta static default | AdobeVFPrototype.otf | 0.1 ±0.0 | — | — | — | — |
| shaping en-thelittleprince.txt | Roboto-Regular | 24603.9 ±16.3 | — | — | 5555.1 ±9.6 | 4.43 |
| first shaping en-thelittleprince.txt | Roboto-Regular | 70.9 ±0.0 | — | — | 61.4 ±0.1 | 1.15 |
| shaping en-words.txt | Roboto-Regular | 32342.5 ±21.0 | — | — | 7727.5 ±9.6 | 4.19 |
| first shaping en-words.txt | Roboto-Regular | 53.8 ±0.0 | — | — | 56.4 ±0.1 | 0.95 |
| shaping react-dom.txt | SourceSerifVariable-Roman | 178872.0 ±58.4 | — | — | 72132.5 ±95.1 | 2.48 |
| first shaping react-dom.txt | SourceSerifVariable-Roman | 25.4 ±0.0 | — | — | 15.3 ±0.0 | 1.66 |
| shaping hi-words.txt | NotoSansDevanagari-Regular | 46667.6 ±35.8 | — | — | 24872.2 ±22.9 | 1.88 |
| first shaping hi-words.txt | NotoSansDevanagari-Regular | 52.7 ±0.1 | — | — | 38.4 ±0.0 | 1.37 |
| shaping fa-thelittleprince.txt | Amiri-Regular | 76558.1 ±41.1 | — | — | 49110.7 ±32.5 | 1.56 |
| first shaping fa-thelittleprince.txt | Amiri-Regular | 113.5 ±0.1 | — | — | 40.9 ±0.1 | 2.77 |
| shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 241106.9 ±89.7 | — | — | 71099.1 ±57.8 | 3.39 |
| first shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 227.1 ±0.1 | — | — | 1393.6 ±2.0 | 0.16 |
| shaping fa-words.txt | NotoNastaliqUrdu-Regular | 275581.9 ±454.2 | — | — | 87375.3 ±63.5 | 3.15 |
| first shaping fa-words.txt | NotoNastaliqUrdu-Regular | 201.0 ±0.1 | — | — | 1384.2 ±2.6 | 0.15 |
| shaping fa-thelittleprince.txt | Gulzar-Regular | 3775554.9 ±1107.0 | — | — | 814842.1 ±404.0 | 4.63 |
| first shaping fa-thelittleprince.txt | Gulzar-Regular | 1613.9 ±1.8 | — | — | 1486.3 ±1.7 | 1.09 |
| shaping fa-words.txt | Gulzar-Regular | 2896938.8 ±1579.0 | — | — | 621257.4 ±642.3 | 4.66 |
| first shaping fa-words.txt | Gulzar-Regular | 1077.7 ±1.6 | — | — | 1275.0 ±1.1 | 0.85 |
| shaping duployan.txt | NotoSansDuployan-Regular | 4649217.2 ±4397.5 | — | — | 1597716.8 ±619.4 | 2.91 |
| first shaping duployan.txt | NotoSansDuployan-Regular | 17059.2 ±26.0 | — | — | 5949.3 ±9.3 | 2.87 |
| shaping ja-runs.txt | Mplus1p-Regular | 22606.3 ±15.1 | — | — | 14591.3 ±15.6 | 1.55 |
| first shaping ja-runs.txt | Mplus1p-Regular | 17.3 ±0.0 | — | — | 16.4 ±0.0 | 1.06 |
| shaping ja-runs.txt TTB | Mplus1p-Regular | 29258.8 ±30.0 | — | — | 20638.4 ±16.0 | 1.42 |
| first shaping ja-runs.txt TTB | Mplus1p-Regular | 17.1 ±0.0 | — | — | 7.6 ±0.0 | 2.25 |
| shaping role-default-und | extra/arabic | 1.5 ±0.0 | — | — | 1.0 ±0.0 | 1.46 |
| first shaping role-default-und | extra/arabic | 28.8 ±0.0 | — | — | 17.2 ±0.0 | 1.67 |
| shaping role-default-und | extra/devanagari | 2.0 ±0.0 | — | — | 1.3 ±0.0 | 1.49 |
| first shaping role-default-und | extra/devanagari | 102.3 ±0.1 | — | — | 810.7 ±0.4 | 0.13 |
| shaping role-default-und | extra/khmer | 1.0 ±0.0 | — | — | 0.7 ±0.0 | 1.41 |
| first shaping role-default-und | extra/khmer | 40.2 ±0.0 | — | — | 20.5 ±0.0 | 1.96 |
| shaping role-default-und | extra/myanmar | 2.7 ±0.0 | — | — | 1.2 ±0.0 | 2.25 |
| first shaping role-default-und | extra/myanmar | 111.4 ±0.1 | — | — | 45.1 ±0.1 | 2.47 |
| shaping role-default-und | extra/balinese | 10.9 ±0.0 | — | — | 4.7 ±0.0 | 2.32 |
| first shaping role-default-und | extra/balinese | 155.4 ±0.1 | — | — | 41.0 ±0.0 | 3.79 |
| shaping role-default-und | extra/hebrew | 1.5 ±0.0 | — | — | 1.0 ±0.0 | 1.51 |
| first shaping role-default-und | extra/hebrew | 12.5 ±0.0 | — | — | 9.1 ±0.0 | 1.38 |
| shaping role-default-und | extra/source-serif | 1.1 ±0.0 | — | — | 0.5 ±0.0 | 2.14 |
| first shaping role-default-und | extra/source-serif | 41.3 ±0.0 | — | — | 20.9 ±0.0 | 1.97 |
| shaping role-default-und TTB | extra/source-han | 0.4 ±0.0 | — | — | 0.3 ±0.0 | 1.44 |
| first shaping role-default-und TTB | extra/source-han | 90.9 ±0.1 | — | — | 24.2 ±0.0 | 3.75 |
| shaping role-default-und | extra/amstelvar | 0.6 ±0.0 | — | — | 0.3 ±0.0 | 1.61 |
| first shaping role-default-und | extra/amstelvar | 3.1 ±0.0 | — | — | 12.3 ±0.0 | 0.25 |
| shaping react-dom.txt wght=500 | SourceSerifVariable-Roman | 237291.2 ±89.2 | — | — | 80881.9 ±79.4 | 2.93 |
| subset (42 glyphs, retain-gids) | Roboto-Regular | 255.7 ±0.6 | — | — | 115.8 ±0.2 | 2.21 |
| subset (2322 characters) | Roboto-Regular | 332.6 ±0.4 | — | — | 122.1 ±0.3 | 2.72 |
| subset prepared (42 glyphs, retain-gids) | Roboto-Regular | 133.1 ±0.3 | — | — | 76.2 ±0.1 | 1.75 |
| subset prepared (2322 characters) | Roboto-Regular | 243.6 ±0.3 | — | — | 87.4 ±0.2 | 2.79 |
| preprocess | Roboto-Regular | 257.4 ±0.2 | — | — | 713.2 ±1.1 | 0.36 |
| subset (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 24235.5 ±42.0 | — | — | 13184.1 ±59.6 | 1.84 |
| subset (2322 characters) | SourceHanSans-Regular_subset | 23300.4 ±35.7 | — | — | 12675.7 ±32.8 | 1.84 |
| subset prepared (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 5967.1 ±16.7 | — | — | 5842.0 ±5.6 | 1.02 |
| subset prepared (2322 characters) | SourceHanSans-Regular_subset | 5560.9 ±18.2 | — | — | 5555.2 ±6.9 | 1.00 |
| preprocess | SourceHanSans-Regular_subset | 59439.2 ±120.3 | — | — | 46899.1 ±80.0 | 1.27 |
| subset (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 83.9 ±0.2 | — | — | 121.9 ±0.1 | 0.69 |
| subset (2322 characters) | NotoNastaliqUrdu-Bold | 160.5 ±0.3 | — | — | 127.7 ±0.2 | 1.26 |
| subset prepared (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 62.2 ±0.1 | — | — | 57.3 ±0.0 | 1.08 |
| subset prepared (2322 characters) | NotoNastaliqUrdu-Bold | 140.4 ±0.2 | — | — | 64.6 ±0.1 | 2.17 |
| preprocess | NotoNastaliqUrdu-Bold | 70.0 ±0.2 | — | — | 13373.3 ±41.9 | 0.01 |
| subset unicode range 10 | Roboto-Regular.ttf | 50.5 ±0.1 | — | — | 30.7 ±0.0 | 1.65 |
| subset unicode range 10, retain-gids | Roboto-Regular.ttf | 50.1 ±0.0 | — | — | 30.7 ±0.0 | 1.63 |
| subset unicode range 64 | Roboto-Regular.ttf | 138.3 ±0.4 | — | — | 79.7 ±0.1 | 1.74 |
| subset unicode range 64, retain-gids | Roboto-Regular.ttf | 143.8 ±0.3 | — | — | 83.4 ±0.1 | 1.72 |
| subset unicode range 512 | Roboto-Regular.ttf | 807.6 ±1.4 | — | — | 407.9 ±0.8 | 1.98 |
| subset unicode range 512, retain-gids | Roboto-Regular.ttf | 823.4 ±1.2 | — | — | 415.3 ±1.0 | 1.98 |
| subset unicode range 1000 | Roboto-Regular.ttf | 1142.5 ±1.5 | — | — | 583.7 ±1.8 | 1.96 |
| subset unicode range 1000, retain-gids | Roboto-Regular.ttf | 1160.2 ±1.7 | — | — | 590.9 ±1.4 | 1.96 |
| subset unicode range 10 | Amiri-Regular.ttf | 109.3 ±0.2 | — | — | 63.1 ±0.1 | 1.73 |
| subset unicode range 10, retain-gids | Amiri-Regular.ttf | 109.4 ±0.2 | — | — | 63.6 ±0.1 | 1.72 |
| subset unicode range 64 | Amiri-Regular.ttf | 247.7 ±0.4 | — | — | 125.2 ±0.3 | 1.98 |
| subset unicode range 64, retain-gids | Amiri-Regular.ttf | 309.5 ±0.7 | — | — | 170.2 ±0.3 | 1.82 |
| subset unicode range 512 | Amiri-Regular.ttf | 3975.4 ±6.0 | — | — | 2605.3 ±6.7 | 1.53 |
| subset unicode range 512, retain-gids | Amiri-Regular.ttf | 4085.9 ±8.4 | — | — | 2633.0 ±4.8 | 1.55 |
| subset unicode range 4096 | Amiri-Regular.ttf | 6395.9 ±10.3 | — | — | 3998.1 ±5.2 | 1.60 |
| subset unicode range 4096, retain-gids | Amiri-Regular.ttf | 6408.6 ±16.6 | — | — | 3984.1 ±6.4 | 1.61 |
| subset unicode range 10 | NotoNastaliqUrdu-Regular.ttf | 53.0 ±0.1 | — | — | 50.3 ±0.1 | 1.05 |
| subset unicode range 10, retain-gids | NotoNastaliqUrdu-Regular.ttf | 62.5 ±0.2 | — | — | 57.6 ±0.1 | 1.08 |
| subset unicode range 64 | NotoNastaliqUrdu-Regular.ttf | 15196.6 ±12.5 | — | — | 2241.3 ±2.8 | 6.78 |
| subset unicode range 64, retain-gids | NotoNastaliqUrdu-Regular.ttf | 15211.0 ±13.6 | — | — | 2246.2 ±3.3 | 6.77 |
| subset unicode range 512 | NotoNastaliqUrdu-Regular.ttf | 64322.2 ±85.1 | — | — | 27137.7 ±39.7 | 2.37 |
| subset unicode range 512, retain-gids | NotoNastaliqUrdu-Regular.ttf | 64339.0 ±70.0 | — | — | 27157.2 ±36.3 | 2.37 |
| subset unicode range 1400 | NotoNastaliqUrdu-Regular.ttf | 64347.0 ±70.4 | — | — | 27166.3 ±41.7 | 2.37 |
| subset unicode range 1400, retain-gids | NotoNastaliqUrdu-Regular.ttf | 64487.8 ±104.8 | — | — | 27146.9 ±40.0 | 2.38 |
| subset unicode range 10 | NotoSansDevanagari-Regular.ttf | 54.0 ±0.1 | — | — | 52.0 ±0.1 | 1.04 |
| subset unicode range 10, retain-gids | NotoSansDevanagari-Regular.ttf | 61.7 ±0.1 | — | — | 57.0 ±0.1 | 1.08 |
| subset unicode range 64 | NotoSansDevanagari-Regular.ttf | 161.3 ±0.3 | — | — | 111.8 ±0.2 | 1.44 |
| subset unicode range 64, retain-gids | NotoSansDevanagari-Regular.ttf | 169.8 ±0.3 | — | — | 117.1 ±0.1 | 1.45 |
| subset unicode range 512 | NotoSansDevanagari-Regular.ttf | 3418.1 ±5.4 | — | — | 1650.4 ±1.8 | 2.07 |
| subset unicode range 512, retain-gids | NotoSansDevanagari-Regular.ttf | 3419.8 ±8.2 | — | — | 1642.2 ±2.6 | 2.08 |
| subset unicode range 1000 | NotoSansDevanagari-Regular.ttf | 3420.7 ±5.2 | — | — | 1649.9 ±1.9 | 2.07 |
| subset unicode range 1000, retain-gids | NotoSansDevanagari-Regular.ttf | 3420.4 ±3.2 | — | — | 1644.8 ±1.8 | 2.08 |
| subset unicode range 10 | Mplus1p-Regular.ttf | 44.8 ±0.1 | — | — | 32.1 ±0.1 | 1.40 |
| subset unicode range 10, retain-gids | Mplus1p-Regular.ttf | 45.2 ±0.1 | — | — | 31.9 ±0.1 | 1.41 |
| subset unicode range 64 | Mplus1p-Regular.ttf | 125.8 ±0.2 | — | — | 73.3 ±0.1 | 1.72 |
| subset unicode range 64, retain-gids | Mplus1p-Regular.ttf | 125.8 ±0.2 | — | — | 73.6 ±0.1 | 1.71 |
| subset unicode range 512 | Mplus1p-Regular.ttf | 475.7 ±0.6 | — | — | 216.0 ±0.2 | 2.20 |
| subset unicode range 512, retain-gids | Mplus1p-Regular.ttf | 578.1 ±0.8 | — | — | 301.6 ±0.4 | 1.92 |
| subset unicode range 4096 | Mplus1p-Regular.ttf | 3729.3 ±15.9 | — | — | 1714.0 ±1.8 | 2.18 |
| subset unicode range 4096, retain-gids | Mplus1p-Regular.ttf | 3791.1 ±13.0 | — | — | 1762.2 ±1.9 | 2.15 |
| subset unicode range 10000 | Mplus1p-Regular.ttf | 8017.8 ±16.1 | — | — | 3796.2 ±3.4 | 2.11 |
| subset unicode range 10000, retain-gids | Mplus1p-Regular.ttf | 7985.8 ±26.5 | — | — | 3744.8 ±3.6 | 2.13 |
| subset unicode range 10 | SourceHanSans-Regular_subset.otf | 110.6 ±0.3 | — | — | 48.2 ±0.1 | 2.30 |
| subset unicode range 10, retain-gids | SourceHanSans-Regular_subset.otf | 402.7 ±1.0 | — | — | 237.8 ±0.4 | 1.69 |
| subset unicode range 64 | SourceHanSans-Regular_subset.otf | 180.1 ±0.4 | — | — | 93.5 ±0.2 | 1.93 |
| subset unicode range 64, retain-gids | SourceHanSans-Regular_subset.otf | 478.9 ±0.7 | — | — | 286.3 ±0.5 | 1.67 |
| subset unicode range 512 | SourceHanSans-Regular_subset.otf | 937.5 ±1.4 | — | — | 667.0 ±2.1 | 1.41 |
| subset unicode range 512, retain-gids | SourceHanSans-Regular_subset.otf | 1253.2 ±1.9 | — | — | 889.3 ±6.4 | 1.41 |
| subset unicode range 4096 | SourceHanSans-Regular_subset.otf | 9833.2 ±19.0 | — | — | 9062.6 ±12.3 | 1.09 |
| subset unicode range 4096, retain-gids | SourceHanSans-Regular_subset.otf | 9928.7 ±33.1 | — | — | 9097.7 ±12.1 | 1.09 |
| subset unicode range 10000 | SourceHanSans-Regular_subset.otf | 12154.5 ±32.4 | — | — | 11267.3 ±22.5 | 1.08 |
| subset unicode range 10000, retain-gids | SourceHanSans-Regular_subset.otf | 12014.0 ±25.1 | — | — | 11234.4 ±19.3 | 1.07 |
| subset unicode range 10 | SourceSansPro-Regular.otf | 86.4 ±0.1 | — | — | 47.2 ±0.1 | 1.83 |
| subset unicode range 10, retain-gids | SourceSansPro-Regular.otf | 291.3 ±0.6 | — | — | 105.4 ±0.3 | 2.77 |
| subset unicode range 64 | SourceSansPro-Regular.otf | 193.5 ±0.5 | — | — | 122.8 ±0.4 | 1.58 |
| subset unicode range 64, retain-gids | SourceSansPro-Regular.otf | 441.7 ±1.3 | — | — | 188.8 ±0.4 | 2.34 |
| subset unicode range 512 | SourceSansPro-Regular.otf | 1031.3 ±1.8 | — | — | 626.3 ±0.7 | 1.65 |
| subset unicode range 512, retain-gids | SourceSansPro-Regular.otf | 1233.4 ±1.1 | — | — | 698.4 ±1.4 | 1.77 |
| subset unicode range 2000 | SourceSansPro-Regular.otf | 2212.9 ±2.3 | — | — | 1302.7 ±2.2 | 1.70 |
| subset unicode range 2000, retain-gids | SourceSansPro-Regular.otf | 2294.9 ±2.9 | — | — | 1325.3 ±2.7 | 1.73 |

## wasm

| 項目 | フォント | sofel (µs) | FreeType (µs) | sofel ÷ FreeType | HarfBuzz (µs) | sofel ÷ HarfBuzz |
|---|---|---:|---:|---:|---:|---:|
| location wght=500 | RobotoFlex-Variable | 22.4 ±0.1 | 0.0 ±0.0 | 1127.46 | 0.3 ±0.0 | 71.42 |
| box wght=500 | RobotoFlex-Variable | 5215.2 ±5.8 | — | — | 2388.6 ±1.5 | 2.18 |
| location with reference queries wght=499/500 | RobotoFlex-Variable | 22.9 ±0.1 | 2.1 ±0.0 | 11.14 | 2.9 ±0.0 | 8.00 |
| advance wght=500 | RobotoFlex-Variable | 156.5 ±0.3 | 106.6 ±0.6 | 1.47 | 109.6 ±0.1 | 1.43 |
| outline unscaled wght=500 | RobotoFlex-Variable | 5397.6 ±7.4 | 1814.5 ±3.1 | 2.97 | 1633.5 ±3.1 | 3.30 |
| outline 48px wght=500 | RobotoFlex-Variable | 5475.0 ±7.2 | 1944.5 ±2.3 | 2.82 | 1632.7 ±4.0 | 3.35 |
| raster 24px wght=500 | RobotoFlex-Variable | 13492.9 ±16.3 | 11109.3 ±10.7 | 1.21 | — | — |
| location wght=500 | SourceSerifVariable-Roman | 1.1 ±0.0 | 0.0 ±0.0 | 79.04 | 0.1 ±0.0 | 11.71 |
| box wght=500 | SourceSerifVariable-Roman | 4360.0 ±4.6 | — | — | 1405.4 ±2.1 | 3.10 |
| location with reference queries wght=499/500 | SourceSerifVariable-Roman | 1.2 ±0.0 | 0.9 ±0.0 | 1.34 | 1.3 ±0.0 | 0.91 |
| advance wght=500 | SourceSerifVariable-Roman | 120.3 ±0.1 | 68.6 ±0.2 | 1.75 | 71.4 ±0.1 | 1.68 |
| outline unscaled wght=500 | SourceSerifVariable-Roman | 4849.3 ±5.5 | 2479.2 ±3.4 | 1.96 | 1713.6 ±4.3 | 2.83 |
| outline 48px wght=500 | SourceSerifVariable-Roman | 5034.0 ±6.6 | 2742.3 ±3.5 | 1.84 | 1712.3 ±5.4 | 2.94 |
| raster 24px wght=500 | SourceSerifVariable-Roman | 9578.1 ±8.3 | 7171.3 ±12.5 | 1.34 | — | — |
| location wght=500 | AdobeVFPrototype | 19.1 ±0.0 | 0.0 ±0.0 | 1017.30 | 0.1 ±0.0 | 186.03 |
| box wght=500 | AdobeVFPrototype | 1925.2 ±1.0 | — | — | 1871.6 ±2.8 | 1.03 |
| location with reference queries wght=499/500 | AdobeVFPrototype | 19.2 ±0.0 | 7.5 ±0.0 | 2.56 | 5.3 ±0.0 | 3.61 |
| advance wght=500 | AdobeVFPrototype | 26.9 ±0.0 | 15.8 ±0.0 | 1.70 | 9.9 ±0.0 | 2.73 |
| outline unscaled wght=500 | AdobeVFPrototype | 6708.9 ±11.2 | 2057.6 ±4.4 | 3.26 | 1869.8 ±2.6 | 3.59 |
| outline 48px wght=500 | AdobeVFPrototype | 6728.0 ±11.2 | 2100.2 ±2.4 | 3.20 | 1871.1 ±3.2 | 3.60 |
| raster 24px wght=500 | AdobeVFPrototype | 7706.3 ±16.8 | 3058.6 ±5.1 | 2.52 | — | — |
| Unicode properties (1682970 characters) | perf/texts | 12817.7 ±12.1 | — | — | 25788.1 ±36.3 | 0.50 |
| cmap | extra/arabic | 0.2 ±0.0 | 0.3 ±0.0 | 0.82 | 0.3 ±0.0 | 0.71 |
| advance | extra/arabic | 0.3 ±0.0 | 4.1 ±0.0 | 0.08 | 2.0 ±0.0 | 0.17 |
| outline unscaled sampled | extra/arabic | 88.5 ±0.2 | 78.9 ±0.2 | 1.12 | — | — |
| cmap | extra/devanagari | 0.2 ±0.0 | 0.2 ±0.0 | 0.81 | 0.3 ±0.0 | 0.66 |
| advance | extra/devanagari | 0.3 ±0.0 | 4.1 ±0.0 | 0.08 | 1.9 ±0.0 | 0.17 |
| outline unscaled sampled | extra/devanagari | 101.8 ±0.3 | 87.1 ±0.2 | 1.17 | — | — |
| cmap | extra/khmer | 0.2 ±0.0 | 0.2 ±0.0 | 0.90 | 0.2 ±0.0 | 0.96 |
| advance | extra/khmer | 0.3 ±0.0 | 4.1 ±0.0 | 0.08 | 1.9 ±0.0 | 0.17 |
| outline unscaled sampled | extra/khmer | 99.5 ±0.2 | 80.2 ±0.2 | 1.24 | — | — |
| cmap | extra/myanmar | 0.2 ±0.0 | 0.2 ±0.0 | 0.89 | 0.2 ±0.0 | 0.95 |
| advance | extra/myanmar | 0.3 ±0.0 | 4.1 ±0.0 | 0.08 | 1.9 ±0.0 | 0.17 |
| outline unscaled sampled | extra/myanmar | 112.6 ±0.2 | 93.1 ±0.2 | 1.21 | — | — |
| cmap | extra/balinese | 0.2 ±0.0 | 0.2 ±0.0 | 0.89 | 0.2 ±0.0 | 0.92 |
| advance | extra/balinese | 0.3 ±0.0 | 4.1 ±0.0 | 0.08 | 1.9 ±0.0 | 0.17 |
| outline unscaled sampled | extra/balinese | 152.4 ±0.2 | 120.8 ±0.2 | 1.26 | — | — |
| cmap | extra/hebrew | 0.2 ±0.0 | 0.2 ±0.0 | 0.89 | 0.2 ±0.0 | 0.92 |
| advance | extra/hebrew | 0.3 ±0.0 | 4.1 ±0.0 | 0.08 | 1.9 ±0.0 | 0.17 |
| outline unscaled sampled | extra/hebrew | 56.6 ±0.1 | 55.3 ±0.1 | 1.02 | — | — |
| cmap | extra/source-serif | 0.2 ±0.0 | 0.3 ±0.0 | 0.86 | 0.3 ±0.0 | 0.74 |
| advance | extra/source-serif | 0.3 ±0.0 | 4.1 ±0.0 | 0.08 | 1.9 ±0.0 | 0.17 |
| outline unscaled sampled | extra/source-serif | 4381.6 ±8.5 | 1282.5 ±3.1 | 3.42 | — | — |
| cmap | extra/stix-math | 0.3 ±0.0 | 0.3 ±0.0 | 0.90 | 0.3 ±0.0 | 0.74 |
| advance | extra/stix-math | 0.3 ±0.0 | 4.1 ±0.0 | 0.08 | 1.9 ±0.0 | 0.17 |
| outline unscaled sampled | extra/stix-math | 469.0 ±0.8 | 478.1 ±0.6 | 0.98 | — | — |
| MATH constants | extra/stix-math | 0.2 ±0.0 | — | — | 0.6 ±0.0 | 0.44 |
| cmap | extra/source-han | 0.3 ±0.0 | 0.3 ±0.0 | 1.03 | 0.3 ±0.0 | 0.98 |
| advance | extra/source-han | 0.3 ±0.0 | 4.1 ±0.0 | 0.08 | 1.9 ±0.0 | 0.17 |
| outline unscaled sampled | extra/source-han | 404.4 ±0.5 | 282.5 ±0.6 | 1.43 | — | — |
| vertical advance | extra/source-han | 1.0 ±0.0 | — | — | 2.1 ±0.0 | 0.47 |
| cmap | extra/amstelvar | 0.2 ±0.0 | 0.2 ±0.0 | 0.86 | 0.3 ±0.0 | 0.77 |
| advance | extra/amstelvar | 0.3 ±0.0 | 4.1 ±0.0 | 0.08 | 1.9 ±0.0 | 0.17 |
| outline unscaled sampled | extra/amstelvar | 105.1 ±0.3 | 104.7 ±0.2 | 1.00 | — | — |
| cmap | extra/color-cff | 0.2 ±0.0 | 0.1 ±0.0 | 1.09 | 0.2 ±0.0 | 0.94 |
| advance | extra/color-cff | 0.1 ±0.0 | 1.0 ±0.0 | 0.10 | 0.5 ±0.0 | 0.22 |
| outline unscaled sampled | extra/color-cff | 14.8 ±0.0 | 11.5 ±0.0 | 1.28 | — | — |
| cmap | extra/color-sbix | 0.2 ±0.0 | 0.1 ±0.0 | 1.09 | 0.2 ±0.0 | 0.93 |
| advance | extra/color-sbix | 0.1 ±0.0 | 0.9 ±0.0 | 0.10 | 0.4 ±0.0 | 0.22 |
| outline unscaled sampled | extra/color-sbix | 1.9 ±0.0 | 2.3 ±0.0 | 0.85 | — | — |
| cmap | extra/color-svg | 0.2 ±0.0 | 0.1 ±0.0 | 1.09 | 0.2 ±0.0 | 0.93 |
| advance | extra/color-svg | 0.1 ±0.0 | 0.9 ±0.0 | 0.10 | 0.4 ±0.0 | 0.22 |
| outline unscaled sampled | extra/color-svg | 1.9 ±0.0 | 2.3 ±0.0 | 0.84 | — | — |
| outline unscaled | SourceSansPro-Regular | 7078.7 ±10.3 | 5631.8 ±13.2 | 1.26 | 2711.3 ±39.9 | 2.61 |
| outline 48px | SourceSansPro-Regular | 7159.2 ±9.9 | 5815.7 ±10.3 | 1.23 | 2733.8 ±36.6 | 2.62 |
| autohint 16px normal | SourceSansPro-Regular | 16125.6 ±19.5 | 12668.9 ±14.6 | 1.27 | — | — |
| autohint 16px light | SourceSansPro-Regular | 14445.9 ±15.2 | 11258.5 ±18.5 | 1.28 | — | — |
| outlines new | SourceSansPro-Regular | 12.0 ±0.0 | — | — | — | — |
| raster 12px | SourceSansPro-Regular | 10318.9 ±16.2 | 8520.0 ±10.9 | 1.21 | — | — |
| raster 24px | SourceSansPro-Regular | 11943.9 ±14.9 | 9958.7 ±19.5 | 1.20 | — | — |
| raster 48px | SourceSansPro-Regular | 15305.3 ±16.6 | 12865.5 ±28.8 | 1.19 | — | — |
| raster 96px | SourceSansPro-Regular | 21347.7 ±19.2 | 18655.1 ±93.0 | 1.14 | — | — |
| open (FreeType) | SourceSansPro-Regular | 10.7 ±0.0 | 32.4 ±0.0 | 0.33 | — | — |
| glyph extents | SourceSansPro-Regular | 2564.2 ±15.4 | — | — | 2438.0 ±8.6 | 1.05 |
| open (HarfBuzz) | SourceSansPro-Regular | 2.0 ±0.0 | — | — | 3.1 ±0.0 | 0.63 |
| glyph names | SourceSansPro-Regular | 55.7 ±0.0 | — | — | 199.4 ±0.2 | 0.28 |
| glyph from name | SourceSansPro-Regular | 1645.7 ±3.7 | — | — | 415.8 ±1.0 | 3.96 |
| outline unscaled | NotoSerifMyanmar-Regular | 3429.2 ±7.7 | 2467.0 ±3.6 | 1.39 | 1627.1 ±20.2 | 2.11 |
| outline 48px | NotoSerifMyanmar-Regular | 3489.3 ±5.9 | 2632.2 ±4.9 | 1.33 | 1627.5 ±15.5 | 2.14 |
| autohint 16px normal | NotoSerifMyanmar-Regular | 9141.0 ±11.8 | 6952.9 ±11.2 | 1.31 | — | — |
| autohint 16px light | NotoSerifMyanmar-Regular | 8634.9 ±8.9 | 6529.1 ±9.5 | 1.32 | — | — |
| outlines new | NotoSerifMyanmar-Regular | 6.7 ±0.0 | — | — | — | — |
| raster 12px | NotoSerifMyanmar-Regular | 5597.0 ±7.0 | 4569.7 ±4.9 | 1.22 | — | — |
| raster 24px | NotoSerifMyanmar-Regular | 6735.3 ±8.8 | 5786.1 ±9.1 | 1.16 | — | — |
| raster 48px | NotoSerifMyanmar-Regular | 9142.3 ±8.8 | 8460.0 ±18.7 | 1.08 | — | — |
| raster 96px | NotoSerifMyanmar-Regular | 14009.7 ±15.0 | 13775.9 ±68.7 | 1.02 | — | — |
| open (FreeType) | NotoSerifMyanmar-Regular | 5.8 ±0.0 | 15.3 ±0.0 | 0.38 | — | — |
| glyph extents | NotoSerifMyanmar-Regular | 1414.2 ±6.7 | — | — | 1394.3 ±6.5 | 1.01 |
| open (HarfBuzz) | NotoSerifMyanmar-Regular | 1.2 ±0.0 | — | — | 2.6 ±0.0 | 0.47 |
| glyph names | NotoSerifMyanmar-Regular | 23.5 ±0.0 | — | — | 32.2 ±0.0 | 0.73 |
| glyph from name | NotoSerifMyanmar-Regular | 276.1 ±2.0 | — | — | 67.2 ±0.5 | 4.11 |
| outline unscaled | AdobeVFPrototype | 6722.0 ±8.6 | 2043.3 ±2.6 | 3.29 | 1780.4 ±2.8 | 3.78 |
| outline 48px | AdobeVFPrototype | 6731.2 ±14.5 | 2087.6 ±4.0 | 3.22 | 1781.0 ±2.8 | 3.78 |
| autohint 16px normal | AdobeVFPrototype | 8533.8 ±8.2 | 3431.9 ±4.5 | 2.49 | — | — |
| autohint 16px light | AdobeVFPrototype | 8116.9 ±11.0 | 3077.2 ±4.1 | 2.64 | — | — |
| outlines new | AdobeVFPrototype | 10.8 ±0.0 | — | — | — | — |
| raster 12px | AdobeVFPrototype | 7374.0 ±11.2 | 2671.2 ±3.9 | 2.76 | — | — |
| raster 24px | AdobeVFPrototype | 7699.9 ±13.0 | 3047.9 ±5.4 | 2.53 | — | — |
| raster 48px | AdobeVFPrototype | 8338.8 ±6.9 | 3713.2 ±5.3 | 2.25 | — | — |
| raster 96px | AdobeVFPrototype | 9505.3 ±13.8 | 5000.4 ±7.2 | 1.90 | — | — |
| open (FreeType) | AdobeVFPrototype | 8.5 ±0.0 | 14.2 ±0.0 | 0.60 | — | — |
| glyph extents | AdobeVFPrototype | 1814.1 ±2.2 | — | — | 1840.5 ±2.6 | 0.99 |
| open (HarfBuzz) | AdobeVFPrototype | 2.7 ±0.0 | — | — | 3.9 ±0.0 | 0.70 |
| outline unscaled | SourceHanSans-Regular_subset | 79825.3 ±43.6 | 71848.8 ±55.9 | 1.11 | 34028.8 ±266.0 | 2.35 |
| outline 48px | SourceHanSans-Regular_subset | 81004.5 ±79.1 | 74674.5 ±44.5 | 1.08 | 34249.4 ±224.6 | 2.37 |
| autohint 16px normal | SourceHanSans-Regular_subset | 248630.9 ±176.2 | 214752.5 ±96.4 | 1.16 | — | — |
| autohint 16px light | SourceHanSans-Regular_subset | 247759.0 ±118.8 | 214944.2 ±97.6 | 1.15 | — | — |
| outlines new | SourceHanSans-Regular_subset | 71.9 ±0.1 | — | — | — | — |
| raster 12px | SourceHanSans-Regular_subset | 119938.7 ±73.1 | 114788.2 ±95.5 | 1.04 | — | — |
| raster 24px | SourceHanSans-Regular_subset | 142870.9 ±66.4 | 143069.5 ±138.8 | 1.00 | — | — |
| raster 48px | SourceHanSans-Regular_subset | 181075.9 ±72.7 | 191987.2 ±144.4 | 0.94 | — | — |
| raster 96px | SourceHanSans-Regular_subset | 264146.8 ±167.4 | 288566.6 ±297.5 | 0.92 | — | — |
| cid | SourceHanSans-Regular_subset | 255.6 ±0.3 | 241.6 ±0.3 | 1.06 | — | — |
| cid (no index) | SourceHanSans-Regular_subset | 288595.4 ±229.5 | 241.6 ±0.3 | 1194.55 | — | — |
| open (FreeType) | SourceHanSans-Regular_subset | 67.3 ±0.1 | 122.4 ±0.2 | 0.55 | — | — |
| glyph extents | SourceHanSans-Regular_subset | 35267.2 ±54.8 | — | — | 30340.7 ±57.1 | 1.16 |
| open (HarfBuzz) | SourceHanSans-Regular_subset | 11.1 ±0.0 | — | — | 8.6 ±0.0 | 1.29 |
| glyph color format | extra/color-cff | 3.2 ±0.0 | — | — | 0.4 ±0.0 | 7.40 |
| COLRv1 paint | extra/color-cff | 6.8 ±0.0 | 1.5 ±0.0 | 4.62 | 3.1 ±0.0 | 2.23 |
| COLRv1 recording | extra/color-cff | 7.2 ±0.0 | — | — | — | — |
| render_color raster 32px | extra/color-cff | 711.8 ±0.7 | — | — | — | — |
| render_color raster 96px | extra/color-cff | 6520.3 ±5.6 | — | — | — | — |
| color glyph extents | extra/color-cff | 9.7 ±0.0 | — | — | 4.0 ±0.0 | 2.45 |
| glyph color format | extra/color-sbix | 2.2 ±0.0 | — | — | 0.3 ±0.0 | 7.32 |
| render_color raster 32px | extra/color-sbix | 2358.9 ±2.9 | — | — | — | — |
| render_color raster 96px | extra/color-sbix | 5123.6 ±6.4 | — | — | — | — |
| bitmap data 16 ppem | extra/color-sbix | 4.5 ±0.0 | — | — | 3.8 ±0.0 | 1.18 |
| bitmap data 109 ppem | extra/color-sbix | 4.5 ±0.0 | — | — | 3.9 ±0.0 | 1.18 |
| bitmap data 136 ppem | extra/color-sbix | 4.7 ±0.0 | — | — | 4.2 ±0.0 | 1.11 |
| bitmap data 0 ppem | extra/color-sbix | 4.7 ±0.0 | — | — | 4.1 ±0.0 | 1.14 |
| color glyph extents | extra/color-sbix | 2.5 ±0.0 | — | — | 2.1 ±0.0 | 1.18 |
| glyph color format | extra/color-svg | 1.7 ±0.0 | — | — | 0.3 ±0.0 | 5.89 |
| SVG documents | extra/color-svg | 1.0 ±0.0 | — | — | 0.6 ±0.0 | 1.67 |
| color glyph extents | extra/color-svg | 2.0 ±0.0 | — | — | 1.0 ±0.0 | 2.04 |
| glyph color format | TwemojiMozilla.subset | 0.6 ±0.0 | — | — | 0.1 ±0.0 | 6.94 |
| COLRv0 layers | TwemojiMozilla.subset | 0.3 ±0.0 | 0.1 ±0.0 | 2.60 | 0.2 ±0.0 | 1.64 |
| COLRv0 raster 12px | TwemojiMozilla.subset | 26.9 ±0.0 | 23.4 ±0.0 | 1.15 | — | — |
| COLRv0 raster 24px | TwemojiMozilla.subset | 40.7 ±0.0 | 38.3 ±0.0 | 1.06 | — | — |
| COLRv0 raster 48px | TwemojiMozilla.subset | 80.1 ±0.1 | 82.3 ±0.1 | 0.97 | — | — |
| COLRv0 paint | TwemojiMozilla.subset | 0.9 ±0.0 | — | — | 0.3 ±0.0 | 2.56 |
| color glyph extents | TwemojiMozilla.subset | 5.8 ±0.0 | — | — | 4.5 ±0.0 | 1.27 |
| glyph color format | test_glyphs-glyf_colr_1 | 26.2 ±0.0 | — | — | 5.1 ±0.0 | 5.14 |
| COLRv0 layers | test_glyphs-glyf_colr_1 | 8.8 ±0.0 | 2.0 ±0.0 | 4.46 | 4.3 ±0.0 | 2.05 |
| COLRv0 raster 12px | test_glyphs-glyf_colr_1 | 154.4 ±0.2 | 127.5 ±0.2 | 1.21 | — | — |
| COLRv0 raster 24px | test_glyphs-glyf_colr_1 | 242.4 ±0.2 | 196.7 ±0.3 | 1.23 | — | — |
| COLRv0 raster 48px | test_glyphs-glyf_colr_1 | 465.5 ±0.3 | 375.6 ±0.5 | 1.24 | — | — |
| COLRv1 paint | test_glyphs-glyf_colr_1 | 91.4 ±0.1 | 25.5 ±0.0 | 3.59 | 48.0 ±0.1 | 1.90 |
| COLRv1 recording | test_glyphs-glyf_colr_1 | 97.2 ±0.1 | — | — | — | — |
| render_color raster 32px | test_glyphs-glyf_colr_1 | 6005.5 ±6.3 | — | — | — | — |
| render_color raster 96px | test_glyphs-glyf_colr_1 | 47108.7 ±14.2 | — | — | — | — |
| color glyph extents | test_glyphs-glyf_colr_1 | 72.1 ±0.1 | — | — | 48.3 ±0.1 | 1.49 |
| glyph color format | noto_handwriting-glyf_colr_1 | 2.5 ±0.0 | — | — | 0.3 ±0.0 | 7.79 |
| COLRv1 paint | noto_handwriting-glyf_colr_1 | 9.5 ±0.0 | 4.0 ±0.0 | 2.35 | 4.6 ±0.0 | 2.05 |
| COLRv1 recording | noto_handwriting-glyf_colr_1 | 10.1 ±0.0 | — | — | — | — |
| render_color raster 32px | noto_handwriting-glyf_colr_1 | 1282.2 ±1.6 | — | — | — | — |
| render_color raster 96px | noto_handwriting-glyf_colr_1 | 8983.0 ±6.0 | — | — | — | — |
| color glyph extents | noto_handwriting-glyf_colr_1 | 6.1 ±0.0 | — | — | 1.8 ±0.0 | 3.34 |
| glyph color format | NotoColorEmoji.subset | 2.0 ±0.0 | — | — | 0.1 ±0.0 | 31.22 |
| render_color raster 32px | NotoColorEmoji.subset | 1348.9 ±1.2 | — | — | — | — |
| render_color raster 96px | NotoColorEmoji.subset | 2963.7 ±1.7 | — | — | — | — |
| bitmap data 16 ppem | NotoColorEmoji.subset | 2.0 ±0.0 | — | — | 1.0 ±0.0 | 1.98 |
| bitmap data 109 ppem | NotoColorEmoji.subset | 2.0 ±0.0 | — | — | 1.0 ±0.0 | 2.00 |
| bitmap data 136 ppem | NotoColorEmoji.subset | 2.0 ±0.0 | — | — | 1.1 ±0.0 | 1.86 |
| bitmap data 0 ppem | NotoColorEmoji.subset | 2.0 ±0.0 | — | — | 1.1 ±0.0 | 1.91 |
| color glyph extents | NotoColorEmoji.subset | 0.9 ±0.0 | — | — | 0.7 ±0.0 | 1.26 |
| glyph color format | noto_handwriting-sbix | 1.0 ±0.0 | — | — | 0.1 ±0.0 | 7.66 |
| render_color raster 32px | noto_handwriting-sbix | 1644.7 ±1.6 | — | — | — | — |
| render_color raster 96px | noto_handwriting-sbix | 3484.8 ±1.5 | — | — | — | — |
| bitmap data 16 ppem | noto_handwriting-sbix | 2.3 ±0.0 | — | — | 2.0 ±0.0 | 1.15 |
| bitmap data 109 ppem | noto_handwriting-sbix | 2.3 ±0.0 | — | — | 2.0 ±0.0 | 1.15 |
| bitmap data 136 ppem | noto_handwriting-sbix | 2.4 ±0.0 | — | — | 2.2 ±0.0 | 1.09 |
| bitmap data 0 ppem | noto_handwriting-sbix | 2.4 ±0.0 | — | — | 2.1 ±0.0 | 1.12 |
| color glyph extents | noto_handwriting-sbix | 1.2 ±0.0 | — | — | 1.1 ±0.0 | 1.10 |
| glyph color format | chromacheck-svg | 0.2 ±0.0 | — | — | 0.0 ±0.0 | 5.32 |
| SVG documents | chromacheck-svg | 0.1 ±0.0 | — | — | 0.1 ±0.0 | 1.64 |
| color glyph extents | chromacheck-svg | 0.3 ±0.0 | — | — | 0.1 ±0.0 | 1.96 |
| bitmap pixels 16 ppem | EBDT (built, 200 glyphs) | 118.2 ±0.1 | 62.0 ±0.0 | 1.91 | — | — |
| PNG decode | pixel loops | 18168.4 ±11.4 | — | — | — | — |
| PNG decode strikes | pixel loops | 5506.6 ±2.3 | — | — | — | — |
| inflate | pixel loops | 53201.5 ±25.9 | — | — | — | — |
| WOFF2 decode | pixel loops | 862.4 ±3.2 | — | — | — | — |
| bitmap convert | pixel loops | 764.2 ±0.4 | — | — | — | — |
| bitmap embolden | pixel loops | 1855.2 ±4.2 | — | — | — | — |
| cmap | Roboto-Regular | 5590.6 ±12.6 | 6349.3 ±3.9 | 0.88 | 8514.3 ±9.4 | 0.66 |
| advance | Roboto-Regular | 8.6 ±0.0 | 106.1 ±0.4 | 0.08 | 49.6 ±0.1 | 0.17 |
| v advance | Roboto-Regular | 113.0 ±0.2 | — | — | 215.0 ±0.2 | 0.53 |
| v origin | Roboto-Regular | 378.2 ±0.2 | — | — | 411.5 ±0.7 | 0.92 |
| outline unscaled | Roboto-Regular | 2179.4 ±3.0 | 2218.9 ±1.8 | 0.98 | 2016.2 ±4.3 | 1.08 |
| outline 48px | Roboto-Regular | 2246.0 ±5.9 | 2584.2 ±2.5 | 0.87 | 2016.0 ±6.1 | 1.11 |
| autohint 16px normal | Roboto-Regular | 16847.1 ±20.6 | 13732.7 ±40.8 | 1.23 | — | — |
| autohint 16px light | Roboto-Regular | 13109.4 ±13.6 | 10528.3 ±16.5 | 1.25 | — | — |
| native hint 16px normal | Roboto-Regular | 6475.2 ±9.7 | — | — | — | — |
| native hint 16px first load | Roboto-Regular | 3.1 ±0.0 | — | — | — | — |
| outlines new | Roboto-Regular | 0.9 ±0.0 | — | — | — | — |
| raster 12px | Roboto-Regular | 7113.5 ±7.9 | 7297.2 ±12.7 | 0.97 | — | — |
| raster 24px | Roboto-Regular | 10142.6 ±8.7 | 10338.8 ±22.1 | 0.98 | — | — |
| raster 48px | Roboto-Regular | 15039.6 ±19.7 | 15388.0 ±56.2 | 0.98 | — | — |
| raster 96px | Roboto-Regular | 25573.2 ±29.0 | 26003.1 ±108.0 | 0.98 | — | — |
| cmap | Comfortaa-Regular-new | 5531.3 ±10.6 | 6179.5 ±50.0 | 0.90 | 7151.7 ±5.7 | 0.77 |
| advance | Comfortaa-Regular-new | 2.2 ±0.0 | 27.9 ±0.1 | 0.08 | 13.0 ±0.0 | 0.17 |
| v advance | Comfortaa-Regular-new | 32.1 ±0.1 | — | — | 40.9 ±0.1 | 0.78 |
| v origin | Comfortaa-Regular-new | 103.4 ±0.1 | — | — | 94.6 ±0.1 | 1.09 |
| outline unscaled | Comfortaa-Regular-new | 839.7 ±1.3 | 767.0 ±0.9 | 1.09 | 739.9 ±2.6 | 1.13 |
| outline 48px | Comfortaa-Regular-new | 868.9 ±1.5 | 924.6 ±1.0 | 0.94 | 739.7 ±1.6 | 1.17 |
| autohint 16px normal | Comfortaa-Regular-new | 5779.0 ±9.1 | 4495.0 ±6.4 | 1.29 | — | — |
| autohint 16px light | Comfortaa-Regular-new | 4524.8 ±3.3 | 3454.1 ±4.0 | 1.31 | — | — |
| native hint 16px normal | Comfortaa-Regular-new | 19285.9 ±33.1 | — | — | — | — |
| native hint 16px first load | Comfortaa-Regular-new | 56.4 ±0.1 | — | — | — | — |
| outlines new | Comfortaa-Regular-new | 1.2 ±0.0 | — | — | — | — |
| raster 12px | Comfortaa-Regular-new | 2502.2 ±2.9 | 2426.3 ±3.0 | 1.03 | — | — |
| raster 24px | Comfortaa-Regular-new | 3487.1 ±2.7 | 3481.8 ±6.8 | 1.00 | — | — |
| raster 48px | Comfortaa-Regular-new | 5263.5 ±8.8 | 5302.8 ±17.0 | 0.99 | — | — |
| raster 96px | Comfortaa-Regular-new | 9001.3 ±8.4 | 9206.3 ±43.9 | 0.98 | — | — |
| cmap | NotoNastaliqUrdu-Regular | 5570.4 ±9.9 | 6102.6 ±31.5 | 0.91 | 6498.2 ±9.5 | 0.86 |
| advance | NotoNastaliqUrdu-Regular | 2.8 ±0.0 | 35.8 ±0.1 | 0.08 | 16.7 ±0.0 | 0.17 |
| v advance | NotoNastaliqUrdu-Regular | 38.1 ±0.1 | — | — | 72.6 ±0.1 | 0.52 |
| v origin | NotoNastaliqUrdu-Regular | 124.1 ±0.1 | — | — | 139.6 ±0.2 | 0.89 |
| outline unscaled | NotoNastaliqUrdu-Regular | 1106.8 ±1.4 | 1009.3 ±1.1 | 1.10 | 979.4 ±3.0 | 1.13 |
| outline 48px | NotoNastaliqUrdu-Regular | 1145.5 ±1.4 | 1193.2 ±0.9 | 0.96 | 976.4 ±1.8 | 1.17 |
| autohint 16px normal | NotoNastaliqUrdu-Regular | 7635.4 ±24.3 | 6127.6 ±7.2 | 1.25 | — | — |
| autohint 16px light | NotoNastaliqUrdu-Regular | 7113.8 ±8.7 | 5650.8 ±6.0 | 1.26 | — | — |
| native hint 16px normal | NotoNastaliqUrdu-Regular | 2822.9 ±1.9 | — | — | — | — |
| native hint 16px first load | NotoNastaliqUrdu-Regular | 1.7 ±0.0 | — | — | — | — |
| outlines new | NotoNastaliqUrdu-Regular | 1.2 ±0.0 | — | — | — | — |
| raster 12px | NotoNastaliqUrdu-Regular | 3410.8 ±2.6 | 3402.4 ±6.2 | 1.00 | — | — |
| raster 24px | NotoNastaliqUrdu-Regular | 4649.3 ±3.2 | 4707.8 ±4.9 | 0.99 | — | — |
| raster 48px | NotoNastaliqUrdu-Regular | 7058.7 ±6.1 | 7247.5 ±37.0 | 0.97 | — | — |
| raster 96px | NotoNastaliqUrdu-Regular | 12362.5 ±11.9 | 12435.8 ±104.0 | 0.99 | — | — |
| cmap | RobotoFlex-Variable | 5570.3 ±10.0 | 6155.7 ±50.4 | 0.90 | 7181.4 ±5.6 | 0.78 |
| advance | RobotoFlex-Variable | 2.4 ±0.0 | 30.0 ±0.1 | 0.08 | 14.0 ±0.0 | 0.17 |
| v advance | RobotoFlex-Variable | 34.6 ±0.1 | — | — | 44.1 ±0.2 | 0.78 |
| v origin | RobotoFlex-Variable | 111.9 ±0.1 | — | — | 101.3 ±0.1 | 1.10 |
| outline unscaled | RobotoFlex-Variable | 638.2 ±1.1 | 637.3 ±0.8 | 1.00 | 575.7 ±1.2 | 1.11 |
| outline 48px | RobotoFlex-Variable | 660.9 ±1.2 | 750.9 ±0.7 | 0.88 | 575.9 ±1.4 | 1.15 |
| autohint 16px normal | RobotoFlex-Variable | 4851.9 ±5.2 | 3913.7 ±4.2 | 1.24 | — | — |
| autohint 16px light | RobotoFlex-Variable | 3812.7 ±3.7 | 3032.0 ±3.7 | 1.26 | — | — |
| native hint 16px normal | RobotoFlex-Variable | 2031.3 ±2.8 | — | — | — | — |
| native hint 16px first load | RobotoFlex-Variable | 9.5 ±0.0 | — | — | — | — |
| outlines new | RobotoFlex-Variable | 7.0 ±0.0 | — | — | — | — |
| raster 12px | RobotoFlex-Variable | 4780.4 ±3.4 | 5170.7 ±6.3 | 0.92 | — | — |
| raster 24px | RobotoFlex-Variable | 8093.6 ±9.1 | 9430.0 ±9.1 | 0.86 | — | — |
| raster 48px | RobotoFlex-Variable | 16367.1 ±15.8 | 19140.2 ±13.8 | 0.86 | — | — |
| raster 96px | RobotoFlex-Variable | 39850.3 ±27.1 | 46145.2 ±41.9 | 0.86 | — | — |
| cmap | SourceSerifVariable-Roman | 6186.4 ±12.4 | 6698.3 ±8.2 | 0.92 | 8992.6 ±10.6 | 0.69 |
| advance | SourceSerifVariable-Roman | 3.6 ±0.0 | 45.2 ±0.1 | 0.08 | 21.1 ±0.1 | 0.17 |
| v advance | SourceSerifVariable-Roman | 48.0 ±0.2 | — | — | 98.8 ±0.2 | 0.49 |
| v origin | SourceSerifVariable-Roman | 161.1 ±0.1 | — | — | 181.5 ±0.2 | 0.89 |
| outline unscaled | SourceSerifVariable-Roman | 1391.4 ±2.2 | 1324.8 ±1.5 | 1.05 | 1258.6 ±3.0 | 1.11 |
| outline 48px | SourceSerifVariable-Roman | 1442.3 ±2.7 | 1569.8 ±1.7 | 0.92 | 1258.7 ±3.7 | 1.15 |
| autohint 16px normal | SourceSerifVariable-Roman | 10901.5 ±17.3 | 8733.1 ±11.1 | 1.25 | — | — |
| autohint 16px light | SourceSerifVariable-Roman | 9142.4 ±9.1 | 7267.9 ±5.3 | 1.26 | — | — |
| native hint 16px normal | SourceSerifVariable-Roman | 4154.0 ±4.7 | — | — | — | — |
| native hint 16px first load | SourceSerifVariable-Roman | 5.6 ±0.0 | — | — | — | — |
| outlines new | SourceSerifVariable-Roman | 2.4 ±0.0 | — | — | — | — |
| raster 12px | SourceSerifVariable-Roman | 4157.0 ±5.2 | 4127.7 ±3.8 | 1.01 | — | — |
| raster 24px | SourceSerifVariable-Roman | 5524.4 ±3.3 | 5820.2 ±7.2 | 0.95 | — | — |
| raster 48px | SourceSerifVariable-Roman | 8351.0 ±16.0 | 8973.5 ±36.5 | 0.93 | — | — |
| raster 96px | SourceSerifVariable-Roman | 13597.8 ±13.5 | 15029.0 ±52.2 | 0.90 | — | — |
| HVAR item delta cached | RobotoFlex-Variable.ttf | 144.7 ±0.2 | — | — | — | — |
| HVAR item delta copied font | RobotoFlex-Variable.ttf | 805.8 ±0.9 | — | — | — | — |
| HVAR item delta different font | RobotoFlex-Variable.ttf | 795.4 ±0.8 | — | — | — | — |
| HVAR item delta cached | SourceSerifVariable-Roman.ttf | 94.3 ±0.0 | — | — | — | — |
| HVAR item delta copied font | SourceSerifVariable-Roman.ttf | 143.9 ±0.1 | — | — | — | — |
| HVAR item delta different font | SourceSerifVariable-Roman.ttf | 143.5 ±0.1 | — | — | — | — |
| MVAR item delta static default | SourceSerifVariable-Roman.ttf | 0.1 ±0.0 | — | — | — | — |
| HVAR item delta cached | AdobeVFPrototype.otf | 20.8 ±0.0 | — | — | — | — |
| HVAR item delta copied font | AdobeVFPrototype.otf | 34.4 ±0.0 | — | — | — | — |
| HVAR item delta different font | AdobeVFPrototype.otf | 34.4 ±0.0 | — | — | — | — |
| MVAR item delta static default | AdobeVFPrototype.otf | 0.2 ±0.0 | — | — | — | — |
| shaping en-thelittleprince.txt | Roboto-Regular | 39060.9 ±24.4 | — | — | 7850.4 ±9.8 | 4.98 |
| first shaping en-thelittleprince.txt | Roboto-Regular | 106.7 ±0.1 | — | — | 73.5 ±0.1 | 1.45 |
| shaping en-words.txt | Roboto-Regular | 50304.4 ±40.7 | — | — | 11882.0 ±15.5 | 4.23 |
| first shaping en-words.txt | Roboto-Regular | 77.7 ±0.1 | — | — | 66.4 ±0.1 | 1.17 |
| shaping react-dom.txt | SourceSerifVariable-Roman | 281298.1 ±154.0 | — | — | 102311.7 ±108.8 | 2.75 |
| first shaping react-dom.txt | SourceSerifVariable-Roman | 39.8 ±0.0 | — | — | 19.7 ±0.0 | 2.02 |
| shaping hi-words.txt | NotoSansDevanagari-Regular | 66979.8 ±71.6 | — | — | 33995.9 ±33.1 | 1.97 |
| first shaping hi-words.txt | NotoSansDevanagari-Regular | 70.6 ±0.0 | — | — | 50.9 ±0.0 | 1.39 |
| shaping fa-thelittleprince.txt | Amiri-Regular | 107219.5 ±89.4 | — | — | 61530.6 ±60.0 | 1.74 |
| first shaping fa-thelittleprince.txt | Amiri-Regular | 155.1 ±0.2 | — | — | 57.7 ±0.1 | 2.69 |
| shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 331058.8 ±154.1 | — | — | 96515.1 ±47.5 | 3.43 |
| first shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 285.9 ±0.2 | — | — | 1848.9 ±10.5 | 0.15 |
| shaping fa-words.txt | NotoNastaliqUrdu-Regular | 365210.4 ±142.7 | — | — | 120744.2 ±49.1 | 3.02 |
| first shaping fa-words.txt | NotoNastaliqUrdu-Regular | 242.1 ±0.2 | — | — | 1835.5 ±9.8 | 0.13 |
| shaping fa-thelittleprince.txt | Gulzar-Regular | 5025185.7 ±1105.6 | — | — | 1294758.1 ±902.2 | 3.88 |
| first shaping fa-thelittleprince.txt | Gulzar-Regular | 2183.3 ±3.1 | — | — | 2051.6 ±6.7 | 1.06 |
| shaping fa-words.txt | Gulzar-Regular | 3650586.9 ±928.7 | — | — | 951730.2 ±329.2 | 3.84 |
| first shaping fa-words.txt | Gulzar-Regular | 1451.2 ±2.5 | — | — | 1784.9 ±11.0 | 0.81 |
| shaping duployan.txt | NotoSansDuployan-Regular | 8092258.7 ±2378.5 | — | — | 2261599.5 ±957.9 | 3.58 |
| first shaping duployan.txt | NotoSansDuployan-Regular | 29015.8 ±61.3 | — | — | 8396.3 ±12.3 | 3.46 |
| shaping ja-runs.txt | Mplus1p-Regular | 32580.1 ±34.2 | — | — | 22061.7 ±19.8 | 1.48 |
| first shaping ja-runs.txt | Mplus1p-Regular | 28.8 ±0.0 | — | — | 21.4 ±0.0 | 1.34 |
| shaping ja-runs.txt TTB | Mplus1p-Regular | 43138.1 ±28.7 | — | — | 29180.6 ±26.8 | 1.48 |
| first shaping ja-runs.txt TTB | Mplus1p-Regular | 28.5 ±0.0 | — | — | 13.1 ±0.0 | 2.18 |
| shaping role-default-und | extra/arabic | 2.6 ±0.0 | — | — | 1.7 ±0.0 | 1.47 |
| first shaping role-default-und | extra/arabic | 43.4 ±0.0 | — | — | 26.3 ±0.0 | 1.65 |
| shaping role-default-und | extra/devanagari | 3.4 ±0.0 | — | — | 2.1 ±0.0 | 1.63 |
| first shaping role-default-und | extra/devanagari | 141.7 ±0.1 | — | — | 1199.9 ±1.0 | 0.12 |
| shaping role-default-und | extra/khmer | 1.7 ±0.0 | — | — | 1.1 ±0.0 | 1.49 |
| first shaping role-default-und | extra/khmer | 58.7 ±0.0 | — | — | 30.4 ±0.0 | 1.93 |
| shaping role-default-und | extra/myanmar | 3.9 ±0.0 | — | — | 1.9 ±0.0 | 2.01 |
| first shaping role-default-und | extra/myanmar | 147.6 ±0.1 | — | — | 68.7 ±0.0 | 2.15 |
| shaping role-default-und | extra/balinese | 17.1 ±0.0 | — | — | 7.3 ±0.0 | 2.33 |
| first shaping role-default-und | extra/balinese | 198.0 ±0.2 | — | — | 61.0 ±0.1 | 3.25 |
| shaping role-default-und | extra/hebrew | 2.4 ±0.0 | — | — | 1.5 ±0.0 | 1.61 |
| first shaping role-default-und | extra/hebrew | 19.9 ±0.0 | — | — | 14.2 ±0.0 | 1.40 |
| shaping role-default-und | extra/source-serif | 1.9 ±0.0 | — | — | 0.8 ±0.0 | 2.43 |
| first shaping role-default-und | extra/source-serif | 65.1 ±0.1 | — | — | 26.8 ±0.0 | 2.43 |
| shaping role-default-und TTB | extra/source-han | 0.6 ±0.0 | — | — | 0.4 ±0.0 | 1.47 |
| first shaping role-default-und TTB | extra/source-han | 106.2 ±0.1 | — | — | 38.1 ±0.0 | 2.79 |
| shaping role-default-und | extra/amstelvar | 1.0 ±0.0 | — | — | 0.5 ±0.0 | 1.88 |
| first shaping role-default-und | extra/amstelvar | 5.5 ±0.0 | — | — | 14.8 ±0.0 | 0.37 |
| shaping react-dom.txt wght=500 | SourceSerifVariable-Roman | 371050.8 ±122.4 | — | — | 115572.4 ±70.3 | 3.21 |
| subset (42 glyphs, retain-gids) | Roboto-Regular | 317.0 ±0.6 | — | — | 156.8 ±0.9 | 2.02 |
| subset (2322 characters) | Roboto-Regular | 422.5 ±0.5 | — | — | 171.0 ±0.5 | 2.47 |
| subset prepared (42 glyphs, retain-gids) | Roboto-Regular | 179.0 ±0.7 | — | — | 101.7 ±0.2 | 1.76 |
| subset prepared (2322 characters) | Roboto-Regular | 316.6 ±0.9 | — | — | 120.3 ±0.2 | 2.63 |
| preprocess | Roboto-Regular | 272.3 ±0.6 | — | — | 887.5 ±1.1 | 0.31 |
| subset (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 29869.1 ±37.1 | — | — | 17751.0 ±21.2 | 1.68 |
| subset (2322 characters) | SourceHanSans-Regular_subset | 28826.5 ±31.5 | — | — | 17239.4 ±21.0 | 1.67 |
| subset prepared (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 7385.0 ±26.5 | — | — | 6957.6 ±11.9 | 1.06 |
| subset prepared (2322 characters) | SourceHanSans-Regular_subset | 6811.0 ±14.4 | — | — | 6694.4 ±14.5 | 1.02 |
| preprocess | SourceHanSans-Regular_subset | 74368.0 ±36.8 | — | — | 65475.9 ±69.6 | 1.14 |
| subset (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 121.2 ±0.2 | — | — | 185.0 ±0.6 | 0.66 |
| subset (2322 characters) | NotoNastaliqUrdu-Bold | 223.9 ±0.4 | — | — | 196.0 ±0.4 | 1.14 |
| subset prepared (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 89.5 ±0.1 | — | — | 70.5 ±0.1 | 1.27 |
| subset prepared (2322 characters) | NotoNastaliqUrdu-Bold | 194.5 ±0.1 | — | — | 84.2 ±0.1 | 2.31 |
| preprocess | NotoNastaliqUrdu-Bold | 76.5 ±0.4 | — | — | 17060.9 ±79.5 | 0.00 |
| subset unicode range 10 | Roboto-Regular.ttf | 72.0 ±0.1 | — | — | 46.3 ±0.0 | 1.55 |
| subset unicode range 10, retain-gids | Roboto-Regular.ttf | 71.9 ±0.1 | — | — | 46.2 ±0.0 | 1.56 |
| subset unicode range 64 | Roboto-Regular.ttf | 183.9 ±0.3 | — | — | 107.0 ±0.2 | 1.72 |
| subset unicode range 64, retain-gids | Roboto-Regular.ttf | 190.8 ±0.3 | — | — | 111.2 ±0.2 | 1.72 |
| subset unicode range 512 | Roboto-Regular.ttf | 1007.8 ±1.5 | — | — | 505.1 ±0.7 | 2.00 |
| subset unicode range 512, retain-gids | Roboto-Regular.ttf | 1027.3 ±1.4 | — | — | 515.2 ±1.1 | 1.99 |
| subset unicode range 1000 | Roboto-Regular.ttf | 1448.5 ±1.8 | — | — | 727.6 ±1.6 | 1.99 |
| subset unicode range 1000, retain-gids | Roboto-Regular.ttf | 1470.9 ±1.6 | — | — | 732.8 ±1.2 | 2.01 |
| subset unicode range 10 | Amiri-Regular.ttf | 160.0 ±0.3 | — | — | 82.1 ±0.1 | 1.95 |
| subset unicode range 10, retain-gids | Amiri-Regular.ttf | 160.7 ±0.4 | — | — | 80.7 ±0.2 | 1.99 |
| subset unicode range 64 | Amiri-Regular.ttf | 332.5 ±0.9 | — | — | 155.1 ±0.2 | 2.14 |
| subset unicode range 64, retain-gids | Amiri-Regular.ttf | 408.7 ±1.0 | — | — | 208.0 ±0.7 | 1.97 |
| subset unicode range 512 | Amiri-Regular.ttf | 5244.5 ±4.5 | — | — | 3200.2 ±3.8 | 1.64 |
| subset unicode range 512, retain-gids | Amiri-Regular.ttf | 5361.1 ±6.4 | — | — | 3239.5 ±3.7 | 1.65 |
| subset unicode range 4096 | Amiri-Regular.ttf | 8516.2 ±13.0 | — | — | 4959.9 ±5.1 | 1.72 |
| subset unicode range 4096, retain-gids | Amiri-Regular.ttf | 8524.4 ±8.6 | — | — | 4998.0 ±8.0 | 1.71 |
| subset unicode range 10 | NotoNastaliqUrdu-Regular.ttf | 80.1 ±0.1 | — | — | 62.2 ±0.1 | 1.29 |
| subset unicode range 10, retain-gids | NotoNastaliqUrdu-Regular.ttf | 92.5 ±0.1 | — | — | 70.7 ±0.0 | 1.31 |
| subset unicode range 64 | NotoNastaliqUrdu-Regular.ttf | 29384.7 ±22.3 | — | — | 3153.2 ±8.3 | 9.32 |
| subset unicode range 64, retain-gids | NotoNastaliqUrdu-Regular.ttf | 29414.6 ±23.1 | — | — | 3170.3 ±8.0 | 9.28 |
| subset unicode range 512 | NotoNastaliqUrdu-Regular.ttf | 101651.4 ±72.7 | — | — | 37509.4 ±37.4 | 2.71 |
| subset unicode range 512, retain-gids | NotoNastaliqUrdu-Regular.ttf | 101552.7 ±98.8 | — | — | 37519.8 ±62.5 | 2.71 |
| subset unicode range 1400 | NotoNastaliqUrdu-Regular.ttf | 101420.8 ±46.9 | — | — | 37558.5 ±42.0 | 2.70 |
| subset unicode range 1400, retain-gids | NotoNastaliqUrdu-Regular.ttf | 101598.9 ±66.2 | — | — | 37560.3 ±38.6 | 2.70 |
| subset unicode range 10 | NotoSansDevanagari-Regular.ttf | 77.8 ±0.1 | — | — | 60.8 ±0.0 | 1.28 |
| subset unicode range 10, retain-gids | NotoSansDevanagari-Regular.ttf | 87.0 ±0.1 | — | — | 67.1 ±0.1 | 1.30 |
| subset unicode range 64 | NotoSansDevanagari-Regular.ttf | 205.2 ±0.6 | — | — | 133.6 ±0.3 | 1.54 |
| subset unicode range 64, retain-gids | NotoSansDevanagari-Regular.ttf | 215.0 ±0.9 | — | — | 139.8 ±0.2 | 1.54 |
| subset unicode range 512 | NotoSansDevanagari-Regular.ttf | 4417.7 ±7.1 | — | — | 2157.3 ±1.5 | 2.05 |
| subset unicode range 512, retain-gids | NotoSansDevanagari-Regular.ttf | 4423.3 ±4.8 | — | — | 2160.9 ±2.6 | 2.05 |
| subset unicode range 1000 | NotoSansDevanagari-Regular.ttf | 4427.8 ±5.9 | — | — | 2157.2 ±2.2 | 2.05 |
| subset unicode range 1000, retain-gids | NotoSansDevanagari-Regular.ttf | 4426.7 ±3.4 | — | — | 2150.3 ±2.0 | 2.06 |
| subset unicode range 10 | Mplus1p-Regular.ttf | 63.4 ±0.1 | — | — | 43.6 ±0.0 | 1.45 |
| subset unicode range 10, retain-gids | Mplus1p-Regular.ttf | 63.2 ±0.1 | — | — | 43.4 ±0.1 | 1.46 |
| subset unicode range 64 | Mplus1p-Regular.ttf | 168.0 ±0.3 | — | — | 96.3 ±0.1 | 1.74 |
| subset unicode range 64, retain-gids | Mplus1p-Regular.ttf | 167.7 ±0.2 | — | — | 96.3 ±0.1 | 1.74 |
| subset unicode range 512 | Mplus1p-Regular.ttf | 590.6 ±0.9 | — | — | 284.3 ±0.4 | 2.08 |
| subset unicode range 512, retain-gids | Mplus1p-Regular.ttf | 710.0 ±1.4 | — | — | 381.5 ±0.6 | 1.86 |
| subset unicode range 4096 | Mplus1p-Regular.ttf | 4467.8 ±9.0 | — | — | 2180.5 ±3.6 | 2.05 |
| subset unicode range 4096, retain-gids | Mplus1p-Regular.ttf | 4527.6 ±15.6 | — | — | 2232.7 ±1.9 | 2.03 |
| subset unicode range 10000 | Mplus1p-Regular.ttf | 9705.8 ±42.3 | — | — | 4658.0 ±2.8 | 2.08 |
| subset unicode range 10000, retain-gids | Mplus1p-Regular.ttf | 9597.7 ±56.0 | — | — | 4640.0 ±4.9 | 2.07 |
| subset unicode range 10 | SourceHanSans-Regular_subset.otf | 147.2 ±0.2 | — | — | 66.7 ±0.1 | 2.21 |
| subset unicode range 10, retain-gids | SourceHanSans-Regular_subset.otf | 527.7 ±0.8 | — | — | 281.4 ±0.3 | 1.88 |
| subset unicode range 64 | SourceHanSans-Regular_subset.otf | 254.4 ±0.4 | — | — | 120.8 ±0.1 | 2.11 |
| subset unicode range 64, retain-gids | SourceHanSans-Regular_subset.otf | 639.8 ±0.9 | — | — | 340.6 ±0.4 | 1.88 |
| subset unicode range 512 | SourceHanSans-Regular_subset.otf | 1256.0 ±2.5 | — | — | 821.6 ±1.4 | 1.53 |
| subset unicode range 512, retain-gids | SourceHanSans-Regular_subset.otf | 1668.7 ±1.4 | — | — | 1055.5 ±1.9 | 1.58 |
| subset unicode range 4096 | SourceHanSans-Regular_subset.otf | 12335.0 ±36.0 | — | — | 11035.0 ±29.5 | 1.12 |
| subset unicode range 4096, retain-gids | SourceHanSans-Regular_subset.otf | 12442.0 ±41.2 | — | — | 11093.8 ±28.9 | 1.12 |
| subset unicode range 10000 | SourceHanSans-Regular_subset.otf | 15314.0 ±46.5 | — | — | 13738.8 ±47.2 | 1.11 |
| subset unicode range 10000, retain-gids | SourceHanSans-Regular_subset.otf | 15175.3 ±35.6 | — | — | 13716.7 ±58.8 | 1.11 |
| subset unicode range 10 | SourceSansPro-Regular.otf | 129.5 ±0.3 | — | — | 69.5 ±0.1 | 1.86 |
| subset unicode range 10, retain-gids | SourceSansPro-Regular.otf | 387.2 ±1.0 | — | — | 155.4 ±0.2 | 2.49 |
| subset unicode range 64 | SourceSansPro-Regular.otf | 281.4 ±0.9 | — | — | 179.6 ±0.3 | 1.57 |
| subset unicode range 64, retain-gids | SourceSansPro-Regular.otf | 586.1 ±1.1 | — | — | 275.3 ±0.7 | 2.13 |
| subset unicode range 512 | SourceSansPro-Regular.otf | 1352.8 ±2.0 | — | — | 804.0 ±1.8 | 1.68 |
| subset unicode range 512, retain-gids | SourceSansPro-Regular.otf | 1590.2 ±1.9 | — | — | 897.7 ±2.2 | 1.77 |
| subset unicode range 2000 | SourceSansPro-Regular.otf | 2854.1 ±4.5 | — | — | 1645.5 ±2.1 | 1.73 |
| subset unicode range 2000, retain-gids | SourceSansPro-Regular.otf | 2952.8 ±5.6 | — | — | 1682.7 ±2.0 | 1.75 |
