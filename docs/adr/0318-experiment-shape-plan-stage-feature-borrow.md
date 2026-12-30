# ADR 0318: ShapePlan の stage が feature 配列を借用して lookup を作る

Status: proposed

## 文脈

[root ADR 0311](0311-experiment-prepared-font-fresh-plans.md) の CPU プロファイルでは、Gulzar で face の検証結果を保持した後、新規 plan の構築と破棄で `MapBuilder::compile` が最多だった。準備済みの経路でも builder は各 stage で `m.features.clone()` を繰り返す。clone を挟むのは、lookup を追加するメソッドが Map 全体を可変借用するためであり、メソッドが更新するのはその table の lookup 配列だけである。

## 変更

`MapBuilder::add_lookups` が対象の lookup 配列だけを可変借用する。stage のループでは `m.features` を借用して従来と同じ順に lookup を追加する。feature の収集・割り当て順、lookup の安定ソート、重複の集約、required feature、各 pause は維持する。最初の試行は繰り返していた配列の clone を省き、キャッシュやソートの変更は加えない。

## 受けいれ条件とテスト設計

`675e3109` へ [root ADR 0311](0311-experiment-prepared-font-fresh-plans.md) の計測入口を再適用して対照を作る。基準 4 フォントと properties/features を変える追加系列で全 glyph ID、cluster、位置、flags、エラーを照合する。Gulzar の追加系列にある既知の HB 出力差は達成判定から外す。既存の plan、複数 stage、可変 feature のテストも実行する。

毎回新規 plan を作り、同じ face を保持する T/B と HB の 3 ペアで計測し、冷えた経路も別に記録する。Gulzar の B を前後でサンプリングし、`MapBuilder::compile` とその割り当てを比較する。pass の回数や一時確保の減少と全体の性能を区別する。
