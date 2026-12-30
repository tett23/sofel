# ADR 0339: CFF1 のヒントなしアウトラインを短縮解釈器で読む試行

Status: proposed

## 文脈

[root ADR 0325](0325-experiment-stacked-native-and-subset.md) の固定試行版では、CFF1 のヒントなし描画とロードは FreeType 互換の full charstring interpreter を使う。先行 `poc/2x-outline` の `f9dd4781` と `efd785c2` は、整形式 Type 2 charstring を短い interpreter で先に読み、合わない入力を full interpreter へ戻した。先行研究は CFF の `outline unscaled` の HarfBuzz 比1.3〜1.5から0.34〜0.59への変化を記すが、元の `out/o3.tsv` は現チェックアウトにない。そのベンチは `Outlines::draw` を測り、`Outlines::load` だけを速くしても再現できない。

[root ADR 0325](0325-experiment-stacked-native-and-subset.md) の固定試行版を SourceSansPro の `raster 48px` で採った CPU sample は、main thread 2238標本中、top-of-stack の `interpret` が518、`next_ft_token_slice` が263、`push_prev_segment` が141標本だった。これは CFF の読み込みと描画を含む範囲であり、短縮解釈器を適用できる charstring の比率を示すものではない。

## 調査した事項

短縮 interpreter の最小依存は `sofel-read` の `cff/plain.rs` と INDEX の限定的な内部参照、`sofel-font` の `CffAccel::plain` による検証済みプログラム・subroutine、`sofel-outline` の scratch・path・point変換である。`efd785c2` の worktree 全体には glyf phantom、HB extents、hinted CFF、CFF2 blend、cmap など別の変更も混じるため、一括で移さない。先行 `plain::Program::run` は演算子・operand数・深さ・bytes・stack の制限を外れたら `None` を返すが、その時点まで内部 sink には書き得る。外部 pen または scratch の結果に流す前に成功を確定し、失敗時には既存 interpreter を最初から走らせる必要がある。

## 実装すること

[root ADR 0325](0325-experiment-stacked-native-and-subset.md) の固定試行ソースを対照に、別の隔離コピーへ CFF1 static のヒントなし `Outlines::draw` と `Outlines::load` に限る短縮経路を置く。`CffAccel` は CFF1 の Type 2、昇順 INDEX と有効な subfont に限って `plain::Program` を返す。`Program::run` の失敗、点・輪郭の上限、contour を正しく埋められない場合は、既存 interpreter に委ねる。draw は成功後に pen へ replay し、load は成功後に points、tags、contour ends、CBox、slot を確定する。

先行 `sofel-read/src/cff/plain.rs`、必要な `Index::objects`、`CffAccel::plain`、`sofel-outline/src/cff.rs` の `PlainWork`/path/transform/fill、`Scratch` の作業場だけを切り出す。既存の失敗診断、数値演算、スケール、出力順序、メモリと処理上限を保つ。クレート間の呼び出しには文書から隠した追加 API を使い、既存 API の型と挙動は変えない。

## 実装しないこと

CFF2 と可変 blend、Type 1、hinted CFF、HB の glyph extents、glyf phantom、色・raster 本体、サブセット、cmap は変更しない。これらは現行の interpreter と既存分岐を使う。先行コミットの広い差分を一括適用しない。

## 不変条件

対象外または短縮解釈が `None` なら、元の full interpreter が同じ入力を最初から処理し、成功結果とエラーを保つ。成功時の draw 命令列、load の点座標・生タグ・輪郭終点・CBox・slot と、レンダリング後の行画像は対照と一致する。FT の unhinted 参照と比較する範囲と準備費を対照・試行で揃え、結果が異なる項目は性能達成から除く。

## 受けいれ条件

- A1: 合成 CFF1 の整形式・不正 charstring と実フォントで、draw 命令列と load の点・タグ・輪郭終点・エラーが対照と一致する。CFF2 と hinted の出力も対象外分岐として確認する。
- A2: 固定の CFF1 フォントについて `--once` の bench 結果と FT 参照の成否、32/96 ppem の行画像全画素が対照と一致する。差分件数と未検証フォントを隠さない。
- A3: 正しさを満たした項目だけ、対照・試行各3プロセスの elapsed/cycles/instructions と FT/HB 比を記録し、双方の CPU sample で full interpreter から短縮経路への移動を確認する。
- A4: 短縮経路の採用率、作業場の保持容量と cold 準備費、fallback 件数を計時外の診断で記録する。

## テスト設計

先行 `efd785c2:crates/sofel-outline/tests/cff.rs:649-710` の固定シード4000 charstring・2 scale の load 比較を移し、closed contour、重複終点、moveのみ、subroutine、制限超過と不正 operand を加える。draw の pen 命令列を対照と比較し、CFF1 の実フォントで FT 成否と出力画像を照合する。最初は短い関連テストを `-j2` で実行し、重い release ビルド・計時前に固定差分と必要な容量を知らせる。

## トレードオフ

`PlainWork` は stack 512要素と再利用する点・stepの Vec を scratch に追加する。成功率が低いフォントでは短縮を試してから full interpreter を再実行する費用が増える。CFF2 と hinted は改善対象から外れる。先行の0.34〜0.59は元 TSV を照合できず、現行の direct raster と固定 C/FT 参照で取り直すまで性能予測とする。

## 参考文献

- sofel `efd785c2`、`crates/sofel-outline/tests/cff.rs:649-710` と `crates/sofel-outline/src/cff.rs:402-411, 432-441, 800-950`。
- sofel `f9dd4781`、`crates/sofel-read/src/cff/plain.rs:1-10, 330-350`、`crates/sofel-font/src/cff.rs:1281-1309, 1358-1384`。
- sofel `675e3109`、`bench/src/main.rs:677-705` と `docs/research/2026-12-30-hb-ft-2x/prior/outline.md:27-30`。
- sofel、`docs/research/2026-12-30-hb-ft-2x/raw/stacked-native-subset-trial-raster-profile.txt:368-374`。
