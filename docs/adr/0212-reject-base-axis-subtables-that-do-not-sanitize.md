# ADR 0212: サブセット化で、HarfBuzz の sanitize が拒む BASE の Axis 以下の表を Malformed にする

Status: accepted-pending

## 文脈

[ADR 0022](0022-subsetting.md) は、壊れた表について、panic しないことと、検証器の通る出力か誤りを返すことだけを保証する（`0022:261`）。
この ADR の「検証器」は `sofel_read::validate::sfnt` を、「`Error`」はその診断のうち `Severity::Error` のものを指す。

`subset` の fuzz の対象（`sh fuzz/run.sh subset 600`）が、この保証を破る入力を見つけた。
入力は `crash-8bf1378bca19c1b1efb739c93725120825a9790f`（586 バイト）である。
サブセット化は出力を返し、その出力の BASE に、検証器が `OffsetOutOfBounds { offset: 12, length: 282, available: 56 }`（Axis の 8 バイト目から指す BaseTagList が表の終わりを越える）の `Error` を報告する。
origin/main から作った fuzz の対象でも同じく落ちるので、今のブランチより前からある誤りである。

入力の BASE そのものも、検証器を通らない。
BaseTagList の件数が表に収まらず、BaseScriptList のオフセットが表の外を指している。
問題は、壊れた BASE を受けたサブセット化が何を返すべきかである。

HarfBuzz 15.1.0 は、この形の BASE を sanitize で拒み、サブセット化そのものを失敗させる。
sofel は、表の頭（版と長さ）だけを HarfBuzz と同じく確かめ、Axis から下は確かめない。
この ADR は、Axis から下の表についても HarfBuzz の `BASE::sanitize` と同じ確かめをして、通らなければ `SubsetError::Malformed { tag: BASE }` を返すと決める。

## 調査した事項

sofel は origin/main のコミット `824bf62386d1f7fbd76bfb0a78243ab42c15e2c0` で読んだ。
`crates/sofel-subset/src/tables/base.rs` と `crates/sofel-subset/src/layout/data.rs` は、今のブランチ `claude/project-thread-25ne6m` でも同じ内容である。
HarfBuzz は 15.1.0（`testdata.lock` のコミット `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`）で読み、`tools/hb-dump/build.sh` で作った `hb-dump --subset` で動かした。

### 再現

使い捨ての統合テストを `fuzz/tests/` に置き、入力の先頭 6 バイトを `check_subset` と同じく読んで、`sofel_subset::subset` と検証器を呼んだ。
先頭 6 バイトは `f6 50 50 f8 00 00` で、flags 0x7650、全軸の固定、グリフ 20728 の一つ、`PDF_REQUIRED_TABLES` なし、U+0020 の一つである。
フォントには fvar が無いので、全軸の固定は `unwrap_or` で元の入力に戻る。

入力の BASE（79 バイト）は、表の目録ではファイルの先頭（オフセット 0）を指す。
版は 1.0 で、横の Axis はオフセット 33、縦の Axis は null である。
Axis の BaseTagList はオフセット 35 にあり、その件数 0x46（70）の配列は 282 バイトで、表に収まらない。
Axis の BaseScriptList のオフセットは 103 で、表の外を指す。
検証器は、元の BASE にこの二つの `OffsetOutOfBounds` を報告する。

サブセット化の出力の BASE は 56 バイトで、横の Axis はオフセット 8、その BaseTagList はオフセット 12 にある。
BaseTagList の件数は 70 のまま、後ろに続くのは表の残りの 44 バイトだけである。
BaseScriptList は null になっている。

### 根本の原因

