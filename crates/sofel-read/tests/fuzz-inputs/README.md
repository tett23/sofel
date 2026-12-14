# fuzz の入力

このディレクトリのファイルは、fuzz の対象が見つけた入力から作った、検証器の回帰テストの入力である。

## adr0221-fuzz-varc-region-offsets.bin

`diff_subset` の fuzz の対象が 2026-12-14 に見つけた入力（`crash-cf1a261928aebddb5ec37ee56566a87ea8bf5ad4`、2715 バイト）から、先頭の 6 バイトの設定を除いたフォント（2709 バイト）である。
除いた 6 バイトは `00 00 00 00 7f 5f` で、fuzz の対象はこれを flags 0、グリフ 0 から 127、Unicode 0x20 から 0x7F として読む。
このフォントの VARC は 984 バイト目から 276 バイトで、Coverage は空である。
SparseVarRegionList（VARC+48）の 2 番目と 3 番目の領域のオフセット 0x646D と 0x616E001C は、表の外を指す。
`tests/adr0221.rs` が、検証器が `VarcStoreOutOfBounds` を報告し、`VarcDeltaUnreadable` を報告しない（`Error` が無い）ことを確かめるのに使う（[root ADR 0221](../../../../docs/adr/0221-report-missing-variation-rows-and-broken-varc-stores.md)）。

## adr0222-gvar-glyph-count-zero.bin

差分の fuzz の `diff_subset` の対象が見つけた入力（`crash-fb88af597804c695ea9c7a6721e6a38ac1562e67`、2706 バイト、先頭の 6 バイトは `00 00 00 00 7f 5f`）をもとに作ったフォントである。
元の入力の Base64 は 1 KB を越えるので、このファイルを入力の記録とする。
元の入力のフォントの gvar を、次の 42 バイトの表に差し替えた。

```text
00010000 0008 0000 00000026 0000 0000 00000026
0000 0000 0002 0002 0002 0002 0002 0002 0002
00000004
```

版 1.0、軸 8、共有の組 0、glyphCount 0、短いオフセット、データの始まりはオフセット 38 で、グリフ 1 だけが 4 バイトのデータを持つ。
maxp のグリフの数は 8 である。
差し替えた入力（1486 バイト）から、先頭の 6 バイトの設定を除いた 1480 バイトを、このファイルに置いた。
`diff_subset` に渡すときの先頭の 6 バイトは `00 00 00 00 7f 60` で、fuzz の対象はこれを flags 0、グリフ 0 から 127、Unicode U+0020 から U+0080 として読む。
`tests/adr0222.rs` が、検証器が gvar に `gvar_glyph_count_below_num_glyphs` の `Warning` を報告することを確かめるのに使う。
`fuzz-hb/tests/adr0222.rs` が、差分の fuzz がこのフォントのサブセット化を比べず、シェーピングは比べることを確かめるのに使う（[root ADR 0222](../../../../docs/adr/0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md)）。

## adr0224-gsub-null-ligature-offset.bin

差分の fuzz の `diff_subset` の対象が見つけた入力（`crash-b74ea54030ea159206aefde9c3040010a1a8d8be`、4726 バイト、先頭の 6 バイトは `00 00 00 00 7f 5f`）と同じ形の、最小の入力から作ったフォントである。
元の入力の Base64 は 1 KB を越えるので、最小の入力をこのファイルにした。
二つのグリフ（グリフ 1 が A、グリフ 2 が B）の CFF2 のフォントに、次の 80 バイトの GSUB を足した。

```text
00010000 000a 001e 002c
0001 44464c54 0008  0004 0000  0000 ffff 0001 0000
0001 6c696761 0008  0000 0001 0000
0001 0004  0004 0000 0001 0008
0001 0012 0001 0008
0001 0000
0002 0002 0002
0001 0001 0001
```

LigatureSubst（GSUB のオフセット 56）の LigatureSet（オフセット 64）は、値が 0 の Ligature のオフセット（オフセット 66）を一つ持つ。
入力（938 バイト）から、先頭の 6 バイトの設定を除いた 932 バイトを、このファイルに置いた。
`diff_subset` に渡すときの先頭の 6 バイトは `00 00 00 00 7f 60` で、fuzz の対象はこれを flags 0、グリフ 0 から 127、Unicode U+0020 から U+0080 として読む。
`tests/adr0224.rs` が、検証器が `null_ligature_offset` の `Warning` を報告することを確かめるのに使う。
`crates/sofel-subset/tests/adr0224.rs` が、サブセット化の出力が変わらないことを、`fuzz-hb/tests/adr0224.rs` が、差分の fuzz がこのフォントのサブセット化を比べず、シェーピングは比べることを確かめるのに使う（[root ADR 0224](../../../../docs/adr/0224-report-null-ligature-offsets-as-a-warning.md)）。

