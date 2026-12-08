# ADR 0172: スクリプトの設定の違う自動ヒンティングの読み込みで、作ったキャッシュを使い回す

Status: superseded [{"part":"不変条件 I2","by":["docs/adr/0174-correct-adr0172-i2-and-adr0173-i4.md"],"kind":"replace"},{"part":"不変条件 I6","by":["docs/adr/0174-correct-adr0172-i2-and-adr0173-i4.md"],"kind":"replace"}]

## 文脈

自動ヒンタは、グリフごとのスタイルと、スタイルごとのメトリクスを、呼び出し側が持つ `AutoHintCache` に入れて、グリフをまたいで使い回す。
この ADR では、グリフごとのスタイルを求めることを「スタイルの割り当て」と呼ぶ（コードでは `glyph_styles` を作る `compute_style_coverage`）。
また、読み込みごとに渡すモジュールの設定 `HintProperties`（[ADR 0086](0086-hinting-module-properties.md)）を、単に「設定」と呼ぶ。
設定のうち `fallback_script` と `default_script` を「スクリプトの設定」と呼ぶ。
スクリプトの設定から求めたスタイルを、コードの名前のとおり `fallback_style` と `default_style` と書く。

しかし、スクリプトの設定が渡したキャッシュと違う読み込みでは、キャッシュを使い回さない。
そのときは、呼ぶたびに使い捨てのキャッシュを作り、スタイルの割り当てとメトリクスを作り直す。
同じ設定で多くのグリフを読む呼び出し側は、グリフごとにこの費用を払う。
加えて、設定つきのキャッシュを作る `AutoHintCache::new_with_properties` は、スタイルの割り当てを二度行う。

この ADR は、渡したキャッシュの中に、スクリプトの設定を変えたキャッシュを1つだけ持ち、同じスクリプトの設定の読み込みで使い回すことを決める。
渡したキャッシュ自身の中身は変えない。
キャッシュを受け取らない `load_with_hint` の自動ヒンティングは、使い回せる値を持たないので、費用を文書に書き、キャッシュを持つ関数へ案内する。

## 調査した事項

調べたのは main の `201f81d4`（2026-12-08）である。

- `Outlines::load_auto_hinted_with_properties`（`crates/sofel-outline/src/lib.rs:912`）は、スクリプトの設定から求めたスタイルが渡したキャッシュと違うと、渡したキャッシュを使わない。
  - シェーピングのデータを持つキャッシュでは、`fallback_style` と `default_style` のどちらかが違うと、`with_script_styles`（`:939`、`crates/sofel-outline/src/autofit/mod.rs:412-432`）で、キャッシュ全体を複製した使い捨てのキャッシュを作る。
  - 持たないキャッシュでは、`fallback_style` が違うと、`AutoHintCache::new_with_properties`（`lib.rs:951`）で使い捨てのキャッシュを作る。
  - どちらも、呼ぶたびに作り、呼び終えると捨てる。
- 共通のフェイス（[ADR 0100](0100-common-face-api.md)）の `load_face_auto_hinted` は、sfnt では上の関数を呼ぶ（`lib.rs:532-535`）。
  sfnt でないフェイスでは、`fallback_style` が違うと、`AutoHintCache::for_face` で使い捨てのキャッシュを毎回作る（`lib.rs:536-548`）。
  C の `sofel_face_outline_load_auto_hinted` もこの経路を通る（[ADR 0110](0110-hinted-loads-on-common-face.md)）。
- `AutoHintCache::new_with_properties`（`mod.rs:326`）は、`AutoHintCache::new` を呼んで既定の `fallback_style` でスタイルの割り当てを求めた後（`:337`、`:311`）、設定の `fallback_style` でもう一度求める（`:338-339`）。
- `Outlines::load_with_hint_properties`（`lib.rs:798`）は、`HintMode::Auto` のとき、呼ぶたびに `AutoHintCache::new(self)` を作る（`:868`）。
  そのため、呼ぶたびに cmap の全体からスタイルの割り当てを求め（`mod.rs:311`）、読むグリフのスタイルのメトリクスを作る（`mod.rs:814-845` の `style_metrics`）。
  C ABI の `sofel_outline_load_with_hint` と `sofel_outline_load_with_hint_properties` は、`mode` が `SOFEL_HINT_MODE_AUTO` のときこの経路を通る（`crates/sofel-capi/src/lib.rs:3011`、`:3047`、`:3064`）。
  公開のヘッダーの説明（`crates/sofel-capi/include/sofel.h:2003-2008`）は、この費用を書いていない。
