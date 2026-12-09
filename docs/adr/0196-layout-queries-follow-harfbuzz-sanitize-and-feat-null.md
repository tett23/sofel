# ADR 0196: 表を引く API で、FeatureParams の検査、feat の無効にする値、I9 の境界の入力、適合の確かめのグリフを HarfBuzz と実装に合わせる

Status: accepted-pending

## 文脈

[ADR 0189](0189-layout-and-aat-query-apis.md) は、`meta`、`size`、GDEF、feature の名前、代わりのグリフ、光学的な境界、`feat` を引く公開の API を決めた。
その I2 と I3 は、結果が HarfBuzz（`hb-dump`）の出力と等しいことを求める（`0189:164-166`）。

[ADR 0189](0189-layout-and-aat-query-apis.md) の実装の PR #519 で、ADR の本文の 3 つの事柄（5 行）が HarfBuzz 15.1.0 の振る舞いと食い違うことがわかった。
- FeatureParams の検査に落ちたときの扱い（`0189:40`、`:104`、`:185-186`）は、I2 と両立しない。
- `feat` の無効にする値の規則（`0189:77`、`:79`、`:202`）は、I2 と両立しない。
- I9 の境界の入力の 1 行（`0189:198`）は、HarfBuzz では表全体が使われず、組めない入力である。

また、適合の確かめで「すべての lookup と、そのフォントのすべてのグリフで比べる」（`0189:142`）は、CI の時間に収まらなかった。

この ADR は、[ADR 0189](0189-layout-and-aat-query-apis.md) のこれらの部分を置きかえる。
メンテナーは、2026-12-09 に、HarfBuzz に合わせて直すことと、適合の確かめのグリフを抜き出したものにすることを決めた。

## 調査した事項

HarfBuzz は `target/testdata/harfbuzz` の `3df40d9b`（15.1.0）である。
HarfBuzz のソースの位置は、この ADR を書くときに読んで確かめた。
`hb-dump` の出力は、PR #519 の実装のエージェントが `target/hb-dump/hb-dump --layout-queries <フォント>` を動かして返したものである。
合成のフォントは、PR #519 の `crates/sofel-font/tests/support/table_query_fixture.rs` の部品で組んだ。
そのうち、Extension の lookup で Single の後に Alternate を置いたフォントは、`cases()` に無く、エージェントが使い捨てのテストで組んだものである。

### FeatureParams の検査に落ちたとき

- `FeatureParamsSize::sanitize` は、designSize が 0 なら偽を返す。
  ほかの 4 つの値がすべて 0 なら真を返す。
  それ以外では、designSize が rangeStart から rangeEnd の外にあるか、subfamilyNameID が 256 未満か 32767 を超えるときに偽を返す（`src/hb-ot-layout-common.hh:538-551`）。
- `Feature::sanitize` は、`featureParams.sanitize (…)` の結果を `&&` でつなぐ（`hb-ot-layout-common.hh:863-869`）。
- FeatureVariations の FeatureTableSubstitution の置きかえ先の feature も、置きかえる元の feature のタグで同じく検査される（`hb-ot-layout-common.hh:5433-5441`）。
- `OffsetTo::sanitize` は、指す先の検査が偽なら偽を返し、オフセットを 0 にする処理を持たない（`src/hb-open-type.hh:528-535`）。
  オフセットが 0 なら検査をせずに真を返す。
- そのため、FeatureList か FeatureVariations の置きかえのどれか 1 つの feature の FeatureParams が検査に落ちると、GSUB か GPOS の表全体が検査に落ち、HarfBuzz はその表を使わない。
  [ADR 0189](0189-layout-and-aat-query-apis.md) の「不合格の FeatureParams のオフセットは、無いものとして扱う」（`0189:40`）と「FeatureParams の検査に落ちた feature は無いものとする」（`0189:104`）は、この振る舞いと合わない。
