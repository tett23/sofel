# ADR 0254: ゼロ確保 gvar と 1 パス輪郭出力および CFF アクセラレータで可変と CFF の輪郭と幅を 0.50x 以下にする

Status: accepted

## 文脈

可変フォントの輪郭取得と送り幅計算、および CFF フォントの輪郭取得には、FreeType `37515cf5` と HarfBuzz `3df40d9b` に対して `2.4x` から `5.4x` の遅れが残っている。
[直近のベンチマーク記録](../research/2026-12-18-post-adr0252-bench/raw/bench-post-adr0252.tsv)によると、`RobotoFlex-Variable` の `wght=500` における `outline unscaled wght=500` は FreeType 比 `3.39x` および HarfBuzz 比 `4.18x` であり、`outline 48px wght=500` は FreeType 比 `3.13x` および HarfBuzz 比 `3.18x` である。
同様に、`SourceSerifVariable-Roman` の `wght=500` は `outline 48px wght=500` で FreeType 比 `2.74x` および HarfBuzz 比 `2.44x`、`advance wght=500` で FreeType 比 `5.43x` および HarfBuzz 比 `3.82x` を要している。
さらに、`AdobeVFPrototype` の `wght=500` は `outline unscaled wght=500` で FreeType 比 `1.87x` および HarfBuzz 比 `3.28x` を要し、静的 CFF の `SourceSansPro-Regular` も `outline unscaled` で HarfBuzz 比 `5.04x` である。

しかし、同じフォントでも静的 TTF の `RobotoFlex-Variable` はすでに互角以上の速度に達している。
同記録では、`RobotoFlex-Variable` の静的 `outline unscaled` は FreeType 比 `1.03x` および HarfBuzz 比 `0.99x` であり、静的 `advance` は FreeType 比 `0.08x` および HarfBuzz 比 `0.12x` である。
したがって、可変フォントと CFF に特有の確保、テーブル再解釈、二乗走査、および二重パス分解が 3 倍から 5 倍差の直接原因になっている。

そのため本 ADR は、`gvar` のタプル確保撤廃、`HVAR` と `Gvar` と `StoreScalars` の事前解決と平坦内積化、`load_simple` の輪郭終端カーソル化と非ヒント `Outlines::draw` の 1 パス直描き、ならびに `CffAccel` キャッシュと CFF 太らせ逆巻きの単一デコード化を導入する。
これらにより、FreeType と HarfBuzz に対するビット一致および各クレートの安全性制約を保ったまま、対象の可変と CFF の輪郭と幅を両参照比 `0.50x` 以下へ引き下げる方針を決める。

## 調査した事項

[2 倍差設計調査](../research/2026-12-18-beating-hb-ft-2x.md)と[構造調査](../research/2026-12-18-sofel-2x-speedup-investigation.md)に基づき、対象クレートの実装を精読して次の 4 つの構造的ボトルネックを特定した。

