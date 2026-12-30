# CFF の retain-gids の空きプログラムを一括で出力する

root [ADR 0335](../adr/0335-experiment-cff-retained-gid-endchar-fill.md) では、root [ADR 0322](../adr/0322-experiment-subset-output-hash-outside-timing.md) のサブセット試行版に対して、通常の CFF subroutine remap で空き glyph ID が連続する場合の ENDCHAR と program size を一括で追加した。保持 glyph の処理と desubroutinize の経路は維持した。Apple M1 Max、macOS 27.0、rustc 1.100.1 で、両版は同じ fat LTO、1 codegen unit と C 参照ライブラリを使った。

空き区間が空、1 件、複数件、末尾にある場合の program 配列を比較する unit test が通った。固定 72 実出力の対照 Rust／HB、試行 Rust／HB、前後の Rust、前後の HB の全 288 比較はバイト一致した。各版の `--once` 出力も一致した。

## 性能

ハッシュなしの 75 項目を前後で 3 プロセスずつ計り、第2組の順を反転した。下表の試行／対照は対応するプロセス比の中央値、対 HB 比は各プロセスの比の中央値。別試行の全 387 項目の計時が同じ時間帯に進行した。

| 入力 | 試行／対照 cycles | 試行／対照 instructions | 対照／HB cycles | 試行／HB cycles |
| --- | ---: | ---: | ---: | ---: |
| Source Han Sans、10 文字、retain-gids | 0.839 | 0.902 | 1.499 | 1.288 |
| Source Han Sans、64 文字、retain-gids | 0.902 | 0.914 | 1.193 | 1.074 |
| Source Han Sans、512 文字、retain-gids | 0.939 | 0.950 | 0.471 | 0.444 |
| Source Han Sans の 10 条件の幾何平均 | 0.969 | 0.976 | 0.604 | 0.578 |
| 固定 72 実出力の幾何平均 | 0.994 | 0.996 | 0.576 | 0.570 |

実出力の 3 反復すべてで HB 比が 0.50 以下だったのは両版とも 29/72。Source Han Sans の 10 文字 retain-gids では自前サイクル数が 16.1% 減った。保持対象が少ない入力での改善候補として残す。

## CPU プロファイル

同じ Source Han Sans の 10 文字 retain-gids を sofel だけで反復するプロセスから、前後で 5 秒ずつ採取した。主スレッドは対照 3,475、試行 2,627 標本で、`cff::create` のトップスタックは 1,009（29.0%）と 635（24.2%）だった。性能値には通常計時を使った。

- [バイト照合](../research/2026-12-30-hb-ft-2x/raw/cff-endchar-fill-byte-comparison.tsv)、[unit test](../research/2026-12-30-hb-ft-2x/raw/cff-endchar-fill-test.log)、[試行差分](../research/2026-12-30-hb-ft-2x/cff-endchar-fill-trial.patch)
- [全項目の計時集計](../research/2026-12-30-hb-ft-2x/raw/cff-endchar-fill-summary.tsv)、[計時の負荷](../research/2026-12-30-hb-ft-2x/raw/cff-endchar-fill-host-load.log)、[計測スクリプト](../research/2026-12-30-hb-ft-2x/paired-cff-endchar-fill.zsh)
- [対照の CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/cff-endchar-fill-control-profile.txt)、[試行の CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/cff-endchar-fill-trial-profile.txt)
