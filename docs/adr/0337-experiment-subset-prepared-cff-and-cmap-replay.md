# ADR 0337: 先行の少数文字サブセット改善を公開 Object 互換版に合成する試行

Status: proposed

## 文脈

[root ADR 0322](0322-experiment-subset-output-hash-outside-timing.md) では、固定 72 出力が HarfBuzz とバイト一致した。
出力生成と解放を比較したサイクル数比は幾何平均 0.574 だった。
先行 `d8ed17aa` と `1731fd61` は、小さいサブセットに残る cmap 全体走査・確保と CFF の再準備、レイアウトの一時配列を同時に減らした。先行の FNV 込みの記録は 0.592→0.528 だった。先行版の serializer の公開型と、現在の公開 Object API を保った版では構成が異なる。

## 決定

[root ADR 0322](0322-experiment-subset-output-hash-outside-timing.md) の試行版を対照に、`6b73da8f..1731fd61` のうち `sofel-subset` と CFF read helper の差分を隔離版に適用する。
`sofel-write` は現在の public Object API と、[root ADR 0315](0315-experiment-subset-table-bulk-copy.md) の共通 helper を使い続ける。先行 serializer の内部配置や先行 bench の計時変更は移さない。
先行の変更は合わせたまま比較し、個々の寄与は既に別測定した [root ADR 0332](0332-experiment-cff-sid-map-dense-low.md) と未検証の部分を区別する。

## 不変条件と受けいれ条件

- I1: 公開 `Serializer::object` と `Object`、既存呼出し、出力のバイト列が維持される。
- I2: 固定 72 実出力は Rust と HB の前後各版でバイト一致する。前処理だけの 3 項目を別に扱う。
- A1: `sofel-write` と `sofel-subset` の既存テストを実行し、[ADR 0257](0257-zero-alloc-subset-csr-dag-and-arena.md) の確保条件を含めて結果を記録する。
- A2: ハッシュなしの 75 項目を各 3 プロセスで計測し、実出力 72 項目の HB 比と後退を記録する。
- A3: Source Sans と Roboto の少数文字または少数 glyph の対象で、対照と試行を CPU sample する。

## トレードオフ

複数箇所の先行最適化を一度に再現するため、計測値から各手法の独立した効果は推定できない。固定条件で再現できた場合に、公開 API と確保条件を保つ差分の候補とする。

## 参考文献

- sofel、`docs/research/2026-12-30-hb-ft-2x/prior/subset.md` の案 3。
- sofel、`docs/benchmarks/2026-12-30-adr0322-subset-output-scope.md`。
