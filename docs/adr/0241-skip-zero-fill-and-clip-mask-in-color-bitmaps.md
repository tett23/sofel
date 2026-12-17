# ADR 0241: 非インターレース PNG と矩形クリップでのゼロ埋めとマスク配列の生成を省く

Status: accepted-pending

## 文脈

[ADR 0165](0165-reuse-color-rendering-work-area.md) は、カラー描画の作業領域を `ColorScratch` にまとめて再利用することを決め、COLRv1 の `render_color` を大きく短縮した。
しかし同じ ADR の受けいれ条件 A2 は、同じ経路の `CBDT` と `sbix` も基準 `a85d70ee` より短くなることを求めているが、CI の比較計測で `CBDT` と `sbix` の 3 フォントすべてが逆に長くなり失敗した（#577）。

原因を調べると、再利用するバッファに対する毎回の明示的なゼロ埋め、8 ビットパレット PNG の画素ごとの変換と 2 回目の乗算ループ、および矩形クリップでの全画素マスクのゼロ埋めと 255 埋めが余分な仕事を増やしていた。
この ADR は、非インターレース PNG での出力配列と作業行のゼロ埋め、8 ビットパレット PNG の事前展開表、および矩形クリップのマスク配列を省き、`CBDT` と `sbix` の退行を解消することを決める。

## 調査した事項

調べたのは main の `2a2da46e` と、issue #577 の比較記録（CI 実行 `49308263590` と `49308282637`）である。

- 実行 `49308263590`（`a85d70ee` 対 `65ef7a27`、固定 CPU 0 の `linux-arm64` ランナー）では、COLRv1 の 3 フォントが `-2.2%` から `-38.7%` 短縮した一方、`CBDT` と `sbix` の 3 フォントは `32px` と `96px` の両方で延びた。
  wasm では `extra/color-sbix` が `32px` で `+188.50` µs（`+6.2%`）、`96px` で `+184.95` µs（`+3.4%`）、`NotoColorEmoji.subset` が `32px` で `+104.30` µs（`+5.8%`）、`96px` で `+103.75` µs（`+3.3%`）、`noto_handwriting-sbix` が `32px` で `+89.90` µs（`+4.2%`）、`96px` で `+90.20` µs（`+2.5%`）延びた。
  native でも `NotoColorEmoji.subset` が `+17.20` µs（`+1.4%`）と `+19.55` µs（`+0.9%`）、`noto_handwriting-sbix` が `+18.90` µs（`+1.3%`）と `+20.90` µs（`+0.8%`）、`extra/color-sbix` が `+5.10` µs（`+0.2%`）と `+5.55` µs（`+0.2%`）延びた。
- 注目すべき点として、`32px` と `96px` は描画先の画素数 `n` が 9 倍異なるにもかかわらず、延びた絶対時間（`+188.50` 対 `+184.95` µs、`+104.30` 対 `+103.75` µs、`+89.90` 対 `+90.20` µs）は解像度に依らずほぼ一定である。
  つまり支配的な退行は `ppem` に依存しない PNG の展開側（`decode_for_paint_into`）に存在する。
- これら 3 フォントに埋め込まれた PNG（`NotoColorEmoji.subset` の 5 枚で `136x128` 計 `348,160` バイト出力、`extra/color-sbix` の 9 枚で `128x128` 計 `589,824` バイト出力、`noto_handwriting-sbix` の 6 枚で `128x128` 計 `393,216` バイト出力）を調べると、全 20 枚が 8 ビット深度、色型 `3`（パレット）、非インターレース（`interlace = 0`）であった。
- `crates/sofel-png/src/lib.rs:297-298` の `decode_pixels` は、[ADR 0165](0165-reuse-color-rendering-work-area.md) で元の `alloc::vec![0; header.output_bytes]` から `out.clear(); out.resize(header.output_bytes, 0);` に変わった。
  これにより、非インターレース PNG で直後に全画素が上書きされるにもかかわらず、毎回 `348` から `590` KB への `memset(0)` が走る。
- `crates/sofel-png/src/pixels.rs:156-159` の `Pass::draw` は、`current.clear(); current.resize(self.row_bytes, 0);` で毎回現在の行もゼロ埋めしているが、`unfilter`（`:282-308`）は行の全 `self.row_bytes` バイトを必ず上書きするため、ゼロ埋めが必要なのは 0 行目の前に参照する `previous` だけである。
- さらに `pixels.rs:212-216` の `copy_row`（[ADR 0168](0168-autovectorize-pixel-loops.md)）は色型 `6` と `2` のみ対応しており、色型 `3`（パレット）の全 20 枚は画素ごとに `Header::rgba`（`:168-196`）を呼んで RGBA を書いた後、`decode_with`（`crates/sofel-png/src/lib.rs:161-162`）の `premultiply_pixels` で同じ画素列をもう一度走査して BGRA 化と乗算を行っている。
- `crates/sofel-glyph-render/src/colr_raster.rs:402` は、`CBDT` と `sbix` が必ず使う `Clip::full(area)`（`Clip::Rect([0, 0, width, rows])`）に対して `clips.last()?.coverage(spare, area)?` を呼ぶ。
  `Clip::write_mask`（`colr_raster.rs:207-214`）は `spare` を `n` バイト `0` で埋めた直後に同じ `n` バイトを `255` で上書きし、`BgraImage::paint_bitmap`（`crates/sofel-raster/src/bitmap_paint.rs:62-67`）も画素ごとに `mask` を読む。

