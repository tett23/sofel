# ADR 0110: 共通フェイスの C ABI でヒンティングつきのロードを受け付ける（[ADR 0100](0100-common-face-api.md)と[ADR 0086](0086-hinting-module-properties.md)の修正）

Status: accepted-pending

## 文脈

[ADR 0086](0086-hinting-module-properties.md) は、ヒンタの設定をロードの指定として受けとり、`sofel-capi` からも同じ設定を指定できるようにすると決めた（`docs/adr/0086-hinting-module-properties.md:57`）。
sfnt のフォント（`sofel_font_t`）では、これは実装済みである。
Type1、CID、素の CFF のネイティブヒンティングと、旧形式の自動ヒンティングは、Rust では実装済みだが、C からは呼べない（PR #382、#413、#415）。
C で旧形式を開くハンドルは、共通フェイスの `sofel_face_t` だけだからである。

一方、[ADR 0100](0100-common-face-api.md) は、共通フェイスの API にヒンティングの設定の指定を含めないと決めた（`docs/adr/0100-common-face-api.md:145`）。
また、[ADR 0015](0015-c-abi.md) は、C の関数の名前と形を ADR に書くことを求める。
そのため、[ADR 0086](0086-hinting-module-properties.md) の残りは、どの ADR にも従えないまま止まっている。

この ADR は、`sofel_face_t` でヒンティングつきのロードを受け付けることと、その C の関数の名前と形を決める。

## 調査した事項

- `sofel.h` の sfnt のヒンティングつきのロードは、次の2つである。
  - `sofel_outline_load_with_hint_properties(font, location, glyph, ppem, mode, target, properties, scratch, cbox, overlap, advance)`
  - `sofel_outline_load_auto_hinted_with_properties(font, location, glyph, ppem, target, cache, properties, scratch, cbox, overlap, advance)`
  - 自動ヒンタの作業領域は `sofel_autohint_cache_t` で、`sofel_autohint_cache_create` と `sofel_autohint_cache_create_with_properties` で作り（`sofel.h:1919`、`:1924`）、`sofel_autohint_cache_destroy`（`:1967`）で壊す。作業領域の作成は、誤りで NULL を返し、誤りの番号の出力の引数を持たない（`:1919-1947`）。作業領域は「同じフォントと位置でだけ使う」と呼び出し側に任せ、違う組を検出しない（`:1907-1912`）。
  - `properties` が NULL なら FreeType の既定の値を使う。
- `sofel_face_t` の輪郭の関数は、ヒンティングの無い `sofel_face_outline_draw(face, glyph, ppem, scratch, ペンの5つ, user, cbox, overlap)` だけである（`sofel.h:4444`）。
- 旧形式のヒンティングの Rust の関数は、次のとおりである。
  - Type1：`sofel_outline::draw_type1_native_with_properties(face, glyph, scale, target, properties, pen)`（`crates/sofel-outline/src/type1.rs:14-21`）。CID は `draw_cid_native_with_properties`（`type1_cid.rs:13-20`）。どちらも、輪郭をペンに描く。
  - 素の CFF と CEF：`load_bare_cff_hinted(face, glyph, ppem, properties, scratch)`（`crates/sofel-outline/src/lib.rs:474-480`）。target を持たない。PR #413 は、素の CFF の結果を FreeType の5つのターゲットすべてと照合し、どのターゲットでも一致した（実装の報告）。
  - 自動ヒンタ：`load_face_auto_hinted` と `AutoHintCache::for_face`。sfnt のフェイスも受け付ける（`crates/sofel-outline/src/lib.rs:527-530`、`autofit/mod.rs:318-323`）。
- これらは、`crates/sofel-capi/unmapped.txt` に、C から呼べない理由とともに載っている（`:111`、`:287-290`）。

## 実装すること

### [ADR 0100](0100-common-face-api.md) の修正

