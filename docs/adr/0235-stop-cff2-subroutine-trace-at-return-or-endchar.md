# ADR 0235: サブセット化の CFF2 で終端命令の後の到達しないバイトを許す

Status: accepted-pending

## 文脈

定期の差分 fuzz の `fuzz-hb (diff_subset)` は、実行 `49307932960` の入力 `crash-b79a0a23024d509256d8f90f9ccc59362a269b2b` で、HarfBuzz 15.1.0 の `hb-subset` との違いを報告した（#580）。
この入力では `sofel-subset` が `SubsetError::Unsupported`（CFF2 のサブルーチン番号を付け直せない）を返して失敗する一方、`hb-subset` は 4,284 バイトのサブセット出力を返して成功した。

原因は、グリフ 1 から呼ばれるローカルのサブルーチン `subr[53]`（長さ 501 バイト）の 429 バイト目に `endchar` 命令（`0x0e`）があり、その後に 71 バイトの到達しないバイトが続くため、sofel の CFF2 解釈器が呼び出し追跡を無効とみなして失敗させることである。
この ADR は、[ADR 0102](0102-cff2-pinned-harfbuzz-subroutine-semantics.md) の HarfBuzz 15.1.0 との一致の方針に従い、CFF2 のサブルーチン追跡が `return`（`0x0b`）および `endchar`（`0x0e`）の後の到達しないバイト列を許して、到達した終端命令までを書き出すことを決める。

## 調査した事項

入力 `crash-b79a0a23` のフォントで、グリフ 1 の charstring（`[b9, f7, 04, 96, 76, 20, 0a, 83, 8c, 88, 8e, 86, 55, 0a]`）は最後の `callsubr` でローカルの `subr[53]`（偏りを差し引く前の番号 53）を呼ぶ。
`subr[53]` は 501 バイトあり、429 バイト目に `0x0e`（`endchar`）を持ち、続く 430 バイト目から 500 バイト目までは実行されない。
`sofel-font` の検証器はこれに対し `Warning`（`UnknownCharStringOperator { glyph: 1, position: 429, operator: 14 }`）だけを出すため、差分 fuzz の対象になる。

`hb-subset` が生成したフォントの `CFF2` を調べると、元の `subr[53]` に対応する出力のローカルサブルーチン `subr[49]` の長さは 430 バイトであり、末尾が `[..., 86, 82, 35, 0e]` と `0x0e` の直後で切り詰められている。
HarfBuzz 15.1.0 の `cff2_cs_opset_subr_subset_t::process_op`（`src/hb-subset-cff2.cc:785-796`）は、`OpCode_return` と `OpCode_endchar` のどちらでも `flush_coalesced` と `set_parsed` を呼んでその命令までのバイト列を確定し、後続の到達しないバイトを読まない。

これに対し、sofel の CFF2 解釈器 `crates/sofel-subset/src/tables/cff/cs2.rs:610-612`（`RETURN`）および `:873-875`（`ENDCHAR`）は、`self.trace_calls && self.ctx.off < self.ctx.bytes.len()` のときに `trace_valid = false` を設定する。
その結果、`crates/sofel-subset/src/tables/cff/cff2.rs:345` の `env.call_trace()?` と `supports_subroutines` が `None` を返し、`CFF2` の `Unsupported` で失敗する。
さらに `cff2.rs:428, 461, 474` の `rewrite_calls` は `char_string(old)`、`gsubrs.get(old)`、`lsubrs.get(old)` のバイト列全体を末尾まで写すため、`subr` の末尾に到達しないバイトがあると長さも HarfBuzz と合わなくなる。

## 実装すること

- `crates/sofel-subset/src/tables/cff/cs2.rs:610-612`（`RETURN`）および `:873-875`（`ENDCHAR`）で、`ctx.off < ctx.bytes.len()` を理由に `trace_valid = false` を立てる検査を取り除き、各 charstring またはサブルーチンについて実行を終えた位置（`ctx.off`、`RETURN` か `ENDCHAR` に達しなければ `ctx.bytes.len()`）を記録する。
- `crates/sofel-subset/src/tables/cff/cff2.rs:428-485` の `keep_subrs` で、`rewrite_calls` に渡す元のプログラム列を、記録した実行終了位置までの先頭スライス `&bytes[..parsed_end]` に切り詰める。
  同じプログラムが複数の経路から呼ばれて異なる終了位置に達した場合は、既存の呼び出し部位の不一致検査と同じく再採番不可（`None` -> `Unsupported`）とするか、`parsed_end` が一致するときだけ許可する。
