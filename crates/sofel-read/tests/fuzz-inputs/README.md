# fuzz の入力

このディレクトリのファイルは、fuzz の対象が見つけた入力から作った、検証器の回帰テストの入力である。

## adr0221-fuzz-varc-region-offsets.bin

`diff_subset` の fuzz の対象が 2026-12-14 に見つけた入力（`crash-cf1a261928aebddb5ec37ee56566a87ea8bf5ad4`、2715 バイト）から、先頭の 6 バイトの設定を除いたフォント（2709 バイト）である。
除いた 6 バイトは `00 00 00 00 7f 5f` で、fuzz の対象はこれを flags 0、グリフ 0 から 127、Unicode 0x20 から 0x7F として読む。
このフォントの VARC は 984 バイト目から 276 バイトで、Coverage は空である。
SparseVarRegionList（VARC+48）の 2 番目と 3 番目の領域のオフセット 0x646D と 0x616E001C は、表の外を指す。
`tests/adr0221.rs` が、検証器が `VarcStoreOutOfBounds` を報告し、`VarcDeltaUnreadable` を報告しない（`Error` が無い）ことを確かめるのに使う（[root ADR 0221](../../../../docs/adr/0221-report-missing-variation-rows-and-broken-varc-stores.md)）。
