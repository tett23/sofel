# ADR 0231: 昇順でない VARC の Coverage に、検証器は Warning を報告し、差分 fuzz は違いを比べない

Status: accepted-pending

## 文脈

[ADR 0229](0229-skip-odd-cmap-segcountx2-in-differential-fuzz.md) の実装の確かめで、差分 fuzz の `diff_subset` を手元で動かすと（`sh fuzz-hb/run.sh --seeds diff_subset 600`、main の 48b082af の時点）、入力 `crash-d44a488c732cae8baa55a7d2fb8dec33b7d687e5`（8954 バイト）で落ちた。
sofel のサブセット化は `Malformed`（VARC）を返し、HarfBuzz 15.1.0 の `hb_subset_or_fail` は 7976 バイトのフォントを返す。
検証器は、チェックサムのほかに診断を報告しない。

この ADR の「検証器」は `sofel_read::validate::sfnt` を、「`Error`」と「`Warning`」はその診断の `Severity::Error` と `Severity::Warning` を指す。
「昇順でない Coverage」は、形式 1 の glyphArray か形式 2 の rangeRecord の並びで、ある要素のグリフ ID が一つ前の要素のグリフ ID 以下になるものを指す。

原因は、VARC の Coverage が昇順でないことである。
OpenType の Coverage の形式 1 は、glyphArray をグリフ ID の昇順に並べるよう求め、VARC は通常の Coverage を指す。
sofel は、グリフの記録を Coverage の二分探索で引くので、昇順でない Coverage では、覆われているグリフの記録を見つけず、サブセット化が `Malformed` を返す。
HarfBuzz のサブセット化は、Coverage を格納の順に記録の番号と組にするので、探索をせず、VARC を残す（「調査した事項」の節）。

持ち主は、2026-12-14 のレビューで、検証器の重大度について次の方針を決めた（[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md) が引くものと同じ）。

> 描画できるならerrorにせずwarning。既存フォントを壊したくないが、おかしいということは検証したい

sofel は、このフォントを描ける。
探索で記録を見つけないグリフは、VARC を使わずに glyf で描く。
したがって、検証器は `Warning` を報告する。
差分 fuzz は、[ADR 0225](0225-report-colr-variation-indices-without-a-store.md) と同じく、この `Warning` を [ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) の認めた違い `warning:warned_variation_reference` の条件に足す。
この認めた違いは、[ADR 0111](0111-subset-preprocess-invariance-and-varc-record-mismatch.md) と同じく、壊れた VARC で sofel のサブセット化が `Malformed` を返し、HarfBuzz が黙って扱う違いを比べないものである。

## 調査した事項

### 再現

入力は、先頭の 6 バイト（`00 00 00 00 7f 5f`）のサブセット化の設定と、その後ろの 8948 バイトのフォントである。
フォントは VARC、cmap、fvar、glyf、gvar、head、hhea、hmtx、loca、maxp、name、post の 12 個の表を持ち、表の記録はタグの順に並ぶ。
maxp のグリフの数は 10 である。

VARC はフォントのオフセット 1872 から始まり、coverageOffset（VARC+0x04）は 0x18 である。
Coverage（VARC+0x18）のバイトは `00 01 00 04 00 01 00 02 00 db 00 07` で、形式 1、count 4、glyphArray は [1, 2, 219, 7] である。
番号 3（0 から数える）の 7 は、番号 2 の 219 より小さい。
219 はグリフの数 10 以上でもある。
glyphRecords の INDEX（VARC+0x0a70）の count は 4 で、Coverage の count と等しい。

fuzz-hb にパスで依存する手元のクレートで、Coverage を書きかえて `compare_subset` に渡した結果は次のとおりである。

| glyphArray | 結果 |
| --- | --- |
| [1, 2, 219, 7]（元の入力） | sofel は `Malformed`（VARC）、HarfBuzz は 7976 バイト |
| [1, 2, 3, 7] | `Ok(Same)` |
| [1, 2, 7, 219] | `Ok(Same)` |
| [1, 2, 8, 7] | sofel は `Malformed`（VARC） |

