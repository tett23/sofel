# ADR 0437: CFF の Font DICT 遅延解析と小規模サブセット向け疎写像の導入

Status: proposed

## 文脈

[ADR 0433](0433-streamline-glyf-load-and-gvar-tuple-streaming.md) までの改善後も、セッション内一時記録 `wave4-1.tsv` と `wave4-2.tsv`（Git 管理外、[Wave 4 計測記録](../benchmarks/2026-12-31-hb-ft-2x-wave1-to-wave4.md)の生計測）における `subset` 系の計測では 7 項目が対 HarfBuzz サイクル比 0.50 を超えている。
具体的には、前処理あり経路の `SourceHanSans-Regular_subset.otf` で `range 10` が `0.647x`、`range 10, retain-gids` が `0.646x`、`range 64, retain-gids` が `0.568x` であり、`SourceSansPro-Regular.otf` で `range 10` が `0.529x`、`range 10, retain-gids` が `0.520x` である。
さらに、前処理なし経路の `SourceHanSans-Regular_subset` では `subset (2322 characters)` が `0.595x`、`subset (1918 glyphs, retain-gids)` が `0.579x` にとどまっている。

これらの残余コストは、小さいサブセットでもフォント全体の Font DICT と全サブルーチン数および全グリフ番号空間に比例した領域を確保および走査している点に集中しているように見えた。
本 ADR は、`crates/sofel-subset` の `#![no_std]` と `#![forbid(unsafe_code)]` 制約を維持したまま、出力バイト列とエラー判定を 1 バイトも変えずにこれら 3 箇所の過剰な確保と解析を解消する試行の方針と実測結果を記録する。

## 調査した事項

`origin/main`（`3e32773f`）の対象コードを調査し、次の三つの箇所で保持グリフ数に対して過大な解析と領域確保が行われていることを確認した。

