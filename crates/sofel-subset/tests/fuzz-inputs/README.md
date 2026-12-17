# fuzz の入力

このディレクトリのファイルは、fuzz の対象が見つけた入力から作った、サブセット化の回帰テストの入力である。
HarfBuzz の参照出力を置く `tests/data/` とは分けて置く。
`tests/data/` のファイルは、`crates/sofel-cli/tests/validate_adr0157.rs` が検証の CLI の出力を記録と比べる入力にも使うためである。

## adr0188-fuzz-head-loc-format.bin

`subset` の fuzz の対象が PR #501 の CI で見つけた入力（`crash-668d8dc0c6f7a6e3f7a97d301823f34d99e6ef99`、251 バイト）から、先頭の 6 バイトの設定を除いたフォントである。
元の入力の Base64 は、PR #501 のコメント（https://github.com/tett23/sofel/pull/501#issuecomment-7514878731）にある。
このフォントには glyf が無く、head の `indexToLocFormat` は 0xF600（-2560）である。
`tests/adr0188.rs` が、サブセット化が head の `Malformed` を返すことを確かめるのに使う（[root ADR 0188](../../../../docs/adr/0188-reject-invalid-index-to-loc-format-in-subset.md)）。

## adr0195-fuzz-glyf-record-outside-file.bin

`subset` の fuzz の対象が PR #515 の CI の実行 48234786143 で見つけた入力（artifact `fuzz-artifacts-subset` の `crash-5a9c5dd471176f916089573d795f8ff07827eee3`、1663 バイト）から、先頭の 6 バイトの設定を除いたフォントである。
除いた 6 バイトは `00 01 00 00 2b 3b` で、fuzz の対象はこれを flags 0x1、グリフ 0 から 43、Unicode 0x20 から 0x5B として読む。
CI の artifact は保持の期限で消えるので、このファイルを入力の記録とする。
このフォントの glyf と GLYF の記録の範囲はファイルの外を指し、loca の記録は無く、head の `indexToLocFormat` は 1 である。
`tests/adr0195.rs` が、出力の head の `indexToLocFormat` が出力の loca の形と一致することを確かめるのに使う（[root ADR 0195](../../../../docs/adr/0195-subset-head-skips-by-outline-record.md)）。

## adr0022-fuzz-truncated-script-list.bin

`subset` の fuzz の対象が見つけた入力（`crash-dbee9c4dc8339b1fb42efff0ad240990db597786`、265 バイト）から、先頭の 6 バイトの設定を除いたフォントである。
除いた 6 バイトは `69 c7 00 8c 00 00` で、fuzz の対象はこれを flags 0x69C7、グリフ 140、Unicode 0x20 として読む。
このフォントの GSUB は 110 バイトで、オフセット 15 の ScriptList の数は 99 であり、記録が表に収まらない。
HarfBuzz 15.1.0 の `GSUBGPOS::sanitize` はこの GSUB を拒み、`hb-subset` はこのフォントのサブセット化に失敗する。
`tests/adr0022_layout_sanitize.rs` が、サブセット化が GSUB の `Malformed` を返すことを確かめるのに使う（[root ADR 0022](../../../../docs/adr/0022-subsetting.md)）。

## adr0022-fuzz-post-version.bin

`subset` の fuzz の対象が PR #531 の CI の実行 48306078473 で見つけた入力（artifact `fuzz-artifacts-subset` の `crash-b41e4b01518cdcbd79b11b76e35d1460c4cc6346`、424 バイト）から、先頭の 6 バイトの設定を除いたフォントである。
除いた 6 バイトは `f6 00 00 00 00 00` で、fuzz の対象はこれを flags 0x7600、軸の固定、グリフ 0、Unicode 0x20 として読む。
このフォントの post の版は 0xFFFFFFFF である。
HarfBuzz 15.1.0 の `post::sanitize` はこの post を拒み、`hb-subset` はこのフォントのサブセット化に失敗する。
`tests/adr0022_post_sanitize.rs` が、サブセット化が失敗することを確かめるのに使う（[root ADR 0022](../../../../docs/adr/0022-subsetting.md)）。

