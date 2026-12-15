# adr0118-baseline の計測（CI、macos-arm64、2026-12-15）

[ADR 0080](../adr/0080-ci-benchmark-records.md) のワークフローで取った記録である。
時間は1回あたりの中央値（±中央絶対偏差）、単位はマイクロ秒で、比が1未満なら sofel が速い。

## 環境

| 項目 | 値 |
| --- | --- |
| ランナーのイメージと版 | macos26 20261207.0551.1 |
| OS の名前と版 | macOS 26.7.3 |
| CPU の名前 | Apple M1 (Virtual) |
| 論理 CPU の数 | 3 |
| メモリ | 7516192768 bytes |
| 計測の直前の負荷平均 |  1:54  up 6 mins, 1 user, load averages: 47.65 43.52 24.10 |
| Rust の版 | rustc 1.99.1 (58cf8f9c3 2026-10-13) |
| C と C++ のコンパイラの版 | cc: Apple clang version 21.0.0 (clang-2100.1.1.101); c++: Apple clang version 21.0.0 (clang-2100.1.1.101) |
| wasmtime の版 | wasmtime 48.0.11 (4a166e807 2026-12-04) |
| wasi-sdk の版 | wasi-sdk-34 |
| FreeType と HarfBuzz の版 | harfbuzz 3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372, freetype 37515cf56ba3349656049edbed89ffc6f6466f2d |
| sofel のコミット | 7844816fb59896dbdf66e008fe03bb61069664c3 |
| 実行の URL | https://github.com/tett23/sofel/actions/runs/49440631363 |

## ネイティブ

