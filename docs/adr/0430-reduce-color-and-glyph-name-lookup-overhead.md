# ADR 0430: 色つき字形と字形名の重複探索、不要輪郭ロード、および合成バッファ再確保を削減する

Status: accepted-pending

## 文脈

2026-12-30 の `origin/main`（`866e33f5`、fat LTO、`SOFEL_PAIRED_MS=400`）での統合計測では、カラー字形と字形名の一部に HarfBuzz または FreeType 比で `0.50x` を超える項目が残っている。
具体的には、`NotoSerifMyanmar-Regular` の `glyph names` が HB 比 `0.663x`、`extra/color-svg` の `SVG documents` が HB 比 `0.557x`、`TwemojiMozilla.subset` と `test_glyphs-glyf_colr_1` の `COLRv0 raster` が FT 比 `0.503x〜0.567x`、`extra/color-cff` と `test_glyphs-glyf_colr_1` の `COLRv1 paint` が FT 比 `0.509x〜0.512x`、`test_glyphs-glyf_colr_1` と `TwemojiMozilla.subset` の `color glyph extents` が HB 比 `0.664x〜0.899x` である。

これらの遅延は、[root ADR 0401](0401-color-index-bitmap-tables-and-precomputed-colrv1-ops.md)、[root ADR 0407](0407-lookup-indexes-and-fixed-costs-of-font-queries.md)、および [root ADR 0130](0130-stream-colrv0-layers-and-palette.md) が残した重複探索、不要な輪郭の読み込み、未使用のパレット切り出し、および矩形拡張ごとのヒープ再確保に起因する。
本 ADR は、すべて安全な Rust（`#![forbid(unsafe_code)]`）のまま、既存の出力および公開 API の意味論を保ってこれら 4 群の固定費を削減する設計を決める。

この文書で「HB 比」と「FT 比」は、sofel の CPU サイクル数をそれぞれ HarfBuzz と FreeType の CPU サイクル数で割った値を指し、小さいほど速い。

## 調査した事項

対象コードと計測結果（`wave1-1.tsv` および `wave1-2.tsv`）から、次の事実を確認した。

- `crates/sofel-font/src/names.rs:1103-1118` および `744-762`: `GlyphNames::post_name` が `&dyn Fn` クロージャ越しに `Font::hb_glyph_name` と `GlyphNames::string` を呼び出し、`GlyphNames::string` が非 Macintosh 名のたびに `self.font.hb_post()`、`p.names_offset()`、および `self.font.table(post::TAG)`（SFNT ディレクトリの二分探索）を毎回実行している。`wave1-1.tsv:38` では `NotoSerifMyanmar-Regular glyph names` が `37,984 / 57,314 = 0.663x`（`wave1-2.tsv:38` で `0.659x`）である。
- `crates/sofel-color/src/lib.rs:507-516` および `crates/sofel-color/src/paint.rs:121-128, 168-170`: `svg_document` が `svg_doc(font, glyph)` を呼んだ後に `svg(font)?.record(i)` を再度呼び出しており、1 回の問い合わせにつき `font.table(svg::TAG)` と `Svg::new` を 2 回実行している。`wave1-1.tsv:55` では `extra/color-svg SVG documents` が `786 / 1,410 = 0.557x`（`wave1-2.tsv:55` で `0.558x`）である。
- `crates/sofel-glyph-render/src/lib.rs:569, 584-621` および `crates/sofel-raster/src/blend.rs:178-224`: `render_colr_v0` は [root ADR 0130](0130-stream-colrv0-layers-and-palette.md) に従い `colr_layer_range` の確認前に `outlines.load(glyph, ...)` で本体輪郭を読み込み、COLRv0 層が存在するときはその結果を捨てている。また、`render_color_with_tables` は解決済みの `ColorTables` を渡さず `render_colr_v0` を呼び、`COLR` と `CPAL` を再度探索・解析している。さらに `blend_layer` は境界ボックスの拡張ごとに `alloc::vec![0u8; ...]` を新規確保している。`wave1-1.tsv` では `TwemojiMozilla.subset COLRv0 raster` が FT 比 `0.567x`（12px）、`0.557x`（24px）、`0.511x`（48px）、`test_glyphs-glyf_colr_1 COLRv0 raster` が `0.527x`（12px）、`0.503x`（24px）、`0.511x`（48px）である。
- `crates/sofel-color/src/lib.rs:646-718`、`crates/sofel-color/src/paint.rs:174-184`、`crates/sofel-color/src/index.rs:124-148`、`crates/sofel-font/src/var.rs:2147-2157`、および `crates/sofel-font/src/hb_glyf.rs:81-106`: `painted_extents`（`colr_extents` 経路）は `varied_glyf_control_box` を呼ぶが、`!self.location.hb_nonzero` では `None` が返るため、非可変の単純 `glyf` 層字形でも毎回 `outlines.load` で全点を復号している。また `paint_colr_only` はパレット色を使わない `ExtentsPainter` 向けでありながら `Colors::from_cpal` と色の解決を実行している。さらに `ColorIndex::paint` は `self.format(glyph)` を 2 回引き、`ColrV0` 字形を `tables.paint` へ流して `COLRv1` と `find_base_glyph` を再探索している。`wave1-1.tsv` では `color glyph extents` が HB 比 `0.899x`（`test_glyphs-glyf_colr_1`）と `0.664x`（`TwemojiMozilla.subset`）、`COLRv1 paint` が FT 比 `0.509x`（`test_glyphs-glyf_colr_1`）と `0.512x`（`extra/color-cff`）である。