違いは、glyphArray の並びだけで決まり、グリフの数を超えるグリフ ID には決まらない。

### sofel

`Varc::record` と `Varc::components` は、`Coverage::get` で記録の番号を引く（[varc.rs#L512-L531](https://github.com/tett23/sofel/blob/f0e95935/crates/sofel-read/src/varc.rs#L512-L531)）。
`Coverage::get` は、形式 1 を二分探索で引く（`crates/sofel-read/src/layout/mod.rs`）。
この入力でグリフ 7 を引くと、219、2 の順に調べて見つけない。
サブセット化は、`Varc::components` か `Varc::record` が `None` を返すと `Malformed` を返す（[varc_complex.rs#L715](https://github.com/tett23/sofel/blob/f0e95935/crates/sofel-subset/src/tables/varc_complex.rs#L715)、[varc.rs#L60-L74](https://github.com/tett23/sofel/blob/f0e95935/crates/sofel-subset/src/tables/varc.rs#L60-L74)）。

VARC の検証器は、Coverage が覆うグリフの数と記録の数を比べ、INDEX のオフセットの並びを調べる（[varc.rs#L105-L127](https://github.com/tett23/sofel/blob/f0e95935/crates/sofel-read/src/varc.rs#L105-L127)）。
Coverage の並びは調べない。
レイアウトの表の検証器は、昇順でない Coverage を `coverage_not_sorted` として報告するが、その重大度は `Error` である。

### HarfBuzz

`varc_subset_plan_t::collect_glyphs` は、Coverage を格納の順に記録の番号 0、1、2、… と組にする（[VARC-subset.hh#L26-L48](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Var/VARC/VARC-subset.hh#L26-L48)）。
探索をしないので、グリフ 7 は番号 3 の記録と組になり、グリフの集合に無い 219 は捨てられる。
一方、HarfBuzz の描画は、Coverage の二分探索（`get_coverage`）で記録を引くので、グリフ 7 を VARC で描かない。

## 実装すること

### 診断の種類

`Kind` に、`Warning` の種類 `VarcCoverageNotSorted { index: u32 }` を足す。
`index` は、一つ前の要素より大きくない要素の番号（0 から数える）である。
名前の文字列は `varc_coverage_not_sorted`、表示の文は `coverage entry {index} is not above the previous one; glyphs after it may not find their records` の形とする。

### 検証器

VARC の検証器は、Coverage の形式 1 の glyphArray と形式 2 の rangeRecord（startGlyphID）を前から調べ、グリフ ID が一つ前の要素以下の要素ごとに、`varc_coverage_not_sorted` を一つ報告する。
診断のオフセットは、その要素の位置とする。
今の `varc_coverage_exceeds_records` などの検査は変えない。

### 差分 fuzz

fuzz-hb の [ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) の `Warning` の集合（`warning:warned_variation_reference` の条件を決める関数）に、`VarcCoverageNotSorted` を足す。
サブセット化とシェーピングは、今の `WarnedVariationReference` のとおり、結果が違えば比べなかったものとする。

### サブセット化

sofel のサブセット化は変えず、昇順でない Coverage の VARC では今のとおり `Malformed` を返す。

### 仕様書

`docs/specifications/fonts.md` の VARC の検証器の記述に `varc_coverage_not_sorted`（`Warning`）を、`docs/specifications/verification.md` の `warning:warned_variation_reference` の条件にこの種類を足す。
どちらもこの ADR へのリンクをつける。

### テストの入力

`crash-d44a488c732cae8baa55a7d2fb8dec33b7d687e5` から先頭の 6 バイトを除いた 8948 バイトのフォントを、`crates/sofel-read/tests/fuzz-inputs/adr0231-varc-coverage-not-sorted.bin` としてコミットする。
同じディレクトリの `README.md` に、入力の出どころ、除いた 6 バイト、Coverage の位置、使うテストを書き足す。

## 実装しないこと

- sofel のサブセット化を、HarfBuzz と同じく Coverage を格納の順に記録と組にする手順に変えること。
  サブセット化の出力は HarfBuzz と一致するが、sofel の描画は二分探索で引くので、サブセット化と描画がグリフと記録を違う組で扱うことになる。
- 昇順でない Coverage を、検証器の `Error` にすること。
  sofel は描けるので、持ち主の方針に反する。
- レイアウトの表の `coverage_not_sorted` の重大度を変えること。
  この ADR は VARC の Coverage だけを扱う。
- Coverage が、グリフの数以上のグリフ ID を持つことを報告すること。
  上の再現のとおり、違いはそれに決まらない。

## 不変条件

- I1: VARC の Coverage で、グリフ ID が一つ前の要素以下の要素ごとに、検証器は `varc_coverage_not_sorted`（`Warning`）を一つ報告する。
- I2: 昇順の Coverage には、検証器は `varc_coverage_not_sorted` を報告しない。
- I3: `varc_coverage_not_sorted` の `Warning` のあるフォントでは、`allowed_source_difference` が `Some(Allowed::WarnedVariationReference)` を返す（それより先に調べる種類が無いとき）。
- I4: 先頭の 6 バイトとテストの入力をつないだものを `check_diff_subset` に渡しても panic しない。
- I5: sofel のサブセット化の結果は、前の実装と等しい。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| glyphArray [1, 2, 3, 7] | 診断なし | I2 |
| glyphArray [1, 2, 219, 7] | 番号 3 に `varc_coverage_not_sorted` が一つ | I1 |
| glyphArray [1, 1, 2] | 番号 1 に `varc_coverage_not_sorted` が一つ | I1 |
| 形式 2、startGlyphID が 5、3 の二つの範囲 | 番号 1 に `varc_coverage_not_sorted` が一つ | I1 |
| `adr0231-varc-coverage-not-sorted.bin` | `varc_coverage_not_sorted` が一つ、`WarnedVariationReference`、サブセット化は `Malformed` のまま | I1, I3, I5 |
| 先頭の 6 バイトとテストの入力 | `check_diff_subset` が戻る | I4 |

## 受けいれ条件

- A1: I1 から I5 のテストが通る。
- A2: `sh fuzz-hb/run.sh --seeds diff_subset 600` を手元で動かし、`varc_coverage_not_sorted` のあるフォントの違いで落ちないことを確かめ、コマンドと結果を実装のプルリクエストに書く。

## テスト設計

- `crates/sofel-read/tests/adr0231.rs` に、VARC を組み立てて検証器にかける `adr0231_i1_unsorted_varc_coverage`、`adr0231_i2_sorted_varc_coverage_is_quiet` と、テストの入力を検証器にかける `adr0231_i1_fuzz_input` を足す。
- `fuzz-hb/tests/adr0231.rs` に、テストの入力を使う `adr0231_i3_i4_unsorted_varc_coverage_is_allowed` を足す。
- `crates/sofel-subset/tests/adr0231.rs` に、テストの入力のサブセット化が `Malformed` を返すことを確かめる `adr0231_i5_subsetting_is_unchanged` を足す。
- 実装の前に、I1、I3、I4 のテストが落ちることを確かめる。

## トレードオフ

この ADR は、新しい認めた違いを作らず、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md) の `warning:warned_variation_reference` に種類を足す。
壊れた VARC で sofel が `Malformed` を返し HarfBuzz が黙って扱う違いは、この認めた違いがすでに表すからである。
代わりに、昇順でない VARC の Coverage のフォントでは、差分 fuzz がサブセット化とシェーピングの違いを見落とす。

## 参考文献

- [OpenType Specification 1.9.1, Common Table Formats — Coverage table](https://learn.microsoft.com/en-us/typography/opentype/spec/chapter2#coverage-table)
- [HarfBuzz 15.1.0 `src/OT/Var/VARC/VARC-subset.hh`](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Var/VARC/VARC-subset.hh)
