# ADR 0228: 並びの乱れた AAT の lookup の区間に、検証器は専用の Warning を報告し、差分 fuzz はシェーピングの違いを認める

Status: accepted-pending

## 文脈

定期の fuzz のワークフローを main（aae6b5cc）で動かした実行 [49248959530](https://github.com/tett23/sofel/actions/runs/49248959530) で、[ADR 0205](0205-differential-fuzz-against-harfbuzz.md) の差分 fuzz の `diff_shape` が、入力 `crash-de1a99a4b261823df8e6e2a6ad3b2545b28d4263`（3149 バイト）で落ちた。
最初のグリフが、sofel ではグリフ 4096（送り幅 0）、HarfBuzz 15.1.0 ではグリフ 0（送り幅 500）である。

この ADR の「検証器」は `sofel_read::validate::sfnt` を、「`Error`」と「`Warning`」はその診断の `Severity::Error` と `Severity::Warning` を指す。
「lookup」は AAT の表が使う 'lookup' の表を指す。
その形式 2 と 4 の行は区間（lastGlyph、firstGlyph）を、形式 6 の行は一つのグリフを持ち、二分探索で引く。
「並びの乱れた行」は、次のどれかにあたる行を、「並びの乱れた lookup」は、並びの乱れた行を一つ以上持つ lookup を指す。

- 形式 2 と 4 で、lastGlyph が、一つ前の行の lastGlyph と firstGlyph の大きいほうより小さい。
- 形式 2 と 4 で、lastGlyph が firstGlyph より小さい（逆さの区間）。
- 形式 6 で、グリフが一つ前の行のグリフより小さい。

この入力（形式 2）での違いの原因は、二分探索の中点の取り方の違いである。
二つの実装は、どちらも行が昇順に並ぶことを前提に二分探索する。
sofel は上端を含まない範囲で、HarfBuzz は上端を含む範囲で中点を取るので、並びの乱れた lookup では違う行を調べ、違う値を返す（「調査した事項」の節）。

検証器は、並びの乱れた行を、今も `aat_strict_value`（`Warning`）として報告する。
ただし、`aat_strict_value` は、二分探索の見出しの不一致、状態の移り先、Apple の機能の登録との食い違いなど、多くの欠陥に共通の種類である（[docs/specifications/fonts.md#L48](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/docs/specifications/fonts.md#L48)）。
差分 fuzz がこの種類のあるフォントのシェーピングを比べないことにすると、探索の結果に関わらない欠陥のフォントまで比べなくなる。

持ち主は、2026-12-14 のレビューで、検証器の重大度について次の方針を決めた（[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md) が引くものと同じ）。

> 描画できるならerrorにせずwarning。既存フォントを壊したくないが、おかしいということは検証したい

この ADR は、[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md) と同じく、この方針を「持ち主の方針」と呼ぶ。
sofel は、並びの乱れた lookup のフォントでも、決まった結果で描ける。
したがって、検証器は `Warning` を報告し続け、その種類を `aat_strict_value` から分ける。
差分 fuzz は、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) と同じく、その `Warning` のあるフォントのシェーピングが HarfBuzz と違っても、違いとして報告しない。

## 調査した事項

### 再現

調べたのは、実行 49248959530 の成果物 `fuzz-hb-artifacts-diff_shape` の入力である（`gh run download -R tett23/sofel 49248959530`）。
入力の先頭の 2 バイト（`01 54`）がフォントの長さ 340 バイトを表し、3 バイト目は読まれない。
フォントの後ろがテキスト `\x12OS/2EAF`（`12 4f 53 2f 32 45 41 46`）で、テキストは 0 のバイトで終わり、残りの 2797 バイトは読まれない（[fuzz-hb/src/lib.rs#L500-L507](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/fuzz-hb/src/lib.rs#L500-L507)）。
フォントは cmap、head、hhea、hmtx、maxp、morx の 6 個の表を持ち、表の記録はタグの順に並ぶ。
maxp のグリフの数は 4 で、cmap は a から c だけを写すので、テキストのすべての文字はグリフ 0 になる。

morx は、noncontextual（型 4）の副表を一つ持ち、その lookup は形式 2、nUnits 4 である。
四つの行は、順に（lastGlyph、firstGlyph、値）が (3, 3, 1)、(1, 1, 3)、(0x4C00, 0, 0x1000)、(0x000A, 0xC000, 0) である。
番号 1 の行（0 から数える）は lastGlyph が前の行より小さく、番号 3 の行は逆さの区間で、最後の 0xFFFF の終わりの印は無い。

この入力を、fuzz-hb にパスで依存する手元のクレートで `compare_shape` に渡すと、sofel はグリフ 4096 と送り幅 0 を、HarfBuzz はグリフ 0 と送り幅 500 を返した。
二つの探索の手順をこの四つの行でなぞると、sofel はグリフ 0 に 0x1000（4096）を返し、HarfBuzz は行を見つけない。

フォントの部分を `sofel-validate`（`cargo +1.99.1 build -p sofel-cli --bin sofel-validate`）にかけると、チェックサムの `Warning` のほかにも `Warning` だけが出て、`Error` は出ない。
morx には、二分探索の見出しの不一致（morx+0x26）、番号 1 の行（morx+0x36）に一つ、番号 3 の行（morx+0x42）に二つの `aat_strict_value` と、グリフの数を超えるグリフ ID（4096 など）の `glyph_id_out_of_range` が出る。
したがって、差分 fuzz はこのフォントを比べる。

### sofel の探索

`AatIndexLookup::get` は、`lo = 0`、`hi = 行の数` から始め、`usize::midpoint(lo, hi)` を調べる（[aat_lookup.rs#L134-L150](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/crates/sofel-read/src/aat_lookup.rs#L134-L150)）。
この入力では、最初に番号 2 の行を調べ、その区間（0 から 0x4C00）がグリフ 0 を含むので、値 0x1000 を返す。
行の数は nUnits のままで、最後の行が 0xFFFF の終わりの印でも探索に含める（[aat_lookup.rs#L135](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/crates/sofel-read/src/aat_lookup.rs#L135)）。
noncontextual の副表は、この値でグリフを置き換える（[shape.rs#L458-L462](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/crates/sofel-shape/src/shape.rs#L458-L462)）。

### HarfBuzz の探索

`LookupFormat2::get_value` は `segments.bsearch` を呼ぶ（[hb-aat-layout-common.hh#L376-L380](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-aat-layout-common.hh#L376-L380)）。
`hb_bsearch_impl` は、`min = 0`、`max = nmemb - 1` から始め、`(min + max) / 2` を調べる（[hb-algs.hh#L1415-L1425](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-algs.hh#L1415-L1425)）。
この入力では、番号 1、番号 0 の順に調べ、どちらもグリフ 0 を含まないので、行を見つけない。
noncontextual の副表は、値が無ければグリフを置き換えない（[hb-aat-layout-morx-table.hh#L673-L676](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-aat-layout-morx-table.hh#L673-L676)）。
また、`VarSizedBinSearchArrayOf::get_length` は、最後の行が 0xFFFF の終わりの印なら、それを行の数から除く（[hb-open-type.hh#L1174-L1205](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-open-type.hh#L1174-L1205)）。
この入力には終わりの印が無いので、この違いは表れない。

### 形式 4 の逆さの区間

形式 4 の lookup に逆さの区間があると、sofel の `AatIndexLookup::new` は `last.checked_sub(first)?` で lookup 全体を捨てる（[aat_lookup.rs#L98-L104](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/crates/sofel-read/src/aat_lookup.rs#L98-L104)）。
その副表は作られず、置き換えは起きない（[aat.rs#L81](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/crates/sofel-shape/src/aat.rs#L81)）。
これは中点の取り方とは別の仕組みの違いだが、同じ `Warning` の条件にあたる。

### 今の検証器

lookup の検証器は、形式 2 と 4 の行ごとに、lastGlyph が前の行の lastGlyph より小さければ、また lastGlyph が firstGlyph より小さければ、`aat_strict_value` を報告する（[lookup.rs#L277-L294](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/crates/sofel-read/src/aat_validate/lookup.rs#L277-L294)）。
形式 6 の行ごとに、グリフが前の行のグリフより小さければ、同じく `aat_strict_value` を報告する（[lookup.rs#L240-L249](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/crates/sofel-read/src/aat_validate/lookup.rs#L240-L249)）。
`aat_strict_value` は `Warning` なので（[diag.rs#L1012](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/crates/sofel-read/src/diag.rs#L1012)）、差分 fuzz はこのフォントを比べる。

### Apple の仕様

Apple の 'lookup' の表の仕様は、形式 2、4、6 の行を二分探索のために昇順に並べるよう求める。
並びの乱れた lookup は仕様に合わず、二つの実装のどちらの結果も仕様が決めるものではない。

## 実装すること

### 診断の種類

`Kind` に、`Warning` の種類 `AatLookupNotSorted { index: u32 }` を足す。
`index` は、並びの乱れた行の番号（0 から数える）である。
名前の文字列は `aat_lookup_not_sorted`、表示の文は `lookup unit {index} is out of order or reversed; the binary search result depends on the implementation` の形とする。

### 検証器

lookup の検証器は、「文脈」の節の並びの乱れた行ごとに、`aat_strict_value` に代えて `aat_lookup_not_sorted` を一つ報告する。
一つの行が、前の行より小さく、かつ逆さの区間であっても、報告は一つとする。
診断のオフセットは、その行の位置とする。
逆さの区間を入れ替えて検査を続ける今の手順（gxvalid の既定の水準に合わせたもの）は変えない。
二分探索の見出しの不一致など、ほかの `aat_strict_value` は変えない。

### 差分 fuzz

`allowed_source_difference`（[fuzz-hb/src/lib.rs#L320-L340](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/fuzz-hb/src/lib.rs#L320-L340)）に、`aat_lookup_not_sorted` の `Warning` のあるフォントを認めた違い `Allowed::UnsortedAatLookup` として足す。
名前は `warning:aat_lookup_not_sorted` とする。
`allowed_source_difference` は、この種類を、今の三つの種類（`GvarGlyphCountBelowNumGlyphs`、`NullLigatureOffset`、`WarnedVariationReference`）の後に調べ、関数の doc comment（[fuzz-hb/src/lib.rs#L316-L319](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/fuzz-hb/src/lib.rs#L316-L319)）にその順を書き足す。
`compare_shape_results`（[fuzz-hb/src/lib.rs#L455-L466](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/fuzz-hb/src/lib.rs#L455-L466)）は、`WarnedVariationReference` と同じく、`UnsortedAatLookup` のときにも、二つの結果が違えば比べなかったものとする。
`compare_subset` は変えず、このフォントのサブセット化も比べる。
sofel も HarfBuzz も、既定で morx を落とすからである（[input.rs#L191-L195](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/crates/sofel-subset/src/input.rs#L191-L195)、[hb-subset-input.cc#L46-L49](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-input.cc#L46-L49)）。

### 仕様書

`docs/specifications/fonts.md` の AAT の検証器の記述（[fonts.md#L48](https://github.com/tett23/sofel/blob/aae6b5ccb613b6fc9b92f37ceb97fce67d159f22/docs/specifications/fonts.md#L48)）で、lookup の区間の並びの乱れを `aat_strict_value` から外し、`aat_lookup_not_sorted`（`Warning`）として書く。
`docs/specifications/verification.md` の差分 fuzz の認めた違いの一覧に `warning:aat_lookup_not_sorted` を足し、一覧の数を直す。
どちらもこの ADR へのリンクをつける。

### テストの入力

`crash-de1a99a4b261823df8e6e2a6ad3b2545b28d4263` のフォントの部分（先頭の 3 バイトの後ろの 340 バイト）を、[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md) と [ADR 0224](0224-report-null-ligature-offsets-as-a-warning.md) の先例に合わせて `crates/sofel-read/tests/fuzz-inputs/adr0228-morx-unsorted-lookup.bin` に置く。
同じディレクトリの `README.md` に、入力の出どころ、除いた前後のバイト、使うテストを書き足す。
`check_diff_shape` に渡す入力は、テストが長さ `01 54`、読まれない 1 バイト `00`、このファイル、テキスト `12 4f 53 2f 32 45 41 46`、終わりの `00` をつないで組み立てる。
この入力を、以下「組み立てた入力」と呼ぶ。

## 実装しないこと

- sofel の探索を、HarfBuzz と同じ中点の取り方と終わりの印の扱いに変えること。
  この入力の違いは消え、差分 fuzz は並びの乱れた lookup も比べ続けられる。
  ただし、仕様の決めない結果を一つの実装に合わせることになり、持ち主の方針の「おかしいということは検証したい」に当たる検証器の変更とは別の決定である。
  持ち主が望めば、別の ADR で決める。
- noncontextual の置き換えが、グリフの数を超えるグリフ ID（この入力では 4096）を返すのを止めること。
  HarfBuzz も範囲を確かめない。
  検証器は、そのような値を `glyph_id_out_of_range`（`Warning`）として報告する。
- 並びの乱れた lookup のフォントを、検証器の `Error` にすること。
  sofel は描けるので、持ち主の方針に反する。
- 差分 fuzz が、`aat_strict_value` のあるフォントのシェーピングを比べないこと。
  探索の結果に関わらない欠陥のフォントまで比べなくなる。
- 重なる区間（lastGlyph は昇順だが、firstGlyph が一つ前の行の lastGlyph 以下の行）と、形式 6 の同じグリフの重複を、並びの乱れた行に含めること。
  二つの実装が違う値を返しうるが、差分 fuzz でまだ見つかっておらず、今の検証器も報告しない。
  見つかれば、別の ADR で決める。
- `allowed_source_difference` を、一つの種類でなく、比べる関数ごとに種類を独立に調べる形に変えること。
  今の形では、先に調べる種類の `Warning` も持つフォント（`gvar_glyph_count_below_num_glyphs` と `aat_lookup_not_sorted` の両方を持つものなど）では、先の種類が返り、シェーピングの違いを報告する。
  これは今の三つの種類の間にもある制約で、関数の形を変える決定は別の ADR で扱う。

## 不変条件

- I1: 形式 2 と 4 の lookup で、lastGlyph が前の行の lastGlyph より小さい行、または lastGlyph が firstGlyph より小さい行ごとに、検証器は `aat_lookup_not_sorted`（`Warning`）を一つ報告し、その行に `aat_strict_value` を報告しない。
- I2: 形式 6 の lookup で、グリフが前の行のグリフより小さい行ごとに、検証器は `aat_lookup_not_sorted` を一つ報告し、その行に `aat_strict_value` を報告しない。
- I3: 行が昇順に並ぶ lookup には、検証器は `aat_lookup_not_sorted` を報告しない。二分探索の見出しの不一致には、今のとおり `aat_strict_value` を報告する。
- I4: `aat_lookup_not_sorted` の `Warning` のあるフォントでは、`allowed_source_difference` が `Some(Allowed::UnsortedAatLookup)` を返し、`compare_shape_results` は二つの結果が違っても違いを報告しない。
- I5: 組み立てた入力を `check_diff_shape` に渡しても panic しない。
- I6: テストの入力のフォントに、検証器は番号 1 と番号 3 の行に `aat_lookup_not_sorted` を一つずつ、二分探索の見出しの不一致に `aat_strict_value` を一つ報告する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 形式 2、行 (1, 0)、(3, 2) | 診断なし | I3 |
| 形式 2、行 (3, 2)、(1, 0) | 番号 1 に `aat_lookup_not_sorted` が一つ | I1 |
| 形式 2、行 (1, 0)、(2, 3)（逆さ） | 番号 1 に `aat_lookup_not_sorted` が一つ | I1 |
| 形式 2、行 (5, 4)、(2, 3)（前より小さく、逆さ） | 番号 1 に `aat_lookup_not_sorted` が一つだけ | I1 |
| 形式 2、行 (2, 5)（逆さ）、(4, 4) | 番号 0 と番号 1 に `aat_lookup_not_sorted` が一つずつ | I1 |
| 形式 4、行 (3, 2)、(1, 0) | 番号 1 に `aat_lookup_not_sorted` が一つ | I1 |
| 形式 6、グリフ 2、1 | 番号 1 に `aat_lookup_not_sorted` が一つ | I2 |
| 形式 6、グリフ 1、2、searchRange の不一致 | `aat_strict_value` が一つ、`aat_lookup_not_sorted` なし | I3 |
| `adr0228-morx-unsorted-lookup.bin` | 番号 1 と番号 3 に `aat_lookup_not_sorted` が一つずつ、見出しの不一致の `aat_strict_value` が一つ | I6 |
| 組み立てた入力 | `UnsortedAatLookup`、`check_diff_shape` が戻る | I4, I5 |

## 受けいれ条件

- A1: I1 から I6 のテストが通る。
- A2: `sh fuzz-hb/run.sh --seeds diff_shape 600` を手元で動かし、`aat_lookup_not_sorted` のあるフォントの違いで落ちないことを確かめ、コマンドと結果を実装のプルリクエストに書く。
  ほかの違いで落ちたら、その入力と違いを書く。
- A3: マージの後に定期のワークフローを `workflow_dispatch` で一回動かし、`fuzz-hb (diff_shape)` が `aat_lookup_not_sorted` のあるフォントの違いで落ちないことを確かめ、実行の URL を実装のプルリクエストのコメントに書く。

## テスト設計

- `crates/sofel-read/tests/adr0228.rs` に、morx の lookup を組み立てて検証器にかけるテスト `adr0228_i1_unsorted_segments`、`adr0228_i2_unsorted_singles`、`adr0228_i3_sorted_lookups_are_quiet` と、テストの入力を検証器にかける `adr0228_i6_fuzz_input_diagnostics` を足す。境界の入力の表の行を、それぞれ一つ以上含める。
- `fuzz-hb/tests/adr0228.rs` に、テストの入力を使う `adr0228_i4_i5_unsorted_lookup_is_allowed` を足す。
  `allowed_source_difference` の戻り値と、`check_diff_shape` が戻ることを確かめる。
- 実装の前に、I1、I2、I4、I5、I6 のテストが落ちることを確かめる。

## トレードオフ

sofel の探索を HarfBuzz に合わせる案は、検証器も差分 fuzz の認めた違いも変えずに済む。
この ADR は、それを採らず、検証器の種類を分けて差分 fuzz の認めた違いを足す。
[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md)、[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md)、[ADR 0224](0224-report-null-ligature-offsets-as-a-warning.md) の先例（検証器の専用の `Warning` の種類と、その種類での差分 fuzz の認めた違い）に合わせ、仕様の決めない結果を一つの実装に合わせる決定を別に残すためである。
代わりに、並びの乱れた lookup のフォントでは、差分 fuzz がシェーピングの違いを見落とす。

`aat_strict_value` の一部を新しい種類に分けるので、`aat_strict_value` を名前で絞り込む呼び出し側は、並びの乱れを見なくなる。
リポジトリの中に、`aat_strict_value` を名前で絞り込む箇所は無い（`git grep -n 'AatStrictValue\|aat_strict_value'` の当たりは、`crates/sofel-read/src/` と `docs/specifications/fonts.md` とリリースノートだけである）。

## 参考文献

- [Apple TrueType Reference Manual, AAT Lookup Tables](https://developer.apple.com/fonts/TrueType-Reference-Manual/RM06/Chap6Tables.html)
- [HarfBuzz 15.1.0 `src/hb-algs.hh`](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-algs.hh)、[`src/hb-aat-layout-common.hh`](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-aat-layout-common.hh)、[`src/hb-aat-layout-morx-table.hh`](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-aat-layout-morx-table.hh)
- 定期の fuzz の実行 [49248959530](https://github.com/tett23/sofel/actions/runs/49248959530)
