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

## adr0218-diff-subset-duplicate-hmtx.bin

差分の fuzz の `diff_subset` の対象が 2026-12-14 に見つけた入力（`crash-a91159cac476df0bc928c4e2f3480ed241e83c8d`、11399 バイト）から、先頭の 6 バイトの設定 `00 00 00 00 7f 5f` を除いたフォント（11393 バイト）である。
fuzz の対象は、この 6 バイトを flags 0、グリフ 0 から 127、Unicode U+0020 から U+007F として読む。
表の目録の記録は 22 個で、`hmtx` を番号 13 と 16 に持ち、番号 14 の `head` で昇順でなくなる。
HarfBuzz の二分の引きでは、`hmtx` が番号 16 の記録になり、`head` と `hhea` は見つからない（線形の引きでは番号 13、14、15）。
検証器は、目録の Warning として `records_not_sorted`（番号 14、オフセット 236）だけを報告し、`Error` を報告しない。
`tests/adr0218.rs` が、この目録の Warning と `Error` が無いことを確かめるのに、`fuzz-hb/tests/adr0218.rs` が、差分の fuzz がこのフォントのサブセット化もシェーピングも比べないことを確かめるのに使う（[root ADR 0218](../../../../docs/adr/0218-skip-unsorted-table-directories-in-differential-fuzz.md)）。

## adr0218-diff-shape-cmap-missed.bin

差分の fuzz の `diff_shape` の対象が 2026-12-14 に見つけた入力（`crash-e389ebf1e2ca48c47b4557ec7b5d196131d0cf0e`、4101 バイト）から、先頭の 3 バイト `10 00 00` と、フォントの後ろの 2 バイト（テキスト `A` と 0）を除いたフォント（4096 バイト）である。
表の目録の記録は 17 個で、番号 12 の知らないタグ `Vea\x07` で昇順でなくなる。
HarfBuzz の二分の引きでは、`cmap`、`fvar`、`head`、`Vea\x07` が見つからない（線形の引きでは番号 9 から 12）。
検証器は、目録の Warning として `records_not_sorted`（番号 12、オフセット 204）だけを報告し、`Error` を報告しない。
`tests/adr0218.rs` が、この目録の Warning と `Error` が無いことを確かめるのに、`fuzz-hb/tests/adr0218.rs` が、差分の fuzz がこのフォントを元の入力のテキスト `A` でも比べないことを確かめるのに使う（[root ADR 0218](../../../../docs/adr/0218-skip-unsorted-table-directories-in-differential-fuzz.md)）。

## adr0218-diff-shape-head-missed.bin

差分の fuzz の `diff_shape` の対象が見つけた入力（`crash-e4e9e3c2499397e0afd36ac050d71bcb97dea348`、3593 バイト）から、先頭の 3 バイト `0e 04 00` と、フォントの後ろの 2 バイト（テキスト `A` と 0）を除いたフォント（3588 バイト）である。
表の目録の記録は 19 個で、番号 14 のタグ `DFF ` で昇順でなくなる。
HarfBuzz の二分の引きでは、`head`、`hhea`、`hmtx`、`loca`、`DFF ` が見つからない（線形の引きでは番号 10 から 14）。
検証器は、目録の Warning として `records_not_sorted`（番号 14、オフセット 236）だけを報告し、`Error` を報告しない。
`tests/adr0218.rs` が、この目録の Warning と `Error` が無いことを確かめるのに、`fuzz-hb/tests/adr0218.rs` が、差分の fuzz がこのフォントを元の入力のテキスト `A` でも比べないことを確かめるのに使う（[root ADR 0218](../../../../docs/adr/0218-skip-unsorted-table-directories-in-differential-fuzz.md)）。

## adr0225 の fuzz の入力（ファイルを置かない）

`diff_subset` の fuzz の対象が 2026-12-14 に見つけた入力 `crash-8ef78bd91051a93d208225cabefc136c4159be43`（1006 バイト）から、先頭の 6 バイト `00 00 00 00 7f 5f` を除いたフォント（1000 バイト）である。
fuzz の対象は、この 6 バイトを flags 0、グリフ 0 から 127、Unicode U+0020 から U+007F として読む。
このフォントは、HarfBuzz のテストのフォント `test/api/fonts/colr-null-store-sentinel-map.ttf` と 17 バイトだけが違う。
違うのは、OS/2 の 1 バイト（ファイルのオフセット 400、ulUnicodeRange4 の中）、name の文字列の 8 バイト（653 から 660）、COLR の DeltaSetIndexMap の項目 0 と 1 の 8 バイト（880 から 887）である。
元のフォントのライセンスを確かめられないので、このフォントはファイルとして置かない。

