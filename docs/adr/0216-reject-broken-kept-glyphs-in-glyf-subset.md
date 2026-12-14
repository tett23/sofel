# ADR 0216: サブセット化で、残すグリフが検証器を通らないとき glyf を Malformed にする

Status: superseded [{"part":"不変条件の境界の表の四つの行","by":["docs/adr/0217-correct-adr0216-boundary-rows.md"],"kind":"replace"},{"part":"トレードオフの 19 バイトの例","by":["docs/adr/0217-correct-adr0216-boundary-rows.md"],"kind":"replace"}]

## 文脈

[ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) は、`subset` の fuzz の対象が見つけた 6 個の入力から、「実装すること」の節の三つの項目を決めた。
この ADR では、その順に項目 1、項目 2、項目 3 と呼ぶ。
項目 1 と 2（glyf の処理での head の確かめと、`indexToLocFormat` と `glyphDataFormat` の符号なしの比べ）は、コミット `9d6a3a01` で実装した。
項目 3 は、元のグリフから写した glyf の `Error` を fuzz の検査（`check_subset`）で数えないとするもので、実装していない。
[ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) のステータスは、そのため `accepted-pending` である。
この ADR は、項目 3 と、元のグリフの壊れをそのまま写すという [ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) の決定を置き換える。

この ADR の「検証器」は `sofel_read::validate::sfnt` を、「`Error`」はその診断のうち `Severity::Error` のものを指す。
「グリフの検証」は、検証器が glyf と GLYF に対して呼ぶ `sofel_read::glyf::validate` を指す（[validate.rs#L271](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-read/src/validate.rs#L271)）。

残る問題は、元のフォントのグリフがもともと壊れているときである。
単純グリフの座標が loca の範囲に収まらない、合成グリフの成分のグリフ番号が範囲の外を指す、といった壊れを持つグリフを残すと、HarfBuzz と sofel はどちらもそのバイト列を写す。
出力は HarfBuzz とバイト単位で等しいが、検証器は出力の glyf に `Error` を報告する。
[ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) の調査の入力 `crash-9fae70de…` と、最小の入力 M3 がこの形である。

[ADR 0022](0022-subsetting.md) は、壊れた表について HarfBuzz との一致を求めず、panic しないことと、検証器の通る出力か誤りを返すことだけを保証する（[0022-subsetting.md#L261](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/docs/adr/0022-subsetting.md#L261)）。
写したグリフの `Error` は、この保証を破っている。
[ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) の項目 3 は、保証から元のグリフの壊れを外し、保証の側を弱めるものだった。
この ADR は、保証を保つほうを選び、残すグリフが検証器を通らないとき、サブセット化は `SubsetError::Malformed { tag: glyf }`（GLYF のときは `GLYF`）を返すと決める。

この振る舞いは HarfBuzz と分かれる。
HarfBuzz 15.1.0 は、同じ入力で壊れたグリフを写し、成功する。
sofel は、同じ入力で誤りを返す。
分かれてよい根拠は、[ADR 0022](0022-subsetting.md) が壊れた表で HarfBuzz との一致を求めないことにある。

## 調査した事項

sofel のコードは origin/main のコミット `824bf62386d1f7fbd76bfb0a78243ab42c15e2c0` で読み、この節のリンクはこのコミットを指す。
`crates/sofel-subset/src/tables/glyf.rs` は、[ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) の項目 1 と 2 を実装したコミット `9d6a3a01`（PR #549 のブランチ `claude/project-thread-25ne6m` にある）で試した（項目 1 と 2 の変更は head の確かめと形式の比べだけで、この ADR が触れる箇所には及ばない）。
HarfBuzz は 15.1.0（`testdata.lock` のコミット `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`）で読み、`tools/hb-dump/build.sh` で作った `hb-dump --subset` で動かした。

### HarfBuzz と sofel が壊れたグリフを写す仕組み

glyf の処理（[glyf.rs#L495-L598](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/glyf.rs#L495-L598)）は、残すグリフごとに、元の loca の範囲のバイト列を `trim_padding` で切り詰め、`subset_glyph` で成分の番号を付け替えて書く。
`trim_padding` は HarfBuzz の `SimpleGlyph::trim_padding` を写したもので、グリフを確かめる関数ではない（[glyf.rs#L233-L289](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/glyf.rs#L233-L289)、[SimpleGlyph.hh#L53-L96](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/SimpleGlyph.hh#L53-L96)）。
合成グリフと、空として扱うグリフ（10 バイトに満たず頭を読めないグリフと、輪郭の数が 0 のグリフ）は、バイト列をそのまま返す。
単純グリフは、フラグを数えて座標の長さを求め、その長さまでを返す。
座標の長さが範囲を越えても、範囲の全部を返す（Rust の `get(..len).unwrap_or(b)`、HarfBuzz の `sub_array` の切り詰め）。
空のバイト列を返すのは、命令の長さの欄の後ろにバイトが無いとき、繰り返しの回数のバイトが無いとき、フラグの数が最後の端点の番号と合わないとき（繰り返しが点の数を越えるときを含む）の三つである（[glyf.rs#L239-L241](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/glyf.rs#L239-L241)、[glyf.rs#L254-L256](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/glyf.rs#L254-L256)）。

`subset_glyph` は、新しい番号を持つ成分だけ番号を書き換え、持たない成分は元の番号のまま残す（[glyf.rs#L393-L411](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/glyf.rs#L393-L411)）。
HarfBuzz の `SubsetGlyph::serialize` も同じである（[SubsetGlyph.hh#L52-L57](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/SubsetGlyph.hh#L52-L57)）。

### 出力に残りうる `Error`

グリフの検証は、各グリフについて次の `Error` を報告する（[glyf.rs#L541-L647](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-read/src/glyf.rs#L541-L647)）。
どれも `Severity::Error` である。

| `Kind` | 形 | 上の写し方で出力に残るか |
| --- | --- | --- |
| `Truncated`（頭） | 1 から 9 バイトのグリフ | 残る（空として扱われ、バイト列はそのまま写る） |
| `TooManyContours` | 輪郭の数が 0xFFF 以上の単純グリフ | 残る（`trim_padding` は輪郭の数を確かめない） |
| `EndPointsNotSorted` | 端点の番号が増えない単純グリフ | 残る（`trim_padding` は最後の端点だけを読む） |
| `Truncated`（単純グリフの本体） | 端点、命令、フラグ、座標が範囲に収まらない | 座標だけが足りない形は残る。フラグが足りない形は空になる |
| `FlagRepeatOverrun` | フラグの繰り返しが最後の点を越える | 残らない（フラグの数が合わず空になる） |
| `Truncated`（合成グリフの成分） | 成分の記録が範囲に収まらない | 残る |
| `ComponentGlyphOutOfRange` | 成分の番号が出力の `numGlyphs` 以上 | 残る（元で範囲の外の番号は付け替えられない） |

`FlagRepeatOverrun` の行は、テストデータのフォントでも確かめた。
HarfBuzz のテストデータの `test/shape/data/in-house/fonts/ecc344a5….ttf` は、グリフ 95 にこの `Error` を持つ。
sofel でグリフ 95 を残すと、出力のグリフは空になり、出力の glyf に `Error` は無い。
（HarfBuzz は、このフォントのサブセット化に GSUB の壊れで失敗するので、比べられなかった。）

### 確かめ方と場所

出力の glyf にグリフの検証の `Error` が出ないことを、もっとも直接に保証する方法は、書いた glyf を同じ関数で確かめることである。
glyf の処理は、グリフを書き終え、出力の loca を `write_loca` で作った時点で、出力の glyf と loca のバイト列をどちらも持っている（[glyf.rs#L540-L563](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/glyf.rs#L540-L563)）。
そこで `sofel_read::loca::Loca::new` で出力の loca のビューを作り、`sofel_read::glyf::validate` に、出力の glyf、そのビュー、出力のグリフの数（この節の後で定める）、`extended`、表のタグを渡す。
報告が一つでもあれば `Malformed` を返す。

この方法には、三つの性質がある。

- 検証器が出力に対して行う確かめと、同じ関数、同じバイト列（短い loca のパディングを含む）、同じグリフの数で確かめる。確かめが緩すぎて保証を破ることも、厳しすぎて検証器の通る出力を誤りにすることもない。
- 確かめるのは出力に書いたグリフだけである。捨てたグリフ、`RETAIN_GIDS` の空きのグリフ、`NOTDEF_OUTLINE` の無いときに空にするグリフ 0 は、出力では空なので、グリフの検証は飛ばす（空のグリフは loca の範囲の長さが 0 である）。
- 依存は増えない。`sofel-subset` は `sofel-font` を通して `sofel_read` を既に使っている（`sofel_font::read`）。

グリフの数は、検証器が出力に対して使う値と同じにする。
検証器は、MAXP があれば MAXP の、なければ maxp のグリフの数を、glyf にも GLYF にも使う（[validate.rs#L147-L152](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-read/src/validate.rs#L147-L152)、[validate.rs#L265](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-read/src/validate.rs#L265)）。
maxp の処理は、maxp には `plan.num_output_glyphs` を 0xFFFF で切った値を、MAXP には 0xFFFFFF で切った値を書く（[maxp.rs#L34-L38](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/maxp.rs#L34-L38)）。
maxp か MAXP を `NoSubsetTables` に入れて元のまま写すときは、その表の元のグリフの数が出力に残る（[tables/mod.rs#L208-L211](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/mod.rs#L208-L211)）ので、その値を使う。
この ADR では、こうして決まる値を「出力のグリフの数」と呼ぶ。

使い捨ての試作で、この確かめを `write_loca` の直後に足して動かした。

| 入力 | 試作の結果 |
| --- | --- |
| `crash-9fae70de…` のフォント、グリフ 1 から 2（fuzz の対象と同じ `Input`） | `Malformed { tag: glyf }` |
| 同じ、`RETAIN_GIDS` | `Malformed { tag: glyf }` |
| 同じ、`NO_HINTING` | `Malformed { tag: glyf }` |
| 同じフォント、グリフ 3 だけ（壊れたグリフ 1 と 2 を残さない） | 出力を返す |
| 同じフォント、グリフ 0 だけ、`NOTDEF_OUTLINE` の有無 | どちらも出力を返す |
| `ecc344a5….ttf`、グリフ 94、95、96 | どれも出力を返す |

### 確かめの時間

`sofel_read::glyf::validate` を元のフォントの glyf の全体にかけた時間を、release のビルドで計った（50 回の平均）。

| フォント | glyf の大きさ | グリフ | 確かめの時間 | 全グリフのサブセット化の時間 |
| --- | --- | --- | --- | --- |
| Mplus1p-Regular.ttf | 1,475,655 バイト | 8676 | 0.89 ms | 6.5 から 7.7 ms |
| NotoNastaliqUrdu-Regular.ttf | 229,150 バイト | 1398 | 0.09 ms | 51 から 58 ms |

確かめは出力の glyf の大きさに比例する。
全グリフを残す Mplus1p では、サブセット化の時間の 1 割強にあたる。
100 グリフのサブセット化（Mplus1p で 1.8 ms）では、試作の有無の差は計測の揺れに埋もれた。

### HarfBuzz の適合テストへの影響

テストデータ（`target/testdata` の HarfBuzz、FreeType、追加のフォントなど）の 2048 個の TrueType と OpenType のファイルを `sofel-validate` にかけた。
glyf に `Error` を持つのは、上の `ecc344a5….ttf` と、同じ glyf を持つ `36f8e7f3….ttf` の二つだけである。
どちらもシェーピングのテストのフォントで、サブセット化の適合テスト（`test/subset/data/fonts`、`test/api/fonts`、追加のフォント）は使わない。
`Error` の種類も `FlagRepeatOverrun` で、上の表のとおり出力には残らない。

試作を入れた状態で、`sofel-subset` のテストと、適合テスト `harfbuzz_subset`、`harfbuzz_subset_hb`、`subset_unfixed_preservation`、`varc_subset_simple`、`adr0204_invalid_hea`（最後の一つは PR #549 のブランチにだけある）を `SOFEL_TESTDATA` と `SOFEL_HB_DUMP` を付けて動かし、どれも通った。
期待失敗の一覧（`conformance/expected-failures-subset.txt`、`conformance/expected-failures-subset-hb.txt`）も変えていない。

### 閉包の上限で成分が残らない形

成分の番号が範囲の外を指す出力は、元のグリフの壊れのほかに、もう一つの経路でも生じうる。
glyf の閉包が HarfBuzz と同じ深さや操作の上限で止まり、成分のグリフを残さなかったときである。
この成分は付け替えられず、元の番号のまま出力に写る。
その番号が出力の `numGlyphs` 以上なら、この ADR の確かめは `Malformed` を返す。
HarfBuzz は同じ出力を書いて成功するので、ここでも分かれる。
上限は、入れ子の深さ（64）と、操作の数（残すグリフの数の 64 倍）の二つである。
上限に届くのは、合成の入れ子が深いか、合成の木の成分が非常に多いフォントに限られ、適合テストには無い。
番号が出力の `numGlyphs` より小さければ、別のグリフを指すだけで、検証器の `Error` にはならず、この ADR の確かめも通す。

## 実装すること

- glyf と GLYF の処理（`crates/sofel-subset/src/tables/glyf.rs` の `subset`）は、グリフを書き、出力の loca を作った後、head を作る前に、出力の glyf と loca をグリフの検証にかける。
  グリフの検証は、`sofel_read::glyf::validate` に、出力の glyf のバイト列、出力の loca のビュー（短い loca なら形式 0、長い loca なら形式 1）、出力のグリフの数、`extended`、表のタグ（glyf か GLYF）を渡して呼ぶ。
  報告が一つでもあれば、`SubsetError::Malformed { tag }`（`tag` は glyf か GLYF）を返す。
- この確かめは、インスタンス化で輪郭を書き直す経路にも同じく及ぶ（同じ関数を通る）。
- [ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) の項目 1 の head の確かめは、今と同じくグリフを書く前に行う。head が確かめを通らなければ、グリフの検証の前に `Malformed { tag: head }` を返す。
- 仕様書の [docs/specifications/subsetting.md](../specifications/subsetting.md) の `Plan::execute` の項に、glyf と GLYF の処理が出力のグリフを検証器と同じく確かめ、`Error` があれば `Malformed` にすることと、HarfBuzz はこのとき壊れたグリフを写して成功することを書き、この ADR へのリンクを付ける。
- 回帰テストの入力を `crates/sofel-subset/tests/fuzz-inputs/` に置き、同じディレクトリの README.md に記録を足す（テスト設計を参照）。
- この ADR を採択するとき、[ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) のステータスを `superseded-pending [...]` にし、変更の配列に、この ADR が置き換える [ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) の部分を挙げる。
  置き換える部分は、「実装すること」の項目 3、同じ節の仕様書の二つの項目のうち元のグリフの壊れを写すことと `check_subset` の検査を書く部分、「実装しないこと」の一つめの項目（壊れたグリフを持つフォントを `Malformed` にしないこと）、不変条件 I4 と I5、残すグリフが壊れた入力についての不変条件 I3 である。
  採択の後、この ADR を実装したら `superseded [...]` にする（変更の配列は同じ）。

## 実装しないこと

- 壊れたグリフを直すこと（座標を足す、成分を除く、空のグリフにするなど）。
  空のグリフにする案は、検証器は通るが、[ADR 0206](0206-fuzz-round-trip-checks.md) の往復の検査（元の輪郭の誤りと出力の空の輪郭）と食い違う。
- 元のフォントの glyf の全体を確かめること。
  確かめるのは出力に書いたグリフだけで、残さないグリフの壊れは結果を変えない。
- `subset` の fuzz の対象の検査（`check_subset`、[fuzz/src/lib.rs#L1525](https://github.com/tett23/sofel/blob/9d6a3a01d61fb06455df873e9d1eb94ca442d94f/fuzz/src/lib.rs#L1525)）を変えること。
  サブセット化が誤りを返せば、検査は出力を確かめずに戻る。
- glyf を `NoSubsetTables` に入れてそのまま写す経路での確かめ。
  そのまま写す表は元のバイト列と等しく、この ADR の範囲の外とする。
  glyf と GLYF は認識する表なので、`PASSTHROUGH_UNRECOGNIZED` の経路は通らない。
- maxp を捨てる入力で確かめを省くこと。
  出力に maxp が無いと検証器はグリフを確かめないが、この ADR はその場合も確かめる（トレードオフを参照）。
- 閉包の上限で残らなかった成分を、HarfBuzz と違う形で扱うこと（成分を除くなど）。
- CFF と CFF2 のグリフの確かめ。

## 不変条件

I1 から I5 は、glyf か GLYF が目録にあり、捨てず、`NoSubsetTables` にも入れない入力について述べる。
I1 から I4 は、さらに [ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) の head の確かめを通る入力に限る。
「出力のグリフの検証」は、出力の glyf と loca と、出力のグリフの数を `sofel_read::glyf::validate` に渡すことを指す。

- I1: サブセット化が出力を返し、出力に glyf（または GLYF）があれば、出力のグリフの検証は何も報告しない。
- I2: 出力のグリフの検証が報告するグリフが一つでもあり、ほかの表の処理が先に誤りを返さなければ、結果は `SubsetError::Malformed { tag }`（`tag` は glyf か GLYF）である。
- I3: 出力のグリフの検証が何も報告しないとき、出力のバイト列は、この ADR の前の実装の出力と等しい。
- I4: 元のフォントで壊れたグリフを、計画が残さないとき（捨てる、`RETAIN_GIDS` の空き、`NOTDEF_OUTLINE` の無いときのグリフ 0）、結果は、そのグリフを壊れていないグリフに置き換えたフォントと同じ形（出力か誤りか）になる。
- I5: 元の head が [ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) の head の確かめを通らなければ、残すグリフが壊れていても、結果は `Malformed { tag: head }` である。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 壊れたグリフの無いフォント（[ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) のテストの 1.0 と 1.1 の head、短い loca と長い loca） | 今と同じ出力 | I1, I3 |
| M3：座標が 2 バイト足りない単純グリフ（18 バイト）を残す | `Malformed { tag: glyf }` | I2 |
| M3 の座標を足して 20 バイトにする（ちょうど収まる） | 出力を返す。`hb-dump --subset` の出力と等しい | I1, I3 |
| M3 で座標が 1 バイト足りない 19 バイトのグリフ（元は長い loca）を残し、出力の loca が短い形 | 出力を返す（パディングの 0 で座標が収まり、検証器は通る） | I1, I3 |
| M2：成分の番号 0x5A48 の合成グリフを残す | `Malformed { tag: glyf }` | I2 |
| 成分のグリフも残し、付け替えた成分の番号が出力の `numGlyphs` よりちょうど 1 小さい合成グリフを残す | 出力を返す | I1, I3 |
| 成分の記録が 1 バイト足りない合成グリフ | `Malformed { tag: glyf }` | I2 |
| 9 バイトのグリフを残す（頭に 1 バイト足りない） | `Malformed { tag: glyf }` | I2 |
| 10 バイトで輪郭 0 のグリフを残す | 出力を返す | I1, I3 |
| 端点の番号が減る単純グリフを残す | `Malformed { tag: glyf }` | I2 |
| 輪郭の数が 0xFFF の単純グリフを残す | `Malformed { tag: glyf }` | I2 |
| 輪郭の数が 0xFFE で、全体が正しく収まる単純グリフを残す | 出力を返す | I1, I3 |
| フラグの繰り返しが最後の点を越える単純グリフを残す | 出力を返し、そのグリフは空（今と同じ） | I1, I3 |
| `crash-9fae70de…` のフォント、グリフ 1 から 2 | `Malformed { tag: glyf }` | I2 |
| 同じ、`NO_HINTING`、`RETAIN_GIDS` | `Malformed { tag: glyf }` | I2 |
| 同じフォント、グリフ 3 だけ | 今と同じ出力 | I3, I4 |
| 壊れたグリフ 0、`NOTDEF_OUTLINE` なし | 今と同じ出力（グリフ 0 は空） | I3, I4 |
| 壊れたグリフ 0、`NOTDEF_OUTLINE` あり | `Malformed { tag: glyf }` | I2 |
| 壊れたグリフを GLYF に持つフォント | `Malformed { tag: GLYF }` | I2 |
| M1：`magicNumber` の壊れた head と範囲の外の成分 | `Malformed { tag: head }` | I5 |
| maxp を `NoSubsetTables` に入れて元のまま写し、壊れていないグリフを残す | 出力を返す（出力のグリフの数は元の maxp の値） | I1, I3 |
| glyf を `NoSubsetTables` に入れ、壊れたグリフを持つ | 今と同じく元の glyf を写す | （範囲の外） |
| glyf を `DropTables` に入れ、壊れたグリフを持つ | 出力を返し、出力に glyf が無い | （範囲の外） |

`crash-9fae70de…` の 3 行は、試作で確かめた。
M2 と M3 の行の HarfBuzz の振る舞い（成功し、壊れたグリフを写す）は、[ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) の調査で確かめた。
19 バイトの行、端点と輪郭の数の行、成分の記録の行、GLYF の行は、コードを読んでの期待で、試作では動かしていない。
実装のテストを書くときに、sofel と `hb-dump --subset` の両方で確かめる。

## 受けいれ条件

- A1: 不変条件 I1 から I5 のテストが通る。
- A2: `sofel-subset` の既存のテストと、HarfBuzz とのサブセット化の適合テストが、期待失敗を足さずに通る。
- A3: [ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) の 6 個の fuzz の入力を `subset` の fuzz の対象にかけて落ちない。
  6 個のうちテストに置くのは、[ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) のテストの `crash-474f526f…` と、この ADR のテストの `crash-9fae70de…` と M3 だけで、ほかの入力はこの手順で確かめる。
  `sh fuzz/run.sh subset 600` を手元で動かし、コマンドと結果を実装のプルリクエストに書く。

## テスト設計

- テストは `crates/sofel-subset/tests/adr0216.rs` に置き、名前は `adr0216_i<番号>_<内容>` とする（たとえば `adr0216_i2_kept_glyph_with_truncated_coordinates_is_malformed`、`adr0216_i2_kept_composite_with_out_of_range_component_is_malformed`、`adr0216_i3_clean_glyphs_keep_output`、`adr0216_i4_broken_glyph_not_kept_keeps_output`、`adr0216_i5_head_check_comes_first`）。
- 最小のフォントは、[ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) のテスト（`crates/sofel-subset/tests/adr0215.rs`）と同じく、head、loca、maxp、glyf のバイト列を組んで `sofel_write::build_sfnt` で作る。
  境界の表の各行のグリフは、テストの中で組み立てる。
- I1 は、出力を返す行の出力を検証器にかけ、glyf と GLYF に `Error` が無いことを確かめる。
- I2 は、`Malformed` の行で、結果が `Err(SubsetError::Malformed { tag })` であることを確かめる。
  I2 のテストを先に書き、失敗すること（今は出力を返すこと）を確かめてから実装する。
- I3 は、出力を返す行で、出力のバイト列を実装の前の出力（実装の前に記録したバイト列）と比べる。
  [ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) のテストの I3 の期待のバイト列は、`hb-dump --subset` の出力とも等しいので、そのまま使ってよい。
- I4 は、`crash-9fae70de…` のフォントのグリフ 3 だけの行と、グリフ 0 の行で、出力が実装の前と等しいことを確かめる。
- I5 は、M1 で結果が `Malformed { tag: head }` であることを確かめる。
- fuzz の入力は、`crash-9fae70de7236cc110e9640c034acb276730dc27d` から先頭の 6 バイト（`00 00 00 01 01 10`）を除いた 2132 バイトのフォントを、`crates/sofel-subset/tests/fuzz-inputs/adr0216-fuzz-truncated-glyphs.bin` に置く。
  テストは、6 バイトから fuzz の対象と同じ `Input`（flags 0、グリフ 1 から 2、U+0020 から U+0030）を作る。
  元の入力の Base64 は 1 KB を越えるので、このファイルを入力の記録とし、README.md に元の入力の名前と先頭の 6 バイトを書く。
  [ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) のテスト設計は、同じフォントを `adr0215-fuzz-truncated-glyphs.bin` の名前で置き、I3 と I4 に使うとしていた。
  項目 1 と 2 の実装（`9d6a3a01`）はこのファイルを置いていないので、この ADR の名前で新しく置く。
- `fuzz/tests/adr0216.rs` に、`crash-9fae70de…` の入力の全体（先頭の 6 バイトを含む）と M3 の fuzz の入力（[ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) の Base64）を `check_subset` に通して落ちないテストを置く。
- A2 は CI で、A3 は受けいれ条件の手順のとおりに確かめる。

## トレードオフ

- 利点: [ADR 0022](0022-subsetting.md) の「検証器の通る出力か誤りを返す」という保証が、glyf と GLYF について保たれる。
  確かめは検証器と同じ関数なので、保証との食い違いが生じない。
- 利点: fuzz の検査を変えずに済む。
  [ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) の項目 3 の判定（グリフごとに元と出力の `Error` の種類を比べる）は、同じ種類の新しい壊れを見逃すうえ、検査に元の loca を読む処理を持ち込むものだった。
- 欠点: HarfBuzz が成功する入力で、sofel は誤りを返す。
  壊れたグリフを一つ残すだけで、壊れていないグリフを含むサブセット化の全体が失敗する。
  呼び出し元は、壊れたグリフを残さないグリフの集合を選ぶか、glyf を `NoSubsetTables` に入れて写すしかない。
  どのグリフが壊れているかは `Malformed` からは分からず、検証器で元のフォントを調べる必要がある。
- 欠点: 閉包の上限で成分を残さなかった出力も、番号が出力の `numGlyphs` 以上なら誤りになる。
  元のグリフは壊れていないので、この場合は「壊れた表」と言い切れない。
  上限に届くフォントは、入れ子が深いか成分が非常に多いものに限られるので、受けいれる。
- 欠点: 出力の glyf の大きさに比例する時間がかかる。
  全グリフを残す Mplus1p で 0.9 ms（サブセット化の 1 割強）である。
- 欠点: 確かめは出力のバイト列で行うので、短い loca のパディングで座標が収まる 19 バイトの例のように、同じグリフでも loca の形で結果が変わりうる。
  出力は検証器を通るので保証は破れないが、結果が loca の形に依存する。
- 欠点: 出力に maxp が無いとき、検証器は glyf を確かめないが、この ADR は確かめて誤りにする。
  保証には要らない誤りだが、条件を分けずに済む。
- 選ばなかった案: 残すグリフの元のバイト列を、元の maxp のグリフの数で確かめる。
  出力で付け替える成分の番号や、パディングの違いを扱えず、検証器が出力に対して行う確かめと一致しない。
- 選ばなかった案: グリフの検証と同じ確かめを `trim_padding` に組み込む。
  `trim_padding` は HarfBuzz の写しで、混ぜると HarfBuzz との突き合わせが難しくなる。

## 参考文献

- [ADR 0022](0022-subsetting.md)：サブセット化と、壊れた表の保証。
- [ADR 0206](0206-fuzz-round-trip-checks.md)：`subset` の fuzz の対象の往復の検査。
- [ADR 0212](0212-reject-base-axis-subtables-that-do-not-sanitize.md)：検証器の通らない出力を、HarfBuzz の `BASE::sanitize` に合わせて `Malformed` にした先例。この ADR は、HarfBuzz と分かれて `Malformed` にする点が違う。
- [ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md)：この ADR が項目 3 を置き換える ADR。調査の入力（`crash-9fae70de…`、M1 から M3）。
- HarfBuzz 15.1.0 の [src/OT/glyf/SimpleGlyph.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/SimpleGlyph.hh)、[src/OT/glyf/SubsetGlyph.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/SubsetGlyph.hh)、[src/OT/glyf/glyf.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf.hh)。
- [OpenType の glyf 表](https://learn.microsoft.com/en-us/typography/opentype/spec/glyf)。
