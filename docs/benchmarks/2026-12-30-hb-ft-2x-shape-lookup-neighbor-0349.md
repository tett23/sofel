# 先行 shape の lookup・隣接 glyph 候補除外

[root ADR 0349](../adr/0349-experiment-shape-lookup-neighbor-prefilter-replay.md) の隔離再生を、Apple M1 Max 上で固定 `675e3109` 対照と比較した。候補は `poc/2x-shape` の `b587bfae` から shape/font/read の依存18ファイルを切り出し、単独の SoA rotate と Unicode 表は除いた。共通 bench、同じ C archive、同じ4フォントを使った。計時外の全25,686形状出力は前後バイト一致し、HBとの差は既知の Gulzar alternate 1件だけだった。

3組の逐次プロセスは対照→試行、試行→対照、対照→試行で採った。基準系列の warm shaping の自前サイクル数中央値は、Roboto 22,621,095→8,858,338、Devanagari 114,951,085→66,137,388、Gulzar 3,046,961,125→2,230,917,508、Duployan 9,015,459,259→6,344,653,751 だった。試行/対照比は順に0.3916、0.5754、0.7322、0.7038で、4条件幾何平均0.5837。命令数比も0.3495、0.6429、0.5657、0.5730に減った。

試行/HBのwarmサイクル比中央値は順に0.5304、1.0246、0.8027、1.1046。4条件のどれも3反復すべてで0.50以下にならず、2倍は未達である。ホストの負荷平均は計測中約470〜510で、経過時間はDuployanでサイクルと逆方向に揺れた。採否はサイクル・命令数と出力同等性を基礎にする。

[3組の集計と生TSV](../research/2026-12-30-hb-ft-2x/raw/shape-0349-summary.tsv)、[全出力の照合](../research/2026-12-30-hb-ft-2x/raw/shape-0349-exact-compare.log)、[試行と失敗の記録](../research/2026-12-30-hb-ft-2x/shape-lookup-neighbor-0349.md)、[再生差分](../research/2026-12-30-hb-ft-2x/shape-lookup-neighbor-0349.patch)を保存した。[Roboto 対照](../research/2026-12-30-hb-ft-2x/raw/shape-0349-roboto-base-profile.txt)と[試行](../research/2026-12-30-hb-ft-2x/raw/shape-0349-roboto-trial-profile.txt)、再採取した[Gulzar 対照](../research/2026-12-30-hb-ft-2x/raw/shape-0349-gulzar-base-warm-profile.txt)と[試行](../research/2026-12-30-hb-ft-2x/raw/shape-0349-gulzar-trial-warm-profile.txt)のCPU sampleはwarm scope。最初のGulzar 2本は計時前のHB照合を採ったためwarm分析には使わない。計時外の[plan保持診断](../research/2026-12-30-hb-ft-2x/raw/shape-0349-plan-memory.log)は前後ともstack1,840 B、malloc-zone差0 Bだが、Buffer内の候補indexの実保持容量は未測定である。
