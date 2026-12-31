# ADR 0439: COLRv0 合成、ラスタライズゼロ埋め、直接走査、および COLRv1 テープ実行の固定費を削減する

Status: accepted-pending

## 文脈

Wave 4 完了時点の `origin/main`（`faf265cb` および `6ff5f3c9`、fat LTO）における計測では、`COLRv0` と `COLRv1` に FreeType 比 `0.50` 前後の境界項目が 5 件残っている。
具体的には、`TwemojiMozilla.subset` の `COLRv0 raster 12px` が `0.526`、`24px` が `0.525`、`test_glyphs-glyf_colr_1` の `COLRv0 raster 48px` が `0.501`、`extra/color-cff` の `COLRv1 paint` が `0.504`、`test_glyphs-glyf_colr_1` の `COLRv1 paint` が `0.500` である（[HB/FT 2x 計測記録](../benchmarks/2026-12-31-hb-ft-2x-wave1-to-wave4.md)）。

これらの遅延は、初層合成でのスタック経由二重コピー、ラスタライズ開始時の無条件ゼロ埋め、COLRv0 層ループ内の重複パレットと倍率の解決、直接ラスタライズとデルタ走査での分岐と直列依存、COLRv1 描画マスク生成での冗長な `255` 埋め、および COLRv1 テープ実行時の非可変かつ不透明な経路の汎用分岐に起因する。
本 ADR は、`#![forbid(unsafe_code)]` の制約（SIMD カーネルを納める `sofel-simd` の `core::arch` 呼び出しを除く）、先行 PR #661（`6ff5f3c9`）との非競合境界、および [root ADR 0055](0055-rewrite-cli-color-rendering.md) I3 の本体輪郭検証をすべて保ったまま、これら 6 箇所の固定費を削減する設計を決める。

## 調査した事項

対象コード（`6ff5f3c9`）と `wave4-color.tsv`（`faf265cb` による計測）から、次の事実を確認した。

