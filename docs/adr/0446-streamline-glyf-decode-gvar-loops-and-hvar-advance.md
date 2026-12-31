# ADR 0446: glyf 座標復号、gvar 走査ループ、および HVAR 送り幅計算の最適化

Status: accepted-pending

## 文脈

[ADR 0440](0440-streamline-gvar-scanning-deltas-and-location.md) を取り込んだベースライン `70f27e64`（最新 `origin/main` の `4fa5f707` も同一 `glyf`、`gvar`、および `HVAR` 経路を持つ）でも、非シェーピングの公平比較において対 FreeType または対 HarfBuzz のサイクル比が目標の `0.50` を超える 7 項目が可変 `glyf` フォントに残っている。
`70f27e64`（`fat` LTO、`codegen-units=1`、`panic=abort`、`SOFEL_PAIRED_MS=250`）での対計測では、`SourceSerifVariable-Roman` の `outline 48px wght=500` が `0.649` HB（`1,937,979` cyc、`9,323,101` insn）、`box wght=500` が `0.637` HB（`1,677,659` cyc、`8,064,922` insn）、`outline unscaled wght=500` が `0.624` HB（`1,858,031` cyc、`8,962,419` insn）、`advance wght=500` が `0.527` FT（`43,009` cyc、`237,788` insn）だった。
同様に `RobotoFlex-Variable` では `outline 48px wght=500` が `0.621` HB と `0.508` FT（`1,601,499` cyc、`8,195,568` insn）、`outline unscaled wght=500` が `0.612` HB と `0.532` FT（`1,566,409` cyc、`8,050,252` insn）、`load 24px wght=500` が `0.528` FT（`1,506,647` cyc、`8,167,641` insn）にとどまった。

なお `SourceSerifVariable-Roman` は `CFF2` フォントではなく `glyf`、`gvar`、`HVAR`、`avar`、`fvar` テーブルを持つ TrueType 可変フォントであり、[ADR 0444](0444-streamline-cff-plain-decode-and-outline-replay.md) が扱う `CFF` や `CFF2` の経路は通らない。
この文書では、既存の出力、丸め、境界検査、およびエラー判定を全ビット一致で保ったまま、これら 7 項目のホットパスを安全な Rust の範囲で削減する方針を決める。

## 調査した事項

変更前の `4fa5f707` 上の該当箇所を示す行アンカーとあわせて、`70f27e64` で採取した `sofel-bench` の `sample` プロファイルおよび対象 2 フォントの `glyf`、`gvar`、`HVAR` 構造から次の 4 点を確かめた。

