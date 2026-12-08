# ADR 0188: サブセット化で、出力の head の indexToLocFormat が 0 でも 1 でもないときに Malformed にする

Status: accepted-pending

## 文脈

[ADR 0022](0022-subsetting.md) は、サブセット化の出力について、`sofel-validate` の検証器が `Error` を報告しないことを求める（`0022:57`）。
同じ ADR は、ビューを作れない表を `Malformed` とし、検証器の通る出力か誤りを返すことだけを保証するとした（`0022:261`）。

[ADR 0184](0184-fuzz-limits-seeds-and-dictionaries.md) の実装の PR #501 の CI で、`subset` の fuzz の対象が、この保証を破る入力を見つけた（CI の実行 48040484545）。
入力のファイルは 251 バイトで、先頭の 6 バイトは fuzz の対象が読む設定、残りがフォントである（`fuzz/src/lib.rs:1527`）。
フォントには glyf が無く、head の `indexToLocFormat` は 0xF600（-2560）である。
サブセット化は、この値を出力の head にそのまま書く。
検証器は、出力の head に `InvalidIndexToLocFormat { found: -2560 }` の `Error` を報告する。
fuzz の検査は、出力の表のバイト列が入力と同じなら、その表の `Error` を数えない（`fuzz/src/lib.rs:1559`）。
出力の head は入力とバイト列が違うので、この `Error` は数えられる。

メンテナーは、2026-12-08 に、この入力を `Malformed` にすると決めた。
この ADR は、その範囲を決める。

## 調査した事項

調べたのは main の `7a3e4d4c` である。
振る舞いは、`sofel-subset` を path で引く使い捨ての実行ファイルで確かめた。
入力は、glyf の無い CFF のフォント、glyf のある Arial.ttf（`/System/Library/Fonts/Supplemental`）、PR #501 の入力の三つである。
この実行ファイルは、フォントの head のオフセット 50（`indexToLocFormat`）と 52（`glyphDataFormat`）を書き換え、`NoSubsetTables` の集合を変えてサブセット化し、出力の表と head の値を `validate::sfnt` と合わせて出力する。

- 検証器は、head の `indexToLocFormat` が 0 でも 1 でもないとき、オフセット 50 に `InvalidIndexToLocFormat` を報告する（`crates/sofel-read/src/head.rs:164-171`）。
  この診断の重大度は `Error` である（`crates/sofel-read/src/diag.rs:773-855` の `severity` で、`InvalidIndexToLocFormat`（`:782`）は `Severity::Error` を返す分岐にある）。
  head のほかの検査のうち、`UnitsPerEmOutOfRange` と `BadMagicNumber` は `Warning` である（`:859-860`）。
- サブセット化が出力の head を作る経路は三つある。
  - 表が `NoSubsetTables` にあれば、表ごとの処理の前に元の表をそのまま写す（`crates/sofel-subset/src/tables/mod.rs:207-210`）。
    `NoSubsetTables` は呼び出し側が足せる（`crates/sofel-subset/src/input.rs:82`）。
    既定の集合に head は無い（`input.rs:198`）。
  - 入力に glyf か GLYF があり、それを捨てないときは、head の処理は何もせず、glyf の処理が head を書く（`mod.rs:274-278`）。
    このとき、出力の `indexToLocFormat` は書き出す loca の形の値になる。
  - そうでないときは、関数 `head` が元の head の先頭 54 バイトを写す（`mod.rs:377-405`）。
    この関数は、長さが 54 バイト未満か、版が 1 でないか、`magicNumber` が 0x5F0F3CF5 でないときに `SubsetError::Malformed { tag: head }` を返す（`:383-388`）。
    `indexToLocFormat` は確かめず、そのまま写す。
- glyf の処理は、`head_formats` が読む `indexToLocFormat` か `glyphDataFormat` が 1 より大きいとき、何も書かずに戻る（`crates/sofel-subset/src/tables/glyf.rs:508-511`）。
  このとき、`NoSubsetTables` に無い glyf、loca、head は、出力に入らない。
  `head_formats` は、head が無いか 54 バイト未満か、版と `magicNumber` が合わないときに 0 とする（`glyf.rs:40-52`）。