- `hb_ot_layout_get_size_params` は、FeatureParams のオフセットが 0 の `size` を、designSize が 0 のものとして飛ばす（`src/hb-ot-layout.cc:1803-1835`）。
  そのため、[ADR 0189](0189-layout-and-aat-query-apis.md) の「designSize が 0 でない最初のもの」（`0189:37`）は、オフセットが 0 の `size` について今も正しい。
- sofel のシェーピング用の検査は、main でも、feature の検査に落ちると FeatureList 全体を落とす（`crates/sofel-read/src/layout/sanitize/lists.rs:68-109`）。
- `hb-dump` の出力は次のとおりだった。
  - designSize が 0 の `size` の後に 100 の `size` が続く GPOS と、subfamilyNameID が 255 の `size` の GPOS は、どちらも `size 0 0 0 65535 0 0` を出し、GPOS の feature の数は 0 だった。
  - 検査に通る `size`（100、1、256、80、120）の GPOS は `size 1 100 1 256 80 120` を出した。
  - 長さの足りない `cv02` の FeatureParams を持つ GSUB も、feature の数は 0 だった。

### feat の無効にする値

- `FeatureName::get_selector_infos` は、排他の種類で、既定の番号の設定を `settings_table[default_index]` で引き、その設定の値を既定のセレクタとする（`src/hb-aat-layout-feat-table.hh:109-112`）。
  排他でなければ、既定のセレクタは `HB_AAT_LAYOUT_FEATURE_SELECTOR_INVALID` のままである（`:107`）。
- 番号が範囲の外なら、Null の `SettingName` が返る。
  Null の `SettingName` は `{0xFF,0xFF, 0xFF,0xFF}` と定められている（`src/hb-static.cc:60`）。
  そのため、既定のセレクタは 0xFFFF で、これは `HB_AAT_LAYOUT_FEATURE_SELECTOR_INVALID` である（`src/hb-aat-layout.h:393`）。
- `SettingName::get_info` は、既定のセレクタが INVALID（0xFFFF）のとき、無効にする値を設定の値に 1 を足したものにし、そうでなければ既定のセレクタにする（`hb-aat-layout-feat-table.hh:50-58`）。
  分かれ道は既定のセレクタの値だけで、排他かどうかや番号が範囲の外かどうかではない。
  たとえば、範囲の中の既定の設定の値が 0xFFFF でも、無効にする値は設定の値に 1 を足したものになる。
- `setting + 1` は、16 ビットの設定の値を `unsigned int` に広げて足すので、設定の値が 0xFFFF なら 0x10000 になる。
  無効にする値の型 `hb_aat_layout_feature_selector_t` は列挙型である（`hb-aat-layout.h:743-746`）。
- [ADR 0189](0189-layout-and-aat-query-apis.md) の「Null の設定（値 0）を既定のセレクタとする」（`0189:77`）、「排他なら既定のセレクタの値、そうでなければ設定の値に 1 を足した値」（`0189:79`）、境界の表の「無効にする値は 0」（`0189:202`）は、この振る舞いと合わない。
- `AatSelector` の無効にする値は `u16` である（`0189:122`）。
- `hb-dump` の出力は、flags 0xC007（NotDefault、番号 7）で設定が (4, 260) の 1 つだけの種類について `feat-type 5 301 7 1 1 260:4:5` で、無効にする値は 5 だった。

### I9 の境界の入力

- Extension の lookup で、2 つ目以降の部分表の型が 1 つ目と違うと、`Lookup::sanitize` は偽を返す（`src/hb-ot-layout-common.hh:1434-1450`）。
  Extension でない lookup は、lookup の型を 1 つしか持たない。
  そのため、「グリフを含まない Single の後に、グリフを含む Alternate」（`0189:198`）の lookup を持つ GSUB は、HarfBuzz では表全体が使われない。
