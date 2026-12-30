# 新規作業領域での輪郭保持なしの描画

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。[root ADR 0365](../adr/0365-experiment-cold-without-geometry-retention.md) では root [ADR 0351](../adr/0351-experiment-cold-integrated-profile.md) の同じバイナリで、輪郭保持を有効にした対照と無効にした試行を比較した。固定 100、1,000、10,000 字の 5、40、440 行は、前後とも HB+FT と glyph・描画位置・寸法・全画素が一致した。前後の共通入力と照合結果の差分は 0 バイトだった。新規 face・plan・描画領域で各プロセス 12 ラウンドを採り、前後の 3 組のうち第 2 組は試行を先に実行した。

| 文字数 | 自前サイクル数比 | 自前命令数比 | 対照の対 HB+FT サイクル数比 | 試行の対 HB+FT サイクル数比 |
| ---: | ---: | ---: | --- | --- |
| 100 | 1.013 | 0.979 | 0.872 / 0.858 / 0.850 | 0.729 / 0.779 / 0.782 |
| 1,000 | 0.970 | 0.981 | 0.681 / 0.733 / 0.731 | 0.710 / 0.731 / 0.699 |
| 10,000 | 0.948 | 0.980 | 0.719 / 0.730 / 0.720 | 0.700 / 0.680 / 0.675 |

自前の比は各組の中央値の比を 3 組で中央値にした。10,000 字はサイクル数が 5.2%、命令数が 2.0% 減った。単発で輪郭を保持しない場合でも HB+FT のサイクル数半減には届かなかった。warm の保持を切り替える変更はこの試行には含めていない。

1,000 字と 10,000 字を前後で各 4 秒採取した。10,000 字では主スレッドで対照 3,212 標本、試行 3,192 標本。最大のトップスタックは `render_points` で 707 / 855 標本だった。小さい確保 `_xzm_xzone_malloc_tiny` は対照のトップスタックに 88 標本あり、試行では上位 10 項目から外れた。1,000 字でも同様に対照の 124 標本が試行の上位 8 項目から外れた。プロファイルには各ラウンド後の破棄も含むため、費用の比は表の対応する計時から求めた。

- [対照集計](../research/2026-12-30-hb-ft-2x/raw/cold-without-geometry-retention-control-summary.tsv)、[試行集計](../research/2026-12-30-hb-ft-2x/raw/cold-without-geometry-retention-trial-summary.tsv)、[実行手順](../research/2026-12-30-hb-ft-2x/run-cold-without-geometry-retention.zsh)
- 1,000 字の[対照](../research/2026-12-30-hb-ft-2x/raw/cold-without-geometry-retention-control-profile-1000.txt)と[試行](../research/2026-12-30-hb-ft-2x/raw/cold-without-geometry-retention-trial-profile-1000.txt)
- 10,000 字の[対照](../research/2026-12-30-hb-ft-2x/raw/cold-without-geometry-retention-control-profile-10000.txt)と[試行](../research/2026-12-30-hb-ft-2x/raw/cold-without-geometry-retention-trial-profile-10000.txt)
