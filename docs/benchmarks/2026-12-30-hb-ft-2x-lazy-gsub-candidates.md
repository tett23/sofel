# lazy GSUB の contextual 候補索引

`675e3109` の対照と、lazy GSUB lookup 呼出で先頭 Coverage が不一致のサブテーブルを省く試行版を比較した。Apple M1 Max、macOS 27.0、rustc 1.100.1 で、HarfBuzz `3df40d9b` を同一プロセス内で交互に計測した。6 項目を 1 回ずつ採取した。shape のライブラリテスト 69 件とベンチマークの `--once` が通った。

| 入力 | サイクル数比 | 命令数比 |
| --- | ---: | ---: |
| Devanagari `hi-words.txt` | 0.997 | 1.002 |
| Devanagari 同入力、初回 | 1.095 | 1.005 |
| Gulzar `fa-thelittleprince.txt` | 1.147 | 1.156 |
| Gulzar 同入力、初回 | 1.028 | 1.003 |
| Gulzar `fa-words.txt` | 1.192 | 1.175 |
| Gulzar 同入力、初回 | 1.017 | 1.000 |

比は sofel 試行版を sofel 対照で割った値である。対象の Gulzar の通常 shaping は両入力でサイクル数が増え、命令数も 15.6% と 17.5% 増えた。6 項目の幾何平均はサイクル数 1.077、命令数 1.054 だった。今回の実装は採用しない。

Gulzar の `fa-words.txt` を採取した CPU プロファイルでは、前後とも `apply_lazy_lookup_at` がトップスタック最多だった。採取された標本総数は対照 3,301、試行版 2,465 で異なるため、関数の出現数だけで短縮を判定しなかった。

[対照の生データ](../research/2026-12-30-hb-ft-2x/raw/shape-lazy-generic.tsv)、[試行の生データ](../research/2026-12-30-hb-ft-2x/raw/shape-lazy-trial.tsv)、[対照のプロファイル](../research/2026-12-30-hb-ft-2x/raw/shape-subtables-generic-profile.txt)、[試行のプロファイル](../research/2026-12-30-hb-ft-2x/raw/shape-lazy-trial-profile.txt)。
