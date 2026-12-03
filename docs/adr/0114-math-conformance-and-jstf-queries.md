# ADR 0114: MATH の問い合わせを HarfBuzz と照合し、JSTF の問い合わせを足す（[ADR 0017](0017-base-baselines.md)と[ADR 0091](0091-math-extended-shape.md)の修正）

Status: superseded [{"part":"I3 の例外","by":["docs/adr/0116-otvalid-math-jstf-upstream-exceptions.md"],"kind":"supplement"}]

## 文脈

メンテナーは、Golem v1 に数式の組版を入れると決め、そのために MATH と JSTF の問い合わせの ADR を求めた（2026-12-03）。
数式の組版は、OpenType の MATH の表の値（定数、イタリック補正、カーニング、伸びるグリフの異体と組み立て）を読む。
JSTF の表は、行の両端揃えで、伸ばしと縮めの段ごとに有効にする lookup を持つ。
そのため、sofel は、MATH と JSTF の問い合わせを、Golem が頼れる形で持つ必要がある。

MATH の問い合わせは、[ADR 0062](0062-layout-query-device-adjustments.md) と [ADR 0091](0091-math-extended-shape.md) で、HarfBuzz の `hb_ot_math_*` のすべてに当たる関数を実装済みである。
しかし、HarfBuzz の出力と照合しているのは、表の有無と伸長形の判定だけで、値の問い合わせは照合していない。
また、HarfBuzz が持つ Cambria Math の補正を、sofel は持たない。

JSTF は、[ADR 0017](0017-base-baselines.md) が「HarfBuzzも読まないため、範囲に入れるかをそのADRで決める」とし、[ADR 0091](0091-math-extended-shape.md) が実装しないとした。
sofel は、JSTF をどこでも解析していない。

この ADR は、MATH の値の問い合わせを HarfBuzz と照合して一致させ、JSTF を読んで問い合わせる関数を足すことを決める。

## 調査した事項

調べたのは main の `03b2317e`（2026-12-03）と、HarfBuzz 15.1.0、FreeType 2.15.0 のソースである。

### MATH

- HarfBuzz の公開の関数は、`hb-ot-math.h:277-322` の10個である（`grep -c '^hb_ot_math_'` は10）。
  sofel は、10個すべてに当たる Rust の関数（`crates/sofel-font/src/layout_query.rs` の `has_math`、`math_constant`、`math_italics_correction`、`math_top_accent_attachment`、`math_is_extended_shape`、`math_kerning`、`math_kernings`、`math_variants`、`math_min_connector_overlap`、`math_assembly`）と、C の関数（`crates/sofel-capi/include/sofel.h:1195-1262` の `sofel_math_*`）を持つ。
- HarfBuzz との照合は、`hb-dump --math`（`tools/hb-dump/hb-dump.cc:102`、`:3524`）と `crates/sofel-conformance/tests/harfbuzz_math.rs` で行う。
  `--math` が書くのは、表の有無と、全グリフの伸長形の判定だけである。
  定数、イタリック補正、上付きの位置、カーニング、異体、組み立ての値は、手で組んだフォントに期待値を書いたテストだけで確かめている（`crates/sofel-font/tests/layout_query.rs:36-127`、`crates/sofel-capi/tests/c/test.c:3395-3467`）。
- HarfBuzz は、MATH の表が25722バイトで、`displayOperatorMinHeight` が2500、`delimitedSubFormulaMinHeight` が3000のフォントを Cambria Math とみなし、2つの定数を入れかえて返す（`src/hb-ot-math.cc:90-103`、`src/hb-ot-math-table.hh:1264-1282`）。
  HarfBuzz のテストのフォント `test/api/fonts/MathTestFontPretendToBeCambria.ttf` がこれに当たる。
  sofel の `math_constant`（`layout_query.rs:399`）は入れかえない。
