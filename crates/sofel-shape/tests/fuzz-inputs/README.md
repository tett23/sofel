# fuzz の入力

このディレクトリのファイルは、fuzz の対象が見つけた入力から作った、シェーピングの回帰テストの入力である。

## adr0239-shape-timeout.bin

定期の fuzz の実行 `49315524365` で `shape` の fuzz の対象が見つけた入力（artifact `fuzz-artifacts-shape` の `timeout-ff4e33e614b0ba62a858c322b4c56be68296e789`、13,586 バイト）である。
先頭の 3 バイトは `02 20 00` で、`check_shape` はフォント長 544 バイト、方向 LTR、クラスタ水準 `MonotoneGraphemes` として読む。
続く 544 バイトは `crates/sofel-shape/tests/shape.rs` の自作フォント（17 グリフ）をもとにした SFNT であり、72 バイトの `morx`（並べ替えの状態機械、`flags = 0xfdb0`、`verb = 0`、`next = 0`）を持つ。
残りの 13,039 バイトは入力テキストであり、`push_utf8` で 12,739 グリフになる。
`tests/adr0239.rs` と `fuzz/tests/adr0239.rs` が、この入力が 1 秒未満で完了し、出力が変わらないことを確かめるのに使う（[root ADR 0239](../../../../docs/adr/0239-avoid-redundant-aat-lookups-and-dont-advance-spin.md)）。
