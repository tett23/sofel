# ADR 0224: GSUB の LigatureSet の null の Ligature のオフセットに、検証器は Warning を報告し、差分 fuzz はサブセット化を比べない

Status: accepted-pending

## 文脈

[ADR 0205](0205-differential-fuzz-against-harfbuzz.md) の差分の fuzz（`fuzz-hb/` の `diff_subset`）が、サブセット化の出力が HarfBuzz と食い違う入力 `crash-b74ea54030ea159206aefde9c3040010a1a8d8be`（4726 バイト）を見つけた。
この入力の GSUB は、LigatureSubst の LigatureSet に、値が 0 の Ligature のオフセットを持つ。

この ADR の「検証器」は `sofel_read::validate::sfnt` を、「`Error`」と「`Warning`」はその診断の `Severity::Error` と `Severity::Warning` を指す。
「null の Ligature のオフセット」は、LigatureSet の `ligatureOffsets` の要素のうち、値が 0 のものを指す。
「Null の Ligature」は、HarfBuzz が null のオフセットの先として読む `Null(Ligature)`、すなわち `ligGlyph` が 0 で `componentCount` が 0 の Ligature を指す。
「成分の無い合字」は、null でないオフセットの先の、`componentCount` が 0 の Ligature を指す。

HarfBuzz と sofel は、null の Ligature のオフセットを違う形で読む。
HarfBuzz は Null の Ligature として読み、成分の無い合字なので、残すグリフの判定（`intersects`）を素通りさせる。
その結果、HarfBuzz は、そのグリフを LigatureSubst の新しい Coverage に残す一方で、null のオフセットの LigatureSet を書かず、Coverage のグリフの数と LigatureSet の数が合わない表を出力する。
sofel は null のオフセットを読み飛ばすので、そのグリフを残さず、lookup と feature を除き、検証器の通る出力を返す。
[ADR 0022](0022-subsetting.md) は、検証器の通る出力か誤りを返すことを保証する（[0022-subsetting.md#L261](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/docs/adr/0022-subsetting.md#L261)）。
そのため、sofel は HarfBuzz と同じバイト列を書けない。

sofel は、この表でも決まった結果で読む。
シェーピングでは、null の Ligature のオフセットの合字を当てず、HarfBuzz も Null の Ligature を当てないので、置きかえの結果は同じである。
サブセット化では、null のオフセットを読み飛ばした出力を返す（「調査した事項」）。

持ち主は、2026-12-14 のレビューで、検証器の重大度について次の方針を決めた（ファイルにはまだ無い、レビューでの決定である）。

> 描画できるならerrorにせずwarning。既存フォントを壊したくないが、おかしいということは検証したい

この ADR では、この方針を「持ち主の方針」と呼ぶ。
この ADR は、持ち主の方針を二つの約束として読む。
一つ目は、sofel が欠陥のある表でも決まった結果で描けるなら、検証器は `Error` ではなく `Warning` を報告することである。
二つ目は、今まで検証器を通っていたフォントを、検証器の変更で `Error` にしないことである。
null の Ligature のオフセットは、上で述べたとおり sofel が決まった結果で読むので、`Warning` になる。

検証器は、成分の無い合字を `Error` の `EmptyInputSequence` として報告する。
`EmptyInputSequence` は `Error` の種類なので、null の Ligature のオフセットには使えない。
また、sofel のシェーピングは、成分の無い合字ではグリフを置きかえ、null の Ligature のオフセットでは何もしないので、二つは sofel の中で同じ読み方でもない。
そのため、null の Ligature のオフセットには、`Warning` の新しい種類が要る。

差分 fuzz は `Warning` だけのフォントを比べる（[fuzz-hb/src/lib.rs#L130-L141](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/fuzz-hb/src/lib.rs#L130-L141)）。
検証器が `Warning` を報告するだけでは、この入力は食い違いとして報告され続ける。
[ADR 0205](0205-differential-fuzz-against-harfbuzz.md) は、認めた違いの新しい条件を「理由とともに足し、HarfBuzz に合わせる直しか、違いを認める ADR で決める」と定める（[0205-differential-fuzz-against-harfbuzz.md#L116](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/docs/adr/0205-differential-fuzz-against-harfbuzz.md#L116)）。
この ADR は、その「違いを認める ADR」である。

考えられる直し方は、三つある。

- 案 (a)：サブセット化で、null の Ligature のオフセットを HarfBuzz と同じく Null の Ligature として扱い、HarfBuzz と同じ Coverage を作ったうえで、その表を `SubsetError::Malformed { tag: GSUB }` にする。
- 案 (b)：検証器が、null の Ligature のオフセットを `Error`（`EmptyInputSequence`）として報告する。
- 案 (c)：検証器が、null の Ligature のオフセットを `Warning` の新しい種類として報告し、差分 fuzz は、元のフォントにその種類があればサブセット化を比べない。

この ADR は案 (c) を選ぶ。
案 (b) は持ち主の方針に反する。
比べた理由は「トレードオフ」の節に書く。

この ADR が決めることは、次の三つである。

- 検証器は、null の Ligature のオフセットごとに、`Warning` の新しい種類 `null_ligature_offset` を報告する。
- 差分 fuzz の `compare_subset` は、元のフォントにこの種類の診断があれば、比べずに `Compared::Skipped` を返す。
  この条件を、認めた違い `Allowed::NullLigatureOffset`（理由の名前は `warning:null_ligature_offset`）とする。
  `compare_shape` は、このフォントでも比べ続ける。
- サブセット化とシェーピングの読み方は変えない。

## 調査した事項

sofel のコードは origin/main のコミット `540ecde6a0fd3589bcf5994236ada90f2ff15f76` で読み、この節のリンクはこのコミットを指す。
HarfBuzz は 15.1.0（`testdata.lock` のコミット `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`）で読んだ。
動かしたのは、ビルド済みの `fuzz-hb/target/x86_64-unknown-linux-gnu/release/diff_subset` と `diff_shape`、`target/debug/sofel-validate`、`target/debug/sofel-subset` である。

### 再現

調査では、二つの CFF2 のグリフ（グリフ 1 が A、グリフ 2 が B）を持つ小さなフォントに、次の 80 バイトの GSUB を足した、938 バイトの入力 `gsub-null-ligature-offset.bin` を作った。

```text
00010000 000a 001e 002c
0001 44464c54 0008  0004 0000  0000 ffff 0001 0000
0001 6c696761 0008  0000 0001 0000
0001 0004  0004 0000 0001 0008
0001 0012 0001 0008
0001 0000
0002 0002 0002
0001 0001 0001
```

ScriptList は DFLT の一つ、FeatureList は `liga` の一つ、LookupList は型 4 の lookup の一つである。
LigatureSubst の形式 1（オフセット 56）は、Coverage（オフセット 74、形式 1、グリフ 1 の一つ）と、LigatureSet の一つ（オフセット 64）を持つ。
LigatureSet は 1 個の Ligature のオフセットを持ち、その値が 0 である。
オフセット 68 の 6 バイト（`ligGlyph` 2、`componentCount` 2、成分 2）は、どこからも指されない元の Ligature である。
対照の入力 `gsub-control-same.bin` は、この 0 を 4 にしたもので、ほかのバイトは等しい。
先頭の 6 バイトは `00 00 00 00 7f 60` で、`diff_subset` はこれを flags 0、グリフ 0 から 127、Unicode U+0020 から U+0080 として読む。

| 入力 | 元のフォントの検証器 | `diff_subset` | HarfBuzz の出力の検証器 | sofel の出力の検証器 |
| --- | --- | --- | --- | --- |
| `gsub-null-ligature-offset.bin` | GSUB の診断なし | 食い違い（sofel 816 バイト、HarfBuzz 852 バイト、GSUB と head が違う） | 調査の報告では `CoverageCountMismatch` の `Error` | 診断なし |
| `gsub-control-same.bin` | 診断なし | 食い違いなし | （比べていない） | 診断なし |

`diff_subset` と元のフォントと sofel の出力の検証器は、この ADR を書くときに動かして確かめた。
元の入力 `crash-b74ea540…` でも、HarfBuzz の出力に検証器は `coverage_count_mismatch` の `Error`（「GSUB+0x192: error: 0 entries for 1 covered glyphs」）を報告し、sofel の出力には何も報告しない。
この二つの出力の検証器も、この ADR を書くときに `sofel-validate` で確かめた。

### HarfBuzz の読み方

LigatureSet の要素は null を許すオフセットで、0 の先は `Null(Ligature)` になる。
`Ligature::intersects` はすべての成分が集合にあることで、成分が無ければ真になる（[Ligature.hh#L29-L33](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Layout/GSUB/Ligature.hh#L29-L33)）。
`intersects_lig_glyph` は `ligGlyph` が集合にあることで、Null の Ligature ではグリフ 0 を問う。
グリフ 0 は、サブセット化の GSUB のグリフの集合に必ず入る（[hb-subset-plan.cc#L460](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-subset-plan.cc#L460)）。
そのため、`LigatureSet::intersects_lig_glyph` は、null のオフセットを一つでも持つ LigatureSet で真になる（[LigatureSet.hh#L37-L46](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Layout/GSUB/LigatureSet.hh#L37-L46)）。

`LigatureSubstFormat1::subset` は、古い Windows 7 の不具合のために、LigatureSet を書く前に新しい Coverage を作る（[LigatureSubstFormat1.hh#L166-L208](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Layout/GSUB/LigatureSubstFormat1.hh#L166-L208)）。
新しい Coverage は、グリフの集合にあり、`intersects_lig_glyph` が真の LigatureSet を持つグリフである（[#L178-L186](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Layout/GSUB/LigatureSubstFormat1.hh#L178-L186)）。
その後、Coverage に残したグリフの LigatureSet を `subset_offset_array` で書き、書けなかった LigatureSet は配列から外す（[#L199-L205](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Layout/GSUB/LigatureSubstFormat1.hh#L199-L205)、[hb-ot-layout-common.hh#L232-L258](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-layout-common.hh#L232-L258)）。
`LigatureSet::subset` は、書けた Ligature が無ければ偽を返す（[LigatureSet.hh#L188-L204](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Layout/GSUB/LigatureSet.hh#L188-L204)）。
null のオフセットは、`OffsetTo::serialize_subset` が先を見ずに偽を返すので、書けない（[hb-open-type.hh#L450-L455](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-open-type.hh#L450-L455)）。
したがって、LigatureSet のうち判定を通る要素が null のオフセットだけなら、そのグリフは Coverage に残り、LigatureSet は書かれず、Coverage と配列の数が合わなくなる。
判定を通る null でない Ligature が同じ LigatureSet にあれば、その Ligature が書かれるので、数は合う。

MultipleSubst は、Sequence を書けたグリフだけで新しい Coverage を作る（[MultipleSubstFormat1.hh#L125-L134](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Layout/GSUB/MultipleSubstFormat1.hh#L125-L134)）。
Coverage を先に作るのは LigatureSubst の形で、この数の食い違いは LigatureSubst に固有だと見込む（ほかの型と GPOS は調べていない）。

シェーピングでは、`Ligature::apply` は成分の数が 0 なら何もしない（[Ligature.hh#L105-L110](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Layout/GSUB/Ligature.hh#L105-L110)）。
Null の Ligature も、`componentCount` が 0 の null でない Ligature も、HarfBuzz の中では同じ値として読まれる。

HarfBuzz の sanitize は、null のオフセットを通す。
OpenType の仕様は、LigatureSet の `ligatureOffsets` を Ligature の表へのオフセットの配列と定め、null を許すとは書いていない。

### sofel の読み方

サブセット化の `ligatures` は、LigatureSet のオフセットを読み、null のオフセットを除く（[data.rs#L138-L147](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/layout/data.rs#L138-L147)）。
この関数は、新しい Coverage の判定（[gsub.rs#L171-L183](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/layout/gsub.rs#L171-L183)）、LigatureSet を書く処理（[gsub.rs#L217-L252](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/layout/gsub.rs#L217-L252)）、閉包（[closure.rs#L163](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/layout/closure.rs#L163)）、lookup を残すかの判定（[closure.rs#L304-L314](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/layout/closure.rs#L304-L314)）の四か所が使う。
null のオフセットだけの LigatureSet は、どこでも空の LigatureSet と同じになり、グリフは Coverage に残らず、lookup も残らない。

一方、`data.rs` のモジュールの注釈は、HarfBuzz の Null の物の読み方に合わせると書く（[data.rs#L1-L6](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-subset/src/layout/data.rs#L1-L6)）。
`ligatures` の null の除外は、この方針の例外である。

検証器の GSUB の確かめは、LigatureSet の各オフセットを `follow` でたどる（[gsub.rs#L478-L501](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/gsub.rs#L478-L501)）。
`follow` は値が 0 のオフセットに何も報告せず `None` を返す（[walk.rs#L163-L173](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/layout/walk.rs#L163-L173)）。
null でない Ligature の `componentCount` が 0 なら、検証器は「HarfBuzz applies no ligature of no components.」の注釈とともに `EmptyInputSequence` を報告する（[gsub.rs#L494-L497](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/gsub.rs#L494-L497)）。
`EmptyInputSequence` は「入力の無い文脈か、成分の無い合字」を表す `Error` で、表示は「an input sequence or ligature has no glyphs」である（[diag.rs#L673-L675](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/diag.rs#L673-L675)、[diag.rs#L893](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/diag.rs#L893)、[diag.rs#L1765](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/diag.rs#L1765)）。
仕様書も、成分の無い合字を `Error` とすると書く（[fonts.md#L72](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/docs/specifications/fonts.md#L72)）。

### シェーピングでの読み方

sofel のシェーピングは、LigatureSet の Ligature を `filter_map` で読み、null のオフセットを除く（[sofel-shape/src/layout/gsub.rs#L73-L88](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-shape/src/layout/gsub.rs#L73-L88)）。
null のオフセットの合字は、当てる候補にならない。
HarfBuzz は null のオフセットを Null の Ligature として読み、`Ligature::apply` は `componentCount` が 0 なので何もせず偽を返す（[Ligature.hh#L105-L110](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Layout/GSUB/Ligature.hh#L105-L110)）。
したがって、null の Ligature のオフセットでは、どちらも何も置きかえない。
違いうるのは、LigatureSet の速い経路に入るかの判定である。
HarfBuzz はオフセットの数で（[LigatureSet.hh#L93-L109](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Layout/GSUB/LigatureSet.hh#L93-L109)）、sofel は読める Ligature の数で決める（[sofel-shape/src/layout/gsub.rs#L224-L236](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-shape/src/layout/gsub.rs#L224-L236)）。
二つの経路は、置きかえの結果は同じで、`unsafe_to_concat` の印の付け方だけが違いうる（コードを読んでの期待）。
差分 fuzz はグリフの番号、クラスタ、送り幅、ずれを比べ、印は比べない（[fuzz-hb/src/lib.rs#L276-L291](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/fuzz-hb/src/lib.rs#L276-L291)）。

再現の 2 個のフォントを、文字列 `A`、`AB`、`BA` で `diff_shape` にかけ、どれも食い違いを報告しないことを確かめた。
null の Ligature のオフセットと正しい Ligature を同じ LigatureSet に持つフォントは、作って動かしていない。

一方、null でない Ligature の `componentCount` が 0 のとき、sofel の `Ligature::new` は成分を空とし（[sofel-read/src/gsub.rs#L213-L229](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/gsub.rs#L213-L229)）、`apply_ligature` は成分の数を 1 とみなしてグリフを `ligGlyph` に置きかえる（[sofel-shape/src/layout/gsub.rs#L198-L206](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-shape/src/layout/gsub.rs#L198-L206)）。
HarfBuzz はこの合字を当てない。
したがって、sofel の中では、null の Ligature のオフセットと成分の無い合字は、同じ読み方ではない（コードを読んでの理解で、動かしてはいない）。

### null のオフセットの先例

docs/adr と仕様書で、GSUB と GPOS の null のオフセットを扱う決まりを探した。
仕様書は、サブテーブルが直接持つ Coverage、ClassDef、MarkArray、AnchorMatrix、LigatureArray のオフセットが 0 か読めないとき、HarfBuzz と同じく空の表として読むと書く（[fonts.md#L70](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/docs/specifications/fonts.md#L70)）。
null のオフセットそのものを検証器が診断する先例は、見つからなかった。
検証器は、レイアウトの表の null のオフセットを、どこでも報告せずに読み飛ばす（上の `follow`）。
この ADR は、null の Ligature のオフセットだけを、HarfBuzz のサブセット化が壊れた出力を返す形であることを理由に、その例外とする。

### 差分 fuzz の認めた違い

認めた違いは `Allowed` の列挙に理由の名前とともに置き、今は `upstream:varstore-encoding-order` の `VarstoreEncodingOrder` の一つだけである（[fuzz-hb/src/lib.rs#L60-L73](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/fuzz-hb/src/lib.rs#L60-L73)）。
この条件は二つの出力の違う表で決まり（[#L256-L274](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/fuzz-hb/src/lib.rs#L256-L274)）、当たれば `compare_subset_results` が `Compared::Skipped` を返す（[#L205](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/fuzz-hb/src/lib.rs#L205)）。
`compare_subset_results` は、sofel が失敗し HarfBuzz の出力に検証器の `Error` があるときも飛ばすが、この入力では sofel が成功するので当たらない（[#L213-L215](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/fuzz-hb/src/lib.rs#L213-L215)）。

## 実装すること

### 診断の種類

- `sofel_read::Kind` に、null の Ligature のオフセットを表す種類 `NullLigatureOffset` を足す。
  値は持たない。
- 重大度は `Warning`、`Kind::id` は `null_ligature_offset` とする。
- 表示は「a ligature offset is null; HarfBuzz reads it as a ligature of no components」とする。

### 検証器

- `crates/sofel-read/src/gsub.rs` の LigatureSubst の確かめ（形式 1 と 2）は、LigatureSet の Ligature のオフセットの値が 0 なら、そのオフセットの欄の位置に `NullLigatureOffset` を報告する（[gsub.rs#L478-L501](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/crates/sofel-read/src/gsub.rs#L478-L501)）。
  オフセットの幅は、今と同じく形式 1 で 2 バイト、形式 2 で 3 バイトである。
- 値が 0 でないオフセットの確かめ（成分の無い合字の `EmptyInputSequence` を含む）は変えない。

### 差分 fuzz

- `fuzz-hb/src/lib.rs` の `Allowed` に、`NullLigatureOffset` を足す。
  注釈には、理由の名前 `warning:null_ligature_offset` と、「GSUB の LigatureSet に null の Ligature のオフセットがあると、HarfBuzz のサブセット化は Coverage と LigatureSet の数の合わない LigatureSubst を書き、sofel はそのオフセットを読み飛ばす（ADR 0224）」という理由を書く。
- 理由の名前の `warning:` は、元のフォントに検証器の `Warning` の種類があることで決まる認めた違いを表す。
  後ろには、その種類の識別子を続ける。
- `compare_subset` は、`valid_font` の後、サブセット化を動かす前に、検証器が元のフォントに `NullLigatureOffset` を一つでも報告すれば、`Ok(Compared::Skipped)` を返す。
  `Allowed` の値を元のフォントから求める関数（たとえば `allowed_source_difference(&Font) -> Option<Allowed>`）を置き、`compare_subset` から呼ぶ。
- `compare_shape` は変えない。
  「シェーピングでの読み方」の節のとおり、置きかえの結果は同じと見込み、再現のフォントでも同じだったからである。
- この種類の無いフォントの比べ方は変えない。

### サブセット化とシェーピング

- サブセット化（`crates/sofel-subset`）とシェーピング（`crates/sofel-shape`）は変えない。
  null の Ligature のオフセットを持つフォントでは、サブセット化は今と同じく、そのオフセットを読み飛ばした出力を返す。

### 仕様書

- [docs/specifications/fonts.md](../specifications/fonts.md) の GSUB と GPOS の検証器の項（72 行）に、null の Ligature のオフセットを `null_ligature_offset`（`Warning`）として報告することと、HarfBuzz がそれを成分の無い合字として読み、sofel が読み飛ばすことを書き、この ADR へのリンクを付ける。
  読み手によってサブセット化の結果が変わるが、sofel は決まった結果で読むので、持ち主の方針により `Warning` とすることも書く。
- [docs/specifications/verification.md](../specifications/verification.md) の差分 fuzz の認めた違いの段落（[verification.md#L88-L90](https://github.com/tett23/sofel/blob/540ecde6a0fd3589bcf5994236ada90f2ff15f76/docs/specifications/verification.md#L88-L90)）に、`warning:null_ligature_offset`（元のフォントに `null_ligature_offset` があれば、サブセット化を比べない）を足し、この ADR へのリンクを付ける。

### テストの入力

- 回帰テストの入力を `crates/sofel-read/tests/fuzz-inputs/` に置き、同じディレクトリの README.md に記録を足す（テスト設計を参照）。
  ディレクトリがまだ無ければ作る。

## 実装しないこと

- 案 (a)（サブセット化を Null の物の読み方に合わせ、`Malformed` にする）と、案 (b)（検証器の `Error` にする）。
  理由は「トレードオフ」の節に書く。
- `EmptyInputSequence` の重大度を変えること。
  成分の無い合字では、sofel のシェーピングはグリフを置きかえ、HarfBuzz は当てない（「シェーピングでの読み方」の節、コードを読んでの理解）。
  sofel が決まった結果で読むので、持ち主の方針では `Warning` に変える候補になるが、`EmptyInputSequence` は入力の無い文脈も含み、差分 fuzz の扱いも要る。
  別の ADR で扱う（未決事項）。
- null の LigatureSet のオフセットを診断すること。
  HarfBuzz では、Null の LigatureSet は Ligature を持たないので `intersects_lig_glyph` が偽になり、グリフは Coverage に残らない。
  数の食い違いは起きないと見込む（コードを読んでの期待）。
- MultipleSubst の Sequence、AlternateSubst の AlternateSet、GPOS の PairSet などの、ほかの null のオフセットを診断すること。
- サブセット化の `ligatures` の null の除外を、`data.rs` の Null の物の方針に合わせて直すこと。
- 差分 fuzz の `compare_shape` を、このフォントで飛ばすこと。
  置きかえの結果は同じと見込み、飛ばすとシェーピングのほかの違いまで見落とすからである。
- [docs/specifications/fonts.md](../specifications/fonts.md) の重大度の定義（92 行）を、持ち主の方針に合わせて書き直すこと。
  定義の書き直しは、持ち主の方針を明文にする別の ADR で扱う（未決事項）。

## 不変条件

I1 から I3 は、検証器が GSUB の LookupList から LigatureSubst のサブテーブルにたどり着き、LigatureSet を読める入力について述べる。
「新しい診断」は、種類が `NullLigatureOffset` の診断を指す。
「前の実装」は、この ADR を実装する前の sofel を指す。
I6 と I7 の入力は、`Font::new` で開けて、検証器が `Error` を報告しないフォントとする。

- I1: LigatureSet の Ligature のオフセットの値が 0 なら、検証器はそのオフセットの欄の位置に、重大度が `Warning` の新しい診断をちょうど一つ報告する。
- I2: 値が 0 でない Ligature のオフセットについては、検証器の報告は前の実装と等しい。
- I3: null の LigatureSet のオフセット（LigatureSubst の `ligatureSetOffsets` の 0）には、検証器は今と同じく何も報告しない。
- I4: サブセット化の結果（出力のバイト列か誤り）は、どの入力でも、前の実装の結果と等しい。
- I5: どの入力でも、検証器が報告する `Error` の診断の列は、前の実装と等しい。
- I6: 新しい診断のあるフォントでは、`compare_subset` は要求によらず `Ok(Compared::Skipped)` を返す。
- I7: `compare_shape` の結果は、どのフォントでも前の実装と等しい。
  新しい診断の無いフォントでは、`compare_subset` の結果も前の実装と等しい。

| 入力の LigatureSet | 期待 | 不変条件 |
| --- | --- | --- |
| Ligature の数 0（空の LigatureSet） | 報告なし | I2 |
| 1 個のオフセットが 0（`gsub-null-ligature-offset.bin`） | 欄の位置（GSUB の 66）に `Warning` の新しい診断が一つ、`Error` なし、`compare_subset` は `Compared::Skipped`、`compare_shape` は `AB` で `Compared::Same` | I1, I5, I6, I7 |
| 1 個のオフセットが 4（`gsub-control-same.bin`） | 報告なし、`compare_subset` は `Compared::Same` | I2, I7 |
| 2 個のオフセットの一つが 0、もう一つが正しい Ligature | 0 の欄に新しい診断が一つだけ | I1, I2 |
| 2 個のオフセットがどちらも 0 | 新しい診断が二つ | I1 |
| 形式 2（24 ビット）で、1 個のオフセットが 0 | 新しい診断が一つ | I1 |
| null でない Ligature で `componentCount` が 0 | 今と同じく `Error` の `EmptyInputSequence` が一つ（Ligature の `componentCount` の欄の位置）、新しい診断なし | I2, I5 |
| オフセットが表の外を指す | 今と同じ報告 | I2 |
| LigatureSubst の `ligatureSetOffsets` の 0 | 報告なし | I3 |
| `gsub-null-ligature-offset.bin` をサブセット化する | 今と同じ出力（グリフ 1 を Coverage に残さず、lookup と feature を除く） | I4 |

最初の 3 行の今の振る舞い（報告なし、`diff_subset` は 1 行目で食い違いを報告し 3 行目で報告しない、`diff_shape` はどちらも報告しない）と、最後の行の今の出力は、調査で動かして確かめた。
`Compared::Skipped` の期待は、この ADR の実装の後の振る舞いで、まだ確かめていない。
ほかの行は、コードを読んでの期待である。

## 受けいれ条件

- A1: 不変条件 I1 から I7 のテストが通る。
- A2: `sofel-read` と `sofel-subset` の既存のテストと、`fuzz-hb/tests/adr0205.rs` が通る。
- A3: `gsub-null-ligature-offset.bin` を `diff_subset` にかけると、食い違いを報告しない（認めた違いで飛ばす）。
  元の入力 `crash-b74ea540…` も同じく食い違いを報告しない。
- A4: この ADR は `Error` を足さないので、`target/testdata` のフォントに、この ADR による `Error` は出ない（I5）。
  新しい `Warning` の出るフォントの数と名前は、実装のときに `sofel-validate` で数え、実装のプルリクエストに書く。
  検証器の `Warning` を照らす適合テスト（otvalid との照合を含む）があれば、その期待も同じプルリクエストで直す（どのテストが照らすかは未確認）。

## テスト設計

- 検証器のテストは `crates/sofel-read/tests/adr0224.rs` に置き、名前は `adr0224_i<番号>_<内容>` とする（たとえば `adr0224_i1_null_ligature_offset_is_a_warning`、`adr0224_i1_null_ligature_offset_in_format_2_is_a_warning`、`adr0224_i2_valid_ligature_offset_reports_nothing`、`adr0224_i2_empty_ligature_stays_an_error`、`adr0224_i3_null_ligature_set_offset_reports_nothing`、`adr0224_i5_no_new_error`）。
- GSUB だけの行は、「再現」の節の 80 バイトの GSUB を基にテストの中でバイト列を組み、GSUB の検証の関数にかけて確かめる。
  80 バイトの GSUB の 16 進は、次のとおりである。

  ```text
  00010000000a001e002c000144464c540008000400000000ffff0001000000016c6967610008000000010000000100040004000000010008000100120001000800010000000200020002000100010001
  ```

- フォントの行は、`gsub-null-ligature-offset.bin` から先頭の 6 バイトを除いた 932 バイトのフォントを `crates/sofel-read/tests/fuzz-inputs/adr0224-gsub-null-ligature-offset.bin` に置き、`validate::sfnt` にかけて確かめる。
  対照は、テストの中で GSUB のオフセット 66 の 2 バイトを 4 に書き換えて作る。
- I5 は、境界の表の各行で、`Error` の診断の列を取り出し、前の実装の結果（実装の前に記録した列）と比べる。
- README.md には、元の fuzz の入力の名前（`crash-b74ea54030ea159206aefde9c3040010a1a8d8be`、4726 バイト、先頭の 6 バイトは `00 00 00 00 7f 5f`）、その Base64 が 1 KB を越えるので最小の入力をこのファイルにしたこと、フォントの作り方（二つのグリフの CFF2 のフォントに 80 バイトの GSUB を足したこと）、`diff_subset` に渡すときの先頭の 6 バイト（`00 00 00 00 7f 60`）を書く。
- I4 は `crates/sofel-subset/tests/adr0224.rs` に置き（`adr0224_i4_subset_output_unchanged`）、同じフォントのサブセット化の出力を、実装の前に記録したバイト列と比べる。
- I6 と I7 は `fuzz-hb/tests/adr0224.rs` に置く（たとえば `adr0224_i6_subset_skips_null_ligature_offset`、`adr0224_i7_shape_still_compares_null_ligature_offset`、`adr0224_i7_subset_still_compares_control`）。
  このフォントと対照を、`diff_subset` の前置きと同じ要求（flags 0、グリフ 0 から 127、U+0020 から U+0080）で `compare_subset` に、`AB` で `compare_shape` にかける。
  このテストは `fuzz-hb/build-c.sh` で作る HarfBuzz を使うので、`fuzz-hb/tests/adr0205.rs` と同じ条件で動かす。
- I1 と I6 のテストを先に書き、失敗することを確かめてから実装する。
- A3 の元の入力は `fuzz-hb/artifacts/` にあり、コミットしないので、実装のときに手元で `diff_subset` にかけ、コマンドと結果を実装のプルリクエストに書く。

## トレードオフ

- 利点: HarfBuzz のサブセット化が壊れた出力を返す形を、検証器が専用の種類の `Warning` として示す。
- 利点: 持ち主の方針のとおり、今まで検証器を通っていたフォントは `Error` にならない。
  `sofel-validate` の終了コードは、どのフォントでも変わらない。
- 利点: サブセット化は変わらず、null の Ligature のオフセットを持つフォントからも、検証器の通る出力を返し続ける。
  呼び出し元にとっては、サブセット化が誤りになるより使いやすい。
- 利点: 差分 fuzz は、この入力のサブセット化を名前のある認めた違いとして飛ばし、シェーピングは比べ続ける。
- 欠点: 差分 fuzz に、元のフォントの診断で決まる認めた違いの形が増える。
  差分 fuzz は、このフォントのサブセット化で、GSUB のほかの違いを見つけられなくなる。
- 欠点: 同じ LigatureSet に正しい Ligature があって、HarfBuzz の出力が壊れない場合も新しい診断が出て、サブセット化を比べない。
- 欠点: レイアウトの表の null のオフセットを報告しないという検証器の一様な扱いに、例外が一つ増える。
- 欠点: 新しい種類の識別子は、`sofel-validate --json` の出力の約束に加わる。
- 欠点: [docs/specifications/fonts.md](../specifications/fonts.md) の重大度の定義（`Warning` は読み取りに影響しない）と、この種類が合わない。
  定義の書き直しは別の ADR に残る。
- 選ばなかった案（案 (b)）: 検証器が、null の Ligature のオフセットを `Error` の `EmptyInputSequence` として報告する。
  差分 fuzz を変えずにこの入力が比べから外れ、新しい種類も要らない。
  しかし、sofel は決まった結果で読めるので、持ち主の方針（描画できるなら `Error` にせず `Warning`）に反し、今まで検証器を通っていたフォントを `Error` にする。
  また、sofel のシェーピングでは、null の Ligature のオフセットと成分の無い合字は同じ読み方ではないので、同じ種類で示す根拠も弱い。
- 選ばなかった案（案 (a)）: サブセット化で null の Ligature のオフセットを Null の Ligature として扱い、HarfBuzz と同じ Coverage を作ったうえで `Malformed { tag: GSUB }` にする案。
  `data.rs` の Null の物の方針には沿うが、次の三つの点で案 (c) より弱い。
  一つめに、HarfBuzz は失敗せず壊れた出力を返すので、どちらの案でも HarfBuzz と同じ結果にはならない。
  案 (a) で揃うのは、閉包と lookup の判定の途中の値だけである。
  二つめに、`sofel-subset` は自分の出力を全体としては確かめず（glyf だけが [ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md) で出力を確かめる）、Coverage と LigatureSet の数の食い違いを見つけて `Sub::malformed` を呼ぶ処理を、LigatureSubst に特別に足す必要がある。
  `ligatures` を使う四か所の読み方も変わる。
  三つめに、今は検証器の通る出力を返せるフォントのサブセット化が、`Malformed` になる。
- 選ばなかった案: 検証器を変えず、差分 fuzz の中で null の Ligature のオフセットを探して飛ばす。
  `fuzz-hb/` だけで済むが、持ち主の方針の「おかしいということは検証したい」に合わず、利用者はこの形を知れない。

## 参考文献

- [ADR 0022](0022-subsetting.md)：サブセット化と、壊れた表についての保証。
- [ADR 0205](0205-differential-fuzz-against-harfbuzz.md)：HarfBuzz との差分の fuzz と、認めた違いの決め方。
- [ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md)：サブセット化が自分の出力を確かめる唯一の先例（glyf）。
- HarfBuzz 15.1.0 の [src/OT/Layout/GSUB/Ligature.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Layout/GSUB/Ligature.hh)、[src/OT/Layout/GSUB/LigatureSet.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Layout/GSUB/LigatureSet.hh)、[src/OT/Layout/GSUB/LigatureSubstFormat1.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Layout/GSUB/LigatureSubstFormat1.hh)、[src/hb-open-type.hh](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-open-type.hh)。
- [OpenType の GSUB 表](https://learn.microsoft.com/en-us/typography/opentype/spec/gsub)：LigatureSubst の LigatureSet。
