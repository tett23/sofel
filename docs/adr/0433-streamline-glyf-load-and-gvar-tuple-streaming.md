# ADR 0433: glyf 輪郭ロードのテーブル再利用と gvar タプル走査の 1 パス化

Status: accepted-pending

## 文脈

可変フォントの輪郭取得と描画において、`outline 48px`、`outline unscaled`、および `load 24px` の対 FT 比および対 HB 比が目標の 0.50 を超えて残っている。
[ADR 0421](0421-specialize-hvar-advance-and-gvar-tuple-scans.md) の後にセッション内の一時記録として採取した `adr0421-var2.tsv` では、`RobotoFlex-Variable`（`wght=500`）の `outline 48px` が HB 比 0.64 / FT 比 0.53、`outline unscaled` が HB 比 0.62 / FT 比 0.56、`load 24px` が FT 比 0.58 にとどまる。
同様に `SourceSerifVariable-Roman`（`wght=500`）の `outline 48px` は HB 比 0.67、`outline unscaled` は HB 比 0.63 である。
なお、`adr0421-var2.tsv` は [ADR 0419](0419-reuse-glyph-scratch-in-hb-extents.md) より前の基準であるため、`box wght=500` の後続比較では同 ADR の `GlyphScratch` 再利用による削減分（`-43.9%` と `-53.5%`）が合算される点に注意が必要である。

この文書では、既存の出力、エラー順、および境界検査を全ビット一致で保ったまま、安全な Rust の範囲で三つのホットパスから反復ごとの重複処理を取り除く方針を決める。

## 調査した事項

対象クレートのソースコードを確認し、次の三つの箇所にグリフ単位および点単位の不要な処理が残っていることを確かめた。

1. `Outlines::load_base`（[`lib.rs`](../../crates/sofel-outline/src/lib.rs)）は、`Outlines::draw_streaming` と異なり、`Outlines::new` で構築済みの `self.glyf` と `(self.has_hvar, self.has_vvar)` を渡さず `load_glyf` 経由で `load_glyf_with_coords` を呼ぶため、毎グリフ `glyf_tables`（`Loca::new` と `font.table` 探索）と `metric_var_tables` をやり直している。
   さらに `Outlines::load` と `Outlines::ft_glyph_metrics` は `self.has_varc` が `false` のときも毎回 `VARC` テーブルを探索している。
2. `Context::gvar_deltas`、`ft_deltas_parts`、および `TupleWork::spread`（[`lib.rs`](../../crates/sofel-outline/src/lib.rs)、[`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs)）では、IUP 補間の点ごとにクロージャを呼び出し、`points.get(index).or_else(|| phantoms.get(...))` と 16.16 への左シフトを毎回実行している。
   さらに、`Context::vary_phantoms` は `!ctx.native_metrics`（`draw_simple_streaming` を含む非ネイティブヒント経路）で後続が参照しない幻の点 `pp2` から `pp4` まで毎回更新している。
3. `GlyphVariationData::from_offsets` と `ft_deltas_parts`（[`gvar.rs` (sofel-read)](../../crates/sofel-read/src/gvar.rs)、[`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs)）では、1 パス目で活性タプルを `FtScratch::active` の `Vec<(TupleAt, Option<i32>)>` に積み直し、2 パス目で `visited_data` と `tuple_visited` によりバイト列および埋め込みまたは中間領域タプルを再スライスしている。
   このため、`FtScratch::active` への中間格納とタプルヘッダおよびデータ境界の二重走査が毎グリフ発生する。

## 実装すること

### 1. `Outlines::load_base` での構築済みテーブル再利用

- `load_glyf_with_coords` からテーブルと `(has_hvar, has_vvar)` を受け取る内部関数 `load_glyf_with_tables` を切り出し、`Outlines::load_base` の `Format::Glyf` 分岐が `self.glyf?` と `(self.has_hvar, self.has_vvar)` を直接渡す。
- `Outlines::load` と `Outlines::ft_glyph_metrics` で `self.has_varc` が `false` の場合は `VARC` テーブル探索を行わない。

### 2. 点スライスの直接渡しと非ネイティブ時の `pp1.x` 限定更新