## 実装すること

### 1. `GlyphNames` での `post` 表と文字列プール位置の保持

`crates/sofel-font/src/names.rs` の `GlyphNames<'a, 'b>` に、解決済みの `post: Option<Post<'a>>` と `post_pool: &'a [u8]`（`post` 表スライスの `names_offset()` 以降の部分）を保持し、`Font::glyph_names` と `Font::glyph_names_from` の構築時に一度だけ設定する。
`GlyphNames::post_name` と `GlyphNames::string` は `&dyn Fn` クロージャと `self.font.table(post::TAG)` を通さず、保持した `post` と `post_pool` を直接参照して名前を返す。

### 2. `svg_document` の単一探索化と `ColorTables::svg_document`

`crates/sofel-color/src/lib.rs`（および `paint.rs`）で、`svg(font)` を 1 回だけ呼んで字形検索・範囲取得・文書スライス取得を一気に行う内部関数 `svg_document_of` を導入し、`svg_document` から呼ぶ。
あわせて `ColorTables::svg_document(&self, glyph: u32) -> Option<SvgDocument<'a>>` を追加し、事前解決済みの `self.svg` を再利用できるようにする。

### 3. `COLRv0` 本体輪郭の遅延ロード、`ColorTables` 引き継ぎ、および `blend_layer` のその場拡張

`crates/sofel-glyph-render/src/lib.rs` の `render_colr_v0` と `render_color_with_tables` について、有効な COLRv0 層が存在する字形では事前の `outlines.load(glyph, ...)` を省き、層が存在しないときと層の描画が失敗したときだけ本体輪郭を読み込んで灰色描画へフォールバックする。
また、`ColorTables::colr` と `ColorTables::cpal` のアクセサを追加し、`render_color_with_tables` が解決済みの `COLR` と `CPAL` ビューを内部補助関数 `render_colr_v0_with` へ渡すことで再探索と再解析を省く。`render_colr_v0` 単体呼び出しでも、`COLR` に基本グリフ記録がある場合にだけ `CPAL` を引く。

`crates/sofel-raster/src/blend.rs` の `blend_layer` では、境界ボックス拡張時に `alloc::vec![0u8; ...]` を新規確保する代わりに、`dst.pixels` を `resize(new_len, 0)` して既存行を末尾行から逆順に `copy_within` で移動し、移動元の露出領域をゼロ埋めすることで既存確保容量を再利用する。

### 4. 非可変単純 `glyf` のヘッダ箱高速経路と不要 `Colors::from_cpal` 省略

`crates/sofel-font/src/var.rs` の `Instance::varied_glyf_control_box` と `crates/sofel-font/src/hb_glyf.rs` の `control_box` において、`!instance.location.hb_nonzero` かつ `VARC` 表が存在せず `hb_glyf` が有効な場合は、空グリフ（`contours == 0`）を `Rect::default()` とし、単純グリフ（`contours > 0` で `simple_header` が妥当なもの）の制御箱を点配列・成分配列の確保なしに `glyf` ヘッダの 8 バイト境界ボックスと `font.metrics.bearing(glyph)` から直接計算する。複合グリフ（`contours < 0`）および `VARC` 保有フォントでは従来どおり `outlines.load` へフォールバックする。