## adr0022-fuzz-base-version.bin

`subset` の fuzz の対象が PR #532 の CI の実行 48312773993 で見つけた入力（artifact `fuzz-artifacts-subset` の `crash-4f805bfd80e9c169ace1df231d471fa3ef833108`、166 バイト）から、先頭の 6 バイトの設定を除いたフォントである。
除いた 6 バイトは `00 00 40 00 00 09` で、fuzz の対象はこれを flags 0、グリフ 0x4000、Unicode 0x20 から 0x29 として読む。
このフォントの BASE の版は 0xFFFF0000 である。
HarfBuzz 15.1.0 の `BASE::sanitize` はこの BASE を拒み、`hb-subset` はこのフォントのサブセット化に失敗する（BASE を除くと成功する）。
`tests/adr0022_header_sanitize.rs` が、サブセット化が BASE の `Malformed` を返すことを確かめるのに使う（[root ADR 0022](../../../../docs/adr/0022-subsetting.md)）。

## adr0022-fuzz-vorg-duplicates.bin

`subset` の fuzz の対象が PR #532 の CI の実行 48328271725 で見つけた入力（artifact `fuzz-artifacts-subset` の `crash-074f693ab70e2169277a10b8b5a8edbf53868c5e`、176 バイト）から、先頭の 6 バイトの設定を除いたフォントである。
除いた 6 バイトは `5b fe 43 42 55 43` で、fuzz の対象はこれを flags 0x5BFE（`RETAIN_GIDS` を含む）、グリフ 0x4342 から 0x4397、Unicode 0x20 から 0x63 として読む。
このフォントの VORG は、グリフ 0 の記録を 2 つ持つ。
HarfBuzz 15.1.0 の `VORG::sanitize` は記録の並びを確かめず、`hb-subset` は残したグリフの記録をそのまま書くので、出力の VORG もグリフ 0 の記録を 2 つ持つ。
`tests/adr0022_glyph_records.rs` が、出力が検証器の `Error` を出さず、HarfBuzz の二分探索が見つける記録だけを持つことを確かめるのに使う（[root ADR 0022](../../../../docs/adr/0022-subsetting.md)）。

## adr0212-fuzz-base-tag-list.bin

`subset` の fuzz の対象が手元の `sh fuzz/run.sh subset 600` で見つけた入力（`crash-8bf1378bca19c1b1efb739c93725120825a9790f`、586 バイト）から、先頭の 6 バイトの設定を除いたフォントである。
元の入力の Base64 は、[root ADR 0212](../../../../docs/adr/0212-reject-base-axis-subtables-that-do-not-sanitize.md) にある。
除いた 6 バイトは `f6 50 50 f8 00 00` で、fuzz の対象はこれを flags 0x7650、全軸の固定（fvar が無いので元の入力のまま）、グリフ 20728、Unicode 0x20 として読む。
このフォントの BASE は 79 バイトで、横の Axis の BaseTagList の件数 70 の配列が表に収まらず、BaseScriptList のオフセットは表の外を指す。
HarfBuzz 15.1.0 の `BASE::sanitize` は、この形の BASE を拒む。
`tests/adr0212.rs` が、サブセット化が BASE の `Malformed` を返すことを確かめるのに使う（[root ADR 0212](../../../../docs/adr/0212-reject-base-axis-subtables-that-do-not-sanitize.md)）。

## adr0215-fuzz-head-magic.bin

`subset` の fuzz の対象が手元の実行で見つけた入力（`crash-474f526f737c6e075e265288b6dc2d154bf2f650`、2138 バイト）から、先頭の 6 バイトの設定を除いたフォントである。
元の入力の Base64 は 1 KB を越えるので、このファイルを入力の記録とする。
除いた 6 バイトは `00 00 00 01 01 10` で、fuzz の対象はこれを flags 0、全軸の固定なし、グリフ 1 から 2、Unicode 0x20 から 0x30 として読む。
このフォントの head の `magicNumber` は 0x0328100A で、`indexToLocFormat` は 0xFFFF である。
HarfBuzz 15.1.0 の `head::sanitize` はこの head を拒み、`hb-subset` はこのフォントのサブセット化に失敗する。
`tests/adr0215.rs` が、glyf の処理が head の `Malformed` を返すことを確かめるのに使う（[root ADR 0215](../../../../docs/adr/0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md)）。

