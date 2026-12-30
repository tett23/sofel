# kern を含む 543 行で 6 MiB の輪郭保持を測る

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。対照は root [ADR 0358](../adr/0358-experiment-integrated-legacy-kern-admission.md) の 4 MiB ビルド、試行は保持上限を 6 MiB にした root [ADR 0360](../adr/0360-experiment-expanded-mixed-retention-budget.md)。固定の 100、1,000、10,000 字で双方の 5、48、543 行について、shaping、描画位置、寸法、全画素が HB+FT と一致した。共通の比較入力のマニフェスト差分は 0 バイトだった。release は双方 fat LTO、codegen-units 1、debug 1。同じ入力でプロセスを 3 回ずつ起動し、第 2 組の実行順を逆にした。各プロセスは初回を cold とし、後続の 12 回の比の中央値を warm とした。

| 文字数 | 一致した行 | 4 MiB warm の対 HB+FT 比 | 6 MiB warm の対 HB+FT 比 | 6 MiB cold の対 HB+FT 比 |
| ---: | ---: | --- | --- | --- |
| 100 | 5 | 0.394 / 0.366 / 0.347 | 0.344 / 0.401 / 0.366 | 0.876 / 1.071 / 1.060 |
| 1,000 | 48 | 0.433 / 0.447 / 0.444 | 0.452 / 0.431 / 0.481 | 0.790 / 0.791 / 0.818 |
| 10,000 | 543 | 0.514 / 0.512 / 0.512 | 0.475 / 0.486 / 0.475 | 0.841 / 0.796 / 0.815 |

試行は warm の 9 条件すべてで HB+FT の半分以下だった。10,000 字の自前 warm 中央値は 86,779,430→80,529,538 サイクル、245,594,462→227,852,487 命令だった。別の診断実行では保持が 6,745→8,913 エントリ、4,194,297→5,676,557 バイトに増えた。warm 12 回の cache hit は 164,088→216,576、miss は 52,488→0。直接経路へのフォールバックは両方 384 回だった。cold は三つの文字数で 3 回とも半分には届かなかった。高負荷ホストで経過時間が大きく変動したため、判定には CPU サイクルを使った。

10,000 字の warm を各 4 秒、1 ms 間隔で採った。ready 行を待った主スレッドの標本は対照 3,249、試行 2,565。最大のトップスタックはどちらも `render_points` で 1,173 / 842 標本、`composite` は 238 / 191 標本だった。得られた比は固定入力の warm に限る。保持メモリと cold の結果を含めて採用を保留した。

- [100 字集計](../research/2026-12-30-hb-ft-2x/raw/expanded-mixed-retention-budget-summary-100.tsv)、[1,000 字集計](../research/2026-12-30-hb-ft-2x/raw/expanded-mixed-retention-budget-summary-1000.tsv)、[10,000 字集計](../research/2026-12-30-hb-ft-2x/raw/expanded-mixed-retention-budget-summary-10000.tsv)
- [対照プロファイル](../research/2026-12-30-hb-ft-2x/raw/expanded-mixed-retention-budget-control-profile-10000.txt)、[試行プロファイル](../research/2026-12-30-hb-ft-2x/raw/expanded-mixed-retention-budget-trial-profile-10000.txt)
- [対照の保持診断](../research/2026-12-30-hb-ft-2x/raw/expanded-mixed-retention-budget-control-diagnostic.err)、[試行の保持診断](../research/2026-12-30-hb-ft-2x/raw/expanded-mixed-retention-budget-trial-diagnostic.err)、[実行手順](../research/2026-12-30-hb-ft-2x/run-expanded-mixed-retention-budget.zsh)