- FreeType は、最初の読み込みで `af_face_globals_new` を呼び、結果をフェイスの `autohint.data` に持ち、以後の読み込みで使う（`src/autofit/afloader.c:51-59`、`37515cf5`）。
- [ADR 0003](0003-crate-layers.md) は、ライブラリの値を不変とし、内部可変性を使わず、キャッシュは呼び出し側が持つ明示的な値とすると決めている（`docs/adr/0003-crate-layers.md:75-76`）。
  そのため、キャッシュを受け取らない `load_with_hint` は、作ったキャッシュを次の呼び出しへ残せない。
- [ADR 0086](0086-hinting-module-properties.md) の I3 は、二つのロードで設定が違っても互いの結果に影響しない、つまり設定はロードの呼び出しの外に残らないと決めている（`docs/adr/0086-hinting-module-properties.md:73`）。
  [ADR 0167](0167-reuse-autohint-face-data-and-work-area.md) の I1 は、同じキャッシュを持ち回して読んだ結果が、毎回新しいキャッシュで読んだ結果に等しいと決めている（`docs/adr/0167-reuse-autohint-face-data-and-work-area.md:49`）。
  渡したキャッシュ自身をスクリプトの設定に合わせて書き換えると、後で設定を省いて読んだときに前の設定が効き、二つの不変条件が崩れる。

## 実装すること

- `AutoHintCache` に、スクリプトの設定を変えたキャッシュを入れる枠を1つ持たせる。
  枠の鍵は `fallback_style` と `default_style` の組とする。
  枠の中のキャッシュは、変更の前に使い捨てで作っていたキャッシュと同じ手順で作る。
- `load_auto_hinted_with_properties` と `load_face_auto_hinted` は、スクリプトの設定から求めたスタイルが渡したキャッシュと違うとき、次のように読む。
  - 枠の鍵が同じなら、枠の中のキャッシュで読む。
  - 違うか、枠が空なら、枠の中身を作り直してから、それで読む。
  - 渡したキャッシュ自身のスタイル、メトリクス、拡大縮小したメトリクスは変えない。
- スクリプトの設定が渡したキャッシュと同じときは、今と同じく、渡したキャッシュで読む。
- 枠を作り直すのに失敗したとき（`with_script_styles` が `None` を返すとき、`for_face` が誤りを返すときなど）は、今と同じ誤りを返し、枠の中身を変えない。
- `AutoHintCache::new_with_properties` は、スタイルの割り当てを一度だけ行う。
- `load_with_hint` と `load_with_hint_properties` の rustdoc に、`HintMode::Auto` では呼ぶたびにスタイルの割り当てとメトリクスを作ることと、続けて読むときは `AutoHintCache` と `load_auto_hinted` を使うことを書く。
  公開のヘッダーの `sofel_outline_load_with_hint` と `sofel_outline_load_with_hint_properties` の説明にも同じことを書き、`sofel_autohint_cache_create` と `sofel_outline_load_auto_hinted` を案内する。
- `load_auto_hinted_with_properties` の rustdoc と、C の `sofel_outline_load_auto_hinted_with_properties` の説明に、スクリプトの設定の違う読み込みのためのキャッシュを1つ中に持つことを書く。
- 仕様書 `docs/specifications/rendering.md` の自動ヒンタの項目（`AutoHintCache::new` の項と、`HintProperties` を `load_auto_hinted_with_properties` に渡す項）に、上の振る舞いを書く。

## 実装しないこと

- 渡したキャッシュ自身を、スクリプトの設定に合わせて書き換えること。
  [ADR 0086](0086-hinting-module-properties.md) の I3 と [ADR 0167](0167-reuse-autohint-face-data-and-work-area.md) の I1 に反する。
- スクリプトの設定ごとに2つ以上の枠を持つこと。
  スクリプトの設定を3つ以上交互に使う呼び出し側は、設定ごとにキャッシュを持つ。
- `load_with_hint` の自動ヒンティングで、呼び出しをまたいでキャッシュを残すこと。
  内部可変性が要り、[ADR 0003](0003-crate-layers.md) に反する。
- 自動ヒンタの結果を変えること。

## 不変条件

- I1: 一つのキャッシュで、どの設定の列で `load_auto_hinted_with_properties` と `load_auto_hinted` を呼んでも、各呼び出しの輪郭、cbox、送り幅、誤りは、変更の前の手順で同じ呼び出しを、新しく作ったキャッシュで行った結果に等しい。
- I2: どの設定の列で読んだ後も、渡したキャッシュの `glyph_style` は、すべてのグリフで、同じキャッシュで同じグリフの列を設定を省いて読んだ後の `glyph_style` に等しい。
- I3: `AutoHintCache::new_with_properties` が返すキャッシュの `glyph_style` は、すべてのグリフで、変更の前の手順で作ったキャッシュの `glyph_style` に等しい。
- I4: 一つのキャッシュで、同じスクリプトの設定の `load_auto_hinted_with_properties` を続けて呼ぶと、二回目からはスタイルの割り当てを作り直さず、一度作ったスタイルのメトリクスを作り直さない。
- I5: 枠を作り直すのに失敗した呼び出しは誤りを返し、その後の呼び出しの結果は、失敗した呼び出しが無かったときの結果に等しい。
- I6: 共通のフェイスの `load_face_auto_hinted` でも、I1、I2、I4、I5 が成り立つ。

