# ADR 0218: 表の記録が 16 個以上で昇順でない目録のフォントを、差分 fuzz は比べない

Status: accepted-pending

## 文脈

[ADR 0205](0205-differential-fuzz-against-harfbuzz.md) の差分 fuzz（`fuzz-hb/`）は、HarfBuzz 15.1.0 と結果の違う入力を、サブセット化で 16 個、シェーピングで 5 個見つけた。
21 個とも、検証器（`sofel_read::validate::sfnt`）が `Severity::Error`（以下 `Error`）を報告しないフォントである。

この ADR では、次の語を使う。

- **表の目録**：sfnt の先頭の 12 バイトの頭と、それに続く `numTables` 個の 16 バイトの記録。
  **記録の番号**は、目録の中での記録の位置（0 から数える）である。
  以下、n は `numTables` を指す。
- **線形の引き**：記録を番号の順に調べ、タグの等しい最初の記録を返す引き方。
  sofel の `Sfnt::record` はこの引き方である。
- **二分の引き**：記録を並べ替えずに、HarfBuzz の `hb_bsearch_impl` と同じ手順で調べる引き方。
  `lo = 0`、`hi = n − 1` から始め、`mid = (lo + hi) / 2`（符号なしの除算）の記録のタグ（big-endian の `u32`）と比べる。
  引くタグが小さければ `hi = mid − 1`、大きければ `lo = mid + 1`、等しければ `mid` を返し、`lo > hi` になれば見つからないとする。
- **食い違うタグ**：目録にあるタグ t のうち、HarfBuzz の引き方（n < 16 なら線形の引き、n ≥ 16 なら二分の引き）が、線形の引きの返す番号を返さないもの（見つからないか、別の記録を返すもの）。
- **昇順でない目録**：1 以上のある番号 i で、記録 i のタグが記録 i − 1 のタグ以下である目録。
  同じタグが隣り合う目録も含む。
- **目録の Warning**：検証器が表のタグ `sfnt` で報告する `records_not_sorted` と `duplicate_table` の診断。

違いの原因は一つである。
HarfBuzz は、記録が 16 個未満なら線形の引きで、16 個以上なら二分の引きで表を引く。
sofel は、記録の数によらず線形に引く（[ADR 0007](0007-sfnt-read-foundation.md)）。
そのため、食い違うタグがあると、HarfBuzz は表を見つけないか別の記録を読み、sofel は最初の記録を読む。
サブセット化では HarfBuzz だけが失敗し、シェーピングではグリフや送り幅が違う。

