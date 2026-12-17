# ADR 0236: サブセット化の GDEF でヘッダだけでなく副表のサニタイズを行う

Status: accepted-pending

## 文脈

定期の fuzz の `fuzz (subset)` は、実行 `49307932960`（`crash-a56606ecc2bea8d87b690df4cbf5581d59f87029`）、実行 `49315524365`（`crash-784ad86461d437b014a7249e49181117fe5dd590`）、実行 `49374219948`（`crash-284bd8151df91b41e3e45794027e6f16b65fc644`）で同じ失敗を報告した（#581）。
`fuzz (subset)` は、[ADR 0022](0022-subsetting.md) に従って、出力の sfnt の変更された表に検証器の `Error` が無いことを検査する（`fuzz/src/lib.rs:1560-1568`）。

しかし、これら 3 件の入力では、元の `GDEF` の副表に範囲外オフセットや未知の形式があるにもかかわらず、`sofel-subset` がサブセット化を成功させ、検証器の `Error` を含む壊れた `GDEF` を出力した。
この ADR は、サブセット化で `GDEF` を扱う前に HarfBuzz と同じく副表を含めてサニタイズし、要素数に長さが足りない `AttachPoint` を切り詰めたまま写さないことを決める。

## 調査した事項

3 件の入力（`crash-a56606ec`、`crash-784ad864`、`crash-284bd815`）をローカルで再現すると、元の `GDEF`（長さ 200 バイト）はいずれも `sofel_read::gdef::validate` で `UnknownFormat` と複数の `OffsetOutOfBounds` の `Error` を出し、`sofel_read::layout::sanitize::assess(gdef::TAG, Some(gdef))` でも `Admission::Discarded` になった。
また、同じ 3 件を HarfBuzz 15.1.0 の `hb-subset` に渡すと、いずれも失敗（`None`）を返した。

それにもかかわらず、現在の `sofel_subset` は 3 件すべてで成功（192 バイトから 240 バイト、出力 `GDEF` は 114 バイトから 162 バイト）し、出力の `validate::sfnt` で `OffsetOutOfBounds` の `Error` が 2 件ずつ発生した。

原因は 2 箇所にある。
1 つ目は、`crates/sofel-subset/src/tables/mod.rs:342` が `GDEF` の受理判定に `crate::layout::gdef::header_sanitizes(src)` だけを使っていることである。
`header_sanitizes`（`crates/sofel-subset/src/layout/gdef.rs:349-359`）はバージョンが 1.x でヘッダ長が 12、14、18、38 バイト以上あるかしか調べず、各副表を検査しない。
これに対し、HarfBuzz 15.1.0 の `GDEF::sanitize`（`src/OT/Layout/GDEF/GDEF.hh:623-656`）はヘッダに加えて `glyphClassDef`、`attachList`、`ligCaretList`、`markAttachClassDef`、`markGlyphSetsDef`、`itemVarStore` をすべて検査し、`sanitize` に通らない `GDEF` では `hb_subset` を失敗させる。
`sofel-read` はすでに `GDEF::sanitize` に合わせた判定関数 `sofel_read::layout::sanitize::assess`（`crates/sofel-read/src/layout/sanitize/gdef.rs:205-251`、[ADR 0059](0059-layout-sanitizer-diagnostics.md)）を持っている。

2 つ目は、`crates/sofel-subset/src/layout/gdef.rs:151-176` の `attach_list` が `AttachPoint` を写す際（`:165-169`）、要素数 `p.u16(0)` に対する境界検査を行わず `D::slice`（`crates/sofel-subset/src/layout/data.rs:76-79`）で末尾までに切り詰めた短いバイト列を元の大きい要素数のまま直列化していることである。

## 実装すること

- `crates/sofel-subset/src/tables/mod.rs:342` で `header_sanitizes(src)` の代わりに、`sofel_font::read::layout::sanitize::assess(tag, Some(src)) == Admission::Accepted` を用いて `GDEF` と全副表をサニタイズし、`Accepted` でない場合は `Err(SubsetError::Malformed { tag })` を返す。
- `crates/sofel-subset/src/layout/gdef.rs:151-176` の `attach_list` で、`p.u16(0)` に基づく `AttachPoint` の必要バイト数が `p.0.len()` に収まらない場合は切り捨てて壊れたデータを写さず失敗させ、`p.is_null()` 以外の壊れたオフセットを見逃さないようにする。
- `sofel_font::read::layout::sanitize::assess` の `GDEF` 経路（`crates/sofel-read/src/layout/sanitize/gdef.rs:10-21, 67, 100-102`）が `GDEF.hh:623-656` と完全に同じ判定になること（未知形式の `Coverage` や `CaretValue` や `MarkGlyphSetsDef` の扱いや予算消費を含む）を単体テストで確かめ、食い違いがあれば同じ変更で合わせる。
- `crates/sofel-subset/tests/fuzz-inputs/` に 3 件の入力のうち代表的な入力の最小フォントを置き、[docs/specifications/subsetting.md](../specifications/subsetting.md) の `GDEF` の記述に副表を含めてサニタイズする旨をこの ADR へのリンクとともに書く。