## adr0216-fuzz-truncated-glyphs.bin

`subset` の fuzz の対象が手元の実行で見つけた入力（`crash-9fae70de7236cc110e9640c034acb276730dc27d`、2138 バイト）から、先頭の 6 バイトの設定を除いたフォントである。
元の入力の Base64 は 1 KB を越えるので、このファイルを入力の記録とする。
除いた 6 バイトは `00 00 00 01 01 10` で、fuzz の対象はこれを flags 0、全軸の固定なし、グリフ 1 から 2、Unicode 0x20 から 0x30 として読む。
このフォントのグリフ 1 と 2 は検証器の `Error` を持ち、HarfBuzz 15.1.0 の `hb-subset` はそれを写して成功する。
`tests/adr0216.rs` が、壊れたグリフを残すときに glyf の `Malformed` を返すことと、残さないときに出力を返すことを確かめるのに使う。`fuzz/tests/adr0216.rs` は、元の入力の全体を `check_subset` に通す（[root ADR 0216](../../../../docs/adr/0216-reject-broken-kept-glyphs-in-glyf-subset.md)）。

## adr0219-fuzz-cff2-*.bin（置かない）

[root ADR 0219](../../../../docs/adr/0219-copy-cff2-charstrings-verbatim-without-subroutine-calls.md) は、`diff_subset` の fuzz の対象が見つけた二つの入力を、このディレクトリに `adr0219-fuzz-cff2-reserved-operator.bin` と `adr0219-fuzz-cff2-nested-delta.bin` として置くと決めた。
しかし、二つとも HarfBuzz のテストのフォントそのものか、それをわずかに変えたものだった。
HarfBuzz の `COPYING` は HarfBuzz の全体に Old MIT を当て、`test/COPYING` は OFL 1.1 が「多くの」フォントに当てはまるとだけ述べる。
どちらのフォントのライセンスも確かめられないので、[root ADR 0002](../../../../docs/adr/0002-license-and-reuse.md) と [root ADR 0088](../../../../docs/adr/0088-synthetic-test-fixtures.md) に従い、ファイルを置かない。
`tests/adr0219.rs` は、`scripts/fetch-testdata.sh` が取得する固定版の HarfBuzz（コミット `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`）のフォントから、二つの入力をテストの中で作る。
テストのデータが無ければテストを飛ばし、`SOFEL_REQUIRE_TESTDATA` を設定すれば失敗する。
`target/hb-dump/hb-dump`（`SOFEL_HB_DUMP` で変えられる）があれば、`hb-dump --subset --gids=0-127 --unicodes=20-7f` の出力とも比べる。

- `crash-1e107c55f87b9e6d596a7b580539166ba1bd8f28`（7102 バイト）：先頭の 6 バイト `00 00 00 00 7f 5f` を除いた 7096 バイトのフォントは、`test/api/fonts/AdobeVFPrototype-Subset.otf` と 12 バイトだけ違う。
  テストは、その 12 バイトの位置と値（`RESERVED_PATCH`）を元のフォントに書いて作る。
  グリフ `dollar` の charstring は、13 個の数と予約の演算子 9 で終わる。
  `adr0219_i2_fuzz_reserved_operator_matches_harfbuzz` が I2 に使う。
- `crash-4905084250fd08fdf25ce6ffdb6171056c77ffd5`（858 バイト）：同じ 6 バイトを除いた 852 バイトのフォントは、`test/api/fonts/cff2-nested-delta.otf` とバイト単位で等しい。
  グリフ `A` は入れ子の既定値を、グリフ `B` は入れ子の差分を持つ。
  `adr0219_i1_i2_fuzz_nested_delta_matches_harfbuzz` が I1 と I2 に、`adr0219_i3_fuzz_nested_delta_desubroutinize_is_unsupported` が I3 に使う。

## adr0223-fuzz-zero-length-glyf.bin