| 項目 | フォント | sofel (µs) | FreeType (µs) | sofel ÷ FreeType | HarfBuzz (µs) | sofel ÷ HarfBuzz |
|---|---|---:|---:|---:|---:|---:|
| location wght=500 | RobotoFlex-Variable | 33.9 ±4.5 | 0.0 ±0.0 | 1732.64 | 0.3 ±0.1 | 97.85 |
| box wght=500 | RobotoFlex-Variable | 7023.6 ±747.5 | — | — | 2488.7 ±422.7 | 2.82 |
| location with reference queries wght=499/500 | RobotoFlex-Variable | 29.0 ±4.6 | 2.1 ±0.4 | 13.62 | 3.7 ±0.7 | 7.95 |
| advance wght=500 | RobotoFlex-Variable | 137.5 ±29.9 | 77.1 ±15.0 | 1.78 | 95.7 ±18.7 | 1.44 |
| outline unscaled wght=500 | RobotoFlex-Variable | 5010.0 ±943.0 | 1811.4 ±232.8 | 2.77 | 1320.6 ±190.7 | 3.79 |
| outline 48px wght=500 | RobotoFlex-Variable | 5373.8 ±827.7 | 2066.2 ±435.5 | 2.60 | 1564.2 ±394.9 | 3.44 |
| raster 24px wght=500 | RobotoFlex-Variable | 13058.7 ±1814.5 | 11424.8 ±1713.7 | 1.14 | — | — |
| location wght=500 | SourceSerifVariable-Roman | 1.2 ±0.3 | 0.0 ±0.0 | 101.92 | 0.1 ±0.0 | 10.06 |
| box wght=500 | SourceSerifVariable-Roman | 5857.0 ±732.7 | — | — | 1451.8 ±234.2 | 4.03 |
| location with reference queries wght=499/500 | SourceSerifVariable-Roman | 1.5 ±0.3 | 0.9 ±0.2 | 1.70 | 1.4 ±0.3 | 1.13 |
| advance wght=500 | SourceSerifVariable-Roman | 123.9 ±19.5 | 48.8 ±7.4 | 2.54 | 78.0 ±21.8 | 1.59 |
| outline unscaled wght=500 | SourceSerifVariable-Roman | 3777.8 ±536.8 | 3050.9 ±523.9 | 1.24 | 1487.2 ±251.6 | 2.54 |
| outline 48px wght=500 | SourceSerifVariable-Roman | 3892.5 ±709.0 | 3044.5 ±647.4 | 1.28 | 1605.2 ±429.5 | 2.42 |
| raster 24px wght=500 | SourceSerifVariable-Roman | 8872.4 ±1435.0 | 7477.8 ±1269.6 | 1.19 | — | — |
| location wght=500 | AdobeVFPrototype | 21.0 ±4.6 | 0.0 ±0.0 | 1825.76 | 0.1 ±0.0 | 200.87 |
| box wght=500 | AdobeVFPrototype | 1898.3 ±313.3 | — | — | 1804.0 ±211.2 | 1.05 |
| location with reference queries wght=499/500 | AdobeVFPrototype | 25.3 ±3.4 | 7.6 ±1.1 | 3.35 | 8.0 ±1.1 | 3.18 |
| advance wght=500 | AdobeVFPrototype | 28.8 ±4.4 | 12.2 ±1.8 | 2.37 | 11.4 ±2.0 | 2.54 |
| outline unscaled wght=500 | AdobeVFPrototype | 5593.3 ±789.7 | 2226.6 ±317.0 | 2.51 | 2237.4 ±388.1 | 2.50 |
| outline 48px wght=500 | AdobeVFPrototype | 7155.7 ±1539.4 | 2984.6 ±566.9 | 2.40 | 2244.6 ±252.6 | 3.19 |
| raster 24px wght=500 | AdobeVFPrototype | 6384.4 ±1715.6 | 3405.6 ±518.1 | 1.87 | — | — |
| Unicode properties (1682970 characters) | perf/texts | 17965.9 ±1732.0 | — | — | 20008.3 ±4254.6 | 0.90 |
| cmap | extra/arabic | 0.2 ±0.0 | 0.2 ±0.0 | 0.85 | 0.2 ±0.0 | 0.96 |
| advance | extra/arabic | 0.2 ±0.1 | 2.4 ±0.6 | 0.10 | 2.1 ±0.3 | 0.12 |
| outline unscaled sampled | extra/arabic | 72.5 ±13.8 | 49.2 ±2.2 | 1.47 | — | — |
| cmap | extra/devanagari | 0.2 ±0.0 | 0.1 ±0.0 | 1.18 | 0.2 ±0.0 | 0.99 |
| advance | extra/devanagari | 0.2 ±0.1 | 2.1 ±0.4 | 0.12 | 1.7 ±0.2 | 0.15 |
| outline unscaled sampled | extra/devanagari | 90.1 ±12.1 | 74.5 ±22.1 | 1.21 | — | — |
| cmap | extra/khmer | 0.2 ±0.0 | 0.2 ±0.0 | 1.27 | 0.2 ±0.0 | 1.14 |
| advance | extra/khmer | 0.3 ±0.1 | 2.6 ±0.5 | 0.12 | 1.9 ±0.3 | 0.17 |
| outline unscaled sampled | extra/khmer | 91.4 ±17.6 | 79.7 ±7.8 | 1.15 | — | — |
| cmap | extra/myanmar | 0.2 ±0.0 | 0.2 ±0.0 | 1.26 | 0.1 ±0.0 | 1.49 |
| advance | extra/myanmar | 0.2 ±0.0 | 2.7 ±0.4 | 0.08 | 1.8 ±0.4 | 0.12 |
| outline unscaled sampled | extra/myanmar | 84.3 ±12.5 | 87.2 ±21.4 | 0.97 | — | — |
| cmap | extra/balinese | 0.2 ±0.0 | 0.2 ±0.0 | 0.96 | 0.2 ±0.0 | 0.97 |
| advance | extra/balinese | 0.2 ±0.1 | 2.0 ±0.3 | 0.12 | 1.5 ±0.2 | 0.17 |
| outline unscaled sampled | extra/balinese | 128.2 ±23.4 | 117.2 ±18.7 | 1.09 | — | — |
| cmap | extra/hebrew | 0.2 ±0.0 | 0.1 ±0.0 | 1.46 | 0.2 ±0.0 | 1.19 |
| advance | extra/hebrew | 0.2 ±0.0 | 2.4 ±0.5 | 0.08 | 1.6 ±0.3 | 0.13 |
| outline unscaled sampled | extra/hebrew | 51.1 ±8.8 | 50.7 ±10.2 | 1.01 | — | — |
| cmap | extra/source-serif | 0.2 ±0.0 | 0.2 ±0.0 | 0.97 | 0.2 ±0.0 | 0.88 |
| advance | extra/source-serif | 0.2 ±0.0 | 2.3 ±0.2 | 0.09 | 1.6 ±0.2 | 0.13 |
| outline unscaled sampled | extra/source-serif | 3128.2 ±324.1 | 1287.5 ±247.4 | 2.43 | — | — |
| cmap | extra/stix-math | 0.2 ±0.0 | 0.2 ±0.0 | 0.93 | 0.2 ±0.0 | 0.88 |
| advance | extra/stix-math | 0.2 ±0.0 | 2.3 ±0.4 | 0.09 | 1.6 ±0.2 | 0.13 |
| outline unscaled sampled | extra/stix-math | 488.4 ±81.9 | 569.8 ±114.8 | 0.86 | — | — |
| MATH constants | extra/stix-math | 0.1 ±0.0 | — | — | 0.7 ±0.1 | 0.16 |
| cmap | extra/source-han | 0.3 ±0.0 | 0.3 ±0.1 | 0.93 | 0.2 ±0.0 | 1.25 |
| advance | extra/source-han | 0.2 ±0.1 | 2.6 ±0.3 | 0.10 | 1.9 ±0.3 | 0.13 |
| outline unscaled sampled | extra/source-han | 424.4 ±67.5 | 429.8 ±73.0 | 0.99 | — | — |
| vertical advance | extra/source-han | 0.9 ±0.3 | — | — | 1.5 ±0.3 | 0.59 |
| cmap | extra/amstelvar | 0.2 ±0.1 | 0.1 ±0.0 | 1.32 | 0.2 ±0.0 | 1.18 |
| advance | extra/amstelvar | 0.2 ±0.0 | 2.5 ±0.4 | 0.08 | 1.6 ±0.2 | 0.13 |
| outline unscaled sampled | extra/amstelvar | 98.4 ±28.0 | 93.3 ±30.6 | 1.05 | — | — |
| cmap | extra/color-cff | 0.1 ±0.0 | 0.1 ±0.0 | 1.53 | 0.1 ±0.0 | 1.08 |
| advance | extra/color-cff | 0.0 ±0.0 | 0.6 ±0.1 | 0.07 | 0.4 ±0.1 | 0.10 |
| outline unscaled sampled | extra/color-cff | 26.7 ±6.8 | 26.6 ±3.9 | 1.00 | — | — |
| cmap | extra/color-sbix | 0.1 ±0.0 | 0.1 ±0.0 | 1.31 | 0.1 ±0.0 | 1.05 |
| advance | extra/color-sbix | 0.0 ±0.0 | 0.5 ±0.1 | 0.08 | 0.4 ±0.0 | 0.12 |
| outline unscaled sampled | extra/color-sbix | 1.7 ±0.2 | 1.7 ±0.2 | 0.98 | — | — |
| cmap | extra/color-svg | 0.1 ±0.0 | 0.1 ±0.0 | 1.45 | 0.1 ±0.0 | 1.03 |
| advance | extra/color-svg | 0.0 ±0.0 | 0.6 ±0.1 | 0.07 | 0.3 ±0.0 | 0.17 |
| outline unscaled sampled | extra/color-svg | 1.9 ±0.4 | 2.0 ±0.5 | 0.94 | — | — |
| outline unscaled | SourceSansPro-Regular | 8988.8 ±1481.2 | 6876.4 ±1096.6 | 1.31 | 2795.8 ±600.5 | 3.22 |
| outline 48px | SourceSansPro-Regular | 7054.3 ±1305.0 | 6353.3 ±1528.5 | 1.11 | 2671.7 ±523.5 | 2.64 |
| autohint 16px normal | SourceSansPro-Regular | 16396.7 ±3387.9 | 17172.2 ±1874.8 | 0.95 | — | — |
| autohint 16px light | SourceSansPro-Regular | 13637.2 ±3817.0 | 14177.4 ±1391.7 | 0.96 | — | — |
| outlines new | SourceSansPro-Regular | 14.6 ±2.2 | — | — | — | — |
| raster 12px | SourceSansPro-Regular | 9048.4 ±1274.5 | 9635.3 ±2530.5 | 0.94 | — | — |
| raster 24px | SourceSansPro-Regular | 12388.7 ±1642.1 | 9076.5 ±705.1 | 1.36 | — | — |
| raster 48px | SourceSansPro-Regular | 16966.9 ±2210.9 | 14161.5 ±2409.3 | 1.20 | — | — |
| raster 96px | SourceSansPro-Regular | 23116.9 ±3077.1 | 22663.8 ±4139.3 | 1.02 | — | — |
| open (FreeType) | SourceSansPro-Regular | 12.1 ±1.9 | 45.1 ±10.8 | 0.27 | — | — |
| glyph extents | SourceSansPro-Regular | 2558.8 ±324.8 | — | — | 2784.8 ±604.5 | 0.92 |
| open (HarfBuzz) | SourceSansPro-Regular | 2.0 ±0.3 | — | — | 3.1 ±0.5 | 0.66 |
| glyph names | SourceSansPro-Regular | 45.2 ±5.9 | — | — | 325.3 ±39.1 | 0.14 |
| glyph from name | SourceSansPro-Regular | 1802.4 ±339.0 | — | — | 652.3 ±92.0 | 2.76 |
| outline unscaled | NotoSerifMyanmar-Regular | 3470.1 ±635.8 | 2011.8 ±231.5 | 1.72 | 1658.7 ±190.6 | 2.09 |
| outline 48px | NotoSerifMyanmar-Regular | 3926.3 ±1016.1 | 2828.0 ±537.0 | 1.39 | 1869.4 ±323.7 | 2.10 |
| autohint 16px normal | NotoSerifMyanmar-Regular | 8011.0 ±1081.1 | 6550.2 ±1321.2 | 1.22 | — | — |
| autohint 16px light | NotoSerifMyanmar-Regular | 8599.8 ±1300.8 | 6725.8 ±1801.7 | 1.28 | — | — |
| outlines new | NotoSerifMyanmar-Regular | 8.3 ±1.0 | — | — | — | — |
| raster 12px | NotoSerifMyanmar-Regular | 5191.4 ±642.8 | 4212.1 ±416.4 | 1.23 | — | — |
| raster 24px | NotoSerifMyanmar-Regular | 6868.4 ±1275.4 | 5213.6 ±635.3 | 1.32 | — | — |
| raster 48px | NotoSerifMyanmar-Regular | 9132.5 ±2198.4 | 10002.3 ±2839.3 | 0.91 | — | — |
| raster 96px | NotoSerifMyanmar-Regular | 13947.9 ±1907.9 | 20095.6 ±6133.9 | 0.69 | — | — |
| open (FreeType) | NotoSerifMyanmar-Regular | 7.9 ±1.1 | 18.8 ±3.0 | 0.42 | — | — |
| glyph extents | NotoSerifMyanmar-Regular | 1346.4 ±256.6 | — | — | 1977.2 ±433.1 | 0.68 |
| open (HarfBuzz) | NotoSerifMyanmar-Regular | 1.2 ±0.3 | — | — | 3.0 ±0.4 | 0.40 |
| glyph names | NotoSerifMyanmar-Regular | 20.2 ±5.3 | — | — | 37.1 ±6.9 | 0.54 |
| glyph from name | NotoSerifMyanmar-Regular | 317.8 ±39.3 | — | — | 103.6 ±26.9 | 3.07 |
| outline unscaled | AdobeVFPrototype | 5425.4 ±1160.8 | 1759.7 ±275.9 | 3.08 | 1815.2 ±298.4 | 2.99 |
| outline 48px | AdobeVFPrototype | 6248.1 ±942.7 | 2396.8 ±377.0 | 2.61 | 2174.9 ±375.8 | 2.87 |
| autohint 16px normal | AdobeVFPrototype | 8280.5 ±1763.2 | 3412.2 ±426.0 | 2.43 | — | — |
| autohint 16px light | AdobeVFPrototype | 6869.8 ±962.7 | 2900.5 ±405.9 | 2.37 | — | — |
| outlines new | AdobeVFPrototype | 14.0 ±1.7 | — | — | — | — |
| raster 12px | AdobeVFPrototype | 6756.0 ±892.5 | 2456.5 ±538.2 | 2.75 | — | — |
| raster 24px | AdobeVFPrototype | 6959.8 ±1414.2 | 3480.8 ±483.1 | 2.00 | — | — |
| raster 48px | AdobeVFPrototype | 7285.0 ±1026.6 | 4093.6 ±624.7 | 1.78 | — | — |
| raster 96px | AdobeVFPrototype | 9398.6 ±1435.2 | 5896.8 ±741.9 | 1.59 | — | — |
| open (FreeType) | AdobeVFPrototype | 10.5 ±1.4 | 13.1 ±1.9 | 0.80 | — | — |
| glyph extents | AdobeVFPrototype | 1581.2 ±187.7 | — | — | 1798.6 ±174.8 | 0.88 |
| open (HarfBuzz) | AdobeVFPrototype | 2.8 ±0.9 | — | — | 5.6 ±0.8 | 0.49 |
| outline unscaled | SourceHanSans-Regular_subset | 91585.7 ±7438.1 | 94038.9 ±11972.8 | 0.97 | 32560.1 ±4803.2 | 2.81 |
| outline 48px | SourceHanSans-Regular_subset | 104135.4 ±9367.7 | 87769.6 ±20392.7 | 1.19 | 38160.7 ±4296.5 | 2.73 |
| autohint 16px normal | SourceHanSans-Regular_subset | 297994.2 ±24024.2 | 256794.5 ±18794.3 | 1.16 | — | — |
| autohint 16px light | SourceHanSans-Regular_subset | 276055.9 ±17978.1 | 239149.4 ±14366.7 | 1.15 | — | — |
| outlines new | SourceHanSans-Regular_subset | 74.9 ±6.9 | — | — | — | — |
| raster 12px | SourceHanSans-Regular_subset | 131060.4 ±10654.1 | 131229.6 ±13211.9 | 1.00 | — | — |
| raster 24px | SourceHanSans-Regular_subset | 149000.1 ±7954.6 | 164933.4 ±11862.9 | 0.90 | — | — |
| raster 48px | SourceHanSans-Regular_subset | 215879.4 ±7680.7 | 230653.3 ±15027.7 | 0.94 | — | — |
| raster 96px | SourceHanSans-Regular_subset | 311224.6 ±13194.4 | 345784.8 ±21571.7 | 0.90 | — | — |
| cid | SourceHanSans-Regular_subset | 209.5 ±48.9 | 430.2 ±96.1 | 0.49 | — | — |
| cid (no index) | SourceHanSans-Regular_subset | 303391.6 ±22934.1 | 397.9 ±93.4 | 762.57 | — | — |
| open (FreeType) | SourceHanSans-Regular_subset | 74.6 ±5.6 | 121.4 ±14.9 | 0.61 | — | — |
| glyph extents | SourceHanSans-Regular_subset | 34735.0 ±2389.9 | — | — | 34706.2 ±2970.3 | 1.00 |
| open (HarfBuzz) | SourceHanSans-Regular_subset | 11.2 ±1.0 | — | — | 14.4 ±2.1 | 0.78 |
| glyph color format | extra/color-cff | 2.2 ±0.5 | — | — | 0.5 ±0.1 | 4.47 |
| COLRv1 paint | extra/color-cff | 4.4 ±0.7 | 1.3 ±0.2 | 3.33 | 2.7 ±0.7 | 1.62 |
| COLRv1 recording | extra/color-cff | 4.7 ±0.6 | — | — | — | — |
| render_color raster 32px | extra/color-cff | 526.1 ±62.8 | — | — | — | — |
| render_color raster 96px | extra/color-cff | 4815.7 ±732.1 | — | — | — | — |
| color glyph extents | extra/color-cff | 16.2 ±1.4 | — | — | 4.2 ±0.5 | 3.90 |
| glyph color format | extra/color-sbix | 1.8 ±0.2 | — | — | 0.3 ±0.0 | 6.62 |
| render_color raster 32px | extra/color-sbix | 1997.3 ±248.2 | — | — | — | — |
| render_color raster 96px | extra/color-sbix | 3135.5 ±313.3 | — | — | — | — |
| bitmap data 16 ppem | extra/color-sbix | 4.2 ±0.2 | — | — | 3.9 ±0.4 | 1.08 |
| bitmap data 109 ppem | extra/color-sbix | 4.7 ±0.5 | — | — | 4.6 ±1.0 | 1.04 |
| bitmap data 136 ppem | extra/color-sbix | 4.2 ±0.4 | — | — | 4.8 ±0.8 | 0.88 |
| bitmap data 0 ppem | extra/color-sbix | 4.1 ±0.5 | — | — | 4.7 ±0.3 | 0.87 |
| color glyph extents | extra/color-sbix | 2.3 ±0.3 | — | — | 2.5 ±0.2 | 0.92 |
| glyph color format | extra/color-svg | 1.3 ±0.2 | — | — | 0.3 ±0.0 | 4.81 |
| SVG documents | extra/color-svg | 0.6 ±0.1 | — | — | 0.8 ±0.2 | 0.66 |
| color glyph extents | extra/color-svg | 2.4 ±0.4 | — | — | 0.9 ±0.2 | 2.72 |
| glyph color format | TwemojiMozilla.subset | 0.4 ±0.0 | — | — | 0.1 ±0.0 | 5.18 |
| COLRv0 layers | TwemojiMozilla.subset | 0.1 ±0.0 | 0.1 ±0.0 | 2.60 | 0.1 ±0.0 | 1.27 |
| COLRv0 raster 12px | TwemojiMozilla.subset | 28.1 ±6.7 | 18.3 ±1.9 | 1.53 | — | — |
| COLRv0 raster 24px | TwemojiMozilla.subset | 27.3 ±3.0 | 32.8 ±9.3 | 0.83 | — | — |
| COLRv0 raster 48px | TwemojiMozilla.subset | 46.0 ±5.6 | 61.0 ±5.4 | 0.75 | — | — |
| COLRv0 paint | TwemojiMozilla.subset | 0.6 ±0.1 | — | — | 0.3 ±0.0 | 2.32 |
| color glyph extents | TwemojiMozilla.subset | 8.0 ±0.6 | — | — | 4.3 ±0.7 | 1.84 |
| glyph color format | test_glyphs-glyf_colr_1 | 15.4 ±2.0 | — | — | 6.4 ±0.9 | 2.41 |
| COLRv0 layers | test_glyphs-glyf_colr_1 | 5.1 ±0.8 | 1.0 ±0.1 | 4.98 | 3.4 ±0.4 | 1.48 |
| COLRv0 raster 12px | test_glyphs-glyf_colr_1 | 85.6 ±2.1 | 125.0 ±21.2 | 0.68 | — | — |
| COLRv0 raster 24px | test_glyphs-glyf_colr_1 | 160.3 ±12.6 | 182.1 ±7.1 | 0.88 | — | — |
| COLRv0 raster 48px | test_glyphs-glyf_colr_1 | 320.1 ±29.3 | 399.9 ±10.8 | 0.80 | — | — |
| COLRv1 paint | test_glyphs-glyf_colr_1 | 66.8 ±7.1 | 16.4 ±0.7 | 4.07 | 35.8 ±4.4 | 1.87 |
| COLRv1 recording | test_glyphs-glyf_colr_1 | 76.3 ±13.0 | — | — | — | — |
| render_color raster 32px | test_glyphs-glyf_colr_1 | 5246.1 ±752.4 | — | — | — | — |
| render_color raster 96px | test_glyphs-glyf_colr_1 | 44769.5 ±11455.8 | — | — | — | — |
| color glyph extents | test_glyphs-glyf_colr_1 | 112.1 ±22.4 | — | — | 62.0 ±13.1 | 1.81 |
| glyph color format | noto_handwriting-glyf_colr_1 | 1.8 ±0.3 | — | — | 0.4 ±0.1 | 4.12 |
| COLRv1 paint | noto_handwriting-glyf_colr_1 | 8.7 ±1.8 | 3.3 ±1.2 | 2.66 | 4.2 ±0.7 | 2.09 |
| COLRv1 recording | noto_handwriting-glyf_colr_1 | 9.8 ±1.3 | — | — | — | — |
| render_color raster 32px | noto_handwriting-glyf_colr_1 | 1256.6 ±184.5 | — | — | — | — |
| render_color raster 96px | noto_handwriting-glyf_colr_1 | 10813.0 ±1613.8 | — | — | — | — |
| color glyph extents | noto_handwriting-glyf_colr_1 | 12.2 ±1.3 | — | — | 1.8 ±0.4 | 6.67 |
| glyph color format | NotoColorEmoji.subset | 1.6 ±0.3 | — | — | 0.1 ±0.0 | 23.44 |
| render_color raster 32px | NotoColorEmoji.subset | 1156.8 ±125.8 | — | — | — | — |
| render_color raster 96px | NotoColorEmoji.subset | 1866.9 ±175.1 | — | — | — | — |
| bitmap data 16 ppem | NotoColorEmoji.subset | 1.8 ±0.3 | — | — | 1.2 ±0.3 | 1.54 |
| bitmap data 109 ppem | NotoColorEmoji.subset | 1.6 ±0.3 | — | — | 1.6 ±0.4 | 0.97 |
| bitmap data 136 ppem | NotoColorEmoji.subset | 1.8 ±0.4 | — | — | 1.4 ±0.2 | 1.33 |
| bitmap data 0 ppem | NotoColorEmoji.subset | 1.5 ±0.3 | — | — | 1.1 ±0.2 | 1.37 |
| color glyph extents | NotoColorEmoji.subset | 0.8 ±0.2 | — | — | 0.9 ±0.2 | 0.92 |
| glyph color format | noto_handwriting-sbix | 0.8 ±0.1 | — | — | 0.2 ±0.0 | 5.06 |
| render_color raster 32px | noto_handwriting-sbix | 1421.9 ±335.9 | — | — | — | — |
| render_color raster 96px | noto_handwriting-sbix | 2489.8 ±566.5 | — | — | — | — |
| bitmap data 16 ppem | noto_handwriting-sbix | 2.6 ±0.5 | — | — | 2.5 ±0.7 | 1.04 |
| bitmap data 109 ppem | noto_handwriting-sbix | 2.0 ±0.3 | — | — | 2.8 ±0.3 | 0.73 |
| bitmap data 136 ppem | noto_handwriting-sbix | 2.9 ±0.7 | — | — | 2.7 ±0.5 | 1.06 |
| bitmap data 0 ppem | noto_handwriting-sbix | 3.5 ±0.6 | — | — | 2.4 ±0.4 | 1.47 |
| color glyph extents | noto_handwriting-sbix | 1.5 ±0.2 | — | — | 1.4 ±0.3 | 1.03 |
| glyph color format | chromacheck-svg | 0.2 ±0.1 | — | — | 0.0 ±0.0 | 5.27 |
| SVG documents | chromacheck-svg | 0.1 ±0.0 | — | — | 0.1 ±0.0 | 0.57 |
| color glyph extents | chromacheck-svg | 0.3 ±0.0 | — | — | 0.1 ±0.0 | 2.41 |
| bitmap pixels 16 ppem | EBDT (built, 200 glyphs) | 92.4 ±7.3 | 68.1 ±8.9 | 1.36 | — | — |
| PNG decode | pixel loops | 13654.2 ±619.6 | — | — | — | — |
| PNG decode strikes | pixel loops | 3595.4 ±285.2 | — | — | — | — |
| inflate | pixel loops | 31465.8 ±2984.1 | — | — | — | — |
| WOFF2 decode | pixel loops | 881.1 ±135.2 | — | — | — | — |
| bitmap convert | pixel loops | 285.8 ±21.7 | — | — | — | — |
| bitmap embolden | pixel loops | 330.4 ±23.7 | — | — | — | — |
| cmap | Roboto-Regular | 5264.5 ±1267.8 | 4965.4 ±799.9 | 1.06 | 5349.7 ±554.2 | 0.98 |
| advance | Roboto-Regular | 4.9 ±0.6 | 43.0 ±3.0 | 0.12 | 32.1 ±3.0 | 0.15 |
| v advance | Roboto-Regular | 104.6 ±14.0 | — | — | 171.4 ±18.3 | 0.61 |
| v origin | Roboto-Regular | 480.9 ±29.6 | — | — | 425.4 ±65.5 | 1.13 |
| outline unscaled | Roboto-Regular | 1859.3 ±102.2 | 1853.3 ±192.8 | 1.00 | 1605.6 ±103.7 | 1.16 |
| outline 48px | Roboto-Regular | 1710.3 ±63.5 | 1888.6 ±115.5 | 0.91 | 1676.9 ±119.8 | 1.02 |
| autohint 16px normal | Roboto-Regular | 11590.7 ±782.2 | 12275.0 ±1239.0 | 0.94 | — | — |
| autohint 16px light | Roboto-Regular | 8750.0 ±577.6 | 8061.3 ±660.6 | 1.09 | — | — |
| native hint 16px normal | Roboto-Regular | 5680.0 ±575.4 | — | — | — | — |
| native hint 16px first load | Roboto-Regular | 2.7 ±0.4 | — | — | — | — |
| outlines new | Roboto-Regular | 0.6 ±0.0 | — | — | — | — |
| raster 12px | Roboto-Regular | 5046.0 ±271.2 | 5222.4 ±438.3 | 0.97 | — | — |
| raster 24px | Roboto-Regular | 8016.1 ±947.5 | 7720.4 ±331.0 | 1.04 | — | — |
| raster 48px | Roboto-Regular | 12694.3 ±1822.1 | 13434.1 ±1399.6 | 0.94 | — | — |
| raster 96px | Roboto-Regular | 28285.8 ±3797.1 | 34027.3 ±3241.6 | 0.83 | — | — |
| cmap | Comfortaa-Regular-new | 5273.5 ±677.0 | 3449.1 ±495.4 | 1.53 | 5992.7 ±1760.2 | 0.88 |
| advance | Comfortaa-Regular-new | 1.5 ±0.3 | 15.4 ±2.0 | 0.10 | 11.2 ±1.6 | 0.13 |
| v advance | Comfortaa-Regular-new | 40.7 ±5.3 | — | — | 34.6 ±5.0 | 1.18 |
| v origin | Comfortaa-Regular-new | 184.8 ±19.2 | — | — | 122.3 ±12.2 | 1.51 |
| outline unscaled | Comfortaa-Regular-new | 924.2 ±100.3 | 837.9 ±80.6 | 1.10 | 805.1 ±55.9 | 1.15 |
| outline 48px | Comfortaa-Regular-new | 1008.0 ±217.5 | 997.8 ±186.2 | 1.01 | 692.5 ±151.3 | 1.46 |
| autohint 16px normal | Comfortaa-Regular-new | 5964.0 ±1542.9 | 4330.7 ±528.3 | 1.38 | — | — |
| autohint 16px light | Comfortaa-Regular-new | 3086.9 ±176.7 | 3529.2 ±510.4 | 0.87 | — | — |
| native hint 16px normal | Comfortaa-Regular-new | 22545.1 ±2534.1 | — | — | — | — |
| native hint 16px first load | Comfortaa-Regular-new | 72.2 ±7.4 | — | — | — | — |
| outlines new | Comfortaa-Regular-new | 1.0 ±0.1 | — | — | — | — |
| raster 12px | Comfortaa-Regular-new | 1803.3 ±103.6 | 1839.0 ±215.1 | 0.98 | — | — |
| raster 24px | Comfortaa-Regular-new | 2420.4 ±89.9 | 2549.8 ±209.5 | 0.95 | — | — |
| raster 48px | Comfortaa-Regular-new | 3859.2 ±164.6 | 4216.6 ±272.8 | 0.92 | — | — |
| raster 96px | Comfortaa-Regular-new | 7048.7 ±274.2 | 7334.4 ±228.1 | 0.96 | — | — |
| cmap | NotoNastaliqUrdu-Regular | 3616.1 ±194.3 | 3293.4 ±65.1 | 1.10 | 4003.5 ±85.3 | 0.90 |
| advance | NotoNastaliqUrdu-Regular | 1.4 ±0.2 | 14.8 ±1.4 | 0.10 | 13.4 ±1.6 | 0.11 |
| v advance | NotoNastaliqUrdu-Regular | 47.8 ±8.6 | — | — | 70.0 ±19.6 | 0.68 |
| v origin | NotoNastaliqUrdu-Regular | 184.8 ±14.6 | — | — | 147.5 ±32.2 | 1.25 |
| outline unscaled | NotoNastaliqUrdu-Regular | 1124.7 ±189.8 | 846.4 ±114.3 | 1.33 | 1143.3 ±104.1 | 0.98 |
| outline 48px | NotoNastaliqUrdu-Regular | 1098.9 ±191.9 | 1290.5 ±315.9 | 0.85 | 958.2 ±137.6 | 1.15 |
| autohint 16px normal | NotoNastaliqUrdu-Regular | 5651.6 ±646.2 | 5554.5 ±1018.2 | 1.02 | — | — |
| autohint 16px light | NotoNastaliqUrdu-Regular | 7909.8 ±2256.5 | 6834.8 ±1127.9 | 1.16 | — | — |
| native hint 16px normal | NotoNastaliqUrdu-Regular | 2905.6 ±486.1 | — | — | — | — |
| native hint 16px first load | NotoNastaliqUrdu-Regular | 1.4 ±0.2 | — | — | — | — |
| outlines new | NotoNastaliqUrdu-Regular | 0.9 ±0.0 | — | — | — | — |
| raster 12px | NotoNastaliqUrdu-Regular | 2759.1 ±196.0 | 2482.1 ±163.1 | 1.11 | — | — |
| raster 24px | NotoNastaliqUrdu-Regular | 3483.5 ±85.2 | 3976.7 ±281.8 | 0.88 | — | — |
| raster 48px | NotoNastaliqUrdu-Regular | 5889.5 ±428.4 | 6418.9 ±393.7 | 0.92 | — | — |
| raster 96px | NotoNastaliqUrdu-Regular | 13102.4 ±1875.6 | 12703.2 ±1293.2 | 1.03 | — | — |
| cmap | RobotoFlex-Variable | 4327.3 ±323.6 | 4248.0 ±449.8 | 1.02 | 5121.8 ±346.9 | 0.84 |
| advance | RobotoFlex-Variable | 1.2 ±0.1 | 13.5 ±1.4 | 0.09 | 9.9 ±0.4 | 0.12 |
| v advance | RobotoFlex-Variable | 33.3 ±8.0 | — | — | 33.6 ±3.3 | 0.99 |
| v origin | RobotoFlex-Variable | 158.8 ±15.8 | — | — | 129.4 ±27.7 | 1.23 |
| outline unscaled | RobotoFlex-Variable | 373.8 ±7.8 | 399.1 ±43.9 | 0.94 | 372.4 ±12.0 | 1.00 |
| outline 48px | RobotoFlex-Variable | 434.4 ±35.0 | 487.9 ±77.0 | 0.89 | 347.7 ±4.5 | 1.25 |
| autohint 16px normal | RobotoFlex-Variable | 3088.5 ±162.7 | 3303.1 ±392.3 | 0.94 | — | — |
| autohint 16px light | RobotoFlex-Variable | 2804.3 ±142.9 | 2244.4 ±285.0 | 1.25 | — | — |
| native hint 16px normal | RobotoFlex-Variable | 1662.3 ±86.6 | — | — | — | — |
| native hint 16px first load | RobotoFlex-Variable | 9.1 ±0.7 | — | — | — | — |
| outlines new | RobotoFlex-Variable | 6.4 ±0.6 | — | — | — | — |
| raster 12px | RobotoFlex-Variable | 4183.0 ±224.1 | 4259.3 ±353.6 | 0.98 | — | — |
| raster 24px | RobotoFlex-Variable | 7709.2 ±594.6 | 8721.6 ±670.7 | 0.88 | — | — |
| raster 48px | RobotoFlex-Variable | 13967.9 ±1227.7 | 23683.5 ±1389.7 | 0.59 | — | — |
| raster 96px | RobotoFlex-Variable | 34148.1 ±3486.2 | 70826.8 ±2922.1 | 0.48 | — | — |
| cmap | SourceSerifVariable-Roman | 4138.7 ±193.9 | 4300.9 ±555.3 | 0.96 | 5211.2 ±367.9 | 0.79 |
| advance | SourceSerifVariable-Roman | 1.7 ±0.1 | 20.0 ±2.3 | 0.08 | 14.2 ±1.4 | 0.12 |
| v advance | SourceSerifVariable-Roman | 31.6 ±0.5 | — | — | 60.7 ±3.1 | 0.52 |
| v origin | SourceSerifVariable-Roman | 169.7 ±2.1 | — | — | 135.6 ±2.2 | 1.25 |
| outline unscaled | SourceSerifVariable-Roman | 798.7 ±7.2 | 735.6 ±6.2 | 1.09 | 745.5 ±7.2 | 1.07 |
| outline 48px | SourceSerifVariable-Roman | 894.1 ±28.6 | 918.6 ±6.2 | 0.97 | 777.6 ±10.9 | 1.15 |
| autohint 16px normal | SourceSerifVariable-Roman | 8153.7 ±711.1 | 6130.8 ±432.9 | 1.33 | — | — |
| autohint 16px light | SourceSerifVariable-Roman | 8969.4 ±833.3 | 5908.0 ±598.1 | 1.52 | — | — |
| native hint 16px normal | SourceSerifVariable-Roman | 4071.4 ±443.5 | — | — | — | — |
| native hint 16px first load | SourceSerifVariable-Roman | 5.7 ±1.2 | — | — | — | — |
| outlines new | SourceSerifVariable-Roman | 2.2 ±0.4 | — | — | — | — |
| raster 12px | SourceSerifVariable-Roman | 2760.1 ±189.5 | 3162.8 ±434.5 | 0.87 | — | — |
| raster 24px | SourceSerifVariable-Roman | 3562.0 ±82.5 | 3760.7 ±51.1 | 0.95 | — | — |
| raster 48px | SourceSerifVariable-Roman | 6379.4 ±699.4 | 7563.3 ±1269.3 | 0.84 | — | — |
| raster 96px | SourceSerifVariable-Roman | 10015.9 ±401.7 | 13543.2 ±1964.5 | 0.74 | — | — |
| HVAR item delta cached | RobotoFlex-Variable.ttf | 85.8 ±3.0 | — | — | — | — |
| HVAR item delta copied font | RobotoFlex-Variable.ttf | 622.9 ±34.0 | — | — | — | — |
| HVAR item delta different font | RobotoFlex-Variable.ttf | 590.9 ±31.7 | — | — | — | — |
| HVAR item delta cached | SourceSerifVariable-Roman.ttf | 42.1 ±0.8 | — | — | — | — |
| HVAR item delta copied font | SourceSerifVariable-Roman.ttf | 89.8 ±2.0 | — | — | — | — |
| HVAR item delta different font | SourceSerifVariable-Roman.ttf | 87.5 ±1.5 | — | — | — | — |
| MVAR item delta static default | SourceSerifVariable-Roman.ttf | 0.0 ±0.0 | — | — | — | — |
| HVAR item delta cached | AdobeVFPrototype.otf | 10.4 ±0.1 | — | — | — | — |
| HVAR item delta copied font | AdobeVFPrototype.otf | 22.2 ±0.3 | — | — | — | — |
| HVAR item delta different font | AdobeVFPrototype.otf | 23.0 ±1.0 | — | — | — | — |
| MVAR item delta static default | AdobeVFPrototype.otf | 0.1 ±0.0 | — | — | — | — |
| shaping en-thelittleprince.txt | Roboto-Regular | 20330.8 ±240.9 | — | — | 5663.5 ±69.8 | 3.59 |
| first shaping en-thelittleprince.txt | Roboto-Regular | 70.9 ±6.8 | — | — | 58.8 ±3.7 | 1.21 |
| shaping en-words.txt | Roboto-Regular | 28132.6 ±486.4 | — | — | 8818.6 ±900.3 | 3.19 |
| first shaping en-words.txt | Roboto-Regular | 54.3 ±8.6 | — | — | 49.9 ±0.7 | 1.09 |
| shaping react-dom.txt | SourceSerifVariable-Roman | 198550.5 ±10789.0 | — | — | 79592.1 ±7198.2 | 2.49 |
| first shaping react-dom.txt | SourceSerifVariable-Roman | 24.7 ±1.0 | — | — | 21.3 ±2.5 | 1.16 |
| shaping hi-words.txt | NotoSansDevanagari-Regular | 51018.3 ±5344.0 | — | — | 22001.0 ±1035.6 | 2.32 |
| first shaping hi-words.txt | NotoSansDevanagari-Regular | 43.8 ±0.4 | — | — | 44.9 ±0.8 | 0.98 |
| shaping fa-thelittleprince.txt | Amiri-Regular | 69480.2 ±1112.3 | — | — | 50604.3 ±4297.3 | 1.37 |
| first shaping fa-thelittleprince.txt | Amiri-Regular | 107.9 ±1.8 | — | — | 41.8 ±0.7 | 2.58 |
| shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 272498.7 ±17620.3 | — | — | 74844.5 ±4107.6 | 3.64 |
| first shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 175.4 ±3.3 | — | — | 2327.2 ±189.4 | 0.08 |
| shaping fa-words.txt | NotoNastaliqUrdu-Regular | 360784.3 ±30092.6 | — | — | 92782.1 ±9294.3 | 3.89 |
| first shaping fa-words.txt | NotoNastaliqUrdu-Regular | 199.7 ±12.1 | — | — | 2580.4 ±258.0 | 0.08 |
| shaping fa-thelittleprince.txt | Gulzar-Regular | 3842501.5 ±254400.4 | — | — | 990428.3 ±82924.3 | 3.88 |
| first shaping fa-thelittleprince.txt | Gulzar-Regular | 1354.8 ±1.3 | — | — | 1466.1 ±9.4 | 0.92 |
| shaping fa-words.txt | Gulzar-Regular | 3139960.1 ±326660.5 | — | — | 635370.2 ±29118.6 | 4.94 |
| first shaping fa-words.txt | Gulzar-Regular | 1070.4 ±25.9 | — | — | 1441.7 ±45.4 | 0.74 |
| shaping duployan.txt | NotoSansDuployan-Regular | 4653878.8 ±71740.3 | — | — | 2094465.9 ±140095.1 | 2.22 |
| first shaping duployan.txt | NotoSansDuployan-Regular | 16923.9 ±452.6 | — | — | 6990.7 ±228.6 | 2.42 |
| shaping ja-runs.txt | Mplus1p-Regular | 25797.8 ±558.4 | — | — | 15215.4 ±138.3 | 1.70 |
| first shaping ja-runs.txt | Mplus1p-Regular | 18.6 ±1.5 | — | — | 15.2 ±0.6 | 1.22 |
| shaping ja-runs.txt TTB | Mplus1p-Regular | 36000.9 ±1863.1 | — | — | 25289.0 ±1994.4 | 1.42 |
| first shaping ja-runs.txt TTB | Mplus1p-Regular | 14.2 ±0.2 | — | — | 8.3 ±0.1 | 1.71 |
| shaping role-default-und | extra/arabic | 1.6 ±0.0 | — | — | 1.0 ±0.0 | 1.53 |
| first shaping role-default-und | extra/arabic | 29.3 ±0.8 | — | — | 18.8 ±0.5 | 1.56 |
| shaping role-default-und | extra/devanagari | 2.1 ±0.0 | — | — | 1.2 ±0.0 | 1.71 |
| first shaping role-default-und | extra/devanagari | 91.3 ±0.3 | — | — | 878.5 ±4.3 | 0.10 |
| shaping role-default-und | extra/khmer | 1.1 ±0.0 | — | — | 0.6 ±0.0 | 1.64 |
| first shaping role-default-und | extra/khmer | 37.7 ±0.7 | — | — | 21.9 ±0.4 | 1.72 |
| shaping role-default-und | extra/myanmar | 3.0 ±0.0 | — | — | 1.1 ±0.0 | 2.58 |
| first shaping role-default-und | extra/myanmar | 99.1 ±0.8 | — | — | 51.4 ±0.9 | 1.93 |
| shaping role-default-und | extra/balinese | 9.8 ±0.4 | — | — | 5.4 ±0.1 | 1.82 |
| first shaping role-default-und | extra/balinese | 138.6 ±2.4 | — | — | 48.7 ±2.1 | 2.84 |
| shaping role-default-und | extra/hebrew | 1.5 ±0.0 | — | — | 0.9 ±0.0 | 1.67 |
| first shaping role-default-und | extra/hebrew | 11.5 ±0.1 | — | — | 9.8 ±0.2 | 1.18 |
| shaping role-default-und | extra/source-serif | 1.1 ±0.0 | — | — | 0.5 ±0.0 | 2.34 |
| first shaping role-default-und | extra/source-serif | 37.8 ±0.5 | — | — | 20.9 ±0.2 | 1.80 |
| shaping role-default-und TTB | extra/source-han | 0.5 ±0.0 | — | — | 0.3 ±0.0 | 1.77 |
| first shaping role-default-und TTB | extra/source-han | 65.9 ±0.8 | — | — | 27.5 ±2.1 | 2.39 |
| shaping role-default-und | extra/amstelvar | 0.6 ±0.0 | — | — | 0.4 ±0.0 | 1.71 |
| first shaping role-default-und | extra/amstelvar | 3.4 ±0.1 | — | — | 10.8 ±0.1 | 0.32 |
| shaping react-dom.txt wght=500 | SourceSerifVariable-Roman | 236585.9 ±3663.8 | — | — | 85575.1 ±1514.1 | 2.76 |
| subset (42 glyphs, retain-gids) | Roboto-Regular | 275.4 ±11.5 | — | — | 122.8 ±1.6 | 2.24 |
| subset (2322 characters) | Roboto-Regular | 379.7 ±6.8 | — | — | 140.4 ±1.7 | 2.71 |
| subset prepared (42 glyphs, retain-gids) | Roboto-Regular | 150.3 ±4.2 | — | — | 94.5 ±1.3 | 1.59 |
| subset prepared (2322 characters) | Roboto-Regular | 274.1 ±2.6 | — | — | 114.3 ±5.8 | 2.40 |
| preprocess | Roboto-Regular | 224.6 ±3.7 | — | — | 669.2 ±3.6 | 0.34 |
| subset (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 25339.0 ±513.1 | — | — | 15411.3 ±635.8 | 1.64 |
| subset (2322 characters) | SourceHanSans-Regular_subset | 23905.9 ±494.1 | — | — | 14741.3 ±232.4 | 1.62 |
| subset prepared (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 6748.3 ±404.6 | — | — | 6537.2 ±311.1 | 1.03 |
| subset prepared (2322 characters) | SourceHanSans-Regular_subset | 6938.8 ±556.1 | — | — | 6103.0 ±188.9 | 1.14 |
| preprocess | SourceHanSans-Regular_subset | 62809.3 ±3471.4 | — | — | 53011.3 ±3324.3 | 1.18 |
| subset (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 103.7 ±9.5 | — | — | 154.6 ±15.3 | 0.67 |
| subset (2322 characters) | NotoNastaliqUrdu-Bold | 201.1 ±4.9 | — | — | 147.2 ±4.5 | 1.37 |
| subset prepared (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 75.4 ±4.9 | — | — | 63.5 ±2.7 | 1.19 |
| subset prepared (2322 characters) | NotoNastaliqUrdu-Bold | 193.0 ±11.6 | — | — | 76.6 ±3.0 | 2.52 |
| preprocess | NotoNastaliqUrdu-Bold | 67.2 ±6.0 | — | — | 15401.5 ±1117.5 | 0.00 |
| subset unicode range 10 | Roboto-Regular.ttf | 56.3 ±0.9 | — | — | 41.1 ±3.2 | 1.37 |
| subset unicode range 10, retain-gids | Roboto-Regular.ttf | 57.7 ±2.3 | — | — | 37.2 ±0.8 | 1.55 |
| subset unicode range 64 | Roboto-Regular.ttf | 149.1 ±1.3 | — | — | 104.2 ±3.7 | 1.43 |
| subset unicode range 64, retain-gids | Roboto-Regular.ttf | 167.7 ±4.8 | — | — | 100.7 ±2.0 | 1.67 |
| subset unicode range 512 | Roboto-Regular.ttf | 895.7 ±16.3 | — | — | 464.5 ±9.9 | 1.93 |
| subset unicode range 512, retain-gids | Roboto-Regular.ttf | 910.1 ±12.2 | — | — | 477.1 ±14.5 | 1.91 |
| subset unicode range 1000 | Roboto-Regular.ttf | 1312.4 ±19.5 | — | — | 650.5 ±18.7 | 2.02 |
| subset unicode range 1000, retain-gids | Roboto-Regular.ttf | 1482.9 ±70.9 | — | — | 654.8 ±39.7 | 2.26 |
| subset unicode range 10 | Amiri-Regular.ttf | 143.8 ±4.2 | — | — | 69.8 ±2.4 | 2.06 |
| subset unicode range 10, retain-gids | Amiri-Regular.ttf | 143.2 ±7.5 | — | — | 70.5 ±2.0 | 2.03 |
| subset unicode range 64 | Amiri-Regular.ttf | 293.8 ±15.0 | — | — | 154.6 ±8.5 | 1.90 |
| subset unicode range 64, retain-gids | Amiri-Regular.ttf | 351.2 ±7.0 | — | — | 201.3 ±2.0 | 1.74 |
| subset unicode range 512 | Amiri-Regular.ttf | 4538.8 ±194.1 | — | — | 3425.9 ±166.9 | 1.32 |
| subset unicode range 512, retain-gids | Amiri-Regular.ttf | 4250.8 ±54.3 | — | — | 3019.0 ±22.4 | 1.41 |
| subset unicode range 4096 | Amiri-Regular.ttf | 7176.0 ±45.5 | — | — | 4992.4 ±53.5 | 1.44 |
| subset unicode range 4096, retain-gids | Amiri-Regular.ttf | 7284.3 ±157.5 | — | — | 5008.8 ±46.4 | 1.45 |
| subset unicode range 10 | NotoNastaliqUrdu-Regular.ttf | 66.8 ±3.4 | — | — | 57.0 ±1.7 | 1.17 |
| subset unicode range 10, retain-gids | NotoNastaliqUrdu-Regular.ttf | 72.9 ±1.8 | — | — | 66.5 ±1.8 | 1.10 |
| subset unicode range 64 | NotoNastaliqUrdu-Regular.ttf | 18524.8 ±690.1 | — | — | 2188.1 ±85.8 | 8.47 |
| subset unicode range 64, retain-gids | NotoNastaliqUrdu-Regular.ttf | 19422.7 ±1336.8 | — | — | 2476.9 ±139.7 | 7.84 |
| subset unicode range 512 | NotoNastaliqUrdu-Regular.ttf | 77743.4 ±4232.5 | — | — | 38707.7 ±1280.0 | 2.01 |
| subset unicode range 512, retain-gids | NotoNastaliqUrdu-Regular.ttf | 76731.3 ±3334.0 | — | — | 33619.7 ±977.3 | 2.28 |
| subset unicode range 1400 | NotoNastaliqUrdu-Regular.ttf | 77911.4 ±5327.6 | — | — | 35385.8 ±2712.5 | 2.20 |
| subset unicode range 1400, retain-gids | NotoNastaliqUrdu-Regular.ttf | 74626.3 ±2433.3 | — | — | 40047.0 ±4047.1 | 1.86 |
| subset unicode range 10 | NotoSansDevanagari-Regular.ttf | 63.5 ±0.6 | — | — | 52.9 ±0.9 | 1.20 |
| subset unicode range 10, retain-gids | NotoSansDevanagari-Regular.ttf | 74.5 ±2.0 | — | — | 60.1 ±0.7 | 1.24 |
| subset unicode range 64 | NotoSansDevanagari-Regular.ttf | 181.1 ±9.3 | — | — | 120.4 ±1.1 | 1.50 |
| subset unicode range 64, retain-gids | NotoSansDevanagari-Regular.ttf | 193.5 ±7.2 | — | — | 135.1 ±7.6 | 1.43 |
| subset unicode range 512 | NotoSansDevanagari-Regular.ttf | 4352.5 ±173.9 | — | — | 1763.3 ±36.8 | 2.47 |
| subset unicode range 512, retain-gids | NotoSansDevanagari-Regular.ttf | 4129.8 ±170.3 | — | — | 2043.4 ±86.3 | 2.02 |
| subset unicode range 1000 | NotoSansDevanagari-Regular.ttf | 3563.5 ±95.5 | — | — | 1750.1 ±66.0 | 2.04 |
| subset unicode range 1000, retain-gids | NotoSansDevanagari-Regular.ttf | 3971.8 ±159.7 | — | — | 1824.2 ±84.1 | 2.18 |
| subset unicode range 10 | Mplus1p-Regular.ttf | 55.6 ±1.0 | — | — | 37.8 ±1.0 | 1.47 |
| subset unicode range 10, retain-gids | Mplus1p-Regular.ttf | 60.0 ±4.2 | — | — | 36.0 ±0.6 | 1.66 |
| subset unicode range 64 | Mplus1p-Regular.ttf | 158.5 ±7.9 | — | — | 88.5 ±6.0 | 1.79 |
| subset unicode range 64, retain-gids | Mplus1p-Regular.ttf | 157.5 ±6.7 | — | — | 105.6 ±9.2 | 1.49 |
| subset unicode range 512 | Mplus1p-Regular.ttf | 574.3 ±20.0 | — | — | 283.0 ±14.0 | 2.03 |
| subset unicode range 512, retain-gids | Mplus1p-Regular.ttf | 770.2 ±18.7 | — | — | 422.4 ±17.3 | 1.82 |
| subset unicode range 4096 | Mplus1p-Regular.ttf | 4421.9 ±96.9 | — | — | 2231.3 ±107.0 | 1.98 |
| subset unicode range 4096, retain-gids | Mplus1p-Regular.ttf | 4319.1 ±109.2 | — | — | 2047.7 ±100.1 | 2.11 |
| subset unicode range 10000 | Mplus1p-Regular.ttf | 9220.7 ±169.8 | — | — | 4613.8 ±86.3 | 2.00 |
| subset unicode range 10000, retain-gids | Mplus1p-Regular.ttf | 10762.3 ±164.5 | — | — | 4600.9 ±136.3 | 2.34 |
| subset unicode range 10 | SourceHanSans-Regular_subset.otf | 162.8 ±17.6 | — | — | 72.3 ±11.2 | 2.25 |
| subset unicode range 10, retain-gids | SourceHanSans-Regular_subset.otf | 535.6 ±42.8 | — | — | 317.2 ±15.4 | 1.69 |
| subset unicode range 64 | SourceHanSans-Regular_subset.otf | 221.4 ±10.9 | — | — | 119.6 ±17.0 | 1.85 |
| subset unicode range 64, retain-gids | SourceHanSans-Regular_subset.otf | 550.7 ±24.2 | — | — | 357.5 ±14.8 | 1.54 |
| subset unicode range 512 | SourceHanSans-Regular_subset.otf | 968.8 ±48.6 | — | — | 823.2 ±21.4 | 1.18 |
| subset unicode range 512, retain-gids | SourceHanSans-Regular_subset.otf | 1430.9 ±39.2 | — | — | 1065.4 ±31.4 | 1.34 |
| subset unicode range 4096 | SourceHanSans-Regular_subset.otf | 11503.1 ±243.3 | — | — | 10574.1 ±180.5 | 1.09 |
| subset unicode range 4096, retain-gids | SourceHanSans-Regular_subset.otf | 12518.3 ±377.9 | — | — | 11800.0 ±457.3 | 1.06 |
| subset unicode range 10000 | SourceHanSans-Regular_subset.otf | 16836.9 ±986.1 | — | — | 14558.6 ±274.7 | 1.16 |
| subset unicode range 10000, retain-gids | SourceHanSans-Regular_subset.otf | 15710.4 ±795.9 | — | — | 14075.1 ±746.5 | 1.12 |
| subset unicode range 10 | SourceSansPro-Regular.otf | 108.9 ±7.1 | — | — | 63.7 ±4.9 | 1.71 |
| subset unicode range 10, retain-gids | SourceSansPro-Regular.otf | 388.1 ±52.3 | — | — | 167.8 ±15.4 | 2.31 |
| subset unicode range 64 | SourceSansPro-Regular.otf | 229.1 ±10.1 | — | — | 157.5 ±14.0 | 1.45 |
| subset unicode range 64, retain-gids | SourceSansPro-Regular.otf | 477.6 ±11.1 | — | — | 234.8 ±9.7 | 2.03 |
| subset unicode range 512 | SourceSansPro-Regular.otf | 1121.8 ±75.4 | — | — | 623.5 ±21.2 | 1.80 |
| subset unicode range 512, retain-gids | SourceSansPro-Regular.otf | 1454.2 ±76.6 | — | — | 811.7 ±55.5 | 1.79 |
| subset unicode range 2000 | SourceSansPro-Regular.otf | 2551.9 ±115.1 | — | — | 1629.1 ±50.5 | 1.57 |
| subset unicode range 2000, retain-gids | SourceSansPro-Regular.otf | 2374.3 ±62.8 | — | — | 1657.1 ±43.0 | 1.43 |

## wasm

| 項目 | フォント | sofel (µs) | FreeType (µs) | sofel ÷ FreeType | HarfBuzz (µs) | sofel ÷ HarfBuzz |
|---|---|---:|---:|---:|---:|---:|
| location wght=500 | RobotoFlex-Variable | 22.2 ±0.6 | 0.0 ±0.0 | 747.20 | 0.3 ±0.0 | 86.19 |
| box wght=500 | RobotoFlex-Variable | 5700.6 ±541.9 | — | — | 2897.7 ±352.7 | 1.97 |
| location with reference queries wght=499/500 | RobotoFlex-Variable | 24.2 ±2.0 | 2.2 ±0.1 | 11.05 | 2.6 ±0.1 | 9.25 |
| advance wght=500 | RobotoFlex-Variable | 172.0 ±7.9 | 123.6 ±10.4 | 1.39 | 125.3 ±13.4 | 1.37 |
| outline unscaled wght=500 | RobotoFlex-Variable | 5323.5 ±130.8 | 1730.7 ±26.0 | 3.08 | 1725.2 ±48.5 | 3.09 |
| outline 48px wght=500 | RobotoFlex-Variable | 5802.0 ±256.8 | 1921.5 ±46.0 | 3.02 | 1662.7 ±51.8 | 3.49 |
| raster 24px wght=500 | RobotoFlex-Variable | 13193.0 ±287.8 | 11224.7 ±318.8 | 1.18 | — | — |
| location wght=500 | SourceSerifVariable-Roman | 1.2 ±0.0 | 0.0 ±0.0 | 75.58 | 0.1 ±0.0 | 13.33 |
| box wght=500 | SourceSerifVariable-Roman | 4061.0 ±152.6 | — | — | 1349.3 ±16.9 | 3.01 |
| location with reference queries wght=499/500 | SourceSerifVariable-Roman | 1.4 ±0.1 | 0.9 ±0.0 | 1.47 | 1.5 ±0.1 | 0.94 |
| advance wght=500 | SourceSerifVariable-Roman | 112.9 ±4.2 | 100.8 ±2.3 | 1.12 | 100.3 ±5.8 | 1.13 |
| outline unscaled wght=500 | SourceSerifVariable-Roman | 4552.6 ±162.9 | 2754.1 ±173.0 | 1.65 | 2064.0 ±96.3 | 2.21 |
| outline 48px wght=500 | SourceSerifVariable-Roman | 4841.9 ±350.8 | 2608.5 ±58.8 | 1.86 | 1851.1 ±129.3 | 2.62 |
| raster 24px wght=500 | SourceSerifVariable-Roman | 8948.1 ±481.8 | 6394.1 ±324.4 | 1.40 | — | — |
| location wght=500 | AdobeVFPrototype | 22.2 ±0.2 | 0.0 ±0.0 | 945.02 | 0.1 ±0.0 | 231.90 |
| box wght=500 | AdobeVFPrototype | 1804.9 ±24.4 | — | — | 2205.2 ±27.1 | 0.82 |
| location with reference queries wght=499/500 | AdobeVFPrototype | 21.3 ±2.2 | 7.8 ±0.2 | 2.72 | 6.3 ±0.2 | 3.38 |
| advance wght=500 | AdobeVFPrototype | 26.1 ±1.0 | 20.6 ±0.8 | 1.26 | 14.7 ±0.4 | 1.77 |
| outline unscaled wght=500 | AdobeVFPrototype | 6220.7 ±47.0 | 2269.2 ±306.4 | 2.74 | 2124.8 ±103.4 | 2.93 |
| outline 48px wght=500 | AdobeVFPrototype | 6270.8 ±67.8 | 2197.2 ±50.6 | 2.85 | 2026.1 ±24.9 | 3.10 |
| raster 24px wght=500 | AdobeVFPrototype | 7174.4 ±87.4 | 2769.2 ±23.3 | 2.59 | — | — |
| Unicode properties (1682970 characters) | perf/texts | 17082.5 ±226.0 | — | — | 31372.6 ±672.4 | 0.54 |
| cmap | extra/arabic | 0.2 ±0.0 | 0.4 ±0.0 | 0.66 | 0.5 ±0.0 | 0.53 |
| advance | extra/arabic | 0.3 ±0.0 | 5.5 ±0.1 | 0.05 | 2.9 ±0.0 | 0.10 |
| outline unscaled sampled | extra/arabic | 80.8 ±0.7 | 78.2 ±1.0 | 1.03 | — | — |
| cmap | extra/devanagari | 0.2 ±0.0 | 0.3 ±0.0 | 0.78 | 0.4 ±0.0 | 0.55 |
| advance | extra/devanagari | 0.3 ±0.0 | 5.3 ±0.1 | 0.06 | 3.1 ±0.1 | 0.10 |
| outline unscaled sampled | extra/devanagari | 101.0 ±2.1 | 94.4 ±1.4 | 1.07 | — | — |
| cmap | extra/khmer | 0.2 ±0.0 | 0.3 ±0.0 | 0.75 | 0.3 ±0.0 | 0.76 |
| advance | extra/khmer | 0.3 ±0.0 | 5.4 ±0.0 | 0.06 | 3.1 ±0.0 | 0.10 |
| outline unscaled sampled | extra/khmer | 90.4 ±0.6 | 84.4 ±0.7 | 1.07 | — | — |
| cmap | extra/myanmar | 0.2 ±0.0 | 0.3 ±0.0 | 0.74 | 0.3 ±0.0 | 0.73 |
| advance | extra/myanmar | 0.3 ±0.0 | 5.1 ±0.1 | 0.06 | 2.9 ±0.1 | 0.10 |
| outline unscaled sampled | extra/myanmar | 102.2 ±1.4 | 93.1 ±0.9 | 1.10 | — | — |
| cmap | extra/balinese | 0.2 ±0.0 | 0.3 ±0.0 | 0.74 | 0.3 ±0.0 | 0.72 |
| advance | extra/balinese | 0.3 ±0.0 | 5.2 ±0.1 | 0.05 | 2.8 ±0.0 | 0.10 |
| outline unscaled sampled | extra/balinese | 139.8 ±1.7 | 124.8 ±8.2 | 1.12 | — | — |
| cmap | extra/hebrew | 0.2 ±0.0 | 0.3 ±0.0 | 0.70 | 0.3 ±0.0 | 0.71 |
| advance | extra/hebrew | 0.3 ±0.0 | 5.2 ±0.2 | 0.06 | 3.0 ±0.0 | 0.10 |
| outline unscaled sampled | extra/hebrew | 56.1 ±0.7 | 59.6 ±1.3 | 0.94 | — | — |
| cmap | extra/source-serif | 0.2 ±0.0 | 0.4 ±0.0 | 0.70 | 0.4 ±0.0 | 0.57 |
| advance | extra/source-serif | 0.3 ±0.0 | 5.1 ±0.0 | 0.06 | 2.9 ±0.0 | 0.10 |
| outline unscaled sampled | extra/source-serif | 4379.9 ±115.9 | 1308.4 ±20.5 | 3.35 | — | — |
| cmap | extra/stix-math | 0.3 ±0.0 | 0.4 ±0.0 | 0.70 | 0.5 ±0.0 | 0.57 |
| advance | extra/stix-math | 0.3 ±0.0 | 5.1 ±0.0 | 0.06 | 2.9 ±0.0 | 0.10 |
| outline unscaled sampled | extra/stix-math | 493.2 ±6.6 | 485.2 ±4.0 | 1.02 | — | — |
| MATH constants | extra/stix-math | 0.3 ±0.0 | — | — | 0.9 ±0.0 | 0.31 |
| cmap | extra/source-han | 0.3 ±0.0 | 0.4 ±0.0 | 0.76 | 0.5 ±0.0 | 0.69 |
| advance | extra/source-han | 0.3 ±0.0 | 5.0 ±0.1 | 0.06 | 2.8 ±0.0 | 0.10 |
| outline unscaled sampled | extra/source-han | 442.5 ±6.1 | 292.1 ±2.2 | 1.51 | — | — |
| vertical advance | extra/source-han | 1.1 ±0.0 | — | — | 3.2 ±0.1 | 0.33 |
| cmap | extra/amstelvar | 0.2 ±0.0 | 0.3 ±0.0 | 0.70 | 0.3 ±0.0 | 0.65 |
| advance | extra/amstelvar | 0.3 ±0.0 | 5.3 ±0.1 | 0.06 | 3.0 ±0.0 | 0.10 |
| outline unscaled sampled | extra/amstelvar | 104.1 ±3.3 | 113.0 ±2.2 | 0.92 | — | — |
| cmap | extra/color-cff | 0.2 ±0.0 | 0.2 ±0.0 | 0.69 | 0.2 ±0.0 | 0.66 |
| advance | extra/color-cff | 0.1 ±0.0 | 1.3 ±0.1 | 0.05 | 0.7 ±0.0 | 0.10 |
| outline unscaled sampled | extra/color-cff | 17.9 ±0.1 | 13.9 ±0.0 | 1.28 | — | — |
| cmap | extra/color-sbix | 0.1 ±0.0 | 0.2 ±0.0 | 0.73 | 0.2 ±0.0 | 0.65 |
| advance | extra/color-sbix | 0.1 ±0.0 | 1.2 ±0.0 | 0.05 | 0.6 ±0.0 | 0.10 |
| outline unscaled sampled | extra/color-sbix | 2.0 ±0.0 | 2.7 ±0.0 | 0.74 | — | — |
| cmap | extra/color-svg | 0.1 ±0.0 | 0.2 ±0.0 | 0.73 | 0.2 ±0.0 | 0.65 |
| advance | extra/color-svg | 0.1 ±0.0 | 1.2 ±0.0 | 0.06 | 0.6 ±0.0 | 0.11 |
| outline unscaled sampled | extra/color-svg | 2.0 ±0.0 | 2.8 ±0.0 | 0.73 | — | — |
| outline unscaled | SourceSansPro-Regular | 8732.6 ±1548.3 | 5444.5 ±17.2 | 1.60 | 2969.0 ±13.2 | 2.94 |
| outline 48px | SourceSansPro-Regular | 6776.9 ±6.5 | 5516.6 ±132.8 | 1.23 | 2833.9 ±6.7 | 2.39 |
| autohint 16px normal | SourceSansPro-Regular | 13867.9 ±78.7 | 10711.7 ±53.0 | 1.29 | — | — |
| autohint 16px light | SourceSansPro-Regular | 12636.0 ±187.6 | 10411.7 ±205.0 | 1.21 | — | — |
| outlines new | SourceSansPro-Regular | 11.1 ±0.0 | — | — | — | — |
| raster 12px | SourceSansPro-Regular | 9437.3 ±9.0 | 7421.6 ±12.7 | 1.27 | — | — |
| raster 24px | SourceSansPro-Regular | 11433.1 ±120.4 | 8535.5 ±45.7 | 1.34 | — | — |
| raster 48px | SourceSansPro-Regular | 14641.7 ±153.6 | 12885.9 ±252.7 | 1.14 | — | — |
| raster 96px | SourceSansPro-Regular | 21683.4 ±948.0 | 17182.0 ±56.8 | 1.26 | — | — |
| open (FreeType) | SourceSansPro-Regular | 10.9 ±0.1 | 32.7 ±0.1 | 0.33 | — | — |
| glyph extents | SourceSansPro-Regular | 2228.1 ±35.6 | — | — | 2782.7 ±37.5 | 0.80 |
| open (HarfBuzz) | SourceSansPro-Regular | 2.1 ±0.0 | — | — | 3.0 ±0.0 | 0.70 |
| glyph names | SourceSansPro-Regular | 51.8 ±0.2 | — | — | 229.3 ±0.8 | 0.23 |
| glyph from name | SourceSansPro-Regular | 1602.9 ±48.9 | — | — | 421.7 ±0.6 | 3.80 |
| outline unscaled | NotoSerifMyanmar-Regular | 3690.2 ±131.4 | 2743.7 ±66.7 | 1.34 | 1876.4 ±63.5 | 1.97 |
| outline 48px | NotoSerifMyanmar-Regular | 3827.2 ±124.8 | 2742.1 ±16.6 | 1.40 | 1872.6 ±52.5 | 2.04 |
| autohint 16px normal | NotoSerifMyanmar-Regular | 7772.1 ±36.8 | 6721.7 ±159.8 | 1.16 | — | — |
| autohint 16px light | NotoSerifMyanmar-Regular | 7311.5 ±7.8 | 5479.7 ±35.5 | 1.33 | — | — |
| outlines new | NotoSerifMyanmar-Regular | 6.7 ±0.1 | — | — | — | — |
| raster 12px | NotoSerifMyanmar-Regular | 5566.7 ±28.2 | 4425.3 ±22.3 | 1.26 | — | — |
| raster 24px | NotoSerifMyanmar-Regular | 6582.6 ±37.8 | 5463.7 ±28.1 | 1.20 | — | — |
| raster 48px | NotoSerifMyanmar-Regular | 8604.4 ±21.5 | 7926.7 ±63.2 | 1.09 | — | — |
| raster 96px | NotoSerifMyanmar-Regular | 14067.8 ±466.7 | 12564.9 ±8.2 | 1.12 | — | — |
| open (FreeType) | NotoSerifMyanmar-Regular | 5.5 ±0.0 | 15.3 ±0.1 | 0.36 | — | — |
| glyph extents | NotoSerifMyanmar-Regular | 1296.3 ±12.8 | — | — | 1561.3 ±8.7 | 0.83 |
| open (HarfBuzz) | NotoSerifMyanmar-Regular | 1.3 ±0.0 | — | — | 2.5 ±0.0 | 0.52 |
| glyph names | NotoSerifMyanmar-Regular | 24.5 ±0.0 | — | — | 37.5 ±0.1 | 0.65 |
| glyph from name | NotoSerifMyanmar-Regular | 294.6 ±2.5 | — | — | 77.4 ±0.7 | 3.81 |
| outline unscaled | AdobeVFPrototype | 7054.0 ±176.3 | 1978.3 ±40.7 | 3.57 | 1971.3 ±50.8 | 3.58 |
| outline 48px | AdobeVFPrototype | 6348.1 ±91.4 | 2012.0 ±57.9 | 3.16 | 1908.4 ±9.0 | 3.33 |
| autohint 16px normal | AdobeVFPrototype | 7761.1 ±192.8 | 2939.8 ±17.0 | 2.64 | — | — |
| autohint 16px light | AdobeVFPrototype | 8059.6 ±296.0 | 2822.0 ±129.3 | 2.86 | — | — |
| outlines new | AdobeVFPrototype | 11.7 ±0.4 | — | — | — | — |
| raster 12px | AdobeVFPrototype | 7462.7 ±96.9 | 2631.8 ±145.7 | 2.84 | — | — |
| raster 24px | AdobeVFPrototype | 7688.3 ±109.0 | 2942.6 ±92.8 | 2.61 | — | — |
| raster 48px | AdobeVFPrototype | 7824.5 ±71.4 | 3769.2 ±84.3 | 2.08 | — | — |
| raster 96px | AdobeVFPrototype | 9829.5 ±160.7 | 4926.9 ±152.3 | 2.00 | — | — |
| open (FreeType) | AdobeVFPrototype | 9.6 ±0.3 | 13.3 ±0.1 | 0.72 | — | — |
| glyph extents | AdobeVFPrototype | 1495.6 ±42.3 | — | — | 2146.3 ±42.6 | 0.70 |
| open (HarfBuzz) | AdobeVFPrototype | 2.9 ±0.0 | — | — | 3.9 ±0.1 | 0.75 |
| outline unscaled | SourceHanSans-Regular_subset | 90488.0 ±6546.8 | 71377.9 ±428.2 | 1.27 | 35707.2 ±378.3 | 2.53 |
| outline 48px | SourceHanSans-Regular_subset | 87900.6 ±2023.6 | 78459.7 ±1029.3 | 1.12 | 40805.1 ±691.8 | 2.15 |
| autohint 16px normal | SourceHanSans-Regular_subset | 236845.2 ±4265.3 | 205227.6 ±8932.2 | 1.15 | — | — |
| autohint 16px light | SourceHanSans-Regular_subset | 245265.6 ±5536.1 | 202326.8 ±6129.4 | 1.21 | — | — |
| outlines new | SourceHanSans-Regular_subset | 74.4 ±1.5 | — | — | — | — |
| raster 12px | SourceHanSans-Regular_subset | 130612.4 ±3832.3 | 117206.9 ±2139.0 | 1.11 | — | — |
| raster 24px | SourceHanSans-Regular_subset | 148206.8 ±2177.4 | 143081.0 ±5354.2 | 1.04 | — | — |
| raster 48px | SourceHanSans-Regular_subset | 192099.9 ±2164.8 | 193727.2 ±1280.2 | 0.99 | — | — |
| raster 96px | SourceHanSans-Regular_subset | 290021.4 ±10209.0 | 284711.1 ±12359.8 | 1.02 | — | — |
| cid | SourceHanSans-Regular_subset | 243.7 ±2.2 | 299.6 ±2.3 | 0.81 | — | — |
| cid (no index) | SourceHanSans-Regular_subset | 309657.0 ±5309.1 | 268.8 ±0.9 | 1152.06 | — | — |
| open (FreeType) | SourceHanSans-Regular_subset | 68.2 ±0.5 | 129.7 ±1.9 | 0.53 | — | — |
| glyph extents | SourceHanSans-Regular_subset | 32923.6 ±611.8 | — | — | 32969.8 ±297.3 | 1.00 |
| open (HarfBuzz) | SourceHanSans-Regular_subset | 12.4 ±0.2 | — | — | 8.7 ±0.2 | 1.42 |
| glyph color format | extra/color-cff | 3.2 ±0.0 | — | — | 0.6 ±0.0 | 5.28 |
| COLRv1 paint | extra/color-cff | 7.6 ±0.1 | 2.1 ±0.0 | 3.55 | 4.0 ±0.0 | 1.90 |
| COLRv1 recording | extra/color-cff | 7.8 ±0.0 | — | — | — | — |
| render_color raster 32px | extra/color-cff | 686.2 ±2.3 | — | — | — | — |
| render_color raster 96px | extra/color-cff | 5838.8 ±18.6 | — | — | — | — |
| color glyph extents | extra/color-cff | 15.2 ±0.1 | — | — | 5.6 ±0.1 | 2.72 |
| glyph color format | extra/color-sbix | 2.6 ±0.0 | — | — | 0.5 ±0.0 | 5.24 |
| render_color raster 32px | extra/color-sbix | 2133.4 ±21.2 | — | — | — | — |
| render_color raster 96px | extra/color-sbix | 3689.8 ±27.2 | — | — | — | — |
| bitmap data 16 ppem | extra/color-sbix | 5.1 ±0.0 | — | — | 5.0 ±0.0 | 1.02 |
| bitmap data 109 ppem | extra/color-sbix | 5.1 ±0.0 | — | — | 5.0 ±0.0 | 1.03 |
| bitmap data 136 ppem | extra/color-sbix | 5.7 ±0.1 | — | — | 5.5 ±0.0 | 1.03 |
| bitmap data 0 ppem | extra/color-sbix | 5.5 ±0.0 | — | — | 5.5 ±0.0 | 1.00 |
| color glyph extents | extra/color-sbix | 2.8 ±0.0 | — | — | 2.8 ±0.0 | 1.01 |
| glyph color format | extra/color-svg | 1.9 ±0.0 | — | — | 0.5 ±0.0 | 3.84 |
| SVG documents | extra/color-svg | 1.0 ±0.0 | — | — | 0.7 ±0.0 | 1.33 |
| color glyph extents | extra/color-svg | 2.3 ±0.0 | — | — | 1.5 ±0.0 | 1.46 |
| glyph color format | TwemojiMozilla.subset | 0.7 ±0.0 | — | — | 0.1 ±0.0 | 5.50 |
| COLRv0 layers | TwemojiMozilla.subset | 0.2 ±0.0 | 0.1 ±0.0 | 1.80 | 0.2 ±0.0 | 0.99 |
| COLRv0 raster 12px | TwemojiMozilla.subset | 27.0 ±0.1 | 23.6 ±0.5 | 1.14 | — | — |
| COLRv0 raster 24px | TwemojiMozilla.subset | 43.1 ±0.6 | 37.9 ±0.5 | 1.14 | — | — |
| COLRv0 raster 48px | TwemojiMozilla.subset | 90.9 ±0.4 | 87.6 ±0.9 | 1.04 | — | — |
| COLRv0 paint | TwemojiMozilla.subset | 1.0 ±0.0 | — | — | 0.5 ±0.0 | 1.92 |
| color glyph extents | TwemojiMozilla.subset | 7.4 ±0.0 | — | — | 5.6 ±0.1 | 1.31 |
| glyph color format | test_glyphs-glyf_colr_1 | 24.5 ±0.2 | — | — | 7.9 ±0.0 | 3.08 |
| COLRv0 layers | test_glyphs-glyf_colr_1 | 8.6 ±0.0 | 2.5 ±0.0 | 3.41 | 5.7 ±0.0 | 1.50 |
| COLRv0 raster 12px | test_glyphs-glyf_colr_1 | 154.4 ±1.7 | 129.7 ±0.4 | 1.19 | — | — |
| COLRv0 raster 24px | test_glyphs-glyf_colr_1 | 249.4 ±0.8 | 217.1 ±4.4 | 1.15 | — | — |
| COLRv0 raster 48px | test_glyphs-glyf_colr_1 | 557.7 ±9.4 | 450.1 ±1.6 | 1.24 | — | — |
| COLRv1 paint | test_glyphs-glyf_colr_1 | 98.8 ±0.8 | 37.1 ±0.5 | 2.66 | 56.4 ±0.9 | 1.75 |
| COLRv1 recording | test_glyphs-glyf_colr_1 | 105.5 ±0.8 | — | — | — | — |
| render_color raster 32px | test_glyphs-glyf_colr_1 | 5889.6 ±42.9 | — | — | — | — |
| render_color raster 96px | test_glyphs-glyf_colr_1 | 44911.5 ±764.1 | — | — | — | — |
| color glyph extents | test_glyphs-glyf_colr_1 | 87.4 ±0.5 | — | — | 56.0 ±0.2 | 1.56 |
| glyph color format | noto_handwriting-glyf_colr_1 | 2.5 ±0.0 | — | — | 0.5 ±0.0 | 5.47 |
| COLRv1 paint | noto_handwriting-glyf_colr_1 | 10.3 ±0.1 | 5.3 ±0.1 | 1.95 | 5.9 ±0.0 | 1.74 |
| COLRv1 recording | noto_handwriting-glyf_colr_1 | 10.8 ±0.1 | — | — | — | — |
| render_color raster 32px | noto_handwriting-glyf_colr_1 | 1331.5 ±5.9 | — | — | — | — |
| render_color raster 96px | noto_handwriting-glyf_colr_1 | 9581.0 ±32.5 | — | — | — | — |
| color glyph extents | noto_handwriting-glyf_colr_1 | 10.0 ±0.0 | — | — | 2.6 ±0.0 | 3.80 |
| glyph color format | NotoColorEmoji.subset | 1.8 ±0.0 | — | — | 0.1 ±0.0 | 17.38 |
| render_color raster 32px | NotoColorEmoji.subset | 1256.0 ±21.3 | — | — | — | — |
| render_color raster 96px | NotoColorEmoji.subset | 2202.3 ±40.9 | — | — | — | — |
| bitmap data 16 ppem | NotoColorEmoji.subset | 1.9 ±0.0 | — | — | 1.3 ±0.0 | 1.48 |
| bitmap data 109 ppem | NotoColorEmoji.subset | 1.9 ±0.0 | — | — | 1.2 ±0.0 | 1.54 |
| bitmap data 136 ppem | NotoColorEmoji.subset | 2.3 ±0.1 | — | — | 1.4 ±0.0 | 1.62 |
| bitmap data 0 ppem | NotoColorEmoji.subset | 2.0 ±0.0 | — | — | 1.4 ±0.0 | 1.44 |
| color glyph extents | NotoColorEmoji.subset | 0.9 ±0.0 | — | — | 0.8 ±0.0 | 1.08 |
| glyph color format | noto_handwriting-sbix | 1.2 ±0.0 | — | — | 0.2 ±0.0 | 5.31 |
| render_color raster 32px | noto_handwriting-sbix | 1447.6 ±6.2 | — | — | — | — |
| render_color raster 96px | noto_handwriting-sbix | 2451.1 ±19.6 | — | — | — | — |
| bitmap data 16 ppem | noto_handwriting-sbix | 2.6 ±0.0 | — | — | 2.6 ±0.1 | 1.02 |
| bitmap data 109 ppem | noto_handwriting-sbix | 2.7 ±0.0 | — | — | 2.6 ±0.0 | 1.03 |
| bitmap data 136 ppem | noto_handwriting-sbix | 2.8 ±0.0 | — | — | 2.9 ±0.0 | 0.97 |
| bitmap data 0 ppem | noto_handwriting-sbix | 2.8 ±0.0 | — | — | 2.8 ±0.0 | 1.00 |
| color glyph extents | noto_handwriting-sbix | 1.4 ±0.0 | — | — | 1.4 ±0.1 | 0.96 |
| glyph color format | chromacheck-svg | 0.2 ±0.0 | — | — | 0.1 ±0.0 | 3.52 |
| SVG documents | chromacheck-svg | 0.1 ±0.0 | — | — | 0.1 ±0.0 | 1.42 |
| color glyph extents | chromacheck-svg | 0.3 ±0.0 | — | — | 0.2 ±0.0 | 1.64 |
| bitmap pixels 16 ppem | EBDT (built, 200 glyphs) | 112.3 ±1.2 | 74.5 ±1.8 | 1.51 | — | — |
| PNG decode | pixel loops | 18668.0 ±193.3 | — | — | — | — |
| PNG decode strikes | pixel loops | 5337.0 ±63.1 | — | — | — | — |
| inflate | pixel loops | 60645.9 ±635.0 | — | — | — | — |
| WOFF2 decode | pixel loops | 953.4 ±12.2 | — | — | — | — |
| bitmap convert | pixel loops | 739.7 ±8.2 | — | — | — | — |
| bitmap embolden | pixel loops | 1920.2 ±12.7 | — | — | — | — |
| cmap | Roboto-Regular | 5924.5 ±24.1 | 8225.9 ±31.3 | 0.72 | 11402.5 ±43.2 | 0.52 |
| advance | Roboto-Regular | 7.4 ±0.1 | 136.8 ±0.9 | 0.05 | 73.6 ±0.8 | 0.10 |
| v advance | Roboto-Regular | 117.8 ±1.3 | — | — | 262.5 ±1.8 | 0.45 |
| v origin | Roboto-Regular | 481.3 ±6.6 | — | — | 537.2 ±4.8 | 0.90 |
| outline unscaled | Roboto-Regular | 1934.3 ±5.6 | 2093.4 ±11.7 | 0.92 | 2147.0 ±5.5 | 0.90 |
| outline 48px | Roboto-Regular | 2087.2 ±18.0 | 2443.1 ±13.0 | 0.85 | 2233.8 ±18.2 | 0.93 |
| autohint 16px normal | Roboto-Regular | 14501.2 ±75.5 | 11976.2 ±139.7 | 1.21 | — | — |
| autohint 16px light | Roboto-Regular | 10924.7 ±34.4 | 8823.9 ±35.3 | 1.24 | — | — |
| native hint 16px normal | Roboto-Regular | 5927.6 ±31.4 | — | — | — | — |
| native hint 16px first load | Roboto-Regular | 2.9 ±0.0 | — | — | — | — |
| outlines new | Roboto-Regular | 0.9 ±0.0 | — | — | — | — |
| raster 12px | Roboto-Regular | 6947.1 ±128.4 | 7021.9 ±88.5 | 0.99 | — | — |
| raster 24px | Roboto-Regular | 9578.9 ±88.8 | 9527.3 ±80.4 | 1.01 | — | — |
| raster 48px | Roboto-Regular | 14359.8 ±121.4 | 13596.4 ±30.4 | 1.06 | — | — |
| raster 96px | Roboto-Regular | 26277.4 ±124.0 | 24579.8 ±374.9 | 1.07 | — | — |
| cmap | Comfortaa-Regular-new | 5692.4 ±54.4 | 8181.8 ±71.4 | 0.70 | 8615.0 ±66.6 | 0.66 |
| advance | Comfortaa-Regular-new | 1.9 ±0.1 | 34.1 ±0.1 | 0.06 | 19.1 ±0.0 | 0.10 |
| v advance | Comfortaa-Regular-new | 40.6 ±0.7 | — | — | 54.8 ±1.3 | 0.74 |
| v origin | Comfortaa-Regular-new | 134.1 ±2.1 | — | — | 125.7 ±1.0 | 1.07 |
| outline unscaled | Comfortaa-Regular-new | 772.2 ±19.4 | 785.6 ±15.4 | 0.98 | 920.8 ±62.8 | 0.84 |
| outline 48px | Comfortaa-Regular-new | 785.5 ±11.3 | 855.7 ±13.0 | 0.92 | 830.1 ±19.6 | 0.95 |
| autohint 16px normal | Comfortaa-Regular-new | 5125.8 ±128.3 | 4024.3 ±105.8 | 1.27 | — | — |
| autohint 16px light | Comfortaa-Regular-new | 4544.8 ±84.6 | 3013.3 ±30.7 | 1.51 | — | — |
| native hint 16px normal | Comfortaa-Regular-new | 25272.9 ±445.5 | — | — | — | — |
| native hint 16px first load | Comfortaa-Regular-new | 76.6 ±0.7 | — | — | — | — |
| outlines new | Comfortaa-Regular-new | 1.5 ±0.0 | — | — | — | — |
| raster 12px | Comfortaa-Regular-new | 2617.1 ±104.7 | 2574.6 ±82.4 | 1.02 | — | — |
| raster 24px | Comfortaa-Regular-new | 3802.3 ±33.3 | 3709.8 ±171.9 | 1.02 | — | — |
| raster 48px | Comfortaa-Regular-new | 5904.5 ±134.6 | 5625.7 ±31.9 | 1.05 | — | — |
| raster 96px | Comfortaa-Regular-new | 10438.3 ±94.7 | 10095.0 ±115.1 | 1.03 | — | — |
| cmap | NotoNastaliqUrdu-Regular | 6426.5 ±167.6 | 9029.3 ±100.7 | 0.71 | 9977.9 ±389.7 | 0.64 |
| advance | NotoNastaliqUrdu-Regular | 2.8 ±0.1 | 53.3 ±0.7 | 0.05 | 29.3 ±0.3 | 0.10 |
| v advance | NotoNastaliqUrdu-Regular | 45.3 ±0.9 | — | — | 110.4 ±2.3 | 0.41 |
| v origin | NotoNastaliqUrdu-Regular | 176.3 ±1.7 | — | — | 207.8 ±3.7 | 0.85 |
| outline unscaled | NotoNastaliqUrdu-Regular | 1134.9 ±11.7 | 1071.8 ±14.6 | 1.06 | 1260.2 ±15.4 | 0.90 |
| outline 48px | NotoNastaliqUrdu-Regular | 1183.1 ±21.4 | 1259.1 ±29.6 | 0.94 | 1261.8 ±10.8 | 0.94 |
| autohint 16px normal | NotoNastaliqUrdu-Regular | 7495.2 ±101.2 | 5907.0 ±102.9 | 1.27 | — | — |
| autohint 16px light | NotoNastaliqUrdu-Regular | 7069.9 ±260.2 | 5647.4 ±60.9 | 1.25 | — | — |
| native hint 16px normal | NotoNastaliqUrdu-Regular | 3222.2 ±42.7 | — | — | — | — |
| native hint 16px first load | NotoNastaliqUrdu-Regular | 2.1 ±0.0 | — | — | — | — |
| outlines new | NotoNastaliqUrdu-Regular | 1.3 ±0.1 | — | — | — | — |
| raster 12px | NotoNastaliqUrdu-Regular | 4008.2 ±75.2 | 3824.4 ±89.7 | 1.05 | — | — |
| raster 24px | NotoNastaliqUrdu-Regular | 5804.1 ±355.9 | 5176.3 ±114.5 | 1.12 | — | — |
| raster 48px | NotoNastaliqUrdu-Regular | 9138.0 ±541.2 | 9079.0 ±1420.5 | 1.01 | — | — |
| raster 96px | NotoNastaliqUrdu-Regular | 13399.7 ±406.6 | 13287.4 ±709.7 | 1.01 | — | — |
| cmap | RobotoFlex-Variable | 6144.6 ±413.5 | 8166.4 ±186.6 | 0.75 | 8799.8 ±273.1 | 0.70 |
| advance | RobotoFlex-Variable | 2.2 ±0.1 | 42.2 ±1.8 | 0.05 | 24.1 ±0.6 | 0.09 |
| v advance | RobotoFlex-Variable | 45.5 ±2.0 | — | — | 59.5 ±2.1 | 0.76 |
| v origin | RobotoFlex-Variable | 179.9 ±9.4 | — | — | 146.2 ±5.6 | 1.23 |
| outline unscaled | RobotoFlex-Variable | 653.9 ±64.1 | 714.3 ±64.5 | 0.92 | 788.9 ±71.0 | 0.83 |
| outline 48px | RobotoFlex-Variable | 696.9 ±16.7 | 716.4 ±27.6 | 0.97 | 760.6 ±20.6 | 0.92 |
| autohint 16px normal | RobotoFlex-Variable | 4802.9 ±56.2 | 3922.1 ±49.8 | 1.22 | — | — |
| autohint 16px light | RobotoFlex-Variable | 3713.6 ±71.3 | 3086.6 ±77.7 | 1.20 | — | — |
| native hint 16px normal | RobotoFlex-Variable | 2348.7 ±22.7 | — | — | — | — |
| native hint 16px first load | RobotoFlex-Variable | 12.5 ±0.2 | — | — | — | — |
| outlines new | RobotoFlex-Variable | 9.9 ±0.1 | — | — | — | — |
| raster 12px | RobotoFlex-Variable | 4914.7 ±38.9 | 5350.3 ±84.6 | 0.92 | — | — |
| raster 24px | RobotoFlex-Variable | 8110.7 ±236.7 | 9850.4 ±449.9 | 0.82 | — | — |
| raster 48px | RobotoFlex-Variable | 17381.3 ±191.1 | 25430.6 ±346.1 | 0.68 | — | — |
| raster 96px | RobotoFlex-Variable | 41999.5 ±404.7 | 76361.9 ±2309.5 | 0.55 | — | — |
| cmap | SourceSerifVariable-Roman | 7430.0 ±128.9 | 9926.2 ±67.6 | 0.75 | 13464.8 ±503.4 | 0.55 |
| advance | SourceSerifVariable-Roman | 3.8 ±0.2 | 64.9 ±0.8 | 0.06 | 37.5 ±0.8 | 0.10 |
| v advance | SourceSerifVariable-Roman | 56.2 ±0.5 | — | — | 134.1 ±2.6 | 0.42 |
| v origin | SourceSerifVariable-Roman | 218.1 ±2.1 | — | — | 269.5 ±3.4 | 0.81 |
| outline unscaled | SourceSerifVariable-Roman | 1442.3 ±16.0 | 1452.3 ±15.3 | 0.99 | 1574.7 ±24.3 | 0.92 |
| outline 48px | SourceSerifVariable-Roman | 1500.2 ±33.1 | 1670.7 ±19.8 | 0.90 | 1590.1 ±19.2 | 0.94 |
| autohint 16px normal | SourceSerifVariable-Roman | 10668.6 ±76.7 | 7846.4 ±95.4 | 1.36 | — | — |
| autohint 16px light | SourceSerifVariable-Roman | 9121.7 ±84.8 | 7141.4 ±67.3 | 1.28 | — | — |
| native hint 16px normal | SourceSerifVariable-Roman | 4704.2 ±22.7 | — | — | — | — |
| native hint 16px first load | SourceSerifVariable-Roman | 6.5 ±0.0 | — | — | — | — |
| outlines new | SourceSerifVariable-Roman | 2.6 ±0.0 | — | — | — | — |
| raster 12px | SourceSerifVariable-Roman | 3757.1 ±9.0 | 3773.4 ±17.4 | 1.00 | — | — |
| raster 24px | SourceSerifVariable-Roman | 5026.9 ±22.7 | 5234.0 ±55.3 | 0.96 | — | — |
| raster 48px | SourceSerifVariable-Roman | 7360.5 ±6.7 | 8503.1 ±236.0 | 0.87 | — | — |
| raster 96px | SourceSerifVariable-Roman | 12630.2 ±29.5 | 13109.3 ±16.0 | 0.96 | — | — |
| HVAR item delta cached | RobotoFlex-Variable.ttf | 135.0 ±1.2 | — | — | — | — |
| HVAR item delta copied font | RobotoFlex-Variable.ttf | 906.2 ±8.9 | — | — | — | — |
| HVAR item delta different font | RobotoFlex-Variable.ttf | 921.2 ±6.9 | — | — | — | — |
| HVAR item delta cached | SourceSerifVariable-Roman.ttf | 74.1 ±0.9 | — | — | — | — |
| HVAR item delta copied font | SourceSerifVariable-Roman.ttf | 118.7 ±0.9 | — | — | — | — |
| HVAR item delta different font | SourceSerifVariable-Roman.ttf | 129.6 ±3.7 | — | — | — | — |
| MVAR item delta static default | SourceSerifVariable-Roman.ttf | 0.0 ±0.0 | — | — | — | — |
| HVAR item delta cached | AdobeVFPrototype.otf | 16.8 ±0.1 | — | — | — | — |
| HVAR item delta copied font | AdobeVFPrototype.otf | 31.2 ±0.1 | — | — | — | — |
| HVAR item delta different font | AdobeVFPrototype.otf | 31.4 ±0.1 | — | — | — | — |
| MVAR item delta static default | AdobeVFPrototype.otf | 0.2 ±0.0 | — | — | — | — |
| shaping en-thelittleprince.txt | Roboto-Regular | 37205.4 ±176.9 | — | — | 8810.2 ±32.8 | 4.22 |
| first shaping en-thelittleprince.txt | Roboto-Regular | 101.8 ±1.4 | — | — | 78.3 ±2.8 | 1.30 |
| shaping en-words.txt | Roboto-Regular | 49121.9 ±446.9 | — | — | 13841.2 ±271.3 | 3.55 |
| first shaping en-words.txt | Roboto-Regular | 68.1 ±1.3 | — | — | 65.7 ±0.4 | 1.04 |
| shaping react-dom.txt | SourceSerifVariable-Roman | 300514.3 ±2983.1 | — | — | 112884.1 ±3670.8 | 2.66 |
| first shaping react-dom.txt | SourceSerifVariable-Roman | 35.0 ±0.1 | — | — | 17.9 ±0.0 | 1.95 |
| shaping hi-words.txt | NotoSansDevanagari-Regular | 67068.3 ±1306.5 | — | — | 34152.7 ±429.8 | 1.96 |
| first shaping hi-words.txt | NotoSansDevanagari-Regular | 64.2 ±0.2 | — | — | 48.8 ±0.7 | 1.31 |
| shaping fa-thelittleprince.txt | Amiri-Regular | 119003.9 ±993.1 | — | — | 68947.2 ±1112.2 | 1.73 |
| first shaping fa-thelittleprince.txt | Amiri-Regular | 171.7 ±14.1 | — | — | 60.9 ±0.8 | 2.82 |
| shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 331722.8 ±6844.5 | — | — | 99285.2 ±962.1 | 3.34 |
| first shaping fa-thelittleprince.txt | NotoNastaliqUrdu-Regular | 271.2 ±3.2 | — | — | 2015.5 ±11.0 | 0.13 |
| shaping fa-words.txt | NotoNastaliqUrdu-Regular | 364441.0 ±8485.5 | — | — | 112455.0 ±3556.4 | 3.24 |
| first shaping fa-words.txt | NotoNastaliqUrdu-Regular | 235.0 ±2.5 | — | — | 2005.1 ±17.1 | 0.12 |
| shaping fa-thelittleprince.txt | Gulzar-Regular | 5261722.0 ±18134.1 | — | — | 1556241.0 ±16887.3 | 3.38 |
| first shaping fa-thelittleprince.txt | Gulzar-Regular | 2286.1 ±128.8 | — | — | 2076.7 ±37.6 | 1.10 |
| shaping fa-words.txt | Gulzar-Regular | 3864727.0 ±23169.8 | — | — | 1103016.7 ±13257.2 | 3.50 |
| first shaping fa-words.txt | Gulzar-Regular | 1390.0 ±10.3 | — | — | 1766.2 ±35.7 | 0.79 |
| shaping duployan.txt | NotoSansDuployan-Regular | 9892894.6 ±641846.2 | — | — | 2671287.8 ±24159.0 | 3.70 |
| first shaping duployan.txt | NotoSansDuployan-Regular | 31339.8 ±1041.9 | — | — | 9804.0 ±225.0 | 3.20 |
| shaping ja-runs.txt | Mplus1p-Regular | 39852.5 ±3285.0 | — | — | 28194.9 ±3328.4 | 1.41 |
| first shaping ja-runs.txt | Mplus1p-Regular | 31.8 ±5.1 | — | — | 24.2 ±3.7 | 1.31 |
| shaping ja-runs.txt TTB | Mplus1p-Regular | 53406.7 ±3721.6 | — | — | 35387.5 ±2560.3 | 1.51 |
| first shaping ja-runs.txt TTB | Mplus1p-Regular | 26.8 ±0.9 | — | — | 13.6 ±0.9 | 1.97 |
| shaping role-default-und | extra/arabic | 2.9 ±0.2 | — | — | 1.9 ±0.0 | 1.56 |
| first shaping role-default-und | extra/arabic | 44.3 ±1.8 | — | — | 32.8 ±2.5 | 1.35 |
| shaping role-default-und | extra/devanagari | 4.0 ±0.2 | — | — | 2.4 ±0.1 | 1.65 |
| first shaping role-default-und | extra/devanagari | 149.7 ±10.2 | — | — | 1391.4 ±88.2 | 0.11 |
| shaping role-default-und | extra/khmer | 1.9 ±0.0 | — | — | 1.7 ±0.3 | 1.15 |
| first shaping role-default-und | extra/khmer | 58.1 ±1.7 | — | — | 32.1 ±1.8 | 1.81 |
| shaping role-default-und | extra/myanmar | 4.4 ±0.0 | — | — | 2.2 ±0.1 | 1.97 |
| first shaping role-default-und | extra/myanmar | 144.9 ±7.7 | — | — | 75.5 ±6.2 | 1.92 |
| shaping role-default-und | extra/balinese | 20.4 ±1.0 | — | — | 9.5 ±0.4 | 2.15 |
| first shaping role-default-und | extra/balinese | 224.7 ±36.2 | — | — | 65.7 ±4.7 | 3.42 |
| shaping role-default-und | extra/hebrew | 2.7 ±0.0 | — | — | 1.7 ±0.1 | 1.60 |
| first shaping role-default-und | extra/hebrew | 17.9 ±0.3 | — | — | 13.3 ±0.3 | 1.35 |
| shaping role-default-und | extra/source-serif | 2.2 ±0.2 | — | — | 0.8 ±0.0 | 2.68 |
| first shaping role-default-und | extra/source-serif | 63.8 ±2.4 | — | — | 26.9 ±0.7 | 2.37 |
| shaping role-default-und TTB | extra/source-han | 0.7 ±0.0 | — | — | 0.6 ±0.1 | 1.25 |
| first shaping role-default-und TTB | extra/source-han | 101.7 ±2.5 | — | — | 38.8 ±1.3 | 2.62 |
| shaping role-default-und | extra/amstelvar | 1.0 ±0.1 | — | — | 0.5 ±0.0 | 1.80 |
| first shaping role-default-und | extra/amstelvar | 4.6 ±0.1 | — | — | 13.1 ±0.3 | 0.35 |
| shaping react-dom.txt wght=500 | SourceSerifVariable-Roman | 417417.9 ±13732.0 | — | — | 135449.6 ±4129.7 | 3.08 |
| subset (42 glyphs, retain-gids) | Roboto-Regular | 371.5 ±36.8 | — | — | 176.6 ±12.7 | 2.10 |
| subset (2322 characters) | Roboto-Regular | 464.2 ±42.7 | — | — | 199.3 ±20.4 | 2.33 |
| subset prepared (42 glyphs, retain-gids) | Roboto-Regular | 194.2 ±8.3 | — | — | 106.2 ±5.2 | 1.83 |
| subset prepared (2322 characters) | Roboto-Regular | 340.7 ±11.5 | — | — | 129.8 ±7.5 | 2.62 |
| preprocess | Roboto-Regular | 321.6 ±5.7 | — | — | 906.5 ±18.3 | 0.35 |
| subset (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 35952.7 ±4749.3 | — | — | 21789.4 ±1808.2 | 1.65 |
| subset (2322 characters) | SourceHanSans-Regular_subset | 35489.5 ±2321.0 | — | — | 22921.5 ±621.3 | 1.55 |
| subset prepared (1918 glyphs, retain-gids) | SourceHanSans-Regular_subset | 10740.0 ±464.6 | — | — | 8111.8 ±373.7 | 1.32 |
| subset prepared (2322 characters) | SourceHanSans-Regular_subset | 9782.4 ±288.7 | — | — | 8764.0 ±231.8 | 1.12 |
| preprocess | SourceHanSans-Regular_subset | 116752.5 ±6670.4 | — | — | 93136.2 ±3555.3 | 1.25 |
| subset (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 237.8 ±39.9 | — | — | 300.0 ±48.0 | 0.79 |
| subset (2322 characters) | NotoNastaliqUrdu-Bold | 378.8 ±31.4 | — | — | 350.6 ±56.3 | 1.08 |
| subset prepared (5 glyphs, retain-gids) | NotoNastaliqUrdu-Bold | 145.3 ±11.2 | — | — | 118.2 ±17.6 | 1.23 |
| subset prepared (2322 characters) | NotoNastaliqUrdu-Bold | 394.8 ±62.8 | — | — | 163.3 ±34.9 | 2.42 |
| preprocess | NotoNastaliqUrdu-Bold | 95.6 ±5.2 | — | — | 21479.6 ±1354.0 | 0.00 |
| subset unicode range 10 | Roboto-Regular.ttf | 75.7 ±2.2 | — | — | 48.4 ±2.0 | 1.56 |
| subset unicode range 10, retain-gids | Roboto-Regular.ttf | 74.5 ±1.0 | — | — | 47.2 ±0.5 | 1.58 |
| subset unicode range 64 | Roboto-Regular.ttf | 196.3 ±4.8 | — | — | 115.6 ±3.2 | 1.70 |
| subset unicode range 64, retain-gids | Roboto-Regular.ttf | 217.5 ±9.9 | — | — | 121.1 ±2.8 | 1.80 |
| subset unicode range 512 | Roboto-Regular.ttf | 1329.5 ±61.6 | — | — | 598.8 ±30.0 | 2.22 |
| subset unicode range 512, retain-gids | Roboto-Regular.ttf | 1585.5 ±79.8 | — | — | 797.6 ±58.5 | 1.99 |
| subset unicode range 1000 | Roboto-Regular.ttf | 1778.1 ±196.3 | — | — | 1008.0 ±155.3 | 1.76 |
| subset unicode range 1000, retain-gids | Roboto-Regular.ttf | 1833.2 ±61.4 | — | — | 1015.6 ±154.8 | 1.81 |
| subset unicode range 10 | Amiri-Regular.ttf | 186.5 ±18.0 | — | — | 105.7 ±10.8 | 1.76 |
| subset unicode range 10, retain-gids | Amiri-Regular.ttf | 185.4 ±9.1 | — | — | 116.9 ±15.5 | 1.59 |
| subset unicode range 64 | Amiri-Regular.ttf | 381.7 ±11.4 | — | — | 200.5 ±13.6 | 1.90 |
| subset unicode range 64, retain-gids | Amiri-Regular.ttf | 479.0 ±14.5 | — | — | 261.7 ±13.0 | 1.83 |
| subset unicode range 512 | Amiri-Regular.ttf | 5559.5 ±186.7 | — | — | 3494.4 ±104.0 | 1.59 |
| subset unicode range 512, retain-gids | Amiri-Regular.ttf | 5347.0 ±50.5 | — | — | 3370.7 ±39.5 | 1.59 |
| subset unicode range 4096 | Amiri-Regular.ttf | 8819.8 ±127.9 | — | — | 5752.6 ±171.9 | 1.53 |
| subset unicode range 4096, retain-gids | Amiri-Regular.ttf | 8832.0 ±214.2 | — | — | 5252.8 ±104.7 | 1.68 |
| subset unicode range 10 | NotoNastaliqUrdu-Regular.ttf | 80.3 ±1.7 | — | — | 73.8 ±6.8 | 1.09 |
| subset unicode range 10, retain-gids | NotoNastaliqUrdu-Regular.ttf | 97.5 ±2.6 | — | — | 84.6 ±4.0 | 1.15 |
| subset unicode range 64 | NotoNastaliqUrdu-Regular.ttf | 30619.7 ±1063.4 | — | — | 4059.1 ±401.9 | 7.54 |
| subset unicode range 64, retain-gids | NotoNastaliqUrdu-Regular.ttf | 30107.3 ±990.6 | — | — | 3664.0 ±197.1 | 8.22 |
| subset unicode range 512 | NotoNastaliqUrdu-Regular.ttf | 116544.0 ±2741.1 | — | — | 47604.9 ±681.7 | 2.45 |
| subset unicode range 512, retain-gids | NotoNastaliqUrdu-Regular.ttf | 105878.8 ±5087.2 | — | — | 47228.0 ±3353.4 | 2.24 |
| subset unicode range 1400 | NotoNastaliqUrdu-Regular.ttf | 110845.3 ±1928.9 | — | — | 46677.2 ±921.9 | 2.37 |
| subset unicode range 1400, retain-gids | NotoNastaliqUrdu-Regular.ttf | 108924.8 ±5477.4 | — | — | 46598.3 ±3917.2 | 2.34 |
| subset unicode range 10 | NotoSansDevanagari-Regular.ttf | 87.6 ±8.1 | — | — | 78.0 ±9.1 | 1.12 |
| subset unicode range 10, retain-gids | NotoSansDevanagari-Regular.ttf | 92.1 ±5.4 | — | — | 80.0 ±8.2 | 1.15 |
| subset unicode range 64 | NotoSansDevanagari-Regular.ttf | 233.7 ±9.7 | — | — | 149.6 ±3.7 | 1.56 |
| subset unicode range 64, retain-gids | NotoSansDevanagari-Regular.ttf | 251.3 ±18.3 | — | — | 155.4 ±2.5 | 1.62 |
| subset unicode range 512 | NotoSansDevanagari-Regular.ttf | 4446.6 ±185.9 | — | — | 2227.7 ±51.3 | 2.00 |
| subset unicode range 512, retain-gids | NotoSansDevanagari-Regular.ttf | 6004.8 ±777.2 | — | — | 2906.9 ±342.2 | 2.07 |
| subset unicode range 1000 | NotoSansDevanagari-Regular.ttf | 5202.6 ±184.9 | — | — | 2993.4 ±338.7 | 1.74 |
| subset unicode range 1000, retain-gids | NotoSansDevanagari-Regular.ttf | 4177.7 ±59.9 | — | — | 2115.6 ±27.9 | 1.97 |
| subset unicode range 10 | Mplus1p-Regular.ttf | 65.0 ±3.3 | — | — | 42.2 ±0.5 | 1.54 |
| subset unicode range 10, retain-gids | Mplus1p-Regular.ttf | 69.2 ±5.1 | — | — | 47.7 ±3.9 | 1.45 |
| subset unicode range 64 | Mplus1p-Regular.ttf | 232.3 ±19.1 | — | — | 134.7 ±11.7 | 1.72 |
| subset unicode range 64, retain-gids | Mplus1p-Regular.ttf | 189.8 ±3.9 | — | — | 123.3 ±10.8 | 1.54 |
| subset unicode range 512 | Mplus1p-Regular.ttf | 786.9 ±90.9 | — | — | 339.7 ±8.1 | 2.32 |
| subset unicode range 512, retain-gids | Mplus1p-Regular.ttf | 956.8 ±107.7 | — | — | 555.4 ±37.7 | 1.72 |
| subset unicode range 4096 | Mplus1p-Regular.ttf | 4912.0 ±29.4 | — | — | 2345.4 ±47.1 | 2.09 |
| subset unicode range 4096, retain-gids | Mplus1p-Regular.ttf | 5034.5 ±58.7 | — | — | 2429.9 ±53.1 | 2.07 |
| subset unicode range 10000 | Mplus1p-Regular.ttf | 11922.0 ±769.3 | — | — | 5299.2 ±248.8 | 2.25 |
| subset unicode range 10000, retain-gids | Mplus1p-Regular.ttf | 12505.9 ±1063.0 | — | — | 5912.0 ±443.6 | 2.12 |
| subset unicode range 10 | SourceHanSans-Regular_subset.otf | 175.9 ±6.0 | — | — | 62.7 ±0.4 | 2.80 |
| subset unicode range 10, retain-gids | SourceHanSans-Regular_subset.otf | 664.0 ±19.1 | — | — | 355.6 ±15.3 | 1.87 |
| subset unicode range 64 | SourceHanSans-Regular_subset.otf | 296.0 ±7.2 | — | — | 136.7 ±3.3 | 2.17 |
| subset unicode range 64, retain-gids | SourceHanSans-Regular_subset.otf | 781.3 ±28.2 | — | — | 428.7 ±13.9 | 1.82 |
| subset unicode range 512 | SourceHanSans-Regular_subset.otf | 1393.5 ±109.6 | — | — | 1026.4 ±68.9 | 1.36 |
| subset unicode range 512, retain-gids | SourceHanSans-Regular_subset.otf | 1933.8 ±200.0 | — | — | 1143.0 ±23.2 | 1.69 |
| subset unicode range 4096 | SourceHanSans-Regular_subset.otf | 16845.1 ±2020.7 | — | — | 12526.6 ±363.5 | 1.34 |
| subset unicode range 4096, retain-gids | SourceHanSans-Regular_subset.otf | 19356.2 ±1923.8 | — | — | 15825.6 ±1300.6 | 1.22 |
| subset unicode range 10000 | SourceHanSans-Regular_subset.otf | 22501.3 ±2358.8 | — | — | 18424.1 ±1153.2 | 1.22 |
| subset unicode range 10000, retain-gids | SourceHanSans-Regular_subset.otf | 21337.4 ±572.3 | — | — | 20279.0 ±2726.8 | 1.05 |
| subset unicode range 10 | SourceSansPro-Regular.otf | 122.6 ±1.2 | — | — | 79.0 ±6.9 | 1.55 |
| subset unicode range 10, retain-gids | SourceSansPro-Regular.otf | 421.3 ±5.2 | — | — | 161.1 ±0.8 | 2.61 |
| subset unicode range 64 | SourceSansPro-Regular.otf | 279.9 ±12.2 | — | — | 178.1 ±6.0 | 1.57 |
| subset unicode range 64, retain-gids | SourceSansPro-Regular.otf | 601.0 ±6.6 | — | — | 277.4 ±2.9 | 2.17 |
| subset unicode range 512 | SourceSansPro-Regular.otf | 1478.6 ±75.6 | — | — | 835.6 ±44.8 | 1.77 |
| subset unicode range 512, retain-gids | SourceSansPro-Regular.otf | 1816.0 ±89.9 | — | — | 965.0 ±47.7 | 1.88 |
| subset unicode range 2000 | SourceSansPro-Regular.otf | 3158.2 ±123.5 | — | — | 1855.6 ±105.7 | 1.70 |
| subset unicode range 2000, retain-gids | SourceSansPro-Regular.otf | 3506.7 ±104.7 | — | — | 1890.5 ±94.5 | 1.85 |
