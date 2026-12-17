# ADR 0255: 直接 L1 密セル書き込みと SIMD 掃引によるラスタライズ高速化

Status: proposed

## 文脈

現在の `sofel-raster` は [ADR 0014](0014-raster-sweep-touched-cells.md) と [ADR 0136](0136-index-touched-raster-band-cells.md) と [ADR 0251](0251-optimize-raster-overlap-sweep-and-png-encode.md) により、静的ラスタライズ全体で FreeType 比の幾何平均 `1.00x` に到達している。
たとえば `96px` では `RobotoFlex-Variable` が `0.42x`、`NotoSerifMyanmar-Regular` が `0.61x`、`SourceSansPro-Regular` が `0.80x`、`SourceSerifVariable-Roman` が `0.83x`、`Roboto-Regular` が `0.84x`、`SourceHanSans-Regular_subset` が `0.87x`、`Comfortaa-Regular-new` が `0.89x` と FreeType を上回っている。
しかし、中大サイズおよび重なり描画（`overlap = true`）を安定して FreeType の 2 倍速（`0.50x` 以下）へ引き離すには至っていない。

この壁が残る主因は、L1 キャッシュに収まる `64 KiB` の密セル配列を持ちながら、輪郭をいったん `commands: Vec<Command>` に記録して再走査し、セル更新ごとに `Option` と `get_mut` の境界検査を踏み、最終の `sweep_row` と `4x4` 畳み込みをスカラーのクロージャ呼び出しで処理している点にある。
本 ADR は、`#![no_std]` と `#![forbid(unsafe_code)]` および FreeType とのビット完全一致（[ADR 0014](0014-raster-sweep-touched-cells.md)）を保ったまま、中大サイズと重なり描画で `0.50x` 以下を狙う直接密セル書き込みと SIMD 掃引の設計を決める。

## 調査した事項

現行のベンチマーク数値（[bench-post-adr0252.tsv](../research/2026-12-18-post-adr0252-bench/raw/bench-post-adr0252.tsv)）とソースコードを照合した結果、遅延の要因は次の 4 点に集約された。

第一に、輪郭分解とラスタライズの間に不要な 2 パス記録が挟まっている。
`crates/sofel-raster/src/lib.rs`（`L168-191`、`L208-222`）の `Rasterizer` は `Pen` コールバックを `commands: Vec<Command>` に蓄積し、`render` または `render_placed` の中で `draw_commands_into_band`（`L1569-1592`）または `bucket_band_edges`（`L1063-1192`）から再度 `match *c` で走査している。
ところが主要な呼び出し元である `sofel_glyph_render::render_loaded`（`crates/sofel-glyph-render/src/lib.rs:278-299`）と `render_cid`（`L164-188`）は、`decompose` を呼ぶ前にすでに `pixel_box` で出力矩形とシフト量を確定させている。

第二に、セルの更新ループが 1 画素ステップごとに複数回の境界検査と間接参照を実行している。
`Band`（`crates/sofel-raster/src/lib.rs:366-381`）は `cell: Option<usize>` を持ち、`integrate`（`L445-450`）で `self.cell.and_then(|i| self.cells.get_mut(i))` を呼び、`set_cell_in_row`（`L429-441`）で `self.extent.get_mut(row)` を呼び、さらに `TrackedBandHits::mark`（`L355-363`）で `self.bits.get_mut(word)` を呼んでいる。
この構造は `crates/sofel-raster/Cargo.toml:21` で `clippy::indexing_slicing = "deny"` が有効であることに由来し、一般線分 `line_general`（`L648-778`）の 4 方向分岐ループ内で毎回 3 箇所のスライス境界検査と `Option` 分岐を発生させている。

第三に、掃引と `4x4` サブピクセル集約が自動ベクトル化を阻害するスカラー構造になっている。
`sweep_row`（`crates/sofel-raster/src/lib.rs:1598-1651`）は `hit_bits` のビット抽出ループ内で `cells.get_mut(k)` とクロージャ `put(from, to, v)` を毎回呼び出し、通常描画（`L1551-1555`）ではスパンごとに `dst.get_mut(from..to)` を検査している。
また `overlap = true` の `sweep_touched` 内 `fold_rows_in_band` 分岐（`L1446-1520`）は 4 本のサブ行を順に `sweep_row` へ流し、スパンごとに `add_samples`（`L1657-1689`）で `row_sums: Vec<u16>` へ加算し、最後に `row_sums` を `u8` へ丸めつつゼロクリアする二段階処理を行っている。
なお `scripts/deps.txt:26` はすでに `sofel-raster sofel-simd` の依存を許可しており、`crates/sofel-simd/src/lib.rs` は `#![no_std]` かつ安全なスライス API（[ADR 0169](0169-limited-unsafe-for-explicit-simd.md)）を備えているが、`crates/sofel-raster/Cargo.toml:10-12` はまだ `sofel-simd` を参照していない。

