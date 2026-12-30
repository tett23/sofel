# glyf 一括コピーのトリミングを必要時に行う試行

Apple M1 Max、macOS 27.0、rustc 1.100.1 で、glyf 一括コピー版と、トリミング長を保持対象のグリフで求める版を比較した。HarfBuzz `3df40d9b` と同一プロセスで交互に実行し、前処理 3 項目と大規模サブセット 4 項目をそれぞれ 3 回計測した。試行版の `--once --filter 'subset |preprocess'` は終了コード 0 だった。

| 入力 | 処理 | サイクル数比 | 命令数比 |
| --- | --- | ---: | ---: |
| Roboto | 前処理 | 0.767 | 0.783 |
| Noto Nastaliq Urdu | 前処理 | 0.963 | 0.952 |
| Source Han Sans | 前処理 | 0.959 | 0.999 |
| Mplus1p | 最大 10,000 字、グリフ ID 詰め直し | 1.200 | 1.339 |
| Mplus1p | 最大 10,000 字、グリフ ID 維持 | 1.211 | 1.340 |
| Source Han Sans | 最大 10,000 字、グリフ ID 詰め直し | 1.043 | 0.998 |
| Source Han Sans | 最大 10,000 字、グリフ ID 維持 | 1.016 | 1.000 |

比は sofel 試行版を sofel 対照で割った値である。Roboto の前処理はサイクル数が 23.3% 減った。Mplus1p の大規模サブセットは両モードでサイクル数が 20% 以上増えたため、この実装は採用しない。

Roboto 前処理のプロファイルでは、対照で `valid_trimmed_len` がトップスタックに 244 回現れ、試行版では同じ集計に現れなかった。

4 種のサブセット入力で、対照と試行版のフォント全体の出力がバイト単位で一致した。初回の照合では同名の Noto Nastaliq Urdu を別の場所から選び、過去の出力と異なった。HarfBuzz のテストデータにある同名ファイル 3 種それぞれを双方で再計測し、同じファイルを入力した場合は 3 種とも一致することを確かめた。過去の出力と一致したファイルは `test/subset/data/fonts/` の版だった。

[7 項目の集計](../research/2026-12-30-hb-ft-2x/raw/subset-trim-summary.tsv)、[対照のプロファイル](../research/2026-12-30-hb-ft-2x/raw/subset-trim-glyf-profile.txt)、[試行版のプロファイル](../research/2026-12-30-hb-ft-2x/raw/subset-trim-trim-profile.txt)。

[初回の出力照合](../research/2026-12-30-hb-ft-2x/raw/subset-trim-byte-comparison.tsv)、[Noto Nastaliq Urdu の別ファイルを区別した再照合](../research/2026-12-30-hb-ft-2x/raw/subset-trim-nastaliq-comparison.tsv)。
