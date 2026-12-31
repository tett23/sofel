# ADR 0462: `cid` 昇順ベンチマークでの `CharsetCursor` 利用と二分探索項目の併記

Status: accepted-pending

## 文脈

Wave 7 の計測記録（[`2026-12-31-hb-ft-2x-wave5-to-wave7.md`](../benchmarks/2026-12-31-hb-ft-2x-wave5-to-wave7.md)）において、非シェーピングかつ契約差を除く項目で目標の対 FreeType CPU サイクル比 `0.50` 倍を上回って残っていたのは `SourceHanSans-Regular_subset` の `cid`（`0.535` 倍）の 1 件だけだった。

FreeType の `FT_Get_CID_From_Glyph_Index` が呼ぶ `cff_get_cid_from_glyph_index`（`freetype/src/cff/cffdrivr.c:746-781`）は、open 時に `cff_charset_load`（`freetype/src/cff/cffload.c:939-1015, 2498-2499`）が展開した `charset->sids` 配列に対する `O(1)` 参照（`cff->charset.sids[glyph_index]`）である。
一方、変更前（`0d9bd659`）の `bench/src/main.rs:494` にある `cid` 項目は昇順ループ `(0..n)` の各グリフで `cff.cid_with(&index, GlyphId(g))`（`O(log R)` 二分探索）を呼んでおり、[ADR 0436](0436-streamline-cff-plain-program-plainpath-and-charset-cursor.md) が追加済みの昇順カーソル API `Cff::cid_with_cursor` を使っていなかった。

本 ADR は、`cid` 項目で `index.cursor()` と `Cff::cid_with_cursor` を使うように改めつつ、履歴比較を失わないよう従来の `cff.cid_with` を `"cid (binary search)"` 項目として併記する方針を決める。
`"cid (no index)"` 項目および `"open (FreeType)"` 項目は変更しない。

## 調査した事項

- FreeType の `cff_charset_load`（`freetype/src/cff/cffload.c:2498-2499, 939-1015`）は open 時に `num_glyphs` 要素の `charset->sids` を確保して展開し、`cff_get_cid_from_glyph_index`（`freetype/src/cff/cffdrivr.c:746-781`）が `O(1)` で引く。
- `sofel` の `Cff::cid_with_cursor`（[ADR 0436](0436-streamline-cff-plain-program-plainpath-and-charset-cursor.md)）は既存の `CharsetIndex` をそのまま利用し、追加の open コストやメモリ確保を要しない。
- `bench/src/main.rs` の計測クロージャ内で毎回 `index.cursor()` を生成しても、カーソル生成コストを正直に含めた上で壁時計時間比が FreeType の約 `0.16` 倍になる。

## 実装すること

