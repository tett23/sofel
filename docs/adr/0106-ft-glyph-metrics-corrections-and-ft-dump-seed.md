# ADR 0106: FreeType のグリフのメトリクスの決まりの訂正と、`ft-dump` の `random` の種（[ADR 0103](0103-freetype-glyph-metrics-and-charmaps.md)と[ADR 0021](0021-cff-outlines.md)の修正）

Status: accepted-pending

## 文脈

[ADR 0103](0103-freetype-glyph-metrics-and-charmaps.md) の実装（PR #409、2026-12-02）で、ADR の文のとおりには実装できない点が4つ見つかった。
実装は、それぞれ ADR と違う読み方をしてマージした。
この ADR は、その4つを ADR の決まりとして直す。

そのうちの1つ（`random` の種）は、[ADR 0021](0021-cff-outlines.md) が決めた `tools/ft-dump` の `--outline` と `--raster` の種の決まりにも当てはまる。
ソースから読むかぎり、`ft-dump` のこれらの入口は、`random` を使う CFF のフォントで、FreeType の参照の出力を実行ごとに変えうる。
この ADR は、これも直す。

## 調査した事項

- [ADR 0103](0103-freetype-glyph-metrics-and-charmaps.md) は、照合の基準を「`random-seed` を0にした」FreeType とする（`docs/adr/0103-freetype-glyph-metrics-and-charmaps.md:47`、`:51`、I1 の `:78`）。調査では、Golem の駆動の `random-seed` を0にしていることを挙げる（`:24`）。
- FreeType 2.15.0 で、フェイスの種（`face->internal->random_seed`）を変えるのは、`FT_Face_Properties` の `FT_PARAM_TAG_RANDOM_SEED` だけである（`src/base/ftobjs.c:4081-4092`）。`FT_Open_Face` は、フェイスの種を −1 にする（`ftobjs.c:1582`）。`FT_OPEN_PARAMS` でこの tag を渡しても、フェイスの種は −1 のままである。
- CFF のサブフォントの `random` の状態は、フェイスの種が −1 なら駆動の種から作り、その結果が0なら Private DICT の `initialRandomSeed` を使う（`src/cff/cffload.c:2105-2137`）。駆動の種は、既定ではメモリのアドレスから作る（`src/cff/cffobjs.c:1158-1168`）。駆動の種を0にすると、駆動の種は0のまま進まず、サブフォントの状態は `initialRandomSeed` から始まる（`cffload.c:2105-2137`）。これは、[ADR 0021](0021-cff-outlines.md) の `:128` と [ADR 0082](0082-cff-random-interval-check.md) の `:36` の決まりと合う。
- Golem は、`FT_Property_Set(lib, "cff", "random-seed", &seed)` で駆動の種を0にする（Golem `golem_font.c:78-79`）。
- `tools/ft-dump/ft-dump.c:658-670` の `open_seeded` は、`FT_PARAM_TAG_RANDOM_SEED` を `FT_Open_Face` の引数で渡す。上のとおり、これではフェイスの種は0にならない。[ADR 0021](0021-cff-outlines.md) の `docs/adr/0021-cff-outlines.md:143` は、`--outline` と `--raster` がこの形で種を0にして開くと書いている。
- PR #409 は、`--glyph-metrics` の入口だけ、`FT_Init_FreeType` の直後に駆動の種を0にする形にした（`ft-dump.c:1029-1034`）。ほかの入口は、`open_seeded` のままである。
- FreeType の TrueType の駆動は、glyf の表の無いフォントを受け付け、glyf の長さを0とする（`src/truetype/ttpload.c:78-83`）。
- PR #409 の実装（2026-12-02）：
  - メトリクスを作る部分は `sofel-font` の `Instance::ft_glyph_metrics` に、輪郭を読む部分は `sofel-outline` の `Outlines::ft_glyph_metrics` に置いた。[ADR 0103](0103-freetype-glyph-metrics-and-charmaps.md) の `:43` は「`sofel-font` に足す」と書くが、輪郭を読むには `sofel-outline` が要り、`sofel-font` は `sofel-outline` に依存できない（[ADR 0003](0003-crate-layers.md) の `docs/adr/0003-crate-layers.md:56-58`）。
  - glyf と loca の無い CBDT のフォントで、sofel は `NoGlyphData` を返していた。実装は、FreeType の値に合わせ、空のグリフの値を返す形にした。CI の照合のテスト（`ft_glyph_metrics`）は pass した。
  - A1（`:99`、`:109`）は「C ABI のテスト」とするが、C のテストから `ft-dump` を呼べない。実装は、Rust から C ABI を呼んで `ft-dump` の値と比べるテスト（`crates/sofel-capi/tests/ft_metrics.rs`）にした。

## 実装すること

### [ADR 0103](0103-freetype-glyph-metrics-and-charmaps.md) の読みかえ

不変条件の意味は変えず、次の書き方だけを読みかえる。

