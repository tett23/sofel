# ADR 0174: [ADR 0172](0172-autohint-cache-for-property-loads.md) の I2 と [ADR 0173](0173-pdf-required-truetype-tables.md) の I4 を、成り立つ形に書き直す

Status: accepted-pending

## 文脈

[ADR 0172](0172-autohint-cache-for-property-loads.md) の I2 と [ADR 0173](0173-pdf-required-truetype-tables.md) の I4 は、それぞれの ADR のほかの決まりを守る実装では、書いてある文言のままでは一般には成り立たない。
二つの ADR を実装したとき、どちらのテストも、文言ではなく意図を確かめる形で書いた。
[ADR 0172](0172-autohint-cache-for-property-loads.md) の実装は [tett23/sofel#484](https://github.com/tett23/sofel/pull/484)（ブランチ `codex/implement-adr0172`）、[ADR 0173](0173-pdf-required-truetype-tables.md) の実装は [tett23/sofel#485](https://github.com/tett23/sofel/pull/485)（ブランチ `codex/implement-adr0173`）である。
この ADR は、二つの不変条件を意図どおりの文言に置き換え、それを確かめるテストの名前をこの ADR の番号に付け直すことを決める。
自動ヒンタと部分集合の振る舞いと実装は変えない。

## 調査した事項

### [ADR 0172](0172-autohint-cache-for-property-loads.md) の I2

[ADR 0172](0172-autohint-cache-for-property-loads.md) の I2 は、次のとおりである。

> I2: どの設定の列で読んだ後も、渡したキャッシュの `glyph_style` は、すべてのグリフで、同じキャッシュで同じグリフの列を設定を省いて読んだ後の `glyph_style` に等しい。

[ADR 0172](0172-autohint-cache-for-property-loads.md) の意図は、「実装しないこと」の一項目目にある。
スクリプトの設定の違う読み込みで、渡したキャッシュ自身を書き換えないことである（[ADR 0086](0086-hinting-module-properties.md) の I3、[ADR 0167](0167-reuse-autohint-face-data-and-work-area.md) の I1）。

しかし、文言のとおりに比べると、二つのキャッシュは食い違い得る。

- 設定を省いた読み込みは、渡したキャッシュ自身を使う。
  スタイルのメトリクスを作れなかったグリフは、そのキャッシュの中で dummy のスタイルに移る（`crates/sofel-outline/src/autofit/mod.rs:458`、`:882`）。
- スクリプトの設定の違う読み込みは、枠の中のキャッシュ（[ADR 0172](0172-autohint-cache-for-property-loads.md) の前は使い捨てのキャッシュ）を使い、渡したキャッシュには触れない。
  そのため、そのグリフは渡したキャッシュの中で dummy のスタイルに移らない。
- 誤りを返す読み込み（設定の検証 `HintProperties::validate` に通らないもの）は、どちらのキャッシュも読まない。

この食い違いは、[ADR 0172](0172-autohint-cache-for-property-loads.md) の前の手順（[ADR 0167](0167-reuse-autohint-face-data-and-work-area.md)）でも同じく起きる。
実装のサブエージェントがこれを見つけ、#484 のコミット `329e6b75` で、テストを次の形にした（`crates/sofel-outline/src/autofit/tests.rs`）。

- `reads_cache_itself`（`:225-238`）は、列のある回が渡したキャッシュ自身を使う回かを判定する。
  設定を省いた回か、スクリプトの設定から求めた `fallback_style` がキャッシュのものに等しく、キャッシュがシェーピングのデータを持てば `default_style` も等しい回である。
- `check_steps` は、その回だけを、同じグリフ、ppem、ヒントの目標で、別のキャッシュでも `load_auto_hinted` で読む（`:428-430`）。
  列の後に、二つのキャッシュの `glyph_styles` が等しいことを確かめる（`:433`）。
  `check_steps` を呼ぶテストは、`adr0172_i1_i2_property_loads_match_fresh_caches` と `adr0172_i5_failed_rebuild_leaves_cache_usable`（`:606`、`:621`）である。
- 共通のフェイスの経路には、設定を省いた読み込みが無い。
  `adr0172_i6_face_loads_reuse_the_slot` は、キャッシュを作ったときの設定 P0 で `load_face_auto_hinted` を一度読んだ別のキャッシュと、`glyph_styles` を比べる（`:703-706`。注釈は「(I2)」）。

### [ADR 0173](0173-pdf-required-truetype-tables.md) の I4

[ADR 0173](0173-pdf-required-truetype-tables.md) の I4 は、次のとおりである。

> I4: フラグを立てた出力の、元の出力にあったテーブルの中身は、元の出力の同じテーブルの中身に等しい。
> 足したテーブルの長さは0である。

`head` の `checkSumAdjustment`（`head` のオフセット8からの4バイト）は、ファイル全体の和から求める値である（[OpenType 1.9.1 の「OpenType font file」](https://learn.microsoft.com/en-us/typography/opentype/spec/otff)の「Calculating checksums」）。
テーブルの記録を足すとファイルの中身が変わるので、この4バイトはフラグの有無で変わり得る。
そのため、テーブルを一つ以上足した出力の `head` の中身は、元の出力と等しいとは限らない。

[ADR 0173](0173-pdf-required-truetype-tables.md) の I4 の意図は、`head` を含む元のテーブルの中身を、フラグで変えないことである。
`checkSumAdjustment` の値は、[ADR 0173](0173-pdf-required-truetype-tables.md) の I3 が別に確かめている。
#485 のテスト（`crates/sofel-conformance/tests/adr0173_pdf_required_tables.rs`、コミット `fa8ceeeb`）は、`head` のオフセット8から11を0にして比べている（`:297-326`）。

## 実装すること

- [ADR 0172](0172-autohint-cache-for-property-loads.md) の I2 を、この ADR の I1 で置き換える。
- [ADR 0172](0172-autohint-cache-for-property-loads.md) の I6 が引く I2 は、共通のフェイスの経路について、この ADR の I2 で置き換える。
- [ADR 0173](0173-pdf-required-truetype-tables.md) の I4 を、この ADR の I3 で置き換える。
- テストの名前を、`adr` スキルの決まりに従い、この ADR の番号に付け直す。
  テストの中の、不変条件の番号を指す注釈も合わせて直す。
  テストの手順と期待の値は変えない。
  - `adr0172_i1_i2_property_loads_match_fresh_caches` を `adr0172_i1_adr0174_i1_property_loads_match_fresh_caches` にする。
  - `adr0172_i5_failed_rebuild_leaves_cache_usable` を `adr0172_i1_i5_adr0174_i1_failed_rebuild_leaves_cache_usable` にする。
  - `adr0172_i6_face_loads_reuse_the_slot` を `adr0172_i6_adr0174_i2_face_loads_reuse_the_slot` にする。
  - `adr0173_i2_i3_i4_glyf_output_has_nine_tables` を `adr0173_i2_i3_adr0174_i3_glyf_output_has_nine_tables` にする。
- ステータスは次の順で変える。
  1. この ADR を採択し、`accepted-pending` にする。
  2. #484 と #485 をマージし、[ADR 0172](0172-autohint-cache-for-property-loads.md) と [ADR 0173](0173-pdf-required-truetype-tables.md) を `accepted` にする。
  3. テストの名前を付け直す変更で、この ADR を `accepted` にする。
     同じ変更で、[ADR 0172](0172-autohint-cache-for-property-loads.md) を `superseded`（`part` が「不変条件 I2」の置き換えと、「不変条件 I6」の置き換え）に、[ADR 0173](0173-pdf-required-truetype-tables.md) を `superseded`（`part` が「不変条件 I4」の置き換え）にする。
- 仕様書が [ADR 0172](0172-autohint-cache-for-property-loads.md) の I2 や [ADR 0173](0173-pdf-required-truetype-tables.md) の I4 の文言を書いていれば、この ADR の文言に合わせる。

## 実装しないこと

- 自動ヒンタと部分集合の振る舞い、実装を変えること。
- [ADR 0172](0172-autohint-cache-for-property-loads.md) と [ADR 0173](0173-pdf-required-truetype-tables.md) のほかの不変条件と受けいれ条件を変えること。

## 不変条件

この節では、[ADR 0172](0172-autohint-cache-for-property-loads.md) の用語（スクリプトの設定、`fallback_style`、`default_style`、枠）をそのまま使う。
ある読み込みが「渡したキャッシュ自身を使う」とは、誤りを返さず、設定を省いたか、スクリプトの設定から求めた `fallback_style` がキャッシュを作ったときのものに等しく、キャッシュがシェーピングのデータを持てば `default_style` も等しいことをいう。

- I1: 一つのキャッシュで、どの設定の列で `load_auto_hinted_with_properties` と `load_auto_hinted` を呼んだ後も、そのキャッシュの `glyph_styles` は、同じ手順で作った別のキャッシュで、列のうち渡したキャッシュ自身を使った回だけを、同じ順に、同じグリフ、ppem、ヒントの目標で `load_auto_hinted` で読んだ後の `glyph_styles` に等しい。
- I2: 一つのキャッシュで、どの設定の列で `load_face_auto_hinted` を呼んだ後も、そのキャッシュの `glyph_styles` は、同じ手順で作った別のキャッシュで、列のうち渡したキャッシュ自身を使った回だけを、同じ順に、同じグリフ、ppem、ヒントの目標と、キャッシュを作ったときの設定で `load_face_auto_hinted` で読んだ後の `glyph_styles` に等しい。
- I3: [ADR 0173](0173-pdf-required-truetype-tables.md) のフラグを立てた出力の、元の出力にあったテーブルの中身は、元の出力の同じテーブルの中身に等しい。
  ただし、`head` のオフセット8からの4バイト（`checkSumAdjustment`）は比べない。
  足したテーブルの長さは0である。

境界の入力は次のとおりである。
P0 はキャッシュを作ったときのスクリプトの設定、P1 と P2 はそれと違うスクリプトの設定とする。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| P0 だけの列 | 別のキャッシュでもすべての回を読み、`glyph_styles` が等しい | I1 |
| P1 だけの列 | 別のキャッシュでは何も読まず、`glyph_styles` が等しい | I1 |
| P1、設定を省いた読み込み、P1 | 別のキャッシュでは2回目だけを読み、`glyph_styles` が等しい | I1 |
| P1、誤りを返す設定、P1 | 別のキャッシュでは何も読まず、`glyph_styles` が等しい | I1 |
| 共通のフェイスで、P0 を一回と、P1、P2、誤りを返す設定を交えた列 | 別のキャッシュでは P0 の回だけを読み、`glyph_styles` が等しい | I2 |
| ヒントの三表がどれも無いフォント（[ADR 0173](0173-pdf-required-truetype-tables.md) の境界の表の SourceSerifVariable-Roman） | `head` の4バイトのほかは、元のテーブルの中身が等しく、足した三つの長さが0 | I3 |
| `fpgm` だけ無いフォント（Amiri-Regular） | `head` の4バイトのほかは、元のテーブルの中身が等しく、足した `fpgm` の長さが0 | I3 |

## 受けいれ条件

- A1: 名前を付け直したテストが、`cargo test -p sofel-outline` と `cargo test -p sofel-conformance` で通る。
- A2: [ADR 0172](0172-autohint-cache-for-property-loads.md) と [ADR 0173](0173-pdf-required-truetype-tables.md) のテストのうち、名前を付け直したもののほかは、変えずに通る。
- A3: `adr-guard check-status` と CI の `adr` のジョブが通る。

## テスト設計

- I1 は、`adr0172_i1_adr0174_i1_property_loads_match_fresh_caches` と `adr0172_i1_i5_adr0174_i1_failed_rebuild_leaves_cache_usable` で確かめる。
  どちらも `check_steps` で、渡したキャッシュ自身を使う回だけを別のキャッシュで読み、列の後に `glyph_styles` を比べる。
- I2 は、`adr0172_i6_adr0174_i2_face_loads_reuse_the_slot` で確かめる。
  列の後に、P0 の回だけを読んだ別のキャッシュと `glyph_styles` を比べる。
- I3 は、`adr0173_i2_i3_adr0174_i3_glyf_output_has_nine_tables` で確かめる。
  [ADR 0173](0173-pdf-required-truetype-tables.md) の境界の表のテーブルを足すフォントで、`head` のオフセット8から11を0にしてから、元の出力のテーブルの中身と比べる。
- テストの名前と注釈だけを直し、手順と期待の値は #484 と #485 のとおりにする。

## トレードオフ

- I1 と I2 は、渡したキャッシュ自身を使う回を、スタイルの値で判定する。
  そのため、テストは `AutoHintCache::default_style_for_script` などの内部の値に依る。
- I3 は `head` の4バイトを比べないので、`checkSumAdjustment` の誤りはこの不変条件では見つからない。
  その誤りは、[ADR 0173](0173-pdf-required-truetype-tables.md) の I3 が見つける。

## 参考文献

- [ADR 0172](0172-autohint-cache-for-property-loads.md)
- [ADR 0173](0173-pdf-required-truetype-tables.md)
- [ADR 0086](0086-hinting-module-properties.md)
- [ADR 0167](0167-reuse-autohint-face-data-and-work-area.md)
- [OpenType 1.9.1, OpenType font file](https://learn.microsoft.com/en-us/typography/opentype/spec/otff)
