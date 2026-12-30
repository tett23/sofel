# ADR 0306: 既存 Serializer で Coverage の16ビット値を一括追記する試行

Status: discarded

## 文脈

[root ADR 0270](0270-experiment-subset-serializer-bulk-copy.md) の通常版の CPU プロファイルでは `Sub::coverage` がトップスタックに 199 標本現れた。先行試行の変更は複数領域を含み、Coverage の直列化の寄与は測っていない。
現行の narrow Coverage は各値を `Serializer::u16` で追記し、そのたびに作業領域のピークを計算する。1 回の追記中は保持バイト数が単調に増えるので、連続追記の末尾でピークを確認すれば同じ値を得られる。

## 実装すること

固定基準 `675e3109` の `Serializer` と `Object` の内部表現、既存メソッドのシグネチャを維持する。
先行試行の一括 big-endian u16 追記を既存 Serializer の作業中の Object に適用し、単一の追記で `note_room` を 1 回呼ぶ。エラー中と空の入力では作業状態を維持する。
Coverage の format 1 のグリフ列と format 2 のレンジレコードで使う。レンジのソート、フォーマット選択、件数の確認とエラー種別を変えない。format 3/4 と Coverage 以外のテーブルは従来経路を使う。

## 受けいれ条件

- 通常・空・エラー中の追記について、同じ値の列を従来の `u16` で書いた版と、全バイト、`peak_len`、snapshot/revert と repack 後の結果を照合する。
- Coverage の昇順、重複、非昇順、16/24 ビット境界、件数境界で出力とエラーが一致する。
- 既存 75 項目の cold・prepared・preprocess を維持し、subset の全出力を対照と照合する。対照と試行を各 3 プロセス交互に測り、CPU プロファイルと時間・サイクル数・命令数を記録する。
- 追加 API が既存の公開シグネチャと型、no_std と safe-only を変えないことを確認する。

## トレードオフ

反復が短い Coverage では一括追記の利得は小さい。保持長の計算だけに帰属せず、プロファイルと固定入力の変化を測って採否を決める。