誤りは、Axis の BaseTagList の写し方にある。
`axis` は、件数 `n` を読み、`tags.slice(0, 2 + n * 4)` を出力に足す（[base.rs#L360-L373](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/base.rs#L360-L373)）。
`D::slice` は、範囲が表の終わりを越えると、ある分だけを黙って返す（[data.rs#L75-L79](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/layout/data.rs#L75-L79)）。
そのため、元の件数と、それより短い配列が組で書かれる。

BaseScriptList が null になるのは、`D::follow` が表の外を指すオフセットを null として読むからである（[data.rs#L56-L63](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/layout/data.rs#L56-L63)）。
`follow` の注釈は「HarfBuzz neuters such offsets」と書くが、15.1.0 の sanitize はもうオフセットを 0 に書き換えない（[hb-sanitize.hh#L100-L104](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-sanitize.hh#L100-L104)、[hb-open-type.hh#L514-L535](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-open-type.hh#L514-L535)）。

BASE の処理が sanitize に相当する確かめをするのは、表の頭だけである。
`header_sanitizes` は、版の major が 1 であることと、8 バイト（版 1.1 からは 12 バイト）の頭が収まることを確かめ、注釈に「The Axis tables are not checked here.」と書く（[base.rs#L375-L382](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/base.rs#L375-L382)、[base.rs#L394-L396](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/base.rs#L394-L396)）。

同じ形の切り詰めは、BaseTagList のほかにも二か所ある。

- BaseCoord の形式 1 は `c.slice(0, 4)` を写す（[base.rs#L206-L209](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/base.rs#L206-L209)）。
  形式 2 と 4 も、固定の長さを `slice` で写す。
- ヒンティングの Device（形式 1 から 3）は、大きさを計算して `dev.slice(0, size)` を写す（[base.rs#L175-L201](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/base.rs#L175-L201)）。

### 最小の入力での実測

Roboto-Regular.abc.ttf（HarfBuzz の `test/api/fonts`）の BASE を差し替えたフォントを `sofel_write::build_sfnt` で作り、Unicode U+0020 から U+007E で、sofel と `hb-dump --subset --unicodes=20-7e` にかけた。
結果は次のとおりである。

| BASE | 元の BASE の検証器 | sofel | HarfBuzz |
| --- | --- | --- | --- |
| 正しい BASE（Axis、BaseTagList 1 件、BaseScriptList、既定の MinMax、BaseCoord 形式 1） | `Error` なし | 出力を返す | 出力を返す。BASE のバイト列は sofel と等しい |
| 版 1.0、横の Axis だけ、BaseTagList の件数 5 で配列が無い（14 バイト） | `OffsetOutOfBounds` | 出力の BASE に同じ `Error` | 失敗する |
| 上の BaseTagList に、正しい BaseScriptList を足す | `OffsetOutOfBounds` | 出力の BASE に同じ `Error` | 失敗する |
| 既定の MinMax の BaseCoord 形式 1 が表の終わりで 2 バイトしかない | `OffsetOutOfBounds` | 出力を返す。`Error` は出ないが、その座標は後ろに置かれた BaseTagList のバイトと重なって値 1 と読める | 失敗する |
| BaseCoord 形式 3 の Device（形式 1、8 バイト要る）が 6 バイトしかない | `OffsetOutOfBounds` | 出力の BASE に同じ `Error` | 失敗する |
| Axis の BaseScriptList のオフセットが表の外を指す | `OffsetOutOfBounds` | 出力に BASE が無い | 失敗する |
| BaseCoord の形式が 5 | `UnknownFormat` | 出力に BASE が無い | 失敗する |

HarfBuzz の失敗は、どれも BASE によるものである。
14 バイトの行のフォントで `--drop-tables+=BASE` を付けると、HarfBuzz は成功する。

fuzz の入力のフォントそのものは、HarfBuzz では BASE と関係なく失敗する。
`--drop-tables='*'` で全部の表を捨てても `hb-dump --subset` は失敗し、その原因は調べていない。
そのため、HarfBuzz との比べは、上の最小の入力で行った。

### HarfBuzz の `BASE::sanitize`

HarfBuzz の `_hb_subset_table` は、sanitize が拒んだ表を空の blob として受け取り、サブセット化を失敗させる（[hb-subset-table.hh#L139-L151](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table.hh#L139-L151)）。
`BASE::sanitize` は、頭と版に加えて、横と縦の Axis と、版 1.1 からは ItemVariationStore を確かめる（[hb-ot-layout-base-table.hh#L855-L864](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-base-table.hh#L855-L864)）。
Axis から下の確かめは、次の木をたどる。
オフセットは、null なら通り、そうでなければ指す先が表に収まって、その表の確かめを通ることを求める。

- Axis：4 バイトの頭、BaseTagList（`SortedArray16Of<Tag>`、件数と 4 バイトの記録の配列が収まる）、BaseScriptList（[#L718-L723](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-base-table.hh#L718-L723)）。
- BaseScriptList：件数と 6 バイトの記録の配列、各記録の BaseScript（[#L642-L646](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-base-table.hh#L642-L646)、[#L586-L590](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-base-table.hh#L586-L590)）。オフセットの起点は BaseScriptList である。
- BaseScript：6 バイトの頭、BaseValues、既定の MinMax、6 バイトの BaseLangSysRecord の配列、各記録の MinMax（[#L529-L535](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-base-table.hh#L529-L535)、[#L464-L468](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-base-table.hh#L464-L468)）。記録のオフセットの起点は BaseScript である。
- BaseValues：4 バイトの頭と、BaseCoord へのオフセットの配列（[#L419-L423](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-base-table.hh#L419-L423)）。
- MinMax：6 バイトの頭、最小と最大の BaseCoord、8 バイトの FeatMinMaxRecord の配列と、各記録の最小と最大の BaseCoord（[#L361-L367](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-base-table.hh#L361-L367)、[#L286-L291](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-base-table.hh#L286-L291)）。記録のオフセットの起点は MinMax である。
- BaseCoord：形式 1 から 4 だけを受け、形式ごとの固定の大きさが収まる。ほかの形式は拒む（[#L217-L231](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-base-table.hh#L217-L231)）。形式 3 は Device も確かめる（[#L156-L161](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-base-table.hh#L156-L161)）。
- Device：形式 1 から 3 は、計算した大きさ全体が収まる。形式 0x8000 は 6 バイトが収まる。ほかの形式は、形式の欄が読めれば通る（[hb-ot-layout-common.hh#L6225-L6229](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-common.hh#L6225-L6229)、[#L6445-L6463](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-common.hh#L6445-L6463)）。

`Axis::subset` と `BASE::subset` の書き方は、sofel の `axis` と `subset` と同じである（[#L707-L716](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-base-table.hh#L707-L716)、[#L802-L815](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-base-table.hh#L802-L815)）。
HarfBuzz では sanitize を通った表だけが `subset` に来るので、BaseTagList の写しは切り詰められない。

### 先例

GSUB と GPOS では、sofel は `GSUBGPOS::sanitize` のうち三つのリストの配列が収まるかを確かめ、通らなければ `Malformed` を返す（`crates/sofel-subset/src/layout/mod.rs` の `sanitizes`、`tests/fuzz-inputs/adr0022-fuzz-truncated-script-list.bin`）。
BASE と GDEF の版と頭の確かめも、fuzz の入力から同じ形で足した（コミット e71df99b、`tests/fuzz-inputs/adr0022-fuzz-base-version.bin`）。

## 実装すること

- `crates/sofel-subset/src/tables/base.rs` に、元の BASE の横と縦の Axis から下の木を、上の「HarfBuzz の `BASE::sanitize`」の節のとおりにたどって確かめる関数を置く。
  `header_sanitizes` を通った後にこの関数を呼び、通らなければ `SubsetError::Malformed { tag: BASE }` を返す。
  確かめは、残すスクリプトとフィーチャを問わず、表の全部の記録に及ぶ。HarfBuzz の sanitize も、サブセットの計画とは関係なく全体を確かめるからである。
- この確かめは、BASE の処理に入るとき（BASE を捨てず、`NoSubsetTables` にも入れないとき）だけ行う。
- 確かめを通った表の書き方は変えない。
- `header_sanitizes` の注釈と `subset` の注釈を、Axis から下も確かめることに合わせて直す。
- 仕様書の [docs/specifications/subsetting.md](../specifications/subsetting.md) の、BASE の ItemVariationStore を書く項（70 行）の近くに、HarfBuzz の `BASE::sanitize` が拒む Axis から下の表を `Malformed`（BASE）とすることを書き、この ADR へのリンクを付ける。
- fuzz の入力から作ったフォントを、回帰テストの入力として `crates/sofel-subset/tests/fuzz-inputs/` に置き、同じディレクトリの README.md に記録を足す（テスト設計を参照）。

## 実装しないこと

- 版 1.1 の ItemVariationStore を `ItemVariationStore::sanitize` と同じく確かめること。
  今は、ストアを使うときに読めなければ `Malformed` になり（[ADR 0109](0109-subset-remaining-unsupported.md)）、使わないときは確かめずに捨てる。
  使わないストアだけが壊れた BASE では、HarfBuzz は失敗し、sofel は出力を返す違いが残る。
  ストアは書かないので検証器の `Error` にはならず、別の ADR で扱う。
- `D::follow` が表の外を指すオフセットを null として読むことと、その注釈を、レイアウトの表の全体で直すこと。
  GDEF、GSUB、GPOS、MATH などにも関わるので、表ごとに別の ADR で扱う。
- BaseTagList の並び（アルファベット順）と、BaseScriptList の記録の並びを確かめること。
  HarfBuzz の sanitize も確かめない。
- 知らない形式の Device の扱いを変えること。
  HarfBuzz の sanitize はそれを通し、sofel の今の扱いは [ADR 0109](0109-subset-remaining-unsupported.md) が決めている。
- fuzz の入力のフォントで、HarfBuzz が BASE と関係なく失敗する原因を調べ、合わせること。
- 壊れた BaseTagList を切り詰めた形で正して出力すること。

## 不変条件

この節の「確かめ」は、「HarfBuzz の `BASE::sanitize`」の節の木のたどり方を指す。
I1 から I3 は、BASE を捨てず、`NoSubsetTables` にも入れない入力について述べる。

- I1: サブセット化が出力を返し、出力に BASE があれば、検証器は出力の BASE に `Error` を報告しない。
  ただし、元の BASE が確かめを通り、検証器が元の BASE に `Error` を報告しないときに限る。
- I2: 元の BASE の版と頭が `header_sanitizes` を通り、Axis から下が確かめを通らないとき、ほかの表の処理が誤りを返さなければ、結果は `SubsetError::Malformed { tag: BASE }` である。
- I3: 元の BASE が確かめを通るとき、出力の BASE のバイト列は、この ADR の前の実装の出力と等しい。

| 入力の BASE | 期待 | 不変条件 |
| --- | --- | --- |
| 正しい BASE（BaseTagList 1 件、BaseScriptList、既定の MinMax、BaseCoord 形式 1） | 出力を返す。BASE は今の出力と等しい | I1, I3 |
| 横の Axis の BaseTagList が件数 0 で、2 バイトがちょうど収まる | 出力を返す | I1, I3 |
| BaseTagList が件数 1 で、6 バイトがちょうど収まる | 出力を返す | I1, I3 |
| BaseTagList が件数 1 で、5 バイトしかない（一つあふれる） | `Malformed { tag: BASE }` | I2 |
| 版 1.0、横の Axis だけ、BaseTagList の件数 5 で配列が無い（14 バイト） | `Malformed { tag: BASE }` | I2 |
| 上の BaseTagList に、正しい BaseScriptList を足す | `Malformed { tag: BASE }` | I2 |
| Axis の BaseScriptList のオフセットが表の外を指す | `Malformed { tag: BASE }` | I2 |
| Axis の BaseScriptList のオフセットが表の長さにちょうど等しい | `Malformed { tag: BASE }` | I2 |
| BaseCoord 形式 1 の 4 バイトがちょうど収まる | 出力を返す | I1, I3 |
| BaseCoord 形式 1 が 3 バイトしかない | `Malformed { tag: BASE }` | I2 |
| BaseCoord の形式が 5 | `Malformed { tag: BASE }` | I2 |
| BaseCoord 形式 3 の Device（形式 1）が 8 バイトちょうど収まる | 出力を返す | I1, I3 |
| BaseCoord 形式 3 の Device（形式 1）が 6 バイトしかない | `Malformed { tag: BASE }` | I2 |
| MinMax の FeatMinMaxRecord の件数が表に収まらない | `Malformed { tag: BASE }` | I2 |
| BaseScript の BaseLangSysRecord の件数が表に収まらない | `Malformed { tag: BASE }` | I2 |
| fuzz の入力のフォント（`crash-8bf1378b…`） | `Malformed { tag: BASE }` | I2 |
| 14 バイトの BASE を `DropTables` に入れる | 出力を返し、出力に BASE が無い | （範囲の外） |
| 14 バイトの BASE を `NoSubsetTables` に入れる | 今と同じく元の BASE を写す | （範囲の外） |

「ちょうど収まる」と「一つあふれる」の行と、FeatMinMaxRecord と BaseLangSysRecord の行は、HarfBuzz のコードを読んでの期待で、`hb-dump` では動かしていない。
実装のテストを書くときに、`hb-dump --subset` でも確かめる。

## 受けいれ条件

- A1: 不変条件 I1 から I3 のテストが通る。
- A2: `sofel-subset` の既存のテストと、HarfBuzz とのサブセット化の適合テストが、期待失敗を足さずに通る。
- A3: `fuzz/artifacts/subset/crash-8bf1378bca19c1b1efb739c93725120825a9790f` を `subset` の fuzz の対象にかけて落ちない。
  `sh fuzz/run.sh subset 600` を手元で動かし、コマンドと結果を実装のプルリクエストに書く。

## テスト設計

- テストは `crates/sofel-subset/tests/adr0212.rs` に置き、名前は `adr0212_i<番号>_<内容>` とする。
- 最小の入力は、[ADR 0188](0188-reject-invalid-index-to-loc-format-in-subset.md) のテストと同じく `crates/sofel-subset/tests/support/adr0109_fonts.rs` の `font_with` で head、hhea、hmtx、maxp、cmap を組み、境界の表の各行の BASE を足して作る。
  BASE のバイト列はテストの中で組み立てる。
  最小の再現は次の 14 バイトである（版 1.0、横の Axis がオフセット 8、その BaseTagList がオフセット 12 で件数 5、BaseScriptList は null）。

  ```text
  00 01 00 00  00 08 00 00  00 04 00 00  00 05
  ```

- I1 と I3 は、出力を返す行の出力の BASE を検証器にかけ、BASE の `Error` が無いことを確かめる。
  I3 は、正しい BASE の行で、出力の BASE を今の実装の出力（実装の前に記録したバイト列）と比べる。
  正しい BASE の行の BASE は `hb-dump --subset` の出力とも等しかったので、その出力をテストの期待にしてよい。
- I2 は、`Malformed` の行で、結果が `Err(SubsetError::Malformed { tag: BASE })` であることを確かめる。
  I2 のテストを先に書き、失敗することを確かめてから実装する。
- fuzz の入力は、先頭の 6 バイトの設定（`f6 50 50 f8 00 00`）を除いた 580 バイトのフォントを `crates/sofel-subset/tests/fuzz-inputs/adr0212-fuzz-base-tag-list.bin` に置き、I2 のテストに使う。
  テストは、6 バイトから fuzz の対象と同じ `Input`（flags 0x7650、グリフ 20728、U+0020、全軸の固定は fvar が無いので元の入力のまま）を作る。
  `fuzz/artifacts/` はコミットしないので、元の入力（586 バイト）の Base64 をここに記録する。

  ```text
  9lBQ+AAAAAEAAAAhAAAABvZQUPgAAAABAAAABgAAIQAAAEdMWUYAAAIARllMRwAAAABoZWFkAAAAAAAAAAAAAABBAAAAAAAAAABxAAAAAAB8cmFrAAAAAAAAAAAAAAAAAAAAAPMAAAAAAAAAAAAAAAAAbWF4cADLAAAAAAAAAAAAaGUAAQAAAAZjbQAAAPsAQAAAAAAAGgAAAQEAACEAAABHTFlGAAAARgBZAAAAAABBMDAwMDAwMDAwMDAwAAAAAAAAAQD/+AYAACFSAAAAAAAAAAAAAGFwTFlGxwAAAEYAAABHTFEAaGVhZAAAAAAAAAAAAAA1APZQS/gAAAABAAAABgAAIQAAAEdMWUYAAAAARllMRwAAAABoZWFkAQAAAGtlcm4AAABBAAAAAAAAAQAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAGAAAhAAAAAAAnegAAAAAAQQAAAAAAAPZQUPgAAAABAAAABgAAIQAAAEf///////////////8AAAAAAAAAAEZZTEcAAAAAaGVhZAAAAAAAAAAAAAAAQQAAAAAAAAAAcQAAAAAAAABCQVNFAAAAAAAAAAAAAABPUy8yAAAAAAAAAE1WQVIAywAAAAAAAAAARllMRwAAAABoZWH6+vr6+vr6+vr6+vr6+vr6+vr6+vr6+vr6+vr6ZABZAGhlYWQAAAAAAAAAAAAAMQD2UFD4AAAAAQAAWUwBAPZQAAAABwAAAAAAAAAAAAAAAAAAAPMAAAAAAGAAAAAAAAAAAAAAAA==
  ```

- `DropTables` と `NoSubsetTables` の行は、`SetKind::DropTables` と `SetKind::NoSubsetTables` に BASE を足した `Input` で確かめる。
- A2 は CI で、A3 は受けいれ条件の手順のとおりに確かめる。

## トレードオフ

- 利点: 壊れた BASE を受けたときの結果が、HarfBuzz と同じく失敗になる。
  今は、検証器の `Error` を持つ BASE を書く入力（BaseTagList、Device）、`Error` は出ないが座標が別の表のバイトと重なる入力（BaseCoord）、BASE を黙って捨てる入力（表の外のオフセット、知らない BaseCoord の形式）の三通りに分かれている。
- 利点: 書く側の各所に長さの確かめを散らさず、入口の一か所で確かめる。
  確かめを通った表では、`slice` が切り詰めることは無い。
- 欠点: 今は BASE を捨てて出力を返している入力（表の外のオフセット、知らない BaseCoord の形式）も、誤りになる。
  BASE を落としてでもサブセットが欲しい呼び出し元は、BASE を `DropTables` に入れる必要がある。
- 欠点: サブセット化のたびに BASE の全部の記録をたどる。
  HarfBuzz の sanitize も同じ量をたどり、BASE は小さい表なので、時間の増え方は小さいと見込むが、計測はしていない。
- 欠点: 版 1.1 の使わない ItemVariationStore の確かめは残るので、`BASE::sanitize` との一致はまだ部分的である。

## 参考文献

- [ADR 0022](0022-subsetting.md)：サブセット化。
- [ADR 0109](0109-subset-remaining-unsupported.md)：サブセット化の残りの未対応と `Malformed`。
- [ADR 0188](0188-reject-invalid-index-to-loc-format-in-subset.md)：fuzz の入力から決めた `Malformed` の先例。
- [ADR 0206](0206-fuzz-round-trip-checks.md)：`subset` の fuzz の対象の今の検査。
- HarfBuzz 15.1.0 の [src/hb-ot-layout-base-table.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-base-table.hh)、[src/hb-sanitize.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-sanitize.hh)、[src/hb-subset-table.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table.hh)。
- [OpenType の BASE 表](https://learn.microsoft.com/en-us/typography/opentype/spec/base)。
