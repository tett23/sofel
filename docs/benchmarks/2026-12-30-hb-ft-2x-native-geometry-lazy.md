# ネイティブ輪郭保持を 2 回目のロードから使う

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。[root ADR 0363](../adr/0363-experiment-native-geometry-lazy-first-use.md) の試行は、root [ADR 0354](../adr/0354-experiment-native-prepared-simple-geometry.md) の native TrueType 輪郭保持を同一 face の 2 回目のロードから有効にした。Roboto の glyph 70 では最初の保持 0 件、2 回目 1 件で、輪郭点・生タグ・輪郭終点・advance は一致した。単体テスト 2 件、FT v40 に対する 15,498 出力、fresh face 30 組の照合は通った。前後の実行体、sofel-outline、sofel-read の release fingerprint は一致した。

固定 5 フォントを対照→試行、試行→対照、対照→試行の順で計った。各欄は各プロセスの条件別サイクル数比を幾何平均した結果。first load は自前のみの計測である。

| 条件 | 項目数 | 試行 / 対照 | 試行 / FT | 3 回とも FT の半分以下 |
| --- | ---: | --- | --- | ---: |
| warm | 10 | 1.026 / 1.003 / 0.958 | 0.592 / 0.583 / 0.579 | 6 |
| cold face | 10 | 0.853 / 0.848 / 0.844 | 0.492 / 0.492 / 0.491 | 8 |
| first load | 5 | 0.804 / 0.799 / 0.787 | — | — |

cold face は対照から 14.7～15.6%、first load は 19.6～21.3% サイクル数が減った。warm の命令数比は 0.999～1.001 で、対 FT の幾何平均の半減には届かなかった。cold の未達 2 項目は Comfortaa の Normal と Light でいずれも FT 比の中央値が約 1.33 だった。別の保持診断では Roboto 1,008 件、307,933 バイト、他の保持あり 3 フォント 420～713 件、127,784～347,896 バイトだった。Comfortaa は保持候補を作らなかった。

Roboto の cold Normal と Roboto・Comfortaa の warm Normal を前後で各 4 秒採取した。Roboto cold の対照では `PreparedSimpleCache` の破棄がトップスタック 271/2,304 標本で、試行では上位のトップスタックから外れた。Comfortaa warm の `execute_frame` のトップスタックは対照 2,225/3,136、試行 2,278/3,215 で、主な費用はヒント命令実行に残った。

- [試行差分](../research/2026-12-30-hb-ft-2x/native-geometry-lazy-trial.patch)、[実フォントの単体テスト](../research/2026-12-30-hb-ft-2x/raw/native-geometry-lazy-font-test-fixed.log)、[正しさの再現手順](../research/2026-12-30-hb-ft-2x/verify-native-geometry-lazy.sh)
- [全 native 出力](../research/2026-12-30-hb-ft-2x/raw/native-geometry-lazy-verify.out)、[fresh face 照合](../research/2026-12-30-hb-ft-2x/raw/native-geometry-lazy-cold-test.log)、[保持診断](../research/2026-12-30-hb-ft-2x/raw/native-geometry-lazy-cache-diagnostic.log)
- [release fingerprint](../research/2026-12-30-hb-ft-2x/raw/native-geometry-lazy-fingerprints.tsv)、[性能集計](../research/2026-12-30-hb-ft-2x/raw/native-geometry-lazy-summary.tsv)、[計時手順](../research/2026-12-30-hb-ft-2x/run-native-geometry-lazy.sh)
- Roboto cold の[対照](../research/2026-12-30-hb-ft-2x/raw/native-geometry-lazy-roboto-cold-base-profile.txt)と[試行](../research/2026-12-30-hb-ft-2x/raw/native-geometry-lazy-roboto-cold-trial-profile.txt)
- Roboto warm の[対照](../research/2026-12-30-hb-ft-2x/raw/native-geometry-lazy-roboto-base-profile.txt)と[試行](../research/2026-12-30-hb-ft-2x/raw/native-geometry-lazy-roboto-trial-profile.txt)
- Comfortaa warm の[対照](../research/2026-12-30-hb-ft-2x/raw/native-geometry-lazy-comfortaa-base-profile.txt)と[試行](../research/2026-12-30-hb-ft-2x/raw/native-geometry-lazy-comfortaa-trial-profile.txt)
