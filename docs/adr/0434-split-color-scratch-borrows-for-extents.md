# ADR 0434: カラー字形範囲計算での Scratch 分離借用と COLR 重複探索の削減

Status: accepted-pending

## 文脈

2026-12-31 の `origin/main`（`3e32773f`、fat LTO、`wave4-1.tsv` および `wave4-2.tsv`）での統合計測では、カラー字形の境界範囲取得に HarfBuzz 比で `0.50x` を超える項目が残っている。
具体的には、`test_glyphs-glyf_colr_1` の `color glyph extents` が HarfBuzz 比 `0.790x` から `0.798x`、`TwemojiMozilla.subset` の `color glyph extents` が `0.570x` から `0.571x` である。
さらに、`COLRv1 paint` も FreeType 比で `extra/color-cff` が `0.503x` から `0.504x`、`test_glyphs-glyf_colr_1` が `0.500x` で目標境界付近にとどまっている。

この遅延は、[root ADR 0430](0430-reduce-color-and-glyph-name-lookup-overhead.md) の後も残った `crates/sofel-color/src/lib.rs` の `core::mem::take` による `Scratch` フィールドの退避と復元、および `COLR` 層探索の重複に起因する。
本 ADR は、`unsafe` コードを一切追加せず、公開 API の型と出力の意味論を保ったまま、借用分割によってこれらの不要なメモリ移動、ゼロ初期化、および重複探索を取り除く設計を決める。

この文書で「HarfBuzz 比」と「FreeType 比」は、sofel の CPU サイクル数をそれぞれ HarfBuzz と FreeType の CPU サイクル数で割った値を指し、小さいほど速い。

## 調査した事項

対象コードとサンプリングプロファイル（`w5-extents-colr1.txt`）および `wave4-1.tsv` と `wave4-2.tsv` から、次の事実を確認した。

- `crates/sofel-color/src/lib.rs:691-693` および `737-739`: `painted_extents_known` が `ExtentsPainter` の借用競合を避けるためだけに、字形ごとに `scratch.extents`、`scratch.outline`（`sofel_outline::Scratch`）、および `scratch.glyph`（`GlyphScratch`）を `core::mem::take` で取り出し、描画後に書き戻している。
- `crates/sofel-color/src/paint.rs:131-157, 186-194` および `crates/sofel-color/src/v1.rs:1392-1403`: `paint_colr_only` と `v1::paint` は `Scratch` のうち `v1`（`V1Stacks`）と `colr_fits`（`ColrFitsCache`）だけを参照し、`extents`、`outline`、および `glyph` には一切触れない。
- `w5-extents-colr1.txt:556-649, 722, 728, 769`: `sofel` 側全 `604` サンプルのうち `553` サンプルが `ColorIndex::scaled_glyph_extents` 経由の `painted_extents_known` に集中し、`sofel` 内の `_platform_memmove` 全 `273/273` 件、`_platform_memset` `41/50` 件、および `__bzero` `4/5` 件がこの `core::mem::take` と復元の行で発生している。
- `crates/sofel-color/src/paint.rs:148-155`、`crates/sofel-color/src/lib.rs:655-677`、および `crates/sofel-color/src/index.rs:103-118`: `paint_colr` の `COLRv0` 経路は `c.find_base_glyph(glyph)` を呼んだ後に `c.glyph_layers(glyph)` で再び同じ二分探索を実行している。
  さらに、`ColorIndex::scaled_glyph_extents` と `painted_extents` は既知の `COLR` 形式と `v1_fits` 判定や `ColorIndex::layers` を持っているにもかかわらず、`painted_extents_known` と `paint_colr_only` を経由して `colr_fits` 照合と `v1::paint` 判定および `find_base_glyph` を繰り返している。

## 実装すること

### 1. `Scratch` の分離借用ビュー導入と `core::mem::take` 廃止

`crates/sofel-color/src/lib.rs` にクレート内借用ビュー `PaintScratch<'s>`（`v1: &'s mut v1::V1Stacks` と `colr_fits: &'s mut ColrFitsCache`）および `ExtentsPainter` 向けの具象輪郭箱供給型 `OutlinesBox` を追加する。
`painted_extents_known` および `painted_extents_with` では、`Scratch` を各フィールド（`v1`、`extents`、`outline`、`glyph`、`colr_fits`）へ直接分解して分離借用し、`extents`、`outline`、および `glyph` に対する `core::mem::take` と復元を廃止する。

