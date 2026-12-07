# ADR 0165: カラー描画の検証結果と作業領域を、呼び出し側が持つ値で再利用する

Status: accepted-pending

## 文脈

2026-12-06 の多様な文字種の計測で、COLRv1 の単体描画は HarfBuzz の47.350倍（1834.248 µs/ch 対 38.738 µs/ch）かかった。
原因は、グリフごとに COLR の表全体の構造検証をやり直していることである。
同じ計測で、カラー描画の一時確保が、混在条件の確保の大きな部分を占めた。

この ADR は、カラー描画の検証結果と作業領域を、呼び出し側が持つ値に入れて、グリフをまたいで再利用することを決める。

## 調査した事項

調べたのは main の `1be40c00`（2026-12-07）と、[多様な文字種の描画の調査](../research/2026-12-06-diverse-char-rendering/2026-12-06-268fe2e2/report-hb-ft-optimizations.md) である。

- `colr_raster::render` は、グリフごとに `sofel_color::Scratch::default()` を作る（`crates/sofel-glyph-render/src/colr_raster.rs:134`）。
  `Scratch` は COLRv1 の検証結果を表のポインタと長さを鍵に持つが（`crates/sofel-color/src/lib.rs:93-103`）、毎回作るので毎回外れる。
- `Colr::v1_fits`（`crates/sofel-read/src/colr.rs:1088`）は、すべての BaseGlyphPaint とすべての LayerPaint を根として走査する。
  結果はグリフによらず、表全体で決まる。
- `color_formats`（`crates/sofel-color/src/lib.rs:257`）は、`Scratch` を通さずに `v1_fits` を呼ぶ。
  SVG の経路（`crates/sofel-glyph-render/src/lib.rs:463`）も、毎回 `Scratch::default()` を作る。
- `PaintMask::intersect`（`crates/sofel-raster/src/paint_mask.rs:121`）は、呼ぶたびに画素の数の `(i64, i64)` の配列を確保する（`:134`）。
  カラーだけの6002文字の計測で571.83 MB（確保の53.1%）、混在の10万字の計測で151.72 MB を占めた（[ヒープ確保の調査](../research/2026-12-06-diverse-char-rendering/2026-12-06-268fe2e2/report-instruments-alloc-and-cpu.md)）。
- `colr_raster::render` は、クリップごとに親のマスクを複製し（`colr_raster.rs:204`、`:222`）、矩形のクリップでも全画素を調べる（`:87-106` の `intersect_rect`）。
  HarfBuzz は、軸に沿った矩形のクリップで、親のクリップも矩形のときだけ、マスクの配列を作らない（`src/hb-raster-paint.hh:44-46` の `is_rect`、`src/hb-raster-paint.cc:538-560`）。
- カラー描画の CBDT と sbix の画像は、`sofel_png::decode_for_paint`（`colr_raster.rs:182`）で展開し、ビットマップの経路は `sofel_png::decode`（`crates/sofel-bitmap/src/lib.rs:612`）で展開する。
  1枚ごとに、IDAT の連結（`crates/sofel-png/src/lib.rs:96`）、zlib の出力（`crates/sofel-inflate/src/wrappers.rs:36`）、行の作業領域（`crates/sofel-png/src/pixels.rs:155-156`）を確保する。
  混在の計測で、`sofel_inflate` は34.21 MB、`sofel_png` は30.75 MB を確保した。
- 依存の表では、`sofel-glyph-render` と `sofel-bitmap` は `sofel-png` に、`sofel-png` は `sofel-inflate` に依存してよい（`scripts/deps.txt:14`、`:48`、`:73`）。
- [ADR 0003](0003-crate-layers.md) は、内部可変性を使わず、キャッシュを呼び出し側が持つ明示的な値とし、公開の値はすべて `Send` と `Sync` を満たすと決めている（`docs/adr/0003-crate-layers.md:75-79`）。
- `render_color` の呼び出し側は、`sofel-glyph-render` の文字列の描画（`text.rs:142`）、C ABI（`crates/sofel-capi/src/lib.rs:4503`）、適合テストである。
  `bench/` の "COLRv1 paint" は `Scratch` を持ち回すので、`render_color` の経路を測っていない。

## 実装すること

- `sofel-glyph-render` に、カラー描画の作業領域の値 `ColorScratch` を足す。
  中に、`sofel_color::Scratch`（COLRv1 の検証結果）、マスクの配列の再利用の場所、PNG と zlib の展開の作業領域を持つ。
  値は呼び出し側が持ち、`Send` と `Sync` を満たす。
- COLRv1 の検証結果は、今と同じく表のポインタと長さを鍵にする。
  同じ `ColorScratch` を、解放したフォントの後に、同じ番地と長さに置いた別のフォントで使うことは、呼び出し側の責任で避ける（自動ヒンタの作業領域と同じ扱い、[ADR 0110](0110-hinted-loads-on-common-face.md)）。
  フォントを替えるときに検証結果を捨てる `clear` を `ColorScratch` に足す。
