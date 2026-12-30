# 少数文字サブセットの先行改善を公開 Object 互換版へ重ねる

root [ADR 0337](../adr/0337-experiment-subset-prepared-cff-and-cmap-replay.md) では、root [ADR 0322](../adr/0322-experiment-subset-output-hash-outside-timing.md) の試行版へ `6b73da8f..1731fd61` の `sofel-subset` と CFF read の 20 ファイルを移植した。serializer の実装と公開 Object API は対照と同じである。Apple M1 Max、macOS 27.0、rustc 1.100.1、fat LTO、1 codegen unit の release ビルドで、同じ HarfBuzz・FreeType 静的ライブラリを使った。

`cargo test --offline -j2 -p sofel-subset` は 404 件、`sofel-write --test serialize` は 14 件が通った。既存の確保条件も通った。固定 72 実出力について、対照 Rust／HB、試行 Rust／HB、Rust の対照／試行、HB の対照／試行の 288 比較は全バイト一致した。両版の `--once` の進捗も一致した。

## 性能

出力生成・長さの消費・解放を計時し、FNV-1a は計時外に置いた。各版 3 プロセスの固定 75 項目を測った。第2組は対照と試行の順を反転した。表は前処理 3 項目を除く実出力 72 項目の比の幾何平均である。項目ごとに 3 組の中央値を使用した。

| 対象 | 自前 cycles 試行／対照 | 自前命令数 試行／対照 | cycles 対照／HB | cycles 試行／HB | 試行が3回すべて HB の 0.50 以下 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 実出力 72 項目 | 0.8643 | 0.8799 | 0.5773 | 0.5012 | 34/72 |
| Roboto 42 glyph、retain-gids | 0.3564 | 0.5054 | 1.3091 | 0.4846 | 1/1 |
| Source Sans 10 文字、retain-gids | 0.3724 | 0.4749 | 1.7948 | 0.6841 | 0/1 |
| Source Han Sans 10 文字、retain-gids | 0.7869 | 0.8113 | 1.4987 | 1.1469 | 0/1 |

試行の 72 項目の対 HB 幾何平均は、プロセスごとに 0.4965、0.5020、0.5007 だった。全 72 項目では、3 回で再現する 2 倍速には達しなかった。元の試行に対する固定実出力のサイクル数は 13.6% 減り、参照の半分以下を 3 回とも満たす件数は 29→34/72 だった。実出力で自前サイクル数が 10% を超えて増えた項目はなかった。

## CPU プロファイル

前後各 4 秒、1 ms 間隔の sofel-only のプロファイルを採った。Source Sans 10 文字 retain-gids の主スレッドの `SidMap::add` は対照 702/2,496、試行 88/1,889 標本だった。Roboto 42 glyph retain-gids の対照では `populate_unicodes` が 589/2,532、`collect_mapping` が 544/2,532 標本、試行では両者とも表の上位から外れた。個々の差分の速度は切り分けていない。

- [72 項目のバイト照合](../research/2026-12-30-hb-ft-2x/raw/subset-prepared-replay-byte-comparison.tsv)、[subset テスト](../research/2026-12-30-hb-ft-2x/raw/subset-prepared-replay-tests.log)、[serializer テスト](../research/2026-12-30-hb-ft-2x/raw/subset-prepared-replay-write-tests.log)
- [項目別集計](../research/2026-12-30-hb-ft-2x/raw/subset-prepared-replay-summary.tsv)、[計測時の負荷](../research/2026-12-30-hb-ft-2x/raw/subset-prepared-replay-host-load.log)、[実行スクリプト](../research/2026-12-30-hb-ft-2x/paired-subset-prepared-replay.zsh)
- Source Sans [対照](../research/2026-12-30-hb-ft-2x/raw/subset-prepared-replay-sans10-control-profile.txt) と [試行](../research/2026-12-30-hb-ft-2x/raw/subset-prepared-replay-sans10-trial-profile.txt)、Roboto [対照](../research/2026-12-30-hb-ft-2x/raw/subset-prepared-replay-roboto42-control-profile.txt) と [試行](../research/2026-12-30-hb-ft-2x/raw/subset-prepared-replay-roboto42-trial-profile.txt)
