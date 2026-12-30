# 直接ラスタの配置倍率を 1 と 4 に特化する

2026-12-30 に Apple M1 Max、macOS 27.0、rustc 1.100.1 で、FT 互換経路の固定入力を使った。直接ラスタの入力検査の後、倍率 1 と 4 を定数引数として輪郭分解へ渡した。描画前の倍率一致検査は維持した。乱数輪郭 60,000 ケース、範囲外と大きいボックス、倍率不一致の 3 テストが通った。

両版の全 3 プロセスで、100、1,000、10,000 字のうちそれぞれ 5/6、40/52、440/597 行が HB+FT と位置・画素まで一致した。標準 QoS で warm のバッチを 32、8、2 回とした。表は CPU サイクル数比のプロセス中央値で、命令数と比較相手のサイクル数は生ログの集計にある。

| 文字数 | 試行 / 対照 | 対照 / HB+FT | 試行 / HB+FT | 試行の命令数 / 対照 |
| --- | ---: | ---: | ---: | ---: |
| 100 | 0.971 | 0.464 | 0.452 | 0.998 |
| 1,000 | 0.982 | 0.574 | 0.557 | 0.998 |
| 10,000 | 0.990 | 0.596 | 0.605 | 0.998 |

100 字の試行の HB+FT 比は 0.446、0.452、0.527 だった。1,000 字の 3 回とも 0.50 を超え、10,000 字では HB+FT 比の中央値が上がった。 この試行の採用は見送った。

固定 1,000 字の自前描画を 4 秒、1 ms 間隔で採取した。トップスタックで `render_points` は対照 1,367/3,131、試行 1,060/2,575 標本と両方で最多だった。採取総数と実行時のホスト負荷が異なるため、これらの比率から倍率特化の削減時間は求めない。

- [100 字](../research/2026-12-30-hb-ft-2x/raw/raster-placement-scale-summary-100.txt)、[1,000 字](../research/2026-12-30-hb-ft-2x/raw/raster-placement-scale-summary-1000.txt)、[10,000 字](../research/2026-12-30-hb-ft-2x/raw/raster-placement-scale-summary-10000.txt)の反復集計
- [テストログ](../research/2026-12-30-hb-ft-2x/raw/raster-placement-scale-tests.log)と[試行差分](../research/2026-12-30-hb-ft-2x/raster-placement-scale-trial.patch)
- [対照の CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/raster-placement-scale-control-profile.txt)と[試行版の CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/raster-placement-scale-trial-profile.txt)
