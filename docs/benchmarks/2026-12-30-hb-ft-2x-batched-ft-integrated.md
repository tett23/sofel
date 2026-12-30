# FT 互換の固定三サイズで連続描画を比較する

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。読み込み済みの同じ corpus 上で 100、1,000、10,000 字を順に測った。各サイズで両エンジンの face・plan・作業領域を新規に作った。warm の 1 計測につきそれぞれ 32、8、2 回の連続処理、各プロセスの warm は 12 回。各 QoS で対照・試行を 3 プロセス交互に測った。対照は既存の描画統合、試行は差分セルの隣接加算の統合を含む。

| 文字数 | 位置・画像が一致した行 | 標準 QoS 対照 | 標準 QoS 試行 | interactive 対照 | interactive 試行 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 100 | 5/6 | 0.486 | 0.513 | 0.482 | 0.529 |
| 1,000 | 40/52 | 0.571 | 0.603 | 0.595 | 0.619 |
| 10,000 | 440/597 | 0.622 | 0.653 | 0.585 | 0.646 |

値は HB+FT に対する warm のサイクル数比で、プロセス内中央値を 3 回分集計した中央値。100 字の対照・標準 QoS は 0.465、0.487、0.486 で、同一出力の 5 行を繰り返す条件の全 3 プロセスで 2 倍以上だった。対照・interactive は 0.482、0.469、0.507 で、1 回が目標比 0.50 を超えた。1,000・10,000 字、cold、適用外の行の全体について達成は確認していない。

差分セル統合版は全サイズ、両 QoS で自前サイクル数と命令数が増え、[単発に近い反復での退行](2026-12-30-hb-ft-2x-raster-adjacent-cell-merge.md)を裏づけた。1,000 字・interactive の CPU プロファイルでは、両版とも `render_points` が最多だった。対照 1,080/2,587 標本、試行 1,031/2,577 標本。

- 標準 QoS の [100 字](../research/2026-12-30-hb-ft-2x/raw/ft-integrated-batched-default-100-summary.tsv)、[1,000 字](../research/2026-12-30-hb-ft-2x/raw/ft-integrated-batched-default-1000-summary.tsv)、[10,000 字](../research/2026-12-30-hb-ft-2x/raw/ft-integrated-batched-default-10000-summary.tsv)
- interactive の [100 字](../research/2026-12-30-hb-ft-2x/raw/ft-integrated-batched-interactive-100-summary.tsv)、[1,000 字](../research/2026-12-30-hb-ft-2x/raw/ft-integrated-batched-interactive-1000-summary.tsv)、[10,000 字](../research/2026-12-30-hb-ft-2x/raw/ft-integrated-batched-interactive-10000-summary.tsv)
- [対照のプロファイル](../research/2026-12-30-hb-ft-2x/raw/ft-integrated-batched-control-profile.txt)と[差分セル統合版](../research/2026-12-30-hb-ft-2x/raw/ft-integrated-batched-trial-profile.txt)
- [バッチ計測差分](../research/2026-12-30-hb-ft-2x/ft-integrated-batched-trial.patch)
