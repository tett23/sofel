# ADR 0214: 輪郭の表の組が欠けた元のフォントでは、往復の検査で送り幅だけを比べる

Status: accepted-pending

## 文脈

[ADR 0206](0206-fuzz-round-trip-checks.md) は、`subset` の fuzz の対象に、サブセットの輪郭と送り幅を元のフォントと比べる検査を足した。
比べる各組（新, 元）で、既定のインスタンスの拡大縮小なしの輪郭の命令の列（誤りなら誤りの値）と送り幅が等しいことを求める（I1）。
同じ ADR のトレードオフの節は、検証器が拾わない形の入力で fuzz が失敗したら、比べから外す条件を、この ADR を直す ADR で足すと決めている。
[ADR 0213](0213-skip-round-trip-for-subsets-without-head.md) がその一つめで、この ADR は二つめである。
この ADR の「検証器」は `sofel_read::validate::sfnt` を、「`Error`」はその診断のうち `Severity::Error` のものを指す。

`subset` の対象を手元で動かすと、13 個の落ちた入力が出た。
そのうち 7 個は、輪郭の比べで次の違いを報告して panic する。

- `Mismatch("glyph 0 -> 0: subset (Err(\"NoGlyphData\"), 908), source (Ok([]), 908)")` の形が 6 個（送り幅は入力ごとに 908、1024）。
- 向きが逆の `Mismatch("glyph 1 -> 1: subset (Ok([]), 1114), source (Err(\"NoGlyphData\"), 1114)")` が 1 個。

残りの 6 個は、5 個が `ComponentGlyphOutOfRange`、1 個が `Truncated` の検証器の `Error` で、この ADR では扱わない。

調べると、7 個はどれも、元のフォントが `glyf` と `loca` の一方だけを持つ。
sofel のサブセット化は、この形の入力で HarfBuzz 15.1.0 と同じバイト列を出力する。
`sofel-outline` の読み方も、HarfBuzz の描画と同じく、`loca` だけのフォントのグリフを空と、`glyf` だけのフォントのグリフを誤りと読む。
サブセット化と読み手のどちらも HarfBuzz に合っているので、違いはサブセット化の誤りでも読み手の食い違いでもない。
HarfBuzz のサブセット化が、表の組の欠けたフォントで「輪郭のデータが無い」ことを保たないために起きる。
この ADR は、その形の元のフォントに限って、輪郭を比べず送り幅だけを比べると決める。

## 調査した事項

sofel のサブセット化と `sofel-outline` は、origin/main のコミット `824bf62386d1f7fbd76bfb0a78243ab42c15e2c0` で読んだ。
該当のファイルは、今のブランチ `wip/fz1`（`claude/project-thread-25ne6m` から分けた）でも同じ内容である。
比べの関数は、[ADR 0206](0206-fuzz-round-trip-checks.md) を実装したコミット `7419a5af7a1e5519d8cb04cf41d6ab4d189ece4a` で読んだ。
HarfBuzz は 15.1.0（`testdata.lock` のコミット `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`）で読み、`tools/hb-dump/build.sh` で作った `hb-dump --subset` と `hb-dump --extents` で動かした。

### 落ちた 7 個の入力の形

入力の先頭の 6 バイトは `check_subset` の引数で、7 個とも、グリフ 1 から 2 と U+0020 からの数文字を残す。
フラグは 6 個が既定、1 個が `GLYPH_NAMES` だけである。
残りのフォントの表の目録を読むと、次の二つの形に分かれた。

- 6 個：`loca` があり、`glyf` のタグが壊れていて（`gl\xf9f`、`gl|f` など）、`glyf` が無い。
  `loca` のオフセットは、無い `glyf` の中を指している。
- 1 個（`crash-ef97d618eb60beba72f65893e36ff6ecdac2e1dd`）：`glyf` があり、`loca` のタグが壊れていて、`loca` が無い。