- `crates/sofel-subset/tests/fuzz-inputs/` に `crash-b79a0a23` の最小または縮小入力を置き、[docs/specifications/subsetting.md](../specifications/subsetting.md) の CFF2 サブルーチン閉包の記述に終端命令以降の到達しないバイトを切り詰めることをこの ADR へのリンクとともに書く。

## 実装しないこと

- 実行終了位置に達する前にオペランド積みに依る間接呼び出しや `call_error` が起きた入力まで許すこと。
  呼び出し番号が即値でない場合（[ADR 0109](0109-subset-remaining-unsupported.md)）や解釈が失敗する場合は引き続き `Unsupported` または失敗とする。
- ヒントを落とす場合（`NO_HINTING`）の既存のヒント削除規則の変更。
  終端位置までの切り詰めはヒント保持とヒント削除の両方で到達しない末尾バイトだけを対象にする。

## 不変条件

- I1: グリフの charstring または到達する CFF2 サブルーチンの中で `RETURN`（`0x0b`）または `ENDCHAR`（`0x0e`）がプログラム末尾より前に現れて正常に終了した場合、サブセット化は失敗せず、出力のそのプログラムは終端命令の直後までのバイト列を持つ。
- I2: 終端命令より後ろにデータを持たない既存の CFF2 プログラムは、変更前とバイト単位で同じ出力を返す。
- I3: 到達しない末尾バイトの中に未定義演算子や非即値の `callsubr` があっても、終端命令より前に到達しない限り失敗の原因にならない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `subr` の途中に `ENDCHAR`（`0x0e`）があり後に残余バイトがあるフォント | 成功し、出力の `subr` が `0x0e` までで切り詰められる | I1, I3 |
| `subr` の途中に `RETURN`（`0x0b`）があり後に残余バイトがあるフォント | 成功し、出力の `subr` が `0x0b` までで切り詰められる | I1, I3 |
| `crash-b79a0a23` の入力（`subr[53]` 501 バイト、429 バイト目に `0x0e`） | `hb-subset` とバイト単位で一致する（`subr[49]` 430 バイト） | I1 |
| 末尾まで実行される既存の CFF2 プログラムと `cff2.rs` の全テスト | 変更前と同じバイト列を返す | I2 |
| `ENDCHAR` の前に非即値の `callsubr` がある CFF2 プログラム | 従来どおり `Unsupported` を返す | I2 |

## 受けいれ条件

- A1: I1 から I3 のテストが通る。
- A2: `crates/sofel-subset/tests/cff2.rs` および `conformance` の CFF2 サブセット化テストが通る。
- A3: `fuzz-hb` の回帰テストで `crash-b79a0a23` を `compare_subset` に渡して `Compared::Same` になる。

## テスト設計

- `crates/sofel-subset/tests/cff2.rs`（または `adr0235.rs`）に、次のテストを足す。
  - `subr` 内の `ENDCHAR` と `RETURN` の後に残余バイト（非即値呼び出しを含む）があるフォントで、`subr` が終端位置で切り詰められることを確かめる `adr0235_i1_i3_cff2_subr_stops_at_endchar_and_return`
  - 既存の CFF2 サブルーチンテストが I2 を保つことを確かめる `adr0235_i2_cff2_full_subrs_unchanged`
- `fuzz-hb/tests/adr0235.rs` に、`crash-b79a0a23` の入力を `compare_subset` で検証して `Compared::Same` を確かめる `adr0235_a3_diff_subset_matches_harfbuzz` を足す。
- 実装の前に I1 と A3 のテストを先に書き、現在のコードで `SubsetError::Unsupported` になって落ちることを確かめる。

## トレードオフ

終端命令以降を切り詰めることで、同じサブルーチンを異なる状態（たとえばヒントマスク幅が違う呼び出し）で呼んで終端位置が食い違う可能性に注意が要る。
ただし、すでに呼び出し部位の一致を検査しているのと同じ枠組みで終了位置の一致を確かめられるため、危険な切り詰めは起きない。
これにより、HarfBuzz 15.1.0 の `cff2_cs_opset_subr_subset_t` と出力バイト列まで一致する。

## 参考文献

- [ADR 0022: サブセット化](0022-subsetting.md)
- [ADR 0102: 固定版 HarfBuzz の CFF2 サブルーチン閉包の扱い](0102-cff2-pinned-harfbuzz-subroutine-semantics.md)
- [ADR 0109: サブセット化で残った Unsupported の扱い](0109-subset-remaining-unsupported.md)
- `crates/sofel-subset/src/tables/cff/cs2.rs:600-625, 865-878`
- `crates/sofel-subset/src/tables/cff/cff2.rs:345, 422-486`
- HarfBuzz 15.1.0 `src/hb-subset-cff2.cc:781-797`
