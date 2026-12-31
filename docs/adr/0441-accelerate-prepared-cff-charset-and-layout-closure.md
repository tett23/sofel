# ADR 0441: Prepared 経路の CFF 文字集合探索、レイアウト閉包、および部分集合変換のオーバーヘッドを削減する

Status: accepted-pending

## 文脈

2026-12-31 のペア基準測定（`6ff5f3c9`、fat LTO、`SOFEL_PAIRED_MS=250`、`adr0441-subset.tsv` の基準系列 `base`）では、`SourceHanSans-Regular_subset.otf` の `subset unicode range 10` が `0.639` HB、`range 10, retain-gids` が `0.640` HB、`range 64, retain-gids` が `0.560` HB、`SourceSansPro-Regular.otf` の `range 10` が `0.524` HB、`range 10, retain-gids` が `0.523` HB と、いずれも `Prepared` 経路を使う小規模部分集合で HarfBuzz 比 `0.50x` を上回っていた。
未準備経路である `SourceHanSans-Regular_subset | subset (2322 characters)` も `0.596` HB（`1918 glyphs, retain-gids` は `0.577` HB）に位置している。

先行して棄却された [ADR 0437](0437-lazy-cff-fd-dicts-and-sparse-subset-maps.md) は、この `range 10` 群を標的に `Acc::new` と `DirectSubrs` と疎マップ（`GsubMap` enum）へ手を入れ、`range 10` が `Prepared` 経路を通る点を見落としたうえ `GsubMap::get` の分岐追加によって対象 7 項目で `+0.2%`〜`+3.2%`、Roboto-Regular 等で `+2.1%`〜`+5.3%` の命令数退行を招いた。
本 ADR はその教訓を踏まえ、`sample` プロファイルで特定した `Prepared` 経路および CFF 書出しの実ホットスポットに限定し、ホットループへの列挙型分岐追加を行わず、純粋な safe Rust（`#![no_std]`、`#![forbid(unsafe_code)]`）のまま出力バイト列を 1 バイトも変えずに高速化する。

## 調査した事項

`6ff5f3c9` に対する `sample` プロファイルおよび該当ソースの行単位調査から、次のホットスポットを確認した。

- `crates/sofel-subset/src/tables/cff/mod.rs:2261-2332`（`fn create` 内の `// plan_subset_charset` 節）と `crates/sofel-subset/src/tables/cff/charset.rs:49-76`（`CharsetCursor::sid`）: `CffCache` がソース文字集合の区間を保持していないため、前処理済みフォントでも毎回 Format 1 や Format 2 の文字集合レコードを GID 1 から線形走査している。`SourceHanSans-Regular_subset.otf | range 10, retain-gids` では `1..num_glyphs` の欠番区間ごとに走査と分割を繰り返し全体の 27.3%（`range 64, retain-gids` で 26%）を占め、`range 10` でも保持グリフへの線形到達で 7.6% を費やしている。
- `crates/sofel-subset/src/tables/cff/mod.rs:2717-2726`（`index_offsets`）: CFF INDEX ヘッダの各オフセット書込みループが `.chain([0])` を内包して毎反復で連結イテレータ分岐と `last_chunk` 判定を実行しており、`retain-gids` 時の広大な空グリフ列で全体の 9.5%〜10% を占めている。
- `crates/sofel-subset/src/layout/data.rs:427-460`（`Cov::covered`）と `crates/sofel-subset/src/bits.rs:190-196`（`BitSet::add_range_of`）: Format 2 の `Coverage` 表は区間数 `n <= glyphs.len() * 4` で全区間走査に入り、`add_range_of` が `other.next(...)` で終端 `b` を超えてビット集合末尾まで単語列を走査する。`SourceHanSans-Regular_subset.otf | range 10` では保持 10 グリフに対し `add_range_of` だけで全体の 8.5% を消費している。
- `crates/sofel-subset/src/layout/prepared.rs:1213-1254`（`CompiledClosure::should_visit`）と `crates/sofel-subset/src/layout/closure.rs:70-106`（`Closure::is_done`）: 最上位の `lookup_closure`（`self.stack.is_empty()`、すなわち `parent` が `&self.glyphs` と一致するとき）でも `done_set[idx]` に `BitSet` を確保して `covered.union(parent)` で複製しており、`shs-r10` で `realloc` を含む 5.3%、`ssp-r10` で 2.1% を占めている。
- `crates/sofel-subset/src/layout/plan.rs:872-927`（`closure_glyphs_lookups_features_prepared`）: 872 行目で `feature_indices.iter().collect::<Vec<_>>()` を都度確保し、さらに 873〜912 行目で `t.feature_tag` や `t.feature`（内部で `Gsubgpos::feature_list` を再走査）を繰り返しているため、`SourceSansPro-Regular.otf | range 10` で `Gsubgpos::feature_list` だけで 4.7%、`feature_indices` の収集や LangSys 判定と合わせて大きな比率を占めている。一方 `PreparedLayout` は既に `feature_tags` と `feature_to_lookups` を保持している。
- `crates/sofel-subset/src/layout/common.rs:552-572`（`Sub::lang_sys`）: 言語体系ごとに `Vec<u32>` を都度ヒープ確保して `self.index_array` へ渡しており、`shs-r10` と `ssp-r10` の双方で不要な `malloc` や `free` を生んでいる。
- `crates/sofel-subset/src/tables/cff/mod.rs:1732-1740`（`encode_direct_subrs`）: 未準備直接符号化経路のサブルーチン書出しが、直後に `encode_direct_steps` で再走査するにもかかわらず、`direct_prog_encoded_len` で全ステップを事前走査して正確な合計長を再計算している。一方、文字文字列側（`2484-2488`）は既に `DirectProg::max_len` で一度だけ予約している。