- `crates/sofel-raster/src/blend.rs:189-201`: `blend_layer` の初層高速経路は、`dst.pixels` を確保した上で 256 バイトのスタック配列 `buf` をゼロ初期化し、64 画素ずつ `sofel_simd::blend_bgra_first_row` で `buf` へ書いた後に `dst.pixels.extend_from_slice` でコピーしている。
また後続層（`blend.rs:282-298`）は、`ox == 0` かつ `pitch == src_pitch * 4` で全行が連続している場合も行単位ループで `blend_row` を呼んでいる。
- `crates/sofel-raster/src/lib.rs:1420-1421, 1578-1579`: `begin_placed` と `render_box` は毎回 `self.pixels.clear(); self.pixels.resize(w * h, 0);` を実行している。
しかし `scale != 1 && !fold_rows_in_band` の複数バンド経路（`lib.rs:1832-1836, 1924-1930`）は全画素を上書きし、`sweep_touched`（`lib.rs:2054-2331`）は未接触行と余白だけをゼロ埋めすれば済む。
ただし `self.reference == true` の `sweep_full`（`lib.rs:2022`）は `self.pixels` を加算先として読むため事前ゼロ埋めが要る。
- `crates/sofel-glyph-render/src/lib.rs:619-658` および `crates/sofel-read/src/cpal.rs:127-133`: `render_colr_v0_with` は [root ADR 0055](0055-rewrite-cli-color-rendering.md) I3（`crates/sofel-cli/tests/glyph_color.rs:141, 211` の `adr0055_i3_gray_fallback`）を満たすため、`colr_layer_range_from` の前に `outlines.load(glyph, ...)` を呼ぶ。
一方、その後の層ループ内では、層ごとに `render` が `Scale::pixels(font, ppem, ppem)`（`div_fix` 除算を含む）を再計算し、`layer_color` が `cpal.color(selected, entry)` を毎回呼んでいる。
また `Cpal::palette` は `first_color_record` を二重に引いている。
- `crates/sofel-glyph-render/src/colr_raster.rs:827-860` および `crates/sofel-raster/src/paint_mask.rs:169-354`: `PushClipGlyph` と `FillGlyph` は `clips.last()?.write_mask(&mut mask, area)` で `mask` をゼロ埋めした後に矩形領域を `255` で埋め、直後に `paint_mask.intersect_bounded` で領域外を `0` で上書きし領域内に `(255 * cov + 255) >> 8 == cov` を乗算している。
- `crates/sofel-color/src/lib.rs:121-161`、`crates/sofel-color/src/palette.rs:146-180`、および `crates/sofel-color/src/v1.rs:820-1001, 1537-1548`: `ColrFitsCache::get_or_insert` は同一フォントへの連続呼び出しでも毎回 16 スロット探索と `next_stamp()` 更新を実行している。
`execute_tape` は非可変フォントでも `delta.eval` 判定を通し、不透明（`alpha == 1.0`）の色でも `colors.solid` 内で浮動小数点比較と `round_byte` 分岐を通している。
- `crates/sofel-glyph-render/src/lib.rs:279-309`、`crates/sofel-raster/src/direct.rs:69-225, 311-418, 444`、および `crates/sofel-simd/src/aarch64.rs:438-467`: `render_loaded` は空輪郭でも `raster.clear()`、`render_points`、`begin_placed`、および `decompose` を通している。
`direct.rs` の `Canvas::line` は 1 境界だけ跨ぐ線分（`steps == 1`）でも `walk` の 2 除算とループに入り、`Canvas::conic` は `d <= 256`（1 分割 `k == 1`）でも `d / 65` 除算と 64 ビットループを回し、`OutlinePoints::draw` は通常倍率（`multiplier == 1`）でも全点に乗算を残している。
また `direct.rs:444` は `stride = sw.wrapping_add(9) & !7`（余白最大 9 バイト）で `aarch64::sweep_deltas_inner` を呼ぶが、`sweep_deltas_inner` は 1 行ずつ処理するため、8 画素ごとの `carry` 依存鎖が 1 本に直列化している。
- 先行 PR #661（`6ff5f3c9`）は `crates/sofel-color/src/lib.rs` の `PaintScratch` と `painted_extents` 周辺、`paint.rs` の `paint_colr` 周辺、`v1.rs` の `paint` 引数部、ならびに `index.rs` と `extents.rs` を変更しており、上記の `ColrFitsCache`、`palette.rs`、および `execute_tape` 本体はそれらと行が重ならない。

## 実装すること

### 1. `blend_layer` の直接書き込みと連続スライス合成

`crates/sofel-raster/src/blend.rs` の `blend_layer` において、初層高速経路（`dst.pixels.is_empty()` かつ `bgra[3] != 0` かつ `src.pixels` が全行を満たす場合）は `dst.pixels.resize(total, 0)` の後に `sofel_simd::blend_bgra_first_row(src_all, &mut dst.pixels, bgra)` を 1 回だけ呼び、スタック `buf` とチャンク単位の `extend_from_slice` を廃する。
後続層についても、`ox == 0` かつ `pitch == src_pitch * 4` で全行が連続するときは、行ループの代わりに 1 回の `blend_row` 呼び出しで全画素を合成する。

### 2. ラスタライズ出力バッファの冗長ゼロ埋め削減

`crates/sofel-raster/src/lib.rs` の `begin_placed` と `render_box` において、`!self.reference` のときは `self.pixels` を `w * h` へ `resize` または `truncate` するだけにとどめ、事前ゼロ埋めを省く（`self.reference` 時のみ `self.pixels.fill(0)` を維持する）。
あわせて `sweep_touched` は、空行（`lo > hi` または全サブ行が `lo > hi`）、左右の未接触余白（`pre` と `tail`）、および疎行 `sweep_row` の前段（`dst.fill(0)`）を明示的にゼロ埋めし、被覆済み画素の二重書き込みを防ぐ。

### 3. `render_loaded` 空輪郭の早期返却、`render_colr_v0_with` の事前解決、および `Cpal::palette` 整理