- Extension の lookup で Single の後に Alternate を置いた GSUB は、`hb-dump` で lookup の数が 0 になった。
- Extension でない Single の lookup（`table_query_fixture.rs` の `mixed_gsub`）で、グリフ 20 を含む Single の形式 1 の後に、グリフ 5 を含む Single の形式 2 を置くと、`hb-dump` は `alt 0 5 0 1 0 1` と `alt 0 20 0 1 1 1 21` を出した。
  グリフ 5 では書いた件数が 0、総数が 1 で、I9 の性質（`0189:173`）が成り立つ。

### 適合の確かめの時間

- sofel は問い合わせのたびに GSUB、GPOS、GDEF の表全体を検査する。
  PR #519 のエージェントの計測では、NotoSans-Bold で GSUB の検査が 1 回 約 0.5 ms で、すべてのグリフとすべての lookup の問い合わせは 1 フォントで 11 分を超えた。
- PR #519 は、`glyph_alternates` と `optical_bound` を、`hb-dump` が出す `probe` の行のグリフだけで比べる形にした。
  `probe` のグリフは、lookup ごとに、HarfBuzz の `hb_ot_layout_lookup_collect_glyphs` が入力とするグリフから散らして選んだものと、フェイス全体から散らして選んだものである。
  この形で、`cargo test --release -p sofel-conformance --test adr0189_layout_queries` は手元で 137 秒で通った（4 本、失敗 0）。
- CI のワークフロー（`.github/workflows/ci.yml`）は、このテストを動かすジョブに `timeout-minutes` を置いていない。

## 実装すること

### FeatureParams

- FeatureList か FeatureVariations の置きかえのどれか 1 つの feature の FeatureParams が HarfBuzz の検査に落ちる GSUB か GPOS は、表全体を使わないものとする。
  このとき、その表を引く [ADR 0189](0189-layout-and-aat-query-apis.md) の関数は、その表が無いフォントでの結果と同じ結果を返す。
- `size_params` は、シェーピング用に検査した GPOS を使う（[ADR 0189](0189-layout-and-aat-query-apis.md) のとおり）。
  これは [ADR 0189](0189-layout-and-aat-query-apis.md) の「`size_params`」の項の「FeatureParams の検査に落ちた feature は無いものとする」（`0189:104`）を置きかえる。

### feat

- 各セレクタの無効にする値は、既定のセレクタの値が 0xFFFF なら、その設定の値に 1 を足した値の下位 16 ビットとし、そうでなければ既定のセレクタの値とする。
- 既定のセレクタは、排他の種類では既定の番号の設定の値とし、番号が設定の数以上なら 0xFFFF とする。
  排他でない種類では 0xFFFF とする。
- 既定の番号は、[ADR 0189](0189-layout-and-aat-query-apis.md) のとおり返す。
- これは `0189:77` と `0189:79` を置きかえる。
- `AatSelector` の無効にする値は `u16` のままとする。
  設定の値が 0xFFFF のとき、HarfBuzz は 0x10000 を返し、sofel は 0 を返す。
  [ADR 0189](0189-layout-and-aat-query-apis.md) の I2 は、無効にする値を下位 16 ビットで比べる。

### 適合の確かめ

- `glyph_alternates` と `optical_bound` は、すべての lookup で、`hb-dump` の `probe` の行のグリフで比べる。
  `probe` のグリフの選び方は、`hb-dump` の説明と [docs/specifications/verification.md](../specifications/verification.md) に書く。
- `glyph_class`、`glyphs_in_class`、`attach_points` は、今までどおり、すべてのグリフで比べる。
- 適合の確かめを動かす CI のジョブに `timeout-minutes: 30` を置く。
- これは `0189:142` を置きかえる。

### 境界の表

[ADR 0189](0189-layout-and-aat-query-apis.md) の境界の表の次の行を、次のとおり置きかえる。