## 実装すること

### 1. `CffCache` の文字集合区間キャッシュと `index_offsets` の簡素化

`crates/sofel-subset/src/tables/cff/charset.rs` に `CharsetRun`、`CharsetCache`、および `CharsetRunsCursor` を追加し、自由関数 `cff::prepare`（`crates/sofel-subset/src/tables/cff/mod.rs`）で Format 1 および Format 2 のサニタイズ済み文字集合区間を一度だけ構築する。
CID フォント（`acc.is_cid()`）に対しては連続する SID と CID を結合済みの `cid_ranges: Vec<(u32, u32)>` も同時に作成する。

`fn create` 内の `// plan_subset_charset` 節（`crates/sofel-subset/src/tables/cff/mod.rs`）では、`plan.prepared` 由来の `CffCache`（テーブル長とグリフ数が一致するもの）が存在し、かつ `!identity_charset && acc.is_cid() && num_glyphs <= cc.covered_end && plan.glyphs.new_to_old.iter().all(|&(n, o)| n == o)` を満たす場合、`cid_ranges` を `num_glyphs` で二分探索してスライスコピーと `complete` のみで `charset_ranges` を確定する。
非 `retain-gids` や非 CID フォントでは、`CharsetRunsCursor::sid_and_left` を用いて同一区間および隣接区間の定数時間進行と `partition_point` による二分探索ジャンプで走査し、範囲外または破損レコード時は従来の `acc.sid(old)` へフォールバックする。

`index_offsets<const N: usize>`（`crates/sofel-subset/src/tables/cff/mod.rs`）はループ内の `.chain([0])` を廃し、`sizes` の長さ分を反復したあとに末尾の番兵オフセットを `chunks.last_mut()` へ書き込む。

### 2. `BitSet::add_range_of` の単語境界積と `Cov::covered` の閾値調整

`BitSet::add_range_of`（`crates/sofel-subset/src/bits.rs`）は `other.next(...)` の反復を廃し、`a..=b` に対応する語範囲 `wa..=end_w` だけを開始ビットマスクと終了ビットマスクでマスクして 64 ビット語単位で直接論理和と `pop` 加算を行う。
該当範囲に `other` の要素が存在しない場合は `self.words` を伸長しない。

`Cov::covered`（`crates/sofel-subset/src/layout/data.rs`）は `glyphs.is_empty()` で即座に空集合を返し、Format 2（`records2`）の一括走査条件を `n.saturating_mul(4) <= glyphs.len()` に絞る。
それ以外の場合は `glyphs.iter()` を回して `self.has(g)`（二分探索）で判定する。

