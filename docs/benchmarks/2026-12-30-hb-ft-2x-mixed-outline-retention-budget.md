# 混在文字列の輪郭保持上限を 6 MiB にする試行

[root ADR 0357](../adr/0357-experiment-mixed-outline-retention-budget.md) では、glyf と CFF1 が共有する輪郭保持の上限を 4 MiB から 6 MiB に変えた。10,000 字のうち 523 行で、位置と画像の全出力を HB+FT と照合した。試行の warm サイクル数は 3 回とも HB+FT の 0.458～0.473 だった。

## 比較条件

比較した差分は保持上限のバイト数、格納数、索引スロット数の 3 定数。描画と設定は前後で共通。対照・試行の release profile を照合し、実行体と依存 crate が一致した。衝突・探索上限・キー・世代・容量のテストは 2/2 通過した。固定 5、48、523 行の glyph・cluster・位置と全画素が、各版の冷・暖の照合で HB+FT と一致した。

- [差分](../research/2026-12-30-hb-ft-2x/mixed-outline-retention-budget-trial.patch)・[テスト](../research/2026-12-30-hb-ft-2x/raw/mixed-outline-retention-budget-tests.log)・[対照の照合](../research/2026-12-30-hb-ft-2x/raw/mixed-outline-retention-budget-control-verify.out)・[試行の照合](../research/2026-12-30-hb-ft-2x/raw/mixed-outline-retention-budget-trial-verify.out)

## ベンチマーク

標準 QoS で対照・試行を 3 組交互に測った。表の比はプロセスごとの中央値を求めた後、3 プロセスの中央値を取った。warm は 12 ラウンド、cold は 1 ラウンド。試行の 100 字、1,000 字、10,000 字はいずれも、3 プロセスすべてで warm サイクル数比が 0.50 以下だった。cold の比は全サイズで 0.50 を超えた。

| 元の文字数 | 行 | warm 対 HB+FT | 試行の 3 回の範囲 | cold 対 HB+FT |
| ---: | ---: | ---: | ---: | ---: |
| 100 | 5 | 0.366 → 0.355 | 0.352～0.366 | 0.859 → 0.813 |
| 1,000 | 48 | 0.450 → 0.438 | 0.437～0.441 | 0.780 → 0.762 |
| 10,000 | 523 | 0.500 → 0.469 | 0.458～0.473 | 0.766 → 0.824 |

10,000 字の自前 warm のサイクル数中央値は 81.8M → 78.1M、命令数中央値は 231.7M → 218.0M だった。自前の warm 壁時計中央値は 131.7 ms → 193.6 ms と増えた。試行のホスト負荷平均は 400 前後で、同じ C 参照側の壁時計中央値も 270.1 ms → 450.4 ms へ増えた。この環境で経過時間の短縮までは確認していない。

- [100 字集計](../research/2026-12-30-hb-ft-2x/raw/mixed-outline-retention-budget-summary-100.tsv)・[1,000 字集計](../research/2026-12-30-hb-ft-2x/raw/mixed-outline-retention-budget-summary-1000.tsv)・[10,000 字集計](../research/2026-12-30-hb-ft-2x/raw/mixed-outline-retention-budget-summary-10000.tsv)
- [実行スクリプト](../research/2026-12-30-hb-ft-2x/run-mixed-outline-retention-budget.zsh)・[ホスト負荷](../research/2026-12-30-hb-ft-2x/raw/mixed-outline-retention-budget-host.log)

## 保持容量とプロファイル

10,000 字で保持する輪郭が 6,824 → 8,512 件に増え、索引・輪郭の保持バイト数は 4,194,295 → 5,430,883 B になった。warm の 206,808 回の照会のうち、対照 165,984 回、試行 206,808 回が保持済み輪郭を選んだ。直接ラスタ非対応の fallback は累計で各版 361 回。100 字・1,000 字の保持件数は変わらず、索引と管理領域のみ 393,216 B 増えた。

10,000 字の CPU sample は対照・試行を各 4 秒採取した。`render_points` は 1,229/2,978 と 917/2,504 標本で、両版で最も多いトップスタックだった。保持の診断は別プロセスで行い、プロファイルの標本数をサイクル数比に換算していない。

- [対照診断](../research/2026-12-30-hb-ft-2x/raw/mixed-outline-retention-budget-control-diagnostic.err)・[試行診断](../research/2026-12-30-hb-ft-2x/raw/mixed-outline-retention-budget-trial-diagnostic.err)・[対照 CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/mixed-outline-retention-budget-control-profile-10000.txt)・[試行 CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/mixed-outline-retention-budget-trial-profile-10000.txt)