- [ADR 0100](0100-common-face-api.md) の `:145` の「ヒンティング設定の指定はこの API に含めない」を、「ヒンティングつきのロードは、[ADR 0110](0110-hinted-loads-on-common-face.md) が決める関数で受け付ける。変化座標の指定は含めない」と読みかえる。

### C の関数

sfnt の関数と同じ並びにし、位置（`location`）は持たない。旧形式は、共通フェイスでは既定の位置だけを扱うためである（[ADR 0100](0100-common-face-api.md) の `:145`）。

- `int32_t sofel_face_outline_load_native(const sofel_face_t *face, uint32_t glyph, uint16_t ppem, uint32_t target, const sofel_hint_properties_t *properties, sofel_outline_scratch_t *scratch, int32_t cbox[4], uint32_t *overlap, int32_t *advance)`
  - Type1 と CID は、`draw_type1_native_with_properties` と `draw_cid_native_with_properties` で描いた輪郭を `scratch` に入れる。
  - 素の CFF と CEF は、`load_bare_cff_hinted` で読む。`target` は値の範囲だけを確かめ、結果には使わない（FreeType の結果がターゲットによらないため）。
  - そのほかのフェイス（sfnt、Type42、PFR、ビットマップだけのもの）は、`SOFEL_ERROR_UNSUPPORTED` を返す。sfnt は `sofel_font_t` の関数で読む。
- `sofel_autohint_cache_t *sofel_face_autohint_cache_create(const sofel_face_t *face, const sofel_hint_properties_t *properties)`
  - 共通フェイスの自動ヒンタの作業領域を作る（`AutoHintCache::for_face`）。sfnt の `sofel_autohint_cache_create_with_properties` に倣い、誤りでは NULL を返す。`sofel_autohint_cache_destroy` で壊す。
  - 対象でないフェイス（sfnt、ビットマップだけのもの）と、FreeType が拒む設定では、NULL を返す。
- `int32_t sofel_face_outline_load_auto_hinted(const sofel_face_t *face, uint32_t glyph, uint16_t ppem, uint32_t target, sofel_autohint_cache_t *cache, const sofel_hint_properties_t *properties, sofel_outline_scratch_t *scratch, int32_t cbox[4], uint32_t *overlap, int32_t *advance)`
  - Type1、CID、Type42、PFR、素の CFF と CEF を、`load_face_auto_hinted` で読む。
  - 対象でないフェイス（sfnt、ビットマップだけのもの）は、`SOFEL_ERROR_UNSUPPORTED` を返す。
  - `cache` は、同じ `face` から `sofel_face_autohint_cache_create` で作ったものを使う。sfnt と同じく、違う組は呼び出し側の責任とし、検出しない。
  - `properties` は、作業領域の作成とロードの両方で受けとる。sfnt の関数と同じく、作業領域の `fallback-script` と違う設定でロードすると、書記体系の割当てを作りなおす。
- どの関数も、`properties` が NULL なら FreeType の既定の値を使う。FreeType が `Invalid_Argument` で拒む設定では、ロードの関数はロードをせずに `SOFEL_ERROR_INVALID_ARGUMENT` を返す（[ADR 0086](0086-hinting-module-properties.md)）。
- 読んだ輪郭は `scratch` に入り、`sofel_outline_decompose` でペンに渡す（sfnt の関数と同じ）。
- `unmapped.txt` から、上の Rust の関数の行を外す。

### 文書

- `sofel.h` の各関数の説明に、`Rust:`、`HarfBuzz:`、`FreeType:` の行を書く。
- `docs/specifications.md` の C ABI と共通フェイスの節、`docs/api.md` の共通フェイスの節、`docs/roadmap.md` の [ADR 0086](0086-hinting-module-properties.md) の項を直す。

### ADRのステータス

