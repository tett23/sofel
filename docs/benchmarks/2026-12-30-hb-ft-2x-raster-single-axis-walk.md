# 直接ラスタで複数のセル境界を一方向だけに越える辺

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。フォント別保持と行コピーを含む固定の 100 字で、一方向だけを越える斜辺に単一軸のループを使う変更を比較した。既存の符号判定を変えず、一方向と確認できた辺だけを特化した。

60,000 件の random 輪郭と既存の範囲外テストに加え、四象限・端点境界・単一交差・両軸交差で変更前後の差分セル全体を照合した。すべて一致した。100、1,000、10,000 字に含まれる sofel の全 655 行の画像も切り替え前後で全バイト一致し、100 字の 6 行は HB+FT と一致した。

| 固定 100 字の warm | 対照 | 一方向特化 |
| --- | ---: | ---: |
| sofel サイクル数 | 791,460 | 846,983 |
| sofel 命令数 | 2,358,606 | 2,505,043 |
| sofel 経過時間（ns） | 450,334 | 481,250 |
| HB+FT に対するサイクル数比 | 0.622 | 0.655 |
| バイナリサイズ（バイト） | 4,910,520 | 4,960,104 |

各条件を交互に 3 プロセス実行し、warm の各プロセス内中央値の中央値を示す。sofel のサイクル数は 7.0%、命令数は 6.2% 増えた。単一軸を選ぶ固定カーネル 3 反復の経過時間は特化前 31.4～55.3 ms、特化後 8.6～56.8 ms と変動し、全体の CPU カウンターを採否に使った。両版で `render_points` が CPU プロファイルの最多トップスタックだった。対照 502/1,117 標本、特化 769/1,718 標本。今回の範囲では採用を見送る。

- [100 字の集計](../research/2026-12-30-hb-ft-2x/raw/single-axis-walk-summary.tsv)と[画像比較](../research/2026-12-30-hb-ft-2x/raw/single-axis-walk-byte-comparison.txt)
- [輪郭テスト](../research/2026-12-30-hb-ft-2x/raw/single-axis-walk-tests.log)と[セル差分テスト・カーネル計時](../research/2026-12-30-hb-ft-2x/raw/single-axis-walk-unit.log)
- [対照のプロファイル](../research/2026-12-30-hb-ft-2x/raw/single-axis-walk-control-profile.txt)と[特化後のプロファイル](../research/2026-12-30-hb-ft-2x/raw/single-axis-walk-trial-profile.txt)
- [試行差分](../research/2026-12-30-hb-ft-2x/single-axis-walk-trial.patch)