- 実行の結果は次のとおりである。
  - glyf の無い CFF のフォント（`crates/sofel-subset/tests/data/adr0109-cff1-cid-hb15.otf`）では、値 0 と 1 は出力の値もそのままで `Error` は 0 件、値 2、-1、-2560 は出力されて `InvalidIndexToLocFormat` が出た。
  - glyf のある Arial.ttf では、値 -1 と -2560 のとき、出力の値は 0 で `Error` は 0 件だった。
    値 2 のときと、値 0 で `glyphDataFormat` が 2 のときは、出力を返し、出力に glyf、loca、head が無かった。
  - head を `NoSubsetTables` に入れると、元の値（glyf の無いフォントで 2、Arial.ttf で -1 と 2）がそのまま出力された。
  - glyf、loca、head をすべて `NoSubsetTables` に入れた Arial.ttf でも、値 2 がそのまま出力された。
- HarfBuzz の `head::sanitize` は、版と `magicNumber` だけを確かめ、`subset` は head をそのまま写す（`harfbuzz/src/hb-ot-head-table.hh:104-111`、`:63-66`、チェックアウトは `15.1.0-17-g4cbeba18e` で、この二つのファイルは 15.1.0 と差が無い）。
  glyf の処理が値 1 より大きいときに glyf を出さない条件も、HarfBuzz と同じである（`harfbuzz/src/OT/glyf/glyf.hh:36-40` の `has_valid_glyf_format`）。

## 実装すること

- サブセット化は、出力の表を組み終えた後、sfnt を書く前に、出力の head の `indexToLocFormat`（オフセット 50 の符号つき 16 ビット）を確かめる。
  出力に head があり、その値が 0 でも 1 でもないか、出力の head が 52 バイトに足りず値を読めないときは、`SubsetError::Malformed { tag: head }` を返す。
  この確かめは、出力の head を作った経路を問わない。
- 出力の head を作る三つの経路の振る舞いは変えない。
- [docs/specifications/subsetting.md](../specifications/subsetting.md) の `Plan::execute` の項（`subsetting.md:37`）に、glyf も GLYF も無いか、それを捨てるときに head の先頭 54 バイトを写すことと、出力の head の値を確かめて `Malformed` にすることを書く。
- PR #501 の CI が見つけた入力を、回帰テストの入力にする。

## 実装しないこと

- 値を 0 か 1 に正して出力すること。
- fuzz の検査で、この診断を除くこと。
- glyf の処理が `indexToLocFormat` か `glyphDataFormat` が 1 より大きいために、glyf、loca、head を出力に入れない今の振る舞いを変えること。
  head が `NoSubsetTables` に無く、glyf を捨てないときは、出力に head が無いので、この ADR の確かめは当たらない。
  HarfBuzz も同じ振る舞いである。
- glyf のあるフォントで head を `NoSubsetTables` に入れ、値が 0 か 1 のとき、元の head が glyf の処理の書いた head を上書きし、loca の形と食い違うこと。
  既存の問題で、別の ADR で扱う。
- head のほかの値（`unitsPerEm` など）の確かめ。検証器はそれらに `Error` を出さない。
- HarfBuzz との出力の一致。この ADR が誤りにする入力では、HarfBuzz は出力を返す。

## 不変条件

