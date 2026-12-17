# ADR 0237: HarfBuzz 経路の cmap 形式 4 などの二分探索を hb_bsearch に揃える

Status: accepted-pending

## 文脈

定期の差分 fuzz の `fuzz-hb (diff_shape)` は、実行 `49307932960` の入力 `crash-8ddab66b2aa621440b37ee1a5de896e5d2665b13` と実行 `49315524365` の入力 `crash-8324cd06dd2356b970bdb3f85865b9bda57ec6a7` で、HarfBuzz 15.1.0 の `hb_shape` との違いを報告した（#582）。
`crash-8ddab66b` では `sofel` が `[gid 66]` に対して `hb_shape` が `[gid 257]` を返し、`crash-8324cd06` では `sofel` が `[gid 66]` に対して `hb_shape` が `[gid 65]` を返した。

原因は、`sofel-font` が HarfBuzz 互換の文字検索として呼ぶ `sofel_read::cmap::Subtable::glyph`（形式 4 の `Format4::find`）が、HarfBuzz 15.1.0 の `hb_bsearch_impl` とは違う中点と区間で二分探索を行うことにある。
この ADR は、[ADR 0220](0220-read-head-and-cmap-like-harfbuzz-in-harfbuzz-views.md) の HarfBuzz 経路の分離方針に従い、FreeType 経路の `Subtable::glyph` を保ったまま、`sofel-font` の HarfBuzz 経路の二分探索を HarfBuzz 15.1.0 に合わせることを決める。

## 調査した事項

2 件の入力のフォントはいずれも、`cmap` の形式 4 副表に `segCount == 2`（2 区間）を持ち、2 つの区間の文字範囲が重なっている。
`crates/sofel-read/src/cmap/formats.rs:237-251` の `Format4::find` は半開区間 `[0, self.ends.len())` に対して `let mid = min.midpoint(max);` を使うため、要素数 2 のときに最初の検査位置が `mid = 1`（2 番目の区間）になり、重なった範囲では 2 番目の区間を返す。
また、グループ形式（形式 8、12、13）の `search_group`（`formats.rs:377-395`）も同じ半開区間と `min.midpoint(max)` を使っている。

これに対し、HarfBuzz 15.1.0 の `hb-ot-cmap-table.hh:578-586`（形式 4）および同ファイルの形式 12 と 13 の検索は、`hb_bsearch_impl`（`src/hb-algs.hh:1415-1435`）を呼び、閉区間 `[0..=len - 1]` に対して `(min + max) / 2` で探索する。
要素数 2 のとき `hb_bsearch_impl` の最初の中点は `mid = 0`（1 番目の区間）であるため、重なった文字では 1 番目の区間を返す。
一方、`crates/sofel-subset/src/cmap_accel.rs:242-251, 546-554` はすでに独自の `bsearch` で HarfBuzz と同じ閉区間二分探索を行っている。

さらに、FreeType 2.15.0 の `ttcmap.c:1257-1331` は重なり区間を検出すると先頭側の区間へ戻る規則を持ち、`crates/sofel-font/src/ft_slot.rs:762` が `Subtable::glyph` を呼ぶ。
そのため、[ADR 0220](0220-read-head-and-cmap-like-harfbuzz-in-harfbuzz-views.md) と同じく FreeType 側の `Subtable::glyph` は変えず、`sofel_font::Font` が使う HarfBuzz 経路だけを変える必要がある。

## 実装すること

- `crates/sofel-read/src/cmap/formats.rs` に HarfBuzz の `hb_bsearch`（`crates/sofel-read/src/search.rs:10-21`）を使う `Format4::glyph_hb` と `Groups::glyph_hb`（形式 12 と 13 用、形式 2 と 8 は HarfBuzz が引かないため対象外）を追加し、`crates/sofel-read/src/cmap/mod.rs` に `Subtable::glyph_hb` を公開する。
- `crates/sofel-font/src/lib.rs:901-921` の `Font::lookup`（`nominal_glyph`、`nominal_glyph_raw`、`variation_glyph`、`variation_glyph_raw` が共通に使う）が `s.glyph(...)` の代わりに `s.glyph_hb(...)` を呼ぶように改める。
- `Format4` の `hb_bsearch` で、HarfBuzz 15.1.0（`src/hb-ot-cmap-table.hh:578-586`）が `endCode` と `startCode` の比較および `rangeOffset` 計算と `0xFFFF` 終端処理をどのように行うかを正確に一致させ、`glyph == 0` の返り値規則を既存の `Font::lookup` と揃える。
- `crates/sofel-font/tests/fuzz-inputs/` に `crash-8ddab66b` と `crash-8324cd06`（または縮小入力）を置き、[docs/specifications/fonts.md](../specifications/fonts.md) の `sofel-font` の cmap 検索の記述にこの規則をこの ADR へのリンクとともに書く。