- [`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs) に元の点配列の取得を抽象化する内部トレイトを設け、`TupleWork::spread` および `ft_deltas_parts` が `(&[sofel_geom::Point], &[sofel_geom::Point; 4])` を直接受け取れるようにする。
- `sofel-font` に `Instance::ft_gvar_deltas_points` と `gvar::ft_deltas_at_points` を追加して [`unmapped.txt`](../../crates/sofel-capi/unmapped.txt) に登録し、`Context::gvar_deltas` は既存の `original` クロージャを廃止して直接点スライス版を呼ぶ。
- `TupleWork::spread` の IUP 補間では、輪郭終端 `last < points.len()` の通常輪郭に対して `&points[..=last]` を輪郭単位で切り出し、実際に補間する点の座標だけ 16.16 へ左シフトする（範囲外時のフォールバックは `#[cold] #[inline(never)]` に分離する）。
- `Context::vary_phantoms`（`draw_simple_streaming` を含む呼び出し）、`vary_empty_phantoms`、および `load_composite` の幻の点更新では、`!ctx.native_metrics` のときに幻の点 `pp1` の x 座標（`pp1.x`）だけを更新する。

### 3. `gvar` タプル走査の 1 パス化

- `#![no_std]` を宣言し、ライブラリ本体とテストの双方で `alloc` および `std` を使用しない（`scripts/deps.txt` の `!no_alloc` 規則に従う）`sofel-read` の `Gvar` に、1 パス走査用の `Gvar::scan_tuples`、走査器 `TupleScanner::next_active`、および戻り値型別名 `ActiveTuple` を追加する。
- `TupleScanner::next_active` は共有点リストの解析、タプルヘッダ走査、共有または埋め込みおよび中間領域のスカラー評価、ゼロスカラーのスキップ、ならびに非ゼロスカラータプルのデータ切り出しを 1 パスで行い、クロージャによる全件回収や再スライスを省く。
- `Gvar::try_for_each_tuple` は `scan_tuples` と `next_active` を包む試験済みラッパとして提供する。
- `ft_deltas_parts` は `FtScratch::active` フィールドと `active_tuples` 呼び出しを廃止して `Gvar::scan_tuples` および `TupleScanner::next_active` から直接 `TupleWork::read` とデルタ加算へ流す。
- 既存の `GlyphVariationData::from_offsets` と `active_tuples`（および `HbScratch::active`）を用いる `hb_tuples` 経路の振る舞いは維持する。

## 実装しないこと

- `#![forbid(unsafe_code)]` や `#![deny(unsafe_code)]` を外すこと、および新しい `unsafe` コードを追加すること。
- `crates/sofel-read/src/`（テストコードを含む）で `alloc` または `std` を使用すること。
- `Instance::ft_gvar_deltas` や `gvar::ft_deltas_at` など既存公開関数のシグネチャと出力の意味を変えること。
- PR #655、#656、#657 の変更対象に触れること。

## 不変条件

- I1: `Outlines::load_base`（`glyf`）は、`HVAR` と `VVAR` の有無、`VARC` の有無、単純と複合の区別、既定と可変の位置、および `glyf` と `loca` の欠落を含む全入力で変更前と同一の輪郭、`CBox`、`overlap`、およびエラーを返す。
- I2: `ft_gvar_deltas_points` と `ft_deltas_at_points` は、IUP 補間が発生する輪郭、輪郭先頭と末尾を跨ぐ折り返し、32768 付近で左シフトがラップする座標、および幻の点を含む `count` において既存のクロージャ版（`ft_gvar_deltas` と `ft_deltas_at`）と全ビット一致する。
- I3: `!ctx.native_metrics` 時の `vary_phantoms`（`draw_simple_streaming` を含む）が `pp1.x` だけを更新する場合でも、非ネイティブの `Outlines::draw` と `Outlines::load` の輪郭出力、`CBox`、`overlap`、およびネイティブヒント時（`load_truetype_v40`）の有効な輪郭と正の送り幅は維持される。
- I4: `Gvar::scan_tuples`、`TupleScanner::next_active`、`Gvar::try_for_each_tuple`、および 1 パス版 `ft_deltas_parts` は、ゼロスカラータプルのスキップ、共有ピークのみと埋め込みピークおよび中間領域の混在、全点と共有点と個別点の混在、温め後のゼロヒープ割り当て、ならびに範囲外や末尾切り詰めデータおよび `count < 4` に対するエラー判定で変更前と一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `HVAR` と `VVAR` の有無を切り替えた可変 `glyf` フォントと `glyf` 欠落フォントでの `Outlines::load` と `Outlines::draw` | 単発 `sofel_outline::load` および `Outlines::draw` と全ビット一致し、`glyf` 欠落時は `NoGlyphData` を返す | I1 |
| 輪郭末折り返し IUP と `x = 32768` 付近座標を含む `ft_gvar_deltas_points` と `ft_deltas_at_points` | 既存のクロージャ版 `ft_gvar_deltas` と `ft_deltas_at` に一致する | I2 |
| 非ネイティブヒントでの `Outlines::draw` と `Outlines::load` およびネイティブヒントでの `load_truetype_v40` | 非ネイティブの `draw` と `load` が一致し、`load_truetype_v40` が空でない点列、`advance > 0`、および `x_max > x_min` の `CBox` を返す | I3 |
| ゼロスカラーのみ、共有と埋め込みと中間の混在、末尾切り詰めデータ、空グリフ、および `count < 4` の `gvar` | 空と範囲外グリフは `Ok(false)`、全ゼロスカラーは `Ok(true)` と 0 デルタ、末尾切り詰めと非空の `count = 3` は `Err` を返し、温め後は 0 割り当てとなる | I4 |

## 受けいれ条件

- A1: 「テスト設計」の試験、変更対象クレート（`sofel-read`、`sofel-font`、`sofel-outline`）の全試験、`cargo fmt --check`、`cargo clippy`、`scripts/check-deps.sh`、`scripts/check-test-names.sh`、`scripts/ci/count-test-skips.sh`（0 件）、`scripts/check-capi.sh`、および `adr-guard` の全検査が通る。
- A2: `fat` LTO（`codegen-units=1`、`panic=abort`）ビルドで `sofel-bench --once` の全一致検証が通り、`outline 48px`、`outline unscaled`、`load 24px`、既定位置の `load 12px`（`load 12px wght=500` は対象外）、`box wght=500`、`advance wght=500`、および `HVAR item delta` を計測したうえで、`outline 48px`（`RobotoFlex-Variable` で命令数 `-1.1%`、`SourceSerifVariable-Roman` で `-1.8%`）、`outline unscaled`（`-0.5%`、`-1.0%`）、および `load 24px`（`-5.3%`、`-7.8%`）の命令数改善が確認できる（なお `adr0421-var2.tsv` は [ADR 0419](0419-reuse-glyph-scratch-in-hb-extents.md) 以前の基準であるため `box wght=500` の削減には同 ADR の効果を含み、`RobotoFlex-Variable` では測定負荷に伴う `+7%`〜`+8%` のサイクル数揺れを観測している）。

## テスト設計

- I1: [`crates/sofel-outline/tests/outline.rs`](../../crates/sofel-outline/tests/outline.rs) に `adr0433_i1_load_base_reuses_tables_and_matches_hvar_vvar` を追加し、`HVAR` と `VVAR` の有無および複合グリフを含む可変フォントで `Outlines::load` が単発 `sofel_outline::load` および `Outlines::draw` と一致し、`glyf` 欠落時に `NoGlyphData` を返すことを確かめる。
- I2: [`crates/sofel-font/tests/var.rs`](../../crates/sofel-font/tests/var.rs) に `adr0433_i2_ft_gvar_deltas_points_matches_closure_and_iup_wrap` を追加し、IUP 折り返し、幻の点を含む `count`、および 16.16 シフトのラップ座標で `ft_gvar_deltas_points` と `ft_deltas_at_points` がクロージャ版と一致することを確かめる。
- I3: [`crates/sofel-outline/tests/outline.rs`](../../crates/sofel-outline/tests/outline.rs) に `adr0433_i3_non_native_vary_phantoms_matches_draw_and_native_hinting` を追加し、非ネイティブの `Outlines::draw` と `Outlines::load` の一致と、`load_truetype_v40` が空でない点列、`advance > 0`、および `x_max > x_min` の `CBox` を返すことを確かめる。
- I4: [`crates/sofel-read/tests/gvar.rs`](../../crates/sofel-read/tests/gvar.rs) に `adr0433_i4_single_pass_gvar_tuple_scan_boundaries` を追加し、`Gvar::try_for_each_tuple` に対して共有ゼロスカラー飛ばし、共有非ゼロ（個別点フラグ付き）、共有と中間、埋め込みと中間のゼロスカラー飛ばし、空と範囲外グリフの `Ok(false)`、および末尾切り詰めデータの `Err` を確かめる。
- I4: [`crates/sofel-font/tests/var.rs`](../../crates/sofel-font/tests/var.rs) に `adr0433_i4_single_pass_ft_gvar_deltas_parity_and_errors` を追加し、空グリフ（`count = 4`）の `Ok(false)`、共有飛ばしと共有・中間活性と埋め込み・中間飛ばしの非ゼロデルタ、全ゼロスカラーの `Ok(true)` と 0 デルタ、および非空グリフの `count = 3` に対する `Err(GvarError::InvalidData)` を確かめる。
- I4: [`crates/sofel-font/tests/adr0433_allocation.rs`](../../crates/sofel-font/tests/adr0433_allocation.rs) に `adr0433_i4_single_pass_ft_gvar_deltas_allocates_zero_after_warmup` を追加し、温め後の `ft_gvar_deltas_points` がゼロヒープ割り当てとなることを確かめる。

## トレードオフ

- `Gvar::scan_tuples` と `TupleScanner::next_active` は検証と走査を 1 パスに統合するため、後続タプルのヘッダやデータ長が破損していた場合に先行する正常タプルを返した後にエラーを返す。
  `ft_deltas_parts` は元々 1 番目のタプルから出力バッファを破壊的に更新し、エラー時に呼び出し側が結果を破棄する契約であるため、既存のエラー契約と矛盾しない。
- `sofel-font` に点スライス専用の公開補助関数 `ft_gvar_deltas_points` と `ft_deltas_at_points` を追加するため、[`unmapped.txt`](../../crates/sofel-capi/unmapped.txt) への 2 行追記が必要になる。

## 参考文献

- [ADR 0254](0254-zero-alloc-gvar-streaming-outline-and-cff-accel.md)
- [ADR 0405](0405-decode-glyf-and-gvar-in-batches.md)
- [ADR 0419](0419-reuse-glyph-scratch-in-hb-extents.md)
- [ADR 0421](0421-specialize-hvar-advance-and-gvar-tuple-scans.md)
