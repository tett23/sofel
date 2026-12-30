# APIの手引き

[English version](api.en.md)

sofelのRustライブラリとC ABIで、フォントの読み取り、シェーピング、グリフの描画、サブセット化を行うための手引きである。
Rustの公開項目の詳細はrustdocに、Cの宣言と所有権は [sofel.h](../crates/sofel-capi/include/sofel.h) に、振る舞いは [仕様書](specifications.md) にある。

```sh
cargo doc --workspace --lib --no-deps
```

## クレートの構成

| クレート | 役割 | 依存 |
|---|---|---|
| `sofel-geom` | 固定小数点の演算（`FT_MulFix` などと同じ結果）と、輪郭を受け渡す `Pen`、HarfBuzzの丸めを写す浮動小数点の補助（`float`）、カラーグリフの塗りを受け渡す `Painter`（[ADR 0023](adr/0023-color-glyphs.md)） | なし |
| `sofel-unicode` | Unicode 18.0.0の文字の性質。HarfBuzzの既定のUnicodeの関数と同じ値を返す | なし |
| `sofel-read` | sfntの表の読み取りと検証。コピーも確保もしない | なし |
| `sofel-container` | 外側の包み（gzip、LZW、bzip2 と、WOFF、WOFF2）を、出力の上限つきで展開する（[root ADR 0107](adr/0107-container-unwrapping-outside-sofel-font.md)） | `sofel-inflate`、`sofel-lzw`、`sofel-bzip2`、`sofel-woff` |
| `sofel-font` | フォントを一度だけ読み、グリフの数、文字からグリフへの対応、送り幅、展開済み全形式の検証とレイアウト損傷まとめを返す | `sofel-read`、`sofel-geom` |
| `sofel-validate` | 外側の包みを展開し、対応全形式の検証結果とレイアウト損傷まとめ（`FileValidation`）を返す（[root ADR 0157](adr/0157-expose-font-validation-and-damage-summary.md)） | `sofel-container`、`sofel-font` |
| `sofel-outline` | glyfとGLYFの輪郭を、ヒンティングなしでFreeTypeと同じ座標で `Pen` に渡す。HarfBuzzと同じグリフの箱（glyf、CFF2、CFF）を求める | `sofel-font`、`sofel-geom` |
| `sofel-shape` | HarfBuzz 15.1.0のOTシェーパーと同じシェーピング（バッファ、計画、`GSUB` と `GPOS`）と、機能の文字列、直列化、タグ | `sofel-font`、`sofel-unicode`、`sofel-geom` |
| `sofel-bitmap` | 埋め込みビットマップのストライク、その選び方、グリフの画像のデータとメトリクス（[ADR 0023](adr/0023-color-glyphs.md)） | `sofel-font` |
| `sofel-color` | カラーグリフの塗りの命令、パレット、カラーグリフを含むグリフの箱（[ADR 0023](adr/0023-color-glyphs.md)） | `sofel-outline`、`sofel-bitmap` |
| `sofel-write` | sfntの組み立て（`build_sfnt`）と、HarfBuzzと同じ詰め方のオブジェクトの直列化（`Serializer`）と再配置（`Packed::repack`、`serialize_objects`。[ADR 0022](adr/0022-subsetting.md)） | `sofel-read` |
| `sofel-subset` | HarfBuzzの `hb-subset` に対応するサブセット化（`Input`、`Plan`、`subset`、前処理の `Prepared`。[ADR 0022](adr/0022-subsetting.md)） | `sofel-font`、`sofel-write`、`sofel-unicode`、`sofel-geom` |
| `sofel-raster` | FreeTypeのsmoothのラスタライザと同じ計算で、8bitのアンチエイリアスの画像と、乗算済みBGRAの合成・`RgbaImage` への乗算なし変換を行う | `sofel-geom` |
| `sofel-glyph-render` | 単一グリフと1行の文字列を、グレースケール（`FaceImage`）または乗算なしRGBA（`RgbaImage`）に描く（[ADR 0087](adr/0087-glyph-render-crate.md)、[ADR 0158](adr/0158-expose-bitmap-strike-and-text-image-apis.md)） | `sofel-font`、`sofel-shape`、`sofel-outline`、`sofel-bitmap`、`sofel-color`、`sofel-raster`、`sofel-svg`、`sofel-type1`、`sofel-geom`、`sofel-png` |
| `sofel-cli` | 小さな道具（`sofel-validate`、`sofel-render`、`sofel-paint`、`sofel-subset`）と統合コマンド `sofel` | すべて |
| `sofel-capi` | C ABI（[ADR 0015](adr/0015-c-abi.md)） | すべて |

`sofel-cli` と `sofel-capi` 以外は `no_std`（必要なものは `alloc`）で、`wasm32-unknown-unknown` にビルドできる（[ADR 0004](adr/0004-wasm-and-no-std.md)）。
`unsafe` は使わない（`sofel-capi` を除く）。どの入力でもpanicしない（clippyのlintで添字、検査なしの算術、情報の落ちるキャストを禁じ、ファジングで確かめている）。

## 共通の約束

- **借用で読む。** `Font<'a>` やsfntの表のビューは、呼び出し側が持つ `&'a [u8]` を借りる。フォントのデータは、ビューより長く生かしておく。
- **値は不変で、共有できる。** `Font` は `Send + Sync` で、複数のスレッドから同時に使える。
- **作業領域は呼び出し側が持つ。** `sofel_outline::Scratch` と `sofel_raster::Rasterizer` は、グリフごとに作らずに使い回す。中の `Vec` の容量が残るので、2つ目からは確保がほとんど起きない。スレッドごとに1つ持つ。
- **単位。** フォントの座標はフォントの単位（`unitsPerEm` 分の1 em）。拡大縮小した座標は26.6の固定小数点（1画素 = 64）。倍率は16.16の固定小数点（`Fixed`）。
- **y軸は上向き。** 輪郭の座標はy軸が上向き。画像（`Bitmap`）の行は上から下に並ぶ。
- **FreeTypeとの対応。** 輪郭とラスタライズはFreeType 2.15.0と、文字からグリフと送り幅はHarfBuzz 15.1.0と同じ結果を返すことを、適合テストで確かめている（[ADR 0005](adr/0005-conformance-tests.md)）。輪郭は、FreeTypeと同じく、幻の点のpp1.x（glyfのxMin − hmtxの左のサイドベアリング）だけ左にずらしてある（[ADR 0018](adr/0018-phantom-point-shift.md)）。

## フォントを開く（`sofel-font`）

```rust
use sofel_font::Font;
use sofel_font::read::GlyphId;

let data = std::fs::read("font.ttf")?;
let font = Font::new(&data, 0)?; // TTC/OTCでは2つ目の引数がフォントの番号

let upem = font.units_per_em();
let n = font.num_glyphs();
let gid: Option<GlyphId> = font.nominal_glyph('A' as u32);
let vs = font.variation_glyph(0x845B, 0xE0100); // 異体字セレクタ（cmapのフォーマット14）
let advance: u16 = font.default_instance().advance(gid.unwrap_or(GlyphId(0))); // フォントの単位
```

位置を持つ問い合わせは `Instance` の関数として公開する。`font.default_instance()` は既定位置の `Instance` を返す。

CFF2の係数列は `Instance::blend_scalars::<Ft>(vsindex)` または `::<HbF64>` で取り出す。返り値は既定成分を含まず、係数が0の列も元の順で含む。ストアの欠落、読めないストア、軸数の不一致、範囲外の番号、FreeTypeの位置のエラーは `BlendError` で区別する。C ABIの `sofel_cff2_blend_vector` はFreeTypeの16.16の係数列を返し、先頭に既定成分の65536を加える。必要な長さだけを調べるときは、出力ポインタにNULL、容量に0を渡す。

HarfBuzzのCFF2の箱は、fvar軸を持つフォントの既定位置でも全軸の0座標から領域の係数を求める。FreeTypeのblend vectorは、静的な既定位置なら差分の係数を0にする。そのため、ピークが0の領域では箱とblend vectorの既定位置の係数が異なる。

| sofel | HarfBuzz／FreeType |
|---|---|
| `Font::new(data, index)` | `hb_face_create` + `hb_font_create`／`FT_New_Memory_Face` |
| `Font::nominal_glyph(c)` | `hb_font_get_nominal_glyph`（グリフの数以上のIDは `None`。フォーマット2と8もFreeTypeと同じく引く） |
| `Font::variation_glyph(c, vs)` | `hb_font_get_variation_glyph`（同じく） |
| `Font::nominal_glyph_raw(c)`、`Font::variation_glyph_raw(c, vs)` | `hb_font_get_nominal_glyph`、`hb_font_get_variation_glyph` そのまま（シェーピングが使う） |
| `Instance::advance(g)` | `hb_font_get_glyph_h_advance`（拡大縮小なし） |
| `Instance::ft_left_side_bearing(g)` | FreeTypeの `tt_face_get_metrics` の左のサイドベアリング（輪郭のpp1.xに使う） |
| `Font::table(tag)` | `hb_face_reference_table` |
| `Instance::h_extents()`、`Instance::v_extents()` | `hb_font_get_extents_for_direction`（代わりの値つき） |
| `Instance::v_advance(g)` | `hb_font_get_glyph_v_advance`（下向きが負） |
| `Instance::v_origin(g, extents)` | `hb_font_get_glyph_v_origin` |
| `Instance::glyf_extents(g)` | `hb_font_get_glyph_extents`（glyfだけ。CFFとCFF2は `sofel_outline::HbExtents`） |
| `Instance::metrics_position(tag)`、`Instance::metrics_position_with_fallback(tag, extents)` | `hb_ot_metrics_get_position`、`hb_ot_metrics_get_position_with_fallback` |
| `Instance::baseline(tag, direction, script)`、`Instance::baseline_with_fallback(tag, direction, script, extents)` | `hb_ot_layout_get_baseline`、`hb_ot_layout_get_baseline_with_fallback` |
| `Instance::layout_font_extents(direction, script, language)` | `hb_ot_layout_get_font_extents` |
| `Font::os2()`、`Font::fs_type()` | `FT_Get_Sfnt_Table(FT_SFNT_OS2)`、`FT_Get_FSType_Flags` |
| `HbScale::for_font(font, x, y)` | `hb_font_set_scale` |
| `Font::names()`、`Font::name_utf8(id, lang, out)` など | `hb_ot_name_list_names`、`hb_ot_name_get_utf8` など |
| `Font::sfnt_name(i)`、`Font::postscript_name(out)` | `FT_Get_Sfnt_Name`、`FT_Get_Postscript_Name` |
| `Font::glyph_name(g)`、`GlyphNames::glyph_from_name(name)` | `hb_font_get_glyph_name`、`hb_font_get_glyph_from_name` |
| `Font::ft_glyph_name(g)`、`GlyphNames::ft_glyph_from_name(name)` | `FT_Get_Glyph_Name`、`FT_Get_Name_Index` |
| `Instance::ft_face_metrics()`、`Instance::ft_v_advance(g)` | `FT_Face` の値、`FT_Get_Advance`（縦） |
| `Instance::ft_glyph_metrics(g, outline, cbox)`、`Font::ft_charmaps()` | `FT_Load_Glyph`（`FT_LOAD_NO_SCALE \| FT_LOAD_NO_HINTING`）の後の `face->glyph->metrics`（輪郭は `Outlines::ft_glyph_metrics` が読んで渡す）、`face->charmaps` と `FT_Get_CMap_Format`（[ADR 0103](adr/0103-freetype-glyph-metrics-and-charmaps.md)） |

- cmapのサブテーブルはHarfBuzzと同じ順で選び、記号フォントとMacのエンコーディングではHarfBuzzと同じく文字を付けかえて引く（[ADR 0016](adr/0016-font-and-vertical-metrics.md)）。送り幅は、hmtxが欠けたり短かったりするときもHarfBuzzと同じ値を返す（[ADR 0010](adr/0010-font-foundation.md)）。
- `FontError` は、ファイルがsfntでもコレクションでもない、`head` が読めない、番号のフォントが無い、のいずれか。
- メトリクスの値はフォントの単位（HarfBuzzの既定の拡大縮小）で返す。ほかの拡大縮小の値は `HbScale` の同じ名前の関数で求める。HarfBuzzと同じく、整数の値は `em_scale_x`（`(v × mult + 32768) >> 16`）、小数で持つ値は `em_scalef_x`（HarfBuzzの `roundf`）、箱は `scale_glyph_extents` で拡大縮小し、ビット単位で一致する。代わりの値はその拡大縮小で求める（拡大縮小した値は、フォントの単位の代わりの値を拡大縮小したものと一致しないことがある）。
- `v_origin` と `metrics_position_with_fallback` は、グリフの箱を求める関数を受け取る。glyf、CFF2、CFFの箱は `sofel-outline` の `HbExtents`（[ADR 0021](adr/0021-cff-outlines.md)）が求めるので、`|g| extents.glyph_extents(g)` を渡す。glyfだけのフォントなら `|g| font.glyf_extents(g)` でもよい。カラーのグリフの箱は [ADR 0023](adr/0023-color-glyphs.md) で足す。

