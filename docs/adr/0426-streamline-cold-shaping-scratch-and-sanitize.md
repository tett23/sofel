# ADR 0426: 短尺初回シェーピングの作業領域再利用、飽和ダイジェスト早期終了、および表受理検証の軽量化

Status: accepted-pending

## 文脈

[ADR 0425](0425-eliminate-rule-mask-copies-and-cache-chain-offsets.md) の適用後でも、初回シェーピング（`first shaping`）の多くに HarfBuzz 比で大きな遅延が残っている。
作業用計測記録（`origin/main` `6dae3ce9` の fat LTO 下で採取したリポジトリ外のセッション作業メモ `adr0425-shape.tsv`）では、`Amiri-Regular` の `first shaping fa-thelittleprince.txt` が HB 比 `1.78x`（サイクル `206,977 / 116,457`、命令数 `959,266 / 656,861`）、`extra/balinese` の `first shaping role-default-und` が HB 比 `1.64x`（サイクル `201,065 / 122,256`、命令数 `950,150 / 665,298`）である。
同様に `NotoSansDuployan-Regular` の `first shaping duployan.txt` は `1.32x`、`extra/source-han` の `first shaping role-default-und TTB` は `1.29x`、`extra/arabic` の `first shaping role-default-und` は `1.07x`、および `Mplus1p-Regular` の `first shaping ja-runs.txt TTB` は `1.07x` に留まっている。

これらの遅延は、短尺かつ未キャッシュの初回シェーピングにおける部分表の再解析、文字カバレッジのダイジェスト構築と飽和判定、および初回プラン構築時の `sanitize::assess` における重複検証から生じている。
本 ADR は、すべて安全な Rust（`sofel-read` の `#![no_std]` と外部依存追加なし、および `unsafe` 追加なし）のまま、出力とエラー判定を変えずにこれら 3 箇所を軽量化する設計を決める。

## 調査した事項

対象コードとリポジトリ外のセッション作業メモ（`task-6315` で採取したプロファイル `w3-cold-bali.txt` と `w3-cold-amiri.txt`）から、次の事実を確認した。

- `w3-cold-bali.txt:30-112` および `crates/sofel-shape/src/layout/apply.rs:6292, 6426-6440, 6531-6613, 3029-3077`: `shape_count == 0 && len <= LAZY_DIGEST_THRESHOLD`（初回 `8` グリフ以下で `use_lazy == false`）の経路では、`apply_map` がまず `starts_somewhere` を呼んで全部分表を `gsub_view::subtable`（`SubstSubtable`）または `gpos_view::subtable`（`PosSubtable`）で解析した後に破棄している。さらに直後の `apply_string` が `apply_forward` と `apply_backward` 経由で、一致しうる各グリフごとに `apply_raw_lookup_at` を呼び、`gpos::parse` と `ChainedSequenceContext::new`、および `CoverageArray::get` と `Coverage::get` を部分表ごとに毎回やり直している。その結果、`balinese` の `shape` 標本 `760` 件のうち `700` 件が `apply_map` 内のこの経路に集中した。
- `w3-cold-amiri.txt:592-636, 745-785`、`crates/sofel-shape/src/layout/apply.rs:1118-1267`、`crates/sofel-shape/src/layout/mod.rs:557-592`、および `crates/sofel-shape/src/digest.rs:47-61`: `Amiri-Regular` の `first shaping fa-thelittleprince.txt`（先頭行 `12` 文字、すなわち `use_lazy == true` かつ `!lc.warm`）では、`apply_map` がマスク一致のない lookup や単一部分表の lookup を含めて無条件に `build_lazy_gsub_entry` と `build_lazy_gpos_entry` を呼んでいる。さらに `add_coverage` が `Coverage::ranges` と `Digest::add_ranges` を経由し、`*self == Self::full()` の比較がループ内で `_platform_memcmp` を呼び、`add_coverage` のみで `GSUB` `42` 標本および `GPOS` `25` 標本を占めた。
- `w3-cold-amiri.txt:812-898` および `crates/sofel-read/src/layout/sanitize/{lookups.rs:9-79, children.rs:23-233}`: 初回 `ShapePlan::new` での `sanitize::assess` が GSUB と GPOS 合わせて `185` 標本を占め、その大半（`164` 標本）が `subtable_body` 内にある。具体的には `subtable_body` が `parse_for_sanitize` で大きな `SubstSubtable` または `PosSubtable` を構築し、`covers` が `CoverageArray::get` 経由で `Coverage` を毎回構築し、さらに `lookups.rs:66-76` が同じ先頭オフセットから `Coverage` と `ClassDef` を重ねて構築している。また `single_coverage_budget` が形式 2 に対して `coverage.ranges()` を通じて `startCoverageIndex` まで毎レコード復号している。