1. `Acc::new`（[`mod.rs`](../../crates/sofel-subset/src/tables/cff/mod.rs#L144-L216)）は、冒頭で `HbCff1::new`（[`hb_cff.rs`](../../crates/sofel-font/src/hb_cff.rs#L212-L216)）を呼んで表全体、全 Font DICT、Private DICT、`FDSelect`、およびローカルサブルーチン INDEX を検証した直後に、`HbFdSelect::sanitize` をやり直し、さらに `0..fd_array.len()` の全 Font DICT に対して `dict::parse`、`interpret_dict`、および `hb.local_subrs(i)` を無条件に実行している。
   `hb.local_subrs(i)` は最終 FD（`fd_count - 1`）では保持済みの `self.last_subrs` を再解析なしで返すが（[`hb_cff.rs`](../../crates/sofel-font/src/hb_cff.rs#L288-L290)）、`0..fd_count - 1` に対しては内部で再度 `interpret_dict` と `HbIndex::sanitize` を実行する。
   また、`subset_subrs`（[`mod.rs`](../../crates/sofel-subset/src/tables/cff/mod.rs#L2056-L2058)）も使用されない Font DICT を含めて `acc.local_subrs(fd)` を全件呼び出している。
2. `subset_subrs`（[`mod.rs`](../../crates/sofel-subset/src/tables/cff/mod.rs#L2060-L2143)）では、`dense_subr_budget` が未使用 FD を含む全 FD（`0..acc.fd_count`）の `lsubr_counts` と `gsubr_count` の合算値を `DENSE_SUBR_LIMIT`（`1_048_576`）以下か判定して `SubrClosure::limit` を決めている一方、`DirectSubrs::new`（`mod.rs:2104-2108`）と `SparseSubrs::new`（`mod.rs:2138-2142`）は `DENSE_SUBR_LIMIT` に関係なく使用 FD ごとに `len` を持つ。
   `SubrClosure`、`SparseSubrs`、および `DirectSubrs`（[`cs.rs`](../../crates/sofel-subset/src/tables/cff/cs.rs#L914-L1204)）は `new()` 時点では確保せず最初の挿入時に確保するものの（`cs.rs:931-933`、`997-999`、`1156-1158`）、保持グリフ数が 10〜64 件であっても最初のサブルーチン参照時に `BitSet` の全ビット容量または `vec![u32::MAX; len]` の密スロット配列を確保して埋める。
3. `Plan::new` 周辺の計画構築（[`plan.rs`](../../crates/sofel-subset/src/plan.rs#L41-L59)、[`plan.rs`](../../crates/sofel-subset/src/plan.rs#L990-L1000)）は、`gsub_map_flat` に `p.layout.glyphset_gsub.max() + 1`（[`plan.rs`](../../crates/sofel-subset/src/plan.rs#L990-L993)、最大 65,536 要素、約 256 KiB）の密配列を確保して `INVALID` で埋め、`GlyphMap::new` も `source_glyphs <= 65536` なら保持グリフ数が少なくても `source_glyphs` 長の密配列を確保している。

## 実装すること

### 1. `Acc::new` の Font DICT 遅延解析と `FDSelect` 再検証の省略

`Acc::new` では `HbCff1::new` がすでに検証済みの `hb.fd_select()` をそのまま利用し、`HbFdSelect::sanitize` の重複呼び出しを省く。
`is_cid()` が真の場合も、`Acc::new` は `fd_array` の INDEX ヘッダと件数だけを取得し、`0..fd_count` の全 Font DICT と Private DICT の事前解析を行わない。

代わりに `Acc` は内部に遅延記憶（`LazyFds`）を持ち、`local_subrs(fd)`、`font_name(fd)`、`with_font_dict(fd, ...)`、および `with_private(fd, ...)` が呼ばれた Font DICT だけを初めて解析して昇順ソート済み配列へ記憶する。
`dict.rs` の `Dict` には `private_offset`、`private_size`、および `subrs` フィールドを追加して `dict::parse` が 1 パスで取得できるようにし、遅延解析時の `interpret_dict` 重複実行を省く。

また、`subset_subrs` は `used_fds[fd]` が真の Font DICT に対してのみ `acc.local_subrs(fd)` を呼び出す。
一方で `prepare`（`CffCache` 構築）から呼ばれた場合は `Acc::new_with_mode(font, true)` が全 `0..fd_count` の Font DICT と Private DICT を事前確定させ、従来の `CffCache` と同一の共有データを提供する。

### 2. 小規模サブセット向け疎 `DirectSubrs`、`SparseSubrs`、および `SubrClosure`

`subset_subrs` において `kept.len() <= 64` かつ対象サブルーチン数 `count > 256` のときは、サブルーチン閉包とプログラム記憶に疎構造を使う。
`SubrClosure` には小規模用の昇順 `Vec<u32>` モード（`new_sparse`）を追加し、128 件に達するまでは `BitSet` も `BTreeSet` も確保せず二分探索と挿入で管理し、`closure_into_remap` ではその `Vec<u32>` をコピーなしで `Remap::from_back` へ引き渡す。
128 件を超えた場合は自動的に `BitSet`（`dense` が真のとき）または `BTreeSet` へ昇格させ、既存と同じ出力を保つ。

`DirectSubrs` と `SparseSubrs` には `with_sparse(len, sparse)` を設け、`sparse` が真かつ `len > 256` のときは初回挿入時に 64 スロット（512 バイト）のオープンアドレス法ハッシュ表を確保する。
要素数がハッシュ表容量の半分を超えるごとに倍増再ハッシュし、表容量が `len` の半分以上に達した場合は密配列 `vec![u32::MAX; len]` へ切り替える。
`kept.len() > 64` の場合は従来どおり密配列を直接使う。

### 3. 小規模サブセット向け疎 `GsubMap` と疎 `GlyphMap`

`PlanLayout::gsub_map_flat` を `GsubMap` 列挙型（`Empty`、`Dense(Vec<u32>)`、およびオープンアドレス法ハッシュ表 `Sparse { slots: Vec<(u32, u32)>, mask: u32 }`）へ置き換える。
`glyphset_gsub` の要素数 `kept_gsub` が 0 または `flat == 0` のときは `Empty` とし、`flat > 256` かつ `kept_gsub <= 256` かつ `kept_gsub * 8 < flat` のときは負荷率 0.25 以下の `Sparse` 表を構築する。
それ以外の場合は従来どおり `Dense(vec![INVALID; flat])` を使う。

読み取り側の `layout::common::Sub::map_gsub` は `GsubMap::get` を呼び出し、`layout::gpos::copy_pairs` は `records` ループの外側で `GsubMap` を分岐して `Dense` 時には従来と同一の配列参照ループを維持する。
あわせて `GlyphMap::new` でも `source_glyphs > 256` かつ `new_to_old.len() <= 64` のときは密配列 `vec![INVALID; source_glyphs]` を確保せず既存の `sparse` 二分探索経路を使う。

## 実装しないこと

- `sofel-subset` の公開 API シグネチャ、および `#![no_std]` と `#![forbid(unsafe_code)]` 制約の変更。
- `crates/sofel-font`（`HbCff1`）や `crates/sofel-read` のコード変更。
- `CFF2` サブセット化および `SeacFinder` の処理変更。
- サブルーチンやグリフ番号の付与規則およびエラー条件の変更。

## 型とデータ構造

追加および変更する主要な内部データ構造は次のとおりである。

```rust
// crates/sofel-subset/src/tables/cff/dict.rs

pub(crate) struct Dict {
    pub ops: Vec<DictOp>,
    pub names: [u32; NAME_COUNT],
    pub font_name: u32,
    pub private_offset: i32,
    pub private_size: u32,
    pub subrs: i32,
}
```

```rust
// crates/sofel-subset/src/tables/cff/mod.rs

enum AccFds<'a> {
    Cached(&'a AccParts),
    OwnedEager,
    Lazy(LazyFds<'a>),
}
```

```rust
// crates/sofel-subset/src/tables/cff/cs.rs

pub(crate) struct SubrClosure {
    pub(crate) limit: usize,
    pub(crate) count: usize,
    pub(crate) small: Option<Vec<u32>>,
    pub(crate) marked: BitSet,
    pub(crate) extra: BTreeSet<u32>,
}
```

```rust
// crates/sofel-subset/src/plan.rs

#[derive(Clone, Debug, Default)]
pub(crate) enum GsubMap {
    #[default]
    Empty,
    Dense(Vec<u32>),
    Sparse {
        slots: Vec<(u32, u32)>,
        mask: u32,
    },
}
```

## 不変条件

- I1: `Acc::new` および遅延 FD 解析は、未使用 FD を含む多 FD の CID フォント、複数 FD を使用するサブセット、`RETAIN_GIDS`、および `HbCff1::new`（[`hb_cff.rs`](../../crates/sofel-font/src/hb_cff.rs#L212-L216)）が冒頭で全 FD の `private_dict` を検証して拒否する不正な未使用 FD または `Null` サブルーチンとして受理する範囲外オフセットを持つ入力において、既存の全量解析と同じバイト列および同じエラー判定を返す。
- I2: 疎 `SubrClosure`、疎 `DirectSubrs`、および疎 `SparseSubrs` は、小規模保持（64 グリフ以下）、128 件を超えるサブルーチン呼び出しによる密表現への昇格、ヒント保持と `NO_HINTING`、および 65 グリフ以上の密経路において、従来の密実装と同一の閉包順序、再採番結果、およびサブセット出力バイト列を返す。
- I3: 疎 `GsubMap` と疎 `GlyphMap` は、空集合、`flat` に対して保持数が小さい非 `RETAIN_GIDS` サブセット、`RETAIN_GIDS` サブセット、`PairPos` 形式 1 の複製、および大規模サブセットの密経路において、従来の密配列とすべてのグリフ写像および出力バイト列が一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 未使用 FD、HarfBuzz が拒否する不正な未使用 FD、および範囲外 `Subrs` オフセットを含む多 FD の CID フォント | 既存の全量解析と出力バイト列および `SubsetError::Failed` 判定が一致し、未使用 FD は `dict::parse` されない | I1 |
| 保持 1〜64 グリフおよび 128 超のサブルーチン呼び出しを含む CFF サブセット（ヒント有無） | 密実装と `SubrClosure` 結果、サブルーチン再採番、および出力が全バイト一致する | I2 |
| `glyphset_gsub` が空、少数高 ID（疎）、多数（密）、および `PairPos` 形式 1 を持つサブセット | すべての `map_gsub`、`new_gid`、および出力バイト列が密実装と一致する | I3 |

## 受けいれ条件

- A1: 「テスト設計」の試験、`sofel-subset` の全試験、`cargo fmt --check`、`cargo clippy`、`scripts/check-deps.sh`、`scripts/check-test-names.sh`、`scripts/ci/count-test-skips.sh`（0 件）、`scripts/check-capi.sh`、および `adr-guard` の全検査が通る。
- A2: `fat` LTO（`codegen-units=1`、`panic=abort`）ビルドで `sofel-bench --once` の全一致検証が通り、`wave4-1.tsv` および `wave4-2.tsv` の対象 `subset` 7 項目についてサイクル比および命令数の明確な改善が確認できる。

## テスト設計

- I1: [`crates/sofel-subset/src/tables/cff/mod.rs`](../../crates/sofel-subset/src/tables/cff/mod.rs) に `adr0437_i1_lazy_fd_dicts_parity_and_unused_invalid_fd` を追加し、多 FD の CID フォント（単一 FD のみ使用、複数 FD 使用、`RETAIN_GIDS`）が全量解析とバイト一致すること、未使用 FD の `dict::parse` がスキップされること、ならびに `HbCff1::new` が拒む不正な未使用 Private DICT と `Null` 扱いとなる範囲外 `Subrs` オフセットの双方で従来および `Prepared` と結果が一致することを確かめる。
- I2: [`crates/sofel-subset/src/tables/cff/mod.rs`](../../crates/sofel-subset/src/tables/cff/mod.rs) に `adr0437_i2_sparse_subr_closure_and_direct_parity` を追加し、256 超のサブルーチンを持つ CFF フォントで少数保持、128 件境界越えの昇格、ヒント保持と `NO_HINTING` の双方が密経路と全バイト一致することを確かめる。
- I3: [`crates/sofel-subset/src/plan.rs`](../../crates/sofel-subset/src/plan.rs) に `adr0437_i3_sparse_gsub_and_glyph_map_parity` を追加し、空集合、高 GID を少数含む非 `RETAIN_GIDS` と `RETAIN_GIDS`、密閾値境界、および `PairPos` 形式 1 を持つフォントで `GsubMap` と `GlyphMap` の参照結果およびサブセット出力が密実装と一致することを確かめる。

## トレードオフ

- `Acc::new` は `HbCff1::new` を引き続き先頭で呼ぶため、`HbCff1::new` 内の `fd_count` 回ループは残る。
  これにより `crates/sofel-font` の公開 API とエラー契約に手を触れずに `Acc::new` 側の重複 `FDSelect` 検証と Font/Private DICT 解析を取り除ける。
- `SubrClosure`、`DirectSubrs`、`SparseSubrs`、および `GsubMap` は保持数に応じた閾値（64 グリフ以下または `kept_gsub <= 256` かつ 12.5% 未満）で疎表現と密配列を切り替える。
  境界付近では疎ハッシュ表の探索コストが密配列をわずかに上回る可能性があるため、実測の `fat` LTO ベンチマークで閾値を検証する。

## 計測結果

`origin/main`（`3e32773f`）と試行実装を同一の `fat` LTO（`codegen-units=1`、`panic=abort`、`SOFEL_PAIRED_MS=250`）で対計測した（`sofel-bench --once` は全一致で終了コード 0、計測記録はセッション内一時ファイル `adr0437-subset.tsv` で Git 管理外、負荷平均は実行前 `7.26 7.76 8.19`、実行後 `5.87 7.36 8.02`）。
その結果、対象 7 項目の命令数はいずれも `+0.2%`〜`+3.2%` 増加し、`SourceHanSans-Regular_subset.otf` の `range 10` は `0.646x`（452,393 命令）から `0.746x`（467,074 命令、`+3.2%`）へ、同 `range 10, retain-gids` は `0.638x`（1,078,233 命令）から `0.638x`（1,105,692 命令、`+2.5%`）へ、同 `range 64, retain-gids` は `0.556x`（1,231,319 命令）から `0.567x`（1,262,713 命令、`+2.5%`）へ悪化した。
また、`SourceSansPro-Regular.otf` の `range 10` は `0.525x`（377,031 命令）から `0.535x`（380,940 命令、`+1.0%`）へ、`range 10, retain-gids` は `0.523x`（648,205 命令）から `0.527x`（649,369 命令、`+0.2%`）へ増加し、未準備経路の `SourceHanSans-Regular_subset` でも `2322 characters`（53,333,506 → 53,906,531 命令、`+1.1%`）と `1918 glyphs, retain-gids`（53,997,152 → 54,557,201 命令、`+1.0%`）の双方で増加したほか、`Roboto-Regular` や `Mplus1p-Regular` 等でも `GsubMap` の分岐追加により `+2.1%`〜`+5.3%` の命令数増加を観測した。

`sample` によるプロファイルから、`range 10` 系は `Prepared` 経由であり `Acc::new` と `DirectSubrs` を通らず、`closure_glyphs_lookups_features_prepared`、`Plan::build`、`coverage_subset`、`class_def_subset`、および `Serializer::pop_pack` が大半を占め、未準備の `1918` / `2322` も約 70% が `cff::create` の命令走査で `Acc::new` は 0.25% 未満であることを確認した。
このため、3 項目の変更は受け入れ基準 A2 を満たさず、`crates/` への変更を戻して本 ADR を却下（`rejected`）とする。

## 参考文献

- [ADR 0133](0133-pack-cff-subset-programs-contiguously.md)
- [ADR 0424](0424-streamline-cff-subset-reloc-and-parsing.md)
- [ADR 0429](0429-streamline-cff-direct-scan-fd-and-gap-skipping.md)
- [ADR 0433](0433-streamline-glyf-load-and-gvar-tuple-streaming.md)
- [Wave 4 計測記録](../benchmarks/2026-12-31-hb-ft-2x-wave1-to-wave4.md)