```rust
use sofel_font::{HbScale, MetricsTag};
use sofel_outline::HbExtents;

let ext = font.h_extents(); // ascender, descender, line_gap
let extents = HbExtents::new(font.default_instance()); // 一度だけ作り、持ち続ける
let (x, y) = font.v_origin(GlyphId(1), |g| extents.glyph_extents(g));
let scale = HbScale::for_font(&font, 12 * 64, 12 * 64);
let advance = scale.v_advance(&font, GlyphId(1));
let x_height = scale.metrics_position(&font, MetricsTag::XHeight);
```

- 基準線（[ADR 0017](adr/0017-base-baselines.md)）は、`Direction`（横と縦）と、OpenTypeの文字体系のタグと、`sofel_font::baseline` の定数（`baseline::IDEO_EMBOX_CENTRAL` など）で引く。`baseline_with_fallback` は、BASEに無い基準線をHarfBuzzと同じく合成する。`math` と `hang` の代わりの値はグリフの箱を使うので、`v_origin` と同じく箱を求める関数を渡す。

```rust
use sofel_font::{Direction, baseline};
use sofel_font::read::Tag;

// 仮想ボディの中心（横書き、漢字）。
let center = font.baseline_with_fallback(
    baseline::IDEO_EMBOX_CENTRAL,
    Direction::Horizontal,
    Tag::new(b"hani"),
    |g| font.glyf_extents(g),
);
let (extents, from_base) = font.layout_font_extents(Direction::Horizontal, Tag::new(b"latn"), Tag::new(b"dflt"));
```

- 数式の値（[ADR 0062](adr/0062-layout-query-device-adjustments.md)、[ADR 0114](adr/0114-math-conformance-and-jstf-queries.md)）は、`Instance::layout_queries` の `has_math`、`math_constant`、`math_italics_correction`、`math_top_accent_attachment`、`math_is_extended_shape`、`math_kerning`、`math_kernings`、`math_variants`、`math_assembly`、`math_min_connector_overlap` で引く。値は、HarfBuzzの `hb_ot_math_*` と同じである。MATHを持つテストのフォントで、フォントの単位と、upemの2倍の倍率とppem 12の2つの大きさで、既定の位置と各軸の最小と最大で、`hb-dump --math` と照合している。Cambria Mathの2つの定数の入れかえも、HarfBuzzと同じく行う。
- JSTF（行の両端揃えの表、[ADR 0114](adr/0114-math-conformance-and-jstf-queries.md)）は、`Font::jstf` で引く。値は大きさと位置によらないので、`Font` から引く。版1.0のJSTFが無いか、見出しが表に収まらなければ `None` を返す。`Jstf` は、文字体系のタグ（`scripts`）、伸ばしに使うグリフ（`extender_glyphs`）、言語のタグ（`languages`）、段の数（`priority_count`）と段（`priority`）を返す。言語に `None` を渡すと、既定の言語の段を引く。段の `JstfPriority` は、縮め（`JstfSide::Shrinkage`）と伸ばし（`JstfSide::Extension`）のそれぞれに、有効にするGSUBとGPOSのlookupと、無効にするlookupの番号（`lookups`）と、JstfMaxのlookupの数（`max_lookup_count`）を返す。sofelはJSTFをシェーピングに当てないので、lookupを選んで当てるのは呼び出し側である。

```rust
use sofel_font::read::Tag;
use sofel_font::read::jstf::{JstfModKind, JstfSide};

if let Some(jstf) = font.jstf() {
    let arab = Tag::new(b"arab");
    for i in 0..jstf.priority_count(arab, None) {
        let priority = jstf.priority(arab, None, i).unwrap();
        let enable = priority.lookups(JstfSide::Extension, JstfModKind::EnableGpos);
    }
}
```

- CFFとCFF2（[ADR 0021](adr/0021-cff-outlines.md)）：`Cff::new(&font)` は、FreeTypeがフェイスを開けるときだけ成功する。一度作って持ち続ける。`is_cid_keyed`、`cid(gid)`、`ros()`（`FT_Get_CID_*`）、`charset_name`、`build_name_index` と `glyph_from_name`、`ft_glyph_name`、`ft_glyph_from_name`、`ps_font_info()`（`FT_Get_PS_Font_Info`）、`ps_fs_type()`、`top_dict()`、`font_dict(fd)`、`private_dict(fd)`（PDFの `StemV` などに使う生の値）を持つ。`Font::is_cff`、`is_cff2` は表の有無だけを見る。
- CFFのcharsetの索引（[ADR 0025](adr/0025-cff-charset-index.md)）：`cid`、`charset_name`、`ft_glyph_name` などは、索引が無いとcharsetの範囲を毎回前から読む。全グリフのように繰り返し引くときは、索引を一度作って `_with` の版に渡す。`let cs = cff.charset()?; let mut starts = vec![0u32; cs.num_ranges()]; let index = cs.index_into(&mut starts).ok()?;` のあと `cff.cid_with(&index, gid)`、`charset_name_with`、`ft_glyph_name_with`、`build_name_index_with`、`glyph_from_name_with` を使う。結果は索引の無い版と同じ。作る費用は範囲の数の配列を1回読むことで、配列は呼び出し側が持つ（`sofel-font` は確保しない）。1回だけ引くなら索引は要らない。C ABIでは `sofel_font_t` が内部に持つので、何もしなくてよい。
- グリフ名はHarfBuzzと同じく、postに無ければCFFのcharsetから引く（CIDキーのフォントには無い。[ADR 0021](adr/0021-cff-outlines.md)）。名前から引く索引は呼び出し側が持つ。`let mut buf = vec![0u32; font.glyph_names_len()]; let names = font.glyph_names(&mut buf)?;` で作り、`names.glyph_from_name(b"A")` で引く。CFFの名前が同じグリフが複数あれば、グリフIDの小さいものを返す。`glyph_name` は呼び出しごとに `HbCff1` を作るので、繰り返し引くときは作っておいた値を `glyph_name_with(g, cff)` に渡す。名前の文字列は呼び出し側の配列に書く（`name_utf8` など）か、フォントのデータを借りて返す（`glyph_name`、`sfnt_name`）。
- 下の層が要るときは `sofel_font::read`（`sofel-read` の再公開）と `Font::sfnt()`、`Font::head()` を使う。

## 旧形式を含むフェイスを開く（共通フェイス）

`Font::new` は sfnt だけを開き、ほかの形式には形式ごとの型と入口がある。sfnt と、素の CFF と CEF、Type1、CID、Type42、PFR、BDF、PCF、FNT、FON を同じ操作で扱うときは、共通フェイスを使う（[root ADR 0100](adr/0100-common-face-api.md)）。`FaceData::new` は展開済みの入力を複製して持つ。gzip、LZW、bzip2、WOFF、WOFF2 で包まれた入力は、先に `sofel-container` の `unwrap` で展開する。`unwrap` は外側の圧縮を1段と、その中か単独の WOFF、WOFF2 を1段展開し、包みの無い入力は写しを返す。出力の上限は呼び出し側が渡す（[root ADR 0107](adr/0107-container-unwrapping-outside-sofel-font.md)）。`FaceData::face_count` はフェイスの件数を返し、`FaceData::open` は番号で `OpenedFace` を開く。範囲外の番号は失敗する。

```rust
use sofel_font::FaceData;
use sofel_font::read::GlyphId;

let bytes = sofel_container::unwrap(&file, 0x7fff_ffff)?; // 包みが無ければ写し
let data = FaceData::new(&bytes)?;
let opened = data.open(0)?;
let face = opened.as_face();
let glyph = face.nominal_glyph('A' as u32).unwrap_or(GlyphId(0));
let advance = face.h_advance(glyph, 16, None)?; // 26.6 ピクセル
let (kx, ky) = face.kerning(glyph, glyph, 16, None)?;
```

- 共通フェイスの送り幅、カーニング、輪郭、シェーピングの位置は、すべて符号付きの 26.6 ピクセルである。サイズは 1 以上の `ppem` で指定する。形式別の API（`Font`、`Type1Face` など）の単位は変わらない。
- 固定ストライクは `strike_count` と `strike` で列挙し、横と縦の 26.6 ppem を返す。ストライク番号を渡すと、丸めた ppem が要求と一致するときだけそのストライクを使い、一致しなければ失敗する。ビットマップだけのフェイスで `None` を渡すと、一致する最初のストライクを選ぶ。画像は拡大縮小しない。Type42 は FreeType と同じく、埋め込み sfnt のストライクを公開しない。
- `kerning` は形式ごとのペア情報を `FT_KERNING_UNFITTED` と同じ値で返す。sfnt では旧 `kern` 表だけを引き、GPOS は使わない。登録の無いペアは `(0, 0)`、範囲外のグリフは失敗する。
- 輪郭は `sofel_glyph_render::draw_face_outline`、画像は `sofel_glyph_render::render_face`、文字列は `sofel_shape::shape_face` で扱う。輪郭は `FT_LOAD_NO_HINTING | FT_LOAD_NO_BITMAP` で読んだものと同じである。ビットマップだけのフェイスでは、ppem に合うストライクがあれば `OutlineError::NoGlyphData` で、無ければ `FaceError::InvalidStrike` で失敗する。`shape_face` は、レイアウト表の無い形式で、文字対応、送り幅、`kern` 機能が有効なときの横のペアカーニングを使う。
- ヒンティングつきの輪郭は、Rust では「輪郭を取り出す」の節の関数で読む。C では `sofel_face_outline_load_native` と、`sofel_face_autohint_cache_create` で作ったキャッシュを渡す `sofel_face_outline_load_auto_hinted` で読む。どちらも既定の位置だけを扱い、sfnt のフェイスには `SOFEL_ERROR_UNSUPPORTED` を返す（[ADR 0110](adr/0110-hinted-loads-on-common-face.md)）。
- Type1 の AFM と PFM は、`OpenedFace::attach_afm` と `attach_pfm` で付加する。付加メトリクスは置き換わり、Type1 以外では `FaceError::Unsupported` で失敗する。
- `OpenedFace` は `FaceData` を借りる。C の `sofel_face_t` は入力を複製して持つので、作った後に入力を解放してよい。C でも包まれた入力は `sofel_container_unwrap(data, len, limit, &out)` で展開し、`out.data` と `out.len` を `sofel_face_create` に渡し、`sofel_bytes_destroy(&out)` で解放する。

## 輪郭を取り出す（`sofel-outline`）

`Pen` を実装した値に、輪郭の命令を送る。
命令の並びはFreeTypeの `FT_Outline_Decompose` と同じで、各輪郭は `move_to` で始まり、始点に戻る線か曲線のあと `close` で終わる。

```rust
use sofel_geom::{Command, FnPen};
use sofel_outline::{Outlines, Scale, Scratch};

let outlines = Outlines::new(font.default_instance()); // フォントと位置ごとに一度作る
let mut scratch = Scratch::default(); // 使い回す
let scale = Scale::pixels(&font, 48, 48); // FT_Set_Pixel_Sizes(face, 0, 48) と同じ倍率
let mut pen = FnPen(|c: Command| println!("{c:?}"));
let info = outlines.draw(gid, scale, &mut scratch, &mut pen)?;
// info.cbox: 制御点を含む箱（FT_Outline_Get_CBox）
// info.overlap: FT_OUTLINE_OVERLAP（重なりの印）
```