`crates/sofel-glyph-render/src/lib.rs` の `render_loaded` では、`scratch.points().is_empty() && scratch.contour_ends().is_empty()` のときに `raster.clear()` と後段のラスタライズを省き、空の `Bitmap` を即座に返す。
`render_colr_v0_with` では、[root ADR 0055](0055-rewrite-cli-color-rendering.md) I3 を保つため `outlines.load(glyph, scale, scratch)` を `colr_layer_range_from` の前にそのまま残す。
層ループの前で `Scale::pixels(font, ppem, ppem)` と解決済みパレットスライス（`Palette::Font` なら `cpal.palette(selected)`、`Palette::Custom` ならスライス）を 1 回だけ求め、層スライス `colr.layer_records().get(range)` を直接走査し、内部補助 `render_scaled` で各層を描画する。
`crates/sofel-read/src/cpal.rs` の `Cpal::palette` は `first_color_record` を 1 回だけ引く形に改める。

### 4. `PaintMask::intersect_rect_bounded` による矩形クリップ直描き

`crates/sofel-raster/src/paint_mask.rs` に公開メソッド `PaintMask::intersect_rect_bounded` を追加し、矩形クリップ領域 `[rx0, ry0, rx1, ry1]` に対して事前 `255` 埋めと乗算なしで直接マスク `out`（`n` バイトへ `resize` または `truncate`）へ書き込む。
`crates/sofel-glyph-render/src/colr_raster.rs` の `PushClipGlyph` と `FillGlyph` は、`clips.last()` が `Clip::Rect(rect)` のときに `write_mask` を省いて `intersect_rect_bounded` を呼ぶ。

### 5. `ColrFitsCache` 直近キャッシュ、`Colors::solid_opaque`、および `execute_tape` 特殊化

`crates/sofel-color/src/lib.rs` の `ColrFitsCache` に直近ヒット位置 `last: usize` を持たせ、同じ `(ptr, len)` が連続したときは 16 スロット走査と `next_stamp()` を通さずに即座に `fits` を返す。
`crates/sofel-color/src/palette.rs` に不透明度 `1.0` 専用の `Colors::solid_opaque` を追加する。
`crates/sofel-color/src/v1.rs` の `execute_tape` を `const HAS_DELTAS: bool` で特殊化し、非可変フォント（`delta.active == false`）では `delta.eval` をコンパイル時に消し、`alpha == 1.0`（`F2Dot14(0x4000)`）の単色塗りおよびストップ色では `Colors::solid_opaque` を使う。

### 6. `direct` 経路の 1 ステップ線分、1 分割二次曲線、倍率特殊化と 2 行並列デルタ走査

`crates/sofel-raster/src/direct.rs` において、`Canvas::line` は `ex1 == ex2 && ey1 == ey2` と `dx == 0` の次に `steps == 1`（水平 1 境界跨ぎと垂直 1 境界跨ぎ）をそれぞれ単一除算の直接経路へ分岐し、`walk` では `u32::MAX.wrapping_div(adx.max(1))` と `u32::MAX.wrapping_div(ady.max(1))` を用いる。
`Canvas::conic` は `d <= 256` で `d / 65` 除算を省き、`64 < d <= 256` のときだけ中点 `(x1 + (ax >> 2), y1 + (ay >> 2))` へ 1 本描いてから終点へ進む。
`OutlinePoints::draw` は `draw_inner<const MUL_ONE: bool>` へ分け、`multiplier == 1` での乗算を省く。
`direct.rs` の呼び出し側は `stride = sw.wrapping_add(9) & !7` のため行 0 の余白が最大 9 バイトとなるが、`crates/sofel-simd/src/aarch64.rs` の `sweep_deltas_inner` 自体は `width >= 16 && stride >= 24 && stride <= width.saturating_add(16)` の条件で最大 16 バイト余白まで 2 行同時走査を許可する。
その 2 行同時走査では、行 0 の余白と重なり得る行 1 の先頭 2 チャンク（16 バイト）だけをレジスタに保持して行 0 の完了後に書き出すことで、2 本の `carry` 依存鎖を並列に実行する。
奇数行の余り 1 行、狭幅（`width < 16` または `stride < 24`）、および `stride > width.saturating_add(16)` の呼び出しでは従来の 1 行走査を使う。

## 実装しないこと

