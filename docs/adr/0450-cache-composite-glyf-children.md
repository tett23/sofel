# ADR 0450: 複合 glyf グリフの単純子要素を境界付き作業領域キャッシュで再利用する

Status: accepted-pending

## 文脈

[ADR 0448](0448-fuse-gvar-all-points-and-streamline-glyf-paths.md) を取り込んだ `0f900b1d` において、対 FreeType の非シェーピング項目はすべてサイクル比 `0.50` 以下に収まった。
一方で、対 HarfBuzz の非シェーピング比較では、可変 `glyf` フォント 2 種の `wght=500` 条件にある 5 項目のみが `0.50` を超えて残っている。

具体的には、`0f900b1d` の `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`、負荷平均 `4.59 4.31 5.20` から `3.87 4.16 5.12`）で次の値を得た。
`RobotoFlex-Variable` は `outline unscaled wght=500` が `1,316,088` cyc（`6,184,912` insn、対 HarfBuzz `0.514`）、`outline 48px wght=500` が `1,356,650` cyc（`6,348,004` insn、対 HarfBuzz `0.526`）であった。
`SourceSerifVariable-Roman` は `outline unscaled wght=500` が `1,650,304` cyc（`7,673,486` insn、対 HarfBuzz `0.536`）、`box wght=500` が `1,544,256` cyc（`7,303,348` insn、対 HarfBuzz `0.568`）、`outline 48px wght=500` が `1,771,114` cyc（`8,084,130` insn、対 HarfBuzz `0.578`）であった。

本 ADR は、本体コードで `unsafe` を増やさず、既存のメモリ予算と公開 API を変えずに、これら 5 項目をすべて対 HarfBuzz `0.50` 以下へ引き下げるため、呼び出し側が保持する作業領域内に境界付き単純子要素キャッシュを導入する方針を定める。

## 調査した事項

`0f900b1d` 上で対象フォント 2 種の `glyf` 構造解析と macOS `sample` プロファイルを実施し、次の四点を確認した。

第一に、両フォントとも複合グリフにおける単純子要素の重複訪問が極めて多い。
`RobotoFlex-Variable.ttf`（全 947 グリフ、単純 421、複合 517、空 9）は 1 回の全グリフ走査で延べ `1,965` 回のグリフ訪問を行い、そのうち `1,018` 回（全体の `51.8%`）が複合子要素の重複訪問である。
参照される一意な子要素は `163` 種（2 回以上参照されるものは `117` 種、入れ子複合は `0` 件）であり、合計点数は `3,300` 点（最大 `68` 点）にとどまる。

`SourceSerifVariable-Roman.ttf`（全 1,431 グリフ、単純 586、複合 842、空 3）は 1 回の全グリフ走査で延べ `3,152` 回のグリフ訪問を行い、そのうち `1,721` 回（全体の `54.6%`）が複合子要素の重複訪問である。
参照される一意な単純子要素は `219` 種で延べ `1,512` 回訪問され（全単純グリフ訪問 `2,101` 回の `72.0%`）、合計点数は `7,944` 点（最大 `130` 点）に収まる。

第二に、`sample` プロファイル（`SOFEL_ONLY=1`）は、この重複訪問が支配的な負荷源であることを示している。
`RobotoFlex-Variable` の `outline 48px wght=500` 標本では、`ft_deltas_parts` が `514` 標本、`init_packed_deltas_ft_small` が `329` 標本、`load_simple` が `267` 標本、`Context::vary_points` が `119` 標本、`TupleWork<i32>::spread` が `105` 標本、`GlyfPoints::read` が `78` 標本を占めている。
`SourceSerifVariable-Roman` の `outline 48px wght=500` 標本でも、`load_simple` が `475` 標本、`init_packed_deltas_ft_small` が `354` 標本、`Context::vary_points` が `237` 標本、`GlyfPoints::read` が `194` 標本、`TupleWork<i32>::spread` と `ft_deltas_parts` が各 `143` 標本を占めている。
さらに `SourceSerifVariable-Roman` の `box wght=500` 標本では、`hb_tuples` が `654` 標本、`GlyfPoints::read` が `529` 標本、`hb_glyf::outline_at` が `347` 標本、`TupleWork<f32>::spread` が `133` 標本、`extend_f32_with_phantoms` が `110` 標本を占めている。