| [ADR 0189](0189-layout-and-aat-query-apis.md) の行 | 入力 | 期待 | 不変条件 |
| --- | --- | --- | --- |
| `0189:185` | designSize が 0 の `size` と、0 でない `size` が続く | GPOS を使わず、`size_params` は `None` | [ADR 0189](0189-layout-and-aat-query-apis.md) I2 |
| `0189:186` | subfamilyNameID が 255 の `size` | GPOS を使わず、`size_params` は `None` | [ADR 0189](0189-layout-and-aat-query-apis.md) I2 |
| `0189:198` | Extension でない Single の lookup で、グリフを含まない Single の後に、グリフを含む Single | 書いた件数 0、総数 1 | [ADR 0189](0189-layout-and-aat-query-apis.md) I9 |
| `0189:202` | 既定の番号がセレクタの数以上の排他の種類 | 無効にする値は、設定の値に 1 を足したもの | [ADR 0189](0189-layout-and-aat-query-apis.md) I2 |

次の行を足す。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| FeatureParams のオフセットが 0 の `size` の後に、検査に通る `size` | 後の値 | [ADR 0189](0189-layout-and-aat-query-apis.md) I2 |
| 長さの足りない `cv02` の FeatureParams を持つ GSUB | GSUB を使わず、feature の数は 0 | [ADR 0189](0189-layout-and-aat-query-apis.md) I2 |
| 範囲の中の既定の設定の値が 0xFFFF の排他の種類 | 無効にする値は、設定の値に 1 を足した値の下位 16 ビット | [ADR 0189](0189-layout-and-aat-query-apis.md) I2 |
| Extension の lookup で、Single の後に Alternate | GSUB を使わない | [ADR 0189](0189-layout-and-aat-query-apis.md) I2, I7 |

### ADR のステータス

この ADR を採択するプルリクエストで、[ADR 0189](0189-layout-and-aat-query-apis.md) の Status に次の変更を記録する。
そのときの [ADR 0189](0189-layout-and-aat-query-apis.md) の Status が `accepted-pending` なら `superseded-pending` に、`accepted` なら `superseded` にする。

- `{"part":"調査した事項","by":["docs/adr/0196-layout-queries-follow-harfbuzz-sanitize-and-feat-null.md"]}`
- `{"part":"実装すること > Rust の API","by":["docs/adr/0196-layout-queries-follow-harfbuzz-sanitize-and-feat-null.md"]}`
- `{"part":"実装すること > 適合の確かめ","by":["docs/adr/0196-layout-queries-follow-harfbuzz-sanitize-and-feat-null.md"]}`
- `{"part":"不変条件","by":["docs/adr/0196-layout-queries-follow-harfbuzz-sanitize-and-feat-null.md"]}`

## 実装しないこと

- 問い合わせのたびに表全体を検査する作りを変えること（検査の結果を持っておくこと）。
  性能の設計は、別の ADR で決める。
- [ADR 0189](0189-layout-and-aat-query-apis.md) の不変条件 I1 から I9 の性質そのものを変えること。
  この ADR が変えるのは、境界の表の入力と期待、HarfBuzz の振る舞いの記述、無効にする値の規則、適合の確かめのグリフの範囲である。
- `AatSelector` の無効にする値を 32 ビットにすること。

## 不変条件

