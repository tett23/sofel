# 検証済み FT charmap の face 単位での保持

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。32 ppem、非ヒント描画で、FT 形式の charmap の検証をコードポイントごとの lookup から face の準備へ移した。既存 FT 互換 API と照合するテストは 5 件成功した。非計時の照合では 37,833 件の参照コールバックが一致し、構造による除外は前回と同じ 12,321 件だった。100、1,000、10,000 字でそれぞれ 5/6、40/52、440/597 行が適用可能で、その全位置と全画素が HB+FT と一致した。

| 文字数 | warm の HB+FT に対するサイクル数比 | 命令数比 | cold の自前サイクル数（百万） |
| --- | ---: | ---: | ---: |
| 100 | 0.849 | 1.358 | 1.32～1.73 |
| 1,000 | 0.711 | 1.025 | 11.61～12.34 |
| 10,000 | 0.738 | 1.035 | 83.82～102.24 |

各サイズで 3 プロセス、各プロセスで cold 1 回、warm 2 回の対比較。比は各プロセスの中央値の中央値。初回の後で確保・破棄診断を追加し、追加 2 回は診断を無効にした最終バイナリで測った。診断用 allocator の分岐が 1 つ加わったため、生ログをプロセス別に残した。旧 FT 互換経路との比較では、自前の warm サイクル数の中央値は順に旧版の 0.398、0.375、0.565 倍だった。

診断専用実行の 10,000 字では 159 face、準備 3.462 ms、確保 1,120 回・114,112 バイト、保持量の見積もり 28,672 バイト、破棄 1.792 µs だった。検証済み charmap が保有するヒープ領域は 0 バイトだった。1,000 字の CPU プロファイルでは旧版の `check_groups` と `ft_charmaps` がスタックに現れず、直接ラスタの `render_points` が 3,052 標本中 1,127 で最多だった。プロファイルは診断追加前の版で採取した。

- [固定行での照合](../research/2026-12-30-hb-ft-2x/raw/ft-prepared-verify.txt)と[全コールバックの照合](../research/2026-12-30-hb-ft-2x/raw/ft-prepared-query-verify.txt)
- [初回の 100 字](../research/2026-12-30-hb-ft-2x/raw/ft-prepared-paired-100.txt)、[1,000 字](../research/2026-12-30-hb-ft-2x/raw/ft-prepared-paired-1000.txt)、[10,000 字](../research/2026-12-30-hb-ft-2x/raw/ft-prepared-paired-10000.txt) と [追加計測・確保診断のログ](../research/2026-12-30-hb-ft-2x/raw/)
- [CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/ft-prepared-diagnostic-profile.txt)
- [試行差分](../research/2026-12-30-hb-ft-2x/ft-prepared-charmap-trial.patch)
