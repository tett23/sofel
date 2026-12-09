# ADR 0189: meta、size、GDEF のクラスと付着点、feature の名前、代わりのグリフ、光学的な境界、feat を引く公開の API を足す

Status: superseded-pending [{"part":"調査した事項","by":["docs/adr/0196-layout-queries-follow-harfbuzz-sanitize-and-feat-null.md"]},{"part":"実装すること > Rust の API","by":["docs/adr/0196-layout-queries-follow-harfbuzz-sanitize-and-feat-null.md"]},{"part":"実装すること > 適合の確かめ","by":["docs/adr/0196-layout-queries-follow-harfbuzz-sanitize-and-feat-null.md"]},{"part":"不変条件","by":["docs/adr/0196-layout-queries-follow-harfbuzz-sanitize-and-feat-null.md"]}]

## 文脈

sofel は、HarfBuzz の表の問い合わせのうち、レイアウトの表の feature の一覧（[ADR 0075](0075-layout-feature-tags.md)）、合字のキャレット（[ADR 0062](0062-layout-query-device-adjustments.md)）、MATH と JSTF（[ADR 0114](0114-math-conformance-and-jstf-queries.md)）などを公開している。
一方で、次の HarfBuzz の関数に当たる公開の API が無い。

- `hb_ot_meta_get_entry_tags` と `hb_ot_meta_reference_entry`（`meta` の表）
- `hb_ot_layout_get_size_params`（GPOS の `size` の feature の値）
- `hb_ot_layout_get_glyph_class` と `hb_ot_layout_get_glyphs_in_class`（GDEF のグリフのクラス）
- `hb_ot_layout_feature_get_name_ids` と `hb_ot_layout_feature_get_characters`（`ssXX` と `cvXX` の feature の値）
- `hb_ot_layout_get_attach_points`（GDEF の AttachList）
- `hb_ot_layout_lookup_get_glyph_alternates`（GSUB の代わりのグリフ）
- `hb_ot_layout_lookup_get_optical_bound`（GPOS の SinglePos による光学的な境界）
- `hb_aat_layout_get_feature_types`、`hb_aat_layout_feature_type_get_name_id`、`hb_aat_layout_feature_type_get_selector_infos`（`feat` の表）
- `hb_font_get_glyph_contour_point`

これらの多くは、sofel がシェーピングの中で読んでいるか、`sofel-read` に低水準の読み取りがある。
しかし、利用者がフォントの UI（スタイルセットの名前、文字の異体の一覧、光学サイズの範囲）を作るための公開の口が無い。
どの ADR も、これらを意図して外してはいない。
[ADR 0104](0104-upstream-api-features-without-counterpart.md) が扱った対応の無い API は、別の 6 件である。

## 調査した事項

調べたのは、sofel の main の `aea364a6` と、`target/testdata/harfbuzz` の `3df40d9b`（`meson.build` が 15.1.0）である。

- HarfBuzz の一覧を返す関数は、どれも総数を返し、`start_offset` から `*count` 件までを配列に書き、書いた件数で `*count` を更新する。
  sofel の `Font::feature_tags`（`crates/sofel-font/src/lib.rs:755`）は同じ働きを `(書いた件数, 総数)` の組で返す（[ADR 0075](0075-layout-feature-tags.md)）。
- `meta`：HarfBuzz は表全体を検査し、版が 1 で、すべての DataMap のデータが表に収まるときだけ使う（`src/hb-ot-meta-table.hh:50-56`、`:101-107`）。
  一つでも外れると、表が無いものとして扱い、総数は 0 になる。
  タグは記録の順に返し（`:82-94`）、`hb_ot_meta_reference_entry` は先頭から探して最初に一致した記録のデータを返す。
  一致しなければ空を返す（`:79-80`）。
  sofel には `meta` を読むコードが無い（`rg 'b"meta"' crates` の該当は 0 件）。
  hb-info の `--list-meta`（`util/hb-info.cc:1424-1435`）がタグとデータの中身を書く。
