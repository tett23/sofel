# サブセットの直列化と連続コピー

2026-12-30 に Apple M1 Max、macOS 27.0、rustc 1.100.1 で、基準 `675e3109` と `6b73da8f` の直列化および連続コピーを移植した試行版を評価した。
両方を fat LTO、1 codegen unit でビルドし、同じ HarfBuzz `3df40d9b` を使った。

512 文字をサブセットにし、グリフ ID を維持する 7 件の予備計測では、試行対対照の CPU サイクル数比は幾何平均 0.635 だった。
HarfBuzz 比は 0.567 から 0.782 だった。
[基準の生ログ](../research/2026-12-30-hb-ft-2x/raw/subset-focused-generic.tsv)と[試行版の生ログ](../research/2026-12-30-hb-ft-2x/raw/subset-focused-trial.tsv)を保存した。

## サブセット全項目

3 回の比較から項目名が `subset` または `preprocess` で始まる 75 件を集計した。
初回のフィルタにはフォント名で一致した別の項目が含まれたため、これらは集計から外した。
試行版の 3 回目はサブセット関連だけにフィルタを限定して採取した。

| 指標 | 結果 |
| --- | ---: |
| sofel のサイクル比の幾何平均 | 0.665 |
| sofel の命令数比の幾何平均 | 0.576 |
| HB 比の幾何平均 | 0.908 → 0.599 |
| HB 比が 0.50 以下 | 2/75 → 17/75 |

両版の `--once` は終了コード 0 だった。
[サブセット 75 項目の集計](../research/2026-12-30-hb-ft-2x/raw/subset-summary.tsv)を保存した。

## 出力照合とハッシュの計測費

4 件の Prepared サブセットを別プログラムで作り、3 回ずつ基準と試行版の出力を全バイト照合した。
全 12 回が一致した。
サブセット API と FNV-1a の計算を別々の項目として計測した。

| フォント | 文字数 | グリフ ID | サブセット API のサイクル数比 | FNV-1a 単体のサイクル数比 |
| --- | ---: | --- | ---: | ---: |
| Roboto | 64 | 詰め直し | 0.427 | 0.994 |
| Noto Nastaliq Urdu | 370 | 維持 | 0.650 | 1.000 |
| Source Han Sans | 512 | 詰め直し | 0.402 | 1.000 |
| Mplus1p | 8,331 | 詰め直し | 0.264 | 1.000 |

[項目別 TSV](../research/2026-12-30-hb-ft-2x/raw/subset-diagnostic-summary.tsv)と[出力照合ログ](../research/2026-12-30-hb-ft-2x/raw/subset-diagnostic-byte-comparison.tsv)を保存した。
この表のサイクル数比は sofel の前後であり、HarfBuzz との比較には通常のハーネスを使う。
[基準](../research/2026-12-30-hb-ft-2x/raw/subset-generic-profile.txt)と[試行版](../research/2026-12-30-hb-ft-2x/raw/subset-trial-profile.txt)のプロファイルを保存した。

試行版では `Serializer::object` の公開戻り値の型が変わるため、採用は保留する。
