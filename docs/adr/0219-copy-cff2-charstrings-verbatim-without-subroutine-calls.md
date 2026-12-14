# ADR 0219: 軸を指定しない CFF2 のサブセット化で、サブルーチンを呼ばないグリフの charstring もそのまま写す

Status: accepted-pending

## 文脈

[ADR 0205](0205-differential-fuzz-against-harfbuzz.md) の差分 fuzz の対象 `diff_subset` が、CFF2 の charstring で HarfBuzz 15.1.0 と出力の違う入力を二つ見つけた。
`crash-1e107c55f87b9e6d596a7b580539166ba1bd8f28`（7102 バイト）と `crash-4905084250fd08fdf25ce6ffdb6171056c77ffd5`（858 バイト）である。
この ADR の「検証器」は `sofel_read::validate::sfnt` を指し、その診断のうち `Severity::Error` のものを「`Error`」と呼ぶ。
どちらのフォントにも、検証器は `Error` を報告しない。
[ADR 0022](0022-subsetting.md) は、壊れていない表について HarfBuzz とのバイト単位の一致を求める（[0022-subsetting.md#L55](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/docs/adr/0022-subsetting.md#L55)）。
したがって、この二つの違いは sofel の誤りである。

この ADR では、次の言葉を使う。

- **インスタンス化なし**：軸を一つも指定しない入力を指す（sofel の `plan.var.n.normalized_coords` が空、HarfBuzz の `plan->normalized_coords` が空）。
- **保つ経路**：サブルーチンを残し、charstring のバイト列を写して、呼び出しの番号だけを書き直す経路を指す。
  sofel では `keep_subrs` と `rewrite_calls`、HarfBuzz では `cff2_subr_subsetter_t` である。
- **展開の経路**：サブルーチンを展開し、すべての数を符号化しなおす経路を指す。
  sofel では `cs2::Flatten`、HarfBuzz では `subr_flattener_t` と `cff2_cs_opset_flatten_t` である。
- **入れ子の差分**：`blend` の差分の引数に、まだ解決していない別の `blend` の結果を使う形を指す。

HarfBuzz は、インスタンス化なしで `DESUBROUTINIZE` の無い入力を、サブルーチンを呼ぶかどうかに関わらず、いつも保つ経路で書く。
sofel は、残すグリフのどれかがサブルーチンを呼ぶときだけ保つ経路を使い、どれも呼ばないときは展開の経路で書く。
展開の経路は数を最短の形で符号化しなおすので、入力の charstring が最短でない数や予約の演算子を含むと、HarfBuzz と出力が分かれる。
さらに、入れ子の差分を持つグリフでは、sofel の展開の経路が内側の差分を捨て、軸の既定でない位置で輪郭が変わる。

この ADR は、二つを決める。
一つめに、インスタンス化なしで `DESUBROUTINIZE` の無い入力では、サブルーチンを呼ぶグリフが無くても保つ経路を使う。
二つめに、インスタンス化なしで `DESUBROUTINIZE` のある入力で、残すグリフが入れ子の差分を持つとき、`SubsetError::Unsupported { tag: CFF2 }` を返す。
HarfBuzz は、この入力でサブセット化に失敗する。

## 調査した事項

sofel はコミット `540ecde6a0fd3589bcf5994236ada90f2ff15f76` で読み、この節の sofel へのリンクはこのコミットを指す。
HarfBuzz は 15.1.0（`testdata.lock` のコミット `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`）で読んだ。
動かしたのは、`fuzz-hb` の `diff_subset` のビルドである。
`diff_subset` は入力の先頭 6 バイトを、flags（2 バイト、最上位のビットは全軸の固定）、最初のグリフ（2 バイト）、グリフの数から 1 を引いた値（下位 7 ビット）、最後の Unicode の U+0020 からの差（1 バイト）として読む（[fuzz-hb/src/lib.rs#L93-L106](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/fuzz-hb/src/lib.rs#L93-L106)）。
sofel が誤りを返し HarfBuzz も失敗すれば、比べた結果は一致である（[fuzz-hb/src/lib.rs#L202](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/fuzz-hb/src/lib.rs#L202)）。

### HarfBuzz の経路の選び方

`cff2_subset_plan::create` は、`DESUBROUTINIZE` があるか、軸の指定があるときだけ `desubroutinize` を真にする（[hb-subset-cff2.cc#L1180-L1186](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-cff2.cc#L1180-L1186)）。
`desubroutinize` が偽なら、サブルーチンの有無を見ずに `cff2_subr_subsetter_t` で書く（[hb-subset-cff2.cc#L1302-L1315](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-cff2.cc#L1302-L1315)）。
軸の指定が無く `DESUBROUTINIZE` があるときは、`subr_flattener_t` で展開する（[hb-subset-cff2.cc#L1292-L1300](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-cff2.cc#L1292-L1300)）。

保つ経路は、解析した字句のバイト列を元の charstring から指し、書くときにそのまま写す（[hb-subset-cff-common.hh#L481-L524](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-cff-common.hh#L481-L524)）。
`encode_str` は、呼び出しの番号だけを新しい番号で符号化し、ほかの字句は `copy_str` で写す（[hb-subset-cff-common.hh#L1265-L1312](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-cff-common.hh#L1265-L1312)）。
`NO_HINTING` のときは、ヒントの字句を写さず、ヒントとともに除いた先頭の `vsindex` だけを符号化しなおして先頭に書く（同じ箇所の L1270-L1277）。
したがって、`NO_HINTING` の無いとき、呼び出しの無い charstring は元のバイト列のまま出力に写る。

### sofel の経路の選び方

`create` は、1 回目の走査で、残すグリフのどれかがサブルーチンを呼んだかを `called` に集める（[cff2.rs#L605-L627](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/cff/cff2.rs#L605-L627)）。
2 回目の走査で、すべてのグリフを `Flatten` で展開して `charstrings` に書く（[cff2.rs#L641-L677](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/cff/cff2.rs#L641-L677)）。
`Flatten` は、数を `encode_num_cs` で符号化しなおす（[cs2.rs#L1185-L1275](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/cff/cs2.rs#L1185-L1275)、[cs.rs#L494-L506](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/cff/cs.rs#L494-L506)）。
`called && keep_variations && !DESUBROUTINIZE` のときだけ、`keep_subrs` の結果で `charstrings` を置き換える（[cff2.rs#L686-L707](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/cff/cff2.rs#L686-L707)）。
`keep_variations` は、正規化した座標が空のとき、つまりインスタンス化なしのときに真である（[cff2.rs#L590](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/cff/cff2.rs#L590)）。
`keep_subrs` と `rewrite_calls` は、呼び出しの位置と、除くヒントの範囲のほかは、元のバイト列を写す（[cff2.rs#L153-L192](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/cff/cff2.rs#L153-L192)、[#L209](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/cff/cff2.rs#L209)）。

仕様書の `Plan::execute` の項も、この分け方を書いている（[docs/specifications/subsetting.md#L49](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/docs/specifications/subsetting.md#L49)、[#L52](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/docs/specifications/subsetting.md#L52)）。
この分け方を決めた ADR は、`docs/adr/` に見つからなかった。

### 分かれる入力

二つの入力から、最小の入力を作った。
どれも、軸 `wght` と `wdth`（0 から 1、既定 0）、領域が二つの VariationStore、サブルーチンの無い CFF2 を持つ 836 から 852 バイトのフォントで、グリフ 1（`A`）か 2（`B`）の charstring だけを替えてある。
先頭の 6 バイトは `00 00 00 00 7f 60`（flags 0、グリフ 0 から 127、U+0020 から U+0080）で、残すグリフにサブルーチンを呼ぶものは無い。
各入力を、flags 0、`DESUBROUTINIZE`（0x4）、`NO_HINTING`（0x1）の三つで `diff_subset` にかけた。

| 入力 | 替えた charstring（16 進） | 形 | flags 0 | `DESUBROUTINIZE` | `NO_HINTING` |
| --- | --- | --- | --- | --- | --- |
| 対照 | 替えない（`8b 8b 15 ef 06 ef 07 27 06 27 07`） | 最短の数だけ | 一致 | 一致 | 一致 |
| 最短でない整数 | A: `1c 00 00 8b 15 ef 06 …` | `shortint` の 0 | 違う | 一致 | 違う |
| 16.16 の数 | A: `8b 8b 15 ff 00 64 00 00 ef 07 …` | 100.0 を 5 バイトで書く | 違う | 一致 | 違う |
| 入れ子の既定値 | A: `8b 8b 15 ef 9f 8b 8c 10 8b a9 8c 10 06 …` | `blend` の結果を次の `blend` の既定値に使う | 違う | 一致 | 違う |
| 入れ子の差分 | B: `8b 8b 15 ef 8b 95 9f 8b 8c 10 8c 10 06 …` | `blend` の結果を次の `blend` の差分に使う | 違う | sofel は 772 バイト、HarfBuzz は失敗 | 違う |
| 予約の演算子 | A: `8b 8b 15 ef 8b ef 09 27 06 27 07` | 演算子 9 | 違う | 一致 | 違う |

「違う」は、どれも CFF2 と head のバイト列の違いである。
`DESUBROUTINIZE` で一致する行は、sofel の `Flatten` が HarfBuzz の展開の経路と同じ符号化をすることを示す。
最短でない整数の入力には、検証器は何も報告しない。
予約の演算子の入力には、検証器は `UnknownCharStringOperator` を報告するが、その重大度は `Warning` である（[diag.rs#L929](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/diag.rs#L929)）。

`crash-1e107c55…` は予約の演算子の形である。
HarfBuzz の出力は、グリフ `dollar` に `36 ba ac ba 88 8d 8e 80 8b 90 88 86 8d 09`（13 個の数と演算子 9）を写す。
sofel の出力はこの 14 バイトを捨て、出力の全体は sofel が 4476 バイト、HarfBuzz が 4488 バイトである。
`DESUBROUTINIZE` では一致する。

`crash-4905084250…` は、入れ子の既定値をグリフ `A` に、入れ子の差分をグリフ `B` に持つ。
先頭の 6 バイト（`00 00 00 00 7f 5f`）を除いたフォントは、HarfBuzz のテストのフォント `test/api/fonts/cff2-nested-delta.otf` とバイト単位で等しい（`cmp` で確かめた）。
flags 0 では、出力が sofel の 776 バイトと HarfBuzz の 784 バイトで分かれる。
`DESUBROUTINIZE` では、sofel は 776 バイトを返し、HarfBuzz は失敗する。

### 入れ子の差分で輪郭が変わること

`crash-4905084250…` の flags 0 の出力で、グリフ `B` の charstring は次のとおりだった。

- HarfBuzz：`8b 8b 15 ef 8b 95 9f 8b 8c 10 8c 10 06 …`（元のまま）。
- sofel：`8b 8b 15 ef 8b 95 8c 10 06 …`（`100 0 10 1 blend`）。

元の charstring は、内側の `blend` で `10 + 20·s1 + 0·s2` を作り、それを外側の `blend` の二つめの差分に使う（s1 と s2 は二つの領域の係数）。
sofel の `process_arg_blend` は、座標の無いとき、差分の引数の値 `b.v` だけを集め、差分の引数が持つ差分を捨てる（[cs2.rs#L732-L764](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/cff/cs2.rs#L732-L764)）。
そのため、sofel の出力は外側の差分を `(0, 10)` と書き、内側の `20·s1` が消える。

fontTools の `getGlyphSet(location=…)` と `BoundsPen` で、元のフォントと二つの出力のグリフ `B` の箱を求めた。

| 位置 | 元のフォント | HarfBuzz の出力 | sofel の出力 |
| --- | --- | --- | --- |
| 既定 | (0, 0, 100, 100) | (0, 0, 100, 100) | (0, 0, 100, 100) |
| `wght` 0.25、`wdth` 1 | (0, 0, 115, 100) | (0, 0, 115, 100) | (0, 0, 110, 100) |
| `wght` 1、`wdth` 1 | (0, 0, 130, 100) | (0, 0, 130, 100) | (0, 0, 110, 100) |

HarfBuzz のテスト `test_instance_cff2_nested_delta` の mode 0 も、同じフォントを軸を指定せずにサブセット化し、`wght` 0.25、`wdth` 1 でのグリフ `B` の幅が 115 であることを確かめている（[test/api/test-instance-cff2.c#L321-L369](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/test/api/test-instance-cff2.c#L321-L369)）。
つまり sofel のこの出力は、軸の既定でない位置で元のフォントと輪郭が違う。
[ADR 0022](0022-subsetting.md) の輪郭の保存の確かめは、拡大縮小なしの `draw` の命令の列だけを比べるので（[0022-subsetting.md#L297](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/docs/adr/0022-subsetting.md#L297)）、既定の位置で等しいこの違いを拾わない。
グリフ `A`（入れ子の既定値）は、sofel が二つの `blend` を一つにまとめ（`100 20 30 1 blend`）、上のどの位置でも元と同じ箱になった。
FreeType と HarfBuzz の描画では確かめていない（未確認）。

### 入れ子の差分を HarfBuzz が拒む条件

`cff2_cs_opset_t::process_arg_blend` は、座標が無く、命令の集まりの `preserve_blends` と環境の `preserve_blends` がどちらも真のとき、差分の引数に `blend` の結果があればエラーにする（[hb-cff2-interp-cs.hh#L267-L289](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-cff2-interp-cs.hh#L267-L289)）。
環境の `preserve_blends` の既定は真である（[hb-cff2-interp-cs.hh#L208](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-cff2-interp-cs.hh#L208)）。
命令の集まりごとの値は、次のとおりである。

| 命令の集まり | `preserve_blends` | 使う経路 |
| --- | --- | --- |
| `cff2_cs_opset_t`（既定） | 偽（[hb-cff2-interp-cs.hh#L229](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-cff2-interp-cs.hh#L229)） | 保つ経路の `cff2_cs_opset_subr_subset_t` はこれを継ぐ（[hb-subset-cff2.cc#L779](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-cff2.cc#L779)） |
| `cff2_cs_opset_usage_t` | 真（[hb-subset-cff2.cc#L340](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-cff2.cc#L340)） | インスタンス化の 1 回目の走査。環境の値は部分インスタンス化のときだけ真（[hb-subset-cff2.cc#L1227](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-cff2.cc#L1227)） |
| `cff2_cs_opset_flatten_t` | 真（[hb-subset-cff2.cc#L439](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-cff2.cc#L439)） | 展開の経路。環境の値は既定の真のまま |

したがって HarfBuzz は、保つ経路では入れ子の差分を写して成功し、部分インスタンス化と、インスタンス化なしの `DESUBROUTINIZE` では失敗する。
全軸の固定では座標があるので、値を足して成功する。
上の HarfBuzz のテストも、軸を指定しない mode 0 と全軸を固定する mode 2 では成功を、`wght` だけを固定する mode 1 と `DESUBROUTINIZE` の mode 3 では失敗を求める。

sofel は、部分インスタンス化のときだけ `has_nested_delta` を有効にし、`Unsupported` を返す（[cff2.rs#L611](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/cff/cff2.rs#L611)、[#L619-L624](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/tables/cff/cff2.rs#L619-L624)）。
これは [ADR 0115](0115-finish-axis-instancing.md) が決めたもので、`unsupported.tsv` に分類「後回し」で載っている（[unsupported.tsv#L7](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/unsupported.tsv#L7)）。

### 返す誤りの種類

`Malformed` は読めない表か壊れたデータに使う（[error.rs#L16-L22](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/error.rs#L16-L22)）。
しかし入れ子の差分を持つフォントは、検証器が受け入れ、HarfBuzz も保つ経路と全軸の固定で扱い、自分のテストのフォントとして置いているので、壊れたデータとは言えない。
`Failed`（[error.rs#L42-L47](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/error.rs#L42-L47)）については、[ADR 0115](0115-finish-axis-instancing.md) が、同じ入れ子の差分の部分インスタンス化で `Failed` を使わず、正しいフォントなら [ADR 0109](0109-subset-remaining-unsupported.md) I4（HarfBuzz 15.1.0 が出力を書かない正しいフォントでは `Unsupported`）に従うと決めている。
この ADR も、それにそろえて `Unsupported` を選ぶ。
OpenType の CFF2 の仕様が、`blend` の結果を別の `blend` の引数に使うことを禁じているかは、確かめていない（未確認）。

### 既存の ADR との関係

[ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md) I2 は、通常と `DESUBROUTINIZE` の出力で charstring のバイト列が固定版 HarfBuzz と一致することを求める。
サブルーチンを呼ばないグリフの通常の出力は、この I2 をまだ満たしていない。
この ADR はその不足を埋めるもので、[ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md) を置き換えない。
[ADR 0115](0115-finish-axis-instancing.md) の部分インスタンス化の `Unsupported` と、[ADR 0111](0111-subset-preprocess-invariance-and-varc-record-mismatch.md) の前処理の有無で結果が変わらない決まりは、そのまま保つ。

HarfBuzz とのサブセット化の適合テストの期待失敗の一覧（`conformance/expected-failures-subset.txt`）に、CFF2 の行は無い。
サブルーチンを呼ばないグリフだけを残す組があれば、その組では今の展開の経路の出力が HarfBuzz の保つ経路の出力と等しいことになるので、保つ経路に替えても出力は変わらないと見込む（推測）。
実装のときに、適合テストを動かして確かめる（受けいれ条件 A3）。

## 実装すること

- `crates/sofel-subset/src/tables/cff/cff2.rs` の `create` で、保つ経路を使う条件を `called && keep_variations && !DESUBROUTINIZE` から `keep_variations && !DESUBROUTINIZE` に改める。
  サブルーチンを呼ぶグリフが無いときも `keep_subrs` を呼び、その `glyphs` で `charstrings` を置き換える。
  呼び出しが無いので、global と各 local のサブルーチンは空になり、Private DICT の `Subrs` は書かない（今の `privates` と `index_n` の扱いのまま）。
- `keep_subrs` が `None` を返したときの `Unsupported`（"CFF2 subroutine calls that cannot be renumbered"）の扱いは変えない。
  `plan.rs` の同じ理由の確かめ（[plan.rs#L828-L847](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/plan.rs#L828-L847)）も、`uses_subroutines` の条件を含めて変えない。
- `create` の 1 回目の走査で、`has_nested_delta` を有効にする条件を、部分インスタンス化に加えて、インスタンス化なしで `DESUBROUTINIZE` のある入力にも広げる。
  後者で入れ子の差分を見つけたら、`SubsetError::Unsupported { tag: CFF2, reason: "CFF2 desubroutinized blend has a variable delta (HarfBuzz rejects it, ADR 0219)" }` を返す。
  部分インスタンス化の理由の文（[ADR 0115](0115-finish-axis-instancing.md)）は変えない。
- `crates/sofel-subset/unsupported.tsv` に、新しい理由の文の行を、分類「後回し」で足す。
  根拠の列は、ほかの行と同じく「HarfBuzz rejects it, ADR 0219。」で始め、HarfBuzz の `cff2_cs_opset_flatten_t` の `preserve_blends` と `process_arg_blend` のエラー、HarfBuzz のテスト `test_instance_cff2_nested_delta` の mode 3 を書く。
- 仕様書の [docs/specifications/subsetting.md](../specifications/subsetting.md) を直し、この ADR へのリンクを付ける。
  49 行の「または残すグリフがサブルーチンを呼ばないときは」を除き、サブルーチンを呼ばないグリフも保つ経路で写すことを書く。
  52 行の、呼ばないときの `vsindex` の扱いを、保つ経路の扱い（49 行の規則）に合わせて書き直す。
  77 行の近くに、インスタンス化なしの `DESUBROUTINIZE` で入れ子の差分を持つグリフを残すと `Unsupported` を返すことを書く。
- 回帰テストの入力を `crates/sofel-subset/tests/fuzz-inputs/` に置き、同じディレクトリの README.md に記録を足す（テスト設計を参照）。

## 実装しないこと

- 展開の経路（`Flatten`）の符号化を変えること。
  `DESUBROUTINIZE` の出力は、上の表のとおり今も HarfBuzz と一致する。
  予約の演算子を捨てる振る舞いも、`DESUBROUTINIZE` では HarfBuzz と同じなので残す。
- 保つ経路で、`create` の 2 回目の走査（`Flatten`）を省くこと。
  今のサブルーチンを呼ぶ入力と同じく走らせ、結果を `keep_subrs` の結果で置き換える。
  `Flatten` が失敗し HarfBuzz の保つ経路が成功する入力があるかは調べていない（未確認）。
  見つかれば別の ADR で扱う。
- 部分インスタンス化と全軸の固定の経路を変えること。
- 入れ子の差分を、展開の経路で表せる形に直して出力すること（領域の係数の積は平らな差分の並びで表せない）。
- 検証器の診断を変えること。
  予約の演算子の `UnknownCharStringOperator` は、描画を妨げないので `Warning` のままとする。
  最短でない数は仕様に反しないので、診断を足さない。
- CFF（版 1）の経路を変えること。

## 不変条件

I1 から I4 は、CFF2 を捨てず `NoSubsetTables` にも入れない、インスタンス化なしの入力について述べる。
「グリフの charstring」は、出力の CharStrings INDEX のそのグリフのバイト列を指す。

- I1: `DESUBROUTINIZE` と `NO_HINTING` が無く、残すグリフのどれもサブルーチンを呼ばないとき、サブセット化が出力を返せば、残す各グリフの charstring は、元のフォントのそのグリフの charstring とバイト単位で等しい。
- I2: `DESUBROUTINIZE` が無いとき、サブルーチンを呼ぶグリフの有無と `NO_HINTING` の有無に関わらず、sofel が出力を返すことと `hb-dump --subset` が出力を書くことは同値であり、出力はバイト単位で等しい。
  ただし、[ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md) I5 で sofel が `Malformed` を返す場合と、[ADR 0109](0109-subset-remaining-unsupported.md) の `Unsupported` を返す場合を除く。
- I3: `DESUBROUTINIZE` があり、残すグリフのどれかが入れ子の差分を持つとき、結果は `SubsetError::Unsupported { tag: CFF2, .. }` で、理由の文は "CFF2 desubroutinized blend has a variable delta" を含む。
- I4: `DESUBROUTINIZE` があり、残すグリフのどれも入れ子の差分を持たないとき、結果は、この ADR の前の実装の結果と等しい。
- I5: 残すグリフのどれかがサブルーチンを呼ぶ入力、部分インスタンス化の入力、全軸を固定する入力では、結果は、この ADR の前の実装の結果と等しい。
- I6: どの入力でも、前処理（`Prepared`）を使った結果は、使わない結果と等しい（[ADR 0111](0111-subset-preprocess-invariance-and-varc-record-mismatch.md)）。

次の表の「対照のフォント」は、「分かれる入力」の節の対照（軸二つ、領域二つ、サブルーチンなし、グリフ `A` と `B`）を指す。
flags を書かない行は flags 0 である。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 対照のフォント、グリフ 0 だけ（空の charstring） | 出力のグリフ 0 は空。`hb-dump` と等しい | I1, I2 |
| 対照のフォント、グリフ 0 と `A` | `A` は元のまま。`hb-dump` と等しい（今も等しい） | I1, I2 |
| `A` が `1c 00 00`（`shortint` の 0）で始まる | `A` は元のまま。`hb-dump` と等しい | I1, I2 |
| `A` が `1c 00 6b`（1 バイトの形にちょうど収まる 107 を 3 バイトで書く） | `A` は元のまま | I1, I2 |
| `A` が `1c 00 6c`（1 バイトの形を一つあふれる 108 を 3 バイトで書く） | `A` は元のまま | I1, I2 |
| `A` が `ff 00 64 00 00`（16.16 の 100.0）を持つ | `A` は元のまま。`hb-dump` と等しい | I1, I2 |
| `A` が入れ子の既定値を持つ | `A` は元のまま（二つの `blend` をまとめない）。`hb-dump` と等しい | I1, I2 |
| `B` が入れ子の差分を持つ | `B` は元のまま。`hb-dump` と等しい | I1, I2 |
| `A` が予約の演算子 9 を持つ | `A` は元のまま（演算子 9 と数を写す）。`hb-dump` と等しい | I1, I2 |
| `A` が `shortint` の 0 とヒント（`hstem`）を持つ、`NO_HINTING` | ヒントだけを除き、ほかは元のまま。`hb-dump` と等しい | I2 |
| global サブルーチンを一つ持つが、どのグリフも呼ばない | 出力の global サブルーチンは 0 個。`hb-dump` と等しい | I1, I2 |
| `A` だけが global サブルーチンを呼ぶ（今も保つ経路） | 今と同じ出力 | I2, I5 |
| `B` が入れ子の差分を持ち、`B` を残す、`DESUBROUTINIZE` | `Unsupported { tag: CFF2 }`。HarfBuzz は失敗 | I3 |
| `B` が入れ子の差分を持ち、`A` だけを残す、`DESUBROUTINIZE` | 今と同じ出力 | I4 |
| `A` が入れ子の既定値を持つ、`DESUBROUTINIZE` | 今と同じ出力（`hb-dump` とも等しい） | I4 |
| `A` が `shortint` の 0 で始まる、`DESUBROUTINIZE` | 今と同じ出力（最短の形に符号化しなおす） | I4 |
| `B` が入れ子の差分を持ち、全軸を既定に固定する（`0x8000`） | 今と同じ出力 | I5 |
| `B` が入れ子の差分を持ち、`wght` だけを 0.25 に固定する | 今と同じ `Unsupported`（[ADR 0115](0115-finish-axis-instancing.md) の理由の文） | I5 |
| 上の各行を前処理つきで | 各行と同じ結果 | I6 |
| `crash-1e107c55…` | `hb-dump` と等しい | I2 |
| `crash-4905084250…` | `hb-dump` と等しい | I1, I2 |
| `crash-4905084250…`、`DESUBROUTINIZE` | `Unsupported { tag: CFF2 }` | I3 |

HarfBuzz の振る舞いを `diff_subset` で確かめたのは、最短でない整数、16.16 の数、入れ子の既定値、入れ子の差分、予約の演算子の行の flags 0 と `DESUBROUTINIZE` である。
107 と 108 の行、`NO_HINTING` の行、呼ばない global サブルーチンの行、前処理の行は、コードを読んでの期待で、動かしていない。
実装のテストを書くときに、`hb-dump --subset` で確かめる。

## 受けいれ条件

- A1: 不変条件 I1 から I6 のテストが通る。
- A2: `crash-1e107c55f87b9e6d596a7b580539166ba1bd8f28` と `crash-4905084250fd08fdf25ce6ffdb6171056c77ffd5` を `diff_subset` にかけて落ちない。
  「分かれる入力」の表の 6 個の最小の入力を、flags 0、`DESUBROUTINIZE`、`NO_HINTING` の三つで `diff_subset` にかけて落ちない。
  コマンドと結果を、実装のプルリクエストに書く。
- A3: `sofel-subset` の既存のテストと、HarfBuzz とのサブセット化の適合テスト（`harfbuzz_subset`、`harfbuzz_subset_hb`、前処理の組を含む）が、期待失敗を足さずに通る。
  この ADR の変更で出力の変わる適合テストの組が無いかを実装のときに確かめ、結果をプルリクエストに書く（変わる組があれば、その組の HarfBuzz の出力と一致することを確かめる）。
- A4: `crates/sofel-subset/unsupported.tsv` と `Unsupported` を作る箇所が、[ADR 0109](0109-subset-remaining-unsupported.md) I2 のとおり 1 対 1 に対応する。

## テスト設計

- テストは `crates/sofel-subset/tests/adr0219.rs` に置き、名前は `adr0219_i<番号>_<内容>` とする（たとえば `adr0219_i1_charstrings_without_calls_are_copied`、`adr0219_i3_desubroutinize_nested_delta_is_unsupported`）。
- 最小のフォントは、`crates/sofel-subset/tests/cff2_flat_vsindex.rs` と同じく `crates/sofel-read/tests/support/build.rs` の `Cff2Spec`、`cff2`、`item_variation_store`、`otto_font` で組み、替える charstring は `Cs::Raw` で書く。
- I1 は、出力を `sofel_read` の CFF2 のビューで読み、残す各グリフの charstring を元の charstring と比べる。
  I1 のテストを先に書き、最短でない整数、16.16 の数、入れ子の既定値、入れ子の差分、予約の演算子の行で失敗する（今は符号化しなおす）ことを確かめてから実装する。
- I2 は、[ADR 0088](0088-synthetic-test-fixtures.md) のとおり、組んだフォントを `fixture_input::export` で書き出し、`hb-dump --subset` の出力を `crates/sofel-subset/tests/data/` に `adr0219-<内容>-hb15.otf` の名前で置いて比べる。
- I3 は、結果が `Err(SubsetError::Unsupported { tag, reason })` で、`tag` が CFF2、`reason` が上の文を含むことを確かめる。
  I3 のテストも、先に失敗する（今は出力を返す）ことを確かめる。
- I4 と I5 は、実装の前に記録した出力のバイト列と比べる（`DESUBROUTINIZE` の行は `hb-dump` の出力とも等しい）。
- I6 は、各行を `Plan::with_prepared` でも動かし、`Plan::new` の結果と比べる。
- fuzz の入力として、二つのファイルを置く。
  テストは、`diff_subset` と同じ要求（flags 0 か 0x4、グリフ 0 から 127、U+0020 から U+007F）を作って使う。
  README.md には、元の入力の名前、除いた 6 バイト、どの不変条件のテストが使うかを書く。
  - `crates/sofel-subset/tests/fuzz-inputs/adr0219-fuzz-cff2-reserved-operator.bin`：`crash-1e107c55…` から先頭の 6 バイト（`00 00 00 00 7f 5f`）を除いた 7096 バイトのフォント。
  - `crates/sofel-subset/tests/fuzz-inputs/adr0219-fuzz-cff2-nested-delta.bin`：`crash-4905084250…` から同じ 6 バイトを除いた 852 バイトのフォント。
    HarfBuzz の `test/api/fonts/cff2-nested-delta.otf` とバイト単位で等しいことを README.md に書く。
    HarfBuzz のテストのフォントを写して置いてよいかは、実装のときに HarfBuzz の `COPYING` で確かめる（未確認）。
- A2 は手元で、A3 は CI で確かめる。

## トレードオフ

- 利点: インスタンス化なしで `DESUBROUTINIZE` の無い出力が、サブルーチンの有無に関わらず HarfBuzz とバイト単位で一致する。
  経路の選び方が HarfBuzz と同じになり、`called` による分岐が消える。
- 利点: 入れ子の差分を持つグリフの輪郭が、軸の既定でない位置でも保たれる。
  今は、`crash-4905084250…` のグリフ `B` の幅が、`wght` 1、`wdth` 1 で 130 から 110 に変わる。
- 利点: `DESUBROUTINIZE` で入れ子の差分を黙って捨てず、HarfBuzz と同じく失敗する。
- 欠点: 最短でない数や予約の演算子を持つフォントでは、出力が今より大きくなる（最短でない整数の入力で 4 バイト、`crash-1e107c55…` で 12 バイト）。
  予約の演算子も出力に残るので、検証器の `Warning` が出力にも残る。
- 欠点: サブルーチンを呼ばないグリフにも `keep_subrs` の走査が加わり、時間が増える。
  計測はしていない。
- 欠点: `DESUBROUTINIZE` で入れ子の差分を持つグリフを残すと、今は出力を返す入力が誤りになる。
  呼び出し元は、`DESUBROUTINIZE` を外すか、そのグリフを残さない必要がある。
- 選ばなかった案: 違いを差分 fuzz の許す違い（`allowed_subset_difference`）に加える。
  入れ子の差分では軸の既定でない位置で輪郭が変わるので、許せない。
  ほかの形の違いも、保つ経路に替えれば HarfBuzz と一致するので、許す理由が無い。
- 選ばなかった案: 展開の経路を、元の数の符号化と予約の演算子を写すように変える。
  `DESUBROUTINIZE` の出力が HarfBuzz と分かれ、今一致している行を壊す。
- 選ばなかった案: 入れ子の差分を `DESUBROUTINIZE` で `Malformed` か `Failed` にする。
  理由は「返す誤りの種類」の節に書いた。

## 参考文献

- [ADR 0022](0022-subsetting.md)：サブセット化と表の書き出し。
- [ADR 0088](0088-synthetic-test-fixtures.md)：自作した最小のテスト入力と、その参照出力。
- [ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md)：CFF2 の共有サブルーチンと変化量ストアを固定版 HarfBuzz に合わせる。
- [ADR 0109](0109-subset-remaining-unsupported.md)：サブセット化に残る `Unsupported` の扱い。
- [ADR 0111](0111-subset-preprocess-invariance-and-varc-record-mismatch.md)：前処理の有無で同じ結果にそろえる。
- [ADR 0115](0115-finish-axis-instancing.md)：可変フォントのインスタンス化の残り（部分インスタンス化の入れ子の差分）。
- [ADR 0205](0205-differential-fuzz-against-harfbuzz.md)：HarfBuzz と比べる差分 fuzz。
- HarfBuzz 15.1.0 の [src/hb-subset-cff2.cc](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-cff2.cc)、[src/hb-subset-cff-common.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-cff-common.hh)、[src/hb-cff2-interp-cs.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-cff2-interp-cs.hh)、[test/api/test-instance-cff2.c](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/test/api/test-instance-cff2.c)。
- [OpenType の CFF2 表](https://learn.microsoft.com/en-us/typography/opentype/spec/cff2)。
