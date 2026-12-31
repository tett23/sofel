# ADR 0443: 温状態シェーピングの適用経路固定費、バッファ再初期化、ペア連続走査、および縦書き指標キャッシュの整理

Status: accepted-pending

## 文脈

Wave 5 統合後の `origin/main`（`0b7e61e2`）においても、バッファと計画を再利用する温状態シェーピングの多くに HarfBuzz（以下 HB）に対するサイクル数差が残っている。
2026-12-31 に本環境の `fat` LTO 構成（`SOFEL_PAIRED_MS=250`、負荷 `8.26..11.42`）で採取した対計測では、温状態 `shaping` 項目で HB 比サイクル数が `0.50` を超えるものが 19 件ある。
具体的には、`extra/arabic` が `1.154` 倍（`3,480` 対 `3,016` サイクル）、`extra/devanagari` が `1.148` 倍（`3,960` 対 `3,449`）、`extra/amstelvar` が `0.971` 倍、`extra/khmer` が `0.966` 倍、`extra/hebrew` が `0.906` 倍、`extra/myanmar` が `0.903` 倍、`extra/source-serif` が `0.884` 倍、`extra/source-han` TTB が `0.883` 倍、`NotoSansDevanagari-Regular` の `hi-words.txt` が `0.862` 倍、`NotoNastaliqUrdu-Regular` の `fa-thelittleprince.txt` と `fa-words.txt` が `0.845` 倍と `0.844` 倍、`Mplus1p-Regular` TTB と LTR が `0.775` 倍と `0.726` 倍、`NotoSansDuployan-Regular` が `0.746` 倍、`Roboto-Regular` の `en-words.txt` が `0.583` 倍、`SourceSerifVariable-Roman` の `react-dom.txt` と `wght=500` が `0.548` 倍と `0.532` 倍、`Amiri-Regular` が `0.546` 倍、`Gulzar-Regular` の `fa-thelittleprince.txt` が `0.527` 倍である。

これらの遅延は個別の書体固有処理ではなく、温状態シェーピング全体に共通する四つの構造的固定費に集中している。
本 ADR は、ワークスペースの `unsafe` 禁止と `sofel-read` の `#![no_std]` およびゼロ確保制約、ならびに [ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)、および [ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md) が定める再利用時ゼロ確保契約を保ったまま、これら四つの固定費を取り除く設計を決める。

## 調査した事項

`0b7e61e2` の `fat` LTO バイナリに対する macOS `sample` プロファイル（`SOFEL_ONLY=1`）とソースコードを照合し、次の四点を確認した。

第一に、`crates/sofel-shape/src/layout/apply.rs:2577-2596, 6849, 7608` では、`apply_present` と `apply_map` が `PARSED_CACHE_SLOTS = 16` 枠の `LazyParsedCache` を毎回スタック上で即座に初期化している。
逆アセンブル結果では `LazyParsedSlot` 1 枠が `0x110`（`272` バイト）であり、`apply_present` が呼ばれるたびに `apply_lazy_other_gsub` や `apply_lazy_other_gpos` を一度も通らない書体でも `16` 枠分（`4,352` バイト）のゼロ埋めを `GSUB` と `GPOS` の双方で実行している。
さらに `apply_map` は冷間フォールバック用の `ColdTableScratch` と `ColdUnique` を同一スタックフレームに持つため、`apply_map` のフレーム長が `0x1e70`（`7,792` バイト）へ膨らんでいる。
あわせて `apply.rs:2446-2475` の `collect_present` は `lc.column` を毎回 `truncate(len)` し、`apply.rs:2500` の `load_column` は `lc.column.clear()` を行うため、次の行が長いと `col.resize(len, 0)` が `_bzero` を呼び出す。
実際、`sample` の自己標本では `apply_map`、そのインライン展開先の `apply_present`、および `collect_present` の合計が `Roboto-Regular`（`en-words.txt`）で `483 / 1234` 標本（`apply_map` `298`、`collect_present` `185`）、`Mplus1p-Regular` TTB で `365 / 1186` 標本（`255`、`110`）、`extra/source-han` TTB で `331 / 1201` 標本（`240`、`91`）、`extra/devanagari` で `228 / 1467` 標本（`198`、`30`）を占めた。
また `crates/sofel-shape/src/layout/skip_links.rs:99-134` の `SkipLinks::reset` は `used: bool` しか持たず、使用時に `SLOTS = 8` 枠すべてを走査し、`apply.rs:868-887` の `set_glyph_class` は `substitute_pre` で既に同期済みの `sync_gdef_key` と `ensure_gdef_classes` を毎置換グリフで呼び直している。

