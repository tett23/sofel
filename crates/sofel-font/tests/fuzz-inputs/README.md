# fuzz の入力

このディレクトリのファイルは、`fuzz-hb` の `diff_shape` の対象の入力の形のままの、HarfBuzz に合わせる読み取りの回帰テストの入力である。
入力の形は、先頭の 2 バイトがフォントの長さ（ビッグエンディアン）、次の 1 バイトは読まず、その後にフォント、その後に 0 のバイトまでの UTF-8 のテキストが続く（`fuzz-hb/src/lib.rs` の `parse_shape`）。
`fuzz-hb/artifacts/` はコミットしないので、このディレクトリのファイルを入力の記録とする。

`tests/adr0220.rs` は、頭の 3 バイトの後からフォントを切り出して使う。
`fuzz-hb/tests/adr0220.rs` は、入力をそのまま `compare_shape` にかけ、HarfBuzz と同じ結果になることを確かめる。

## adr0220-fuzz-cmap-version.bin

`diff_shape` の対象が見つけた入力（`crash-bbcad6fc6cf824231e00e24becadef35a703cc24`、3177 バイト）である。
フォントは 2780 バイトで、テキストは 15 バイトである。
このフォントの cmap の版は 0x7900 で、記録は (0,3) と (3,1) の二つである。
HarfBuzz は版が 0 でない cmap を無いものとして扱う（[root ADR 0220](../../../../docs/adr/0220-read-head-and-cmap-like-harfbuzz-in-harfbuzz-views.md) の原因 1）。
`tests/adr0220.rs` の I1 のテストが、四つの文字からグリフの関数が `None` を返すことを確かめるのに使う。

## adr0220-fuzz-head-magic.bin

`diff_shape` の対象が見つけた入力（`crash-14b40871a5bb23d402a4f39ccc863923fa9a3c0d`、15392 バイト）である。
フォントは 7544 バイトで、テキストは 3 バイトである。
このフォントの head の `magicNumber` は 0xED0F3CF5 で、`unitsPerEm` は 2048 である。
hmtx は無い。
HarfBuzz は `magicNumber` が違う head を無いものとして扱い、`unitsPerEm` を 1000 とする（[root ADR 0220](../../../../docs/adr/0220-read-head-and-cmap-like-harfbuzz-in-harfbuzz-views.md) の原因 2）。
`tests/adr0220.rs` の I5 のテストが、`hb_units_per_em` が 1000 で、送り幅が 500 であることを確かめるのに使う。

## adr0220-fuzz-unsorted-records.bin

`diff_shape` の対象が見つけた入力（`crash-2f31ace51828e18aab5d88c0020eb9a786854515`、3667 バイト）である。
フォントは 2780 バイトで、テキストは 284 バイトである。
このフォントの cmap の記録は (2048,3)、(3,1) の順で、昇順に並んでいない。
HarfBuzz は記録を二分探索で引き、(3,1) を見つけ損なう（[root ADR 0220](../../../../docs/adr/0220-read-head-and-cmap-like-harfbuzz-in-harfbuzz-views.md) の原因 3）。
このフォントの head の `magicNumber` も 0x5F0F33F5 で、HarfBuzz の head の確かめを通らない。
`tests/adr0220.rs` の I2 のテストが、どの文字も引けないことを確かめるのに使う。

## adr0220-min-cmap-version.bin

[root ADR 0220](../../../../docs/adr/0220-read-head-and-cmap-like-harfbuzz-in-harfbuzz-views.md) の調査の最小の再現で、テキストは "AB" である。
フォントは head（`unitsPerEm` 2048）、hhea、hmtx、maxp、cmap を持つ。
cmap の版は 2 で、(3,1) の記録の形式 4 のサブテーブルは U+0041 と U+0042 をグリフ 1 と 2 に対応させる。
`tests/adr0220.rs` が同じフォントを組み、このファイルと等しいことと、I1 の性質を確かめる。

## adr0220-min-unsorted-records.bin

[root ADR 0220](../../../../docs/adr/0220-read-head-and-cmap-like-harfbuzz-in-harfbuzz-views.md) の調査の最小の再現で、テキストは "AB" である。
上のフォントの cmap を、版 0 で、記録が (4,3)、(3,1) の順のものに変えた。
どちらの記録の形式 4 のサブテーブルも、U+0041 と U+0042 をグリフ 1 と 2 に対応させる。
`tests/adr0220.rs` が同じフォントを組み、このファイルと等しいことと、I2 の性質を確かめる。

## adr0220-min-head-magic.bin

[root ADR 0220](../../../../docs/adr/0220-read-head-and-cmap-like-harfbuzz-in-harfbuzz-views.md) の調査の最小の再現で、テキストは "AB" である。
`adr0220-min-cmap-version.bin` のフォントから hhea と hmtx を除き、cmap の版を 0 に、head の `magicNumber` を 0x12345678 に変えた。
`tests/adr0220.rs` が同じフォントを組み、このファイルと等しいことと、I5 の性質を確かめる。
