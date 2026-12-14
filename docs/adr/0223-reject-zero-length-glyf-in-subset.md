# ADR 0223: サブセット化で、長さ 0 の glyf と GLYF を Malformed にする

Status: accepted-pending

## 文脈

[ADR 0205](0205-differential-fuzz-against-harfbuzz.md) の差分の fuzz（`fuzz-hb/` の `diff_subset`）が、sofel は出力を返し、HarfBuzz は失敗する入力を 3 個見つけた。
入力は `crash-7392c2e8df0fc1ba91957f75d26e01eabefdbd09`、`crash-7ae746d7d604e0ae7c776717e2245ed501272b4e`、`crash-f90bf7f85640b00c4e6f7241f70943d225179a25` である。
3 個とも、glyf の表の記録の長さが 0 で、loca の要素がすべて 0 である。

この ADR の「検証器」は `sofel_read::validate::sfnt` を、「`Error`」はその診断のうち `Severity::Error` のものを指す。
「長さ 0 の glyf」は、表の目録に glyf の記録があり、`Sfnt::table` がその記録について長さ 0 のバイト列を返す表を指す。
GLYF についても同じく「長さ 0 の GLYF」と呼ぶ。
記録の範囲がファイルの外にあって `Sfnt::table` が `None` を返す表は、長さ 0 の glyf に含めない。

loca の要素がすべて 0 なら、長さ 0 の glyf は、すべてのグリフが空のフォントとして内部で矛盾しない。
どのグリフの範囲も長さ 0 で、glyf のバイトを一つも指さないからである。
OpenType の仕様は、glyf の長さに下限を定めていない。
検証器もこのフォントに `Error` を報告しない。

HarfBuzz 15.1.0 は、長さ 0 の表を空の blob として受け取り、sanitize の失敗と同じく扱って、サブセット化を失敗させる。
sofel は、長さ 0 の glyf をそのまま受け、空のグリフだけを持つ出力を返す。
検証器が `Error` を報告しないので、差分の fuzz はこの入力を飛ばさず、食い違いとして報告する。

[ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) は、HarfBuzz の sanitize が拒む head を、glyf の処理で `Malformed { tag: head }` とした。
この ADR は同じ考えで、長さ 0 の glyf と GLYF のサブセット化は `SubsetError::Malformed { tag }`（`tag` は glyf か GLYF）を返すと決める。
長さ 0 の表一般への広げ方は「調査した事項」で比べ、glyf と GLYF に限ると決める。

## 調査した事項

sofel のコードは origin/main のコミット `540ecde6a0fd3589bcf5994236ada90f2ff15f76` で読み、この節のリンクはこのコミットを指す。
HarfBuzz は 15.1.0（`testdata.lock` のコミット `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`）で読んだ。
動かしたのは、ビルド済みの `fuzz-hb/target/x86_64-unknown-linux-gnu/release/diff_subset`、`target/debug/sofel-validate`、`target/debug/sofel-subset` と、HarfBuzz の `hb_subset_or_fail` を `HB_DEBUG_SUBSET` 付きで呼ぶ使い捨ての小さなプログラムである。

### 再現

`crash-7392c2e8…` は 322 バイトで、先頭の 6 バイトは `00 00 00 00 7f 5f` である。
`diff_subset` はこれを flags 0、全軸の固定なし、グリフ 0 から 127、Unicode U+0020 から U+007F として読む。
残りの 316 バイトのフォントは、cmap、glyf、head、hhea、hmtx、loca、maxp の 7 個の表を持つ。
glyf の記録はオフセット 176、長さ 0 で、head と同じオフセットを指す。
maxp のグリフの数は 2、head の `indexToLocFormat` は 0 で、loca は 6 バイトの 3 個の 0 である。

フォントの Base64（先頭の 6 バイトを除いた 316 バイト）は次のとおりである。

```text
AAEAAAAHAEAAAgAwY21hcAAMAHMAAAB8AAAANGdseWYAAAAAAAAAsAAAAABoZWFkCnwWAQAAALAAAAA2aGhlYQ/hB1YAAADoAAAAJGhtdHgE5AAtAAABDAAAAAhsb2NhAAAAAAAAARQAAAAGbWF4cAAWATAAAAEcAAAAIAAAAAIAAAADAAAAFAADAAEAAAAUAAQAIAAAAAQABAABAAAAIP//AAAAIP///+EAAQAAAAAAAQAAAAYAAJT6eFxfDzz1AAsIAAAAAADQj2fMAAAAANCPZ8z7UvvHDucFpQAAAAgAAgAAAAAAAAABAAAFpfvHAAAO4vtS/KoO5wABAAAAAAAAAAAAAAAAAAAAAgK0AC0CMAAAAAAAAAAAAAAAAQAAAAIAvAALAHEABgABAAAAAQAAAAAAAAAAAAIAAQ==
```

