# 前向き GSUB の後方走査で無視対象を飛ばす試行

Apple M1 Max、macOS 27.0、rustc 1.100.1 で、`675e3109` と、前向き GSUB の分離出力内で後方リンクを使う試行版を測った。
HarfBuzz は `3df40d9b` を使った。
同じ 22 項目を 3 反復し、両方の `--once` が終了コード 0 だった。

22 項目のサイクル数比の幾何平均は 1.182、命令数比は 1.176 だった。
HB 比が 0.50 以下の項目は旧版と試行版ともに 2/22 だった。

| フォントと入力 | 試行対対照のサイクル比 | 命令数比 | HB 比の前 → 後 |
| --- | ---: | ---: | ---: |
| NotoSansDuployan / duployan.txt | 1.007 | 1.058 | 1.604 → 1.672 |
| NotoSansDevanagari / hi-words.txt | 1.513 | 1.555 | 1.512 → 2.356 |

Duployan の計測区間の CPU プロファイルで `iter_prev` のトップスタック標本は対照の 938/1,651、試行版の 353/1,606 だった。
`iter_next` は対照の 346 標本から試行版の 914 標本に増えた。
後方走査の標本が減っても、Duployan の総サイクル数は減らず、デーヴァナーガリーの回帰もあったため不採用とする。

[22 項目の集計](../research/2026-12-30-hb-ft-2x/raw/shape-skip-summary.tsv)、計測中の[対照プロファイル](../research/2026-12-30-hb-ft-2x/raw/shape-skip-generic-timed-profile.txt)と[試行版プロファイル](../research/2026-12-30-hb-ft-2x/raw/shape-skip-trial-timed-profile.txt)、[試行の差分](../research/2026-12-30-hb-ft-2x/shape-skip-trial.patch)を保存した。
