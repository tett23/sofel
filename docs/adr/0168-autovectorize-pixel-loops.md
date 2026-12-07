# ADR 0168: 画素と展開のループを、unsafe を使わずに自動ベクトル化できる形に書きかえる

Status: accepted-pending

## 文脈

[SIMD の調査](../research/2026-12-07-simd-opportunities.md)は、画素の処理と PNG の展開のループが、整数の除算、ループの中の `match`、要素ごとの境界の確かめのために、LLVM の自動ベクトル化を受けていないことを、生成した IR とアセンブリで確かめた。
同じ調査は、`unsafe` を使わずに書きかえるだけで、ベクトル化を受けられる形があることも示した。

この ADR は、調査が挙げたループを、出力を変えずに自動ベクトル化できる形に書きかえ、計測で速くなったものだけを残すことを決める。

## 調査した事項

調べたのは main の `1be40c00`（2026-12-07）と、[SIMD の調査](../research/2026-12-07-simd-opportunities.md)（main の `9bd61ee0` で行った）である。
`9bd61ee0` の後に、下のループの処理は変わっていない（`git diff --stat 9bd61ee0..1be40c00` で、行の位置だけが変わった）。

- `sofel-png` の `decode` と `decode_for_paint`（`crates/sofel-png/src/lib.rs:37`、`:50`）は、乗算済みのアルファへの変換を `u32` に広げて行う。
  調査は、式 `(c * a + 128 + ((c * a + 128) >> 8)) >> 8` の中間の値が `u16` に収まることを、0〜255 の全組で確かめた。
- `Pass::draw`（`crates/sofel-png/src/pixels.rs:146`、ループは `:157-172`）は、バイトごとに行のフィルタの種類で分岐し、境界を確かめる。調査の IR で、ベクトル型は生成されていなかった。
- `mul_div255`（`crates/sofel-raster/src/blend.rs:50`）は `a.saturating_mul(b) / 255` を求め、`blend_layer`（`:114`）は画素ごとにこれを8回呼ぶ（`:184-191`）。
  調査は、`t = a * b` について `(t + 1 + (t >> 8)) >> 8` が全65,536組で `a * b / 255` に等しいことを確かめた。
- `intersect_rect`（`crates/sofel-glyph-render/src/colr_raster.rs:87-106`）は、画素ごとに `i % width` と `i / width` を求める。
  PopGroup（`:238-249`）は、画素ごとに合成の方式で分岐する `composite_pixel` を呼ぶ。
- `convert_bitmap`（`crates/sofel-bitmap/src/convert.rs:53`、行のループは `:117` から）は、列ごとに画素の形式で分岐し、境界を確かめる。
  太字化（`crates/sofel-bitmap/src/embolden.rs:235` から）も、1バイトずつ境界を確かめる。
- `adler32`（`crates/sofel-inflate/src/wrappers.rs:14`）は、バイトごとに `% 65521` を求める。
  LZ77 の一致のコピー（`crates/sofel-inflate/src/blocks.rs:182-187`、`crates/sofel-brotli/src/block.rs:196-198`）は、1バイトずつ読んで足す。
- 調査は、実行速度の前後を測っていない。

## 実装すること

次の書きかえを、項目ごとのプルリクエストで行う。
どれも `unsafe` を使わず、出力を変えない。

- `sofel-png`：乗算済みのアルファへの変換を `u16` で行い、4画素ずつまとめて書く。`Pass::draw` は、フィルタの種類の分岐と行の長さの確かめを行の頭に出す。
- `sofel-raster`：`mul_div255` の引数を 0〜255 の値に限る形（`u8` か、0〜255 を確かめた値）にし、シフトの式に替え、`blend_layer` の除算をなくす。
- `sofel-glyph-render`：`intersect_rect` を行と列の二重のループにし、軸に沿った矩形の外の行は `fill(0)` で埋める。PopGroup は、Porter-Duff の合成の方式をループの外で分ける。
- `sofel-bitmap`：`convert_bitmap` と太字化は、行の長さをループの外で確かめ、画素の形式の分岐をループの外に出す。
- `sofel-inflate`：`adler32` は、剰余を5552バイトごとにまとめる。LZ77 の一致は、距離が長さ以上のとき `extend_from_within` でコピーする。

各項目は、同じランナーで変更の前後を交互に測る。
対象が短くならない項目は、取り込まない。

## 実装しないこと

- `unsafe` と `core::arch` の命令（[ADR 0169](0169-limited-unsafe-for-explicit-simd.md) で決める）。
- 浮動小数点の演算の順序と FMA の融合を変えること（[ADR 0026](0026-harfbuzz-rounding.md)）。
- CRC-32 の命令（PMULL、PCLMULQDQ）による高速化（[ADR 0169](0169-limited-unsafe-for-explicit-simd.md) の対象とする）。テーブルによる高速化は、この ADR の項目に足してよい。

## 不変条件

- I1: 書きかえた各関数の結果は、関数の定義域のすべての入力で、書きかえる前の結果に等しい（`mul_div255` の定義域は、引数が 0〜255 の組である）。
- I2: 書きかえた式（`mul_div255` のシフトの式、`u16` の乗算済みの変換、`Gray2` と `Gray4` の展開）は、入力の全組で、元の式に等しい。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `mul_div255` の `a`、`b` の 0〜255 の全組 | 元の式と同じ値 | I2 |
| 乗算済みの変換の色とアルファの 0〜255 の全組 | 元の式と同じ値 | I2 |
| PNG のフィルタ 0〜4、各ビットの深さ、幅1と16の倍数と半端な幅 | 書きかえる前と同じ画素 | I1 |
| 軸に沿った矩形と回転した矩形のクリップ、幅1の画像 | 書きかえる前と同じ画素 | I1 |
| 5552バイトの前後の長さの zlib、距離が長さより短い一致、等しい一致、長い一致 | 書きかえる前と同じ出力 | I1 |

## 受けいれ条件

- A1: 既存の適合テスト（FreeType のラスタライズ、カラー、ビットマップ、PNG、inflate）が通る。
- A2: 取り込む各項目で、同じランナーで交互に測った対象が短くなる。ほかの項目に、繰り返しの揺れを超える退行が無い。対象は、`bench/` の "bitmap data" と "COLRv0 raster" と、下のテスト設計で足す項目である。
- A3: `wasm32-unknown-unknown` でビルドでき、`wasm32-wasip1` のテストが通る。

## テスト設計

- I2：式ごとに、入力の全組を元の式と比べるテスト（`adr0168_i2_...`）。
- I1：書きかえる前の関数をテストの中に写して残し、表の入力と乱数の入力で比べるテスト（`adr0168_i1_...`）。
- A2：`bench/` に、PNG の展開、inflate、`render_color` による COLRv1 の描画（`intersect_rect` と PopGroup を通る経路、[ADR 0165](0165-reuse-color-rendering-work-area.md) と共通）の項目を足す。項目ごとに、変更の前、後、後、前の順に同じランナーで測り、結果をプルリクエストに書く。

## トレードオフ

- 速くなるかは、コンパイラの自動ベクトル化に頼る。ツールチェーンを上げたときに、ベクトル化が外れることがある。
- 項目ごとの計測とプルリクエストの手間がかかる。

## 参考文献

- [ADR 0003](0003-crate-layers.md)、[ADR 0004](0004-wasm-and-no-std.md)、[ADR 0006](0006-performance-measurement.md)、[ADR 0026](0026-harfbuzz-rounding.md)、[ADR 0169](0169-limited-unsafe-for-explicit-simd.md)
- [SIMD の調査](../research/2026-12-07-simd-opportunities.md)
