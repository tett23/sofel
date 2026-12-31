# ADR 0438: 表受理検証のカバレッジ参照メモ化および冷間シェーピングの直接適用拡張

Status: accepted-pending

## 文脈

Wave 4 のクリーン計測（`origin/main` `faf265cb` の対計測記録 [2026-12-31 HB/FT 2x Wave 1 から Wave 4](../benchmarks/2026-12-31-hb-ft-2x-wave1-to-wave4.md)）では、冷間初回シェーピング（`first shaping`）の多くに HarfBuzz（以下 HB）比の遅延が残っている。
具体的には、HB 比サイクル数が `Amiri-Regular` の `first shaping fa-thelittleprince.txt` で `1.541`、`NotoSansDuployan-Regular` の `first shaping duployan.txt` で `1.284`、`extra/balinese` の `first shaping role-default-und` で `1.112`、`extra/source-han` の `first shaping role-default-und TTB` で `1.005`、`extra/arabic` で `0.990`、`extra/khmer` で `0.845`、`extra/hebrew` で `0.806`、`Mplus1p-Regular` の `first shaping ja-runs.txt TTB` で `0.743`、`Gulzar-Regular` で `0.709`、`Roboto-Regular` で `0.675`、`extra/source-serif` で `0.660`、および `extra/myanmar` で `0.561` である。

これらの遅延は、初回シェーピングに含まれる `sanitize::assess` での共有 `Coverage` および `ClassDef` の重複検証と、`apply_map` の非温状態（`!is_warm`）における複数部分表の遅延構築および冗長な主カバレッジ照合に集中している。
本 ADR は、`sofel-read` の `#![no_std]` およびゼロ確保制約とワークスペースの `unsafe` 禁止を保ったまま、表受理の `Budget` 消費とシェーピング出力および温状態への移行保証を変えずにこれら二つの経路を整理する設計を決める。

## 調査した事項

対象ブランチ `origin/main`（`f9e3682d`、PR #662 / [ADR 0435](0435-bypass-vertical-glyph-scratch-tag-skip-links-and-cache-lazy-subtables.md) および `b4326ba1` を含み、対象ファイルの行番号は `b4326ba1` と同一）のコードおよび計測条件を精査し、次の三つの事実を確認した。

第一に、`crates/sofel-read/src/layout/sanitize/mod.rs:29` の `layout_ok`、`crates/sofel-read/src/layout/sanitize/lookups.rs`、および `crates/sofel-read/src/layout/sanitize/children.rs:20` では、`ChainContextFormat3` をはじめとする文脈、連鎖文脈、および逆向き連鎖置換の部分表間で同じ `Coverage` または `ClassDef` テーブルを共有していても、出現するたびに先頭 2 バイトの形式と `counted` 境界を再計算している。
特に `children::covers` は `width == 2` のオフセット列で同一の非ゼロ `u16` オフセットに対しても毎回 `lookups::coverage` を呼び直す一方、総操作予算 `Budget` は共有参照でも毎回同じレコード長を減算することで悪意ある重複参照から保護されている。
他方、`LigatureSubst` や `PairPos` などの非文脈 lookup では共有率が低いため、一律にメモを引くと小規模フォントや非文脈中心フォントでは逆に命令数が増える。

