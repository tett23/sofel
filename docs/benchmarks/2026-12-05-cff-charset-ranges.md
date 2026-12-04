# CFF charset の範囲を順に読むサブセット化

2026-12-05 に、macOS 27.0 arm64、Apple M1 Max、Rust 1.100.0 で、基準 `e7b06808` と [ADR 0119](../adr/0119-stream-cff-subset-charset-ranges.md) の実装 `2bb91aee` を計測した。両方を同じテストデータと HarfBuzz 15.1.0 のライブラリで release ビルドした。隔離コピーで `Bench::wanted` を下表のフォント名と項目名に一致する4組に絞り、ほかの計測条件には標準の設定を使った。各実行で3バッチのウォームアップと30バッチの計時を行った。

```sh
cargo build --release --offline --manifest-path bench/Cargo.toml
bench/target/release/sofel-bench --testdata target/testdata
```

実行順は変更前、変更後、変更後、変更前。値は sofel の1回当たりの中央値 ± 中央絶対偏差で、単位は µs。

| フォント | ベンチマーク項目 | 変更前 1回目 | 変更後 1回目 | 変更前 2回目 | 変更後 2回目 |
| --- | --- | ---: | ---: | ---: | ---: |
| SourceHanSans-Regular_subset | `subset prepared (1918 glyphs, retain-gids)` | 43666.6 ± 693.9 | 10231.9 ± 182.8 | 42575.9 ± 287.4 | 10500.1 ± 433.7 |
| SourceHanSans-Regular_subset.otf | `subset unicode range 10, retain-gids` | 31958.8 ± 652.3 | 815.2 ± 20.2 | 31851.8 ± 301.1 | 796.4 ± 18.9 |
| SourceHanSans-Regular_subset.otf | `subset unicode range 10` | 151.8 ± 5.6 | 114.7 ± 2.0 | 149.5 ± 2.2 | 113.9 ± 1.4 |
| Roboto-Regular.ttf | `subset unicode range 10, retain-gids` | 57.8 ± 1.7 | 57.3 ± 1.6 | 56.4 ± 1.3 | 57.9 ± 0.9 |

Source Han Sans のグリフ番号保持では、前処理済みの1918グリフが約4.1〜4.3倍、先頭10文字が約39〜40倍速くなった。グリフ番号を詰めた先頭10文字でも短縮し、Roboto の差は繰り返しの揺れと同程度だった。4組とも、計時前の HarfBuzz との照合を各実行で通過した。