`crates/sofel-color/src/paint.rs`、`v1.rs`、および `lib.rs` では、`paint_colr_only`（`painted_extents` 経由の `colr_extents`）から `Colors::from_cpal` の構築とパレット色の解決を省略する。また `paint_any_tables` でも `tables.colr` が無い場合は `Colors::from_cpal` を構築しない。さらに `ColorIndex::paint` は `self.format(glyph)` の 2 重検索を 1 回にまとめ、`ColrV0` 字形を `self.layers(glyph)` から直接塗る。`ColorIndex::scaled_glyph_extents` では既知の形式を用いて `painted_extents` での重複した `COLRv1`/`COLRv0` 判定を省く。

## 実装しないこと

- 既存の公開関数シグネチャ（`GlyphNames`、`svg_document`、`render_colr_v0`、`blend_layer`、`varied_glyf_control_box`、`ColorIndex::paint`、`ColorIndex::scaled_glyph_extents`）の変更。
- 複合 `glyf` 字形（`contours < 0`）に対するヘッダ境界ボックスからの省略計算（`USE_MY_METRICS` や部品変換を含むため、従来どおり `outlines.load` で扱う）。
- `Font::new` での `VARC` テーブル探索追加（`open` ベンチマークへの固定費増加を避けるため）。
- `unsafe` コードの導入、および外部クレート依存の追加。

## 型とデータ構造

`GlyphNames<'a, 'b>`（`crates/sofel-font/src/names.rs`）に非公開フィールドを 2 つ追加する。`BgraImage` および `ColorTables<'a>` のフィールド構成は変えない。

```rust
pub struct GlyphNames<'a, 'b> {
    font: Font<'a>,
    gids: &'b [u32],
    offsets: &'b [u32],
    post: Option<Post<'a>>,
    post_pool: &'a [u8],
    cff: Option<HbCff1<'a>>,
    cff_gids: &'b [u32],
    cff_sids: &'b [u32],
    table: &'b [u32],
    ft: FtFace<'a>,
}
```

## 不変条件

- I1: 任意のフォントと任意の `GlyphId` において、`GlyphNames::glyph_name`、`GlyphNames::glyph_from_name`、および `GlyphNames::ft_glyph_name` の返り値は、変更前の実装および `Font::glyph_name` と一致する。
- I2: 任意のフォントと任意の字形番号において、`svg_document` および `ColorTables::svg_document` の返り値（`data`、`index`、`start_glyph`、`end_glyph`）は、変更前と一致する。
- I3: 任意のフォント・字形・パレット・前景・ppem において、`render_colr_v0`、`render_color_with`、および `blend_layer` の成否・`ColorGlyph` 判別・原点・寸法・全画素値は、変更前（ただし有効な COLRv0 層が存在して成功する場合は本体輪郭の事前エラーを返さない）および FreeType の基準出力と一致する。
- I4: 任意のフォント・座標位置・字形において、`colr_extents`、`ColorIndex::scaled_glyph_extents`、`ColorIndex::paint`、および `paint_colr_only` の結果（`GlyphExtents`、`Painted`、および発せられる描画命令列）は、HarfBuzz 15.1.0 の基準出力および変更前と一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `post` 版 1.0、版 2.0（文字列あり・表終端境界・範囲外）、版 3.0、および `post` なし CFF | `GlyphNames` 構築・復元両経路で従来と同一の名前・字形 ID を返す | I1 |
| `SVG ` なし、空文書、範囲内の複数文書、範囲外字形 | `svg_document` と `ColorTables::svg_document` が一致し `None`/該当文書を返す | I2 |
| 有効 COLRv0 層あり（本体輪郭が正常または壊れている）、層なし、層描画失敗、矩形の 4 方向拡張（左右上下・重複あり） | 層あり時は本体ロードを呼ばず一致した BGRA 画像を返し、拡張後の全画素が従来の新バッファ割り当てと一致する | I3 |
| 非可変単純 `glyf`（通常・空・退化境界 `x_min >= x_max`・truncated）、複合 `glyf`、可変座標、および `VARC` あり | 制御箱・`colr_extents` が `outlines.load` および HarfBuzz と一致し、単純 `glyf` で `points`/`components` 確保が起きない | I4 |

## 受けいれ条件