- HarfBuzz のカーニングは、補正の高さを二分探索で引き、等しい高さでは次の値を選ぶ（`src/hb-ot-math-table.hh:391-414`）。
  sofel は、先頭から順に、補正の高さより大きい最初の高さを探す（`layout_query.rs:494-507`）。
  高さが昇順に並ぶ表では、等しい高さでも同じ値を選ぶ。
  並びの乱れた表で結果が分かれるかは、確かめていない。
- MATH を持ちうるフォントは、`crates/sofel-conformance/src/fonts.rs:91` の `math_candidate_fonts` が選ぶ（HarfBuzz の `test/api/fonts/` の `MathTestFont*.otf`、`math-variations.ttf`、`MathTestFontPretendToBeCambria.ttf`、`extra-fonts/fonts/stix-math.otf` などを含む）。
- FreeType の otvalid は、MATH の異体と部品のグリフ ID がグリフの数以上なら拒む（`src/otvalid/otvmath.c:306-307`、`:342-343`）。
  sofel の仕様は、これを `Warning` とする（`docs/specifications.md:236`）。
- `ft-dump --otvalid` は、GSUB、GPOS、GDEF だけを FreeType の otvalid で検証する（`tools/ft-dump/ft-dump.c:2009-2060`）。
  [ADR 0008](0008-validate-command-and-freetype-comparison.md) は、otvalid との照合を、BASE、GDEF、GPOS、GSUB、JSTF、MATH を読む段階で加えるとした（`docs/adr/0008-validate-command-and-freetype-comparison.md:119`）。

### JSTF

- HarfBuzz 15.1.0 に、JSTF の公開の関数は無い。
  `src/hb-ot-layout.cc:50` は JSTF の表のヘッダを読みこむが、注に "Just so we compile it; unused otherwise." とある。
  `src/hb-ot-face-table-list.hh:109` の JSTF の行は注にされている。
  使うのは、内部のテスト `src/test-jstf.cc`（`:40-77`）だけである。
- HarfBuzz の内部の構造（`src/hb-ot-layout-jstf-table.hh`）は次のとおりである。
  - JSTF（`:244-318`）：版と、タグの順の JstfScript の一覧を持つ。小版が1以上なら、32ビットのオフセットの一覧も持つ（`:286-302`）。sanitize は大版が1であることを求める。
  - JstfScript（`:148-190`）：伸ばしに使うグリフの並んだ配列（`:140`）、既定の JstfLangSys、タグの順の JstfLangSys の一覧。
  - JstfLangSys（`:124`）：JstfPriority へのオフセットの配列。
  - JstfPriority（`:55-118`）：縮めと伸ばしのそれぞれに、有効にする GSUB の lookup、無効にする GSUB の lookup、有効にする GPOS の lookup、無効にする GPOS の lookup（lookup の番号の配列、`:41`）と、JstfMax（GPOS の lookup の表へのオフセットの一覧、`:48`）を持つ。
- 小版1の JSTF は、HarfBuzz の、64KiB を超える表のための拡張（`HB_NO_BEYOND_64K`）である。
- FreeType は、JSTF を otvalid で検証するだけである（`include/freetype/ftotval.h:91-105`、`src/otvalid/otvjstf.c:205`）。
  版が 0x10000 でない JSTF を拒み（`src/otvalid/otvjstf.c:225`）、lookup の番号を、GSUB と GPOS の lookup の数で確かめる。
- sofel が JSTF に触れるのは、サブセット化で捨てる表の一覧（`crates/sofel-subset/src/input.rs:185`）と、WOFF2 のタグの一覧（`crates/sofel-woff/src/woff2.rs:7`）だけである。
- target/testdata に、JSTF を持つフォントは無い。

### Golem

- Golem（`867bb1e1e`）の文書は、数式を v1 では扱わず v2 以降で扱うと書いている（`docs/markup.md:1955`、`docs/roadmap.md:24`、`:123-130`）。
  これは、今回のメンテナーの決定より前の記述である。
- Golem のコードは、`hb_ot_math_*` も JSTF も使っていない。
  Golem のいまの両端揃えは、自前のグルーで伸ばし、JSTF を読まない（`docs/specifications.md:4374-4408`）。