- `size`：`hb_ot_layout_get_size_params`（`src/hb-ot-layout.cc:1793`）は、GPOS の `size` の feature を順に見て、FeatureParams の designSize が 0 でない最初のものの 5 つの値（designSize、subfamilyID、subfamilyNameID、rangeStart、rangeEnd）を返す。
  見つからなければ false と 0 を返し、名前の ID は `HB_OT_NAME_ID_INVALID` とする（`:1803-1835`）。
  FeatureParams の検査は、designSize が 0 なら不合格、ほかの 4 つがすべて 0 なら合格、それ以外は rangeStart ≤ designSize ≤ rangeEnd かつ 256 ≤ subfamilyNameID ≤ 32767 を求める（`src/hb-ot-layout-common.hh:538-551`）。
  不合格の FeatureParams のオフセットは、無いものとして扱う（`:863-869`）。
  sofel は `crates/sofel-font/src/layout_query.rs:205-217` の非公開の `gpos_design_size` で designSize だけを読む。
  この関数はシェーピング用に検査した表（`shaping_table`）ではなく生の GPOS を読み、FeatureParams の検査（`crates/sofel-read/src/layout/sanitize/lists.rs:83-95`）を通さない。
- GDEF のクラス：`hb_ot_layout_get_glyph_class` と `hb_ot_layout_get_glyphs_in_class`（`src/hb-ot-layout.cc:317`、`:336`）は、GDEF の GlyphClassDef を引く。
  クラスに属するグリフの集合は、ClassDef に明示された項目だけを集め、クラス 0 に ClassDef の外のグリフを含めない（`src/hb-ot-layout-common.hh:1663`、`:1937`）。
  GDEF は、遮断の一覧に載るか検査に落ちると、無いものとして扱う（`src/OT/Layout/GDEF/GDEF.hh:979-988`）。
  sofel には `Gdef::glyph_class_def`（`crates/sofel-read/src/gdef.rs:137`）と `ClassDef::get`、`ClassDef::range`（`crates/sofel-read/src/layout/mod.rs:381`、`:364`）がある。
  HarfBuzz の `hb_ot_layout_get_glyph_class` は、ClassDef の値をそのまま返し、5 以上の値もありうる（`src/OT/Layout/GDEF/GDEF.hh:922-923`）。
  検査（`Font::shaping_table`、`crates/sofel-font/src/lib.rs:747`）と遮断（`sofel_read::gdef::is_blocklisted`、`crates/sofel-read/src/gdef.rs:192`）は公開されているが、二つを組み合わせる処理（`crates/sofel-shape/src/layout/mod.rs:148-166`）はクレートの外に出ていない。
- feature の名前：`hb_ot_layout_feature_get_name_ids`（`src/hb-ot-layout.cc:1859`）は、表が GSUB か GPOS でなければ false を返す（`:434-441`）。
  タグの先頭の 2 文字が `ss` なら UI の名前の ID だけを、`cv` なら 5 つの値（UI の名前、ツールチップ、見本の文字列、最初の引数の名前、引数の数）を返す（`:1870-1911`、`src/hb-ot-layout-common.hh:768-786`）。
  `ss` のとき、引数の数は 0 とし、ほかの名前の ID は `HB_OT_NAME_ID_INVALID` とする（`:1881-1884`）。
  それ以外のタグ、FeatureParams のオフセットが 0 の feature（`:1874`）、範囲の外の番号は false を返し、名前の ID を `HB_OT_NAME_ID_INVALID`、引数の数を 0 とする。
  `hb_ot_layout_feature_get_characters`（`src/hb-ot-layout.cc:1928`）は、`cv` の feature の uint24 の文字の配列を、総数を返して区切って書く（`src/hb-ot-layout-common.hh:649-657`）。
  sofel には FeatureParams のオフセット（`crates/sofel-read/src/layout/mod.rs:644`）しか公開の口が無い。
- 付着点：`hb_ot_layout_get_attach_points`（`src/hb-ot-layout.cc:362`）は、AttachList のカバレッジにグリフがあれば点の番号の総数を返して区切って書き、無ければ 0 を返す（`src/OT/Layout/GDEF/GDEF.hh:59-80`）。
  sofel には `AttachList::points_of`（`crates/sofel-read/src/gdef.rs:291`）がある。
