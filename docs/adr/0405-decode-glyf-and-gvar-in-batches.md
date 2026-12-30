# ADR 0405: glyf の点と gvar の差分を、点ごとの反復子ではなく配列でまとめて復号する

Status: accepted-pending

## 文脈

glyf の輪郭の読み込みは、点ごとに反復子と `Result` を通る。
土台のコード（`f3cda04e`）では、フラグと座標を点ごとに読み、可変フォントでは gvar の見出しを検証と適用で 2 回読む。
この費用は、輪郭、箱、小さい字のラスタライズのすべてに乗る。

目標は、同じフォントと同じ入力に対する sofel の CPU サイクル数を、HarfBuzz と FreeType の半分以下にすることである。
この ADR は、輪郭の試行の案 1 から 5、11、14、18、20 を決める。
試行の枝 `poc/hb-ft-2x`（`b49581cc`）は、main にマージせず Codex の作業の参考に残すと、指示者が 2026-12-30 に決めた。

この文書で「HB 比」と「FT 比」は、sofel のサイクル数を HarfBuzz または FreeType のサイクル数で割った値を指し、小さいほど速い。
「LTO のビルド」は、fat LTO と codegen-units=1 を付けたビルドを指す。
「組」は、gvar の一つの変動の単位（tuple variation）を指す。
「スカラー」は、今の位置で組の差分に掛ける係数を指す。0 なら、その組は効かない。
「仮想点」は、字形の左右と上下の送りの基準を表す 4 点を指す。

## 調査した事項

試行の記録は枝の `bench/2x/notes/outline.md` にある。
計測は LTO のビルド、負荷平均 200 を超える機械で行い、サイクルの数は数 % 揺れる。

| 案 | 変更 | 結果 |
| --- | --- | --- |
| 1 | フラグと座標を段に分けて読む | `outline unscaled` のサイクルが 0.46〜0.57 倍 |
| 2 | 差分を連なりごとに展開する | wght=500 の FT 比と HB 比が、RobotoFlex 2.22/2.59 → 1.99/2.28、SourceSerif 1.28/1.86 → 1.01/1.47 |
| 11 | 座標を 4 点ずつ SIMD で復号する | glyf の `outline unscaled` と `outline 48px` が、既定の位置で全書体 0.50 以下 |
| 14 | 効かない組の見出しを飛ばす | RobotoFlex の wght=500 の命令が 16.1M → 8.6M |
| 20 | 補間を選択に変え、組の写しをなくす | SourceSerif の `box wght=500` が 2.18M → 1.88M サイクル |

案 3 から 6 を合わせた段階では、wght=500 の FT 比と HB 比が RobotoFlex 0.78/0.91、SourceSerif 0.60/0.86 になった。
案 6 は CFF の変更で、PR #637（`ADR 0406`）で決める。

RobotoFlex には組が 70,612 個あり、wght だけを動かした位置で効くのは 932 個である。
見出しの読み飛ばしが効くのは、このためである。

五つの試行をまとめた枝の最終値は、[2026-12-30 の計測の記録](../audits/2026-12-30-hb-ft-2x-trials.md)にある。
最終値では、既定の位置の glyf の `outline unscaled` と `outline 48px` はすべて 0.50 以下である。
最終値は、ほかの ADR の変更も含む。
上の試行の途中の値と違うときは、最終値を採る。

## 実装すること

### glyf

- `sofel-read` に、単純な字形の見出しだけを読む `SimpleHeader` を足す。フラグは配列にまとめて展開する。
- `sofel-font` に、フラグと座標を持って使い回す `GlyfPoints` を足す。座標は、フラグ 4 個ごとに差分をまとめて取り出し、累積和を取る。
- 2 次曲線への分解は、点の配列に対する一つの繰り返しにする。
- HB の箱の計算は、部品ごとの `Vec` をやめ、`GlyphScratch` の 1 本の列を使う。
- ネイティブヒントでないときは、左の仮想点の x だけを求める。

### gvar

- 差分は、詰められた連なり（run）ごとに `i32` の列へ展開する。8 個以下の連なりは、0、1 バイト、2 バイトの三つを計算して選ぶ。
- 見出しは 1 回だけ読む。共有の領域のスカラーが 0 の組は、その場で飛ばす。
- FT と HB の丸めの違いは演算の型で分け、点に足す核を一つにする。
- 触れていない点の補間は、三つの場合を計算して選ぶ。

### SIMD

- `sofel-simd` に `glyf_coordinates`、`packed_deltas`、`point_bounds` を足す。三つとも aarch64 だけに NEON の実装を持ち、x86_64 と wasm32 ではスカラー版を使う。
- `scripts/deps.txt` に、`sofel-font` から `sofel-simd`、`sofel-read` から `sofel-simd` への依存を足す。[ADR 0169](0169-limited-unsafe-for-explicit-simd.md) は、依存の辺を足すプルリクエストに理由を書くと決めている。

