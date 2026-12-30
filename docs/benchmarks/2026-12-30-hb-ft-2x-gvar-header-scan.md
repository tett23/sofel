# gvar tuple header 検証ループを短くする

> 後続のビルド条件照合で、対照と試行の Cargo release profile が異なることが分かった。以下は当時の実行値で、コード変更の採否は同じ設定での再計測まで保留する。[条件照合](../research/2026-12-30-hb-ft-2x/release-profile-audit.md)

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。[root ADR 0344](../adr/0344-experiment-gvar-tuple-header-validation.md) の[試行差分](../research/2026-12-30-hb-ft-2x/gvar-header-scan-trial.patch)だけを、root [ADR 0340](../adr/0340-experiment-gvar-ft-integer-delta-product.md) の変更なし対照と同じ production source へ適用した。2フォント・3位置・2 scale の draw と load の全出力28,536行が固定対照とバイト一致した。旧検証ループと新ループのOption有無・公開tuple比較、sofel-read lib 10件、gvar 6件も通った。

固定6項目を対照・試行交互に各3プロセス測り、2組目は順序を反転した。0340と同じRoboto FlexとSource SerifのFT比較4条件で、自前cyclesの試行/対照幾何平均は**1.03156**、instructionsは**1.11758**で後退した。計時は10:56:47–10:56:59 UTC、load averagesの1分値は368.83→366.22で、0346計時との重複可能性がある。

| 条件 | 自前cycles 試行/対照 | instructions 試行/対照 | FT cycles比 対照→試行 |
| --- | ---: | ---: | ---: |
| Roboto Flex unscaled | 1.0454 | 1.1242 | 2.2783→2.3200 |
| Roboto Flex 48px | 1.0528 | 1.1211 | 2.2134→2.2882 |
| Source Serif unscaled | 1.0143 | 1.1151 | 1.3439→1.3569 |
| Source Serif 48px | 1.0144 | 1.1101 | 1.2800→1.2992 |

Roboto Flex 48px の同一条件を前後4秒ずつCPU sampleした。主スレッド標本は3,243→2,925、`GlyphVariationData::from_offsets` はflat topで712→634標本、割合は約22.0%→21.7%だった。異なる総標本数の絶対値を速度比には使わない。検証ループはホット経路に残り、全体の性能は改善しなかった。

[研究記録](../research/2026-12-30-hb-ft-2x/gvar-header-scan-trial.md)、[項目別集計](../research/2026-12-30-hb-ft-2x/raw/gvar-header-scan-summary.tsv)、[対照profile](../research/2026-12-30-hb-ft-2x/raw/gvar-header-scan-control-profile.txt)、[試行profile](../research/2026-12-30-hb-ft-2x/raw/gvar-header-scan-trial-profile.txt)にコマンドと生データを保存した。