第三に、既存のキャッシュと割り当て制約の確認である。
[ADR 0422](0422-retain-keyed-native-hinted-glyph-slots.md) の `NativeHintedSlotCache` と [ADR 0428](0428-retain-keyed-autohinted-glyph-slots.md) および [ADR 0442](0442-compact-autohint-slot-ring-within-budget.md) の `AutoHintSlotCache` は `Outlines` 上でヒンティング済みスロットだけを保持し、非ヒンティングの輪郭描画やバウンディングボックス計算はキャッシュを持たない。
また、`0f900b1d` において [ADR 0254](0254-zero-alloc-gvar-streaming-outline-and-cff-accel.md) の割り当て試験（[`adr0254_allocation.rs`](../../crates/sofel-outline/tests/adr0254_allocation.rs#L95-L320)）は単純グリフの `Outlines::draw` におけるウォームアップ後のゼロ確保を要求し、`adr0430_i4`（`0f900b1d` の [`hb_glyf.rs`](../../crates/sofel-font/src/hb_glyf.rs#L573-L576)）は単純グリフの `varied_glyf_control_box` で `GlyphScratch` の作業配列が確保されないことを要求している。

第四に、`0f900b1d` の実装における単純子要素キャッシュの安全性と完全性である。
`0f900b1d` の `Outlines`（[`Scratch`](../../crates/sofel-outline/src/lib.rs#L270-L307)）の [`load_composite`](../../crates/sofel-outline/src/lib.rs#L2285-L2444) と `HbExtents`（[`GlyphScratch`](../../crates/sofel-font/src/hb_glyf.rs#L25-L50)）の [`pushed_composite_at`](../../crates/sofel-font/src/hb_glyf.rs#L232-L350) の双方で、単純子要素の展開結果はフォント、位置、スケール、および自身のグリフ番号のみに依存し、親の変換や循環検出スタックに影響されない。
加えて、`0f900b1d` の [`Font::serial`](../../crates/sofel-font/src/lib.rs#L918-L920) は `Font::new` ごとに単調増加する識別子を既に提供しており、同じアドレスへ再割り当てされた別フォントとの ABA 衝突を防げる。
`USE_MY_METRICS`（`0x0200`）を持つ子要素では `pp1.x` のみが必要であり、キャッシュ項目に `has_pp1` と `pp1_x` を持たせれば、メトリクス不要時の初回訪問とメトリクス必要時の後続訪問の双方を正確に扱える。

## 実装すること

### 1. `Scratch` への非ヒンティング複合単純子要素キャッシュ追加（`sofel-outline`）

[`Scratch`](../../crates/sofel-outline/src/lib.rs) に `composite_cache: Option<Box<CompositeChildCache>>`（`8` バイト）を追加する。
単独の単純グリフ経路（`draw_simple_streaming` や `load_glyph` の先頭単純分岐）ではこのキャッシュを参照も確保もせず、既存の単純グリフ性能と [ADR 0254](0254-zero-alloc-gvar-streaming-outline-and-cff-accel.md) のゼロ確保不変条件を保つ。

`CompositeChildCache` は 512 バケット × 2-way の計 `1,024` スロットと、固定長のリングアリーナ（点数 `16,384` の `points: Box<[Point]>` と `tags: Box<[u8]>`、輪郭終端 `4,096` の `ends: Box<[u16]>`）で構成し、最初の非ヒンティング複合グリフ子要素の格納時に一度だけ確保して以降は再確保しない。
文脈鍵は `font_serial`（[`Font::serial`](../../crates/sofel-font/src/lib.rs)）、`extended`、`has_hvar`、`scale`、`is_raw`、`is_default`、および座標列 `coords` で構成し、`load_composite` の `depth == 0` 入口で `ctx.hint.is_none() && !ctx.native_metrics && (ctx.raw_coords.is_some() || ctx.location.ft_error().is_none())` を満たす場合のみ一回照合して、不一致時は `pt_head` と `end_head` を世代加算して既存の全エントリを O(1) で無効化する。

子要素の参照時は、`depth < MAX_RECURSION` を確認したうえでバケット内の 2 スロットから有効な一致エントリを探し、`child_metrics` が偽または `entry.has_pp1` が真のときのみヒットとする。
ヒット時は [root ADR 0179](0179-bound-composite-glyphs-and-outline-points.md) の [`outline_limits::check`](../../crates/sofel-outline/src/outline_limits.rs)（輪郭数、および `num_points + 4`）を未キャッシュ経路と同一順序で検査したうえで、`points`、`tags`、および `base` を加算した `ends` を複製し、`entry.overlap` が真なら `*overlap = true` を反映し、`child_metrics` が真なら `*pp1_x = entry.pp1_x` と `s.phantoms[0].x = entry.pp1_x` を設定する。
ミス後に `load_simple` が `!s.stack.is_empty()` かつ非ヒンティング条件で成功し、点数と輪郭数がアリーナ容量内に収まる場合は、独立した `OVERLAP_SIMPLE` フラグと `need_metrics` 時の `pp1_x` を添えて 2-way バケット（同一グリフ、無効スロット、最古 `pt_offset` の優先順）へ格納する。
なお、`Scratch::clear` が呼ばれた場合も `pt_head` と `end_head` の世代加算でキャッシュを O(1) 無効化する。

### 2. `GlyphScratch` への `hb_glyf` 単純子要素キャッシュ追加（`sofel-font`）

[`GlyphScratch`](../../crates/sofel-font/src/hb_glyf.rs) に `child_cache: Option<Box<HbChildCache>>`（`8` バイト）を追加する。
`simple_control_box` および通常位置の経路ではこのキャッシュに触れず、既存の `adr0430_i4` のゼロ確保制約を維持する。

`HbChildCache` は 512 バケット × 2-way の計 `1,024` スロットと、固定長リングアリーナ（点数 `16,384` の `points: Box<[[f32; 2]]>`）で構成し、`control_box` で `font.serial()` と `location.coords_normalized()` を照合し、不一致または `GlyphScratch::clear` 呼び出し時は O(1) で無効化する。

`pushed_composite_at` の子要素走査では、`scratch.stack.len() <= MAX_DEPTH` を満たすときキャッシュを参照し、`!child_need_metrics || entry.has_pp1` かつ `*budget >= i64::from(entry.budget_cost)` であれば `*budget` を減算し、`scratch.outline` へ点列を追記して `child_need_metrics` 時に `phantoms[0][0]` を更新する。
ミス後に `outline_at` の単純グリフ分岐が `!scratch.stack.is_empty()` で成功し、点数が `16,384` 以下かつ消費予算が `u32` に収まる場合は、点列、`need_metrics` 時の `phantoms[0][0]`、および消費予算を格納する。

## 実装しないこと

- 本体コードでの `unsafe` 追加、`#![forbid(unsafe_code)]` の緩和、および `sofel-simd` のカーネル変更（テストコードの計数アロケータは [ADR 0185](0185-unsafe-counting-allocators-in-tests.md) に従う）。
- `crates/sofel-read/`、`crates/sofel-shape/`、`crates/sofel-subset/`、および `crates/sofel-color/` の変更。
- `Outlines` 本体の構造体サイズや公開 API（`Outlines`、`Scratch`、`HbExtents`、`GlyphScratch`、C ABI）の変更。
- ヒンティング済みロード（`ctx.hint.is_some()` または `ctx.native_metrics`）および入れ子複合グリフ自体のキャッシュ化。
- `docs/budgets.md` に記録された予算の変更や新規追加。

## 型とデータ構造

```rust
// crates/sofel-outline/src/lib.rs

const COMPOSITE_CACHE_BUCKETS: usize = 512;
const COMPOSITE_CACHE_WAYS: usize = 2;
const COMPOSITE_PT_ARENA_CAP: usize = 16_384;
const COMPOSITE_END_ARENA_CAP: usize = 4_096;

#[derive(Clone, Copy, Debug)]
struct CompositeChildSlot {
    pt_offset: u64,   // u64::MAX = empty
    end_offset: u64,
    glyph: u32,
    pp1_x: i32,
    n_points: u16,
    n_contours: u16,
    has_pp1: bool,
    overlap: bool,
} // 32 bytes

// crates/sofel-font/src/hb_glyf.rs

const HB_CHILD_BUCKETS: usize = 512;
const HB_CHILD_WAYS: usize = 2;
const HB_CHILD_PT_ARENA_CAP: usize = 16_384;

#[derive(Clone, Copy, Debug)]
struct HbChildSlot {
    pt_offset: u64,   // u64::MAX = empty
    glyph: u32,
    budget_cost: u32,
    pp1_x: f32,
    n_points: u16,
    has_pp1: bool,
} // 24 bytes
```

メモリ使用量は、`Scratch` の `CompositeChildCache`（`size_of` `200` バイト、`CompositeChildSlot` `32` バイト）がスロット表 `32,768` バイト、`points` `131,072` バイト、`tags` `16,384` バイト、`ends` `8,192` バイト、および構造体制御部 `200` バイトの合計 `188,616` バイト（約 `184.2` KiB）である。
`GlyphScratch` の `HbChildCache`（`size_of` `144` バイト、`HbChildSlot` `24` バイト）はスロット表 `24,576` バイト、`points` `131,072` バイト、および構造体制御部 `144` バイトの合計 `155,792` バイト（約 `152.1` KiB）である。
両者を併用した場合の最大確保量は `344,408` バイト（約 `336.3` KiB）にとどまり、いずれも複合子要素が使われない限り `0` バイトである。

## 不変条件

- I1: `CompositeChildCache` は `Outlines::draw` および `Outlines::load`（`Scale::Unscaled` と `Scale::Scaled`、通常位置と可変位置、`raw_coords` 指定、`USE_MY_METRICS` の後続出現、同一バケットの 3 個目衝突上書き、リング周回による旧エントリ失効、および `Scratch::clear` 後）において、キャッシュ無しの結果、輪郭重なりフラグ `overlap`、および `cbox` と全ビット一致する結果を返す。
- I2: `CompositeChildCache` は、フォント切替、位置切替（`ft_error` 発生時を含む）、スケール切替、および `raw_coords` 切替時に旧文脈のエントリを誤ヒットせず、かつ `MAX_RECURSION` と `outline_limits`（`MAX_POINTS` と `MAX_CONTOURS`）およびエラー判定を未キャッシュ経路と同一に保つ。
- I3: `CompositeChildCache` は 1 回目の複合子要素格納後の反復呼び出しおよび衝突上書きにおいてヒープ確保を `0` 回、`0` バイトに保ち、単独の単純グリフ描画やヒンティング経路では一切確保を行わない。
- I4: `HbChildCache` は `hb_glyf::control_box` および `HbExtents::glyph_extents_with_scratch`（`USE_MY_METRICS` の混在、2-way 衝突上書き、リング周回、予算枯渇、最大深度 `MAX_DEPTH`、フォントと位置の切替、および `GlyphScratch::clear` 呼び出し）において、キャッシュ無しの結果および `None` エラー判定と全ビット一致する結果を返し、ウォームアップ後の再構築なし反復で既存バッファを再利用する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空または単純のみのグリフ列とヒンティングロード | キャッシュ領域を確保せず `0` バイトのままであり、既存結果と一致する | I1, I3, I4 |
| `USE_MY_METRICS` なし後に同子要素を `USE_MY_METRICS` 付きで参照 | 初回はキャッシュ未命中または `has_pp1 == false` で再計算し、以後は正しい `pp1_x` で命中する | I1, I4 |
| 同一バケットへ 3 個目の異なる子要素を格納、またはリング容量 `16,384` 点を超過 | 最古スロットを上書きし、周回で上書きされた旧エントリを無効化して再計算し、ヒープ確保は `0` | I1, I3, I4 |
| 別フォント、別位置、別スケール、`ft_error`、または `clear()` 後の再呼び出し | 旧エントリを誤用せず文脈ごとに正しい輪郭と箱を返す | I1, I2, I4 |
| 深さ制限超過、点数または輪郭数上限超過、予算枯渇、または不正グリフデータ | キャッシュへ登録せず、未キャッシュ経路と同じエラーまたは `None` を返す | I2, I4 |

## 受けいれ条件

- A1: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-read -p sofel-simd -p sofel-font -p sofel-outline --all-targets -- -D warnings`、対象クレートの全テスト（`adr0450_*` 新規テスト、既存の `0250`、`0254`、`0421`、`0433`、`0440`、`0446`、`0448` テストを含む）、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（出力 `0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `adr-guard` 検査がすべて通る。
- A2: `fat` LTO 構成で `sofel-bench --once --filter "RobotoFlex|SourceSerif"` が終了コード `0` で通り、HarfBuzz と FreeType との出力一致検証をすべて満たす。
- A3: `fat` LTO（`codegen-units=1`、`panic=abort`、`SOFEL_PAIRED_MS=250`）による `0f900b1d` との対計測において、`RobotoFlex-Variable`（`outline unscaled wght=500`、`outline 48px wght=500`）および `SourceSerifVariable-Roman`（`outline unscaled wght=500`、`box wght=500`、`outline 48px wght=500`）の目標 5 項目すべてが対 HarfBuzz サイクル比 `0.50` 以下へ到達し、既定位置および他の可変項目に有意な退行がない。

## テスト設計

- I1, I2: `crates/sofel-outline/tests/outline.rs` に `adr0450_i1_i2_composite_child_cache_parity_and_invalidation` を追加し、`USE_MY_METRICS` の後出し混在、`OVERLAP_SIMPLE` 伝播、同一バケット `277`（GID `30`、`263`、`640`）の 2-way 衝突上書き、`16,384` 点リング周回、同一 `Scratch` でのスケール切替（`Unscaled` と `48px`）、位置切替、および `Font` 切替で `Outlines::draw` と `Outlines::load` の結果（`GlyphInfo` の `overlap` と `cbox`、コマンド列、点列、タグ列、輪郭終端）が新規 `Scratch` と全ビット一致することを検証する。
  あわせて `RobotoFlex-Variable.ttf` と `SourceSerifVariable-Roman.ttf`（`wght=500`、`Unscaled` および `48px`）の全グリフ一致を検証する。
- I2, I3: `crates/sofel-outline/tests/adr0450_allocation.rs` を追加し、[ADR 0185](0185-unsafe-counting-allocators-in-tests.md) に従う計数アロケータで、単独単純グリフ描画が `CompositeChildCache`（約 `184.2` KiB）を確保しないこと、最初の複合グリフ描画で一度だけ確保された後の反復描画、バケット `316`（GID `1`、`611`、`988`）の 2-way 衝突上書き、スケールおよび位置切替でヒープ確保が `0` 回、`0` バイトであることを確認し、既存の [`adr0254_allocation.rs`](../../crates/sofel-outline/tests/adr0254_allocation.rs) でも単純グリフ経路が `0` 確保のままであることを確かめる。
- I2, I3: `crates/sofel-outline/src/lib.rs` の単体テスト `adr0450_i3_composite_child_cache_layout_size` で `CompositeChildSlot`（`32` バイト）と `CompositeChildCache`（`200` バイト）のレイアウトサイズを検証する。
- I2: `crates/sofel-outline/tests/outline.rs` に `adr0450_i2_composite_child_cache_limits_and_errors` を追加し、`MAX_RECURSION` 境界、`MAX_POINTS` 上限境界、および `ft_error` を持つ位置でキャッシュが誤ヒットせず未キャッシュ時と同一の `OutlineError` を返すことを検証する。
- I4: `crates/sofel-font/tests/var.rs` に `adr0450_i4_hb_child_cache_parity_and_boundaries` を追加し、`SourceSerifVariable-Roman.ttf` と `RobotoFlex-Variable.ttf`（`wght=500`）の全グリフ `glyf_extents_with_scratch` 一致、ならびに合成フォントでの `USE_MY_METRICS` 後出し、バケット `277`（GID `30`、`263`、`640`）の 2-way 衝突上書き、リング周回、`MAX_DEPTH` 超過、`varied_glyf_control_box`、位置切替、`GlyphScratch::clear`、および `Font` 切替での全ビット一致を検証する。
  あわせて `crates/sofel-font/src/hb_glyf.rs` の単体テストとして `adr0450_i4_hb_child_cache_warm_zero_alloc_and_budget` を追加し、`HbChildSlot`（`24` バイト）と `HbChildCache`（`144` バイト）の構造体サイズ、2-way 衝突上書きと `16,384` 点リング周回および `budget_cost` 保持、さらに `prepare_context` による位置切替時の配列ポインタ（`as_ptr`）不変性を確認する。

## トレードオフ

- `Scratch` と `GlyphScratch` に合計約 `336.3` KiB（`344,408` バイト）の固定リングキャッシュを遅延確保する設計は、複合グリフを一切持たない呼び出しに対しては `Option<Box<_>>` の `8` バイト（`None`）のみを追加し、複合グリフを使う呼び出しでは数 MB のメモリ増と引き換えにせず `337` KiB 未満で反復コストを半減できる。
- 入れ子複合グリフ自体はキャッシュせず単純子要素のみをキャッシュするため、入れ子複合グリフの親レコード走査（`SourceSerifVariable-Roman` で `209` 回の参照）は残るが、循環検出と深度上限の整合性を単純に保てる。
- `Scratch` や `GlyphScratch` を 1 グリフごとに新規生成して即座に破棄する呼び出し形態ではキャッシュの恩恵を受けないが、複合グリフの同一呼び出し内ですら同一子要素を複数回参照する字形には効果があり、呼び出し側で作業領域を再利用する標準的な利用形態では最大の高速化を得られる。

## 参考文献

- [ADR 0179: 輪郭の点の数を FreeType と同じく 65535 に限り、複合グリフの成分の辺の数を HarfBuzz と同じく 16384 に限る](0179-bound-composite-glyphs-and-outline-points.md)
- [ADR 0185: 確保を数えるアロケータのために、テストのターゲットに限って unsafe を許す（ADR 0169 の修正）](0185-unsafe-counting-allocators-in-tests.md)
- [ADR 0254: ゼロ確保 gvar と 1 パス輪郭出力および CFF アクセラレータで可変と CFF の輪郭と幅を 0.50x 以下にする](0254-zero-alloc-gvar-streaming-outline-and-cff-accel.md)
- [ADR 0422: キー混成ハッシュと衝突時上書きでネイティブ TrueType の完成スロットを保持する](0422-retain-keyed-native-hinted-glyph-slots.md)
- [ADR 0428: キー混成ハッシュと衝突時上書きで自動ヒンティングの完成スロットを保持する](0428-retain-keyed-autohinted-glyph-slots.md)
- [ADR 0442: 自動ヒンティング完成スロットの差分圧縮と 8-way 化で 4 MiB 予算内に CJK コーパスを収容する](0442-compact-autohint-slot-ring-within-budget.md)
- [ADR 0448: gvar 全点タプル走査の直接加算化と glyf 輪郭およびバウンディングボックス経路の最適化](0448-fuse-gvar-all-points-and-streamline-glyf-paths.md)