第二に、`f9e3682d` における `crates/sofel-shape/src/layout/apply.rs:7333` の `apply_map` は、`!is_warm && len <= 32` のときに `raw.num_subtables() <= 1` の lookup だけを `apply_cold_gsub_lookup`（`7188`）と `apply_cold_gpos_lookup`（`7264`）へ送り、複数部分表（`2` 件以上）の未構築 lookup を `build_lazy_gsub_entry`（`1203`）と `build_lazy_gpos_entry`（`1291`）へ送っている。
その結果、先頭行が `12` 文字（`23` バイト）の `Amiri-Regular` などでは多部分表の `ChainContext` に対して `ChainedSequenceContext::new`（`crates/sofel-read/src/layout/context.rs`）と `add_coverage` を走らせた直後に、`apply_lazy_subtables`（`2851`）内の `add_candidates`（`1642`）および `apply_lazy_other_*` が同じ部分表と `CoverageArray::get` および `Coverage::get` を繰り返し実行している。
なお、`!lc.warm`（`shape_count == 0 && len < 128`）における `LazyLayoutCache` の `.reserve()` は、以後の温状態（`lc.warm == true`）および空入力や可変フォント用のゼロ確保契約（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)、[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）を支えるため維持する。

第三に、`apply_cold_gsub_lookup` と `apply_cold_gpos_lookup` 自体でも、各部分表について主 `Coverage` 照合の前に `gsub_view::subtable` と `gpos_view::subtable` で部分表全体を構築し、バッファ内の重複グリフをまとめずに位置ごとに `cov.get` を呼び直している。
さらに、続く `apply_forward_cold_gpos` と `apply_forward_cold_gsub` は事前判定した `hit_mask` の和を使わずに全位置を走査し、`ChainContext::Coverages` と `SequenceContext::Coverages` の先頭カバレッジ（および形式 1、2、4、5 の先頭 `coverage.get`）でも `input.get(0)` と `f.get(glyph)` を再評価している。

## 実装すること

### 1. `sanitize::assess` の文脈参照向け遅延スタックメモ化

`crates/sofel-read/src/layout/sanitize/children.rs` に、ヒープ確保を一切行わない固定サイズ（`256` 枠、`slots: Option<[(u32, u32); 256]>`）の直接写像メモ `TableMemo` を追加し、`crates/sofel-read/src/layout/sanitize/mod.rs` の `layout_ok` のスタック上に置く。
`TableMemo` は初期状態では `slots: None` としてゼロ初期化を省き、`Context`、`ChainContext`、`ReverseChainSingle`、および `children::covers` から最初の `put` が呼ばれた時点でのみ 256 枠を初期化する。
キーは `layout_ok` の入力スライス `data` からの相対バイト位置（非零化のため `+ 1` とし、`ClassDef` 用に最上位ビット `0x8000_0000` を立てる）とし、値 `cost_plus_1` に `0`（未知形式、予算減算なし）または `records.len() + 1`（形式 `1..=4` のレコード総バイト数 `+ 1`）を保持する。

`children::covers` および `lookups::coverage_memo` と `lookups::class_bytes_memo` は、対象スライスが `data` の末尾と一致することをポインタ範囲で確認した上で `TableMemo` を参照し、一致時は先頭形式と `counted` の再検証を省きつつ `cost_plus_1 >= 1` なら従来どおり `budget.take(cost_plus_1 - 1)` を必ず実行する。
あわせて `children::covers` の `width == 2` 経路では直前の非零オフセット `(prev_off, prev_cost)` をレジスタ上に保持し、連続する同一オフセットに対して配列参照すら省く。
非文脈の主カバレッジと `PairPos` 形式 2 および 4 の `ClassDef` 検査、ならびに `single_coverage_budget` の人口予算計算は従来どおり直接検証を保つ。

### 2. 冷間直接適用経路の拡張と冗長デコード削減

`crates/sofel-read/src/layout/context.rs` の `SequenceContext`（形式 `1..=6`）と `ChainedSequenceContext`（形式 `1..=5`）、および非拡張部分表用の `crates/sofel-read/src/gsub.rs`（型 `1..=6` と `8`）と `crates/sofel-read/src/gpos.rs`（型 `1..=8`）に、部分表全体を構築せずに最小ヘッダ検証と主 `Coverage` 取得のみを行う `primary_coverage` 関数を追加する（拡張型 `GSUB` `7` と `GPOS` `9` は `unwrapped_subtable` で展開してから渡すため `primary_coverage` 自体は `None` を返す）。
最小ヘッダ検査のみで行うため、先頭より後ろの規則列などが切り詰められた部分表では `primary_coverage` が `Some(cov)` を返す場合があるものの、該当グリフが存在して `hit_mask != 0` になった時点で直後に `gsub::parse` または `gpos::parse` が全体検証を行って不正な部分表を破棄する。
これにより、冷間経路でバッファ内のどのグリフも覆わない部分表について、`ChainedSequenceContext::new` や `AnchorMatrix::new`、`PairClassValues` などの構築と大きな構造体コピーを回避する。

`crates/sofel-shape/src/layout/apply.rs` では `COLD_LEN_LIMIT = 32`（`hit_mask: u32`）、`COLD_MULTI_LEN_LIMIT = 16`、および `COLD_SUBTABLE_LIMIT = 64` を定義し、`!is_warm && len <= COLD_LEN_LIMIT` のとき、`len <= COLD_MULTI_LEN_LIMIT` では部分表 `64` 件以下、`17..=32` グリフでは部分表 `1` 件以下の未構築 lookup を `apply_cold_gsub_lookup` と `apply_cold_gpos_lookup` へ送る。
一方、`!lc.warm` での `LazyLayoutCache` の `.reserve()` はそのまま保持する。

両冷間適用関数は `filter_props_mask` の `props == 0` 短絡の後、`ColdGlyphs::from_active` により「有効ビット 1 個（`Single`）」、「部分表 1 件以下（`Direct`、直前コードポイント 1 枠の重複飛ばし付き）」、「複数部分表かつ複数有効ビット（`Unique`、`apply_map` 上で再利用する 32 枠の `ColdUnique`）」を切り替えて各部分表の `primary_coverage` だけを照合し、`hit_mask != 0` の部分表だけを `gsub_view::parse` または `gpos_view::parse` で構築して `ColdTableScratch` 列挙型が保持する共有 `ColdScratch<T>` へ積む。
続いて `apply_forward_cold_gpos` は `union_hit_mask` の立ちビット位置だけを直接走査し、`apply_forward_cold_gsub` は先頭の非該当位置を `next_glyphs` で一括跳躍する。
さらに `crates/sofel-shape/src/layout/{gsub.rs, gpos.rs, apply.rs}` に冷間補助経路 `apply_cold`（および `apply_context_cold` と `apply_chain_context_cold`）を追加し、`hit_mask_valid == true` の間は `SequenceContext`（形式 `1..=6`）と `ChainedSequenceContext`（形式 `1..=5`）の先頭カバレッジ（形式 1、2、4、5 の `coverage.get` と形式 3、6 の `input.get(0)` および `f.get(glyph)`）の再評価を省く。

### 3. 文書

計測でパリティと改善を確認した後、`docs/specifications/shaping.md` の表受理検証と冷間シェーピング経路の記述を更新する。

## 実装しないこと

- `LAZY_DIGEST_THRESHOLD`（`8`）および `WARM_RUN`（`128`）の閾値変更、ならびに `!lc.warm` での `.reserve()` 削除。
- `sofel-read` の `#![no_std]`、外部依存ゼロ、およびヒープ確保禁止（`!no_alloc`）制約の変更。
- `unsafe` コードの追加、または公開 API シグネチャの変更。
- [ADR 0435](0435-bypass-vertical-glyph-scratch-tag-skip-links-and-cache-lazy-subtables.md) が導入した `LazyParsedCache`、`SkipLinks`、および非可変縦書き `GlyphScratch` 迂回経路への変更。

## 型とデータ構造

`crates/sofel-read/src/layout/sanitize/children.rs` に次の非公開構造体を追加する。

```rust
pub(super) struct TableMemo {
    base_addr: usize,
    base_end: usize,
    slots: Option<[(u32, u32); 256]>,
}
```

`crates/sofel-shape/src/layout/apply.rs` の冷間作業用定数および構造体は次のとおりとする（`ColdEntry<T>` の `hit_mask` は従来の `u32` を保つ）。

```rust
const COLD_LEN_LIMIT: usize = 32;
const COLD_MULTI_LEN_LIMIT: usize = 16;
const COLD_SUBTABLE_LIMIT: usize = 64;

struct ColdUnique {
    cps: [u32; COLD_LEN_LIMIT],
    masks: [u32; COLD_LEN_LIMIT],
    len: usize,
}
```

## 不変条件

- I1: `TableMemo` を用いる `sanitize::assess` は、空、単一、複数、重複オフセット（16 ビットおよび 24 ビット、`null` オフセット、範囲外オフセット、未知形式）、`>256` 枠の衝突退避、および共有巨大 `Coverage` による予算境界（受理と破棄の閾値）において、メモなし実装と `Admission` 結果および `Budget` 残量が一致し、`sofel-read` の `#![no_std]` 制約下でヒープ確保を行わない。
- I2: `primary_coverage` は、拡張を除く `GSUB` 型 `1..=6` と `8`（`SequenceContext` 形式 `1..=6` および `ChainedSequenceContext` 形式 `1..=5` を含む）と `GPOS` 型 `1..=8` について、有効、拡張型（`7` と `9`）、`null` カバレッジ、`glyphCount == 0`、先頭ヘッダ切り詰め、および未知形式の範囲で `gsub::parse` または `gpos::parse` の受理判定と主 `Coverage` に一致する（先頭ヘッダ後の切り詰めは続く `parse` が破棄する）。
- I3: `COLD_LEN_LIMIT = 32`、`COLD_MULTI_LEN_LIMIT = 16`、および `COLD_SUBTABLE_LIMIT = 64` による `!is_warm` 冷間直接適用、`ColdGlyphs` による主 `Coverage` 先行照合、`union_hit_mask` 走査、および `FIRST_COVERED` バイパスは、0 から 129 文字（空、1、2、8、12、16、17、29、32、33、67、128、129 文字）、複数部分表、`ChainContextFormat3` の置換に伴う `raw_fallback`、および `GPOS` 適用において、`with_eager_lookups()` の出力グリフ、位置、および `GlyphFlags` と完全に一致する。
- I4: `!lc.warm` 経路に多部分表冷間直接適用を入れた後も、12 文字冷間実行に続く温再利用（`shape_count > 0` と `160` 文字以上）のシェーピング出力および定常ゼロ確保契約（[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md) I6 および [ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）を損なわない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 重複オフセットを含む正常、不正、および予算境界の `GSUB` と `GPOS`（`>256` 枠を含む） | 受理判定と予算消費が従来と一致する | I1 |
| 拡張を除く `GSUB` 型 `1..=6` と `8` ならびに `GPOS` 型 `1..=8` の各形式（`null`、ヘッダ切り詰め、未知形式を含む） | 先頭ヘッダ境界内で `primary_coverage` が `parse` と一致し、後段切り詰めは `parse` で破棄する | I2 |
| `0..=129` 文字の多部分表、`ChainContextFormat3`、`raw_fallback`、および `GPOS` ペア | 出力グリフ、位置、および `GlyphFlags` が熱心ルックアップ経路と一致する | I3 |
| 12 文字冷間実行後に 160 文字以上で温め直したバッファの再利用 | 温状態切替後も出力が熱心ルックアップ経路と一致する | I4 |

## 受けいれ条件

- A1: 「テスト設計」の試験、および `sofel-read` と `sofel-shape` の既存試験がすべて通る。
- A2: `CARGO_INCREMENTAL=0 cargo +1.99 fmt --check`、`cargo +1.99 clippy`（ワークスペースおよび `bench/Cargo.toml` `--all-targets -- -D warnings`）、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（出力 `0`）、および `adr-guard` の全検査が通る。
- A3: `fat` LTO の `sofel-bench --once --filter shaping --testdata target/testdata` で HarfBuzz との出力パリティ（終了コード `0`）を確認し、`Amiri-Regular` や `extra/balinese` など主要な `first shaping` 項目が改善し、`shaping` 定常項目に退行がないことを確認する。

## テスト設計

- I1: `crates/sofel-read/tests/adr0438_sanitize_memo.rs` を新設し、`adr0438_i1_shared_coverage_budget_and_slot_collision_parity` として、`ChainContextFormat3` での巨大共有 `Coverage` による `Budget` 受理と破棄の境界、連続重複オフセット、`null`、範囲外、未知形式、ならびに `SingleSubst` と `ChainContextFormat3` での `300` 個（`256` 枠超）の個別 `Coverage` 入力に対する `Admission` 判定を検証する。
- I2: `crates/sofel-read/tests/adr0438_sanitize_memo.rs` に `adr0438_i2_primary_coverage_matches_parse` を追加し、`GSUB` 型 `1`（形式 1、ヘッダ切り詰め、3、2）、型 `2..=4`（形式 1）、型 `5`（形式 1、3、`glyphCount == 0`）、型 `6`（形式 3、`inputCount == 0`）、型 `8`（形式 1）、未知形式、ならびに `GPOS` 型 `1..=4`（形式 1）、型 `7`（形式 3）、型 `8`（形式 3）、未知形式で `primary_coverage` と `parse` の結果が一致することを検証する。
- I3、I4: `crates/sofel-shape/tests/adr0438_cold_dedup.rs` を新設し、`adr0438_i3_multi_subtable_cold_67_128_and_fallback_parity` で 0、1、2、8、12、16、17、29、32、33、67、128、129 文字の多部分表 `ChainContextFormat3`、`SequenceContextFormat3`、重複グリフ入力、`raw_fallback` 発動ケース、および `GPOS` に対する出力グリフ、全位置成分、および `GlyphFlags` のパリティを検証し、`adr0438_i4_cold_multi_subtable_keeps_warm_reuse_parity` で冷間 12 文字実行後の温再利用（`shape_count > 0` と `160` 文字超）が既存契約どおりに動くことを検証する。

## トレードオフ

- `layout_ok` のスタック上に遅延初期化式の `TableMemo`（`Option<[(u32, u32); 256]>`、約 `2 KiB`）を、`apply_map` のスタック上に再利用用の `Option<ColdUnique>`（約 `272 B`、本体 `ColdUnique` は `264 B`）を置くことでヒープ確保を完全に避けられる一方、これらの非再帰入口関数のスタック枠がその分だけ増加する。
- `1..=16` グリフの `!is_warm` 経路を最大 `64` 部分表まで冷間直接適用へ広げたことで、`b4326ba1` 対計測（`adr0438-b4326ba1.tsv` 対 `adr0438-cold.tsv`、`fat` LTO、`SOFEL_PAIRED_MS=200` の呼び出しあたり最小値）では `Amiri-Regular`（HB 比 `1.546 -> 1.291`、`849,119 -> 814,860` 命令）や `extra/balinese`、`extra/source-han`、`extra/devanagari`、`Gulzar-Regular fa-words.txt`（`5,726,319 -> 5,634,942` 命令）、および `Roboto-Regular en-words.txt`（`196,254 -> 192,105` 命令）が改善する一方、`Gulzar-Regular first shaping fa-thelittleprince.txt`（HB 比サイクル `0.707 -> 0.703`、sofel サイクル `3,312,471 -> 3,325,244`）では命令数が `13,729,077 -> 13,983,819`（`+1.86%`）、`Roboto-Regular first shaping en-thelittleprince.txt`（HB 比サイクル `0.636 -> 0.630`、sofel サイクル `100,379 -> 99,724`）では命令数が `499,601 -> 506,368`（`+1.35%`）増加する。定常 `shaping` 項目は全件 `0.999x` から `1.001x` 命令数で退行はない（たとえば `Gulzar-Regular shaping fa-words.txt` は `3,537,422,295 -> 3,536,547,331` 命令、`0.9998x`）。
- `primary_coverage` を `parse` から切り離すことで非該当部分表の構文展開を省けるが、将来新しい OpenType 形式を追加するときは `parse` と `primary_coverage` の双方を更新する必要がある。

## 参考文献

- [ADR 0059](0059-layout-sanitizer-diagnostics.md)
- [ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)
- [ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- [ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)
- [ADR 0426](0426-streamline-cold-shaping-scratch-and-sanitize.md)
- [ADR 0435](0435-bypass-vertical-glyph-scratch-tag-skip-links-and-cache-lazy-subtables.md)
- [2026-12-31 HB/FT 2x Wave 1 から Wave 4](../benchmarks/2026-12-31-hb-ft-2x-wave1-to-wave4.md)
