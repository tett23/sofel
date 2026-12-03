# ADR 0108: [ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md)、[0104](0104-upstream-api-features-without-counterpart.md)、[0107](0107-container-unwrapping-outside-sofel-font.md) の実装で決めた読み方を ADR に書く（[ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md)、[ADR 0104](0104-upstream-api-features-without-counterpart.md)、[ADR 0107](0107-container-unwrapping-outside-sofel-font.md)の修正）

Status: superseded [{"part":"[ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md) の読みかえのうち前処理した計画","by":["docs/adr/0111-subset-preprocess-invariance-and-varc-record-mismatch.md"]}]

## 文脈

2026-12-02 から 12-03 にかけて、[ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md)、[ADR 0104](0104-upstream-api-features-without-counterpart.md)、[ADR 0107](0107-container-unwrapping-outside-sofel-font.md) を実装した（PR #414、#412、#392）。
実装は、ADR の文のとおりには書けない5つの点で、それぞれ ADR と違う読み方をしてマージした。
どれも、HarfBuzz、FreeType、または置きかえる前の sofel の振る舞いに合わせた読み方である。
この ADR は、その5つを ADR の決まりとし、変わった不変条件をこの ADR の番号で書きなおす。

## 調査した事項

- [ADR 0104](0104-upstream-api-features-without-counterpart.md) は、`FT_Set_Charmap` が選べない charmap を形式14とし（`docs/adr/0104-upstream-api-features-without-counterpart.md:27`、`:45`、I1 の `:74`、I2 の `:75`、I5 の `:78`、表の `:83`、`:86`、テスト設計の `:98`）、その番号を `SOFEL_ERROR_INVALID_ARGUMENT` とする。FreeType 2.15.0 の `FT_Set_Charmap` は、形式14と15の両方を選ばない（`src/base/ftobjs.c:3810` の `if ( format != 14 && format != 15 )`）。実装は形式15も誤りにした（`crates/sofel-font/src/ft_slot.rs:309`）。形式15の番号を渡すテストは無い（`crates/sofel-capi/tests/adr0104.rs:343` の `adr0104_i5_refused_charmap_numbers_leave_the_outputs` は、形式14の記録だけを作る）。
- [ADR 0104](0104-upstream-api-features-without-counterpart.md) の `:50` は、ペンの関数が0以外を返すと「分解をやめ」、`SOFEL_OK` を返すと書く。止めた位置より後に輪郭の誤りがあるときの戻り値は書いていない。実装は、止めた後は輪郭を読まず、`SOFEL_OK` を返す（`crates/sofel-capi/include/sofel.h:2016-2020`）。FreeType の `FT_Outline_Decompose` も、コールバックが0以外を返すと、残りを読まずに抜ける（`src/base/ftoutln.c:137-139`）。
- [ADR 0107](0107-container-unwrapping-outside-sofel-font.md) の I5（`:84`、表の `:94`）は、すべての入力について、「出力が上限 n をちょうど満たす入力は展開でき、n を1バイト超える入力は上限の誤りになる」とする。実装の `sofel-container` は、上限を各段の出力に掛ける（`crates/sofel-container/src/lib.rs:7`、`:46-70`）。これは、置きかえる前の `sofel-cli` の `unpack` と同じで、I4（`:83`）を満たすためである。そのため、gzip の中の WOFF で、中間の WOFF が最終の出力より長いと、最終の長さを上限にしても誤りになる。
- 同じ実装は、包みの無い入力を、上限によらず写して返す（`crates/sofel-container/src/lib.rs:43-44`）。I5 の文は包みの無い入力にも及ぶので、I2（`:81`）と実装は I5 と食い違う。
- I5 を確かめるテストは、`crates/sofel-container/tests/container.rs:69` の `adr0107_i5_output_limit_is_inclusive`、`crates/sofel-capi/tests/container.rs:156` の `adr0107_i5_c_limit_is_inclusive`、`crates/sofel-capi/tests/c/test.c:3537` の `adr0107_i5_i6_container_unwrap` である。
- [ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md) の `:56` は、「必要な local の閉包は、各 Font DICT の呼び出しをたどって求める」と書く。HarfBuzz は、accelerator を使うとき（前処理した計画）か `NO_HINTING` のときだけ `closure_subroutines` を呼び（`src/hb-subset-cff-common.hh:1003-1006`）、`closure_subroutines`（`:1222` から）は、すでに閉包に入った global サブルーチンの中へ二度は入らない。実装は、ヒントを捨てるときと前処理した計画のときだけ、グリフの順で一度だけたどる（`crates/sofel-subset/src/tables/cff/cff2.rs:388`、`:693`）。

## 実装すること

### [ADR 0104](0104-upstream-api-features-without-counterpart.md) の読みかえ

- 「形式14」は、すべて「形式14と15」と読みかえる（`:27`、`:45`、I1、I2、I5、表の `:83`、`:86`、テスト設計の `:98`）。理由は、FreeType が選べない charmap だからであり、ADR が挙げる理由と同じである。
- `sofel_outline_decompose_until` で、ペンの関数が0以外を返した後は、残りの輪郭を読まない。止めた位置より後の輪郭の誤りは報告せず、`SOFEL_OK` を返す。
- 形式15の charmap の番号を渡すテストを足す。

### [ADR 0107](0107-container-unwrapping-outside-sofel-font.md) の読みかえ

- `sofel-container` の上限は、各段の出力に掛ける。
- 包みの無い入力は、上限によらず、写して返す。
- [ADR 0107](0107-container-unwrapping-outside-sofel-font.md) の I5 は、下の I3 と I4 に置きかえる。