1. `TupleScanner::next_active`（[`gvar.rs` (sofel-read)](../../crates/sofel-read/src/gvar.rs#L388-L523)）と `read_packed_deltas_padded`（[`gvar.rs` (sofel-read)](../../crates/sofel-read/src/gvar.rs#L1258-L1303)）に走査フォールバックとゼロ埋め呼び出しの損失がある。
`RobotoFlex-Variable` は全 70,612 タプルのうち 69,931 件が共有ピークのみだが、681 件のグリフに埋め込みまたは中間領域のタプル（計 681 件）が含まれる。
現行の `next_active` は 4 タプル一括スキップループが一度でも非共有タプルで `break` すると、そのグリフの残余タプルで 4 タプルスキップへ戻らず 1 タプルループに留まり続けるため、`wght=500` 全体で 26,364 タプルが 1 件ずつ処理されている。
このため `RobotoFlex-Variable` の `outline 48px wght=500` 標本では `ft_deltas_parts` 内の `next_active` が自己時間 705 標本、同 `load 24px wght=500` では `ft_deltas_parts` 全体が 1,015 標本を占める。
さらに `read_packed_deltas_padded` はゼロランでも `n <= 8` のときに `window`（および `at_end`）を評価してから `packed_deltas` を呼び、`n > 8` のゼロランでは外部 `memset` スタブを呼び出し、1,401 件（`SourceSerifVariable-Roman`）および 447 件（`RobotoFlex-Variable`）存在する `n > 8` の 8 ビット差分ランでスライス長を揃えていない。

2. `glyf_coordinates::tail`（[`aarch64.rs`](../../crates/sofel-simd/src/aarch64.rs#L704-L719)）、`SimpleHeader::read_flags`（[`glyf.rs`](../../crates/sofel-read/src/glyf.rs#L263-L316)）、および `GlyfPoints::read`（[`glyf_points.rs`](../../crates/sofel-font/src/glyf_points.rs#L30-L49)）に短データ末尾処理と余分な外部呼び出しが残っている。
`glyf_coordinates` は `data.len() < 8` の短い座標列でも `split_last_chunk::<8>()` が失敗して `tail` 内の `_platform_memmove` へ落ち、`SourceSerifVariable-Roman` の `box wght=500` 標本で `tail` が 46 標本と `_platform_memmove` が 52 標本、`GlyfPoints::read` 全体で 575 標本を占める。
また `SimpleHeader::read_flags` は残り 8 点未満になると末尾 1 から 7 個のフラグを 1 バイトずつ読み、`GlyfPoints::read` のパディングループ（0 から 3 バイト）は `DYLD-STUB$$memset` を呼び出している。

3. `hb_glyf`、`hb_tuples`、`ft_deltas_parts`、および `sofel-outline` の `glyf` 輪郭構築経路に重複解決、スライス長不一致、および汎用曲線分解が残っている。
`hb_glyf::outline_at`（[`hb_glyf.rs`](../../crates/sofel-font/src/hb_glyf.rs#L159-L215)）は単純グリフの点列と 4 個の幻の点を予約なしで別々に追記し、さらに子要素ごとに `hb_gvar_points`（[`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs#L931-L992)）経由で `gvar` 解決を繰り返している。
また `hb_tuples`（[`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs#L1380-L1387)）と `ft_deltas_parts`（[`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs#L1560-L1578)）の `Listed::All` 加算では `sums`、`work.xs`、および `work.ys` の長さが明示的に `count`（または `start..count`）へ揃っていないため余分な反復境界検査が残っている。
一方 `SourceSerifVariable-Roman` の `outline 48px wght=500` 標本では、842 件の複合グリフが `draw_glyf` から `load_composite`、`load_glyph`、`load_simple`、および `Scratch::decompose` を通り、`load_simple` が 501 標本、`Context::vary_points` が 277 標本、`decompose_contour`（[`lib.rs` (sofel-outline)](../../crates/sofel-outline/src/lib.rs#L2546-L2654)）が 220 標本を占める。
`load_glyph`（[`lib.rs` (sofel-outline)](../../crates/sofel-outline/src/lib.rs#L2012-L2015)）と `draw_glyf`（[`lib.rs` (sofel-outline)](../../crates/sofel-outline/src/lib.rs#L1669-L1671)）では `ctx.pp1_x` を呼んだ直後に `ctx.phantoms` 内で再度 `ctx.pp1_x` を呼び出しており、非 `USE_MY_METRICS` 子要素でも毎回 `pp1_x` を算出して破棄している。
あわせて非 3 次ベジェのみの複合グリフにも `Scratch::decompose` が `decompose_quads`（[`lib.rs` (sofel-outline)](../../crates/sofel-outline/src/lib.rs#L2503-L2544)）ではなく汎用の `decompose_contour` を使用している。

4. `prepared_advance`（[`var.rs`](../../crates/sofel-font/src/var.rs#L1843-L1858)）と `DeltaSetIndexMap::map_pair`（[`delta_set_index_map.rs`](../../crates/sofel-read/src/delta_set_index_map.rs#L88-L124)）に負数分岐と 3 バイト除算が残っている。
`SourceSerifVariable-Roman` の `advance wght=500` 標本では `prepared_advance` 内の `finish_hb_advance`（[`var.rs`](../../crates/sofel-font/src/var.rs#L1953-L1964) が `hb_roundf32`（[`float.rs`](../../crates/sofel-geom/src/float.rs#L106-L109)）経由で呼ぶ `hb_roundf`（[`float.rs`](../../crates/sofel-geom/src/float.rs#L86-L97)）の負数分岐を含む）が 627 標本を占め、`DeltaSetIndexMap::map_pair` の `width == 3` 経路は `as_chunks::<3>()` が要素数計算のための除算命令を発行している。

## 実装すること

### 1. `gvar` タプル走査の 4 タプル再突入とパック差分復号の高速化

- [`gvar.rs` (sofel-read)](../../crates/sofel-read/src/gvar.rs) の `TupleScanner::next_active` と `scan_remaining_private_points` を外側ループ構造に改め、埋め込みまたは中間領域の非活性タプルや非共有チェック後でも `self.remaining >= 4` かつヘッダ残余 16 バイト以上であれば 4 タプル一括スキップループへ再突入するようにする。
  あわせて 4 タプルスキップのデータ長境界判定を `total > self.bytes.len().saturating_sub(self.data)` に整理し、`TupleScanner` 構築時および進行時の `self.data <= self.bytes.len()` 不変条件を維持する。
- [`gvar.rs` (sofel-read)](../../crates/sofel-read/src/gvar.rs) の `read_packed_deltas_padded` で、`zero` フラグが立っているランは `window` と `packed_deltas` を呼ばずに `n <= 8` なら 8 要素ゼロ配列代入と `out.get_mut(n..)?` 更新、`n > 8` なら `out.split_at_mut_checked(n)` の `fill(0)` で初期化する。
  また `!zero` のランでは `data.get(at..)?.split_at_checked(size)` で入力長を検証した上で、`n <= 8` かつ `out.first_chunk_mut::<8>()` と `window(data, run)` を取得できる場合は `packed_deltas` と `out.get_mut(n..)?` を用い、それ以外の経路（`n > 8`、残余 8 要素未満、または `window` が `None`）では `out.split_at_mut_checked(n)` で出力スライスを切り分けて `i16` と `i8` を復号する。

### 2. `glyf` フラグおよび短座標末尾の高速化

- [`aarch64.rs`](../../crates/sofel-simd/src/aarch64.rs) の `glyf_coordinates` 内 `tail` について、`data.len() < 8` のときは外部 `_platform_memmove` を誘発するイテレータコピーを使わず、残り 0 から 7 バイトを直接 `u64` シフトで 8 バイト配列へ組み立てる安全な処理に置き換える。
- [`glyf.rs`](../../crates/sofel-read/src/glyf.rs) の `SimpleHeader::read_flags` で、`left < 8` の末尾でも `source.first_chunk::<8>()` と `out.first_chunk_mut::<8>()` が取れる場合は 8 バイト一括パスを使い、リピートが最初の `left` バイトに無ければそのまま 8 バイト書込後に `source.get(left..)` を返して終了する。
- [`glyf_points.rs`](../../crates/sofel-font/src/glyf_points.rs) の `GlyfPoints::read` は末尾パディング（0 から 3 バイト）を、あらかじめ確保した `+16` バイト余白内の `flags[len..len + 4]`（`flags.get_mut(len..)` 先頭 4 バイト）への条件分岐なし 4 バイト固定値書込（`[X_SAME_OR_POSITIVE | Y_SAME_OR_POSITIVE; 4]`）に置き換えて `memset` 呼び出しを無くす。
  また `GlyfPoints::write` は出力先と `xs` および `ys` を同一長 `n = self.len.min(out.len())` へ切り揃えてから zip 反復する。

### 3. `hb_glyf`、`hb_tuples`、および `sofel-outline` 輪郭構築の直接化

- [`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs) に `Instance` 内の `hb_gvar` テーブルとスライス（`Gvar`、`&[i32]`、および `&[f32]`）を一度だけ解決する内部補助 `resolve_hb_gvar` と直接実行補助 `hb_gvar_points_resolved` を設け、[`hb_glyf.rs`](../../crates/sofel-font/src/hb_glyf.rs) の `control_box` から `outline_at` および `pushed_composite_at` へ解決済み参照を引き渡して子要素ごとの重複解決を省く。
- [`hb_glyf.rs`](../../crates/sofel-font/src/hb_glyf.rs) の `outline_at` で `scratch.outline.reserve(count.checked_add(4)?)` を先に呼び、点列追記後の 4 個の幻の点追加を `extend_from_slice(&design)` にする。
- [`gvar.rs` (sofel-font)](../../crates/sofel-font/src/var/gvar.rs) の `hb_tuples` の `Listed::All` 加算ループで `sums[start..count]`、`work.xs[start..count]`、および `work.ys[start..count]` の 3 スライス長を一致させ、同じく `ft_deltas_parts` の初回 `small && listed == Listed::All` 書き込みと後続 `Listed::All` 反復で `work.xs` と `work.ys` を `..count` へ切り揃えてから `extend`（ゼロ初期化回避）および加算する。
- [`lib.rs` (sofel-outline)](../../crates/sofel-outline/src/lib.rs) の `load_glyph` と `draw_glyf` で `ctx.pp1_x` の二重計算を無くし、`need_metrics` を引き渡して `!ctx.native_metrics` かつ親が `USE_MY_METRICS` を要求しない子要素では `pp1_x` と `phantoms` の計算を省略する（`USE_MY_METRICS` またはネイティブヒント時は維持する）。
- [`lib.rs` (sofel-outline)](../../crates/sofel-outline/src/lib.rs) の `load_simple` は `!ctx.extended` のタグ追記を `f & glyf::ON_CURVE` 専用反復へ分け（`s.points`、`s.tags`、および `s.ends` はゼロ初期化を避けるため `extend` を維持）、`Scratch::decompose`（および内部 `decompose`）は `offset == Point::default() && multiplier == 1` かつ輪郭タグがすべて `TAG_CUBIC` ビットを持たない（`t & TAG_CUBIC == 0`）場合に `decompose_quads` を呼ぶ。

### 4. `hb_roundf` の分岐削減と `width == 3` 索引写像の除算除去

- [`float.rs`](../../crates/sofel-geom/src/float.rs) の `hb_roundf` を `t - if t > shifted { 1.0 } else { 0.0 }` の分岐なし選択に改める。
- [`delta_set_index_map.rs`](../../crates/sofel-read/src/delta_set_index_map.rs) の `DeltaSetIndexMap::map_pair` で `self.width == 3` 経路の `as_chunks::<3>()` による 3 除算を `i.checked_mul(3)` と `first_chunk::<3>()` の直接読み出しへ改め、ビットシフトで済む幅 1、幅 2、および幅 4 は既存経路を保つ。

## 実装しないこと

- `unsafe` コードを追加すること、および `#![forbid(unsafe_code)]` や `#![deny(unsafe_code)]` を外すこと。
- `crates/sofel-read/src/`（テストを含む）で `alloc` または `std` を使用すること。
- `crates/sofel-read/src/cff/`、`crates/sofel-outline/src/cff.rs`、`crates/sofel-shape/`、および `crates/sofel-subset/` を変更すること。
- `item_delta_from_prepared` に密列配列によるゼロ列乗算、8 分岐の幅別分岐、または活性 1 列の追加分岐を入れること（[ADR 0421](0421-specialize-hvar-advance-and-gvar-tuple-scans.md) の禁止事項を維持する）。
- 既存公開 API のシグネチャ、戻り値の意味、および境界検査とエラー判定を変えること。

## 見送った案

- `load_simple`、`hb_glyf::outline_at`、および `ft_deltas_parts` で `Vec::extend` を `Vec::resize` へ置き換える案は、`resize` によるゼロ初期化（`_platform_memset` および `__bzero`）が非可変 `load`（12px から 96px）の命令数を `+2.9%` から `+3.4%`、サイクル数を最大 `+9.3%` 増やしたため見送り、ゼロ初期化を伴わない `reserve` 付き `extend`（および `extend_from_slice`）に留めた。
- `PreparedItemData::from_data` での `region_index_count > 0` と `rows` 長事前検証、`item_delta_from_prepared` や `col_delta` への `#[inline(always)]` 付与、および `DeltaSetIndexMap::map_pair` の幅 1、幅 2、幅 4 の直接読み出し化は、`fat` LTO 対計測で `RobotoFlex-Variable` の `advance wght=500`、`v advance`、および `HVAR item delta` の命令数を `+3.8%` から `+10.8%` 増やしたため見送り、`map_pair` の幅 3 における除算除去のみを採用した。

## 不変条件

- I1: `TupleScanner::next_active` と `remaining_has_private_points` の 4 タプル再突入走査、および `read_packed_deltas_padded` のゼロランと `n > 8` 復号は、共有タプルの合間に非活性の埋め込みまたは中間領域タプルや `0x2000` フラグが複数回挟まる入力、16 バイト未満のデルタ列、長さ 1 から 64 のゼロおよび 8 ビットと 16 ビットの混在ラン、および末尾切り詰めにおいて、変更前の走査結果と同一のタプル列、デルタ列、およびエラー判定を返す。
- I2: `glyf_coordinates` の短座標末尾、`SimpleHeader::read_flags` の 8 点未満末尾パス、および `GlyfPoints::read` と `GlyfPoints::write` は、データ長 0 から 15 バイトの座標列、点数の 4 の剰余 0 から 3、最終 8 点未満のフラグ領域内にリピート有無が混在する入力、および切り詰めデータにおいて、変更前と同一のフラグ列、点座標列、および `None` 判定を返す。
- I3: 解決済み `gvar` 参照を用いる `hb_glyf::control_box`、スライス書込化後の `hb_tuples` と `ft_deltas_parts`、重複 `pp1_x` 除去および `USE_MY_METRICS` 判定後の `load_glyph` と `load_simple`、および `Scratch::decompose` の `decompose_quads` 分岐は、単純と複合およびネスト複合のグリフ、`USE_MY_METRICS` 有無、`HVAR` 有無、`TAG_CUBIC` や不正タグ値 2 を含む輪郭、および 1 点オフカーブ輪郭において、既存の振る舞いおよび `Outlines::draw` などの参照経路と全ビット一致する出力とエラーを返す。
- I4: 分岐なし `hb_roundf` と `DeltaSetIndexMap::map_pair`（幅 1 から 4）は、負数や ±0.5 および `2^52` 境界と NaN を含む丸め、幅 1 から 4 バイトと空マップと `0xFFFF_FFFF` を含む索引写像、および 1 から 4 バイト幅のデルタ行と範囲外 `outer` や `inner` において、変更前と全ビット一致する送り幅とデルタを返す。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 共有ゼロの間に非活性の埋め込みと中間タプルが挟まる `gvar`、および長さ 1 から 64 のゼロと 8 ビットと 16 ビットの混在デルタ列 | 4 タプル再突入後も同一の活性タプルと `remaining_has_private_points`、および同一の展開済みデルタ列を返し、切り詰め時に失敗する | I1 |
| データ長 1 から 7 バイトの `glyf_coordinates` 末尾、および最終 1 から 7 点にリピートを含むか含まない `SimpleHeader::read_flags` | 変更前と全ビット一致するフラグ列と座標列を返し、不正リピート超過や末尾不足で `None` を返す | I2 |
| `USE_MY_METRICS` 有無が混在する複合 `glyf`、`TAG_CUBIC` と不正タグ 2 と 1 点オフカーブを含む輪郭、および `HVAR` あり可変グリフ | `control_box`、`Outlines::load`、`Outlines::draw`、および `Scratch::decompose` が既存の振る舞いおよび参照経路と全ビット一致する | I3 |
| `-1.5`、`-0.5`、`0.49999997f32`、`2^52 ± 0.5`、NaN、幅 1 から 4 バイトの `DeltaSetIndexMap`、および切り詰め `ItemVariationData` 行 | `hb_roundf`、`map_pair`、および `prepared_advance` が変更前と全ビット一致する | I4 |

## 受けいれ条件

- A1: 「テスト設計」の試験（`adr0446_*` 全 9 件）、変更対象クレート（`sofel-read`、`sofel-simd`、`sofel-geom`、`sofel-font`、`sofel-outline`）の全試験（126 スイートで `passed=1090, failed=0`、既存の無関係な `sofel-geom` `adr0095_i2_atan2f_is_deterministic` のみ `ignored`）、`cargo fmt --check`、`cargo clippy`、`scripts/check-deps.sh`、`scripts/check-test-names.sh`、`scripts/ci/count-test-skips.sh`（0 件）、`scripts/check-capi.sh`（`ok: 2427 public functions covered`）、および `adr-guard` の全検査が通る。
- A2: `fat` LTO（`codegen-units=1`、`panic=abort`）ビルドで `sofel-bench --once --filter "RobotoFlex|SourceSerif"` の全一致検証が通り、`70f27e64` との対計測（`SOFEL_PAIRED_MS=250`、負荷平均: 基準 `4.89 5.61 7.80 -> 5.38 5.66 7.75`、ADR 0446 `6.02 5.86 5.92 -> 5.93 5.85 5.91`）で目標 7 項目すべてのサイクル数と比が改善し、対 FreeType 4 項目すべてが `0.50` 以下へ到達する。
  実測値（`base -> new`）: `SourceSerifVariable-Roman` の `outline 48px wght=500` は `1,937,979 -> 1,861,804` cyc（`-3.9%`、insn `-7.7%`、`0.649 -> 0.613` HB、`0.394` FT）、`box wght=500` は `1,677,659 -> 1,662,613` cyc（`-0.9%`、insn `-0.1%`、`0.637 -> 0.621` HB）、`outline unscaled wght=500` は `1,858,031 -> 1,789,272` cyc（`-3.7%`、insn `-8.0%`、`0.624 -> 0.588` HB、`0.423` FT）、`advance wght=500` は `43,009 -> 36,276` cyc（`-15.7%`、insn `+1.1%`、`0.527 -> 0.444` FT）である。
  同じく `RobotoFlex-Variable` の `outline 48px wght=500` は `1,601,499 -> 1,488,398` cyc（`-7.1%`、insn `-7.8%`、`0.508 -> 0.471` FT、`0.621 -> 0.575` HB）、`outline unscaled wght=500` は `1,566,409 -> 1,467,400` cyc（`-6.3%`、insn `-7.8%`、`0.532 -> 0.495` FT、`0.612 -> 0.570` HB）、`load 24px wght=500` は `1,506,647 -> 1,428,170` cyc（`-5.2%`、insn `-7.6%`、`0.528 -> 0.499` FT）である。

## テスト設計

- I1: [`crates/sofel-read/tests/gvar.rs`](../../crates/sofel-read/tests/gvar.rs) に `adr0446_i1_tuple_scanner_reenters_skip_and_reads_mixed_deltas` を追加し、共有ゼロ群の間に非活性の埋め込みと中間タプル（`0x2000` ありと無し）が複数回挟まる `gvar` のタプル走査および `remaining_has_private_points`、長さ 1、8、9、16、32、64 のゼロと 8 ビットと 16 ビットの混在デルタ列、16 バイト未満入力、および切り詰め時の `None` を確かめる。
- I2: [`crates/sofel-simd/tests/i1.rs`](../../crates/sofel-simd/tests/i1.rs) に `adr0446_i2_glyf_coordinates_short_tail_parity` を、[`crates/sofel-read/tests/glyf.rs`](../../crates/sofel-read/tests/glyf.rs) に `adr0446_i2_read_flags_short_tail_and_repeat_boundaries` を、また [`crates/sofel-font/tests/var.rs`](../../crates/sofel-font/tests/var.rs) に `adr0446_i2_glyf_points_padding_and_write_parity` を追加し、1 から 7 バイトの短座標列、最終 8 点未満領域内のリピート境界、および `GlyfPoints::read` と `GlyfPoints::write` の境界（点数 1 から 7 と出力長 0）を確かめる。
- I3: [`crates/sofel-outline/tests/outline.rs`](../../crates/sofel-outline/tests/outline.rs) に `adr0446_i3_composite_metrics_and_decompose_quads_parity` を追加し、`USE_MY_METRICS` 有無が混在する可変複合グリフ、1 点オフカーブ輪郭、および `TAG_CUBIC` 輪郭で `Outlines::load` と `Scratch::decompose` が `Outlines::draw` と一致すること、非ゼロ移動時の差分、および不正タグ値 2 で `OutlineError::InvalidOutline` を返すことを確かめる。
  また [`crates/sofel-font/tests/var.rs`](../../crates/sofel-font/tests/var.rs) に `adr0446_i3_hb_glyf_resolved_control_box_and_listed_all_parity` を追加し、単純と複合および再帰複合グリフにおける `glyf_extents_with_scratch` と `varied_glyf_control_box` の事前計算有無の一致、ならびに `Listed::All` の `apply_gvar_hb` と `ft_gvar_deltas_points` が期待値（`hb_pts[0]` が `(10.0, 5.0)`、`ft_scratch.deltas()[0]` が `[10 << 16, 5 << 16]`）を返すことを確かめる。
- I4: [`crates/sofel-geom/tests/float.rs`](../../crates/sofel-geom/tests/float.rs) に `adr0446_i4_branchless_hb_roundf_boundaries` を追加し、負数、`±0.5`、`0.49999997f32`、`2^52 ± 0.5`、±Inf、NaN で変更前と全ビット一致することを確かめる。
  また [`crates/sofel-read/tests/variation_data.rs`](../../crates/sofel-read/tests/variation_data.rs) に `adr0446_i4_delta_set_index_map_pair_direct_read` を、[`crates/sofel-font/tests/var.rs`](../../crates/sofel-font/tests/var.rs) に `adr0446_i4_prepared_item_data_and_advance_parity` を追加し、幅 1 から 4 バイトの `DeltaSetIndexMap::map_pair`、末尾切り詰めを含む `ItemVariationData` での `prepared_advance` と `item_delta` の一致を確かめる。
- 既存の [ADR 0421](0421-specialize-hvar-advance-and-gvar-tuple-scans.md)、[ADR 0433](0433-streamline-glyf-load-and-gvar-tuple-streaming.md)、および [ADR 0440](0440-streamline-gvar-scanning-deltas-and-location.md) の全テストでも退行がないことを確かめる。

## トレードオフ

- `hb_roundf` の負数分岐を取り除くことで、`v advance` や負数を含まないグリフでも減算命令が無条件に実行される。
  その結果、`HVAR` に負のデルタが混在する `SourceSerifVariable-Roman` の `advance wght=500` では命令数が `+1.1%`（`237,788 -> 240,470`）増える一方、分岐予測外れが消えてサイクル数は `-15.7%`（`0.527 -> 0.444` FT）改善する。
- `TupleScanner::next_active` で 4 タプルスキップへ再突入する構造はコードが少し大きくなるが、非活性の埋め込みまたは中間タプルを含む可変フォントで残余タプルの 1 件ずつ走査を防げる。

## 参考文献

- [ADR 0026](0026-harfbuzz-rounding.md)
- [ADR 0421](0421-specialize-hvar-advance-and-gvar-tuple-scans.md)
- [ADR 0433](0433-streamline-glyf-load-and-gvar-tuple-streaming.md)
- [ADR 0440](0440-streamline-gvar-scanning-deltas-and-location.md)
- [ADR 0444](0444-streamline-cff-plain-decode-and-outline-replay.md)
