# ADR 0191: 検証器で、GDEF、GSUB、GPOS のグリフ番号がグリフの数に収まるかを確かめる

Status: superseded [{"part":"実装すること > 確かめる位置","by":["docs/adr/0198-layout-glyph-count-without-16-bit-cap.md"],"kind":"supplement","note":"グリフの数を 65535 で頭打ちにしない"},{"part":"実装すること > otvalid との照合の例外","by":["docs/adr/0198-layout-glyph-count-without-16-bit-cap.md"],"kind":"supplement","note":"MAXP の数が 65535 を超えるフォントの 2 バイトのグリフ番号 65535 を例外に足す"},{"part":"不変条件","by":["docs/adr/0198-layout-glyph-count-without-16-bit-cap.md"],"kind":"supplement","note":"境界の表のグリフの数が 65536 の MAXP の行を置きかえる"}]

## 文脈

[ADR 0020](0020-shaping-foundation.md) は、GDEF、GSUB、GPOS の検証器が報告する誤りを列挙した（`0020:58`）。
同じ ADR は、FreeType の otvalid が拒むフォントで、sofel の検証器が `Error` を報告することを、`ft-dump --otvalid` との照合で確かめると決めた（`0020:59`）。
ところが、`0020:58` の列挙には、グリフ番号がグリフの数に収まるかの確かめが入っていない。
そのため、otvalid がグリフ番号を理由に拒む 10 のフォントの GSUB が、期待失敗として一覧に載っている（`conformance/expected-failures-otvalid.txt:6-14`、`:26`）。
一覧の理由は `ADR 0020 does not check glyph id ranges in layout tables` である。
`docs/adr/` を検索した限り、どの ADR の「実装しないこと」も、レイアウトの表のこの確かめを外していない。

この ADR では、グリフ番号を、仕様書の語の「グリフID」と同じものとして使う。

## 調査した事項

調べたのは、sofel の main の `aea364a6` と、`target/testdata/freetype` の `37515cf5`（2.15.0）、`target/testdata/harfbuzz` の `3df40d9b`（15.1.0）である。

- 期待失敗の一覧の該当は 10 行で、どれも GSUB である。
  9 行は HarfBuzz の `test/shape/data/aots/fonts/` の `classdef1_font1`〜`4`、`classdef2_font1`〜`4`、`gsub1_1_modulo_f1` で、1 行は `test/subset/data/fonts/bad-gsub.otf` である。
- otvalid が使うグリフの数は `face->num_glyphs` である（`src/otvalid/otvmod.c:83`）。
  TrueType では、拡張の `MAXP` があればその数、無ければ `maxp` の数である（`src/sfnt/ttload.c:792-812`）。
  CFF の sfnt では、CFF の CharStrings の数である（`src/cff/cffobjs.c:633`）。
  65535 を超えるときは 65535 とする（`otvmod.c:90-101`）。
- sofel の検証器は、`MAXP` があればその数、無ければ `maxp` の数を、MATH の検証器のグリフの数に使う（`crates/sofel-read/src/validate.rs:138-151`、`:212`）。
- otvalid は、次のグリフ番号がグリフの数以上のとき、表を拒む。
  - Coverage の形式 1 の各グリフ（`src/otvalid/otvcommn.c:70-78`）と、形式 2 の各範囲の End（`:100-110`）。
  - ClassDef の形式 1 の `StartGlyph + GlyphCount - 1`（`:242-256`）と、形式 2 の各範囲の End（`:278-284`）。
    形式 1 で GlyphCount が 0 のときは StartGlyph − 1 と比べるので、StartGlyph が 0 なら符号なしの引き算があふれて拒み、StartGlyph − 1 がグリフの数以上でも拒む。
  - GSUB の Single の形式 1 で、Coverage の最初と最後のグリフに差分を 65536 の剰余で足した 2 つの値（`src/otvalid/otvgsub.c:59-90`）。
    最初の値が最後の値より大きいとき（剰余で折り返したとき）も、拒む（`:81-86`）。
  - GSUB の Single の形式 2 の Substitute（`otvgsub.c:96-115`）、Multiple と Alternate の置きかえ先の配列（`:153`、`:194`、配列の検査は `otvcommn.c:735-742`）、Ligature の LigatureGlyph（`otvgsub.c:225-233`）、ReverseChainSingle の Substitute（`:515-521`）。
  - GPOS と GDEF のグリフ番号は、Coverage と ClassDef を通してだけ確かめる。
- OpenType の仕様は、Single の形式 1 の差分の加算を 65536 の剰余とする。
  otvalid のソースも、この加算を剰余と注釈している（`otvgsub.c:77`）。
  HarfBuzz の `test/shape/data/aots/tests/gsub1_1_modulo.tests:2` は、`gsub1_1_modulo_f1.otf` を形にし、置きかえたグリフ列を期待する。
