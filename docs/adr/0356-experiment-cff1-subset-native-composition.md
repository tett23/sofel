# ADR 0356: サブセットと静的 CFF1 の改善を一つの固定ビルドで測る

Status: proposed

## 文脈

[root ADR 0347](0347-experiment-subset-second-wave-replay.md) は同じ出力の 72 サブセット項目について、HB 比の幾何平均が 3 回とも 0.438～0.439 だった。[root ADR 0339](0339-experiment-cff1-plain-unhinted-outline.md) と [root ADR 0345](0345-experiment-cff1-ft-exact-output.md) は静的 CFF1 の 9 条件で FT と全出力が一致し、3 回とも FT の半分以下のサイクル数だった。両試行の対照は異なる。サブセット・CFF1・ネイティブロードを同じ設定の実行体へ組み合わせた場合の性能と出力を確かめる。

## 決定

[root ADR 0325](0325-experiment-stacked-native-and-subset.md) の固定試行を対照とする。試行には [root ADR 0347](0347-experiment-subset-second-wave-replay.md) で照合した `sofel-subset` と CFF INDEX の HB 読取り、[root ADR 0339](0339-experiment-cff1-plain-unhinted-outline.md) の CFF1 短縮インタプリタを重ねる。差分を現在の共通計測に加え、C 参照とフォント・反復・バイナリ最適化オプションを揃える。既存の固定 387 項目は同じ出力範囲を維持し、サブセットのハッシュなし計時は既存 72 項目と同じ範囲で別に比較する。

## 受けいれ条件

- サブセット 72 項目を両版の HB 出力まで比較する。CFF1 は 9 条件の全出力、ネイティブは 15,498 件と cold 30 組を FT v40 と照合する。
- 固定 387 項目の試行/対照と対参照比を 3 組比較し、採用済みの個別改善の前後差を同一ビルドで確認する。計時と照合で同じ処理を使う。
- CFF1、サブセットと native の profile を前後で採り、単独試行での改善が併用でも再現した範囲・再現しなかった範囲を記録する。