第二に、`crates/sofel-shape/src/buffer.rs:2128-2146, 2263-2339, 546-557` では、`Buffer::clear` が `self.room = 0` に戻すため、再利用バッファへの `push_utf8` のたびに `Buffer::ensure` が `enlarge` と各配列長確認へ入る。
続いて `Buffer::add_utf` の末尾で `SoaColumns::wipe` が `masks`、`glyph_props`、`unicode_props`、`syllables`、および `cold` の 5 列へ個別に `fill(0)` を実行し、行ごとに 5 回の `_platform_memset` または `bzero` スタブ呼び出しを発生させている。
しかし、`crates/sofel-shape/src/shape.rs:405-517` の `set_unicode_props_all` と `shape.rs:766-818` の `substitute_pre`、および `shape.rs:252-329` の `try_shape_ascii_fast` と `shape.rs:1256-1300` の `fallback_with_font` は、`masks`、`unicode_props`、`glyph_props`、`cold.glyph_index`、および `cold.lig_props` を読み出す前に全要素を上書きする。
実際、`sample` では `push_utf8` と `_platform_memset` の合計が `Mplus1p-Regular` TTB で `218 / 1186` 標本、`Roboto-Regular` で `171 / 1234` 標本、`extra/source-han` TTB で `109 / 1201` 標本、`SourceSerifVariable-Roman` で `105 / 1189` 標本を占めた。

第三に、`crates/sofel-shape/src/layout/apply.rs:6422-6508` の `apply_known_pairs` は、ペアカーニングが発火する（`r.broke()` が真の）たびに内側ループを `break` して `b.unsafe_to_break` を呼び出している。
その結果、外側ループ先頭で `c.lookup_props`、`b.have_output`、`b.scratch_flags`、`lc`、`cps`、`masks`、`pos`、`lc.column_word`、`b.clean_tail`、および `lc.column` の全スライス取得と検査をカーニング 1 件ごとにやり直している。
実際、`apply_forward`（`apply_pairs` と `apply_known_pairs` の展開先）の自己標本は `SourceSerifVariable-Roman` で `544 / 1189` 標本（`45.8%`）、`Roboto-Regular` で `249 / 1234` 標本（`20.2%`）に達した。

第四に、`crates/sofel-shape/src/font.rs:640-646, 721-915` および `crates/sofel-shape/src/shape.rs:1004-1062` では、非可変縦書き時に `RecycledAdvanceCache` を一切確保せず、`adjust_origins` と `origins` が 32 グリフごとにクロージャ経由で `lookup_v_origin` と `HbScale::v_origin_scaled` を呼び直している。
さらに `crates/sofel-font/src/var.rs:2033-2114` と `crates/sofel-font/src/metrics.rs:415-447` を確認すると、`font.vorg.is_some()` または `font.vmetrics.has_data() && font.hb_glyf.is_some()` を満たすフォントでは `scaled_v_origin` と `scaled_v_origin_with_scratch` が呼び出し側 `extents` クロージャを一切参照しない。
それにもかかわらず `Mplus1p-Regular` TTB と `extra/source-han` TTB では `adjust_origins`、`lookup_v_origin`、および `v_origin_scaled` 周辺がそれぞれ約 `30%`（`352 / 1186` 標本と `362 / 1201` 標本）を占めている。

## 実装すること

### 1. `apply_map`、`apply_present`、`collect_present`、`SkipLinks`、および `set_glyph_class` の固定費削減

`crates/sofel-shape/src/layout/apply.rs` の `LazyParsedCache` を遅延初期化型（`slots: Option<[LazyParsedSlot<'a>; PARSED_CACHE_SLOTS]>`）へ変更し、`apply_present` および `apply_map` の開始時には 1 ワードの `None` 初期化だけを行う。
`apply_lazy_other_gsub` と `apply_lazy_other_gpos` が部分表を格納する最初の呼び出し時にのみ 16 枠配列を構築する。
さらに `apply_map` の `!warm` および非 `present` 経路を `#[cold] #[inline(never)]` の補助関数 `apply_map_fallback` へ分離し、温状態の `apply_map` スタックフレームから `ColdTableScratch` と `ColdUnique` を取り除く。

