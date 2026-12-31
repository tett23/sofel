# ADR 0431: COLRv0 の SIMD 行合成、初層高速経路、および CFF 文字列索引の直接参照

Status: accepted-pending

## 文脈

[root ADR 0430](0430-reduce-color-and-glyph-name-lookup-overhead.md) を取り込んだ `origin/main`（`8191b3ac`）の計測でも、カラー字形描画と字形名の一部に HarfBuzz または FreeType 比で `0.50x` を超える項目が残っている。
具体的には、`TwemojiMozilla.subset` の `COLRv0 raster` が FT 比 `0.513x〜0.567x`、`test_glyphs-glyf_colr_1` の `COLRv0 raster` が FT 比 `0.516x〜0.537x`、`NotoSerifMyanmar-Regular` の `glyph names` が HB 比 `0.653x`（[root ADR 0430](0430-reduce-color-and-glyph-name-lookup-overhead.md) 前の `wave1-1.tsv` では `0.663x`）である。

これらの遅延は、COLRv0 層の行合成で 1 画素ずつ `mul_div255` を繰り返している点、最初の層でも出力バッファをゼロ埋めした上で背景 `0` との乗算を行っている点、および `post` 表に名前がない CFF フォントで文字列索引のオフセット計算を毎回やり直している点に起因する。
本 ADR は、`sofel-simd` の安全な公開 API 境界と [root ADR 0055](0055-rewrite-cli-color-rendering.md) の本体輪郭検証を保ったまま、これら 2 領域の固定費を削減する設計を決める。

この文書で「HB 比」と「FT 比」は、sofel の CPU サイクル数をそれぞれ HarfBuzz と FreeType の CPU サイクル数で割った値を指し、小さいほど速い。

## 調査した事項

対象コードと計測結果（`adr0430-color.tsv` および `wave1-1.tsv`）から、次の事実を確認した。

- `crates/sofel-raster/src/blend.rs:53-71` および `179-191`: `blend_row` は各画素について覆い率バイト `aa == 0` の場合も `mul_div255` を最大 8 回呼び出している。また `blend_layer` は `dst.pixels.is_empty()` の初層でも `dst.pixels.resize(..., 0)` で全領域をゼロ埋めした後、`blend_row` で背景値 `0` と残余アルファ係数 `ba2`（`fa = mul_div255(alpha, aa)` に対する `255 - fa`）の乗算を 4 チャネル分実行している。`adr0430-color.tsv` では `TwemojiMozilla.subset COLRv0 raster` が FT 比 `0.567x`（12px）、`0.550x`（24px）、`0.513x`（48px）、`test_glyphs-glyf_colr_1 COLRv0 raster` が `0.537x`（12px）、`0.516x`（24px）、`0.516x`（48px）である。
- `crates/sofel-glyph-render/src/lib.rs:619-658`: `render_colr_v0_with` は [root ADR 0055](0055-rewrite-cli-color-rendering.md) I3 を満たすため、層列挙の前に `outlines.load(glyph, ...)` で本体輪郭を検証している。
- `crates/sofel-font/src/names.rs:1088-1150`、`crates/sofel-font/src/hb_cff.rs:317-324`、および `crates/sofel-read/src/cff/hb.rs:135-305`: `NotoSerifMyanmar-Regular.otf` は `post` 版 `3.0`（725 字形）と CFF String INDEX（724 件、`off_size = 2`）を持つ。`GlyphNames::post_name` は毎回 `hb_glyph_name_with_post` 経由で `self.post` と `version()` を判定しており、`HbCff1::string` は `HbIndex::get` から `get_at` を呼び、`get_at` は呼び出しごとに `self.data_base()` を再計算し、`offsets_at` 内で境界計算と `i64` から `usize` への変換を繰り返している。`adr0430-color.tsv:2` では `NotoSerifMyanmar-Regular glyph names` が `37,474 / 57,402 = 0.653x`（`wave1-1.tsv:38` では `37,984 / 57,314 = 0.663x`）である。
- [CFF INDEX 固定幅オフセット試行の記録](../research/2026-12-30-hb-ft-2x/cff-index-offset-trial.md): `HbIndex::offset_at` 自体を直接書き換える方法は `subset` の `cff::create` 経路にコード肥大化と退行（1.050x）を起こした。