## 実装すること

### 1. 短尺初回経路での作業領域再利用と未適用 lookup の事前除外

以下では、各部分表の先頭入力または単一対象の `Coverage`（`subst_coverage` と `pos_coverage` が返す `Coverage`）を「主 `Coverage`」と呼ぶ。

`crates/sofel-shape/src/layout/apply.rs` の `apply_map` において、`use_lazy == false` かつ先行テーブルが無い lookup に対して、`c.buffer.len <= 32` の場合（初期値 `LAZY_DIGEST_THRESHOLD` 以下の `8` グリフまで、および `GSUB` 適用後に `32` グリフ以内へ伸びた場合）は、まずバッファ先頭 `len` 個のマスクから有効位置ビット集合 `active_mask: u32` を求め、一致がなければ飛ばす。
`raw_lookup` を取得した後は `raw_lookup_props` による `check_glyph_property` で `active_props_mask: u32` を絞り、`active_props_mask == 0` の lookup は部分表を一切解析せずに飛ばす。
なお `use_lazy == false` かつ前の `GSUB` lookup で `c.buffer.len > 32` へ伸びたときは、`apply_string` を用いる通常経路へ落とす。

有効位置がある場合は、`apply_map` 内で lookup を跨いで再利用する `ColdTableScratch`（`ColdScratch<SubstSubtable<'a>>` または `ColdScratch<PosSubtable<'a>>` のどちらか一方を遅延初期化する共有作業領域で、スタック上の固定配列 `8` 要素と超過時のみ使う再利用 `Vec` を持つ）へ、`0..raw.num_subtables()` を 1 度だけ走査して一致した部分表のみを `(pos, table, hit_mask)` として積む。
ここで `hit_mask` は、`active_props_mask` に属する各バッファ位置のうちその部分表の主 `Coverage` が覆う位置のビット集合である。
いずれの部分表も `hit_mask != 0` にならなければ適用関数を呼ばずに次へ進む（これにより `starts_somewhere` を置き換える）。

`ColdScratch` が空でなければ、解析済みの `SubstSubtable` 群または `PosSubtable` 群を専用の短尺初回適用関数（`apply_forward_cold_gsub`、`apply_backward_cold_gsub`、および `apply_forward_cold_gpos`）へ直接渡し、`apply_raw_lookup_at` による再解析を避ける。
`GPOS` ではバッファのグリフ列が不変であるため、常に `(entry.hit_mask & (1u32 << at)) == 0` で非該当部分表を無条件に飛ばせる。
`GSUB` では最初の置換が起きるまで `hit_mask` による選別を行い、置換が起きた後は `hit_mask_valid = false` として既解析の `SubstSubtable` を直接試し、`skipped_any && has_context` の状況で `SubstSubtable::Context` または `SubstSubtable::ChainContext` が適用された場合だけ後続位置を `apply_raw_lookup_at` へ切り替える。

### 2. `build_lazy_*` の早期除外と `Digest::full()` のビット演算短絡

`crates/sofel-shape/src/digest.rs` に `#[inline(always)]` の `Digest::is_full(&self) -> bool`（`(self.masks[0] & self.masks[1] & self.masks[2]) == u64::MAX`）を追加し、`Digest::add_ranges` および `crates/sofel-shape/src/layout/mod.rs` の `add_class_def_nonzero` における `Digest::full()` 比較をすべて `is_full()` へ置き換えて `memcmp` 呼び出しをなくす。

