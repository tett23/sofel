# Coverage の narrow 形式を一括で追記する

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1、fat LTO、1 codegen unit。既存の `Serializer` と Object を維持し、narrow Coverage の big-endian 16-bit 値を一括追記した。作業領域のピークは一括操作の終了時に 1 回更新する。任意の iterator が途中で panic した場合も、Drop ガードが実際に残ったバイト数を使ってピークを更新する。境界、空、error、snapshot、途中 panic の試験と no_std のビルド検査が通った。

固定 75 項目の `--once` が終了コード 0。実 subset 出力がある 72 項目は全バイト一致し、出力のない preprocess 3 項目も同じ marker を返した。対照と試行を各 3 プロセス、順番を交替して測った。

| 項目 | 試行/対照のサイクル数比 |
| --- | ---: |
| 全 75 項目 | 1.0136 |
| cold 6 項目 | 1.0433 |
| prepared 66 項目 | 1.0095 |
| preprocess 3 項目 | 1.0450 |

各項目の中央値から幾何平均を求めた。全項目の命令数比は 0.9953、経過時間比は 1.4295 だった。HB に対するサイクル数比の幾何平均は 0.906→0.901、比 0.50 以下は両版 2/75 件だった。自前のサイクル数が微増したため採用を見送った。Noto Nastaliq Urdu の subset で `Sub::coverage` を両版の CPU プロファイルで確認した。対照 2,672 標本、試行 592 標本と採取数が異なるため、スタックの位置づけに使った。

- [75 項目の集計](../research/2026-12-30-hb-ft-2x/raw/bulk-coverage-summary.json)と[出力照合](../research/2026-12-30-hb-ft-2x/raw/bulk-coverage-once.err)
- [途中 panic のテスト](../research/2026-12-30-hb-ft-2x/raw/bulk-coverage-panic.log)
- [対照のプロファイル](../research/2026-12-30-hb-ft-2x/raw/bulk-coverage-control-profile.txt)と[試行版のプロファイル](../research/2026-12-30-hb-ft-2x/raw/bulk-coverage-trial-profile.txt)
- [試行差分](../research/2026-12-30-hb-ft-2x/bulk-coverage-trial.patch)
