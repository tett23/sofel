# ADR 0448: gvar 全点タプル走査の直接加算化と glyf 輪郭およびバウンディングボックス経路の最適化

Status: accepted-pending

## 文脈

[ADR 0446](0446-streamline-glyf-decode-gvar-loops-and-hvar-advance.md) を取り込んだベースライン `42f70e5d`（`3971fe92` でも対象コード同一）において、FreeType との公平比較はすべてサイクル比 `0.50` 以下へ到達した。
しかし、可変 `glyf` フォント 2 種の `wght=500` 条件では、対 HarfBuzz でサイクル比 `0.50` を超える 5 項目のみが非シェーピング領域に残っている。

`42f70e5d` の `fat` LTO 計測（`codegen-units=1`、`panic=abort`、`SOFEL_PAIRED_MS=250`、負荷平均 `4.51 5.01 5.46` から `3.93 4.83 5.38`）では、`SourceSerifVariable-Roman` の `box wght=500` が `1,642,248` cyc（`8,055,546` insn、対 HarfBuzz `2,664,163` cyc で `0.616`）、`outline 48px wght=500` が `1,864,975` cyc（`8,615,974` insn、対 HarfBuzz `3,010,810` cyc で `0.619`）、`outline unscaled wght=500` が `1,788,169` cyc（`8,265,390` insn、対 HarfBuzz `3,011,874` cyc で `0.594`）であった。
同様に `RobotoFlex-Variable` では `outline 48px wght=500` が `1,503,860` cyc（`7,570,925` insn、対 HarfBuzz `2,580,116` cyc で `0.583`）、`outline unscaled wght=500` が `1,471,650` cyc（`7,432,149` insn、対 HarfBuzz `2,574,478` cyc で `0.572`）である。

これら 5 項目の差分を解消するため、出力値、丸め、境界検査、およびエラー判定を全ビット一致で保ったまま、純粋な安全な Rust の範囲で残余ホットパスを削減する設計を定める。

## 調査した事項

`42f70e5d` 上の該当箇所（以下で示す行アンカーはいずれも `42f70e5d` 基準）とあわせて、macOS `sample` プロファイル、対象フォントの `glyf` と `gvar` 構造解析、およびローカル HarfBuzz リポジトリの `harfbuzz/src/OT/glyf/glyf.hh` と `harfbuzz/src/hb-ot-var-gvar-table.hh` を比較し、次の 5 点を確かめた。

