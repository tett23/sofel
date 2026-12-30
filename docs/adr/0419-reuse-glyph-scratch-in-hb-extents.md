# ADR 0419: HbExtents の問い合わせで呼び出し側の GlyphScratch を使い回す

Status: accepted-pending

## 文脈

`sofel_outline::HbExtents` は、[ADR 0021](0021-cff-outlines.md) が定めた HarfBuzz 互換のグリフの箱（`glyf`、次に `CFF2`、次に `CFF`）を返す公開型である。
しかし、現在の `HbExtents::glyph_extents` と `HbExtents::scaled_glyph_extents` は作業領域の引数を持たない。
そのため、非既定位置の可変 `glyf` フォントで連続してグリフの箱を求めると、グリフごとに `GlyphScratch::default()` の作業領域と領域スカラーキャッシュが確保されて破棄される。

実際、Wave 1 の統合計測（`origin/main` `866e33f5`、fat LTO、`SOFEL_PAIRED_MS=250`）では、`SourceSerifVariable-Roman: box wght=500` の HB 比が 1.49x、`box wght=500` 全体の HB 比平均が 0.79（3 項目のうち目標 0.50 以下は 1 項目）に留まったと指示者から報告されている。
一方、先行する試行枝 `poc/hb-ft-2x` の `bench/src/variation.rs` は `HbExtents::glyph_extents_with_scratch` へ呼び出し側の `GlyphScratch` を渡し続けており、[2026-12-30 の計測の記録](../audits/2026-12-30-hb-ft-2x-trials.md) では `box` の HB 比平均が 0.48（3 項目のうち 2 項目が 0.50 以下、`SourceSerifVariable-Roman` が 0.64）であった。
`origin/main` には `sofel_font::var::Instance::glyf_extents_with_scratch` が既に存在するものの、`sofel_outline::HbExtents` から作業領域を受け取る公開入口がまだ露出していない。

そこで、この ADR は `HbExtents` に `GlyphScratch` を借りて箱を求める公開 API を追加することを決める。

## 調査した事項

`origin/main`（`866e33f5`）と試行枝 `poc/hb-ft-2x` のソースおよび既存の記録を照合して、次の事実を確かめた。

1. `crates/sofel-outline/src/hb_cff.rs`（403 から 440 行目）では、`HbExtents::glyph_extents` が `HbExtents::scaled_glyph_extents` を呼び、`scaled_glyph_extents` が内部関数 `scaled_glyph_extents_with` を経由して `instance.glyf_extents(glyph)` を呼んでいる。
2. `crates/sofel-font/src/var.rs`（2127 から 2144 行目）では、`Instance::glyf_extents` が `self.location.hb_nonzero` のときに毎回 `GlyphScratch::default()` を作って `Instance::glyf_extents_with_scratch` へ委譲し、既定位置や非ゼロ成分なしの位置では `scratch` を使わずに `HbScale::unscaled(self.font).glyf_extents(self.font, glyph)` を返している。
3. `crates/sofel-font/src/hb_glyf.rs`（26 から 133 行目）、`crates/sofel-font/src/glyf_points.rs`（30 から 49 行目）、および `crates/sofel-font/src/var/gvar.rs`（706 から 766 行目、1064 から 1174 行目）では、`control_box` が開始時に `scratch.outline`、`scratch.components`、`scratch.positions` を空にし、`outline_at` が `None` で返るときも `scratch.stack` を必ず pop し、`GlyfPoints::read` と `hb_tuples` が作業領域の配列を再初期化または上書きする。
4. `crates/sofel-font/src/var/gvar.rs`（734 から 766 行目）と `crates/sofel-font/src/var.rs`（3180 から 3213 行目）では、`with_gvar_hb` が準備済みの `Location` なら `location.gvar_hb` を使い、未準備の `Location` なら `scratch.cache.gvar` を `ScratchKey::update_if_miss`（ファイルポインタ、ファイル長、フェイス番号、表ポインタ、表長、座標指定フラグ、正規化座標の一致判定）で更新する。
5. `poc/hb-ft-2x` の `crates/sofel-outline/src/hb_cff.rs`（409 から 440 行目）は `HbExtents::glyph_extents_with_scratch` を追加して共通の CFF2 と CFF へのフォールバックを `extents_or_cff` へ括り出しており、同枝の `bench/src/variation.rs`（88 から 99 行目）はループ外で作った `GlyphScratch` を `boxes.glyph_extents_with_scratch(glyph, &mut scratch)` へ渡している。
6. `docs/audits/2026-12-30-hb-ft-2x-trials.md`（60 行目と 76 行目）は、`poc/hb-ft-2x`（`b49581cc`）で `box wght=500` が作業領域を使い回し、HB 比で 3 項目中 2 項目が 0.50 以下、幾何平均 0.48、最大 0.64 になったことを記録している。
7. `scripts/check-capi.sh` はライブラリクレートのすべての公開関数について、`crates/sofel-capi/include/sofel.h` の `Rust:` 行または `crates/sofel-capi/unmapped.txt` の除外理由を求める。