| 入力 | 検証器 | sofel | HarfBuzz |
| --- | --- | --- | --- |
| `crash-7392c2e8…`（glyf の長さ 0） | 診断なし | 320 バイトの出力（glyf は 1 バイト）。出力に検証器の診断なし | 失敗（「OT::glyf::subset sanitize failed on source table.」） |
| 同じフォントで glyf の記録の長さだけを 1 にしたもの | 診断なし | 出力を返す | 出力を返す。`diff_subset` は食い違いを報告しない |
| `crash-7ae746d7…`（1462 バイト、glyf の長さ 0、loca は 2 個の 0） | `Error` なし | 1440 バイトの出力 | 失敗 |
| `crash-f90bf7f8…`（1554 バイト、glyf の長さ 0、loca は 3 個の 0） | `Error` なし | 1492 バイトの出力 | 失敗 |

3 個の入力の `diff_subset` の報告（「sofel gives N bytes, HarfBuzz fails」）、glyf と loca の記録、検証器が `Error` を報告しないことは、この ADR を書くときに動かして確かめた。

### HarfBuzz が失敗する仕組み

HarfBuzz の顔は、表の記録の範囲を `hb_blob_create_sub_blob` で切り出す（[hb-face.cc#L196-L198](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-face.cc#L196-L198)）。
`hb_blob_create_sub_blob` は、長さが 0 なら空の blob（`hb_blob_get_empty ()`、データは null）を返す（[hb-blob.cc#L175-L176](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-blob.cc#L175-L176)、[hb-blob.cc#L226-L229](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-blob.cc#L226-L229)）。
`_hb_subset_table` は、元の表の blob のデータが null なら、「sanitize failed on source table」と記録して `false` を返す（[hb-subset-table.hh#L137-L151](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table.hh#L137-L151)）。
`hb_subset_plan_execute_or_fail` は、一つの表の失敗でサブセット化の全体を失敗させる（[hb-subset.cc#L494-L495](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset.cc#L494-L495)）。
glyf と GLYF は、どちらも `_hb_subset_table` を通る（[hb-subset-table-other.cc#L17](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table-other.cc#L17)、[#L26](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table-other.cc#L26)）。
この失敗は、`glyf::subset` の中身（head を足す処理など）より前に起きる。

GLYF を使うかどうかの判断（`GLYF` と `LOCA` の両方の長さが 0 でないこと、[OT/glyf/glyf.hh#L227-L229](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf.hh#L227-L229)）は、`_hb_subset_table` の後で行われる。
そのため、GLYF と LOCA を使うフォントの長さ 0 の glyf も、glyf を使うフォントの長さ 0 の GLYF も、HarfBuzz では失敗になるはずである。
この二つは、コードを読んでの期待で、動かしていない。

### sofel が出力を返す仕組み

`subset_table` は、glyf と GLYF を `glyf::subset` に渡し、元の表のバイト列は渡さない（[tables/mod.rs#L221](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/mod.rs#L221)）。
`glyf::subset` は、GLYF と LOCA の両方が空でないときに GLYF を使うと決め、処理する表のタグがその判断と合わなければ `Ok(false)` を返して何も書かない（[glyf.rs#L501-L513](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/glyf.rs#L501-L513)）。
その後、[ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) の head の確かめを行う（[glyf.rs#L518-L523](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/glyf.rs#L518-L523)）。
長さ 0 の glyf を拒む確かめは、どこにも無い。
長さ 0 の GLYF は、GLYF を使わない判断になり、GLYF の処理は `Ok(false)` を返して、HarfBuzz の失敗と違って成功する。

### 長さ 0 の表一般への広げ方

HarfBuzz の規則は、`_hb_subset_table` を通るすべての表で同じである。
通る表は、glyf と GLYF のほか、hdmx、name、hmtx、HMTX、vmtx、VMTX、maxp、MAXP、cmap、DMAP、OS/2、post、GDEF、GSUB、GPOS、BASE、MATH、CFF、CFF2、VORG、HVAR、VVAR、gvar、GVAR、VARC、COLR、CPAL、CBLC、sbix と、軸の位置を決めたときの fvar、avar、cvar、MVAR、STAT、glyf の無いときの head である（[hb-subset-table-other.cc#L17-L40](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table-other.cc#L17-L40)、[hb-subset-table-layout.cc#L14-L18](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table-layout.cc#L14-L18)、[hb-subset-table-cff.cc#L33-L35](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table-cff.cc#L33-L35)、[hb-subset-table-color.cc#L13-L17](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table-color.cc#L13-L17)、[hb-subset-table-var.cc#L18-L55](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table-var.cc#L18-L55)、[hb-subset.cc#L328-L345](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset.cc#L328-L345)）。

広げたときに変わる入力を確かめるため、HarfBuzz の `test/api/fonts/Roboto-Regular.abc.ttf` の表を一つずつ長さ 0 にしたフォント（無い表は長さ 0 の記録を足した）を作り、検証器、HarfBuzz（グリフ 0 から 127、Unicode U+0020 から U+00FF）、sofel にかけた。

| 長さ 0 にした表 | 検証器 | HarfBuzz | sofel |
| --- | --- | --- | --- |
| glyf | `Error`（loca が glyf の外を指す） | 失敗 | 調べていない |
| cmap、hmtx、maxp、name、post、OS/2、GDEF、GSUB、GPOS、BASE、MATH、VORG、CPAL、COLR、sbix、CBLC、HVAR、VVAR、gvar、head、CFF、CFF2、VARC | `Error`（`Truncated`） | 失敗 | 調べた CFF、CFF2、VARC、VVAR は誤りを返す。ほかは調べていない |
| hdmx、DMAP | 診断なし | 失敗 | `Malformed`（hdmx、DMAP）。`diff_subset` は食い違いを報告しない |
| fvar、avar、MVAR、STAT | `Error`（`Truncated`） | 出力を返す（軸の位置を決めていないので、元のまま写す経路） | 出力を返す |
| cvar、cvt、fpgm、prep、kern | 診断なし | 出力を返す | 出力を返す（cvt、fpgm、kern は `diff_subset` でも食い違いなし） |

glyf と GLYF のほかの表は、長さ 0 なら、検証器が `Error` を報告して差分の fuzz が飛ばすか、sofel が既に `Malformed` を返す。
広げても、検証器が `Error` を報告しないフォントで振る舞いが変わる表は、今の観察の範囲では無い。
一方で、sofel の `subset_table` の分岐は HarfBuzz の分岐と一対一ではない。
head は glyf があれば glyf の処理が書き、fvar、avar、cvar、MVAR、STAT は軸の位置によって元のまま写す経路と処理する経路に分かれ、cvt は cvar で書き換える経路を持つ（[tables/mod.rs#L247-L308](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/mod.rs#L247-L308)）。
一般の規則を正しく置くには、これらの経路ごとに HarfBuzz の分岐と突き合わせ、軸の位置を決めた入力でも確かめる必要がある。
得るものが差分の fuzz の上で無いのに対して、確かめる経路が多いので、この ADR は glyf と GLYF に限る。

## 実装すること

- `crates/sofel-subset/src/tables/glyf.rs` の `subset` は、最初に、処理する表のタグ（glyf か GLYF）の元の表が長さ 0 の glyf（または長さ 0 の GLYF）かを確かめる。
  そうなら、`SubsetError::Malformed { tag }`（`tag` は処理する表のタグ）を返す。
  この確かめは、GLYF を使うかどうかの判断（`extended`）と [ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) の head の確かめより前に行う。
  HarfBuzz でも、`_hb_subset_table` の失敗は `glyf::subset` の中身より前に起きるからである。
- 長さが 1 以上の glyf と GLYF の処理は変えない。
- 仕様書の [docs/specifications/subsetting.md](../specifications/subsetting.md) の `Plan::execute` の項（37 行）に、長さ 0 の glyf と GLYF を `Malformed` とすることと、HarfBuzz も長さ 0 の表を sanitize の失敗と同じく扱って失敗することを書き、この ADR へのリンクを付ける。
- fuzz の入力から作ったフォントを、回帰テストの入力として `crates/sofel-subset/tests/fuzz-inputs/` に置き、同じディレクトリの README.md に記録を足す（テスト設計を参照）。

## 実装しないこと

- glyf と GLYF のほかの、`_hb_subset_table` を通る表に、長さ 0 の確かめを広げること。
  理由は「長さ 0 の表一般への広げ方」の節のとおりである。
- 長さ 0 の glyf を、検証器の `Error` にすること。
  仕様は長さ 0 の glyf を禁じておらず、すべてのグリフが空のフォントとして読み取りは定まるので、`Error` の定義（ビューを作れない、または読み取りの結果が仕様の意図と異なる）に合わない。
- glyf を `NoSubsetTables` に入れて元のまま写す経路と、glyf を `DropTables` に入れる経路を変えること。
  `NoSubsetTables` の経路での HarfBuzz の振る舞い（空の blob を `add_table` に渡したとき）は調べていない。
- 記録の範囲がファイルの外にある glyf と GLYF の扱いを変えること（[ADR 0195](0195-subset-head-skips-by-outline-record.md) の範囲）。
- 長さ 0 の LOCA と、GLYF を使うかどうかの判断を変えること。

## 不変条件

I1 から I3 は、glyf か GLYF の記録があり、その表を `DropTables` にも `NoSubsetTables` にも入れない入力について述べる。

- I1: 処理する glyf（または GLYF）が長さ 0 なら、ほかの表の処理が先に誤りを返さないかぎり、結果は `Err(SubsetError::Malformed { tag })` で、`tag` はその表のタグである。
- I2: 処理する glyf（または GLYF）の長さが 1 以上なら、結果（出力のバイト列か誤り）は、この ADR の前の実装の結果と等しい。
- I3: 長さ 0 の glyf と、[ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) の head の確かめを通らない head を両方持つ入力では、結果は `Malformed { tag: glyf }` である。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `crash-7392c2e8…` のフォント（glyf の長さ 0、loca は 3 個の 0） | `Malformed { tag: glyf }` | I1 |
| `crash-7ae746d7…` と `crash-f90bf7f8…` のフォント | `Malformed { tag: glyf }` | I1 |
| 同じフォントで glyf の長さを 1 にしたもの（一つ多い） | 今と同じ出力。HarfBuzz の出力と等しい | I2 |
| 同じフォントで glyf の長さを 2 にしたもの | 今と同じ出力 | I2 |
| glyf の長さ 0 で、loca が 0 でない要素を持つ | `Malformed { tag: glyf }`（検証器も `Error`） | I1 |
| glyf の長さ 0 で、head の `magicNumber` が壊れている | `Malformed { tag: glyf }` | I3 |
| GLYF と LOCA を使うフォントで、glyf の長さ 0 | `Malformed { tag: glyf }` | I1 |
| glyf を使うフォントで、GLYF の長さ 0 | `Malformed { tag: GLYF }` | I1 |
| glyf の長さ 0 を `DropTables` に入れる | 今と同じ（出力に glyf が無い） | （範囲の外） |
| glyf の長さ 0 を `NoSubsetTables` に入れる | 今と同じ（元のまま写す） | （範囲の外） |
| 長さ 0 の hdmx | 今と同じ `Malformed { tag: hdmx }` | （範囲の外） |

最初の 3 行の今の振る舞いと HarfBuzz の振る舞いは、調査で動かして確かめた。
ほかの行は、コードを読んでの期待である。
実装のテストを書くときに、HarfBuzz の行は `hb-dump --subset` でも確かめる。

## 受けいれ条件

- A1: 不変条件 I1 から I3 のテストが通る。
- A2: `sofel-subset` の既存のテストと、HarfBuzz とのサブセット化の適合テストが、期待失敗を足さずに通る。
  テストデータ（`target/testdata`）に長さ 0 の glyf か GLYF を持つフォントがあるかは、実装のときに数え、結果を実装のプルリクエストに書く。
- A3: 3 個の入力を `diff_subset` にかけると、食い違いを報告しない。
  3 個の入力を `subset` の fuzz の対象（`fuzz/`）にかけて落ちない。

## テスト設計

- テストは `crates/sofel-subset/tests/adr0223.rs` に置き、名前は `adr0223_i<番号>_<内容>` とする（たとえば `adr0223_i1_zero_length_glyf_is_malformed`、`adr0223_i1_zero_length_glyf_wide_is_malformed`、`adr0223_i2_one_byte_glyf_keeps_output`、`adr0223_i3_zero_length_glyf_comes_before_head_check`）。
- fuzz の入力は、`crash-7392c2e8…` から先頭の 6 バイトを除いた 316 バイトのフォントを、`crates/sofel-subset/tests/fuzz-inputs/adr0223-fuzz-zero-length-glyf.bin` に置く。
  テストは、6 バイトから fuzz の対象と同じ要求（flags 0、グリフ 0 から 127、U+0020 から U+007F）を作る。
  README.md には、元の入力の名前、先頭の 6 バイト（`00 00 00 00 7f 5f`）、glyf の記録の長さが 0 で loca の要素がすべて 0 であること、HarfBuzz 15.1.0 が長さ 0 の表で失敗することを書く。
  Base64 は「再現」の節にあり、1 KB に満たないので、README.md にも写してよい。
- I2 の行のフォントは、テストの中で、このファイルの glyf の記録の長さの欄を書き換えて作る。
  I2 は、出力のバイト列を実装の前の出力（実装の前に記録したバイト列）と比べる。
  長さ 1 の行は HarfBuzz の出力とも等しかったので、`hb-dump --subset` の出力を期待にしてよい。
- GLYF の行と、GLYF と LOCA を使うフォントの行は、[ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) のテスト（`crates/sofel-subset/tests/adr0215.rs`）と同じく、表のバイト列を組んで `sofel_write::build_sfnt` で作る。
- I1 のテストを先に書き、失敗すること（今は出力を返すこと）を確かめてから実装する。
- A3 の `diff_subset` の確かめは、`fuzz-hb/tests/adr0223.rs` に、元の入力の全体（先頭の 6 バイトを含む）を `compare_subset` にかけて `Compared::Same` になるテストを置いて行う。

## トレードオフ

- 利点: 長さ 0 の glyf と GLYF で、sofel の結果が HarfBuzz と同じく失敗になる。
  差分の fuzz は、この形の入力を食い違いとして報告しなくなる。
- 利点: 確かめは `glyf::subset` の入口の一か所で、長さが 1 以上の glyf と GLYF の出力のバイト列は変わらない。
- 欠点: 今は成功しているサブセット化が、失敗に変わる。
  長さ 0 の glyf（または GLYF）と、要素がすべて 0 の loca を持つフォントは、仕様に反せず、検証器も `Error` を報告しない。
  このフォントに、sofel は今は空のグリフだけの出力を返し、この ADR の後は `Malformed` を返す。
  HarfBuzz の失敗に合わせるための変更で、このフォントのサブセットが欲しい呼び出し元は、glyf を `DropTables` に入れる必要がある。
- 欠点: 持ち主は 2026-12-14 のレビューで、検証器について「描画できるならerrorにせずwarning。既存フォントを壊したくないが、おかしいということは検証したい」という方針を決めた。
  この ADR は検証器を変えないので、この方針の文言には反しない（長さ 0 の glyf は今と同じく診断なしである）。
  ただし、今まで扱えたフォントのサブセット化を失敗に変えるので、「既存フォントを壊したくない」の趣旨とは食い違いうる。
  この食い違いを受けいれるかは、採択のときに持ち主が決める。
- 欠点: glyf と GLYF のほかの表には、長さ 0 についての HarfBuzz との一致を約束しない。
  今の観察では、ほかの表は検証器の `Error` か既存の `Malformed` で覆われているが、新しい表の処理を足すときには、改めて確かめる必要がある。
- 選ばなかった案: `_hb_subset_table` を通るすべての表に、長さ 0 の確かめを広げる案。
  「長さ 0 の表一般への広げ方」の節のとおり、差分の fuzz の上での得が無く、sofel の分岐を HarfBuzz の分岐と経路ごとに突き合わせる手間が大きい。
- 選ばなかった案: 長さ 0 の glyf を検証器の `Error` にする案。
  仕様に反しない表を `Error` とすることになり、`Error` の定義に合わない。
- 選ばなかった案: 許す違いとして、差分の fuzz の比べから外す案。
  今のサブセット化の結果を保てるが、HarfBuzz と同じ結果にするのが一つの確かめで済むので、違いを残さない。

## 参考文献

- [ADR 0022](0022-subsetting.md)：サブセット化と、壊れた表についての保証。
- [ADR 0195](0195-subset-head-skips-by-outline-record.md)：記録の範囲がファイルの外にある glyf の扱い。
- [ADR 0205](0205-differential-fuzz-against-harfbuzz.md)：HarfBuzz との差分の fuzz。
- [ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md)：HarfBuzz の sanitize が拒む head を glyf の処理で `Malformed` にした先例。
- HarfBuzz 15.1.0 の [src/hb-blob.cc](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-blob.cc)、[src/hb-subset-table.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table.hh)、[src/hb-subset.cc](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset.cc)、[src/OT/glyf/glyf.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf.hh)。
- [OpenType の glyf 表](https://learn.microsoft.com/en-us/typography/opentype/spec/glyf)。
