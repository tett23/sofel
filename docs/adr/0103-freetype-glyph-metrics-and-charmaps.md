# ADR 0103: FreeType のグリフのメトリクスと charmap の一覧を公開する（Golem の組みこみ）

Status: superseded [{"part":"実装すること（種の設定、置き場所、誤り）、不変条件 I1 の種の設定、テスト設計（A1）","by":["docs/adr/0106-ft-glyph-metrics-corrections-and-ft-dump-seed.md"]}]

## 文脈

Golem は、HarfBuzz と FreeType を、C の薄い層（`modules/golem-font/cbits/golem/golem_font.{h,c}`）から使っている。
2026-12-02 に、この層が呼ぶ機能と、sofel の C ABI（`crates/sofel-capi/include/sofel.h`）を突き合わせた（Golem `main` `867bb1e1`、sofel `f43c0837`）。
ほとんどの機能には sofel の関数があった。
足りないのは、次の2つである。

- Golem は、グリフのメトリクスを、FreeType のグリフスロットの `metrics` から1度に読む。sofel の関数を組み合わせても、FreeType のグリフスロットと同じ値になることを、sofel は保証していない。
- Golem のテストは、FreeType の `num_charmaps` を読む。sofel には、FreeType が持つ charmap の一覧を返す公開の API が無い。

[ADR 0015](0015-c-abi.md) の `docs/adr/0015-c-abi.md:79` は、利用者ごとの都合の関数を作らず、Golem の関数は sofel の関数の組み合わせで置きかえると決め、FreeType の値は `ft_` の付いた関数で別に引くとしている。
この ADR が足す2つは、Golem 専用の関数ではなく、FreeType の公開の値（`FT_Glyph_Metrics` と `FT_CharMapRec` の一覧）に当たる `ft_` の関数である。
組み合わせでは同じ値を保証できないので、1つの関数として足す。

## 調査した事項

- Golem の `golem_font.c:198-208` の `load_metrics` は、`FT_Load_Glyph(face, gid, FT_LOAD_NO_SCALE | FT_LOAD_NO_HINTING)` の後に `face->glyph->metrics` を読む。
  - 使うのは `horiAdvance`、`vertAdvance`、`horiBearingX`、`horiBearingY - height`、`horiBearingX + width`、`horiBearingY` の6つである。
  - Haskell の側は、`src/Golem/Font.hs:95` で宣言し、`:333` で6つの値を受けとる。
  - Golem は、CFF の駆動のフォントでは、グリフごとにフェイスを開きなおして読む（`golem_font.c:210-238`）。駆動の `random-seed` は0にしている（`golem_font.c:77-79`）。
- Golem の `test/cbits/golem_test_cmap.c:9-22` は、FreeType で開いたフェイスの `face->num_charmaps` を返す。`test/CmapSpec.hs:23` で宣言し、`:61-69` で呼ぶ。
- FreeType 2.15.0 の `FT_Glyph_Metrics`（`include/freetype/freetype.h:444-456`）は、`width`、`height`、`horiBearingX`、`horiBearingY`、`horiAdvance`、`vertBearingX`、`vertBearingY`、`vertAdvance` の8つを持つ。
- sofel の C ABI には、グリフのメトリクスに当たる関数が5つある。
  - `sofel_font_ft_left_side_bearing`（`sofel.h:699`）、`sofel_font_ft_v_advance`（`:1446`）、`sofel_font_ft_h_advance`（`:1469`）、`sofel_font_ft_top_side_bearing`（`:1480`）：メトリクスの表の値である。
  - `sofel_outline_load`（`:1698`）：ヒンティングなしで点を読み、制御の箱を返す。
  - FreeType のグリフスロットの bearing は、メトリクスの表ではなく輪郭の制御の箱から作りなおされる（`tools/ft-dump/ft-dump.c:1421-1422` の注）。そのため、表の値の関数と `FT_Glyph_Metrics` の値は違いうる。組み合わせで同じ値を作る手順は、sofel のどこにも書かれていない。
  - `FT_Glyph_Metrics` の全体に当たる関数は無い（`rg -n 'glyph_metrics' crates/sofel-capi/include/sofel.h` は0件）。
- sofel の C ABI に、charmap の一覧の関数は無い（`grep -n 'charmap' crates/sofel-capi/include/sofel.h` は0件）。
  - 照合のクレートの `crates/sofel-conformance/src/dump.rs:386-411` の `charmaps` は、cmap の全 encoding record を返す。FreeType が捨てる record も含み、FreeType が作る charmap は含まない。照合は、record を（platform、encoding）の鍵で比べて順を見ず（`compare.rs:182-183`）、platform 7 を飛ばし（`:185`）、捨てた record は別に扱う（`:207-217`）。
  - FreeType は、Unicode の charmap が無いフォントでもグリフ名があれば、（3、1）の charmap を作る（`src/sfnt/sfobjs.c:1310-1345`）。CFF の Encoding からは、platform 7 の charmap を作る（`src/cff/cffobjs.c:1013-1091`）。
  - 作られた charmap では、`FT_Get_CMap_Format` が −1 を返す（`src/base/ftobjs.c:4494-4502`）。`tools/ft-dump/ft-dump.c:1338-1347` の `dump_charmaps` は、charmap ごとに `cmap <platform> <encoding> <format>` を `%ld` で出すので、−1 も出る。