- `I1`: サブセット化が出力を返したとき、出力に head があれば、その `indexToLocFormat` は 0 か 1 である。
- `I2`: 出力の head が元の head を写したもの（関数 `head` か `NoSubsetTables`）で、元の値が 0 でも 1 でもなく、ほかの表の処理が誤りを返さないとき、結果は `SubsetError::Malformed { tag: head }` である。
- `I3`: 関数 `head` が head を写し、元の値が 0 か 1 のとき、出力の head の値は元の値と等しい。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| glyf の無いフォント、値 0 | 出力の値は 0 | I1, I3 |
| glyf の無いフォント、値 1 | 出力の値は 1 | I1, I3 |
| glyf の無いフォント、値 2 | `Malformed { tag: head }` | I2 |
| glyf の無いフォント、値 -1 | `Malformed { tag: head }` | I2 |
| PR #501 の CI の入力（値 -2560） | `Malformed { tag: head }` | I2 |
| glyf の無いフォント、head を `NoSubsetTables` に入れ、値 2 | `Malformed { tag: head }` | I2 |
| glyf の無いフォント、head を `NoSubsetTables` に入れ、値 1 | 出力の値は 1 | I1 |
| glyf のあるフォント、値 -1 | 出力の値は loca の形（0 か 1） | I1 |
| glyf のあるフォント、既定の `Input`、値 2 | 出力を返し、出力に head が無い | I1 |
| glyf のあるフォント、glyf を `DropTables` に入れ、値 2 | `Malformed { tag: head }` | I2 |
| glyf のあるフォント、既定の `Input`、値 0、`glyphDataFormat` 2 | 出力を返し、出力に head が無い | I1 |
| glyf のあるフォント、head を `NoSubsetTables` に入れ、値 -1 | `Malformed { tag: head }` | I2 |
| glyf、loca、head を `NoSubsetTables` に入れ、値 2 | `Malformed { tag: head }` | I2 |

## 受けいれ条件

- `A1`: 不変条件の I1 から I3 のテストが通る。
- `A2`: `sofel-subset` の既存のテストと、HarfBuzz とのサブセット化の適合テストが、期待失敗を足さずに通る。
- `A3`: PR #501 の CI の `fuzz (subset)` が、この入力で落ちない。

## テスト設計

- glyf の無い最小のフォントは、`crates/sofel-subset/tests/support/adr0109_fonts.rs` の `font_with` で head、hhea、hmtx、maxp、cmap を組んで作り、head のオフセット 50 を書き換える。
- glyf のあるフォントは、テストのデータにある TrueType のフォントの head のオフセット 50 と 52 を書き換えて作る。
- `NoSubsetTables` の行は、`SetKind::NoSubsetTables` に表を足した `Input` で確かめる。
- PR #501 の入力（crash-668d8dc0…、251 バイト）は、先頭の 6 バイトを除いたフォントをテストのデータとして置き、I2 のテストに使う。
- I1 は、上の表で出力を返す行の出力の head の値を読み、検証器にもかけて `InvalidIndexToLocFormat` が無いことを確かめる。
- テストは `crates/sofel-subset/tests/` の統合テストに置き、名前は `adr0188_i<番号>_…` の形とする。
- I2 のテストを先に書き、失敗することを確かめてから実装する。

## トレードオフ

- 値を正す方法なら、値だけが壊れたフォントも、サブセット化できる。
  この ADR は、検証器の `Error` を出す値を出力に書かず、誤りを返す。
  入力の壊れを黙って直さないので、呼び出し元は入力が壊れていることを知れる。
  一方で、HarfBuzz が出力を返す入力で、sofel は誤りを返す。
- 確かめを、経路ごとではなく出力の head に一度だけ置く。
  経路を足しても、確かめが漏れない。
- glyf のあるフォントで値が 1 より大きく、head が `NoSubsetTables` に無く、glyf を捨てないときは、今と同じく、glyf、loca、head の無い出力を返す。
  グリフの形が黙って消えるが、検証器の `Error` は出ず、HarfBuzz とも同じなので、この ADR では変えない。

## 参考文献

- [ADR 0022](0022-subsetting.md)：サブセット化。
- [ADR 0184](0184-fuzz-limits-seeds-and-dictionaries.md)：fuzz の上限、シード、辞書。
- PR #501 のコメント（https://github.com/tett23/sofel/pull/501#issuecomment-7514878731）：入力の Base64。
- HarfBuzz の `src/hb-ot-head-table.hh` と `src/OT/glyf/glyf.hh`（15.1.0）。