- `render_colr_v0_with` における `outlines.load(glyph, ...)` の削除や `colr_layer_range_from` 以降への遅延（[root ADR 0055](0055-rewrite-cli-color-rendering.md) I3 違反となるため）。
- `crates/sofel-color/src/lib.rs` の `painted_extents` と `painted_extents_known`、`paint.rs`、`v1::paint` の引数、ならびに `index.rs` と `extents.rs` の変更（PR #661 `6ff5f3c9` の境界を維持するため）。
- `crates/sofel-raster`、`crates/sofel-glyph-render`、`crates/sofel-color`、および `crates/sofel-read` に `unsafe` コードを追加すること、ならびに新規外部クレート依存を追加すること（`crates/sofel-simd` は [root ADR 0169](0169-limited-unsafe-for-explicit-simd.md) のとおり既存の `core::arch` SIMD カーネル範囲のみに留める）。

## 型とデータ構造

`ColrFitsCache`（`crates/sofel-color/src/lib.rs`）に非公開フィールド `last: usize` を追加し、`PaintMask::intersect_rect_bounded`（`crates/sofel-raster/src/paint_mask.rs`）と `Colors::solid_opaque`（`crates/sofel-color/src/palette.rs`）を追加する。
既存の公開 API シグネチャは変えない。

```rust
// crates/sofel-color/src/lib.rs
pub(crate) struct ColrFitsCache {
    entries: [Option<ColrFitsEntry>; COLR_FITS_SLOTS],
    clock: u32,
    last: usize,
}

// crates/sofel-raster/src/paint_mask.rs
impl PaintMask {
    pub fn intersect_rect_bounded(
        &self,
        left: i32,
        top: i32,
        width: usize,
        rows: usize,
        rect: [usize; 4],
        out: &mut Vec<u8>,
        cells: &mut MaskCells,
        budget: &mut usize,
    ) -> Option<Option<[usize; 4]>>;
}
```

## 不変条件

- I1: 任意の `dst`（空、再利用済み容量あり、既描画、透明背景）と `src` および `bgra` 入力において、`blend_layer` の出力寸法、原点、および全画素値は変更前と一致する。
- I2: 任意の輪郭と `PixelBox` および `RenderOptions`（空、`SingleBand`、`MultiBand`、`overlap` 有無、`reference` 有無、疎行を含む）において、`Rasterizer::begin_placed`、`render`、および `render_placed` の出力 `Bitmap` は変更前および `set_reference_sweep(true)` の基準結果と全画素一致する。
- I3: 任意のフォント、字形、パレット、前景、および `ppem` において、`render_colr_v0` と `render_color` は [root ADR 0055](0055-rewrite-cli-color-rendering.md) I3（`COLRv0` 層が存在しても本体輪郭ロード失敗時は `Err`）を満たした上で、出力種別、寸法、原点、全画素値、および `Cpal::palette` の返り値が変更前と一致し、空輪郭に対する `render_loaded` は空の `Bitmap` を返す。
- I4: 任意の `PaintMask`、配置 `(left, top, width, rows)`、および矩形 `rect` において、`PaintMask::intersect_rect_bounded` が返す境界ボックスと `out` 全バイトは、`Clip::Rect(rect).write_mask` の後に `PaintMask::intersect_bounded` を呼んだ結果と一致する。
- I5: 任意の `COLR` テーブル、可変座標、および `PaintOptions`（`Palette::Font`、`Palette::Custom`、範囲外パレット、ならびに不透明と半透明の `alpha`）において、`ColrFitsCache`、`Colors::solid_opaque`、および `HAS_DELTAS` で特殊化した `execute_tape` が返す判定と描画命令列は変更前と一致する。
- I6: 任意の `OutlinePoints`（`steps == 1` の 4 象限線分、`64 < d <= 256` の二次曲線、`multiplier == 1, 4`）および `sweep_deltas` 入力（幅 `0..=65`、偶数および奇数行数、`stride` 余白、ならびに `FillRule` 双方）において、`render_points` と `aarch64::sweep_deltas` は `set_reference_sweep(true)` および `scalar::sweep_deltas` と全画素およびセルゼロ化が一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 初層描画（幅 64 境界前後、非整列、`alpha == 0`）、後続連続幅層、拡張あり層 | `blend_layer` の寸法、原点、および全画素が従来結果と一致する | I1 |
| 空箱、単一および複数バンド、`overlap=true`（`fold_rows_in_band` と非畳み込み双方）、非ゼロ先行バッファ、`reference=true` | 非ゼロ先行バッファでも全画素が基準ラスタと一致する | I2 |
| 有効 COLRv0 層（本体正常と本体破損）、層なし、層描画失敗、`Palette::Font` と `Custom` と範囲外、空輪郭 | 本体破損で `Err` を返し、空輪郭は空 `Bitmap`、他の全例で変更前と一致する | I3 |
| 全面矩形、部分矩形、空矩形、境界クリップ、`edges` 空の `PaintMask`、非ゼロ既存 `out` | `intersect_rect_bounded` が `write_mask` と `intersect_bounded` の組み合わせと一致する | I4 |
| 16 件超の `COLR` 切替、同一テーブル連続呼び出し、非可変と可変、`alpha = 1.0, 0.5, 0.0` | `v1_fits`、`solid_opaque`、および `execute_tape` が従来と同一の命令列を返す | I5 |
| 4 象限の `steps == 1` 線分、`64 < d <= 256` 二次曲線、幅 `>= 16` の偶数および奇数行、広幅と狭幅 | 基準ラスタおよび `scalar::sweep_deltas` と全画素およびゼロ化が一致する | I6 |

