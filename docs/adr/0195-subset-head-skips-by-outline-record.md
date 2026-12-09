# ADR 0195: サブセット化で、glyf が head を書くかを表の記録の有無で決める

Status: accepted-pending

## 文脈

[ADR 0022](0022-subsetting.md) は、サブセット化の出力について、`sofel-validate` の検証器が `Error` を報告しないことを求める（`0022:57`）。

[ADR 0190](0190-sofel-shape-remaining-options.md) の実装の PR #515 の CI で、`subset` の fuzz の対象が、この保証を破る入力を見つけた（CI の実行 48234786143、artifact `fuzz-artifacts-subset` の `crash-5a9c5dd471176f916089573d795f8ff07827eee3`）。
入力のファイルは 1663 バイトで、先頭の 6 バイトは fuzz の対象が読む設定、残りがフォントである（`fuzz/src/lib.rs:1527`）。
PR #515 がコードで変えたのは `sofel-cli` だけで、fuzz の対象は `sofel-cli` に依らない。
同じ入力は、PR #515 を入れる前の main（`4674484d`）でも同じ検査で落ちた。

検証器が出力に報告したのは、loca の `Truncated { needed: 180, available: 90 }` の `Error` である。
出力の loca は短い形（2 バイトの項目が 45 個）で書かれ、出力の head の `indexToLocFormat` は長い形を表す 1 である。
この ADR は、この食い違いを無くす。

## 調査した事項

調べたのは main の `4674484d` である。
振る舞いは、fuzz のクレートの使い捨ての example で、入力を `check_subset` と同じ設定でサブセット化し、入力と出力の表を読んで確かめた。

- 入力のフォントの表の記録は次のとおりである。
  - glyf の記録はあり（オフセット 18252、長さ 1497759744）、範囲はファイルの外を指す。
    `Font::table` は、この表に `None` を返す（`crates/sofel-font/src/lib.rs:742-744` が `Sfnt::table` を呼び、`crates/sofel-read/src/sfnt.rs:136-138` が記録の範囲がファイルの外なら `None` を返す）。
    `Sfnt::record` は、この記録を返す（`sfnt.rs:130-132`）。
  - GLYF の記録もあり（オフセット 2597、長さ 174016272）、範囲はファイルの外を指す。
  - loca の記録は無い。
  - head の記録の最初のものは、オフセット 0、長さ 71 で、`indexToLocFormat` は 1 である。
- fuzz の設定は、flags 0x1、グリフ 0 から 43、Unicode 0x20 から 0x5B（6 バイト目の値は 59 で、`add_range(0x20, 0x20 + 59)` は両端を含む。`fuzz/src/lib.rs:1545`、`crates/sofel-subset/src/set.rs:68-70`）、PDF の表なしである。
- 出力の表は glyf（1 バイト）、head（54 バイト）、loca（90 バイト）、maxp（32 バイト）で、maxp の `numGlyphs` は 44、head の `indexToLocFormat` は 1 だった。
- サブセット化は、入力の表の記録のタグを集め、捨てない表をタグの数値の順（`BTreeSet`）に処理する（`crates/sofel-subset/src/tables/mod.rs:92-97`）。
  依存（`dependencies_satisfied`、`mod.rs:100-112`）のある表は遅らせるが、glyf と head には依存が無い。
  そのため、glyf（0x676C7966）は head（0x68656164）より前に処理される。
- `NoSubsetTables` にある表は、表ごとの処理の前に元の表をそのまま写す（`mod.rs:208-211`）。
- glyf の処理は、`indexToLocFormat` か `glyphDataFormat` が 1 を超えるとき（`glyf.rs:508-511`）と、「GLYF と LOCA がどちらも読めて空でない」ことと「呼ばれたタグが GLYF である」ことが食い違うとき（`glyf.rs:503-507`）に、何も書かずに戻る。
- それ以外では、glyf の処理は、記録のタグで呼ばれ（`mod.rs:221`）、glyf のバイト列が読めないときもグリフを空として glyf と loca を書く。
  このとき、書いた loca の形を `indexToLocFormat` に入れた head を出力の表に入れる（`crates/sofel-subset/src/tables/glyf.rs:544-598`）。
