# ADR 0253: カラーテーブル共有と COLRv1 命令テープおよびマスク疎走査でカラー描画を HarfBuzz 比 0.50x 以下にする

Status: proposed

## 文脈

カラーグリフの描画と属性判定および境界計算には、`sofel` の中で HarfBuzz（`3df40d9b`）に対して最も大きい速度差が残っている。
[直近のベンチマーク記録](../research/2026-12-18-post-adr0252-bench-and-speedups.md) によると、複数フォントを切り替える `diverse` の `colrv1`（`ppem=32`、`N=2000`）は HarfBuzz 比 `47.115x`（`3,841.52 ms` 対 `81.53 ms`）に達している。
さらに、単一フォントの `COLRv1 paint` も `test_glyphs-glyf_colr_1` で `1.67x`、`noto_handwriting-glyf_colr_1` で `1.78x`、`extra/color-cff` で `1.74x` であり、いずれも HarfBuzz の `0.50x` 以下（2 倍以上の速度差）に届いていない。
加えて、`glyph color format` は `NotoColorEmoji.subset` で `28.00x`（`noto_handwriting-sbix` で `6.57x`）、`color glyph extents` は `noto_handwriting-glyf_colr_1` で `7.99x` を要している。

一方で、`CBDT` や `COLRv0` のラスタ合成とピクセル出力にも改善余地が残っている。
[2 倍差設計調査](../research/2026-12-18-beating-hb-ft-by-2x.md) および [構造調査](../research/2026-12-18-sofel-2x-speedup-investigation.md) が示すとおり、`diverse` の `cbdt` は `0.636x` HB、`colrv0` は `0.653x` HB まで縮んでいるものの、まだ `0.50x` 以下へは達していない。
さらに、`ktav/render_glyph_color/noto_colrv1_200_cached` の確保プロファイルでは、`write_unpremultiplied_rgba` が `25.41%`（`19` 回、`93.1 KB`）、`PaintMask::intersect` が上位を占めており、ピクセルごとの除算と全行全列マスク初期化が負荷になっている。

本 ADR は、`COLR` と `CPAL` と `SVG ` と `CBDT` と `sbix` の処理全体を再設計し、HarfBuzz とのピクセル一致および境界一致（[ADR 0023](0023-color-glyphs.md)、[ADR 0066](0066-color-glyph-pixels.md)、[ADR 0095](0095-glyph-render-math-and-colrv1.md)）と `#![no_std]` および `#![forbid(unsafe_code)]` を保ったまま、対象のカラー関連ワークロードで HarfBuzz 比 `0.50x` 以下を達成する仕組みを決める。

## 調査した事項

現在のコードベースを精読し、遅延と重複処理を生む 4 つの構造的要因を特定した。