境界の入力は次のとおりである。
表の P0 はキャッシュを作ったときのスクリプトの設定、P1 と P2 はそれと違うスクリプトの設定とする。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| P0 だけ | 枠を作らない | I1, I4 |
| P1 を一回 | 枠を作り、新しいキャッシュと同じ結果 | I1, I2 |
| P1 を10回続ける | 枠を作るのは一回だけ | I1, I4 |
| P0、P1、P0 | 3回目は渡したキャッシュで読み、新しいキャッシュと同じ結果 | I1, I2 |
| P1、設定を省いた `load_auto_hinted`、P1 | 2回目は P0 の結果。3回目は枠を作り直さない | I1, I2, I4 |
| P1、P2、P1 | 毎回枠を作り直し、どの回も新しいキャッシュと同じ結果 | I1, I2 |
| シェーピングのデータを持つキャッシュで、P0 と違う `default_script` | 新しいキャッシュと同じ結果 | I1, I2 |
| 枠を作れない `default_script`、続けて P1 | 1回目は誤り。2回目は失敗が無かったときと同じ結果 | I5 |
| `new_with_properties` に `fallback_script` を指定 | 今と同じスタイルの割り当て | I3 |
| sfnt でない共通のフェイスで P1 を10回続ける | 枠を作るのは一回だけ | I6 |

## 受けいれ条件

- A1: `sofel-conformance` の自動ヒンタと設定の FreeType との突き合わせが、すべて今と同じく通る。
- A2: 上の不変条件のテストが `cargo test -p sofel-outline` で通る。
- A3: `scripts/check-capi.sh` が通る。

## テスト設計

- 参照の手順は、変更の前の `load_auto_hinted_with_properties` が使い捨てのキャッシュを作る手順（`with_script_styles`、`new_with_properties`、`for_face`）を、読み込みごとに新しく作ったキャッシュに当てはめたものとする。
  変更の後も、使い捨てのキャッシュを作る関数は残るので、テストはそれを直接呼ぶ。
- `crates/sofel-outline/src/autofit/tests.rs` に、境界の表の設定の列で読んだ結果と `glyph_style` を、参照の手順の結果と比べる `adr0172_i1_i2_property_loads_match_fresh_caches` を足す。
  フォントは、`target/testdata` のラテンのフォント（Roboto-Regular）と、CJK のフォントを使い、シェーピングのデータを持つキャッシュと持たないキャッシュの両方で確かめる。
- 同じファイルに、`new_with_properties` のスタイルの割り当てを参照の手順と比べる `adr0172_i3_new_with_properties_matches_reference` を足す。
- I4 は、テストのビルドでだけ、スタイルの割り当てとメトリクスを作った回数を数え、`adr0172_i4_same_properties_rebuild_once` で確かめる。
  回数は、`#[cfg(test)]` の中だけに置く `std::thread_local!` の `Cell` で数える。
  これは、テストのビルドにだけある値で、ライブラリの値ではないので、[ADR 0003](0003-crate-layers.md) の内部可変性の決まりの外とする。
  スレッドごとに数えるので、並列に走るほかのテストの回数は混ざらない。
- I5 は、`adr0172_i5_failed_rebuild_leaves_cache_usable` で確かめる。
- I6 は、`target/testdata` の Type 1 のフォントで、`adr0172_i6_face_loads_reuse_the_slot` で確かめる。
- A1 と A3 は、CI の今のジョブで確かめる。

## トレードオフ

- `AutoHintCache` が、スクリプトの設定を変えたキャッシュの分のメモリを、渡したキャッシュと別に持つ。
  スクリプトの設定を変えない呼び出し側には、空の枠の分しか増えない。
- スクリプトの設定を3つ以上交互に使う呼び出し側は、今と同じく毎回作り直す。
- `load_with_hint` の自動ヒンティングは、今と同じ費用のままである。

## 参考文献

- FreeType `src/autofit/afloader.c`（`af_loader_reset`）、`src/autofit/afglobal.c`（`af_face_globals_new`）（`37515cf5`）
- [ADR 0003](0003-crate-layers.md)、[ADR 0085](0085-autofit-harfbuzz-configuration.md)、[ADR 0086](0086-hinting-module-properties.md)、[ADR 0100](0100-common-face-api.md)、[ADR 0110](0110-hinted-loads-on-common-face.md)、[ADR 0167](0167-reuse-autohint-face-data-and-work-area.md)
