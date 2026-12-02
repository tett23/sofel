# 包みの展開のテストの入力

このディレクトリのファイルは、[root ADR 0107](../../../../docs/adr/0107-container-unwrapping-outside-sofel-font.md) のテストが使う入力と期待の値である。
元のフォントは、リポジトリにある2つの合成のフォントである。
1つは `crates/sofel-bitmapfont/tests/data/mono.bdf`、もう1つは `crates/sofel-subset/tests/data/adr0061-stat-all-hb15.ttf` である。
実在のフォントを元にしたものは含まない。

包みのファイルは、macOS の `gzip`、`compress`、`bzip2` と、`sofel_woff::encode` で作った。
テストは、展開した結果を元のフォントと比べる（`tests/container.rs`）。

## mono.bdf.gz

`gzip -9 -n -c mono.bdf` の出力である。

## mono.bdf.Z

`compress mono.bdf`（UNIX compress、LZW）の出力である。

## mono.bdf.bz2

`bzip2 -9 -c mono.bdf` の出力である。

## stat.ttf.Z

`adr0061-stat-all-hb15.ttf` を `compress` で包んだ出力である。

## stat.woff

`adr0061-stat-all-hb15.ttf` を `sofel_woff::encode(&font, Format::Woff)` で包んだ出力である。

## stat.woff2

`adr0061-stat-all-hb15.ttf` を `sofel_woff::encode(&font, Format::Woff2)` で包んだ出力である。

## adr0107-i4-expected.txt

置きかえる前の `sofel-cli` の `unpack` が、`tests/support/inputs.rs` の `i4_inputs` の各入力に返した結果である。
各行は、入力の名前、`ok` か `err`、成功なら出力の長さと FNV-1a 64 ビットのハッシュ、誤りなら位置と理由を、タブで区切って並べる。
`sofel-cli` の `adr0107_i4_unpack_reference_matches_fixture` を `SOFEL_UPDATE_FIXTURE=1` で走らせると書き直す。
