# 4 本の斜線分をまとめて整数 SIMD で走査する試行

直接ラスタ版の `675e3109` を対照とし、逐次スカラ、4 本をまとめて逐次処理する版、4 lane の NEON を使う版を比較した。環境は Apple M1 Max、macOS 27.0、rustc 1.100.1 だった。

100,000 組の 4 lane 入力で NEON とスカラの交点と次の状態が一致した。0、1、3、4、5 本の固定線分列で 262,144 セルすべてを照合した。既存の 60,000 件のランダム輪郭試験が通り、そのうち 3,000 件で 3 モードの画素も照合した。バッチ本体は 72 バイト、SIMD の 4 lane 状態は 352 バイトだった。作業領域確保後に各モードで 100 回描画し、追加の確保と再確保が 0 回であることを確認した。

32 本の斜線を主とする同じ輪郭を 100,000 回描画したウォーム時の経過時間は、逐次スカラ 17.47 μs、バッチスカラ 22.45 μs、SIMD 17.10 μs/描画だった。3 モードで全画素が一致した。

| 文字数 | 斜線分 | バッチ | 枠の充填率 | レーンのステップ使用率 | 同一ステップ内の重複セル更新 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 100 | 4,960 | 1,271 | 97.6% | 66.7% | 871 |
| 1,000 | 57,818 | 14,790 | 97.7% | 67.2% | 10,239 |
| 10,000 | 579,505 | 148,272 | 97.7% | 66.4% | 102,754 |

枠の充填率は斜線分数をバッチ数の 4 倍で割った値である。ステップ使用率はバッチ内の最長線分に 4 lane が追随すると仮定した枠の総数に対する、有効ステップの割合である。計数は性能計測と別のビルドで行った。

1,000 字の sofel 側のウォーム経路を 3 秒ずつ採取した。逐次版のトップスタック最多は `render_points_mode` の 669 標本、SIMD 版では `flush_batch` の 541 標本だった。

[マイクロベンチ](../research/2026-12-30-hb-ft-2x/raw/raster-batch-micro.txt)、[100 字の計数](../research/2026-12-30-hb-ft-2x/raw/raster-batch-stats-100.txt)、[1,000 字の計数](../research/2026-12-30-hb-ft-2x/raw/raster-batch-stats-1000.txt)、[10,000 字の計数](../research/2026-12-30-hb-ft-2x/raw/raster-batch-stats-10000.txt)、[逐次版プロファイル](../research/2026-12-30-hb-ft-2x/raw/raster-batch-scalar-profile.txt)、[SIMD 版プロファイル](../research/2026-12-30-hb-ft-2x/raw/raster-batch-batch-simd-profile.txt)。

RobotoFlex 48 px の個別描画でも、逐次版の `render_points_mode` がトップスタックに 466 回、SIMD 版の `flush_batch` が 786 回現れた。[逐次版の個別描画プロファイル](../research/2026-12-30-hb-ft-2x/raw/raster-batch-ft-scalar-profile.txt)、[SIMD 版の個別描画プロファイル](../research/2026-12-30-hb-ft-2x/raw/raster-batch-ft-batch-simd-profile.txt)。

## HarfBuzz+FreeType との文字列比較

32 ppem、非ヒント、ShapePlan 再利用時のウォーム 4 回の中央値を使った。各モードで HarfBuzz+FreeType と同一プロセスで交互に実行した。全モードで HarfBuzz+FreeType と 100 字の全 6 行がピクセル単位で一致した。1,000 字と 10,000 字はそれぞれ 51/52 行、589/597 行が一致した。

| 文字数 | バッチスカラのサイクル数比 | SIMD のサイクル数比 | SIMD の命令数比 | SIMD の HB+FT サイクル数比 |
| --- | ---: | ---: | ---: | ---: |
| 100 | 0.860 | 0.843 | 1.138 | 0.664 |
| 1,000 | 1.020 | 1.110 | 1.180 | 0.683 |
| 10,000 | 1.083 | 1.013 | 1.165 | 0.655 |

前後比の分母は逐次スカラである。100 字は HB+FT 比 0.50 を超え、長い 2 入力には出力差があった。SIMD 版の命令数は 3 入力とも増えた。

[逐次版の 100 字](../research/2026-12-30-hb-ft-2x/raw/raster-batch-string-scalar-100.tsv)、[SIMD 版の 100 字](../research/2026-12-30-hb-ft-2x/raw/raster-batch-string-batch-simd-100.tsv)、[1,000 字](../research/2026-12-30-hb-ft-2x/raw/raster-batch-string-batch-simd-1000.tsv)、[10,000 字](../research/2026-12-30-hb-ft-2x/raw/raster-batch-string-batch-simd-10000.tsv)、[SIMD 版の画素照合](../research/2026-12-30-hb-ft-2x/raw/raster-batch-string-batch-simd-verify.out)。

## FreeType との個別比較

通常の 12、48、96 px の描画 37 項目を各モードで 3 回計測した。3 モードとも `--once` の検査を通過した。FreeType `37515cf5` との比較がある 31 項目で、サイクル数比 0.50 以下は逐次版の 14/31 から、バッチスカラで 11/31、SIMD で 9/31 に減った。

| 方式 | 逐次版に対するサイクル数比 | 逐次版に対する命令数比 | FT に対するサイクル数比 |
| --- | ---: | ---: | ---: |
| 逐次スカラ | 1.000 | 1.000 | 0.522 |
| バッチスカラ | 1.048 | 1.038 | 0.553 |
| SIMD | 1.075 | 1.131 | 0.567 |

比は項目別の反復中央値の幾何平均である。プロファイルを採取した RobotoFlex 48 px では、SIMD 版のサイクル数が逐次版に対して 15.1% 増えた。個別比較の達成数が減少し、文字列比較も 2 倍速に届かなかったため、この実装は採用しない。

[バッチスカラ 37 項目](../research/2026-12-30-hb-ft-2x/raw/raster-batch-batch-scalar-summary.tsv)、[SIMD 37 項目](../research/2026-12-30-hb-ft-2x/raw/raster-batch-batch-simd-summary.tsv)。
