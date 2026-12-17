# ADR 0238: 単一置換と単一配置のサニタイズで無効な Coverage を予算超過にする

Status: accepted-pending

## 文脈

定期の差分 fuzz の `fuzz-hb (diff_shape)` は、実行 `49374219948` の入力 `crash-4fcea9028fc80bfbe8b6bb45b204faf30c25521b` で、HarfBuzz 15.1.0 の `hb_shape` との違いを報告した（#582）。
`sofel` のシェーピングは `[gid 2]` を返し、HarfBuzz の `hb_shape` は `[gid 1]` を返した。

原因は、参照されない lookup 4 の `SingleSubstFormat1` が `coverage == 0` を持つ `GSUB` について、HarfBuzz は表全体を受理しないのに対し、`sofel-read` のレイアウトのサニタイズ（[ADR 0059](0059-layout-sanitizer-diagnostics.md)）が表を受理することである。
この ADR は、`SingleSubst`（形式 1 と 3）と `SinglePos`（形式 1）のサニタイズで無効な `Coverage` を受け取ったときの予算消費を HarfBuzz 15.1.0 に合わせることを決める。

## 調査した事項

入力 `crash-4fcea902` の `GSUB`（長さ 1167 バイト）には 6 個の lookup があり、lookup 4（`GSUB+180`）の副表（`GSUB+188`、`SingleSubstFormat1`）が `0001 0000 0000`（形式 1、`coverage == 0`、`deltaGlyphID == 0`）になっている。
ローカルの検証で `GSUB` の `LookupCount` を 6 から 5 に変えても HarfBuzz は `[gid 1]` を返すが、`LookupCount` を 4 にするか、lookup 4 の `coverage` オフセットを 0 から有効な `Coverage`（形式 1）を指す `26` に変えると HarfBuzz は `[gid 2]` を返した。
また、その `Coverage` の形式だけを未定義の `5` に書きかえると、HarfBuzz は再び `[gid 1]` を返した。

HarfBuzz 15.1.0 の `SingleSubstFormat1_3::sanitize`（`src/OT/Layout/GSUB/SingleSubstFormat1.hh:114-126`）および `SinglePosFormat1_3::sanitize`（`src/OT/Layout/GPOS/SinglePosFormat1.hh:27-42`）は、`coverage.sanitize (c, this)` の直後に `c->check_ops ((this + coverage).get_population () >> 1)` を実行する。
`Coverage::get_population`（`src/OT/Layout/Common/Coverage.hh:129-140`）は、形式が 1 から 4 でないとき（`coverage == 0` の `Null(Coverage)` の形式 `0` や未知形式 `5` など）に `NOT_COVERED`（`0xFFFFFFFF`）を返す。
そのため、`0xFFFFFFFF >> 1`（`0x7FFFFFFF`）が常に `hb_sanitize_context_t::max_ops` の上限（`0x3FFFFFFF`）を超え、`c->check_ops` が偽を返して `GSUB` または `GPOS` の表全体を破棄する。

これに対し、`crates/sofel-shape/src/layout/mod.rs:555, 562` が使う `Font::shaping_table`（`crates/sofel-font/src/lib.rs:834-838`）は `sofel_read::layout::sanitize::assess` を呼ぶが、`crates/sofel-read/src/layout/sanitize/children.rs` には次の 2 つの漏れがある。
1 つ目は、`children::subst`（`crates/sofel-read/src/layout/sanitize/children.rs:97-109`）が `SubstSubtable::SingleDelta` で `coverage_at`（`crates/sofel-read/src/gsub.rs:258`）の返す `Coverage::empty()`（形式 `0`）の人口を `0` と数え、`budget.take(0)` が真を返すことである。
2 つ目は、`children::pos`（`crates/sofel-read/src/layout/sanitize/children.rs:205-213`）が `PosSubtable::Single` に対して `get_population() >> 1` 相当の `budget.take` をまったく行っていないことである。

## 実装すること

- `crates/sofel-read/src/layout/sanitize/children.rs:97-109` の `SubstSubtable::SingleDelta` で、`coverage.format()` が `1..=4` の範囲にないとき（`coverage == 0` や読めない先で `Coverage::empty()` が返った場合を含む）は人口を `u32::MAX`（`NOT_COVERED`）として `budget.take((u32::MAX >> 1) as usize)` を呼び、確実に予算超過（`false`）にして表を破棄する。
  未知形式の `Coverage` も同じ扱いにできるよう、解析前から元の形式を参照するか、`Coverage` の形式判定を保つ。
- `crates/sofel-read/src/layout/sanitize/children.rs:205-213` の `PosSubtable::Single` についても、`SinglePosFormat1_3::sanitize` に合わせて、`SingleDelta` と同じ手順で `Coverage` の人口の半分を `budget.take` に課し、形式が `1..=4` でない場合は予算超過（`false`）にする。
  なお、`lookup` 層で `UnknownFormat` の `Coverage` が `Ok(())` として素通りしないよう、実際の `Coverage` バイト先頭の形式が `1..=4` でないことを直接判定する共通の補助関数にまとめる。
