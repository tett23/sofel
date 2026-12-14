# ADR 0226: GSUB と GPOS の ScriptRecord と LangSysRecord のタグの並びの乱れ（同じタグの繰り返しを含む）に、検証器は Warning を報告する

Status: accepted-pending

## 文脈

定期の fuzz のワークフローを main の 795d0706（e307510b の二つ前で、docs/adr の二つの ADR のステータスの行のほかは同じ中身）で動かした実行 [49236232761](https://github.com/tett23/sofel/actions/runs/49236232761) で、`fuzz (subset)` の対象が入力 `crash-85cb63d6b246224073b6305d8065f7f2f47e66e4`（405 バイト）で落ちた。
落ちたのは、サブセット化の出力を検証器にかけ、入力と中身の違う表に `Error` が無いことを確かめる `assert!` である（[fuzz/src/lib.rs#L1561-L1568](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/fuzz/src/lib.rs#L1561-L1568)）。
出力の GSUB に、`tags_not_sorted`（記録の番号 1）の `Error` が出た。

この ADR の「検証器」は `sofel_read::validate::sfnt` を、「`Error`」と「`Warning`」はその診断の `Severity::Error` と `Severity::Warning` を指す。
「レイアウトの表」は GSUB と GPOS を、「スクリプトの並び」はレイアウトの表の ScriptList の ScriptRecord の並びを、「言語の並び」は Script の LangSysRecord の並びを指す。
「並びの乱れ」は、ある記録のタグが一つ前の記録のタグ以下であること（同じタグが続くことを含む）を指す。
同じタグの繰り返しを含めるのは、今の検証器の境界（「調査した事項」の節）を変えないためである。

この入力は、サブセット化の前から壊れている。
入力の GSUB の ScriptList は 4 個の記録を持ち、タグは順に `00000000`、`00000000`、`00000000`、`64000000`（`d` と 0 が 3 つ）で、同じタグが続く。
サブセット化は、範囲の外を指す記録を一つ落とし、残りの 3 個を入力の順のまま写す。
そのため、出力にも同じタグが続き、検証器が `Error` を出す。
fuzz の確かめは、入力と中身の違う表の `Error` を、入力から受け継いだものも含めて数えるので、落ちる。

持ち主は、2026-12-14 のレビューで、検証器の重大度について次の方針を決めた（[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md) が引くものと同じ）。

> 描画できるならerrorにせずwarning。既存フォントを壊したくないが、おかしいということは検証したい

この方針は、ファイルにはまだ無い、レビューでの決定である。
この ADR は、[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md) と同じく、この方針を「持ち主の方針」と呼び、二つの約束として読む。
一つ目は、sofel が欠陥のある表でも決まった結果で描けるなら、検証器は `Error` ではなく `Warning` を報告することである。
二つ目は、今まで検証器を通っていたフォントを、検証器の変更で `Error` にしないことである。
sofel は、スクリプトの並びと言語の並びが乱れていても、HarfBuzz と同じ二分探索で決まった記録を引き、シェーピングを続ける（「調査した事項」の節）。
したがって、一つ目の約束に従えば、この乱れは `Warning` にあたる。

今の検証器がこの乱れを `Error` にしているのは、扱いを決めた ADR が無いまま、[ADR 0020](0020-shaping-foundation.md) の最初の実装（59001693）が BASE と同じ `Error` の種類を使ったためである。

この ADR は、レイアウトの表のスクリプトの並びと言語の並びの乱れを、新しい `Warning` の種類で報告することを決める。

## 調査した事項

### 再現

調べたのは、実行 49236232761 の成果物 `fuzz-artifacts-subset` の入力である（`gh run download -R tett23/sofel 49236232761`）。
sofel-read-fuzz に path で依存する使い捨てのクレートで、795d0706 に対して `check_subset` に渡すと、同じ `assert!` で落ちた。

入力の GSUB（38 バイト）の ScriptList はオフセット 4 にあり、記録の数は 4 である。
記録のタグは順に `00000000`、`00000000`、`00000000`、`64000000` で、番号 2 の記録のオフセット（0x43）は表の外を指す。
入力を検証器にかけると、GSUB に `tags_not_sorted`（`Error`）が四つ出る。
スクリプトの並びの番号 1（offset 12）と番号 2（offset 18）、ScriptList の番号 0 の記録が指す Script の言語の並びの番号 1（offset 18）と番号 3（offset 30）である。
ほかに、GSUB の `feature_index_out_of_range`、`offset_out_of_bounds`、`layout_table_discarded`（`Warning`）と、sfnt の `offset_out_of_bounds`（`Error`）が出る。

出力の GSUB の先頭は `00010000 000a 0000 0000` で、ScriptList は `0003 | 00000000 0014 | 00000000 0014 | 64000000 0014` である。
出力を検証器にかけると、GSUB の offset 18 に、スクリプトの並びの番号 1 の `tags_not_sorted`（`Error`）だけが出る。
これらは、使い捨てのクレートで入力と出力を `validate::sfnt` にかけて得た。

### 検証器

`sorted_tags` は、タグの列を順に見て、前のタグ以下のタグに `TagsNotSorted` を出す（[walk.rs#L723-L731](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/crates/sofel-read/src/layout/walk.rs#L723-L731)）。
レイアウトの表では、スクリプトの並び（[walk.rs#L733-L745](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/crates/sofel-read/src/layout/walk.rs#L733-L745)）と言語の並び（[walk.rs#L765-L769](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/crates/sofel-read/src/layout/walk.rs#L765-L769)）にだけ使う。
FeatureList の並びは調べない。

`TagsNotSorted` は `Error` の種類である（[diag.rs#L953](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/crates/sofel-read/src/diag.rs#L953)）。
同じ種類を、BASE（[base.rs#L641](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/crates/sofel-read/src/base.rs#L641)）、JSTF（[jstf.rs#L457](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/crates/sofel-read/src/jstf.rs#L457)）、MVAR（[mvar.rs#L143](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/crates/sofel-read/src/mvar.rs#L143)）も使う。
種類の説明は「`BASE`」と書いたままである（[diag.rs#L577-L582](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/crates/sofel-read/src/diag.rs#L577-L582)）。
BASE を `Error` にすることは [ADR 0017](0017-base-baselines.md) が、JSTF を `Error` にすることは [ADR 0114](0114-math-conformance-and-jstf-queries.md) が決めている（[docs/specifications/fonts.md#L42-L44](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/docs/specifications/fonts.md#L42-L44)）。
レイアウトの表の並びの重大度を決めた ADR と仕様書の記述は見つからなかった（`rg 'タグの昇順|tags_not_sorted' docs/adr docs/specifications*`）。
[ADR 0020](0020-shaping-foundation.md) の検証器の項目も、タグの並びを挙げていない。

### sofel の引き方

sofel-read の ScriptList と Script のビューの `find` と `find_lang_sys` は、`hb_bsearch` でタグを引く（[layout/mod.rs#L495-L497](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/crates/sofel-read/src/layout/mod.rs#L495-L497)、[layout/mod.rs#L544-L548](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/crates/sofel-read/src/layout/mod.rs#L544-L548)、[layout/mod.rs#L595-L599](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/crates/sofel-read/src/layout/mod.rs#L595-L599)）。
`hb_bsearch` は、`min = 0`、`max = len − 1` から始め、`(min + max) / 2` の記録と比べ、引くタグが小さければ `max = mid − 1`、大きければ `min = mid + 1`、等しければ `mid` を返す（[layout/mod.rs#L113-L127](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/crates/sofel-read/src/layout/mod.rs#L113-L127)）。
HarfBuzz 15.1.0 の `hb_bsearch_impl` も、同じ初めの値、同じ中央の取り方、同じ更新で調べる（[hb-algs.hh#L1404-L1436](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-algs.hh#L1404-L1436)）。
シェーピングのスクリプトの選び方は、この `find` を使う（[sofel-shape/src/layout/mod.rs#L421-L440](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/crates/sofel-shape/src/layout/mod.rs#L421-L440)）。
二分探索は並びが乱れていても止まり、同じ並びには同じ記録を返す。
したがって、並びの乱れたフォントでも、sofel は HarfBuzz と同じ記録を引き、決まった結果を出す（二つのコードを読んでの判断で、並びの乱れたフォントのシェーピングを HarfBuzz と照合してはいない）。

### サブセット化

sofel-subset の `script_list` は、スクリプトの記録を入力の番号の順に写し、並べ替えない（[common.rs#L542-L558](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/crates/sofel-subset/src/layout/common.rs#L542-L558)）。
HarfBuzz 15.1.0 の `RecordListOfScript::subset` も、記録を列挙の順に写し、並べ替えない（[hb-ot-layout-common.hh#L1248-L1266](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-common.hh#L1248-L1266)）。
HarfBuzz は、記録をタグで引くとき `bfind` を使う（[hb-ot-layout-common.hh#L948-L951](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-common.hh#L948-L951)）。

### OpenType の仕様

OpenType の Common Table Formats は、ScriptRecord の並びを "stored in alphabetic order of the script tags" と、LangSysRecord の並びを "must be sorted alphabetically by language system tag" と書く。
FeatureRecord の並びについては "should be sorted" と書き、同じ節で、同じタグの記録が二つ以上あってよいとも書く。
ScriptRecord と LangSysRecord について、同じタグの繰り返しを明文では禁じていない。
したがって、タグが下がる乱れは仕様に反する。
同じタグの繰り返しが仕様に反するかは、読み方で分かれる。
この ADR は、どちらも検証器が知らせるべきおかしさとして、`Warning` で報告する。

## 実装すること

### 診断の種類

`Kind` に、`Warning` の種類 `LayoutTagsNotSorted { index: u32 }` を足す。
名前の文字列は `layout_tags_not_sorted`、表示の文は `tag of record {index} is not above the previous one; lookups follow HarfBuzz's binary search` とする。
`TagsNotSorted` の説明を、BASE、JSTF、MVAR に使う種類として書き直す。

### 検証器

レイアウトの表の `sorted_tags`（スクリプトの並びと言語の並び）は、`TagsNotSorted` の代わりに `LayoutTagsNotSorted` を出す。
オフセットと記録の番号は今と同じにする。
BASE、JSTF、MVAR の `TagsNotSorted` は変えない。

### 仕様書

`docs/specifications/fonts.md` のレイアウトの表の検証器の記述に、スクリプトの並びと言語の並びの乱れを `layout_tags_not_sorted`（`Warning`）として報告し、引き方は HarfBuzz の二分探索のとおりであることを、この ADR へのリンクつきで書く。

### テストの入力

`crash-85cb63d6b246224073b6305d8065f7f2f47e66e4`（405 バイト）から先頭の 6 バイトの設定を除いた 399 バイトを、[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md) と [ADR 0224](0224-report-null-ligature-offsets-as-a-warning.md) の先例に合わせて `crates/sofel-read/tests/fuzz-inputs/adr0226-gsub-repeated-script-tags.bin` に置く。
同じディレクトリの `README.md` に、入力の出どころ、先頭の 6 バイト（`43 46 46 20 b4 b4`）、使うテストを書き足す。

## 実装しないこと

- サブセット化で、スクリプトの並びと言語の並びを並べ替えること、または同じタグの記録を除くこと。
  HarfBuzz は入力の順のまま写すので、結果が分かれる。
  記録の番号も変わり、番号でスクリプトを指す呼び出し側の意味が変わる。
- 並びの乱れたレイアウトの表を、サブセット化が `Malformed` で拒むこと。
  sofel は描けるので、持ち主の方針に反する。
- BASE、JSTF、MVAR の重大度を変えること。
  BASE は [ADR 0017](0017-base-baselines.md)、JSTF は [ADR 0114](0114-math-conformance-and-jstf-queries.md) が `Error` と決めている。
  MVAR の重大度を決めた ADR は確かめていない。
  どれも描画とシェーピングの経路が違うので、この ADR は扱わない。
- [docs/specifications/fonts.md](../specifications/fonts.md) の重大度の定義を、持ち主の方針に合わせて書き直すこと。
  [ADR 0224](0224-report-null-ligature-offsets-as-a-warning.md) と同じく、持ち主の方針を明文にする別の ADR で扱う（未決事項）。
- FeatureList の並びを調べること。
  仕様は "should" で、同じタグを許す。
- `fuzz/src/lib.rs` の `check_subset` の数え方を変えること。
  `Warning` は数えないので、この ADR の変更で入力は落ちなくなる。

## 不変条件

- I1: どのフォントでも、検証器は GSUB と GPOS に `tags_not_sorted` を報告しない。
- I2: GSUB か GPOS のスクリプトの並びか言語の並びに並びの乱れがあれば、検証器はその記録ごとに、今の `tags_not_sorted` と同じオフセットで `layout_tags_not_sorted`（`Warning`）を一つ報告する。
- I3: BASE、JSTF、MVAR の並びの乱れには、検証器は今と同じく `tags_not_sorted`（`Error`）を報告する。
- I4: `crash-85cb63d6b246224073b6305d8065f7f2f47e66e4` を `check_subset` に渡しても panic しない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| スクリプトの記録が 0 個の GSUB | 並びの診断なし | I1, I2 |
| スクリプトの記録が 1 個の GSUB | 並びの診断なし | I1, I2 |
| タグが昇順の 2 個の記録 | 並びの診断なし | I1, I2 |
| 同じタグの 2 個の記録 | 番号 1 に `layout_tags_not_sorted` が一つ | I1, I2 |
| GPOS の Script の、タグが降順の 2 個の LangSysRecord | 番号 1 に `layout_tags_not_sorted` が一つ | I1, I2 |
| BaseScriptList の同じタグの 2 個の記録 | 番号 1 に `tags_not_sorted`（`Error`） | I3 |
| `crash-85cb63d6…` | `check_subset` が戻る | I4 |

## 受けいれ条件

- A1: I1 から I4 のテストが通る。
- A2: `sh fuzz/run.sh subset 600` を手元で動かし、`check_subset` が GSUB か GPOS の `tags_not_sorted` で panic しないことを確かめ、コマンドと結果を実装のプルリクエストに書く。
  ほかの診断で落ちたら、その入力と診断を書く。
- A3: マージの後に定期のワークフローを `workflow_dispatch` で一回動かし、`fuzz (subset)` が GSUB か GPOS の `tags_not_sorted` で落ちないことを確かめ、実行の URL を実装のプルリクエストのコメントに書く。

## テスト設計

- `crates/sofel-read/tests/layout_validate.rs` に、表の入力から GSUB と GPOS を組み立てて検証器にかけるテスト `adr0226_i1_i2_layout_tag_order_is_a_warning` を足す。
- `crates/sofel-read/tests/` の BASE のテストに、`adr0226_i3_base_tag_order_stays_an_error` を足す。
- `fuzz/tests/adr0226.rs` に、テストの入力を元の 6 バイトの設定とともに `check_subset` に渡す `adr0226_i4_repeated_script_tags_subset` を足す。
- 今の `layout_validate.rs` の `TagsNotSorted` を数えるテスト（[layout_validate.rs#L199](https://github.com/tett23/sofel/blob/e307510b09aa0c62f2d4d7c5970b0d401e018715/crates/sofel-read/tests/layout_validate.rs#L199)）は、`LayoutTagsNotSorted` を数えるように直し、名前をこの ADR の番号に付け直す。
- 実装の前に、I1、I2、I4 のテストが落ちることを確かめる。

## トレードオフ

`TagsNotSorted` の重大度を表によって分けず、新しい種類を足す。
重大度は種類で決まる作りで、同じ種類を表によって `Error` と `Warning` に分けると、その作りが崩れるからである。
代わりに、診断の種類が一つ増え、診断の名前で絞り込む呼び出し側は二つの名前を見ることになる。

並べ替えて写すほうが出力は仕様に合うが、HarfBuzz と分かれ、記録の番号の意味も変わる。
この ADR は、HarfBuzz と同じ出力と番号を保つほうを選ぶ。

今まで `Error` だったものが `Warning` になるので、検証器を通らなかったフォントの一部が通るようになる。
新しい `Error` は足さず、ほかの表の `tags_not_sorted` も変えない（I1、I3）ので、通っていたフォントが通らなくなる変更は無い。
これは持ち主の方針の二つ目の約束に合う。

## 参考文献

- [OpenType Specification 1.9.1, Common Table Formats（ScriptList table、Script table、FeatureList table）](https://learn.microsoft.com/en-us/typography/opentype/spec/chapter2)
- [HarfBuzz 15.1.0 `src/hb-ot-layout-common.hh`](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-common.hh)
- 定期の fuzz の実行 [49236232761](https://github.com/tett23/sofel/actions/runs/49236232761)
