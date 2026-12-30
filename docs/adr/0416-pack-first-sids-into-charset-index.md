# ADR 0416: charset の索引に範囲の先頭の SID も詰める

Status: discarded

## 文脈

CFF の charset は、グリフの番号から SID（CID キーの書体では CID）への対応を、範囲の列で持つ。
[ADR 0025](0025-cff-charset-index.md) の索引は、各範囲の最初のグリフの番号を呼び出し側の配列に持ち、二分探索で範囲を見つける。範囲の先頭の SID は、見つけた後に charset から読む。
この索引を使う `cid` の計測は、FreeType 比（sofel のサイクル ÷ FreeType のサイクル。小さいほど速い）で 0.59 だった。目標の 0.50 に届かせるため、charset を読み直す手間を省こうとした。

この案は、sofel を FreeType と HarfBuzz の 2 倍の速さにする試行の一つ（輪郭の案 9）である。

## 試した内容

試作では、索引の配列の各要素に、範囲の最初のグリフの番号と、範囲の先頭の SID を一緒に詰めた。変えたのは `crates/sofel-read/src/cff/charset.rs` の `pack` である。`cid` が返す値は変えない。

## 計測の結果

この案は、輪郭の枝では速さの目標を満たした。`cid` の FreeType 比は、0.59 から 0.5 以下になった。

## 取り消した理由

取り消した理由は速さではなく、公開 API の意味が変わることである。
[ADR 0025](0025-cff-charset-index.md) は、`Charset::index_into` が呼び出し側の配列に「各範囲の最初のグリフの番号」を書くと決めている。既存のテスト `starts_are_the_first_glyphs_of_the_ranges`（`crates/sofel-read/tests/cff_charset_index.rs`）も、配列の中身を確かめている。
SID も詰めると配列の中身が変わり、配列を直に読む呼び出し側は、これまでと違う値を受け取る。

## 決めたこと

この案を破棄し、[ADR 0025](0025-cff-charset-index.md) の配列の決まりを保つ。
代わりに、`cid_with` から `sid` までをインライン化し、charset の写しをなくした。輪郭の枝の計測（LTO）では、`cid` の FreeType 比は 0.49 になった。しかし、五つの試行をまとめた後の[計測の記録](../audits/2026-12-30-hb-ft-2x-trials.md)では 0.54 で、目標の 0.50 には届いていない。

この案の差分は残していない。

## もう一度試す条件

次の両方がそろったときに、もう一度試す価値がある。

- `cid` を 0.50 以下にすることを、ほかの形で満たせないと分かったとき。
- [ADR 0025](0025-cff-charset-index.md) の配列の決まりを変える ADR を採択するか、別の型の索引を公開 API に足すとき。

## 不変条件

なし。[ADR 0025](0025-cff-charset-index.md) の決まりを変えないためである。

## 参考文献

- [輪郭の試行の記録](../../bench/2x/notes/outline.md)（案 9、「最終の計測」）
- [ADR 0025: CFF の charset の索引](0025-cff-charset-index.md)