- `Outlines::new` は、FreeTypeと同じく、sfntの版が `OTTO` ならCFFかCFF2（`sofel_font::Cff`）、それ以外ならglyfを選ぶ（[ADR 0021](adr/0021-cff-outlines.md)）。glyfのフォントでは費用は無く、CFFのフォントでは開いた表を持つ。位置だけを変えるときは `with_location(&location)` で開いた表を再利用する。`sofel_outline::draw(instance, …)` と `load(instance, …)` は毎回 `Outlines::new` を呼ぶ。CFF2の `blend` とPrivate DICTは位置ごとに評価する。CFFの点はフォントの単位の整数に切り捨てられ、FontMatrixをかけてから拡大縮小される。`overlap` は常に偽。
- `Scale::Unscaled` はフォントの単位のまま（`FT_LOAD_NO_SCALE`）、`Scale::Scaled { x, y }` は16.16の倍率で26.6の座標にする。
- 点は、FreeTypeと同じく幻の点のpp1.x（見出しの `xMin` − `Instance::ft_left_side_bearing` を拡大縮小した値）だけ左に動かしてある。合成グリフでは、USE_MY_METRICSの部品があればその部品のpp1.xを使う（[ADR 0018](adr/0018-phantom-point-shift.md)）。
- `draw` は `load`（点を `Scratch` に読む）と `Scratch::decompose`（命令を送る）を続けたもの。輪郭を移動してから分解したいとき（ラスタライズ）は、2つを分けて呼ぶ。`decompose(offset, multiplier, pen)` は、`FT_Outline_Translate` で `offset` だけ動かし、各点を `multiplier` 倍してから分解する。暗黙のon-curveの点（2点の中点、0へ切り捨て）がこの順に依存するので、FreeTypeと一致させるには同じ順で行う。
- HarfBuzzのグリフの箱は `HbExtents`（[ADR 0021](adr/0021-cff-outlines.md)）：`HbExtents::new(instance)` でHarfBuzzのCFFとCFF2のアクセラレータ（`sofel_font::HbCff1`、`HbCff2`）を一度だけ作り、`glyph_extents(g)` で `hb_font_get_glyph_extents` と同じ箱（glyf、CFF2、CFFの順。拡大縮小なし）を、`scaled_glyph_extents(g, &scale)` で `HbScale` の拡大縮小をした箱を返す。`sofel_font::GlyphScratch` を持ち回す場合は、`glyph_extents_with_scratch(g, &mut scratch)` と `scaled_glyph_extents_with_scratch(g, &scale, &mut scratch)` を使う（[ADR 0419](adr/0419-reuse-glyph-scratch-in-hb-extents.md)）。位置だけを変えるときは `with_location(&location)` でアクセラレータを再利用する。CFF2の箱はHarfBuzzと同じく位置の係数を `f32`、差分が寄与するときのcharstringの値と積和を `f64` で計算する。すべての係数が0なら、同じ解釈器で16.16の `i64` を使う。CFFの箱はHarfBuzzの解釈器と同じく制御点を含み、FreeTypeの輪郭の `cbox` とは違うことがある。
- 自動ヒンティング（FreeTypeの `FT_LOAD_FORCE_AUTOHINT`）は、フォントと位置ごとに `AutoHintCache::new(&outlines)` を一度作り、`outlines.load_auto_hinted(gid, ppem, HintTarget::Light, &mut cache, &mut scratch)` で読む。返るのは描画前のスロットの輪郭と26.6の送り幅で、描画モードは描画のときに選ぶ。キャッシュは各グリフのstyleと、styleごとのblue zoneと標準幅を持つ。`load_with_hint(…, HintMode::Auto, …)` は毎回キャッシュを作り直す（[ADR 0064](adr/0064-freetype-hinting-and-render-modes.md)）。
- sfnt でないフェイス（Type1、CID、Type42、PFR、素の CFF）の自動ヒンティングは、`FaceData::open` から得た `OpenedFace::as_face` の共通フェイスで、`AutoHintCache::for_face(face, &properties)` を一度作り、`load_face_auto_hinted(face, gid, ppem, HintTarget::Light, &mut cache, &properties, &mut scratch)` で読む。返る値は `load_auto_hinted` と同じ形である。返ったスロットをモノクロで描くときは、FreeType のローダーが輪郭に付ける印に合わせて、`sofel_raster::MonoOptions` の `high_precision` を、Type1、CID、PFR、素の CFF では 24 ppem 未満で真にし、Type42 では偽にする（[ADR 0064](adr/0064-freetype-hinting-and-render-modes.md)、[ADR 0100](adr/0100-common-face-api.md)）。C では、`sofel_face_autohint_cache_create(face, properties)` で作業領域を一度作り、`sofel_face_outline_load_auto_hinted(face, gid, ppem, SOFEL_HINT_TARGET_LIGHT, cache, properties, scratch, cbox, &overlap, &advance)` で読み、輪郭を `sofel_outline_decompose` でペンに渡す。sfnt のフェイスは、`sofel_font_t` の `sofel_autohint_cache_create` と `sofel_outline_load_auto_hinted` で読む（[ADR 0110](adr/0110-hinted-loads-on-common-face.md)）。
- ヒンタのモジュールの設定（FreeType の `FT_Property_Set` に当たる）は、`HintProperties` に入れ、`load_with_hint_properties` と `load_auto_hinted_with_properties` にロードごとに渡す。`HintProperties::default()` は FreeType の既定の値を持ち、これを渡したロードは設定を省いたロードと同じ結果を返す。あるロードの設定は、同じキャッシュを使うほかのロードの結果を変えない。FreeType が `Invalid_Argument` で拒む値では、ロードせずに `OutlineError::InvalidHintProperties` を返す（[ADR 0086](adr/0086-hinting-module-properties.md)）。Type1、CID、素の CFF と CEF のネイティブヒンタの設定は、Rust では `draw_type1_native_with_properties`、`draw_cid_native_with_properties`、`load_bare_cff_hinted` に渡す。C では共通フェイスの `sofel_face_outline_load_native(face, gid, ppem, target, properties, scratch, cbox, &overlap, &advance)` に渡し、FreeType が拒む値には `SOFEL_ERROR_INVALID_ARGUMENT` を返す（[ADR 0110](adr/0110-hinted-loads-on-common-face.md)）。
- `OutlineError`：グリフIDが範囲外（`InvalidGlyphIndex`）、glyfとlocaが無い（`NoGlyphData`）、グリフのデータが壊れている（`InvalidOutline`）、複合グリフが壊れている・循環している・深すぎる（`InvalidComposite`）、`OTTO` でCFFもCFF2も無い（`UnsupportedFormat`）、FreeTypeが開けないCFF（`InvalidCff`）、解読できないcharstring（`InvalidCharString`）、自動ヒンタが扱わないグリフとフェイス（VARCが覆うグリフ、固定ストライクだけのフェイス、輪郭の無いPFR、`AutoHintUnsupported`）。エラーの前に送った命令は取り消されない。

## ラスタライズする（`sofel-raster`）

`Rasterizer` は `Pen` でもある。26.6の輪郭を記録し、`render` で8bitの被覆率の画像にする。

1グリフをFreeTypeの `FT_Render_Glyph`（`FT_RENDER_MODE_NORMAL`）と同じ画像にするなら、`sofel_glyph_render::render`（フォントの `Outlines` を受け取る）を使う。

```rust
use sofel_outline::Scratch;
use sofel_raster::Rasterizer;

let mut scratch = Scratch::default();
let mut raster = Rasterizer::new();
let bitmap = sofel_glyph_render::render(&font, gid, 48, &mut scratch, &mut raster)?;
// bitmap.left, bitmap.top: FreeTypeの bitmap_left, bitmap_top
// bitmap.width, bitmap.rows, bitmap.pixels（上の行から、1画素1バイト、0〜255）
```

COLRv0のグリフをFreeTypeの `FT_LOAD_COLOR` と同じ色の画像にするなら、`sofel_glyph_render::render_color` を使う。層をそれぞれ `sofel_glyph_render::render` で描き、`sofel_raster::blend_layer` で乗算済みのBGRAの `BgraImage` に重ねる。層の無いグリフや層を描けないグリフは、FreeTypeと同じくグリフ自身の輪郭を灰色で描く。

```rust
use sofel_glyph_render::{ColorGlyph, render_color};
use sofel_color::{PaintOptions, Palette};
use sofel_raster::BgraImage;

let options = PaintOptions { palette: Palette::Font(0), ..PaintOptions::default() };
let mut image = BgraImage::default();
match render_color(&outlines, gid, 48, &options, &mut scratch, &mut raster, &mut image)? {
    ColorGlyph::Color => { /* image.to_unpremultiplied_rgba() で乗算なし RGBA の RgbaImage に変換できる */ }
    ColorGlyph::Gray(bitmap) => { /* glyph::render と同じ */ }
}
```

一致する固定ストライク（`FT_Match_Size`）を含めて単字や 1 行の文字列をそのまま描く場合は、`sofel_glyph_render::render_bitmap_strike`、`render_glyph_color`、`render_text_gray_sfnt`、`render_text_gray_face`、`render_text_color` を使う（[ADR 0158](adr/0158-expose-bitmap-strike-and-text-image-apis.md)）。
自前で位置調整済み `GlyphBuffer` を合成する場合は `compose_gray_glyphs` と `compose_color_glyphs` が使える。

`glyph::render` の中身は次のとおりで、自前で組むときの手本になる。

1. `sofel_outline::load` で、ppemの倍率の輪郭を読む。
2. `sofel_raster::pixel_box` で、制御点の箱を画素の境界へ外向きに丸め、画像の位置と大きさを決める（`ft_glyphslot_preset_bitmap`）。
3. `Rasterizer::clear` のあと、`Scratch::decompose(box.shift(), m, &mut raster)` で、画像の原点へ動かした輪郭を記録する。`m` は重なりの印があれば4、無ければ1。
4. `Rasterizer::render_placed(box, options)` で描く。`options.overlap` が真なら4×4の超標本化で描く。

輪郭を自分で作るときは、`Pen` で記録して `Rasterizer::render` を呼べばよい。画像の箱は記録した点から求める。

```rust
use sofel_geom::{Pen, Point};
use sofel_raster::{FillRule, Rasterizer, RenderOptions};

let p = |x: i32, y: i32| Point { x: x * 64, y: y * 64 }; // 画素を26.6に
let mut r = Rasterizer::new();
r.move_to(p(0, 0));
r.line_to(p(0, 10));
r.line_to(p(10, 10));
r.line_to(p(10, 0));
r.line_to(p(0, 0));
r.close();
let b = r.render(RenderOptions { fill: FillRule::NonZero, overlap: false, ppem: None })?;
assert_eq!((b.width, b.rows), (10, 10));
assert!(b.pixels.iter().all(|&v| v == 255));
```

- `FillRule` は `NonZero`（glyfの既定）と `EvenOdd`。
- `RenderOptions::ppem` を与えると、FreeTypeと同じく幅か高さがppemの16倍を超える画像を `RasterError::TooLarge` で断る。
- `Rasterizer::with_band_cells(n)` で、1つの帯のセルの数（既定8192、64KiB）を変えられる。小さくするとメモリは減り、輪郭を描き直す回数が増える。結果は変わらない。
- 返る `Bitmap` は `Rasterizer` の中の領域を借りる。次の描画の前に写すか使い終える。

## 表を読む・検証する（`sofel-read`）

`sofel-read` は、sfntの目録と各表のビュー、および検証器を持つ。
ビューの作成時にヘッダと配列の範囲を一度だけ確かめ、その後の読み取りは範囲外なら `None` を返す（既定値で埋めない、[ADR 0007](adr/0007-sfnt-read-foundation.md)）。

```rust
use sofel_read::sfnt::FontFile;
use sofel_read::validate;

let data = std::fs::read("font.ttf")?;
match FontFile::new(&data)? {
    FontFile::Sfnt(sfnt) => validate::sfnt(&sfnt, &mut |d| {
        println!("{} {:?} {} at {}", d.table, d.severity, d.kind.id(), d.offset);
    }),
    FontFile::Collection(c) => validate::collection(&c, &mut |d| println!("{d:?}")),
}
```