## 実装すること

### 1. `sofel-simd` での BGRA 行合成カーネル追加

`crates/sofel-simd/src/` に、乗算済み BGRA 行合成の安全な公開関数 `blend_bgra_row` および初層向け行書き込み関数 `blend_bgra_first_row` を追加し、`scalar`、aarch64 NEON、x86_64 SSE2、wasm32 simd128 の 4 実装を揃える。
NEON 実装（`crates/sofel-simd/src/aarch64.rs:766-994`）は `vmlal_u8`、`vmlal_high_u8`、および `vsraq_n_u16::<8>` を用い、`(t + 1 + ((t + 1) >> 8)) >> 8`（`0..=255` の全入力対で `(t + 1 + (t >> 8)) >> 8` と同値）の丸めなし整数演算によってスカラーの `mul_div255` とビット単位で一致させる。
SSE2 と simd128 でも同じ整数式を 16 ビットレーンで評価し、`scalar::blend_bgra_row` と全入力で一致させる。
`sofel-simd` の `unsafe` は `core::arch` 命令呼び出しのみにとどめ、`#![no_std]` と `scripts/deps.txt` の `!no_alloc` および `!unsafe` 制約を維持する。

### 2. `crates/sofel-raster/src/blend.rs` での `aa == 0` 省略と初層高速経路

`crates/sofel-raster/src/blend.rs` の `blend_row` は `sofel_simd::blend_bgra_row` に委譲し、`alpha == 0` や `aa == 0` の画素と 0 連続区画で `mul_div255` を実行しない。
`blend_layer` で `dst.pixels.is_empty()` かつ `bgra[3] != 0` かつ `src.pixels` が全行分の長さを満たすときは、既存の予約容量へ `sofel_simd::blend_bgra_first_row` の出力を書き込んで `dst.pixels` を先行ゼロ埋めせず、`0 * ba2` の背景乗算も省く。
`crates/sofel-glyph-render/src/lib.rs` の `render_colr_v0_with` における本体輪郭の事前ロード検証はそのまま維持する。

### 3. `GlyphNames` の `post` 有無キャッシュと `HbIndex::get_pair`

`crates/sofel-font/src/names.rs` の `GlyphNames<'a, 'b>` に `has_post_names: bool` を追加し、`post` が版 1.0 または版 2.0 のときだけ `true` とする。
`GlyphNames::post_name` は `!self.has_post_names` なら即座に `None` を返して `self.post` と `version()` の判定を省き、`GlyphNames::name`（`crates/sofel-font/src/names.rs:1158`）でも `!self.has_post_names || self.gids.is_empty()` なら直ちに `cff_name` へ短絡する。
`GlyphNames::cff_name` は `self.cff.as_ref()` で参照し、`HbCff1` 全体のコピーを避ける。

`crates/sofel-read/src/cff/hb.rs` の `HbIndex<'a>` には `data_base: i64`（`sanitize` 時に計算して保持し、`null` では `0`、`with_data` で引き継ぐ）を保持し、CFF 文字列参照向けの局所化された高速取得メソッド `pub fn get_pair(&self, i: u32) -> Option<&'a [u8]>` を追加する。
`get_pair` は `self.offset_at` 本体を変えずに、サニタイズ済み配列境界からオフセット対を一度に読み取り、キャッシュした `self.last` と `self.data_base` でスライスを切り出す。
`crates/sofel-font/src/hb_cff.rs` の `HbCff1::string` は `self.strings.get(k)` の代わりに `self.strings.get_pair(k)` を呼び、`subset` が使う `offset_at` や他の `HbIndex::get` 呼び出し箇所は変更しない。

## 実装しないこと

