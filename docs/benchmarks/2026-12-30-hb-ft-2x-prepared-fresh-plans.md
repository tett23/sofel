# root [ADR 0311](../adr/0311-experiment-prepared-font-fresh-plans.md): 準備済み Font と Builder による新規 plan 構築

2026-12-30 に隔離試行を計測した。計時実行体 SHA-256 は `1235ed4572d28c08d259809fd9b452ea2f73ba52cdbce96ef4881f888b83b2b5`、macOS 27.0、固定 `675e3109` と root [ADR 0292](../adr/0292-experiment-cold-plan-profile-entry.md) bench を使用した。HB と FT は同じ pinned 参照を保持した。入力、方法、全32組の cold/warm/cycles/instructions/保持量は [調査本文](../research/2026-12-30-hb-ft-2x/prepared-fresh-plans-0311.md) と [集計表](../research/2026-12-30-hb-ft-2x/raw/prepared-fresh-plans-summary.tsv)、全192行の [生ログ](../research/2026-12-30-hb-ft-2x/raw/prepared-fresh-plans-measure.txt) に保存した。

4ケース全行の U/T/B は glyph ID、cluster、flags、全位置が完全一致した。HB は Gulzar alternate の行1045だけ差があり、その系列の HB 比を成功判定に含めない。[照合ログ](../research/2026-12-30-hb-ft-2x/raw/prepared-fresh-plans-preflight.txt) は Roboto 3786、Devanagari 20000、Gulzar 1846、Duployan 54件、exit 0 だった。

| 基準系列 | U ns | T ns | B ns | HB ns | B/HB |
| --- | ---: | ---: | ---: | ---: | ---: |
| Roboto | 22175 | 4657 | 5172 | 4148 | 1.247 |
| Devanagari | 39404 | 17950 | 10416 | 8132 | 1.281 |
| Gulzar | 1198320 | 12587 | 14746 | 17919 | 0.823 |
| Duployan | 829410 | 10605 | 11714 | 14488 | 0.809 |

表は同一プロセスで U/T/B/HB を交互に50回測った構築と破棄の合計を3プロセスで集計した中央値である。第2プロセスは順序を反転した。B は基準系列の Roboto と Devanagari では HB より遅く、Gulzar と Duployan では速かった。計測経路は plan 構築と破棄のみで、shape 全体や HB+FT の2倍達成を表す値ではない。cold の準備費と保持容量、および追加系列の結果は集計表にある。Gulzar の前後を CPU サンプリングし、準備後の T/B は `MapBuilder::compile`、未準備と cold は `ChainRule` の検証が上位に現れた。[8 経路のスタックと標本数](../research/2026-12-30-hb-ft-2x/prepared-fresh-plans-0311.md#gulzar-基準系列の-cpu-プロファイル)を保存した。
