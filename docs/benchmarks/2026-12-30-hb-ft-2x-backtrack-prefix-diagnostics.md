# backtrack の先頭判定と失敗の位置

`675e3109` の固定 Gulzar と Duployan 入力で、compiled flat/u16 の経路を計装した。Apple M1 Max、macOS 27.0、rustc 1.100.1 で動かした。全行について HarfBuzz との出力差と、診断の有無による出力差はどちらも 0 だった。

| 入力 | 行数 | flat の試行 | backtrack 到達 | 先頭不一致 | 先頭走査終了 | 先頭までの input / lookahead 比較 | 表容量超過 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Gulzar | 923 | 4,146,623 | 190,391 | 120,138 | 0 | 135,105 / 80,750 | 0 |
| Duployan | 27 | 1,110,713 | 1,110,704 | 658,836 | 337 | 0 / 517 | 701,441 |

行ごとに保持したキーでは、完全一致するキーの再観測と、キー内で結果または境界が異なる観測はどちらも 0 件だった。Gulzar は 123,198 キー、Duployan は 51,520 キーを保持した。行ごとの固定表は 4,096 slot、589,824 バイトだった。

キーは適用順を維持するため、lookup、subtable、規則、位置、matcher と、保守的に進めるバッファの世代を含む。Duployan では表の上限で保持できなかった観測が多い。記録できたキーの結果だけでは、異なる規則への比較の共有や、計装していない trie 経路の高速化を評価できない。この診断を根拠とした先頭判定キャッシュの実装は保留した。

通常ビルドの性能と CPU プロファイルには同じ固定入力を使った試行 23 の結果を用いた。今回の診断版の処理時間は、それらの性能値へ含めていない。

[Gulzar の計数](../research/2026-12-30-hb-ft-2x/raw/backtrack-diagnostics-Gulzar-Regular-counts.tsv)、[Duployan の計数](../research/2026-12-30-hb-ft-2x/raw/backtrack-diagnostics-NotoSansDuployan-Regular-counts.tsv)、[Gulzar の境界ログ](../research/2026-12-30-hb-ft-2x/raw/backtrack-diagnostics-Gulzar-Regular-prefix.tsv.gz)、[Duployan の境界ログ](../research/2026-12-30-hb-ft-2x/raw/backtrack-diagnostics-NotoSansDuployan-Regular-prefix.tsv.gz)、[通常版の計測と CPU プロファイル](2026-12-30-hb-ft-2x-shaping-diagnostics.md)。