- 公開の API（`FT_OpenType_Validate`）からは検証の水準を選べず、上の確かめは既定の水準で働く（`otvmod.c:151-201`）。
- sofel は、MATH の変種と部品のグリフIDがグリフの数以上のとき、`Warning` の `GlyphIdOutOfRange` を報告する（[docs/specifications/fonts.md](../specifications/fonts.md) の MATH の検証器の項、`crates/sofel-read/src/math.rs:645-656`、`crates/sofel-read/src/diag.rs:185`、`:866`）。
  [ADR 0114](0114-math-conformance-and-jstf-queries.md) が、otvalid が拒むこの場合を `Warning` のままとし、期待失敗の一覧に書くと決めた（`0114:40-41`、`:86`）。
  診断の重大度は、診断の種類ごとに決まる（`diag.rs` の `severity`）。
- sofel は、JSTF の ExtenderGlyph がグリフの数以上のとき、`Error` の `ExtenderGlyphOutOfRange` を報告する（`crates/sofel-read/src/jstf.rs:473`、`diag.rs:854`）。
- [ADR 0116](0116-otvalid-math-jstf-upstream-exceptions.md) は、MATH と JSTF について、otvalid の誤りによる拒否を照合の例外とし、sofel の検証器で真似ないと決めた（`0116:8`、`:44`）。
  空の ClassDef の形式 1 を otvalid が拒むことは、otvalid の誤りとして期待失敗の一覧に載っている（`expected-failures-otvalid.txt:27`）。
- HarfBuzz は、範囲の外のグリフ番号を持つ表も読む。
  シェーピングでは、範囲の外のグリフ番号は、そのフォントのグリフに一致しないだけである。

## 実装すること

### 確かめる位置

GDEF、GSUB、GPOS の検証器に、次の位置のグリフ番号がグリフの数より小さいかの確かめを足す。

- Coverage の形式 1 の各グリフと、形式 2 の各範囲の End。
- ClassDef の形式 1 の最後のグリフ（`StartGlyph + GlyphCount - 1`、GlyphCount が 1 以上のとき）と、形式 2 の各範囲の End。
- GSUB の Single の形式 1 で、Coverage の各グリフに差分を 65536 の剰余で足した値。
- GSUB の Single の形式 2 の Substitute、Multiple と Alternate の置きかえ先、Ligature の LigatureGlyph、ReverseChainSingle の Substitute。

グリフの数は、`MAXP` があればその数、無ければ `maxp` の数を、65535 で頭打ちにした値とする。
これは MATH の検証器と同じ選び方である。
`MAXP` と `maxp` がどちらも無いか読めないときは、この確かめをしない。

### 診断

確かめに落ちたときは、新しい診断の種類 `LayoutGlyphIdOutOfRange` を、`Error` の重大度で報告する。
重大度は種類ごとに決まるので、`Warning` の `GlyphIdOutOfRange` とは別の種類とする。
診断には、表のタグ、表の中のオフセット、グリフ番号を付ける。

### otvalid との照合の例外

次の 3 つは、otvalid の誤りか、sofel とグリフの数の取り方が違うことによる食い違いとし、[ADR 0020](0020-shaping-foundation.md) の照合（`0020:59`）の例外とする。
[ADR 0116](0116-otvalid-math-jstf-upstream-exceptions.md) が MATH と JSTF で決めたのと同じ扱いで、期待失敗の一覧に理由とともに書く。

- GlyphCount が 0 の ClassDef の形式 1。
  otvalid は StartGlyph によっては拒むが、空の ClassDef は仕様に合う。
- Single の形式 1 で、差分を足した値が剰余で折り返し、どの値もグリフの数より小さいもの。
  otvalid は折り返しだけで拒むが、仕様は剰余の加算を定める。
- CFF の sfnt で、CFF の CharStrings の数と `maxp` の数が違うフォントの食い違い。

期待失敗の一覧から、この ADR の確かめで `Error` を報告するようになった行を消す。
残る行は、上の例外の理由に書きかえる。

### MATH

MATH の変種と部品のグリフIDは、[ADR 0114](0114-math-conformance-and-jstf-queries.md) のとおり `Warning` のままとする。

### ADRのステータス

この ADR を採択するプルリクエストで、[ADR 0020](0020-shaping-foundation.md) の Status に `{"part":"実装すること（検証器と otvalid との照合）","by":["docs/adr/0191-layout-glyph-id-range-checks.md"],"kind":"supplement"}` を足す。

### 文書

[docs/specifications/fonts.md](../specifications/fonts.md) の GDEF、GSUB、GPOS の検証器の項に、この確かめと重大度と照合の例外を書く。

## 実装しないこと

- シェーピングとサブセット化で、範囲の外のグリフ番号を持つ表を捨てること。
  HarfBuzz はこれらの表を使うので、出力を合わせるために今の振る舞いを変えない。
- BASE の検証器でのグリフ番号の確かめ。
  otvalid の BASE の検証器はグリフの数を受け取らない（`src/otvalid/otvalid.h:34-36`）。