差分の fuzz の `diff_subset` の対象が見つけた入力（`crash-7392c2e8df0fc1ba91957f75d26e01eabefdbd09`、322 バイト）から、先頭の 6 バイトの設定を除いた 316 バイトのフォントである。
除いた 6 バイトは `00 00 00 00 7f 5f` で、fuzz の対象はこれを flags 0、グリフ 0 から 127、Unicode U+0020 から U+007F として読む。
このフォントの glyf の記録の長さは 0 で、loca の要素はすべて 0 である。
HarfBuzz 15.1.0 は長さ 0 の表を sanitize の失敗と同じく扱い、このフォントのサブセット化に失敗する。
フォントの Base64 は次のとおりである。

```text
AAEAAAAHAEAAAgAwY21hcAAMAHMAAAB8AAAANGdseWYAAAAAAAAAsAAAAABoZWFkCnwWAQAAALAAAAA2aGhlYQ/hB1YAAADoAAAAJGhtdHgE5AAtAAABDAAAAAhsb2NhAAAAAAAAARQAAAAGbWF4cAAWATAAAAEcAAAAIAAAAAIAAAADAAAAFAADAAEAAAAUAAQAIAAAAAQABAABAAAAIP//AAAAIP///+EAAQAAAAAAAQAAAAYAAJT6eFxfDzz1AAsIAAAAAADQj2fMAAAAANCPZ8z7UvvHDucFpQAAAAgAAgAAAAAAAAABAAAFpfvHAAAO4vtS/KoO5wABAAAAAAAAAAAAAAAAAAAAAgK0AC0CMAAAAAAAAAAAAAAAAQAAAAIAvAALAHEABgABAAAAAQAAAAAAAAAAAAIAAQ==
```

`tests/adr0223.rs` が、サブセット化が glyf の `Malformed` を返すことを確かめるのに使う（[root ADR 0223](../../../../docs/adr/0223-reject-zero-length-glyf-in-subset.md)）。
`fuzz-hb/tests/adr0223.rs` が、差分の fuzz がこの入力で食い違いを報告しないことを確かめるのに使う。

## adr0223-fuzz-zero-length-glyf-two-loca.bin

差分の fuzz の `diff_subset` の対象が見つけた入力（`crash-7ae746d7d604e0ae7c776717e2245ed501272b4e`、1462 バイト）から、先頭の 6 バイトの設定（`00 00 00 00 7f 5f`）を除いたフォントである。
元の入力の Base64 は 1 KB を越えるので、このファイルを入力の記録とする。
glyf の記録の長さは 0 で、loca は 2 個の 0 である。
`tests/adr0223.rs` と `fuzz-hb/tests/adr0223.rs` が、`adr0223-fuzz-zero-length-glyf.bin` と同じく使う（[root ADR 0223](../../../../docs/adr/0223-reject-zero-length-glyf-in-subset.md)）。

## adr0223-fuzz-zero-length-glyf-three-loca.bin

差分の fuzz の `diff_subset` の対象が見つけた入力（`crash-f90bf7f85640b00c4e6f7241f70943d225179a25`、1554 バイト）から、先頭の 6 バイトの設定（`00 00 00 00 7f 5f`）を除いたフォントである。
元の入力の Base64 は 1 KB を越えるので、このファイルを入力の記録とする。
glyf の記録の長さは 0 で、loca は 3 個の 0 である。
`tests/adr0223.rs` と `fuzz-hb/tests/adr0223.rs` が、`adr0223-fuzz-zero-length-glyf.bin` と同じく使う（[root ADR 0223](../../../../docs/adr/0223-reject-zero-length-glyf-in-subset.md)）。

## adr0236-fuzz-gdef-subtable.bin