## 受けいれ条件

- A1: 「テスト設計」で追加するテスト（`adr0439_i1` から `adr0439_i6`）と関連クレート（`sofel-simd`、`sofel-raster`、`sofel-glyph-render`、`sofel-color`、`sofel-read`、および `sofel-cli` の `glyph_color`）の全テストが `CARGO_INCREMENTAL=0 cargo +1.99 test` で通過し、`sh scripts/ci/count-test-skips.sh` が `0` を返すこと。
- A2: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-simd -p sofel-raster -p sofel-glyph-render -p sofel-cli -p sofel-color -p sofel-read --all-targets -- -D warnings`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `adr-guard`（`check-status`、`check-numbers`、`links`、`check-range --allow-status 6ff5f3c9 HEAD`）がすべて通過すること。
- A3: `fat` LTO 構成で `sofel-bench --once --testdata target/testdata` が通過し、`COLRv0`、`COLRv1`、`color glyph extents`、および `raster` の対計測で `TwemojiMozilla.subset | COLRv0 raster 12px/24px`、`test_glyphs-glyf_colr_1 | COLRv0 raster 48px`、`extra/color-cff | COLRv1 paint`、および `test_glyphs-glyf_colr_1 | COLRv1 paint` のすべてでサイクル比（FT 比）が `<= 0.50` かつ有意な退行なしとなること。

## テスト設計

- `adr0439_i1_blend_first_and_contiguous_layer_match_reference`（`crates/sofel-raster/src/blend.rs`）: 初層（幅 `1, 7, 63, 64, 65, 130`、`alpha = 0, 128, 255`、再利用済み容量の空 `BgraImage`）および `ox == 0` 連続幅の第 2 層で `blend_layer` の結果が従来の行ループ参照実装と全画素一致することを確かめ、拡張を含む層や非ゼロ `ox` は `blend.rs` の既存テストで検証する。
- `adr0439_i2_begin_placed_and_render_box_dirty_buffer_parity`（`crates/sofel-raster/src/lib.rs`）: `128x128` の非ゼロ画素で出力バッファを汚した後に同一 `Rasterizer` で `begin_placed`（空箱、`SingleBand`、`overlap=true` の畳み込みと `MultiBand` 非畳み込み、`320x48` 疎行）を描画し、`set_reference_sweep(true)` と全画素一致することを確かめ、`render_box` 経路は既存の `sofel-raster` テストで検証する。
- `adr0439_i3_colr_v0_preserves_adr0055_and_palette_lookup`（`crates/sofel-glyph-render/tests/colr_v0.rs`）: COLRv0 層ありで本体輪郭が壊れた字形が `Err` を返すこと（[ADR 0055](0055-rewrite-cli-color-rendering.md) I3）、`Palette::Font`（正常 `1` と範囲外 `9`）と `Palette::Custom`、および `render_loaded` の空輪郭即時返却を確かめ、層失敗フォールバック、前景色 `0xFFFF`、および `Cpal::palette` の全境界は `colr_v0.rs` と `crates/sofel-read/src/cpal.rs` の既存テストで検証する。
- `adr0439_i4_paint_mask_intersect_rect_bounded_matches_write_mask`（`crates/sofel-raster/src/paint_mask.rs`）: 全面矩形、部分矩形、空矩形、右下部分矩形、空の `PaintMask`、および非ゼロ先行 `out` バッファに対し、`intersect_rect_bounded` が `write_mask` と `intersect_bounded` の組み合わせと境界ボックス、予算、および全バイト一致することを確かめ、非単位変換クリップは `colr_raster.rs` の既存テストで検証する。
- `adr0439_i5_v1_tape_opaque_and_delta_parity`（`crates/sofel-color/src/v1.rs`）および `adr0439_i5_colr_fits_last_hit_and_v1_tape_specialization_parity`（`crates/sofel-color/tests/adr0253_color.rs`）: `delta.active = false` における不透明（`alpha = 1.0`）および半透明（`alpha = 0.5`）単色の命令列一致と、同一テーブル連続反復後の 17 件目切替における `ColrFitsCache` の LRU 挙動を確かめ、可変フォント（`delta.active = true`）およびグラデーションストップは `crates/sofel-color/src/v1.rs` と `crates/sofel-color/tests/color.rs` の既存テストで検証する。
- `adr0439_i6_direct_steps_one_conic_and_paired_sweep_match_reference`（`crates/sofel-raster/tests/points.rs`）: 4 象限の `steps == 1` 線分、`64 < d <= 256` の二次曲線、`overlap = false` と `true`、`FillRule::NonZero` と `EvenOdd`、および幅 `>= 16` の偶数および奇数行（`21x9`、`24x11`、`33x12`）で `render_points` が基準ラスタと全画素一致することを確かめ、幅 `0..=20` と `31..=65` の `stride` 余白とセルゼロ化は既存の `adr0402_i3_delta_sweeps_match_scalar` と `adr0402_i1_random_outlines_match_the_pen` で検証する。

## トレードオフ

- `begin_placed` と `render_box` での事前ゼロ埋めを省く代わりに、`sweep_touched` の空行と余白の分岐で明示的に `fill(0)` を呼ぶ。
処理の分岐がわずかに増えるが、被覆済み領域への二重書き込みが消え、大きい輪郭や複数層の描画で記憶帯域を節約できる。
- `execute_tape` を `HAS_DELTAS` で特殊化し、`OutlinePoints::draw` を `MUL_ONE` で特殊化することでコードサイズがわずかに増えるが、非可変フォントの変分評価および不透明度丸め分岐と通常倍率の乗算が消える利得が上回る。
- `sweep_deltas_inner` が `width >= 16` で 2 行先読みを行うため行 1 の先頭 16 バイトを一時的にレジスタへ保持するが、`carry` 依存鎖が 2 倍の並列度で進み、48px 以上の全字形でサイクル数を削減できる。

## 参考文献

- [ADR 0055: CLI の COLRv0 描画処理を独自に書き直し、MIT を維持する](0055-rewrite-cli-color-rendering.md)
- [ADR 0169: 明示的な SIMD の命令のために、unsafe を一つのクレートに限って許す（ADR 0003 の修正）](0169-limited-unsafe-for-explicit-simd.md)
- [ADR 0430: 色つき字形と字形名の重複探索、不要輪郭ロード、および合成バッファ再確保を削減する](0430-reduce-color-and-glyph-name-lookup-overhead.md)
- [ADR 0431: COLRv0 の SIMD 行合成、初層高速経路、および CFF 文字列索引の直接参照](0431-simd-bgra-blend-and-cff-string-lookup.md)
- [HB/FT 2x 計測記録: Wave 1 から Wave 4](../benchmarks/2026-12-31-hb-ft-2x-wave1-to-wave4.md)
