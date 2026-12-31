# ADR 0440: gvar タプル一括スキップ、Location インライン化、および item_delta 走査の高速化

Status: accepted-pending

## 文脈

[ADR 0433](0433-streamline-glyf-load-and-gvar-tuple-streaming.md) までの Wave 4 統合後も、可変 `glyf`/`gvar` フォントでは対 HarfBuzz および対 FreeType のサイクル比が `0.50` を超える 8 項目が残っている。
`origin/main`（`6ff5f3c9`、`fat` LTO、`SOFEL_PAIRED_MS=250`）での対計測では、`RobotoFlex-Variable` で `outline 48px wght=500` が `0.683` HB と `0.555` FT、`outline unscaled wght=500` が `0.669` HB と `0.584` FT、`load 24px wght=500` が `0.588` FT、`location with reference queries wght=499/500` が `0.553` FT だった。
同様に `SourceSerifVariable-Roman` では `outline 48px wght=500` が `0.655` HB、`outline unscaled wght=500` が `0.627` HB、`box wght=500` が `0.638` HB、`advance wght=500` が `0.525` FT にとどまった。

この文書では、既存の出力、境界検査、丸め、およびエラー判定を全ビット一致で保ったまま、プロファイルで特定したホットパスを安全な Rust の範囲で削減する方針を決める。

## 調査した事項

`6ff5f3c9`（変更前の親 `f833c168` と `crates/sofel-read` および `crates/sofel-font` の該当箇所は同一であり、以下の `#L` 行番号は変更前ベース `f833c168` 上の位置を示す）上で `sofel-bench` を `sample` で採取し、対象フォントの `gvar`、`HVAR`、および `avar` 構造とあわせて次の 4 点を確認した。