- 検証器は確保をせず、`Diagnostic`（表、オフセット、重大度、種類）をコールバックに渡す。`Kind::details` で種類ごとの値を取り出せる。`sofel-validate` コマンドの出力はこれを並べたもの。
- 表ごとのモジュール：`head`、`maxp`、`hhea`、`hmtx`、`cmap`、`loca`、`glyf`、`os2`、`name`、`post`、`vhea`、`vmtx`、`vorg`、`base`、`gdef`、`gsub`、`gpos`、`math`、`jstf`。`device` はBASE、GDEF、GPOS、MATHが共有するDeviceの表のビュー（`delta_pixels` で補正を読む）。`layout` はGDEF、GSUB、GPOSが共有する構造（Coverage、ClassDef、ScriptList、FeatureList、LookupList、Lookup、GSUBとGPOSの見出しの `LayoutTable`、文脈のサブテーブル）。`base` と `math` のオフセットをたどる関数は、空のオフセットに `Ok(None)` を、読めない先に `Err` を返す。それぞれにビューの型と `validate` 関数がある。大きい番号の版（`MAXP`、`HHEA`、`HMTX`、`VHEA`、`VMTX`、`GLYF`、`LOCA`）は `CountWidth` や `TAG_WIDE` で扱う。
- `vhea` と `vmtx` のビューは `hhea` と `hmtx` のビューそのもの（`Vhea`、`Vmtx` は別名）で、`ascender` は縦のアセンダ、`advance` は縦の送り幅、`left_side_bearing` は上のサイドベアリングを返す。
- OS/2の版より後の欄（例えば版1の `s_cap_height`）は `None` を返す。nameの文字列が表の外にある記録は `Name::string` が `None` を返す。postの `MAC_GLYPH_NAMES` はMacの標準の258の名前。
- `be` は、範囲を確かめるビッグエンディアンの読み取りの関数。
- `cff` は `CFF ` と `CFF2` の表（[ADR 0021](adr/0021-cff-outlines.md)）：`Cff1`、`Cff2`（ヘッダとINDEXの並び）、`Index`（`get` は厳密に、`ft_element` と `ft_pointer` はFreeTypeの読み方で要素を返す）、`dict`（`DictTokens`、FreeTypeと同じ数の変換をする `Operand`、`TopDict`、`FontDict`、`PrivateDict`。値はFreeTypeが `FT_Long` に持つ64bitの値と型のまま）、`Charset`、`Encoding`、`FdSelect`、`charstring`（`CharStringTokens` と、FreeTypeのAdobe engineを移植したType 2 charstringの解読器。ヒンティングなしの `decode` と、`Hinting::new`（Private DICT と倍率から blue zone を作る）と stem とヒントマップを持つ `HintWork` を渡す `decode_hinted`。[ADR 0064](adr/0064-freetype-hinting-and-render-modes.md)）、`FtBlend`（FreeTypeのCFF2の `blend` の係数）。`cff::validate` と `cff::validate2` が検証器で、`validate::sfnt` は `maxp` のグリフの数と `fvar` の軸の数を渡して呼ぶ。
- `cff::hb` は、HarfBuzzが `CFF ` と `CFF2` を読む手順（[ADR 0021](adr/0021-cff-outlines.md)）：サニタイザ `Sanitizer`（範囲の確かめと操作の予算）、`HbIndex`、`HbCharset`、`HbFdSelect`（`fd_range` はHarfBuzzの `get_fd_range`）、encodingとCFF2のVariation Storeの確かめ、DICTの解釈器 `interpret_dict` と、DICTの字句を1つずつ読む `dict_token`。`sofel_font::HbCff1` と `HbCff2` がこれで作られ、`sofel-subset` はCFFとCFF2のサブセット化に使う。`HbCff2` の `var_store`、`fd_array`、`fd_select` は、CFF2のサブセット化が読むVariation Storeの位置、FDArray、FDSelectを返す。
- `fvar`、`avar`、`stat` は可変フォントの軸の表（[ADR 0022](adr/0022-subsetting.md)）：`Fvar`（軸の `VariationAxis` と名前つきのインスタンス。`find_axis` は最初に当たる軸）、`Avar`（軸ごとの `SegmentMap`。版2は変化量の表のオフセットを持つことだけを確かめる）、`Stat`（デザインの軸と、形式1から4の `AxisValue`。表に収まらない軸の値は `None`）。どれもHarfBuzzのサニタイザが受け付ける形だけを受け付け、`validate::sfnt` は `avar` の軸の数を `fvar` と比べる。
- `item_variation` はOpenTypeの共通のItem Variation Store（領域の一覧と `ItemVariationData` の領域の番号）のビューと検証器。CFF2の `vstore` が使い、3段階目の可変フォントでHVARなどと共有する。
- GSUBとGPOS（[ADR 0020](adr/0020-shaping-foundation.md)）は、`LayoutTable::new` から `script_list`、`feature_list`、`lookup_list` をたどり、lookupのサブテーブルを `gsub::subtable(&lookup, i)`（`SubstSubtable`）と `gpos::subtable(&lookup, i)`（`PosSubtable`）で読む。拡張はたどった先の型で返る。HarfBuzzと同じく、`Err` のサブテーブルは何も適用しないものとして扱う。

```rust
use sofel_read::gsub::{self, SubstSubtable};
use sofel_read::layout::LayoutTable;
use sofel_read::GlyphId;

fn single(gsub_table: &[u8], glyph: GlyphId) -> Option<u32> {
    let lookups = LayoutTable::new(gsub_table).ok()?.lookup_list().ok()??;
    let lookup = lookups.lookup(0).ok()??;
    match gsub::subtable(&lookup, 0).ok()? {
        SubstSubtable::SingleDelta { coverage, delta, mask } => {
            coverage.get(glyph).map(|_| glyph.0.wrapping_add(delta) & mask)
        }
        SubstSubtable::SingleList { coverage, substitutes } => {
            substitutes.get(usize::try_from(coverage.get(glyph)?).ok()?)
        }
        _ => None,
    }
}
```

- `gsub::validate` と `gpos::validate` は、GDEFのマークのグリフの集合の数を引数に取る（`None` なら調べない）。`gdef::validate` は表だけを取る。
- これらの `validate` はグリフIDを確かめない。
  グリフの数も取る `gdef::validate_with_glyphs`、`gsub::validate_with_glyphs`、`gpos::validate_with_glyphs` は、CoverageとClassDefとGSUBの置きかえ先のグリフIDがグリフの数以上なら `layout_glyph_id_out_of_range`（`Error`）を報告する（[ADR 0191](adr/0191-layout-glyph-id-range-checks.md)）。
  `validate::sfnt` はこちらを使う。

## Type 1 とビットマップの形式を検証する（`sofel-type1`、`sofel-bitmapfont`）

`sofel-type1` と `sofel-bitmapfont` の検証器は、確保をせず、誤りを `noalloc::Problem`（バイトの位置と理由。`sofel-bitmapfont` では FON の面の番号も）としてコールバックに渡す（[ADR 0096](adr/0096-type1-bitmapfont-validators-and-allocation.md)）。
検証器は各クレートの `noalloc` モジュールにあり、そのモジュールが確保する名前もクレートのほかのモジュールも使わないことを `scripts/check-deps.sh` が確かめる（[ADR 0098](adr/0098-allocation-free-validator-modules.md)）。

```rust
let data = std::fs::read("font.pfb")?;
sofel_type1::source::validate_pfb(&data, 1 << 26, &mut |p| {
    println!("{} at {}", p.reason, p.offset);
});
let fon = std::fs::read("font.fon")?;
sofel_bitmapfont::winfnt::WinFont::validate(&fon, &mut |p| {
    println!("face {:?}: {} at {}", p.face, p.reason, p.offset);
});
```

- `sofel-type1`：`source::validate_pfa`、`source::validate_pfb`、`cid::validate`、`type42::validate`、`afm::validate`、`pfm::validate`。このうち AFM と PFM のほかの4つは、解析の関数と同じく、復号やつないだ結果の大きさの上限 `max_output` を取る。
- `sofel-bitmapfont`：`BdfFont::validate`、`PcfFont::validate`、`WinFont::validate`（FON の各面）。
- 検証器が誤りを報告しない入力は、対応する解析の関数も受け付ける。

## カラーグリフ（`sofel-color`、`sofel-bitmap`）

カラーグリフは `sofel_geom::Painter` に塗りの命令として渡す（[ADR 0023](adr/0023-color-glyphs.md)）。命令の順と値はHarfBuzzの `hb_font_paint_glyph` と同じで、単位はフォントの単位（yは上）。拡大と配置は呼び出し側の変換に含める。

```rust
use sofel_color::{PaintOptions, Palette, Painted, Scratch, paint};
use sofel_outline::font::Font;
use sofel_outline::font::geom::{Brush, CompositeMode, Image, Painter, Rect, Solid, Transform};

struct Log;
impl Painter for Log {
    fn push_transform(&mut self, t: Transform) { println!("transform {t:?}"); }
    fn pop_transform(&mut self) {}
    fn push_clip_glyph(&mut self, glyph: u32) { println!("clip {glyph}"); }
    fn push_clip_rectangle(&mut self, r: Rect) { println!("clip {r:?}"); }
    fn pop_clip(&mut self) {}
    fn fill(&mut self, brush: &Brush<'_>) { println!("fill {brush:?}"); }
    fn image(&mut self, image: &Image<'_>) -> bool { println!("{:?}", image.format); true }
    fn push_group(&mut self, _: CompositeMode) {}
    fn pop_group(&mut self, _: CompositeMode) {}
}

let data = std::fs::read("emoji.ttf")?;
let font = Font::new(&data, 0)?;
let glyph = font.nominal_glyph(0x1F600).ok_or("no glyph")?.0;
let options = PaintOptions { palette: Palette::Font(0), ..PaintOptions::default() };
let mut scratch = Scratch::default(); // グリフをまたいで使い回す
if paint(&font, glyph, &options, &mut scratch, &mut Log) == Painted::None {
    // カラーでないグリフ：輪郭を前景色で塗るかは呼び出し側が決める
}
```

| sofel | HarfBuzz | FreeType |
|---|---|---|
| `paint`、`paint_recording`（`Recording`） | `hb_font_paint_glyph_or_fail` | なし |
| `palette_count`、`palette_name_id`、`palette_flags`、`palette_color_name_id`、`palette_colors` | `hb_ot_color_palette_*` | `FT_Palette_Data_Get`、`FT_Palette_Select` |
| `find_palette`（CSSの `font-palette: light`、`dark`） | なし | なし |
| `layers` | `hb_ot_color_glyph_get_layers` | `FT_Get_Color_Glyph_Layer` |
| `svg_document` | `hb_ot_color_glyph_reference_svg` など | なし（`svg-hooks`） |
| `color_formats`、`glyph_color_format` | `hb_ot_color_has_*`、`hb_ot_color_glyph_has_paint` | `FT_HAS_COLOR` |
| `glyph_extents(&Outlines, glyph, &mut Scratch)` | `hb_font_get_glyph_extents` | なし |
| `base_paint`、`PaintRef`、`clip_box`、`layer_paint` | なし | `FT_Get_Color_Glyph_Paint`、`FT_Get_Paint`、`FT_Get_Color_Glyph_ClipBox`、`FT_Get_Paint_Layers` |
| `sofel_bitmap::strikes`、`match_strike` | なし | `available_sizes`、`FT_Match_Size` |
| `sofel_bitmap::choose_strike` | CBDTとsbixのストライクの選び方 | なし |
| `sofel_bitmap::glyph_bitmap` | なし | `FT_Load_Glyph`（展開しない） |
| `sofel_bitmap::bitmap_layout`、`draw_bitmap` | なし | `FT_Load_Glyph`（`FT_LOAD_COLOR`。EBDTの画素） |
| `Font::has_outlines`、`has_bitmaps` | なし | `FT_IS_SCALABLE`、`FT_HAS_FIXED_SIZES` |

- `Palette::Custom(&[Color])` で、`palette_colors` から作って一部を変えたパレット（CSSの `override-colors`）を使える。
- 単色（`Solid`）は、解決した色と出どころ（パレットの番号とアルファ）の両方を持つ。パレットを替えたとき、塗りの木をたどりなおさずに色を解決しなおせる。
- グラデーションの停止点はフォントに書かれた順で渡す。`sofel_geom::normalize_color_line`（並べかえと0〜1への直し）、`reduce_linear_anchors`（3点の線形を2点に）、`sweep_gradient_tiles`（扇形を角度の区間に）で、描画の仕組みの形に直す。
- PNGとSVGの画像は展開せずに渡す（`ImageFormat::Png`、`ImageFormat::Svg { gzip }`）。SVGは、文書の中の `id="glyph<グリフID>"` の要素を描く。
- 三角関数 `sofel_geom::sin_cos`、`tan` は、どの環境でも同じビットを返す。

## 固定小数点（`sofel-geom`）

| sofel | FreeType |
|---|---|
| `mul_fix(a, b)` | `FT_MulFix` |
| `div_fix(a, b)` | `FT_DivFix` |
| `mul_div(a, b, c)` | `FT_MulDiv` |
| `mul_div_no_round(a, b, c)` | `FT_MulDiv_No_Round` |
| `transform(p, m)` | `FT_Vector_Transform` |
| `vector_length(p)` | `FT_Vector_Length`（CORDIC） |

- 型：`F26Dot6`、`Fixed`（16.16）、`F2Dot14`、`Point`（`i32` の `x`、`y`）、`Matrix`。
- 結果が `i32` に収まらないときは飽和させる（FreeTypeは未定義の動作になる箇所）。

### HarfBuzzの丸め（`sofel_geom::float`）

HarfBuzzの値を写すときの浮動小数点の補助（[ADR 0026](adr/0026-harfbuzz-rounding.md)）。どれも `f32` と `f64` の四則演算だけで書き、FMAを使わない。

| sofel | HarfBuzz、C |
|---|---|
| `hb_roundf(v: f64) -> f64` | HarfBuzzの `roundf`（`_hb_roundf (double)`、`floor (x + .5)`） |
| `hb_roundf32(v: f32) -> f64` | HarfBuzzの `roundf`（`_hb_roundf (float)`、`floor ((double) x + .5)`） |
| `floor`、`floorf`、`ceilf`、`truncf` | Cの同じ名前の関数 |
| `hb_clamp_to_i32(v: f64) -> i32` | `hb_clamp_to<int> (double)` |
| `f32_to_i64`、`i64_to_f32`、`i32_to_f32` | Cの `(int64_t)`、`(float)` の変換 |

- HarfBuzzの `roundf` はCの `roundf` ではない。半分の値は負でも正の無限大の側へ丸まる（`hb_roundf(-2.5)` は −2.0、Cの `roundf` は −3.0）。一般の丸めには使わない。

