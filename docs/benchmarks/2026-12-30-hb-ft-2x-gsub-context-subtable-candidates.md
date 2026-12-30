# eager GSUB の文脈サブテーブル候補

Apple M1 Max、macOS 27.0、rustc 1.100.1 で、先頭 Coverage の不一致が確定した GSUB format 3 のサブテーブルを省く試行を測った。
対象は Gulzar と NotoSansDevanagari の 6 項目で、同一の HarfBuzz `3df40d9b` を使用した。
各項目は 100 ms を目安とする交互実行 1 回で、試行版の `--once` は終了コード 0 だった。

| フォントと入力 | 試行対対照の CPU サイクル比 | 命令数比 |
| --- | ---: | ---: |
| Gulzar / fa-thelittleprince.txt | 1.017 | 1.001 |
| Gulzar / fa-words.txt | 1.034 | 1.001 |
| NotoSansDevanagari / hi-words.txt | 0.980 | 1.002 |

出力の照合は通ったが、命令数比は 1.0 に近く、Gulzar のサイクル数は減らなかった。
両方のプロファイルで `apply_lazy_lookup_at` が最多だった。
試行が対象にした eager 経路の変更は、このワークロードの高速化策として不採用とする。

[対照](../research/2026-12-30-hb-ft-2x/raw/shape-subtables-generic.tsv)と[試行](../research/2026-12-30-hb-ft-2x/raw/shape-subtables-trial.tsv)の全 6 項目、[前](../research/2026-12-30-hb-ft-2x/raw/shape-subtables-generic-profile.txt)と[後](../research/2026-12-30-hb-ft-2x/raw/shape-subtables-trial-profile.txt)のプロファイルを保存した。
