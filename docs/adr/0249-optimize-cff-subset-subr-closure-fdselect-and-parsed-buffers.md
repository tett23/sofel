# ADR 0249: CFF サブセット化のサブルーチン閉包、FDSelect 走査、および Parsed バッファの確保を削減する

Status: accepted-pending

## 文脈

CFF および CFF2 フォントのサブセット化（特に多数の文字と CID キー付きフォントを扱う `SourceHanSans` 等）では、事前準備段階と実行段階の双方で不必要なヒープ確保と冗長な走査が発生している（[allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md) 優先度7）。

プロファイル計測結果（`raw/allocations-summary.tsv` と `raw/alloc-stacks.tsv`）は次の非効率を明示している。
第一に、`subset/shs/prepare_new` は `Prepared::new` の 1 回の呼び出しで `188,195` 回の確保イベント、242.94 MB`（`658.81 ms`）を消費している。
そのうち `68.94%`（`167.50 MB`）は `Parsed::values`（[cs.rs](../../crates/sofel-subset/src/tables/cff/cs.rs#L595-L617)）が初期容量ゼロから `grow_one` で成長する確保、残る `25.07%`（`60.8 MB`）は `Parsed::compact()`（`L639-L658`）が圧縮結果を書き出すために第 2 の `Vec::with_capacity` を毎回確保して差し替えているためである。

第二に、`subset/shs/1918g_retain_unprepared/full`（`67,372` イベント、78.11 MB`、および `216.25 ms`）では CPU 時間が三つの明確なボトルネックに偏っている。
- `SubrClosure` と `collect_subr_refs`（[cff/mod.rs](../../crates/sofel-subset/src/tables/cff/mod.rs#L779-L808)）が `BTreeSet` や再帰クロージャ呼び出しを多用し、同一サブルーチンの重複訪問も相まって CPU の `18.04%` を占める。
- `Subrs::encode`（`L1022-L1038`）が `ProgramIndex::data` の必要バイト容量を予約せずに追記成長を繰り返すため、実行時全確保の `26.88%` と CPU `10.76%` を消費する。
- `plan_fdselect`（`L615-L628`）が各グリフについて直前と同じ FD であっても現在範囲 `[start, end)` を保持せず毎回 `HbFdSelect::fd_range`（[hb.rs](../../crates/sofel-read/src/cff/hb.rs#L1364-L1399)）の二分探索をやり直しており、CPU の `10.11%` を費やしている。
- 加えて `empty_subrs`（`L823-L829`）は 1,918 グリフ程度のサブセットであってもフォント全 `10,452` 個以上の `Parsed` スロットを先回りして確保と初期化している。

本 ADR は、`collect_subr_refs` の反復とビット集合化、`plan_fdselect` の範囲キャッシュ、`Parsed` の容量予約とインプレース `compact()`、`Subrs::encode` の容量予約および必要なグリフのみのサブルーチン構造化を決める。

## 調査した事項

対象としたコードと関連データ構造は次のとおりである。

- `crates/sofel-subset/src/tables/cff/cs.rs`:
  - `Parsed`（`L594-L665`）は CharString のオペランド値とフラグ列 `values` を保持する。
  - パース時は空の `Vec` から `push` による `grow_one` が連鎖し、`compact()`（`L639-L658`）では有効要素を新しい `Vec::with_capacity` へコピーし直してから元の `Vec` を破棄している。
- `crates/sofel-subset/src/tables/cff/mod.rs`:
  - `plan_fdselect`（`L591-L654`、`L615-L628`）は昇順の `plan.glyphs.new_to_old` を走査して `HbFdSelect::fd_range(old)` を毎回呼び出す。
    なお、`retain_gids` 時の空き GID を埋める範囲圧縮規則もこの中に含まれる。
  - `collect_subr_refs`（`L779-L808`）が再帰でサブルーチンを辿り、既に閉包へ入れたサブルーチンの再探索防止と `BitSet` ベースの作業管理が不足している。
  - `empty_subrs`（`L823-L829`）は全ソースグリフ分の `Parsed` 配列をまず作ってから `parse_glyph` を回す。
  - `Subrs::encode`（`L1022-L1038`）がエンコード済み全プログラムを収める `data: Vec<u8>` とオフセット配列に対して総バイト数を見積もらずに逐次 `push` / `extend` している。
- `crates/sofel-subset/src/plan.rs`: `GlyphMap::new_to_old`（`L29-L35`）は新しい GID 昇順の `(new, old)` ペアを保持する。
- `crates/sofel-subset/src/bits.rs`: 既存の `BitSet` が存在し、`#![no_std]`、および `#![forbid(unsafe_code)]` 下でビット配列による閉包管理にそのまま使える。

## 実装すること

### 1. `Parsed` の事前容量推定とインプレース `compact()`

`crates/sofel-subset/src/tables/cff/cs.rs` の CharString パーサにおいて、入力バイト長 `bytes.len()` に応じた `values` の初期容量予約（空でなければ最小下限または `bytes.len()` に比例する保守的見積り）を行い、`grow_one` による段階的 `realloc` を排除する。
さらに `Parsed::compact(&mut self)` を、新しい `Vec` を割り当てる代わりに 2 カーソル走査（読み取りカーソルと書き込みカーソルを使い、保持する要素を前方へ詰めて最後に `self.values.truncate(write)` するインプレース圧縮）へ書き換える。
これにより `compact()` 由来の `60.8 MB` の第 2 `Vec` 確保を完全に 0 にする。

### 2. `collect_subr_refs` の反復ワークスタック＋`BitSet` 化と遅延スロット化

`collect_subr_refs`（[cff/mod.rs](../../crates/sofel-subset/src/tables/cff/mod.rs#L779-L808)）の再帰呼び出しとセット照会を、再利用可能な反復ワークスタック（`Vec<(Kind, usize)>` 等）および訪問済みマーク付き `BitSet`（または密配列 `Vec<bool>`）の走査へ置き換える。
既に訪問済み（閉包マーク済み）のグローバル／ローカルサブルーチンは即座にスキップし、重複走査を完全に防ぐ。
さらに `empty_subrs` を全ソースグリフ分まとめて作る（または非選択グリフを含む全件の事前リスト確保を行う）のではなく、未準備サブセット（`subset_unprepared`）時は保持対象グリフだけを対象に解析し、`Prepared` 構築時も使われない領域の中間ベクタを作らない構造にする。

### 3. `plan_fdselect` の `fd_range` キャッシュスキップ

`plan_fdselect`（`L615-L628`、および `cff2.rs:690` からの同一経路）の `new_to_old` 走査中に、最後に `HbFdSelect::fd_range(old)` から得た現在の旧 GID 範囲 `(range_start, range_end, fd)`（または有効範囲の終端 `end`）を保持する。
次の `(new, old)` が `range_start <= old && old < range_end` を満たす間は `HbFdSelect::fd_range` の二分探索を呼び出さずにキャッシュ済みの `fd` をそのまま使い、範囲を外れたときだけ `fd_range(old)` を再検索する。
`retain_gids` 時の空き GID（`0` 埋めや直前 FD 延長などの既存規則）および形式 0 / 形式 3 の選択条件は一切変えず、まったく同じ `FdSelectPlan` とエンコード結果を出力する。

### 4. `Subrs::encode` の事前総バイト計算と容量予約

`Subrs::encode`（`L1022-L1038`）では、保持対象プログラムのヘッダ、インデックス、およびエンコード後バイト長合計（または 1 パス目の正確なバイトサイズ合計とオフセット表長）を計算して `Vec::with_capacity` で一括確保してからエンコードバイトを書き込む。
`ProgramIndex::data` およびオフセット配列での成長 `realloc` を 0〜1 回に抑える。

## 実装しないこと

- CFF CharString デコーダ命令セットやヒンティングドロップ規則（`drop_hints`）、サブルーチン展開と再サブルーチン化の有無とインデックス付番順序自体の変更。
- `sofel-subset` の `#![no_std]` および `#![forbid(unsafe_code)]` の制約変更。
- `sofel-read::cff::check::char_strings` の検証専用高速化（[ADR 0252](0252-fast-validation-charstring-check-and-selective-layout-accel.md) で扱う）。

## 不変条件

- I1: CFF および CFF2 のあらゆるサブセット化（`retain_gids` の有無、`drop_hints` の有無、`desubroutinize` の有無、事前準備済みおよび未準備）で出力フォントバイト列が変更前とビット単位で一致する（少なくとも全テストおよび `harfbuzz_subset_hb` の基準比較をすべて満たす）。
- I2: `Parsed::compact()` のインプレース圧縮後の要素列と長さが、変更前の第 2 `Vec` 構築版と全項目と順序で完全に一致し、圧縮時の追加ヒープ確保が 0 回である。
- I3: 非再帰の `collect_subr_refs` 閉包計算が、相互循環、深いネスト、多数の分岐共有、および無効サブルーチン番号を含む入力でもパニックや無限ループを起こさず、到達可能サブルーチン集合と `drop_hints` 時の残存判定が元と完全一致する。
- I4: `plan_fdselect` がキャッシュした `(range_start, range_end, fd)` は、`new_to_old` の要素順序（昇順、および稀に非連続や単調性が異なる仮想入力）に関わらず、`old` ごとに `HbFdSelect::fd_range(old)` を都度呼んだときと完全に同じ `(fd, range_end)` 判定結果を返す。
- I5: `Subrs::encode` が一括確保したバイト列と INDEX オフセットおよび `offSize` が元の逐次追記版とバイト一致し、`ProgramIndex::data` の再確保（`realloc`）を行わない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空、1 要素、連続削除、全保持、交互削除の `Parsed` に `compact()` を適用 | 第 2 `Vec` を確保せず（ヒープ確保 0 回）、結果のスライスが元と完全一致する | I2 |
| 最大深さ（10 段）や菱形共有、自己参照、存在しないサブルーチン番号を含む CFF | 訪問済みマークにより重複走査および無限ループせず、元の閉包集合と完全一致する | I1, I3 |
| 単一 FD フォント、隣接範囲が細かく切り替わる多数 FD フォント、`retain_gids` で隙間が多い集合 | 範囲キャッシュ有無で出力 `FdSelect` バイト列が完全一致する | I1, I4 |
| `Subrs::encode` に空プログラム、複数サイズ混在（offSize 境界含む）を入力 | 再確保なしで元の INDEX エンコードとバイト完全一致する | I5 |
| `SourceHanSans` 10 文字および 1,918 グリフ、準備済みと未準備の双方 | HarfBuzz サブセット結果との整合を保ち、`prepare_new` 確保量と実行時間が大幅に減る | I1, I2, I3, I4, I5 |

## 受けいれ条件

- A1: `cargo test -p sofel-subset` と `cargo test -p sofel-conformance`（特に `harfbuzz_subset_hb`、`cff`、`cff2`、`prepared`）が全件通過すること。
- A2: 計数アロケータテストで `Parsed::compact` がヒープ確保 0 回、`Subrs::encode` の `ProgramIndex::data` で `realloc` が 0 回であることを確認すること。
- A3: `scripts/bench-compare.sh --filter SourceHanSans-Regular_subset --filter SourceSansPro-Regular` で `preprocess`、`subset (retained/chars)`、`subset prepared` の実行時間およびメモリ確保量が大幅に改善し退行がないこと。
- A4: `scripts/check-deps.sh` が通ること。

## テスト設計

- `adr0249_i2_parsed_compact_in_place_matches_and_zero_alloc`: 空、末尾のみ残る、先頭のみ残る、交互、全削除など境界の `Parsed` を作り、計数アロケータ下で `compact()` が 0 確保かつ元の結果と一致することを検証する（`crates/sofel-subset/src/tables/cff/cs.rs` 内ユニットテスト）。
- `adr0249_i3_iterative_subr_closure_handles_diamond_and_cycles`: 菱形共有サブルーチン、`drop_hints = true/false`、循環呼び出し、範囲外呼び出しを含む合成 CFF で閉包結果の一致と停止性を検証する（`crates/sofel-subset/tests/cff.rs`）。
- `adr0249_i4_fdselect_range_cache_matches_per_glyph_lookup`: 連続 FD、隙間あり `retain_gids`、1 グリフごとに FD が切り替わる境界（形式0と形式3遷移境界）で、範囲キャッシュ付き `plan_fdselect` が元の実装と完全一致することを検証する（`crates/sofel-subset/tests/cff.rs`）。
- `adr0249_i5_subrs_encode_reserves_exact_capacity_without_realloc`: 小規模、大規模および `offSize` 遷移境界（255 B / 65,535 B 付近）で、出力 INDEX バイト列の一致と生成中の `realloc` 回数削減を検証する（`crates/sofel-subset/tests/cff.rs`）。

## トレードオフ

`Parsed::compact()` をインプレース化すると、`values` ベクタの末尾に一時的な過剰容量（削除されたノーオペやヒント用トークン分）が残ったまま保持される場合がある。
ただし `Prepared` 全体で 167 MB の段階的成長確保と 60.8 MB の第 2 ベクタ確保を同時に消し、最後に大幅に余る場合のみ `shrink_to_fit` ではなく必要最小限の整理に留められるため、アロケータ負荷とピークメモリは大幅に改善する。
また `Subrs::encode` の正確なサイズ計算（事前パス）は各プログラムの長さを一度走査する手間を増やすが、現在 `ProgramIndex::data` だけで全実行確保の `26.88%` と複数回のメモリコピーと再確保を起こしているコストよりはるかに軽い。

## 参考文献

- [docs/research/2026-12-17-allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md)
- [crates/sofel-subset/src/tables/cff/mod.rs](../../crates/sofel-subset/src/tables/cff/mod.rs)
- [crates/sofel-subset/src/tables/cff/cs.rs](../../crates/sofel-subset/src/tables/cff/cs.rs)
- [crates/sofel-read/src/cff/hb.rs](../../crates/sofel-read/src/cff/hb.rs)
- [crates/sofel-subset/src/plan.rs](../../crates/sofel-subset/src/plan.rs)