## Unicodeの文字の性質（`sofel-unicode`）

```rust
use sofel_unicode::{GeneralCategory, Script, VerticalOrientation};

assert_eq!(sofel_unicode::general_category(0x41), GeneralCategory::UppercaseLetter);
assert_eq!(sofel_unicode::script(0x3042).tag(), *b"Hira");
assert_eq!(sofel_unicode::decompose(0xC5), Some((0x41, 0x30A)));
assert_eq!(sofel_unicode::compose(0x41, 0x30A), Some(0xC5));
assert_eq!(sofel_unicode::vertical_orientation(0x41), VerticalOrientation::R);
assert_eq!(Script::from_iso15924(b"latn").map(Script::tag), Some(*b"Latn"));
```

| sofel | HarfBuzz |
|---|---|
| `general_category(cp)` | `hb_unicode_general_category`（値も同じ順） |
| `combining_class(cp)` | `hb_unicode_combining_class` |
| `script(cp)`、`Script::tag` | `hb_unicode_script`（`hb_script_t` はタグの4バイト） |
| `Script::from_iso15924(tag)` | `hb_script_from_string`（`Qaai`、`Qaac` も読みかえる） |
| `mirroring(cp)` | `hb_unicode_mirroring` |
| `decompose(cp)`、`compose(a, b)` | `hb_unicode_decompose`、`hb_unicode_compose` |
| `is_extended_pictographic(cp)` | HarfBuzzの内部の `_hb_unicode_is_emoji_Extended_Pictographic` |
| `vertical_orientation(cp)` | なし（UAX #50） |

- どの関数も `const` の表を引くだけで、確保をしない。0x110000以上の値でもpanicせず、HarfBuzzと同じ既定の値を返す。
- `vertical_orientation` は、縦書きの文字列を、正立で組む区間（`U`、`Tu`）と、横に組んで90度回す区間（`R`、`Tr`）に分けるのに使う。分割そのものは呼び出し側の仕事である。
- 版は `UNICODE_VERSION`（`(18, 0, 0)`）。

## 言語と、文字体系と言語のタグ（`sofel-shape`）

```rust
use sofel_font::read::Tag;
use sofel_shape::{Language, Script, ot_tags_from_script_and_language, ot_tags_to_script_and_language};

let ja = Language::new(b"ja_JP.UTF-8").unwrap();
assert_eq!(ja.as_str(), "ja-jp");

let deva = Script::from_iso15924(b"Deva");
let mr = Language::new(b"mr");
let (scripts, languages) = ot_tags_from_script_and_language(deva, mr.as_ref());
assert_eq!(scripts, [Tag(*b"dev3"), Tag(*b"dev2"), Tag(*b"deva")]);
assert_eq!(languages, [Tag(*b"MAR ")]);

let (script, language) = ot_tags_to_script_and_language(Tag(*b"dev2"), Some(Tag(*b"MAR ")));
assert_eq!(script, deva);
assert_eq!(language.unwrap().as_str(), "mr-x-hbsc-64657632");
```

| sofel | HarfBuzz |
|---|---|
| `Language::new(bytes)`、`as_str` | `hb_language_from_string`（長さつき）、`hb_language_to_string` |
| `ot_tags_from_script_and_language(script, language)` | `hb_ot_tags_from_script_and_language`（上限は `MAX_TAGS_PER_SCRIPT`、`MAX_TAGS_PER_LANGUAGE` の3と3） |
| `ot_tags_from_script_and_language_max(script, language, n, m)` | 同じく、上限を指定する |
| `ot_tags_to_script_and_language(script_tag, language_tag)` | `hb_ot_tags_to_script_and_language` |
| `ot_tag_to_script(tag)`、`ot_tag_to_language(tag)` | `hb_ot_tag_to_script`、`hb_ot_tag_to_language` |
| `OT_TAG_DEFAULT_SCRIPT`、`OT_TAG_DEFAULT_LANGUAGE` | `HB_OT_TAG_DEFAULT_SCRIPT`（`DFLT`）、`HB_OT_TAG_DEFAULT_LANGUAGE`（`dflt`） |

- 文字体系の `None` は `HB_SCRIPT_INVALID`、言語の `None` は `HB_LANGUAGE_INVALID` に当たる。言語のタグの `None` は `dflt` と同じに扱う。
- ライブラリはプロセスのロケールを読まない。HarfBuzzの `hb_language_get_default()` と同じ言語が要るときは、呼び出し側が `setlocale(LC_CTYPE, NULL)` などで読んで `Language::new` に渡す。
- `ot_tag_to_script` は HarfBuzz が変換した4バイトを保持する（[ADR 0050](adr/0050-preserve-opentype-script-values.md)）。`aran` の結果は `Aran`、`LATN` の結果は `LATN`、未知の新しい世代のタグ `abc2` の結果は `Zzzz` となる。
## 機能の文字列と直列化（`sofel-shape`）

```rust
use sofel_font::read::Tag;
use sofel_shape::{
    EmptyFont, Feature, GlyphInfo, GlyphPosition, SerializeFlags, SerializeFormat,
    deserialize_glyphs, serialize_glyphs,
};

let f = Feature::parse(b"aalt[3:5]=2").unwrap();
assert_eq!((f.tag, f.value, f.start, f.end), (Tag::new(b"aalt"), 2, 3, 5));
assert_eq!(f.format(), b"aalt[3:5]=2");

let infos = [GlyphInfo { glyph: 1, cluster: 0, ..Default::default() }];
let positions = [GlyphPosition { x_advance: 500, ..Default::default() }];
let mut out = Vec::new();
serialize_glyphs(&infos, Some(&positions), &EmptyFont, SerializeFormat::Text,
                 SerializeFlags::DEFAULT, &mut out);
assert_eq!(out, b"[gid1=0+500]");

let (mut back, mut back_positions) = (Vec::new(), Vec::new());
deserialize_glyphs(&out, SerializeFormat::Text, &EmptyFont, &mut back, &mut back_positions)
    .unwrap();
assert_eq!(back, infos);
```

| sofel | HarfBuzz |
|---|---|
| `Feature::parse`、`Feature::format`、`Feature::write` | `hb_feature_from_string`、`hb_feature_to_string` |
| `serialize_glyphs`、`serialize_glyphs_range` | `hb_buffer_serialize_glyphs`（`size` が `buf_size`） |
| `serialize_unicode`、`serialize_unicode_range` | `hb_buffer_serialize_unicode` |
| `serialize_invalid` | 内容の無い空のバッファの `hb_buffer_serialize` |
| `deserialize_glyphs`、`deserialize_unicode` | `hb_buffer_deserialize_glyphs`、`hb_buffer_deserialize_unicode`（`Err` の `consumed` が `end_ptr`） |
| `glyph_to_string`、`glyph_from_string` | `hb_font_glyph_to_string`、`hb_font_glyph_from_string` |
| `SerializeFormat::from_name`、`name` | `hb_buffer_serialize_format_from_string`、`_to_string` |
| `SerializeFont`、`EmptyFont` | 直列化に渡す `hb_font_t`、`hb_font_get_empty` |

- 書き出しも読み込みもバイト列で行う。グリフ名はバイト列だからである。
- フォントは `SerializeFont` を実装して渡す。グリフ名と名前からのグリフは `sofel_font::GlyphNames`、グリフの箱は `sofel_outline::HbExtents`、文字からのグリフは `Font::nominal_glyph` から得られる。
- 読み込みは結果を渡したベクタに追記し、失敗しても、それまでに読んだ項目を残す（HarfBuzzと同じ）。

## 文字列をシェーピングする（`sofel-shape`）

```rust
use sofel_font::Font;
use sofel_shape::{BufferFlags, Feature, Scale, SegmentProperties, ShapePlan, UnicodeBuffer, shape};

let font = Font::new(&data, 0)?;
let mut buffer = UnicodeBuffer::new();
buffer.set_flags(BufferFlags::BOT.union(BufferFlags::EOT));
buffer.push_utf8("Hello".as_bytes(), 0, None);

// 区間の性質を推定し、計画を作る。計画は覚えておいて使いまわす。
let props = SegmentProperties::default().guess(&buffer, None);
let features = [Feature::parse(b"-liga").unwrap()];
let plan = ShapePlan::new((&font).into(), props, &features);

// 倍率がunitsPerEmなら、位置はフォントの単位になる。
let glyphs = shape((&font).into(), &Scale::unscaled(&font), &plan, buffer);
for (info, pos) in glyphs.glyph_infos().iter().zip(glyphs.glyph_positions()) {
    println!("{} {} {}", info.glyph, info.cluster, pos.x_advance);
}
// 確保した領域を次の文字列に回す。
let buffer = glyphs.into_unicode();
```

| sofel | HarfBuzz |
|---|---|
| `UnicodeBuffer::push_utf8` などと設定の関数 | `hb_buffer_add_utf8` など、`hb_buffer_set_*` |
| `UnicodeBuffer::append`、`similar` | `hb_buffer_append`（Unicodeのバッファ）、`hb_buffer_create_similar` |
| `UnicodeBuffer::number_clusters` | `hb-shape` の、クラスタの値の文字の番号への付けなおし |
| `SegmentProperties::guess` | `hb_buffer_guess_segment_properties`（言語は引数。ロケールは読まない） |
| `ShapePlan::new` | `hb_shape_plan_create`（`ot` のシェーパー） |
| `shape`、`shape_with_extents` | `hb_shape_plan_execute` |
| `shape_fallback` | `fallback` のシェーパー |
| `GlyphBuffer::glyph_infos`、`glyph_positions` | `hb_buffer_get_glyph_infos`、`_positions` |
| `GlyphBuffer::normalize_glyphs`、`diff` | `hb_buffer_normalize_glyphs`、`hb_buffer_diff` |
| `Scale` | `hb_font_set_scale`、`hb_font_set_ppem` |

- 計画は不変で、スレッドの間で共有できる。区間の性質と機能の組ごとに作り、呼び出し側が覚える（`ShapePlan::key` で比べる）。
- 同じ計画で多数の行を整形するときは、`ShapePlan::with_prepared_chain_rules` で連鎖コンテキストのルールを準備した計画に替えられる。出力は変わらず、準備の時間と保持するメモリと引き換えに、行ごとのルールの読み取りを減らす（[ADR 0127](adr/0127-opt-in-chain-rule-preparation.md)）。
- CFFのフォントやカラーグリフでは、`sofel_outline` の箱を `shape_with_extents` に渡す（フォールバックのマークの配置と縦書きの原点に使う）。
- シェーピングは、cmapを `Font::nominal_glyph_raw` と `variation_glyph_raw`（HarfBuzzの `hb_font_get_nominal_glyph` と同じく、グリフの数以上のIDも返し、フォーマット2と8は引かない）で引く。
- `hb-shape` と同じ道具は `sofel-cli` の `sofel-shape` で、`sofel_cli::shape::run_with_input` をライブラリからも呼べる（[README](../README.md)）。
- [ADR 0024](adr/0024-complex-shapers.md) のシェーパー（アラビア文字、インド系文字、USEなど）は、HarfBuzzと同じ規則で処理する。`ShapePlan::shaper` はHarfBuzzが選ぶシェーパーを返す。

## サブセット化する（`sofel-subset`）

`Input` は不変の値で、`map_set` や `with_flags` が新しい値を返す。集合とフラグの意味はHarfBuzzの `hb_subset_input_t` と同じである（[ADR 0022](adr/0022-subsetting.md)）。

```rust
use sofel_font::Font;
use sofel_subset::{Flags, Input, SetKind, subset};

fn embed(data: &[u8], glyphs: &[u32]) -> Result<Vec<u8>, sofel_subset::SubsetError> {
    let font = Font::new(data, 0).map_err(|_| sofel_subset::SubsetError::NoGlyphs)?;
    let input = Input::new()
        .map_set(SetKind::Glyphs, |s| glyphs.iter().for_each(|&g| s.add(g)))
        .with_flags(Flags::RETAIN_GIDS);
    subset(&font, &input)
}
```

`Plan::new` で閉包とグリフの対応を求め、`Plan::execute` で表を書く。`subset` はこの2つを続けて呼ぶ。CFFのフォント（名前のキーとCIDのキー）は、HarfBuzzと同じく `CFF ` の表をサブセット化し、出力から取り出した `CFF ` の表はそれだけでCFFとして正しい（PDFの `FontFile3` に入れられる）。`SubsetError::Unsupported` は、[ADR 0022](adr/0022-subsetting.md) が後回しにした可変フォントのインスタンス化の一部と、HarfBuzzも失敗する入力でだけ返す（一覧は `crates/sofel-subset/unsupported.tsv`、[ADR 0109](adr/0109-subset-remaining-unsupported.md)）。存在しない行を指す VariationIndex や知らない形式の Device などの壊れたデータは `SubsetError::Malformed` になる。HarfBuzzが失敗する入力では、sofelも失敗する。例えば、表の出力が元の表の256倍を超えてHarfBuzzの作業領域に入らないときは `SubsetError::Limit` になる。