- この ADR を採択するプルリクエストで、この ADR を `accepted-pending` とし、[ADR 0100](0100-common-face-api.md) のステータスの行の変更の配列に、`{"part":"共通フェイスのヒンティング（:145）","by":["docs/adr/0110-hinted-loads-on-common-face.md"]}` を足す。
- この ADR の実装のプルリクエストで、この ADR を `accepted` とし、[ADR 0086](0086-hinting-module-properties.md) を `superseded [{"part":"sofel-capi からの指定（共通フェイス）","by":["docs/adr/0110-hinted-loads-on-common-face.md"],"kind":"supplement"}]` に改める（[ADR 0086](0086-hinting-module-properties.md) の実装も、これで終わる）。

## 実装しないこと

- 共通フェイスでの、変化座標（Multiple Masters の座標を含む）の指定。
- sfnt のフェイスを `sofel_face_t` でヒンティングすること。
- 作業領域とフェイスの組の検出。

## 不変条件

- I1: Type1、CID、素の CFF、CEF の各グリフと設定で、`sofel_face_outline_load_native` の輪郭、`cbox`、`advance` は、Rust の `draw_type1_native_with_properties`、`draw_cid_native_with_properties`、`load_bare_cff_hinted` の結果と等しい。
- I2: Type1、CID、Type42、PFR、素の CFF、CEF の各グリフと設定で、`sofel_face_outline_load_auto_hinted` の結果は、Rust の `load_face_auto_hinted` の結果と等しい。
- I3: 対象でないフェイスを渡すと、ロードの2つの関数は `SOFEL_ERROR_UNSUPPORTED` を返して出力を書かず、`sofel_face_autohint_cache_create` は NULL を返す。
- I4: FreeType が拒む設定を渡すと、ロードの2つの関数は `SOFEL_ERROR_INVALID_ARGUMENT` を返して出力を書かず、`sofel_face_autohint_cache_create` は NULL を返す。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| cmr10.pfb（Type1）の各グリフ、ppem 6〜24、既定の設定 | Rust と同じ輪郭 | I1, I2 |
| CID、素の CFF、CEF の合成フォントの各グリフ | Rust と同じ輪郭 | I1, I2 |
| Type42、PFR の合成フォントの各グリフ（自動ヒンタ） | Rust と同じ輪郭 | I2 |
| `properties` に NULL | 既定の値と同じ結果 | I1, I2 |
| PFR のフェイスを `_native` に渡す | `SOFEL_ERROR_UNSUPPORTED` | I3 |
| sfnt のフェイスを `_auto_hinted` と `cache_create` に渡す | `SOFEL_ERROR_UNSUPPORTED` と NULL | I3 |
| 範囲の外の `darkening-parameters` | ロードは `SOFEL_ERROR_INVALID_ARGUMENT`、`cache_create` は NULL | I4 |

## 受けいれ条件

- A1: [ADR 0086](0086-hinting-module-properties.md) の `:57` の「`sofel-capi` から同じ設定を指定できる」が、Type1、CID、素の CFF のネイティブヒンティングと、旧形式の自動ヒンティングで成り立つ。下のテストで確かめる。

## テスト設計

実装のまえに、次のテストを書いて失敗させる。テストの名前は `adr0110_i<n>_...` と `adr0110_a1_...` の形とする。

- I1、I2、A1：`crates/sofel-capi/tests/` で、C ABI を呼んだ結果を Rust の関数の結果と比べる。Rust の関数は、PR #413 と #415 の照合で FreeType と一致している。
- I3、I4：C ABI のテスト（`crates/sofel-capi/tests/c/`）で確かめる。

## トレードオフ

- C の関数が3つ増え、sfnt と旧形式で、ヒンティングの関数が分かれる。代わりに、`sofel_font_t` を旧形式を持つ型に変えずに済む（[ADR 0100](0100-common-face-api.md) の `:143`）。
- 作業領域とフェイスの組は、sfnt と同じく呼び出し側が守る。代わりに、作業領域にフェイスを見分ける値を持たせずに済む。

## 参考文献

- [ADR 0015](0015-c-abi.md)、[ADR 0064](0064-freetype-hinting-and-render-modes.md)、[ADR 0086](0086-hinting-module-properties.md)、[ADR 0100](0100-common-face-api.md)
- PR #382、#413、#415（2026-12-02〜03）