Wave 1 統合計測の数値（`origin/main` `866e33f5` で `SourceSerifVariable-Roman: box wght=500` が HB 比 1.49x、全体平均 0.79）は作業依頼時に提示された測定値であり、`docs/audits/` にはまだ記録されていない。

## 実装すること

1. `crates/sofel-outline/src/hb_cff.rs` の `HbExtents` に、呼び出し側から `&mut sofel_font::GlyphScratch` を受け取る公開メソッド `glyph_extents_with_scratch` と `scaled_glyph_extents_with_scratch` を追加する。
2. 既存の `Instance::glyf_extents_with_scratch` を再利用し、`glyf` 以降の `PlainCff`、`CFF2`、`CFF` フォールバックおよび `HbScale::scale_glyph_extents` 適用を非公開補助メソッド `extents_or_cff` で共通化する。
3. `crates/sofel-capi/unmapped.txt` に `sofel_outline::HbExtents::glyph_extents_with_scratch` と `sofel_outline::HbExtents::scaled_glyph_extents_with_scratch` を登録し、Rust 側の作業領域再利用変種であって C ABI には既存の `sofel_font_glyph_extents` と `sofel_scale_glyph_extents_of` を使う旨を記す。
4. `bench/src/variation.rs` の `box wght=500` 計測項目でループ外に `sofel_font::GlyphScratch::default()` を置き、`boxes.glyph_extents_with_scratch(glyph, &mut scratch)` を呼ぶように更新する。
5. `docs/specifications/rendering.md` の `HbExtents` の記述へ `glyph_extents_with_scratch` と `scaled_glyph_extents_with_scratch` を追記する。
6. 不変条件 I1 から I4 を確かめる統合テストと、温めた状態でのヒープ確保 0 回を確かめる独立統合テストを追加する。

## 実装しないこと

- 既存の `HbExtents::glyph_extents`、`HbExtents::scaled_glyph_extents`、`Outlines::glyph_extents` の公開署名と振る舞いを変えること。
- C ABI（`crates/sofel-capi`）へ `GlyphScratch` を公開する新しい関数やハンドルを追加すること。
- `sofel_outline::Outlines` に `glyph_extents_with_scratch` を追加すること（`Outlines` の API 拡張は別課題とする）。
- `bench/src/shape.rs` など `variation.rs` 以外のベンチマーク項目や `crates/sofel-cli` の呼び出し側を書き換えること。
- 同じメモリ番地へ別フォントのバイト列を上書き再利用したときの `GlyphScratch` 内部キャッシュ保護を変えること（その用途は [ADR 0253](0253-fast-color-ops-cache-and-raster-mask.md) の `GlyphScratch::clear` が担う）。

## 型とデータ構造

既存の公開型 `sofel_font::GlyphScratch`、`sofel_font::read::GlyphId`、`sofel_font::GlyphExtents`、`sofel_font::HbScale` は変更せず、`HbExtents` に次の公開メソッドを追加する。

