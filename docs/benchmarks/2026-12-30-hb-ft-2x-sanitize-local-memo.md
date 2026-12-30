# レイアウト検証内の subtable 再訪を計数する

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。固定 4 フォントの先頭行で新しい ShapePlan を作り、1 回のレイアウト検証で同じ基底 offset、スライス長、GSUB/GPOS、実効 lookup type の組に再訪した回数を計った。

| 入力 | 呼び出し | 一意 | 再訪 | 再訪に対応する成功時の budget 消費 |
| --- | ---: | ---: | ---: | ---: |
| Roboto | 78 | 78 | 0 | 0/91,595 |
| Noto Sans Devanagari | 152 | 150 | 2 | 32/37,946 |
| Gulzar | 5,176 | 5,138 | 38 | 103,510/1,320,392 |
| Noto Sans Duployan | 5,539 | 5,539 | 0 | 0/1,072,780 |

再訪は合計 40/10,945 回（0.365%）。Gulzar の再訪に対応する操作 budget は総量の 7.84% だった。budget は CPU 時間の測定値と単位が異なる。最初の 4,096 枠の診断表では 2 フォントで容量を越えたため、16,384 枠・393,216 バイトに広げて測り直した。上表は容量超過 0 件の再計測。今回の再訪量に基づき、検証結果の memo は実装を見送った。

Gulzar は診断あり・なしそれぞれの debug ビルドで 923 行の HB との出力照合が通った。新規構築の 30 秒反復は、診断なしが 604 回・平均 50.07 ms、診断ありは 446 回・平均 67.36 ms。異なる時刻の各 1 回であり、診断コストの目安に用いた。診断なしにも計数機能を有効にしていない薄いラッパーは残る。診断版の CPU サンプルは `sanitize::lookups::inspect` 以下に 1,775 標本を含んだ。通常版の CPU スタックは同じ入力を使った先行 release 計測を参照する。

- [最初の計数](../research/2026-12-30-hb-ft-2x/raw/sanitize-memo-probe-first.txt)と[容量を広げた再計数](../research/2026-12-30-hb-ft-2x/raw/sanitize-memo-probe-full.txt)
- [診断なしの計時](../research/2026-12-30-hb-ft-2x/raw/sanitize-memo-baseline-profile.out)と[診断ありの計時](../research/2026-12-30-hb-ft-2x/raw/sanitize-memo-diagnostic-profile.out)
- [診断ありの CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/sanitize-memo-diagnostic-profile.txt)と[先行 release 計測](2026-12-30-hb-ft-2x-cold-plan-profile.md)
- [診断差分](../research/2026-12-30-hb-ft-2x/sanitize-memo-diagnostics-trial.patch)
