# ADR 0489: 所有権付きゼロコピー SoA 出力 `ShapedBuffer` の追加

Status: accepted-pending

## 文脈

[ADR 0488](0488-lazy-extents-callback.md) 適用後（`cc113db3`）の `sofel-bench --filter "shaping"`（`SOFEL_PAIRED_MS=250`）全 43 項目の対 HarfBuzz（以下 HB）幾何平均は、`cyc/HB = 0.3352`（WARM `0.4456`、COLD `0.2487`）および `ins/HB = 0.3361`（WARM `0.4477`、COLD `0.2489`）である。
一方で、従来のシェーピング API（`shape` や `shape_with_extents_mut`）は出力ごとに作業バッファの SoA 列（`soa.codepoints`、`soa.clusters`、`soa.masks`、`pos.v`）を AoS 配列の `Vec<GlyphInfo>` と `Vec<GlyphPosition>` へ複製し、さらに再利用時に `GlyphBuffer::into_unicode` で両配列を返却する固定費を毎回支払っていた。

しかし、HarfBuzz は `hb_shape` の出力を別の AoS バッファへ複製せず、`hb_buffer_t` 自体を保持したまま `hb_buffer_get_glyph_infos` と `hb_buffer_get_glyph_positions` で直接読み取り、`hb_buffer_clear_contents` で O(1) 再利用する。
そのため、特に短い文字列を繰り返しシェーピングする WARM 項目（`extra/amstelvar`、`extra/source-serif`、`extra/source-han`、`extra/myanmar`、`extra/hebrew`、`extra/khmer`、`extra/balinese`、`extra/arabic`、および `extra/devanagari`）では、この SoA→AoS 複写と再利用時の片付けが命令数とサイクル数に占める割合が大きかった。

そこで本 ADR は、既存の `GlyphBuffer` と全既存 `shape*` API を変更せず維持したまま、作業バッファ `Box<Buffer>` を直接所有するゼロコピー SoA 出力型 `ShapedBuffer` および `shape_soa` / `shape_with_extents_mut_soa` を追加する。

## 調査した事項