あわせて `crates/sofel-shape/src/buffer.rs` の `LazyLayoutCache` に `column_len: usize` を追加し、`reset_tables` で `0` へ戻す。
`collect_present`（`words == 1` 経路）では `core::mem::take(&mut lc.column)` と `col.truncate(len)` を廃止し、`lc.column.len() < len` のときだけ拡張して `lc.column_len = len` を記録する。
`load_column` も `lc.column.clear()` を廃止して `lc.column.len() < len` のときだけ拡張し、早期返却前に `lc.column_len = len` を記録した上で `0..len` を上書きする。
`advance_to_next_match` と `apply_known_pairs` は `lc.column.get(..lc.column_len)` を参照して従来と同一の末尾整列を維持する。

`apply_present` では、すべての語および `GSUB` と `GPOS` の双方について語ループ先頭で `stage_bits & present == 0` を事前判定し、`column_word != w` のときだけ内側ループに入る前に `load_column` を呼び出して `present` を再取得する。
さらに `table == GPOS` では変化しない `present` と `column_word` の内側ループ内再読出しおよび再検査を省く。
`crates/sofel-shape/src/layout/skip_links.rs` の `SkipLinks` では `used: bool` を `used_slots: u8` ビットマスクへ置き換え、`reset` を `#[inline(always)]` として `used_slots != 0` のときだけ実際に使用したスロットを初期化する。
さらに `apply_string` の `GSUB` 経路では `ret` が `false`（適用 0 件でバッファ列未変更）のとき `Buffer::sync` 前の追加リセットを省き、`Buffer::sync` 側でも未変更高速完了時は `skip_links.reset()` を飛ばせる構造を整える。
`set_glyph_class` では `LazyLayoutCache::ensure_gdef_classes` を `#[inline]` 化して構築本体を `#[cold]` の `build_gdef_classes` へ分離し、`self.buffer.lazy_cache` の可変借用を 1 回にまとめる。

### 2. バッファ再利用時の `room` 保持と `add_utf` の冗長 `wipe` 排除

`crates/sofel-shape/src/buffer.rs` の `Buffer::clear` で `self.room = self.soa.len().min(self.pos.v.len())` を保持し、再利用時の `ensure` が毎回 `enlarge` へ入るのを防ぐ。

`Buffer` に `shaper_dirty_len: usize` と `shaper_dirty: bool` を追加する。
`shape_internal` は `funcs.preprocess_text.is_some()`、または `funcs.setup_masks.is_some()`、または `plan.shaper != Shaper::Default && plan.shaper != Shaper::Dumber` のときに `buffer.shaper_dirty = true` を立て、`leave()` で `shaper_dirty_len = shaper_dirty_len.max(self.soa.len())` を記録してフラグを戻す。
`Buffer::add_utf` は `masks`、`unicode_props`、および `glyph_props` の `fill(0)` を削除し、`shaper_dirty_len > 0` かつ `first < self.shaper_dirty_len` のときに限り `SoaColumns::wipe_shaper` により `syllables` と `cold` の `first..self.len.min(self.shaper_dirty_len)` だけをゼロ初期化する。
`Buffer::add`（1 文字追加）と `iter_reset` の `syllables` 読出し前検査は従来の安全保証を維持する。

### 3. `apply_known_pairs` の連続走査

`crates/sofel-shape/src/layout/apply.rs` の `apply_known_pairs` で、カーニング適用時（`r.broke()` が真のとき）に内側ループから `break` せず継続する。
具体的には、`b.soa.codepoints`、`b.soa.clusters`、`b.soa.masks`（可変）、`b.pos.v`（可変）、および `lc` を相互排他な部分借用として保持したまま、`r.broke()` 時に `b.broke = true` と `b.max_ops = b.max_ops.saturating_sub(2)`（`b.max_ops < 0` なら `b.successful = false`）を実行する。
続いて `j` を進める前に `clusters.get(j)` と `clusters.get(next)` を比較し、異なる場合に限り大きい側の `masks` 要素へ `GlyphFlags::UNSAFE_TO_BREAK.0 | GlyphFlags::UNSAFE_TO_CONCAT.0` を直接 OR することで、全 4 種の `ClusterLevel` において `b.unsafe_to_break(j, next + 1)` と同一のフラグと操作予算消費を保つ。
また `m2 & lmask == 0` のときは `j` を `next + 1` へ進めて不要な再検査を省く。

