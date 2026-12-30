# 公開 API を維持したサブセットの glyf 一括コピー

Apple M1 Max、macOS 27.0、rustc 1.100.1 で、`675e3109` と、同じ公開 Serializer と Object を使う glyf 一括コピー版を比較した。
4 入力について 3 回ずつサブセット API を計測した。
出力の FNV 計算は別項目とし、得られた出力は全 12 回で基準と試行版の全バイトが一致した。

| フォント | 文字数 | グリフ ID | サイクル数比 | 命令数比 |
| --- | ---: | --- | ---: | ---: |
| Mplus1p | 8,331 | 詰め直し | 0.704 | 0.577 |
| Roboto | 64 | 詰め直し | 0.960 | 0.916 |
| Noto Nastaliq Urdu | 370 | 維持 | 0.996 | 0.990 |
| Source Han Sans | 512 | 詰め直し | 1.004 | 0.999 |

比は sofel の試行版を sofel の基準版で割った値である。
Mplus1p のプロファイルでは前後とも `parse_simple`、`GlyfAccel::glyph`、`cmap::serialize` がトップスタックの上位だった。

[出力の照合ログ](../research/2026-12-30-hb-ft-2x/raw/subset-glyf-byte-comparison.tsv)、[前後の計測](../research/2026-12-30-hb-ft-2x/raw/subset-glyf-summary.tsv)、[基準](../research/2026-12-30-hb-ft-2x/raw/subset-glyf-generic-profile.txt)と[試行版](../research/2026-12-30-hb-ft-2x/raw/subset-glyf-trial-profile.txt)のプロファイルを保存した。

## HarfBuzz との比較

既存のハーネスのサブセット関連 75 項目を、同じ環境と同じ HarfBuzz `3df40d9b` で 3 回ずつ計測した。
試行対対照のサイクル数比の幾何平均は 0.970、命令数で 0.947 だった。
HB 比の幾何平均は 0.905 から 0.879 へ下がり、0.50 以下は双方で 2/75 だった。
Mplus1p の最大入力の項目はサイクル数比 0.803、グリフ ID 維持は 0.798 だった。
Roboto の `preprocess` はサイクル数比 1.322、命令数比 1.278 で、前処理に回帰が生じた。

[75 項目の集計](../research/2026-12-30-hb-ft-2x/raw/subset-glyf-paired-summary.tsv)を保存した。
試行版の `--once --filter 'subset |preprocess'` は終了コード 0 だった。