- `:47`、`:51`、I1（`:78`）の「`random-seed` を0」は、「CFF の駆動の `random-seed` の設定（`FT_Property_Set(library, "cff", "random-seed", 0)`）を0」と読みかえる。
- `:43` の「`sofel-font` に…関数を足す」は、「メトリクスを作る関数を `sofel-font` に、輪郭を読んでそれを使う関数を `sofel-outline` に足す」と読みかえる。
- `:49` の誤りの決まりに、「glyf も CFF も CFF2 も無い sfnt のフォントでは、FreeType と同じく、全グリフを輪郭の無いグリフとして、空のグリフの値を返す」を加える。
- A1（`:99`、`:109`）のテストは、「C ABI を呼ぶテスト（Rust から呼ぶものを含む）」と読みかえる。

### `ft-dump` の種（[ADR 0021](0021-cff-outlines.md) の修正）

- `tools/ft-dump` の `open_seeded` を使うすべての入口（`--outline`、`--raster` など）で、`FT_Init_FreeType` の直後に、`FT_Property_Set(library, "cff", "random-seed", &zero)` で駆動の種を0にする。`open_seeded` の `FT_PARAM_TAG_RANDOM_SEED` は外す。
- 照合の期待の失敗の一覧（`conformance/expected-failures-*.txt`）に、この直しで変わる項目があれば、同じプルリクエストで直す。

### ADRのステータス

この ADR の実装のプルリクエストで、ステータスの行を次のとおり改める。

- [ADR 0103](0103-freetype-glyph-metrics-and-charmaps.md)：`superseded [{"part":"実装すること（種の設定、置き場所、誤り）、不変条件 I1 の種の設定、テスト設計（A1）","by":["docs/adr/0106-ft-glyph-metrics-corrections-and-ft-dump-seed.md"]}]`
- [ADR 0021](0021-cff-outlines.md)：いまの変更の配列に、`{"part":"ft-dump の random-seed","by":["docs/adr/0106-ft-glyph-metrics-corrections-and-ft-dump-seed.md"]}` を足す。

## 実装しないこと

- sofel の `random` の扱い（グリフごとに `initialRandomSeed` から始める。[ADR 0021](0021-cff-outlines.md) の `:128`）の変更。

## 不変条件

- I1: `random` を使う CFF のフォントを新しく開いた `ft-dump --outline` で、最初に `random` を使うグリフの輪郭は、sofel の輪郭と等しい。
- I2: `random` を使う CFF のフォントで、`ft-dump --outline` と `--raster` の出力は、同じ入力の2回の実行で等しい。
- I3: `random` を使わないフォントの `ft-dump --outline` と `--raster` の出力は、直す前と等しい。
- I4: glyf も CFF も CFF2 も無い sfnt のフォント（CBDT、sbix、EBDT だけのもの）の各グリフで、`sofel_font_ft_glyph_metrics` は成功し、値は FreeType 2.15.0 のグリフスロットの値と等しい。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `random` を使う CFF のフォントの、最初に `random` を使うグリフ | sofel と同じ輪郭 | I1 |
| `random` を使う CFF のフォントを、`--outline` で2回 | 同じ出力 | I2 |
| `random` を使わない CFF のフォント | 直す前と同じ出力 | I3 |
| CBDT だけ、sbix だけ、EBDT だけのフォントのグリフ | 成功し、FreeType と同じ値 | I4 |

## 受けいれ条件

なし（自動のテストで確かめる不変条件だけを決める ADR である）。

## テスト設計

実装のまえに、次のテストを書いて失敗させる。テストの名前は `adr0106_i<n>_...` の形とする。

- I1、I2：`crates/sofel-conformance/tests/cff_random.rs` に置く（`conformance/cff-random-golem.tsv` の対象のフォントは、このテストが実行時に組み立てる）。I1 は、直す前の `ft-dump` では、種がアドレスから作られるので失敗する。I2 の2回の比較は、ASLR の無い環境では直す前でも通りうるので、I1 で失敗を確かめる。実測した結果（直す前に2回の出力が違ったか）をプルリクエストに書く。
- I3：直す前の `ft-dump` の出力を、照合のフォントのうち `random` を使わないものの一部で保存し、直した後と比べる。
- I4：CBDT、sbix、EBDT だけのフォントで、`sofel_font_ft_glyph_metrics` と `ft-dump --glyph-metrics` を比べる。

## トレードオフ

- 駆動の種は、ライブラリの中の全フェイスに効く。`ft-dump` は1つのライブラリで1つのフォントを扱うので、ほかへの影響は無い。

## 参考文献

- [ADR 0003](0003-crate-layers.md)、[ADR 0021](0021-cff-outlines.md)、[ADR 0082](0082-cff-random-interval-check.md)、[ADR 0103](0103-freetype-glyph-metrics-and-charmaps.md)
- FreeType 2.15.0 `src/base/ftobjs.c`、`src/cff/cffload.c`、`src/cff/cffobjs.c`、`src/truetype/ttpload.c`
- PR #409（2026-12-02）