## 実装しないこと

- 検証器の `Error` が無い入力で `GDEF` を黙って落としてサブセット化を成功させること。
  HarfBuzz と同じくサニタイズの失敗時は `SubsetError::Malformed { tag: GDEF }` で失敗させる（[ADR 0022](0022-subsetting.md)）。
- `GSUB` と `GPOS` のサニタイズ規則の変更（別 ADR で扱う）。

## 不変条件

- I1: `GDEF` のヘッダは収まるが副表（`GlyphClassDef`、`AttachList`、`LigCaretList`、`MarkAttachClassDef`、`MarkGlyphSetsDef`、`ItemVariationStore` のいずれか）のオフセットや配列長が表に収まらないフォントをサブセット化すると、`SubsetError::Malformed { tag: GDEF }` を返す。
- I2: `header_sanitizes` と同じ範囲で正しい `GDEF`（バージョン 1.0 から 1.5、および副表オフセットがすべて `0` または正しい副表を持つもの）は、従来どおりサブセット化が成功し、出力に検証器の `Error` が無い。
- I3: サブセット化が成功して `GDEF` を出力するとき、出力の `GDEF` は `validate::sfnt`（`gdef::validate`）で `Error` を出さない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| バージョン 1.0 で 12 バイト以上の空 `GDEF`（`adr0022_header_sanitize.rs` の入力） | サブセット化が成功し、`Error` が無い | I2, I3 |
| `crash-a56606ec`、`crash-784ad864`、`crash-284bd815` の各入力 | `Err(SubsetError::Malformed { tag: GDEF })` を返す | I1 |
| `AttachList` の `AttachPoint` の配列長が表の末尾を超える最小フォント | `Err(SubsetError::Malformed { tag: GDEF })` を返す | I1 |
| `LigCaretList` または `MarkGlyphSetsDef` のオフセットが範囲外のフォント | `Err(SubsetError::Malformed { tag: GDEF })` を返す | I1 |
| 有効な `AttachList` と `LigCaretList` を持つフォントのサブセット化 | 成功し、出力の `GDEF` に `Error` が無く、`hb-subset` と一致する | I2, I3 |

## 受けいれ条件

- A1: I1 から I3 のテストが通る。
- A2: `crates/sofel-subset/tests/adr0022_header_sanitize.rs`、`layout.rs`、`adr0109.rs` および `fuzz` の `check_subset` が通る。
- A3: `crash-a56606ec`、`crash-784ad864`、`crash-284bd815` を `fuzz::check_subset` に渡してパニックしない。

## テスト設計

- `crates/sofel-subset/tests/adr0236.rs` に次のテストを足す。
  - `AttachList`、`LigCaretList`、`MarkGlyphSetsDef`、`ClassDef`、`ItemVariationStore` の各副表が壊れたフォントで `Malformed { tag: GDEF }` を確かめる `adr0236_i1_broken_gdef_subtables_return_malformed`
  - `crash-a56606ec`、`crash-784ad864`、`crash-284bd815` の設定とフォント（または最小化入力）で失敗を確かめる `adr0236_i1_fuzz_inputs_return_malformed`
  - 有効な `GDEF`（`AttachList` を含む）が成功し、出力に `gdef::validate` の `Error` が無いことを確かめる `adr0236_i2_i3_valid_gdef_subsets_without_error`
- `fuzz/tests/adr0236.rs` に 3 件の元入力を `check_subset` で検証する `adr0236_a3_subset_fuzz_crashes_do_not_panic` を足す。
- 実装の前に `adr0236_i1_fuzz_inputs_return_malformed` と `adr0236_a3_subset_fuzz_crashes_do_not_panic` が失敗することを確かめる。

## トレードオフ

`GDEF` のサブセット化のたびに副表のサニタイズ走査が増えるが、予算は `data.len() * 64` 以内に抑えられており、`GSUB` と `GPOS` のサニタイズと同様に線形時間で終わる。
代わりに、壊れた副表を無視して破損した `GDEF` を出力する不具合をなくし、HarfBuzz の `hb-subset` との一致と出力の妥当性を守れる。

## 参考文献

- [ADR 0022: サブセット化](0022-subsetting.md)
- [ADR 0059: レイアウト表のサニタイザと診断](0059-layout-sanitizer-diagnostics.md)
- `crates/sofel-subset/src/tables/mod.rs:342`
- `crates/sofel-subset/src/layout/gdef.rs:151-176, 349-359`
- `crates/sofel-read/src/layout/sanitize/gdef.rs:205-251`
- HarfBuzz 15.1.0 `src/OT/Layout/GDEF/GDEF.hh:107-111, 623-656`