あわせて、`crates/sofel-color/src/v1.rs` の `v1::paint` の作業領域引数を `&mut Scratch` から `&mut V1Stacks` へ変更し、`crates/sofel-color/src/paint.rs` の `paint_colr` と `paint_colr_only` の作業領域引数を `PaintScratch<'_>` へ変更する。
`ColorIndex::paint`（`crates/sofel-color/src/index.rs`）は `&mut scratch.v1` を直接 `v1::paint` へ渡す。

### 2. `COLR` 層走査の重複探索削減

`crates/sofel-color/src/paint.rs` に取得済みの `BaseGlyph` レコードから `colr.layer_records()` を直接切り出す内部関数 `paint_colr_v0_record` および `paint_colr_v0` を追加し、`paint_colr` の `COLRv0` 経路で `find_base_glyph` を 2 回実行しないようにする。
`ColorIndex::scaled_glyph_extents`（`crates/sofel-color/src/index.rs`）では、`ColrV1` と `ColrV0` の双方で `painted_extents_with` を直接呼び出し、`ColrV1` は `self.v1_fits` で `v1::paint` を直接実行（不成立時は `paint_colr_v0` へフォールバック）し、`ColrV0` は `self.layers.len() <= usize::from(u16::MAX)` のとき `self.layers(glyph)` から直接範囲を求めて（超過時は `paint_colr_v0` へフォールバック）、`colr_fits` 照合と `find_base_glyph` 二分探索を省く。
一方、`painted_extents`（`crates/sofel-color/src/lib.rs`）では、`COLRv0` 経路だけ取得済みの `BaseGlyph` レコードを用いて `painted_extents_with` から `paint_colr_v0_record` を直接呼び出し、`has_v1` 経路は既存の `painted_extents_known`（`paint_colr_only` 経由で `crates/sofel-color/src/paint.rs:182` の `scratch.colr_fits.get_or_insert` を通る）を維持する。

## 実装しないこと

- `sofel-color` の公開構造体（`Scratch`、`ColorTables`、`ColorIndex`）および公開関数シグネチャの変更。
- `crates/sofel-font` や `crates/sofel-outline` など、`sofel-color` 以外のクレートのアルゴリズムやキャッシュ変更。
- `unsafe` コードの導入、および新規外部クレート依存の追加。

## 型とデータ構造

`crates/sofel-color/src/lib.rs` の `Scratch` 自体はフィールド構成を変えず、クレート内部専用の借用ビューと輪郭箱アダプタを追加する。

```rust
// crates/sofel-color/src/lib.rs (pub(crate))
pub(crate) struct PaintScratch<'s> {
    pub(crate) v1: &'s mut v1::V1Stacks,
    pub(crate) colr_fits: &'s mut ColrFitsCache,
}

pub(crate) struct OutlinesBox<'o, 'data, 'loc, 'source, 's> {
    outlines: &'o Outlines<'data, 'loc, 'source>,
    has_varc: bool,
    outline: &'s mut sofel_outline::Scratch,
    glyph: &'s mut sofel_outline::font::GlyphScratch,
}
```

## 不変条件

- I1: 任意のフォント、`ColorTables`、`ColorIndex`、位置、倍率、字形番号、および再利用済み `Scratch` において、`ColorTables::scaled_glyph_extents` と `ColorIndex::scaled_glyph_extents` の返り値は変更前の実装と一致し、`ExtentsStacks`、`sofel_outline::Scratch`、および `GlyphScratch` の確保済み容量を減らさず保持する。
- I2: 任意のフォント、`ColorTables`、`ColorIndex`、`PaintOptions`、位置、および字形番号において、`paint`、`ColorTables::paint`、`ColorIndex::paint`、および `paint_recording_at` の返り値 `Painted` と発せられる描画命令列は変更前および HarfBuzz 15.1.0 の基準出力と一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空字形、単純 `glyf` 層、複合 `glyf` 層、`COLRv0` のみ、`COLRv1` と `COLRv0` 混在、`v1_fits` 不成立、および事前確保容量を持つ再利用 `Scratch` | 範囲結果が変更前と一致し、既存の `outline` と `glyph` と `extents` の容量を失わない | I1 |
| `COLRv1`、`COLRv0`（`layers <= 65535` および境界条件）、`SVG`、`CBDT`、`sbix`、および非カラー字形 | `Painted` と命令列が `ColorTables::paint`、`ColorIndex::paint`、および HarfBuzz 基準と一致する | I2 |

