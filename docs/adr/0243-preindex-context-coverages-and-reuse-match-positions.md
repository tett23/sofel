# ADR 0243: CoverageArray 参照の事前索引化と再帰照合位置の固定長再利用

Status: accepted-pending

## 文脈

デュプロワイエ速記（`shape/duployan/full_planned_chain`）など形式3文脈（`SequenceContext` 形式3および `ChainedSequenceContext` 形式3）を多用するフォントでは、連鎖文脈ルールの事前準備を有効にしても `iter_match`、`Coverage::get`、`CoverageArray::get` が CPU 時間の `80%` 以上を占め、さらに毎回の再帰適用で `Vec<usize>` の確保が大量に発生している（[allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md) 優先度2）。

CPU サンプルプロファイルでは、`iter_match` が `59.95%`、`Coverage::get` が `8.76%`、`CoverageArray::get` が `5.10%` を消費している。
この原因は、`MatchFn::Coverage(CoverageArray<'a>, usize)`（[apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L47)）が文脈内の文字ごとに `CoverageArray::get` でビッグエンディアンのオフセットを読み直し、返された `Coverage` に対して `Coverage::get`（[L66-L68](../../crates/sofel-shape/src/layout/apply.rs#L66-L68)）で二分探索を反復しているためである。

同時に、`ApplyContext::recurse_func`（[apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L566)）が `core::mem::take(&mut self.match_positions)` を実行するため、直後に呼ばれる内側の `match_input`（`L626`、`L650`、`L685`）が毎回 `self.match_positions` に新しい `Vec<usize>`（32 B）を確保している。
その結果、Duployan では `match_input` だけで `422,603` 回、および `13.52 MB` のヒープ確保が生じ、Gulzar でも主要確保スタックの一角を占めている。

本 ADR は、`match_positions` の切り離し確保をなくすことと、形式3文脈の `CoverageArray` 照合を高速な事前索引またはキャッシュで置き換えることを決定する。

## 調査した事項

対象としたコードと関連 ADR の状況は次のとおりである。

- `crates/sofel-shape/src/layout/apply.rs`:
  - `MAX_NESTING_LEVEL = 64`（`L29`）と `MAX_CONTEXT_LENGTH = 64`（`L31`）が定義されている。
  - `ApplyContext`（`L188-L212`）が `match_positions: Vec<usize>` を保持している。
  - `recurse_func`（`L554-L573`）が `let saved_positions = core::mem::take(&mut self.match_positions);`（`L566`）でヒープ所有権を奪い、戻るときに復元するため、内部の再帰照合で毎回新しい `Vec` が確保される。
  - `MatchFn::Coverage(CoverageArray<'a>, usize)`（`L47`、`L66-L68`）が照合ごとに `CoverageArray` のオフセットから `Coverage` を再構築する。
- `crates/sofel-shape/src/layout/pair_index.rs`: [ADR 0210](0210-index-gpos-pair-coverage-and-classes.md) により `PairIndex` とビットマップ索引 `CoverageBits`（`MAX_SPAN = 4096`）が既に実装されており、高速な O(1) グリフ包含判定の型として再利用できる基盤がある。
- `crates/sofel-shape/src/layout/mod.rs`: `Table::new`（`L350-L414`）と `Layout::new`（`L551-L569`）が計画を跨いで共有される不変データを保持する。
- `crates/sofel-read/src/layout/context.rs`: `SequenceContext` と `ChainedSequenceContext` の各形式（特に形式3および6の `CoverageArray` 配列）を定義している。

## 実装すること

### 1. `ApplyContext::match_positions` のスライス領域再利用

`ApplyContext::recurse_func` における `core::mem::take(&mut self.match_positions)` を廃止し、`match_positions` の単一バッファを関数呼び出しのスタックフレームのように共有利用する方式へ改める。
具体的には、`recurse_func` の入口では現在の `let base = self.match_positions.len();` だけを記憶し、`recurse_func` が呼ぶ内側の `match_input` は `self.match_positions[base..]` に要素を書き込み、復帰時に `self.match_positions.truncate(base);` で元の位置まで戻す。
あるいは、`match_input` の作業領域自体をスタック上の固定配列 `[usize; MAX_CONTEXT_LENGTH]`（`MAX_CONTEXT_LENGTH = 64`、512 B）として呼び出しフレームに置き、`recurse_func` 呼び出し前に長さ `len` 分の要素を退避せず参照または値で保持する形にし、`ApplyContext` からのヒープ確保を完全にゼロにする。

いずれの設計においても、再帰中にバッファへ `resize` や `push` が起きた場合もヒープ割り当てが発生せず、かつ内側の再帰が外側の記録済み位置を上書きしないことを不変条件とする。

### 2. 形式3文脈 `CoverageArray` の事前索引化

`Table`（または `ShapePlan` が保持する不変索引）に、形式3（および 32 ビット表現形式6）文脈サブテーブルの `CoverageArray` が指す各 `Coverage` を事前解析した索引テーブルを追加する。
具体的には次の 2 段階で構成する。

第一に、`Coverage` 配列ごとの位置範囲とキャッシュ用スロットを用意し、各 `Coverage` を [pair_index.rs](../../crates/sofel-shape/src/layout/pair_index.rs#L19-L247) の `CoverageBits`（スパン上限内の密ビット配列による O(1) 判定）または事前パース済み `Coverage<'a>` 表現として保持する。
これにより `iter_match` 内で毎回実行されていた `CoverageArray::get`（ビッグエンディアンオフセット復号とスライス境界検査）を取り除く。

第二に、入力位置 `0` 以外のバックトラック、入力、先読み各スロットの `MatchFn::Coverage` 照合では、`CoverageBits` が適用可能な範囲について二分探索なしのビットテストで判定し、対象スパンが `MAX_SPAN` を超える大規模 `Coverage` のみ事前パース済み `Coverage<'a>` による二分探索にフォールバックする。
形式3の `Coverage` が少数の巨大表だけでなく、Duployan のように 1 サブテーブルに複数の `CoverageArray` が並んだ状態で繰り返される場合も、インデックス配列のオフセット演算 1 回で判定できるようにする。

## 実装しないこと

- 形式1および2 の `ChainRule` の事前準備範囲拡大とフォールバック除去（[ADR 0242](0242-include-nested-lookups-in-prepared-chain-rules.md) で扱う）。
- [ADR 0120](0120-cache-chaining-context-classdefs.md) が導入した `ClassCache` のスロット構造自体の刷新（クラスキャッシュとは補完関係にある）。
- `sofel-shape` における `#![no_std]` と `#![forbid(unsafe_code)]` の制約変更。

## 不変条件

- I1: `match_positions` の再利用および `CoverageArray` 索引化を有効にしても、文脈照合と入れ子 `SequenceLookupRecord` 実行順序、および全フォントのシェーピング結果が変更前と一致する。
- I2: 入れ子の文脈ルックアップが最大深さ `MAX_NESTING_LEVEL`（`64`）付近まで再帰しても、内側の `match_input` が外側の入力照合位置配列を破壊せず、外側の残りの `SequenceLookupRecord` が正しい位置で適用される。
- I3: 文脈入力長が `MAX_CONTEXT_LENGTH`（`64`）に達する境界ケース、または途中で照合が失敗するケースにおいて、範囲外アクセス、パニック、残留データによる誤照合が起きない。
- I4: 一度 `ApplyContext` を起動した後の定常状態では、`recurse_func` 経由の内側 `match_input` がヒープメモリを一切確保しない（0 回）。
- I5: 対象フォントの `Coverage` が `MAX_SPAN` を超える疎なグリフ集合であっても、また無効なオフセットを含む壊れたテーブルであっても、元の `CoverageArray::get` および `Coverage::get` と同一の真偽結果（パニックなし）を返す。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 連鎖文脈内で再帰ルックアップを実行し、外側と内側で異なる個数の入力を照合する | 内側完了後に外側の後続レコードが正しい外側位置を参照し、出力が一致する | I1, I2 |
| `MAX_CONTEXT_LENGTH`（64 文字）ちょうどの入力列に対する形式3文脈一致 | 範囲外にならず照合が成功し、追加ヒープ確保が発生しない | I1, I3, I4 |
| `Coverage` の最小グリフ ID から最大グリフ ID の差が `MAX_SPAN`（4096）を超える表 | 二分探索フォールバックによりビット配列索引時と同じ照合結果を返す | I1, I5 |
| `CoverageArray` のオフセットがテーブル末尾を超えている不正データ | パニックせず照合不成立（`false`）として安全にスキップする | I5 |
| Duployan（`8,230` 文字）の再帰文脈シェーピング | `match_input` 起因の 42 万回の確保が 0 回になり、`iter_match` 時間が大幅に短縮される | I1, I4 |

## 受けいれ条件

- A1: `cargo test -p sofel-shape` と `cargo test -p sofel-conformance` が全件通過すること。
- A2: `scripts/bench-compare.sh --filter NotoSansDuployan-Regular` および `--filter Gulzar-Regular` で実行時間が改善し、既存ベンチマークとの比較で退行がないこと。
- A3: 計数アロケータを用いたテストで、`recurse_func` を多段呼び出しする文脈シェーピング中に `match_positions` 関連の確保が 0 回であることを検証すること。
- A4: `scripts/check-deps.sh` が通ること。

## テスト設計

- `adr0243_i2_nested_context_preserves_outer_match_positions`: 外側文脈の途中で別ルックアップを再帰呼び出しし、内側でも複数入力の一致と失敗を起こした後、外側の後続 `SequenceLookupRecord` が期待位置に適用されることを検証する（`crates/sofel-shape/src/layout/` 内ユニットテスト）。
- `adr0243_i3_max_context_length_and_early_fail_clean_up`: 長さ 64 の文脈照合成功ケースと、2 文字目や30 文字目で失敗するケースで残留状態が残らず、後続文字への誤適用が起きないことを検証する。
- `adr0243_i4_recursive_match_allocates_zero_bytes`: 計数アロケータを使い、深さ 10 段の再帰連鎖文脈を複数回適用してヒープ確保回数が 0 であることを検証する。
- `adr0243_i5_coverage_bits_and_wide_span_fallback_match_raw`: 密集 `Coverage`、`MAX_SPAN` 超過疎 `Coverage`、および境界外オフセットを含む `CoverageArray` で、事前索引結果が直接 `Coverage::get` と全グリフで一致することを検証する。

## トレードオフ

形式3の `Coverage` を `ShapePlan`（または `Table`）構築時に事前索引化すると、計画作成時間と常駐メモリがわずかに増える。
しかし [ADR 0210](0210-index-gpos-pair-coverage-and-classes.md) が示すとおり `CoverageBits` のメモリ表現は密ビット配列で極めて小さく、未計画のワンショット呼び出しではオンデマンド構築または必要な文脈ルックアップのみを構築（[ADR 0252](0252-fast-validation-charstring-check-and-selective-layout-accel.md) 連携）とすることで、冷起動時の負担も抑えられる。
また、`match_positions` に再帰段ごとの長さを記録して `truncate` する方式（または各フレームのスタック固定配列）は、`ApplyContext` の寿命設計を変えず安全コード（`#![forbid(unsafe_code)]`）のまま 42 万回の確保を消せる利点がある。

## 参考文献

- [docs/research/2026-12-17-allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md)
- [crates/sofel-shape/src/layout/apply.rs](../../crates/sofel-shape/src/layout/apply.rs)
- [crates/sofel-shape/src/layout/pair_index.rs](../../crates/sofel-shape/src/layout/pair_index.rs)
- [ADR 0120: 連鎖文脈の ClassDef 参照をキャッシュする](0120-cache-chaining-context-classdefs.md)
- [ADR 0210: GPOS ペア配置の Coverage とクラスを事前索引化する](0210-index-gpos-pair-coverage-and-classes.md)