第一に、`crates/sofel-font/src/var/gvar.rs` の `gvar` 補間経路がタプルごとと輪郭ごとに `Vec<usize>` を確保している。
[point_indices](../../crates/sofel-font/src/var/gvar.rs#L527-L543) は共有または私有点リストが全点を指す場合でも `(0..count).collect()` で `Vec<usize>` を毎回ヒープ確保している。
さらに [infer_ft](../../crates/sofel-font/src/var/gvar.rs#L808-L856) と [infer_hb](../../crates/sofel-font/src/var/gvar.rs#L737-L789) は、非全点タプルにおける輪郭ループの中で毎回 `range.clone().filter(...).collect()` により `Vec<usize>` を確保している。
加えて [apply_gvar_ft](../../crates/sofel-font/src/var/gvar.rs#L311-L341) は呼び出しごとに `table(self.font)` で `gvar` テーブルを探索して開き直し、`ft_coords` を `scratch.coords` へ毎回詰め直している。

第二に、`crates/sofel-font/src/var.rs` の可変送り幅経路が毎グリフでテーブル探索と `ItemVariationStore` 復号を繰り返している。
[Instance::advance](../../crates/sofel-font/src/var.rs#L1415-L1420) は非ゼロ座標で [varied_advance](../../crates/sofel-font/src/var.rs#L1424-L1427) を呼び、単発呼び出しごとに一時 `GlyphScratch::default()` を作って `cache_store = false` で [advance_with_scratch_mode](../../crates/sofel-font/src/var.rs#L1445-L1476) へ入る。
その結果、`Location::prepare` が完了していても、毎グリフで `font.table(b"HVAR")`、`Hvar::new`、`hvar.advance_map()`、`hvar.store()` を再実行している。
その上、[item_delta](../../crates/sofel-font/src/var.rs#L2820-L2852) は `store.item_data(outer)` を毎グリフ開き直し、各列 `0..count` について `data.region_index(column)` のビッグエンディアン読取りと `data.delta(inner, column)` の行サイズ再計算を反復している。

第三に、`crates/sofel-outline/src/lib.rs` の輪郭読込みと描画が二乗走査と二重パスを実行している。
[load_simple](../../crates/sofel-outline/src/lib.rs#L1521-L1663) は `L1569` の点ループ内で `s.ends[0..].contains(&(base + index))` を呼んでおり、1 グリフにつき点数 $P$ と輪郭数 $C$ に対して $O(P \times C)$ の探索を行うほか、`L1579-L1580` でも毎グリフ `font.table(b"HVAR")` と `font.table(b"VVAR")` を探索している。
また [Outlines::draw](../../crates/sofel-outline/src/lib.rs#L809-L827) は、まず `self.load` で `Scratch::points` と `Scratch::tags` と `Scratch::ends` へ全点を書き込み、変形ループと `control_box` 走査を回した上で、次に [Scratch::decompose](../../crates/sofel-outline/src/lib.rs#L1384-L1397) から `Pen` へ分解する二段階構成になっている。

第四に、CFF の Font DICT と Private DICT の再パースおよび太らせ逆巻き時の二回デコードが負荷になっている。
[load_cff_with_blend](../../crates/sofel-outline/src/cff.rs#L262-L419) は毎グリフで [Cff::subfont_with_blend](../../crates/sofel-font/src/cff.rs#L636-L654) を呼び、`FontDict::parse`、`PrivateDict::parse`、および `local_subrs` の `Index` 構築を繰り返している。
さらに太らせ有効時のヒント付き描画（[cff.rs](../../crates/sofel-outline/src/cff.rs#L352-L375) および [type1_darkening.rs](../../crates/sofel-outline/src/type1_darkening.rs#L362-L402)）では、1 回目のデコード後に `winding_momentum() < 0` だった場合に `Builder` を消去して `charstring::decode_hinted` をもう一度最初から実行している。
ここで [charstring.rs](../../crates/sofel-read/src/cff/charstring.rs#L545-L690) を確認すると、`build_map` による `HintMap` 構築は `reverse_winding` に依存せず、`reverse_winding` が影響するのは [darkening_offset](../../crates/sofel-read/src/cff/charstring.rs#L557-L605) の接線ベクトル符号反転だけである。

クレート制約については、[scripts/deps.txt](../../scripts/deps.txt#L112-L156) により `sofel-read` は `#![no_std]` と `#![forbid(unsafe_code)]` と `!no_alloc`、`sofel-font` は `#![no_std]` と `#![forbid(unsafe_code)]`、`sofel-outline` は `#![no_std]` と `#![deny(unsafe_code)]`（`tt_prepared.rs` の `OnceBoxSlot` のみ `#[allow(unsafe_code)]`、 [ADR 0144](0144-cache-native-truetype-size-preparation.md)）が課されている。

## 実装すること

### 1. `gvar` の `Vec` 確保撤廃と `FtScratch` / `HbScratch` 再利用

[crates/sofel-font/src/var/gvar.rs](../../crates/sofel-font/src/var/gvar.rs) の `FtScratch` と `HbScratch` に再利用バッファ `tuple_indices: Vec<usize>` と `infer_indices: Vec<usize>` を追加し、タプル単位および輪郭単位の一時 `Vec` 確保をすべて撤廃する。

`point_indices` を `fill_point_indices` へ置き換え、点番号が全点を指す場合（`None` または `points.is_all()`）は `out` へ一切書き込まずに `true` だけを返す。
`apply_ft` と `apply_hb` の全点分岐では `(0..count).zip(x.iter()).zip(y.iter())` でスライスを直接反復し、部分点分岐のみ `scratch.tuple_indices` を `clear` して埋める。
同様に `infer_ft` と `infer_hb` の内部実装を `infer_indices: &mut Vec<usize>` を受け取るヘルパへ移し、輪郭ごとの `filter` 結果を `clear` と `extend` で同一容量へ書き戻す。
公開の `infer_hb` 関数は既存の互換維持のため内部で一時作業領域を渡す薄いラッパとして残す。
さらに `Outlines` 側の `Context` には事前解決済みの `gvar` テーブル有無と `has_hvar` と `has_vvar` を保持させ、`apply_gvar_ft` の内部でも呼び出しごとの不要なテーブル探索を減らす。

### 2. `VarTables` キャッシュと平坦アクティブ列による可変送り幅の高速化

[crates/sofel-font/src/lib.rs](../../crates/sofel-font/src/lib.rs) の `Font<'a>`（[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md) の `shaping_tables` 拡張と両立する `Copy` 構造を維持）に事前開済みの `VarTables<'a>` ハンドルを持たせ、独立に構築した `VarTables<'a>` からも `PreparedHvar<'a>`、`PreparedVvar<'a>`、および `Gvar<'a>` を参照できるようにする。
`Font::new` では `fvar` テーブルが存在する場合にのみ `HVAR`、`VVAR`、`GVAR` / `gvar` を一度だけ開き、静的フォントの初期化コストを増やさずに全 `Instance` 問い合わせで `sfnt.table` 探索とヘッダ検証を省く。
`PreparedHvar` と `PreparedVvar` は `Hvar::new` または `Vvar::new`、`advance_map()`、`store()`、および `outer == 0` 用の事前開済み `PreparedItemData<'a>`（`rows` スライス、`row_size`、`words`、`long`、`item_count`）を `Copy` な値として保持し、`outer > 0` は `PreparedHvar::item_data` 経由で `PreparedItemData<'a>` を取得して単一スライス切出し `PreparedItemData::row(inner)` を行う。

あわせて [crates/sofel-font/src/var.rs](../../crates/sofel-font/src/var.rs) の `StoreScalars<S>` を拡張し、リージョン単位配列 `regions` に加えて `ItemVariationData`（`outer`）ごとの平坦アクティブ列スライス `active_cols` を生成する。
`Location::prepare_store`（または `StoreCacheEntry::resolve`）が `StoreScalars` を作る際、各 `outer` について `region_index(col)` を解決し、スカラーが非ゼロの列だけを昇順の `ActiveCol<S>`（`row_offset: u32`、`width: u8`、`scalar: S`）として `active_cols` へ詰める。
ここで `row_offset` は [item_variation.rs](../../crates/sofel-read/src/item_variation.rs#L84-L86) が許容する最大行バイト幅（`u16::MAX * 4 = 262,140` バイト）を溢れさせないよう `u32` とする。
昇順列を保つことで `HbF32` の浮動小数点加算順序が従来の左から右の累積と完全に一致し、非ゼロ列だけを読むため `SourceSerifVariable` のような疎な軸指定でゼロ列のデコードをすべて飛ばせる。
さらに `Ft` 算術と全列密評価に向けては、1 行分の連続バイト列 `row = &rows[inner * row_size ..][..row_size]` を 1 回の境界検査で切り出し、固定長チャンクで読める構造にして自動ベクトル化を効かせる。
これにより `Instance::advance` は `HVAR` が存在する限り `GlyphScratch::default()` をスタック確保せず、単発呼び出しでも準備済み `Hvar` と `StoreScalars` だけで即座に送り幅を返せる。

### 3. `load_simple` の $O(1)$ カーソル化と非ヒント `Outlines::draw` の 1 パス直描き化

[crates/sofel-outline/src/lib.rs](../../crates/sofel-outline/src/lib.rs#L1569) の `load_simple` における `s.ends[0..].contains(&(base + index))` を廃止し、`contour_base` から単調に前へ進める輪郭終端カーソル `end_cursor` による $O(1)$ 判定へ置き換える。
あわせて `load_simple` と `load_composite` 内の `font.table(b"HVAR")` と `font.table(b"VVAR")` の毎グリフ探索を、`Font::var_tables()` から `Context` へ渡した真偽値フラグに置き換える。

次に、[Outlines::draw](../../crates/sofel-outline/src/lib.rs#L809-L827)（および内部の 1 パス直描き経路）で、VARC 以外かつ非ヒント時の輪郭を `Scratch::points` と `Scratch::tags` と `Scratch::ends` へ溜めずに直接 `Pen` へ流す。
`Outlines::draw` が返す `OutlineInfo` には `cbox: CBox` が含まれるため、直描きシンクは座標変換後の点を `Pen` へ渡すと同時にレジスタ上の `min_x` / `min_y` / `max_x` / `max_y` を更新し、配列全体の 2 周目となる `control_box` ポストパスを省く。
さらに呼び出し側が `CBox` すら必要としない用途（将来の直接ラスタライズ連携や内部描画補助）向けに、定数ジェネリクス `const COMPUTE_CBOX: bool` で `CBox` 集計も省略できる `draw_streaming` 経路を内部へ備える。

具体的なフォーマット別の 1 パス直描き手順は次のとおりである。

- **非ヒント CFF と CFF2**: `DirectCffPenSink` が `PathSink` を実装し、1 輪郭の開いた先頭点だけを 1 点先読み状態として保持して `Builder::close_contour` と等価な終端重複除去および 1 点輪郭破棄をその場で判定しつつ、点座標への `FontMatrix` と平行移動と `scale` を適用して `pen` へ直接出力し、`outline_limits`（[ADR 0179](0179-bound-composite-glyphs-and-outline-points.md)）の点数と輪郭数はカウンタだけで検査する。
- **非ヒント単純 `glyf`（静的）**: [load_glyph](../../crates/sofel-outline/src/lib.rs#L1467) で `pp1_x` が点読取り前に確定する性質を活かし、`Simple`（[glyf.rs](../../crates/sofel-read/src/glyf.rs#L186)）から輪郭ごとに点とタグを読みながら `pp1_x` 減算とスケーリング、FreeType 互換の中点補間、および `pen` 出力を 1 パスで完了させる。
- **非ヒント単純 `glyf`（可変）**: `gvar` 適用時に `Scratch::varied` と `Scratch::tags` へ 1 度だけ書き込み、そのスケーリング済み出力を `Scratch::points` と `Scratch::ends` へ書き戻さずにその場で `pen` へ分解する。

一方、`Outlines::load`（点配列を `Scratch` に保持する契約）および複合グリフとヒンティング経路では従来どおり `Scratch` へ格納する。

### 4. `CffAccel` キャッシュ導入と CFF 太らせ逆巻きの単一デコード化

[crates/sofel-font/src/cff.rs](../../crates/sofel-font/src/cff.rs) に `CffAccel<'a>` を追加し、`Cff` から解決した全 `Subfont<'a>`（`PrivateDict`、`LocalSubrs`、`CffMatrix`）の配列（`0..fd_count`、最大 `256` エントリ）と、高速な FD 索引 `FdLookup<'a>`、および `GlobalSubrs` と `CharStrings` と `Charset` の参照を構築時に一括解決して不変のまま保持する。
`FdLookup` は `FDArray` がない場合は固定 `0`、`FdSelect` 形式 `0` は生バイトスライスの直接索引、形式 `3` は全グリフ分の `Vec<u8>`（または範囲数が多い場合のみテーブル展開、なお [ft_fd_select](../../crates/sofel-font/src/cff.rs#L271-L277) が形式 `4` を拒む仕様はそのまま維持）を保持して、毎グリフの二分探索と `FontDict::parse` と `PrivateDict::parse` と `ft_index` を完全に排除する。
CFF1 では既定ブレンドで `CffAccel` をフェイス単位で 1 回だけ構築し、CFF2 では指定座標のブレンドで不変の `CffAccel` を構築して `cached_ft_coords` を保持する。

`sofel-outline` 側では [Outlines](../../crates/sofel-outline/src/lib.rs#L630-L641) に `OnceBoxSlot<Arc<CffAccel<'data>>>`（[tt_prepared.rs](../../crates/sofel-outline/src/tt_prepared.rs#L90-L127) と同一パターンで `&Arc<CffAccel<'data>>` を共有し、`Sync` と共有複製を両立）を保持し、初回描画時に不変値として遅延初期化する。
さらに `Outlines::with_location` では、CFF1 の場合は既存の `OnceBoxSlot<Arc<CffAccel<'data>>>` から `Arc::clone` により再確保なしでキャッシュを共有し、CFF2 の場合は新しい座標向けに新しい `OnceBoxSlot::new()` を割り当てる。
あわせて `draw_bare_cff` 等の公開互換経路も内部で再利用できるよう `CffAccel` ベースの出力関数を用意する。

さらに、CFF 太らせ逆巻き時の 2 回目デコードを廃止するため、アロケーションを持たない `sofel-read` の [hint.rs](../../crates/sofel-read/src/cff/hint.rs#L63) で `Hint` を `pub(crate)` に広げた上で `DarkeningRecorder` トレイトと `HintMapSnapshot` 型を定義し、`sofel-outline` 側の `Scratch` にテープ実装 `DarkeningTape`（`alloc::vec::Vec`）を置く。
`h.is_darkened()` が真のときは 1 回目の `decode_hinted_recorded` 実行中に通常どおり `Builder` へ出力しつつ（[ADR 0179](0179-bound-composite-glyphs-and-outline-points.md) のエラー検出順を 1 ビットも変えないため）、同時に太らせ前の幾何要素 `RecordedPathOp`（`MoveTo`、`LineTo`、`CurveTo`、`CloseOpenPath`）と変化した `HintMapSnapshot` を `DarkeningTape` へ記録する。
`winding_momentum() >= 0` ならそのまま 1 パスで完了し、`winding_momentum() < 0` の場合だけ `Builder` をリセットして `DarkeningTape` だけを `reverse_winding = true` で再生し、`darkening_offset` と `darkening_intersection` と記録済み `HintMapSnapshot` による `ds` 写像のみを適用する。
これにより、Type 2 charstring のバイトコード読取り、オペランドスタック演算、サブルーチン呼び出し、および `HintMap` 再構築の 2 回目実行が完全になくなる。

## 実装しないこと

- `crates/sofel-outline/src/tt_hint.rs` および `crates/sofel-outline/src/autofit/mod.rs` の変更（両者は [ADR 0258](0258-flat-hint-ir-and-zero-alloc-autofit.md) が担当する）。
- `sofel-read` への `alloc` 導入（`!no_alloc sofel-read` の維持）、`sofel-read` と `sofel-font` への `unsafe` 導入（`#![forbid(unsafe_code)]` の維持）、および `sofel-outline` の `tt_prepared.rs` 以外への `unsafe` 拡大。
- `Outlines::load`、`Outlines::load_truetype_*`、`Outlines::load_auto_hinted` を呼んだ後の `Scratch::points()`、`Scratch::point_tags()`、`Scratch::contour_ends()` の取得契約変更。
- FreeType と HarfBuzz に対する丸め規則、固定小数点精度、`CBox`、および [ADR 0179](0179-bound-composite-glyphs-and-outline-points.md) の制限発火位置の変更。

## 型とデータ構造

各クレートで追加または拡張する主要な型と公開または内部シグネチャは次のとおりである。

```rust
// crates/sofel-font/src/var/gvar.rs

#[derive(Clone, Debug, Default)]
pub struct FtScratch {
    coords: Vec<i32>,
    original: Vec<Point<i32>>,
    out: Vec<Point<i32>>,
    deltas: Vec<Point<i32>>,
    explicit: Vec<bool>,
    tuple_indices: Vec<usize>,
    infer_indices: Vec<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct HbScratch {
    working: Vec<Point<f32>>,
    original: Vec<Point<f32>>,
    pending: Vec<Point<f32>>,
    explicit: Vec<bool>,
    tuple_indices: Vec<usize>,
    infer_indices: Vec<usize>,
}
```

```rust
// crates/sofel-font/src/var.rs

#[derive(Clone, Copy, Debug)]
pub(crate) struct PreparedItemData<'data> {
    rows: &'data [u8],
    row_size: u32,
    words: u16,
    item_count: u16,
    region_index_count: u16,
    long: bool,
}

impl<'data> PreparedItemData<'data> {
    pub(crate) fn row(&self, inner: u16) -> Option<&'data [u8]>;
}

#[derive(Clone, Copy, Debug)]
pub struct PreparedHvar<'data> {
    table_bytes: &'data [u8],
    advance_map: Option<DeltaSetIndexMap<'data>>,
    store: Option<ItemVariationStore<'data>>,
    outer0: Option<PreparedItemData<'data>>,
}

impl<'data> PreparedHvar<'data> {
    pub(crate) fn item_data(&self, outer: u16) -> Option<PreparedItemData<'data>>;
}

#[derive(Clone, Copy, Debug)]
pub struct PreparedVvar<'data> {
    table_bytes: &'data [u8],
    advance_map: Option<DeltaSetIndexMap<'data>>,
    store: Option<ItemVariationStore<'data>>,
    outer0: Option<PreparedItemData<'data>>,
}

impl<'data> PreparedVvar<'data> {
    pub(crate) fn item_data(&self, outer: u16) -> Option<PreparedItemData<'data>>;
}

/// Pre-opened metric and glyph variation tables borrowed from `Font<'data>`.
#[derive(Clone, Copy, Debug, Default)]
pub struct VarTables<'data> {
    pub(crate) hvar: Option<PreparedHvar<'data>>,
    pub(crate) vvar: Option<PreparedVvar<'data>>,
    pub(crate) gvar: Option<Gvar<'data>>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ActiveCol<S> {
    row_offset: u32,
    width: u8, // 1 = i8, 2 = i16, 4 = i32
    scalar: S,
}

#[derive(Clone, Debug, Default)]
pub struct StoreScalars<S> {
    regions: Vec<S>,
    all_zero: bool,
    active_cols: Vec<ActiveCol<S>>,
    outer_ranges: Vec<(u32, u32)>,
}
```

```rust
// crates/sofel-font/src/cff.rs

#[derive(Clone, Debug)]
enum FdLookup<'a> {
    SingleZero,
    Format0(&'a [u8]),
    Dense(Vec<u8>),
    Fallback(Option<FdSelect<'a>>),
}

/// Immutable cached CFF / CFF2 subfonts, Private DICTs, Local Subrs, and FDSelect lookup.
#[derive(Clone, Debug)]
pub struct CffAccel<'a> {
    cff: Cff<'a>,
    fd_lookup: FdLookup<'a>,
    subfonts: Vec<Option<Subfont<'a>>>,
    cached_ft_coords: Vec<i32>,
}

impl<'a> CffAccel<'a> {
    pub fn new(cff: Cff<'a>) -> Self;
    pub fn new_with_blend(cff: Cff<'a>, blend: &dyn BlendWeights, ft_coords: &[i32]) -> Self;
    pub fn new_with_instance(cff: Cff<'a>, instance: Instance<'_, 'a, '_, '_>) -> Self;
    pub fn subfont(&self, glyph: GlyphId) -> Option<&Subfont<'a>>;
}
```

```rust
// crates/sofel-read/src/cff/charstring.rs & hint.rs (no_std, no_alloc; Hint becomes pub(crate))

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HintMapSnapshot {
    pub(crate) valid: bool,
    pub(crate) scale: i32,
    pub(crate) edges: [hint::Hint; hint::MAX_EDGES],
    pub(crate) count: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RecordedPathOp {
    MoveTo { x: i32, y: i32, map_id: u32 },
    LineTo { x: i32, y: i32, map_id: u32 },
    CurveTo { c1: (i32, i32), c2: (i32, i32), to: (i32, i32), map_id: u32 },
    CloseOpenPath,
}

pub trait DarkeningRecorder {
    fn record_map(&mut self, map: &HintMapSnapshot) -> u32;
    fn record_op(&mut self, op: RecordedPathOp);
}

pub fn decode_hinted_recorded<P: PathSink + ?Sized, R: DarkeningRecorder + ?Sized>(
    charstring: &[u8],
    ctx: &Context<'_>,
    hinting: &Hinting,
    work: &mut Work,
    hint_work: &mut HintWork,
    sink: &mut P,
    recorder: &mut R,
) -> Result<Decoded, CharStringError>;

pub fn replay_darkened_ops<P: PathSink + ?Sized>(
    ops: &[RecordedPathOp],
    maps: &[HintMapSnapshot],
    hinting: &Hinting,
    sink: &mut P,
) -> Result<(), CharStringErrorKind>;
```

```rust
// crates/sofel-outline/src/cff.rs & lib.rs

#[derive(Clone, Debug, Default)]
pub(crate) struct DarkeningTape {
    maps: Vec<HintMapSnapshot>,
    ops: Vec<RecordedPathOp>,
}

struct DirectCffPenSink<'a, P: Pen> {
    pen: &'a mut P,
    matrix: sofel_font::CffMatrix,
    scale: (i64, i64),
    apply_scale: bool,
    points_count: usize,
    contours_count: usize,
    limit: Option<Limit>,
    cbox: Option<CBox>,
    // 1 輪郭の遅延開始および重複終端除去用の状態
    first_raw: Option<Point>,
    prev_raw: Option<Point>,
    moved: bool,
}
```

## 不変条件

- I1: 任意の可変フォントおよび任意の `Location`（未準備、部分準備、全準備、`SourceFont` 不一致を含む）と任意の `FtScratch` / `HbScratch` 再利用列において、`apply_gvar_ft`、`apply_gvar_hb`、`Instance::advance`、`Instance::v_advance`、`Instance::ft_h_advance`、および `Outlines::draw` の出力は変更前の実装と全ビット一致する。
- I2: ウォームアップ済みの `FtScratch`、`HbScratch`、`Scratch`、および事前準備済みの `Location` / `CffAccel` を用いた反復呼び出しにおいて、`apply_gvar_ft`、`apply_gvar_hb`、`Instance::advance`（`HVAR` あり）、単純 `glyf` 描画、および CFF 太らせ逆巻き描画の定常状態ヒープ確保回数は `0` 回になる。
- I3: 非ヒント時の `Outlines::draw`（1 パス直描き経路）が任意の静的 `glyf`、可変 `glyf`、CFF、および CFF2 グリフ（空グリフ、1 点縮退輪郭、始点終点一致輪郭、複合グリフ、`overlap` フラグ、および [ADR 0179](0179-bound-composite-glyphs-and-outline-points.md) の点数と輪郭数の制限境界を含む）に対して出力する `Pen` コマンド列、`OutlineInfo { overlap, cbox }`、および `Scratch::limit()` は、従来の `Outlines::load` と `Scratch::decompose` の二段階経路と完全一致する。
- I4: `CffAccel` を用いた CFF と CFF2 の `Outlines::draw` および `Outlines::load` は、CID キーあり（`FDSelect` format 0 と 3）、`FDArray` なし、複数 Font DICT の異なる `units_per_em`、および CFF2 の座標変更をまたぐ連続描画において、毎グリフ `subfont_with_blend` を呼ぶ従来実装と全コマンドおよび `CBox` が一致する。
- I5: `DarkeningTape` による CFF 太らせ逆巻き再生は、正負の `winding_momentum` が混在する連続描画、複数 `HintMap` 切替え（`hintmask` を含む）、`OutlineLimit` 超過、および途中エラー発生時において、従来の 2 回 `decode_hinted` と同一の輪郭点、タグ、およびエラーを返す。
- I6: `sofel-read` は `#![no_std]`、`!no_alloc`、`#![forbid(unsafe_code)]` を維持し、`sofel-font` は `#![no_std]`、`#![forbid(unsafe_code)]` を維持し、`sofel-outline` は `#![no_std]` および `tt_prepared.rs` 以外での `#![deny(unsafe_code)]` を維持する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空の輪郭点、`is_all()` タプル、および複数輪郭に私有点が散在する `gvar` グリフ | 変更前と全点一致し、ウォームアップ後の `FtScratch` / `HbScratch` 確保が `0` 回になる | I1, I2 |
| `HVAR` あり、`HVAR` なし（`gvar` 幻の点）、`DeltaSetIndexMap` あり、およびゼロ列を含む `SourceSerifVariable` | 単発 `Instance::advance` が変更前と全グリフ一致し、`HVAR` あり経路の確保が `0` 回になる | I1, I2 |
| 1 点のみの縮退輪郭、始点と終点が同一点の CFF 輪郭、およびオフカーブ連続の `glyf` 輪郭 | 1 パス `Outlines::draw` が従来 `load` + `decompose` と同一の `Pen` コマンドと `CBox` を返す | I3 |
| `MAX_POINTS` と `MAX_CONTOURS` ちょうどと 1 超過の静的/可変 `glyf` と CFF | 制限超過位置と `Scratch::limit()` が変更前と一致する | I3, I5 |
| `FDSelect` format 0 と 3 を持つ CFF / CFF2 と座標変更後の `Outlines::with_location` | `CffAccel` 経由の結果が非キャッシュ版と一致し、座標変更で誤った `PrivateDict` を使わない | I4 |
| `winding_momentum < 0` の CFF 太らせグリフと複数 `hintmask` 切替えを含む連続列 | 1 回デコードと `DarkeningTape` 再生で 2 回デコード版と全点一致し、確保が `0` 回になる | I2, I5 |

## 受けいれ条件

- A1: `cargo test -p sofel-read -p sofel-font -p sofel-outline -p sofel-conformance` が全件通過すること。
- A2: 計数アロケータを用いたテストで、ウォームアップ後の `apply_gvar_ft`、`apply_gvar_hb`、`Instance::advance`（`HVAR` あり）、単純 `glyf` と CFF の 1 パス `Outlines::draw`、および `DarkeningTape` による CFF 太らせ逆巻き描画の定常状態ヒープ確保回数が `0` 回であること。
- A3: `scripts/bench-compare.sh` を本 ADR 適用前（`--base`）と適用後（`--head`）で実行し、目標対象である `RobotoFlex-Variable`（`outline unscaled wght=500` と `outline 48px wght=500`）、`SourceSerifVariable-Roman`（`advance wght=500` と `outline 48px wght=500`）、`AdobeVFPrototype`（`outline unscaled wght=500` と `outline 48px wght=500`）、および `SourceSansPro-Regular`（`outline unscaled`）において、比較対象が存在する FreeType と HarfBuzz の両方に対して比率 `<= 0.50x`（2 倍以上の高速化）を達成すること。
- A4: `scripts/bench-compare.sh` の比較条件は、同一ホスト上で `--harness bench` を `--rounds 4` 以上（Linux 環境では `taskset -c 0` 固定）とし、[scripts/bench-compare.sh](../../scripts/bench-compare.sh#L50) と [bench/src/main.rs](../../bench/src/main.rs#L141) が最後の `--filter` だけを採用する仕様に合わせて `RobotoFlex-Variable`、`SourceSerifVariable-Roman`、`AdobeVFPrototype`、`SourceSansPro-Regular` の各フィルタごとに独立して実行し、同一 `testdata.lock` の HarfBuzz `3df40d9b` と FreeType `37515cf5` を基準に判定することとし、プロトタイプ実測で `A3` の `<= 0.50x` を満たせない場合は本 ADR を `accepted` へ進めず `discarded` へ遷移させること。
- A5: `scripts/check-deps.sh` が通過し、各クレートの `#![no_std]`、`!no_alloc`、および `unsafe` の禁止と限定のルールに違反がないこと。

## テスト設計

- `adr0254_i1_i2_gvar_zero_alloc_matches_reference`: `FtScratch` と `HbScratch` を再利用して `RobotoFlex-Variable` と `SourceSerifVariable-Roman` の全点タプル、私有点タプル、および複数輪郭グリフを連続評価し、全座標が変更前および FreeType/HarfBuzz と一致することを `crates/sofel-font/tests/var.rs` で検証し、ウォームアップ後のヒープ確保 `0` 回を [ADR 0185](0185-unsafe-counting-allocators-in-tests.md) に従う専用の計数アロケータ統合テスト（`crates/sofel-font/tests/adr0254_allocation.rs`）で検証する。
- `adr0254_i1_i2_var_tables_and_active_cols_advance_parity`: `Instance::advance` と `advance_with_scratch` と `ft_h_advance` を `SourceSerifVariable-Roman` と `RobotoFlex-Variable` と `AdobeVFPrototype` と `HVAR` なしフォントおよび `SourceFont` 不一致のケースで比較し、`HbF32` / `Ft` の全グリフ一致を `crates/sofel-font/tests/var.rs` で、ウォームアップ後確保 `0` 回を `crates/sofel-font/tests/adr0254_allocation.rs` で検証する。
- `adr0254_i3_one_pass_streaming_draw_matches_load_decompose`: `Outlines::draw` の 1 パス直描きと従来の `Outlines::load` + `Scratch::decompose` を、静的 `glyf`、可変 `glyf`、CFF、CFF2、空グリフ、1 点縮退輪郭、始点終点一致輪郭、複合グリフ、および [ADR 0179](0179-bound-composite-glyphs-and-outline-points.md) の境界フォントで全件突き合わせ、`Pen` コマンド列と `OutlineInfo` と `Scratch::limit()` の一致を検証する（`crates/sofel-outline/tests/`）。
- `adr0254_i4_cff_accel_cid_and_cff2_location_switch`: `SourceSansPro-Regular`、CID キー付き CFF（`FdSelect` format 0 と 3）、および `AdobeVFPrototype`（CFF2、`Outlines::with_location` による座標変更含む）で、`CffAccel` 経路と毎グリフ `subfont_with_blend` 経路の出力が全グリフ一致することを検証する（`crates/sofel-outline/tests/cff.rs`）。
- `adr0254_i2_i5_darkening_tape_single_pass_reverse_winding`: `winding_momentum < 0` かつ `hintmask` 切替えを持つ CFF グリフと `OutlineLimit` 超過ケースを `DarkeningTape` 付き単一デコードと従来の 2 回 `decode_hinted` で比較し、輪郭点とタグとエラーの一致を `crates/sofel-outline/tests/cff.rs` で、ウォームアップ後確保 `0` 回を [ADR 0185](0185-unsafe-counting-allocators-in-tests.md) に従う専用テスト（`crates/sofel-outline/tests/adr0254_allocation.rs`）で検証する。
- `adr0254_a3_a4_bench_compare_var_and_cff_half_hb_ft`: プロトタイプ完成後に `RobotoFlex-Variable`、`SourceSerifVariable-Roman`、`AdobeVFPrototype`、`SourceSansPro-Regular` の 4 パターンそれぞれについて `scripts/bench-compare.sh --subject adr0254-<target> --harness bench --filter <pattern> --rounds 4` を個別に実行し、対象項目すべてで FreeType 比および HarfBuzz 比 `<= 0.50x` を満たすか判定する（未達時は本 ADR を `discarded` とする）。

## トレードオフ

`Font<'a>` へ `VarTables<'a>`（`PreparedHvar`、`PreparedVvar`、`Gvar`）を持たせると、可変フォントの `Font::new` 時に最大 3 回の追加テーブル検証が走る。
しかし、各検証は `fvar` テーブルがある場合だけに限定され、ヘッダのオフセット確認だけで完了するため数マイクロ秒にも満たず、全グリフで毎回の `sfnt.table` 探索とヘッダ復号を繰り返す損失よりはるかに小さい。

また、`StoreScalars<S>` 内にアクティブ列スライス `active_cols` を保持すると `Location::prepare_store` の構築メモリが増える。
しかし、疎な可変軸を持つ `SourceSerifVariable` 等でゼロ列の乗算と `region_index` 復号を根絶できるため、メモリ増分より反復時の計算量削減の利点が上回る。

同様に、`Arc<CffAccel<'data>>` を `Outlines` 内の `OnceBoxSlot` に遅延保持する設計は、初回 CFF 描画時に最大 `256` 個分の `Subfont` 用領域と `FdLookup` 領域を確保する。
対して、`Outlines::new` だけを実行して 1 文字も描かない呼び出し（`outlines new` ベンチマーク）では遅延構築により構築費が増えず、連続描画では毎グリフの `PrivateDict::parse` と `FontDict::parse` を完全に消せる。

なお、`Outlines::draw` を 1 パス直描きへ切り替えると、`Outlines::draw` 呼び出し後の `Scratch::points()` には直前グリフの点列が残らなくなる。
しかし `Scratch::points()` を読む契約は従来どおり `Outlines::load` とヒンティング付き `load_*` が担っており、`Outlines::draw` の仕様を保ったまま中間コピーと `control_box` ポストパスを省く本分離が最も安全である。

## 参考文献

- [docs/research/2026-12-18-beating-hb-ft-by-2x.md](../research/2026-12-18-beating-hb-ft-by-2x.md)
- [docs/research/2026-12-18-sofel-2x-speedup-investigation.md](../research/2026-12-18-sofel-2x-speedup-investigation.md)
- [docs/research/2026-12-18-post-adr0252-bench/raw/bench-post-adr0252.tsv](../research/2026-12-18-post-adr0252-bench/raw/bench-post-adr0252.tsv)
- [crates/sofel-font/src/var.rs](../../crates/sofel-font/src/var.rs)
- [crates/sofel-font/src/var/gvar.rs](../../crates/sofel-font/src/var/gvar.rs)
- [crates/sofel-font/src/cff.rs](../../crates/sofel-font/src/cff.rs)
- [crates/sofel-read/src/cff/charstring.rs](../../crates/sofel-read/src/cff/charstring.rs)
- [crates/sofel-read/src/cff/hint.rs](../../crates/sofel-read/src/cff/hint.rs)
- [crates/sofel-outline/src/cff.rs](../../crates/sofel-outline/src/cff.rs)
- [crates/sofel-outline/src/lib.rs](../../crates/sofel-outline/src/lib.rs)
- [ADR 0003: クレート階層と不変設計](0003-crate-layers.md)
- [ADR 0005: 適合テストの基準](0005-conformance-tests.md)
- [ADR 0011: glyf の輪郭](0011-glyf-outlines.md)
- [ADR 0018: 輪郭の pp1.x のずらし（幻の点）](0018-phantom-point-shift.md)
- [ADR 0021: CFF と CFF2](0021-cff-outlines.md)
- [ADR 0027: 可変フォント](0027-variable-fonts.md)
- [ADR 0030: 変化量の評価の修正](0030-variation-evaluation-corrections.md)
- [ADR 0048: FreeType の送り幅を初回の問い合わせに合わせる](0048-freetype-advance-query-state.md)
- [ADR 0064: FreeType のヒンティングと描画モード](0064-freetype-hinting-and-render-modes.md)
- [ADR 0144: ネイティブ TrueType サイズ準備のキャッシュ](0144-cache-native-truetype-size-preparation.md)
- [ADR 0179: 複合グリフと輪郭点の境界上限](0179-bound-composite-glyphs-and-outline-points.md)
- [ADR 0185: 確保を数えるアロケータのために、テストのターゲットに限って unsafe を許す](0185-unsafe-counting-allocators-in-tests.md)
- [ADR 0248: Location 生成時の VariationStore と gvar 共有タプル係数の遅延計算](0248-defer-variation-store-and-gvar-scalars-in-location.md)
- [ADR 0256: AOT シェーピング加速器、文脈 DFA、SoA バッファ、および遅延構築による HarfBuzz 比 0.50x 以下への高速化](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- [ADR 0258: フラットヒント IR とゼロ確保自動ヒンティング](0258-flat-hint-ir-and-zero-alloc-autofit.md)