`crates/sofel-read/src/layout/mod.rs` の `Coverage` にレコード本体スライスを返す `pub fn records_bytes(&self) -> &'a [u8]` を追加する。
`crates/sofel-shape/src/layout/mod.rs` の `add_coverage` は冒頭で `d.is_full()` なら即座に帰り、形式 1 では `records_bytes().as_chunks::<2>()`、形式 2 では `records_bytes().as_chunks::<6>()` を直接走査して `startCoverageIndex` の復号や `Coverage::ranges` のイテレータ層を省きつつ、各要素で `d.is_full()` になったら即座に打ち切る。

`crates/sofel-shape/src/layout/apply.rs` の `apply_map` において、`use_lazy == true` かつ `!lc.warm`（`shape_count == 0` かつ `len < 128`）で `lc.gsub[index]` または `lc.gpos[index]` が未構築のときは、まずバッファ内マスク一致を検査し、一致グリフがなければ `ensure_lazy_gsub_entry` と `ensure_lazy_gpos_entry` を呼ばずに飛ばす。
さらに `len <= 32` かつ `!lc.warm` で該当スロットが未構築かつ `raw.num_subtables() <= 1` の lookup については、`build_lazy_*` と `lc.subtables` への積載および `add_coverage` を呼ばず、上の `ColdTableScratch`（最大 `32` ビット `hit_mask`）で 1 回だけ解析と判定および適用を行う（後の温かい実行で `lc.warm` になった場合は未構築スロットが通常どおり構築される）。
加えて `build_lazy_gsub_entry` と `build_lazy_gpos_entry` 内では、`lc.subtables` の初期容量が 0 で `lookup.num_subtables() > 0` のときに `lookup.num_subtables().clamp(64, MAX_SUBTABLES_AT_ONCE)` を事前予約して小刻みな再確保を抑え、さらに `digest.is_full()` になった後は `digest.union(&d1)` を省く。

### 3. `sanitize::lookups::subtable_body` の直接ヘッダ、境界、および予算検証

`crates/sofel-read/src/layout/sanitize/lookups.rs` と `children.rs` について、`gsub::parse_for_sanitize` と `gpos::parse_for_sanitize`（および `coverage_at_opt` と `class_def_at_opt`）を介した `SubstSubtable` と `PosSubtable` の構築、ならびに一般的な部分表での `Coverage::new` と `ClassDef::new` の不要な構築を廃止する。
代わりに、部分表の型と形式ごとのバイト境界検証と `Budget` 課金を `subtable_body` と `children` 内の軽量ヘルパへ直接統合する。
なお、`SingleSubst` 形式 `1` と `3` および `SinglePos` 形式 `1` と `3` の人口予算を測る `single_coverage_budget` は、引き続き `follow(data, offset, Coverage::new)` で主 `Coverage` を取得して検査する。

具体的には、`lookups::coverage` と `lookups::class_bytes` が先頭 2 バイトの形式と要素数とレコード長から切り詰め（`false`）と未知形式（`true`）を直接判定して `budget.take` へ渡し、`children::covers` は `CoverageArray` のオフセット配列を `chunks_exact(width)`（幅 2 では `as_chunks::<2>()`）で走査して `lookups::coverage` を呼ぶ。
`children::visit_sets` による規則集合と合字集合および対組集合の走査も、`chunks_exact` 走査と `rule_bytes_len`、`chain_rule_lookups_len`、および `ligature_components_len` ヘルパで行い、`single_coverage_budget` の形式 2 は `coverage.records_bytes().as_chunks::<6>()` を直接加算する。
`SingleSubst` 形式 `1` と `3`、`SinglePos` 形式 `1` と `3`、`SequenceContext`、`ChainedSequenceContext`、および `MarkBase`、`MarkLig`、`MarkMark` を含むすべての型と形式について、`Budget` の減算順序と消費量、ならびに `UnknownFormat`、`Truncated`、`OutOfBounds`、および `InvalidValue` に対する受理判定（`Accepted` と `Discarded`）を従来と完全に一致させる。

