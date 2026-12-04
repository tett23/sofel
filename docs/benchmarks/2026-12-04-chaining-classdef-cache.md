# 連鎖コンテキストの ClassDef キャッシュ

2026-12-04 に、macOS 27.0 arm64、Apple M1 Max、Rust 1.100.0 で、互換機能を完了した基準 `cf5660ad` と [ADR 0120](../adr/0120-cache-chaining-context-classdefs.md) の実装 `2bdd51cb` を計測した。64、256 スロットの版は、実装の容量だけを変更した。すべて同じフォントとコーパスを使い、同じ HarfBuzz 15.1.0 と FreeType のライブラリにリンクして release ビルドした。

隔離コピーで `bench/src/harness.rs` の計測バッチ数を 7 にした。ウォームアップは標準と同じく 3 バッチで、各バッチの最短時間は 10 ms とした。基準、64、128、256 スロットの順に測った。各版ではペルシア語、英語の順に次のコマンドを実行した。

```sh
cargo build --release --offline --manifest-path bench/Cargo.toml
bench/target/release/sofel-bench --testdata target/testdata --filter 'shaping fa-thelittleprince.txt'
bench/target/release/sofel-bench --testdata target/testdata --filter 'shaping en-thelittleprince.txt'
```

表は1回あたりの中央値 ± 中央絶対偏差である。先頭行の計測はフォントとシェーピング計画の準備を含む。全文は行ごとにシェーピングし、フォントと計画を再利用する。

| 容量 | Gulzar 全文 (ms) | Gulzar 先頭行 (µs) | Roboto 全文 (ms) | Roboto 先頭行 (µs) |
| --- | ---: | ---: | ---: | ---: |
| キャッシュなし | 4494.7 ± 34.1 | 1561.1 ± 31.6 | 24.48 ± 0.66 | 45.4 ± 0.7 |
| 64 | 3457.0 ± 45.8 | 1554.3 ± 113.8 | 25.08 ± 0.19 | 72.4 ± 10.8 |
| 128 | 3294.2 ± 34.6 | 1421.0 ± 47.0 | 23.96 ± 0.24 | 45.4 ± 0.7 |
| 256 | 3556.9 ± 108.7 | 1345.5 ± 5.0 | 23.90 ± 0.50 | 44.5 ± 0.4 |

128 スロットを選んだ。Gulzar 全文の中央値は 26.7% 短くなり、3つの対照項目の中央値は基準以下だった。以前の隔離試作では計測順を入れ替え、Gulzar 全文について 4860.1 → 3276.1 ms と 4780.5 → 3616.3 ms を得た。

別の実行では、128 スロットの版でヒットとミスを数え、HarfBuzz と1行ずつ照合する最初の実行だけを集計した。Gulzar の 923 行に対し、連鎖コンテキストの形式2・4を合計 141,363,634 回参照し、そのうち 140,520,303 回（99.40%）がヒットした。計時にはこのカウンターを含めなかった。