## 受けいれ条件

- A1: 追加テスト（`adr0434_i1_*`、`adr0434_i2_*`）を含む `sofel-color`、`sofel-glyph-render`、および `sofel-conformance --test harfbuzz_color` のテストが `CARGO_INCREMENTAL=0 cargo +1.99 test` で全件通過し、`sh scripts/ci/count-test-skips.sh` が `0` を返すこと。
- A2: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-color -p sofel-glyph-render --all-targets -- -D warnings`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `adr-guard` の 4 検査（`check-status`、`check-numbers`、`links`、`check-range`）がすべて通過すること。
- A3: fat LTO（`codegen-units=1`、`panic=abort`）構成で `sofel-bench --once --testdata target/testdata` が終了コード 0 で通過し、`color glyph extents|COLRv0|COLRv1` のペア計測で `test_glyphs-glyf_colr_1` と `TwemojiMozilla.subset` の `color glyph extents` が `wave4-1.tsv` と `wave4-2.tsv` 比で明確に改善し、対象項目に退行がないこと。

## テスト設計

- `adr0434_i1_extents_preserve_scratch_capacity`（`crates/sofel-color/src/lib.rs`）: `scratch.extents.reserve_for_test(64)` で事前確保した `ExtentsStacks` を持つ `Scratch` を最小フォント上の `painted_extents_with` へ渡し、返り値の一致と `transforms`、`clips`、および `groups` のポインタおよび確保容量が維持されることを確かめる。
- `adr0434_i1_colr_extents_parity_with_reused_scratch`（`crates/sofel-color/tests/color.rs`）: `COLRv0`、`COLRv1`（`ClipBox` ありとなし）、複合 `glyf` 層、および `v1_fits` 不成立ケース（切り詰め `PaintLinearGradient`）で、`ColorTables::scaled_glyph_extents` と `ColorIndex::scaled_glyph_extents` が連続呼び出しでも一致することを確かめる。
- `adr0434_i2_paint_colr_v0_v1_parity_across_reused_scratch`（`crates/sofel-color/tests/color.rs`）: `COLRv1` と `COLRv0` が混在するフォントについて `v1_valid = true` と切り詰め `PaintLinearGradient`（`v1_fits` 不成立）の両構成を用意し、`paint_recording`、`tables.paint_recording_at`、および `index.paint` の `Painted` と全描画命令が連続反復でも一致することを確かめる。

## トレードオフ

- `v1::paint` と `paint_colr` へ `Scratch` 全体の代わりに `&mut V1Stacks` や `PaintScratch<'_>` を渡すことで関数引数がわずかに増えるが、`painted_extents_known` におけるキロバイト級の構造体移動とゼロ初期化を完全に除去できる利得がはるかに上回る。
- `ExtentsPainter` の輪郭箱コールバックを汎用クロージャから `GlyphBox` トレイトと具象型 `OutlinesBox` にすることで、`painted_extents_with` が動的ディスパッチ（`dyn Sink`）を使わずに単相化できる。
- `ColorIndex::layers` は本 ADR で変更せず、`COLRv0 layers` の命令数も不変であるため、HarfBuzz 比の微小な差（`0.112x` と `0.146x` であり `0.50x` を十分下回る）はコード配置差と計測誤差の範囲にとどまる。

## 参考文献

- [ADR 0165: カラー描画の検証結果と作業領域を、呼び出し側が持つ値で再利用する](0165-reuse-color-rendering-work-area.md)
- [ADR 0401: 色つき字形の索引とビットマップの表を呼び出し側が持ち、COLRv1 の変動しない変形を先に計算する](0401-color-index-bitmap-tables-and-precomputed-colrv1-ops.md)
- [ADR 0430: 色つき字形と字形名の重複探索、不要輪郭ロード、および合成バッファ再確保を削減する](0430-reduce-color-and-glyph-name-lookup-overhead.md)
- `wave4-1.tsv`、`wave4-2.tsv`、`w5-extents-colr1.txt`（2026-12-31 `origin/main` `3e32773f` の fat LTO 計測記録およびプロファイル）