## 実装しないこと

- `use_lazy` の閾値 `LAZY_DIGEST_THRESHOLD`（`8`）および `WARM_RUN`（`128`）の変更。
- `sofel-shape` の公開 API シグネチャ、および `sofel-read` の `#![no_std]` と外部依存ゼロの制約の変更。
- `unsafe` コードの追加。
- 温かい経路（`lc.warm == true`）の `Rules`、`PairCache`、`PairIndex`、および `PreparedChainRules` の動作変更。

## 型とデータ構造

`crates/sofel-shape/src/layout/apply.rs` に、`apply_map` 内の短尺初回経路で再利用する非公開の作業構造体と共有列挙型を追加する。

```rust
struct ColdEntry<T> {
    pos: usize,
    table: T,
    hit_mask: u32,
}

struct ColdScratch<T> {
    inline_len: usize,
    inline: [Option<ColdEntry<T>>; 8],
    overflow: alloc::vec::Vec<ColdEntry<T>>,
}

enum ColdTableScratch<'a> {
    Uninit,
    Gsub(ColdScratch<SubstSubtable<'a>>),
    Gpos(ColdScratch<PosSubtable<'a>>),
}
```

`crates/sofel-read/src/layout/mod.rs` の `Coverage<'a>` にはレコード本体スライスを返す `pub fn records_bytes(&self) -> &'a [u8]` を追加し、`crates/sofel-read` の `parse_for_sanitize` 群と `LigatureArray::has_data` は `subtable_body` からの参照がなくなるため削除する。

## 不変条件

- I1: `use_lazy == false`（初期 `shape_count == 0 && len <= 8` および `len <= 32`）と `!lc.warm && len <= 32` での `ColdTableScratch` 再利用経路は、`GSUB` の全型（入れ子の `SequenceContext`、`ChainedSequenceContext`、および `ReverseChainSingle` を含む）と `GPOS` の全型について、`apply_raw_lookup_at` を用いる経路と出力グリフ、位置、および `GlyphFlags` が一致する。
- I2: `Digest::is_full()` と `add_coverage` の形式 1 と 2 の直接走査は、全形式 `1..=4` のカバレッジ、空、単一、巨大範囲（`Digest::full()` への飽和）、および逆転範囲（`first > last`）に対して従来の `Coverage::ranges` と `Digest::add_ranges` の結果と一致し、飽和後の残余要素を読み進めない。
- I3: `!lc.warm` におけるマスク不在 lookup の除外および `raw.num_subtables() <= 1` バイパスは、初回（冷）呼び出しとその後に同一バッファを `shape_count > 0` や `len >= 128`（温）で再利用する連続シェーピングのいずれでも、`LazyLayoutCache` の状態不整合を起こさず通常経路と出力が一致する。
- I4: 刷新後の `sanitize::lookups::subtable_body` および `children` は、正常表、切り詰め、範囲外オフセット、未知形式、`SingleSubst` と `SinglePos` の形式 `1` と `3` の欠損カバレッジ、および予算境界（受理と破棄の閾値）において、従来の `Admission` 結果と完全に一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空、1 文字、8 文字、入れ子 `SequenceContext` を持つ `GSUB` と `GPOS` の初回シェーピング | `ColdTableScratch` 経路と直接適用経路でグリフ、位置、および `GlyphFlags` が一致する | I1 |
| 形式 `1` から `4`、空、逆転範囲、および `4096` 超範囲で飽和する `Coverage` | `add_coverage` の結果が従来と一致し、飽和後に残りを読まない | I2 |
| 初回 `1..=32` 文字の冷シェーピング後に同一バッファで `128` 文字以上または `shape_count > 0` の温シェーピング | 両実行とも出力、`GlyphFlags`、および後続の `LazyLookupEntry` 構築が一致する | I3 |
| `GSUB` と `GPOS` の全 lookup 型と形式の正常、切り詰め、未知形式、および予算境界入力 | すべての入力で `assess` の `Accepted` と `Discarded` が従来と一致する | I4 |

## 受けいれ条件