- `I1`：FeatureList か FeatureVariations の置きかえのどれか 1 つの feature の FeatureParams が HarfBuzz の検査に落ちる GSUB か GPOS について、その表を引く [ADR 0189](0189-layout-and-aat-query-apis.md) の関数の結果は、その表が無いフォントでの結果と等しい。
- `I2`：`feat` の各セレクタの無効にする値は、既定のセレクタの値が 0xFFFF なら、その設定の値に 1 を足した値の下位 16 ビットに等しく、そうでなければ既定のセレクタの値に等しい。
- `I3`：Extension の lookup で部分表の型がそろわない GSUB か GPOS について、その表を引く [ADR 0189](0189-layout-and-aat-query-apis.md) の関数の結果は、その表が無いフォントでの結果と等しい。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| designSize が 0 の `size` の後に 100 の `size` | `size_params` は `None` | I1 |
| subfamilyNameID が 255 の `size` | `size_params` は `None` | I1 |
| 長さの足りない `cv02` の FeatureParams | `feature_name_ids` と `feature_characters` は、GSUB が無いときと同じ | I1 |
| FeatureVariations の置きかえ先の `size` の FeatureParams が検査に落ちる | GPOS が無いときと同じ | I1 |
| 排他、NotDefault、番号 7、設定 (4, 260) の 1 つ | 無効にする値 5 | I2 |
| 排他、番号 0、設定 (2, 260) と (3, 261) | 無効にする値はどちらも 2 | I2 |
| 排他でない、設定 (2, 260) | 無効にする値 3 | I2 |
| 排他、番号 0、設定の値 0xFFFF の 1 つ | 無効にする値 0 | I2 |
| Extension の lookup で、Single の後に Alternate | `glyph_alternates` は GSUB が無いときと同じ | I3 |

## 受けいれ条件

- `A1`：I1 から I3 のテストが通る。
- `A2`：[ADR 0189](0189-layout-and-aat-query-apis.md) の受けいれ条件が、この ADR で置きかえた境界の表と適合の確かめの範囲で通る。
- `A3`：`cargo test --release -p sofel-conformance --test adr0189_layout_queries` が、`timeout-minutes: 30` を置いた CI のジョブで通る。

## テスト設計

- I1 から I3 は、`sofel-font` の統合テストで、PR #519 の `table_query_fixture.rs` の部品で組んだ合成のフォントを使って確かめる。
  Extension の lookup で部分表の型がそろわない GSUB と、FeatureVariations の置きかえ先の FeatureParams が落ちる GPOS と、設定の値 0xFFFF の `feat` は、`cases()` に足す。
  テストの名前は `adr0196_i<番号>_…` とする。
- `cases()` のフォントは、`hb-dump` にもかけて、同じ値になることを確かめる。
  設定の値 0xFFFF の行は、`hb-dump` が 65536 を出し、sofel が 0 を返すことを確かめ、比べるときは下位 16 ビットにする。
- PR #519 は、この ADR の振る舞いをすでに実装している。
  そのため、テストを先に書いて失敗させることは、PR #519 の実装から該当の分かれ道を一時的に外した版で確かめる。

## トレードオフ

- HarfBuzz と同じく、FeatureParams が 1 つ壊れただけで表全体を使わない。
  壊れていない feature も引けなくなるが、[ADR 0189](0189-layout-and-aat-query-apis.md) の I2（`hb-dump` との一致）を優先する。
  シェーピング用の検査はすでに表全体を落としているので、`size_params` もそれにそろう。
- 無効にする値を `u16` のままにし、設定の値 0xFFFF のときだけ HarfBuzz と値が違う。
  0xFFFF は HarfBuzz で「セレクタ無し」を表す値で、実際のフォントの設定に使われることは無いと考え、API の型を変えないことを優先する（推測）。
- 適合の確かめのグリフを抜き出すので、抜き出されないグリフの食い違いを見逃しうる。
  グリフのクラスと付着点はすべてのグリフで比べ、代わりのグリフと光学的な境界は、HarfBuzz が lookup の入力とするグリフから選ぶことで、見逃しを減らす。
  すべてのグリフで比べるには、表の検査の結果を持っておく設計が要る。

## 参考文献

- [ADR 0189](0189-layout-and-aat-query-apis.md)：表を引く公開の API。
- HarfBuzz 15.1.0 の `src/hb-ot-layout-common.hh`、`src/hb-open-type.hh`、`src/hb-ot-layout.cc`、`src/hb-aat-layout-feat-table.hh`、`src/hb-static.cc`、`src/hb-aat-layout.h`。
- PR #519（https://github.com/tett23/sofel/pull/519）：[ADR 0189](0189-layout-and-aat-query-apis.md) の実装。