1. `hb_tuples`（[`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs#L1356-L1476)）および `ft_deltas_parts`（[`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs#L1568-L1658)）は、全点適用タプル（`Listed::All`）でも `TupleWork::read`（[`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs#L596-L642)）経由で `work.xs` と `work.ys` へ一度全デルタを展開している。
HarfBuzz 本体は `decompile_deltas_add_to_points`（`harfbuzz/src/hb-ot-var-gvar-table.hh` の 694 行から 767 行、および 867 行から 877 行）を持ち、全点適用かつプライベート点番号なしのタプルでは中間配列を書かずゼロランを完全スキップして直接座標へ加算し、境界計測でも `points_aggregator_t`（`harfbuzz/src/OT/glyf/glyf.hh` の 452 行から 464 行）で点列を収集している。
対象フォントの実態を計測したところ、`SourceSerifVariable-Roman` の `axis 0 > 0` 活性タプル 1,428 件のうち 1,369 件（95.9%）、`RobotoFlex-Variable` では 932 件のうち 763 件（81.9%）が全点適用タプルであり、さらに活性デルタランの中にゼロランがそれぞれ 4,167 件（9,801 デルタ）および 2,759 件（7,965 デルタ）存在する。
その結果、`SourceSerifVariable-Roman` の `box wght=500` 標本（総 2,216 標本）では `hb_tuples` が 299 標本と `TupleWork<f32>::read` が 223 標本、`outline 48px wght=500` 標本では `TupleWork<i32>::read` が 258 標本、`RobotoFlex-Variable` の `outline 48px wght=500` 標本では `TupleWork<i32>::read` が 343 標本を占めている。

2. `TupleScanner::next_active`（[`gvar.rs` (sofel-read)](../../crates/sofel-read/src/gvar.rs#L391-L525)）の 4 タプル一括スキップと `Gvar::scan_tuples`（[`gvar.rs` (sofel-read)](../../crates/sofel-read/src/gvar.rs#L219-L272)）の共有点読込みに命令展開の損失がある。
`next_active` の 4 タプルスキップループは 16 バイトチャンクを 16 個の個別バイト束縛で分解しているため、AArch64 の逆アセンブルで 16 命令の `ldrb`、12 命令の `orr`、8 命令の `rev16` が毎回発行され、`RobotoFlex-Variable`（全 70,612 タプル、681 件の中間領域タプルはすべて他軸が 0 の非活性）の `outline 48px wght=500` 標本で `ft_deltas_parts` 内の `next_active` 箇所（[`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs#L1592)）が 277 標本以上を占めている。
加えて、`scan_tuples` は共有点番号 0（全点番兵）が `SourceSerifVariable-Roman` で 1,426 件中 1,406 件、`RobotoFlex-Variable` で 939 件中 838 件を占めるにもかかわらず毎回 `PackedPoints::parse`（[`gvar.rs` (sofel-read)](../../crates/sofel-read/src/gvar.rs#L1092-L1137)）を呼び、また `tuple_scalar_ft_tuple`（[`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs#L249-L303)）の中間領域分岐は後続軸が `coord == 0` かつ `peak != 0` で 0 が確定するタプルに対しても先行軸で `mul_div` を実行している。

3. `hb_glyf::outline_at`（[`hb_glyf.rs`](../../crates/sofel-font/src/hb_glyf.rs#L163-L222)）と `hb_glyf::pushed_composite_at`（[`hb_glyf.rs`](../../crates/sofel-font/src/hb_glyf.rs#L225-L327)）は非利用メトリクス読込みと単位変換乗算を繰り返している。
`SourceSerifVariable-Roman` は全 1,431 グリフのうち複合グリフが 842 件あり、走査全体で単純グリフ訪問 2,096 回と複合子要素 1,721 回を通過する。
現行の `outline_at` は `USE_MY_METRICS` を持たない子要素でも `font.metrics.bearing(glyph)` を呼び、`pushed_composite_at` は `!component.has_scale()` の子要素でも 4 回の `16384.0` 除算と点ごとの 4 回の `f32` 乗算を実行している。
さらに `outline_at` の `scratch.outline.extend(scratch.simple.points().map(...))` はインライン展開されず `extend_trusted` 呼び出しが `box wght=500` 標本で 69 標本、`extend_from_slice(&design)` へ置き換え可能な `extend(design)` 経由の複製が 18 標本を占める。

4. `SimpleHeader::read_flags`（[`glyf.rs`](../../crates/sofel-read/src/glyf.rs#L263-L320)）および `glyf_coordinates`（[`aarch64.rs`](../../crates/sofel-simd/src/aarch64.rs#L692-L760)）に末尾と繰り返しの呼び出し損失が残っている。
`SourceSerifVariable-Roman` の単純グリフ 586 件にはフラグ繰り返し（すべて `count <= 8`）が 728 回出現するが、`read_flags` の繰り返し充填分岐は `if count > 8 || out.len() < 8` の形で `fill`（外部 `memset` スタブ）へ繋がるコードパスを残している。
また `glyf_coordinates` は `Y` 軸座標がグリフデータ末尾に位置するため、ほぼすべての単純グリフ訪問の最終 4 点グループで残余バイトが 8 バイト未満となり、`#[inline(never)]` の `tail` 関数（[`aarch64.rs`](../../crates/sofel-simd/src/aarch64.rs#L703-L721)）を毎回呼び出している。

5. `Context::vary_points`（[`lib.rs` (sofel-outline)](../../crates/sofel-outline/src/lib.rs#L423-L442)）および `place_component`（[`lib.rs` (sofel-outline)](../../crates/sofel-outline/src/lib.rs#L2431-L2498)）に不要な飽和減算と平坦化反復子がある。
`load_simple` は常に `pp1_x = 0` で `vary_points` を呼ぶが、`vary_points` は AArch64 ベクトル化ループ内で全点に対して `sqsub.4s`（`saturating_sub(0)`）を発行している。
また `place_component` の平行移動ループは `s.points.get_mut(base..).into_iter().flatten()` を用いており、`SourceSerifVariable-Roman` の `outline 48px wght=500` 標本で `load_composite` が 185 標本、`vary_points` が 196 標本（`load_simple` 内 142 標本と `draw_simple_streaming` 内 54 標本）を占めている。

## 実装すること

### 1. 全点 `gvar` デルタの直接デコードと加算（`sofel-read` および `sofel-font`）

- [`gvar.rs` (sofel-read)](../../crates/sofel-read/src/gvar.rs) に、指定点数のパック済み `gvar` デルタを `work.xs` および `work.ys` を介さずゼロラン、8 ビットラン、16 ビットランの各コールバックへ直接渡す `#![no_std]` 補助関数 `visit_packed_deltas` を追加する。
  各ランの入力長検証はコールバック呼び出し前に `split_at_checked` で行い、既存の `read_packed_deltas_padded` と同一の切り詰めエラー判定を保つ。
- [`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs) の `hb_tuples` で、全点適用タプル（`!private` かつ共有点が全点、または `private` かつ先頭点数が 0）では `TupleWork::read` を呼ばず `visit_packed_deltas` により `working`（または `private_any` 時は `pending`）へ `delta * scalar` を直接加算し、ゼロランでは添字のみを進めて書き込みと浮動小数点演算を省略する。
- 同 `ft_deltas_parts` でも全点適用タプル（`sums.is_empty()` かつ `small` 時は `sums` を X 軸で `extend` して Y 軸のゼロランを完全スキップし、後続タプルでは両軸のゼロランをスキップして `sums` へ直接 `wrapping_add` する）に `visit_packed_deltas` を適用し、`TupleWork::read` と `work.xs` および `work.ys` への書き込みを省く。

### 2. `gvar` タプル走査とスカラー計算の高速化（`sofel-read` および `sofel-font`）

- [`gvar.rs` (sofel-read)](../../crates/sofel-read/src/gvar.rs) の `TupleScanner::next_active` と `scan_remaining_private_points` の 4 タプル一括スキップで、16 バイトチャンクを 16 個の個別バイトではなく 2 個のビッグエンディアン `u64`（`u64::from_be_bytes`）として読み込み、ビット演算で非共有判定、プライベート点判定、共有索引抽出、およびサイズ加算を行う。
- 同 `Gvar::scan_tuples` で共有点先頭バイトが `0x00`（全点番兵）のときは `PackedPoints::parse` を呼ばずに全点番兵を返し、`PackedPoints::parse` に `#[inline]` を付与する。
- [`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs) の `tuple_scalar_ft_tuple` 中間領域分岐で、`mul_div` を実行する前に `peak != 0` かつ `coord == 0` の軸がないかを確認して不要な除算を省く。

### 3. `hb_glyf` の非利用メトリクス省略と無拡縮子要素の高速化（`sofel-font`）

- [`hb_glyf.rs`](../../crates/sofel-font/src/hb_glyf.rs) の `outline_at` に `need_metrics: bool` を追加し、`control_box` からは `true`、[`pushed_composite_at`](../../crates/sofel-font/src/hb_glyf.rs) の子要素呼び出しからは `component.flags & USE_MY_METRICS != 0` を渡して、`!need_metrics` の子要素では `font.metrics.bearing(glyph)` の読込みを省く。
- `pushed_composite_at` で `!component.has_scale()` のときは 4 回の `16384.0` 除算と点ごとの 4 回の乗算を行わず、`dx == 0.0 && dy == 0.0` なら点ループ自体を省略し、それ以外は `point[0] += dx; point[1] += dy;` に限定し、親の幻の点追記には `extend_from_slice` を用いる。
- [`glyf_points.rs`](../../crates/sofel-font/src/glyf_points.rs) に `extend_f32_with_phantoms` を設け、`hb_glyf::outline_at` で単純グリフ点列と 4 個の幻の点を単一パスで `scratch.outline` へ書き出す。

### 4. `glyf` フラグ展開、`glyf_coordinates` 末尾、および `sofel-outline` 点変形の高速化

- [`glyf.rs`](../../crates/sofel-read/src/glyf.rs) の `SimpleHeader::read_flags` 繰り返し充填分岐を `out.first_chunk_mut::<8>()` が取得できるときに `count > 8` の残余（`8..count`）のみ `fill` する形へ改め、`count <= 8` 時の `memset` 呼び出しを無くす。
- [`aarch64.rs`](../../crates/sofel-simd/src/aarch64.rs) の `glyf_coordinates` で、`data.split_last_chunk::<8>()` を用いて `data.len() >= 8` かつ残余 8 バイト未満の通常末尾（特に `Y` 軸最終グループ）を関数呼び出しなしで処理し、`tail` からデータ全体が 8 バイト未満の稀な経路のみを `#[cold] #[inline(never)]` の `tail_short` へ委譲する。
- [`lib.rs` (sofel-outline)](../../crates/sofel-outline/src/lib.rs) の `Context::vary_points` で `pp1_x == 0` の特殊化分岐を設け、`Scale::Scaled` と `Scale::Unscaled` の双方で `saturating_sub(0)` を実行しないようにする。
  あわせて `place_component` の平行移動ループを `if let Some(points) = s.points.get_mut(base..)` の直接スライス反復に改める。

## 実装しないこと

- `unsafe` コードを追加すること、および `#![forbid(unsafe_code)]` や `#![deny(unsafe_code)]` を外すこと。
- `crates/sofel-read/src/`（テストを含む）で `alloc` または `std` を使用すること。
- `crates/sofel-shape/`、`crates/sofel-read/src/layout/`、`crates/sofel-read/src/cff/`、`crates/sofel-outline/src/cff.rs`、および `crates/sofel-subset/` を変更すること。
- グリフ間キャッシュ（あるグリフの単純要素結果を別の複合グリフへ再利用するキャッシュなど）を導入すること。
- 既存公開 API のシグネチャ、戻り値の意味、および境界検査とエラー判定を変えること。

## 不変条件

- I1: `visit_packed_deltas` およびこれを組み込んだ `hb_tuples` と `ft_deltas_parts` の全点適用直接加算は、ゼロラン、8 ビットラン、16 ビットランの混在、長大ラン（1 から 64 要素）、`phantom_only`（`start = count - 4`）、全点タプル後にプライベート点タプルが続く入力、および各ラン途中でのデータ切り詰めや点数超過において、変更前の `read_packed_deltas_padded`、`TupleWork::read`、`hb_tuples`、および `ft_deltas_parts` と全ビット一致する出力とエラーを返す。
- I2: `u64::from_be_bytes` 版 `TupleScanner::next_active` と `remaining_has_private_points`、共有点 `0x00` 番兵直接判定を含む `Gvar::scan_tuples`、および `tuple_scalar_ft_tuple` の `coord == 0` 先行判定は、16 バイト未満のヘッダ末尾、共有タプル間の埋め込みまたは中間領域タプル挟み込み、`0x2000` フラグ、複数軸の中間領域、および切り詰めデータにおいて、変更前と同一の活性タプル列、`remaining_has_private_points` 判定、スカラー値、およびエラーを返す。
- I3: `need_metrics` 伝播と `!component.has_scale()` 分岐と単純点列直接書き出しを含む `hb_glyf::control_box`、および `SimpleHeader::read_flags` と `glyf_coordinates` の末尾処理は、`USE_MY_METRICS` 有無、拡縮有無と平行移動ゼロ有無が混在する複合グリフ、データ長 0 から 16 バイトの座標列、および繰り返し回数 0、1、7、8、9、64 を含むフラグ列において、変更前および `glyf_extents_with_scratch` 参照実装と全ビット一致する結果とエラーを返す。
- I4: `pp1_x == 0` 分岐分離後の `Context::vary_points` および `place_component` は、`Scale::Unscaled` と `Scale::Scaled`、正負および最小最大近傍の座標、非ゼロとゼロの `pp1_x`、ならびに単純と複合グリフにおいて、変更前と全ビット一致する `Outlines::load` および `Outlines::draw` の結果を返す。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| ゼロ、8 ビット、16 ビットが混在し途中切り詰めや点数超過を含む全点 `gvar` タプルと `phantom_only` | `visit_packed_deltas`、`hb_tuples`、および `ft_deltas_parts` が変更前と全ビット一致するデルタとエラーを返す | I1 |
| 共有と埋め込みと中間領域のタプル混在、`0x00` 共有点番兵、および一部軸が `coord == 0` の中間タプル | `next_active`、`scan_tuples`、`remaining_has_private_points`、および `tuple_scalar_ft_tuple` が変更前と一致する | I2 |
| `USE_MY_METRICS` と拡縮有無混在の複合 `glyf`、座標データ長 0 から 16 バイト、繰り返し回数 0、1、7、8、9、64 のフラグ | `hb_glyf::control_box`、`read_flags`、および `glyf_coordinates` が変更前と全ビット一致する | I3 |
| `pp1_x == 0` と非ゼロ `pp1_x` の `Scale::Unscaled` と `Scale::Scaled` 単純および複合グリフ | `Outlines::load` と `Outlines::draw` が変更前と全ビット一致する | I4 |

## 受けいれ条件

- A1: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-read -p sofel-simd -p sofel-font -p sofel-outline --all-targets -- -D warnings`、対象クレートの全テスト（`adr0448_*` 新規テストおよび既存の `0421`、`0433`、`0440`、`0446` テストを含む）、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（0 件）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、`adr-guard` 検査、および `sofel-bench --once --filter "RobotoFlex|SourceSerif"` の全一致検証が通る。
- A2: `fat` LTO（`codegen-units=1`、`panic=abort`、`SOFEL_PAIRED_MS=250`）による `42f70e5d` との対計測において、`SourceSerifVariable-Roman`（`box wght=500`、`outline 48px wght=500`、`outline unscaled wght=500`）および `RobotoFlex-Variable`（`outline 48px wght=500`、`outline unscaled wght=500`）の目標 5 項目でサイクル数が改善し、対 HarfBuzz サイクル比 `0.50` 以下への到達可否および既定位置と他の可変項目での退行有無を実測値で示す。

## テスト設計

- I1: [`crates/sofel-read/tests/gvar.rs`](../../crates/sofel-read/tests/gvar.rs) に `adr0448_i1_visit_packed_deltas_parity_and_truncation` を追加し、長さ 1 から 64 のゼロ、8 ビット、16 ビットの混在デルタ列、および各ラン先頭と途中の切り詰めと点数超過で `visit_packed_deltas` が `read_packed_deltas_padded` と全ビット一致することを確かめる。
  また [`crates/sofel-font/tests/var.rs`](../../crates/sofel-font/tests/var.rs) に `adr0448_i1_fused_all_points_hb_and_ft_parity` を追加し、全点適用のみのタプル群、全点後にプライベート点が続くタプル群、`phantom_only` の両方、および切り詰めデータで `apply_gvar_hb` と `ft_gvar_deltas_points` が期待値と一致することを確かめる。
- I2: [`crates/sofel-read/tests/gvar.rs`](../../crates/sofel-read/tests/gvar.rs) に `adr0448_i2_u64_tuple_scanner_and_sentinel_parity` を追加し、共有ゼロ間に非活性の埋め込みと中間タプルが混在するデータ、`0x00` 共有点番兵、および 16 バイト未満ヘッダ末尾で `scan_tuples`、`next_active`、および `remaining_has_private_points` を検証する。
  また [`crates/sofel-font/tests/var.rs`](../../crates/sofel-font/tests/var.rs) に `adr0448_i2_intermediate_zero_coord_scalar_parity` を追加し、一部軸が `coord == 0` で別軸に非ゼロピークを持つ中間領域タプルのスカラー計算を検証する。
- I3: [`crates/sofel-read/tests/glyf.rs`](../../crates/sofel-read/tests/glyf.rs) に `adr0448_i3_read_flags_repeat_boundary_parity` を追加して繰り返し回数 0、1、7、8、9、64 と短い出力バッファでの `SimpleHeader::read_flags` を検証し、[`crates/sofel-simd/tests/i1.rs`](../../crates/sofel-simd/tests/i1.rs) に `adr0448_i3_glyf_coordinates_tail_lengths_parity` を追加してデータ長 0 から 16 バイトでの `glyf_coordinates` を検証する。
  また [`crates/sofel-font/tests/var.rs`](../../crates/sofel-font/tests/var.rs) に `adr0448_i3_hb_glyf_metrics_and_unscaled_component_parity` を追加し、`USE_MY_METRICS` 有無と拡縮有無とオフセットゼロ有無が混在する複合 `glyf` で `varied_glyf_control_box` と `glyf_extents_with_scratch` が一致することを確かめる。
- I4: [`crates/sofel-outline/tests/outline.rs`](../../crates/sofel-outline/tests/outline.rs) に `adr0448_i4_vary_points_zero_and_nonzero_pp1_parity` を追加し、`pp1_x == 0` と非ゼロ `pp1_x`、`Scale::Unscaled` と `Scale::Scaled`、および平行移動ありとなしの複合グリフで `Outlines::load` と `Outlines::draw` が期待値および参照結果と全ビット一致することを確かめる。

## トレードオフ

- `visit_packed_deltas` の導入により [`gvar.rs` (sofel-read)](../../crates/sofel-read/src/gvar.rs) と [`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs) にデルタ展開の 2 つ目の入口が増えるが、`TupleWork::read` が担うプライベート点番号と IUP の汎用経路を変更せず分離できるため保守性と安全性を保てる。
- `Context::vary_points` で `pp1_x == 0` を分岐するとコードサイズがわずかに増えるが、複合子要素の全点に掛かっていた `sqsub.4s` 命令を取り除ける。

## 参考文献

- [ADR 0421: HVAR 送り幅評価の特化と gvar タプル走査の連続化](0421-specialize-hvar-advance-and-gvar-tuple-scans.md)
- [ADR 0433: glyf 輪郭ロードのテーブル再利用と gvar タプル走査の 1 パス化](0433-streamline-glyf-load-and-gvar-tuple-streaming.md)
- [ADR 0440: gvar タプル一括スキップ、Location インライン化、および item_delta 走査の高速化](0440-streamline-gvar-scanning-deltas-and-location.md)
- [ADR 0446: glyf 座標復号、gvar 走査ループ、および HVAR 送り幅計算の最適化](0446-streamline-glyf-decode-gvar-loops-and-hvar-advance.md)
- `harfbuzz/src/hb-ot-var-gvar-table.hh`（694 行から 767 行、および 867 行から 877 行）
- `harfbuzz/src/OT/glyf/glyf.hh`（452 行から 464 行）