可変フォントは、`with_all_axes_pinned_to_default` ですべての軸を既定の値に固定すると、HarfBuzzの `hb_subset_input_pin_all_axes_to_default` と同じく既定のインスタンスとして書く（fvarなどの変化量の表を除き、glyfの輪郭と送り幅から計る値を書きなおす）。軸の関数（`with_axis_pinned_to_default`、`with_axis_pinned`、`with_axis_range`）は、フォントに軸が無ければ `None` を返す。既定の値以外への固定と範囲の指定は [ADR 0061](adr/0061-subset-axis-instancing.md) に従って書く。軸の指定が、その指定での書きなおしを実装していない表を残すときは、`Plan::new` が `SubsetError::Unsupported` を返す。

```rust
use sofel_font::Font;
use sofel_subset::{Input, SetKind, SubsetError, subset};

fn default_instance(data: &[u8], text: &str) -> Result<Vec<u8>, SubsetError> {
    let font = Font::new(data, 0).map_err(|_| SubsetError::NoGlyphs)?;
    let input = Input::new().map_set(SetKind::Unicodes, |s| text.chars().for_each(|c| s.add(u32::from(c))));
    let input = input.with_all_axes_pinned_to_default(&font).unwrap_or(input);
    subset(&font, &input)
}
```

同じフォントを何度もサブセット化するときは、`Prepared::new` で一度だけ前処理し（HarfBuzzの `hb_subset_preprocess`）、`Plan::with_prepared` で計画を作る。出力は前処理の無いときと同じで、計画が速くなる（cmapの対応の逆引き、CFFの解析済みのcharstringを使う）。`Prepared` は不変で、複製は安く（中身を共有する）、スレッドの間で共有できる。前処理したフォントと違うフォントに使うと `SubsetError::InvalidInput` になる。`cff_charstrings_index` と `cff_charstring_data` は、`CFF ` の表のCharStrings INDEXと各グリフのcharstringのバイト列を写さずに返す。

```rust
use sofel_font::Font;
use sofel_subset::{Input, Plan, Prepared, SetKind, SubsetError};

fn many(font: &Font<'_>, texts: &[&str]) -> Result<Vec<Vec<u8>>, SubsetError> {
    let prepared = Prepared::new(font);
    texts
        .iter()
        .map(|t| {
            let input = Input::new().map_set(SetKind::Unicodes, |s| t.chars().for_each(|c| s.add(u32::from(c))));
            Plan::with_prepared(font, &prepared, &input)?.execute(font)
        })
        .collect()
}
```

## Cから使う（`sofel-capi`）

`sofel-capi` は、上のAPIをCの呼び出し規約で公開する（[ADR 0015](adr/0015-c-abi.md)）。
宣言と約束は [`crates/sofel-capi/include/sofel.h`](../crates/sofel-capi/include/sofel.h) にあり、各関数の説明に、対応するRustの関数とHarfBuzzとFreeTypeの関数を書いている。
静的ライブラリは `cargo build --release -p sofel-capi` で `target/release/libsofel_capi.a` にできる。リンクに要るシステムのライブラリは `cargo rustc --release -p sofel-capi --lib --crate-type staticlib -- --print native-static-libs` で分かる。
同じリビジョンのヘッダーを使い、`crates/sofel-capi/include` をインクルードパスに加える。
C ABIの互換性の約束は1.0.0から始まる（[C ABIの仕様](specifications.md)）。

```c
#include "sofel.h"

int32_t err;
sofel_font_t *font = sofel_font_create(data, len, 0, &err); /* data は複製しない */
uint32_t gid;
uint32_t advance;
if (font != NULL && sofel_font_nominal_glyph(font, 'A', &gid) == SOFEL_OK) {
  sofel_font_h_advance(font, NULL, gid, &advance);

  sofel_outline_scratch_t *scratch = sofel_outline_scratch_create(); /* スレッドごとに1つ */
  sofel_rasterizer_t *raster = sofel_rasterizer_create();
  uint8_t pixels[4096];
  size_t n;
  int32_t box[4]; /* left, top, width, rows */
  err = sofel_render_glyph(font, NULL, gid, 48, scratch, raster, pixels, sizeof pixels, &n, box);
  /* SOFEL_ERROR_BUFFER_TOO_SMALL なら n バイトの配列で呼びなおす */
  sofel_rasterizer_destroy(raster);
  sofel_outline_scratch_destroy(scratch);
}
sofel_font_destroy(font);
```

| sofel（C） | Rust | HarfBuzz／FreeType |
|---|---|---|
| `sofel_font_create` | `Font::new` | `hb_face_create`／`FT_New_Memory_Face` |
| `sofel_font_nominal_glyph`、`sofel_font_variation_glyph` | `Font::nominal_glyph`、`Font::variation_glyph` | `hb_font_get_nominal_glyph`、`hb_font_get_variation_glyph` |
| `sofel_font_h_advance` | `Instance::advance` | `hb_font_get_glyph_h_advance` |
| `sofel_font_ft_left_side_bearing` | `Instance::ft_left_side_bearing` | `FT_Get_Glyph_Metrics` |
| `sofel_instance_item_delta_hb`、`sofel_instance_item_delta_ft` | `Instance::item_delta::<HbF32>`、`Instance::item_delta::<Ft>` | HarfBuzz／FreeType の ItemVariationStore 評価 |
| `sofel_font_table` | `Font::table` | `hb_face_reference_table`／`FT_Load_Sfnt_Table` |
| `sofel_font_h_extents`、`sofel_font_v_extents`、`sofel_font_v_advance`、`sofel_font_v_origin`、`sofel_font_glyph_extents` | `Instance::h_extents` など | `hb_font_get_extents_for_direction`、`hb_font_get_glyph_v_advance`、`hb_font_get_glyph_v_origin`、`hb_font_get_glyph_extents` |
| `sofel_font_metrics_position`、`sofel_font_metrics_position_with_fallback` | `Instance::metrics_position` など | `hb_ot_metrics_get_position` など |
| `sofel_font_baseline`、`sofel_font_baseline_with_fallback`、`sofel_font_layout_font_extents` | `Instance::baseline` など | `hb_ot_layout_get_baseline`、`hb_ot_layout_get_baseline_with_fallback`、`hb_ot_layout_get_font_extents` |
| `sofel_math_*` | `LayoutQueries::math_*` | `hb_ot_math_*` |
| `sofel_jstf_*` | `Font::jstf`、`Jstf`、`JstfPriority` | なし（HarfBuzzは内部の `OT::JSTF` だけで読み、FreeTypeは `FT_OpenType_Validate` で検証するだけ） |
| `sofel_font_os2_field`、`sofel_font_fs_type` | `Font::os2`、`Font::fs_type` | `FT_Get_Sfnt_Table`、`FT_Get_FSType_Flags` |
| `sofel_scale_*` | `HbScale` | `hb_font_set_scale` のあとの各関数 |
| `sofel_font_name_*`、`sofel_font_sfnt_name*`、`sofel_font_postscript_name` | `Font::names` など | `hb_ot_name_*`、`FT_Get_Sfnt_Name`、`FT_Get_Postscript_Name` |
| `sofel_font_glyph_name`、`sofel_font_ft_glyph_name`、`sofel_glyph_names_*` | `Font::glyph_name`、`GlyphNames` | `hb_font_get_glyph_name`、`FT_Get_Glyph_Name`、`FT_Get_Name_Index` |
| `sofel_font_ft_face_metrics`、`sofel_font_ft_v_advance` | `Instance::ft_face_metrics`、`Instance::ft_v_advance` | `FT_Face`、`FT_Get_Advance` |
| `sofel_font_ft_glyph_metrics`、`sofel_font_ft_charmaps` | `Outlines::ft_glyph_metrics`、`Font::ft_charmaps` | `face->glyph->metrics`、`face->charmaps` |
| `sofel_font_ft_charmap_glyph`、`sofel_font_ft_charmap_next` | `Font::ft_charmap_glyph`、`Font::ft_charmap_next` | `FT_Set_Charmap` の後の `FT_Get_Char_Index`、`FT_Get_Next_Char` |
| `sofel_container_unwrap` | `sofel_container::unwrap` | `FT_Stream_OpenGzip`、`FT_Stream_OpenLZW`、`FT_Stream_OpenBzip2` |
| `sofel_face_create` | `FaceData::new`、`FaceData::open`、`OpenedFace::as_face` | `FT_New_Memory_Face` |
| `sofel_face_count` | `FaceData::face_count` | `FT_Face.num_faces` |
| `sofel_face_destroy` | なし（値を捨てる） | `FT_Done_Face` |
| `sofel_face_num_glyphs`、`sofel_face_nominal_glyph` | `Face::glyph_count`、`Face::nominal_glyph` | `FT_Face.num_glyphs`、`FT_Get_Char_Index` |
| `sofel_face_strike_count`、`sofel_face_strike` | `Face::strike_count`、`Face::strike` | `FT_Face.num_fixed_sizes`、`FT_Face.available_sizes` |
| `sofel_face_h_advance`、`sofel_face_kerning` | `Face::h_advance`、`Face::kerning` | `FT_Get_Advance`、`FT_Get_Kerning`（`FT_KERNING_UNFITTED`） |
| `sofel_face_with_metrics` | `OpenedFace::attach_afm`、`OpenedFace::attach_pfm` | `FT_Attach_Stream` |
| `sofel_face_outline_draw`、`sofel_face_render_glyph` | `sofel_glyph_render::draw_face_outline`、`sofel_glyph_render::render_face` | `FT_Load_Glyph` + `FT_Outline_Decompose`、`FT_Render_Glyph` |
| `sofel_face_shape` | `sofel_shape::shape_face` | `hb_shape` |
| `sofel_face_outline_load_native` | `draw_type1_native_with_properties`、`draw_cid_native_with_properties`、`load_bare_cff_hinted` | `FT_Load_Glyph`（ネイティブヒンタ） |
| `sofel_face_autohint_cache_create`、`sofel_face_outline_load_auto_hinted` | `AutoHintCache::for_face`、`load_face_auto_hinted` | `FT_Load_Glyph`（`FT_LOAD_FORCE_AUTOHINT`） |
| `sofel_outline_draw`、`sofel_outline_load`、`sofel_outline_decompose` | `draw`、`load`、`Scratch::decompose` | `FT_Load_Glyph` + `FT_Outline_Decompose` |
| `sofel_outline_decompose_until` | `Scratch::decompose` | 途中で止める `FT_Outline_Decompose` |
| `sofel_rasterizer_*`、`sofel_pixel_box` | `Rasterizer`、`pixel_box` | `FT_Outline_Render` |
| `sofel_render_glyph` | `sofel_glyph_render::render` | `FT_Render_Glyph` |
| `sofel_render_color_glyph`、`sofel_blend_layer` | `sofel_glyph_render::render_color`、`sofel_raster::blend_layer` | `FT_Render_Glyph`（`FT_LOAD_COLOR`）、`tt_face_colr_blend_layer` |
| `sofel_validate`、`sofel_diagnostic_*` | `validate::sfnt`、`validate::collection`、`Kind` | なし |
| `sofel_unicode_*`、`sofel_script_from_iso15924` | `sofel_unicode` の関数 | `hb_unicode_*`、`hb_script_from_string` |
| `sofel_feature_parse`、`sofel_feature_format` | `Feature::parse`、`Feature::format` | `hb_feature_from_string`、`hb_feature_to_string` |
| `sofel_script_from_string`、`sofel_language_*`、`sofel_ot_tag*` | `Script::from_iso15924`、`Language`、`ot_tags_from_script_and_language` など | `hb_script_from_string`、`hb_language_from_string`、`hb_ot_tags_from_script_and_language` など |
| `sofel_segment_guess` | `SegmentProperties::guess` | `hb_buffer_guess_segment_properties` |
| `sofel_shape_plan_*` | `ShapePlan` | `hb_shape_plan_create_cached` |
| `sofel_buffer_*` | `UnicodeBuffer`、`GlyphBuffer` | `hb_buffer_*` |
| `sofel_shape`、`sofel_shape_fallback` | `shape_with_extents`、`shape_fallback` | `hb_shape_plan_execute` |
| `sofel_buffer_serialize`、`sofel_buffer_deserialize_*`、`sofel_buffer_diff` | `serialize_glyphs` など、`diff` | `hb_buffer_serialize`、`hb_buffer_deserialize_*`、`hb_buffer_diff` |
| `sofel_subset_input_*` | `Input`、`RangeSet` | `hb_subset_input_*`、`hb_set_*` |
| `sofel_subset_prepared_*` | `Prepared` | `hb_subset_preprocess` |
| `sofel_subset_plan_*` | `Plan` | `hb_subset_plan_*` |
| `sofel_subset_cff_charstrings_index`、`sofel_subset_cff_charstring_data` | `cff_charstrings_index`、`cff_charstring_data` | `hb_subset_cff_get_charstrings_index`、`hb_subset_cff_get_charstring_data` |
| `sofel_subset`、`sofel_bytes_destroy` | `subset` | `hb_subset_or_fail`、`hb_face_reference_blob` |
| `sofel_serialize_objects` | `sofel_write::serialize_objects` | `hb_subset_serialize_or_fail` |