- head の処理は、glyf か GLYF が「ある」ときに何もしない（`mod.rs:275-279`）。
  この「ある」は `font.table(t).is_some() && !self.should_drop(t)`（`mod.rs:276`）で、記録の範囲がファイルの外なら偽になる。
  偽のときは、関数 `head` が元の head の先頭 54 バイトを写し、glyf の処理が書いた head を上書きする（`mod.rs:280-286`、出力の表は `BTreeMap<Tag, Vec<u8>>` である（`mod.rs:51`））。
  この入力では、元の値 1 が出力に残り、短い形の loca と食い違った。
- HarfBuzz の `_subset_table` は、head の処理で、glyf か GLYF が `_is_table_present` のときに head を飛ばす（`harfbuzz/src/hb-subset.cc:328-340`、版は 15.1.0、コミットは `3df40d9b`）。
  `_is_table_present` は、ファイルから作ったフェイスでは、表の目録にタグがあるかだけを見て、表の中身を読まない（`hb-subset.cc:196-216`。目録の無いフェイスでは表が空でないかを見る（`:199-204`））。
- `mod.rs:276` の `font.table(t).is_some()` を `font.sfnt().record(t).is_some()` に変えると、この入力で `check_subset` は落ちなかった（使い捨ての変更で確かめ、元に戻した）。

## 実装すること

- head の処理が、glyf か GLYF が head を書くかを決めるとき、入力にその表の記録があるかで決める（`font.sfnt().record(t).is_some()`）。
  表を捨てるかどうか（`should_drop`）の条件は今のままとする。
  これで、表を処理する一覧（記録のタグ）と、head を飛ばす条件が、同じ入力の見方になる。
  ただし、glyf の処理が何も書かずに戻るときは、今と同じく、出力に head が無い（[ADR 0188](0188-reject-invalid-index-to-loc-format-in-subset.md) の境界の表の、値 2 の行と同じ）。
- この fuzz の入力を、回帰テストの入力にする。
  先頭の 6 バイトを除いたフォントを `crates/sofel-subset/tests/fuzz-inputs/` に置き、同じディレクトリの README に出どころ（CI の実行と artifact の名前）と、先頭の 6 バイトの値を書く。
  CI の artifact は保持の期限で消えるので、リポジトリに置くこのファイルを入力の記録とする。
- [docs/specifications/subsetting.md](../specifications/subsetting.md) の `Plan::execute` の項（`subsetting.md:37`）の「glyf も GLYF も無いか、それを捨てるとき」を、表の記録の有無で決めることがわかる文にし、この ADR へのリンクを付ける。

## 実装しないこと

- 範囲がファイルの外を指す glyf や GLYF を `Malformed` にすること。
  今の glyf の処理は、読めない glyf のグリフを空として扱う。
  この扱いを変えるなら、別の ADR で決める。
- head のほかの経路（`NoSubsetTables`、[ADR 0188](0188-reject-invalid-index-to-loc-format-in-subset.md) の `indexToLocFormat` の確かめ）を変えること。
- ほかの表の処理で、表が「ある」かを `font.table` で決めている箇所（`crates/sofel-subset/src/plan.rs:362` など）を変えること。
  この ADR の入力で食い違いを起こしたのは head の処理だけである。

## 不変条件

この節の「前提 P」は、glyf、GLYF、loca、LOCA、head、maxp のどれも `NoSubsetTables` に無く、サブセット化が出力を返したことをいう。