定期の fuzz の `subset` の対象が見つけた 3 件の同じ失敗のうち、実行 49307932960 の入力（`crash-a56606ecc2bea8d87b690df4cbf5581d59f87029`、227 バイト）から、先頭の 6 バイトの設定（`d3 97 98 b4 b4 b4`）を除いた 221 バイトのフォントである。
このフォントの GDEF は長さ 200 バイトで、`LigCaretList` と `MarkAttachClassDef` のオフセットが表の外を指し、`AttachList` の `attachPointCount`（21333）と `Coverage` の件数が表に収まらない。
HarfBuzz 15.1.0 の `GDEF::sanitize` はこの GDEF を拒み、`hb-subset` はこのフォントのサブセット化に失敗する。
`tests/adr0236.rs` が、サブセット化が GDEF の `Malformed` を返すことを確かめるのに使う（[root ADR 0236](../../../../docs/adr/0236-sanitize-gdef-subtables-in-subset.md)）。
`fuzz/tests/adr0236.rs` は、元の入力の全体を `check_subset` に通す。

## adr0234-fuzz-cpal-zero-offset.bin

定期の差分 fuzz の `fuzz-hb (diff_subset)` が実行 `49315524365` で見つけた入力（`crash-610dc001e956680c070e37e748e1f65abf982d57`、2562 バイト）から、`COLR` と `CPAL` の構造を抽出して最小の合成フォント（256 バイト、表は `COLR`、`CPAL`、`head`、`maxp`）に縮小した入力である。
元の入力から除いた先頭の 6 バイトは `00 00 00 00 7f 5f` で、fuzz の対象はこれを flags 0、グリフ 0 から 127、Unicode U+0020 から U+007F として読む。
`crash-610dc001` と実行 `49374219948` の `crash-ba70238654b04ae6f126a1d45bf56de9d3d69e36` はライセンスを確かめられない HarfBuzz のテスト用フォントを数バイト変えたものなので、ファイルとして置かずに同じ構造を合成したこの入力を置く。
このフォントの `CPAL`（版 1、76 バイト、5 色、2 パレット、10 記録）は `colorRecordsArrayOffset` が 0、開始番号が 9216 と 5、`paletteFlags`（オフセット 28）が `[1, 2]` である。
`tests/adr0234.rs` の `adr0234_i1_cpal_color_records_at_zero_offset` と `fuzz-hb/tests/adr0234.rs` の `adr0234_a3_diff_subset_matches_harfbuzz` が、パレット 1 の色の記録が `CPAL` の先頭から読まれて 76 バイトの出力になり、HarfBuzz と一致することを確かめるのに使う（[root ADR 0234](../../../../docs/adr/0234-read-cpal-color-records-at-zero-offset-in-subset.md)）。

## adr0235-fuzz-cff2-subr-endchar.bin

定期の差分 fuzz の `diff_subset` の対象が実行 `49307932960` で見つけた入力（`crash-b79a0a23024d509256d8f90f9ccc59362a269b2b`、4390 バイト）の最小の再現として、一から組んだ 356 バイトのフォントである。
元の入力のフォント（先頭の 6 バイト `00 00 00 00 7f 5f` を除いた 4384 バイト）は、HarfBuzz のテストのフォント `test/api/fonts/AdobeVFPrototype.ac.nohints.otf` と 6 バイト（`name` 内のオフセット 1928 から 1931 と、`CFF2` 内のオフセット 3714 と 3754）だけ違う。
元のフォントのライセンスを確かめられないので、元のフォントを改変したファイルは置かない（[root ADR 0002](../../../../docs/adr/0002-license-and-reuse.md)、[root ADR 0088](../../../../docs/adr/0088-synthetic-test-fixtures.md)）。
代わりに、`fuzz-hb/tests/adr0235.rs` は `scripts/fetch-testdata.sh` が取得する固定版の `AdobeVFPrototype.ac.nohints.otf` にその 6 バイトを書いて `crash-b79a0a23` を再現し、このファイルもあわせて比べる。

このファイルは `crates/sofel-subset/tests/adr0235.rs` の `synthetic_fuzz_subr_endchar` と同じバイト列で、グリフ 1 がローカルサブルーチン 0 を呼び、ローカルサブルーチン 0 が `0 0 rmoveto 100 hlineto endchar` の後ろに到達しない `50 hlineto` と予約演算子 `2` を持つ。
`crates/sofel-subset/tests/adr0235.rs` と `fuzz-hb/tests/adr0235.rs` が使う（[root ADR 0235](../../../../docs/adr/0235-stop-cff2-subroutine-trace-at-return-or-endchar.md)）。