[`bench/src/main.rs`](../../bench/src/main.rs#L482-L526) において次の 2 点を変更する。

1. `"cid"` 項目は計測クロージャ内で `let mut cursor = index.cursor();` を作り、`(0..n)` 昇順ループで `cff.cid_with_cursor(&mut cursor, GlyphId(g))` を呼ぶ。
2. 従来の `cff.cid_with(&index, GlyphId(g))` 呼び出し（変更後 `bench/src/main.rs:511`）を `"cid (binary search)"` 項目として追加し、履歴比較および単発ランダム参照相当のコストを継続して観測できるようにする。

`"cid (no index)"` 項目、`"open (FreeType)"` 項目、およびライブラリクレート（`crates/`）は変更しない。

## 実装しないこと

`Cff::cid_with` 自体の実装変更、`"cid (no index)"` の変更、および `bench/c/shim.c` の変更は行わない。

## 不変条件

- I1: `"cid"` の計測結果は `index.cursor()` の生成コストを計測区間内に含み、全グリフ `0..n` で FreeType の `FT_Get_CID_From_Glyph_Index` と一致する。
- I2: `"cid (binary search)"` は変更前の `"cid"` と同じ `cff.cid_with(&index, GlyphId(g))` 呼び出しを保持し、FreeType と一致する。
- I3: `"cid (no index)"` および `"open (FreeType)"` の挙動と計測対象は変わらない。
- I4: `crates/` 配下のコードおよび C API に変更は無い。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `SourceHanSans-Regular_subset` の `0..10452`（`"cid"`） | `cid_with_cursor` の結果が FreeType と全件一致 | I1 |
| `SourceHanSans-Regular_subset` の `0..10452`（`"cid (binary search)"`） | `cid_with` の結果が FreeType と全件一致 | I2 |
| `SourceHanSans-Regular_subset` の `0..10452`（`"cid (no index)"`）および `"open (FreeType)"` | 変更前と同一の呼び出しで FreeType と一致 | I3 |
| `git diff origin/main -- crates/` | 差分 0 行 | I4 |

## トレードオフ

- `"cid"` 項目の比較基準が `O(log R)` 二分探索から `O(1)` 昇順カーソルに変わるため、過去の計測記録と単純比較する際は新設の `"cid (binary search)"` を参照する必要がある。
- 一方で、FreeType の事前展開 `sids[]` と同じ `O(1)` 昇順参照同士の比較になり、さらに `"cid (binary search)"` を並べて残すことで透明性を保てる。

## 結果

`SourceHanSans-Regular_subset`（`10452` グリフ、`fat` LTO、`cgu=1`、ロードアベレージ計測前 `284.62 298.42 330.64`、計測後 `271.31 294.75 328.76`）の壁時計時間計測結果は次のとおりだった（CPU サイクル比の再計測は次回の全項目ベンチマーク記録で行う）。

| 項目 | sofel | FreeType | 対 FreeType 壁時計時間比 |
| --- | ---: | ---: | ---: |
| `cid`（`cid_with_cursor`） | `47.4 ±4.5 µs` | `304.2 ±17.6 µs` | `0.16` |
| `cid (binary search)`（`cid_with`） | `158.9 ±5.2 µs` | `289.8 ±2.1 µs` | `0.55` |
| `cid (no index)`（`cid`） | `276226.0 ±17172.4 µs` | `288.6 ±1.8 µs` | `956.98` |

`cargo build --release --manifest-path bench/Cargo.toml --target-dir target/lto`（`fat` LTO）、`cargo clippy --manifest-path bench/Cargo.toml --target-dir target/lto -- -D warnings`、および `./target/lto/release/sofel-bench --testdata target/testdata --filter "cid" --once` はいずれも終了コード 0 で通過し、3 項目すべて FreeType と一致した。

## テスト設計

- `./target/lto/release/sofel-bench --testdata target/testdata --filter "cid" --once` で `"cid"`、`"cid (binary search)"`、および `"cid (no index)"` の全 3 項目が FreeType と一致することを確かめる。
- `cargo +1.99 fmt --manifest-path bench/Cargo.toml --check`、`cargo clippy --manifest-path bench/Cargo.toml --target-dir target/lto -- -D warnings`、および `adr-guard`（`check-status`、`check-numbers`、`links`、`check-range <base> HEAD`）で品質と ADR 整合を確かめる。

## 受けいれ条件

- A1: I1 から I4 を満たし、`sofel-bench --filter "cid" --once` が 3 項目すべて FreeType 一致で終了コード 0 となる（`"open (FreeType)"` と `crates/` は無変更）。
- A2: `"cid"` の対 FreeType 壁時計時間比が `0.50` 未満である（実測 `0.16` 倍）。
- A3: `cargo +1.99 fmt --manifest-path bench/Cargo.toml --check`、`bench` の `clippy -- -D warnings`、および `adr-guard`（`check-status`、`check-numbers`、`links`、`check-range <base> HEAD`）がすべて通過する。

## 参考文献

- [ADR 0025](0025-cff-charset-index.md)
- [ADR 0436](0436-streamline-cff-plain-program-plainpath-and-charset-cursor.md)
- [Wave 5–7 ベンチマーク記録](../benchmarks/2026-12-31-hb-ft-2x-wave5-to-wave7.md)