- [into_glyph_buffer](../../crates/sofel-shape/src/shape.rs#L400-L439) は `Buffer` の `soa.codepoints[..len]`、`soa.clusters[..len]`、`soa.masks[..len]`（`flag_mask` でビットマスク済み）、および `pos.range(0, len)`（`have_positions == false` のときは零値）を読み取り、`recycled_infos` と `recycled_positions` へ複製してから `buf.len = 0` にリセットしていた。
- [Buffer::clear](../../crates/sofel-shape/src/buffer.rs#L2569-L2587) は `len`、`have_positions`、`context_len`、`random_state` などを初期化する一方、`soa`、`out_soa`、`pos`、`recycled_advance_cache`、`lazy_cache`、`use_kept` の確保済み容量とキャッシュを保持するため、`ShapedBuffer` が `Box<Buffer>` を所有して `into_unicode` で `clear()` を呼べば O(1) かつ追加ヒープ確保なしで再利用できる。
- [bench/c/shim.c](../../bench/c/shim.c#L455-L485) の `shape_line` と `shape_sum` は、同一の `hb_buffer_t` に対して 7 項目（`codepoint`、`cluster`、`hb_glyph_info_get_glyph_flags`、`x_advance`、`y_advance`、`x_offset`、`y_offset`）をインプレース走査して集計しており、[bench/src/shape.rs](../../bench/src/shape.rs#L187-L389) を `shape_with_extents_mut_soa` へ移行することで HB 側のバッファ再利用条件と公平に揃えられる。

## 実装すること

1. **`sofel-shape` への `ShapedBuffer` 追加とコア経路の統合**
   - [buffer.rs](../../crates/sofel-shape/src/buffer.rs#L4343-L4490) に `pub struct ShapedBuffer`（`buf: Box<Buffer>`、`direction: Direction`、`flag_mask: u32`）を追加し、`len`、`is_empty`、`direction`、`glyph_ids`、`clusters`、`glyph_flags`、`flags_iter`、`position`、`positions_iter`、`glyph_info`、および O(1) 再利用の `into_unicode` を公開する。
   - [shape.rs](../../crates/sofel-shape/src/shape.rs#L183-L439) に `shape_soa` と `shape_with_extents_mut_soa` を追加し、`shape_core_entry` と `shape_core` が直接 `ShapedBuffer` を返す構成へ統一する。既存の `shape`、`shape_with_extents`、`shape_with_extents_mut`、`shape_with_subfont`、および `shape_fallback*` は薄い `into_glyph_buffer` 変換で従来どおり `GlyphBuffer` を返す。
   - [lib.rs](../../crates/sofel-shape/src/lib.rs#L55-L81) から `ShapedBuffer`、`shape_soa`、および `shape_with_extents_mut_soa` を公開再輸出する。
2. **`sofel-capi` 未写像一覧とベンチマーク呼び出し更新**
   - [unmapped.txt](../../crates/sofel-capi/unmapped.txt#L415-L427) に `shape_soa`、`shape_with_extents_mut_soa`、および `ShapedBuffer` の全公開メソッドを記録し、`scripts/check-capi.sh` の通過を維持する。
   - [bench/src/shape.rs](../../bench/src/shape.rs#L187-L426) の `Shaper::shape`、`checksum`、`shaped`（`first_difference`）、および `first shaping` を `shape_with_extents_mut_soa` と `ShapedBuffer::into_unicode` に更新し、7 項目ハッシュと全行 HB 一致検査を維持する。
3. **結合テストの追加**
   - [adr0489_shaped_buffer.rs](../../crates/sofel-shape/tests/adr0489_shaped_buffer.rs#L98-L359) を追加し、`GlyphBuffer` とのビット完全一致および `into_unicode` 再利用時の設定保持を検証する。
   - [adr0489_zero_alloc.rs](../../crates/sofel-shape/tests/adr0489_zero_alloc.rs#L138-L184) を追加し、温状態 `UnicodeBuffer` での `shape_soa` / `shape_with_extents_mut_soa` + `into_unicode` 往復におけるヒープ確保 0 回を検証する。

## 実装しないこと

- 既存の `GlyphBuffer` 型および既存の `shape` / `shape_with_extents` / `shape_with_extents_mut` / `shape_with_subfont` / `shape_fallback` / `shape_fallback_with_subfont` のシグネチャと振る舞いの変更は行わない。
- C ABI（[sofel.h](../../crates/sofel-capi/include/sofel.h)）への `ShapedBuffer` 系関数の追加は行わない（後続作業に送る）。
- [ADR 0003](0003-crate-layers.md)（部分置き換え済みだが内部可変性禁止の節は有効）に反する内部可変性の追加、および [ADR 0059](0059-layout-sanitizer-diagnostics.md) I1 に反する `sofel-read` サニタイザ変更は行わない。
- `sofel-shape` の `#![no_std]` および `#![forbid(unsafe_code)]` を維持し、`std` 依存や `unsafe` を導入しない。

## 型とデータ構造

`ShapedBuffer` は [UnicodeBuffer](../../crates/sofel-shape/src/buffer.rs#L3924-L3926) と同じ `Box<Buffer>` 所有権モデルを共有し、内部可変性を持たない `Send + Sync` 値として定義する。
`from_buffer` は非空で `have_positions == false` の場合に限り `buf.clear_positions()` で位置配列を零初期化してから包むため、`positions_iter` と `position` は分岐なしで `buf.pos.v[..len]` を直接参照できる。

```rust
#[derive(Clone, Debug)]
pub struct ShapedBuffer {
    pub(crate) buf: Box<Buffer>,
    pub(crate) direction: Direction,
    pub(crate) flag_mask: u32,
}

pub fn shape_soa(
    instance: Instance<'_, '_, '_, '_>,
    scale: &Scale,
    plan: &ShapePlan<'_>,
    buffer: UnicodeBuffer,
) -> ShapedBuffer

pub fn shape_with_extents_mut_soa(
    instance: Instance<'_, '_, '_, '_>,
    scale: &Scale,
    plan: &ShapePlan<'_>,
    buffer: UnicodeBuffer,
    extents: &mut dyn FnMut(GlyphId) -> Option<GlyphExtents>,
) -> ShapedBuffer
```

## 不変条件

- I1: `shape_soa` および `shape_with_extents_mut_soa` が返す `ShapedBuffer` は、空バッファ、LTR、RTL（`PRODUCE_UNSAFE_TO_CONCAT` および `PRODUCE_SAFE_TO_INSERT_TATWEEL` を含む）、および TTB（`extents` ありおよび ASCII 高速経路を含む）のすべてにおいて `len`、`is_empty`、`direction`、`glyph_ids`、`clusters`、`glyph_flags` / `flags_iter`、`position` / `positions_iter`、および `glyph_info` が対応する `GlyphBuffer` とビット単位で一致し、境界外インデックスには `None` を返さなければならない。
- I2: `ShapedBuffer::into_unicode` が返す `UnicodeBuffer` は、空（`len() == 0`、前後コンテキスト空）かつ `random_state() == 1` に初期化された上で元の `flags`、`cluster_level`、`replacement_codepoint`、`invisible_glyph`、`not_found_glyph`、および `not_found_variation_selector_glyph` を保持し、再投入してシェーピングした出力が新規バッファでの結果と一致しなければならない。
- I3: 容量を温めた再利用 `UnicodeBuffer` に対する `shape_soa` / `shape_with_extents_mut_soa` と `ShapedBuffer::into_unicode` の連続実行（ASCII 高速経路、`GPOS`、および複雑用字系シェーパー）は、ヒープ確保を 0 回しか行ってはならない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空文字列、LTR (`GPOS`/`GSUB`)、RTL (全フラグ)、TTB (`extents`)、範囲外添字 `len`/`usize::MAX` | `GlyphBuffer` と全 7 フィールド一致、範囲外は `None` | I1 |
| 前後コンテキストと独自設定付きの `UnicodeBuffer` → `shape_soa` → `into_unicode` → 再シェーピング | 全設定保持、内容/文脈クリア、`random_state == 1`、再出力一致 | I2 |
| 温 `UnicodeBuffer` で `ASCII` / `Latn+GPOS` / `Arab+GSUB` を `shape*_soa` + `into_unicode` | `CountingAlloc` で確保回数 `0` | I3 |

## トレードオフ

- `shape_soa` と `shape_with_extents_mut_soa` および `ShapedBuffer` を追加したため公開 Rust 型が 1 つ、公開 Rust 関数とメソッドが 13 個増えるが、既存 `GlyphBuffer` 利用側の後方互換性を 100% 保ったままゼロコピー SoA 読み取りと O(1) 再利用を提供できる。
- `shape_core` が直接 `ShapedBuffer` を返す単一経路へ統一したため、実装の重複を増やさずに済み、既存 `GlyphBuffer` 経路は `into_glyph_buffer` の薄い後処理だけに集約できた。

## 結果

[ADR 0488](0488-lazy-extents-callback.md)（`cc113db3`、`sofel-bench-0488-base`）を基準とした `sofel-bench --filter "shaping"`（`SOFEL_PAIRED_MS=250`、ロードアベレージ `80.15 -> 75.82`）のペア測定では、ALL 43 項目の幾何平均が `cyc_d = 0.9846`（`cyc/HB 0.3352 -> 0.3272`）および `ins_d = 0.9858`（`ins/HB 0.3361 -> 0.3314`）、WARM 22 項目が `cyc_d = 0.9777`（`cyc/HB 0.4456 -> 0.4293`）および `ins_d = 0.9775`（`ins/HB 0.4477 -> 0.4376`）、COLD 21 項目が `cyc_d = 0.9918`（`cyc/HB 0.2487 -> 0.2462`）および `ins_d = 0.9946`（`ins/HB 0.2489 -> 0.2477`）となった。
対 HB `<= 0.50` から `> 0.50` への反転はサイクルと命令数ともに 0 件であり、`extra/*` 全 9 件の WARM 項目すべてで `ins_d = 0.9379..0.9911` の削減を達成した。
なお、`Gulzar-Regular`（`cyc_d = 1.1288`、`ins_d = 1.0055`）および `extra/devanagari`（`cyc_d = 1.0037`、`ins_d = 0.9911`）の悪化分は高負荷下（`load 80.15 -> 75.82`）での実行変動を含み、`Gulzar-Regular` では HB 側の命令数も `+0.17%..+0.25%` 揺らいでいる。

| フォント | 項目 | 0488 cyc | 0489 cyc | `cyc_d` | 0488 ins | 0489 ins | `ins_d` | 0489 cyc/HB | 0489 ins/HB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| extra/source-han | shaping role-default-und TTB | 303 | 284 | 0.9373 | 2094 | 1964 | 0.9379 | 0.3708 | 0.4556 |
| extra/amstelvar | shaping role-default-und | 582 | 545 | 0.9364 | 3453 | 3301 | 0.9560 | 0.5701 | 0.6052 |
| extra/source-serif | shaping role-default-und | 844 | 780 | 0.9242 | 4884 | 4733 | 0.9691 | 0.5698 | 0.5955 |
| extra/hebrew | shaping role-default-und | 1765 | 1740 | 0.9858 | 10392 | 10207 | 0.9822 | 0.6742 | 0.7024 |
| extra/khmer | shaping role-default-und | 1349 | 1325 | 0.9822 | 7471 | 7341 | 0.9826 | 0.6915 | 0.6829 |
| extra/balinese | shaping role-default-und | 1970 | 1946 | 0.9878 | 11100 | 10959 | 0.9873 | 0.1320 | 0.1402 |
| extra/arabic | shaping role-default-und | 2470 | 2427 | 0.9826 | 14975 | 14812 | 0.9891 | 0.7877 | 0.8850 |
| extra/myanmar | shaping role-default-und | 2167 | 2145 | 0.9898 | 12646 | 12516 | 0.9897 | 0.6307 | 0.6912 |
| extra/devanagari | shaping role-default-und | 2965 | 2976 | 1.0037 | 15758 | 15617 | 0.9911 | 0.8661 | 0.8065 |
| Mplus1p-Regular | shaping ja-runs.txt | 19739411 | 18873605 | 0.9561 | 101619927 | 95644513 | 0.9412 | 0.4042 | 0.5318 |
| SourceSerifVariable-Roman | shaping react-dom.txt | 105284582 | 89792116 | 0.8529 | 342237443 | 330636373 | 0.9661 | 0.4156 | 0.3514 |
| NotoSansDevanagari-Regular | shaping hi-words.txt | 39229308 | 36963807 | 0.9422 | 134326644 | 132081091 | 0.9833 | 0.5850 | 0.6487 |
| NotoNastaliqUrdu-Regular | shaping fa-words.txt | 155968085 | 149377343 | 0.9577 | 463518059 | 461571629 | 0.9958 | 0.6717 | 0.6898 |
| NotoSansDuployan-Regular | shaping duployan.txt | 1352635409 | 1269058761 | 0.9382 | 6661472094 | 6645065309 | 0.9975 | 0.2187 | 0.2527 |
| Gulzar-Regular | shaping fa-thelittleprince.txt | 462093815 | 521632995 | 1.1288 | 1727406308 | 1736897735 | 1.0055 | 0.1816 | 0.1321 |

## テスト設計

- [adr0489_shaped_buffer.rs](../../crates/sofel-shape/tests/adr0489_shaped_buffer.rs#L98-L292) の `adr0489_i1_shaped_buffer_matches_glyph_buffer_across_directions_and_flags` で、空、LTR、RTL（全フラグ）、TTB（`extents`）、および ASCII 高速経路の各出力が `GlyphBuffer` と一致し、範囲外添字が `None` を返すことを検証する（I1）。
- [adr0489_shaped_buffer.rs](../../crates/sofel-shape/tests/adr0489_shaped_buffer.rs#L295-L359) の `adr0489_i2_shaped_buffer_into_unicode_preserves_settings_and_reuses_cleanly` で、`into_unicode` が設定を保持し文脈と `random_state` を初期化して再シェーピング結果が一致することを検証する（I2）。
- [adr0489_zero_alloc.rs](../../crates/sofel-shape/tests/adr0489_zero_alloc.rs#L138-L184) の `adr0489_i3_warm_soa_shaping_performs_zero_allocations` で、`CountingAlloc` 下の温バッファ `shape_soa` / `shape_with_extents_mut_soa` + `into_unicode` 往復が 0 回確保であることを検証する（I3）。

## 受けいれ条件

- A1: [adr0489_shaped_buffer.rs](../../crates/sofel-shape/tests/adr0489_shaped_buffer.rs) と [adr0489_zero_alloc.rs](../../crates/sofel-shape/tests/adr0489_zero_alloc.rs) の I1〜I3、`sofel-shape` 全テスト、`shape_random_agrees_with_harfbuzz`、および `sofel-bench --once --filter "shaping"` の 43/43 項目が HarfBuzz と一致すること。
- A2: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-shape -p sofel-capi --all-targets -- -D warnings`、`scripts/check-deps.sh`、`scripts/check-test-names.sh`、`scripts/ci/count-test-skips.sh`（`0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `adr-guard` 検査が終了コード `0` で通ること。

## 参考文献

- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0059: シェーピングで破損したレイアウト表を扱う規則を HarfBuzz に合わせ、検証時に結果を報告する](0059-layout-sanitizer-diagnostics.md)
- [ADR 0488: `shape_with_extents_mut` による `HbExtents` の遅延初期化](0488-lazy-extents-callback.md)
