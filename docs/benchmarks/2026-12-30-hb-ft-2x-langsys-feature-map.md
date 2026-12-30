# 新規 ShapePlan の langsys feature index を builder で共有する

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。[root ADR 0331](../adr/0331-experiment-shape-plan-langsys-feature-map.md) の[試行差分](../research/2026-12-30-hb-ft-2x/shape-langsys-feature-map-trial.patch)を、計測済みの root [ADR 0327](../adr/0327-experiment-shape-plan-static-feature-lookups.md) 隔離版に加えた。固定4フォントの基準・追加系列25,686件で manifest と glyph、cluster、位置、flags を含む全出力が対照とバイト一致した。HB とは既知の Gulzar alternate 1件を除き一致した。

保持済み face から毎回新規 plan を作って破棄する B と、同じ face の HB を比較した。標準 QoS で対照・試行を交互に各3プロセス、各条件50回測り、2組目は順序を反転した。表の B/HB はプロセスごとの cycle 比の中央値、試行/対照は自前 B cycle の系列中央値同士の比である。Gulzar alternate は既知の出力差があるため性能の達成判定から外した。

| 条件 | 対照 B/HB | 試行 B/HB | B cycle 試行/対照 |
| --- | ---: | ---: | ---: |
| Roboto base | 0.9500 | 0.7167 | 0.9983 |
| Roboto alternate | 0.9398 | 0.7695 | 1.1169 |
| Devanagari base | 0.8139 | 0.7692 | 0.7997 |
| Devanagari alternate | 0.8200 | 0.8232 | 0.5311 |
| Gulzar base | 0.6130 | 0.5566 | 0.9816 |
| Duployan base | 0.6209 | 0.4977 | 1.0097 |
| Duployan alternate | 0.5352 | 0.5257 | 0.8831 |

7一致条件の自前 B cycle 試行/対照の幾何平均は0.8818、instructions は0.8855だった。同じ条件の B/HB 幾何平均は0.7399→0.6534。Gulzar base は目標の0.50に届かなかった。Duployan base は試行3回の B/HB が0.4758、0.6922、0.4977で2回のみ達成したが、同じ組の B 自前 cycle 試行/対照は1.1966、0.7013、1.1093で安定しなかった。0325の全件計時との重複があるため、これを継続的な2倍達成とは判定しない。

Gulzar の builder 保持時 malloc zone 使用量差の中央値は1,136→2,800バイト、stack `size_of_val` は1,888→1,984バイトだった。Gulzar の GSUB/GPOS の平坦配列は `(groups, entries, Vec capacity bytes)` が `(6,90,1040)` / `(6,30,560)`。`Clone` はこれらの Vec を深く複製し、複製時間は未計測。cold 準備と最初の plan の時間は別に生ログへ残した。

Gulzar base B の4秒 CPU sample を両版に採った。対照の call graph に BTreeMap insert が見られ、試行では表示されず、FeatureInfo sort は試行にも残った。総標本数の差から速度比は導かない。cold 専用 sample と variation を持つ実フォントの全出力は未検証。

[研究記録](../research/2026-12-30-hb-ft-2x/shape-langsys-feature-map-trial.md)、[集計](../research/2026-12-30-hb-ft-2x/raw/langsys-feature-map-summary.tsv)、[対照 profile](../research/2026-12-30-hb-ft-2x/raw/langsys-feature-map-control-profile.txt)、[試行 profile](../research/2026-12-30-hb-ft-2x/raw/langsys-feature-map-trial-profile.txt)に数値と範囲を保存した。
