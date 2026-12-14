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
