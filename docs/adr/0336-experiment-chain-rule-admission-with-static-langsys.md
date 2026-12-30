# ADR 0336: 静的 langsys map と chained rule admission を同じ builder で試す

Status: proposed

## 文脈

[root ADR 0331](0331-experiment-shape-plan-langsys-feature-map.md) は新規 ShapePlan の warm B で langsys の tag→FeatureIndex 構築を共有し、7一致条件の自前 cycle 幾何平均を0.8818倍にした。一方、Gulzar base の B/HB 中央値は0.5566で2倍に届かず、一部の cold 準備費と保持 heap は増えた。[root ADR 0328](0328-experiment-chain-rule-admission-length.md) の chained rule admission は別の対照で Gulzar cold B の自前 cycles を22.0%減らしたが、warm は幾何平均1.005倍だった。両変更を一つの固定バイナリで測った結果はない。

## 実装すること

[root ADR 0331](0331-experiment-shape-plan-langsys-feature-map.md) の測定済み隔離版を対照とし、[root ADR 0328](0328-experiment-chain-rule-admission-length.md) の `sofel-read` の二ファイルの差分だけを適用する。admission の lookup record のバイト長を専用検査で求め、通常の `ChainRule::new`、公開 rule view、診断、shaping、[root ADR 0331](0331-experiment-shape-plan-langsys-feature-map.md) の静的 langsys map は変えない。既存 C 参照、固定フォント、manifest、bench 設定を共有する。

## 不変条件

rule と rule set の admission の成否、費用、budget の終了位置が元の parser と一致する。壊れた count、切り詰め、空入力、null offset、最大幅を含める。固定4フォントの未準備 Font、準備済み Font、builder の glyph ID、cluster、位置、flagsを対照と一致させる。HB との既知の Gulzar alternate 1件は比較対象に残し、性能達成の分母からだけ除く。

## 検査と判定

`sofel-read` の既存・専用テストを `-j2` で通した後、同じ C 参照で25,686件の manifest と全出力を exact preflight で照合する。対照・試行を交互に3プロセス以上、各条件の cold 準備・初回構築・drop と warm 新規構築・drop、cycles/instructions、保持 heap・stack を分けて測る。Gulzar base B の cold と warm は対照・試行を同じ範囲で CPU sample し、試行の起動と別試行の重複時刻を記録する。7一致条件の B/HB 比と自前 cycle を別々に判定し、2倍達成は反復と出力の両方が揃った条件だけに限る。成功・失敗と生ログを `docs/research/2026-12-30-hb-ft-2x/`、性能スナップショットを `docs/benchmarks/` に残す。