## 実装すること

すべて `#![no_std]` と `#![forbid(unsafe_code)]` を保ち、既存の出力画素とエラーを 1 ビットも変えない範囲で次を行う。

- `crates/sofel-png/src/lib.rs:297-314` と `crates/sofel-png/src/pixels.rs:146-267` で、非インターレース PNG（`!header.interlaced`、すなわちパスが `(0, 0, 1, 1)` の 1 回のみ）のときは、`out.clear(); out.reserve(header.output_bytes);` によって事前のゼロ埋めを省き、`Pass::draw` が上から行順に `out.extend_from_slice` などで直接画素を追記して `out.len() == header.output_bytes` を満たす。
  インターレース PNG（`header.interlaced`）のときだけ従来どおり `out.clear(); out.resize(header.output_bytes, 0);` を使う。
- `crates/sofel-png/src/pixels.rs:156-159` で、`current` については `clear()` とゼロ埋めをせず、`if current.len() < self.row_bytes { current.resize(self.row_bytes, 0); }` として先頭 `self.row_bytes` バイトを `unfilter` に渡す（`previous` だけを従来どおり `clear(); resize(..., 0)` にする）。
  これにより、すでに十分な長さを持つ再利用済みの `Scratch` では `current` のゼロ埋めが 0 回になる。
- `crates/sofel-png/src/pixels.rs` の 8 ビット色型 `3`（パレット）について、行ループの前に `palette` と `transparency` から最大 256 項目（各 4 バイト）の色変換表を作り、必要な場合はその表の段階で乗算済み BGRA（`decode` 用と `decode_for_paint` 用）へ変換しておく。
  画素ループはインデックス範囲検査を済ませてこの小表を引くだけとし、その後の画素単位の `Header::rgba` 呼び出しと `premultiply_pixels` の 2 周目の走査を省く。
  不正なパレット番号が出た場合は従来どおり `Error::Invalid` を返す。
- `crates/sofel-raster/src/bitmap_paint.rs` に軸に沿った矩形範囲 `[usize; 4]` をクリップとして描画する `BgraImage::paint_bitmap_rect`（既存 `paint_bitmap` と内部のサンプリングと合成のヘルパーを共有し、重複を書かない）を追加し、矩形の内側では定数被覆 `alpha = 255` を用いてマスク参照と乗算 `mul(c, 255)`（すべての `u8` で `c` に等しい）を省く。
- `crates/sofel-glyph-render/src/colr_raster.rs:401-406`（`PaintCommand::Image`）および `:468-513`（`PaintCommand::Fill`）で、`clips.last()` が `Clip::Rect(rect)` のときは `Clip::coverage(spare, area)` による `spare` のゼロ埋めと 255 埋めを行わず、直接 `paint_bitmap_rect` または矩形範囲 `[x0..x1, y0..y1]` への塗りつぶしと合成を実行する。
- [docs/specifications/rendering.md](../specifications/rendering.md) の `PNGの読み書き` の項（`:144`）およびカラー描画の項に、この ADR へのリンクとともに非インターレース時のゼロ埋め省略と矩形クリップ時の直接描画を追記する。

## 実装しないこと

- `unsafe` コード（`Vec::set_len` や生ポインタ書き込み）の導入。
- `Scratch` や `ColorScratch` の公開フィールドや公開 API の破壊、あるいは `decode_into` の前状態への非依存性（[ADR 0165](0165-reuse-color-rendering-work-area.md) I4）の変更。
- PNG の復号出力やカラーグリフの画素値の 1 バイトでも異なる変更。

## 不変条件

