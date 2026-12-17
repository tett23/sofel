# ADR 0245: ColorScratch に PaintMask と記録コマンド領域を保持し COLRv1 の再確保を省く

Status: accepted-pending

## 文脈

[ADR 0165](0165-reuse-color-rendering-work-area.md) により、呼び出し側が `ColorScratch` を渡す `render_glyph_color_with` や `render_color_with` では、`Colr::v1_fits` のテーブル単位検査やマスクの `MaskCells`、グループ画像バッファなどが再利用できるようになった。
しかしプロファイル調査（[allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md) 優先度4）により、COLRv1 描画は `ColorScratch` を再利用している最中でも、グリフごとと命令ごとに非常に多くのヒープ再確保を残していることが分かった。

具体的には、`color/colrv1_noto_emoji/render_color_with_32px`（512 グリフ）では `37,179` 回の確保イベントと `28.40 MB`（96 px では `43,450` 回、および `46.87 MB`）が発生し、`ktav/render_glyph_color/noto_colrv1_200_cached` でも `200` グリフだけで `1,841` 回（`1.66 MB`）の確保が起きている。
そのうち `88%` 超がラスタライザの `PaintMask::new`（[colr_raster.rs](../../crates/sofel-glyph-render/src/colr_raster.rs#L428)）内部における `edges: Vec<Edge>` の確保と成長再確保であり、`ktav` の CPU サンプルでも `56%` 超が `PaintMask` の構築とエッジ生成に費やされている。
さらに `colr_raster::draw`（[colr_raster.rs](../../crates/sofel-glyph-render/src/colr_raster.rs#L321)）が毎回 `Recording::new()` を呼んでコマンド列（`commands: Vec<PaintCommand<'a>>`）とグラデーション停止色（`stops: Vec<ColorStop>`）を新規確保して破棄している。

本 ADR は、`sofel-raster` の `PaintMask` と `sofel-glyph-render` の `colr_raster::Work` および描画コマンド記録を `ColorScratch` へ統合して再利用し、COLRv1 連続描画時の `edges`、および `Recording`、および `Work` の確保をほぼゼロにする設計を決める。

## 調査した事項

対象箇所の構造と生存期間制約は次のとおりである。

- `crates/sofel-glyph-render/src/lib.rs`: `ColorScratch`（`L450-L462`）はライフタイム引数を持たない公開構造体であり、`sofel_color::Scratch`、`colr_raster::Work`、`sofel_png::Scratch`、`sofel_png::Image` を保持する。
- `crates/sofel-glyph-render/src/colr_raster.rs`:
  - `Work`（`L255-L263`）は `clips`、`matrices`、`groups`、`masks`、`layers`、`spare`、`cells: MaskCells` を保持するが、`PaintMask` 自体は持っていない。
  - `draw`（`L321`）は関数先頭で毎回 `let mut rec = Recording::new();` を作り、`Colr::paint` で命令を記録した後に `Work` で再生している。
  - `PushClipGlyph` と `FillGlyph`（`L428`）は各コマンド実行ごとに `PaintMask::new` を生成し、使い捨ての `edges: Vec<Edge>` を割り当てている。
- `crates/sofel-raster/src/paint_mask.rs`: `PaintMask`（`L39-L208`）は `edges: Vec<Edge>` を非公開で持ち、現在は `clear(&mut self)` や外部から再利用して初期化し直すメソッドを持たない。
- `crates/sofel-color/src/record.rs`: `PaintCommand<'a>`（`L61-L87`）のうちライフタイム `'a` を借用するのは `PaintCommand::Image(Image<'a>)` だけであり、残りの 11 バリアント（`PushTransform`、`Fill`、`PushClipGlyph`、`PushGroup` など）と `stops: Vec<ColorStop>` は `'static` データだけで構成されている。

## 実装すること

### 1. `sofel-raster::PaintMask` のクリアと再利用 API 追加

`crates/sofel-raster/src/paint_mask.rs` の `PaintMask` に既存の容量を保ったままエッジと状態だけを初期化するメソッド `pub fn clear(&mut self)` を追加する（あるいは `Rasterizer` 同様に `begin` / `clear` で輪郭を再入力できるようにする）。
`clear` 呼び出し後は `edges.clear()` と現在座標や閉じフラグなど内部状態だけを初期値へ戻し、ヒープ上の `edges` 容量を維持する。
また、`PaintMask::new` 相当で構築する `fill_glyph` や `push_clip_glyph` が輪郭点や制御点の入力を受ける際も、不要な中間 `Vec` 確保を行わずに直接 `PaintMask` へ流し込む。

### 2. `colr_raster::Work` 内への `PaintMask` 保持

`colr_raster::Work`（[colr_raster.rs](../../crates/sofel-glyph-render/src/colr_raster.rs#L255-L263)）に `mask: PaintMask` フィールドを持たせる。
`PushClipGlyph` および `FillGlyph` コマンドの実行時には毎回 `PaintMask::new` を呼ばず、`self.mask.clear()` を呼んでアウトラインを流し込み、`self.cells`（既存の `MaskCells`）と合わせてカバレッジをラスタライズする。
もし入れ子の処理等がない箇所（現在の `colr_raster` は命令再生中に 1 つずつ `PaintMask` を作って即座に `cells` へ評価し破棄している）では単一の `Work::mask` で完結し、連続する 512 グリフ全体を通して `edges` の確保はピークサイズへの成長数回だけに抑えられる。

### 3. ライフタイムを持たない記録バッファまたは二段階描画での `Recording::new` 排除

`ColorScratch` がライフタイム `'a` を持たずに `Recording::new()`（[L321](../../crates/sofel-glyph-render/src/colr_raster.rs#L321)）の確保を排除するため、次の仕組みを導入する。

`colr_raster::Work`（つまり `ColorScratch`）内に、`'static` なコマンドバッファ（`stops: Vec<ColorStop>` および借用データを持たない命令列 `Vec<StaticPaintCommand>` または画像データだけを関数フレーム内のローカルスライス配列 `images: Vec<&'a [u8]>` のインデックスで参照する設計）を保持する。
画像以外のすべての COLRv1 描画命令（変換、クリップ、グラデーション塗り、合成グループ）はこの `'static` バッファへ `clear()` 後に直接追記され、描画終了時も `Vec` 容量を `ColorScratch` に残したまま戻る。
もし SVG/PNG 等の `Image<'a>` が含まれるケースでも、画像バイトスライスの参照テーブルだけを現在の関数スコープに置くため、`#![forbid(unsafe_code)]` のまま `ColorScratch` の公開型シグネチャ（ライフタイムなし）を一切変えずに `Recording` と `stops` の毎グリフ再確保を完全に排除できる。

あわせて `colr_raster::Work` 内の `groups`、`masks`、`layers` のリサイズ時に、現在サイズ以上の既存バッファがあるときは新規確保ではなく容量を保ってゼロクリアまたは部分スライス利用する処理を一貫させる。

## 実装しないこと

- 公開構造体 `ColorScratch` にライフタイム引数を追加して既存 API（`Default`、`Clone`）を破壊する変更。
- 公開構造体 `sofel_color::Recording<'a>` 自体の定義や借用仕様の変更（`Recording::replay` やキャッシュ用途の公開 API はそのまま残す）。
- [ADR 0244](0244-zero-copy-container-shaping-table-and-text-work-reuse.md) で扱う `render_text_color` 側の `BgraImage` 受け渡しや `render_glyph_color` 呼び出し箇所の変更。

## 不変条件

- I1: 任意の COLRv1 グリフ列やサイズ（12 px から 96 px 以上）において、単一の `ColorScratch` を再利用して描画した画像（位置 `left`/`top`、寸法、全 BGRA ピクセル値）が、毎回新しい `ColorScratch` で描画した結果とビット単位で一致する。
- I2: `PaintMask::clear` 呼び出し後に描画したマスクは、前の輪郭の残余エッジや未閉鎖輪郭の座標を一切引き継がず、新しく `PaintMask::new()` へ入力した結果と一致する。
- I3: 記録コマンド領域（コマンド列、グラデーション停止色、変換、およびグループスタック）の再利用後に描画した次のグリフ（空グリフ、単一塗り、ネストされた `PushGroup`/`PushClipGlyph` を含む）に、前グリフのコマンド、変換行列、クリップ状態が残留しない。
- I4: `Image<'a>` を含む混合コマンド（例: COLR 内の埋込イメージや SVG）でもパニックやインデックス不一致が起きず、関数復帰後に `'a` 借用が `ColorScratch` 内に残らない（ゼロコピー維持）。
- I5: 512 グリフ等の連続 `render_color_with` において、ピーク容量到達後の定常状態では `PaintMask::edges`、記録コマンド列、グラデーション停止色の新規確保回数が 0 になる。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 複雑パス（多クリップや多グラデーション）描画後に単純小パスを描画 | 前グリフのエッジや stops が混入せず、新規 `ColorScratch` 描画とビット一致する | I1, I2, I3 |
| 空のアウトラインまたはクリップ領域外への描画の直後に通常グリフを描画 | クリップや変換スタックの残留がなく、正常に描画される | I1, I3 |
| `Image<'a>` 命令を含むペイント列の再生後に別ペイント列を同一 `ColorScratch` で再生 | `images` スコープのみにライフタイムが留まり、2 回目の再生も正常かつ一致する | I1, I4 |
| `PaintMask` に非零巻数と偶奇規則を交互に入力して `clear` を挟む | 各回とも新しい `PaintMask` と同一カバレッジを返し、容量が維持される | I2 |
| Noto Color Emoji 等 200〜512 グリフの連続描画（ウォームアップ後） | `edges` とコマンド記録バッファの再確保がほぼ 0 回になる | I5 |

## 受けいれ条件

- A1: `cargo test -p sofel-raster -p sofel-color -p sofel-glyph-render -p sofel-conformance` が全件通過すること（特に `freetype_color` や `harfbuzz_color`、`color_scratch` の適合テスト）。
- A2: 計数アロケータを用いたテストで、ウォームアップ済みの同一 `ColorScratch` による COLRv1 グリフ連続描画において `PaintMask::edges` とコマンド記録領域の確保回数が大幅に削減されること（定常 0 回確認を含む）。
- A3: `scripts/bench-compare.sh` のカラーグリフ項目および `colrv1` プロファイルケースで、`render_color_with_32px` / `96px` の確保バイト数（従来 `28.40 MB` / `46.87 MB`）と実行時間が大幅に改善すること。
- A4: `scripts/check-deps.sh` が通過し、`sofel-raster`、`sofel-color`、`sofel-glyph-render` が `#![no_std]` と `#![forbid(unsafe_code)]` を保つこと。

## テスト設計

- `adr0245_i2_paint_mask_clear_drops_previous_edges`: 複雑輪郭と開いた輪郭、空輪郭、異なるサイズを同一 `PaintMask` へ `clear()` しながら連続投入し、毎回新規 `PaintMask` とカバレッジ全バイトが一致することを検証する（`crates/sofel-raster/tests/paint_mask.rs`）。
- `adr0245_i1_i3_colr_raster_scratch_matches_fresh_across_complex_sequence`: 複数グラデーション、`PushGroup`、クリップ、空グリフを含む COLRv1 グリフ列を 1 つの `ColorScratch` で連続描画し、個別生成版と全ピクセル一致を検証する（`crates/sofel-glyph-render/tests/`）。
- `adr0245_i4_image_command_with_reused_color_scratch_leaves_no_lifetime`: 異なる寿命スコープから借りた画像スライスを伴う描画を同じ `ColorScratch` 上で連続実行し、データ競合と残留なく描画できることを検証する。
- `adr0245_i5_warm_colrv1_render_avoids_edge_and_recording_allocs`: 計数アロケータ上で同一グリフおよび同等複雑度の別グリフを同一 `ColorScratch` で再描画したとき、`PaintMask::edges` とコマンド記録領域の再確保が 0 回であることを検証する。

## トレードオフ

`ColorScratch` へ `Recording` 相当の `'static` コマンドバッファを持たせる案は、`colr_raster` 内に軽量な内部表現を持つ分だけ少量のコードが増える。
代わりに、文字描画後に `Recording::new` と同等の完全二パス描画（1 パス目でバウンディングボックス走査のみを行い、2 パス目で直接描画する方式）を採用してコマンドバッファ自体をなくす案も考えられる。
しかし既存プロファイルで `Colr::paint` 走査自体（`paint_reused_scratch` は 512 グリフで `6.08 ms`）にも無視できない時間がある一方、`paint_recording_reused` はその数分の 1 以下であることから、コマンド列と `stops` を `ColorScratch` に保持して 1 回の `Colr::paint` で済ませるほうが速度と確保量の両面で優れている。

## 参考文献

- [docs/research/2026-12-17-allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md)
- [crates/sofel-glyph-render/src/colr_raster.rs](../../crates/sofel-glyph-render/src/colr_raster.rs)
- [crates/sofel-glyph-render/src/lib.rs](../../crates/sofel-glyph-render/src/lib.rs)
- [crates/sofel-raster/src/paint_mask.rs](../../crates/sofel-raster/src/paint_mask.rs)
- [crates/sofel-color/src/record.rs](../../crates/sofel-color/src/record.rs)
- [ADR 0165: カラー描画の作業領域を再利用する](0165-reuse-color-rendering-work-area.md)