- MATH の重大度の変更。
- グリフの数を CFF の CharStrings の数から取ること。

## 不変条件

- `I1`：「確かめる位置」のどれかに、グリフの数以上のグリフ番号があるとき、検証器はその表に `LayoutGlyphIdOutOfRange` の `Error` を報告する。
- `I2`：「確かめる位置」のすべてのグリフ番号がグリフの数より小さいとき、検証器は `LayoutGlyphIdOutOfRange` を報告しない。
- `I3`：GlyphCount が 0 の ClassDef の形式 1 に、StartGlyph によらず `LayoutGlyphIdOutOfRange` を報告しない。
- `I4`：MATH の変種と部品のグリフIDがグリフの数以上のとき、重大度は `Warning` のままである。
- `I5`：FreeType の otvalid が拒む HarfBuzz のテストのフォントの GSUB、GPOS、GDEF で、sofel が `Error` を報告しないものは、期待失敗の一覧にある。
  一覧の GSUB、GPOS、GDEF の行に、理由が `ADR 0020 does not check glyph id ranges` の行は無い。
- `I6`：`MAXP` と `maxp` がどちらも無いか読めないとき、検証器は `LayoutGlyphIdOutOfRange` を報告しない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| Coverage の形式 1 のグリフがグリフの数 − 1 | 報告なし | I2 |
| Coverage の形式 1 のグリフがグリフの数 | `Error` | I1 |
| Coverage の形式 2 の End がグリフの数 | `Error` | I1 |
| ClassDef の形式 1 の最後のグリフがグリフの数 − 1 | 報告なし | I2 |
| ClassDef の形式 1 の最後のグリフがグリフの数 | `Error` | I1 |
| ClassDef の形式 1 で GlyphCount が 0、StartGlyph が 0 | 報告なし | I3 |
| ClassDef の形式 2 の End がグリフの数 | `Error` | I1 |
| Single の形式 1、差分を足した値の 1 つがグリフの数 | `Error` | I1 |
| Single の形式 1、差分で折り返し、どの値もグリフの数より小さい | 報告なし | I2 |
| Single の形式 2 の Substitute がグリフの数 | `Error` | I1 |
| Multiple の置きかえ先がグリフの数 | `Error` | I1 |
| Alternate の置きかえ先がグリフの数 | `Error` | I1 |
| Ligature の LigatureGlyph がグリフの数 | `Error` | I1 |
| ReverseChainSingle の Substitute がグリフの数 | `Error` | I1 |
| グリフの数が 65536 の `MAXP` | 65535 として確かめる | I1, I2 |
| `MAXP` と `maxp` の無いフォント | 報告なし | I6 |
| MATH の変種のグリフIDがグリフの数 | `Warning` | I4 |
| aots の `classdef1_font1.otf` | `Error`、一覧に無い | I1, I5 |

## 受けいれ条件

- `A1`：I1 から I6 のテストが通る。
- `A2`：otvalid との照合（`crates/sofel-conformance/tests/otvalid.rs`）が、直した一覧で通る。
- `A3`：シェーピングとサブセット化の適合テストが、期待失敗を足さずに通る。

## テスト設計

- I1 から I4 と I6 は、`sofel-read` の統合テストで、境界の表の入力を `sofel-read` のテスト用のビルダーで組んで確かめる。
- I5 と A2 は、既存の otvalid の照合のテストを、一覧を直して動かす。
- テストの名前は `adr0191_i<番号>_…` とする。
- I1 のテストと、一覧から行を消した照合のテストを先に動かし、失敗することを確かめてから実装する。

## トレードオフ

- 検証器が `Error` を報告するフォントでも、シェーピングとサブセット化は今までどおり表を使う。
  検証の結果と処理の振る舞いが分かれるが、HarfBuzz の出力に合わせることを優先する。
- MATH だけ `Warning` のままなので、レイアウトの表の間で重大度がそろわない。
  [ADR 0114](0114-math-conformance-and-jstf-queries.md) の決定を変えるには、別の ADR が要る。
- グリフの数を `maxp` から取るので、CFF の数と食い違うフォントでは otvalid と結果が分かれうる。
  MATH の検証器と同じ取り方にそろえることを優先する。

## 参考文献

- [ADR 0020](0020-shaping-foundation.md)：シェーピングの基盤と検証器。
- [ADR 0114](0114-math-conformance-and-jstf-queries.md)：MATH と JSTF の照合。
- [ADR 0116](0116-otvalid-math-jstf-upstream-exceptions.md)：otvalid の例外。
- FreeType 2.15.0：`src/otvalid/otvmod.c`、`otvcommn.c`、`otvgsub.c`、`otvalid.h`、`src/sfnt/ttload.c`、`src/cff/cffobjs.c`。
- HarfBuzz 15.1.0：`test/shape/data/aots/tests/gsub1_1_modulo.tests`。
- OpenType 1.9.1：GSUB の Single の形式 1。
