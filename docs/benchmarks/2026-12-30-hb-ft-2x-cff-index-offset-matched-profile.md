# CFF INDEX の offset を同じ release profile で再測定する

[root ADR 0342](../adr/0342-experiment-cff-index-fixed-width-offset-read.md) の最初の測定は対照と試行の release profile が異なった。試行を対照と同じ fat LTO、1 codegen unit、debug level 1 でビルドし直した。元の自前サイクル数 +5.0% の後退は再現せず、3 組の集計は −1.3% だった。対 HB サイクル数比の幾何平均は前後とも約 0.495 で、既存より速いと断定できないため、単独の採用は見送った。

## 出力と性能

固定 72 項目の対照・試行・HB の出力は前と同じ四方向で全バイト一致した。ハッシュなしで 3 組 75 項目ずつ測り、出力を作る 72 項目を集計した。

| 組 | 自前サイクル数の試行/対照 | 対照/HB | 試行/HB |
| ---: | ---: | ---: | ---: |
| 1 | 0.997 | 0.495 | 0.496 |
| 2 | 0.975 | 0.492 | 0.496 |
| 3 | 1.010 | 0.489 | 0.494 |

各項目の中央値から集計すると、自前サイクル数は 0.987、命令数は 0.999、HB 比は 0.494→0.495 だった。3 回とも HB の半分以下を満たす実項目は対照 31/72、試行 35/72。各プロセスの幾何平均は両版とも 0.50 以下だった。より大きい改善を確認した [root ADR 0347](../adr/0347-experiment-subset-second-wave-replay.md) の HB 比 0.438～0.439 は別の変更による値である。

- [バイト照合](../research/2026-12-30-hb-ft-2x/raw/cff-index-offset-fat-byte-comparison.tsv)・[集計](../research/2026-12-30-hb-ft-2x/raw/cff-index-offset-fat-aggregate.log)・[各組](../research/2026-12-30-hb-ft-2x/raw/cff-index-offset-fat-summary.tsv)・[項目別集計](../research/2026-12-30-hb-ft-2x/raw/cff-index-offset-fat-per-item-summary.tsv)
- [ビルド](../research/2026-12-30-hb-ft-2x/raw/cff-index-offset-fat-build.log)・[再実行コマンド](../research/2026-12-30-hb-ft-2x/paired-cff-index-offset-fat.zsh)・[ホスト負荷](../research/2026-12-30-hb-ft-2x/raw/cff-index-offset-fat-host-load.log)

## CPU プロファイル

Source Sans の 10 文字 retain-gids 条件を両版各 4 秒採取した。トップスタックの `HbIndex::get_at` は対照 186/3,120、試行 208/1,856 標本だった。サンプル期間の採取総数が異なるため、標本の差を処理時間の差とはみなさない。

- [対照](../research/2026-12-30-hb-ft-2x/raw/cff-index-offset-fat-sans10-control-profile.txt)・[試行](../research/2026-12-30-hb-ft-2x/raw/cff-index-offset-fat-sans10-trial-profile.txt)
