# ADR 0257: サブセット閉包のゼロ確保化、CSR 依存 DAG、および単一アリーナ直列化により HarfBuzz 比 0.50x 以下を達成する

Status: accepted

## 文脈

[直近のベンチマーク記録](../research/2026-12-18-post-adr0252-bench/raw/bench-post-adr0252.tsv) において、`sofel-subset` の事前準備あり経路（`Prepared`）と複雑スクリプトの未準備経路は、いずれも HarfBuzz `hb-subset` に対して `0.50x` 以下（2 倍以上の速度差）へ達していない。
具体的には、事前準備済みのサブセットでも `SourceHanSans-Regular_subset` が `1.08x` から `1.17x`（CI では `1.02x` から `1.13x`）、`NotoNastaliqUrdu-Bold` が `1.15x` から `2.52x`、`Roboto-Regular` が `1.48x` から `2.64x` に留まっている。
さらに、未準備の `NotoNastaliqUrdu-Regular.ttf` 64 文字サブセットは `7.68x` から `8.60x`（CI では `7.08x` から `8.34x`）の遅延を起こしている。

[2 倍化設計調査](../research/2026-12-18-beating-hb-ft-by-2x.md) と [2 倍高速化構造調査](../research/2026-12-18-sofel-2x-speedup-investigation.md) が特定した主因は、閉包計算とテーブル直列化に集中するヒープ確保と反復走査にある。
未準備および準備済みの双方で実行される `layout` 閉包は、候補ルールごとに複数本の `Vec` を確保して非短絡の交差判定を回し、集合演算の `BitSet` も変更のたびに全ワードの `popcount` 再集計と一時 `Vec` 確保を伴う切り詰めを行う。
また、[ADR 0249](0249-optimize-cff-subset-subr-closure-fdselect-and-parsed-buffers.md) までで `Prepared` は文字対応表と CFF トークン列のみを保持しているため、`Plan::with_prepared` でも毎回 OpenType テーブルを再解析して GSUB、`glyf`、および `COLR` の閉包をやり直しており、直列化段でもテーブルごとに独立した `Serializer` と `Vec<u8>` を確保している。

本 ADR は、`sofel-subset` の `#![no_std]` と `#![forbid(unsafe_code)]` 制約および `hb-subset` とのバイト出力一致を維持したまま、`NotoNastaliqUrdu` 64 文字と `Prepared` サブセットを HarfBuzz 比 `0.50x` 以下へ短縮する 4 本の設計レバーを決定する。
具体的には、ゼロ確保の文脈閉包走査、増分 `BitSet::len` 更新とインプレース切り詰め、`Prepared` 内の CSR 依存 DAG とリロケータブル CFF 中間表現、および単一アリーナ直列化を導入する。

## 調査した事項

対象コードの行単位精査から、4 つのボトルネック箇所と現在の制約を次のとおり確認した。