- A1: 「テスト設計」で追加する単体・統合テストと、変更クレート（`sofel-font`、`sofel-color`、`sofel-raster`、`sofel-glyph-render`、`sofel-capi`）の既存テストが `CARGO_INCREMENTAL=0 cargo +1.99 test` で全件通過し、`sh scripts/ci/count-test-skips.sh` が `0` を返すこと。
- A2: `RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` および `adr-guard` 検査（`check-status`、`check-numbers`、`links`、`check-range --allow-status origin/main HEAD`）がすべて通過すること。
- A3: fat LTO（`codegen-units=1`、`panic=abort`）構成で `sofel-bench --once --testdata target/testdata` が終了コード 0 で通過した上で、`COLR|SVG|color glyph|glyph names` のペア計測を行い、`wave1-1.tsv` 比で対象項目のサイクル数が改善して有意な退行がないこと。

## テスト設計

- `adr0430_i1_glyph_names_cached_post_matches_font`（`crates/sofel-font/src/names.rs`）: `post` 版 1.0・2.0（通常、境界、範囲外）・3.0 に対して `GlyphNames`（`glyph_names` および `glyph_names_from`）の `glyph_name`、`glyph_from_name`、`ft_glyph_name` が `Font::glyph_name` / `Font::ft_glyph_name` と一致することを確かめる。
- `adr0430_i2_svg_document_and_color_tables_parity`（`crates/sofel-color/tests/color.rs` または `crates/sofel-color/src/lib.rs`）: 複数範囲を持つ `SVG ` 表で `svg_document` と `ColorTables::svg_document` が `data`・`index`・`start_glyph`・`end_glyph` すべてで一致し、範囲外・空文書で `None` を返すことを確かめる。
- `adr0430_i3_colr_v0_defers_base_load_and_blend_in_place_expansion`（`crates/sofel-glyph-render/tests/colr_v0.rs` および `crates/sofel-raster/src/blend.rs`）: (1) 有効な COLRv0 層を持つ字形では本体輪郭が壊れていても `render_colr_v0` が本体ロードのエラーを起こさず層を描画し、層なし・層失敗時だけ本体ロードへフォールバックすることを確かめる。(2) `blend_layer` が左右上下のあらゆる拡張（重複コピーを含む）で旧確保方式と全画素一致し、十分な既存容量があるときは再確保しないことを確かめる。
- `adr0430_i4_simple_glyf_control_box_and_colr_extents_parity`（`crates/sofel-font/src/hb_glyf.rs` および `crates/sofel-color/src/lib.rs`）: 非可変の単純 `glyf`（通常、空、退化、範囲外、破損）、複合 `glyf`、可変位置、`VARC` あり、および `ColorIndex` の `COLRv0`/`COLRv1` で、`varied_glyf_control_box`・`colr_extents`・`ColorIndex::paint` が従来経路・`outlines.load` と完全一致し、単純 `glyf` では `GlyphScratch` の `Vec` 容量が増えない（確保しない）ことを確かめる。

## トレードオフ

- `render_colr_v0` で有効な COLRv0 層がある場合に事前の `outlines.load(glyph, ...)` を省くことで、壊れた本体輪郭を持ちつつ有効な COLRv0 層を持つフォントでは、従来エラーを返していた場面でもカラー描画を返すようになる。これは FreeType の COLRv0 描画動作に近づく変化であり、実フォントでは本体輪郭がフォールバック専用であるため利点が上回る。
- `GlyphNames` に `Option<Post<'a>>` と `&'a [u8]` を追加するため構造体サイズが 64 ビット環境で 1 ワード（または数ワード）増えるが、呼び出しごとの SFNT テーブル二分探索が消える利得が上回る。
- 非可変単純 `glyf` の制御箱計算では `glyf` ヘッダの 8 バイト境界ボックスを信頼する。標準の OpenType 仕様はヘッダ境界ボックスが点の最小・最大に一致することを要求しており、一致する全テストフォント（`sofel-bench --once` で照合）では点復号を省略できる。

## 参考文献

- [ADR 0130: COLRv0 の描画でレイヤーと色を必要な分だけ読む](0130-stream-colrv0-layers-and-palette.md)
- [ADR 0401: 色つき字形の索引とビットマップの表を呼び出し側が持ち、COLRv1 の変動しない変形を先に計算する](0401-color-index-bitmap-tables-and-precomputed-colrv1-ops.md)
- [ADR 0407: cmap と字形名の索引を持ち、箱、縦の原点、送り、open、Location の固定費を減らす](0407-lookup-indexes-and-fixed-costs-of-font-queries.md)
- `wave1-1.tsv`、`wave1-2.tsv`（2026-12-30 `origin/main` `866e33f5` の fat LTO 計測記録）
