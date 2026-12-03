# ADR 0113: HarfBuzz と FreeType の互換の層を作らない（[ADR 0015](0015-c-abi.md)の修正）

Status: accepted-pending

## 文脈

[ADR 0015](0015-c-abi.md) は、sofel 独自の C ABI を決め、HarfBuzz と FreeType の互換の層を「後回しにしたもの」とした。
その層は、`hb_*` と `FT_*` の名前の関数で、既存のプログラムを作りなおさずに sofel へ置きかえるためのものである。
[ADR 0015](0015-c-abi.md) は、この ADR の実装が済んだら、別の ADR で範囲を決めるとした。
`docs/roadmap.md` も、これを決まっていない項として挙げている。

メンテナーは、互換の層を作らないと決めた（2026-12-03）。
理由は、移る側のプログラムは、sofel の API の文書を読ませれば AI で書きなおせるため、名前と形の互換に手間をかける必要が無いことである。

この ADR は、互換の層を作らないことを決め、移る側が頼る文書を定める。

## 調査した事項

- [ADR 0015](0015-c-abi.md) の「後回しにしたもの」（`docs/adr/0015-c-abi.md:93-98`）は、互換の層について、写す関数の範囲、可変のオブジェクト（`FT_Face`、`hb_buffer_t`）の写し方、ABI の版の名乗り方を後の ADR で決めるとする。
  `:88` は、互換の ABI を「実装しないこと」とし、「後回しにしたもの」で判断するとする。
- [ADR 0001](0001-project-goal-and-scope.md) の「実装しないこと」（`docs/adr/0001-project-goal-and-scope.md:113`）は、HarfBuzz や FreeType との互換の ABI を挙げる。
- `docs/roadmap.md:81` は、互換の層を「後続の実装と設計」の項として挙げる。
- `docs/api.md:715-730` の「HarfBuzzとFreeTypeから移る」は、sofel の C ABI が互換でないこと、関数の対応、書き方が変わる点を書く。
  `sofel.h` の各関数の説明は、対応する HarfBuzz と FreeType の関数を `HarfBuzz:` と `FreeType:` の行に書くとする（`docs/api.md:721`）。
  この3つの行を各関数に書く決まりは、[ADR 0110](0110-hinted-loads-on-common-face.md) にある（`docs/adr/0110-hinted-loads-on-common-face.md:60`）。
- `sofel.h` で、`Rust:` の行は328、`HarfBuzz:` の行は276、`FreeType:` の行は275ある（`grep -c ' \* Rust:'` などで数えた）。
  たとえば、`sofel_math_*` の説明には `HarfBuzz:` の行が無い（`crates/sofel-capi/include/sofel.h:1191-1262`）。

## 実装すること

- HarfBuzz と FreeType の互換の層（`hb_*` と `FT_*` の名前の関数、`libharfbuzz.so` と `libfreetype.so` の差しかえ）は作らない。
  [ADR 0015](0015-c-abi.md) の「後回しにしたもの」のこの項を、この決定で閉じる。
- 移る側は、`docs/api.md` の「HarfBuzzとFreeTypeから移る」と、`sofel.h` の `HarfBuzz:` と `FreeType:` の行を読んで書きなおす。
  sofel の C の関数を足すときは、この2つを同じ変更で保つ（[ADR 0110](0110-hinted-loads-on-common-face.md)）。
- `sofel.h` で `HarfBuzz:` か `FreeType:` の行の無い関数の説明に、その行を書く。
  対応する関数が無いときは、無いことを書く。
- `docs/roadmap.md` から互換の層の項を消す。これは採択のプルリクエストで行う。

### ADRのステータス

- この ADR を採択するプルリクエストで、この ADR を `accepted-pending` とし、[ADR 0015](0015-c-abi.md) のステータスの行の変更の配列に、`{"part":"後回しにしたもの（HarfBuzzとFreeTypeの互換の層）","by":["docs/adr/0113-no-harfbuzz-freetype-compat-layer.md"]}` を足す。
- 実装のプルリクエストで、上の `sofel.h` を直し、ロードマップの `sofel.h` の対応の行の項を消し、この ADR を `accepted` とする。

## 実装しないこと

- `hb_*` と `FT_*` の名前の関数と構造体。
- 互換の層のための、可変のオブジェクトの写し方と ABI の版の取り決め。
- [ADR 0015](0015-c-abi.md) の「後回しにしたもの」のもう1つの項（言語の束縛の生成のための記述）の判断。

## 不変条件

- I1: `sofel.h` の関数の説明のうち `Rust:` の行を持つものは、どれも `HarfBuzz:` と `FreeType:` の行を持つ。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| いまの `sofel.h` | 検査が失敗する（`HarfBuzz:` の行が `Rust:` の行より52少ない） | I1 |
| 実装の後の `sofel.h` | 検査が通る | I1 |
| `HarfBuzz:` の行を1つ消した写し | 検査が失敗する | I1 |

## 受けいれ条件

- A1: `docs/roadmap.md` に、互換の層の項が無い。採択のプルリクエストで、`rg -n '互換層' docs/roadmap.md` が何も出さないことで確かめる。

## テスト設計

実装のまえに、次のテストを書いて失敗させる。

- I1：`scripts/tests/` に、`sofel.h` の各関数の説明が3つの行を持つかを確かめるテストを置く（名前の先頭に `ADR 0113 I1: ` を置く）。
  いまの `sofel.h` で失敗する。
- A1 は、手で確かめる（上の受けいれ条件の手順）。

## トレードオフ

- 既存の HarfBuzz と FreeType のプログラムは、作りなおさずには sofel に移れない。
  代わりに、可変のオブジェクトを不変の値に写す層と、その ABI の版を保つ手間が無くなる。

## 参考文献

- [ADR 0001](0001-project-goal-and-scope.md)、[ADR 0015](0015-c-abi.md)
- 2026-12-03 のメンテナーの決定
