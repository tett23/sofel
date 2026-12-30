# CPU 特化ビルドの HarfBuzz・FreeType 個別比較

2026-12-30 に Apple M1 Max、macOS 27.0、rustc 1.100.1 で、同じソース `675e3109` を使って CPU 特化ビルドを汎用ビルドと比較した。
両方とも fat LTO、1 codegen unit、`debug=1` を使った。
試行側だけ Rust の `-C target-cpu=native` を指定した。
HarfBuzz `3df40d9b` と FreeType `37515cf5` は同じ C アーカイブをリンクした。

各項目を 150 ms を目安に計測し、19 項目についてビルドごとに 3 回繰り返した。
下表は各項目で、同じ繰り返し番号の試行対対照の比の中央値を求め、その範囲と幾何平均を示す。
両ビルドの `--once` は終了コード 0 だった。
旧ベンチマークが値の照合を指定した項目が、この確認の対象である。

| 指標 | 各項目の中央値の範囲 | 19 項目の幾何平均 |
| --- | ---: | ---: |
| sofel サイクル数 | 0.9787–1.0479 | 1.0065 |
| sofel 命令数 | 0.9993–1.0014 | 1.0001 |

| 比較相手 | CPU 特化前の 0.50 以下 | CPU 特化後の 0.50 以下 |
| --- | ---: | ---: |
| HarfBuzz | 0/8 | 0/8 |
| FreeType | 0/14 | 0/14 |

[項目別 TSV](../research/2026-12-30-hb-ft-2x/raw/codegen-summary.tsv)と[実行スクリプト](../research/2026-12-30-hb-ft-2x/run-paired-codegen.sh)を保存した。
[汎用ビルド](../research/2026-12-30-hb-ft-2x/raw/codegen-paired-generic-profile.txt)と[CPU 特化ビルド](../research/2026-12-30-hb-ft-2x/raw/codegen-paired-native-profile.txt)の可変アウトラインのプロファイルでは、両方とも `gvar::apply_ft` と `GlyphVariationData::from_offsets` がトップスタックの上位 2 関数だった。
この計測に基づき、CPU 特化を全体の対策として採用する根拠は得られなかった。
