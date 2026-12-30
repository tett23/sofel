# ADR 0324: ShapePlan の feature を作業配列内でソート・統合する試行

Status: discarded

## 文脈

[root ADR 0318](0318-experiment-shape-plan-stage-feature-borrow.md) では、stage ごとの feature 配列コピーを省いた。
warm builder の命令数の幾何平均は 8.7% 減った。HarfBuzz と出力が一致した 7 条件の対 HB サイクル比は 0.745 から 0.744 になった。
Gulzar の試行側の主スレッド 2,661 標本では、feature の安定ソートに特化したスタックのうち、上位の 3 シンボルだけで 292 標本を占めた。

## 決定

既存の feature のソートと統合を、同じ作業配列内で行う。
複雑な経路では、一意な投入順を含む既存の `(tag, seq)` キーのまま、作業領域の確保を要しない不安定ソートを使う。
同じ tag の連続範囲を先頭要素に統合し、独立した merged 配列を作らない。
入力順を使う simple 経路でも、従来どおり隣接した同じ tag だけを統合する。
lookup のソート、stage 境界、FeatureVariations、langsys の探索、公開 API は維持する。

## 不変条件と受けいれ条件

- I1: 同じ tag の入力順と、global・fallback・stage の統合順が一致する。
- I2: simple 経路では、離れて出現する同じ tag の処理順とマスクの割り当てが一致する。
- A1: [root ADR 0318](0318-experiment-shape-plan-stage-feature-borrow.md) のコーパス全件について、対照と試行の glyph、位置、cluster、flags が一致する。対 HB 比は HB とも出力が一致する条件を使う。
- A2: warm/cold の既存条件を各 3 プロセスで測り、Gulzar の warm builder の CPU プロファイルを前後で採る。改善幅と後退した条件を記録する。

## 検証

既存の shaping unit test と [root ADR 0318](0318-experiment-shape-plan-stage-feature-borrow.md) の計測入口を再利用する。
global と range 指定が同じ tag に複数現れる場合を、従来の統合結果と照合する。

## 参考文献

- sofel、`docs/benchmarks/2026-12-30-hb-ft-2x-stage-feature-borrow.md`。
- sofel、`docs/research/2026-12-30-hb-ft-2x/raw/stage-feature-borrow-trial-profile.txt`。
