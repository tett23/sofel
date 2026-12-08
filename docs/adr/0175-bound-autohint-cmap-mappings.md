# ADR 0175: 自動ヒンタのスタイルの割り当てで、cmap を FreeType と同じくスクリプトの範囲ごとに引く

Status: accepted-pending

## 文脈

以下、自動ヒンタの各スクリプトの `ranges` と `nonbase_ranges`（`crates/sofel-outline/src/autofit/tables.rs`）の各要素を「スクリプトの範囲」と呼ぶ。

2026-12-08 のセキュリティの監査（[docs/audits/2026-12-08-security-audit.md](../audits/2026-12-08-security-audit.md) の指摘 1）は、自動ヒンタのキャッシュを作るときに、cmap のすべての対応を上限なしで集めることを見つけた。
cmap の format 12 の一つのグループは、最大で 2^32 個の文字を表せる。
そのため、1 KB のフォントで 4 GiB の確保に進み、プロセスが abort する。
確保が小さく済むフォントでも、対応の無い文字を一つずつ調べるので、数十秒かかる。

この ADR は、自動ヒンタのスタイルの割り当てで、FreeType と同じく、スクリプトの範囲ごとに cmap を引くことを決める。
加えて、format 8、12、13 の反復で、FreeType と同じくグループの残りを飛ばし、壊れた subtable を FreeType と同じく使わない。

## 調査した事項

調べたのは、ブランチ `codex/research-font-attacks`（`8341aa08`）のコードと、FreeType 37515cf5（`testdata.lock` の版）である。
このブランチのクレートは、main の `e078adc8` とテストのファイルだけが違う。

### sofel の今の作り

- `unicode_mappings` は、sfnt では `cmap.mappings().collect()` で、cmap のすべての対応を `Vec` に集める（`crates/sofel-outline/src/autofit/mod.rs:711-716`）。
- `compute_style_coverage` は、その `Vec` から、グリフ番号が0でなくグリフの数より小さい対応だけの `Vec` をもう一つ作る（`:841-848`）。
  各スクリプトの範囲 `[first, last]` の対応は、二分探索と `take_while` で取り出す（`:851-862`）。
  使うのは、スクリプトの範囲の中の対応だけである。
  ほかに、数字の U+0030 から U+0039 の10文字を `char_index` で引く（`:885-890`）。
- スクリプトの範囲は363個（`ranges` が188個で129,573文字、`nonbase_ranges` が175個で5,256文字）で、大きさの和は134,829文字、最大の `last` は U+33479 である（`tables.rs` を集計）。
- `Mappings::next` は、範囲の文字を一つずつ `glyph()` に通して返す（`crates/sofel-read/src/cmap/mod.rs:268-285`）。
  数にも U+10FFFF にも上限が無く、グリフの数以上の番号もそのまま返す（`:198-200`）。
  format 12 は、グリフ番号の計算があふれた文字を飛ばす（`formats.rs:528-537`）。
  format 8 は一文字ずつ引く（`formats.rs:420-424`）。
  グリフ番号0は `None` として、次の文字に進む（`mod.rs:198-199`）。
- `Subtable::mappings` と `mappings_from` は公開の API で（`mod.rs:226`、`:236`）、`sofel-conformance` の `dump.rs:416` と `:445` も使う。
- `unicode_subtable` は subtable を検証しない（`autofit/mod.rs:621-643`）。
  一方、`sofel-font` の `ft_slot.rs:350` は、`sofel_read::cmap::validate_subtable`（`crates/sofel-read/src/cmap/check.rs:117`）で誤りの出る subtable を落とす。
- `Mappings` を使うほかの箇所に、FreeType の cmap の class の `char_next` にあたる `Lookup::char_next` がある（`crates/sofel-font/src/ft_slot.rs:780-784`、`mappings_from(from).next()`）。
  FreeType の `FT_Get_Next_Char` にあたるのは `ft_charmap_next` で（`ft_slot.rs:625-646`）、グリフの数以上の番号の間、`char_next` を繰り返す。
  どちらも次の対応まで一文字ずつ進むので、同じ時間の問題を持つ。

### FreeType 37515cf5