- `tools/ft-dump` に、輪郭のグリフのスロットの `metrics` を出すオプションは無い。既定の出力のビットマップのストライクの行は、`horiAdvance`、`vertBearingX`、`vertBearingY`、`vertAdvance` を出す（`ft-dump.c:890-894`）。`--metrics`（`:2228`）はメトリクスの表を読み、スロットを読まない。名前つきインスタンスは `--named-instance=N`（`:333`）で選べる。
- 一覧を返す C ABI の関数は、容量が足りないとき `SOFEL_ERROR_BUFFER_TOO_SMALL` を返し、要る数を `len` に書き、配列を書かない（`sofel.h:21-25`）。組の一覧は、組の数で容量を数える（`sofel.h:4091-4094`）。

## 実装すること

### グリフのメトリクス

- `sofel-font` に、FreeType の `FT_Load_Glyph(face, glyph, FT_LOAD_NO_SCALE | FT_LOAD_NO_HINTING)` の後の `face->glyph->metrics` と同じ値を返す関数を足す。
  - 値は `FT_Glyph_Metrics` の8つ（`width`、`height`、`hori_bearing_x`、`hori_bearing_y`、`hori_advance`、`vert_bearing_x`、`vert_bearing_y`、`vert_advance`）で、フォント単位の整数とする。
  - 位置（`sofel_location_t`）を受けとり、可変フォントではその位置の値を返す。
  - CFF の `random` は、グリフごとに `initialRandomSeed` から始める（[ADR 0021](0021-cff-outlines.md) の `docs/adr/0021-cff-outlines.md:128`）。そのため、同じフォント、位置、グリフには、呼ぶ順によらず同じ値を返す。
  - 照合の基準は、`random-seed` を0にし、グリフごとに開きなおしたフェイスの FreeType の値とする。FreeType の `random` の状態はグリフをまたいで進む（`0021-cff-outlines.md:32`）ので、開きなおさないと値が読む順に依る。
- C ABI に `sofel_font_ft_glyph_metrics(font, location, glyph, int32_t out[8])` を足す。並びは、上の8つの順とする。
  - 誤りは、`SOFEL_ERROR_INVALID_GLYPH`（グリフの数以上の番号）と、`sofel_outline_load` と同じ輪郭の読みこみの誤りとする。
  - 対象は、sofel の `Font` で開けるフォント（sfnt に包まれたもの）とする。旧形式は、共通のフェイスの API（[ADR 0100](0100-common-face-api.md)）で扱う。
- `tools/ft-dump` に `--glyph-metrics [--named-instance=N | --variations=TAG=value,...] FILE` を足す。`random-seed` を0にし、グリフごとにフェイスを開きなおして、全グリフの `metrics` を出す。

### charmap の一覧

- `sofel-font` に、FreeType がフェイスを開いたときに持つ charmap の一覧を、FreeType と同じ順に返す関数を足す。各要素は、platform ID、encoding ID、`FT_Get_CMap_Format` の値とする。
  - FreeType が捨てる encoding record は含めない。
  - FreeType が作る charmap（グリフ名からの（3、1）、CFF の Encoding からの platform 7）を含め、その形式の値は −1 とする。
  - 照合のクレートの `dump.rs:386` の処理は、この関数に置きかえる。照合は、順を含めて比べる形に改める。
- C ABI に `sofel_font_ft_charmaps(font, int32_t *out, size_t capacity, size_t *len)` を足す。
  - `capacity` と `len` は要素の数で数える。`out` には要素ごとに3つの値を続けて書くので、`3 × capacity` 個の値を書ける大きさが要る。
  - 容量が足りないときは、`SOFEL_ERROR_BUFFER_TOO_SMALL` を返し、`len` に要る要素の数を書き、`out` を書かない。
  - 要素の数は、FreeType の `face->num_charmaps` と等しい。

### 文書

- `docs/specifications.md` の FreeType の値の項（`ft_face_metrics` などを書いた項）と、`## C ABI（sofel-capi）` の節に、2つの関数を書く。
- `docs/roadmap.md` の「Golem への移行」の項に、Golem の層の関数に足りないものが無くなったことを書く。

## 実装しないこと

- Golem 側の束縛の書き直しと、切り替えの前後の出力の比較。これは Golem のリポジトリの ADR で決める。
- `FT_Glyph_Metrics` の、ヒンティングありの値と、拡大縮小した値。
- サブセット化の速さの改善。
- sfnt に包まれていない CFF を `Font` で開くこと（[ADR 0100](0100-common-face-api.md)）。