- `I1`: 前提 P のもとで、入力に glyf か GLYF の記録があってその表を捨てず、出力に head があるとき、その head は glyf の処理が書いたものであり、その `indexToLocFormat` は同じ処理が書いた loca（GLYF の処理なら LOCA）の形（短い形なら 0、長い形なら 1）と一致する。
- `I2`: 前提 P のもとで、glyf と GLYF のそれぞれが、入力に記録が無いか捨てるものであるとき、出力の head は関数 `head` が写したものである。
- `I3`: 前提 P のもとで、出力に head と loca と maxp があれば、loca の長さは、出力の maxp の `numGlyphs` に 1 を足した数に、head の `indexToLocFormat` が表す項目の大きさ（0 なら 2、1 なら 4）を掛けた値である。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| PR #515 の CI の入力（glyf の記録の範囲がファイルの外） | 出力の head の `indexToLocFormat` が出力の loca の形と一致し、検証器の `Error` が無い | I1, I3 |
| glyf のある普通のフォント | 出力が今と同じバイト列 | I1, I3 |
| glyf の記録のオフセットがファイルの終わりを越え、長さが 0 | 出力の head が glyf の処理の書いたもの | I1, I3 |
| glyf の記録が無く、GLYF の記録だけがあり、その範囲がファイルの外 | 出力に head が無い（GLYF の処理が `glyf.rs:503-507` で戻り、head の処理も飛ぶ） | I1 |
| glyf の記録の範囲がファイルの外で、glyf を `DropTables` に入れる | 出力の head が関数 `head` の写したもの | I2 |
| glyf の無い CFF のフォント | 出力が今と同じバイト列 | I2 |

## 受けいれ条件

- `A1`: 不変条件の I1 から I3 のテストが通る。
- `A2`: `sofel-subset` の既存のテストと、HarfBuzz とのサブセット化の適合テストが、期待失敗を足さずに通る。
- `A3`: `fuzz (subset)` が、この入力で落ちない。

## テスト設計

- PR #515 の入力（`crash-5a9c5dd4…`、1663 バイト）は、先頭の 6 バイトを除いたフォントを `crates/sofel-subset/tests/fuzz-inputs/adr0195-fuzz-glyf-record-outside-file.bin` に置く。
  テストは、fuzz の設定（flags 0x1、グリフ 0 から 43、Unicode 0x20 から 0x5B、どちらも両端を含む）と同じ `Input` でサブセット化し、出力の head の `indexToLocFormat` と loca の長さを確かめ、検証器にもかけて `Error` が無いことを確かめる。
- glyf の記録の範囲がファイルの外を指すフォントと、glyf の記録のオフセットがファイルの終わりを越え長さが 0 のフォントと、GLYF の記録だけを持つフォントは、テストのデータにある TrueType のフォントの表の記録を書き換えて作る。
- `DropTables` の行は、`SetKind::DropTables` に glyf を足した `Input` で確かめる。
- 「今と同じバイト列」の行は、既存の HarfBuzz の参照出力との比較のテストで確かめる。
- テストは `crates/sofel-subset/tests/` の統合テストに置き、名前は `adr0195_i<番号>_…` の形とする。
- 調査した事項の入力と出力の値（表の記録、出力の表の長さ）は、使い捨ての example で確かめたもので、そのコマンドは残っていない。
  実装では、置いた入力からテストでこれらの値を確かめ直す。
- I1 のテストを先に書き、失敗することを確かめてから実装する。

## トレードオフ

- HarfBuzz と同じく、表の記録の有無で決める。
  表を処理する一覧も記録のタグから作るので、head が `NoSubsetTables` に無ければ、glyf の処理が走るときは head の処理が飛ぶ。
- GLYF の記録だけがあり、その範囲がファイルの外を指すフォントでは、今は関数 `head` が head を写すが、変えた後は出力に head が無くなる。
  head の無い出力に検証器は head の `Error` を出さず（`crates/sofel-read/src/validate.rs:130-132`）、HarfBuzz の飛ばす条件（`hb-subset.cc:334-336`）とも同じ形になるので、この ADR はこの変化を受けいれる。
- 読めない glyf を `Malformed` にする方法もある。
  その方法でも、この入力の食い違いは無くなる。
  ただし、glyf の処理の振る舞いを変えるので、この ADR では採らない（HarfBuzz がこの入力で出力を返すかは確かめていない）。
- この入力では、読めない glyf のグリフが空になった出力を返す。
  グリフの形は黙って消えるが、検証器の `Error` は出ない。

## 参考文献

- [ADR 0022](0022-subsetting.md)：サブセット化。
- [ADR 0188](0188-reject-invalid-index-to-loc-format-in-subset.md)：出力の head の `indexToLocFormat` の確かめ。
- [ADR 0190](0190-sofel-shape-remaining-options.md)：この入力を見つけた PR #515 の ADR。
- HarfBuzz の `src/hb-subset.cc`（15.1.0）。