- 代わりのグリフ：`hb_ot_layout_lookup_get_glyph_alternates`（`src/hb-ot-layout.cc:2711`）は、GSUB の lookup の部分表を Extension を通して順に見て、0 でない答えを返した最初の部分表で止まる（`:2671-2688`）。
  答えるのは Single と Alternate の部分表だけである。
  Single は、`*count` が 1 以上で配列があるときに置きかえ先を 1 つ書いて 1 を返し、`start_offset` を見ない（`src/OT/Layout/GSUB/SingleSubstFormat1.hh:160-183`、`SingleSubstFormat2.hh:104-125`）。
  Alternate は AlternateSet を区切って書く（`src/OT/Layout/GSUB/AlternateSet.hh:88-99`）。
  グリフを含まない Single の部分表は、`*count` を 0 にしてから 0 を返す（`SingleSubstFormat1.hh:167-172`、`SingleSubstFormat2.hh:111-116`）。
  そのため、その後ろの部分表が答えても、書く件数は 0 で、総数だけを返す（`src/hb-ot-layout.cc:2676`、`src/hb-ot-layout-common.hh:1343-1348`）。
  答えが 0 のとき、範囲の外の lookup のとき、ほかの型の lookup のときは、`*count` を 0 にする。
  sofel には `SubstSubtable::SingleDelta`、`SingleList`、`Alternate`（`crates/sofel-read/src/gsub.rs:44-75`）がある。
- 光学的な境界：`hb_ot_layout_lookup_get_optical_bound`（`src/hb-ot-layout.cc:2818`）は、フォント（大きさと位置）を取る。
  GPOS の lookup の SinglePos（形式 1 と 2）だけを見て、グリフを含む最初の部分表の ValueRecord を、拡大縮小と Device と変化量の補正を加えて評価する（`src/OT/Layout/GPOS/ValueFormat.hh:97-126`、`:160-172`）。
  返す値は方向で決まる。
  左から右は x_offset、右から左は x_advance − x_offset、上から下は y_offset、下から上は y_advance − y_offset で、無効な方向は 0 である（`src/hb-ot-layout.cc:2828-2848`）。
  縦の方向では y_advance の符号を反転する（`ValueFormat.hh:114-117`）。
  sofel には `PosSubtable::Single`（`crates/sofel-read/src/gpos.rs:229` 以降）と、非公開の `apply_value`（`crates/sofel-shape/src/layout/gpos.rs:31`）がある。
  大きさと ppem を持つ問い合わせは `LayoutQueries`（`crates/sofel-font/src/layout_query.rs:67`、[ADR 0062](0062-layout-query-device-adjustments.md)）に置いている。
- `feat`：HarfBuzz は、主版が 1 で、すべての設定の配列が表に収まるときだけ表を使う（`src/hb-aat-layout-feat-table.hh:200-207`、`:137-143`）。
  feature の種類は記録の順に返し（`:167-178`）、種類から記録を二分探索で引く（`:184-185`）。
  見つからない種類は、名前の ID を 0、セレクタを 0 件とする。
  名前の ID は符号つき 16 ビットで読み、`hb_ot_name_id_t` に変えて返すので、0x8000 以上の値は符号拡張される（`:154`、`:130`）。
  セレクタの一覧（`:50-59`、`:109-115`）では、排他の印（0x8000）が立つとき、既定の番号を、NotDefault の印（0x4000）があれば `flags & 0xFF`、無ければ 0 とする。
  既定の番号がセレクタの数以上のときは、Null の設定（値 0）を既定のセレクタとする（`:111-112`）。
  排他でなければ、既定の番号は `HB_AAT_LAYOUT_NO_SELECTOR_INDEX` である。
  各セレクタは、名前の ID、設定の値、無効にする値（排他なら既定のセレクタの値、そうでなければ設定の値に 1 を足した値）を持つ。
  sofel には `sofel_read::feat::Feat::new`（`crates/sofel-read/src/feat.rs:10`）があり、HarfBuzz と同じく表全体を検査する。
  使っているのはシェーピング（`crates/sofel-shape/src/aat/features.rs:30`）だけである。
- `hb_font_get_glyph_contour_point`：HarfBuzz の `ot` のフォントの関数はこれを実装しておらず、設定の行が注釈になっている（`src/hb-ot-font.cc:991`）。
  そのため、既定の関数では常に false を返す。
  実装しているのは FreeType を使う `hb-ft` だけである（`src/hb-ft.cc:833-860`）。
  sofel のシェーピングも、GPOS の Anchor の形式 2 の点を使わない（`crates/sofel-shape/src/layout/gpos.rs:120`）。
- HarfBuzz の API のテストは、`test/api/test-ot-meta.c`、`test-ot-face.c`、`test-ot-name.c`、`test-ot-layout.c`、`test-ot-alternates.c`、`test-aat-layout.c` にある。
  `get_attach_points` と `get_optical_bound` を呼ぶテストは、`test/api` と `util` に無い。