```rust
impl<'data, 'loc, 'source> HbExtents<'data, 'loc, 'source> {
    pub fn glyph_extents_with_scratch(
        &self,
        glyph: GlyphId,
        scratch: &mut GlyphScratch,
    ) -> Option<GlyphExtents>;

    pub fn scaled_glyph_extents_with_scratch(
        &self,
        glyph: GlyphId,
        scale: &HbScale,
        scratch: &mut GlyphScratch,
    ) -> Option<GlyphExtents>;
}
```

`glyph_extents_with_scratch` は `HbScale::unscaled(&self.font)` を渡して `scaled_glyph_extents_with_scratch` へ委譲する。
`scaled_glyph_extents_with_scratch` は `self.font.instance(self.location).glyf_extents_with_scratch(glyph, scratch)` を呼び、その結果を既存の `scaled_glyph_extents_with` と共通の `extents_or_cff` へ渡す。

## 不変条件

- I1: 任意のフォント、位置（既定位置、未準備の `Location`、準備済みの `Location`）、倍率、グリフ ID、および直前までに任意のグリフや位置、または別の生きたフォントで使われた `GlyphScratch` に対して、`HbExtents::glyph_extents_with_scratch` は `HbExtents::glyph_extents` と、`HbExtents::scaled_glyph_extents_with_scratch` は `HbExtents::scaled_glyph_extents` と全ビット一致する `Option<GlyphExtents>` を返す。
- I2: 任意のフォント、位置、グリフ ID で、`HbExtents::glyph_extents_with_scratch` は `HbExtents::scaled_glyph_extents_with_scratch(glyph, &HbScale::unscaled(self.font()), scratch)` と一致し、`glyf` が無いまたは `None` のときは既存の順（`PlainCff`、`CFF2`、`CFF`）で箱または `None` を返す。
- I3: 可変 `glyf`（`gvar`）フォントの単一 `Location`（準備済みまたは未準備のどちらでも）において、全グリフを 1 回走査して `GlyphScratch` を温めた後は、同一 `HbExtents` と同一 `GlyphScratch` を用いた `glyph_extents_with_scratch` および `scaled_glyph_extents_with_scratch` の繰り返し呼び出しでヒープ確保（`alloc`、`alloc_zeroed`、`realloc`）が 0 回である。
- I4: 失敗するグリフ（範囲外のグリフ ID、壊れた `glyf` または `gvar`、深さや予算の上限超過）に対して `None` を返した直後でも、同じ `GlyphScratch` を次の有効なグリフまたは別のフォントへ渡したとき、`I1` が成り立つ。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空のグリフ（輪郭数 0）、単純グリフ、複合グリフ（`USE_MY_METRICS` と `SCALED_COMPONENT_OFFSET` を含む） | `glyph_extents` および `scaled_glyph_extents` と一致する | I1, I2 |
| 既定位置、`hb_nonzero` な未準備 `Location`、準備済み `Location` | いずれも一致し、同一位置で温めた後の繰り返しは確保 0 回である | I1, I3 |
| 拡大縮小あり（16px、48px、非正方形の `HbScale::for_font`）と `HbScale::unscaled` | `scaled_glyph_extents` と一致し、後者は `glyph_extents_with_scratch` と一致する | I1, I2 |
| `CFF2`（可変位置を含む）および `CFF` フォント、範囲外の `GlyphId` | `glyf` 無しまたは `None` の後に `CFF2` か `CFF` または `None` を返す | I1, I2 |
| 切り詰めた `glyf` や循環複合グリフで `None` になった直後に有効なグリフを同じ `GlyphScratch` で呼ぶ | 前者で `None` を返し、後者で新しい `GlyphScratch` と同じ箱を返す | I1, I4 |
| ある可変 `glyf` フォントで使った `GlyphScratch` を別の `Location` や別の可変 `glyf` フォントへそのまま使い回す | 新しい `GlyphScratch` と同じ箱を返す | I1 |

## 受けいれ条件