- `af_face_globals_compute_style_coverage` は、スクリプトの範囲ごとに `FT_Get_Char_Index(first)` を引き、続けて `FT_Get_Next_Char` を回す（`src/autofit/afglobal.c:179-226`）。
  グリフ番号が0になるか、文字が範囲の `last` を超えると抜け、グリフの数以上の番号は飛ばす。
  cmap の全体は集めない。
- `FT_Get_Next_Char` は、グリフの数以上の番号の間、`char_next` を繰り返す（`src/base/ftobjs.c:4013-4040`）。
- format 12 の `tt_cmap12_next` は、グリフ番号の計算があふれたグループと、グリフの数以上の番号に達したグループの残りを、丸ごと飛ばす（`src/sfnt/ttcmap.c:2344-2392`）。
  format 8 の `tt_cmap8_char_next` も、同じ規則でグループの残りを飛ばす（`ttcmap.c:1937-1990`）。
  format 13 の `tt_cmap13_next` は、グリフ番号が0のグループと、グリフの数以上のグループを丸ごと飛ばす（`ttcmap.c:2683-2717`）。
- format 12 の検証は、`start > end` と、グループが昇順でないことを誤りにする（`ttcmap.c:2281-2337`）。
  読み込みの検証の水準は `FT_VALIDATE_DEFAULT` で（`:4409-4410`）、グリフ番号の検査はそれより厳しい水準でだけ行う。
  U+10FFFF の検査は無い。
- 自動ヒンタが読む文字は、スクリプトの範囲と数字の10文字で決まる。

### 確かめ

2026-12-08 に、監査が使った HarfBuzz の fuzzing のフォント四つ（`target/testdata/harfbuzz/test/fuzzing/fonts/` の下）で、sofel の `AutoHintCache::new` と FreeType（`tools/ft-dump --auto-styles` と `--auto-hint 8 12 light`）を比べた。
sofel は、確保の上限を 2 GiB にしたアロケータを付けた、release のビルドで動かした。

| フォント | cmap の特徴 | sofel | FreeType |
| --- | --- | --- | --- |
| `375d6ae3…`（1 KB） | format 12 の一つのグループが 0x2000000 から 0x61000000、グリフの数は61 | 2 GiB の確保に失敗して abort（3.7 秒） | 0.02 秒以内 |
| `1746cad6…` | format 12 の544のグループが昇順でない | 2 GiB の確保に失敗して abort（6.2 秒） | 検証で subtable を落とし、3/1 の format 4 を使う。0.02 秒以内 |
| `b9e2aaa0…` | グループが重なる | 3.37 秒 | フェイスを開けない（error 8、`Invalid_Table`） |
| `clusterfuzz-testcase-minimized-hb-raster-fuzzer-6344015149858816` | format 12 の20のグループのうち3つが `start > end` で、昇順でない。グループ 0xf0d00 から 0xfff0f2ff は169文字目（U+F0DA8）でグリフ番号があふれる | 49.2 秒。スタイルは FreeType と一致 | 検証で subtable を落とし、format 4 を使う。0.02 秒以内 |

`clusterfuzz…` の cmap は、全体を回しても対応は327件だけで、時間のほとんどは、グリフ番号のあふれた文字を一つずつ調べることに使っていた。
cmap の特徴は、`python3 -I` で cmap を読んで確かめた。
sofel の計測のハーネスはリポジトリの外の使い捨てのもので、A3 では同じ計測を実装のプルリクエストで行う。

### ADR

- [ADR 0064](0064-freetype-hinting-and-render-modes.md)、[ADR 0085](0085-autofit-harfbuzz-configuration.md)、[ADR 0167](0167-reuse-autohint-face-data-and-work-area.md) は、自動ヒンタのスタイルの割り当てを cmap から FreeType と同じに求めることを決めた。
  cmap の読み方の上限を決めた ADR は無い。
- [ADR 0104](0104-upstream-api-features-without-counterpart.md) の I2 は、C の `sofel_font_ft_charmap_next` の列が FreeType の `FT_Get_Next_Char` の列と等しいことを決めている（形式14の扱いは [ADR 0108](0108-implementation-readings-of-0102-0104-0107.md) が置き換えた）。
  `sofel_font_ft_charmap_next` は Rust の `ft_charmap_next` を使う。
  この ADR の I5 は、`mappings_in` に変えた後もその列が変わらないことを確かめ、I6 は一回の呼び出しで調べる文字の数を抑える。