第四に、`12px` などの極小サイズには物理的な速度限界が存在する。
[beating-hb-ft-by-2x.md](../research/2026-12-18-beating-hb-ft-by-2x.md)（`L125`）が整理したとおり、`12px` 前後の単一文字では FreeType の `ftgrays.c` がスタック上の小さな固定配列に収まり、演算量ではなくメモリ読み書きと命令長が律速になる。
さらに `bench/src/main.rs:844` の計測項目 `raster 12px` は `sofel_glyph_render::render` 経由でアウトライン読取も含むため、`AdobeVFPrototype` `12px`（`2.12x`、`bench-post-adr0252.tsv:99`）や `SourceSansPro-Regular` `12px`（`1.33x`、`L71`）の遅延には `sofel-outline` の CFF2 と CFF 展開負荷が混入している（[sofel-2x-speedup-investigation.md](../research/2026-12-18-sofel-2x-speedup-investigation.md) `L57`）。

## 実装すること

### 1. 直接 L1 密セル書き込みセッションの導入

`Rasterizer` に、制御ボックスから計算した `PixelBox` と `RenderOptions` を事前に受け取り、`commands: Vec<Command>` を構築せずに `Pen` コールバックを直接処理する `DirectPen` セッションを追加する。
既存の `impl Pen for Rasterizer` と `render` および `render_placed`、ならびに `commands` を参照するモノクロと SDF と LCD の経路は後方互換のためにそのまま維持する。

`Rasterizer::begin_placed(&mut self, pixel_box: PixelBox, options: RenderOptions) -> Result<DirectPen<'_>, RasterError>` は、開始時に `too_large` と `overlap` 幅上限（`0x7FFF`）を検査し、出力 `pixels` をゼロ初期化する。
続いて出力高さ `sh = rows * scale` とバンド幅 `columns = width * scale + 1` から計算する `band_rows = (band_cells / columns).max(1)`（`scale == 4` かつ `band_rows >= 4` のときは `4` の倍数へ切り捨て）が `sh <= band_rows` を満たす場合、`DirectPen` は `BandView` を通じて `Pen` コールバック（`move_to`、`line_to`、`quad_to`、`cubic_to`、`close`）を直接 L1 密セル配列へ書き込む。

他方で `sh > band_rows` となり複数バンド分割が必要な場合も、`DirectPen` は `commands: Vec<Command>` を経由しない。
その代わりに `Pen` コールバック内で曲線平坦化と水平線分および範囲外セグメントの事前クリップを行い、非水平で可視範囲と交差する `Edge` だけを直接 `edges` と `band_counts` へ記録し、`finish` 時に既存のバンドバケット走査へ流す。
また `DirectPen` が `finish` を呼ばれずに `Drop` された場合（呼び出し元の輪郭分解が途中で `Err` を返したときなど）は、`Drop::drop` 内の `if let Some(raster) = self.raster.take()` が単一バンドの `extent` 範囲内のセルを `(0, 0)` に戻し、次回描画への汚れ残りを防ぐ。

呼び出し側では `crates/sofel-glyph-render/src/lib.rs` の `render_loaded` と `render_cid` を `begin_placed` と `finish()` を使う形へ切り替え、`commands` の構築と再走査を省く。

### 2. 事前検証済みスライスによる境界検査除去と行スパン化

`Band` を事前検証済みスライス組 `BandView` に改め、セル単位の `get_mut` と `Option<usize>` 検査を取り除く。
`BandView` の生成時に `cells`（長さ `rows_in_band * columns`）、`extent`（長さ `rows_in_band`）、`hit_bits`（長さ `rows_in_band * hit_stride`）の長さを 1 回だけ検証し、以後は行単位のスライスと `chunks_exact_mut` および明確に範囲が保証されたインデックス経路で操作する。
あわせて `Band` の `cell: Option<usize>` を廃し、垂直座標を `[min_ey, max_ey)` に事前クリップした上で各行のスライス `row_cells` を取得する。