- `render_colr_v0_with` における本体輪郭の事前 `outlines.load` 検証の削除（[root ADR 0055](0055-rewrite-cli-color-rendering.md) I3 違反となるため）。
- `HbIndex::offset_at` の実装変更、および `sofel-subset` が呼ぶ `HbIndex::get` の置換（`subset` 退行を避けるため）。
- 新規外部クレート依存の追加、および既存の例外（`sofel-simd`、`sofel-outline`、`sofel-capi`）を越える新規の `unsafe` 境界追加。

## 型とデータ構造

`crates/sofel-font/src/names.rs` の `GlyphNames<'a, 'b>` と `crates/sofel-read/src/cff/hb.rs` の `HbIndex<'a>` にそれぞれ非公開フィールドを 1 つずつ追加する。
公開 API のシグネチャは既存のものを変えず、`sofel-simd` と `HbIndex` に新規公開メソッドを追加する。

```rust
// crates/sofel-simd/src/lib.rs
pub fn blend_bgra_row(line: &[u8], out: &mut [u8], bgra: [u8; 4]);
pub fn blend_bgra_first_row(line: &[u8], out: &mut [u8], bgra: [u8; 4]);

// crates/sofel-font/src/names.rs
pub struct GlyphNames<'a, 'b> {
    font: Font<'a>,
    gids: &'b [u32],
    offsets: &'b [u32],
    post: Option<Post<'a>>,
    post_pool: &'a [u8],
    has_post_names: bool,
    cff: Option<HbCff1<'a>>,
    cff_gids: &'b [u32],
    cff_sids: &'b [u32],
    table: &'b [u32],
    ft: FtFace<'a>,
}

// crates/sofel-read/src/cff/hb.rs
pub struct HbIndex<'a> {
    data: &'a [u8],
    at: i64,
    data_base: i64,
    count: u32,
    off_size: u8,
    count_len: u8,
    last: u32,
}
```

## 不変条件

- I1: 任意の `line` スライス、`out` スライス、および `bgra` 色入力において、`sofel_simd::blend_bgra_row` と `sofel_simd::blend_bgra_first_row` は各ターゲット実装（NEON、SSE2、wasm32 simd128。SSE2 と `wasm32-wasip1` simd128 の実機実行は CI で検証）でもスカラー実装および既存の `mul_div255` 合成ループと全バイトで一致する。
- I2: 任意の背景画像 `dst`（空、既存容量あり、初層、`alpha == 0` を含む）と覆い率 `Bitmap` において、`blend_layer` の出力寸法、原点、および全画素値は変更前とビット単位で一致する。
- I3: 任意のフォント（`post` 版 1.0、版 2.0、版 3.0、`post` 欠落、および CFF 併用を含む）において、`GlyphNames::post_name` と `GlyphNames::glyph_name` の返り値は `has_post_names` 追加前および `Font::glyph_name` と一致する。
- I4: 任意の `HbIndex`（`null`、空、切り詰め、`with_data` による縮小スライス、および `off_size` 1 から 4）と任意の要素番号 `i` において、`HbIndex::get_pair(i)` の返り値は `HbIndex::get(i)` と一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `aa` が `0`、`1..=254`、`255`、`b, g, alpha` 端値 `0, 1, 127, 128, 254, 255`（`r` は `0, 128, 255`）、長さ 0 から 65 および非整列開始位置 | SIMD 実装とスカラー実装の全バイトが一致する | I1 |
| 空 `dst` への初層描画（通常、`alpha == 0`、切り詰めビットマップ）、再利用済み容量、空サイズ `0x0` | 変更前と全画素および寸法と原点が一致する | I2 |
| `post` 版 1.0、版 2.0、版 3.0、`post` なし CFF フォント | `glyph_names` と `glyph_names_from` の双方で `Font::glyph_name` と一致する | I3 |
| 空 INDEX、`null`、`off_size` 1 から 4、切り詰め、逆転オフセット、`with_data` 縮小、範囲外 `i` | `get_pair(i)` が `get(i)` と同一の `Option<&[u8]>` を返す | I4 |

## 受けいれ条件

