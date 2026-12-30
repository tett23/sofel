# 可変アウトラインのコピー削減と Unicode プロパティの統合

2026-12-30 に Apple M1 Max、macOS 27.0、rustc 1.100.1 で、`675e3109` の汎用ビルドを共通の基準ソースとして二つの試行を測った。
CPU サイクル数と命令数は `proc_pid_rusage` を使い、150 ms を目安とする交互実行を試行ごとに 3 回繰り返した。
HarfBuzz は `3df40d9b`、FreeType は `37515cf5` である。

## FreeType 互換の gvar 評価

計測対象 6 項目に対して両ビルドの `--once` が終了コード 0 だった。
RobotoFlex の可変アウトライン 48 px はサイクル数が 1.6% 減り、SourceSerif は 4.1% 減った。
CFF の AdobeVFPrototype はサイクル数中央値比が 0.999 と 1.001 で、命令数は同水準だった。

| 入力 | 項目 | 試行対対照のサイクル比 | 命令数比 | 試行版の FT 比 | 試行版の HB 比 |
| --- | --- | ---: | ---: | ---: | ---: |
| RobotoFlex | 48 px | 0.984 | 0.986 | 2.200 | 2.729 |
| RobotoFlex | 未スケーリング | 0.987 | 0.986 | 2.298 | 2.659 |
| SourceSerif | 48 px | 0.959 | 0.966 | 1.279 | 2.030 |
| SourceSerif | 未スケーリング | 0.954 | 0.965 | 1.334 | 1.912 |

[項目別 TSV](../research/2026-12-30-hb-ft-2x/raw/gvar-summary.tsv)と[試行版プロファイル](../research/2026-12-30-hb-ft-2x/raw/gvar-trial-profile.txt)を保存した。
[対照プロファイル](../research/2026-12-30-hb-ft-2x/raw/codegen-paired-generic-profile.txt)と同様に、試行版でも `gvar::apply_ft` と `GlyphVariationData::from_offsets` が上位だった。

## Unicode プロパティ

HarfBuzz の `perf/texts` の 1,682,970 コードポイントについて照会した。
旧版と試行版の4属性は、全コードポイントと範囲外 3 点で一致した。
統合表はロック済み UCD の入力から再生成し、試作に含む表とバイト単位で一致した。

| 照会 | 試行対対照のサイクル比 | 命令数比 | 対照の HB 比 | 試行版の HB 比 |
| --- | ---: | ---: | ---: | ---: |
| 4 属性 | 0.458 | 0.507 | 0.546 | 0.232 |
| General Category | 1.014 | 1.048 | 0.602 | 0.607 |
| Canonical Combining Class | 1.421 | 2.706 | 0.427 | 0.609 |
| Script | 1.115 | 1.045 | 0.503 | 0.560 |
| Bidi Mirroring Glyph | 0.583 | 1.121 | 0.946 | 0.553 |

[項目別 TSV](../research/2026-12-30-hb-ft-2x/raw/unicode-summary.tsv)、[旧版](../research/2026-12-30-hb-ft-2x/raw/unicode-generic-profile.txt)と[試行版](../research/2026-12-30-hb-ft-2x/raw/unicode-trial-profile.txt)の CPU プロファイルを保存した。
照会処理は両方ともベンチマークのループにインライン化されていた。
4 属性の同時照会は HB 比 0.50 以下に達した。
単独照会の回帰があるため、統合表による全面置換は保留する。
