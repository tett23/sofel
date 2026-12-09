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

## adr0022-fuzz-base-version.bin

`subset` の fuzz の対象が PR #532 の CI の実行 48312773993 で見つけた入力（artifact `fuzz-artifacts-subset` の `crash-4f805bfd80e9c169ace1df231d471fa3ef833108`、166 バイト）から、先頭の 6 バイトの設定を除いたフォントである。
除いた 6 バイトは `00 00 40 00 00 09` で、fuzz の対象はこれを flags 0、グリフ 0x4000、Unicode 0x20 から 0x29 として読む。
このフォントの BASE の版は 0xFFFF0000 である。
HarfBuzz 15.1.0 の `BASE::sanitize` はこの BASE を拒み、`hb-subset` はこのフォントのサブセット化に失敗する（BASE を除くと成功する）。
`tests/adr0022_header_sanitize.rs` が、サブセット化が BASE の `Malformed` を返すことを確かめるのに使う（[root ADR 0022](../../../../docs/adr/0022-subsetting.md)）。
