# ADR 0198: GDEF、GSUB、GPOS のグリフ番号の確かめで、グリフの数を 65535 で頭打ちにしない

Status: accepted-pending

## 文脈

[ADR 0191](0191-layout-glyph-id-range-checks.md) は、GDEF、GSUB、GPOS の検証器に、グリフ番号がグリフの数より小さいかの確かめを足した。
そのグリフの数は、`MAXP` があればその数、無ければ `maxp` の数を、65535 で頭打ちにした値とした（`0191:59`）。
頭打ちは、FreeType の otvalid が、グリフの数が 65535 を超えるときに 65535 とすることに合わせたものである（`0191:25`）。

しかし、sofel は、`MAXP` による 65535 を超えるグリフの数と、24 ビットのグリフ番号を持つ GSUB と GPOS を扱う。
頭打ちにすると、65535 以上で `MAXP` の数より小さい、正しいグリフ番号を、`Error` として報告する。
また、[ADR 0191](0191-layout-glyph-id-range-checks.md) は「これは MATH の検証器と同じ選び方である」（`0191:60`）と書くが、MATH の検証器は頭打ちにしていない。

メンテナーは、2026-12-09 に、[ADR 0191](0191-layout-glyph-id-range-checks.md) の実装（PR #517）をマージし、頭打ちを後の ADR で直すと決めた。
この ADR は、[ADR 0191](0191-layout-glyph-id-range-checks.md) のグリフの数の取り方を置きかえる。

## 調査した事項

調べたのは、sofel の main の `d9143ce9` と、`target/testdata/freetype` の `37515cf5`（2.15.0）、`target/testdata/harfbuzz` の `3df40d9b`（15.1.0）である。

- sofel のレイアウトの表の読み取りは、2、3、4 バイトのグリフ番号を読む（`crates/sofel-read/src/layout/mod.rs:61-69` の `uint`）。
- sofel の検証器は、`MAXP` の数を 24 ビットで読む（`crates/sofel-read/src/validate.rs:147-152`）。
- PR #517 の実装は、GDEF、GSUB、GPOS の検証器に渡すグリフの数を `layout_glyph_count` で 65535 に頭打ちにする（`validate.rs:462-466`、呼ぶ側は `:238`、`:441-444`）。
  確かめは、グリフ番号がその数以上のときに `LayoutGlyphIdOutOfRange` を報告する（`crates/sofel-read/src/layout/walk.rs:63-71`）。
  そのため、`MAXP` の数が 70000 のフォントで、形式 3 の Coverage のグリフ番号 65535 から 69999 は、`Error` として報告される。
  2 バイトの形式でも、グリフ番号 65535 は `Error` として報告される。
- GSUB の Single の形式 1 で、覆う範囲の中で差分を足した値が折り返すとき、sofel はその範囲の最大値を 65535 として比べる（`crates/sofel-read/src/gsub.rs:536-544`）。
  仕様書は、このとき「その範囲の値は65535を含むので、確かめに落ちる」と書く（`docs/specifications/fonts.md:76`）。
  これは、グリフの数が 65535 以下であることを前提にしている。
- 同じ `validate.rs` で、MATH の検証器（`:208-209`）と色の表の検証器（`:233`）には、頭打ちにしない `glyphs_wide.or(glyphs_narrow)` を渡している。
- HarfBuzz は、`HB_NO_BEYOND_64K` が定義されていなければ、`MAXP` があればその数をフェイスのグリフの数とする（`src/hb-ot-maxp-table.hh:173-181`）。
  `HB_NO_BEYOND_64K` は、`HB_MINI` のときだけ定義される（`src/hb-config.hh:93-98`）。
- FreeType の otvalid は、グリフの数が 65535 を超えるとき 65535 とし、注釈で「OpenType の表は 32 ビットのグリフ番号を扱えない」と書く（`src/otvalid/otvmod.c:90-101`）。
  FreeType の TrueType の読み込みは、`MAXP` の 24 ビットの数を `maxp_num_glyphs` に持ち、`maxp` の構造体の数は 65535 で頭打ちにする（`src/sfnt/ttload.c:792-812`）。
- otvalid は、Coverage の形式 1 と 2 のほかを未知の形式として拒み、グリフの数とは比べない（`src/otvalid/otvcommn.c:57-120`）。

## 実装すること

- GDEF、GSUB、GPOS のグリフ番号の確かめに使うグリフの数は、`MAXP` があればその数、無ければ `maxp` の数とし、頭打ちにしない。
  これは MATH の検証器と同じ選び方である。
- `layout_glyph_count` を除き、`glyphs_wide.or(glyphs_narrow)` をそのまま渡す。
- `MAXP` と `maxp` がどちらも無いか読めないときは、[ADR 0191](0191-layout-glyph-id-range-checks.md) のとおり確かめをしない。
- `MAXP` の数が 65535 を超えるフォントで、2 バイトの形式のグリフ番号 65535 を otvalid が拒み、sofel が報告しないときは、[ADR 0191](0191-layout-glyph-id-range-checks.md) の「otvalid との照合の例外」に加え、期待失敗の一覧に理由とともに書く。
  理由は、otvalid がグリフの数を 65535 で頭打ちにすることである。
  24 ビットの形式を otvalid が未知の形式として拒む食い違いは、この例外に含めない。