- A1: 追加テスト（`adr0431_i*`）と関連クレート（`sofel-simd`、`sofel-raster`、`sofel-glyph-render`、`sofel-font`、`sofel-read`、`sofel-cli` の `glyph_color`、`sofel-conformance` の `harfbuzz_color`）のテストが `CARGO_INCREMENTAL=0 cargo +1.99 test` で全件通過し、`sh scripts/ci/count-test-skips.sh` が `0` を返すこと。
- A2: `cargo +1.99 fmt --check`、`cargo +1.99 clippy`（`-D warnings`）、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `adr-guard` の全検査が通過すること。
- A3: fat LTO（`codegen-units=1`、`panic=abort`）構成で `sofel-bench --once --testdata target/testdata` が終了コード 0 で通過し、`COLR|glyph names|SVG|color glyph` のペア計測で対象項目が `adr0430-color.tsv` 比で改善して有意な退行がないこと。

## テスト設計

- `adr0431_i1_blend_bgra_row_matches_scalar`（`crates/sofel-simd/tests/i1.rs`）: `aa = 0..=255` 全値、`b, g, alpha` の端値（`0, 1, 127, 128, 254, 255`）および `r` の端値（`0, 128, 255`）、長さ `0..=65`、非整列オフセット、ならびに短すぎる `out` スライスに対し、`sofel_simd::blend_bgra_row` と `sofel_simd::blend_bgra_first_row` が `scalar` 実装と全バイト一致することを確かめる。
- `adr0431_i2_first_layer_and_zero_coverage_match_scalar_blend`（`crates/sofel-raster/src/blend.rs`）: 空 `BgraImage` への初層描画（`alpha = 0`、半透明、不透明、幅非 4 倍数、切り詰め `src.pixels`、事前確保済みバッファ再利用）および `aa == 0` を含む行合成で、変更前の基準実装と全画素および寸法と原点が一致することを確かめる。
- `adr0431_i3_has_post_names_matches_font_across_post_versions`（`crates/sofel-font/src/names.rs`）: `post` 版 1.0、版 2.0、版 3.0、`post` 欠落 + CFF の各フォントで、`has_post_names` の値と `GlyphNames::glyph_name` / `glyph_from_name` / `ft_glyph_name` が `Font` の基準結果と一致することを確かめる。
- `adr0431_i4_hb_index_get_pair_matches_get`（`crates/sofel-read/src/cff/hb.rs`）: `HbIndex::null()`、空 INDEX、`off_size` 1 から 4 の各 CFF INDEX、切り詰めスライス、`with_data` による縮小、逆転または `last` 超過オフセット、範囲外インデックスで `get_pair(i)` が `get(i)` と全例一致することを確かめる。

## トレードオフ

- `HbIndex` に `data_base: i64` フィールドを増やすことで構造体サイズが 8 バイト増えるが、文字列 1 件あたりの乗算と加算の繰り返しを省ける利得が上回る。
- `blend_layer` の初層高速経路と `HbIndex::get_pair` を別関数として分離することでコード量はわずかに増えるが、既存の `blend_row`（背景合成あり）および `sofel-subset` 側の `HbIndex::get` / `offset_at` への影響を局所化できる。

## 参考文献

- [ADR 0055: CLI の COLRv0 描画処理を独自に書き直し、MIT を維持する](0055-rewrite-cli-color-rendering.md)
- [ADR 0168: 画素と展開のループを、unsafe を使わずに自動ベクトル化できる形に書きかえる](0168-autovectorize-pixel-loops.md)
- [ADR 0169: 明示的な SIMD の命令のために、unsafe を一つのクレートに限って許す（ADR 0003 の修正）](0169-limited-unsafe-for-explicit-simd.md)（`Status: superseded`）
- [ADR 0411: 色の層の合成で、全部 0 か全部 255 の 16 画素の区画を飛ばす](0411-skip-uniform-blocks-in-color-layer-blend.md)（`Status: discarded`）
- [ADR 0430: 色つき字形と字形名の重複探索、不要輪郭ロード、および合成バッファ再確保を削減する](0430-reduce-color-and-glyph-name-lookup-overhead.md)
- [CFF INDEX 固定幅オフセット試行の記録](../research/2026-12-30-hb-ft-2x/cff-index-offset-trial.md)