線分描画は、水平、垂直、単一行、一般斜線の各経路を行スパン単位の計算へ整理する。
`line_vertical` は `cells.chunks_exact_mut(columns)` と `extent` スライスを走査して列 `col` のセルを直接更新する。
`line_single_row` は対象行 `row_cells` を 1 回だけスライスし、連続列範囲 `col_lo..=col_hi` に対して `extent[row]` と `hit_bits` を 1 回だけ更新してセルへ書き込む。
`line_general` は既存の `udiv(prod, dx_r)` と `udiv(prod, dy_r)` による正確な算術を保ったまま、縦方向の進入終了行を先にクリップし、符号象限ごとの専門ループで 4 方向分岐を減らしつつ行をまたぐときにだけ `row_cells` と `extent[row]` と `hit_bits` を切り替える。

### 3. ベクトル化可能な `sweep_row` 累積和と融合 `4x4` 畳み込み

まず `coverage`（`crates/sofel-raster/src/lib.rs:321-333`）を `NonZero` と `EvenOdd` の双方でビット演算のみの分岐なし式へ書き換え、全 `i32` 入力で同一の `u8` 出力を得る。
次に `sweep_touched` は各行の書き出し先 `dst` を長さ `w`（または `4 * w`）の確定スライスとして渡し、スパンごとの `dst.get_mut` を廃止する。

掃引方式は行の接触範囲長 `span_len = hi - lo + 1` と密度に応じて 2 経路を使い分ける。
`span_len` が短い、あるいは接触密度が高い行では、`hit_bits` のビット抽出とクロージャ呼び出しを省き、`cells[lo..=hi]` を `[Cell; 8]` または `[Cell; 16]` のチャンク単位で走査して `cover` の接頭辞和（prefix-sum）を計算し、無分岐 `coverage` を `dst` へ書き出すと同時にセルをゼロクリアする。
他方で `span_len` が広く疎な行では、`hit_bits` による空ワード読み飛ばしを維持し、定数被覆区間を `[u8; 16]` または `slice::fill` で一括書き込みする。

`overlap = true`（`scale == 4`）の `add_samples` と `sweep_touched` 内 `fold_rows_in_band` 分岐については、2 段階で高速化する。
第一に `add_samples` の中央区間 `sums[lo..hi]` を `chunks_exact_mut(8)`（または `chunks_exact_mut(16)`）の `u16` 飽和加算ループへ書き換え、端数画素と飽和の境界挙動（[ADR 0128](0128-accumulate-whole-raster-pixels-in-spans.md)）を保ったまま自動ベクトル化または `sofel-simd` 呼び出しを受けられる形にする。
第二に `sweep_touched` 内 `fold_rows_in_band` 分岐の密な行グループでは、4 本のサブ行の掃引と `(coverage + 8) >> 4` の加算を 4 出力画素（16 サブ標本幅）単位で融合し、中間スパン発行と `row_sums` への書き戻しおよびゼロクリアの往復を省いて `pixels` へ直接出力する。
疎で広い行グループでは従来の `row_sums` 経由の `add_samples` を使い、最終の `pixels` 書き出しと `row_sums` クリアも `chunks_exact_mut(8)` または `chunks_exact_mut(16)` で行う。

安全コード（`#![forbid(unsafe_code)]`）の自動ベクトル化だけで十分な性能が出ない接頭辞和または `4x4` 飽和畳み込みに限り、[ADR 0169](0169-limited-unsafe-for-explicit-simd.md) と `scripts/deps.txt:26` の枠組みに従って `sofel-simd` に安全なスライス関数（NEON、SSE2、wasm `simd128` 向けカーネルとスカラー実装）を追加し、`sofel-raster/Cargo.toml` から参照する。

## 実装しないこと

- 公開 `Rasterizer` の既存メソッド（`move_to`、`line_to`、`quad_to`、`cubic_to`、`close`、`render`、`render_placed`）や C ABI（`sofel-capi`）のシグネチャ変更または削除。
- `crates/sofel-raster/src/paint_mask.rs` および `crates/sofel-raster/src/blend.rs` の合成ループの変更（[ADR 0253](0253-fast-color-ops-cache-and-raster-mask.md) で扱う）。
- `mono.rs`、`harmony.rs`（LCD）、および `outline_sdf.rs` からの `commands` 参照の廃止。
- `sofel-raster` クレート内での `unsafe` 使用および `#![no_std]` の解除。
- FreeType の固定小数点丸めや `udiv` 近似や `4x4` サブピクセル丸め規則（`(coverage + 8) >> 4` と `min(sum, 255)`）を変更する近似最適化。
- `sofel-outline` 側の CFF2 や `gvar` ロード自体の高速化（`AdobeVFPrototype` `12px` に含まれるアウトラインロード費用の解消は [ADR 0254](0254-zero-alloc-gvar-streaming-outline-and-cff-accel.md) で扱う）。