第一に、`Scratch::colr_fits` が 1 テーブルしか保持しないため、複数フォント混在時にテーブル全体の検査が毎回走る。
[crates/sofel-color/src/lib.rs](../../crates/sofel-color/src/lib.rs#L87-L110) の `Scratch::colr_fits` は `Option<(usize, usize, bool)>` であり、直前の 1 テーブルのポインタと長さだけを記憶する。
そのため、フォントが 2 種類以上交互に現れる `diverse` の `colrv1` では毎グリフ `Colr::v1_fits`（[crates/sofel-read/src/colr.rs](../../crates/sofel-read/src/colr.rs#L1219-L1293)）が全ベースグリフと全レイヤのペイント木を再走査し、CPU サンプルの `29.2%`（`622` 件）を消費している。

第二に、テーブル検索とヘッダ検証が操作ごとおよびグリフごとに繰り返され、不要なテーブル走査と作業領域の都度初期化も混在している。
[glyph_color_format](../../crates/sofel-color/src/lib.rs#L319-L344) は毎回 `COLR`、`SVG `、`CBDT`、`sbix` を順に開いてヘッダを検証し、`cbdt_png` が見つかった場合も `cbdt_extents` の前に `sbix_extents`（[crates/sofel-bitmap/src/lib.rs](../../crates/sofel-bitmap/src/lib.rs#L909-L925)）を呼び出している。
さらに、[colr_raster::render](../../crates/sofel-glyph-render/src/colr_raster.rs#L637-L690) は 1 グリフ描画の中で `glyph_color_format`、`paint_at_with_image`（内部で `colr` と `Colors::new` の `cpal` 取得と `bitmap_extents` と `cbdt_png` と `sbix_png`）、および `glyph_extents` を独立に呼び出すため、同じ sfnt テーブル群を複数回探索している。
加えて、[colr_extents](../../crates/sofel-color/src/lib.rs#L394-L474) は `ClipBox` を持たないグリフごとに `GlyphScratch::default()`（`L421`）を新規作成して破棄している。

第三に、`COLRv1` 描画が毎グリフで二回走査とノード単位のビッグエンディアン復号と仮想ディスパッチを実行している。
[v1::paint](../../crates/sofel-color/src/v1.rs#L525-L580) は `clip_box` が無いグリフに対して `Bounded`（`L436-L485`）による有界性検査パスと本描画パスの二回 `walk`（`L489-L518`）を走らせている。
また、`Ctx::recurse`（`L149-L159`）と `Ctx::dispatch`（`L186-L430`）は呼ばれるたびに `Colr::paint` でビッグエンディアンバイト列を復号し、`visit` によるサイクル検査と境界検査を繰り返し、`&mut dyn Painter` と `&dyn Fn(Option<u32>, u16) -> f32` 越しに動的呼び出しを行っている。
`diverse` の `sofel_color` プロファイルでは、`Colr::paint` とクロージャの合計が CPU サンプルの `64.9%`（`1,383` 件）を占めている。

第四に、`PaintMask` の全画素ゼロクリアおよび全画素走査と、ストレート RGBA 変換の重複除算がラスタ負荷を押し上げている。
[PaintMask::intersect](../../crates/sofel-raster/src/paint_mask.rs#L151-L230) は呼び出しごとに `cells.resize(parent.len(), (0, 0))`（`L167`）で 1 画素あたり `16` バイトの `MaskCells` 全体をゼロ埋めし、最後の掃引（`L218-L228`）でもエッジが触れていない行や列を含めて全画素をスカラー計算している。
さらに、[colr_raster::fill_solid](../../crates/sofel-glyph-render/src/colr_raster.rs#L544-L550) もマスク外の透明画素を含めて全バッファを走査している。
また、[unpremultiply_bgra_to_rgba](../../crates/sofel-raster/src/blend.rs#L75-L102) と [write_unpremultiplied_rgba](../../crates/sofel-glyph-render/src/text.rs#L76-L113) が同じ変換処理を重複実装しており、全画素で `checked_div(u32::from(a))` の整数除算を実行している。

## 実装すること

### 1. `Scratch::colr_fits` の 16 スロット LRU キャッシュ化

[crates/sofel-color/src/lib.rs](../../crates/sofel-color/src/lib.rs#L79-L111) の `Scratch::colr_fits` を単一 `Option` から固定長 `16` スロットのキャッシュ `ColrFitsCache` へ置き換える。
各スロットはテーブルのポインタ値（`.addr()`）とバイト長と `v1_fits` 判定結果と LRU 順位を持ち、ヒープ確保を使わず配列内で完結させる。
探索は線形走査で行い、ヒット時は当該エントリを先頭または最新タイムスタンプへ更新し、ミス時は最も古いスロットを追い出して `Colr::v1_fits()` の結果を書き込む。
`Scratch::clear` は `colr_fits` の全 `16` スロットを無効化し、解放済みメモリ領域の再利用に伴う誤ヒットを防ぐ [ADR 0165](0165-reuse-color-rendering-work-area.md) の契約を維持する。

### 2. `ColorTables` ハンドル導入と冗長探索の排除および `GlyphScratch` 再利用

`sofel-color` と `sofel-bitmap` に事前解決済みの軽量 `Copy` ハンドルを導入し、sfnt ディレクトリ検索とテーブルヘッダ検証を顔または呼び出し単位で 1 回にまとめる。
`sofel-bitmap` に `CbdtTable<'a>` と `SbixTable<'a>` を追加し、単一検索で `cbdt_png_and_extents` または既存テーブルビューからの直接取得を可能にする。
`sofel-color` に `ColorTables<'a>`（`colr`、`cpal`、`svg`、`cbdt`、`sbix`、`has_ebdt`、`hb_upem`、`num_glyphs` を保持）を新設し、`glyph_color_format`、`color_formats`、`scaled_glyph_extents`、`paint`、`paint_at_with_image`、`paint_recording_at` の各経路が内部で `ColorTables` を 1 回だけ構築または受け渡すように改める。
ここで `has_ebdt` は `ColorTables::new` 内で `EBLC` または `bloc` のストライク有無から初期化し、`ColorTables::color_formats` が `ColorFormats::EBDT` ビットを既存実装と同じ条件で再現できるようにする。

あわせて、テーブル順序の重複走査とスクラッチ再生成を除く。
`glyph_color_format` では `cbdt_png` にヒットした後の存在確認で `cbdt_extents` を先に評価し、そこで有効な矩形が得られた場合は `sbix_extents` を呼ばない（`sbix_extents` は `cbdt_extents` が `None` のときだけ確認する）。
これにより、`CBDT` グリフの `glyph_color_format` 判定と `paint_any` での二重テーブル検索がなくなり、結果の同値性は完全に保たれる。
さらに、`sofel_color::Scratch` に `glyph: sofel_outline::font::GlyphScratch` を持たせ、`colr_extents` の `L421` における毎回の `GlyphScratch::default()` を廃止して `scratch.glyph` を再利用する。
`Scratch` が `Clone` と `Debug` を保つため、`HbScratch`（[gvar.rs](../../crates/sofel-font/src/var/gvar.rs#L227)）および `GlyphScratch`（[hb_glyf.rs](../../crates/sofel-font/src/hb_glyf.rs#L24)）とその内部キャッシュ型にも `Clone` と `Debug` を導出する。

### 3. サイクル検証済み `COLRv1` フラット `Op` テープと静的ジェネリック実行

[crates/sofel-color/src/v1.rs](../../crates/sofel-color/src/v1.rs) に、COLRv1 ペイントグラフを事前検証済みの平坦命令列へ変換して実行する `Op` 命令テープと `V1TapeCache` を導入する。
あるルートグリフ（および `COLR` テーブル識別子）を初めて描画または境界計算する際、グラフ走査を 1 回だけ実行して次の検証と変換を行う。

- `Colr::paint`、`Colr::layer_paint`、`Colr::base_glyph_paint`、`Colr::clip_box`、`Colr::paint_format`（均等拡大判定）を 1 回で復号し、各ノードを固定サイズの `Op` 列および停止色テンプレート列 `TapeStop` へ展開する。
- `hb_decycler_t` 互換のサイクル検出（`visit`）と `MAX_NESTING_LEVEL`（`64`）をコンパイル時に確定させ、各再帰子ノードの入口へ実行時飛び越し先を持つ `Op::Enter { skip_to }` を配置することで、`edge_count <= 0` または `budget < 0` で打ち切られたときも外側の `PopTransform`、`PopClip`、`PopGroup` が既存実装どおり必ず実行されるようにする。
- `Paint::Glyph` 直下の `Paint::Solid` 畳み込みは `Op::FillGlyphSolid` として展開し、実行時に `edge_count > 0` なら `fill_glyph` を呼び出し、`edge_count <= 0` なら `push_clip_glyph` と `pop_clip` のみを実行して境界挙動を保つ。
- 展開と同時に有界性（`Bounded`）を判定し、`ClipBox` が無いグリフでも描画前に二回目の `walk` を走らせない。
- `PaintColrGlyph` に対しては `Op::BeginColrGlyph { glyph, skip_to }` と `Op::EndColrGlyph` を出力し、実行側 `S::color_glyph(glyph)` が `true` を返したときだけ `edge_count` や `budget` を消費せずに `skip_to` へ飛ぶことで、カスタム `Painter` の意味論を保つ。

実行フェーズ `execute_tape` は `&[Op]` と `&[TapeStop]` の平坦スライスをプログラムカウンタで走査し、トレイトオブジェクト `&mut dyn Painter` ではなく静的ジェネリック `S: Sink<'a>` と具象デルタ評価器で直接ディスパッチする。
`edge_count`（初期値 `MAX_GRAPH_EDGE_COUNT = 16384`）および `spend == true` 時の `BUDGET_GLYPH`（`1 << 24`）と `BUDGET_STOP`（`16`）の予算減算は、`Op::Enter` およびグラデーション塗り命令の実行時に整数演算のみで追跡し、同一のコンパイル済みテープを `colr_extents`（`spend = false`）と `paint`（`spend = true`）の双方で共有する。
コンパイル済みプログラムは `V1Stacks::tape: V1TapeCache` 内の固定スロット（例: `64` エントリの配列と共有の `ops: Vec<Op>` および `tape_stops: Vec<TapeStop>` アリーナ）へ保持し、テーブル一致かつグリフ一致時に即座に再利用し、`Scratch::clear` では全 `TapeSlot` の無効化とアリーナ長のリセットも併せて行う。
また、`ColorTables` 経由のバッチ API に加え、既存の `paint`、`paint_at_with_image`、`paint_recording`、`glyph_extents` でも `Scratch::v1` のテープキャッシュが自動で効くようにする。

### 4. `PaintMask` の触れた範囲追跡と自動ベクトル化ループおよび固定小数点逆乗算の共通化

[crates/sofel-raster/src/paint_mask.rs](../../crates/sofel-raster/src/paint_mask.rs) の `PaintMask::intersect` と `MaskCells` に、行ごとの触れた列範囲 `row_bounds: Vec<(u32, u32)>`（`min_x..max_x`）および触れた行範囲 `min_row..max_row` を追加する。
初期化時は `cells` 全体への `resize(..., (0, 0))` を行わず、不足分の拡張だけを行い、前回処理後に `MaskCells` 自身が触れたスパンだけを `(0, 0)` へ戻すことで未接触領域のゼロクリアを省略する。
掃引ループでは、未接触行を `dst.fill(0)` のみで処理し、接触行でも `0..min_x` を `fill(0)`、`min_x..max_x` のみを `cover` 累積とカバレッジ乗算に限定し、`max_x..width` は末尾の定数 `cover` に応じて `fill(0)` または定数係数のスライス乗算を行う。
このとき、`PaintMask::intersect` が最終の有効境界 `touched: Option<[usize; 4]>` を返し、[colr_raster.rs](../../crates/sofel-glyph-render/src/colr_raster.rs#L544-L550) の `fill_solid` およびグラデーション描画がその矩形外をスキップできるようにする。
また、`fill_solid` と `blend_row` と `PaintMask` の行乗算は [ADR 0168](0168-autovectorize-pixel-loops.md) に従い、境界検査や早期分岐を持たない固定幅チャンクスライス（`as_chunks_mut` / `chunks_exact_mut`）へ整理して `#![forbid(unsafe_code)]` のまま自動ベクトル化を促す。

さらに、[crates/sofel-raster/src/blend.rs](../../crates/sofel-raster/src/blend.rs#L75-L102) にゼロ確保書き出し関数 `pub fn unpremultiply_bgra_to_rgba_into(pixels: &[u8], width: u32, rows: u32, pitch: usize, out: &mut Vec<u8>)` を追加し、[crates/sofel-glyph-render/src/text.rs](../../crates/sofel-glyph-render/src/text.rs#L76-L113) の重複した `write_unpremultiplied_rgba` を削除してこれを呼び出す形に統一する。
`unpremultiply_bgra_to_rgba_into` 内部では、`a == 0` の透明書き出しと `a == 255` の直接並べ替えを分岐で分離した上で、`a in 1..=255` のピクセルを 256 要素の定数逆数表 `UNPREMUL_RECIP: [u32; 256]` による固定小数点乗算 `((u32::from(c) * recip + 32768) >> 16).min(255) as u8` へ置き換え、整数除算をなくしつつ全 `256 × 256` 入力で元の `(c * 255 + a / 2) / a` と 1 ビットも違わない結果を保証する。

## 実装しないこと

- 公開構造体 `Scratch`（`sofel-color`）および `ColorScratch`（`sofel-glyph-render`）にライフタイム引数を追加して既存 API の互換性を壊す変更。
- `unsafe` コードの追加、またはクレート先頭の `#![no_std]` と `#![forbid(unsafe_code)]` の緩和。
- HarfBuzz とのピクセル値、境界矩形（`GlyphExtents`）、クリップ、および `BUDGET_GLYPH` 打ち切り位置の差異を生む近似（整数除算の概算丸めや `PaintMask` の `24.8` エッジ丸め変更など）。
- `COLR` テーブル全体の AOT 全グリフ一括コンパイル（単発呼び出しや数グリフ描画の初回起動コストを悪化させるため、グリフ単位のオンデマンドコンパイルと再利用キャッシュに留める）。
- `sofel-raster` の輪郭ラスタライザ本体（[lib.rs](../../crates/sofel-raster/src/lib.rs) 側の直接密セル書き込みと `sweep_row` の SIMD 化）の変更（それらは [ADR 0255](0255-direct-dense-rasterizer-and-simd-sweep.md) で独立して扱い、本 ADR は `paint_mask.rs` と `blend.rs` に限定する）。
- `sofel-shape` や `sofel-subset` の変更（それらは別 ADR で扱う）。

## 型とデータ構造

既存 API を壊さずに追加および更新する主要な型とシグネチャは次のとおりである。

```rust
// crates/sofel-color/src/lib.rs

pub(crate) const COLR_FITS_SLOTS: usize = 16;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct ColrFitsEntry {
    ptr: usize,
    len: usize,
    fits: bool,
    stamp: u32,
}

#[derive(Clone, Default, Debug)]
pub(crate) struct ColrFitsCache {
    entries: [Option<ColrFitsEntry>; COLR_FITS_SLOTS],
    clock: u32,
}

#[derive(Clone, Default, Debug)]
pub struct Scratch {
    pub(crate) v1: v1::V1Stacks,
    pub(crate) extents: ExtentsStacks,
    pub(crate) outline: sofel_outline::Scratch,
    pub(crate) glyph: sofel_outline::font::GlyphScratch,
    pub(crate) colr_fits: ColrFitsCache,
}

/// Pre-parsed sfnt color and bitmap table views borrowed from `Font<'a>`.
#[derive(Clone, Copy, Debug)]
pub struct ColorTables<'a> {
    colr: Option<sofel_outline::font::read::colr::Colr<'a>>,
    cpal: Option<sofel_outline::font::read::cpal::Cpal<'a>>,
    svg: Option<sofel_outline::font::read::svg::Svg<'a>>,
    cbdt: Option<sofel_bitmap::CbdtTable<'a>>,
    sbix: Option<sofel_bitmap::SbixTable<'a>>,
    has_ebdt: bool,
    hb_upem: u16,
    num_glyphs: u32,
}

impl<'a> ColorTables<'a> {
    pub fn new(font: &Font<'a>) -> Self;
    pub fn glyph_color_format(&self, glyph: u32) -> Option<ColorFormat>;
    pub fn color_formats(&self, scratch: &mut Scratch) -> ColorFormats;
    pub fn paint<'f, 'l, 's: 'l>(
        &self,
        instance: sofel_outline::font::var::Instance<'f, 'a, 'l, 's>,
        glyph: u32,
        options: &PaintOptions<'a>,
        scratch: &mut Scratch,
        painter: &mut impl Painter,
    ) -> Painted;
    pub fn scaled_glyph_extents(
        &self,
        outlines: &Outlines<'_, '_, '_>,
        glyph: u32,
        scale: &HbScale,
        scratch: &mut Scratch,
    ) -> Option<GlyphExtents>;
}
```

`sofel-bitmap` 側では、既存関数と共有可能な軽量テーブルハンドルを提供する。

```rust
// crates/sofel-bitmap/src/lib.rs

#[derive(Clone, Copy, Debug)]
pub struct CbdtTable<'a> {
    cblc: Cblc<'a>,
    cbdt: Cbdt<'a>,
}

#[derive(Clone, Copy, Debug)]
pub struct SbixTable<'a> {
    sbix: Sbix<'a>,
}

impl<'a> CbdtTable<'a> {
    pub fn parse(font: &Font<'a>) -> Option<Self>;
    pub fn extents(&self, glyph: u32, ppem: u16, hb_upem: u16, scale: &HbScale) -> Option<GlyphExtents>;
    pub fn png(&self, glyph: u32, ppem: u16) -> Option<PngGlyph<'a>>;
}

impl<'a> SbixTable<'a> {
    pub fn parse(font: &Font<'a>) -> Option<Self>;
    pub fn extents(&self, glyph: u32, ppem: u16, hb_upem: u16, num_glyphs: u32, scale: &HbScale) -> Option<GlyphExtents>;
    pub fn png(&self, glyph: u32, ppem: u16, num_glyphs: u32) -> Option<PngGlyph<'a>>;
}
```

`sofel-color/src/v1.rs` の命令テープとテープキャッシュの構造は次のとおりである。

```rust
// crates/sofel-color/src/v1.rs

#[derive(Clone, Copy, Debug)]
pub(crate) struct TapeStop {
    offset: F2Dot14,
    alpha: F2Dot14,
    palette_index: u16,
    var_index_base: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Op {
    Enter { skip_to: u32 },
    PushTransform(Affine),
    PushTranslate { dx: i16, dy: i16, var_index_base: Option<u32> },
    PushScale {
        sx: F2Dot14,
        sy: F2Dot14,
        center: Option<(i16, i16)>,
        uniform: bool,
        var_index_base: Option<u32>,
    },
    PushRotate {
        angle: F2Dot14,
        center: Option<(i16, i16)>,
        var_index_base: Option<u32>,
    },
    PushSkew {
        ax: F2Dot14,
        ay: F2Dot14,
        center: Option<(i16, i16)>,
        var_index_base: Option<u32>,
    },
    PopTransform,
    PushClipGlyph(u32),
    PushClipRect(colr::ClipBox),
    PopClip,
    FillSolid { palette_index: u16, alpha: F2Dot14, var_index_base: Option<u32> },
    FillGlyphSolid { glyph: u32, palette_index: u16, alpha: F2Dot14, var_index_base: Option<u32> },
    FillLinear {
        stops_start: u32,
        stops_len: u32,
        extend: Extend,
        points: [i16; 6],
        var_index_base: Option<u32>,
    },
    FillRadial {
        stops_start: u32,
        stops_len: u32,
        extend: Extend,
        c0: (i16, i16),
        r0: u16,
        c1: (i16, i16),
        r1: u16,
        var_index_base: Option<u32>,
    },
    FillSweep {
        stops_start: u32,
        stops_len: u32,
        extend: Extend,
        center: (i16, i16),
        start_angle: F2Dot14,
        end_angle: F2Dot14,
        var_index_base: Option<u32>,
    },
    PushGroup(CompositeMode),
    PopGroup(CompositeMode),
    BeginColrGlyph { glyph: u32, skip_to: u32 },
    EndColrGlyph,
}

pub(crate) const V1_TAPE_SLOTS: usize = 64;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct TapeSlot {
    colr_ptr: usize,
    colr_len: usize,
    glyph: u32,
    ops_start: u32,
    ops_len: u32,
    stops_start: u32,
    stops_len: u32,
    clip_box: Option<colr::ClipBox>,
    bounded: bool,
    valid: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct V1TapeCache {
    slots: [TapeSlot; V1_TAPE_SLOTS],
    next_slot: usize,
    ops: Vec<Op>,
    tape_stops: Vec<TapeStop>,
}

impl Default for V1TapeCache {
    fn default() -> Self {
        Self {
            slots: [TapeSlot::default(); V1_TAPE_SLOTS],
            next_slot: 0,
            ops: Vec::new(),
            tape_stops: Vec::new(),
        }
    }
}

#[derive(Clone, Default, Debug)]
pub(crate) struct V1Stacks {
    glyphs: Vec<u32>,
    layers: Vec<u32>,
    stops: Vec<ColorStop>,
    tape: V1TapeCache,
}
```

`sofel-raster` 側の `MaskCells`、`PaintMask::intersect`、および `unpremultiply_bgra_to_rgba_into` の公開型および内部構造は次のとおりである。

```rust
// crates/sofel-raster/src/paint_mask.rs

#[derive(Clone, Default, Debug)]
pub struct MaskCells {
    cells: Vec<(i64, i64)>,
    row_bounds: Vec<(u32, u32)>,
}

impl PaintMask {
    /// Multiplies `parent` coverage by nonzero-winding glyph coverage and
    /// returns the tight `[x0, y0, x1, y1]` touched bounding box when non-empty.
    pub fn intersect_bounded(
        &self,
        left: i32,
        top: i32,
        width: usize,
        parent: &mut [u8],
        cells: &mut MaskCells,
        budget: &mut usize,
    ) -> Option<Option<[usize; 4]>>;
}

// crates/sofel-raster/src/blend.rs

/// Converts premultiplied BGRA rows `pitch` bytes apart into tight straight RGBA bytes
/// inside `out`, reusing `out`'s existing allocation.
pub fn unpremultiply_bgra_to_rgba_into(
    pixels: &[u8],
    width: u32,
    rows: u32,
    pitch: usize,
    out: &mut Vec<u8>,
);
```

なお、既存の `PaintMask::intersect` は `intersect_bounded(...).map(|_| ())` を呼ぶ薄い互換ラッパとして残す。

## 不変条件

- I1: 任意のフォント（`COLRv1`、`COLRv0`、`SVG `、`CBDT`、`sbix`、および非カラー）と任意の可変軸座標および任意サイズにおいて、`ColorTables`、`V1TapeCache`、および `ColrFitsCache` を経由した `glyph_color_format`、`color_formats_with`、`glyph_extents`、`paint`、`paint_recording`、および `render_color_with` の出力が、変更前の実装および HarfBuzz 参照実装と全コマンド、全境界値、および全 BGRA ピクセル値で一致する。
- I2: `ColrFitsCache`（16 スロット）および `V1TapeCache`（固定スロット）は、`17` 種類以上のフォントや多数のグリフを交互や反復で描画した場合でも置換と無効化（`Scratch::clear` を含む）が破綻せず、同じアドレスに別フォントを再配置した後に `clear()` を呼べば前の判定やテープを誤用しない。
- I3: サイクルを含む不正な `COLR` グラフ（`PaintColrLayers` 循環および `PaintColrGlyph` 循環）、深さ `64` 超、辺数 `16384` 超、または `BUDGET_GLYPH` 超過グラフでも、`Op` テープ展開と `Op::Enter` および `Op::BeginColrGlyph` の実行はパニックや無限ループを起こさず変更前の `Ctx` と同一の打ち切り位置、外側 `pop_*` 呼び出し、および `Bounded` 判定を返す。
- I4: `PaintMask::intersect_bounded` および `PaintMask::intersect` は、空の輪郭、クリップ領域外の輪郭、マスク左右端をまたぐ横長エッジ、および連続再利用された `MaskCells` のすべてで、全行全列ゼロ初期化版の `PaintMask::intersect` と 1 バイトも違わないマスク配列を返す。
- I5: `unpremultiply_bgra_to_rgba_into` は、任意の `(b, g, r, a)` 全 `256 × 256` 組および `pitch` と `width * 4` の大小、空入力、および非整列幅において、従来の `(c * 255 + a / 2) / a` 計算とビット一致し、十分な容量を持つ `out` への連続呼び出しで再確保を起こさない。
- I6: `sofel-color`、`sofel-bitmap`、`sofel-raster`、`sofel-glyph-render` の全クレートが `#![no_std]` と `#![forbid(unsafe_code)]` を維持し、既定の公開型シグネチャ（`Scratch: Clone + Default + Debug`、`ColorScratch: Clone + Default + Debug`）を壊さない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `16` フォント以下の混在 `COLRv1` 列と `17` フォント以上の混在列（`clear()` 前後） | `16` 以下では `v1_fits` 再実行なし、`17` 以上と `clear()` 後でも全ピクセルと形式判定が一致する | I1, I2 |
| `PaintColrGlyph` 自己参照、相互循環、深さ `65`、および `BUDGET_GLYPH` 超過の不正 `COLR` | 有限時間で停止し、変更前 `v1::paint` と同一コマンド列および有界性判定を返す | I1, I3 |
| 変位座標ありの可変 `COLRv1`（`PaintVar*` と `ClipBox` format 2） | キャッシュヒット時も最新 `Instance` 座標のデルタを反映し、HarfBuzz と一致する | I1, I3 |
| `CBDT` と `sbix` を両方持つフォントおよび `cbdt_png` のみのフォント | `glyph_color_format` が `Cbdt` / `Sbix` を変更前と同一に判定し、不要な `sbix` 走査を省く | I1 |
| 大きな背景クリップの後に狭い小グリフを同一 `MaskCells` で連続ラスタライズ | 前回の残余セルが混入せず、全ゼロ化版 `PaintMask::intersect` と全バイト一致する | I4 |
| 全 `(c, a) ∈ 0..=255 × 0..=255`、および `width=1, 7, 64`、空スライスの `unpremultiply_bgra_to_rgba_into` | 除算版とビット一致し、ウォームアップ後の再確保回数が `0` 回になる | I5 |

## 受けいれ条件

- A1: `cargo test -p sofel-font -p sofel-bitmap -p sofel-color -p sofel-raster -p sofel-glyph-render -p sofel-conformance` が全件通過すること。
- A2: 計数アロケータを用いたテストで、ウォームアップ済みの `Scratch`、`ColorScratch`、`MaskCells`、および出力 `RgbaImage` を用いた連続 `colr_extents`（`ClipBox` なし含む）および `render_glyph_color_into` と `unpremultiply_bgra_to_rgba_into` において、定常状態のヒープ確保回数が `0` 回であること。
- A3: `scripts/bench-compare.sh` を本 ADR 適用前（`--base`）と適用後（`--head`）で比較実行し、かつ HarfBuzz 比較値（`bench` の `COLRv1 paint`、`glyph color format`、`color glyph extents`、`COLRv0 raster 48px`、および `diverse` の `colrv1` と `cbdt` と `colrv0`）において、主要対象の幾何平均および個別の目標項目（`COLRv1 paint`、`diverse colrv1`、`glyph color format`、`color glyph extents`）で HarfBuzz 比 `<= 0.50x`（`2x` 以上の高速化）を達成すること。
- A4: `scripts/bench-compare.sh` で定める比較の条件は、同一ホストで `--harness bench`（`--filter colr` 相当を含むカラー項目全体）と `--harness diverse` を `--rounds 4` 以上（Linux 環境では `taskset -c 0` 固定）で交互計測して同一の `testdata.lock`（HarfBuzz `3df40d9b`）を基準に比率を判定することであり、プロトタイプ実測でこの `<= 0.50x` 要件を満たせない場合は本 ADR を `accepted` に進めず `discarded` へ遷移させること。
- A5: `scripts/check-deps.sh` が通過し、`#![no_std]` と `#![forbid(unsafe_code)]` の制約違反がないこと。

## テスト設計

- `adr0253_i1_i2_colr_fits_lru_handles_17_fonts_and_clear`: `16` 種類の異なる `COLR` テーブルを `Scratch` に通した後に再ヒットすること、および `17` 種類目を挟んだ場合と `Scratch::clear()` 後に同一アドレス領域へ別データを置いた場合でも誤判定しないことを検証する（`crates/sofel-color/tests/`）。
- `adr0253_i1_color_tables_matches_unshared_api`: `COLRv1`、`COLRv0`、`SVG `、`CBDT`、`sbix`（および `CBDT` と `sbix` 混在）の各フォントで `ColorTables` 経由と既存トップレベル関数の `glyph_color_format`、`color_formats`、`glyph_extents`、`paint` の完全一致を検証する（`crates/sofel-color/tests/`）。
- `adr0253_i1_i3_v1_tape_matches_direct_walk_on_cycles_and_vars`: 正常 `COLRv1`、可変軸付き `PaintVar*`、`PaintColrGlyph` で `color_glyph` が `true` を返すカスタム `Painter`、循環グラフ、深さ超過、予算超過ケースを `Op` テープ経由と変更前参照走査で比較し、コマンド列と `Bounded` 判定の一致を検証する（`crates/sofel-color/src/v1.rs` ユニットテストおよび `crates/sofel-color/tests/`）。
- `adr0253_i4_paint_mask_sparse_sweep_matches_full_clear`: 空輪郭、クリップ境界外の辺、左右はみ出し辺、大小交互の輪郭を同一 `MaskCells` へ連続投入し、`intersect_bounded` の結果配列が全ゼロ初期化参照実装と全バイト一致することを検証する（`crates/sofel-raster/src/paint_mask.rs` ユニットテスト）。
- `adr0253_i5_unpremultiply_fixed_point_matches_division`: 全 `256 × 256` 通りの `(c, a)` ペアで `UNPREMUL_RECIP` による計算が `(c * 255 + a / 2) / a` と一致することを検証する（`crates/sofel-raster/src/blend.rs` ユニットテスト）。
- `adr0253_a2_i4_paint_mask_zero_alloc`: [ADR 0185](0185-unsafe-counting-allocators-in-tests.md) に従う独立した計数アロケータ統合テストバイナリとして置き、ウォームアップ済みの `MaskCells` を再利用した連続 `PaintMask::intersect_bounded` でヒープ確保が `0` 回であることを検証する（`crates/sofel-raster/tests/adr0253_allocation.rs`）。
- `adr0253_a2_warm_colr_extents_zero_alloc`: [ADR 0185](0185-unsafe-counting-allocators-in-tests.md) に従う独立した計数アロケータ統合テストバイナリとして置き、`ClipBox` なしの連続 `colr_extents` で `GlyphScratch` 再利用によりウォームアップ後のヒープ確保が `0` 回であることを検証する（`crates/sofel-color/tests/adr0253_allocation.rs`）。
- `adr0253_a2_i5_warm_render_and_unpremultiply_zero_alloc`: [ADR 0185](0185-unsafe-counting-allocators-in-tests.md) に従う独立した計数アロケータ統合テストバイナリとして置き、連続 `render_glyph_color_into` と `unpremultiply_bgra_to_rgba_into` でウォームアップ後のヒープ確保が `0` 回であることを検証する（`crates/sofel-glyph-render/tests/adr0253_allocation.rs`）。
- `adr0253_a3_a4_bench_compare_colr_half_hb`: 実装完了後のプロトタイプに対して `scripts/bench-compare.sh --subject adr0253-color --harness bench` および `--harness diverse` を実行し、カラー項目群が HarfBuzz 比 `<= 0.50x` に収まることを確認する（未達なら本 ADR を `discarded` とする）。

## トレードオフ

`V1Stacks::tape` 内に `V1TapeCache`（`ops` と `tape_stops` のアリーナおよび固定 `64` スロット表）を持つ設計は、`Scratch` のメモリ占有量を数キロバイトから数十キロバイト程度増やす。
しかし、`COLRv1` グリフは同一グリフが文字ランやアイコン描画で繰り返し参照される上、テーブル構造の解析とサイクル検証と `Bounded` 判定を 1 回きりに圧縮できるため、毎回の二回走査とビッグエンディアン復号を続けるよりも実行時間と命令キャッシュ効率の面で大きく有利である。

他方で、`ColorTables` に加えて既存の `&Font<'_>` 引数 API でも `Scratch` にテーブルキャッシュを埋め込む案も考えられるが、ライフタイム `'a` を持たない `Scratch` に `&'a [u8]` 参照を置くと `#![forbid(unsafe_code)]` 下で所有権と再利用時の安全性検証コストが増える。
そのため、`ColorTables<'a>` は借用ハンドルとして公開しつつ内部呼び出しで 1 回だけ生成する設計を採る。

また、`unpremultiply_bgra_to_rgba_into` の 256 エントリ `u32` 表（`1 KiB`）はわずかな `.rodata` を増やす。
しかし、この表により 1 画素ごとの除算命令をなくしつつ、`write_unpremultiplied_rgba` とのコード重複も同時に解消できる。

## 参考文献

- [docs/research/2026-12-18-beating-hb-ft-by-2x.md](../research/2026-12-18-beating-hb-ft-by-2x.md)
- [docs/research/2026-12-18-sofel-2x-speedup-investigation.md](../research/2026-12-18-sofel-2x-speedup-investigation.md)
- [docs/research/2026-12-18-post-adr0252-bench-and-speedups.md](../research/2026-12-18-post-adr0252-bench-and-speedups.md)
- [crates/sofel-color/src/lib.rs](../../crates/sofel-color/src/lib.rs)
- [crates/sofel-color/src/paint.rs](../../crates/sofel-color/src/paint.rs)
- [crates/sofel-color/src/v1.rs](../../crates/sofel-color/src/v1.rs)
- [crates/sofel-bitmap/src/lib.rs](../../crates/sofel-bitmap/src/lib.rs)
- [crates/sofel-raster/src/paint_mask.rs](../../crates/sofel-raster/src/paint_mask.rs)
- [crates/sofel-raster/src/blend.rs](../../crates/sofel-raster/src/blend.rs)
- [crates/sofel-glyph-render/src/colr_raster.rs](../../crates/sofel-glyph-render/src/colr_raster.rs)
- [crates/sofel-glyph-render/src/text.rs](../../crates/sofel-glyph-render/src/text.rs)
- [ADR 0023: カラーグリフと絵文字（`Painter`、`sofel-color`、`sofel-bitmap`）](0023-color-glyphs.md)
- [ADR 0066: カラーグリフの画像を復号し、塗りを画素に合成する](0066-color-glyph-pixels.md)
- [ADR 0095: 描画のクレートにCOLRv1の描画を含め、数学の関数を自前で持つ（ADR 0087とADR 0066の修正）](0095-glyph-render-math-and-colrv1.md)
- [ADR 0165: カラー描画の検証結果と作業領域を、呼び出し側が持つ値で再利用する](0165-reuse-color-rendering-work-area.md)
- [ADR 0168: 画素と展開のループを、unsafe を使わずに自動ベクトル化できる形に書きかえる](0168-autovectorize-pixel-loops.md)
- [ADR 0185: 確保を数えるアロケータのために、テストのターゲットに限って unsafe を許す（ADR 0169 の修正）](0185-unsafe-counting-allocators-in-tests.md)
- [ADR 0245: ColorScratch に PaintMask と記録コマンド領域を保持し COLRv1 の再確保を省く](0245-reuse-recording-and-paint-mask-in-colr-raster.md)
- [ADR 0255: 直接 L1 密セル書き込みと SIMD 掃引によるラスタライズ高速化](0255-direct-dense-rasterizer-and-simd-sweep.md)