### [ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md) の読みかえ

- `:56` は、「必要な local の閉包は、各 Font DICT の呼び出しをたどって求める。ただし、ヒントを捨てるときと前処理した計画のときは、HarfBuzz の `closure_subroutines` と同じく、グリフの順に呼び出しをたどり、すでに閉包に入った global サブルーチンの中へは二度入らずに求める」と読みかえる。

### テストの名前

変わった不変条件を確かめるテストの名前を、この ADR の番号に付けなおす。

| いまの名前 | 新しい名前 |
| --- | --- |
| `adr0104_i5_refused_charmap_numbers_leave_the_outputs`（`crates/sofel-capi/tests/adr0104.rs:343`） | `adr0108_i1_refused_charmap_numbers_leave_the_outputs` |
| `adr0107_i5_output_limit_is_inclusive`（`crates/sofel-container/tests/container.rs:69`） | `adr0108_i3_output_limit_is_inclusive` |
| `adr0107_i5_c_limit_is_inclusive`（`crates/sofel-capi/tests/container.rs:156`） | `adr0108_i3_c_limit_is_inclusive` |
| `adr0107_i5_i6_container_unwrap`（`crates/sofel-capi/tests/c/test.c:3537`） | `adr0108_i3_adr0107_i6_container_unwrap` |

### ADRのステータス

この ADR の実装のプルリクエストで、次のステータスの行を改める。

- [ADR 0104](0104-upstream-api-features-without-counterpart.md)：`superseded [{"part":"形式14の扱い（I1、I2、I5）、分解を止めた後の誤り","by":["docs/adr/0108-implementation-readings-of-0102-0104-0107.md"]}]`
- [ADR 0107](0107-container-unwrapping-outside-sofel-font.md)：`superseded [{"part":"上限の掛け方（I5）と包みの無い入力","by":["docs/adr/0108-implementation-readings-of-0102-0104-0107.md"]}]`
- [ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md)：`superseded [{"part":"共有 global サブルーチン（閉包のたどり方）","by":["docs/adr/0108-implementation-readings-of-0102-0104-0107.md"]}]`

## 実装しないこと

- テストの名前の付けなおしと、形式15、I2、I4 のテストの追加のほかの、コードの変更。
- `sofel-container` の上限を、最終の出力だけに掛ける形にすること。

## 不変条件

- I1: 一覧の数以上の番号と、形式14か15の charmap の番号では、`sofel_font_ft_charmap_glyph` と `sofel_font_ft_charmap_next` は `SOFEL_ERROR_INVALID_ARGUMENT` を返し、出力の引数を書かない（[ADR 0104](0104-upstream-api-features-without-counterpart.md) I5 の置きかえ）。
- I2: `sofel_outline_decompose_until` で、ペンの関数が0以外を返した後に壊れた輪郭が続いても、戻り値は `SOFEL_OK` で、`*pen_result` はペンの関数が返した値である。
- I3: 包みが1段の入力で、出力が上限 n をちょうど満たすものは展開でき、n を1バイト超えるものは上限の誤りになる（[ADR 0107](0107-container-unwrapping-outside-sofel-font.md) I5 の置きかえ）。
- I4: 包みの無い入力は、上限が入力の長さより小さくても、入力と等しいバイト列を返す。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 形式14の charmap の番号 | `SOFEL_ERROR_INVALID_ARGUMENT` | I1 |
| 形式15の charmap の番号 | `SOFEL_ERROR_INVALID_ARGUMENT` | I1 |
| 最初の `move_to` で1を返し、その後に壊れた輪郭が続く | `SOFEL_OK` と `*pen_result` = 1 | I2 |
| 小さい上限 n で、出力がちょうど n、n+1 の gzip | n は成功、n+1 は上限の誤り | I3 |
| 包みの無い10バイトの入力、上限5 | 入力と等しい10バイト | I4 |

## 受けいれ条件

なし（自動のテストで確かめる不変条件だけを決める ADR である）。

## テスト設計

実装のまえに、次のテストを書いて失敗させる。

- I1：形式15の charmap を持つフォントを [ADR 0007](0007-sfnt-read-foundation.md) の組み立て方で作り、`adr0108_i1_...` のテストに足す。いまの実装は形式15も拒むので、テストは足した時点で通る。そのため、形式15を受け付けるように一時的に変えた写しで、テストが失敗することを確かめる。
- I2：C ABI のテストで、止めた後に壊れた輪郭が続くグリフを渡す（`adr0108_i2_...`）。
- I3、I4：上のテストの名前の付けなおしと、I4 のテスト（`adr0108_i4_...`）。I2 と I4 も、いまの実装で通るので、I1 と同じく、振る舞いを変えた写しで失敗を確かめる。

## トレードオフ

- `sofel-container` の上限を各段に掛けるので、中間の段が最終の出力より大きい入力は、最終の大きさを上限にすると開けない。代わりに、置きかえる前の `sofel-cli` と同じ振る舞いを保ち、各段の確保を上限で抑えられる。

## 参考文献

- [ADR 0007](0007-sfnt-read-foundation.md)、[ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md)、[ADR 0104](0104-upstream-api-features-without-counterpart.md)、[ADR 0107](0107-container-unwrapping-outside-sofel-font.md)
- FreeType 2.15.0 `src/base/ftobjs.c`、`src/base/ftoutln.c`
- HarfBuzz 15.1.0 `src/hb-subset-cff-common.hh`
- PR #392、#412、#414（2026-12-02〜03）