- 文書を次のとおり直す。
  - [docs/specifications/fonts.md](../specifications/fonts.md) の GDEF、GSUB、GPOS の検証器の項の「65535で頭打ちにした値」（`:78`）を直す。
  - 同じ項の折り返しの文（`:76`）を、範囲の最大値を 65535 として比べ、グリフの数が 65535 以下なら確かめに落ちる、という形に直す。
  - `crates/sofel-read/tests/layout_glyph_ids.rs` の冒頭の注釈の「(at most 65535)」を消す。

### ADR のステータス

この ADR を採択するプルリクエストで、[ADR 0191](0191-layout-glyph-id-range-checks.md) の Status を `superseded` にし、次の変更を記録する。

- `{"part":"実装すること > 確かめる位置","by":["docs/adr/0198-layout-glyph-count-without-16-bit-cap.md"],"kind":"supplement","note":"グリフの数を 65535 で頭打ちにしない"}`
- `{"part":"実装すること > otvalid との照合の例外","by":["docs/adr/0198-layout-glyph-count-without-16-bit-cap.md"],"kind":"supplement","note":"MAXP の数が 65535 を超えるフォントの 2 バイトのグリフ番号 65535 を例外に足す"}`
- `{"part":"不変条件","by":["docs/adr/0198-layout-glyph-count-without-16-bit-cap.md"],"kind":"supplement","note":"境界の表のグリフの数が 65536 の MAXP の行を置きかえる"}`

## 実装しないこと

- 24 ビットのグリフ番号の形式を otvalid が拒むことを、照合の例外として扱いなおすこと。
- CFF の CharStrings の数からグリフの数を取ること（[ADR 0191](0191-layout-glyph-id-range-checks.md) のとおり）。

## 不変条件

- `I1`：GDEF、GSUB、GPOS の「確かめる位置」のグリフ番号が、`MAXP` があればその `numGlyphs`、無ければ `maxp` の `numGlyphs` 以上のとき、そしてそのときだけ、検証器は `LayoutGlyphIdOutOfRange` を報告する。
- `I2`：グリフ番号が I1 のグリフの数より小さいとき、65535 以上でも、検証器は `LayoutGlyphIdOutOfRange` を報告しない。

この ADR は、[ADR 0191](0191-layout-glyph-id-range-checks.md) の境界の表の「グリフの数が 65536 の `MAXP` | 65535 として確かめる」（`0191:130`）の行を、次の表の行で置きかえる。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| グリフの数が 65536 の `MAXP` と、形式 3 の Coverage のグリフ 65535 | 報告なし | I1, I2 |
| グリフの数が 65536 の `MAXP` と、形式 1 の Coverage のグリフ 65535 | 報告なし | I1, I2 |
| グリフの数が 65536 の `MAXP` と、形式 3 の Coverage のグリフ 65536 | `Error` | I1 |
| グリフの数が 70000 の `MAXP` と、形式 4 の Coverage の範囲の終わり 69999 | 報告なし | I1, I2 |
| グリフの数が 70000 の `MAXP` と、Single の形式 1 で差分が折り返す範囲 | 報告なし | I1, I2 |
| `MAXP` が無く、グリフの数が 100 の `maxp` と、Coverage のグリフ 100 | `Error` | I1 |

## 受けいれ条件

- `A1`：I1 と I2 のテストが通る。
- `A2`：[ADR 0191](0191-layout-glyph-id-range-checks.md) の受けいれ条件が、この ADR で置きかえたグリフの数で通る。

## テスト設計

- I1 と I2 は、`sofel-read` の統合テストで、`MAXP` と、2 バイトと 24 ビットの形式の Coverage と Single を持つ GSUB を組んで確かめる。
  テストの名前は `adr0198_i<番号>_…` とする。
- [ADR 0191](0191-layout-glyph-id-range-checks.md) のテストのうち、65535 の頭打ちを確かめるものは、期待を直し、名前に ADR 0198 の番号を付ける。
- テストを先に書き、今の頭打ちの実装で I2 のテストが失敗することを確かめてから実装する。

## トレードオフ

- otvalid とは、`MAXP` の数が 65535 を超えるフォントで結果が違いうる。
  HarfBuzz と sofel の読み取りは 24 ビットのグリフ番号を扱うので、正しいフォントを `Error` としないことを優先する。

## 参考文献

- [ADR 0191](0191-layout-glyph-id-range-checks.md)：GDEF、GSUB、GPOS のグリフ番号の確かめ。
- FreeType 2.15.0 の `src/otvalid/otvmod.c`、`src/otvalid/otvcommn.c`、`src/sfnt/ttload.c`。
- HarfBuzz 15.1.0 の `src/hb-ot-maxp-table.hh`、`src/hb-config.hh`。
- PR #517（https://github.com/tett23/sofel/pull/517）：[ADR 0191](0191-layout-glyph-id-range-checks.md) の実装。