- sofel の適合テストは、`tools/hb-dump` の出力と比べる（`crates/sofel-conformance/tests/harfbuzz.rs:36`）。
  `tools/hb-dump/hb-dump.cc` は、上の関数をどれも呼ばない（モードの表は `:3802`）。

## 実装すること

### Rust の API

次を `sofel_font::Font` のメソッドとして足す。
一覧は [ADR 0075](0075-layout-feature-tags.md) の `feature_tags` と同じく、`start` と呼び出し側の配列を取り、`(書いた件数, 総数)` を返す。

- `meta_tags(start, out: &mut [Tag]) -> (usize, usize)`：`meta` のタグを記録の順に返す。
  表が無いか、HarfBuzz と同じ検査に落ちたときは総数 0 とする。
- `meta_entry(tag) -> Option<&[u8]>`：最初に一致した記録のデータを返す。
  一致しなければ `None` とする。
- `size_params() -> Option<SizeParams>`：HarfBuzz と同じ規則で選んだ 5 つの値を返す。
  `SizeParams` は、`design_size`、`subfamily_id`、`subfamily_name_id`、`range_start`、`range_end` の 5 つの `u16` を持つ。
  シェーピング用に検査した GPOS を使い、FeatureParams の検査に落ちた feature は無いものとする。
  非公開の `gpos_design_size` もこの関数を使うように書きかえる。
- `glyph_class(glyph) -> GlyphClass`：GDEF の GlyphClassDef のクラスを返す。
  `GlyphClass` は ClassDef の値をそのまま持つ `u16` の新しい型とし、1 から 4 に名前の定数（BASE、LIGATURE、MARK、COMPONENT）を置く。
  GDEF が無いか、シェーピングと同じ遮断と検査で使わないときは、クラス 0 とする。
- `glyphs_in_class(class) -> impl Iterator<Item = RangeInclusive<GlyphId>>`：ClassDef に明示されたグリフの範囲を、グリフ番号の昇順で、重ならずに返す。
  クラス 0 には ClassDef の外のグリフを含めない。
- `feature_name_ids(table, index) -> Option<FeatureNameIds>`：`ss` と `cv` の feature の名前の ID を返す。
  `FeatureNameIds` は、UI の名前、ツールチップ、見本の文字列、最初の引数の名前の 4 つの `Option<u16>` と、引数の数の `u16` を持つ。
  `ss` のときは UI の名前の ID だけを持ち、ほかの 3 つの名前は `None`、引数の数は 0 とする。
  `None` は、HarfBuzz の `HB_OT_NAME_ID_INVALID` に当たる。
  FeatureParams のオフセットが 0 の feature は、`ss` や `cv` でも `None` を返す。
- `feature_characters(table, index, start, out: &mut [u32]) -> (usize, usize)`：`cv` の feature の文字の値を返す。
  HarfBuzz と同じく、uint24 の値をそのまま返し、Unicode のスカラー値かを確かめない。
- `attach_points(glyph, start, out: &mut [u16]) -> (usize, usize)`：AttachList の点の番号を返す。
- `glyph_alternates(lookup, glyph, start, out: &mut [GlyphId]) -> (usize, usize)`：HarfBuzz と同じ規則で、Single と Alternate の部分表から代わりのグリフを返す。
  Single の部分表では、HarfBuzz と同じく `start` を見ずに、`out` が空でなければ置きかえ先を 1 つ書き、総数を 1 とする。
- `aat_feature_types(start, out: &mut [u16]) -> (usize, usize)`、`aat_feature_name_id(feature_type) -> u16`（名前の ID の 16 ビットをそのまま返す）、`aat_feature_selectors(feature_type, start, out: &mut [AatSelector]) -> AatSelectors`：`feat` の種類、名前の ID、セレクタを返す。
  `AatSelector` は、名前の ID、設定の値、無効にする値の 3 つの `u16` を持つ。
  `AatSelectors` は、書いた件数、総数、既定のセレクタの番号（排他でなければ `None`）を持つ。

次を `sofel_font::layout_query::LayoutQueries` のメソッドとして足す。

- `optical_bound(lookup, direction, glyph) -> i32`：HarfBuzz と同じ規則で、SinglePos の値を大きさ、Device、変化量の補正を加えて評価し、方向に応じた値を返す。

GDEF、GSUB、GPOS は、シェーピングと同じ検査と遮断を通した表を使う。
範囲の外の lookup と feature の番号は、空の一覧か `None` を返し、誤りにしない。

