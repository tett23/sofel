# ADR 0344: gvar tuple header の検証ループを短くする試行

Status: discarded

## 文脈

[root ADR 0340](0340-experiment-gvar-ft-integer-delta-product.md) の変更なし対照は [root ADR 0264](0264-experiment-gvar-ft-original-points.md) と同じ production codeで、CPU profile の主スレッド2,514標本中631標本が `GlyphVariationData::from_offsets` のトップスタックだった。このうち tuple header の二つのu16読み、bit判定、checked add が227～235行に繰り返される。

## 実装すること

0340の変更なし対照と同じソースを隔離版に取り、`crates/sofel-read/src/gvar.rs` の `GlyphVariationData::from_offsets` の tuple header 検証ループだけを変更する。既存の shared point list を読み終えた後、`header_at..data_at` の slice で各4バイトのsize/indexを一度に読み、index bitから計算した座標バイト数だけ残りsliceを進める。12 bit countとu16 sizeの積がusize内に収まる範囲でsizeを集計し、最後にデータ終端を照合する。後段の `header`、tuple iterator、公開API、FreeType互換delta処理は変えない。

## 不変条件

gvar/cvar、shared points、0件、最大12 bit件数、切り詰め、header/data境界、axesの大きい値で旧実装と同じOption有無を返す。成功時のtuple数、shared points、tupleのindex・座標・データと公開結果を維持する。失敗時も範囲外のsliceへ進まない。

## 検査と判定

旧検証ループをテスト専用の対照として固定し、各境界の合成入力と固定フォントで前後のOption有無・公開結果を比較する。既存のsofel-read/gvarテストを`-j2`で通し、0340と同じ2フォント・位置・scaleの全出力を照合する。変更なし対照binaryを再ビルドせず、同じC参照、3交互プロセス以上で前後のcycles/instructionsとFT比を測る。前後を同範囲でCPU sampleし、成功と失敗を`docs/research/2026-12-30-hb-ft-2x/`、性能スナップショットを`docs/benchmarks/`へ保存する。