検証器は、`glyf` と `loca` の両方があるときだけ二つの表を確かめる（[crates/sofel-read/src/validate.rs#L255-L273](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-read/src/validate.rs#L255-L273)）。
一方だけのフォントには `Error` を出さないので、[ADR 0206](0206-fuzz-round-trip-checks.md) の条件では比べに進む。

### 読み手が表の組をどう読むか

`sofel-outline` は、sfnt の版が `OTTO` でなければ glyf の形式として読む（[crates/sofel-outline/src/lib.rs#L598-L608](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-outline/src/lib.rs#L598-L608)）。
表は [ADR 0011](0011-glyf-outlines.md) の決まりで選び、`GLYF` があれば `GLYF` と `LOCA` を、無ければ `glyf` と `loca` を使う。
選んだ組の `loca` が無いか `Loca::new` が読めなければ `OutlineError::NoGlyphData` を返し、`glyf` が無ければ空のバイト列として読み進める（[crates/sofel-outline/src/lib.rs#L1156-L1168](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-outline/src/lib.rs#L1156-L1168)）。
空の `glyf` の中を指すグリフは、空の輪郭になる。
したがって、表の組と読んだ結果の対応は次のとおりである。

| 元のフォントの表 | `glyph_data` の輪郭 |
| --- | --- |
| `glyf` と `loca` | 各グリフの輪郭 |
| `loca` だけ | `Ok([])` |
| `glyf` だけ | `Err("NoGlyphData")` |
| どちらも無い | `Err("NoGlyphData")` |

HarfBuzz の描画も同じ区別をする。
`glyf_accelerator_t` は、グリフの数を `loca` の長さから決め（[src/OT/glyf/glyf.hh#L254-L255](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf.hh#L254-L255)）、その数を超えるグリフで `get_points` と `get_extents_at` が失敗する（[#L294](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf.hh#L294)、[#L533](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf.hh#L533)）。
`loca` だけなら、グリフは `glyf` の外を指すので空のグリフになる（[#L557-L577](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf.hh#L557-L577)）。
下の最小の入力で `hb-dump --extents` を動かすと、グリフ 0 の `found` は、`loca` だけで 1、`glyf` だけで 0、両方で 1 だった。

### サブセット化が表の組をどう書くか

サブセット化は、元のフォントの表の目録にある表だけを処理する（[crates/sofel-subset/src/tables/mod.rs#L92](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/mod.rs#L92)）。
`loca` の処理は何もせず、`loca` は `glyf` の処理が書く（[mod.rs#L221](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/mod.rs#L221)、[#L246](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/mod.rs#L246)）。
HarfBuzz も `loca` を飛ばし、`glyf` の処理に任せる（[src/hb-subset-table-other.cc#L33](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table-other.cc#L33)）。
そのため、二つの形で次のことが起きる。

- `loca` だけ：`glyf` の処理が呼ばれないので、出力には `glyf` も `loca` も無い。
  出力のグリフは `NoGlyphData` になり、元の `Ok([])` と食い違う。
- `glyf` だけ：`glyf` の処理は、`loca` の無い元のフォントの各グリフを空のグリフとして読み（`GlyfAccel` のグリフの数が 0 になる。[crates/sofel-subset/src/tables/glyf.rs#L102-L126](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/glyf.rs#L102-L126)）、1 バイトの `glyf` と 0 の並んだ `loca` を書く（[glyf.rs#L553-L564](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/glyf.rs#L553-L564)）。
  出力のグリフは `Ok([])` になり、元の `NoGlyphData` と食い違う。
  `glyf` の処理は HarfBuzz の `_populate_subset_glyphs` と `glyph_for_gid` の写しである（[src/OT/glyf/glyf.hh#L668-L700](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf.hh#L668-L700)）。

### HarfBuzz の出力との比べ

落ちた 7 個から先頭の 6 バイトを除いたフォントを、同じ引数（`--gids=1-2`、`--unicodes=20-30` か `20-49`、`GLYPH_NAMES` の入力は `--glyph-names`）で `sofel-subset` と `hb-dump --subset` にかけた。

| 入力 | sofel | HarfBuzz |
| --- | --- | --- |
| `loca` だけの 6 個 | `glyf`、`loca` の無い出力 | sofel とバイト列まで等しい |
| `glyf` だけの 1 個（`ef97…`） | `glyf`（1 バイト）と `loca` のある出力 | サブセット化が失敗する |
| `ef97…` の `head` の `magicNumber` を 0x5F0F3CF5 に直す | `glyf`、`loca`、`head` の無い出力（`glyphDataFormat` が 2） | sofel とバイト列まで等しい |
| さらに `glyphDataFormat` を 0 にする | `glyf`（1 バイト）と `loca` のある出力 | sofel とバイト列まで等しい |

`ef97…` で HarfBuzz だけが失敗するのは、`loca` の欠けとは別の理由である。
この入力の `head` は `magicNumber` が壊れていて、HarfBuzz の `head::sanitize` が拒む。
HarfBuzz の `glyf` の処理は、sanitize を通った `head` を写して `indexToLocFormat` を書き換えるので、`head` が空のときは `hb_blob_copy_writable_or_fail` が失敗し、サブセット化全体が失敗する（[src/OT/glyf/glyf-helpers.hh#L56-L63](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf-helpers.hh#L56-L63)、[src/hb-blob.cc#L200-L212](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-blob.cc#L200-L212)）。
sofel の `glyf` の処理は、元の `head` のバイト列をそのまま写すので成功する（[glyf.rs#L565-L572](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/glyf.rs#L565-L572)）。
正しい `glyf` と `loca` を持ち `magicNumber` だけを壊したフォントでも、HarfBuzz は失敗し sofel は出力を返した。
表の 3 行め以降のとおり、`head` を直すと sofel と HarfBuzz の出力は等しく、輪郭の食い違いは残る。
`head` の扱いの違いは、この ADR の違いの原因ではない。

### 最小の入力

`head`（54 バイト、`magicNumber` は正しい）、`hhea`、`maxp`（版 0.5、グリフ 1 個）、`hmtx`（送り幅 500）に、`loca`（`0000 0000`）か `glyf`（`00`）の一方を足したフォントで、二つの向きとも再現した。
どちらも先頭の 6 バイトを含めて 206 バイトである。

- 入力 L（`loca` だけ、既定のフラグでグリフ 0 を残す）は `subset (Err("NoGlyphData"), 500), source (Ok([]), 500)` で落ちる。
  `NOTDEF_OUTLINE` を立てても同じである。

  ```
  AAAAAAAAAAEAAAAFAAAAAAAAaGVhZAAAAAAAAABcAAAANmhoZWEAAAAAAAAAlAAAACRobXR4AAAAAAAAALgAAAAEbG9jYQAAAAAAAAC8AAAABG1heHAAAAAAAAAAwAAAAAYAAQAAAAAAAAAAAABfDzz1AAAD6AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAgAAgAAAAAAAAABAAADIP84AAAB9AAAAAAAAAABAAAAAAAAAAAAAAAAAAAAAQH0AAAAAAAAAABQAAABAAA=
  ```

- 入力 G（`glyf` だけ、`NOTDEF_OUTLINE` でグリフ 0 を残す）は `subset (Ok([]), 500), source (Err("NoGlyphData"), 500)` で落ちる。
  既定のフラグでは、グリフ 0 は [ADR 0206](0206-fuzz-round-trip-checks.md) の I2 で出力が空であることだけを比べるので、落ちない。

  ```
  AEAAAAAAAAEAAAAFAAAAAAAAZ2x5ZgAAAAAAAABcAAAAAWhlYWQAAAAAAAAAYAAAADZoaGVhAAAAAAAAAJgAAAAkaG10eAAAAAAAAAC8AAAABG1heHAAAAAAAAAAwAAAAAYAAAAAAAEAAAAAAAAAAAAAXw889QAAA+gAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAIAAIAAAAAAAAAAQAAAyD/OAAAAfQAAAAAAAAAAQAAAAAAAAAAAAAAAAAAAAEB9AAAAABQAAABAAA=
  ```

- 入力 B（`glyf` と `loca` の両方）は、どちらのフラグでも落ちない。

どの入力でも、`sofel-subset` と `hb-dump --subset --gids=0` の出力はバイト列まで等しかった。

### `GLYF` で同じことが起きる形

[ADR 0011](0011-glyf-outlines.md) は、`GLYF` があれば `GLYF` と `LOCA` を使うと決めている。
HarfBuzz は、`GLYF` と `LOCA` の両方が空でないときだけそれを使い、そうでなければ `glyf` と `loca` を使う（[src/OT/glyf/glyf.hh#L226-L244](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf.hh#L226-L244)、sofel の写しは [glyf.rs#L104-L112](https://github.com/tett23/sofel/blob/824bf62386d1f7fbd76bfb0a78243ab42c15e2c0/crates/sofel-subset/src/tables/glyf.rs#L104-L112)）。
入力 B の `glyf` に三角形の単純なグリフを入れ、同じバイト列の `GLYF` を足した（`LOCA` は無い）入力 W を作った。
サブセットは `glyf` と `loca` を持ち、グリフ 0 は三角形を描くが、元のフォントは `GLYF` を選んで `LOCA` が無いので `NoGlyphData` になり、`subset` の対象は落ちる。
`hb-dump --extents` は、元のフォントのグリフ 0 を三角形の範囲で返した。
読み手が HarfBuzz と違うのは [ADR 0011](0011-glyf-outlines.md) の決まりによるもので、この形も、読み手の選ぶ組が欠けていることが原因である。

### 外す条件を試した結果

下の「実装すること」の条件を、作業用に `compare_outputs` へ入れて（コミットしていない）、落ちた 7 個と入力 L、G、B、W を `check_subset` にかけた。
11 個とも panic しなかった。
送り幅は、比べた組のすべてで等しかった。

## 実装すること

### 外す条件 P

`fuzz/src/lib.rs` の `compare_outputs` で、元のフォントについて次の P が成り立つとき、輪郭を比べず送り幅だけを比べる。

- P：元のフォントの sfnt の版が `OTTO` でなく、`sofel-outline` が [ADR 0011](0011-glyf-outlines.md) の決まりで選ぶ表の組（`Sfnt::table` が `GLYF` を返せば `GLYF` と `LOCA`、返さなければ `glyf` と `loca`）のうち少なくとも一つを、`Sfnt::table` が返さないか、返しても長さが 0 である。

P が成り立つときの比べ方は次のとおりである。

- `new_to_old_glyphs` の先頭の 256 組の各組（新, 元）で、出力のグリフ「新」と元のグリフ「元」の、既定のインスタンスの送り幅が等しい。
- 輪郭は、[ADR 0206](0206-fuzz-round-trip-checks.md) の I1 の組も、I2 のグリフ 0 も、I3 の `RETAIN_GIDS` の空きのグリフも比べない。
- 送り幅がすべて等しければ `Compared::Same` を、違えば `Err(Mismatch)` を返す。

I3 のグリフを外すのは、`loca` だけの元のフォントでは出力に輪郭の表が無く、空きのグリフも `NoGlyphData` になるからである（コードを読んでの推測で、グリフ 0 が先に落ちるので動かしてはいない）。

P が成り立たないときと、[ADR 0206](0206-fuzz-round-trip-checks.md) と [ADR 0213](0213-skip-round-trip-for-subsets-without-head.md) の比べに進まないときの扱いは変えない。
この ADR は、[ADR 0206](0206-fuzz-round-trip-checks.md) の「比べ方」と I1 から I3 を、P の成り立つ元のフォントについて直す。

### 判定と比べの関数

- P の判定を、`fuzz/src/lib.rs` の公開の関数 `outline_tables_incomplete(source: &Sfnt<'_>) -> bool` に置く。
- 送り幅だけの比べを、公開の関数 `compare_advance(new: u32, old: u32, ours: &GlyphData, source: &GlyphData) -> Result<(), Mismatch>` に置く。
- `compare_outputs` はこの二つを呼び、単体テストもこの二つを直に呼ぶ。

### 仕様書

仕様書の [`docs/specifications/verification.md`](../specifications/verification.md) の `subset` の往復の検査の記述に、P の成り立つ元のフォントでは送り幅だけを比べることを足し、この ADR へのリンクを付ける。

## 実装しないこと

- サブセット化の振る舞いを変えること。
  `loca` だけと `glyf` だけのどちらの形でも、sofel は HarfBuzz と同じバイト列を出力するので、[ADR 0022](0022-subsetting.md) の HarfBuzz との突き合わせに沿っている。
- `sofel-outline` の読み方を変えること。
  `loca` だけを空、`glyf` だけを誤りと読むのは HarfBuzz の描画と同じである。
  `GLYF` の選び方は [ADR 0011](0011-glyf-outlines.md) の決まりで、変えるなら FreeType との一致と合わせて別の ADR で決める。
- `NoGlyphData` と `Ok([])` を、どの元のフォントでも等しいと見なすこと。
  入力 W のように空でない輪郭と `NoGlyphData` が食い違う形を拾えず、また輪郭の表のそろったフォントで出力の表が消える誤りを見逃すからである。
- 検証器が、`glyf` と `loca` の一方だけのフォントに診断を出すこと。
  ほかの検証器の利用者にも関わるので、別の ADR で扱う。
- sofel の `glyf` の処理が、HarfBuzz の sanitize を通らない `head` で失敗しないこと（上の `ef97…` の調べ）。
  輪郭の比べとは独立した、HarfBuzz との突き合わせの違いで、別の ADR で扱う。
  この ADR の後も、その形の入力は P で比べから外れるので、fuzz はこの違いでは落ちない。

## 不変条件

- I1：`compare_subset` が [ADR 0206](0206-fuzz-round-trip-checks.md) の比べの条件を満たし、サブセットが `Font::new` で開け、元のフォントで P が成り立つとき、結果は、比べる各組の送り幅がすべて等しければ `Ok(Compared::Same)`、一つでも違えば `Err(Mismatch)` である。
  輪郭は結果に関わらない。
- I2：元のフォントで P が成り立たないとき、`compare_subset` の結果は、この ADR の前と等しい。
- I3：`outline_tables_incomplete(source)` は、P が成り立つときに限り `true` を返す。
- I4：`compare_advance(new, old, ours, source)` は、`ours.1 == source.1` のときに限り `Ok(())` を返し、輪郭（`.0`）に関わらない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 入力 L（`loca` だけ）、既定のフラグ、グリフ 0 | `Ok(Compared::Same)` | I1, I3 |
| 入力 L、`NOTDEF_OUTLINE` | `Ok(Compared::Same)` | I1, I3 |
| 入力 L、`RETAIN_GIDS` でグリフ 0 と 2 を残す（グリフの数を 3 にした L） | `Ok(Compared::Same)` | I1 |
| 入力 G（`glyf` だけ）、`NOTDEF_OUTLINE` | `Ok(Compared::Same)` | I1, I3 |
| 入力 B（両方）、既定のフラグと `NOTDEF_OUTLINE` | `Ok(Compared::Same)`（この ADR の前と同じ） | I2, I3 |
| 入力 W（`GLYF`、`glyf`、`loca` で `LOCA` が無い）、`NOTDEF_OUTLINE` | `Ok(Compared::Same)` | I1, I3 |
| 入力 W に `LOCA` を足す（`GLYF` の組がそろう） | `outline_tables_incomplete` が `false` | I3 |
| 入力 B の `loca` を長さ 0 にする | `outline_tables_incomplete` が `true` | I3 |
| 入力 B の `glyf` を長さ 0 にする | `outline_tables_incomplete` が `true` | I3 |
| 輪郭の表を持たない `OTTO` の sfnt | `outline_tables_incomplete` が `false` | I3 |
| 表の無い `00010000` の sfnt | `outline_tables_incomplete` が `true` | I3 |
| 送り幅が 500 と 500 で、輪郭が `Ok([])` と `Err("NoGlyphData")` | `compare_advance` が `Ok(())` | I4 |
| 送り幅が 500 と 501 で、輪郭が等しい | `compare_advance` が `Err(Mismatch)` | I4 |

## 受けいれ条件

- A1：不変条件 I1 から I4 のテストと、[ADR 0206](0206-fuzz-round-trip-checks.md) と [ADR 0213](0213-skip-round-trip-for-subsets-without-head.md) の既存のテストが通る。
- A2：落ちた 7 個の入力を、実装した `subset` の対象に `-runs=1` で一つずつ渡し、どれも panic しないことを確かめる。
  コマンドと結果を実装のプルリクエストに書く。
- A3：`subset` を `-ignore_crashes=1` 付きで手元で 5 分以上動かし、`NoGlyphData` と `Ok([])` の食い違いの違いが出ないことを確かめる。
  コマンドと結果を実装のプルリクエストに書く。
  ほかの落ち方（`ComponentGlyphOutOfRange` など）は出てよい。

## テスト設計

- テストは `fuzz/tests/adr0214.rs` に置き、名前は `adr0214_i<番号>_<内容>` とする。
  たとえば `adr0214_i1_loca_only_compares_advances`、`adr0214_i1_glyf_only_with_notdef_outline`、`adr0214_i1_wide_glyf_without_wide_loca`、`adr0214_i2_complete_pair_unchanged`、`adr0214_i3_empty_loca_is_incomplete`、`adr0214_i4_advance_only` とする。
- 入力 L、G、B、W は、テストの中で表のバイト列を組み立て、`sofel_write::build_sfnt` で書く。
  各入力で、`Font::new` で開けることと、検証器の `Error` が無いことも確かめる。
  testdata に依らないので、`sh scripts/fetch-testdata.sh` の無い環境でも動く。
- I1 と I2 は、境界の表の行の入力とフラグで `Input` を組み立て、`compare_subset` の結果を assert する。
  I2 の行は、この ADR の前の比べでも `Ok(Compared::Same)` になる入力なので、結果が変わらないことを同じ assert で確かめる。
- I3 は、境界の表の行の sfnt を `Sfnt::new` で読み、`outline_tables_incomplete` に渡す。
- I4 は、`GlyphData` の組を直に作って `compare_advance` に渡す。
  サブセット化から送り幅の違う出力を作る道が無いので、違いの行はこの関数で確かめる。
- A2 と A3 は、受けいれ条件の手順のとおりに確かめる。

## トレードオフ

- 利点：HarfBuzz と同じ出力を返す入力で、fuzz が落ちなくなる。
- 利点：外す条件を元のフォントの表の組の形だけで決めるので、表の組のそろったフォントでは、今と同じく輪郭の違いが報告される。
- 利点：P の入力でも送り幅は比べ続けるので、`hmtx` の写し方の誤りは見つかる。
- 欠点：P の入力では、輪郭の誤りが見つからない。
  ただし `loca` だけと `glyf` だけの元のフォントは、どのグリフも空か誤りとしか読めず、比べる輪郭がもともと無い。
  入力 W の形では、HarfBuzz が `glyf` から読む輪郭を比べずに終わる。
- 欠点：`glyf` の処理の `head` の違いは、P で比べから外れるので、この fuzz では見つからなくなる。
  別の ADR で扱うまで、上の調べの記録だけが残る。

## 参考文献

- [ADR 0011](0011-glyf-outlines.md)：glyf の輪郭と表の選び方。
- [ADR 0022](0022-subsetting.md)：サブセット化。
- [ADR 0206](0206-fuzz-round-trip-checks.md)：fuzz の往復の検査。この ADR が比べ方を直す。
- [ADR 0213](0213-skip-round-trip-for-subsets-without-head.md)：往復の検査から外す条件の一つめ。
- HarfBuzz 15.1.0 の [src/OT/glyf/glyf.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf.hh)、[src/OT/glyf/glyf-helpers.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/glyf/glyf-helpers.hh)、[src/hb-subset-table-other.cc](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table-other.cc)、[src/hb-blob.cc](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-blob.cc)。
- [OpenType の glyf 表](https://learn.microsoft.com/en-us/typography/opentype/spec/glyf)、[loca 表](https://learn.microsoft.com/en-us/typography/opentype/spec/loca)。