### 3. 最上位閉包訪問マーク、`PreparedLayout::feature_has_params`、および `Scratch::indices`

`BitSet`（`crates/sofel-subset/src/bits.rs`）に `retain(&mut self, keep: impl FnMut(u32) -> bool)` を追加し、`layout/plan.rs` で `feature_indices.iter().collect::<Vec<_>>()` のヒープ確保を廃止する。

`CompiledClosure::should_visit`（`crates/sofel-subset/src/layout/prepared.rs`）および `Closure::is_done`（`crates/sofel-subset/src/layout/closure.rs`）は、`BitSet::len()` の上限 `CAP + 1 <= 2^24` により未使用である最上位ビット `FULL_GLYPHS_BIT = 1u64 << 63` を `done_count` のマークに用いる。
閉包スタック上の任意の部分集合 `parent` は常に `parent ⊆ self.glyphs` を満たすため、`self.stack.is_empty()` での初回訪問時は `done_set` を確保や複製せず `done_count` へ `pop | FULL_GLYPHS_BIT` のみを記録し、同一 `pop` の最上位訪問および再帰訪問を `done_set` 確保なしで打ち切る。

`PreparedLayout`（`crates/sofel-subset/src/layout/prepared.rs`）に `pub feature_has_params: BitSet` を追加して構築時に設定し、`closure_glyphs_lookups_features_prepared`（`crates/sofel-subset/src/layout/plan.rs`）では置換表（`substitutes`）に含まれない特性について `pl.feature_tags`、`pl.feature_has_params`、および `pl.feature_to_lookups.neighbors` を直接参照して `Gsubgpos::feature_list` の再走査を省く。

`Scratch`（`crates/sofel-subset/src/layout/common.rs`）に `indices: Vec<u32>` を追加し、`Sub::lang_sys` が言語体系ごとの一時 `Vec<u32>` を都度確保せずに再利用するよう改める。

### 4. `encode_direct_subrs` の単一走査予約

`encode_direct_subrs`（`crates/sofel-subset/src/tables/cff/mod.rs`）は `direct_prog_encoded_len` による事前長計算を廃し、文字文字列側と同じ `prog.max_len as usize` の合計で `ProgramIndex::with_capacity` を予約する。
不要になる `direct_prog_encoded_len` は削除する。

## 実装しないこと

- 公開 API、`#![no_std]`、および `#![forbid(unsafe_code)]` の変更。
- 棄却された [ADR 0437](0437-lazy-cff-fd-dicts-and-sparse-subset-maps.md) で退行原因となった `Sub::map_gsub` や `GlyphMap` などホットなグリフ写像経路への列挙型分岐導入。
- `crates/sofel-read/src/cff/`、`crates/sofel-outline/`、`crates/sofel-shape/`、`crates/sofel-read/src/layout/`、`crates/sofel-raster/`、`crates/sofel-glyph-render/`、`crates/sofel-color/`、および `glyf` や `gvar` モジュールへの変更。
- `Prepared::new`（`preprocess`）で前処理時間や割り当てを悪化させる重い索引追加（`CharsetCache` は既存の 1 回限りの文字集合レコード走査のみで無退行に保つ）。

## 型とデータ構造

```rust
// crates/sofel-subset/src/tables/cff/charset.rs

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CharsetRun {
    pub first_glyph: u32,
    pub end_glyph: u32,
    pub first_sid: u32,
}

#[derive(Clone, Debug)]
pub(super) struct CharsetCache {
    pub runs: Vec<CharsetRun>,
    pub cid_ranges: Vec<(u32, u32)>,
    pub covered_end: u32,
}
```

`PreparedLayout`（`crates/sofel-subset/src/layout/prepared.rs`）には `pub feature_has_params: BitSet` を、[`Scratch`](../../crates/sofel-subset/src/layout/common.rs) には `indices: Vec<u32>` を追加する。

## 不変条件