- 戻り値の型と意味は関数ごとに確認する。多くの関数は `SOFEL_OK`（0）か負の `SOFEL_ERROR_*` を返す。ポインタを返す構築子の一部は、失敗時にNULLを返して出力引数に理由を書く。`sofel_font_create` にはエラーの出力先を必ず渡す。`sofel_error_string` で英語の説明を引ける。
- 輪郭は5つの関数ポインタと `void *user` で受け取る。`sofel_rasterizer_move_to` などはその型を持つので、`sofel_outline_decompose` にそのまま渡してラスタライザに記録できる。
- シェーピングは、HarfBuzzの `hb_shape` と違い、呼び出し側が計画を作って持つ。計画は区間の性質と機能の組ごとに1つ作り、スレッドの間で共有してよい。バッファはスレッドごとに持ち、`sofel_buffer_clear` で使いまわす。

- `sofel-read` の表のビューは公開しない。表のバイト列を `sofel_font_table` で取り出して読む。公開しない関数とその理由は `crates/sofel-capi/unmapped.txt` にある。
- `wasm32-wasip1` では、同じ静的ライブラリをwasi-sdkのclangでCのプログラムとリンクできる。例外処理の提案もC++の実行時ライブラリも要らない。

### C ABIの型と主要な宣言

言語バインディングの型は `sofel.h` の宣言から取る。
`size_t` とポインタの幅、構造体のアラインメントは対象のC ABIに従う。
Haskellでは、`size_t` に `CSize`、符号付きの固定幅の戻り値に `Int32` と `Int64`、グリフIDとクラスタに `Word32` を使う。
たとえば、`sofel_segment_t` は `int32_t direction`、`uint32_t script`、`const sofel_language_t *language` の順で、`sofel_bytes_t` は `const uint8_t *data` と `size_t len` を持つ。
`sofel_font_t`、`sofel_buffer_t`、`sofel_shape_plan_t` などは中身を公開しないハンドルで、呼び出し側はポインタを保持する。
`sofel_buffer_glyphs` の戻り値は、グリフ数か負のエラー番号を取る `int64_t` である。
全宣言と定数、構造体、コールバックの定義は [公開ヘッダー](../crates/sofel-capi/include/sofel.h) にある。

```c
#include "sofel.h"

uint32_t sofel_version(void);
const char *sofel_error_string(int32_t error);
sofel_font_t *sofel_font_create(const uint8_t *data, size_t len, uint32_t index,
                                int32_t *error);
void sofel_font_destroy(sofel_font_t *font);
int32_t sofel_font_table(const sofel_font_t *font, uint32_t tag, const uint8_t **data,
                         size_t *len);
int32_t sofel_location_create(const sofel_font_t *font, uint32_t named_instance,
                              const sofel_variation_t *variations, size_t count,
                              sofel_location_t **out);
void sofel_location_destroy(sofel_location_t *location);

sofel_buffer_t *sofel_buffer_create(void);
void sofel_buffer_destroy(sofel_buffer_t *buffer);
int32_t sofel_buffer_add_utf8(sofel_buffer_t *buffer, const char *text, size_t len,
                              size_t item_offset, size_t item_len);
int32_t sofel_segment_guess(const char *utf8, size_t len, const sofel_segment_t *in,
                            const sofel_language_t *default_language, sofel_segment_t *out);
sofel_shape_plan_t *sofel_shape_plan_create(const sofel_font_t *font,
                                            const sofel_location_t *location,
                                            const sofel_segment_t *segment,
                                            const sofel_feature_t *features, size_t n,
                                            int32_t *error);
void sofel_shape_plan_destroy(sofel_shape_plan_t *plan);
int32_t sofel_shape(const sofel_font_t *font, const sofel_location_t *location,
                    const sofel_scale_t *scale,
                    const sofel_shape_plan_t *plan, sofel_buffer_t *buffer);
int64_t sofel_buffer_glyphs(const sofel_buffer_t *buffer, uint32_t *glyphs, uint32_t *clusters,
                            uint32_t *flags, int32_t *positions, size_t capacity);

int32_t sofel_render_glyph(const sofel_font_t *font, const sofel_location_t *location,
                           uint32_t glyph, uint16_t ppem,
                           sofel_outline_scratch_t *scratch, sofel_rasterizer_t *rasterizer,
                           uint8_t *pixels, size_t capacity, size_t *len, int32_t *box);
int32_t sofel_paint_glyph(const sofel_font_t *font, const sofel_location_t *location,
                          uint32_t glyph, uint16_t palette,
                          const sofel_color_t *custom_colors, size_t n_custom,
                          sofel_color_t foreground, uint16_t ppem,
                          sofel_paint_commands_t *out);
void sofel_paint_commands_free(sofel_paint_commands_t *commands);
int32_t sofel_subset_input_create(sofel_subset_input_t **input);
void sofel_subset_input_destroy(sofel_subset_input_t *input);
int32_t sofel_subset(const sofel_font_t *font, const sofel_subset_input_t *input,
                     sofel_bytes_t *out);
void sofel_bytes_destroy(sofel_bytes_t *bytes);
```

### UTF-8のランを1つシェーピングする

方向、文字体系、言語が決まっていれば `sofel_segment_t` に入れる。
`sofel_segment_guess` は未指定の項目を補う。
アプリケーションに既定の言語があれば引数で渡す。
縦書きでは `sofel_segment_t.direction` に `SOFEL_DIRECTION_TTB` を指定し、必要な機能を計画の作成時に渡す。
HarfBuzzから移る場合は、バッファのフラグとクラスタレベルを `sofel_buffer_set_flags` と `sofel_buffer_set_cluster_level` に引き継ぐ。
クラスタを元のテキストのUTF-8バイト位置で受け取るには、元のテキスト全体と、ランの開始位置と長さを `sofel_buffer_add_utf8` に渡す。

```c
#include "sofel.h"

enum { EXAMPLE_BUFFER_ALLOCATION_FAILED = 1 };

int shape_run(const uint8_t *data, size_t size, const char *text, size_t len,
              size_t run_start, size_t run_len,
              uint32_t *gids, uint32_t *clusters, int32_t *positions,
              size_t capacity, size_t *glyph_count) {
  if (text == NULL || glyph_count == NULL)
    return SOFEL_ERROR_NULL;
  if (run_start > len || run_len > len - run_start)
    return SOFEL_ERROR_INVALID_ARGUMENT;

  int32_t status;
  sofel_font_t *font = sofel_font_create(data, size, 0, &status);
  if (font == NULL)
    return status;

  sofel_buffer_t *buffer = sofel_buffer_create();
  sofel_shape_plan_t *plan = NULL;
  if (buffer == NULL) {
    status = EXAMPLE_BUFFER_ALLOCATION_FAILED;
    goto done;
  }

  sofel_segment_t unset = {0}, properties;
  status = sofel_segment_guess(text + run_start, run_len, &unset, NULL, &properties);
  if (status != SOFEL_OK)
    goto done;
  status = sofel_buffer_add_utf8(buffer, text, len, run_start, run_len);
  if (status != SOFEL_OK)
    goto done;
  plan = sofel_shape_plan_create(font, NULL, &properties, NULL, 0, &status);
  if (plan == NULL)
    goto done;
  status = sofel_shape(font, NULL, NULL, plan, buffer);
  if (status != SOFEL_OK)
    goto done;

  int64_t count = sofel_buffer_glyphs(buffer, gids, clusters, NULL, positions, capacity);
  if (count < 0) {
    status = (int32_t)count;
  } else {
    *glyph_count = (size_t)count;
    if (*glyph_count > capacity)
      status = SOFEL_ERROR_BUFFER_TOO_SMALL;
  }

done:
  sofel_shape_plan_destroy(plan);
  sofel_buffer_destroy(buffer);
  sofel_font_destroy(font);
  return status;
}
```

ランの開始位置と終端はUTF-8の文字境界に合わせる。
`EXAMPLE_BUFFER_ALLOCATION_FAILED` はこの例が返す独自の正の値である。
`positions` にはグリフ当たり4要素を用意する。
各グリフの要素は x advance、y advance、x offset、y offset の順になる。
この例は呼び出しごとにフォントと計画を作る。
繰り返し使う場合は、フォント、可変軸の位置、区間の性質、機能が同じランで計画を使い回す。
改行、双方向テキストのラン分け、フォントのフォールバック、グリフの配置は呼び出し側で行う。

## HarfBuzzとFreeTypeから移る

sofelは独自のC ABIを持つ。
移行時は、呼び出し側でsofelの型、ヘッダーと関数を使う（[ADR 0015](adr/0015-c-abi.md)、[ADR 0113](adr/0113-no-harfbuzz-freetype-compat-layer.md)）。
たとえば、`sofel_font_create` は `hb_blob_create`、`hb_face_create`、`hb_font_create`、`FT_New_Memory_Face` に当たる。
逆に、`FT_Load_Glyph` のフラグの組み合わせは、`sofel_outline_load`、`sofel_outline_load_truetype_mono` などの関数の選択に分かれる。
各関数がどのHarfBuzzとFreeTypeの関数に当たるかは、`sofel.h` の各関数の説明の `HarfBuzz:` と `FreeType:` の行にある。

移るときに書き方が変わるのは、次の点である。

| HarfBuzzとFreeType | sofel |
|---|---|
| blob、face、font（HarfBuzz）や Library、Face（FreeType）の寿命を管理する | `sofel_font_create` の1つを作り、`sofel_font_destroy` で壊す。参照カウントは無い。フォントは不変で、スレッドの間で共有できる |
| blob の mode でバイト列を複製できる | `sofel_font_t` は複製しない。フォントと位置を破棄するまで、バイト列を保持し、変更しない。バイト列が有効な間は、位置をフォントの破棄後も保持できる。共通フェイスの `sofel_face_t` は複製するので、作った後に解放してよい |
| `hb_font_set_variations`、`FT_Set_Var_Design_Coordinates`、`hb_font_set_scale`、`FT_Set_Char_Size` でフォントの状態を変える | 位置（`sofel_location_t`）と大きさ（`sofel_scale_t`、ppem、倍率）を値として作り、呼び出しのたびに渡す。NULL なら既定の位置とフォントの単位 |
| FreeType の顔はスレッドごとに排他が要る | 作業領域（`sofel_outline_scratch_t`、`sofel_rasterizer_t`、`sofel_buffer_t` など）をスレッドごとに持ち、フォントは排他なしで共有する |
| HarfBuzz は失敗しても空のオブジェクトを返す。FreeType は `FT_Error` を返す | `int32_t` の誤りの番号（`SOFEL_OK` は0、誤りは負）を返す。構築子は NULL を返し、番号を `*error` に書く。戻り値を必ず確かめる |
| 結果を内部の配列から借りる（`hb_buffer_get_glyph_infos`、グリフスロット） | 呼び出し側の配列に書く。容量不足の通知は関数ごとに異なる。`sofel_buffer_glyphs` は配列を書き換えずにグリフ数を返す。`sofel_render_glyph` は `SOFEL_ERROR_BUFFER_TOO_SMALL` と要るバイト数を返す |
| `hb_shape` が計画を内部で作る | `sofel_shape_plan_create` で計画を作って持ち、`sofel_shape` に渡す。結果は `sofel_buffer_glyphs` で取り出す |
| `hb_buffer_guess_segment_properties` はロケールから言語を決める | `sofel_segment_guess` はロケールを読まない。既定の言語を引数で渡す |
| `hb_draw_funcs` の座標は float | ペンの5つの関数の座標は int32（フォントの単位か26.6） |
| `hb_subset_input_set` で `hb_set_t` を取り出して操作する | `sofel_subset_input_set_add(input, SOFEL_SUBSET_SET_*, v)` のように、集合の種類を引数で渡す。結果はバイト列（`sofel_bytes_t`）で返る |
| HarfBuzzの値とFreeTypeの値を、どちらかのライブラリから引く | HarfBuzzと同じ値は `sofel_*`、FreeTypeと同じ値は `sofel_*_ft_*` の関数で引く（[ADR 0015](adr/0015-c-abi.md)） |

HarfBuzzとFreeTypeの公開のAPIのうち、次の6つには同じ形の関数が無い。sofelでの扱いは、[ADR 0104](adr/0104-upstream-api-features-without-counterpart.md) が決めている。

