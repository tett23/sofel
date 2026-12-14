# ADR 0217: [ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md) の境界の表の四つの行を、実装で確かめた値に直す

Status: proposed

## 文脈

[ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md) は、サブセット化で残すグリフが検証器を通らないとき、glyf（または GLYF）の `Malformed` を返すと決めた。
[ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md) の不変条件の節には、境界の入力の表がある。
[ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md) は、その表のうち 19 バイトの行と成分の記録の行などを「コードを読んでの期待で、試作では動かしていない」とし、実装のテストを書くときに確かめるとしていた。
[ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md) を実装したところ（コミット `a49e1629`、PR #550 のブランチ `claude/project-thread-25ne6m`）、表の四つの行（M3 の 20 バイトの行、19 バイトの行、成分の記録の行、9 バイトの行）で、数値か期待が不変条件 I1 と I2 から導かれる結果と合わないか、結果を決める条件（元と出力の loca の形、輪郭の数）が足りなかった。
不変条件 I1 から I5 は、どれも実装で成り立つ。
この ADR は、四つの行を、I1 と I2 から導かれ、実装で確かめた値に置き換える。
振る舞いと実装は変えない。

この ADR の「グリフの検証」は、[ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md) の定義に従う。
「短い loca のパディング」は、出力の loca が短い形（形式 0）のとき、glyf の処理が奇数の長さのグリフの後ろに 0 を 1 バイト足すことを指す（[glyf.rs#L558-L563](https://github.com/tett23/sofel/blob/a49e1629ea54a49d4cd258cefac50d780f0fd712/crates/sofel-subset/src/tables/glyf.rs#L558-L564)）。

## 調査した事項

コードはコミット `a49e1629` で読み、テスト `crates/sofel-subset/tests/adr0216.rs` で動かした。

### M3 の座標の長さ

[ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md) の M3 のグリフ 1 は、輪郭 1、終点 1、命令 0、フラグ `00 00`、座標 2 バイトの 18 バイトである。
フラグ `00` は、x と y がどちらも 16 ビットの差分であることを表す。
点は二つなので、座標は x に 4 バイト、y に 4 バイト要り、グリフ全体は 24 バイトで収まる。
検証器が M3 に報告する `Truncated { needed: 20, available: 18 }` の 20 は、x の配列の終わりの位置であり、グリフ全体の長さではない。
[ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md) の表の 20 バイトは、この 20 をグリフ全体の長さと取り違えたものと考えられる（推測）。

### 短い loca のパディング

出力の loca が短い形のとき、奇数の長さのグリフは 0 を 1 バイト足して書かれ、グリフの検証はその 0 を含めて確かめる。
そのため、元の長い loca で 1 バイトだけ足りないグリフは、出力の loca が短い形なら、足りない 1 バイトが 0 で埋まる。
[ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md) のトレードオフの節は、この性質を 19 バイトの例で述べていたが、M3 の形では 19 バイトに 0 を足しても 20 バイトで、24 バイトに届かない。
パディングは、成分の記録が 1 バイト足りない合成グリフと、9 バイトのグリフにも及ぶ。
合成グリフは記録が埋まって検証器を通り、輪郭の数が 0 でない 9 バイトのグリフは 10 バイトの頭になるが終点が足りず、検証器を通らない。

| 入力（元の loca、出力の loca） | 実装の結果 | テスト |
| --- | --- | --- |
| M3 を 24 バイトにする（短い、短い） | 出力を返し、検証器は通る | `adr0216_i1_i3_kept_glyph_whose_coordinates_fit` |
| M3 の形で 23 バイト（長い、短い） | 出力を返す（パディングの 0 で 24 バイト） | `adr0216_i1_padding_of_short_loca_completes_coordinates` |
| M3 の形で 22 バイト（長い、短い） | `Malformed { tag: glyf }` | 同上 |
| 成分の記録が 2 バイト足りない合成グリフ（短い、短い） | `Malformed { tag: glyf }` | `adr0216_i2_composite_with_short_component_record_is_malformed` |
| 成分の記録が 1 バイト足りない合成グリフ（長い、短い） | 出力を返す（パディングの 0 が記録の最後のバイトになる） | 同上 |
| 輪郭 1 の頭の 9 バイト（長い、短い） | `Malformed { tag: glyf }`（パディングで 10 バイトの頭になり、終点が足りない） | `adr0216_i2_nine_byte_glyph_is_malformed` |

短い loca の元のフォントは、奇数の長さのグリフを持てない（オフセットが 2 の倍数）。
そのため、1 バイトだけ足りないグリフを短い loca の元から作る入力は無い。

## 実装すること

- [ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md) の境界の表の次の四つの行を、下の行に置き換える。

  | [ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md) の行 | 置き換える行 | 不変条件 |
  | --- | --- | --- |
  | M3 の座標を足して 20 バイトにする（ちょうど収まる）→ 出力を返す | M3 の座標を足して 24 バイトにする（ちょうど収まる）→ 出力を返す | I1, I3 |
  | M3 で座標が 1 バイト足りない 19 バイトのグリフ（元は長い loca）、出力の loca が短い形 → 出力を返す | M3 の形で 23 バイトのグリフ（元は長い loca）、出力の loca が短い形 → 出力を返す。22 バイトなら `Malformed { tag: glyf }` | I1, I3 と I2 |
  | 成分の記録が 1 バイト足りない合成グリフ → `Malformed { tag: glyf }` | 成分の記録が 2 バイト足りない合成グリフ → `Malformed { tag: glyf }`。1 バイト足りない合成グリフ（元は長い loca）で出力の loca が短い形 → 出力を返す | I2 と I1 |
  | 9 バイトのグリフを残す（頭に 1 バイト足りない）→ `Malformed { tag: glyf }` | 輪郭の数が 0 でない 9 バイトのグリフ（元は長い loca）を残し、出力の loca が短い形 → `Malformed { tag: glyf }`（パディングで 10 バイトの頭になり、終点が足りない） | I2 |

- [ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md) のトレードオフの節の「19 バイトの例」は、上の 23 バイトの例と読み替える。
- [ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md) のステータスを、この四つの行とトレードオフの例をこの ADR で置き換える形の `superseded [...]` にする（`kind` は `replace`）。
  変更の配列の `part` は、「不変条件の境界の表の四つの行」と「トレードオフの 19 バイトの例」の二つとする。
  この ADR は、採択の時点で実装とテストが済んでいるので、`accepted` にする。

## 実装しないこと

- サブセット化の振る舞いと実装を変えること。
- 短い loca のパディングで結果が変わることを避けること（[ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md) のトレードオフで受けいれた性質である）。
- [ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md) の不変条件 I1 から I5 の文言を変えること。

## 不変条件

なし。
この ADR は、[ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md) の境界の表の期待を直すだけで、新しい性質を決めない。
四つの行は、[ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md) の I1 と I2 から導かれる。

## 受けいれ条件

- A1: `crates/sofel-subset/tests/adr0216.rs` の上の表のテストが通る。

## テスト設計

- 新しいテストは足さない。
  上の表のテストは、[ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md) の実装（`a49e1629`）が、この ADR の値で書いている。

## トレードオフ

- 利点: [ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md) の表が、実装とテストの値と一致する。
- 欠点: [ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md) を読む人は、この ADR も読まないと四つの行の正しい値を知れない。
  ADR はコミットの後に変えられないので、受けいれる。

## 参考文献

- [ADR 0174](0174-correct-adr0172-i2-and-adr0173-i4.md)：別の ADR の不変条件を、成り立つ形に書き直した先例。
- [ADR 0215](0215-reject-unsanitized-head-in-glyf-subset-and-skip-inherited-glyph-errors.md)：M3 の入力。
- [ADR 0216](0216-reject-broken-kept-glyphs-in-glyf-subset.md)：この ADR が境界の表を直す ADR。
- [OpenType の glyf 表](https://learn.microsoft.com/en-us/typography/opentype/spec/glyf)：単純グリフのフラグと座標の長さ。
