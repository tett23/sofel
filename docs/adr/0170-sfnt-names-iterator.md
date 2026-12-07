# ADR 0170: FreeType が残す name の記録を一度の走査で返す `Font::sfnt_names` を公開する

Status: accepted-pending

## 文脈

`sofel-font` の公開の関数 `Font::sfnt_names` は、ADR を持たずに足された。
[ADR 0166](0166-decide-truetype-trickiness-once-per-face.md) の実装のコミット `c5f2fd90` が、TrueType の tricky の判定のために足したものである。
しかし、[ADR 0166](0166-decide-truetype-trickiness-once-per-face.md) は判定の置き場所を決めただけで、`sofel-font` の公開の API を足すことを決めていない。
`sofel-font` の名前の問い合わせは [ADR 0016](0016-font-and-vertical-metrics.md) の表が決めており、その表に `sfnt_names` は無い。

この ADR は、`Font::sfnt_names` を [ADR 0016](0016-font-and-vertical-metrics.md) の名前の問い合わせに加えて公開し、C ABI には出さないことを決める。

## 調査した事項

調べたのは main の `201f81d4`（2026-12-08）である。

- `Font::sfnt_names` は `crates/sofel-font/src/names.rs:585` にあり、非公開の `ft_names` をそのまま返す。
  `sfnt_name_count`（`:590`）は `ft_names().count()`、`sfnt_name(index)`（`:595`）は `ft_names().nth(index)` である。
- `ft_names`（`crates/sofel-font/src/names.rs:542`）は、`name` の記録を先頭から読み、長さが0の記録、文字列が記録と言語タグの記録より前か表の外にある記録、形式1の無効な言語タグを指す記録を除く。
  確保はしない。
- そのため、`sfnt_name(index)` は一回の呼び出しで少なくとも `index + 1` 件の記録を読み、全件を `sfnt_name` で読むと記録の数の2乗に比例する回数の読み取りになる。
- FreeType の `tt_face_load_name` は、フェイスを開くときに同じ規則で記録を除いた配列を作り（`src/sfnt/ttload.c:1026-1068`）、`FT_Get_Sfnt_Name` はその配列を番号で引く（`src/base/ftsnames.c:56-58`）。
  FreeType のソースは `testdata.lock` の `37515cf5` である。
- `sofel-font` の `Font` は確保せず、表の位置だけを持つ（[ADR 0010](0010-font-foundation.md)、`docs/adr/0010-font-foundation.md:26`、`:32`）。
  FreeType と同じ配列を `Font` に持つことはできない。
- `sfnt_names` を使うのは、`crates/sofel-outline/src/tt_policy.rs:74` の `ascii_name` だけである。
- `sfnt_names` は、`crates/sofel-capi/unmapped.txt:8` に、C ABI に出さない関数として理由とともに載っている。
- 仕様書は `docs/specifications/fonts.md:71` で、`sfnt_names` が `sfnt_name` と同じ記録を同じ順に一度の走査で返すと書き、[ADR 0166](0166-decide-truetype-trickiness-once-per-face.md) を根拠に挙げている。
- 今のテストのうち、`sfnt_names` の記録を `sfnt_name` の記録と比べるものは、`crates/sofel-outline/src/tt_policy.rs:440` の補助関数 `check` の中の確かめだけである。
  `crates/sofel-font/tests/names.rs:198` の `sfnt_names_keep_what_freetype_keeps` は、`sfnt_name` と `sfnt_name_count` だけを確かめる。

## 実装すること

- `Font::sfnt_names` を、[ADR 0016](0016-font-and-vertical-metrics.md) の名前の問い合わせに加える公開の関数とする。
  返すのは、`sfnt_name` が番号0から `sfnt_name_count() - 1` までで返す記録を、同じ順に並べた反復子である。
  確保せず、`name` の表を一度だけ走査する。
- `sfnt_name` の rustdoc に、一回の呼び出しが記録を先頭から読むこと、全件を読むときは `sfnt_names` を使うことを書く。
- C ABI には `sfnt_names` を出さない。
  C は、今の `sofel_font_sfnt_name_count` と `sofel_font_sfnt_name` で同じ記録を読む。
  `crates/sofel-capi/unmapped.txt` の今の行を残す。
- `sofel-font` のテストに、下の不変条件のテストを足す。
- 仕様書 `docs/specifications/fonts.md:71` の `sfnt_names` の根拠を、この ADR に直す。

## 実装しないこと

- `sfnt_name(index)` を番号で直接引けるようにすること。
  `Font` に除いた後の記録の位置を持つには確保が要り、[ADR 0010](0010-font-foundation.md) の方針に反する。
- 記録を除く規則を変えること。
- C ABI に反復子や一括の取得を足すこと。

## 不変条件

- I1: どのフォントでも、`font.sfnt_names()` が返す記録の列は、`(0..font.sfnt_name_count()).map(|i| font.sfnt_name(i).unwrap())` の列に等しい。
- I2: どのフォントでも、`font.sfnt_names().count()` は `font.sfnt_name_count()` に等しい。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `name` の表の無いフォント | 空の列。数は0 | I1, I2 |
| 記録が0件の `name` | 空の列。数は0 | I1, I2 |
| 記録が1件で、除かれないもの | その1件。数は1 | I1, I2 |
| 記録が1件で、長さが0のもの | 空の列。数は0 | I1, I2 |
| 文字列の終わりが表の終わりにちょうど一致する記録と、1バイトあふれる記録 | 前者だけ。数は1 | I1, I2 |
| 形式1で、言語タグの番号が言語タグの数と等しい記録 | 除かれる | I1, I2 |
| 除かれる記録と残る記録が交互に並ぶ表 | 残る記録だけを元の順に | I1, I2 |

## 受けいれ条件

- A1: `cargo test -p sofel-font` で、I1 と I2 のテストが上の境界の入力のすべてで通る。
- A2: `cargo test -p sofel-font` で、I1 と I2 のテストが `target/testdata` の全フォントで通る。
- A3: `scripts/check-capi.sh` が通る。

## テスト設計

- `crates/sofel-font/tests/names.rs` に、境界の表の入力を手で組んだフォントで確かめる `adr0170_i1_i2_sfnt_names_match_indexed_records_on_hand_built_fonts` を足す（A1）。
  フォントは、同じファイルの `font_with` と、`crates/sofel-read/tests/support/build.rs` の `name` で組む。
- 同じファイルに、`target/testdata` の全フォントの全フェイスで確かめる `adr0170_i1_i2_sfnt_names_match_indexed_records_on_test_fonts` を足す（A2）。
  テストデータの場所は、`crates/sofel-outline/src/tt_policy.rs:685` と同じく `SOFEL_TESTDATA` か `target/testdata` とする。
- A3 は CI の今のジョブで確かめる。

## トレードオフ

- 公開の API が一つ増え、[ADR 0016](0016-font-and-vertical-metrics.md) の表の外の関数を利用者が使えるようになる。
  代わりに、全件を読む利用者は、記録の数の2乗に比例する読み取りを避けられる。
- `sfnt_name(index)` の費用は、FreeType の `FT_Get_Sfnt_Name` と違って記録の数に比例したまま残る。

## 参考文献

- FreeType `src/sfnt/ttload.c`（`tt_face_load_name`）、`src/base/ftsnames.c`（`FT_Get_Sfnt_Name`）（`37515cf5`）
- [ADR 0010](0010-font-foundation.md)、[ADR 0016](0016-font-and-vertical-metrics.md)、[ADR 0166](0166-decide-truetype-trickiness-once-per-face.md)