| HarfBuzzとFreeType | sofel |
|---|---|
| `FT_Set_Charmap` でcharmapを選び、`FT_Get_Char_Index`、`FT_Get_First_Char`、`FT_Get_Next_Char` で引く | `sofel_font_ft_charmaps` の一覧の番号を、呼び出しのたびに `sofel_font_ft_charmap_glyph` と `sofel_font_ft_charmap_next` に渡す。charmapはフォントの状態として選ばないので、選んだ番号は呼び出し側が持つ。FreeTypeが選べない形式14と15のcharmapの番号は `SOFEL_ERROR_INVALID_ARGUMENT` になる |
| `FT_Outline_Decompose` のコールバックが0以外を返すと分解が止まる | `sofel_outline_decompose_until` に、`int32_t` を返す5つのペンの関数（`sofel_*_until_func_t`）を渡す。0以外を返した関数の後は呼ばれず、その値が `*pen_result` に書かれる。戻り値は `SOFEL_OK` のままで、sofelの誤りの番号と混ざらない |
| `FT_Property_Set` でモジュールの設定を変える | 足さない。ライブラリやモジュールの状態として持つ設定は無い。ヒンタの設定は `sofel_hint_properties_t` に入れ、`sofel_outline_load_with_hint_properties` や `sofel_outline_load_auto_hinted_with_properties` に、ロードの呼び出しごとに渡す（[ADR 0086](adr/0086-hinting-module-properties.md)）。共通フェイスでは、Type1、CID、素の CFF と CEF のネイティブヒンタには `sofel_face_outline_load_native` に、これらと Type42、PFR の自動ヒンタには `sofel_face_autohint_cache_create` と `sofel_face_outline_load_auto_hinted` に渡す（[ADR 0110](adr/0110-hinted-loads-on-common-face.md)） |
| `hb_paint_funcs` のコールバックで塗りを受けとる | 足さない。`sofel_paint_glyph` の命令の配列から、下の手順で同じ呼び出しを作る |
| `hb_font_funcs` でフォントの値を引く関数を差しかえる | 足さない。フォントは渡したバイト列だけから値を引く不変の値で、同じ入力に同じ結果を返す。合成の太字と斜体のように、sofelが持つものはそれぞれの関数で渡す（[ADR 0063](adr/0063-font-functions-and-synthesis.md)） |
| `FT_Memory` で確保の関数を差しかえる | 足さない。Rustから使うときは、`#[global_allocator]` で差しかえられる。確保しないことが要る処理には、呼び出し側が持つ作業領域を使う |

FreeTypeの `FT_Get_First_Char` から始まる列は、2つの関数で作る。まず文字0を `sofel_font_ft_charmap_glyph` で引き、引けたら（0、そのグリフ）を列の最初に置く。続けて、`sofel_font_ft_charmap_next` を `code` = 0 から呼び、返った `next_code` を次の `code` にして、`SOFEL_ERROR_NOT_FOUND` まで繰り返す。

```c
uint32_t glyph, code = 0, next;
if (sofel_font_ft_charmap_glyph(font, charmap, 0, &glyph) == SOFEL_OK)
  visit(0, glyph);
while (sofel_font_ft_charmap_next(font, charmap, code, &next, &glyph) == SOFEL_OK) {
  visit(next, glyph);
  code = next;
}
```

HarfBuzzと同じ入力をサブセット化しても、部分インスタンス化で既定のlookupだけを選ぶ空のレコードは省くため、出力のバイト列が異なることがある。
従来のfeature variationが残らず、残るlookup variationがすべてこの条件を満たす場合が対象である。
選ばれるlookup列は同じである（[ADR 0117](adr/0117-omit-redundant-lookup-variation-records.md)）。

### PDFへの組み込み

PDFの描画が元のグリフIDを参照する場合は、シェーピングで得たIDを `SOFEL_SUBSET_SET_GLYPHS` に追加し、`SOFEL_SUBSET_FLAGS_RETAIN_GIDS` を指定する。
IDを振り直す場合は `sofel_subset_plan_old_to_new_glyphs` で対応を得る。
すべての軸を既定値に固定する関数は、既定のインスタンスを埋め込む場合に使う。
別の位置で描画した場合は対応する軸固定の関数を選び、`SOFEL_ERROR_UNSUPPORTED` を確認する。
PDFが単独のCFFを受け取る場合は、サブセットで返るsfntを開き、`sofel_font_table` で `CFF ` の表を取り出す。
表を使い終え、開いたフォントを破棄してから、サブセットのバイト列を `sofel_bytes_destroy` で解放する。

次の例は元のグリフIDを保ち、可変フォントでは既定のインスタンスを出力する。
戻り値が `SOFEL_OK` のときは、`out` を使い終えた呼び出し側が `sofel_bytes_destroy(out)` で解放する。

```c
#include "sofel.h"

int32_t subset_default_instance(const sofel_font_t *font,
                                const uint32_t *gids, size_t n,
                                sofel_bytes_t *out) {
  if (gids == NULL && n != 0)
    return SOFEL_ERROR_NULL;

  sofel_subset_input_t *input = NULL;
  int32_t status = sofel_subset_input_create(&input);
  if (status != SOFEL_OK)
    return status;

  for (size_t i = 0; i < n; i++) {
    status = sofel_subset_input_set_add(input, SOFEL_SUBSET_SET_GLYPHS, gids[i]);
    if (status != SOFEL_OK)
      goto done;
  }
  status = sofel_subset_input_set_flags(input, SOFEL_SUBSET_FLAGS_RETAIN_GIDS);
  if (status != SOFEL_OK)
    goto done;
  status = sofel_subset_input_pin_all_axes_to_default(input, font);
  if (status == SOFEL_OK || status == SOFEL_ERROR_NOT_FOUND)
    status = sofel_subset(font, input, out);

done:
  sofel_subset_input_destroy(input);
  return status;
}
```

GolemのようにHaskellのFFIから借用する場合、最初のFFI呼び出しを抜けた後も、フォントと依存ハンドルを破棄するまで入力バイト列を固定されたアドレスに保持する。
HarfBuzzの機能タグ一覧は `sofel_font_feature_tags` で読み、GSUBとGPOSのそれぞれでレコードの順序と重複を保つ。
FreeTypeの `FT_LOAD_NO_SCALE | FT_LOAD_NO_HINTING` によるグリフスロットのメトリクスには `sofel_font_ft_glyph_metrics` を使う。
この関数ではCFFの乱数のシードを0とし、呼び出しごとに初期化する。
横書きと縦書きのPDFを実際に生成し、グリフの配置、改ページ、フォントの埋め込み、テキストの抽出を比較する（[組み込みのロードマップ](roadmap.md)）。

### 塗りの命令の配列から `hb_paint_funcs` の呼び出しを作る

`sofel_paint_glyph` は、塗りの命令を、`hb_font_paint_glyph_or_fail` が成功したときに `hb_paint_funcs` のコールバックを呼ぶ順に配列に書く。そのため、配列を先頭から読み、命令の種類（`kind`）ごとに当たるコールバックを呼べば、ほぼ同じ呼び出しの列になる。命令の配列は値なので、呼び出し側は保存、比較、並べかえもできる。

| 命令の `kind` | 呼ぶ `hb_paint_funcs` のコールバックと、渡す値 |
|---|---|
| `SOFEL_PAINT_PUSH_TRANSFORM` | `push_transform`：`values[0]` から `values[5]`（xx、yx、xy、yy、dx、dy） |
| `SOFEL_PAINT_POP_TRANSFORM` | `pop_transform` |
| `SOFEL_PAINT_PUSH_CLIP_GLYPH` | `push_clip_glyph`：`glyph` |
| `SOFEL_PAINT_PUSH_CLIP_RECTANGLE` | `push_clip_rectangle`：`values[0]` から `values[3]`（xmin、ymin、xmax、ymax） |
| `SOFEL_PAINT_POP_CLIP` | `pop_clip` |
| `SOFEL_PAINT_FILL_SOLID` | `color`：`palette_index` が −1 なら `is_foreground` を真にし、色は `color` |
| `SOFEL_PAINT_FILL_LINEAR` | `linear_gradient`：`values[0]` から `values[5]`（x0、y0、x1、y1、x2、y2） |
| `SOFEL_PAINT_FILL_RADIAL` | `radial_gradient`：`values[0]` から `values[5]`（x0、y0、r0、x1、y1、r1） |
| `SOFEL_PAINT_FILL_SWEEP` | `sweep_gradient`：`values[0]` から `values[3]`（x0、y0、start、end。角度はラジアン） |
| `SOFEL_PAINT_FILL_GLYPH` | `fill_glyph`：`glyph` と、`SOFEL_PAINT_FILL_SOLID` と同じ `is_foreground` と色 |
| `SOFEL_PAINT_IMAGE` | `image`：`data` と `len` のバイト列、`width`、`height`、形式（`mode` が0なら `HB_PAINT_IMAGE_FORMAT_PNG`、1なら `HB_PAINT_IMAGE_FORMAT_SVG`）、`slant` は0、`has_extents` が1なら `extents` |
| `SOFEL_PAINT_PUSH_GROUP` | `push_group_for`：`mode` の合成の方法（`hb_paint_composite_mode_t` と同じ番号、0から27）。`push_group` だけを使うなら `mode` は使わない |
| `SOFEL_PAINT_POP_GROUP` | `pop_group`：`mode` の合成の方法 |
| `SOFEL_PAINT_COLOR_GLYPH` | `color_glyph`：`glyph`。sofelは、HarfBuzzがこの呼び出しを失敗とした位置に記録する |

3つのグラデーションの `hb_color_line_t` は呼び出し側が作り、`stops` と `n_stops` の色の止まりと、`mode` の延長の方法（`SOFEL_EXTEND_*`）を返す。

命令の列とHarfBuzzの呼び出しの列には、次の違いが残る。

- sofelはフォントの単位で塗る。HarfBuzzが根と、`PaintGlyph` と `PaintColrGlyph` のまわりに置く拡大縮小の `push_transform` と `pop_transform` は命令に無いので、要るなら呼び出し側が足す。
- カラーグリフでないグリフでは、`sofel_paint_glyph` は `SOFEL_PAINTED_NONE` を返し、命令を書かない。HarfBuzzの `hb_font_paint_glyph` と同じにするには、呼び出し側が前景の色で `fill_glyph` を呼ぶ。
- `custom_palette_color` に当たる命令は無い。パレットの色の差しかえは、`sofel_paint_glyph` の `custom_colors` で先に渡す。

配列を読み終えたら、`sofel_paint_commands_free` で解放する。`stops` と、gzipから展開したSVGの `data` は配列が持つので、解放の後には使えない。ほかの画像の `data` はフォントのバイト列を借りる。

## wasmで使う

ライブラリのクレートは追加の設定なしで `wasm32-unknown-unknown` と `wasm32-wasip1` にビルドできる。
ファイルの読み込みは呼び出し側の仕事で、ライブラリは `&[u8]` を受け取るだけである。

```sh
cargo build --release --target wasm32-unknown-unknown -p sofel-font -p sofel-outline -p sofel-raster
```

HaskellのプログラムからC ABIを使うときは、GHCのwasmのバックエンドで、`wasm32-wasip1` の静的ライブラリ（`cargo build --release -p sofel-capi --target wasm32-wasip1` でできる `target/wasm32-wasip1/release/libsofel_capi.a`）をリンクできる（[ADR 0105](adr/0105-ghc-wasm-link-check.md)）。
CIは、Golemと同じGHCのwasmのツールチェーン（ghc-wasm-metaの9.10の版）で、FFIでフォントを開き、シェーピングし、サブセットを作る小さなプログラム（`tools/ghc-wasm-link/Main.hs`）をリンクし、wasmtimeで走らせて確かめている。
リンクには、静的ライブラリのほかのライブラリを渡さなくてよい。

```sh
wasm32-wasi-ghc -O -o main.wasm tools/ghc-wasm-link/Main.hs \
  target/wasm32-wasip1/release/libsofel_capi.a
```

x86-64のLinuxでは、`sh tools/ghc-wasm-link/fetch.sh` で同じツールチェーンを `target/ghc-wasm` に入れ、`sh tools/ghc-wasm-link/run.sh` で同じ確かめを手元で走らせられる。

## 性能

HarfBuzz 15.1.0、FreeType 2.15.0との適合テストの範囲は [仕様書](specifications.md) にある。
既知の差は [シェーピング](../conformance/expected-failures.txt)、[FreeTypeとの適合](../conformance/expected-failures-freetype.txt)、[サブセット化](../conformance/expected-failures-subset.txt) の一覧に記録する。
FreeTypeとHarfBuzzとの比較は [benchmarks/](benchmarks/) にある。
`Scratch` と `Rasterizer` を使い回すこと、`Font` を一度だけ作ることが、速さの前提である。
