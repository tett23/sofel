# cmap の定幅 group record をまとめて検証する試行

[root ADR 0359](../adr/0359-experiment-cmap-group-record-scan.md) では、cmap format 8・12・13 の group を 12 バイトのレコードとして読み取った。固定 10,000 字の fresh 処理で自前サイクル数の組ごとの比の中央値は 0.963、1,000 字では 1.003 だった。HB+FT の半分以下には届かなかった。

## 確認した出力

旧 group 検証との合成差分テストでは、各切断長、複数のオフセット、format 13 のフラグ、glyph 数の有無と複数の境界、format 8 の bit を変更して診断の順序と値を比較した。固定 5/40/440 行は双方の位置、形状、画像の全画素が HB+FT と一致した。

- [独立差分](../research/2026-12-30-hb-ft-2x/cmap-group-record-scan-trial.patch)・[差分テスト](../research/2026-12-30-hb-ft-2x/raw/cmap-group-record-scan-differential.log)・[既存 cmap と validator のテスト](../research/2026-12-30-hb-ft-2x/raw/cmap-group-record-scan-tests.log)
- [対照の出力照合](../research/2026-12-30-hb-ft-2x/raw/cmap-group-record-scan-control-verify.out)・[試行の出力照合](../research/2026-12-30-hb-ft-2x/raw/cmap-group-record-scan-trial-verify.out)

## ベンチマークと CPU プロファイル

root [ADR 0351](../adr/0351-experiment-cold-integrated-profile.md) と同じ新規作業領域の 12 ラウンドで 3 組を交互に採った。時間と命令・サイクル数は対応するラウンドの中央値を求めた。自前の列は組ごとの試行/対照の中央値、HB+FT は対参照の比の中央値である。計測の 1 分ホスト負荷平均は 461～487 だった。

| 文字数 | 自前サイクル数 | 自前命令数 | 自前経過時間 | サイクル数の対 HB+FT |
| ---: | ---: | ---: | ---: | ---: |
| 100 | 1.097 | 0.919 | 0.969 | 0.814 → 0.824 |
| 1,000 | 1.003 | 0.943 | 1.282 | 0.716 → 0.725 |
| 10,000 | 0.963 | 0.973 | 0.486 | 0.740 → 0.721 |

経過時間とサイクル数は同方向に変化しない条件があり、壁時計の短縮を再現できたとは判断しない。1,000 字の 4 秒の CPU sample で `check_groups` は対照 203/3,190 標本、試行 92/2,810 標本だった。検証関数の割合は減り、命令数も減ったが、1,000 字全体のサイクル数では改善を確認できなかった。

- [対照の集計](../research/2026-12-30-hb-ft-2x/raw/cmap-group-record-scan-control-summary.tsv)・[試行の集計](../research/2026-12-30-hb-ft-2x/raw/cmap-group-record-scan-trial-summary.tsv)・[時刻とホスト負荷](../research/2026-12-30-hb-ft-2x/raw/cmap-group-record-scan-host.log)・[実行スクリプト](../research/2026-12-30-hb-ft-2x/run-cmap-group-record-scan.zsh)
- [対照 CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/cmap-group-record-scan-control-profile-1000.txt)・[試行 CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/cmap-group-record-scan-trial-profile-1000.txt)
