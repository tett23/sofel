# ADR 0325: ラスタ・ネイティブヒンティング・サブセットの試行を同一ビルドで比較する

Status: proposed

## 文脈

[root ADR 0309](0309-experiment-combined-freetype-compatible-render.md) では、直接ラスタと縮小した autofit の併用により固定 387 項目の自前サイクル数の幾何平均が 5.4% 減った。
[root ADR 0315](0315-experiment-subset-table-bulk-copy.md) と [root ADR 0320](0320-experiment-native-hint-empty-glyph-zone.md) は、サブセットと native TrueType ロードでそれぞれ改善した。
変更を同じバイナリに置いた場合は、コードの配置、共通ライブラリへの依存、実行経路の重なりで個別の結果と異なる可能性がある。

## 決定

固定 `675e3109` から作った [root ADR 0309](0309-experiment-combined-freetype-compatible-render.md) の試行版を対照にする。試行には [root ADR 0315](0315-experiment-subset-table-bulk-copy.md) の公開 `Object` 互換のサブセット差分と、[root ADR 0314](0314-experiment-native-hint-lazy-vertical-phantoms.md) を含む [root ADR 0320](0320-experiment-native-hint-empty-glyph-zone.md) のネイティブローダ差分を加える。
公開 API を維持するための serializer helper と計測入口は両版に同じように適用し、C 参照のコミットと release ビルド設定を揃える。
固定 387 項目の元の比較と、FreeType v40 の入出力を厳密に照合した native TrueType の比較を別に測る。
サブセットの出力生成後の作業は元の 387 項目の定義を維持する。個別に出力同等性を照合した条件は、照合結果と性能比を関連付けて記録する。

## 不変条件と受けいれ条件

- I1: 固定 387 項目の識別子と `--once` の出力は両版で一致する。
- I2: 72 項目のサブセット出力は両版でバイト一致し、native は 5 フォントの全 glyph・両 target で点座標、生タグ、輪郭終点、advance が FreeType v40 と一致する。
- A1: 差分適用位置とテストコマンド、出力の比較結果を記録する。
- A2: 固定 387 項目と native 比較を各 3 プロセスで測り、HB・FT に対するサイクル比と命令数、および対照から後退した条件を記録する。
- A3: 対照と試行でラスタ、サブセット、native の CPU プロファイルを採る。

## 検証

固定 387 項目に加わる診断項目は、項目名で区別して集計する。
いずれかの出力が変われば差を再現し、その条件を性能目標の判定から外す。

## 参考文献

- sofel、`docs/benchmarks/2026-12-30-hb-ft-2x-combined-ft-individual.md`。
- sofel、`docs/benchmarks/2026-12-30-adr0315-subset-table-bulk.md`。
- sofel、`docs/benchmarks/2026-12-30-hb-ft-2x-native-empty-glyph-zone.md`。