## 実装すること

- スタイルの割り当ては、`cmap` のすべての対応を集めず、スクリプトの範囲ごとに、範囲の中の対応だけを引く。
  - `sofel-read` の `Subtable` に、公開の関数 `mappings_in(first, last, num_glyphs)` を足す。
    これは `[first, last]` の中で、グリフ番号が0でなくグリフの数より小さい対応を、文字の昇順に返し、`last` を超えたら止まる反復子を返す。
  - 範囲の外の文字は読まない。
- 新しい反復子は、FreeType と同じく、次の場合にグループの残りかグループを飛ばす。
  - format 8 と 12 は、`tt_cmap8_char_next` と `tt_cmap12_next` と同じく、グリフ番号の計算があふれたグループと、グリフの数以上の番号に達したグループの残りを飛ばす。
  - format 13 は、`tt_cmap13_next` と同じく、グリフ番号が0のグループと、グリフの数以上のグループを飛ばす。
- 今の `mappings` と `mappings_from` は、形も振る舞いも変えない。
- `sofel-font` の `Lookup::char_next` と `ft_charmap_next` は、`mappings_in` で次の対応を探す。
- 自動ヒンタの `unicode_subtable` は、`ft_slot.rs:350` と同じく `validate_subtable` で誤りの出る subtable を候補から除いてから、今の順で選ぶ。
  候補が残らなければ、Unicode の文字対応が無いものとして扱う。
- 仕様書 `docs/specifications/rendering.md` の自動ヒンタの箇条（`:10`）に、cmap の引き方と検証を書く。

## 実装しないこと

- 対応の数や文字の値（U+10FFFF など）に、FreeType に無い上限を置くこと。
  スクリプトの範囲が最大 U+33479 で止まるので、置かなくても読む量は抑えられる。
- `sofel-conformance` の比べるための出力（`crates/sofel-conformance/src/dump.rs:416`、`:445`）で、cmap の全体を集めることを変えること。
  これは信頼できる手元のフォントにだけ使う。
- 自動ヒンタの結果を変えること（下の I3 のとおり、FreeType が開くフォントでは変えない）。

## 不変条件

以下、「文字を引く回数」は、スタイルの割り当ての中で cmap の subtable が一つの文字の対応を調べる回数（`mappings_in` の反復子が中で調べる文字と、`char_index` の和）を指す。

- I1: どの cmap でも、スタイルの割り当てで文字を引く回数は、134,829 + 363 + 10 = 135,202 以下である（スクリプトの範囲の大きさの和、範囲の数、数字の10文字）。
- I2: どの cmap でも、スタイルの割り当てが作る `Vec` の長さの和は、フォントのグリフの数に 135,202 を足した値以下である。
- I3: FreeType が `--auto-styles` で開くフォントでは、各グリフのスタイルは FreeType と一致する。
- I4: `mappings_in` の反復子は、format 8 と 12 ではグリフ番号があふれたグループかグリフの数以上の番号に達したグループの残りを、format 13 ではグリフ番号が0のグループかグリフの数以上のグループを返さない。
- I5: `ft_charmap_next` を0から `None` を返すまでたどった列は、FreeType の `FT_Get_Next_Char` の列と等しい。
- I6: `ft_charmap_next` の一回の呼び出しで `mappings_in` の反復子が調べる文字の数は、subtable のグループかセグメントの数に、返す文字までに調べた有効な対応の数を足した値以下である。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 対応が無い cmap | どのグリフにもスクリプトの範囲のスタイルを割り当てない | I1, I3 |
| 一文字だけの cmap | その文字のスクリプトのスタイルを割り当てる | I1, I3 |
| `375d6ae3…`（2^30 を超える文字のグループ） | abort せず、`Vec` の長さの和が I2 の値以下 | I1, I2, I4 |
| `1746cad6…`（昇順でないグループ） | その subtable を使わず、format 4 を使い、FreeType と同じスタイル | I1, I2, I3 |
| `clusterfuzz…`（`start > end` のグループを持つ format 12） | その subtable を使わず、FreeType と同じスタイル | I1, I3 |
| 検証を通り、グループの途中でグリフ番号があふれる format 12 | グループの残りを返さない | I4, I5 |
| 検証を通り、グループの途中でグリフの数に達する format 12 | グループの残りを返さない | I4, I5 |
| 2^31 文字のグループを持つ format 8 | グループの残りを返さず、調べる文字の数が I6 の値以下 | I1, I4, I5, I6 |
| 0 から 0xFFFFFFFF をグリフ番号0に向けた format 13 | そのグループを返さず、調べる文字の数が I6 の値以下 | I1, I4, I5, I6 |
| `testdata.lock` の自動ヒンタの適合テストのフォント | 今と同じスタイル | I3 |