- `sofel.h` で、`Rust:` の行は328、`HarfBuzz:` の行は276、`FreeType:` の行は275ある。`sofel_math_*` の説明には、`HarfBuzz:` の行が無い（`sofel.h:1191-1262`）。
  各関数にこの3つの行を書く決まりは、[ADR 0110](0110-hinted-loads-on-common-face.md) にある（`docs/adr/0110-hinted-loads-on-common-face.md:60`）。

## 実装すること

### MATH の照合

- `hb-dump --math` に、値の問い合わせを足す。
  書くのは、56個の定数、各グリフのイタリック補正と上付きの位置、4つの角のカーニングの一覧と、補正の高さでのカーニング、縦と横の異体の一覧と組み立て（部品と組み立てのイタリック補正）、縦と横の部品の重なりの最小である。
  補正の高さは、0と、カーニングの表の各高さと、その前後1単位とする。
  大きさは、次の2つとする。
  - フォントの単位：`hb_font_set_scale` を upem にし、ppem を設けない。sofel では `scale` に NULL を渡す。
  - ppem 12：`hb_font_set_scale` を upem の2倍にし、`hb_font_set_ppem` を12にする。sofel では同じ倍率と ppem の `sofel_scale_t` を渡す。
  可変フォント（`math-variations.ttf`）では、既定の位置に加えて、各軸の最小と最大の位置でも書く。
- `harfbuzz_math.rs` は、`math_candidate_fonts` が選ぶ MATH を持つ全フォントで、sofel の Rust の問い合わせを `hb-dump --math` の出力と比べる。
  C の関数（`sofel_math_*`）も、同じフォントと大きさで、Rust の問い合わせと同じ値を返すことを確かめる。
- `math_constant` は、HarfBuzz と同じ条件（MATH の表が25722バイト、2つの定数が2500と3000）で、`displayOperatorMinHeight` と `delimitedSubFormulaMinHeight` を入れかえる。
- `ft-dump --otvalid` に MATH を足し、sofel の MATH の検証器が、FreeType が拒む表で `Error` を報告することを確かめる（[ADR 0020](0020-shaping-foundation.md) の GSUB、GPOS、GDEF と同じ形）。
  グリフの数以上のグリフ ID は、仕様のとおり `Warning` のままとし、FreeType だけが拒む組は、期待される失敗の一覧に理由とともに書く。
### JSTF の読み取りと検証

- `sofel-read` に JSTF のビューと検証器を足す。
  読むのは、版 1.0 の JSTF の、上の HarfBuzz の構造のすべてである。
  版が 1.0 でない JSTF は、FreeType と同じく読まず、検証器は `Error` を報告し、問い合わせは JSTF が無いときと同じ値を返す。
  HarfBuzz の小版1の拡張は読まない。
  検証器は、オフセットと配列の範囲を確かめ、lookup の番号が GSUB と GPOS の lookup の数より小さいことを確かめる。
- `ft-dump --otvalid` に JSTF を足し、sofel の JSTF の検証器が、FreeType が拒む表で `Error` を報告することを確かめる。

### JSTF の問い合わせ

`sofel-font` に、次の問い合わせを足す。
JSTF の値は大きさと位置によらないので、引数に位置と大きさを持たない。

- Rust：`Font::jstf(&self) -> Option<Jstf<'_>>`。`Jstf` は次の関数を持つ。
  - `scripts(&self) -> impl Iterator<Item = Tag>`：文字体系のタグ。
  - `extender_glyphs(&self, script: Tag) -> &[GlyphId]` に当たる値：伸ばしに使うグリフ。
  - `languages(&self, script: Tag) -> impl Iterator<Item = Tag>`：言語のタグ（既定の言語は含めない）。
  - `priority_count(&self, script: Tag, language: Option<Tag>) -> usize`：段の数。`language` が None なら既定の JstfLangSys を引く。
  - `priority(&self, script: Tag, language: Option<Tag>, index: usize) -> Option<JstfPriority<'_>>`：段の値。`JstfPriority` は、縮めと伸ばしのそれぞれについて、GSUB と GPOS の有効と無効の lookup の番号の一覧と、JstfMax の lookup の数を返す。
