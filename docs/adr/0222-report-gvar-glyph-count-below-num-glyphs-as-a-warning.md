# ADR 0222: gvar と GVAR の glyphCount がグリフの数より小さいとき、検証器は gvar に固有の Warning を報告し、差分 fuzz はサブセット化を比べない

Status: accepted-pending

## 文脈

[ADR 0205](0205-differential-fuzz-against-harfbuzz.md) の差分の fuzz（`fuzz-hb/` の `diff_subset`）が、サブセット化の出力が HarfBuzz と食い違う入力 `crash-fb88af597804c695ea9c7a6721e6a38ac1562e67`（2706 バイト）を見つけた。
この入力の gvar は `glyphCount` が 0 で、maxp のグリフの数は 8 である。

この ADR の「検証器」は `sofel_read::validate::sfnt` を、「`Error`」と「`Warning`」はその診断の `Severity::Error` と `Severity::Warning` を指す。
「glyphCount」は gvar（または GVAR）の頭のオフセット 12 の欄を指す。
「グリフの数」は、検証器が gvar の確かめに渡す値（MAXP があれば MAXP の、なければ maxp の `numGlyphs`）を指す（[validate.rs#L147-L152](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/validate.rs#L147-L152)、[validate.rs#L265](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/validate.rs#L265)）。

glyphCount とグリフの数が違うとき、HarfBuzz と sofel は、グリフごとの変化のデータを違う範囲で読む。
HarfBuzz は glyphCount を読まず、グリフの数だけのオフセットを読む。
sofel は glyphCount だけのオフセットを読む。
glyphCount がグリフの数より小さいと、glyphCount 以上の番号のグリフについて、HarfBuzz は表が宣言しないオフセットを読んでデータを写し、sofel はデータが無いものとして扱う。

sofel は、この表でも決まった結果で読む。
glyphCount 以上の番号のグリフは、変化を当てずに既定の輪郭で描き、サブセット化では空の変化のデータを書く（「sofel の読み方」の節）。

持ち主は、2026-12-14 のレビューで、検証器の重大度について次の方針を決めた（ファイルにはまだ無い、レビューでの決定である）。

> 描画できるならerrorにせずwarning。既存フォントを壊したくないが、おかしいということは検証したい

この ADR では、この方針を「持ち主の方針」と呼ぶ。
この ADR は、持ち主の方針を二つの約束として読む。
一つ目は、sofel が欠陥のある表でも決まった結果で描けるなら、検証器は `Error` ではなく `Warning` を報告することである。
二つ目は、今まで検証器を通っていたフォントを、検証器の変更で `Error` にしないことである。
glyphCount がグリフの数より小さい表は、上で述べたとおり sofel が決まった結果で描くので、`Warning` になる。

今の検証器は、この食い違いを `Warning` の `GlyphCountMismatch` として報告する。
ただし、`GlyphCountMismatch` は、glyphCount がグリフの数より大きい gvar（HarfBuzz と sofel が同じ範囲を読む）と、CFF の CharStrings の数の食い違いにも使う種類である。
表示の文も CFF のためのもので、gvar には合わない。
差分 fuzz は `Warning` だけのフォントを比べ（[fuzz-hb/src/lib.rs#L130-L141](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/fuzz-hb/src/lib.rs#L130-L141)）、この入力を食い違いとして報告する。
読み手の分かれる場合だけを比べから外すには、その場合だけを表す種類が要る。
[ADR 0205](0205-differential-fuzz-against-harfbuzz.md) は、認めた違いの新しい条件を「理由とともに足し、HarfBuzz に合わせる直しか、違いを認める ADR で決める」と定める（[0205-differential-fuzz-against-harfbuzz.md#L116](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/docs/adr/0205-differential-fuzz-against-harfbuzz.md#L116)）。
この ADR は、その「違いを認める ADR」である。

この ADR は、次の三つを決める。

- glyphCount がグリフの数より小さい gvar と GVAR に、検証器は `Warning` の新しい種類 `gvar_glyph_count_below_num_glyphs` を報告し、`GlyphCountMismatch` は報告しない。
- 差分 fuzz の `compare_subset` は、元のフォントにこの種類の診断があれば、比べずに `Compared::Skipped` を返す。
  この条件を、認めた違い `Allowed::GvarGlyphCountBelowNumGlyphs`（理由の名前は `warning:gvar_glyph_count_below_num_glyphs`）とする。
  `compare_shape` は、このフォントでも比べ続ける。
- glyphCount がグリフの数より大きい gvar と、CFF の CharStrings の数の食い違いは、今と同じく `Warning` の `GlyphCountMismatch` のままとする。

## 調査した事項

sofel のコードは origin/main のコミット `540ecde6a0fd3589bcf5994236ada90f2ff15f76` で読み、この節のリンクはこのコミットを指す。
HarfBuzz は 15.1.0（`testdata.lock` のコミット `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`）で読んだ。
動かしたのは、ビルド済みの `fuzz-hb/target/x86_64-unknown-linux-gnu/release/diff_subset` と `diff_shape` と `target/debug/sofel-validate` である。

### 再現

調査では、fuzz の入力のフォントの gvar を次の 42 バイトの表に差し替えた、1486 バイトの入力 `gvar-glyphcount0.bin` を作った。

```text
00010000 0008 0000 00000026 0000 0000 00000026
0000 0000 0002 0002 0002 0002 0002 0002 0002
00000004
```

版 1.0、軸 8、共有の組 0、glyphCount 0、短いオフセット、データの始まりはオフセット 38 である。
オフセットの配列は 9 個（グリフの数 8 に 1 を足した数）あり、グリフ 1 だけが 4 バイトのデータ（`tupleVariationCount` 0、`dataOffset` 4）を持つ。
フォントの表は VARC、cmap、fvar、glyf、gvar、head、hhea、hmtx、loca、maxp、name、post で、maxp のグリフの数は 8 である。
先頭の 6 バイトは `00 00 00 00 7f 60` で、`diff_subset` はこれを flags 0、グリフ 0 から 127、Unicode U+0020 から U+0080 として読む。
`gvar-glyphcount1.bin` と `gvar-control-same.bin` は、glyphCount を 1 と 8 に書き換え、表の目録の gvar の checksum を合わせて直したものである。
3 個の入力の違いは、この 2 か所だけである。

| 入力 | glyphCount | `diff_subset` の結果 | 検証器 |
| --- | --- | --- | --- |
| `gvar-glyphcount0.bin` | 0 | 食い違い（sofel 1252 バイト、HarfBuzz 1256 バイト、gvar と head が違う） | gvar に `Warning` の `GlyphCountMismatch` だけ |
| `gvar-glyphcount1.bin` | 1 | 同じ食い違い | 同じ |
| `gvar-control-same.bin` | 8 | 食い違いなし | gvar の診断なし |

三つの入力のフォントを、文字列 `A`、`AB`、`BA` で `diff_shape` にもかけ、どれも食い違いを報告しないことを確かめた。
差分 fuzz のシェーピングは、sofel では既定の位置（`Location::default_ref`）のインスタンスで、HarfBuzz では座標を指定せずに比べる（[fuzz-hb/src/lib.rs#L342-L348](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/fuzz-hb/src/lib.rs#L342-L348)）。
正規化した座標がすべて 0 なら gvar の変化はどのグリフにも当たらないので、glyphCount の食い違いはシェーピングの比べに表れないと見込む（コードを読んでの期待）。
avar の版 2 などで既定の位置が 0 以外の座標に写るフォントでは表れうるが、確かめていない。

HarfBuzz の出力の gvar は、グリフ 1 の 4 バイトを写している。
sofel の出力の gvar は、グリフ 1 のデータを持たない。
glyphCount 1 の行では、グリフ 1 のオフセットの終わり（2 番目の要素）が glyphCount の外にあるので、0 の行と同じく sofel はデータを読まない。

検証器のメッセージは「0 charstrings, but maxp has 8 glyphs」である。
`GlyphCountMismatch` の表示は CFF の CharStrings の数のための文で、gvar にも同じ文を使っている（[diag.rs#L1698-L1700](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/diag.rs#L1698-L1700)）。

### HarfBuzz の読み方

`gvar_GVAR::sanitize_shallow` は、オフセットの配列が `c->get_num_glyphs () + 1` 個収まることを確かめ、glyphCount を見ない（[hb-ot-var-gvar-table.hh#L328-L338](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-var-gvar-table.hh#L328-L338)）。
`subset` は、`glyph_count` を `c->plan->source->get_num_glyphs ()` とし（[#L450](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-var-gvar-table.hh#L450)）、その値で各グリフのデータを読む（[#L478](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-var-gvar-table.hh#L478)、[#L503](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-var-gvar-table.hh#L503)、[#L579-L582](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-var-gvar-table.hh#L579-L582)）。
`get_offset` は、番号が渡された数より大きければ 0 を返し、そうでなければ配列を読む（[#L614-L633](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-var-gvar-table.hh#L614-L633)）。
輪郭に変化を当てる `accelerator_t` も、`glyphCount` を `face->get_num_glyphs ()` とする（[#L655-L660](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-var-gvar-table.hh#L655-L660)、[#L776-L782](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-var-gvar-table.hh#L776-L782)）。
例外は、インスタンス化の `decompile_glyph_variations` で、ここだけは表の `glyphCountX` を使う（[#L344-L366](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-var-gvar-table.hh#L344-L366)）。
gvar と GVAR は同じテンプレート `gvar_GVAR` から作られ、glyphCount の幅（2 バイトと 3 バイト）だけが違う（[#L1074-L1081](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-var-gvar-table.hh#L1074-L1081)）。
GVAR も `_hb_subset_table<const OT::GVAR>` でサブセット化される（[hb-subset-table-var.cc#L20-L22](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table-var.cc#L20-L22)）。
したがって、この ADR の判断は GVAR にも当てはまる。

### sofel の読み方

`Gvar::new` は glyphCount を読み、glyphCount に 1 を足した数のオフセットが収まることを確かめる（[gvar.rs#L31-L80](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/gvar.rs#L31-L80)）。
`glyph_offset` は番号が glyphCount より大きければ `None` を、`glyph_data` は番号が glyphCount 以上なら `None` を返す（[gvar.rs#L111-L141](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/gvar.rs#L111-L141)）。
サブセット化は、元の番号が glyphCount 以上のグリフを空のデータとして書く（[tables/gvar.rs#L47-L50](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/gvar.rs#L47-L50)）。
座標つきの輪郭の `glyph_data` も、番号が glyphCount 以上なら変化なしとする（[var/gvar.rs#L399-L405](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-font/src/var/gvar.rs#L399-L405)）。
この `glyph_data` が `None` を返すと、輪郭に変化を当てる `apply_hb` と `apply_ft` は、点を変えずに `Ok(false)` を返す（[var/gvar.rs#L445-L457](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-font/src/var/gvar.rs#L445-L457)、[#L540-L550](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-font/src/var/gvar.rs#L540-L550)）。
`sofel-outline` は gvar を `apply_ft` か `Instance::apply_gvar_ft` で当てる（[sofel-outline/src/lib.rs#L301-L324](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-outline/src/lib.rs#L301-L324)）。
したがって、glyphCount 以上の番号のグリフは、どの位置でも既定の輪郭で描かれる（コードを読んでの理解で、描画は動かしていない）。
これが、この表を「描画できる」とする根拠である。
一方、HarfBuzz の輪郭はグリフの数で読むので、既定でない位置では、glyphCount 以上の番号のグリフの輪郭と、gvar の幻の点から求める送り幅が、HarfBuzz と違うはずである（コードを読んでの期待で、未確認）。

検証器の `validate_with_points` は、glyphCount がグリフの数と違えば、オフセット 12 に `GlyphCountMismatch` を報告する（[gvar.rs#L786-L797](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/gvar.rs#L786-L797)）。
`GlyphCountMismatch` の重大度は `Warning` に固定されている（[diag.rs#L926](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/diag.rs#L926)）。
重大度は `Kind` ごとに一つに決まる（`Kind::severity`、[diag.rs#L813-L815](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/diag.rs#L813-L815)）。
CFF の検証も、CharStrings の数が maxp と違えば同じ `GlyphCountMismatch` を報告する（[cff/check.rs#L541-L550](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/cff/check.rs#L541-L550)）。
仕様書は、CFF の食い違いを otvalid との照合の例外の一つに挙げている（[fonts.md#L86-L89](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/docs/specifications/fonts.md#L86-L89)）。
そのため、`GlyphCountMismatch` は、gvar の glyphCount が小さい場合だけを表す種類にはならない。

### glyphCount がグリフの数より大きいとき

glyphCount がグリフの数より大きいと、HarfBuzz はグリフの数に 1 を足した数のオフセットを、sofel は glyphCount に 1 を足した数のオフセットを読む。
グリフの数より小さい番号のグリフについては、どちらも配列の同じ先頭の部分を読むので、読み取りの結果は同じである。
sofel の表に glyphCount の分のオフセットが収まらなければ、`Gvar::new` が失敗し、検証器は今も `Truncated` の `Error` を報告する。
この場合は `Warning` の定義に合うので、変えない。
（この節は、コードを読んでの期待で、入力を作って動かしてはいない。）

### 差分 fuzz の認めた違い

認めた違いは `Allowed` の列挙に理由の名前とともに置き、今は `upstream:varstore-encoding-order` の `VarstoreEncodingOrder` の一つだけである（[fuzz-hb/src/lib.rs#L60-L73](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/fuzz-hb/src/lib.rs#L60-L73)）。
この条件は二つの出力の違う表で決まり（[#L256-L274](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/fuzz-hb/src/lib.rs#L256-L274)）、当たれば `compare_subset_results` が `Compared::Skipped` を返す（[#L205](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/fuzz-hb/src/lib.rs#L205)）。
`compare_subset` は、`valid_font` の後、すぐに sofel と HarfBuzz のサブセット化を動かす（[#L184-L191](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/fuzz-hb/src/lib.rs#L184-L191)）。

## 実装すること

### 診断の種類

- `sofel_read::Kind` に、gvar と GVAR の glyphCount がグリフの数より小さいことを表す種類 `GvarGlyphCountBelowNumGlyphs { found, expected }` を足す。
  `found` は glyphCount、`expected` はグリフの数である。
- 重大度は `Warning`、`Kind::id` は `gvar_glyph_count_below_num_glyphs` とする。
  `Kind::severity` では、`GlyphCountMismatch` と同じ `Warning` の枝に置く（[diag.rs#L926](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/diag.rs#L926)）。
- `details` は `GlyphCountMismatch` と同じく `found` と `expected` を渡す。
- 表示は「gvar has variation data for {found} glyphs, but maxp has {expected}; glyphs from {found} are not varied」の形とする。

### 検証器

- `crates/sofel-read/src/gvar.rs` の `validate_with_points` は、glyphCount がグリフの数より小さければ、オフセット 12 に `GvarGlyphCountBelowNumGlyphs` を報告し、`GlyphCountMismatch` は報告しない（[gvar.rs#L786-L797](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/gvar.rs#L786-L797)）。
  glyphCount がグリフの数より大きければ、今と同じく `GlyphCountMismatch` を報告する。
  タグが gvar でも GVAR でも同じとする。
- CFF の検証の `GlyphCountMismatch` は変えない。

### 差分 fuzz

- `fuzz-hb/src/lib.rs` の `Allowed` に、`GvarGlyphCountBelowNumGlyphs` を足す。
  注釈には、理由の名前 `warning:gvar_glyph_count_below_num_glyphs` と、「gvar か GVAR の glyphCount がグリフの数より小さく、glyphCount 以上の番号のグリフについて、HarfBuzz はグリフの数で表の外のオフセットを読み、sofel は変化なしとする（ADR 0222）」という理由を書く。
- 理由の名前の `warning:` は、元のフォントに検証器の `Warning` の種類があることで決まる認めた違いを表す。
  後ろには、その種類の識別子を続ける。
- `compare_subset` は、`valid_font` の後、サブセット化を動かす前に、検証器が元のフォントに `GvarGlyphCountBelowNumGlyphs` を一つでも報告すれば、`Ok(Compared::Skipped)` を返す。
  `Allowed` の値を元のフォントから求める関数（たとえば `allowed_source_difference(&Font) -> Option<Allowed>`）を置き、`compare_subset` から呼ぶ。
- `compare_shape` は変えない。
  「調査した事項」のとおり、このフォントのシェーピングは比べて同じだったからである。
- この種類の無いフォントの比べ方は変えない。

### 仕様書

- [docs/specifications/fonts.md](../specifications/fonts.md) の可変フォントの表の項（13 行）に、gvar と GVAR の glyphCount がグリフの数より小さければ `gvar_glyph_count_below_num_glyphs`（`Warning`）、大きければ `glyph_count_mismatch`（`Warning`）を報告することと、小さいときの読み方（sofel は glyphCount 以上の番号のグリフに変化を当てず、HarfBuzz はグリフの数で読む）を書き、この ADR へのリンクを付ける。
  読み手によって結果が変わりうるが、sofel は決まった結果で描くので、持ち主の方針により `Warning` とすることも書く。
- [docs/specifications/verification.md](../specifications/verification.md) の差分 fuzz の認めた違いの段落（[verification.md#L88-L90](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/docs/specifications/verification.md#L88-L90)）に、`warning:gvar_glyph_count_below_num_glyphs`（元のフォントに `gvar_glyph_count_below_num_glyphs` があれば、サブセット化を比べない）を足し、この ADR へのリンクを付ける。

### テストの入力

- 回帰テストの入力を `crates/sofel-read/tests/fuzz-inputs/` に置き、同じディレクトリに README.md を作って記録を書く（テスト設計を参照）。
  このディレクトリは今は無いので、ほかの ADR の実装が先に作っていなければ、新しく作る。

## 実装しないこと

- glyphCount がグリフの数より小さい gvar を、検証器の `Error` にすること。
  持ち主の方針により、sofel が決まった結果で描けるフォントを `Error` にしない（トレードオフを参照）。
- gvar の読み方を HarfBuzz に合わせて、glyphCount の代わりにグリフの数を使うこと。
  `Gvar::new` は表のバイト列とタグだけを受け取る（[gvar.rs#L31](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/gvar.rs#L31)）ので、グリフの数を渡すには、[ADR 0027](0027-variable-fonts.md) で作った gvar のビューの入口を変えることになる。
  また、表が宣言しない範囲を読むことになり、仕様の意図に沿わない。
- サブセット化で、glyphCount がグリフの数より小さい gvar を `Malformed` にすること。
  HarfBuzz はこの表で失敗しない（sanitize を通れば成功する）ので、合わせる先にならない。
  sofel は今の出力（glyphCount 以上の番号のグリフに空の変化のデータを書いた gvar）を返し続ける。
- 差分 fuzz の `compare_shape` を、このフォントで飛ばすこと。
  既定の位置では食い違わず、飛ばすとシェーピングのほかの違いまで見落とすからである。
- `GlyphCountMismatch` の表示（「charstrings」の文）を gvar 向けに直すこと。
  glyphCount が大きい gvar の `Warning` は、今の文のまま残る。
- 拡張のフォント（GLYF があるフォント）で、検証器が確かめない gvar（GVAR でないほう）の glyphCount を確かめること。
  検証器は GLYF があれば GVAR だけを確かめる（[validate.rs#L274-L275](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/validate.rs#L274-L275)）。
- インスタンス化の経路で、HarfBuzz が表の glyphCount を使う（`decompile_glyph_variations`）こととの違いを扱うこと。
- [docs/specifications/fonts.md](../specifications/fonts.md) の重大度の定義（92 行）を、持ち主の方針に合わせて書き直すこと。
  この ADR は gvar の一つの種類だけを決める。
  定義の書き直しは、持ち主の方針を明文にする別の ADR で扱う（未決事項）。

## 不変条件

I1 から I4 は、`Gvar::new` が開ける gvar か GVAR と、検証器が渡すグリフの数 `N`（MAXP があれば MAXP の、なければ maxp の値）があるフォントについて述べる。
`G` は glyphCount を指す。
「新しい診断」は、種類が `GvarGlyphCountBelowNumGlyphs` の診断を指す。
「前の実装」は、この ADR を実装する前の sofel を指す。
I7 と I8 の入力は、`Font::new` で開けて、検証器が `Error` を報告しないフォントとする。

- I1: `G < N` なら、検証器はその表のオフセット 12 に `GvarGlyphCountBelowNumGlyphs { found: G, expected: N }` をちょうど一つ報告し、その重大度は `Warning` である。
- I2: `G < N` なら、検証器はその表に `GlyphCountMismatch` を報告しない。
- I3: `G > N` なら、検証器はその表に `GlyphCountMismatch { found: G, expected: N }` を `Warning` として報告し、新しい診断を報告しない。
- I4: `G == N` なら、検証器はその表に新しい診断も `GlyphCountMismatch` も報告しない。
- I5: CFF の CharStrings の数が maxp と違うフォントでは、検証器は今と同じく `Warning` の `GlyphCountMismatch` を報告する。
- I6: どの入力でも、検証器が報告する `Error` の診断の列は、前の実装と等しい。
- I7: 新しい診断のあるフォントでは、`compare_subset` は要求によらず `Ok(Compared::Skipped)` を返す。
- I8: `compare_shape` の結果は、どのフォントでも前の実装と等しい。
  新しい診断の無いフォントでは、`compare_subset` の結果も前の実装と等しい。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `G = 0`、`N = 8`（`gvar-glyphcount0.bin`） | `Warning` の新しい診断 `{ found: 0, expected: 8 }` が一つ、`Error` なし、`compare_subset` は `Compared::Skipped`、`compare_shape` は `AB` で `Compared::Same` | I1, I2, I6, I7, I8 |
| `G = 1`、`N = 8`（`gvar-glyphcount1.bin`） | `Warning` の新しい診断 `{ found: 1, expected: 8 }` が一つ、`compare_subset` は `Compared::Skipped` | I1, I2, I7 |
| `G = N - 1`（一つ足りない） | `Warning` の新しい診断が一つ | I1, I2 |
| `G = N = 8`（`gvar-control-same.bin`、ちょうど等しい） | どちらの種類も無い、`compare_subset` は `Compared::Same` | I4, I8 |
| `G = N + 1`、オフセットが `G + 1` 個収まる（一つ多い） | `Warning` の `GlyphCountMismatch` だけ | I3 |
| `G = N + 1`、オフセットが `N + 1` 個しか収まらない | `Truncated`（`Error`、今と同じ） | I6 |
| `G = 0`、`N = 0`（グリフの無いフォント） | どちらの種類も無い | I4 |
| GVAR、`G = 0x10000`、`N = 0x10001`（MAXP の値） | `Warning` の新しい診断が一つ | I1, I2 |
| GVAR、`G = 0x10000`、`N = 3`（既存の `i03_gvar_gvar24_and_validation`） | `Warning` の `GlyphCountMismatch` だけ | I3 |
| maxp も MAXP も無い | どちらの種類も無い（今と同じ） | （範囲の外） |
| CFF の CharStrings が 3 個、maxp が 4 | `Warning` の `GlyphCountMismatch`（今と同じ） | I5 |

`G = 0` と `G = 1` と `G = N` の 3 行は、調査で `sofel-validate`、`diff_subset`、`diff_shape` を動かして今の振る舞いを確かめた（今はどれも `Warning` か診断なしで、`diff_subset` は `G < N` の 2 行で食い違いを報告し、`diff_shape` はどの行でも報告しない）。
`Compared::Skipped` の期待は、この ADR の実装の後の振る舞いで、まだ確かめていない。
ほかの行は、コードを読んでの期待である。

## 受けいれ条件

- A1: 不変条件 I1 から I8 のテストが通る。
- A2: `sofel-read` の既存のテスト（`tests/gvar.rs` と `tests/cff.rs` を含む）と、`fuzz-hb/tests/adr0205.rs` が通る。
- A3: `gvar-glyphcount0.bin` と `gvar-glyphcount1.bin` を `diff_subset` にかけると、食い違いを報告しない（認めた違いで飛ばす）。
  元の入力 `crash-fb88af59…` も同じく食い違いを報告しない。
- A4: この ADR は `Error` を足さないので、`target/testdata` のフォントに、この ADR による `Error` は出ない（I6）。
  `glyph_count_mismatch` から `gvar_glyph_count_below_num_glyphs` に変わるフォントの数と名前は、実装のときに `sofel-validate` で数え、実装のプルリクエストに書く。
  検証器の診断の識別子を照らす適合テストや記録があれば、その期待も同じプルリクエストで直す（どのテストが照らすかは未確認）。

## テスト設計

- 検証器のテストは `crates/sofel-read/tests/adr0222.rs` に置き、名前は `adr0222_i<番号>_<内容>` とする（たとえば `adr0222_i1_glyph_count_zero_is_a_warning`、`adr0222_i2_no_mismatch_warning_below_maxp`、`adr0222_i3_glyph_count_above_maxp_stays_a_mismatch`、`adr0222_i4_equal_counts_report_nothing`、`adr0222_i5_cff_charstring_count_stays_a_mismatch`、`adr0222_i6_no_new_error`）。
- 表だけの行は、`tests/gvar.rs` の `header` と同じ形で gvar と GVAR のバイト列を組み、`gvar::validate` にグリフの数を渡して確かめる。
- 再現の 3 行は、`gvar-glyphcount0.bin` から先頭の 6 バイトを除いた 1480 バイトのフォントを `crates/sofel-read/tests/fuzz-inputs/adr0222-gvar-glyph-count-zero.bin` に置き、ほかの 2 行のフォントは、テストの中で glyphCount の 2 バイト（gvar の表のオフセット 12）を 1 と 8 に書き換えて作る。
  表の目録の gvar の checksum も、調査の入力と同じく書き換えに合わせて直す。
- I6 は、境界の表の各行で、`Error` の診断の列を取り出し、前の実装の結果（実装の前に記録した列）と比べる。
- README.md には、元の fuzz の入力の名前（`crash-fb88af597804c695ea9c7a6721e6a38ac1562e67`、2706 バイト、先頭の 6 バイトは `00 00 00 00 7f 5f`）、その Base64 が 1 KB を越えるのでこのファイルを記録とすること、gvar を上の 42 バイトの表に差し替えたこと、`diff_subset` に渡すときの先頭の 6 バイト（`00 00 00 00 7f 60`）を書く。
- I5 は、`tests/cff.rs` の `glyph_count_mismatch` の既存のテスト（[tests/cff.rs#L1639](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/tests/cff.rs#L1639)）と同じ形の入力で、種類が `GlyphCountMismatch` で重大度が `Warning` であることを確かめる。
- I7 と I8 は `fuzz-hb/tests/adr0222.rs` に置く（たとえば `adr0222_i7_subset_skips_glyph_count_zero`、`adr0222_i7_subset_skips_glyph_count_one`、`adr0222_i8_shape_still_compares_glyph_count_zero`、`adr0222_i8_subset_still_compares_equal_counts`）。
  `adr0222-gvar-glyph-count-zero.bin` と、glyphCount を書き換えたフォントを、`diff_subset` の前置きと同じ要求（flags 0、グリフ 0 から 127、U+0020 から U+0080）で `compare_subset` に、`AB` で `compare_shape` にかける。
  このテストは `fuzz-hb/build-c.sh` で作る HarfBuzz を使うので、`fuzz-hb/tests/adr0205.rs` と同じ条件で動かす。
- I1 と I7 のテストを先に書き、失敗することを確かめてから実装する。
- A3 の元の入力は `fuzz-hb/artifacts/` にあり、コミットしないので、実装のときに手元で `diff_subset` にかけ、コマンドと結果を実装のプルリクエストに書く。

## トレードオフ

- 利点: 読み手によって結果が変わる gvar を、専用の種類の `Warning` として示せる。
  CFF の食い違いと、読み方の変わらない大きい glyphCount と区別できる。
- 利点: 持ち主の方針のとおり、今まで検証器を通っていたフォントは `Error` にならない。
  `sofel-validate` の終了コードは、どのフォントでも変わらない。
- 利点: 差分の fuzz は、この入力のサブセット化を名前のある認めた違いとして飛ばし、同じ根本の原因の食い違いを繰り返し報告しない。
  シェーピングは比べ続ける。
- 利点: 読み方を変えないので、`Gvar` のビューとサブセット化と輪郭の経路のコードは変わらない。
- 欠点: `sofel-validate --json` の出力に新しい `id`（`gvar_glyph_count_below_num_glyphs`）が増え、同じ入力で `glyph_count_mismatch` の代わりに出る。
  `id` を読む利用者には、出力の変化になる。
- 欠点: 差分 fuzz に、元のフォントの診断で決まる認めた違いの形が増える。
  差分 fuzz は、このフォントのサブセット化で、gvar のほかの表の違いを見つけられなくなる。
- 欠点: `Error` だけを見る利用者は、このフォントの可変の輪郭が HarfBuzz と違うことに気づかない。
- 欠点: [docs/specifications/fonts.md](../specifications/fonts.md) の重大度の定義（`Warning` は読み取りに影響しない）と、この種類が合わない。
  定義の書き直しは別の ADR に残る。
- 選ばなかった案: glyphCount がグリフの数より小さい gvar を、検証器の `Error` の新しい種類にする。
  差分 fuzz を変えずにこの入力が比べから外れるが、sofel は決まった結果で描けるので、持ち主の方針（描画できるなら `Error` にせず `Warning`）に反し、今まで検証器を通っていたフォントを `Error` にする。
- 選ばなかった案: 既存の `GlyphCountMismatch` を差分 fuzz の条件にする。
  新しい種類が要らないが、読み方の変わらない大きい glyphCount の gvar と、CFF の CharStrings の数の食い違いまで比べから外れる。
- 選ばなかった案: 差分 fuzz の中で gvar の glyphCount とグリフの数を比べ、検証器を変えない。
  `fuzz-hb/` だけで済むが、gvar に固有の食い違いを、CFF の文の `GlyphCountMismatch` のまま利用者に示すことになる。
- 選ばなかった案: 重大度を診断ごとに持たせ、`GlyphCountMismatch` を gvar のときだけ別に扱う案。
  重大度が `Kind` ごとに一つという今の約束（`Kind::severity`、[diag.rs#L813-L815](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/diag.rs#L813-L815)）を崩す。

## 参考文献

- [ADR 0022](0022-subsetting.md)：サブセット化と、壊れた表についての保証。
- [ADR 0027](0027-variable-fonts.md)：可変フォントの表のビューと検証。
- [ADR 0205](0205-differential-fuzz-against-harfbuzz.md)：HarfBuzz との差分の fuzz と、認めた違いの決め方。
- HarfBuzz 15.1.0 の [src/hb-ot-var-gvar-table.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-var-gvar-table.hh)、[src/hb-subset-table-var.cc](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-table-var.cc)。
- [OpenType の gvar 表](https://learn.microsoft.com/en-us/typography/opentype/spec/gvar)：glyphCount は「フォントのほかの場所に格納されたグリフの数と一致しなければならない」。
