# ADR 0331: 新規 ShapePlan の langsys feature index を builder で共有する試行

Status: proposed

## 文脈

[root ADR 0327](0327-experiment-shape-plan-static-feature-lookups.md) は通常 feature lookup 列を builder へ移し、Gulzar base の新規 B plan の HB cycle 比を同一計測で0.639から0.567へ下げたが、2倍には届かなかった。`MapBuilder::compile` は選択済み GSUB/GPOS langsys の feature tag→index を plan ごとに BTreeMap へ構築する。これは face の静的な情報だが、現在の builder は共有しない。

## 実装すること

`ShapePlanBuilder` の準備時に GSUB/GPOS の script と default/named langsys を列挙し、各 langsys の tag→FeatureIndex を compact な共有領域へ置く。builder の `build` が `MapBuilder` を使う間だけ借用し、新しい `ShapePlan` には借用を残さない。script/language の選択、required feature、GLOBAL_SEARCH と fallback は既存の処理で行う。通常の `ShapePlan::new` と公開 API・寿命を保つ。[root ADR 0327](0327-experiment-shape-plan-static-feature-lookups.md) の lookup 列の処理には触れない。

## 不変条件

langsys 掲載順の最初の同一 tag が勝つよう、逆走査して map へ挿入する現行の意味を保つ。feature index が読めなければ逆走査を break し、feature tag が読めなければゼロ tag として保持する。GSUB と GPOS の一方で見つかれば GLOBAL_SEARCH を行わず、双方で見つからない時だけ従来どおり表全体を検索する。required feature の stage と fallback の mask を保つ。破損または準備予算を超える領域は従来検索へ戻す。

## 検査と判定

対照は [root ADR 0327](0327-experiment-shape-plan-static-feature-lookups.md) の固定バイナリとソース。標準の公開 API を使った4フォント・基準と追加系列の全出力、入力 manifest、既知の Gulzar alternate 差を同じ入口で比較する。重複 tag、破損 feature index、ゼロ tag、required feature、片側にだけある feature と GLOBAL_SEARCH の境界を短いテストで確認する。静的共有の冷準備、warm 新規 plan と drop、builder の heap・clone 費を分けて3反復以上測り、Gulzar base の B を前後で CPU sample する。後続の成功・失敗と生ログは `docs/research/2026-12-30-hb-ft-2x/`、性能スナップショットは `docs/benchmarks/` に保存する。