### C ABI

[ADR 0015](0015-c-abi.md) の形で、上の関数ごとに `sofel_font_*` か `sofel_layout_*` の関数を足す。
一覧を返す関数は、`start`、配列、容量、書いた件数、総数を取る。
`sofel.h` の各関数の注釈に、Rust と HarfBuzz と FreeType の対応を書く。

### 適合の確かめ

`tools/hb-dump` に、上の HarfBuzz の関数の結果を書くモードを足す。
適合テストは、HarfBuzz のテストのフォントのすべてのフェイスで、sofel の結果を `hb-dump` の出力と比べる。
`glyph_alternates` と `optical_bound` は、すべての lookup と、そのフォントのすべてのグリフで比べる。
`optical_bound` は、4 つの方向と、拡大縮小なしと 1 つの大きさ（12 ppem に当たる大きさ）で比べる。

### 文書

[docs/specifications/fonts.md](../specifications/fonts.md) とこのリポジトリの README に、足した関数を書く。

## 実装しないこと

- `hb_font_get_glyph_contour_point`。
  HarfBuzz の既定の `ot` のフォントの関数はこれを実装しておらず、常に false を返す。
  sofel のシェーピングは `ot` の関数と同じく点を使わない。
  輪郭の点は、すでに `sofel_outline` の輪郭の読み込み（`Scratch::points`）で得られる。
- HarfBuzz の `hb_blob_t` に当たる参照の数え上げ。
  `meta_entry` はフォントのバイト列への参照を返す。
- 上の関数が返す名前の ID から文字列を引くこと。
  名前の文字列は、すでに `name` の表の API で引ける。

## 不変条件

- `I1`：一覧を返すどの関数も、総数が呼び出しの `start` と配列の長さによらず同じで、書いた件数は `min(配列の長さ, 総数 - min(start, 総数))` に等しい。
  ただし、`glyph_alternates` で Single の部分表が答えるとき（I6）と、グリフを含まない Single の部分表の後ろの部分表が答えるとき（I9）は除く。
- `I2`：`meta_tags`、`meta_entry`、`size_params`、`glyph_class`、`glyphs_in_class`、`feature_name_ids`、`feature_characters`、`attach_points`、`glyph_alternates`、`aat_feature_types`、`aat_feature_name_id`、`aat_feature_selectors` の結果は、同じフォントとフェイスの `hb-dump` の出力と等しい。
  `aat_feature_name_id` は、`hb-dump` の値の下位 16 ビットと比べる。
- `I3`：`optical_bound` の結果は、同じフォント、方向、大きさの `hb-dump` の出力と等しい。
- `I4`：`glyphs_in_class(c)` が返す範囲に含まれるどのグリフ `g` も、`glyph_class(g) == c` を満たす。
  `c` が 0 でなければ、逆に `glyph_class(g) == c` のどの `g` も、返す範囲に含まれる。