- C：`sofel_jstf_has_data`、`sofel_jstf_scripts`、`sofel_jstf_extender_glyphs`、`sofel_jstf_languages`、`sofel_jstf_priority_count`、`sofel_jstf_priority_lookups`、`sofel_jstf_max_lookup_count` の7つ。
  一覧を返す関数は、`sofel_math_kernings` と同じく、`start`、出力の配列、`capacity`、`stored`、`total` の引数を持つ。
  文字体系と言語は `uint32_t` のタグで渡し、既定の言語は0で表す。
  `sofel_jstf_priority_lookups` は、文字体系、言語、段の番号に加えて、縮めか伸ばしか、GSUB か GPOS か、有効か無効かを引数で選ぶ。
  `sofel_jstf_max_lookup_count` は、文字体系、言語、段の番号と、縮めか伸ばしかを受けとり、JstfMax の lookup の数を返す。
  各関数の説明には、`Rust:` の行を書き、`HarfBuzz:` と `FreeType:` の行には、対応する関数が無いことを書く。
- 照合の基準として、`hb-dump --jstf` を足す。
  HarfBuzz の内部の `OT::JSTF` を、`src/test-jstf.cc` と同じく内部のヘッダを読みこんで使い、上の問い合わせと同じ値を書く。

### 文書

- `docs/specifications.md` のレイアウトの問い合わせの節と、`docs/api.md` に、MATH の照合と JSTF の問い合わせを書く。
- `docs/roadmap.md` から「JSTF の扱い」の項を消す。

### ADRのステータス

- この ADR を採択するプルリクエストで、この ADR を `accepted-pending` とする。
- 実装のプルリクエストで、この ADR を `accepted` とし、次のステータスの行を改める。
  - [ADR 0017](0017-base-baselines.md)：変更の配列に、`{"part":"後回しにしたもの（JSTFの範囲）","by":["docs/adr/0114-math-conformance-and-jstf-queries.md"]}` を足す。
  - [ADR 0091](0091-math-extended-shape.md)：`superseded [{"part":"実装しないこと（JSTF）","by":["docs/adr/0114-math-conformance-and-jstf-queries.md"]}]`。

## 実装しないこと

- JSTF をシェーピングに当てること（段ごとに lookup を有効や無効にしてシェーピングしなおすこと、JstfMax の lookup を当てること）。
  HarfBuzz も FreeType もしないので、照合の基準が無い。
  Golem が必要とすれば、別の ADR で決める。
- 数式の組版そのもの（式の配置）。Golem が MATH の問い合わせの上に作る。
- Golem の文書の直し。Golem のリポジトリで行う。

## 不変条件

- I1: `math_candidate_fonts` が選ぶ MATH を持つ各フォントと、上の2つの大きさと位置と補正の高さで、sofel の MATH の問い合わせ（Rust と C）の値は、`hb-dump --math` の値と等しい。
- I2: MATH の表が25722バイトで、`displayOperatorMinHeight` が2500、`delimitedSubFormulaMinHeight` が3000のフォントでは、`math_constant` はこの2つの定数を入れかえて返す。ほかのフォントでは入れかえない。
- I3: FreeType の otvalid が MATH か JSTF を拒むフォントでは、sofel の検証器はその表に `Error` を報告する。ただし、MATH のグリフ ID がグリフの数以上であることだけで拒む組は除く。
- I4: 版 1.0 の JSTF を持つ各フォントで、`Jstf` の問い合わせの値（文字体系、伸ばしのグリフ、言語、段の数、段ごとの lookup の番号と JstfMax の lookup の数）は、`hb-dump --jstf` の値と等しい。
- I5: JSTF の無いフォントと版が 1.0 でない JSTF のフォントでは、`Font::jstf` は None を返し、C の関数は `has_data` を0とし、一覧の関数は `total` を0とする。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `MathTestFontFull.otf`、`stix-math.otf`、`STIXTwoMath-Regular.ttf` の全グリフ、2つの大きさ | `hb-dump --math` と同じ値 | I1 |
| `math-variations.ttf`、既定と各軸の最小と最大の位置 | `hb-dump --math` と同じ値 | I1 |
| `MathTestFontPretendToBeCambria.ttf` | `displayOperatorMinHeight` が3000、`delimitedSubFormulaMinHeight` が2500 | I1, I2 |
| 補正の高さがカーニングの表の高さとちょうど等しい | `hb-dump --math` と同じ値 | I1 |
| 空の MATH（`MathTestFontEmpty.otf`） | `hb-dump --math` と同じ値 | I1 |
| 範囲の外の lookup の番号を持つ合成の JSTF | 検証器が `Error`、otvalid も拒む | I3 |
| 版 1.0 の合成の JSTF（文字体系2つ、言語2つ、段3つ） | `hb-dump --jstf` と同じ値 | I4 |
| 版 1.1 の合成の JSTF | 検証器が `Error`、`Font::jstf` は None | I3, I5 |
| JSTF の無いフォント | None、`total` は0 | I5 |