- I1: `CharsetCache::new`、`CharsetRunsCursor::sid_and_left`、`fn create` 内 `// plan_subset_charset` 節の `Prepared` CID `retain-gids` 高速経路、および `index_offsets` は、Format 1 や Format 2（途中終端と範囲外を含む）、CID と非 CID の双方、および `retain-gids` 有無のすべての入力で変更前と同一の `charset_ranges`、`charset_format`、および直列化バイト列を生成する。
- I2: `BitSet::add_range_of` と `BitSet::retain` は `self.pop` を厳密に維持し、`Cov::covered` は `glyphs` の大小と Format 1 や Format 2（昇順と非昇順）を問わず変更前と同一の集合を返す。
- I3: 閉包計算（`CompiledClosure` と `Closure`）においてスタック上の活性グリフ集合 `parent` は常に `parent ⊆ self.glyphs` かつ `self.glyphs.len() < (1 << 63)` を満たし、`FULL_GLYPHS_BIT` マーカーは `MAX_LOOKUP_VISIT_COUNT` 境界と複数ステージ成長を含めて変更前と同一の到達グリフ集合を返す。
- I4: `PreparedLayout::feature_has_params` と `pl.feature_tags` および `pl.feature_to_lookups` を用いた特性剪定と重複統合、ならびに `Sub::lang_sys` の `Scratch::indices` 再利用は、置換特性（`substitutes`）がある場合と `size` や `ssXX` や `cvXX` パラメータがある場合を含めて未準備経路と同一の `LayoutPlan` と直列化バイト列を生成する。
- I5: `encode_direct_subrs` の `DirectProg::max_len` 予約は、任意のサブルーチン呼び出し列に対して実出力長以上を一度で予約し、同一のサブルーチン INDEX バイト列を生成する。

| 境界条件 | 期待結果 | 不変条件 |
| --- | --- | --- |
| Format 1 や Format 2 文字集合の途中打切り、`glyph == 0`、`glyph >= num_glyphs`、前戻り要求 | `CharsetRunsCursor` が `None` または `(0, 1)` を返し `acc.sid` フォールバックと一致 | I1 |
| CID `retain-gids` で `num_glyphs` が `cid_ranges` の範囲境界の前後または超過 | `covered_end` 以内かつ `n == o` 全一致時はスライス結合、外れる場合は通常走査へ移行 | I1 |
| `BitSet::add_range_of` で `a > b`、`a > CAP`、`b >= CAP`、`wa == wb` 1 語境界、空き区間 | `pop` が正確に更新され、範囲外は伸長せず従来 `next` 反復と全ビット一致 | I2 |
| `Cov::covered` で `glyphs` 空、少数（10 個）、多数（64 個以上）、非昇順 Format 2 | すべての組み合わせで `self.has(g)` と同一の `BitSet` を返す | I2 |
| `CompiledClosure` で同一ステージ内に再帰訪問後に最上位訪問、または逆順に訪問、`MAX_LOOKUP_VISIT_COUNT` 超過 | `FULL_GLYPHS_BIT` が `done_set` 有無に関わらず同一閉包と停止挙動を保つ | I3 |
| `PreparedLayout` で `substitutes` 非空、`size` と `ssXX` と `cvXX` のパラメータ有無、複数 `LangSys` | 特性保持、重複マップ、および `LangSys` 出力が未準備経路とバイト一致 | I4 |
| `encode_direct_subrs` で `Copy` と biased な `LocalCall` と `GlobalCall` の混在 | `ProgramIndex` の出力バイト列と `capacity() >= total_max` 予約境界が一致 | I5 |

## 受けいれ条件

