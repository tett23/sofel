# ADR 0215: サブセット化の glyf の処理で、HarfBuzz の sanitize を通らない head を Malformed にし、元のグリフから写した壊れを fuzz の検査で数えない

Status: superseded-pending [{"part":"実装すること（項目 3）","by":["docs/adr/0216-reject-broken-kept-glyphs-in-glyf-subset.md"],"kind":"replace"},{"part":"実装すること（仕様書の項目のうち、元のグリフの壊れを写すことと check_subset の検査を書く部分）","by":["docs/adr/0216-reject-broken-kept-glyphs-in-glyf-subset.md"],"kind":"replace"},{"part":"実装しないこと（壊れたグリフを持つフォントを Malformed にしないこと）","by":["docs/adr/0216-reject-broken-kept-glyphs-in-glyf-subset.md"],"kind":"replace"},{"part":"不変条件 I4","by":["docs/adr/0216-reject-broken-kept-glyphs-in-glyf-subset.md"],"kind":"replace"},{"part":"不変条件 I5","by":["docs/adr/0216-reject-broken-kept-glyphs-in-glyf-subset.md"],"kind":"replace"},{"part":"不変条件 I3（残すグリフが壊れた入力）","by":["docs/adr/0216-reject-broken-kept-glyphs-in-glyf-subset.md"],"kind":"replace"}]

## 文脈