## 受けいれ条件

- A1: Golem v1 の数式の組版が使う MATH の値（定数、イタリック補正、上付きの位置、カーニング、異体、組み立て）を、sofel の C の関数で、HarfBuzz と同じ値で得られる。I1 の C の関数のテストで確かめる。

## テスト設計

実装のまえに、次のテストを書いて失敗させる。
テストの名前は `adr0114_i<n>_...` と `adr0114_a1_...` の形とする。

- I1、I2、A1：`crates/sofel-conformance/tests/harfbuzz_math.rs` で、MATH を持つ全フォントを `hb-dump --math` と比べる。
  いまの `hb-dump --math` は値を書かないので、ツールを広げるまで失敗する。
  `MathTestFontPretendToBeCambria.ttf` は、いまの `math_constant` で失敗する。
- I3：`ft-dump --otvalid` の MATH と JSTF の結果と、sofel の検証器を比べる適合テスト。
  JSTF のフォントは無いので、[ADR 0007](0007-sfnt-read-foundation.md) の組み立て方で、正しい JSTF と壊れた JSTF を作り、fixture にする。
- I4、I5：合成の JSTF の fixture を `hb-dump --jstf` の出力と比べる。
  C の関数は `crates/sofel-capi/tests/c/` でも確かめる。

## トレードオフ

- JSTF の問い合わせは、HarfBuzz の公開の関数ではなく、内部の構造と比べる。
  内部の構造は HarfBuzz の版で変わりうるので、`hb-dump --jstf` は HarfBuzz 15.1.0 に固定する。
  代わりに、照合の基準の無い問い合わせを足さずに済む。
- JSTF を持つ実際のフォントが手元に無いので、合成のフォントだけで確かめる。
- HarfBuzz の小版1の JSTF を読まないので、64KiB を超える JSTF は扱えない。
  代わりに、FreeType の検証と食い違わずに済む。
- JSTF をシェーピングに当てないので、Golem は、問い合わせの値を使うなら、lookup を選んで当てる仕組みを自分で持つか、別の ADR を待つ。

## 参考文献

- [ADR 0007](0007-sfnt-read-foundation.md)、[ADR 0008](0008-validate-command-and-freetype-comparison.md)、[ADR 0017](0017-base-baselines.md)、[ADR 0020](0020-shaping-foundation.md)、[ADR 0062](0062-layout-query-device-adjustments.md)、[ADR 0091](0091-math-extended-shape.md)、[ADR 0110](0110-hinted-loads-on-common-face.md)
- HarfBuzz 15.1.0 `src/hb-ot-math.h`、`src/hb-ot-math.cc`、`src/hb-ot-math-table.hh`、`src/hb-ot-layout-jstf-table.hh`、`src/test-jstf.cc`
- FreeType 2.15.0 `include/freetype/ftotval.h`、`src/otvalid/otvjstf.c`
- Golem `docs/markup.md`、`docs/roadmap.md`、`docs/specifications.md`（`867bb1e1e`）