COLR は 768 バイト目から 152 バイトで、ItemVariationStore のオフセットは 0、DeltaSetIndexMap は COLR+108 にある（形式 0、`entryFormat` 0x3F、10 項目）。
元のフォントでは 10 項目のすべてが 0xFFFFFFFF で、fuzz の入力では項目 0 が (256, 0)、項目 1 が (0, 364) を指す。
テストは、`scripts/fetch-testdata.sh` が取得する固定版の元のフォントに、次の 8 バイトを書いて作る。

| オフセット | 元の値 | 書く値 |
| --- | --- | --- |
| 880 から 883 | `ff ff ff ff` | `01 00 00 00`（項目 0、(256, 0)） |
| 884 から 887 | `ff ff ff ff` | `00 00 01 6c`（項目 1、(0, 364)） |

OS/2 と name の 9 バイトは、テストでは書かない。
実装の時に元の入力を取得できず、その値が分からなかったからである。
この 9 バイトは COLR の外にあり、COLR の確かめもサブセット化の COLR の扱いも読まない。

`tests/adr0225.rs` が、検証器が COLR+60 に `variation_index_without_store` を二つ報告することを確かめるのに使う。
`crates/sofel-subset/tests/adr0225.rs` が、サブセット化が今と同じく `Malformed` を返すことを、`fuzz-hb/tests/adr0225.rs` が、差分の fuzz がこのフォントの違いを比べないことを確かめるのに使う（[root ADR 0225](../../../../docs/adr/0225-report-colr-variation-indices-without-a-store.md)）。

## adr0227-avar-without-zero-map.bin

差分の fuzz の `diff_shape` の対象が、定期の fuzz の実行 [49236232761](https://github.com/tett23/sofel/actions/runs/49236232761) で見つけた入力（`crash-046ca2c4e084ee58ae6baadd61c08c0b6b138906`、2353 バイト）から、フォントの部分（2348 バイト）だけを取り出したものである。
元の入力の Base64 は 1 KB を越えるので、このファイルを入力の記録とする。
除いた前の 3 バイトは `09 2c 00` で、fuzz の対象はこれをフォントの長さ 2348（ビッグエンディアン）と、読まない 1 バイトとして読む。
除いた後ろの 2 バイトは `41 00` で、テキスト `A` と、その終わりの 0 である。
このフォントの avar（版 2）の軸 0 の segment map は、0 を 0 に写す写しを持たず、番号 3 の写しの fromCoordinate と toCoordinate は番号 2 より小さい。
`tests/adr0227.rs` が、検証器が軸 0 に `avar_segment_map_invalid` の `Warning` を三つ報告することを確かめるのに使う。
`fuzz-hb/tests/adr0227.rs` が、前後のバイトを戻した入力で、差分の fuzz がこのフォントのシェーピングの違いを認め、`check_diff_shape` が戻ることを確かめるのに使う（[root ADR 0227](../../../../docs/adr/0227-report-invalid-avar-segment-maps-as-a-warning.md)）。

## adr0231-varc-coverage-not-sorted.bin

差分の fuzz の `diff_subset` の対象が、手元の実行（`sh fuzz-hb/run.sh --seeds diff_subset 600`）で見つけた入力（`crash-d44a488c732cae8baa55a7d2fb8dec33b7d687e5`、8954 バイト）から、先頭の 6 バイトの設定を除いたフォント（8948 バイト）である。
除いた 6 バイトは `00 00 00 00 7f 5f` で、fuzz の対象はこれを flags 0、グリフ 0 から 127、Unicode U+0020 から U+007F として読む。
このフォントの VARC は 1872 バイト目から 3174 バイトで、Coverage は VARC+0x18（ファイルの 1896 バイト目）にある。
Coverage は形式 1、count 4、glyphArray は [1, 2, 219, 7] で、番号 3 の 7（VARC+0x22）は番号 2 の 219 より小さい。
`tests/adr0231.rs` が、検証器が番号 3 に `varc_coverage_not_sorted` の `Warning` を一つ報告することを確かめるのに使う。
`crates/sofel-subset/tests/adr0231.rs` が、サブセット化が今のとおり `Malformed`（VARC）を返すことを、`fuzz-hb/tests/adr0231.rs` が、差分の fuzz がこのフォントの違いを `warning:warned_variation_reference` として認め、先頭の 6 バイトとこのファイルをつないだ元の入力を `check_diff_subset` に渡しても panic しないことを確かめるのに使う（[root ADR 0231](../../../../docs/adr/0231-report-unsorted-varc-coverage-as-a-warning.md)）。