### 4. `RecycledAdvanceCache` による縦書き送り幅と縦書き原点のキャッシュ

`crates/sofel-shape/src/buffer.rs` の `RecycledAdvanceCache` に遅延確保の `vertical: Option<Box<VerticalCache>>` を追加する。
`VerticalCache` は `(font_serial, x_scale, y_scale, coords)` で無効化を判定し、`512` 枠の直接写像配列にスケーリング済みの `v_advance` および `(x_origin, y_origin)` を保持する。
横書きのみ、および初回短文（`len < 16 && shape_count == 0`）では `vertical` を確保せず、追加メモリ消費と初期化費用を `0` に保つ。

`crates/sofel-shape/src/font.rs` の `ShapeFont::ensure_advance_cache` と `crates/sofel-shape/src/shape.rs` の `position` では、`subfont.is_none()` かつ縦書きで `crates/sofel-font/src/lib.rs` の `Font::has_direct_vertical_origins`（`self.vorg.is_some() || (self.vmetrics.has_data() && self.hb_glyf.is_some())`）を満たす場合に、`len >= 16 || shape_count > 0` を条件として `RecycledAdvanceCache` と `VerticalCache` を準備する。
`ShapeFont::v_advances` は `VerticalCache` 経由で `v_advance` を引き、新規関数 `ShapeFont::v_origins` は同じ前提のもとで `adjust_origins` と `origins` の 32 要素一時配列およびクロージャ経由の反復を省き、`VerticalCache` から直接 `(x_origin, y_origin)` を減算する。
未登録グリフの縦書き原点計算では、同じ `RecycledAdvanceCache` 内の `c.scratch` と `c.vertical` だけを共用し、`HbScale::v_origin_scaled` または `Instance::scaled_v_origin_with_scratch(..., &mut c.scratch)` を直接呼び出して `slots`（`h_advance` 用キャッシュ）は参照しない。

### 5. 文書

計測結果でパリティと改善を確認した後、`docs/specifications/shaping.md` の `LazyParsedCache`、`SkipLinks`、`LazyLayoutCache::column`、および `RecycledAdvanceCache` の縦書きキャッシュの記述を更新する。

## 実装しないこと

- `unsafe` コードの追加、およびワークスペース lint（`unsafe_code = "forbid"`、`indexing_slicing = "deny"` など）の緩和。
- `sofel-shape`、`sofel-font`、および `sofel-read` の通常公開 API シグネチャや `GlyphInfo` と `GlyphPosition` のレイアウト変更、ならびに `sofel-capi` への変更（例外として `crates/sofel-font/src/lib.rs` にクレート間専用の `#[doc(hidden)] #[inline] pub fn has_direct_vertical_origins(&self) -> bool` だけを追加する）。
- `extents` クロージャに依存する縦書き原点経路（`vorg` 欠如かつ `vmetrics` または `hb_glyf` 欠如）の呼び出し跨ぎキャッシュ（[ADR 0435](0435-bypass-vertical-glyph-scratch-tag-skip-links-and-cache-lazy-subtables.md) の契約を維持する）。
- `crates/sofel-read/src/glyf/`、`gvar/`、`crates/sofel-outline/src/glyf.rs`、`crates/sofel-subset/`、`crates/sofel-hint/`、`crates/sofel-raster/`、`crates/sofel-glyph-render/`、および `crates/sofel-color/` への変更。

## 型とデータ構造

`crates/sofel-shape/src/layout/apply.rs` の `LazyParsedCache` を次の形へ変更する。

```rust
#[derive(Default)]
struct LazyParsedCache<'a> {
    slots: Option<[LazyParsedSlot<'a>; PARSED_CACHE_SLOTS]>,
}
```

`crates/sofel-shape/src/layout/skip_links.rs` の `SkipLinks` では `used: bool` を `used_slots: u8` へ変更する。

`crates/sofel-shape/src/buffer.rs` の `LazyLayoutCache` に `pub(crate) column_len: usize` を、`Buffer` に `pub(crate) shaper_dirty: bool` と `pub(crate) shaper_dirty_len: usize` を追加し、`RecycledAdvanceCache` に次の `VerticalCache` を持たせる。