- A1: 「テスト設計」の試験と `sofel-outline` の既存の試験がすべて通り、`scripts/ci/count-test-skips.sh` の出力が `0` である。
- A2: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-outline -p sofel-font --all-targets -- -D warnings`、および `cargo +1.99 check -p sofel-outline --target wasm32-unknown-unknown` が通る。
- A3: `RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` と `sh scripts/check-deps.sh` が通る。
- A4: LTO ビルド（fat LTO、`codegen-units=1`）と相手との交互計測（`SOFEL_PAIRED_MS=250`）で `bench/src/variation.rs` の `box wght=500` を測り、`origin/main` の `SourceSerifVariable-Roman` 1.49x から改善することを記録する（C ライブラリと実フォントを使う計測環境で検証するため、実装コミット時は `accepted-pending` とする）。

## テスト設計

- I1, I2, I4: `crates/sofel-outline/tests/hb_extents.rs` に `adr0419_i1_i2_with_scratch_matches_glyph_extents_and_scaled` と `adr0419_i1_i4_scratch_reuse_across_errors_locations_and_fonts` を追加する。空グリフ、単純グリフ、複合グリフ（`USE_MY_METRICS` と `SCALED_COMPONENT_OFFSET`）、可変 `gvar`（既定位置、未準備 `Location`、準備済み `Location`）、可変 `CFF2`、`CFF`、拡大縮小の有無、範囲外 `GlyphId`、壊れた `glyf` と循環複合グリフ（`None` 後）で `glyph_extents` および `scaled_glyph_extents` との全ビット一致、ならびに同一 `GlyphScratch` 使い回しでの一致を確かめる。
- I3: [ADR 0185](0185-unsafe-counting-allocators-in-tests.md) に従う独立した計数アロケータ統合テスト `crates/sofel-outline/tests/adr0419_allocation.rs` を追加し、`adr0419_i3_warm_hb_extents_with_scratch_allocates_zero` を置く。単純グリフと複合グリフを含む可変 `glyf`（`gvar`）フォントで、準備済み `Location` と未準備 `Location` のそれぞれについて、全グリフを 1 回温めた後の `glyph_extents_with_scratch` と `scaled_glyph_extents_with_scratch` のループでヒープ確保（回数とバイト数）が `0` であることを確かめる。

## トレードオフ

呼び出し側が `GlyphScratch` を明示的に持って渡す必要がある。
しかし、`HbExtents` の内部に `RefCell` やミューテックスで作業領域を隠すと `Sync` や借用規約が複雑になり、既存のスレッド共有パターンや [ADR 0027](0027-variable-fonts.md) および [ADR 0405](0405-decode-glyf-and-gvar-in-batches.md) の「作業領域は呼び出し側が持つ」方針から外れる。
`HbExtents` が `&self` のまま呼び出し側から `&mut GlyphScratch` を借りる形なら、既存の `HbExtents::glyph_extents(&self, ...)` や `Instance::glyf_extents_with_scratch` と一貫し、スレッドごとに異なる `GlyphScratch` を持ち回れる。

同じメモリ番地に別のフォントのバイト列を上書きしてから同じ `GlyphScratch` を使い回す場合は、呼び出し側が `GlyphScratch::clear` を呼ぶ責任が残る（[ADR 0253](0253-fast-color-ops-cache-and-raster-mask.md)）。
通常の異なる生存中フォントや位置の切り替えでは `ScratchKey::update_if_miss` が切り替えるため、誤キャッシュは起きない。

## 参考文献

- [ADR 0021](0021-cff-outlines.md)
- [ADR 0027](0027-variable-fonts.md)
- [ADR 0185](0185-unsafe-counting-allocators-in-tests.md)
- [ADR 0248](0248-defer-variation-store-and-gvar-scalars-in-location.md)
- [ADR 0253](0253-fast-color-ops-cache-and-raster-mask.md)
- [ADR 0405](0405-decode-glyf-and-gvar-in-batches.md)
- [ADR 0406](0406-short-interpreter-for-plain-cff-charstrings.md)
- [2026-12-30 の計測の記録](../audits/2026-12-30-hb-ft-2x-trials.md)
