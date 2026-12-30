# ADR 0421: HVAR 送り幅評価の特化と gvar タプル走査の連続化

Status: accepted-pending

## 文脈

可変フォントの問い合わせにおいて、`HVAR` の送り幅、`gvar` の輪郭、および HarfBuzz の箱に目標比 0.50 を超える項目が残っている。
2026-12-30 の Wave 1 統合計測（`origin/main` `866e33f5`、`sample` 採取）では、`AdobeVFPrototype` の `advance wght=500` が FT 比 0.66 / HB 比 0.55、`SourceSerifVariable-Roman` の `advance wght=500` が FT 比 0.65、`box wght=500` が HB 比 0.65、そして `RobotoFlex-Variable` の `outline 48px wght=500` が HB 比 0.66 / FT 比 0.54 にとどまる。

この文書では、既存の出力、エラー順、および境界検査を全ビット一致で保ったまま、これらのホットパスから冗長な境界検査、分岐、パックとアンパック、および関数呼び出しを `#![forbid(unsafe_code)]` の範囲で取り除く方針を決める。

## 調査した事項

対象クレートのソースコードを確認し、次の三つの経路に反復の固定費が集中していることを確かめた。

1. `prepared_advance` の経路（[`hmtx.rs`](../../crates/sofel-read/src/hmtx.rs)、[`delta_set_index_map.rs`](../../crates/sofel-read/src/delta_set_index_map.rs)、[`var.rs`](../../crates/sofel-font/src/var.rs)、[`lib.rs`](../../crates/sofel-font/src/lib.rs)、[`float.rs`](../../crates/sofel-geom/src/float.rs)）では、1 グリフごとに複数の重複と呼び出し費用がある。
   `Metrics::known_advance` が `glyph.0 < self.num_bearings` を検査した後に `Hmtx::advance` が `glyph.0 < self.num_glyphs` を再検査している。
   さらに、`Instance::prepared_advance` は `known_advance` と同じ `num_bearings != 0` を調べる `has_data` を先に呼んでいる。
   また、`DeltaSetIndexMap::map` は呼び出しごとに `entry_format` から幅と下位ビット数を算出し、`u32` へパックした値を返して呼び出し側で `(outer, inner)` へアンパックしている。
   さらに、`sofel_geom::float` の `floor`、`hb_roundf`、`hb_roundf32` に `#[inline]` がなく、`hb_roundf` が毎回 `floor` 経由で `is_nan` と負ゼロの `copysign` 分岐を通っている。
2. `item_delta_from_prepared` の経路（[`var.rs`](../../crates/sofel-font/src/var.rs)）は `prepared_advance` と `item_delta_with_store` の双方から毎グリフ呼ばれる。
   `item_delta_from_prepared` 自体に `#[inline]` がなく、列読み出しも関数内に閉じていた。
   一方で、小列数向けの密列化と幅別 8 分岐を試すと、`wght=500` のように活性列が 1 本から 2 本に限られる書体ではゼロ列乗算と分岐増加が勝ち、`HVAR item delta cached` が 1.10 倍から 1.35 倍へ悪化することを確認した。
