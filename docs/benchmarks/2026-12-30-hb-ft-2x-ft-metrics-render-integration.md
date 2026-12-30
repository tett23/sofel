# FT メトリクス互換経路に作業領域と直接描画を組み合わせる

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。32 ppem の非ヒント描画の固定集合で、従来の prepared charmap、両側の作業領域と sofel の ShapePlan の保持、glyf 直接描画とフォント別レイアウト保持、グレースケール行コピーの追加を順に比較した。

| 文字数 | HB+FT と全位置・全画素が一致した行 | 従来 | 作業領域・plan 保持 | 描画の組み合わせ | 行コピー追加 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 100 | 5/6 | 1.035 | 0.591 | 0.558 | 0.556 |
| 1,000 | 40/52 | 0.707 | 0.615 | 0.590 | 0.590 |
| 10,000 | 440/597 | 0.739 | 0.600 | 0.609 | 0.620 |

数値は HB+FT に対する warm のサイクル数比。各条件で 3 プロセス、各プロセスで warm 5 回のペア比の中央値を取り、3 プロセスの中央値を示した。適用した全 485 行で位置と画像は一致し、37,833 コールバックも不一致 0 件だった。対象外の入力の性能はこの試行から評価していない。

100 字では複合条件で 0.556 まで下がった。10,000 字では作業領域・plan 保持の 0.600 が最小で、行コピー追加は命令数比を 0.808 から 0.796 に下げた一方、サイクル数比は 0.620 に増えた。長さ全体で行コピーを採用する根拠は得られなかった。

従来と保持の条件には同じバイナリを使い、描画・行コピーには `face-layout-cache` feature を有効にしたバイナリを使った。後者のビルドは従来条件の同一プロセス用分岐を加える前のコードである。従来条件の cold は、保持条件の計測を済ませてから空のオブジェクトで開始した。CPU キャッシュ条件を交替していないため、cold の比はログに残して条件間の優劣の判定から外した。FT charmap と canvas の一部の保持量は採取した。layout pool、raster、scratch の保持ピークは未計測。

1,000 字の CPU プロファイルでは、行コピー前の `SofelLineCanvas::composite` は 184/2,726 標本、行コピー後は 86/2,831 標本だった。両条件とも `render_points` が 1,100 標本を超えて最も多かった。

- [3 反復の集計](../research/2026-12-30-hb-ft-2x/raw/ft-metrics-integrated-summary.tsv)と[コールバック照合](../research/2026-12-30-hb-ft-2x/raw/ft-metrics-integrated-query.out)
- [描画の組み合わせ](../research/2026-12-30-hb-ft-2x/raw/ft-metrics-integrated-draw-profile.txt)、[行コピー追加](../research/2026-12-30-hb-ft-2x/raw/ft-metrics-integrated-copy-profile.txt)、[HB+FT](../research/2026-12-30-hb-ft-2x/raw/ft-metrics-integrated-reference-profile.txt) の CPU プロファイル
- [統合差分](../research/2026-12-30-hb-ft-2x/ft-metrics-render-integration-trial.patch)
