# fuzz の入力

このディレクトリのファイルは、fuzz の対象が見つけた入力から作った、シェーピングの回帰テストの入力である。

## adr0239-shape-timeout.bin

定期の fuzz の実行 `49315524365` で `shape` の fuzz の対象が見つけた入力（artifact `fuzz-artifacts-shape` の `timeout-ff4e33e614b0ba62a858c322b4c56be68296e789`、13,586 バイト）である。
先頭の 3 バイトは `02 20 00` で、`check_shape` はフォント長 544 バイト、方向 LTR、クラスタ水準 `MonotoneGraphemes` として読む。
続く 544 バイトは `crates/sofel-shape/tests/shape.rs` の自作フォント（17 グリフ）をもとにした SFNT であり、72 バイトの `morx`（並べ替えの状態機械、`flags = 0xfdb0`、`verb = 0`、`next = 0`）を持つ。
残りの 13,039 バイトは入力テキストであり、`push_utf8` で 12,739 グリフになる。
`tests/adr0239.rs` と `fuzz/tests/adr0239.rs` が、この入力が 1 秒未満で完了し、出力が変わらないことを確かめるのに使う（[root ADR 0239](../../../../docs/adr/0239-avoid-redundant-aat-lookups-and-dont-advance-spin.md)）。

## adr0238-single-subst-null-coverage.bin

定期の差分 fuzz の `fuzz-hb (diff_shape)` が実行 49374219948 で見つけた入力（`crash-4fcea9028fc80bfbe8b6bb45b204faf30c25521b`、1597 バイト）から、先頭の 3 バイト `06 38 00` と末尾のテキスト `A` と終端の `00`（`41 00`）を除いたフォント（1592 バイト）である。
除いた先頭の 3 バイトは、ビッグエンディアンのフォント長 1592 と読まれない 1 バイトを表す。
このフォントは、HarfBuzz の MIT ライセンスのテストフォント `test/shape/data/in-house/fonts/4e9f0bc6a8f25b5fd3547bbc17423ce8cedb915f.ttf` に 13 バイトの変更を加えたものである。

このフォントの GSUB（ファイル先頭から 1108 バイト目、427 バイト）の lookup 4（`GSUB+180`）の副表（`GSUB+188`）は `SingleSubstFormat1` で、`coverage` オフセットが `0` である。
`crates/sofel-shape/tests/adr0238.rs` が、シェーピングで GSUB が破棄されて `[gid 1]` が返ることを確かめるのに使う。
`fuzz-hb/tests/adr0238.rs` が、先頭の 3 バイトと末尾の `41 00` をつないだ元の入力およびフォント単体を `compare_shape` に渡して `Compared::Same` になることを確かめるのに使う（[root ADR 0238](../../../../docs/adr/0238-reject-invalid-coverage-in-single-layout-sanitization.md)）。
