# 静的 langsys map と chained rule admission の結合

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。[root ADR 0336](../adr/0336-experiment-chain-rule-admission-with-static-langsys.md) の[試行差分](../research/2026-12-30-hb-ft-2x/langsys-chain-admission-trial.patch)だけを、計測済みの root [ADR 0331](../adr/0331-experiment-shape-plan-langsys-feature-map.md) 隔離版へ適用した。同じ C 参照・testdata で4フォント25,686件の manifest と glyph ID、cluster、flags、位置の全出力が対照とバイト一致した。HB とは既知の Gulzar alternate 1件を除き一致した。

標準 QoS で対照・試行を交互に各3プロセス、各条件50回 warm、新規 face の cold は各3回測り、2組目は順序を反転した。表の B/HB は同じプロセスの warm cycle 比の中央値、warm B 自前比は各版のプロセス中央値同士の比である。Gulzar alternate は既知の出力差があるため達成判定から外した。計時は10:17:03–10:17:15 UTCに実施し、0325全件の第3組と重なった。ホストの load averages の1分値は開始386.45、終了379.17だった。

| 条件 | 対照 B/HB | 試行 B/HB | warm B cycle 試行/対照 | cold B cycles 対照→試行 |
| --- | ---: | ---: | ---: | ---: |
| Roboto base | 0.7471 | 0.7788 | 0.9973 | 93,698→92,734 |
| Roboto alternate | 0.7965 | 0.7881 | 1.0094 | 93,005→91,388 |
| Devanagari base | 0.7921 | 0.8026 | 0.9779 | 106,811→105,123 |
| Devanagari alternate | 0.8551 | 0.7954 | 1.2849 | 97,736→88,620 |
| Gulzar base | 0.5814 | 0.7742 | 0.9153 | 1,669,489→1,368,095 |
| Duployan base | 0.5559 | 0.6459 | 0.9846 | 1,136,848→1,104,628 |
| Duployan alternate | 0.5326 | 0.6281 | 0.9121 | 1,126,802→1,127,862 |

7一致条件の B 自前 cycles 試行/対照の幾何平均は warm 1.0056、cold 0.9487、warm instructions 0.9994だった。warm B/HB 幾何平均は0.6831→0.7413。Gulzar base の cold B は中央値で18.1%減ったが、warm の目標0.50には届かなかった。試行の Gulzar base warm B/HB は3プロセスで0.4959、0.7748、0.7742と1回だけ0.50以下だった。これを安定した2倍達成とは判定しない。

Gulzar の cold 準備費の中央値は744,166→654,527 ns、初回 plan 構築は14,125→13,542 nsだった。builder 保持時 malloc zone 使用量差の中央値は2,800→2,800バイト、stack `size_of_val` は1,984→1,984バイトで変わらなかった。別試行との計時併走があるため、ここでの性能差を試行だけに帰属させられない。

Gulzar base B の cold と warm を両版各4秒 CPU sample した。cold 対照の `ChainRule::new` に1,107標本、試行の `ChainRuleSet::lookup_record_bytes` に1,258標本が現れた。warm の両版には `FeatureInfo` の sort が残った。各実行の標本総数が違うため、これらの絶対数を速度比には使わない。

[研究記録](../research/2026-12-30-hb-ft-2x/langsys-chain-admission-trial.md)、[集計](../research/2026-12-30-hb-ft-2x/raw/langsys-chain-admission-summary.tsv)、[6プロセスの生ログ](../research/2026-12-30-hb-ft-2x/raw/langsys-chain-admission-control-1.measure)、[cold対照](../research/2026-12-30-hb-ft-2x/raw/langsys-chain-admission-cold-control-profile.txt)、[cold試行](../research/2026-12-30-hb-ft-2x/raw/langsys-chain-admission-cold-trial-profile.txt)、[warm対照](../research/2026-12-30-hb-ft-2x/raw/langsys-chain-admission-warm-control-profile.txt)、[warm試行](../research/2026-12-30-hb-ft-2x/raw/langsys-chain-admission-warm-trial-profile.txt)に結果を保存した。