- `crates/sofel-shape/tests/fuzz-inputs/` に `crash-4fcea902` の縮小フォント（または `fuzz-hb` の入力）を置き、[docs/specifications/fonts.md](../specifications/fonts.md) のレイアウトサニタイズの記述にこの条件をこの ADR へのリンクとともに書く。

## 実装しないこと

- `SingleSubst`（形式 2 と 4）や `SinglePos`（形式 2）や `MultipleSubst` など、HarfBuzz が `get_population () >> 1` を `check_ops` に渡さない副表に同じ予算超過を足すこと。
- 差分 fuzz の例外（`Allowed`）を追加して表の受理の差を許すこと。

## 不変条件

- I1: `GSUB` の `SingleSubst` 形式 1 と 3、または `GPOS` の `SinglePos` 形式 1 のいずれかの到達可能な副表で、`coverage` オフセットが `0`、範囲外、または形式が `1..=4` 以外の `Coverage` を指す場合、`sanitize::assess` は `Admission::Discarded` を返す。
- I2: 有効な形式 1 から 4 の `Coverage` を指す `SingleSubst` 形式 1 と 3、および `SinglePos` 形式 1 で、文字人口の半分がサニタイザ予算に収まる表は、従来どおり `Admission::Accepted` を返す。
- I3: `crash-4fcea902` のフォントを `sofel` でシェーピングすると `GSUB` を使わず `[gid 1]` を返し、`hb_shape` と一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `SingleSubstFormat1` で `coverage == 0` の lookup を持つ `GSUB` | `assess` が `Discarded` を返し、シェーピングに `GSUB` を使わない | I1 |
| `SingleSubstFormat1` で `coverage` が形式 5 の `Coverage` を指す `GSUB` | `assess` が `Discarded` を返す | I1 |
| `SingleSubstFormat3` または `SinglePosFormat1` で `coverage == 0` または形式 0 の `GSUB`/`GPOS` | `assess` が `Discarded` を返す | I1 |
| 有効な形式 1 と 2 の `Coverage` を持ち人口の半分が予算に収まる `SingleSubstFormat1` と `SinglePosFormat1` | `assess` が `Accepted` を返し、lookup が適用される | I2 |
| `SingleSubstFormat2` で `coverage == 0` の `GSUB` | `SingleSubstFormat2` は人口検査が無いため `Accepted` のまま | I2 |
| `crash-4fcea902` の入力と文字列 | `sofel` と HarfBuzz のシェーピング結果が `[gid 1]` で一致する | I1, I3 |

## 受けいれ条件

- A1: I1 から I3 のテストが通る。
- A2: `crates/sofel-read`、`crates/sofel-shape`、および `conformance` のレイアウト関連テストが通る。
- A3: `fuzz-hb` の回帰テストで `crash-4fcea902` を `compare_shape` に渡して `Compared::Same` になる。

## テスト設計

- `crates/sofel-read/tests/adr0238.rs` に、`GSUB` と `GPOS` の `SingleSubst` 形式 1 と 3、および `SinglePos` 形式 1 の `coverage == 0` と未知形式 `5` に対する `assess` の結果と、有効な形式 1 から 4 の比較を確かめる `adr0238_i1_i2_single_coverage_population_budget` を足す。
- `crates/sofel-shape/tests/adr0238.rs` に、`crash-4fcea902` のフォントで `GSUB` が破棄されて `[gid 1]` が返ることを確かめる `adr0238_i3_discarded_gsub_with_null_single_coverage` を足す。
- `fuzz-hb/tests/adr0238.rs` に、`crash-4fcea902` が `compare_shape` で一致することを確かめる `adr0238_a3_diff_shape_matches_harfbuzz` を足す。
- 実装の前に I1、I3、A3 のテストを先に書き、現在のコードで `Accepted` と `[gid 2]` が返って落ちることを確かめる。

## トレードオフ

`SingleSubstFormat1_3` と `SinglePosFormat1_3` の両方で `Coverage` の形式が `1..=4` でない場合の予算超過を再現すると、壊れた lookup を含む大きな `GSUB` や `GPOS` 全体が使われなくなる。
しかし、これは HarfBuzz 15.1.0 の `sanitize` と完全に同じ振る舞いであり、[ADR 0020](0020-shaping-foundation.md) と [ADR 0059](0059-layout-sanitizer-diagnostics.md) が定める HarfBuzz とのシェーピング一致を保つために必要な変更である。

## 参考文献

- [ADR 0020: シェーピング基盤](0020-shaping-foundation.md)
- [ADR 0059: レイアウト表のサニタイザと診断](0059-layout-sanitizer-diagnostics.md)
- `crates/sofel-read/src/layout/sanitize/children.rs:95-115, 205-213`
- `crates/sofel-read/src/gsub.rs:250-262`
- HarfBuzz 15.1.0 `src/OT/Layout/GSUB/SingleSubstFormat1.hh:114-126`、`src/OT/Layout/GPOS/SinglePosFormat1.hh:27-42`、`src/OT/Layout/Common/Coverage.hh:129-140`