1. `TupleScanner::next_active`（[`gvar.rs` (sofel-read)](../../crates/sofel-read/src/gvar.rs#L330-L409)）と `hb_tuples`（[`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs#L1232-L1342)）にはタプル走査の固定費が残っている。
   `RobotoFlex-Variable` の `gvar` は全 70,612 タプル中 69,931 件が共有ピークのみ（`index & 0xc000 == 0`）であり、`wght=500` では約 98.7% がスカラー 0 でスキップされるが、`next_active` は 1 タプルずつヘッダ分解と境界検査を実行するため、`outline 48px wght=500` 標本で `ft_deltas_parts` 自己時間が 584 標本（278 + 169 + 137）を占める。
   さらに `ft_deltas_parts` は `I: Iterator<Item = usize>` ごとに 3 通りに単相化され、`tuple_scalar_ft_axes` と `tuple_scalar_hb_axes` は軸ごとに `be::i16_at` で境界検査している。
   一方 `hb_tuples` は [ADR 0433](0433-streamline-glyf-load-and-gvar-tuple-streaming.md) で 1 パス化の対象外だったため依然として `active_tuples` と `HbScratch::active` 経由で `GlyphVariationData::from_offsets` を呼び、`SourceSerifVariable-Roman` の `box wght=500` 標本で `from_offsets` が最多の 286 標本を占める。
   あわせて `hb_glyf::control_box`（[`hb_glyf.rs`](../../crates/sofel-font/src/hb_glyf.rs#L81-L220)）は単純グリフでも `outline_at` で `scratch.stack` の push と pop を行い、`control_box` が参照しない `pp2` から `pp4` まで `design_phantoms` で算出している。

2. `TupleWork::read`（[`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs#L489-L534)）では共有点境界の重複検査と個別点ヘッダの二重読みがある。
   共有点を使う 2 つ目以降のタプルでも毎回 `within(&self.shared)` を再走査し、個別点時は `packed_point_count` と `read_packed_points` で先頭バイトを二重読みしている。
   また `TupleWork::read` と `TupleWork::spread` が呼び出し元へ過度展開されると、`hb_tuples` と `ft_deltas_parts` のコード膨張により `read_packed_deltas_padded` の展開とレジスタ割り当てが阻害される。

3. `Location::new`、`map_float_direction`、および未準備ロケーション時の `item_delta`（[`var.rs`](../../crates/sofel-font/src/var.rs#L905-L1078)、[`var.rs`](../../crates/sofel-font/src/var.rs#L1420-L1505)、[`var.rs`](../../crates/sofel-font/src/var.rs#L3416-L3580)）に反復の固定費が集中している。
   `RobotoFlex-Variable` の `location with reference queries wght=499/500` 標本では `region_scalar<HbF32>`（481）、`Location::new`（230）、`map_float_direction`（211）、`item_delta`（171）、および `malloc` と `free`（約 92）が大半を占める。
   `Location::new` は 4 本の `Vec` を毎回ヒープ確保して `fvar.axes()` を 5 回走査し、`design_location` は `avar.segment_maps()` を 2 回走査して `map_float_direction` で `map.pair(i)` と `16384.0` 除算を何度も繰り返しながら線形探索を 2 回実行している。
   また `item_delta` は列ごとに `data.delta` で行スライスを計算しながら先に `region_scalar` を呼ぶため、デルタが 0 の列でも 13 軸の `Region::axis` 境界検査を行っている。

4. `DeltaSetIndexMap::map_pair`（[`delta_set_index_map.rs`](../../crates/sofel-read/src/delta_set_index_map.rs#L85-L122)）では呼び出しごとに `inner_mask` のビットシフト計算が毎回発生する。

## 実装すること

### 1. gvar タプルの 4 タプル一括スキップ、hb_tuples の 1 パス化、および輪郭周辺整理

- [`gvar.rs` (sofel-read)](../../crates/sofel-read/src/gvar.rs) の `TupleScanner::next_active` 先頭に、`self.remaining >= 4` かつ `self.headers` が 16 バイト以上ある間、4 タプルすべてが共有ピークのみ（`index & 0xc000 == 0`）、4 つの共有スカラーすべてが `is_zero` を満たし、かつ 4 タプルのデータ長合計を加えても `self.bytes.len()` 以下である場合に 4 タプルを一括スキップするループを追加する。
  あわせて通過ヘッダに `0x20` ビットが含まれるかを `saw_private` へ記録し、条件を外れた場合は再走査せず既存の 1 タプルループへ引き継ぐ。
- [`gvar.rs` (sofel-read)](../../crates/sofel-read/src/gvar.rs) に `TupleScanner::remaining_has_private_points(&self) -> bool`（`self.remaining != 0` のとき 4 件一括スキップ付き補助を呼ぶ）と `Tuple::coords(&self) -> &[[u8; 2]]` を追加し、`tuple_scalar_ft_tuple` と `tuple_scalar_hb_tuple` を `coords()` スライス反復にする。
- [`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs) の `hb_tuples` を `active_tuples` と `HbScratch::active` から `Gvar::scan_tuples` と `TupleScanner::next_active` の 1 パス走査へ移行し、`HbScratch::active` フィールドを廃止する。
  `private_any` は HarfBuzz と同じく `!phantom_only` かつ `Listed::All` 到達時に `scanner.saw_private() || scanner.remaining_has_private_points()` で一度だけ遅延判定し、浮動小数点の丸め順を維持する。
- [`hb_glyf.rs`](../../crates/sofel-font/src/hb_glyf.rs) の `outline_at` で単純グリフ時は `scratch.stack` の push と pop を省き、`control_box` 用の `outline_at` 経路では未使用の `pp2` から `pp4` を計算せず `pp1.x` のみ設定する。
- [`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs) の `ft_deltas_parts` と `hb_tuples` で `ends` クロージャを内部型エイリアス `FillEnds<'_>`（`&mut dyn FnMut(&mut Vec<(usize, usize)>)`）で型消去し、`ft_deltas_parts` の `I: Iterator<Item = usize>` による 3 重単相化を統合する（`C: FtCoord` と `O: OriginalPoints<i32>` はジェネリックのまま維持する）。
  あわせて `ft_gvar_deltas_with`、`apply_gvar_ft_phantoms_cached`、および `shared_ft_fixed` の 16 要素スタックコピーと `FtScratch::coords` を廃止し、`ft_deltas_parts` と `apply_ft_phantoms` および `shared_ft_fixed` が `&[Fixed]` のまま座標値を受け取れる内部トレイト `FtCoord` を設ける。

### 2. TupleWork の境界検査省略と展開制御

- [`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs) の `TupleWork` に `shared_within: bool` を持たせ、同一グリフで 2 つ目以降の共有点タプルに対する `within(&self.shared)` 再検査を省く。
- [`gvar.rs` (sofel-read)](../../crates/sofel-read/src/gvar.rs) に `packed_point_header` と `read_packed_points_body` を追加し、`TupleWork::read` の `private` 分岐で先頭バイトの二重読みを省く。
- `read_packed_deltas_padded` に `#[inline]` を付け、`TupleWork::read` と `TupleWork::spread` を `#[inline(never)]` にして `read_packed_deltas_padded` の `TupleWork::read` 内展開を保ちつつ呼び出し元 `hb_tuples` と `ft_deltas_parts` の肥大化を抑える。

### 3. Location::new、avar 写像、および item_delta の高速化

- [`var.rs`](../../crates/sofel-font/src/var.rs) の `Location` に保持する `hb_coords`、`hb_design`、`ft_coords`、`ft_design` を、16 軸以下はヒープ割り当てを行わないインライン配列コンテナ `CoordBuf<T>` へ置き換える（17 軸以上は `Vec<T>` を使用）。
  `Location::new` は `named_instance` 無しで `variations.len() <= 1` のとき `fvar.axes()` を 1 パスで処理する。
- [`avar.rs`](../../crates/sofel-read/src/avar.rs) に `SegmentMap::pairs_raw(&self) -> &'a [[u8; 4]]` を追加し、`finish_design_location` で `avar.segment_maps()` を 1 パス走査して `hb_coords` と `ft_coords` を同時に写像する。
  `map_float_direction` と `map_ft_avar`（および `ft_to_design`）は `pairs_raw()` を 1 パス走査し、重複していた `pair()` 呼び出しと除算を省く。
- [`item_variation.rs`](../../crates/sofel-read/src/item_variation.rs) に `Region::axes_raw(&self) -> &'a [[u8; 6]]` と `ItemVariationData::region_indices(&self) -> &'a [[u8; 2]]` を追加し、`region_scalar` を `axes_raw()` 反復にする。
  `item_delta` は `data.row_layout()` を確認し `PreparedItemData::from_data(&data)` で行スライスを一度だけ取得した上で、列幅ごとのチャンク反復でデルタが 0 の列では `source.scalar(region)` 評価を省略する（領域スカラーは常に有限かつ非負であり加算結果は全ビット一致する）。

### 4. DeltaSetIndexMap のマスク事前計算

- [`delta_set_index_map.rs`](../../crates/sofel-read/src/delta_set_index_map.rs) の `DeltaSetIndexMap` に構築時計算済みの `inner_mask: u32` を保持し、`map_pair` でのマスク算出を省く。

## 見送った案

次の 2 案は実装して `fat` LTO の A/B ペア計測まで実施したが、命令数増を招いたため採用を見送った。

- `read_packed_deltas_padded` で `!zero && n > 8` のランへ 8 要素単位の `packed_deltas` チャンク展開を行う案:
  `n > 8` 用のループ追加により関数が肥大化して `TupleWork::read` へのインライン展開が止まり、`read_packed_deltas_long` として切り出した後も関数呼び出しとチャンク残余分岐により `SourceSerifVariable-Roman` で `+142k` から `+174k` 命令、`RobotoFlex-Variable` でも `+50k` から `+103k` 命令悪化したため、従来の `n <= 8` のみ SIMD 展開する構成を保った。
- `PreparedHvar` と `PreparedVvar` の `advance_map` と `advance_map_ok` を `AdvanceMap` 列挙型へ統合し、`PreparedItemData::row_size` を `usize` へ変更する案:
  構造体サイズ拡大に伴う値渡しコスト増により `advance wght=500` で `SourceSerifVariable-Roman` が `+8.8k` 命令、`RobotoFlex-Variable` が `+5.7k` 命令悪化したため、元の構造体構成を保った。

## 実装しないこと

- `unsafe` コードを追加すること、および `#![forbid(unsafe_code)]` や `#![deny(unsafe_code)]` を外すこと。
- `crates/sofel-read/src/`（テストを含む）で `alloc` または `std` を使用すること。
- `crates/sofel-read/src/cff/`、`crates/sofel-outline/src/cff.rs`、`crates/sofel-shape/`、`crates/sofel-read/src/layout/`、`crates/sofel-raster/`、および `crates/sofel-glyph-render/` を変更すること。
- `item_delta_from_prepared` に密列配列によるゼロ列乗算、8 分岐の幅別分岐、または活性 1 列の追加分岐を入れること（[ADR 0421](0421-specialize-hvar-advance-and-gvar-tuple-scans.md) の禁止事項を維持）。
- 既存公開 API のシグネチャ、戻り値の意味、および境界検査とエラー判定を変えること。

## 型とデータ構造

追加および変更する内部構造は次のとおりである。

```rust
// crates/sofel-font/src/var.rs

const INLINE_AXES: usize = 16;

#[derive(Clone, Debug)]
enum CoordBuf<T: Copy> {
    Inline { data: [T; INLINE_AXES], len: u8 },
    Heap(Vec<T>),
}
```

```rust
// crates/sofel-font/src/var/gvar.rs

#[derive(Clone, Debug, Default)]
struct TupleWork<V> {
    shared: Vec<u32>,
    shared_read: bool,
    shared_within: bool,
    // 既存フィールドは維持
}
```

## 不変条件

- I1: `TupleScanner::next_active` の 4 タプル一括スキップ、`TupleScanner::saw_private` と `remaining_has_private_points`、および `Tuple::coords` を用いたスカラー評価は、全スカラーゼロの 4 タプル連続、4 つ未満の残り、共有領域と埋め込みおよび中間領域の混在、ならびに 4 タプル目を含む途中タプルでのデータ末尾超過において、1 タプル走査と同一の活性タプル列、同一のスカラー、および同一の `ReadError` 判定を返す。
- I2: 1 パス版 `hb_tuples` と簡略化後の `hb_glyf::control_box` は、`Listed::All` のみ、先頭 `Listed::All` の後に `Listed::Private` または非活性 `0x2000` タプルが続く場合、全点共有点と部分共有点、単純と複合グリフ、および予算超過において、変更前および HarfBuzz と全ビット一致する `GlyphExtents`、`Rect`、およびエラーを返す。
- I3: `packed_point_header` と `read_packed_points_body`、および `TupleWork::read` の `shared_within` 境界キャッシュは、個別点の全点指定（`count == 0`）、1 から 2 バイト点番号、共有点から全点と個別点と縮小共有点への遷移、9 から 64 要素の混在デルタランと 16 バイト未満末尾、および範囲外点番号や末尾切り詰めにおいて、変更前と同一の点番号、デルタ列、およびエラー判定を返す。
- I4: `CoordBuf` 併用 `Location::new`（16 軸以下と 17 軸以上）、1 パス `avar` 写像（`map_float`、`unmap_float`、`map_ft_avar`）、デルタ 0 スキップ版 `item_delta`、および `DeltaSetIndexMap::map_pair` は、既定位置、名前付きインスタンス、重複軸タグ、単調および非単調な重複端点付き `avar`、`HVAR` の外れ値、および負やゼロを含む 1 から 4 バイト幅のデルタ行において、変更前の全メソッド出力と全ビット一致し、16 軸以下の `Location::new` はヒープ割り当てを行わない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 共有ゼロスカラー 5 件後に活性タプル、および 4 件目の `size` 超過を持つ `gvar` | 活性タプルはすべて一致し、4 件目超過時は `Err(ReadError::InvalidValue)` を返す | I1 |
| `Listed::All` の後に非活性 `0x2000` タプルまたは `Listed::Private` が続くグリフの `hb_tuples` と `control_box` | 浮動小数点丸めを含め変更前および HarfBuzz と全ビット一致する | I2 |
| 共有点 2 タプル合算、範囲外共有点、共有点縮小連続、9 から 64 要素の混在デルタランと 16B 未満入力 | `ft_deltas_at_points` と `read_packed_deltas_padded` が変更前と一致し、不正点番号を拒否する | I3 |
| 13 軸と 17 軸フォントの `Location::new`、重複端点 `avar`、0 列混在 `HVAR` での `item_delta` と `map_pair` | 全座標、デルタ、送り幅が変更前と一致し、16 軸以下の `Location::new` が 0 割り当てとなる | I4 |

## 受けいれ条件

- A1: 「テスト設計」の試験、変更対象クレート（`sofel-read`、`sofel-font`、`sofel-outline`）の全試験、`cargo fmt --check`、`cargo clippy`、`scripts/check-deps.sh`、`scripts/check-test-names.sh`、`scripts/ci/count-test-skips.sh`（0 件）、`scripts/check-capi.sh`、および `adr-guard` の全検査が通る。
- A2: `fat` LTO（`codegen-units=1`、`panic=abort`）ビルドで `sofel-bench --once` の全一致検証が通り、`RobotoFlex-Variable` と `SourceSerifVariable-Roman` の対象 `outline`、`load`、`box`、`advance`、`location` 項目について `6ff5f3c9` との対計測で改善が確認できる。

## テスト設計

- I1: [`crates/sofel-read/tests/gvar.rs`](../../crates/sofel-read/tests/gvar.rs) に `adr0440_i1_four_tuple_skip_and_private_scan_boundaries` を追加し、8 タプル構成（共有ゼロ 5 件、活性共有 1 件、非活性 `0x2000` 含む後続 2 件）、4 タプル混在構成（共有ゼロ 3 件、埋め込み `0x8000` 1 件）、4 件目データ超過でのエラー判定、`Tuple::coords`、および `remaining_has_private_points` を確かめる。
- I2: [`crates/sofel-font/tests/var.rs`](../../crates/sofel-font/tests/var.rs) に `adr0440_i2_single_pass_hb_tuples_and_control_box_parity` を追加し、`Listed::All` の後に `Listed::Private` および非活性 `0x2000` タプルが続くグリフと複合グリフについて、`apply_gvar_hb` の `hb_pts[0]` 座標一致、`glyf_extents_with_scratch` と `varied_glyf_control_box` の `is_some` 判定、および予算超過時の `Err(GvarError::BudgetExceeded)` を確かめる。
- I3: [`crates/sofel-read/tests/gvar.rs`](../../crates/sofel-read/tests/gvar.rs) に `adr0440_i3_packed_deltas_long_runs_and_short_tail` を追加し、長さ 9、16、17、64 の混在ランおよび 16 バイト未満入力での `read_packed_deltas_padded` と `PackedDeltas` の一致と切り詰め時の `None` を確かめる。
  また [`crates/sofel-font/tests/var.rs`](../../crates/sofel-font/tests/var.rs) に `adr0440_i3_tuple_work_shared_within_cache_boundaries` を追加し、共有点を使う 2 タプル合算、`count = 4` での範囲外 `Err(GvarError::InvalidData)`、および共有点が縮小する別グリフでの同じ `FtScratch` 再利用を確かめる。
- I4: [`crates/sofel-font/tests/var.rs`](../../crates/sofel-font/tests/var.rs) に `adr0440_i4_location_avar_onthefly_and_index_map_parity` を追加し、17 軸構成での名前付きインスタンスと重複 `wght` タグ指定、重複端点（`-1`、`1`）を持つ恒等 `avar` での `map_float` と `unmap_float`、ゼロ列混在 `HVAR` での `unprep` と `prep` の `item_delta<HbF32>` と `item_delta<Ft>` 一致、および `format 0`（`width 4`、`inner_bits 16`、`0xFFFF_FFFF` 含む）の `DeltaSetIndexMap::map_pair` を確かめる。
  また [`crates/sofel-font/tests/adr0440_allocation.rs`](../../crates/sofel-font/tests/adr0440_allocation.rs) に `adr0440_i4_location_new_inline_allocates_zero` を追加し、13 軸構成での `Location::new` ゼロヒープ割り当てを確かめる。

## 計測結果

`6ff5f3c9`（基準）と本実装（`fat` LTO、`codegen-units=1`、`panic=abort`、`SOFEL_PAIRED_MS=250`、出力 TSV は `adr0440-var.tsv`、load average は計測開始時 `8.90 9.00 9.00`、終了時 `11.16 9.44 9.15`）のペア計測結果は次のとおりである。

| フォント | 項目 | 基準 cyc | 変更後 cyc | cyc 差 | 基準 insns | 変更後 insns | insns 差 | FT 比 (前 -> 後) | HB 比 (前 -> 後) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| RobotoFlex-Variable | outline 48px wght=500 | 1760796 | 1612914 | -8.4% | 8847245 | 8195555 | -7.4% | 0.555 -> 0.508 | 0.683 -> 0.617 |
| RobotoFlex-Variable | outline unscaled wght=500 | 1726113 | 1572623 | -8.9% | 8701797 | 8050331 | -7.5% | 0.584 -> 0.532 | 0.669 -> 0.607 |
| RobotoFlex-Variable | load 24px wght=500 | 1679229 | 1507730 | -10.2% | 8787383 | 8168049 | -7.0% | 0.588 -> 0.525 | - |
| RobotoFlex-Variable | box wght=500 | 1572020 | 1643406 | +4.5% | 8602421 | 8688320 | +1.0% | - | 0.366 -> 0.384 |
| RobotoFlex-Variable | advance wght=500 | 45561 | 45452 | -0.2% | 277688 | 274122 | -1.3% | 0.325 -> 0.324 | 0.220 -> 0.221 |
| RobotoFlex-Variable | location wght=500 | 969 | 731 | -24.6% | 6132 | 4456 | -27.3% | - | - |
| RobotoFlex-Variable | location w/ ref queries wght=499/500 | 1899 | 1247 | -34.3% | 11559 | 7999 | -30.8% | 0.553 -> 0.363 | 0.333 -> 0.215 |
| RobotoFlex-Variable.ttf | HVAR item delta copied font | 790139 | 451820 | -42.8% | 4462946 | 2642944 | -40.8% | - | - |
| SourceSerifVariable-Roman | outline 48px wght=500 | 1959219 | 1964239 | +0.3% | 9399560 | 9322826 | -0.8% | 0.417 -> 0.416 | 0.655 -> 0.648 |
| SourceSerifVariable-Roman | outline unscaled wght=500 | 1881870 | 1855441 | -1.4% | 9040707 | 8964423 | -0.8% | 0.437 -> 0.433 | 0.627 -> 0.612 |
| SourceSerifVariable-Roman | load 24px wght=500 | 1734518 | 1731785 | -0.2% | 9073155 | 9002531 | -0.8% | 0.423 -> 0.423 | - |
| SourceSerifVariable-Roman | box wght=500 | 1681923 | 1690506 | +0.5% | 8113155 | 8075996 | -0.5% | - | 0.638 -> 0.632 |
| SourceSerifVariable-Roman | advance wght=500 | 42883 | 43084 | +0.5% | 239219 | 237788 | -0.6% | 0.525 -> 0.528 | 0.289 -> 0.291 |
| SourceSerifVariable-Roman | location w/ ref queries wght=499/500 | 493 | 346 | -29.8% | 2898 | 1770 | -38.9% | 0.351 -> 0.248 | 0.183 -> 0.128 |
| SourceSerifVariable-Roman.ttf | HVAR item delta copied font | 105804 | 97406 | -7.9% | 729862 | 655477 | -10.2% | - | - |

## トレードオフ

- `Location` に `CoordBuf<T>` を持たせると `Location` のスタックサイズが増えるが、16 軸以下の可変フォントで毎回の 4 本の `Vec` 確保と解放（`malloc` と `free`）をなくせる。
- `hb_tuples` の `remaining_has_private_points` は活性タプルがあり `!phantom_only` かつ `Listed::All` に到達したときだけ残余ヘッダを走査する。
  活性タプルが `Listed::All` で始まる比率が高い `RobotoFlex-Variable` の `box wght=500` では、この追加ヘッダ走査により `1,572,020 -> 1,643,406` サイクル（`+4.5%`）、`8,602,421 -> 8,688,320` 命令（`+1.0%`）増えるが、対 HarfBuzz サイクル比は `0.366 -> 0.384` と `0.50` 未満を十分に保ち、非目標の `HbScratch::active` 廃止と 1 パス走査統合を優先できる。

## 参考文献

- [ADR 0026](0026-harfbuzz-rounding.md)
- [ADR 0421](0421-specialize-hvar-advance-and-gvar-tuple-scans.md)
- [ADR 0433](0433-streamline-glyf-load-and-gvar-tuple-streaming.md)