- A1: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-subset --all-targets -- -D warnings`、`cargo +1.99 test -p sofel-subset`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（スキップ 0）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `sofel-bench --once` の `subset` 全項目パリティが通ること。
- A2: ペアベンチマーク（fat LTO、`6ff5f3c9` 対比）で、`SourceHanSans-Regular_subset.otf` および `SourceSansPro-Regular.otf` の `Prepared` `range 10` と `range 64` 群、ならびに未準備 `subset (2322)` と `subset (1918)` のサイクル数と命令数が改善すること。
- A3: 全 `subset` 測定項目および `preprocess` において有意な退行が生じないこと。

## テスト設計

- `adr0441_i1_charset_cache_and_cid_retain_gids_parity`（`crates/sofel-subset/src/tables/cff/charset.rs`）: Format 1 と Format 2（途中打切り、`glyph == 0`、`glyph >= num_glyphs`、前方ジャンプ、後戻り）で `CharsetRunsCursor` と `CharsetCursor` の一致、および `cid_ranges` の結合と境界を検証する。
- `adr0441_i2_bitset_add_range_of_and_retain`（`crates/sofel-subset/src/bits.rs`）: 64 ビット境界、`a > b`、`a > CAP`、`b >= CAP`、空き区間、`retain` 後の `pop` と要素集合を検証する。
- `adr0441_i2_cov_covered_small_and_large_glyphsets`（`crates/sofel-subset/src/layout/data.rs`）: Format 1 と Format 2（昇順と非昇順）の `Cov::covered` が空集合、小規模集合、および大規模集合のすべてで `self.has` 参照解と一致することを検証する。
- `adr0441_i3_top_level_done_marker_matches_closure`（`crates/sofel-subset/tests/prepared.rs`）: 4 個のルックアップ（`l0` から `l3`）の連鎖で最上位訪問と再帰訪問が交差する場合に `Prepared` 経路と未準備経路の閉包が一致することを検証する（`MAX_LOOKUP_VISIT_COUNT` 境界は境界設計と既存の閉包制限テストで扱う）。
- `adr0441_i4_prepared_feature_metadata_and_langsys_parity`（`crates/sofel-subset/tests/prepared.rs`）: `ss01`（異なるパラメータと同一パラメータの重複）、`size` パラメータ、無効特性、および 3 個の `LangSys`（`ENG `、`FRA `、`DEU `）を持つフォントで `Prepared` 部分集合と未準備部分集合の SFNT バイト列一致を検証する。
- `adr0441_i5_direct_subrs_max_len_reservation_parity`（`crates/sofel-subset/src/tables/cff/mod.rs`）: `LocalCall`、`GlobalCall`、および `Copy` を含む `DirectSubrs` が `encode_direct_subrs` 実行後に `capacity() >= total_max` と `sizes` 総和一致を満たし、あわせて `Prepared` 経路との出力バイト一致を検証する（再割り当て回数の厳密計測は行わない）。

## トレードオフ

`CffCache` に `CharsetCache` を保持すると、`Prepared` のメモリ使用量が文字集合区間数に比例して増える（10k グリフ級フォントでも十数〜数十キロバイト程度）。
`adr0441-subset.tsv` のペア計測（`base` 対 `trial`）では `preprocess` 3 項目のサイクル差が `-0.60%`〜`+0.94%`、命令数差が `+0.15%`〜`+0.34%` であり、`CharsetCache` 構築は既存の全文字集合レコードに対する 1 回の線形走査のみであるため、`preprocess` への影響は測定誤差の範囲に収まる。

`encode_direct_subrs` で実符号化長ではなく `DirectProg::max_len` を使うと、サブルーチン 1 本あたり数バイトの過剰予約が生じうる。
その `ProgramIndex` は直後の CFF 書出し後に即座に解放されるため、事前走査 1 回を省く計算削減が勝る。

## 参考文献

- [ADR 0437: CFF の Font DICT 遅延解析と小規模サブセット向け疎写像の導入](0437-lazy-cff-fd-dicts-and-sparse-subset-maps.md)
- [ADR 0424: CFF サブセットの再配置エンコードと命令列解析の重複処理を削減する](0424-streamline-cff-subset-reloc-and-parsing.md)
- [crates/sofel-subset/src/tables/cff/mod.rs](../../crates/sofel-subset/src/tables/cff/mod.rs)
- [crates/sofel-subset/src/tables/cff/charset.rs](../../crates/sofel-subset/src/tables/cff/charset.rs)
- [crates/sofel-subset/src/layout/prepared.rs](../../crates/sofel-subset/src/layout/prepared.rs)
- [crates/sofel-subset/src/layout/plan.rs](../../crates/sofel-subset/src/layout/plan.rs)
- [crates/sofel-subset/src/layout/data.rs](../../crates/sofel-subset/src/layout/data.rs)
- [crates/sofel-subset/src/layout/common.rs](../../crates/sofel-subset/src/layout/common.rs)
- [crates/sofel-subset/src/bits.rs](../../crates/sofel-subset/src/bits.rs)
