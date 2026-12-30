# 100 字の連続描画における PGO と QoS の再計測

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1、LLVM 23.1.5。100 字の固定 6 行を warm の 1 計測あたり 32 回ずつ描画した。1 プロセスで cold 1 回、warm 15 回を交互に測り、通常版・PGO 版の順も反復ごとに交替した。QoS は標準と個別ベンチで既に使う interactive を別に測った。interactive 指定の戻り値は 0。CPU コアを固定する設定は用いていない。

別の隔離コピーで訓練した初回のプロファイルでは、主要な `render_points` と `shape_core_entry` を含む 4,613 件の未収集警告が出た。その計測は PGO の効果判定に使わなかった。再訓練は同じディレクトリの計装ビルドで、固定評価と重複しない 1,742 行と 203 フォントファイルを使った。主要2関数の未収集警告は再訓練後に現れず、全警告は 786 件だった。

| QoS | 通常版の HB+FT 比 | PGO 版の HB+FT 比 | PGO 版の各プロセス | 自前サイクル数の変化 | 自前命令数の変化 |
| --- | ---: | ---: | --- | ---: | ---: |
| 標準 | 0.520 | 0.481 | 0.425、0.481、0.517 | +1.8% | −5.8% |
| interactive | 0.538 | 0.481 | 0.456、0.481、0.504 | −11.8% | −5.8% |

表の比は warm の各プロセスの中央値から 3 回の中央値を求めた値。interactive の warm の自前サイクル数は 684,555→603,532、参照は 1,288,638→1,252,178。cold では自前のサイクル数が標準で 1,588,652→1,127,559、interactive で 1,271,942→1,026,211 だった。

100 字で PGO 版の warm の中央値は両 QoS で 0.50 未満になった。各 QoS で 1 プロセスが 0.50 を上回っており、3 反復すべてでの達成は確認できなかった。通常と PGO は 100、1,000、10,000 字の計 655 行で全画像一致し、100 字は HB+FT とも全 6 行が一致した。interactive の CPU プロファイルで `render_points` は通常版 950/2,282 標本、PGO 版 925/1,862 標本で、両方で最多だった。

- [標準 QoS の計測](../research/2026-12-30-hb-ft-2x/raw/batched-workspace-retrained-default-summary.tsv)と[interactive の計測](../research/2026-12-30-hb-ft-2x/raw/batched-workspace-retrained-interactive-summary.tsv)
- [全画像照合](../research/2026-12-30-hb-ft-2x/raw/batched-workspace-retrained-byte-comparison.txt)、[再訓練ログ](../research/2026-12-30-hb-ft-2x/raw/batched-workspace-training.err)
- [通常のプロファイル](../research/2026-12-30-hb-ft-2x/raw/batched-workspace-retrained-control-profile.txt)と[再訓練後の PGO のプロファイル](../research/2026-12-30-hb-ft-2x/raw/batched-workspace-retrained-trial-profile.txt)
- [バッチ計測の差分](../research/2026-12-30-hb-ft-2x/batched-workspace-trial.patch)
