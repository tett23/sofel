# ADR 0347: 先行した少数文字サブセット改善の後半を再生する試行

Status: proposed

## 文脈

[root ADR 0337](0337-experiment-subset-prepared-cff-and-cmap-replay.md) の固定版は、公開 `Object` API を保つ serializer と HarfBuzz に一致する72出力を持つ。先行 `poc/2x-subset` の `1731fd61..556f91e7` には、その後に試した glyph closure、layout、CFF の追加変更がある。先行版の複数変更をそのまま再生した場合の効果は、この固定版に対してまだ測っていない。

## 調査した事項

`git diff --name-only 1731fd61 556f91e7 -- crates/sofel-subset crates/sofel-read/src/cff` は14ファイルを返し、差分は739行追加・254行削除である。対象は `sofel-read/src/cff/hb.rs`、`sofel-subset/src/bits.rs` と `idmap.rs`、`layout/{common,context,data,gpos,gsub,prepared}.rs`、`plan.rs`、`tables/cff/{cff2,charset,cs,mod}.rs` である。先行コミットは coverage と layout buffer の再利用、保持 glyph の範囲走査、glyph closure の bitset、CFF program の転送などを含むため、結果から個々の寄与を分離できない。

## 実装すること

[root ADR 0337](0337-experiment-subset-prepared-cff-and-cmap-replay.md) の測定済み source と release binary を対照に固定する。別の隔離版へ、`git diff 1731fd61 556f91e7 -- crates/sofel-subset crates/sofel-read/src/cff` の14ファイルの差分だけを適用する。対象は先行実験の再生であり、適用時に必要となる衝突・コンパイル修正は同じ14ファイル内の整合に限り、追加変更を記録する。既存の確保条件や出力が崩れた場合はその失敗を記録して、この独立試行を採用しない。

`sofel-write` と公開 `Object` API、共通benchmark、C shim、HarfBuzz・FreeType、固定フォントと入力は変更しない。先行branchとそのworktreeは読み取り専用で扱う。計測用のsourceに診断カウンタを残さず、同じfat LTO・1 codegen unitのrelease条件を使う。

## 実装しないこと

先行版の `sofel-write`、公開API、benchmarkの計時範囲、未対象のread helperは移さない。個々の先行コミットを単独で最適化し直すことも、この試行ではしない。

## 不変条件と受けいれ条件

- I1: 公開 `Serializer::object` と `Object`、呼出し側のAPI、既存の確保条件を保つ。
- I2: 固定72実出力は対照Rust、対照HB、試行Rust、試行HBの四方向ですべてbyte一致し、前処理だけの3項目を別に扱う。
- I3: 変更範囲は上記14ファイルに限定し、参照する共通benchmark・C・フォントを同一SHA-256に固定する。
- A1: 適用差分と短い `sofel-subset`・`sofel-write` テストでコンパイルと確保条件を検査し、失敗と必要な修正を記録する。
- A2: 固定72出力を288比較で照合した後、75項目の対照・試行を交互3組で測り、72実出力のcycles、instructions、HB比と後退条件を記録する。
- A3: Source Sans少数文字とRoboto少数glyphで対照・試行各4秒の標準QoS CPU sampleを採り、主なstackを比較する。

## テスト設計

既存のsubset testsと `sofel-write --test serialize`、固定72出力比較をそのまま使う。`patch --dry-run` と変更file manifestで適用範囲を先に確認する。性能は同じbinary、同じ入力と出力照合条件で測り、三組の中央値と各組を併記する。

## トレードオフ

複数の先行変更をまとめて再生するため、改善・後退の原因を単一の処理に帰属できない。先行の実装が固定版と衝突した場合、適用できなかった範囲も結果として残す。固定対象以外へ修正を広げて再生を成立させない。

## 参考文献

- [root ADR 0337](0337-experiment-subset-prepared-cff-and-cmap-replay.md)、[root ADR 0322](0322-experiment-subset-output-hash-outside-timing.md)、[root ADR 0257](0257-zero-alloc-subset-csr-dag-and-arena.md)。固定対照、出力条件、確保条件。
- sofel `1731fd61..556f91e7`、`crates/sofel-subset` と `crates/sofel-read/src/cff` の差分。先行試行の一次資料。
