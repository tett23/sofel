# ADR 0116: FreeType の otvalid が正しい MATH と JSTF を拒む組を、[ADR 0114](0114-math-conformance-and-jstf-queries.md) I3 の例外にする（[ADR 0114](0114-math-conformance-and-jstf-queries.md)の修正）

Status: accepted

## 文脈

[ADR 0114](0114-math-conformance-and-jstf-queries.md) の I3 は、FreeType の otvalid が MATH か JSTF を拒むフォントでは、sofel の検証器がその表に `Error` を報告することを求める。
例外は、MATH のグリフ ID がグリフの数以上であることだけで拒む組だけである。

[ADR 0114](0114-math-conformance-and-jstf-queries.md) の実装（PR #426）で、otvalid が、正しい MATH と JSTF を、otvalid 自身の誤りで拒む組が7つ見つかった。
実装は、これらの表を `Error` にせず、期待される失敗の一覧に書いてマージした。
この ADR は、この扱いを I3 の例外として決める。

## 調査した事項

調べたのは main の `9dcd8428`（2026-12-03）と FreeType 2.15.0 のソースである。

- `conformance/expected-failures-otvalid.txt:28-35` に、[ADR 0114](0114-math-conformance-and-jstf-queries.md) の組が8行ある。
  - 6行は、HarfBuzz のテストのフォント（`MathTestFontEmpty.otf`、`MathTestFontPartial1.otf` から `MathTestFontPartial4.otf`、`MathTestFontPretendToBeCambria.ttf`）の MATH である。
  - 1行は、合成の JSTF（`jstf_fixture/sample`）である。
  - 1行は、[ADR 0114](0114-math-conformance-and-jstf-queries.md) I3 が認めた、MATH のグリフ ID の組（`math_fixture/variant-out-of-range`）である。
- MATH：otvalid の `otv_MATH_validate` は、ヘッダの3つのオフセットを読み（`src/otvalid/otvmath.c:437` から）、0 かどうかを見ずに `table + MathConstants` などの部分表を調べる（`:443` から）。
  オフセットが 0 なら、表の先頭を部分表として調べることになる。
  上の6つのフォントは、MATH のヘッダに 0 のオフセットを持つ。たとえば、`MathTestFontEmpty.otf` のヘッダは版 1.0 の後の3つのオフセットがすべて 0、`MathTestFontPartial1.otf` は MathConstants が 0、`MathTestFontPretendToBeCambria.ttf` は MathGlyphInfo と MathVariants が 0 である（表の目録から MATH の先頭の10バイトを読んで確かめた）。
- JSTF：`otv_JstfPriority_validate`（`src/otvalid/otvjstf.c:42`）は、JstfMax を調べるときに `OTV_NEST2( JstfMax, JstfLookup )` で入れ子の検証の関数を置きかえ（`:100`、`:133`）、元に戻さない。
  そのため、JstfMax を持つ段の後の段と、その後の JstfLangSys を、JstfMax の関数で調べる（実装の報告と、一覧の理由の文による）。
  合成の `jstf_fixture/sample` は、これに当たる。

## 実装すること

- [ADR 0114](0114-math-conformance-and-jstf-queries.md) の I3 に、次の2つの例外を足す。
  - MATH のヘッダのオフセットが 0 であることで、otvalid が拒む組。
  - JSTF で、JstfMax を持つ段の後の段か JstfLangSys を、otvalid が JstfMax の関数で調べて拒む組。
- これらの組は、期待される失敗の一覧に、上の理由とともに書く（いまの一覧のとおり）。
  sofel の検証器は、これらの表に `Error` を報告しない。
- コードとテストは変えない。

### ADRのステータス

この ADR を採択するプルリクエストで、この ADR を `accepted` とし、[ADR 0114](0114-math-conformance-and-jstf-queries.md) を `superseded [{"part":"I3 の例外","by":["docs/adr/0116-otvalid-math-jstf-upstream-exceptions.md"],"kind":"supplement"}]` に改める。

## 実装しないこと

- otvalid の誤りを、sofel の検証器で真似ること。

## 不変条件

- I1: FreeType の otvalid が MATH か JSTF を拒むフォントでは、sofel の検証器はその表に `Error` を報告する。ただし、[ADR 0114](0114-math-conformance-and-jstf-queries.md) I3 の MATH のグリフ ID の組と、上の2つの例外の組を除く（[ADR 0114](0114-math-conformance-and-jstf-queries.md) I3 の置きかえ）。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `MathTestFontEmpty.otf` の MATH | otvalid は拒み、sofel は `Error` を報告しない | I1 |
| 合成の `jstf_fixture/sample` | otvalid は拒み、sofel は `Error` を報告しない | I1 |
| 範囲の外の lookup の番号を持つ合成の JSTF | 両方が拒む | I1 |

## 受けいれ条件

なし（自動のテストで確かめる不変条件だけを決める ADR である）。

## テスト設計

I1 は、いまの `otvalid` の適合テストと期待される失敗の一覧で確かめる。
`crates/sofel-conformance/tests/otvalid.rs:176` の `adr0114_i3_math_and_jstf_rejections_are_errors` を、`adr0116_i1_math_and_jstf_rejections_are_errors` に付けなおす。
いまのテストは通るので、一覧から上の行を1つ消した写しで、テストが失敗することを確かめる。

## トレードオフ

- otvalid が拒む表を sofel が受け付ける組が増える。
  代わりに、正しい表を `Error` と報告せずに済む。

## 参考文献

- [ADR 0114](0114-math-conformance-and-jstf-queries.md)
- FreeType 2.15.0 `src/otvalid/otvmath.c`、`src/otvalid/otvjstf.c`
- PR #426（2026-12-03）