```rust
const VERTICAL_CACHE_SLOTS: usize = 512;

#[derive(Clone, Copy)]
struct VerticalSlot {
    v_adv_glyph: u32,
    v_advance: i32,
    v_org_glyph: u32,
    x_origin: i32,
    y_origin: i32,
}

#[derive(Clone)]
pub(crate) struct VerticalCache {
    font_serial: u64,
    x_scale: i32,
    y_scale: i32,
    coords: Vec<i32>,
    slots: [VerticalSlot; VERTICAL_CACHE_SLOTS],
}
```

## 不変条件

- I1: 遅延初期化 `LazyParsedCache`、`column_len` 維持型 `collect_present` と `load_column`、`used_slots: u8` 型 `SkipLinks`、および `GPOS` と `words == 1` の `apply_present` 最適化は、単一および複数部分表、`GSUB` によるバッファ長変化、`SkipLinks` の 8 スロット追い出し、ならびに `apply_map_fallback` との混在において、出力グリフ、位置、および `GlyphFlags` が従来実装と一致する。
- I2: `room` を維持する `Buffer::clear` および `masks`、`unicode_props`、`glyph_props` の `fill(0)` を省く `Buffer::add_utf` は、空入力、ASCII 高速経路、同一バッファでの `Indic` や `Arabic` から `Default` へのシェーパ切り替え、複数回の `push_utf8` 追加、および `fallback` 経路において、`shaper_dirty_len` に基づく `syllables` と `cold` の初期化を含め従来実装と出力が一致する。
- I3: 連続走査版 `apply_known_pairs` は、カーニングありとカーニングなしの連続ペア、全 4 種の `ClusterLevel`、クラスタ同値ペアと非同値ペア、および `max_ops` 境界において、`Buffer::unsafe_to_break` を毎回呼ぶ従来実装と位置、フラグ、`max_ops` 残量、および `successful` 状態が一致する。
- I4: `VerticalCache` を用いる縦書き送り幅および縦書き原点キャッシュは、`VORG` 付きフォント（`extra/source-han` 型）、`vmtx` と `glyf` を持つフォント（`Mplus1p` 型）、同一再利用バッファでの `Font` 切り替え、`x_scale` や `y_scale` または可変座標の変化、ならびに `extents` クロージャに依存するフォールバックフォントにおいて、キャッシュなし経路と `y_advance`、`x_offset`、および `y_offset` が一致する。
- I5: 温状態での再利用バッファによる短い行（`<= 16` グリフ）のシェーピングでは、`LazyParsedCache`、縦書きキャッシュ、および `Buffer::add_utf` の各経路とも定常時のヒープ確保回数 `0` 回（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)）を保つ。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空、1 語、多部分表、9 種 `props` 混在の `GSUB` と `GPOS` | 出力グリフ、位置、および `GlyphFlags` が従来と一致する | I1 |
| `Indic` 後に `Default` へ切り替えた再利用バッファと複数 `push_utf8` | 出力、クラスタ、およびフラグが新規バッファと一致する | I2 |
| 全 4 `ClusterLevel` の連続ペア、同値クラスタ、逆順クラスタ（結合試験）、および `max_ops = 3` 枯渇境界（単体試験） | 位置、`UNSAFE_TO_BREAK`、`UNSAFE_TO_CONCAT`、および `successful` が一致する | I3 |
| `VORG`、`vmtx+glyf`、フォールバック、ならびに同バッファでの書体と尺度切替 | `y_advance`、`x_offset`、および `y_offset` が未キャッシュ時と一致する | I4 |
| 温状態後の短い水平行および縦書き行の連続シェーピング | ヒープ確保回数が `0` 回である | I5 |

## 受けいれ条件

- A1: 「テスト設計」の試験、および `sofel-read` と `sofel-shape` の既存試験がすべて通る。
- A2: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-read -p sofel-font -p sofel-shape --all-targets -- -D warnings`、`cargo +1.99 clippy --manifest-path bench/Cargo.toml --all-targets -- -D warnings`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（出力 `0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `adr-guard`（`check-status`、`check-numbers`、`links`、`check-range --allow-status f833c168 HEAD`）がすべて通る。
- A3: `fat` LTO の `sofel-bench --once --filter shaping --testdata target/testdata` で HarfBuzz 出力と 100% 一致し、`0b7e61e2` との `SOFEL_PAIRED_MS=250` 対計測で主要な温状態 `shaping` 項目（`Roboto`、`SourceSerif`、`Mplus1p` TTB、`extra/source-han` TTB、`extra/arabic`、`extra/devanagari` など）のサイクル数と命令数が改善し、有意な退行がないことを確認する。