## 実装しないこと

- 既存の公開の関数の意味と、点の数、輪郭の数、部品の辺の数の上限（[ADR 0179](0179-bound-composite-glyphs-and-outline-points.md)）を変えること。
- x86_64 と wasm32 の、この三つの関数の SIMD の実装。
- 組の見出しの索引をフォントの側に持つこと。

## 不変条件

- I1: 任意のフォント、字形、位置で、点、タグ、輪郭の終わり、送り、箱、誤りの種類は、変更の前と全ビット一致する。
- I2: `glyf_coordinates`、`packed_deltas`、`point_bounds` は、すべての入力でスカラー版と同じ結果を返す。
- I3: 点の数、輪郭の数、部品の辺の数の上限は、変更の前と同じ所で働く。
- I4: 温めた作業場では、gvar の適用と単純な字形の描画は確保をしない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 点の無い字形、点が 1 個の字形、点が 4 の倍数の前後の字形 | 変更の前と一致する | I1, I2 |
| フラグの繰り返しが点の数を超える字形、途中で切れた座標 | 変更の前と同じ誤り | I1 |
| 共有の点の一覧がある組と無い組、「全点」の組 | 変更の前と一致する | I1 |
| 8 個と 9 個の差分の連なり、点の数を超える連なり | 変更の前と一致する | I1, I2 |
| スカラーが 0 の組だけの位置、既定の位置 | 差分を足さない | I1 |
| 点が 65535 個と 65536 個の字形 | 前者は成功し、後者は同じ上限の誤り | I3 |

## 受けいれ条件

- A1: 「テスト設計」の試験と、変えたクレートの既存の試験がすべて通る。
- A2: 枝と同じ条件（LTO のビルド、相手と交互の計測）で、変更の前後のサイクル数、命令数、比を測り、記録する。0.50 を超えて残る項目と、前より遅くなった項目を、記録に挙げる。
- A3: `scripts/check-deps.sh` が通る。

## テスト設計

- I1: 既存の `adr0254_i1_i2_gvar_zero_alloc_matches_reference`、`adr0254_i3_one_pass_streaming_draw_matches_load_decompose`、`adr0248_i1_i2_unprepared_and_prepared_location_match_all_queries`、`adr0027_glyf_geometry_matches_freetype_at_all_corpus_locations`、`outline_hash`。
- I2: 枝の `adr0169_i1_glyf_coordinates_match_the_scalar_ones`、`adr0169_i1_packed_deltas_match_the_scalar_ones`、`adr0169_i1_point_bounds_match_the_scalar_ones`（`crates/sofel-simd/tests/i1.rs`）。
- I3: 既存の `adr0179_i1_i2_point_limit_matches_freetype`、`adr0179_i3_composite_edge_limit`。
- I4: 既存の `adr0254_i2_a2_warm_gvar_and_hvar_advance_allocate_zero`、`adr0254_i2_a2_warm_streaming_draw_and_darkening_tape_allocate_zero`。
- 枝で足した試験は番号の無い名前か、ほかの ADR の番号の名前を持つ。実装では、この ADR の不変条件を確かめるものを、この ADR の番号の名前に付け直す。

## 届かなかった項目

まとめた枝の最終値で 0.50 を超えたものは次のとおりである。

| 項目 | 書体 | FT 比 | HB 比 |
| --- | --- | --- | --- |
| `outline unscaled wght=500` | RobotoFlex | 0.55 | 0.65 |
| `outline 48px wght=500` | RobotoFlex | 0.52 | 0.65 |
| `outline unscaled wght=500` | SourceSerif | 0.50 以下 | 0.68 |
| `outline 48px wght=500` | SourceSerif | 0.50 以下 | 0.72 |
| `box wght=500` | SourceSerif | 計測なし | 0.64 |

RobotoFlex で残るのは、組の見出しの走査である。
SourceSerif は平らで、座標の復号 12%、点の書き出し 11%、差分の復号 9%、点の追加 7% と散る。

## トレードオフ

- 速い経路のために、検査を段ごとに分けて行う。検査の抜けを防ぐため、段の境ごとの試験が要る。
- `GlyfPoints` は、読んだ最大の字形の大きさの配列を持ち続ける。
- `gvar.rs` の変更は大きく、枝の差分では 992 行が変わる。
- `sofel-read` と `sofel-font` が `sofel-simd` に依存し、クレートの層の関係が増える。
- 速さを計測したのは aarch64（Apple シリコン）だけである。x86_64 と wasm32 では計測していない。

## 参考文献

- [ADR 0169](0169-limited-unsafe-for-explicit-simd.md)
- [ADR 0179](0179-bound-composite-glyphs-and-outline-points.md)
- [ADR 0254](0254-zero-alloc-gvar-streaming-outline-and-cff-accel.md)
- `bench/2x/notes/outline.md`（枝 `poc/hb-ft-2x`）