3. `gvar` の経路（[`gvar.rs` (sofel-read)](../../crates/sofel-read/src/gvar.rs)、[`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs)、[`lib.rs` (sofel-outline)](../../crates/sofel-outline/src/lib.rs)）では、共有点の走査、タプルヘッダのスキップ、および未準備位置のタプルスカラーキャッシュに重複がある。
   `PackedPoints::parse` が 1 点ずつ `checked_add` で長さを走査した後に、`TupleWork::read` が `PointIter` で再度 1 点ずつ共有点をデコードしている。
   次に、`GlyphVariationData::from_offsets` が 4 タプルごとのスキップ失敗時にシングルループへフォールバックして同じヘッダを複数回読み込み、`sofel-font` の `glyph_data_with` と `Gvar::glyph_data_with` が `glyph_offset` を二重に呼んでいる。
   また、`window` 内の末尾処理 `at_end` に `#[inline(never)]` が付いており、残り 16 バイト未満の末尾（および `data` 長 16 バイト未満のフォールバック）で毎タプル呼び出しが発生している。
   加えて、`FtScratch` が `GvarCacheEntry<Fixed, i32>` を持たないため、未準備の `Location` で `ft_gvar_deltas` や単発の `sofel_outline::draw` と `sofel_outline::load` を呼ぶと共有タプルのスカラーキャッシュが効かない。

## 実装すること

### 1. `prepared_advance` の高速化

- `sofel-read` の `Hmtx` に `#[inline]` な公開メソッド `long_advance(&self, glyph: GlyphId) -> Option<u16>` を追加し、`num_glyphs` を再検査せずに長いメトリクス配列（末尾へのフォールバックを含む）から送り幅を読む。`Hmtx::advance` は `num_glyphs` 検査の後に `long_advance` を呼び、`Metrics::known_advance` は `num_bearings` 検査の後に `long_advance` を呼ぶ。
- `Instance::prepared_advance` から `known_advance` と重複する `self.font.metrics.has_data()` 検査を取り除く。
- `sofel-read` の `DeltaSetIndexMap` に構築時に計算した `width` と `inner_bits` を保持させ、`#[inline]` な公開メソッド `map_pair(&self, index: u32) -> (u16, u16)` を追加する。`map_pair` は 1〜4 バイト幅ごとに直接読み込み、パックとアンパックを省く。`DeltaSetIndexMap::map` は `map_pair` から組み立て、`var.rs` 内の `DeltaSetIndexMap` 呼び出しを `map_pair` に移す。
- `sofel-geom` の `floor`、`hb_roundf`、`hb_roundf32` に `#[inline]` を付け、小値の整数化高速パスを整理する。`floor` は `|v| < 2^52`、`hb_roundf` と `hb_roundf32` は `|v + 0.5| < 2^52` を閾値とし、`hb_roundf` は `v + 0.5` の後で `-0.0` が生じない性質を使って `copysign` と `is_nan` 分岐を省き、NaN、±Inf、`-0.0`、大値、および境界値で既存と全ビット一致を保つ。

### 2. `item_delta_from_prepared` のインライン展開

- `StoreScalars` と `ActiveCol` の既存表現（`active_cols`、`outer0_len`、`outer_ranges`）を保ち、1 列の符号付き整数読み出しを `#[inline]` な補助関数 `col_delta` に切り出したうえで `item_delta_from_prepared` に `#[inline]` を付ける。列順は `0..count` を保ち、浮動小数点の丸め順を変えない。

### 3. `gvar` 共有点の 1 パス化と連続走査、および `ft_gvar_deltas` の `GvarCacheEntry` 対応

- `PackedPoints::parse` から 1 点ずつの `checked_add` ループを省き、ランヘッダごとのバイト長加算と末尾検査のみにする（点数は最大 32,767、差分は最大 65,535 のため総和は `u32` に収まる）。さらに `PackedPoints::read_into` を追加して `read_packed_points` とラン展開（`as_chunks::<2>()`）を共有し、`TupleWork::read` の共有点読み込みを `PointIter` から `read_into` に置き換える。その際、`self.shared` の長さは `points.len()` に切り詰め、以前のより大きいグリフの共有点数が残らないようにする。
- `GlyphVariationData::from_offsets` の 4 タプル先行ループと再走査を 1 パスの連続スキャンに置き換える。
- `Gvar` に `try_glyph_data_with` と連続 4 バイトまたは 8 バイト読みの `glyph_offset_pair` を設けて `sofel-font` と `sofel-read` 間の重複 `glyph_offset` 計算を排除し、`window` 内の `at_end` を `#[inline]` 化する。
- `FtScratch` に `GvarCacheEntry<Fixed, i32>` を持たせ、`Instance::ft_gvar_deltas` が未 `prepare` の `Location` でも共有タプルスカラーをキャッシュするようにする。あわせて `sofel_outline::draw` と `sofel_outline::load` の `glyf` かつ VARC 対象外の単発呼び出しは `Outlines::new` を経ずに直接 `draw_glyf` または `load_glyf` を呼び、`Scratch` が保持する `FtScratch` のキャッシュを活用する。

## 実装しないこと

- `#![forbid(unsafe_code)]` を外すこと、またはプラットフォーム固有 SIMD 命令を新しく追加すること。
- 既存の出力値、エラーの種類、優先順位、検出境界、および公開 API のシグネチャの意味を変えること。
- `Outlines::prepared_location` が `Outlines` のメソッド呼び出し間で保持するキャッシュを廃止すること。
- `item_delta_from_prepared` に密列配列によるゼロ列乗算や 8 分岐の幅別分岐、または活性 1 列の追加分岐を入れること（実書体の `HVAR item delta cached` や `advance wght=500` を悪化させるため）。

## 不変条件

- I1: 任意のフォント、グリフ、位置において、`prepared_advance`、横送り幅、縦送り幅、`gvar` の輪郭とデルタ、および HarfBuzz 箱の出力とエラー有無は、変更前の実装と全ビット一致する。
- I2: `floor`、`hb_roundf`、`hb_roundf32` は、任意の有限値、非正規化数、±0.0、±Inf、NaN、および 2^52 境界の入力に対して、変更前の `floor` と `(v + 0.5).floor()` の結果と全ビット一致する。
- I3: `DeltaSetIndexMap::map_pair` は空のマップ、1〜4 バイト幅、`inner_bit_count` 1〜16、範囲外インデックス、および `0xFFFF_FFFF` エントリを含む全入力で `(outer, inner)` と `map` の上位および下位 16 ビットに一致する。
- I4: `item_delta_from_prepared` は 1 バイト、2 バイト、および 4 バイト幅が混在する行、長さ不足の行、範囲外の `outer` と `inner`、ならびに大小の列数で、`Arith`（`HbF32`、`HbF64`、`Ft`）の参照評価（`item_delta`）と一致する。
- I5: `gvar` の共有点と `from_offsets` のスキップ走査は、全点指定、複数ランの共有点、4 個超の連続スキップ、埋め込みおよび中間タプルの混在、共有点数が異なる連続グリフでのスクラッチ再利用、および途中で切れたデータで変更前と同じタプル列、デルタ、およびエラー判定を返す。
- I6: 未 `prepare` の `Location` で `ft_gvar_deltas` を複数回呼ぶとき、2 回目以降は `FtScratch` 内の `GvarCacheEntry` により共有スカラーが再利用され、既存テスト（温め後のゼロ割り当て条件を含む）に違反しない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `floor` / `hb_roundf` / `hb_roundf32` への `-0.0`, `+0.0`, `-0.5`, `0.5`, `±1.5`, `0.49999997f32`, `2^52 ± 0.5`, `2^52 + 1.0`, `±Inf`, `NaN` | 変更前の `floor` / `hb_roundf` / `hb_roundf32` とビット一致する | I2 |
| `DeltaSetIndexMap` の空マップ、幅 1/2/3/4 バイト、`inner_bit_count` 1/16、末尾超過、値 `0xFFFF_FFFF` | `map_pair` と `map` が一致し、末尾超過時は最終エントリを返す | I3 |
| `ItemVariationData` の `words` と `tail` が 4B+2B と 2B+1B で混在し、4 列以下から 10 列超まで跨ぐ行、および切り詰め行 | `HbF32`、`HbF64`、`Ft` のすべてで `item_delta` と一致し、切り詰め時は 0 を返す | I1, I4 |
| `gvar` の共有点（0=全点、1B と 2B ランの混在）、スクラッチ再利用での共有点縮小（6→2）、4 個超連続スキップと埋め込み混在、`data` 長 16 バイト未満を含む `at_end`、および境界切り詰め | 変更前と同じ共有点、訪問タプル、デルタ、および `None`/`InvalidData` を返す | I1, I5 |
| 未 `prepare` な `Location` を共有する `ft_gvar_deltas` の連続呼び出し（別座標や別フォントへの切り替え含む） | `prepare` 済みと同一のデルタを返し、同一座標再実行時は追加計算と割り当てをしない | I1, I6 |

## 受けいれ条件

- A1: 「テスト設計」の試験と、変更対象クレート（`sofel-geom`、`sofel-read`、`sofel-font`、`sofel-outline`）の既存試験、`cargo fmt --check`、`cargo clippy`、`wasm32-unknown-unknown` ビルド、`scripts/check-capi.sh`、および `scripts/ci/count-test-skips.sh`（0 件）がすべて通る。
- A2: LTO ビルド（fat LTO、`codegen-units=1`）によるベンチマークで、変更前後における `AdobeVFPrototype: advance wght=500`、`SourceSerifVariable-Roman: advance wght=500`、`RobotoFlex-Variable: outline 48px wght=500`、`SourceSerifVariable-Roman: box wght=500`、および `HVAR item delta cached` のサイクル数、命令数、および対 FT/HB 比を計測して記録する。

## テスト設計

- I1: `crates/sofel-read/tests/tables.rs` に `Hmtx::long_advance` の境界テスト `adr0421_i1_hmtx_long_advance_matches_advance` を追加する。
- I2: `crates/sofel-geom/tests/float.rs` に `adr0421_i2_floor_and_hb_roundf_boundary_bit_parity` を追加し、`-0.0`、`+0.0`、`-0.5`、`0.5`、`±1.5`、`2^52` 前後、非正規化数、±Inf、NaN に対するビット一致を確かめる。
- I3: `crates/sofel-read/tests/variation_data.rs` に `adr0421_i3_delta_set_index_map_pair_parity` を追加し、幅 1〜4 バイト、空マップ、範囲外インデックス、`0xFFFF_FFFF` で `map_pair` と `map` の一致を確かめる。
- I4: `crates/sofel-font/tests/var.rs` に `adr0421_i4_item_delta_prepared_mixed_widths` を追加し、1 バイト、2 バイト、および 4 バイト混在、複数 `outer`、ならびに切り詰め行における `HbF32`、`HbF64`、および `Ft` の一致を確かめる。
- I5: `crates/sofel-read/tests/gvar.rs` に `adr0421_i5_shared_points_and_continuous_tuple_scan_boundaries` を追加し、複数ラン共有点、連続スキップ境界、埋め込みと中間のタプル混在、16 バイト未満のデルタ列、および切り詰めデータを確かめる。さらに `crates/sofel-font/tests/var.rs` に `adr0421_shared_points_shrink_across_reused_scratch` を追加し、スクラッチ再利用時に共有点数が減るグリフで `ft_gvar_deltas` と `apply_gvar_hb` が新規スクラッチと一致することを確かめる。
- I6: `crates/sofel-font/tests/var.rs` に `adr0421_i6_ft_gvar_deltas_caches_unprepared_location` を、また `crates/sofel-font/tests/adr0421_allocation.rs` に `adr0421_i6_unprepared_ft_gvar_deltas_allocates_zero_after_warmup` を追加し、未 `prepare` の `Location` でもキャッシュが効き、`prepare` 済みと同じ結果を返し、位置変更時の更新と温め後のゼロ割り当てを満たすことを確かめる。
- 既存の `adr0254_i1_i2_gvar_zero_alloc_matches_reference`、`adr0254_i2_a2_warm_gvar_and_hvar_advance_allocate_zero`、`adr0248_i1_i2_unprepared_and_prepared_location_match_all_queries`、`adr0248_i1_i4_outlines_unprepared_and_foreign_location` でも退行がないことを確かめる。

## トレードオフ

- `item_delta_from_prepared` に `#[inline]` を付けると、`prepared_advance` と `item_delta_prepared_cached` の展開サイズが少し増える一方で、`HVAR item delta cached` と `advance wght=500` の双方で関数呼び出し費用の削減が得られる。
- `FtScratch` に `GvarCacheEntry<Fixed, i32>` を持たせるため、`FtScratch` の構造体サイズが少し増え、初回キャッシュ生成時に 1 本の `Vec<i32>` 確保が発生する。
- `Hmtx::long_advance` は呼び出し側が `num_glyphs` 検査を済ませている前提の補助メソッドであり、単体で `glyph >= num_glyphs` を渡すと末尾メトリクスにフォールバックする点をドキュメントで明示する必要がある。

## 参考文献

- [ADR 0026](0026-harfbuzz-rounding.md)
- [ADR 0049](0049-hvar-advance-cache.md)
- [ADR 0248](0248-defer-variation-store-and-gvar-scalars-in-location.md)
- [ADR 0254](0254-zero-alloc-gvar-streaming-outline-and-cff-accel.md)
- [ADR 0405](0405-decode-glyf-and-gvar-in-batches.md)
- [ADR 0407](0407-lookup-indexes-and-fixed-costs-of-font-queries.md)