## 実装しないこと

- `sofel_read::cmap::Subtable::glyph`（および `Format4::find`）の探索順を変えること。
  FreeType 経路（`ft_slot.rs:762`、`AutoHintCache` の `Face` ビュー）の挙動と既存の検証器の診断は変えない。
- 形式 4 や形式 12 の昇順でないセグメントに対する検証器の診断（`Error` や `Warning`）を変更すること。
- 差分 fuzz に重なりセグメントを飛ばす例外（`Allowed`）を追加すること。

## 不変条件

- I1: 区間が重なるか昇順でない `cmap` 形式 4（または形式 12 と 13）で、`Font::nominal_glyph` と `Font::nominal_glyph_raw` は HarfBuzz 15.1.0 の `hb_bsearch_impl` が選ぶ区間と同じ区間のグリフ番号を返す。
- I2: 区間が昇順に重なりなく並ぶ有効な `cmap` 副表では、`Font::nominal_glyph` と `Font::nominal_glyph_raw` の結果は変更前と等しい。
- I3: `sofel_read::cmap::Subtable::glyph` および FreeType のスロット検索は変更前の結果を保つ。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 2 区間の文字範囲が重なる形式 4 副表（`mid=0` と `mid=1` で別のグリフになる） | HarfBuzz 経路は 0 番目（`hb_bsearch` の最初の中点）を返す | I1 |
| `crash-8ddab66b`（`hb=[gid 257]`）と `crash-8324cd06`（`hb=[gid 65]`）の入力 | `hb_shape` と一致する | I1 |
| 2 グループの文字範囲が重なる形式 12 副表 | `Font::nominal_glyph_raw` が `hb_bsearch` と同じグループを選ぶ | I1 |
| 重なりのない昇順の形式 4、12、13 の副表 | 変更前と等しいグリフを返し、`Subtable::glyph` も変わらない | I2, I3 |

## 受けいれ条件

- A1: I1 から I3 のテストが通る。
- A2: `crates/sofel-read`、`crates/sofel-font`、`crates/sofel-outline`（`ft-dump` 照合）、および `conformance` の cmap とシェーピングのテストが通る。
- A3: `fuzz-hb` の回帰テストで `crash-8ddab66b` と `crash-8324cd06` を `compare_shape` に渡して `Compared::Same` になる。

## テスト設計

- `crates/sofel-font/tests/adr0237.rs` に次のテストを足す。
  - `segCount = 2, 3, 4` の重なり区間を持つ形式 4 と形式 12 のフォントで、`nominal_glyph_raw` が `hb_bsearch` と同じ区間を選び、`Subtable::glyph` は変わらないことを確かめる `adr0237_i1_i3_cmap_format4_hb_bsearch_on_overlap`
  - `crash-8ddab66b` と `crash-8324cd06` の入力の文字検索結果を確かめる `adr0237_i1_fuzz_inputs_match_harfbuzz_glyph`
  - 既存の `adr0220` のテストと手組みの昇順副表で結果が変わらないことを確かめる `adr0237_i2_sorted_disjoint_cmap_unchanged`
- `fuzz-hb/tests/adr0237.rs` に `crash-8ddab66b` と `crash-8324cd06` を `compare_shape` に渡す `adr0237_a3_diff_shape_matches_harfbuzz` を足す。
- 実装の前に I1 と A3 のテストを先に書き、現在のコードで `[gid 66]` 対 `[gid 257]` や `[gid 65]` となって落ちることを確かめる。

## トレードオフ

`Subtable` に HarfBuzz 専用の `glyph_hb` を増やすため、`Format4` と `Groups` の検索入口が 2 つになる。
しかし、FreeType 経路が依存する既存の `Subtable::glyph` を壊さずに、HarfBuzz 経路だけを [ADR 0220](0220-read-head-and-cmap-like-harfbuzz-in-harfbuzz-views.md) の方針に沿って正確に HarfBuzz 15.1.0 へ揃えられる。

## 参考文献

- [ADR 0220: HarfBuzz 互換ビューでの head と cmap の読み取り](0220-read-head-and-cmap-like-harfbuzz-in-harfbuzz-views.md)
- `crates/sofel-read/src/cmap/formats.rs:237-251, 377-395`
- `crates/sofel-read/src/search.rs:10-21`
- `crates/sofel-font/src/lib.rs:880-921`
- `crates/sofel-subset/src/cmap_accel.rs:242-251, 546-554`
- HarfBuzz 15.1.0 `src/hb-ot-cmap-table.hh:578-586`、`src/hb-algs.hh:1415-1435`
