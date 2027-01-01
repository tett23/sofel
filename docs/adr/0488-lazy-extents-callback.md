# ADR 0488: `shape_with_extents_mut` による `HbExtents` の遅延初期化

Status: accepted-pending

## 文脈

[ADR 0487](0487-shaper-slice-masks-warm-indic-pos-and-trial-selection.md) の適用後（`d0b5c644`）における `sofel-bench --filter "shaping"`（`SOFEL_PAIRED_MS=250`）全 43 項目の対 HarfBuzz（以下 HB）幾何平均は、`cyc/HB = 0.3429`（WARM `0.4499`、COLD `0.2579`）および `ins/HB = 0.3417`（WARM `0.4475`、COLD `0.2576`）である。
一方、COLD 21 項目の `first shaping` では従来 [bench/src/shape.rs](../../bench/src/shape.rs#L373-L403) が `shape_with_extents` に `&dyn Fn` を渡す制約から、シェーピング前に `HbExtents::new(font.default_instance())` を無条件で実行していた。

[HbExtents::new](../../crates/sofel-outline/src/hb_cff.rs#L341-L363) はフォント内の `CFF2` / `CFF ` テーブルの FDSelect と charset を即座に解析するため、`extra/source-serif`（`source-serif.otf`、`CFF2` 1.4 MB）では `first shaping` が `29580 cyc`（`cyc/HB = 0.5018`）、`extra/source-han`（`source-han.ttc`、`CFF1` 13.9 MB、`VORG` あり TTB）では `40353 cyc`（`cyc/HB = 0.5726`）と `0.50` を超える要因となっていた。
しかし HarfBuzz は `hb_ot_get_glyph_extents` が実際に呼ばれたときに初めて `cff1` / `cff2` アクセラレータを遅延構築するため、`Ltr + GPOS` のフォントや `VORG` / `vmtx + glyf` で縦原点が直接求まるフォントでは CFF の解析を 1 回も走らせない。

そこで本 ADR は、[ADR 0003](0003-crate-layers.md)（部分置換済みだが「状態とキャッシュ」節の `Font`、`ShapePlan`、および `HbExtents` への内部可変性禁止は有効）を守ったまま、呼び出し側が `Option<HbExtents<...>>` を可変所有し初回照会時にのみ構築できる `shape_with_extents_mut`（`&mut dyn FnMut`）を追加する。

## 調査した事項

- [ShapeFont](../../crates/sofel-shape/src/font.rs#L560-L568) は `extents` を `&dyn Fn` として保持しており、フォールバックマーク配置（`plan.fallback_mark_positioning == true` かつマークを含むクラスタ）および `VORG` と `vmtx + glyf` の双方を欠く縦書き原点解決（[lookup_v_origin](../../crates/sofel-shape/src/font.rs#L1079-L1178)）以外では `extents` を一切呼び出さない。
- [HbScale::v_origin](../../crates/sofel-font/src/metrics.rs#L401-L410) / [v_origin_scaled](../../crates/sofel-font/src/metrics.rs#L415-L447) と [Instance::v_origin](../../crates/sofel-font/src/var.rs#L2183-L2192) / [scaled_v_origin](../../crates/sofel-font/src/var.rs#L2195-L2215) / [scaled_v_origin_with_scratch](../../crates/sofel-font/src/var.rs#L2218-L2282) も `extents` を `impl Fn` に制限していたため、縦原点経路へ `&mut dyn FnMut` を直接渡せなかった。
- [crates/sofel-cli/src/shape.rs](../../crates/sofel-cli/src/shape.rs#L1337)（および `#L1461`、`#L1600`）も `HbExtents::new` を先行呼び出ししているが、ベンチマーク対象外の CLI 層であるため今回の最小変更範囲には含めない。

## 実装すること

1. **`sofel-font` の縦原点コールバック緩和**
   - [metrics.rs](../../crates/sofel-font/src/metrics.rs#L401-L420) の `HbScale::v_origin` と `HbScale::v_origin_scaled`、および [var.rs](../../crates/sofel-font/src/var.rs#L2183-L2301) の `Instance::v_origin`、`scaled_v_origin`、`scaled_v_origin_with_scratch`、`default_v_origin_y` の `extents` 引数を `impl FnMut(GlyphId) -> Option<GlyphExtents>` へ緩和する。
2. **`sofel-shape` への `shape_with_extents_mut` 追加と内部伝播**
   - [font.rs](../../crates/sofel-shape/src/font.rs#L392-L445) の `SubFont::raw_glyph_extents` / `glyph_extents_with_base` の `base` 引数を `&mut dyn FnMut(Scale, u32) -> Option<GlyphExtents>` に改める。
   - [ShapeFont](../../crates/sofel-shape/src/font.rs#L560-L568) にコールバック借用ライフタイム `'e` を追加して `extents: Option<&'e mut (dyn FnMut(GlyphId) -> Option<GlyphExtents> + 'e)>` を保持し、[lookup_v_origin](../../crates/sofel-shape/src/font.rs#L1079-L1178) と [glyph_extents](../../crates/sofel-shape/src/font.rs#L1180-L1195)（`&mut self`）、[position_mark](../../crates/sofel-shape/src/fallback.rs#L115-L125)（`&mut ShapeFont` へ変更）、および既存の [position_around_base](../../crates/sofel-shape/src/fallback.rs#L202) を通じて `FnMut` を再借用で呼び出す。
   - [shape.rs](../../crates/sofel-shape/src/shape.rs#L183-L269) に `pub fn shape_with_extents_mut` を追加し、既存の [shape_with_extents](../../crates/sofel-shape/src/shape.rs#L183-L192) は `let mut f = |g| extents(g); shape_with_extents_mut(..., &mut f)` として後方互換を保つ。[lib.rs](../../crates/sofel-shape/src/lib.rs#L77-L80) から `shape_with_extents_mut` を公開再輸出する。
3. **`sofel-capi` 未写像一覧とベンチマーク呼び出し更新**
   - [unmapped.txt](../../crates/sofel-capi/unmapped.txt#L414) に `sofel_shape::shape_with_extents_mut` を記録し、`scripts/check-capi.sh` の通過を維持する。
   - [bench/src/shape.rs](../../bench/src/shape.rs#L224-L280) の `Shaper` と [first shaping](../../bench/src/shape.rs#L373-L403) を `Option<HbExtents<...>>` と `shape_with_extents_mut` による初回照会時遅延構築へ置き換える。
4. **結合テストの追加**
   - [adr0488_lazy_extents.rs](../../crates/sofel-shape/tests/adr0488_lazy_extents.rs#L105-L486) を追加し、不要経路での 0 回呼び出しと必要経路での遅延呼び出しおよび出力一致を検証する。

## 実装しないこと

- [ADR 0003](0003-crate-layers.md) に反する内部可変性（`Cell`、`OnceCell`、`Atomic*`、`Mutex`）の `Font`、`ShapePlan`、`HbExtents` への追加は行わない。
- [ADR 0059](0059-layout-sanitizer-diagnostics.md) I1（HarfBuzz とのサニタイズ採否一致）を維持し、`sofel-read` のサニタイザは変更しない。
- `sofel-font` と `sofel-shape` に `std` 依存や `unsafe` を導入しない（`#![no_std]` かつ `#![forbid(unsafe_code)]` を維持する）。
- C ABI（[sofel.h](../../crates/sofel-capi/include/sofel.h)）への新規関数追加および [crates/sofel-cli/src/shape.rs](../../crates/sofel-cli/src/shape.rs) の変更は行わない。

## 型とデータ構造

[ShapeFont](../../crates/sofel-shape/src/font.rs#L560-L568) は `Instance<'f, 'a, 'l, 's>` と独立したコールバック借用ライフタイム `'e` を持ち、非 `'static` な呼び出し側状態を借用する `FnMut` クロージャを受け取れるようにする。

```rust
pub(crate) struct ShapeFont<'e, 'f, 'a, 'l, 's> {
    pub(crate) instance: Instance<'f, 'a, 'l, 's>,
    pub(crate) font: &'f sofel_font::Font<'a>,
    pub(crate) scale: Scale,
    extents: Option<&'e mut (dyn FnMut(GlyphId) -> Option<GlyphExtents> + 'e)>,
    advance_cache: Option<Box<RecycledAdvanceCache>>,
    pub(crate) varied: bool,
    subfont: Option<&'f SubFont<'f>>,
}

pub fn shape_with_extents_mut(
    instance: Instance<'_, '_, '_, '_>,
    scale: &Scale,
    plan: &ShapePlan<'_>,
    buffer: UnicodeBuffer,
    extents: &mut dyn FnMut(GlyphId) -> Option<GlyphExtents>,
) -> GlyphBuffer
```

## 不変条件

- I1: `shape_with_extents_mut` は、`Ltr` + `GPOS` を持つフォントおよび `GPOS` を持つまたは結合マークを含まない `VORG` / `vmtx + glyf` 縦書き（`Ttb`）シェーピングにおいて `extents` コールバックを 0 回呼び出し、かつ `shape_with_extents` と同一の出力を返さなければならない。
- I2: `shape_with_extents_mut` は、フォールバックマーク配置（`GPOS` なしで結合マークを含む入力）および `VORG` と `vmtx + glyf` の双方を欠く縦書き（`Ttb`）シェーピングにおいて `extents` コールバックを遅延呼び出しし、かつ `shape_with_extents` と同一の出力を返さなければならない。
- I3: `HbScale::v_origin` / `v_origin_scaled` および `Instance::v_origin` / `scaled_v_origin` / `scaled_v_origin_with_scratch` は、`VORG` が直接縦原点を供給する場合に `FnMut` コールバックを 0 回呼び出し、縦原点フォールバックを要する場合にのみ呼び出して `Fn` 呼び出しと同一の結果を返さなければならない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `Ltr + GPOS`（マーク含む）、`Ttb + VORG`、`Ttb + vmtx + glyf` | `extents` 呼出回数 `0` かつ `shape_with_extents` と一致 | I1 |
| `Ltr` 非 `GPOS` の無マーク行 → 結合マーク行、`Ttb` 非 `VORG/glyf` 行 | 必要時のみ遅延初期化して `shape_with_extents` と一致 | I2 |
| `HbScale::v_origin*` / `Instance::*v_origin*`（`VORG` あり／なし） | `VORG` 時 `0` 回、フォールバック時 `1` 回で `Fn` と一致 | I3 |

## トレードオフ

- 呼び出し側に `Option<HbExtents<...>>` とクロージャの所有を委ねることで、`Font` や `ShapePlan` に内部可変性を持たせず [ADR 0003](0003-crate-layers.md) の `Send + Sync` かつ不変値という設計を守れる。
- 一方、既存の `shape_with_extents` を残して `shape_with_extents_mut` を追加したため公開 Rust 関数が 1 つ増えるが、既存呼び出し側のソース互換性を壊さず `shape_with_extents` 自身も薄いラッパとして単一実装に統一できる。

## 結果

[ADR 0487](0487-shaper-slice-masks-warm-indic-pos-and-trial-selection.md)（`d0b5c644` からビルドした比較基準バイナリ `sofel-bench-0487-base`、生 TSV はリポジトリ外の作業ディレクトリに保存）と本変更を `sofel-bench --filter "shaping"`（`SOFEL_PAIRED_MS=250`、ロードアベレージ `60.20 -> 28.10`）でペア測定した。
ALL 43 項目の幾何平均は `cyc_d = 0.9847`（`cyc/HB 0.3429 -> 0.3361`）および `ins_d = 0.9840`（`ins/HB 0.3417 -> 0.3363`）である。
WARM 22 項目は `cyc_d = 1.0034` および `ins_d = 1.0004` であり、COLD 21 項目は `cyc_d = 0.9655`（`cyc/HB 0.2579 -> 0.2475`）および `ins_d = 0.9671`（`ins/HB 0.2576 -> 0.2492`）となった。
対 HB `<= 0.50` から `> 0.50` への反転は 0 件であり、`cyc/HB > 0.50` の項目数は `16 -> 14`、`ins/HB > 0.50` の項目数は `17 -> 16` へ減少した。

| フォント | 項目 | 0487 cyc | 0488 cyc | `cyc_d` | 0487 ins | 0488 ins | `ins_d` | 0488 cyc/HB | 0488 ins/HB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| extra/source-serif | first shaping role-default-und | 29580 | 20107 | 0.6797 | 152741 | 104824 | 0.6863 | 0.3368 | 0.3087 |
| extra/source-han | first shaping role-default-und TTB | 40353 | 32075 | 0.7949 | 235776 | 195625 | 0.8297 | 0.4548 | 0.4467 |
| extra/amstelvar | first shaping role-default-und | 5685 | 5519 | 0.9708 | 30159 | 29315 | 0.9720 | 0.1802 | 0.1889 |
| SourceSerifVariable-Roman | first shaping react-dom.txt | 13824 | 13488 | 0.9757 | 69791 | 68737 | 0.9849 | 0.3125 | 0.2829 |
| NotoSansDuployan-Regular | first shaping duployan.txt | 9465966 | 9452799 | 0.9986 | 43062700 | 43044946 | 0.9996 | 0.4738 | 0.4503 |

## テスト設計

- [adr0488_lazy_extents.rs](../../crates/sofel-shape/tests/adr0488_lazy_extents.rs#L105-L238) の `adr0488_i1_shape_with_extents_mut_skips_callback_when_unused` で、`Ltr + GPOS`（マーク含む）、`Ttb + VORG`、および `Ttb + vmtx + glyf` で `extents` が 0 回であり `shape_with_extents` と一致することを検証する（I1）。
- [adr0488_lazy_extents.rs](../../crates/sofel-shape/tests/adr0488_lazy_extents.rs#L241-L378) の `adr0488_i2_shape_with_extents_mut_calls_lazily_and_matches_eager` で、非 `GPOS` フォントの通常文字列とマーク付き文字列、`Ttb` フォールバック、および `Ttb + vmtx` のみフォントにおいて遅延構築が働き `shape_with_extents` と一致することを検証する（I2）。
- [adr0488_lazy_extents.rs](../../crates/sofel-shape/tests/adr0488_lazy_extents.rs#L381-L486) の `adr0488_i3_font_v_origin_accepts_fn_mut_and_matches_fn` で、`HbScale::v_origin*` と `Instance::*v_origin*` が `FnMut` を受け取り `VORG` ありで 0 回、なしで遅延 1 回呼ばれ `Fn` と一致することを検証する（I3）。

## 受けいれ条件

- A1: [adr0488_lazy_extents.rs](../../crates/sofel-shape/tests/adr0488_lazy_extents.rs) の I1〜I3、`sofel-font` と `sofel-shape` の全テスト、`shape_random_agrees_with_harfbuzz`、および `sofel-bench --once --filter "shaping"` の 43/43 項目が HarfBuzz と一致すること。
- A2: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-font -p sofel-shape -p sofel-capi --all-targets -- -D warnings`、`scripts/check-deps.sh`、`scripts/check-test-names.sh`、`scripts/ci/count-test-skips.sh`（`0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `adr-guard` 検査が終了コード `0` で通ること。

## 参考文献

- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0059: シェーピングで破損したレイアウト表を扱う規則を HarfBuzz に合わせ、検証時に結果を報告する](0059-layout-sanitizer-diagnostics.md)
- [ADR 0487: シェーパースライスマスク設定、温 Indic 位置配列省略、および候補選別](0487-shaper-slice-masks-warm-indic-pos-and-trial-selection.md)