## 型とデータ構造

`crates/sofel-raster/src/lib.rs` に次の公開型と内部表現を追加または整理する。

```rust
/// 出力矩形と描画設定を事前に確定させ、Pen コールバックを直接
/// L1 密セルまたは事前クリップ済みエッジ列へ流すセッション。
pub struct DirectPen<'a> {
    raster: Option<&'a mut Rasterizer>,
    options: RenderOptions,
    bounds: PixelBox,
    mode: DirectMode,
}

enum DirectMode {
    /// 幅または高さが 0 の空出力。
    Empty,
    /// 単一バンド（`sh <= band_rows`、ただし `band_rows = (band_cells / columns).max(1)`、
    /// `scale == 4 && band_rows >= 4` 時は `4` の倍数へ切り捨て）として L1 密セルへ直書きする。
    SingleBand {
        columns: usize,
        rows: usize,
        max_ex: i32,
        hit_stride: usize,
        cell_x: i64,
        cell_y: i64,
        has_point: bool,
    },
    /// 高さが `band_rows` を超えるため、曲線平坦化と事前クリップ済みエッジ記録へ流す。
    MultiBand {
        sh: usize,
        band_rows: core::num::NonZeroUsize,
        max_ex: i32,
        cx: i64,
        cy: i64,
    },
}

/// 長さ検証済みのバンド作業領域ビュー（境界検査を入口へ集約）。
struct BandView<'a> {
    cells: &'a mut [(i32, i32)],
    extent: &'a mut [(usize, usize)],
    hit_bits: &'a mut [u64],
    columns: usize,
    rows_in_band: usize,
    hit_stride: usize,
    min_ex: i32,
    max_ex: i32,
    min_ey: i32,
    max_ey: i32,
}
```

`DirectPen<'a>` は `sofel_geom::Pen` を実装し、`Rasterizer::begin_placed` から返される。
`Drop` 実装と `DirectPen::finish(mut self) -> Bitmap<'a>` の両立のため、`raster` は `Option<&'a mut Rasterizer>` として保持し、`finish` では `self.raster.take()` から取り出して描画済み `Bitmap<'a>` を返し、`Drop::drop` では `if let Some(raster) = self.raster.take()` が残っている未完了時のみセルのゼロクリアを行う（`E0509` 回避と `clippy::unwrap_used` 遵守）。
`Rasterizer` 自体は既存の `commands`、`cells`、`extent`、`hit_bits`、`sums`、`row_sums`、`edges`、`ordered_edges`、`band_counts`、`active_edges`、`pixels` バッファをそのまま保持し、`DirectPen` でも追加のヒープ確保を行わずに再利用する。

## 不変条件

