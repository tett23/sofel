# ADR 0230: 差分 fuzz の認めた違いは、[ADR 0218](0218-skip-unsorted-table-directories-in-differential-fuzz.md) の目録の条件を [ADR 0229](0229-skip-odd-cmap-segcountx2-in-differential-fuzz.md) の segCountX2 の条件より先に調べる

Status: accepted-pending

## 文脈

[ADR 0218](0218-skip-unsorted-table-directories-in-differential-fuzz.md) と [ADR 0229](0229-skip-odd-cmap-segcountx2-in-differential-fuzz.md) は、どちらも差分 fuzz の `allowed_source_difference`（fuzz-hb/src/lib.rs）に認めた違いを足す。
この関数は、元のフォントの検証器の `Warning` から、認めた違いを一つだけ返す。
二つの ADR は、それぞれ自分の値を返すことを不変条件にしている。

- [ADR 0218](0218-skip-unsorted-table-directories-in-differential-fuzz.md) の I2: 目録の条件（記録が 16 個以上で、目録に `records_not_sorted` か `duplicate_table` がある）が成り立つフォントでは、`Some(Allowed::UnsortedTableDirectory)` を返す。
- [ADR 0229](0229-skip-odd-cmap-segcountx2-in-differential-fuzz.md) の I1: `seg_count_odd` の `Warning` のあるフォントでは、`Some(Allowed::OddSegCountX2)` を返す。[ADR 0229](0229-skip-odd-cmap-segcountx2-in-differential-fuzz.md) は「実装すること」で、この種類を「ほかのどの種類よりも先に」調べると決める。