- I1: 任意の色型、ビット深度、インターレース有無、フィルタの PNG について、新しい `decode`、`decode_into`、`decode_for_paint`、`decode_for_paint_into`、`decode_rgba`、`decode_rgba_into` の出力とエラーは、元の実装の出力とエラーにバイト単位で一致し、渡した `Scratch` と出力 `Vec` の前の中身に依らない。
- I2: `Clip::Rect` の直接描画による `PaintCommand::Image` と `PaintCommand::Fill` の出力画素とエラーは、`Clip::write_mask` で作ったマスク配列を渡す場合とバイト単位で一致する。
- I3: 非インターレース PNG の復号および `Clip::Rect` での `render_color_with` は、十分な容量を持つ再利用済みバッファに対して、出力配列 `out`、作業行 `current`、およびクリップ用作業配列 `spare` へのゼロ埋めを行わない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 全 15 種の `(color, depth)` とインターレース `0` および `1` の有効な PNG | 元の `decode`、`decode_for_paint`、`decode_rgba` と同じ画素とエラー | I1 |
| ゴミ値を入れた大きい `image.bgra` と `Scratch` を渡した後の小さな非インターレース 8 ビット色型 `3` PNG | ゴミ値に依存せず正しい出力を返し、範囲外のパレット番号は `Error::Invalid` | I1, I3 |
| `Clip::full` と部分矩形 `Clip::Rect` を持つ `PaintCommand::Image` と `PaintCommand::Fill` | マスク配列経由の描画と画素が一致し、`spare` を使わない | I2, I3 |
| `NotoColorEmoji.subset`、`extra/color-sbix`、`noto_handwriting-sbix` を `render_color_with` で描く | 変更前の `render_color` および `a85d70ee` と画素が一致し、両者より短い | I1, I2 |

## 受けいれ条件

- A1: 新規 `adr0241_i1_...` から `adr0241_i3_...`、および既存の `sofel-png`（`into`、`pixels`、`adr0168`）、`sofel-bitmap`、`sofel-conformance`（`color_scratch`、`bitmap_color_paint`、`gallery_colr_pixels`、`harfbuzz_color`）のテストがすべて通る。
- A2: 同じ CI ランナー（`scripts/bench-compare.sh`）の `--filter render_color raster` で、基準 `a85d70ee`（[ADR 0165](0165-reuse-color-rendering-work-area.md) 導入前）対実装版を交互に測り、`COLRv1` に加えて `NotoColorEmoji.subset`、`extra/color-sbix`、`noto_handwriting-sbix` の `32px` と `96px` が native と wasm の両方で短縮する。
  また、[ADR 0168](0168-autovectorize-pixel-loops.md) の "PNG decode" と "PNG decode strikes" も退行しない。
- A3: `cargo clippy`、`wasm32-unknown-unknown` ビルド、および `wasm32-wasip1` のテストが通り、`#![forbid(unsafe_code)]` を保つ。

## テスト設計

- I1：`crates/sofel-png/tests/adr0241.rs` に、全 15 種の `(color, depth)`、非インターレースとインターレース、パレット境界（`255` 超過、`palette` 未満の欠損）、および前状態として異なる長さの非ゼロ値を入れた再利用バッファを渡して変更前実装と一致を確かめる `adr0241_i1_png_decode_matches_reference_with_dirty_buffers` を足す。
- I2：`crates/sofel-glyph-render`（または `crates/sofel-conformance/tests/color_scratch.rs`）に、`Clip::Rect`（全領域、部分矩形、空矩形、変換付き bitmap）で `paint_bitmap_rect` と `Fill` が `write_mask` 経由と画素一致することを確かめる `adr0241_i2_rect_clip_matches_mask_clip` を足す。
- I3：`crates/sofel-png` と `crates/sofel-glyph-render` の単体テストで、事前確保した再利用バッファ（`spare` 空のまま変更されないこと、非インターレース時に `out` 容量の再確保が起きないこと）と、[ADR 0165](0165-reuse-color-rendering-work-area.md) の全グリフ画素一致（`NotoColorEmoji.subset`、`extra/color-sbix`、`noto_handwriting-sbix`）を確かめる `adr0241_i3_reused_buffers_avoid_spare_and_reallocation` を足す。
- A2：`scripts/bench-compare.sh` で `a85d70ee` 対実装版の `render_color raster`、および直前 main 対実装版の `PNG decode` を測り、`docs/benchmarks/` に記録して issue #577 の再計測に繋げる。

## トレードオフ

- `Pass::draw` に非インターレースと 8 ビットパレット用の分岐が加わるが、小規模なヘルパーで共通化でき、8 ビットパレット（`sbix` と `CBDT` の標準形式）の展開と矩形クリップが最も高速になる。
- 非インターレース PNG で行途中に不正データが見つかると、`out` は途中行まで書かれた長さになる。
  ただしエラー時に `image` の内容が未規定であることは `decode_into` の契約（`crates/sofel-png/src/lib.rs:56`）にすでに明記されており、`Ok(())` のときは必ず全画素が正しく書かれる。

## 参考文献

- [ADR 0165: カラー描画の検証結果と作業領域を、呼び出し側が持つ値で再利用する](0165-reuse-color-rendering-work-area.md)
- [ADR 0168: 画素と展開のループを、unsafe を使わずに自動ベクトル化できる形に書きかえる](0168-autovectorize-pixel-loops.md)
- `crates/sofel-png/src/lib.rs:54-67, 145-165, 297-315`
- `crates/sofel-png/src/pixels.rs:85-268`
- `crates/sofel-glyph-render/src/colr_raster.rs:193-250, 348-513`
- `crates/sofel-raster/src/bitmap_paint.rs:14-107`
- issue #577 の CI 比較実行 `49308263590`、`49308282637`
