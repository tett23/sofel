# ADR 0327: 新規 ShapePlan の通常 feature lookup 列を builder で共有する試行

Status: proposed

## 文脈

[root ADR 0318](0318-experiment-shape-plan-stage-feature-borrow.md) の Gulzar warm B では HB に対する cycle 比が0.566で、0.50へは同一作業の自前 cycles を11.66%減らす必要がある。CPU profile の `feature_lookups` 子ツリーは主スレッド2,661標本中324標本だった。この標本割合は削減できる時間ではない。現行 `ShapePlanBuilder` は同じ face の `Layout` を保持するが、`MapBuilder::feature_lookups` は新規 plan ごとに通常 FeatureList の lookup index を読み直す。

## 実装すること

`ShapePlanBuilder` の作成時に GSUB/GPOS の通常 FeatureList の lookup 列を feature index 順に読み、既存の lookup_count 制限・昇順ソート・重複除去を適用して保持する。builder の `build` が `MapBuilder` を使う間だけその列を借用し、新しい `ShapePlan` に借用を残さない。通常列は計画ごとの走査と確保を避ける。FeatureVariations の置換、`lookup_conditions`、`include_base` と追加 lookup は各 plan で従来どおり評価し、結合後の制限・ソート・重複除去も維持する。通常の `ShapePlan::new` は従来経路を使う。公開 API、plan の寿命、langsys の BTreeMap と GLOBAL_SEARCH は変更しない。

## 不変条件

通常 feature と variation feature の lookup 順序、重複、欠損・破損時の扱いを既存経路と一致させる。準備費は builder の新規作成に、保持容量は builder の容量に数え、warm plan の費用へ移さない。[root ADR 0318](0318-experiment-shape-plan-stage-feature-borrow.md) と同じ4フォントと追加系列で glyph ID、cluster、位置、flags、エラーを照合し、既知の Gulzar alternate 差を別扱いにする。

## 検査と判定

既存の plan と variation テストに加え、通常 lookup の重複・範囲外・破損、variation の置換と `include_base` を短いテストで比較する。[root ADR 0318](0318-experiment-shape-plan-stage-feature-borrow.md) と同じ入口で、cold builder 準備、warm 新規 plan の構築と drop、保持容量を分け、対照と試行を3反復以上比較する。Gulzar warm B を前後で CPU sample し、出力一致と独立に cycle・instruction・確保を記録する。結果の成否と raw を `docs/research/2026-12-30-hb-ft-2x/`、スナップショットを `docs/benchmarks/` に保存する。