## 受けいれ条件

- A1: 上の不変条件のテストが `cargo test -p sofel-read -p sofel-outline -p sofel-font -p sofel-conformance` で通る。
- A2: 自動ヒンタと `FT_Get_Next_Char` の FreeType との突き合わせの適合テスト（`crates/sofel-conformance/tests/` の `autohint.rs`、`legacy_autohint.rs`、`hint_selection.rs`、`ft_charmap_lookup.rs`）が、今と同じく通る。
- A3: 上の確かめの表の四つのフォントで、`AutoHintCache::new` が、release のビルドで、それぞれ 0.1 秒以内に終わり、確保の量の最大が 16 MiB 以下である。
  手で確かめ、コマンドと結果を実装のプルリクエストに書く。

## テスト設計

- `adr0175_i1_i2_huge_group`：format 12 の一つのグループが 2^31 文字を表す合成の cmap で、文字を引く回数と `Vec` の長さの和を数え、I1 と I2 の値以下であることを確かめる。
  反復子が中で調べる文字の数は、sofel-read の `mappings_in` の反復子に、調べた文字を数える公開の関数（`probes`）を持たせて数える。
  `char_index` の回数は、sofel-outline の側に `#[cfg(test)]` の数え上げで数える（既存の `builds::coverage` と同じ置き方）。
- `adr0175_i3_matches_freetype`：上の表の `1746cad6…`、`clusterfuzz…` と、適合テストのフォントで、各グリフのスタイルを `tools/ft-dump --auto-styles` と比べる（`sofel-conformance`）。
- `adr0175_i4_i6_group_skip`：上の表の format 8、12、13 の合成の cmap で、`mappings_in` がグループの残りやグループを返さないことと、`ft_charmap_next` の一回の呼び出しで調べる文字の数が I6 の値以下であることを確かめる（sofel-read と sofel-font）。
- `adr0175_i5_charmap_next_matches_freetype`：上の表の合成の cmap と `testdata.lock` のフォントで、`ft_charmap_next` の列を FreeType の `FT_Get_Next_Char` の列と比べる（`sofel-conformance`）。
- A3 は、手で確かめる。
  release のビルドで、上の確かめの表の四つのフォントについて `AutoHintCache::new` の時間と確保の量の最大を測り、コマンドと結果を実装のプルリクエストに書く。

## トレードオフ

- 壊れた subtable を自動ヒンタで使わなくなるので、今は自動ヒンタで何かのスタイルを割り当てていたフォント（`1746cad6…` のような）で、スタイルが変わる。
  FreeType も同じ subtable を使わないので、FreeType との一致の決まりには合う。
- `mappings_in` を足すので、`sofel-read` の cmap の反復の作りが一つ増える。

## 参考文献

- [docs/audits/2026-12-08-security-audit.md](../audits/2026-12-08-security-audit.md)
- [docs/research/2026-12-08-font-attack-techniques.md](../research/2026-12-08-font-attack-techniques.md)
- FreeType 37515cf5: `src/autofit/afglobal.c`（`af_face_globals_compute_style_coverage`）、`src/base/ftobjs.c`（`FT_Get_Next_Char`）、`src/sfnt/ttcmap.c`（`tt_cmap8_char_next`、`tt_cmap12_next`、`tt_cmap12_validate`、`tt_cmap13_next`）
- [OpenType 1.9.1, cmap](https://learn.microsoft.com/en-us/typography/opentype/spec/cmap)
- [ADR 0064](0064-freetype-hinting-and-render-modes.md)、[ADR 0085](0085-autofit-harfbuzz-configuration.md)、[ADR 0104](0104-upstream-api-features-without-counterpart.md)、[ADR 0167](0167-reuse-autohint-face-data-and-work-area.md)