## 不変条件

- I1: sfnt のフォント、位置、グリフ番号について、`sofel_font_ft_glyph_metrics` の8つの値は、FreeType 2.15.0 で `random-seed` を0にし、そのグリフのために開いたフェイスの、`FT_LOAD_NO_SCALE | FT_LOAD_NO_HINTING` の `face->glyph->metrics` の8つの値と等しい。FreeType の読みこみが失敗するグリフでは、sofel も誤りを返す（誤りの種類は比べない）。
- I2: 同じフォント、位置、グリフについて、`sofel_font_ft_glyph_metrics` の結果は、ほかのグリフを先に読んだかどうかによらない。
- I3: `sofel_font_ft_charmaps` の要素の列は、FreeType 2.15.0 の `face->charmaps` の各要素の（platform ID、encoding ID、`FT_Get_CMap_Format`）の列と、順を含めて等しい。
- I4: 要素が1つ以上のフォントで、`sofel_font_ft_charmaps` に要素の数より小さい容量を渡すと、`SOFEL_ERROR_BUFFER_TOO_SMALL` を返し、`len` は要る要素の数になり、`out` を書かない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 輪郭の無いグリフ（空白） | 幅と高さは0、送り幅は FreeType と等しい | I1 |
| グリフの数と等しい番号 | `SOFEL_ERROR_INVALID_GLYPH` | I1 |
| vmtx の無いフォントの縦の送り幅と縦の bearing | FreeType の合成した値と等しい | I1 |
| `random` を使う CFF のグリフを、ほかのグリフの前と後で読む | 同じ値 | I2 |
| 可変フォントの名前つきインスタンスの位置 | その位置の FreeType の値と等しい | I1 |
| cmap もグリフ名も無いフォント | 要素は0 | I3 |
| Unicode の cmap が無く、グリフ名のあるフォント | FreeType が作る（3、1）を含み、形式は −1 | I3 |
| Encoding を持つ CFF のフォント | FreeType が作る platform 7 を含み、形式は −1 | I3 |
| 壊れた encoding record を持つ cmap | FreeType が捨てた record は含まない | I3 |
| 要素が1つ以上で、容量0、容量が要素の数より1少ない | `SOFEL_ERROR_BUFFER_TOO_SMALL` と、要る数 | I4 |
| 容量がちょうど要素の数 | 成功 | I3, I4 |

## 受けいれ条件

- A1: Golem の `golem_font_glyph_metrics` の6つの値と `golem_test_num_charmaps` の値を、sofel の関数だけで作れる。自動のテストで確かめる（下のテスト設計）。

## テスト設計

実装のまえに、次のテストを書いて失敗させる。テストの名前は `adr0103_i<n>_...` と `adr0103_a1_...` の形とする。

- I1：`tools/ft-dump --glyph-metrics` の出力と sofel の値を、照合のフォント（`expected-failures-freetype.txt` の対象と同じ集合）の全グリフで比べる。可変フォントは、既定の位置と、各名前つきインスタンス（`--named-instance=N`）で比べる。
- I2：`conformance/cff-random-golem.tsv` の対象の、`random` を使う CFF のフォントで、読む順を入れかえて比べる。
- I3：`tools/ft-dump` の既定の出力の `cmap` の行と、`sofel_font_ft_charmaps` の結果を、照合のフォントの全部で、順を含めて比べる。
- I4：C ABI のテストで、要素が1つ以上のフォントに、容量を0、要る数より1少ない数、ちょうどの数にして呼ぶ。
- A1：C ABI のテストで、`golem_font_glyph_metrics` と同じ6つの値（`hori_advance`、`vert_advance`、`hori_bearing_x`、`hori_bearing_y - height`、`hori_bearing_x + width`、`hori_bearing_y`）を組み、FreeType の値と比べる。

## トレードオフ

- FreeType の値をそのまま返す関数を足すので、HarfBuzz に合わせた sofel のメトリクス（[ADR 0016](0016-font-and-vertical-metrics.md)）と、FreeType に合わせた値の2つを、利用者が選ぶことになる。代わりに、同じ版の FreeType から移る利用者は、同じ値を受けとれる。
- charmap の一覧を照合のクレートからライブラリに移すので、ライブラリの公開の API が増える。代わりに、照合と利用者が同じ処理を使う。

## 参考文献

- [ADR 0015](0015-c-abi.md)、[ADR 0016](0016-font-and-vertical-metrics.md)、[ADR 0021](0021-cff-outlines.md)、[ADR 0100](0100-common-face-api.md)
- FreeType 2.15.0 `include/freetype/freetype.h`（`FT_Glyph_Metrics`、`FT_CharMapRec`）、`src/sfnt/sfobjs.c`、`src/cff/cffobjs.c`、`src/base/ftobjs.c`
- Golem `modules/golem-font/cbits/golem/golem_font.c`、`test/cbits/golem_test_cmap.c`（`main` `867bb1e1`）
