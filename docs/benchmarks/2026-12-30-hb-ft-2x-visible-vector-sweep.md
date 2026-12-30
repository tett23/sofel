# NEON sweep で表示領域のセルだけを画素へ変換する

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。フォント別保持、直接ラスタ描画と重ならない行のコピーを使った条件で、NEON の通常グレースケール sweep の右余白の扱いだけを変えた。

幅 1～64 の 3 行の差分セルに非ゼロ値を入れ、両 fill rule の表示バイトとクリア後のセルを scalar 参照に照合した。既存 60,000 例の点列比較と範囲外のテストを含め、3 件が通った。100、1,000、10,000 字の 655 行は通常版と全バイト一致した。HB+FT とは 6/6、51/52、589/597 行が一致した。

| 固定 100 字 | 対照 | 変更後 |
| --- | ---: | ---: |
| cold の自前サイクル数 | 1,352,729 | 1,387,184 |
| warm の自前サイクル数 | 745,618 | 837,656 |
| warm の自前命令数 | 2,358,581 | 2,348,545 |
| warm の自前経過時間（ns） | 399,250 | 489,250 |
| warm の HB+FT に対するサイクル数比 | 0.612 | 0.450 |

ペア計測を交互に 3 プロセス実行した。表は各プロセスの測定の中央値を取り、その中央値を示す。変更後の HB+FT 比は 0.450、0.431、0.647 だった。HB+FT のサイクル数は実行間でも変動し、変更後の自前のサイクル数中央値は 12.3% 増えた。0.50 以下の 2 回を最適化の達成とは数えず、この実装は採用を見送る。

CPU サンプルでは `sweep_deltas` のトップスタックが対照で 117/2,098、変更後に 49/1,521 だった。32 行の合成差分を直接渡すカーネル単体の経過時間は、幅 7 で 253→101 ns、幅 24 で 309→245 ns、幅 32 で 372→533 ns だった。幅ごとに 10,000 回を計時した 3 プロセスの中央値であり、プロセス間で変動があった。最初は Cargo のテスト実行ファイルの出力先を誤ったため、Cargo が示したパスで対照と試行の計測を取り直した。

- [100 字の全プロセス集計](../research/2026-12-30-hb-ft-2x/raw/visible-vector-sweep-summary.tsv)
- [カーネル単体の計測](../research/2026-12-30-hb-ft-2x/raw/visible-vector-sweep-micro-summary.tsv)
- [画像比較](../research/2026-12-30-hb-ft-2x/raw/visible-vector-sweep-byte-comparison.txt)と[テスト](../research/2026-12-30-hb-ft-2x/raw/visible-vector-sweep-tests.log)
- [対照のプロファイル](../research/2026-12-30-hb-ft-2x/raw/visible-vector-sweep-control-profile.txt)と[変更後のプロファイル](../research/2026-12-30-hb-ft-2x/raw/visible-vector-sweep-trial-profile.txt)
- [隔離差分](../research/2026-12-30-hb-ft-2x/visible-vector-sweep-trial.patch)
