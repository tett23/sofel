# ADR 0158: 埋め込みビットマップグリフと文字列のグレースケールおよびカラー画像合成の公開 API を追加する

Status: accepted-pending

## 文脈

外部から `sofel` のライブラリだけを使って描画を行う場合、単字の `CBDT` と `sbix` を含む固定ストライクのビットマップ選択と描画、乗算済み BGRA から乗算なし RGBA への変換、そしてシェーピング結果を用いた文字列のグレースケール画像およびカラー画像の合成が必要になる。
現状ではこれらの機能が `sofel-cli` 内部に閉じているうえ、文字列のカラー描画自体はまだ実装されていない。

## 調査した事項

現行 `HEAD`（`fd528cfa`）のソースを確認したところ、次の実態がある。

- `colr_raster::render`（`render_color` が最初に呼ぶ内部関数、[colr_raster.rs](../../crates/sofel-glyph-render/src/colr_raster.rs#L124-L191)）は、`COLRv1` に加えて PNG 形式の `CBDT` と `sbix` も縮小拡大付きで描画でき、[render_color](../../crates/sofel-glyph-render/src/lib.rs#L440-L469) はその後 `SVG ` と `COLRv0`、そして灰色フォールバックまで扱う。
- しかし、`sofel-cli` の通常描画（[render.rs](../../crates/sofel-cli/src/render.rs#L470-L481)）では `render_color` より前に `bitmap_image`（[L913-L966](../../crates/sofel-cli/src/render.rs#L913-L966)）を呼び、FreeType の `FT_Match_Size`（`sofel_bitmap::match_strike`）に一致する固定ストライクから `Bgra`、`Mono`、`Gray2`、`Gray4`、および `Gray` の画像を直接取り出して PGM か PAM のバイト列にしている。この固定ストライク選択付き描画関数はライブラリに公開されていない。
- また、`render_color` が出力する `BgraImage` は乗算済み BGRA であり、`pam_image`（[render.rs](../../crates/sofel-cli/src/render.rs#L996-L1019)）が行う乗算なし RGBA への変換関数も `sofel-raster` や `sofel-glyph-render` に公開されていない。
- 文字列画像合成 `draw_positions`（[text_image.rs](../../crates/sofel-cli/src/text_image.rs#L156-L282)）は `sofel-cli` の非公開関数で、26.6 座標丸め（`round_26_6` と `ceil_26_6`）と被覆率のアルファ合成を行って PGM バイト列を書き出す。
- [ADR 0071](0071-unified-sofel-cli.md#L73-L84) は `sofel render` での文字列のカラー描画を「実装しないこと」とし、`--text` と `--color` や `--palette` の併用を終了コード 2 で拒んでいる（[render.rs](../../crates/sofel-cli/src/render.rs#L340-L348)、[text_render_cmd.rs](../../crates/sofel-cli/tests/text_render_cmd.rs#L86-L87)）。一方、`sofel-shape` 自体は既に絵文字の合字や ZWJ シーケンスを単一グリフや配置済みグリフ列にシェーピングできる（[lib.rs](../../crates/sofel-shape/src/lib.rs#L55-L78)）。

## 実装すること

### クレートの配置と依存の追加

1. **`sofel-raster`** に乗算なし RGBA の画像型 `RgbaImage` と乗算済み BGRA からの変換関数を置く（既に `BgraImage` が同クレートにあるため）。
2. **`sofel-glyph-render`** に `sofel-shape` への依存を追加し（`sofel-shape` は `sofel-font`、`sofel-geom`、および `sofel-unicode` のみに依存するため循環しない）、固定ストライクのビットマップ描画、文字列のグレースケール合成、文字列のカラー合成、およびそれらを呼び出す関数をまとめる。これにより文字列合成だけのための小規模クレートを増やさず、`#![no_std]` と `wasm32` 対応も保つ。

### 公開する型と関数の署名

`crates/sofel-raster/src/blend.rs`（`crates/sofel-raster/src/lib.rs` から再公開）に次を追加する。

```rust
/// An unpremultiplied straight RGBA image placed like [`BgraImage`]: 4 bytes
/// per pixel (`r`, `g`, `b`, `a`), `4 × width` bytes per row, rows from the top.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct RgbaImage {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub rows: u32,
    pub pixels: Vec<u8>,
}

/// Converts premultiplied BGRA rows `pitch` bytes apart into tight straight RGBA bytes,
/// rounding `(c * 255 + a / 2) / a` (`0` when `a == 0`, clamped at `255`).
pub fn unpremultiply_bgra_to_rgba(
    pixels: &[u8],
    width: u32,
    rows: u32,
    pitch: usize,
) -> Vec<u8>;

impl BgraImage {
    /// Converts this premultiplied BGRA image into a straight RGBA image.
    pub fn to_unpremultiplied_rgba(&self) -> RgbaImage;
}
```

`crates/sofel-glyph-render/src/lib.rs`（および内部 `text` モジュール）に次を追加する。
なお、`FaceImage` と `RenderedImage::Gray` の画素は従来どおり被覆率（0 が地、255 がインク）とする。

```rust
/// One rendered glyph or composed string image, either 8-bit grayscale coverage or straight RGBA.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderedImage {
    Gray(FaceImage),
    Rgba(sofel_raster::RgbaImage),
}

/// Why text rendering failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextImageError {
    Overflow,
    Render(RenderError),
}

/// Renders an embedded bitmap strike at `ppem` matching FreeType's `FT_Match_Size`.
/// Returns `None` when no strike matches or `glyph` has no bitmap in the matched strike.
pub fn render_bitmap_strike(
    font: &sofel_font::Font<'_>,
    glyph: GlyphId,
    ppem: u16,
) -> Option<RenderedImage>;

/// Renders one sfnt glyph in color mode (`COLRv1`, `SVG `, `CBDT`, `sbix`, `COLRv0`, or gray fallback).
/// When `allow_bitmap_strike` is true and the instance is at default location, exact `match_strike`
/// bitmaps take priority before `render_color`.
pub fn render_glyph_color(
    outlines: &Outlines<'_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    options: &PaintOptions<'_>,
    allow_bitmap_strike: bool,
    scratch: &mut Scratch,
    raster: &mut Rasterizer,
) -> Result<RenderedImage, RenderError>;

/// Composites rendered grayscale glyph bitmaps placed by `glyphs` into one coverage `FaceImage`.
pub fn compose_gray_glyphs(
    glyphs: &sofel_shape::GlyphBuffer,
    render: impl FnMut(GlyphId) -> Result<FaceImage, TextImageError>,
) -> Result<FaceImage, TextImageError>;

/// Shapes one line on an sfnt outline instance and composites a grayscale coverage image.
pub fn render_text_gray_sfnt(
    outlines: &Outlines<'_, '_, '_>,
    ppem: u16,
    text: &str,
    features: &[sofel_shape::Feature],
    props: Option<sofel_shape::SegmentProperties>,
) -> Result<FaceImage, TextImageError>;

/// Shapes one line on a common [`sofel_font::Face`] and composites a grayscale coverage image.
pub fn render_text_gray_face(
    face: sofel_font::Face<'_>,
    ppem: u16,
    strike: Option<u32>,
    text: &str,
    features: &[sofel_shape::Feature],
    props: Option<sofel_shape::SegmentProperties>,
) -> Result<FaceImage, TextImageError>;

/// Composites rendered glyphs (`Gray` tinted by `foreground`, or `Rgba`, or empty glyph) placed by
/// `glyphs` using premultiplied Porter-Duff `SrcOver`, and returns straight RGBA pixels.
pub fn compose_color_glyphs(
    glyphs: &sofel_shape::GlyphBuffer,
    foreground: sofel_font::geom::Color,
    render: impl FnMut(GlyphId) -> Result<RenderedImage, TextImageError>,
) -> Result<sofel_raster::RgbaImage, TextImageError>;

/// Shapes one line (including emoji ZWJ, skin-tone, flag, and keycap sequences) and composites
/// one straight RGBA image.
pub fn render_text_color(
    outlines: &Outlines<'_, '_, '_>,
    ppem: u16,
    options: &PaintOptions<'_>,
    allow_bitmap_strike: bool,
    text: &str,
    features: &[sofel_shape::Feature],
    props: Option<sofel_shape::SegmentProperties>,
) -> Result<sofel_raster::RgbaImage, TextImageError>;
```

### 文字列のカラー描画と CLI の更新

1. `render_text_color` のシェーピング時、グリフ外接矩形コールバックは `instance.glyf_extents(g)`、`sofel_color::scaled_glyph_extents(outlines, g.0, &hb_scale, &mut color_scratch)`、および `outlines.glyph_extents(g)` を使い、`sbix` と `CBDT` と `COLR` のみのフォントでも正しい配置境界を得る。
2. 文字列内のスペースや制御記号など空のグリフ（`width == 0 || rows == 0`）はエラーにせず、ペン位置だけを進めてキャンバス幅の算出に含める。モノクロ輪郭フォールバック時は `options.foreground` で着色したうえで、全グリフを出力順に Porter-Duff `SrcOver` で乗算済み BGRA キャンバスへ合成し、最後に `to_unpremultiplied_rgba()` で乗算なし RGBA に戻す。空文字列または全空白では最小 `1 × 1` の透明 RGBA（`[0, 0, 0, 0]`）を返す。
3. `sofel-cli` の `bitmap_image`、`pam_image`、`draw_positions`、`render.rs` の単字カラー出力は上のライブラリ関数を呼び出す形へ移し、既存機能（PGM の `!v` 反転や `# left ... top ...` ヘッダーを含む）の全出力バイト列を変えない。
4. 統一 CLI `sofel render` では `--text`（および `--text-file`）と `--color`（ならびに `--color` 同伴時の `--palette N`）の併用を許可して `P7` PAM（`RGB_ALPHA`）を標準出力へ書く。`--color` を付けずに `--palette` を指定する誤りは従来どおり終了コード 2 で拒む。

この変更の採択時、[ADR 0071](0071-unified-sofel-cli.md) の「文字列の描画」、「実装しないこと（文字列のカラー描画）」、および「不変条件 I6（`--color` と `--palette` 併用禁止部分）」を本 ADR が置換する形で記録し、`adr0071_i6_text_usage`（[text_render_cmd.rs](../../crates/sofel-cli/tests/text_render_cmd.rs#L86-L87)）の `--text --color` 検査を本 ADR のテスト番号へ移す。

## 実装しないこと

段落の折り返し、双方向文字列のラン分割、別書体へのフォントフォールバック、可変軸以外のテキスト装飾。
`--color` を伴わない通常文字列描画（`render_text_gray_*` と `sofel render --text` の PGM 出力）の計算式と出力バイト列の変更。
`Type 42` 以外の旧形式フォントへのカラー文字列描画対応。

## 不変条件

- I1: `unpremultiply_bgra_to_rgba` の各チャンネル出力は、乗算済み値 `c` と `a ∈ 0..=255` について `a == 0` なら `0`、それ以外は `(c * 255 + a / 2) / a` の `255` 上限値となり、CLI の `pam_image` と一致する。
- I2: `render_bitmap_strike` は `FT_Match_Size` に一致するストライクがあるとき、`Mono`、`Gray2`、`Gray4`、および `Gray` では CLI の反転前被覆率と一致する `RenderedImage::Gray` を、`Bgra` では乗算なし `RenderedImage::Rgba` を返す。
- I3: `compose_gray_glyphs` と `sofel-cli` の文字列 PGM 描画は、空文字列、空白、合字、負のベアリング、カーニングを含めて従来の `draw_positions` と画素値および寸法が 1 バイトも違わない。
- I4: `render_text_color` は `COLR`、`CBDT`、`sbix`、`SVG ` の各形式、および絵文字シーケンス（肌の色、ZWJ、国旗、キーキャップ）、モノクロ文字混在、空グリフを含む文字列について、パニックやエラーを起こさず出力順 `SrcOver` で合成された正しい寸法の `RgbaImage` を返す。
- I5: 統一 CLI で `--text` と `--color`（または `--color --palette N`）を併用したときは `P7` PAM を出力して終了コード `0` を返し、`--color` 無しで `--palette` を付けたときは従来どおり終了コード `2` で拒む。既存の単字描画および非カラー文字列の CLI テストは変更前と出力バイト列が一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `BgraImage` の `a = 0` および `a = 128, c = 64` などの全境界画素 | `a = 0` は `[0,0,0,0]`、`a = 128` は四捨五入した RGBA に戻る | I1 |
| `CBDT`/`sbix` の一致 ppem ストライク、不一致 ppem | 前者は `Some(Rgba)`、後者は `render_bitmap_strike` が `None`（`render_glyph_color` では縮小拡大描画） | I2 |
| 空文字列 `""`、空白 `" "`（グレースケールとカラー） | 最小 `1 × 1`（空白は送り幅分）、カラーは `[0, 0, 0, 0]` を返し、失敗しない | I3, I4 |
| 合字を含む絵文字列（`👍🏽`、`👨‍👩‍👧‍👦`、`🇯🇵`、`1️⃣` など）と色付き＋灰色の混在列 | 単一グリフまたは位置調整済み複数グリフが重なりを含め `SrcOver` で一枚の `RgbaImage` になる | I4 |
| `sofel render --color --text A font.ttf` と `--text A --palette 0 font.ttf` | 前者は PAM 出力で終了コード `0`、後者は終了コード `2` | I5 |

## 受けいれ条件

- A1: `sofel-cli` の `bitmap_image`、`pam_image`、および `draw_positions` が上の公開関数を呼ぶ形に置き換わり、既存の全 CLI テストおよびフィクスチャの出力バイト列が一致する。
- A2: `render_text_color` と CLI の `--color --text` が、COLR と埋め込み PNG ビットマップ（絵文字シーケンス含む）を正しく合成した RGBA 画像を返す。
- A3: `scripts/check-deps.sh` が通り、`sofel-raster` と `sofel-glyph-render` の `wasm32-unknown-unknown` ビルドおよび `wasm32-wasip1` 単体テストが通る。

## テスト設計

- I1：`adr0158_i1_unpremultiply_bgra_to_rgba_matches_pam_formula` で、`a = 0..=255` と `c = 0..=255` および複数ピッチ（`pitch > 4 * width` を含む）の出力を検証する。
- I2：`adr0158_i2_render_bitmap_strike_matches_cli_modes` で、合成 `Mono`、`Gray2`、`Gray4`、`Gray`、および `Bgra` ストライクと不一致 ppem を比較する。
- I3：`adr0158_i3_compose_gray_glyphs_matches_legacy_text_image` で、空、空白、合字、`AV` カーニング、負のベアリングを持つ合成フォントを従来の PGM バイト列と比較する。
- I4：`adr0158_i4_render_text_color_composites_colr_and_emoji_sequences` で、テスト内に構成した `COLR` v0/v1 と `sbix`/`CBDT` フォントを使い、重なり合う 2 グリフ、空白混在、カラーとモノクロの混在、および GSUB 合字になる絵文字シーケンスの `RgbaImage` 画素と寸法を確かめる。
- I5：`adr0158_i5_cli_render_allows_color_text_and_rejects_bare_palette` で、`text_render_cmd.rs` にカラー文字列の成功検査を追加し、`--text --palette` 単用のみ終了コード 2 を保つ。

## トレードオフ

`sofel-glyph-render` に `sofel-shape` への依存を 1 辺足すことで、単一グリフと文字列のグレースケールおよびカラー描画を 1 クレートで提供できるが、シェーピングが不要な呼び出し側の依存に `sofel-shape`（と `sofel-unicode`）が加わる。
別案として新クレート `sofel-text-render` を立てる選択肢もあったが、ワークスペースのクレート数が既に多い点（[ADR 0003](0003-crate-layers.md#L114)）と `ktav` が依存するクレート数を抑える観点から、`sofel-glyph-render` にまとめた。

## 参考文献

- [クレートの層と依存の向き](0003-crate-layers.md)
- [カラーグリフの画素一致](0066-color-glyph-pixels.md)
- [統一 CLI と文字列描画](0071-unified-sofel-cli.md)
- [no_std のグリフ描画クレート](0087-glyph-render-crate.md)
- [CLI の render 実装](../../crates/sofel-cli/src/render.rs)
- [CLI の文字列描画実装](../../crates/sofel-cli/src/text_image.rs)