## adr0229-cmap-odd-segcountx2.bin

定期の fuzz の実行 [49248959530](https://github.com/tett23/sofel/actions/runs/49248959530) で、差分の fuzz の `diff_subset` の対象が見つけた入力（`crash-0f226cd57777b8ac2342b442d7267d29c89e767e`、1574 バイト）から、先頭の 6 バイトの設定を除いたフォント（1568 バイト）である。
元の入力の Base64 は 1 KB を越えるので、このファイルを入力の記録とする。
除いた 6 バイトは `00 00 00 00 7f 5f` で、fuzz の対象はこれを flags 0、グリフ 0 から 127、Unicode U+0020 から U+007F として読む。
cmap（52 バイト）の二つの記録は、どちらもオフセット 20 の形式 4 の副表（長さ 32 バイト）を指し、その segCountX2 は 5（奇数）である。
シェーピングの入力（ADR の「組み立てた入力」）は、長さ `06 20`（1568）、読まれない 1 バイト `00`、このフォント、18 バイトのテキスト `20 21 22 23 24 25 26 41 42 43 61 62 63 30 31 32 33 7f`、終わりの `00` をつないで作る。
`fuzz-hb/tests/adr0229.rs` が、差分の fuzz がこのフォントのサブセット化を比べず、シェーピングの違いを報告しないことと、先頭の 6 バイトとこのファイルをつないだ元の入力を `check_diff_subset` に、組み立てた入力を `check_diff_shape` に渡しても panic しないことを確かめるのに使う（[root ADR 0229](../../../../docs/adr/0229-skip-odd-cmap-segcountx2-in-differential-fuzz.md)）。

## adr0228-morx-unsorted-lookup.bin

差分の fuzz の `diff_shape` の対象が、定期の fuzz の実行 49248959530 で見つけた入力（`crash-de1a99a4b261823df8e6e2a6ad3b2545b28d4263`、3149 バイト）から、フォントの部分を取り出したもの（340 バイト）である。
除いた前の 3 バイトは `01 54 00` で、fuzz の対象は先頭の 2 バイトをフォントの長さ 340 バイトとして読み、3 バイト目を読み飛ばす。
除いた後ろの 2806 バイトは、テキスト `12 4f 53 2f 32 45 41 46`、それを終える `00`、読まれない 2797 バイトである。
このフォントの morx は、noncontextual の副表を一つ持ち、その lookup（形式 2、nUnits 4）の番号 1 の行（morx+0x36）は前の行より小さく、番号 3 の行（morx+0x42）は逆さの区間である。
`tests/adr0228.rs` が、検証器がこの二つの行に `aat_lookup_not_sorted` の `Warning` を報告することを確かめるのに使う。
`fuzz-hb/tests/adr0228.rs` が、前の 3 バイト、このファイル、テキストと終わりの `00` をつないだ入力で、差分の fuzz がシェーピングの違いを認めることを確かめるのに使う（[root ADR 0228](../../../../docs/adr/0228-report-unsorted-aat-lookup-segments-as-a-warning.md)）。

## adr0226-gsub-repeated-script-tags.bin

`subset` の fuzz の対象が、定期の fuzz の実行 [49236232761](https://github.com/tett23/sofel/actions/runs/49236232761) で見つけた入力（`crash-85cb63d6b246224073b6305d8065f7f2f47e66e4`、405 バイト）から、先頭の 6 バイトの設定を除いたフォント（399 バイト）である。
除いた 6 バイトは `43 46 46 20 b4 b4` である。
このフォントの GSUB の ScriptList は 4 個の記録を持ち、タグは順に `00000000`、`00000000`、`00000000`、`64000000` で、同じタグが続く。
`fuzz/tests/adr0226.rs` が、元の 6 バイトとともに `check_subset` に渡し、panic しないことを確かめるのに使う（[root ADR 0226](../../../../docs/adr/0226-report-unsorted-layout-script-tags-as-a-warning.md)）。
