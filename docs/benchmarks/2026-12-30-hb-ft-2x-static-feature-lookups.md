# 新規 ShapePlan で通常 feature lookup 列を builder に保持する

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。0318の対照ソースと bench 設定を使い、[root ADR 0327](../adr/0327-experiment-shape-plan-static-feature-lookups.md) の[試行差分](../research/2026-12-30-hb-ft-2x/shape-static-feature-lookups-trial.patch)だけを加えた。4フォントの基準・追加系列25,686件について、試行と0318対照の glyph、cluster、位置、flagsを含む全出力と入力 manifest がバイト一致した。HBとは既知の Gulzar alternate 1件を除き一致した。

同じ保持済み face から毎回新規 plan を作り破棄する B と、同じ face の HB を測った。標準 QoS で対照・試行を交互に各3プロセス、各条件50回測り、2組目は順序を反転した。表の B/HB はプロセスごとの cycle 中央値の比の中央値、試行/対照は自前 B cycle のプロセス中央値同士の比。Gulzar alternate は既知の出力差があるので性能の達成判定に入れない。

| 条件 | 対照 B/HB | 試行 B/HB | B cycle 試行/対照 |
| --- | ---: | ---: | ---: |
| Roboto base | 1.062 | 0.936 | 0.886 |
| Roboto alternate | 1.046 | 1.010 | 0.976 |
| Devanagari base | 0.924 | 0.846 | 0.903 |
| Devanagari alternate | 0.864 | 0.770 | 0.948 |
| Gulzar base | 0.639 | 0.567 | 0.849 |
| Duployan base | 0.698 | 0.536 | 0.893 |
| Duployan alternate | 0.554 | 0.556 | 0.701 |

7条件の自前 B cycle 試行/対照の幾何平均は0.8755、instructions は0.8560だった。同じ7条件の B/HB の幾何平均は0.8049→0.7237。Gulzar base は目標0.50に届かなかった。cold builder 準備と最初の構築は別に記録し、ケースによって増減が分かれる。Gulzar の builder 保持時 malloc zone 使用量差の中央値は対照0、試行1,136バイト、stack `size_of_val` は1,840→1,888バイトだった。malloc zone 差は入れ子の lookup Vec を含む実確保の観測値だが、0は確保なしを意味しない。builder の `Clone` はその Vec を深く複製する。

Gulzar base の B を両側4秒 sample した。flat top stack では `MapBuilder::compile` が対照481、試行505標本で残った。異なる総標本数の絶対値は速度差に換算しない。cold 専用 sample と variation を持つ実フォントの出力は未検証。

[研究記録](../research/2026-12-30-hb-ft-2x/shape-static-feature-lookups-trial.md)、[64行×6プロセスの集計](../research/2026-12-30-hb-ft-2x/raw/static-feature-lookups-summary.tsv)、[対照 profile](../research/2026-12-30-hb-ft-2x/raw/static-feature-lookups-control-profile.txt)、[試行 profile](../research/2026-12-30-hb-ft-2x/raw/static-feature-lookups-trial-profile.txt)に生データと試験失敗を保存した。
