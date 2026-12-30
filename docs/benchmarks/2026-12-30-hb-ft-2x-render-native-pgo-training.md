# 同じ文字列描画の別入力で訓練した PGO

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1、LLVM 23.1.5。固定 100、1,000、10,000 字の計 655 行と別のフォントバイト列・行テキストを使い、実測と同じ retained ShapePlan、レイアウト保持、ラスタと行合成の入口を訓練した。訓練は 3 バッチ、計 1,742 行・30,000 字・203 ファイル・338 face。各バッチを 120 回描画した。評価側は 200 ファイル・269 face。ファイルバイト列が同一のものと同じテキストを訓練から除き、保存したマニフェストでもパスとコードポイント列の重複が 0 件だった。

初回は抽出済みの訓練候補から評価フォントを除くと最低件数の 1,000 字を下回ったため、候補プールから先に除くよう変更した。変更後の計測に初回の不完全なプロファイルは混ぜていない。PGO 使用ビルドの未収集関数の警告は 786 件。PGO 版の実行ファイルは 5,393,592 バイト、対照は 4,930,648 バイトだった。通常版と PGO 版で全 655 行の画像がバイト単位で一致し、HB+FT とも 100 字の全 6 行が一致した。

| 100 字 | 対照 | PGO |
| --- | ---: | ---: |
| cold の自前サイクル数 | 1,228,817 | 994,419 |
| cold の自前命令数 | 4,791,689 | 3,993,218 |
| warm の自前サイクル数 | 787,418 | 822,711 |
| warm の自前命令数 | 2,358,673 | 2,224,075 |
| warm の HB+FT に対するサイクル数比 | 0.615 | 0.480 |

各条件 3 プロセスを実行順を交替して測り、プロセス内中央値の中央値を示した。PGO 版の対 HB+FT の warm 比は 0.617、0.480、0.417。中央値は 0.50 を下回ったが、自前の warm サイクル数は 4.5% 増え、参照側の変動もあるため、2 倍速を確認したとは数えない。自前命令数は cold で 16.7%、warm で 5.7% 減った。通常と PGO の CPU プロファイルの最多トップスタックは `render_points` で、611/1,610 と 942/1,769 標本だった。PGO 版ではアウトライン load のインライン化が変わり、構成比をそのまま個別関数の所要時間比には使えない。

- [訓練と評価の分離](../research/2026-12-30-hb-ft-2x/raw/render-native-pgo-split-summary.tsv)、[訓練ログ](../research/2026-12-30-hb-ft-2x/raw/render-native-pgo-train.err)、[LLVM プロファイル](../research/2026-12-30-hb-ft-2x/raw/render-native-pgo.profdata.gz)
- [100 字の全プロセス集計](../research/2026-12-30-hb-ft-2x/raw/render-native-pgo-summary.tsv)と[画像比較](../research/2026-12-30-hb-ft-2x/raw/render-native-pgo-byte-comparison.txt)
- [対照のプロファイル](../research/2026-12-30-hb-ft-2x/raw/render-native-pgo-control-profile.txt)と[PGO のプロファイル](../research/2026-12-30-hb-ft-2x/raw/render-native-pgo-trial-profile.txt)
- [訓練用の差分](../research/2026-12-30-hb-ft-2x/render-native-pgo-training.patch)
