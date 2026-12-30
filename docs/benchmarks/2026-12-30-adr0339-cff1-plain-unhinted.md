# root [ADR 0339](../adr/0339-experiment-cff1-plain-unhinted-outline.md): CFF1 ヒントなし短縮解釈器

固定 root [ADR 0325](../adr/0325-experiment-stacked-native-and-subset.md) 試行版を対照に、CFF1 static の unhinted draw/load だけを短縮した。SourceSansPro 1942 glyph の 32/96 ppem の bitmap 3884件は、既存 full interpreter と寸法・全画素が一致した。固定全件 `--once` の stderr 各425行も一致した。後続の[root ADR 0345 診断](../research/2026-12-30-hb-ft-2x/cff1-ft-exact-0345.md)では3フォント全13,119 glyphについて、対照・試行の unscaled/48px outline 全命令と48px raster 全画素が FreeType v40 に一致した。HB outline は出力照合をしない throughput 比である。

| 対象 | 試行/対照 cycles | 試行/対照 instructions | 対照→試行 FT cycles 比 | 対照→試行 HB cycles 比 |
| --- | ---: | ---: | ---: | ---: |
| SourceSansPro outline unscaled | 0.413 | 0.368 | 0.575→0.238 | 1.369→0.563 |
| SourceSansPro outline 48px | 0.442 | 0.385 | 0.564→0.242 | 1.392→0.612 |
| SourceSansPro raster 48px | 0.732 | 0.689 | 0.500→0.319 | 参照なし |
| NotoSerifMyanmar outline unscaled / 48px | 0.390 / 0.416 | 0.352 / 0.373 | 0.775→0.299 / 0.753→0.312 | 1.378→0.536 / 1.409→0.587 |
| SourceHanSans subset outline unscaled / 48px | 0.379 / 0.446 | 0.335 / 0.356 | 0.655→0.244 / 0.596→0.259 | 1.568→0.590 / 1.467→0.609 |

各版3プロセス、48項目、150ms/項目の paired cycles/instructionsの中央値を使った。FT比は各版の中央値同士の集約比である。[3組それぞれのFT比](../research/2026-12-30-hb-ft-2x/raw/cff1-plain-unhinted-ft-ranges.tsv)は9条件すべて0.5以下だった。[全行集計](../research/2026-12-30-hb-ft-2x/raw/cff1-plain-unhinted-summary.tsv)、[測定スクリプト](../research/2026-12-30-hb-ft-2x/raw/cff1-plain-unhinted-0339-paired.zsh)、[ホスト負荷](../research/2026-12-30-hb-ft-2x/raw/cff1-plain-unhinted-host-load.log)を保存した。CPU sample は SourceSans `raster 48px` の sofel-only に揃え、main thread 3346→2594標本、旧 `interpret` 742標本から新 `plain_outline` 709標本へ経路が移った。[対照 profile](../research/2026-12-30-hb-ft-2x/raw/cff1-plain-unhinted-base-cpu-profile.txt)と[試行 profile](../research/2026-12-30-hb-ft-2x/raw/cff1-plain-unhinted-trial-cpu-profile.txt)を保存した。

診断・失敗・正しさの詳細は[research](../research/2026-12-30-hb-ft-2x/cff1-plain-unhinted-0339.md)に残した。[直接照合](../research/2026-12-30-hb-ft-2x/cff1-ft-exact-0345.md)を通った3フォント×3条件のFT比はすべて0.5以下であり、出力同等の性能達成9条件に算入できる。32/96 ppemのFT直接画像照合とHB outlineの出力一致は未検証である。