- `render_color` に、`ColorScratch` を受けとる形の関数を足す。
  今の `render_color` は、その場で `ColorScratch` を作って新しい関数を呼ぶ。
  文字列の描画と SVG の経路は、新しい関数を使い、`ColorScratch` を持ち回す。
- `color_formats` も、`sofel_color::Scratch` の検証結果を使う。
- `PaintMask::intersect` は、呼び出し側が渡す配列を使い、確保しない。
- 軸に沿った矩形のクリップで、親のクリップも軸に沿った矩形のときだけ、マスクの配列を作らずに矩形として持ち、交わりを矩形で求める（HarfBuzz と同じ条件）。
  それ以外のクリップは、今と同じくマスクの配列を使う。
- `sofel-png` と `sofel-inflate` に、呼び出し側が渡す作業領域を使う形の関数（`_into`）を足す。
  `ColorScratch` はカラー描画の経路で、`sofel-bitmap` のビットマップの経路は、呼び出し側が渡す PNG の作業領域で使う。
  依存の辺は足さない。
- C ABI に、`ColorScratch` のハンドル（作成と破棄）と、それを受けとるカラー描画の関数を足す。
  関数の名前と形は、実装のプルリクエストで `sofel.h` に `Rust:`、`HarfBuzz:`、`FreeType:` の行とともに書く。

## 実装しないこと

- 内部可変性や原子変数によるキャッシュ。
- COLRv1 の検証を、HarfBuzz のように描画中の循環検査に置きかえること。検証の内容は変えない。
- 出力の画素を変えること。

## 不変条件

- I1: 同じフォント、グリフ、設定で、`ColorScratch` を持ち回して描いた画素と誤りは、毎回新しい作業領域で描いた画素と誤りに等しい。
- I2: 表のポインタか長さが違うフォントの描画と、`clear` の後の描画では、前の検証結果を使わない。
- I3: 矩形として持つクリップの描画の画素は、マスクの配列を使う描画の画素に等しい。
- I4: `_into` の関数の結果は、今の関数の結果に等しく、渡した `Vec` の前の中身に依らない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| COLRv1、CBDT、sbix、SVG のフォントのグリフを交互に、同じ `ColorScratch` で描く | 毎回新しく描いた画素と誤りに等しい | I1 |
| 壊れた COLRv1 のフォントの後に正しいフォントを描く | それぞれの単独の結果に等しい | I1, I2 |
| 同じ表を `clear` の前後で描く | それぞれの単独の結果に等しい | I2 |
| 軸に沿った矩形、軸に沿った矩形の入れ子、回転した矩形を含む入れ子のクリップ | マスクの配列を使う描画と同じ画素 | I3 |
| 中身の残った `Vec` を渡す | 空の `Vec` と同じ結果 | I4 |

## 受けいれ条件

- A1: カラーの適合テスト（`gallery_colr_pixels`、`freetype_colr_raster`、`bitmap_color_paint`、`harfbuzz_color` など）が通る。
- A2: 同じランナーで変更の前後を交互に測り、`render_color` の経路の COLRv1、CBDT、sbix の単体描画が短くなる。COLRv0 と輪郭の描画に、繰り返しの揺れを超える退行が無い。
- A3: 公開の値が `Send` と `Sync` を満たし、`wasm32-unknown-unknown` でビルドできる。

## テスト設計

- I1、I2：同じ `ColorScratch` で複数のフォントとグリフを描き、毎回新しく描いた結果と比べるテスト（`adr0165_i1_...`、`adr0165_i2_...`）。
- I3：矩形のクリップをマスクの配列で描く版と比べるテスト（`adr0165_i3_...`）。
- I4：中身の残った `Vec` を渡すテスト（`adr0165_i4_...`）。
- A2：`bench/` に、`render_color` を `ColorScratch` で呼ぶ項目を足し、変更の前、変更の後、変更の後、変更の前の順に同じランナーで測る。

## トレードオフ

- 呼び出し側は、カラー描画の作業領域の値を持ち回す必要がある。今の関数は残すが、速さは得られない。
- C ABI にハンドルが1つ増える。
- 検証結果の鍵が表のポインタと長さなので、解放したフォントの番地に別のフォントが置かれた場合は、呼び出し側が `clear` するか新しい値を使う必要がある。代わりに、表の内容を鍵にする計算の手間が無い。

## 参考文献

- [ADR 0003](0003-crate-layers.md)、[ADR 0006](0006-performance-measurement.md)、[ADR 0110](0110-hinted-loads-on-common-face.md)、[ADR 0144](0144-cache-native-truetype-size-preparation.md)
- [多様な文字種の描画の調査](../research/2026-12-06-diverse-char-rendering/2026-12-06-268fe2e2/report-hb-ft-optimizations.md)、[ヒープ確保の調査](../research/2026-12-06-diverse-char-rendering/2026-12-06-268fe2e2/report-instruments-alloc-and-cpu.md)
- HarfBuzz 15.1.0 `src/OT/Color/COLR/COLR.hh`、`src/hb-raster-paint.hh`