- I1: 任意の輪郭、`PixelBox`、`FillRule`（`NonZero` および `EvenOdd`）、および `overlap`（`true` および `false`）において、`DirectPen` 経路とベクトル化掃引（`sofel-simd` カーネルを含む）が出力する `Bitmap` の位置、寸法、および全画素値は、`set_reference_sweep(true)` の参照掃引および変更前の `render_placed` の出力とビット単位で一致する。
- I2: `Rasterizer` を再利用して `DirectPen` 経路で連続描画（単一バンドから複数バンド、または `Drop` による中断後の次回描画を含む）を実行するとき、バッファ容量確定後の定常描画および `Drop` 後処理の前後で `cells` と `row_sums` はすべてゼロに戻り、定常描画でのヒープ確保回数は 0 回である。
- I3: 単一バンド判定が成立する描画では `DirectPen` は `commands` と `edges` に 1 要素も追加せず、`sh > band_rows` の複数バンド経路でも `commands` に 1 要素も追加しない。
- I4: `add_samples` および融合 `4x4` 畳み込みのチャンク処理と `sofel-simd` カーネルは、長さ 0、1、チャンク幅の境界前後、および最大値 `u16::MAX` 近傍の飽和を含む全入力でスカラー参照実装と全要素一致する。
- I5: `sofel-raster` は `#![no_std]` と `#![forbid(unsafe_code)]` を維持し、`sofel-simd` を使う場合も公開関数はすべて安全な関数として `scripts/check-deps.sh` を通過する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空輪郭、幅 0 または高さ 0 の `PixelBox`、`TooLarge` 境界 | 空 `Bitmap` または `Err(RasterError::TooLarge)` を返し従来と一致する | I1 |
| 単一バンド収容最大サイズ（例 `64x64`、`sh <= band_rows`）と 1 行超過サイズ（`sh == band_rows + 1`、複数バンド） | 単一バンドでは `commands` と `edges` が空のまま L1 セルへ直書きし、複数バンドでは事前クリップ `edges` のみを使い参照出力と一致する | I1, I3 |
| `DirectPen` で数点描いた後に `finish()` を呼ばず `Drop` し、続けて別輪郭を描画 | `Drop` 後に残存セルがゼロになり、次の輪郭の出力が新規 `Rasterizer` と一致する | I1, I2 |
| 幅 `1`、`7`、`8`、`15`、`16`、`17`、`63`、`64`、`65`、`800` 画素の輪郭（`NonZero`/`EvenOdd`、`overlap = true/false`） | 疎密切替やチャンク端数を含め参照掃引および FreeType と 1 バイトも違わない | I1, I4 |
| `add_samples` の端数 `0..3`、長さ `0..32`、飽和付近（`0xFFF0`、`u16::MAX`）の入力 | スカラー参照実装と全画素一致する | I4 |
| `sofel-raster` と `sofel-simd` に対する `scripts/check-deps.sh` と `wasm32-wasip1`（`simd128` 有無） | 依存検査とビルドが通り、スカラー版と SIMD 版の出力が一致する | I4, I5 |

## 受けいれ条件

- A1: `cargo test -p sofel-raster -p sofel-glyph-render -p sofel-conformance`（`raster:*` の FreeType 適合検査を含む）が全件通過し、計数アロケータテストで `DirectPen` 再利用時のヒープ確保 0 回が確認されること。
- A2: `scripts/check-deps.sh` が通過し、`sofel-simd` にカーネルを追加する場合は [ADR 0169](0169-limited-unsafe-for-explicit-simd.md) に従って `aarch64`、`x86_64`、および `wasm32-wasip1`（`+simd128` の有無の両方）でスカラー実装との一致テストが通ること。
- A3: 同一マシンでの `scripts/bench-compare.sh --subject raster-direct-simd --base <base> --head <head> --harness bench` 計測において、中大サイズおよび重なり対象のラスタライズ項目（`raster 48px`、`raster 96px` の主要フォント群および `overlap = true` 96px 項目）が FreeType 比 `<= 0.50x` を達成し、かつ `12px` および `wasm32` で繰り返し揺れを超える退行がないこと。
- A4: もしプロトタイプ実装がベースラインおよび FreeType に対して有意な高速化を示せない場合（中大サイズまたは `overlap = true` で `0.50x` へ近づく明確な短縮が得られない、または `12px` や `wasm32` で解消不能な退行が出る場合）は、該当施策を破棄するか本 ADR のステータスを `discarded` へ変更し、計測結果を `docs/benchmarks/` に残す。

## テスト設計

- `adr0255_i1_direct_pen_matches_reference_across_modes`: 単一バンド境界（`with_band_cells(8192)` および極小 `with_band_cells(64)`）、幅 `0, 1, 7, 8, 15, 16, 17, 63, 64, 65, 800`、負座標、水平線分、垂直線分、急峻斜線、および自己交差曲線について、`DirectPen` の出力を `set_reference_sweep(true)` および従来の `render_placed` と全画素比較する（`crates/sofel-raster/tests/raster.rs` または `sweep.rs`）。
- `adr0255_i1_i2_drop_unfinished_direct_pen_clears_cells`: `begin_placed` 後に数本の線分と曲線を描いて `finish` を呼ばずに `DirectPen` を破棄し、同じ `Rasterizer` で別の小さい輪郭を描画した出力が新しい `Rasterizer` の出力と一致することを確かめる（`crates/sofel-raster/tests/raster.rs`）。
- `adr0255_i2_i3_direct_pen_zero_alloc_and_no_commands`: 計数アロケータ（[ADR 0185](0185-unsafe-counting-allocators-in-tests.md)）専用の独立した結合テストバイナリ `crates/sofel-raster/tests/adr0255_allocation.rs`（1 バイナリにつき 1 計数アロケータテストとし、`#![forbid(unsafe_code)]` のクレート内テストと混在させない）で、`DirectPen` による連続描画のヒープ確保回数が 0 回であること、および `commands` が空のままであることを検証する。
- `adr0255_i4_chunked_sweep_and_fold_match_scalar`: 分岐なし `coverage` の全 `i32` 代表値と境界値、`add_samples` のチャンク化（幅 `0..32`、`0xFFF0` と `u16::MAX` の飽和）、および融合 `4x4` 畳み込みがスカラー参照実装と全要素一致することを検証する（`crates/sofel-raster/src/lib.rs` 内ユニットテストおよび `crates/sofel-simd` テスト）。
- `adr0255_a3_bench_compare`: `scripts/bench-compare.sh` を用いて前後と対 FreeType 比をネイティブ（`macos-arm64` / `linux-x64`）および `wasm32` で採取し、`docs/benchmarks/` に記録する。