- `I5`：`meta` の表が HarfBuzz の検査に落ちるとき、`meta_tags` の総数は 0 で、どのタグの `meta_entry` も `None` である。
- `I6`：`glyph_alternates` が Single の部分表で答えるとき、総数は 1 で、`out` が空でなければ `start` によらず置きかえ先を 1 つ書く。
- `I7`：範囲の外の lookup、feature、`feat` の種類を渡しても、パニックせず、空の一覧、`None`、0 のどれかを返す。
- `I8`：`glyphs_in_class(0)` が返すグリフは、どれも GlyphClassDef の項目（形式 1 の配列か、形式 2 の範囲）に明示されている。
- `I9`：`glyph_alternates` で、グリフを含まない Single の部分表の後ろの部分表が答えるとき、書いた件数は 0 で、総数はその部分表の答えに等しい。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `meta` の無いフォント | 総数 0、`meta_entry` は `None` | I1, I5 |
| `meta` の記録が 1 つ | 総数 1、そのデータ | I1, I2 |
| DataMap が表の外に出る `meta` | 総数 0 | I5 |
| `start` が総数と等しい | 書いた件数 0、総数は同じ | I1 |
| `start` が総数を超える | 書いた件数 0、総数は同じ | I1 |
| 配列の長さがちょうど総数 | 総数だけ書く | I1 |
| 配列の長さが総数より 1 少ない | 総数 − 1 件を書く | I1 |
| `size` の feature が無い GPOS | `None` | I2 |
| designSize が 0 の `size` と、0 でない `size` が続く | 後の値 | I2 |
| subfamilyNameID が 255 の `size` | その feature は無いものとする | I2 |
| GDEF の無いフォント | どのグリフもクラス 0、どのクラスも空 | I4, I8 |
| ClassDef の外のグリフ | クラス 0、`glyphs_in_class(0)` に含まない | I4, I8 |
| ClassDef の値が 7 のグリフ | クラス 7 | I2 |
| `ss01` の feature | UI の名前の ID だけ | I2 |
| `cv01` の feature と文字 | 5 つの値と文字の一覧 | I1, I2 |
| `liga` の feature | `None` | I2 |
| FeatureParams のオフセットが 0 の `ss01` | `None` | I2 |
| 0x10FFFF を超える値を持つ `cv01` | 値をそのまま返す | I2 |
| Single の部分表、`start` が 5 | 置きかえ先を 1 つ、総数 1 | I6 |
| Alternate の部分表 | AlternateSet を区切って返す | I1, I2 |
| 範囲の外の lookup の番号 | 総数 0 | I7 |
| グリフを含まない Single の後に、グリフを含む Alternate | 書いた件数 0、総数は AlternateSet の数 | I9 |
| 4 つの方向の `optical_bound` | `hb-dump` と同じ値 | I3 |
| 排他でない `feat` の種類 | 既定の番号は `None` | I2 |
| 排他で NotDefault の印のある種類 | 既定の番号は `flags & 0xFF` | I2 |
| 既定の番号がセレクタの数以上の排他の種類 | 無効にする値は 0 | I2 |
| nameIndex が 0x8000 の種類 | 名前の ID 0x8000 | I2 |
| `feat` に無い種類 | 名前の ID 0、セレクタ 0 件 | I2, I7 |

## 受けいれ条件

- `A1`：I1 から I9 のテストが通る。
- `A2`：HarfBuzz のテストのフォントのすべてのフェイスで、`hb-dump` との比較が期待失敗なしに通る。
  期待失敗が要るときは、理由とともに一覧に書き、この ADR の受けいれの前にメンテナーの判断を受ける。
- `A3`：C ABI の関数が、Rust の関数と同じ結果を返す（C のテスト）。
- `A4`：`gpos_design_size` を `size_params` に置きかえた後も、`style_value` の既存のテストが通る。

## テスト設計

- I2 と I3 は、`tools/hb-dump` に足すモードの出力と、`crates/sofel-conformance` の新しいテストで比べる。
  テストの名前は `adr0189_i2_…` と `adr0189_i3_…` とする。
- I1、I4 から I9 は、`sofel-font` の統合テストで、境界の表の入力を組んで確かめる。
- 境界の表で I2 と I3 に割り当てた行の組んだフォントは、必ず `hb-dump` にもかけて比べる。
- I2 と I3 のテストを先に書き、失敗することを確かめてから実装する。

## トレードオフ

- 関数の数が多いが、どれも HarfBuzz の 1 つの関数に対応し、利用者が対応を引ける。
  まとめた一つの「表の問い合わせ」の型にする方法もあるが、[ADR 0075](0075-layout-feature-tags.md) の前例に合わせる。
- `glyph_alternates` の Single の部分表で `start` を見ない振る舞いは、HarfBuzz の癖である。
  sofel は、HarfBuzz と同じ結果を返すことを優先し、この癖も合わせる。
- `hb_font_get_glyph_contour_point` を外すので、`hb-ft` を使う利用者は、輪郭の読み込みで点を得る必要がある。

## 参考文献

- [ADR 0015](0015-c-abi.md)：C ABI。
- [ADR 0062](0062-layout-query-device-adjustments.md)：レイアウトの問い合わせの補正。
- [ADR 0075](0075-layout-feature-tags.md)：feature のタグの一覧。
- [ADR 0104](0104-upstream-api-features-without-counterpart.md)：対応の無い API。
- [ADR 0114](0114-math-conformance-and-jstf-queries.md)：MATH と JSTF の問い合わせ。
- HarfBuzz 15.1.0：`src/hb-ot-meta.cc`、`src/hb-ot-layout.cc`、`src/hb-aat-layout.cc`、`src/hb-ot-font.cc`、`util/hb-info.cc`、`test/api/`。
- OpenType 1.9.1：`meta`、GDEF、GSUB、GPOS（`size`、`ssXX`、`cvXX` の FeatureParams）。
- Apple TrueType Reference Manual：`feat`。