- A1: 「テスト設計」の試験と、`sofel-read` および `sofel-shape` の既存試験がすべて通る。
- A2: `CARGO_INCREMENTAL=0 cargo +1.99 test -p sofel-read -p sofel-shape`、`cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-read -p sofel-shape --all-targets -- -D warnings`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（出力 `0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `adr-guard` の全検査が通る。
- A3: `fat` LTO の `sofel-bench` で `--once --testdata target/testdata` パリティ（終了コード `0`）を確認し、`extra/balinese` と `Amiri-Regular` のサイクル比と命令数の改善を含む `first shaping` 項目で明確な改善を示し、既存の `shaping` 項目に退行がないことを確認する。

## テスト設計

- I1、I3: `crates/sofel-shape/tests/adr0426_cold_shaping.rs` を新設し、`adr0426_i1_short_cold_gsub_nested_context_and_multi_subtable_parity` で短尺初回経路（空および `1..=6` 文字）の複数置換、逆向き連鎖、入れ子文脈による後続グリフ書換、および `PairGlyphs` 配置を検証し、`adr0426_i1_short_cold_gpos_overflow_scratch_parity` で 9 件以上の一致部分表による `ColdScratch::overflow` 溢れと `ChainedSequenceContext` 形式 3 を検証し、`adr0426_i3_cold_32_then_warm_reuse_and_masked_out_lookups_parity` でマスク不在 `smcp` と合字 `raw.num_subtables() <= 1` バイパスを含む 12 文字初回シェーピング後の温再利用（`shape_count > 0` と `160` 文字）を検証する。
- I2: `crates/sofel-shape/src/layout/mod.rs` のテストモジュールに `adr0426_i2_add_coverage_matches_ranges_and_short_circuits_full` を追加し、形式 `1..=4`、逆転範囲（`100 > 50`）、飽和時の `is_full()` と `Digest::full()` 一致、および飽和済みダイジェストの早期復帰を検証する。
- I4: `crates/sofel-read/tests/adr0426_sanitize_parity.rs` を新設し、`adr0426_i4_*` として、`GSUB` 型 `1..=8` と `GPOS` 型 `1..=9` の各形式（24 ビット形式と拡張を含む）に対する正常、1 バイト切り詰め、範囲外オフセット、未知形式、`Single` 欠損カバレッジ、および予算境界（ギリギリ受理と 1 単位超過で破棄）を検証する。

## トレードオフ

- `apply_map` のスタック上に単一の `ColdTableScratch`（初期値 `ColdTableScratch::Uninit`）を保持し、最初に非遅延経路または `!lc.warm && len <= 32` バイパスへ入った時点で `GSUB` と `GPOS` の必要な一方だけを初期化するため、スタック枠は 1 テーブル分（約 `1.5 KiB` から `2 KiB`）に限られ、`9` 個以上の一致部分表がある場合のみ `Vec` へ溢れさせることで通常のヒープ確保をゼロに抑えている。
- `!lc.warm && len <= 32` で `raw.num_subtables() <= 1` かつ未構築の lookup を `LazyLayoutCache` に積まないため、同一バッファで 2 回目に温かい実行へ移ったとき初回構築をその時点で 1 度行うことになるが、1 回限りの短尺シェーピングでは不要な `add_coverage` と `lc.subtables` 再確保を完全に回避できる。一方で、構築を行う `build_lazy_*` では `lc.subtables` の初期容量を `64` 以上へ事前確保するため、小規模フォントでも遅延表の初期配列に一定の容量を取る。
- `sanitize::lookups::subtable_body` を `parse_for_sanitize` から切り離すことで、将来新しい OpenType 形式を追加するときは `parse` と `subtable_body` の双方を更新する必要がある。

## 参考文献

- [ADR 0059](0059-layout-sanitizer-diagnostics.md)
- [ADR 0238](0238-reject-invalid-coverage-in-single-layout-sanitization.md)
- [ADR 0408](0408-shaping-lookup-tables-and-persistent-nominal-glyph-cache.md)
- [ADR 0425](0425-eliminate-rule-mask-copies-and-cache-chain-offsets.md)
