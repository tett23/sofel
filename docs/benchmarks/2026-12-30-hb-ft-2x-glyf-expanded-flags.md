# simple glyf 検証時の flags 展開は固定文字列を速めなかった

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。0308 の対照ソースと同じ C 参照、face-layout-cache、fat LTO、codegen-units=1 を使った。試行は [root ADR 0321](../adr/0321-experiment-simple-glyf-validated-flags.md) の提案と[差分](../research/2026-12-30-hb-ft-2x/glyf-checked-expanded-flags-trial.patch)による、default、unhinted、非 extended simple glyf の検証済み flags 展開だけ。固定100、1,000、10,000字で対象5/40/440行の全位置・画像が HB+FT と一致し、対照の検証出力9行とも一致した。

標準 QoS で、対照と試行を交互に各3プロセス測った。各プロセスの12 warm roundの cycle 中央値を HB+FT の同じ入力の中央値で割り、3プロセスの比の中央値を示す。別試行0322の対照 release build log は18:13:03に作成され、本試行の対照1回目終了から後の5プロセスと重なった。CPU条件が揃わないため、微小差の因果は判定しない。

| 固定文字数 | 対照 / HB+FT cycles | 試行 / HB+FT cycles | 試行 / 対照 cycles | 試行 / 対照 instructions |
| ---: | ---: | ---: | ---: | ---: |
| 100 | 0.5049 | 0.5279 | 1.1115 | 1.0556 |
| 1,000 | 0.5757 | 0.5896 | 1.0374 | 1.0662 |
| 10,000 | 0.6064 | 0.6063 | 1.0111 | 1.0608 |

試行は自前 cycles の中央値で全サイズが対照より多く、instructions も全サイズで増え、固定三サイズの中央値では2倍に達しなかった。100字の対照のプロセス別 HB 比は0.4451、0.5049、0.5079で1回目が離れているが、その終了まで0322のビルドは始まっていない。1,000字の標準 QoS、sofel 側の4秒 CPU sample では flat top stack の `Points::next` が対照281、試行200標本、検証関数は対照 `Glyph::simple` 183、試行 `parse_simple` 104標本だった。総標本数がそれぞれ3,249、2,850と異なるため絶対値の差から時間削減は算出しない。

[試行記録と初回コンパイル失敗](../research/2026-12-30-hb-ft-2x/glyf-checked-expanded-flags-trial.md)、[paired 集計](../research/2026-12-30-hb-ft-2x/raw/glyf-expanded-paired-summary.tsv)、[時刻](../research/2026-12-30-hb-ft-2x/raw/glyf-expanded-paired-times.log)、[対照 profile](../research/2026-12-30-hb-ft-2x/raw/glyf-expanded-control-standard-profile.txt)、[試行 profile](../research/2026-12-30-hb-ft-2x/raw/glyf-expanded-trial-standard-profile.txt)を保存した。提案された経路を採用する性能上の根拠は得られなかった。
