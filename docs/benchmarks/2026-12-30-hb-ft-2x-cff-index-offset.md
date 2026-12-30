# CFF INDEX 固定幅 offset 読み取り

> 後続のビルド条件照合で、対照と試行の Cargo release profile が異なることが分かった。以下は当時の実行値で、コード変更の採否は同じ設定での再計測まで保留する。[条件照合](../research/2026-12-30-hb-ft-2x/release-profile-audit.md)

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。[root ADR 0342](../adr/0342-experiment-cff-index-fixed-width-offset-read.md) の[試行差分](../research/2026-12-30-hb-ft-2x/cff-index-offset-trial.patch)だけを、[root ADR 0337](../adr/0337-experiment-subset-prepared-cff-and-cmap-replay.md) の公開 Object 互換 subset 版へ加えた。対照の固定 release binary は再ビルドしなかった。no-hash の固定72実出力について、対照sofel・HB、試行sofel・HB、前後の各バイト比較は全て一致した。

同じC参照・testdata、標準QoSで75項目を対照・試行交互に各3プロセス測った。第2組は順序を反転した。前処理3項目を除く72実項目の自前cycles試行/対照の幾何平均は**1.050293**、instructionsは**1.057377**で後退した。計時は10:38:30–10:41:00 UTCで、0339の短時間計測との重複可能性がある。

| 条件 | 対照 | 試行 |
| --- | ---: | ---: |
| 実出力72項目のHB cycles比、プロセス1 | 0.500092 | 0.524545 |
| 同、プロセス2 | 0.498165 | 0.525148 |
| 同、プロセス3 | 0.499015 | 0.518233 |
| 項目ごとの中央値比からの幾何平均 | 0.500374 | 0.524636 |
| 3回ともHBの0.50以下の項目 | 未集計 | 28/72 |

SourceSans 10文字retain-gidsの前後を各4秒CPU sampleした。主スレッド標本は3,010→2,891、`HbIndex::get_at` は278→199、`cff::create` は166→252、memmoveは240→193標本だった。各実行の標本数が異なるため、絶対標本数を速度比には使わない。固定幅読み取りによって `get_at` の標本は減ったが、全体のcyclesは改善せず、目標の2倍にも届かなかった。

[研究記録](../research/2026-12-30-hb-ft-2x/cff-index-offset-trial.md)、[項目別集計](../research/2026-12-30-hb-ft-2x/raw/cff-index-offset-summary.tsv)、[対照profile](../research/2026-12-30-hb-ft-2x/raw/cff-index-offset-control-cpu-profile.txt)、[試行profile](../research/2026-12-30-hb-ft-2x/raw/cff-index-offset-trial-cpu-profile.txt)に生データと失敗も保存した。