`subset` の fuzz の対象（`fuzz/src/lib.rs` の `check_subset`）は、サブセット化が出力を返したとき、出力を検証器にかけ、元のフォントとバイト列の違う表に `Error` があれば落ちる（[fuzz/src/lib.rs#L1525-L1563](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/fuzz/src/lib.rs#L1525-L1563)）。
この ADR の「検証器」は `sofel_read::validate::sfnt` を、「`Error`」はその診断のうち `Severity::Error` のものを指す。

手元の fuzz の実行が、この検査で落ちる入力を 6 個見つけた。
5 個は、出力の glyf に `ComponentGlyphOutOfRange`（合成グリフの成分のグリフ番号が出力の `numGlyphs` 以上）を出す。
残りの 1 個（`crash-9fae70de…`）は、出力の glyf に `Truncated` を二つ出す。

二つの形は、原因の深さが違う。
`ComponentGlyphOutOfRange` の 5 個は、元のフォントの head の `magicNumber` が壊れている。
HarfBuzz 15.1.0 は、この head を sanitize で拒み、サブセット化そのものを失敗させる。
sofel は、glyf の処理が head を書く経路で head を確かめず、出力を返す。
ここまでは、HarfBuzz に合わせれば閉じる。

閉じないのは、その下の層である。
head が正しくても、元のグリフがもともと壊れていれば（範囲の外の成分、座標が loca の範囲に収まらない単純グリフ）、HarfBuzz と sofel はどちらもそのグリフをそのまま写し、出力は同じバイト列になる。
`Truncated` の 1 個は、この形である。
出力の glyf はグリフを捨てた分だけ元と違うバイト列になるので、元から写した `Error` も検査に数えられる。

[ADR 0022](0022-subsetting.md) は、壊れた表について、panic しないことと、検証器の通る出力か誤りを返すことを保証する（`0022:261`）。
この ADR は、前者の形を HarfBuzz と同じく `Malformed` にし、後者の形については、HarfBuzz と同じく写す振る舞いを保って、この保証から元のグリフの壊れを外すと決める。

## 調査した事項

sofel は origin/main のコミット `824bf62386d1f7fbd76bfb0a78243ab42c15e2c0` で読んだ。
`crates/sofel-subset/src/tables/glyf.rs` と `crates/sofel-subset/src/tables/mod.rs` は、今のブランチ `claude/project-thread-25ne6m` でも同じ内容である。
HarfBuzz は 15.1.0（`testdata.lock` のコミット `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`）で読み、`tools/hb-dump/build.sh` で作った `hb-dump --subset` で動かした。

### 再現

使い捨ての統合テストを `fuzz/tests/` に置き、入力の先頭 6 バイトを `check_subset` と同じく読んで、`sofel_subset::subset` と検証器を呼んだ。
6 個の入力はどれも 2138 バイトで、先頭 6 バイトは `00 00 00 01 01 10` である。
fuzz の対象はこれを、flags 0、全軸の固定なし、グリフ 1 から 2、`PDF_REQUIRED_TABLES` なし、U+0020 から U+0030 として読む。
残りの 2132 バイトのフォントは、4 グリフの Roboto に似たフォントを変異させたもので、短い loca（10 バイト）と 602 バイトの glyf を持つ。

| 入力 | 元の head の `magicNumber` | 元の head の `indexToLocFormat` | 出力の glyf の `Error` |
| --- | --- | --- | --- |
| `crash-474f526f…` | 0x0328100A | 0xFFFF（-1） | `ComponentGlyphOutOfRange { glyph: 1, component: 0, found: 23112 }` |
| `crash-9eefb924…` | 0x0328100A | 0xA9BB | `ComponentGlyphOutOfRange { glyph: 2, component: 0, found: 3081 }` |
| `crash-b3213280…` | 0x0328100A | 0xA9BB | `ComponentGlyphOutOfRange { glyph: 2, component: 0, found: 4370 }` |
| `crash-b604a6a5…` | 0x0328100A | 0xA9BB | `ComponentGlyphOutOfRange { glyph: 1, component: 0, found: 258 }` |
| `crash-da0e45a5…` | 0x5F206A61 | 0x4044 | `ComponentGlyphOutOfRange` を成分 0（found 10496）と成分 1（found 8）に二つ |
| `crash-9fae70de…` | 0x5F0F3CF5 | 0 | `Truncated { needed: 246, available: 244 }`（オフセット 244）と `Truncated { needed: 196, available: 190 }`（オフセット 434） |

どの入力でも、出力の maxp の `numGlyphs` は 3 である。
出力の glyf は、元の glyf と違うバイト列である（グリフ 3 を捨て、グリフ 0 を空にする）。

### `ComponentGlyphOutOfRange` の根本の原因

5 個の入力は、どれも head の `magicNumber` が 0x5F0F3CF5 でない。
sofel の `head_formats` は、HarfBuzz の head のビューに合わせ、head が sanitize を通らないとき `indexToLocFormat` と `glyphDataFormat` を 0 として返す（[glyf.rs#L40-L52](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/glyf.rs#L40-L52)）。
そのため glyf の処理は、loca を短い形で読む（[glyf.rs#L92-L103](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/glyf.rs#L92-L103)）。
短い loca で読んだグリフ 1 や 2 は、変異したバイト列で、`numberOfContours` が負の合成グリフに見える。
たとえば `crash-474f526f…` のグリフ 1 は glyf の先頭の 244 バイトで、`ff ff` で始まり、オフセット 10 の成分のグリフ番号は 0x5A48（23112）である。

閉包は、元の `numGlyphs`（4）以上の成分を残すグリフの集合に入れない。
HarfBuzz も、glyf の閉包の後に `_remove_invalid_gids` で同じ範囲を除く（[hb-subset-plan.cc#L538](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-plan.cc#L538)）。
`subset_glyph` は、新しい番号を持つ成分だけ番号を書き換え、持たない成分は元の番号のまま残す（[glyf.rs#L398-L411](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/glyf.rs#L398-L411)）。
HarfBuzz の `SubsetGlyph::serialize` も同じである（[SubsetGlyph.hh#L52-L57](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/SubsetGlyph.hh#L52-L57)）。
つまり、閉包が成分を落とすことも、成分の番号の付け替えが漏れることも、maxp の `numGlyphs` を直さないことも、原因ではない。
合成グリフは、元から範囲の外の成分を持っていて、それがそのまま写っている。

この元の壊れを、検証器は元のフォントでは見ない。
検証器は head の `indexToLocFormat` をそのまま読み、0 でも 1 でもないので head と loca に `InvalidIndexToLocFormat` を報告し、glyf のグリフを確かめない。
出力の head では、glyf の処理が `indexToLocFormat` を 0 に書き換えるので、検証器は出力の glyf を読めるようになり、写した成分を報告する。

sofel が HarfBuzz と分かれるのは、出力の head を作るところである。
glyf の処理は、元の head を写して 50 バイト目の `indexToLocFormat` だけを書き換え、版と `magicNumber` を確かめない（[glyf.rs#L565-L573](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/glyf.rs#L565-L573)）。
glyf の無い経路の関数 `head` は、同じ条件で `SubsetError::Malformed { tag: head }` を返す（[mod.rs#L404-L414](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/mod.rs#L404-L414)）。
glyf があるとき、head の処理は何もせず glyf の処理に任せる（[mod.rs#L275-L280](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/mod.rs#L275-L280)）。
そのため、同じ壊れた head が、glyf の無いフォントでは `Malformed` になり、glyf のあるフォントでは出力に写る。

HarfBuzz の glyf の処理は、グリフを書いた後に `_add_loca_and_head` を呼び、その失敗を `check_success` で直列化の誤りにする（[glyf.hh#L157-L167](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf.hh#L157-L167)）。
`_add_head_and_set_loca_version` は、sanitize した head の blob を `hb_blob_copy_writable_or_fail` で写し、写せなければ失敗する（[glyf-helpers.hh#L55-L63](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf-helpers.hh#L55-L63)）。
`head::sanitize` は、54 バイトが収まること、版の major が 1 であること、`magicNumber` が 0x5F0F3CF5 であることを確かめる（[hb-ot-head-table.hh#L104-L111](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-head-table.hh#L104-L111)）。
sanitize が拒んだ表は長さ 0 の blob になり、長さ 0 の blob の写しは空の blob なので、`hb_blob_copy_writable_or_fail` は null を返す（[hb-blob.cc#L75-L80](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-blob.cc#L75-L80)、[hb-blob.cc#L200-L212](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-blob.cc#L200-L212)）。
直列化が誤りになった表は、サブセット化全体を失敗させる（[hb-subset-table.hh#L172-L176](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table.hh#L172-L176)）。

実測も、この読みと合う。
5 個の入力のフォントを `hb-dump --subset --gids=1-2 --unicodes=20-30` にかけると、どれも「subsetting failed」で終了コード 1 を返す。
`magicNumber` だけを 0x5F0F3CF5 に直したフォントでは、5 個とも HarfBuzz は成功する。

### `indexToLocFormat` と `glyphDataFormat` の符号

`magicNumber` を直したフォントを調べる中で、もう一つの違いが見つかった。
HarfBuzz の head は、`indexToLocFormat` と `glyphDataFormat` を符号なしの `HBUINT16` として持つ（[hb-ot-head-table.hh#L196-L197](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-head-table.hh#L196-L197)）。
`has_valid_glyf_format` は、どちらかが 1 より大きければ glyf を出さない（[glyf.hh#L36-L40](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf.hh#L36-L40)、[glyf.hh#L103-L108](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf.hh#L103-L108)）。
sofel の `head_formats` は二つを `i16` で読み、`loc <= 1 && data_format <= 1` で比べる（[glyf.rs#L50-L51](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/glyf.rs#L50-L51)、[glyf.rs#L508-L511](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/glyf.rs#L508-L511)）。
0x8000 以上の値は負になって比べを通り、`indexToLocFormat` が 0 でないので、loca を長い形で読む。

次の二つのフォントで確かめた（後に述べる最小のフォントの head を書き換えたもの）。

| head | sofel | HarfBuzz |
| --- | --- | --- |
| `indexToLocFormat` 0xFFFF、`glyphDataFormat` 0 | 出力に glyf、head、loca、maxp | 出力は maxp だけ |
| `indexToLocFormat` 0、`glyphDataFormat` 0xFFFF | 出力に glyf、head、loca、maxp | 出力は maxp だけ |

HarfBuzz の出力に head が無いのは、glyf が目録にあって捨てられないとき head の処理は何もせず、glyf の処理も何も書かないからである。
sofel の glyf の処理が `Ok(false)` を返すときも、同じく head は書かれない。
[ADR 0188](0188-reject-invalid-index-to-loc-format-in-subset.md) の調査は、Arial.ttf の値 -1 と -2560 で sofel が値 0 の head を出すことを記録したが、HarfBuzz では動かしていなかった。

### `Truncated` の原因

`crash-9fae70de…` の head は正しく、`indexToLocFormat` は 0 である。
検証器は、元のフォントの glyf にも同じ二つの `Truncated` を報告する。
元の glyf のグリフ 1（0 から 244 バイト）とグリフ 2（244 から 434 バイト）は、どちらも単純グリフで、フラグの列は収まるが、座標の列が loca の範囲に収まらない。
`Truncated` のオフセットは、グリフの先頭からの読みが止まった位置で、どちらもグリフの終わりにあたる。

`trim_padding` は、フラグを数え終えたグリフについて、座標の長さから求めた長さが範囲を越えれば、範囲の全部を返す（[glyf.rs#L233-L289](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/glyf.rs#L233-L289)）。
そのため、二つのグリフはそのまま出力に写る。
出力の glyf はグリフ 3 を捨てた 434 バイトで、元の 602 バイトと違うので、検査はこの `Error` を数える。

HarfBuzz は、このフォントのサブセット化に成功する。
sofel の出力（1828 バイト）は、`hb-dump --subset --gids=1-2 --unicodes=20-30` の出力とバイト単位で等しい。
HarfBuzz の出力にも、検証器は同じ二つの `Truncated` を報告する。

### head が正しいときの範囲の外の成分

`ComponentGlyphOutOfRange` の 5 個の入力で、`magicNumber` を 0x5F0F3CF5 に、`indexToLocFormat` と `glyphDataFormat` を 0 に直したフォントも調べた。
5 個とも HarfBuzz は成功し、sofel の出力は HarfBuzz の出力とバイト単位で等しい。
検証器は、元のフォントの glyf にも出力の glyf にも、同じ `ComponentGlyphOutOfRange` を報告する。
head を直すだけで、`crash-9fae70de…` と同じ形（元のグリフの壊れが写る形）になる。

### 最小の入力

`sofel_write::build_sfnt` で、head、loca、maxp、glyf だけのフォントを作った。

- maxp は版 0.5 で、`numGlyphs` は 2 である。
- loca は短い形で、値は 0、5、13（バイトで 0、10、26）である。
- グリフ 0 は、10 バイトの頭だけ（`numberOfContours` 0）である。出力ではグリフ 0 が空になるので、glyf は元と違うバイト列になる。
- グリフ 1 は 16 バイトの合成グリフで、頭は `ff ff` と箱 0、成分は flags 0、グリフ番号 0x5A48、引数 `00 00` の一つである。
- head は 54 バイトで、版 1.0、`unitsPerEm` 1000、`indexToLocFormat` 0 である。

| フォント | 検証器（元） | sofel | HarfBuzz（`--gids=1`） |
| --- | --- | --- | --- |
| M1：`magicNumber` 0x0328100A | glyf に `ComponentGlyphOutOfRange` | 出力を返し、glyf に同じ `Error` | 失敗する |
| M2：`magicNumber` 0x5F0F3CF5 | glyf に `ComponentGlyphOutOfRange` | 出力を返し、glyf に同じ `Error` | 成功し、sofel と同じバイト列 |
| M3：M2 のグリフ 1 を、輪郭 1、終点 1、命令 0、フラグ `00 00`、座標 2 バイトの 18 バイトの単純グリフにする | glyf に `Truncated { needed: 20, available: 18 }` | 出力を返し、glyf に同じ `Error` | 成功し、sofel と同じバイト列 |

M1 から M3 は、どれも fuzz の対象（先頭 6 バイト `00 00 00 01 00 00`、つまりグリフ 1 と U+0020）でも落ちる。
M1 は、検証器が元の glyf の壊れを見る点で fuzz の入力と違う。それでも検査は glyf のバイト列の違いで数えるので、同じく落ちる。
M1 の fuzz の入力（182 バイト）の Base64 は次のとおりである。

```text
AAAAAQAAAAEAAAAEAEAAAgAAZ2x5ZgABWkcAAABcAAAAGmhlYWQDKRPyAAAAeAAAADZsb2NhAA0ABQAAAEwAAAAGbWF4cAACUAAAAABUAAAABgAAAAUADQAAAABQAAACAAAAAAAAAAAAAAAA//8AAAAAAAAAAAAAWkgAAAAAAAEAAAAAAAABk3qTAygQCgAAA+gAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=
```

M3 の fuzz の入力（182 バイト）の Base64 は次のとおりである。

```text
AAAAAQAAAAEAAAAEAEAAAgAAZ2x5ZgABAAEAAABcAAAAHGhlYWRfEEDdAAAAeAAAADZsb2NhAA4ABQAAAEwAAAAGbWF4cAACUAAAAABUAAAABgAAAAUADgAAAABQAAACAAAAAAAAAAAAAAAAAAEAAAAAAAAAAAABAAAAAAAAAAEAAAAAAABJw9VHXw889QAAA+gAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=
```

6 個の fuzz の入力は 2138 バイトで、Base64 は 1 KB を越えるので、ここには記録しない。
フォントの部分は、テスト設計に書くとおり回帰テストの入力として置く。

### 元のグリフの壊れの扱いの先例

[ADR 0022](0022-subsetting.md) は、壊れた表について HarfBuzz との一致を求めず、検証器の通る出力か誤りを返すとする。
VORG の重複した記録では、HarfBuzz が重複を写すのに対し、sofel は HarfBuzz の二分探索が見つける記録だけを書き、検証器の通る出力にした（`crates/sofel-subset/tests/fuzz-inputs/README.md` の `adr0022-fuzz-vorg-duplicates.bin`）。
BASE では、HarfBuzz の sanitize が拒む表を `Malformed` にした（[ADR 0212](0212-reject-base-axis-subtables-that-do-not-sanitize.md)）。
glyf のグリフの壊れは、どちらの先例とも形が違う。
HarfBuzz の glyf の sanitize は表の全体を確かめず、壊れたグリフを写したまま成功する。
直すにも拒むにも、HarfBuzz とのバイト単位の一致（[ADR 0022](0022-subsetting.md) の基準）を、壊れていないグリフを含む出力の全体で捨てることになる。

## 実装すること

- glyf と GLYF の処理（`crates/sofel-subset/src/tables/glyf.rs` の `subset`）は、出力の head を作る前に、元の head を HarfBuzz の `head::sanitize` と同じく確かめる。
  head が 54 バイトに足りないか、版の major が 1 でないか、`magicNumber` が 0x5F0F3CF5 でないときは、`SubsetError::Malformed { tag: head }` を返す。
  確かめる位置は、HarfBuzz と同じく `head_formats` の形式の確かめを通った後とする。形式の確かめで glyf を出さないときは、今と同じく `Ok(false)` を返す。
  インスタンス化で輪郭を書き直す経路も、同じ関数を通るので同じく確かめる。
- `head_formats` は、`indexToLocFormat` と `glyphDataFormat` を符号なしの 16 ビットとして返す。
  `GlyfAccel::new`、`subset`、`instanced_tag` の比べ（`<= 1`）は、符号なしの値で行う。
  これで、0x8000 以上の値では HarfBuzz と同じく glyf を出さない。
- `check_subset` の検査は、glyf と GLYF の `Error` のうち、元のグリフから写したものを数えない。
  判定はグリフごとに行う。
  出力のグリフ `g` と、計画の `new_to_old_glyphs` が対にする元のグリフ `old(g)` について、それぞれの一つのグリフのバイト列を、`sofel_read::glyf::validate` に一つのグリフの loca を添えてかける（出力は出力の maxp の `numGlyphs`、元は元の maxp の `numGlyphs` で）。
  元のグリフのバイト列は、元の head の `indexToLocFormat`（0 なら短い形、1 なら長い形）で元の loca から読む。
  出力の glyf の `Error` は、出力のグリフごとの `Error` の種類（`Kind` の判別子）がすべて、元のグリフの `Error` の種類に含まれるとき、数えない。
  出力のグリフに割り当てられない glyf の `Error` と、ほかの表の `Error` は、今と同じく数える。
  この判定は、検査から呼べる関数として `fuzz/src/lib.rs` に置き、テストから直に呼ぶ。
- 仕様書の [docs/specifications/subsetting.md](../specifications/subsetting.md) の `Plan::execute` の項（37 行）に、glyf の処理が書く head も同じ条件で `Malformed` にすることと、`indexToLocFormat` と `glyphDataFormat` を符号なしで比べることを書き、この ADR へのリンクを付ける。
  同じ項に、元のグリフの壊れ（範囲の外の成分、範囲に収まらない単純グリフ）は HarfBuzz と同じく写し、直しも拒みもしないことを書く。
- 仕様書の [docs/specifications/verification.md](../specifications/verification.md) の `subset` の対象の項（62 行から 65 行）に、出力の検証器の検査と、元のグリフから写した glyf の `Error` を数えないことを書き、この ADR へのリンクを付ける。
- 回帰テストの入力を `crates/sofel-subset/tests/fuzz-inputs/` に置き、同じディレクトリの README.md に記録を足す（テスト設計を参照）。

## 実装しないこと

- 元のグリフの壊れを直すことと、壊れたグリフを持つフォントを `Malformed` にすること。
  HarfBuzz はどちらもせずに写し、sofel の出力はバイト単位で等しい。
  トレードオフの節に理由を書く。
- 検証器（`sofel-read` の head と loca と glyf の検査）を、HarfBuzz の head のビューに合わせて変えること。
  検証器は表を書かれたとおりに読むもので、元の glyf を見られないことは、この ADR の検査の判定で補う。
- 閉包の深さや回数の上限で成分が残らなかったときに、写した番号が範囲の外を指す形を、検査で数えなくすること。
  この形は元のグリフに `Error` が無いので、この ADR の判定でも数える。
- head を `NoSubsetTables` に入れたときの glyf の処理と head の扱い。
  今回は調べていない。
- `magicNumber` の壊れた head を、glyf の無い経路で `Malformed` にすること。
  関数 `head` が既にそうしている（[ADR 0188](0188-reject-invalid-index-to-loc-format-in-subset.md) の調査、仕様書の 37 行）。
- `NoGlyphData` の往復の違い（同じ fuzz の実行で見つかった別の入力）。別の ADR で扱う。

## 不変条件

I1 から I3 は、glyf か GLYF が目録にあり、捨てず、`NoSubsetTables` にも入れない入力について述べる。
「head の確かめ」は、54 バイトが収まり、版の major が 1 で、`magicNumber` が 0x5F0F3CF5 であることを指す。

- I1: 元の head が head の確かめを通らず、ほかの表の処理が先に誤りを返さなければ、結果は `SubsetError::Malformed { tag: head }` である。
- I2: 元の head が head の確かめを通り、`indexToLocFormat` か `glyphDataFormat` を符号なし 16 ビットで読んだ値が 1 より大きければ、出力に glyf、loca、head が無い。
- I3: 元の head が head の確かめを通り、`indexToLocFormat` と `glyphDataFormat` が 0 か 1 であれば、出力のバイト列は、この ADR の前の実装の出力と等しい。
- I4: `check_subset` は、出力の glyf の `Error` のうち、出力のグリフ `g` に割り当てられ、`g` の `Error` の種類がすべて元のグリフ `old(g)` の `Error` の種類に含まれるものを数えない。
- I5: 出力のグリフ `g` に `Error` があり、元のグリフ `old(g)` に `Error` が無ければ、`check_subset` はその `Error` を数えて落ちる。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| head が 54 バイト、版 1.0、`magicNumber` 正しい、形式 0 と 0 | 今と同じ出力 | I3 |
| head が 53 バイト（一つ足りない） | `Malformed { tag: head }` | I1 |
| `magicNumber` が 0x5F0F3CF4（1 だけ違う） | `Malformed { tag: head }` | I1 |
| 版が 2.0 | `Malformed { tag: head }` | I1 |
| 版が 1.1（minor だけ違う） | 今と同じ出力 | I3 |
| `indexToLocFormat` 1 | 今と同じ出力（長い loca） | I3 |
| `indexToLocFormat` 2 | 出力に glyf、loca、head が無い（今と同じ） | I2 |
| `indexToLocFormat` 0xFFFF | 出力に glyf、loca、head が無い（今は出す） | I2 |
| `indexToLocFormat` 0x8000（符号の境） | 出力に glyf、loca、head が無い | I2 |
| `indexToLocFormat` 0x7FFF | 出力に glyf、loca、head が無い（今と同じ） | I2 |
| `glyphDataFormat` 0xFFFF | 出力に glyf、loca、head が無い（今は出す） | I2 |
| 最小のフォント M1（`magicNumber` の壊れた head と範囲の外の成分） | `Malformed { tag: head }` | I1 |
| 6 個の fuzz の入力のうち `ComponentGlyphOutOfRange` の 5 個 | `Malformed { tag: head }`、`check_subset` は落ちない | I1 |
| 最小のフォント M2（正しい head と範囲の外の成分） | 今と同じ出力、`check_subset` は落ちない | I3, I4 |
| 最小のフォント M3（正しい head と座標が収まらない単純グリフ） | 今と同じ出力、`check_subset` は落ちない | I3, I4 |
| `crash-9fae70de…` | 今と同じ出力、`check_subset` は落ちない | I3, I4 |
| 元のグリフは正しく、出力のグリフの成分の番号を範囲の外に書き換えた出力 | 判定の関数は数える | I5 |
| 元のグリフに `Truncated` があり、出力のグリフに `ComponentGlyphOutOfRange` がある出力 | 判定の関数は数える（種類が違う） | I5 |
| glyf を `DropTables` に入れ、head の `magicNumber` が壊れている | `Malformed { tag: head }`（今と同じ、関数 `head`） | （範囲の外） |

`magicNumber` の行と M1 は `hb-dump --subset` でも失敗を確かめた。
53 バイト、版 2.0、版 1.1、0x8000、0x7FFF の行は HarfBuzz のコードを読んでの期待で、`hb-dump` では動かしていない。
実装のテストを書くときに、`hb-dump --subset` でも確かめる。

## 受けいれ条件

- A1: 不変条件 I1 から I5 のテストが通る。
- A2: `sofel-subset` の既存のテストと、HarfBuzz とのサブセット化の適合テストが、期待失敗を足さずに通る。
- A3: 6 個の fuzz の入力を `subset` の fuzz の対象にかけて落ちない。
  `sh fuzz/run.sh subset 600` を手元で動かし、コマンドと結果を実装のプルリクエストに書く。

## テスト設計

- サブセット化のテスト（I1 から I3）は `crates/sofel-subset/tests/adr0215.rs` に置き、検査の判定のテスト（I4、I5）は `fuzz/tests/adr0215.rs` に置く。
  名前は `adr0215_i<番号>_<内容>` とする（たとえば `adr0215_i1_glyf_path_rejects_head_with_bad_magic`、`adr0215_i2_unsigned_loca_format_drops_glyf`、`adr0215_i4_inherited_glyph_errors_are_not_counted`、`adr0215_i5_introduced_glyph_errors_are_counted`）。
- 最小のフォントは、テストの中で head、loca、maxp、glyf のバイト列を組み、`sofel_write::build_sfnt` で作る（調査した事項の M1 から M3）。
  境界の表の head の行は、M2 の head の該当するバイトを書き換えて作る。
- I1 は、`Malformed` の行で、結果が `Err(SubsetError::Malformed { tag: head })` であることを確かめる。
  I1 のテストを先に書き、失敗することを確かめてから実装する。
- I2 は、出力の表の目録に glyf、loca、head が無いことを確かめる。
  0xFFFF の二つの行は、`hb-dump --subset --gids=1` の出力が maxp だけであることを調査で確かめたので、その表の集合を期待にしてよい。
- I3 は、出力のバイト列を、実装の前の実装の出力（実装の前に記録したバイト列）と比べる。
  M2、M3、`crash-9fae70de…` の出力は `hb-dump --subset` の出力とも等しかったので、その出力を期待にしてよい。
- I4 は、M2、M3、`crash-9fae70de…` を `check_subset` に通して落ちないことと、判定の関数が出力の glyf の `Error` を数えないことを確かめる。
- I5 は、M2 の元のフォントと、出力の glyf を手で変えたフォント（元のグリフ 1 を正しい単純グリフにし、出力のグリフ 1 を範囲の外の成分を持つ合成グリフにする、など）を判定の関数に渡し、数えることを確かめる。
- fuzz の入力は、先頭の 6 バイト（`00 00 00 01 01 10`）を除いた 2132 バイトのフォントを置く。
  `crash-474f526f737c6e075e265288b6dc2d154bf2f650` のフォントを `crates/sofel-subset/tests/fuzz-inputs/adr0215-fuzz-head-magic.bin` に、`crash-9fae70de7236cc110e9640c034acb276730dc27d` のフォントを `crates/sofel-subset/tests/fuzz-inputs/adr0215-fuzz-truncated-glyphs.bin` に置く。
  前者は I1 に、後者は I3 と I4 に使う（`fuzz/tests/adr0215.rs` は `../crates/sofel-subset/tests/fuzz-inputs/` から読む）。
  テストは、6 バイトから fuzz の対象と同じ `Input`（flags 0、グリフ 1 から 2、U+0020 から U+0030）を作る。
  元の入力の Base64 は 1 KB を越えるので、このファイルを入力の記録とし、README.md に元の入力の名前と先頭の 6 バイトを書く。
  残りの 4 個の入力（`crash-9eefb924…`、`crash-b3213280…`、`crash-b604a6a5…`、`crash-da0e45a5…`）は前者と同じ形なので、テストの入力には足さず、A3 で確かめる。
- A2 は CI で、A3 は受けいれ条件の手順のとおりに確かめる。

## トレードオフ

- 利点: 壊れた head を受けたときの結果が、glyf の有無によらず `Malformed` に揃い、HarfBuzz とも同じく失敗になる。
- 利点: `indexToLocFormat` と `glyphDataFormat` の比べが HarfBuzz と同じになり、0x8000 以上の値で出力が HarfBuzz と同じ表の集合になる。
  検査の判定が元のグリフを読む loca の形も、検証器が読む形と一致する（glyf を出すのは値が 0 か 1 のときだけになる）。
- 利点: 元のグリフの壊れを持つフォントでも、HarfBuzz とバイト単位で等しい出力を返し続ける。
  一つの壊れたグリフのために、残りのグリフを含むサブセット化全体を失敗させない。
- 欠点: [ADR 0022](0022-subsetting.md) の「検証器の通る出力か誤りを返す」という保証が弱くなる。
  元のグリフから写した glyf の `Error` は、出力に残る。
  検査は種類の一致だけを見るので、元のグリフに壊れがあるとき、同じ種類の新しい壊れをサブセット化が足しても見逃す。
- 欠点: 今は出力を返している、`magicNumber` の壊れた head と glyf を持つフォントと、`indexToLocFormat` か `glyphDataFormat` が 0x8000 以上のフォントで、結果が変わる（前者は誤り、後者は glyf の無い出力）。
- 選ばなかった案: 残すグリフのどれかが検証器を通らなければ `Malformed { tag: glyf }` にする。
  [ADR 0022](0022-subsetting.md) の保証は保てるが、HarfBuzz が成功する入力で失敗し、グリフの検証器と同じ確かめをサブセット化に持つことになる。
- 選ばなかった案: 壊れたグリフを空のグリフに置き換える。
  検証器は通るが、[ADR 0206](0206-fuzz-round-trip-checks.md) の往復の検査（元の輪郭の誤りと出力の空の輪郭）と食い違い、出力が HarfBuzz と違うバイト列になる。

## 参考文献

- [ADR 0022](0022-subsetting.md)：サブセット化。
- [ADR 0188](0188-reject-invalid-index-to-loc-format-in-subset.md)：出力の head の `indexToLocFormat` と `Malformed`。
- [ADR 0206](0206-fuzz-round-trip-checks.md)：`subset` の fuzz の対象の往復の検査。
- [ADR 0212](0212-reject-base-axis-subtables-that-do-not-sanitize.md)：HarfBuzz の sanitize が拒む表を `Malformed` にした先例。
- [ADR 0213](0213-skip-round-trip-for-subsets-without-head.md)：head の無いサブセットの往復の検査。
- HarfBuzz 15.1.0 の [src/OT/glyf/glyf.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf.hh)、[src/OT/glyf/glyf-helpers.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf-helpers.hh)、[src/OT/glyf/SubsetGlyph.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/SubsetGlyph.hh)、[src/hb-ot-head-table.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-head-table.hh)、[src/hb-blob.cc](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-blob.cc)、[src/hb-subset-table.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table.hh)、[src/hb-subset-plan.cc](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-plan.cc)。
- [OpenType の head 表](https://learn.microsoft.com/en-us/typography/opentype/spec/head)、[glyf 表](https://learn.microsoft.com/en-us/typography/opentype/spec/glyf)。