## トレードオフ

`DirectPen` を既存の `impl Pen for Rasterizer` の置換ではなく別入口として追加することで、`render`、`render_mono`、`harmony`、および `outline_sdf` の公開 API と既存挙動を壊さずに段階移行できる。
他方で、`Band` の複数バンド経路と `commands` 経由の経路が内部で併存するため、線分ラスタライズ核は共通の `BandView` 関数へ集約して重複を防ぐ必要がある。

`sweep_row` の密行向けチャンク走査と疎行向け `hit_bits` 走査の切替は、幅が広い一方でエッジが少ない行の高速性を維持しつつ密な中小領域や `4x4` 重なり領域での分岐予測ミスとクロージャ負荷を取り除く。
ただし切替閾値によってコンパイル後コードサイズと命令キャッシュ占有がわずかに増えるため、実際のベンチマーク結果に応じて閾値を調整し、効果が薄い経路は採らない。

また `12px` の単一グリフラスタライズは、FreeType のスタック上疎配列に対してバンド初期化と帯域の物理限界（[beating-hb-ft-by-2x.md](../research/2026-12-18-beating-hb-ft-by-2x.md)）があるため、`0.50x` 以下の目標は中大サイズ（`48px`、`96px`）および重なり描画（`overlap = true`）を主対象とし、`12px` では `commands` と境界検査の削減によるオーバーヘッド低減と非退行を現実的な上限として扱う。

## 参考文献

- [ADR 0003: クレートの階層と unsafe 禁止](0003-crate-layers.md)
- [ADR 0014: ラスタライズの掃き出しを触れたセルだけにする](0014-raster-sweep-touched-cells.md)
- [ADR 0128: ラスタの副標本を連続した画素へまとめて加算する](0128-accumulate-whole-raster-pixels-in-spans.md)
- [ADR 0136: ラスタライズの帯で接触セルを索引化する](0136-index-touched-raster-band-cells.md)
- [ADR 0168: 画素と展開のループを、unsafe を使わずに自動ベクトル化できる形に書きかえる](0168-autovectorize-pixel-loops.md)
- [ADR 0169: 明示的な SIMD の命令のために、unsafe を一つのクレートに限って許す](0169-limited-unsafe-for-explicit-simd.md)
- [ADR 0185: テストの計数アロケータでのみ unsafe を許す](0185-unsafe-counting-allocators-in-tests.md)
- [ADR 0251: sofel-raster の 4x4 overlap 掃引と sofel-png のビット出力と Adler32 を高速化する](0251-optimize-raster-overlap-sweep-and-png-encode.md)
- [ADR 0253: カラー処理キャッシュとラスタマスク合成の高速化](0253-fast-color-ops-cache-and-raster-mask.md)
- [ADR 0254: ゼロ確保 gvar 処理とストリーミングアウトラインおよび CFF アクセラレータ](0254-zero-alloc-gvar-streaming-outline-and-cff-accel.md)
- [HarfBuzz と FreeType に 2 倍の差（0.5x 以下）をつけるための設計調査](../research/2026-12-18-beating-hb-ft-by-2x.md)
- [sofel をさらに 2 倍高速化するための構造調査](../research/2026-12-18-sofel-2x-speedup-investigation.md)
- [直近ベンチマーク生データ](../research/2026-12-18-post-adr0252-bench/raw/bench-post-adr0252.tsv)
- [crates/sofel-raster/src/lib.rs](../../crates/sofel-raster/src/lib.rs)
- [crates/sofel-glyph-render/src/lib.rs](../../crates/sofel-glyph-render/src/lib.rs)
- [crates/sofel-simd/src/lib.rs](../../crates/sofel-simd/src/lib.rs)
- [scripts/deps.txt](../../scripts/deps.txt)