- **文脈ルール走査の毎回確保と非短絡判定**（[context.rs](../../crates/sofel-subset/src/layout/context.rs#L203-L248)、[L308-L447](../../crates/sofel-subset/src/layout/context.rs#L308-L447)、[closure.rs](../../crates/sofel-subset/src/layout/closure.rs#L17-L87)）:
  `offsets()`（`context.rs:238-248`）がオフセット列ごとに `Vec<D<'_>>` を確保し、`chain_rule()`（`context.rs:212-235`）がルールごとに `backtrack`、`input`、`lookahead`、`lookups` の 4 本の `Vec` を `ChainRule`（`context.rs:203-209`）へ確保している。
  同様に `rule()`（`context.rs:99-119`）は 2 本、`chain3()`（`context.rs:285-304`）は 4 本の `Vec` を確保する。
  加えて `chain_all_intersect`（`context.rs:436-447`）は `b`、`i`、`l` の 3 列をすべて評価してから論理積を取るため短絡しない。
  さらに `Closure`（`closure.rs:17-27`）は `done_count` と `done_set` に `BTreeMap` を使い、`recurse_lookups`（`context.rs:308-361`）は呼び出しごとに `BitSet::new()` と `c.parent().clone()` や `c.glyphs.clone()` を実行している。
- **`BitSet` の全ワード走査と `truncate` の一時 `Vec` 確保**（[bits.rs](../../crates/sofel-subset/src/bits.rs#L115-L157)、[L228-L251](../../crates/sofel-subset/src/bits.rs#L228-L251)）:
  `add_range`（`bits.rs:115-135`）、`union`（`bits.rs:233-242`）、および `subtract`（`bits.rs:245-251`）は毎回 `recount()`（`bits.rs:228-230`）を呼び出し、`self.words` 全域の `count_ones()` を合計している。
  また `truncate`（`bits.rs:149-152`）は `self.iter().filter(|&x| x >= v).collect()` で一時 `Vec<u32>` を確保した後に `remove` を繰り返している。
- **`Prepared` における依存グラフとレイアウト索引の欠如**（[prepared.rs](../../crates/sofel-subset/src/prepared.rs#L62-L123)、[plan.rs](../../crates/sofel-subset/src/plan.rs#L582-L814)）:
  `Prepared`（`Accel`、`prepared.rs:62-79`）は `unicode_to_gid`、`gid_to_unicodes`、`unicodes`、`has_seac`、`cff`、および `cmap_sets` のみを保持している。
  そのため `Plan::with_prepared`（`plan.rs:214-223`）でも、`closure_glyphs_lookups_features`（`plan.rs:666`）、`colr::closure`（`plan.rs:694`）、`add_gid_and_children`（`plan.rs:791-793`）のすべてが未準備経路と同一のテーブル走査を毎回実行している。
- **テーブル単位の `Serializer` 分断と CFF 再エンコードの都度走査**（[tables/mod.rs](../../crates/sofel-subset/src/tables/mod.rs#L91-L128)、[L318-L327](../../crates/sofel-subset/src/tables/mod.rs#L318-L327)、[room.rs](../../crates/sofel-subset/src/room.rs#L32-L51)、[serialize.rs](../../crates/sofel-write/src/serialize.rs#L134-L144)、[cff/mod.rs](../../crates/sofel-subset/src/tables/cff/mod.rs#L884-L889)、[L1128-L1166](../../crates/sofel-subset/src/tables/cff/mod.rs#L1128-L1166)）:
  `Plan::execute` はテーブルごとに `Tables`（`BTreeMap<Tag, Vec<u8>>`）へ独立な `Vec<u8>` を溜め、`subset_table` ごとに新しい `Serializer::new()` を構築し、さらに `finish_table` 内の `repack` と最後の `sofel_write::build_sfnt` で再度バイト列を複製している。
  [room.rs](../../crates/sofel-subset/src/room.rs#L32-L51) にテーブル長の見積り関数 `estimate` がすでに存在するものの、`Serializer` の初期容量には使われていない。
  また CFF サブセットは `CffCache`（`cff/mod.rs:884-889`）が保持する `Parsed`（[cs.rs](../../crates/sofel-subset/src/tables/cff/cs.rs#L621) の `values: Vec<Tok>` を内包）を毎回 2 回走査して `encoded_len` と `encode` を実行し、`serialize`（`cff/mod.rs:1609-1889`）も文字列 INDEX と DICT オペランドごとに小さな `Vec<u8>` を確保している。

なお、`sofel-subset` はクレートルート（[lib.rs](../../crates/sofel-subset/src/lib.rs#L17-L18)）で `#![no_std]` と `#![forbid(unsafe_code)]` を強制しており、本 ADR の全設計はこの制約の内部で完結する。

## 実装すること

### 1. ゼロ確保の文脈閉包走査と作業バッファの再利用

`crates/sofel-subset/src/layout/context.rs` から `offsets()`、`rule()`、`chain_rule()`、および `chain3()` の `Vec` 確保を取り除き、`D<'a>` 上を直接参照するゼロコピービューとイテレータへ置き換える。
具体的には、2 バイトおよび 3 バイト幅の整数配列を表す `UintSliceView<'a>` とオフセット反復子 `offset_views()`、`Record` 配列ビュー `RecordSliceView<'a>`、ならびに `RuleView<'a>`、`ChainRuleView<'a>`、および `Chain3View<'a>` を定義する。

さらに、`chain_all_intersect` を短絡評価の `chain_all_intersect_view` へ改め、呼び出し側の状態に応じて最も棄却率が高い列から順に検査し、不一致が出た時点で残りの列を評価せずに打ち切る。
`ClassDef` 照合では `ClosureScratch` 内に再利用可能な `class_cache`、`covered_pool`、`pos_pool`、`temp_glyphs`、および `bitset_pool` を持たせ、`recurse_lookups` 内の `BitSet::new()` と `clone()` を `BitSet::copy_from`（容量再利用コピー）へ置き換える。

加えて、`Closure`（`closure.rs:24-25`）の訪問済み管理（`done_count` と `done_set`）を `BTreeMap<u32, ...>` から `ClosureScratch` 内のルックアップ添字付き `Vec` へ移し、`LookupClosure`（`closure.rs:380-387`）は既存の `visited` と `inactive` を再利用するとともに `closure_lookups`（`closure.rs:442`）の一時 `Vec` 収集を省き、`Closure::subtable` と `Closure::single` の一時 `Vec`（`add`）を `ClosureScratch::scratch_gids: Vec<u32>` の再利用または直接 `output.add` へ変更する。
これにより、初回バッファ確保後の定常状態では、文脈閉包ループ内のヒープ確保をゼロにする。

### 2. `BitSet` の増分 `len` 追跡とインプレース `truncate`

`crates/sofel-subset/src/bits.rs` の `BitSet::add_range`、`BitSet::union`、および `BitSet::subtract` について、操作完了後の全配列 `recount()` を廃止し、変更したワードごとに差分を `self.pop` へ反映する。
各ワード `w` を更新する際は、更新前の `u64::from(old.count_ones())` と更新後の `u64::from(new.count_ones())` の差だけを加減算する。
`union` と `subtract` では `0..self.words.len().min(other.words.len())` の範囲だけを走査し、`other` 側の空ワードや `self` の非共有末尾ワードをスキップする。

また、`BitSet::truncate(&mut self, v: u32)` を一時 `Vec<u32>` を作らないインプレース処理へ書き換える。
境界ワード位置 `(w, b) = split(v)` より後ろのワード `self.words[w + 1..]` の `count_ones()` 合計と、境界ワード `w` におけるマスク `!((1u64 << b) - 1)` 部分の `count_ones()` を `self.pop` から減算し、ワード `w` をマスクで潰した上で `self.words.truncate` で縮める（ただし確保済み容量は維持する）。
これと合わせて、単調な集合代入用の `BitSet::copy_from(&mut self, other: &BitSet)` を設け、再帰時の `clone()` による新規ヒープ確保を防ぐ。

### 3. `Prepared` の CSR 依存 DAG と事前索引済みルックアップ

`crates/sofel-subset/src/prepared.rs` の `Accel` を拡張し、フォント全体の静的な依存関係を保持する CSR（Compressed Sparse Row）形式の有向非巡回または一般グラフ `CsrGraph` と事前索引済みレイアウト表現 `PreparedLayout` を構築時に用意する。
なお、HarfBuzz との出力一致（[ADR 0022](0022-subsetting.md)）を一切損なわないため、無条件辺と条件付き閉包を厳密に分離して格納する。

第一に、無条件のグリフ依存は直接 `CsrGraph` として表現する。
`glyf` 複合グリフ辺（`glyf_edges: CsrGraph` とグリフ長 `glyf_byte_lens: Vec<u32>`）、`COLR` v0 と v1 の到達辺（`colr_glyph_edges`、`colr_layer_edges`、`colr_palette_edges`、および `colr_var_edges`）、`VARC` 成分辺（`varc_edges: CsrGraph`）、および `CFF seac` 成分辺（`seac_edges: CsrGraph`）を構築する。
`glyf` の BFS 展開時は `glyf_byte_lens` と `glyf_edges` を用いて既存の `budget` と `ops` 上限（[plan.rs](../../crates/sofel-subset/src/plan.rs#L785-L798)）を同一順序で消費し、予算超過の判定を含めて `hb-subset` と一致させる。

第二に、GSUB と GPOS の双方のレイアウト閉包（[ADR 0242](0242-include-nested-lookups-in-prepared-chain-rules.md) で扱った入れ子遷移を含む）は、テーブル別の `PreparedLayout`（`layout_gsub` と `layout_gpos`）へ事前コンパイルする。
各ルックアップ `L` に対して、対象となる先頭グリフ集合 `lookup_triggers[L]`、1 対 1 または 1 対多の無条件置換 CSR `single_multi_edges[L]`、合字の成分条件列 `LigatureClause` 配列、ならびに文脈および連鎖文脈の事前索引節 `ContextClause` 配列を用意する。
さらに、デフォルト条件（全スクリプトと `DEFAULT_LAYOUT_FEATURES`、かつ既定軸座標）向けの事前計算済みフィーチャからルックアップへの写像 `feature_to_lookups: CsrGraph` と、文字から直接初期グリフを引く高密度テーブル `bmp_to_gid`（BMP `0..0x10000` 向け平坦配列）および `non_bmp_to_gid`（BMP 外のソート済み配列）を備える。

これらにより、`Plan::with_prepared` は文字閉包後、`BTreeMap` やビッグエンディアン `D<'a>` 解析を一切通らずに、`BitSet` ベースの BFS と事前索引済み `LigatureClause` と `ContextClause` の照合のみで GSUB、`COLR`、`VARC`、`glyf`、および `CFF seac` の閉包と GSUB および GPOS の `lookup_intersects` 判定を完了できる。
ただし、`FeatureVariations` が動的に関与する可変インスタンスや非標準の `NO_LAYOUT_CLOSURE` または `Prepared` 構築に失敗した異常フォントでは、既存のテーブル解析経路へ安全にフォールバックする。

### 4. 単一アリーナ直列化バッファとリロケータブル CFF 中間表現

テーブル直列化時の断片的なヒープ確保を排除するため、単一アリーナ `TableArena` と再利用可能な `Serializer` ワークスペース、および [ADR 0249](0249-optimize-cff-subset-subr-closure-fdselect-and-parsed-buffers.md) を拡張したリロケータブル CFF 中間表現 `RelocCffBank` を導入する。

第一に、`sofel-write` の `Serializer` にバッファとオブジェクト領域を再利用する `reset_with_estimate(&mut self, estimated_bytes: usize)` メソッドを追加し、`Plan::execute` の全テーブルで単一の `Serializer` インスタンスを使い回す。
[room.rs](../../crates/sofel-subset/src/room.rs#L32-L51) の `room::estimate` が返す見積りバイト長をルートオブジェクトおよび `packed` バッファの事前予約容量に直結させ、`extend` や `zeros` による段階的 `realloc` を抑える。
さらに、`Plan::execute` 内の結果格納先を `BTreeMap<Tag, Vec<u8>>` から単一の連続バッファ `TableArena { data: Vec<u8>, entries: Vec<(Tag, Range<usize>)> }` へ置き換える。
各テーブルの終了時（`finish_table`）は独立した `Vec<u8>` を返さず、`TableArena::data` の末尾へ直接パッキング結果を書き込み、最後の `build_sfnt` も全テーブルの見積り合計から単一出力バッファを一括確保して組み立てる。

第二に、`CffCache`（[cff/mod.rs](../../crates/sofel-subset/src/tables/cff/mod.rs#L884-L889)）を [ADR 0249](0249-optimize-cff-subset-subr-closure-fdselect-and-parsed-buffers.md) のトークン圧縮配列から一歩進め、リロケータブル命令バイト列 `RelocCffBank` へ拡張する。
`Prepared::new` の時点で、ヒント以外の固定トークン列を連続バイト列 `ir_bytes: Vec<u8>` へ直列化しておき、書き換えが必要な箇所（`CALLSUBR`、`CALLGSUBR`、およびヒント削除時にスキップする区間）のみを小さなパッチ記録 `RelocPatch` として保持する。
サブセット実行時、ヒント保持かつ呼び出しなしのプログラムは `ir_bytes` の範囲コピー 1 回のみで出力完了し、呼び出しまたはヒント削除を伴うプログラムも `RelocPatch` 箇所だけを巡回してサブルーチン番号を解決し、`ProgramIndex` の単一連続バッファへ直接書き出す。
また、`cff::serialize`（`cff/mod.rs:1611, 1808-1813`）が都度生成している文字列 INDEX の `Vec<Vec<u8>>` や `op_bytes` の `Vec<u8>` も、スライス参照と固定長スタック配列へ置き換える。

## 実装しないこと

- `sofel-subset` の公開 API（`Plan::new`、`Plan::with_prepared`、`Plan::execute`、`Prepared::new`、`subset`）のシグネチャ変更、および `#![no_std]` と `#![forbid(unsafe_code)]` 制約の緩和。
- HarfBuzz 15.1.0 との出力互換規則、ならびに [ADR 0109](0109-subset-remaining-unsupported.md) に基づく `SubsetError::Unsupported` および `SubsetError::Malformed` の判定基準の変更。
- シェーピング（`sofel-shape`）、アウトライン（`sofel-outline`）、およびラスタライザ（`sofel-raster`）側の高速化（それらは別 ADR で扱う）。
- CFF2 におけるリロケータブル中間表現の事前キャッシュ（今回は CFF1 の `CffCache` 拡張を対象とし、CFF2 の通常確保削減は単一アリーナ経由の恩恵に留める）。

## 型とデータ構造

主要モジュールの追加および変更する型定義は次のとおりである。

```rust
// crates/sofel-subset/src/layout/context.rs

/// D<'a> 上の 2 バイトまたは 3 バイト幅整数列をゼロ確保で参照するビュー。
#[derive(Clone, Copy)]
pub(crate) struct UintSliceView<'a> {
    data: D<'a>,
    start: usize,
    count: usize,
    width: u8,
}

/// D<'a> 上の SequenceLookupRecord 配列 (u16, u16) をゼロ確保で参照するビュー。
#[derive(Clone, Copy)]
pub(crate) struct RecordSliceView<'a> {
    data: D<'a>,
    start: usize,
    count: usize,
}

/// Rule を Vec 確保なしで参照するビュー。
#[derive(Clone, Copy)]
pub(crate) struct RuleView<'a> {
    pub input_count: u16,
    pub input: UintSliceView<'a>,
    pub lookups: RecordSliceView<'a>,
}

/// ChainRule を 4 本の Vec 確保なしで参照するビュー。
#[derive(Clone, Copy)]
pub(crate) struct ChainRuleView<'a> {
    pub backtrack: UintSliceView<'a>,
    pub input_count: u16,
    pub input: UintSliceView<'a>,
    pub lookahead: UintSliceView<'a>,
    pub lookups: RecordSliceView<'a>,
}

/// ChainContextFormat3 をゼロ確保で参照するビュー。
#[derive(Clone, Copy)]
pub(crate) struct Chain3View<'a> {
    pub backtrack: UintSliceView<'a>,
    pub input: UintSliceView<'a>,
    pub lookahead: UintSliceView<'a>,
    pub lookups: RecordSliceView<'a>,
}

/// レイアウト閉包で再帰およびルックアップ走査を跨いで再利用する作業領域。
#[derive(Default)]
pub(crate) struct ClosureScratch {
    pub scratch_gids: Vec<u32>,
    pub class_cache: BTreeMap<u32, BitSet>,
    pub covered_pool: Vec<BitSet>,
    pub pos_pool: Vec<BitSet>,
    pub temp_glyphs: BitSet,
    pub bitset_pool: Vec<BitSet>,
    pub done_count: Vec<u64>,
    pub done_set: Vec<BitSet>,
}
```

```rust
// crates/sofel-subset/src/prepared.rs

/// CSR (Compressed Sparse Row) 形式の有向グラフ。
/// offsets.len() == node_count + 1、edges[offsets[u]..offsets[u + 1]] が u の隣接頂点群。
#[derive(Clone, Debug, Default)]
pub(crate) struct CsrGraph {
    pub offsets: Vec<u32>,
    pub edges: Vec<u32>,
}

/// 事前コンパイル済み合字ルールの節表現。
#[derive(Clone, Debug)]
pub(crate) struct LigatureClause {
    pub ligature_glyph: u32,
    pub component_range: core::ops::Range<u32>,
}

/// 事前コンパイル済み文脈ルールの節表現。
#[derive(Clone, Debug)]
pub(crate) struct ContextClause {
    pub input_count: u16,
    pub backtrack_range: core::ops::Range<u32>,
    pub input_range: core::ops::Range<u32>,
    pub lookahead_range: core::ops::Range<u32>,
    pub lookup_range: core::ops::Range<u32>,
    pub kind: ContextClauseKind,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ContextClauseKind {
    Glyph,
    Class,
    Coverage,
}

/// Prepared に保持する事前索引済み GSUB または GPOS 閉包構造。
#[derive(Clone, Debug, Default)]
pub(crate) struct PreparedLayout {
    pub lookup_count: u32,
    pub lookup_triggers: Vec<BitSet>,
    pub single_multi_edges: Vec<CsrGraph>,
    pub ligatures: Vec<LigatureClause>,
    pub ligature_components: Vec<u32>,
    pub lookup_ligature_offsets: Vec<u32>,
    pub clauses: Vec<ContextClause>,
    pub clause_values: Vec<u32>,
    pub clause_lookups: Vec<(u16, u16)>,
    pub lookup_clause_offsets: Vec<u32>,
    pub feature_to_lookups: CsrGraph,
}

/// Prepared::Accel の拡張フィールド。
pub(crate) struct Accel {
    // 既存フィールド (key, unicode_to_gid, gid_to_unicodes, unicodes, has_seac, cff, cmap_sets)
    pub bmp_to_gid: Vec<u32>,
    pub non_bmp_to_gid: Vec<(u32, u32)>,
    pub glyf_edges: CsrGraph,
    pub glyf_byte_lens: Vec<u32>,
    pub colr_glyph_edges: CsrGraph,
    pub colr_layer_edges: CsrGraph,
    pub colr_palette_edges: CsrGraph,
    pub colr_var_edges: CsrGraph,
    pub varc_edges: CsrGraph,
    pub seac_edges: CsrGraph,
    pub layout_gsub: Option<PreparedLayout>,
    pub layout_gpos: Option<PreparedLayout>,
}
```

```rust
// crates/sofel-subset/src/tables/cff/mod.rs と tables/mod.rs

/// CFF 命令列のリロケータブルパッチ種別。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum RelocKind {
    /// ローカルサブルーチン呼び出し直前の引数スロット。
    LocalSubr(u32),
    /// グローバルサブルーチン呼び出し直前の引数スロット。
    GlobalSubr(u32),
    /// drop_hints 時に除外する ir_bytes 上のバイト範囲長。
    HintSpan(u16),
}

/// 1 つのリロケーション位置。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RelocPatch {
    pub ir_offset: u32,
    pub kind: RelocKind,
}

/// 事前エンコード済みリロケータブル CFF プログラム群。
#[derive(Clone, Debug, Default)]
pub(crate) struct RelocCffBank {
    pub ir_bytes: Vec<u8>,
    pub program_ir_offsets: Vec<u32>,
    pub patches: Vec<RelocPatch>,
    pub program_patch_offsets: Vec<u32>,
    pub hint_dropped: Vec<bool>,
    pub has_calls: Vec<bool>,
}

/// Plan::execute 内で全テーブルの直列化結果を単一バッファへ集約するアリーナ。
#[derive(Default)]
pub(crate) struct TableArena {
    pub data: Vec<u8>,
    pub entries: Vec<(Tag, core::ops::Range<usize>)>,
}
```

## 不変条件

- I1: 任意のフォントおよび任意の `Input` において、本設計による `Plan::new`、`Plan::with_prepared`、`Plan::execute`、および `subset` の出力バイト列とエラー種別が、変更前の出力および `hb-subset` の期待結果とバイト単位で一致する。
- I2: `BitSet` に対する任意の操作列（`insert`、`add_range`、`remove`、`truncate`、`union`、`subtract`、`copy_from`）の後に、`bitset.len()` が `bitset.iter().count() as u64` と常に一致する。
- I3: `BitSet::truncate`、ならびにウォームアップ後の文脈閉包のルール走査（`UintSliceView`、`ChainRuleView`、`chain_all_intersect_view`、`ClosureScratch`）は、新たなヒープ確保を 0 回で行う。
- I4: `Prepared` 内の `CsrGraph`（`glyf_edges`、`colr_glyph_edges`、`varc_edges`、`seac_edges`）および `PreparedLayout` 上の BFS 閉包は、自己参照や相互循環を含む不正なフォント入力に対しても無限ループせず、有限回かつ既存の上限（`budget`、`ops`、`MAX_NESTING_LEVEL`、`MAX_LOOKUP_VISIT_COUNT`）に従って停止する。
- I5: `Prepared` の拡張フィールドを含む `Accel` は `Send + Sync` かつ不変であり、異なるスレッドから同一の `Prepared` を共有して並行に `Plan::with_prepared` と `execute` を実行してもデータ競合や結果の差異を生じない。
- I6: `RelocCffBank` が再配置して書き出す CFF1 CharString およびサブルーチン列は、ヒント保持およびヒント削除（`NO_HINTING`）ならびにサブルーチン保持および展開（`DESUBROUTINIZE`）の全組み合わせで、既存の `Parsed` ベース `Subrs::encode` とバイト一致する。
- I7: `TableArena` と再利用 `Serializer` による直列化は、`room::fit` による HarfBuzz 上限判定（256 倍制限および `OffsetOverflow` リパック）を変えず、`TableArena` 構築時の追加テーブル複製を行わない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空、1 要素、ワード境界跨ぎ（63 と 64 と 65）、全要素削除、巨大疎集合の `BitSet` に対する `add_range` と `truncate` と `union` と `subtract` | すべての操作後に `len()` が真の要素数と一致し、`truncate` のヒープ確保回数が 0 になる | I2, I3 |
| ルール数が 0 個、1 個、最大ネスト深さ超過、および循環参照する `SequenceLookupRecord` を含む GSUB テーブル | 非短絡時と同一の閉包集合を有限時間で返し、定常状態のルール走査確保が 0 になる | I1, I3, I4 |
| `glyf` 複合グリフの循環、予算上限超過、`COLR` v0 と v1 混在、`VARC` 再帰、および CFF `seac` を含むフォントでの `Plan::with_prepared` | 未準備経路（`Plan::new`）と同一の保持グリフ集合および `SubsetError::Limit` 判定になる | I1, I4, I5 |
| CFF1 においてヒント削除有無、サブルーチン呼び出し有無、および空プログラムが混在するフォント | `RelocCffBank` 出力が既存 `Subrs::encode` および `hb-subset` とバイト一致する | I1, I6 |
| 多数の小テーブルと巨大 `glyf` または `CFF ` を含むフォントの `Plan::execute` | `TableArena` 単一バッファへ出力され、リパックおよび 256 倍容量制限の判定結果が一致し、最終 sfnt がバイト一致する | I1, I7 |

## 受けいれ条件

- A1: `cargo test -p sofel-subset` および `cargo test -p sofel-conformance`（特に `harfbuzz_subset_hb`、`cff`、`prepared`、およびレイアウト関連スイート）の全テストが失敗およびスキップなしで通過すること。
- A2: [ADR 0185](0185-unsafe-counting-allocators-in-tests.md) に従う専用の統合テストファイル `crates/sofel-subset/tests/adr0257_allocation.rs`（`#![allow(unsafe_code)]` と `std::alloc::System` に委譲する `GlobalAlloc` を置く単一バイナリ）において、公開 API 経由で次の確保回数の上限を確認すること。
  - 文脈ルール 1,000 件の合成 GSUB フォントに対する `Plan::new` の閉包実行時、ルール数 $R$ に比例したヒープ確保（`0` 回のルール別 `Vec` 確保、総確保回数は $R$ に依存しない定数上限 `<= 64` 回）になること。
  - `Plan::execute` の直列化実行で、テーブルごとの `Vec<u8>` 確保を廃止し、テーブル数 $T$ に依存しない定数上限（`TableArena::data` と `Serializer` ワークスペースの初期確保および必要時の指数拡張を含め `<= 16` 回のバッファ確保）に収まること。
  - `Plan::with_prepared` の連続実行において、事前準備済み経路の確保回数が `0` 回（または固定サイズ結果返却用の `<= 8` 回）に収まること。
- A3: [ADR 0118](0118-profile-roadmap-performance-cases.md) および [ADR 0187](0187-compare-benchmarks-on-ci-arm-runner.md) の手順に従い、`scripts/bench-compare.sh --subject subset-0257 --base main --head HEAD --filter subset` で実測し、次の HarfBuzz 比目標をすべて達成すること。
  - `subset prepared`（`SourceHanSans-Regular_subset`、`NotoNastaliqUrdu-Bold`、`Roboto-Regular`）のすべてで HarfBuzz 比 `<= 0.50x`（2 倍以上の速度差）を達成すること。
  - `NotoNastaliqUrdu-Regular.ttf` 64 文字サブセット（通常および `retain-gids`）について、`Prepared` 経路で HarfBuzz 比 `<= 0.50x` を達成し、未準備経路でも HarfBuzz 比 `2.0x` 未満を達成すること。
  - その他の全 `subset` ベンチマーク項目（`Amiri`、`Roboto`、および `preprocess`）に有意な退行がないこと。
- A4: `scripts/check-deps.sh` が成功し、`sofel-subset`（`src/lib.rs` の `#![forbid(unsafe_code)]` を含む）および `sofel-write` が `#![no_std]` とライブラリの `unsafe` 禁止を維持すること。
- A5: プロトタイプ実装と `scripts/bench-compare.sh` 検証の結果、`hb-subset` とのバイト一致を維持したまま目標（`Prepared` および `NotoNastaliqUrdu 64` で `<= 0.50x`）に到達できないと判明した場合は、本 ADR のステータスを `discarded` へ遷移させて不採用理由と実測記録を追記すること。

## テスト設計

- `adr0257_i2_i3_bitset_incremental_pop_and_in_place_truncate`: 空集合、63/64/65 のワード境界、`add_range`、`union`、`subtract`、および `truncate` を実行し、`len()` が `iter().count()` と一致しかつ `truncate` 前後で `words.capacity()` と内部バッファ再確保が増えないことを検証する（`crates/sofel-subset/src/bits.rs` 内ユニットテスト、`unsafe` 不使用）。
- `adr0257_i1_i3_context_views_parity_and_short_circuit`: 合成 GSUB 形式 1 から 6 のルールセットに対して旧データ読取と `UintSliceView` / `ChainRuleView` / `chain_all_intersect_view` の一致および短絡動作を検証する（`crates/sofel-subset/tests/layout.rs`、`unsafe` 不使用）。
- `adr0257_a2_i3_dedicated_counting_allocator_bounds`: [ADR 0185](0185-unsafe-counting-allocators-in-tests.md) に従い、`#![allow(unsafe_code)]` と計数 `GlobalAlloc` を持つ唯一の専用統合テストバイナリから `Prepared::new`、`Plan::with_prepared`、`Plan::new`、および `Plan::execute` を呼び出し、文脈ルール数非依存の $O(1)$ 確保回数、`TableArena` の定数回数確保上限（`<= 16` 回）、および `Plan::with_prepared` の確保回数上限（`<= 8` 回）を検証する（`crates/sofel-subset/tests/adr0257_allocation.rs`）。
- `adr0257_i1_i4_i5_prepared_csr_dag_matches_unprepared_and_terminates`: `glyf` 循環と予算超過、`COLR` v0/v1、`VARC`、`CFF seac`、および入れ子 GSUB 文脈を含むフォント群で `Plan::with_prepared` が `Plan::new` と完全一致することと、複数スレッドで `Prepared` を共有して並行実行できることを検証する（`crates/sofel-subset/tests/prepared.rs`）。
- `adr0257_i1_i6_reloc_cff_bank_matches_legacy_encode`: ヒント有無、呼び出し有無、および空プログラムを含む CFF1 フォント群で、`RelocCffBank` による出力が既存のバイト列および `hb-subset` 出力と一致することを検証する（`crates/sofel-subset/tests/cff.rs`）。
- `adr0257_i1_i7_table_arena_preserves_room_limits_and_sfnt_parity`: 256 倍容量制限境界と `OffsetOverflow` リパックを含むテーブル群で、`TableArena` 経由の `Plan::execute` が出力バイト列およびエラー種別で従来実装と一致することを検証する（`crates/sofel-subset/tests/plan.rs`）。

## トレードオフ

`Prepared` に `CsrGraph`、`PreparedLayout`、および `RelocCffBank` を持たせると、`Prepared::new` 実行時の初回構築コストと常駐メモリ使用量が増える。
しかし、`Prepared` は 1 フォントにつき 1 回だけ構築して多数回のサブセット呼び出しで償却する設計であり、`bmp_to_gid` や CSR 配列は既存の `BTreeMap` ノード群より空間効率が高い場合も多い。
また、文字数やフォントサイズに対する事前構築時間の増加は `A3` の `preprocess` 非退行基準で監視し、過大な遅延が出る場合は `Prepared::new` 内のメモリ確保も単一ブロック予約へ寄せて相殺する。

単発の「1 フォント 1 回限り」の呼び出しでは `Prepared` を構築するほうが総時間は長くなる。
この点については、`NotoNastaliqUrdu 64` の未準備経路に対しても 1 番目の「ゼロ確保文脈閉包」と 2 番目の「増分 `BitSet`」、および 4 番目の「`TableArena` と `Serializer` 再利用」を共通で効かせることで、事前準備なしでも数倍の改善を得られるようにした。

`TableArena` はテーブル出力を一時的に 1 つの連続配列へ蓄えるため、ピークメモリは全出力テーブル合計と最大作業テーブル 1 本分の和になる。
ただし、従来も `BTreeMap<Tag, Vec<u8>>` が全出力テーブルをメモリ上に同時保持していたためピーク量は変わらず、逆に個別の `Vec` ヘッダ、`BTreeMap` ノード、および `repack` ごとの再確保と断片化を消せる利点が上回る。

## 参考文献

- [2 倍差設計調査](../research/2026-12-18-beating-hb-ft-by-2x.md)
- [2 倍高速化構造調査](../research/2026-12-18-sofel-2x-speedup-investigation.md)
- [ベンチマーク生記録 bench-post-adr0252.tsv](../research/2026-12-18-post-adr0252-bench/raw/bench-post-adr0252.tsv)
- [bits.rs](../../crates/sofel-subset/src/bits.rs)
- [context.rs](../../crates/sofel-subset/src/layout/context.rs)
- [closure.rs](../../crates/sofel-subset/src/layout/closure.rs)
- [prepared.rs](../../crates/sofel-subset/src/prepared.rs)
- [plan.rs](../../crates/sofel-subset/src/plan.rs)
- [room.rs](../../crates/sofel-subset/src/room.rs)
- [tables/mod.rs](../../crates/sofel-subset/src/tables/mod.rs)
- [tables/cff/mod.rs](../../crates/sofel-subset/src/tables/cff/mod.rs)
- [serialize.rs](../../crates/sofel-write/src/serialize.rs)
- [ADR 0022: サブセット化](0022-subsetting.md)
- [ADR 0109: 未実装サブセット入力](0109-subset-remaining-unsupported.md)
- [ADR 0118: プロファイル用ロードマップ性能項目](0118-profile-roadmap-performance-cases.md)
- [ADR 0185: テスト用の計数アロケータでの unsafe 許可範囲](0185-unsafe-counting-allocators-in-tests.md)
- [ADR 0187: CI ARM ランナーでの比較ベンチマーク](0187-compare-benchmarks-on-ci-arm-runner.md)
- [ADR 0242: 連鎖文脈ルールの事前準備を入れ子ルックアップへ広げフォールバックと RuleSet の確保を省く](0242-include-nested-lookups-in-prepared-chain-rules.md)
- [ADR 0249: CFF サブセット化のサブルーチン閉包、FDSelect 走査、および Parsed バッファの確保を削減する](0249-optimize-cff-subset-subr-closure-fdselect-and-parsed-buffers.md)
- [ADR 0252: 検証、CharString 検査、および選択的レイアウト加速の高速化](0252-fast-validation-charstring-check-and-selective-layout-accel.md)