sofel の側の振る舞いは、今の仕様のとおりである。
[ADR 0007](0007-sfnt-read-foundation.md) は、表の記録が昇順でないことを、読み取りの結果に影響しない `Warning` と定めた（[0007-sfnt-read-foundation.md#L75-L77](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/docs/adr/0007-sfnt-read-foundation.md#L75-L77)）。
sofel は線形に引くので、昇順でない目録でも、記録の並びによらず同じ表を読む。
並びによって読む表が変わるのは HarfBuzz のほうで、しかも記録が 16 個未満か以上かで振る舞いが変わる。

持ち主には、二つの案を示した。
一つめの案は、二分の引きを写して食い違うタグを求め、検証器の新しい `Warning` の種類 `table_lookup_differs_from_binary_search` として報告し、差分 fuzz はその診断のあるフォントを比べない、というものである。
二つめの案は、検証器を変えず、記録が 16 個以上で今の `records_not_sorted` か `duplicate_table` が出るフォントを、差分 fuzz が比べない、というものである。
持ち主は、2026-12-14 に次のとおり決めた。

> HarfBuzzが壊れているのでsofelのいまの仕様でいく

この ADR は、この決定を「持ち主の決定」と呼び、二つめの案を採る。
16 個を境に表が消える振る舞いは HarfBuzz の欠陥として扱い、sofel の検証器にも読み方にも HarfBuzz の手順を持ち込まない。
持ち主は、この振る舞いを HarfBuzz に報告する（この ADR を書いた時点では未報告）。

ただし、検証器を変えなければ、21 個の入力は差分 fuzz の比べから外れない。
差分 fuzz は `Error` の無いフォントをすべて比べるからである（[fuzz-hb/src/lib.rs#L130-L141](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/fuzz-hb/src/lib.rs#L130-L141)）。
[ADR 0205](0205-differential-fuzz-against-harfbuzz.md) は、認めた違いの新しい条件を「理由とともに足し、HarfBuzz に合わせる直しか、違いを認める ADR で決める」と定める（[0205-differential-fuzz-against-harfbuzz.md#L116](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/docs/adr/0205-differential-fuzz-against-harfbuzz.md#L116)）。
この ADR は、その「違いを認める ADR」である。

この ADR は、次の二つを決める。

- 検証器、`Sfnt::record`、`records_not_sorted` と `duplicate_table` を変えない。
  検証器の出力は、どの入力でも今と同じである。
- 差分 fuzz の `compare_subset` と `compare_shape` は、元のフォントの目録が、記録が 16 個以上で昇順でないとき、HarfBuzz を呼ぶ前に `Ok(Compared::Skipped)` を返す。
  この条件を、認めた違い `Allowed::UnsortedTableDirectory`（理由の名前は `warning:unsorted_table_directory`）とする。

## 調査した事項

sofel はコミット `540ecde6a0fd3589bcf5994236ada90f2ff15f76`（main）とブランチ `claude/project-thread-25ne6m` のコミット `2c3b38c89c81ae236bf26d88f73ace1513c6cb5a` で、HarfBuzz は 15.1.0（コミット `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`）で、FreeType はコミット `37515cf56ba3349656049edbed89ffc6f6466f2d`（どちらも `testdata.lock` の値）で読んだ。
動かしたのは、手元にビルドした `fuzz-hb` の `diff_subset` と `diff_shape`、`sofel-validate`、`sh fuzz-hb/build-c.sh` がビルドした HarfBuzz の静的ライブラリにリンクした小さな C のプログラム、二分の引きを Python で写した使い捨ての道具である。
Python の道具は HarfBuzz の手順を読んで書いたもので、HarfBuzz のコードを呼んではいない。

### HarfBuzz の表の引き方

`OpenTypeOffsetTable::find_table_index` は、記録が 16 個未満なら `lfind`（線形の引き）、16 個以上なら `bfind` で引く（[hb-open-file.hh#L100-L111](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-open-file.hh#L100-L111)）。
注釈は、並んでいない記録を持つ小さなフォントを許すために `lfind` を使うと書き、HarfBuzz の issue 3065 を挙げる。
`bfind` が呼ぶ `hb_bsearch_impl` の手順は、文脈の節の「二分の引き」の定義のとおりである（[hb-algs.hh#L1404-L1436](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-algs.hh#L1404-L1436)）。
件数には頭の `numTables` を使い、`searchRange`、`entrySelector`、`rangeShift` は使わない（[hb-open-type.hh#L1108-L1142](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-open-type.hh#L1108-L1142)）。

見つからない表は、空の表になる。
`get_table_by_tag` は、見つからなければ範囲の外の番号の記録、つまり空の記録を返す（[hb-open-file.hh#L112-L117](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-open-file.hh#L112-L117)）。
サブセット化は、目録のタグを番号の順に列べて処理する表を決める（[hb-subset.cc#L445-L459](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset.cc#L445-L459)）。
そのため、目録にあるが二分の引きで見つからない表は空の blob になり、`_hb_subset_table` が「sanitize failed on source table」として失敗させる（[hb-subset-table.hh#L139-L151](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table.hh#L139-L151)）。
シェーピングでは、cmap が見つからなければどの文字もグリフ 0 になる（次の「最小の再現」で動かした）。

### sofel と FreeType の表の引き方

`Sfnt::record` は線形の引きで、注釈は「some fonts do not sort them」と書く（[sfnt.rs#L128-L133](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/sfnt.rs#L128-L133)、[ADR 0007](0007-sfnt-read-foundation.md)）。
FreeType も記録の数によらず線形に引く。
`tt_face_load_font_dir` はファイルの外を指す記録と同じタグの二つめ以降の記録を捨て、`tt_face_lookup_table` は残りを番号の順に調べて長さが 0 でない最初の記録を返す（[ttload.c#L424-L507](https://github.com/freetype/freetype/blob/37515cf56ba3349656049edbed89ffc6f6466f2d/src/sfnt/ttload.c#L424-L507)、[ttload.c#L56-L102](https://github.com/freetype/freetype/blob/37515cf56ba3349656049edbed89ffc6f6466f2d/src/sfnt/ttload.c#L56-L102)）。
そのため、FreeType は、ファイルの外の記録と長さ 0 の記録を除けば sofel と同じ表を読む（コードを読んでの理解で、動かしてはいない）。

### 今の検証器

`validate::directory` は、記録ごとに一つ前の記録のタグと比べ、等しければ `DuplicateTable`、小さければ `RecordsNotSorted` を、その記録の位置（`12 + 16 × 番号`）に表のタグ `sfnt`（`validate::DIRECTORY`）で報告する（[validate.rs#L43-L74](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/validate.rs#L43-L74)）。
二つの重大度は `Warning` である（[diag.rs#L903-L904](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/diag.rs#L903-L904)）。
比べる相手は一つ前の記録だけなので、離れた同じタグは `DuplicateTable` にならない。
ブランチのコミット `2c3b38c8` でも、この関数は main と同じである（`git diff` で確かめた）。

`RecordsNotSorted` は、目録のほかに、name、cmap、COLR、CBLC、SVG の検証器も、それぞれの表のタグで報告する（`crates/sofel-read/src/` を grep で確かめた）。
たとえば、後で挙げる入力 03e6615f のフォントでは、`sofel-validate` が目録の二つの `records_not_sorted` のほかに、`name+0x36` にも `records_not_sorted` を報告する。
そのため、目録の並びを診断から判じるときは、表のタグが `sfnt` の診断だけを見る必要がある。

### fuzz が見つけた 21 個の入力

`fuzz-hb/artifacts/` の 21 個は、どれも記録が 16 個以上で、食い違うタグがあった（二分の引きの道具で求めた）。
ほかの `diff_subset` と `diff_shape` の入力（合わせて 59 個）には、食い違うタグは無かった。
記録の数は 16 個から 22 個で、食い違うタグは `GLYF`、`cmap`、`head`、`maxp` など、21 個で 1 個から 8 個である。
ブランチ `claude/project-thread-25ne6m` の手元のビルドの `diff_subset` と `diff_shape` に 21 個を一つずつ渡すと、21 個とも今も落ちた。
サブセット化の 16 個はどれも「sofel gives N bytes, HarfBuzz fails」で落ちる。

テストに使う 3 個は次のとおりである。
「目録の Warning」の列は `sofel-validate` の報告で、括弧の中は記録の番号とオフセットである。

| 入力（`crash-` の後の 8 文字） | 対象 | 記録の数 | 食い違うタグ（線形の引きの番号、二分の引きの番号） | 目録の Warning |
| --- | --- | --- | --- | --- |
| efeaead6 | `diff_subset` | 18 | `savg`（9、なし）、`GLYF`（17、なし） | `records_not_sorted`（10、172）、`records_not_sorted`（17、284） |
| 515bc412 | `diff_subset` | 17 | `HVAR`（4、なし）。`GPOS` を番号 3 と 5 に持つ | `records_not_sorted`（5、92） |
| 03e6615f | `diff_shape` | 18 | `avar`（4、なし）、`cmap`（5、なし）。`cmap` を番号 5 と 9 に持つ | `records_not_sorted`（4、76）、`records_not_sorted`（9、156） |

515bc412 の二つの `GPOS` は隣り合わないので、`duplicate_table` は出ない。
3 個とも、`sofel-validate` は `Error` を報告しない。

記録をタグで安定に並べ替えた（オフセットは変えない）フォントを `diff_subset` にかけると、同じタグの無い 14 個では HarfBuzz が成功した。
そのうち 4 個（74d921e1、7dac87af、c88b8216、da9960fe）は gvar と head で出力が違ったが、これは別の原因で、調べていない。

### 最小の再現

最小の再現は、head、hhea、hmtx、maxp、cmap（U+0041 をグリフ 1 に、U+0042 をグリフ 2 に対応づける format 4）と、4 バイトの仮の表 `x000` から `x010` の 11 個を持つ 464 バイトのフォントである。
記録は、cmap を最後（番号 15）に置き、ほかをタグの昇順に並べる。
チェックサムと `searchRange` などの値は 0 である。
持ち主が HarfBuzz に報告するために用意した `table-records-16.ttf` は、このフォントとバイト単位で同じである（`cmp` で確かめた）。
次の base64 は、それを `diff_shape` に渡す 470 バイトの入力（フォントの長さの 2 バイト、1 バイトの 0、フォント、テキスト `AB`、0）である。

```text
AdAAAAEAAAAQAAAAAAAAaGVhZAAAAAAAAAEMAAAANmhoZWEAAAAAAAABRAAAACRobXR4AAAAAAAAAWgAAAAIbWF4cAAAAAAAAAFwAAAABngwMDAAAAAAAAABeAAAAAR4MDAxAAAAAAAAAXwAAAAEeDAwMgAAAAAAAAGAAAAABHgwMDMAAAAAAAABhAAAAAR4MDA0AAAAAAAAAYgAAAAEeDAwNQAAAAAAAAGMAAAABHgwMDYAAAAAAAABkAAAAAR4MDA3AAAAAAAAAZQAAAAEeDAwOAAAAAAAAAGYAAAABHgwMDkAAAAAAAABnAAAAAR4MDEwAAAAAAAAAaAAAAAEY21hcAAAAAAAAAGkAAAALAABAAAAAQAAAAAAAF8PPPUAAAgAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAACAACAAAAAAAAAAEAAAMg/zgAAASwAAAAAASwAAEAAAAAAAAAAAAAAAAAAAABBLAAAAAAAAAAAFAAAAMAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAQADAAEAAAAMAAQAIAAAAAQABAABAAAAQv//AAAAQf///8AAAQAAAABBQgA=
```

この入力（記録 16 個）で、手元のビルドの `diff_shape` は「sofel glyph 1, HarfBuzz glyph 0」の違いで落ちる。
仮の表を一つ除いた記録 15 個のフォント（`table-records-15.ttf`、444 バイト）で同じ形の入力を作ると、`diff_shape` は落ちない。
仮の表を一つ足した記録 17 個のフォントでも、同じ違いで落ちる。

HarfBuzz を直に呼んでも、同じ境目が出る。
`sh fuzz-hb/build-c.sh` がビルドした HarfBuzz 15.1.0 の静的ライブラリに、`AB` をシェーピングして cmap の blob の長さを出す C のプログラムをリンクして動かすと、次の結果になった。

```text
table-records-15.ttf: glyphs 1 2; cmap blob length 44; table count 15
table-records-16.ttf: glyphs 0 0; cmap blob length 0; table count 16
```

`sofel-validate` は、15 個のフォントには番号 14（オフセット `0xec`）に、16 個のフォントには番号 15（オフセット `0xfc`）に `records_not_sorted` を報告し、どちらにも `Error` を報告しない。

### 食い違うタグと昇順でない目録の関係

食い違うタグのある目録は、記録が 16 個以上で、昇順でない目録である（推論）。
16 個未満なら HarfBuzz も線形に引くので、食い違うタグは無い。
16 個以上の目録が昇順でない目録に当たらなければ、タグは番号の順に狭義の昇順に並び、同じタグは無い。
その並びでは、二分の引きは目録にあるどのタグも唯一の記録の番号で見つけ、それは線形の引きの番号と同じである。
道具でも、記録が 15 個から 17 個でタグを 2 種から選んだ目録の全通りと、記録が 16 個から 20 個でタグを 7 種から選んだ 20 万通りの目録を作り、食い違うタグのある目録がどれも昇順でない目録であることを確かめた。

昇順でない目録には、検証器が必ず目録の Warning を報告する（`validate::directory` のコードを読んでの理解）。
定義の番号 i ごとに、`validate::directory` は記録 i を記録 i − 1 と比べ、タグが等しければ `duplicate_table` を、小さければ `records_not_sorted` を報告するからである。
逆に、目録の Warning を報告するのは、その番号 i があるときだけである。
したがって、「記録が 16 個以上で、目録の Warning がある」ことと、「記録が 16 個以上で、昇順でない目録である」ことは同じであり、食い違うタグのある目録はどれもこの条件に当たる。
二つの種類の一方だけでは足りない。
昇順の 16 個で番号 8 と 9 が同じタグなら、`duplicate_table` だけが出て、二分の引きは番号 9 を返し、そのタグが食い違う（道具で確かめた）。

逆向きは成り立たない。
記録が 16 個以上でタグがすべて違う目録では、食い違うタグが無いことと、昇順に並ぶことは同じである。
二分の引きは番号の上の二分木をたどるので、どのタグも見つかるなら、木の通りがけの順、つまり番号の順で昇順になるからである。
道具で、16 個の昇順の並びから二つの記録を入れ替えた 120 通りを調べると、どれにも食い違うタグがあった。
しかし、同じタグがあると、昇順でない目録でも食い違うタグが無いことがある。
道具で調べた例は次のとおりである（HarfBuzz では動かしていない）。

- 昇順の 15 個の後ろに番号 7 と同じタグを置いた 16 個では、`records_not_sorted`（番号 15）が出るが、二分の引きは番号 7 を返し、食い違うタグは無い。
- 昇順の 16 個で番号 7 と 8 が同じタグなら、`duplicate_table`（番号 8）が出るが、二分の引きは番号 7 を返し、食い違うタグは無い。

fuzz の入力にも、この形のものが一つある。
`diff_shape` の入力 e6c0e8b9 は記録が 18 個で、`cmap` を番号 5 と 9 に持ち、`records_not_sorted`（番号 9）が出るが、二分の引きは番号 5 の `cmap` を返し、食い違うタグは無い。
この入力は、ブランチの手元のビルドの `diff_shape` では落ちない（ほかの原因で落ちた入力が、後の直しで落ちなくなったものと考えられるが、原因は調べていない）。

`target/testdata` と `fuzz-hb/seeds` にある sfnt のファイル（目録が読めるもの 4346 個）のうち、この条件に当たるのは 262 個で、どれも HarfBuzz の `test/fuzzing` のファイルか差分 fuzz の種であり、262 個とも食い違うタグがあった（道具で、各ファイルの先頭の 16384 バイトだけを読んで数えた）。
このうち、`fuzz-hb/tests/adr0205.rs` が読む HarfBuzz の `test/api/fonts` のフォントは一つも無い。
HarfBuzz の `test/` の下の `.ttf` と `.otf`（コレクションを除く 2020 個）にも、この条件に当たるものは無かった。

### 差分 fuzz の今の認めた違い

ブランチ `claude/project-thread-25ne6m` では、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md)、[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md)、[ADR 0224](0224-report-null-ligature-offsets-as-a-warning.md) の実装により、`fuzz-hb/src/lib.rs` の `Allowed` が四つの値を持つ（このコードはまだ main に無いので、コミットの URL ではなく名前で書く）。

- `VarstoreEncodingOrder`（`upstream:varstore-encoding-order`）：二つの出力の違う表で決まる。サブセット化だけに効く。
- `WarnedVariationReference`（`warning:warned_variation_reference`）：[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) が足した七つの `Warning` の種類のどれかが元のフォントにある。
- `GvarGlyphCountBelowNumGlyphs`（`warning:gvar_glyph_count_below_num_glyphs`）と `NullLigatureOffset`（`warning:null_ligature_offset`）：同じ名前の `Warning` の種類が元のフォントにある。

元のフォントの診断で決まる三つは、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) が足した関数 `allowed_source_difference(source: &Font<'_>) -> Option<Allowed>` が求める。
この関数は元のフォントを `validate::sfnt` にかけて `Warning` の種類を集め、`GvarGlyphCountBelowNumGlyphs`、`NullLigatureOffset`、`WarnedVariationReference` の順に調べて、最初に当たったものを返す。
集めるのは種類だけで、表のタグは見ない。

三つの認めた違いは、効く場所が違う。
[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md) と [ADR 0224](0224-report-null-ligature-offsets-as-a-warning.md) の二つは、`compare_subset` の中で、`valid_font` の後、`sofel_subset::subset` と `hb_subset` を呼ぶ前に `Ok(Compared::Skipped)` を返させる。
[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) の一つは、比べて違ったときだけ効き、`compare_subset_results` と `compare_shape_results` が `Err(Mismatch)` の代わりに `Ok(Compared::Skipped)` を返す。
`compare_shape` は、`valid_font` の後すぐに `hb_shape` を呼び、HarfBuzz を呼ぶ前に比べをやめる条件を持たない（main の [fuzz-hb/src/lib.rs#L376-L384](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/fuzz-hb/src/lib.rs#L376-L384) と同じ形で、最後に呼ぶ関数が `compare_shape_results` に変わった）。

理由の名前の `warning:` の後ろは、[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md) と [ADR 0224](0224-report-null-ligature-offsets-as-a-warning.md) では検証器の種類の識別子だが、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) では七つの種類をまとめた名前 `warned_variation_reference` である。
[docs/specifications/verification.md](../specifications/verification.md) は、`warning:` の後ろに「その種類の識別子を続ける」と書き（96 行）、まとめた名前の場合を書いていない。

## 実装すること

### 差分 fuzz の認めた違い

- `fuzz-hb/src/lib.rs` の `Allowed` に `UnsortedTableDirectory` を足す。
  注釈には、理由の名前 `warning:unsorted_table_directory` と、「元のフォントの表の目録が、記録が 16 個以上で、表のタグ `sfnt` の `records_not_sorted` か `duplicate_table` を持つ。HarfBuzz は 16 個以上の記録を二分探索で引くので、sofel の線形の引きと違う表を読みうる。サブセット化もシェーピングも比べない（root ADR 0218）」という理由を書く。
- 理由の名前は `warning:unsorted_table_directory` とする。
  条件は二つの種類と記録の数にまたがるので、一つの種類の識別子では言い表せない。
  `warning:records_not_sorted` は、`duplicate_table` だけが出る目録（番号 8 と 9 が同じタグの例）を名前から落とし、name や cmap の同じ種類と区別できない。
  [ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) の `warning:warned_variation_reference` が、いくつかの種類をまとめた名前を `warning:` の後ろに置く先例である。
  `unsorted` は、文脈の節の「昇順でない目録」（同じタグが隣り合う目録を含む）を指す。

### `allowed_source_difference`

- `validate::sfnt` の報告から、種類と合わせて表のタグも見る。
- `source.sfnt().num_tables()` が 16 以上で、表のタグが `validate::DIRECTORY`（`sfnt`）で種類が `Kind::RecordsNotSorted` か `Kind::DuplicateTable` の診断が一つでもあれば、`Some(Allowed::UnsortedTableDirectory)` を返す。
- この確かめを、今の三つの確かめ（`GvarGlyphCountBelowNumGlyphs`、`NullLigatureOffset`、`WarnedVariationReference`）より先に置く。
  この ADR の条件は、サブセット化とシェーピングの両方を HarfBuzz を呼ぶ前にやめさせ、ほかの三つより比べから外す範囲が広い。
  後に置くと、[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md) か [ADR 0224](0224-report-null-ligature-offsets-as-a-warning.md) の Warning も持つフォントではその値が返り、`compare_shape` が HarfBuzz を呼んで、目録の違いで落ちる。
- 関数の注釈の、確かめの順の説明を直す。

### `compare_subset` と `compare_shape`

- `compare_subset` は、今の `matches!(allowed_source_difference(&font), Some(Allowed::GvarGlyphCountBelowNumGlyphs | Allowed::NullLigatureOffset))` の型に `Allowed::UnsortedTableDirectory` を足す。
  比べをやめる場所は今と同じく、`valid_font` の後、`sofel_subset::subset` と `hb_subset` を呼ぶ前である。
- `compare_shape` は、`valid_font` の後、`hb_shape` を呼ぶ前に、`allowed_source_difference(&font)` が `Some(Allowed::UnsortedTableDirectory)` なら `Ok(Compared::Skipped)` を返す。
  ほかの値では今のとおり `hb_shape` を呼び、`compare_shape_results` に渡す。
- 二つとも HarfBuzz を呼ぶ前にやめるのは、この条件のフォントでは HarfBuzz の結果が sofel の読む表と違う表から出ていることがあり、結果が一致しても同じ表を比べたことにならないからである。
- `compare_subset_results` と `compare_shape_results` は変えない。
- 冒頭の注釈（比べないフォントの説明）に、この認めた違いを足す。

### 仕様書

- [docs/specifications/verification.md](../specifications/verification.md) の認めた違いの段落（88 行から 94 行）で、「次の四つである」を「次の五つである」に直し、五つめの項目を足す。
  項目は「`warning:unsorted_table_directory`：元のフォントの表の目録の記録が 16 個以上で、検証器が表のタグ `sfnt` に `records_not_sorted` か `duplicate_table` を報告すれば、サブセット化もシェーピングも、HarfBuzz を呼ぶ前に比べをやめる。HarfBuzz は記録が 16 個以上の目録を二分探索で引き、sofel は線形に引くので、昇順でない目録では違う表を読みうるからである。」とし、この ADR へのリンクを付ける。
- 同じファイルの 96 行の「後ろにその種類の識別子を続ける」を、「後ろにその種類の識別子か、いくつかの種類にまたがる条件の名前を続ける」に直す。
- [docs/specifications/fonts.md](../specifications/fonts.md) の検証器の項は変えない。

### テストの入力

- 差分 fuzz の 3 個の入力から作ったフォントを `crates/sofel-read/tests/fuzz-inputs/` に置き、同じディレクトリの README.md に記録を書く（テスト設計を参照）。
  `fuzz-hb/tests/` には入力のディレクトリが無く、[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md) と [ADR 0224](0224-report-null-ligature-offsets-as-a-warning.md) の入力も、`fuzz-hb/tests/` から `crates/sofel-read/tests/fuzz-inputs/` を読む。
  この ADR の入力も、検証器の目録の Warning を確かめるテスト（不変条件 I1）と差分 fuzz のテストの両方が使うので、同じ場所に置く。

## 実装しないこと

- 検証器を変えること。
  新しい種類を足すこと、`records_not_sorted` と `duplicate_table` の条件、重大度、オフセットを変えること（離れた同じタグを `duplicate_table` にすることを含む）、目録の並びを `Error` にすることを含む。
- `Sfnt::record` を二分の引きに変えること。
- 二分の引きを `fuzz-hb/` の中で写し、食い違うタグのあるフォントだけを比べから外すこと（トレードオフを参照）。
- 記録が 16 個未満の目録を比べから外すこと（HarfBuzz も線形に引く）。
- この条件のフォントのうち、食い違うタグに関わらない表を差分 fuzz で比べること。
- この条件のフォントを、sofel のサブセット化やシェーピングが拒むこと。
- HarfBuzz への報告と、HarfBuzz が直した後にこの認めた違いを外すこと。
  外すのは、直った HarfBuzz に `testdata.lock` を上げるときの別の ADR で扱う。
- FreeType が捨てる記録（ファイルの外を指す記録、長さ 0 の記録）での、sofel と FreeType の違い。
- cmap のエンコーディングの記録の並び。
  HarfBuzz の `cmap::find_subtable` も二分探索で引くので、同じ形の違いがありうる（未確認）。
- 並べ替えた 4 個の入力の gvar と head の出力の違い（別に調べる）。

## 不変条件

この節の「条件」は、n ≥ 16 で、`validate::sfnt` が目録の Warning を一つ以上報告すること（調査した事項により、n ≥ 16 で昇順でない目録であることと同じ）を指す。
「前の実装」はこの ADR を実装する前の sofel を、「比べの関数」は `compare_subset` と `compare_shape` を指す。
I2 から I5 の入力は、`Font::new` で開けて検証器が `Error` を報告しないフォントとする。
表の目録を読めない（`Sfnt::new` が誤りを返す）入力は範囲の外とする。

- I1: どの入力でも、`validate::sfnt` が報告する診断の列（表のタグ、オフセット、重大度、種類）は、前の実装と等しい。
- I2: 条件が成り立つフォントでは、`allowed_source_difference` は `Some(Allowed::UnsortedTableDirectory)` を返す。
- I3: 条件が成り立たないフォントでは、`allowed_source_difference` の値は前の実装と等しい。
- I4: 条件が成り立つフォントでは、比べの関数は、要求や文字列によらず `Ok(Compared::Skipped)` を返す。
- I5: 条件が成り立たないフォントでは、比べの関数の結果は前の実装と等しい。
- I6: 目録に食い違うタグがあれば、その目録は n ≥ 16 で、`validate::directory` はその目録に目録の Warning を一つ以上報告する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 記録 0 個の目録 | 条件なし、比べの関数の結果は前の実装と同じ | I3, I5, I6 |
| 記録 1 個の目録 | 条件なし、比べの関数の結果は前の実装と同じ | I3, I5, I6 |
| 記録 15 個、cmap を最後に置く（`table-records-15.ttf`） | `records_not_sorted`（番号 14）はあるが条件なし、食い違うタグなし、`compare_shape` は `AB` で `Compared::Same` | I3, I5, I6 |
| 記録 16 個、タグがすべて違い昇順 | 目録の Warning なし、条件なし、食い違うタグなし、結果は前の実装と同じ | I3, I5, I6 |
| 記録 16 個、目録は昇順でタグがすべて違い、name の記録が昇順でない | `name` の `records_not_sorted` はあるが条件なし、結果は前の実装と同じ | I3, I5 |
| 記録 16 個、cmap を最後に置く（最小の再現、`table-records-16.ttf`） | 条件あり（`records_not_sorted`、番号 15）、`Error` なし、`compare_shape` は `AB` で `Compared::Skipped`（前の実装では `Err`） | I2, I4, I6 |
| 記録 17 個、cmap を最後に置く | 条件あり、`compare_shape` は `AB` で `Compared::Skipped` | I2, I4, I6 |
| 記録 16 個、昇順の 15 個の後ろに番号 7 と同じタグを置く | 条件あり（`records_not_sorted`、番号 15）、食い違うタグは無いが比べの関数は `Compared::Skipped` | I2, I4 |
| 記録 16 個、昇順で番号 7 と 8 が同じタグ | 条件あり（`duplicate_table`、番号 8）、食い違うタグは無いが比べの関数は `Compared::Skipped` | I2, I4 |
| 記録 16 個、昇順で番号 8 と 9 が同じタグ | 条件あり（`duplicate_table` だけ、番号 9）、そのタグが食い違う、比べの関数は `Compared::Skipped` | I2, I4, I6 |
| 記録 16 個、昇順から二つの記録を入れ替える（120 通り） | どれも食い違うタグがあり、条件あり | I6 |
| fuzz の入力 efeaead6 のフォント | 目録の Warning は `records_not_sorted`（オフセット 172 と 284）、`Error` なし、`compare_subset` は元の要求で `Compared::Skipped` | I1, I2, I4, I6 |
| fuzz の入力 515bc412 のフォント | 目録の Warning は `records_not_sorted`（オフセット 92）だけ、`compare_subset` は元の要求で `Compared::Skipped` | I1, I2, I4, I6 |
| fuzz の入力 03e6615f のフォント | 目録の Warning は `records_not_sorted`（オフセット 76 と 156）、`compare_shape` は元の文字列で `Compared::Skipped` | I1, I2, I4, I6 |
| [ADR 0205](0205-differential-fuzz-against-harfbuzz.md) のテストのフォント | 条件なし、比べの関数の結果は `fuzz-hb/tests/adr0205.rs` の期待と同じ | I3, I5 |
| [ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md)、[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md)、[ADR 0224](0224-report-null-ligature-offsets-as-a-warning.md) のテストのフォント | 条件なし、`allowed_source_difference` と比べの関数の結果はそれぞれのテストの期待と同じ | I3, I5 |

同じタグの行の二分の引きの結果は道具で確かめたもので、HarfBuzz では動かしていない。
`Compared::Skipped` の期待は実装の後の振る舞いで、まだ確かめていない。

## 受けいれ条件

- A1: 不変条件 I1 から I6 のテストが通る。
- A2: `sofel-read` の既存のテスト（`tests/validate.rs` の `directory_diagnostics` など）と、`fuzz-hb/tests/` の既存のテスト（`adr0205.rs`、`adr0220.rs` から `adr0224.rs`）が、期待を変えずに通る。
- A3: 実装のプルリクエストは `crates/sofel-read/src/` を変えない。
  `git diff --stat origin/main...HEAD -- crates/sofel-read/src` の出力が空であることを、プルリクエストに書く。
  検証器が変わらないので、適合テストの期待も変えない。
- A4: 21 個の入力と e6c0e8b9 を、実装した `diff_subset` と `diff_shape` に一つずつ渡し、どれも落ちないことを確かめ、コマンドと結果を実装のプルリクエストに書く。
  `fuzz-hb/artifacts/` はコミットしないので、手元に無いときは `crates/sofel-read/tests/fuzz-inputs/` の 3 個（先頭の設定を足し戻したもの）と最小の再現で確かめる。

## テスト設計

- 差分 fuzz のテストは `fuzz-hb/tests/adr0218.rs` に置き、`fuzz-hb/tests/adr0205.rs` と同じ条件（`sh fuzz-hb/build-c.sh` の後に `cargo +"$(cat fuzz/nightly.txt)" test --manifest-path fuzz-hb/Cargo.toml`）で動かす。
  I2 から I6 をここで確かめる。
- 検証器のテストは `crates/sofel-read/tests/adr0218.rs` に置き、I1 を確かめる。
- テストの名前は `adr0218_i<番号>_<内容>` とする（I1 から I6 は、たとえば `adr0218_i2_i4_unsorted_directory_skips_both_comparisons`）。
- 表の目録は、テストの中でバイト列として組み立てる（`build_sfnt` は記録を並べ替え、同じタグを拒むので使わない）。
  最小の再現は、「最小の再現」の節の構成を、仮の表の数を引数にして組み立てる。
  同じタグの行は、仮の表のタグを重ねて作る。
- I1 は、検証器の実装が変わらないことを A3 で確かめ、テストでは 3 個の fuzz の入力について、`validate::sfnt` の目録の Warning の列（境界の表の値）と、`Error` が無いことを固定する。
- I3 と I5 は、境界の表の条件の無い行と、[ADR 0205](0205-differential-fuzz-against-harfbuzz.md)、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md)、[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md)、[ADR 0224](0224-report-null-ligature-offsets-as-a-warning.md) の既存のテストが期待を変えずに通ることで確かめる。
- I6 は、HarfBuzz の `find_table_index`（n < 16 なら線形の引き、16 以上なら二分の引き）と線形の引きを、テストの中に文脈の節の定義のとおりに書いて確かめる。
  境界の表の各行に加えて、記録が 15 個から 17 個でタグを 2 種から選んだ目録の全通り（17 個で 131072 通り）と、記録が 16 個から 20 個の昇順の目録から二つの記録を入れ替えた全通りについて、食い違うタグがあれば n ≥ 16 で、`validate::directory` が目録の Warning を報告することを確かめる。
  記録はどれも長さ 0 でファイルの中を指すものとし、`Sfnt::new` で開けるようにする。
- I2 と I4 のテストを先に書き、失敗することを確かめてから実装する。
- fuzz の入力は、`fuzz-hb/artifacts/` の入力から先頭の設定を除いた次の 3 個とする。
  - `adr0218-diff-subset-glyf-last.bin`：`diff_subset` の `crash-efeaead6ba35d290dfe881d3c274ee9c07a8d334`（8237 バイト）から、先頭の 6 バイト `00 00 00 00 7f 5f` を除いた 8231 バイト。
  - `adr0218-diff-subset-duplicate-gpos.bin`：`diff_subset` の `crash-515bc4123a4b0e447d1d371ee39733267793f73c`（5162 バイト）から、同じ 6 バイトを除いた 5156 バイト。
  - `adr0218-diff-shape-cmap-missed.bin`：`diff_shape` の `crash-03e6615f60872c6c12fcb3430d1bc533a77d4fcd`（10432 バイト）から、先頭の 3 バイト `1e dc 00` とフォントの後ろのテキストと残り（2529 バイト）を除いた 7900 バイト。
- `fuzz-hb/tests/adr0218.rs` は、`diff_subset` の 2 個を元の 6 バイトの設定で `SubsetRequest::parse` に、`diff_shape` の 1 個を元の入力のテキストで `compare_shape` に渡す。
  テキストは、元の入力のフォントの後ろから最初の 0 のバイトまでを、テストの中にバイト列で書く。
- README.md は今の項目と同じ書き方で、ファイルごとに元の入力の名前と大きさ、除いたバイト、記録の数、食い違うタグ、目録の Warning、使うテストを書く。

## トレードオフ

利点は次のとおりである。

- 検証器、`Sfnt::record`、`sofel-validate --json` の出力（[ADR 0008](0008-validate-command-and-freetype-comparison.md) の出力の約束）が変わらない。
  HarfBuzz の二分探索の手順も、16 という HarfBuzz の境目も、sofel の検証器に入らない。
- 変更は `fuzz-hb/` と仕様書だけで済み、条件は今ある二つの種類と記録の数から決まる。
- 食い違うタグのある目録は、どれも条件に当たる（I6）。
  21 個の入力はすべて比べから外れる。
- sofel の読み方と、FreeType との一致を変えない。

欠点は次のとおりである。

- 条件は、食い違うタグのある目録より広い。
  昇順の 15 個の後ろに番号 7 と同じタグを置いた 16 個や、昇順で番号 7 と 8 が同じタグの 16 個のように、HarfBuzz と sofel が同じ表を読むフォントまで比べない。
  fuzz の入力では e6c0e8b9 がこれに当たり、ブランチの手元のビルドでは比べても落ちないのに比べなくなる。
  `target/testdata` と `fuzz-hb/seeds` で条件に当たる 262 個はどれも食い違うタグを持つので、そこでの損失は無いが、fuzz が作る入力の中での割合は数えていない。
- 条件に当たるフォントでは、目録と関係の無い表の違いも見つけられなくなる。
  どの読み手も読まない知らないタグ（fuzz が作った `eaeh` など）だけが食い違うフォントも比べない。
- 検証器の利用者は、記録が 16 個以上で昇順でない目録が HarfBuzz で表を欠きうることを、`records_not_sorted` と `duplicate_table` から自分で判じるしかない。
  持ち主の決定により、sofel はこれを HarfBuzz の欠陥として扱い、検証器では伝えない。
- `compare_shape` は、`valid_font` に加えて `allowed_source_difference` でも `validate::sfnt` を走らせるので、入力ごとに検証器を二度走らせる。
  fuzz の速さへの影響は計測していない。
- 理由の名前 `unsorted_table_directory` は検証器の種類の識別子ではなく、仕様書の `warning:` の説明を広げる必要がある。

選ばなかった案は次のとおりである。

- **検証器に `table_lookup_differs_from_binary_search` を足す（前の下書き）**：条件が食い違うタグのある目録にちょうど合い、検証器の利用者にも HarfBuzz で表を欠きうることが伝わる。
  しかし、持ち主は、HarfBuzz の振る舞いを欠陥とし、sofel の今の仕様を保つと決めた。
  この案は HarfBuzz の二分探索の手順と 16 の境目を sofel の検証器と `--json` の出力の約束に入れ、HarfBuzz が直ったときにも診断が残る。
  記録ごとに二分の引きを行う確かめは、確保をしないと最悪で n(n − 1)/2 回のタグの比べになる、という費用もあった。
- **検証器を変えず、`fuzz-hb/` の中で二分の引きを写す**：条件が食い違うタグのある目録にちょうど合い、e6c0e8b9 のような入力も比べ続けられる。
  しかし、HarfBuzz の手順を写したコードを `fuzz-hb/` で保ち続けることになり、HarfBuzz が直ればそのコードは要らなくなる。
  調べた入力で、この ADR の条件より比べを多く残せるのは e6c0e8b9 の一つだけで、写す手間に見合わない。
- **比べて違ったときだけ比べない（[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) の形）**：結果が一致すれば `Compared::Same` を数えられる。
  しかし、この条件のフォントでは HarfBuzz の結果が sofel と違う表から出ていることがあり、一致しても同じ表を比べたことにならない。
- **`records_not_sorted` だけを条件にする**：名前は種類の識別子に合う。
  しかし、昇順で番号 8 と 9 が同じタグの目録のように、`duplicate_table` だけが出て食い違うタグのある目録を取りこぼす。
- **記録の数を見ず、昇順でない目録をすべて比べない**：確かめはさらに簡単になる。
  しかし、HarfBuzz が線形に引く 15 個以下の目録まで比べなくなる。
- **食い違うタグを `Error` にする、`Sfnt::record` を 16 個以上で二分の引きにする**：どちらも sofel の今の仕様を変え、持ち主の決定に反する。
  `Error` にすれば今まで検証器を通っていたフォントを拒み、二分の引きにすれば FreeType と合わせる読み取り（輪郭、ヒンティング、メトリクス）と経路が分かれ、並んでいない 16 個以上の目録で今は読めている表も読めなくなる。

## 参考文献

- [ADR 0007](0007-sfnt-read-foundation.md)、[ADR 0008](0008-validate-command-and-freetype-comparison.md)、[ADR 0205](0205-differential-fuzz-against-harfbuzz.md)、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md)、[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md)、[ADR 0224](0224-report-null-ligature-offsets-as-a-warning.md)。
- HarfBuzz 15.1.0 と FreeType のソース（調査した事項の節のリンク）。
- HarfBuzz の issue 3065（並んでいない記録を持つ小さなフォント）：https://github.com/harfbuzz/harfbuzz/issues/3065
- [OpenType の表の目録](https://learn.microsoft.com/en-us/typography/opentype/spec/otff#table-directory)。