## テスト設計

- I1: `crates/sofel-shape/tests/adr0443_warm_shaping.rs` を新設し、`adr0443_i1_lazy_parsed_column_and_skip_links_parity` として、`MultipleSubst` と `ChainContext` を含む複数部分表フォント、`GSUB` による伸縮を伴う連文、および 9 種超の `mark_attach` を混在させた入力で、温状態と `with_eager_lookups()` との完全一致を検証する。
- I2: `crates/sofel-shape/tests/adr0443_warm_shaping.rs` に `adr0443_i2_reused_buffer_cross_shaper_and_multi_push_parity` を置き、同一バッファで `Indic`（`shaper_dirty` 設定）と `Arabic` を経て `Default` および再 `Indic` へ切り替えた場合、空入力、ASCII 高速経路、および 2 回連続 `push_utf8` で新規バッファと一致することを検証する。
- I3: `crates/sofel-shape/tests/adr0443_warm_shaping.rs` の `adr0443_i3_apply_known_pairs_cluster_levels_and_budget_parity` で全 4 種の `ClusterLevel`、同値クラスタ、および逆順クラスタでの通常シェーピング一致を検証し、あわせて `crates/sofel-shape/src/layout/apply.rs` の単体試験 `adr0443_i3_apply_known_pairs_max_ops_parity` で `max_ops = 3` 境界の `buf.broke`、`buf.successful`、`buf.max_ops` 残量、および `UNSAFE_TO_BREAK | UNSAFE_TO_CONCAT` フラグの一致を検証する。
- I4: `crates/sofel-shape/tests/adr0443_warm_shaping.rs` に `adr0443_i4_vertical_cache_vorg_vmtx_and_rebind_parity` を置き、`VORG` 付きフォント、`vmtx` と `glyf` を持つフォント、フォールバックフォント（`extents` クロージャ依存）、同一バッファでの尺度変更と座標変更でキャッシュなし経路と全指標が一致することを検証する。
- I5: `crates/sofel-shape/tests/adr0443_zero_alloc.rs`（`GlobalAlloc` 計数試験）に `adr0443_i5_warm_short_horizontal_and_vertical_zero_alloc` を置き、水平および縦書き双方の温状態後短文シェーピングでヒープ確保回数が `0` 回であることを検証する。

## トレードオフ

- `RecycledAdvanceCache` に `VerticalCache`（`512` 枠、約 `10 KiB`）を載せることで、縦書きバッファの常駐メモリが `10 KiB` 増える一方、水平専用のバッファおよび初回短文シェーピングでは `vertical: None` のまま確保と初期化を行わない。
- `Buffer::add_utf` から `masks`、`unicode_props`、および `glyph_props` のゼロ埋めを外すことで `push_utf8` ごとの 5 回の `bzero` 呼び出しを省けるが、将来 `shape` 系関数を通さずに `Buffer::add_utf` 直後の `Info` を読む内部経路を足す場合は明示的初期化が必要となる。
- `LazyParsedCache` を `Option<[LazyParsedSlot<'a>; 16]>` にすることで未使用時の `4,352` バイトのスタック初期化を省けるが、`apply_lazy_other_*` を最初に通るルックアップでは初回のみ配列初期化の分岐コストが発生する。
- なお、`adr0443-shape.tsv` の全体計測時は他作業との並行負荷（負荷 `43.86 -> 29.92`、HB 側でもウルドゥー語で最大 `+9.6%` のサイクル揺れ）が重なったため、負荷条件を揃えた `0b7e61e2` との連続再計測で `NotoSansDevanagari`、`NotoNastaliqUrdu`、`NotoSansDuployan`、`Amiri`、および `Gulzar` の命令数比が `0.999x..1.001x`（退行なし、サイクルも `-3.1%..-0.2%`）であることを裏取りした。

## 参考文献

- [ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)
- [ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- [ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)
- [ADR 0435](0435-bypass-vertical-glyph-scratch-tag-skip-links-and-cache-lazy-subtables.md)
- [ADR 0438](0438-deduplicate-cold-shaping-and-sanitize-lookups.md)
