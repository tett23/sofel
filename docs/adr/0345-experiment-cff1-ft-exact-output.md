# ADR 0345: CFF1 の FreeType 参照を全glyphで直接照合する診断

Status: proposed

## 文脈

[root ADR 0339](0339-experiment-cff1-plain-unhinted-outline.md) の試行は、SourceSansPro の32/96 ppemで既存 full interpreter との全画素一致を3884件確認した。固定全件の `--once` も対照と一致する。しかし、共通ベンチの outline は FreeType と命令**件数の総和**、raster は画素値**総和**だけを照合する。FreeType に対する個々の glyph のコマンドと画像の位置・寸法・全画素は未検証であり、FT比0.5以下を厳密な性能達成件数へ入れられない。

既存 `tools/ft-dump/ft-dump.c` は `--outline SIZE FILE` と `--raster PPEM FILE` で FreeType の glyph ごとの出力を出す。`sofel-conformance` の `outline::sofel_glyph` と `raster::sofel_glyph` は同形式を作り、`tests/support/ft_stream.rs` は全 glyph の出力を一件ずつ読む。FreeType は固定ベンチのものと同じピン留めされた v40 ソースから診断用 `ft-dump` をビルドできる。既存 C shim を変えずに直接比較できる。

## 実装すること

[root ADR 0325](0325-experiment-stacked-native-and-subset.md) 固定試行版と [root ADR 0339](0339-experiment-cff1-plain-unhinted-outline.md) のそれぞれの隔離コピーに、**同一のテスト専用** `sofel-conformance` ハーネスを置く。固定 SourceSansPro、NotoSerifMyanmar、SourceHanSans subset の CFF1 3フォントについて、FreeType v40 の `ft-dump --outline unscaled` と `--outline 48` の全コマンド、overlap、CBox、error と `--raster 48` の位置、寸法、全画素、error を glyph ID ごとに比較する。最初は SourceSansPro の全 glyph を終え、残り二つは所要時間と失敗を隠さず記録する。固定参照の版・入力・実行条件を両版で揃え、全件の一致件数と差分を raw に保存する。

## 実装しないこと

production の outline、raster、C shim、共通ベンチの計時範囲、CFF2 と hinted の実装は変えない。既存の集約値チェックを置換せず、診断を timed build に混ぜない。出力差があればこの ADR では意味を変えて合わせず、原因と対象を記録する。

## 不変条件

全コマンドと全画素の比較は、FreeType と sofel が同じ glyph ID と unscaled または48 ppem、同じヒントなし設定を使って行う。参照のエラーも glyph 単位で比較する。診断ツールとテストコードは対照・試行で同一のバイト列とし、採取結果は性能ログと区別する。

## 受けいれ条件

- A1: ピン留めした FreeType v40 の `ft-dump` を固定ソースからビルドし、実行体と対象3フォントの指紋を保存する。
- A2: SourceSansPro の unscaled と48 ppemで全glyphの outline 命令列・CBox、48 ppem raster 寸法・全画素・失敗を対照・試行・FTの三者で比較し、件数と差分を raw に記録する。
- A3: NotoSerifMyanmar と SourceHanSans subset でも同じ比較を試み、実行できなかった項目を明記する。差分を含む対象は性能達成件数から除く。

## テスト設計

共通テストは `ft_stream::reference` で参照を逐次読み、既存 `sofel_conformance::outline::sofel_glyph` と `raster::sofel_glyph` を使う。`--outline unscaled` は FreeType の `FT_LOAD_NO_SCALE | FT_LOAD_NO_HINTING` と対応させる。テストは成功・エラー双方の件数を出し、最初の差分 glyph と内容を保存する。`cargo test --offline -j2 -p sofel-conformance --test adr0345_cff1_exact` を両側で行い、SourceSansPro を先に、残りは `SOFEL_0345_FONT` でフォントを指定して実行する。

## トレードオフ

全 glyph の FreeType ダンプは数十万行に達し、CFF CID の SourceHan は特に時間と raw 容量を要する。ストリーム比較にして保持量を glyph 一件に制限し、終了コードと総件数を残す。診断のコストは 0339 の paired throughput に含めない。

## 参考文献

- sofel `tools/ft-dump/ft-dump.c:164-170, 224-238, 1427-1515`、`tools/ft-dump/build.sh:1-28`。
- sofel `crates/sofel-conformance/src/outline.rs:77-120`、`crates/sofel-conformance/src/raster.rs:12-39`、`crates/sofel-conformance/tests/support/ft_stream.rs:1-125`。
- sofel `bench/src/main.rs:703-720, 950-994`、[root ADR 0339](0339-experiment-cff1-plain-unhinted-outline.md) の計測 `docs/research/2026-12-30-hb-ft-2x/cff1-plain-unhinted-0339.md`。