二つの条件が両方とも成り立つフォントでは、二つの不変条件を同時には満たせない。
[ADR 0218](0218-skip-unsorted-table-directories-in-differential-fuzz.md) は [ADR 0229](0229-skip-odd-cmap-segcountx2-in-differential-fuzz.md) より前に書かれ、0218 の「今の三つの確かめより先に置く」は、0229 の種類を考えていない。
[ADR 0218](0218-skip-unsorted-table-directories-in-differential-fuzz.md) の実装のプルリクエスト（[#562](https://github.com/tett23/sofel/pull/562)）で、この食い違いが分かった。

二つの条件の比べから外す範囲は、次のとおり違う。

- [ADR 0218](0218-skip-unsorted-table-directories-in-differential-fuzz.md) の条件では、`compare_subset` も `compare_shape` も、HarfBuzz を呼ぶ前に比べをやめる。HarfBuzz が sofel と違う表を読みうるので、結果が一致しても同じ表を比べたことにならないからである。
- [ADR 0229](0229-skip-odd-cmap-segcountx2-in-differential-fuzz.md) の条件では、`compare_subset` は比べをやめ、`compare_shape` は HarfBuzz を呼んで、結果が違うときだけ比べなかったものとする。

[ADR 0218](0218-skip-unsorted-table-directories-in-differential-fuzz.md) の条件のほうが比べから外す範囲が広く、[ADR 0229](0229-skip-odd-cmap-segcountx2-in-differential-fuzz.md) の条件で比べないものは、[ADR 0218](0218-skip-unsorted-table-directories-in-differential-fuzz.md) の条件でもすべて比べない。
したがって、二つの条件の両方が成り立つフォントで [ADR 0218](0218-skip-unsorted-table-directories-in-differential-fuzz.md) の値を返しても、[ADR 0229](0229-skip-odd-cmap-segcountx2-in-differential-fuzz.md) の値で比べなかった違いを報告することは無い。
逆に [ADR 0229](0229-skip-odd-cmap-segcountx2-in-differential-fuzz.md) の値を返すと、HarfBuzz が別の表を読んだシェーピングの結果が、たまたま一致すれば `Same` として数えられる。

## 実装すること

- `allowed_source_difference` は、[ADR 0218](0218-skip-unsorted-table-directories-in-differential-fuzz.md) の目録の条件を最初に、[ADR 0229](0229-skip-odd-cmap-segcountx2-in-differential-fuzz.md) の `seg_count_odd` を二番目に調べる。それより後の順は、[ADR 0222](0222-report-gvar-glyph-count-below-num-glyphs-as-a-warning.md)、[ADR 0224](0224-report-null-ligature-offsets-as-a-warning.md)、[ADR 0221](0221-report-missing-variation-rows-and-broken-varc-stores.md)、[ADR 0228](0228-report-unsorted-aat-lookup-segments-as-a-warning.md) の今の順のままとする。
- [ADR 0229](0229-skip-odd-cmap-segcountx2-in-differential-fuzz.md) の I1 を、「`seg_count_odd` の `Warning` があり、[ADR 0218](0218-skip-unsorted-table-directories-in-differential-fuzz.md) の目録の条件が成り立たないフォントでは、`Some(Allowed::OddSegCountX2)` を返し、`seg_count_odd` の無いフォントでは返さない」と読みかえる。
- 関数の doc comment と、`docs/specifications/verification.md` の `warning:seg_count_odd` の項の「ほかの種類よりも先に調べる」を、この順に直す。この ADR へのリンクをつける。
- この ADR は、[ADR 0218](0218-skip-unsorted-table-directories-in-differential-fuzz.md) の実装と同じプルリクエストで実装する。

## 実装しないこと

- `allowed_source_difference` を、一つの値でなく、比べる関数ごとに種類を独立に調べる形に変えること。[ADR 0228](0228-report-unsorted-aat-lookup-segments-as-a-warning.md) の「実装しないこと」と同じく、別の ADR で扱う。
- [ADR 0229](0229-skip-odd-cmap-segcountx2-in-differential-fuzz.md) の条件を先にすること。上の文脈のとおり、HarfBuzz が別の表を読んだ結果を比べたものとして数えうる。

## 不変条件

- I1: [ADR 0218](0218-skip-unsorted-table-directories-in-differential-fuzz.md) の目録の条件と `seg_count_odd` の両方があるフォントでは、`allowed_source_difference` が `Some(Allowed::UnsortedTableDirectory)` を返し、`compare_subset` と `compare_shape` は HarfBuzz を呼ばずに `Ok(Compared::Skipped)` を返す。
- I2: `seg_count_odd` があり、[ADR 0218](0218-skip-unsorted-table-directories-in-differential-fuzz.md) の目録の条件が成り立たないフォントでは、`allowed_source_difference` が `Some(Allowed::OddSegCountX2)` を返す。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 記録が 16 個以上で昇順でない目録と、segCountX2 が奇数の cmap を持つフォント | `UnsortedTableDirectory`、二つの比べが `Skipped` | I1 |
| `crates/sofel-read/tests/fuzz-inputs/adr0229-cmap-odd-segcountx2.bin`（記録は 12 個で昇順） | `OddSegCountX2` | I2 |

## 受けいれ条件

- A1: I1 と I2 のテストが通る。
- A2: [ADR 0218](0218-skip-unsorted-table-directories-in-differential-fuzz.md) と [ADR 0229](0229-skip-odd-cmap-segcountx2-in-differential-fuzz.md) のテストが通る。

## テスト設計

- `fuzz-hb/tests/adr0230.rs` に、`adr0229-cmap-odd-segcountx2.bin` の目録を 16 個以上の昇順でない記録に組み直したフォントを使う `adr0230_i1_unsorted_directory_wins_over_odd_segcountx2` と、元のフォントを使う `adr0230_i2_odd_segcountx2_without_unsorted_directory` を足す。
- 実装の前に、I1 のテストが落ちることを確かめる（[ADR 0218](0218-skip-unsorted-table-directories-in-differential-fuzz.md) の実装が無ければ `UnsortedTableDirectory` が無いので落ちる）。

## トレードオフ

この ADR は、[ADR 0229](0229-skip-odd-cmap-segcountx2-in-differential-fuzz.md) の I1 の範囲を狭める。
代わりに、二つの条件のあるフォントで、比べから外す範囲の広いほうに決まる。
二つの条件の両方を満たすフォントでも違いを報告しないことは変わらないので、[ADR 0229](0229-skip-odd-cmap-segcountx2-in-differential-fuzz.md) の目的（奇数の segCountX2 での誤った違いの報告を止める）は保たれる。

## 参考文献

- [ADR 0218](0218-skip-unsorted-table-directories-in-differential-fuzz.md)
- [ADR 0229](0229-skip-odd-cmap-segcountx2-in-differential-fuzz.md)
- [PR #562](https://github.com/tett23/sofel/pull/562)
