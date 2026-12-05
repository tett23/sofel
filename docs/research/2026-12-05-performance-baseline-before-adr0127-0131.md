# 5件の高速化の実装前ベンチマーク

5件の実装前に、[root ADR 0122](../adr/0122-index-mark-filtering-sets.md) をマージした main の `ecac0559` を計測した。
採択PR #445 のマージコミットとの差分は文書だけである。
Linux x64 と macOS arm64 の各ランナーで、ネイティブと Wasmtime の各350項目を計測した。
HarfBuzz と FreeType は `testdata.lock` に固定した版を使い、sofel と同じランナーと実行形式で比較した。
環境、中央値、中央絶対偏差と全項目は原本にある。
[計測ワークフロー](https://github.com/tett23/sofel/actions/runs/47480778658) [Linux x64 の原本](../benchmarks/2026-12-05-baseline-before-adr0127-0131-ci-linux-x64.md) [macOS arm64 の原本](../benchmarks/2026-12-05-baseline-before-adr0127-0131-ci-macos-arm64.md)

## 全項目の比較

比は sofel の時間を参照実装の時間で割った値である。
v1 の性能目標は、対応する参照実装に対し項目ごとに比0.50以下とする。
集計には原本に表示された丸め後の比を使う。
両方の参照がある項目はそれぞれに数える。
[ロードマップ](../roadmap.md#性能)

| 実行環境 | FreeType 比較項目 | FreeType 比 0.50 以下 | FreeType 比 1 超 | HarfBuzz 比較項目 | HarfBuzz 比 0.50 以下 | HarfBuzz 比 1 超 | 参照なし |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Linux x64 ネイティブ | 157 | 21 | 122 | 253 | 27 | 200 | 14 |
| Linux x64 wasm | 157 | 20 | 106 | 253 | 29 | 188 | 14 |
| macOS arm64 ネイティブ | 157 | 20 | 105 | 253 | 28 | 191 | 14 |
| macOS arm64 wasm | 157 | 20 | 112 | 253 | 27 | 180 | 14 |

## 主要項目の比較

### Linux x64 ネイティブ

| 項目 | 単位 | sofel | FreeType | sofel ÷ FreeType | HarfBuzz | sofel ÷ HarfBuzz |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Gulzar 全文 | s | 5.530 | — | — | 1.205 | 4.59 |
| Gulzar 先頭行 | ms | 2.276 | — | — | 1.863 | 1.22 |
| Duployan 全文 | s | 6.846 | — | — | 2.232 | 3.07 |
| Duployan 先頭行 | ms | 24.740 | — | — | 8.216 | 3.01 |
| RobotoFlex 位置切り替えと照会 | µs | 20.1 | 1.8 | 10.91 | 3.0 | 6.80 |
| RobotoFlex ラスタ 12 ppem | ms | 4.627 | 4.508 | 1.03 | — | — |
| RobotoFlex ラスタ 96 ppem | ms | 60.182 | 43.404 | 1.39 | — | — |
| TwemojiMozilla レイヤー列 | µs | 0.3 | 0.1 | 4.00 | 0.1 | 2.14 |
| TwemojiMozilla COLRv0 12 ppem | µs | 36.5 | 21.3 | 1.72 | — | — |
| TwemojiMozilla COLRv0 24 ppem | µs | 53.3 | 33.2 | 1.61 | — | — |
| TwemojiMozilla COLRv0 48 ppem | µs | 111.0 | 72.3 | 1.54 | — | — |
| Source Han Sans CID 索引なし | ms | 205.054 | 0.442 | 463.61 | — | — |
| Source Han Sans 前処理済み1918グリフ | ms | 12.528 | — | — | 6.566 | 1.91 |

### Linux x64 wasm

| 項目 | 単位 | sofel | FreeType | sofel ÷ FreeType | HarfBuzz | sofel ÷ HarfBuzz |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Gulzar 全文 | s | 7.405 | — | — | 1.935 | 3.83 |
| Gulzar 先頭行 | ms | 3.208 | — | — | 3.135 | 1.02 |
| Duployan 全文 | s | 10.918 | — | — | 3.221 | 3.39 |
| Duployan 先頭行 | ms | 38.563 | — | — | 11.997 | 3.21 |
| RobotoFlex 位置切り替えと照会 | µs | 32.2 | 3.1 | 10.37 | 4.4 | 7.29 |
| RobotoFlex ラスタ 12 ppem | ms | 6.785 | 5.830 | 1.16 | — | — |
| RobotoFlex ラスタ 96 ppem | ms | 97.403 | 52.675 | 1.85 | — | — |
| TwemojiMozilla レイヤー列 | µs | 0.3 | 0.2 | 1.40 | 0.3 | 1.23 |
| TwemojiMozilla COLRv0 12 ppem | µs | 52.9 | 32.9 | 1.61 | — | — |
| TwemojiMozilla COLRv0 24 ppem | µs | 81.0 | 53.0 | 1.53 | — | — |
| TwemojiMozilla COLRv0 48 ppem | µs | 165.0 | 117.9 | 1.40 | — | — |
| Source Han Sans CID 索引なし | ms | 331.935 | 0.452 | 733.80 | — | — |
| Source Han Sans 前処理済み1918グリフ | ms | 16.142 | — | — | 8.537 | 1.89 |

### macOS arm64 ネイティブ

| 項目 | 単位 | sofel | FreeType | sofel ÷ FreeType | HarfBuzz | sofel ÷ HarfBuzz |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Gulzar 全文 | s | 2.984 | — | — | 0.717 | 4.16 |
| Gulzar 先頭行 | ms | 1.380 | — | — | 1.605 | 0.86 |
| Duployan 全文 | s | 4.259 | — | — | 1.804 | 2.36 |
| Duployan 先頭行 | ms | 17.845 | — | — | 6.641 | 2.69 |
| RobotoFlex 位置切り替えと照会 | µs | 15.1 | 1.2 | 12.25 | 2.0 | 7.39 |
| RobotoFlex ラスタ 12 ppem | ms | 3.071 | 2.960 | 1.04 | — | — |
| RobotoFlex ラスタ 96 ppem | ms | 48.148 | 43.954 | 1.10 | — | — |
| TwemojiMozilla レイヤー列 | µs | 0.1 | 0.0 | 2.65 | 0.1 | 1.51 |
| TwemojiMozilla COLRv0 12 ppem | µs | 18.9 | 12.5 | 1.51 | — | — |
| TwemojiMozilla COLRv0 24 ppem | µs | 24.3 | 18.2 | 1.33 | — | — |
| TwemojiMozilla COLRv0 48 ppem | µs | 46.3 | 39.5 | 1.17 | — | — |
| Source Han Sans CID 索引なし | ms | 166.316 | 0.201 | 827.56 | — | — |
| Source Han Sans 前処理済み1918グリフ | ms | 12.415 | — | — | 6.938 | 1.79 |

### macOS arm64 wasm

| 項目 | 単位 | sofel | FreeType | sofel ÷ FreeType | HarfBuzz | sofel ÷ HarfBuzz |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Gulzar 全文 | s | 3.968 | — | — | 1.086 | 3.65 |
| Gulzar 先頭行 | ms | 1.574 | — | — | 1.560 | 1.01 |
| Duployan 全文 | s | 7.217 | — | — | 1.983 | 3.64 |
| Duployan 先頭行 | ms | 24.156 | — | — | 7.778 | 3.11 |
| RobotoFlex 位置切り替えと照会 | µs | 19.3 | 1.7 | 11.06 | 2.3 | 8.24 |
| RobotoFlex ラスタ 12 ppem | ms | 3.637 | 3.946 | 0.92 | — | — |
| RobotoFlex ラスタ 96 ppem | ms | 51.130 | 44.512 | 1.15 | — | — |
| TwemojiMozilla レイヤー列 | µs | 0.2 | 0.1 | 2.05 | 0.1 | 1.22 |
| TwemojiMozilla COLRv0 12 ppem | µs | 27.9 | 18.5 | 1.51 | — | — |
| TwemojiMozilla COLRv0 24 ppem | µs | 44.4 | 29.7 | 1.50 | — | — |
| TwemojiMozilla COLRv0 48 ppem | µs | 88.4 | 72.5 | 1.22 | — | — |
| Source Han Sans CID 索引なし | ms | 236.978 | 0.259 | 915.42 | — | — |
| Source Han Sans 前処理済み1918グリフ | ms | 11.937 | — | — | 6.841 | 1.74 |

## 実装候補の前後比較

- RobotoFlex 96 ppem は、重なり部分を分離した試作で Linux ネイティブの両組が16.0〜18.2%短縮した。Roboto と SourceSerif の対照が両組で延びたため、試作は採用条件を満たさなかった。[ラスタの4試行](../benchmarks/2026-12-05-raster-subpixel-spans.md)
- Coverage と ClassDef の読み取り変更は、再試行で Duployan 全文が1.6〜1.7%短縮した。Mplus1p の横書きと縦書きの全文が両組で延びたため、試作は採用条件を満たさなかった。[固定幅ビューの2試行](../benchmarks/2026-12-05-fixed-width-layout-records.md)
- Gulzar の連鎖ルールを明示的に準備する試作では、再試行で準備込みの全文が21.5〜21.8%短縮した。通常の Mplus1p の横書き全文と縦書き先頭行が両組で延びたため、試作は採用条件を満たさなかった。[初回](../benchmarks/2026-12-05-opt-in-chain-rules-first-trial.md) [再試行](../benchmarks/2026-12-05-opt-in-chain-rules-inline-trial.md)
- COLRv0 のレイヤーと色を逐次読み、ロード済み輪郭を再利用した版では、TwemojiMozilla 12 ppem が両組で28.2〜29.0%短縮した。全画素と配置の前後比較、および FreeType 適合テストが通った。[COLRv0 の4方式の計測](https://github.com/tett23/sofel/actions/runs/47481813270)
- CI の適合テストを二分割すると、3組の全体時間の中央値は4,171秒から3,187秒になった。差984秒が分割版の中央絶対偏差1,270秒を超えなかったため、通常CIへの導入を見送った。[CI分割の3組の実測](../benchmarks/2026-12-05-conformance-sharding-ci.md)
