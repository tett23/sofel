# 2 倍速試行前の可変アウトラインと Unicode プロパティ

2026-12-30 に先行試行の fat LTO ベンチマークを Apple M1 Max、macOS 27.0 で実行した。
計測モードは `SOFEL_PAIRED_MS=120` で、各行のバッチ数は 3 だった。
比は sofel の CPU サイクル数を相手の CPU サイクル数で割った値である。

| 入力 | 項目 | sofel サイクル数 | FT 比 | HB 比 |
| --- | --- | ---: | ---: | ---: |
| RobotoFlex-Variable | outline 48px wght=500 | 7,421,803 | 2.14 | 2.67 |
| SourceSerifVariable-Roman | outline 48px wght=500 | 6,299,207 | 0.94 | 1.99 |
| AdobeVFPrototype | outline 48px wght=500 | 5,551,264 | 1.33 | 1.32 |
| perf/texts | Unicode properties | 20,701,813 | 対象外 | 0.53 |

対象の sofel コードは `f3cda04e`、計測プログラムを含むブランチの先端は `675e3109` である。
参照ライブラリは HarfBuzz `3df40d9b` と FreeType `37515cf5` である。
計測コマンドは以下のとおりである。

```sh
SOFEL_PAIRED_MS=120 SOFEL_PAIRED=baseline-focused.tsv   ./bench/target-lto/release/sofel-bench   --filter 'outline 48px wght=500|Unicode properties'
```

[未加工の TSV](../research/2026-12-30-hb-ft-2x/raw/baseline-focused.tsv)には経過時間と命令数も含む。
この計測はプロファイルする項目の選定に使った。
CPU 指定試行の前後差には、同一コンパイラで再ビルドした値を使う。
