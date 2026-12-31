# ADR 0455: `sanitize::assess` のチャンク高速化、`TableMemo` 廃止、および `ColdBufferUnique` 範囲境界による冷経路削減

Status: accepted-pending

## 文脈

[ADR 0454](0454-streamline-cold-planning-map-compile-and-lazy-entry.md) を取り込んだ `2ceed596` の時点でも、初回シェーピング（`first shaping`）の 12 項目が対 HarfBuzz（以下 HB）サイクル比 `0.50` 倍を超えている。
`2ceed596` 相当の `fat` LTO バイナリに対する macOS `xctrace` Time Profiler 計測では、初回シェーピングの大部分が次の 2 箇所に集中していることが分かった。

- `Amiri-Regular`（`fa-thelittleprince.txt`）: `sanitize::assess` が `29.4%`、`ColdGlyphs::hit_mask` が `17.5%`。
- `extra/balinese`（`role-default-und`）: `sanitize::assess` が `40.6%`、`ColdGlyphs::hit_mask` が `16.1%`。

本 ADR は、[ADR 0059](0059-layout-sanitizer-diagnostics.md) I1（`GSUB`、`GPOS`、および `GDEF` の採否および `Budget` 枯渇挙動を HB 15.1.0 と完全一致させる制約）、`sofel-read` の `#![no_std]` およびゼロ確保制約、`sofel-shape` の `#![no_std]`（`extern crate alloc` 範囲）、ならびに `#![forbid(unsafe_code)]` を維持したまま、`sanitize::assess` と `ColdBufferUnique::hit_mask` の構造的コストを大きく削減する方針を決める。
あわせて、本 ADR は `TableMemo` の廃止により、[ADR 0438](0438-deduplicate-cold-shaping-and-sanitize-lookups.md) の `TableMemo` 導入部分を置き換える（[ADR 0438](0438-deduplicate-cold-shaping-and-sanitize-lookups.md) の短尺冷経路と再利用契約は維持する）。

## 調査した事項

以下の行番号は `2ceed596` を指す。
また、本節の `cyc_delta` と `ins_delta` は試行側 ÷ 基準側のサイクル比と命令数比であり、`1.0000` 未満が改善を表す。

1. `ColdBufferUnique::hit_mask` の範囲検査（採用、H2）: `ColdBufferUnique::hit_mask`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L8211)）は、バッファ内のユニークグリフ群それぞれに対して `Coverage` の二分探索を行っており、グリフ範囲 `[min_cp, max_cp]` と部分表の `[cov_min, cov_max]` による `O(1)` 棄却が無かった。
   単独計測（H2）で `COLD` `ins_delta` `0.9935`、`cyc_delta` `0.9834`（`Amiri-Regular` `0.9451`、`extra/balinese` `0.9696`）を得た。
2. `ColdBufferUnique` の昇順整列と 2 ポインタ走査（不採用、H1）: 単独計測で `COLD` `ins_delta` `0.9954`（`Amiri-Regular` `0.9331`）だったが、`ensure` 時の二分探索と要素シフト費により `extra/balinese`（`1.0026`）および `NotoSansDevanagari-Regular`（`1.0059`）が悪化し、H2 に劣った。
3. `hit_mask` の `(lo_bound, hi_bound)` 分岐置換（不採用、H3）: 後述の統合変更（`S3`）と H2 の併用に対し、`COLD` `ins_delta` `1.0010`（`extra/balinese` `1.0059`、`extra/khmer` `1.0045`）と悪化した。
4. `TableMemo` と `sanitize::assess` の反復検査（採用、段階構成 `S1a`、`S2`、`S3`）: `TableMemo`（[`children.rs`](../../crates/sofel-read/src/layout/sanitize/children.rs#L26)）は 512 スロット（4 KiB）のスタック配列を持ち、初回 `put` 時にゼロ初期化する。
   さらに `coverage`（[`lookups.rs`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L32)）、`class_bytes`（[`lookups.rs`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L119)）、`subtable_body`（[`lookups.rs`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L131)）、および `marks`（[`lookups.rs`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L577)）は要素ごとに `be::u16_at` 読み出し、スライス境界検査、および `Budget::take` を繰り返している。
   これらを段階的に、`S1a`（`TableMemo` 廃止）、`S2`（`S1a` + `children.rs` チャンク化）、および `S3`（`S2` + `lookups.rs` および `gdef.rs` のチャンク化と一括 `budget.take`）として実装し、`S3` 単独計測で `COLD` `ins_delta` `0.8373`、`cyc_delta` `0.8422`、`ALL` `ins_delta` `0.9162` を得た。

## 実装すること

### 1. `ColdBufferUnique` の `[min_cp, max_cp]` 記録と範囲棄却（H2）

[`ColdBufferUnique`](../../crates/sofel-shape/src/layout/apply.rs#L8150) にバッファ内ユニークグリフの最小値 `min_cp` と最大値 `max_cp` を持たせ、`ensure` で更新する。
`hit_mask` では `Coverage` Format 1 と Format 2 について、先頭、中央、および末尾グリフの `first <= mid <= last` による簡易ガードのもと（逆順を検知したテーブルは従来探索へ戻す）、`[cov_min, cov_max]` と `[min_cp, max_cp]` が交差しない部分表、および `[cov_min, cov_max]` 外のグリフを二分探索せずに棄却する。
また、`self.min_cp > u32::from(u16::MAX)` の場合は 16 ビットグリフのみを扱う Format 1 と Format 2 を即座に棄却する。

### 2. `TableMemo` の廃止と `covers` の直前オフセット保持（`S1a`）

[`mod.rs`](../../crates/sofel-read/src/layout/sanitize/mod.rs#L34)、[`children.rs`](../../crates/sofel-read/src/layout/sanitize/children.rs#L17)、および [`lookups.rs`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L52) から `TableMemo`（および `coverage_memo`、`class_bytes_memo`）を削除し、`covers` は直前のオフセット `prev_off` のみで重複スキップを行う。

### 3. `sanitize::assess` のチャンク走査と一括 `Budget::take`（`S2` および `S3`）

`children.rs` では `visit_sets`（`set_w == 2` かつ `rule_w == 2` の経路）、`single_coverage_budget`、および `chain_body`（Format 3）を `first_chunk` と `as_chunks::<2>` に置き換える。
`lookups.rs` では `coverage_cost`、`class_bytes_cost`、および `anchor`（`Anchor::new` を通さず検査）に `first_chunk` を用い、`lookup_bytes`（`!wide`）、`gpos::SINGLE`、`PAIR`、`CURSIVE`、`gsub::SINGLE`、`MULTIPLE`、`ALTERNATE`、`LIGATURE`、および `marks`（`!wide`）を `as_chunks` / `first_chunk` と一括 `budget.take` にまとめる。
v1.2 の狭 `LookupList` が失敗して広 `LookupList` を同じ `budget` で検証する経路（[`mod.rs`](../../crates/sofel-read/src/layout/sanitize/mod.rs#L50)）でも残量が変化しないよう、`gpos::PAIR` Format 1、`gsub::MULTIPLE | ALTERNATE` Format 1、および `gsub::LIGATURE` Format 1 の各早期 `return false` 直前では蓄積済みの `total` を `budget.take(total)` で消費してから戻る。
あわせて `gdef.rs` では `Coverage::new` の直接呼び出しを `lookups::coverage` へ統一する。
拡張サブテーブルの型読み出しは `ext_type_of` に切り出し、[`lookup_bytes`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L672)（719 行目および 724 行目）から呼び出す形へ整理し、[`lookup`](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L761) と分離する。

## 実装しないこと

不採用とした H1（昇順整列 + 2 ポインタ走査）と H3（`(lo_bound, hi_bound)` 分岐置換）は実装しない。
未達テーブルのサニタイズ省略など、[ADR 0059](0059-layout-sanitizer-diagnostics.md) I1 の HB 15.1.0 採否一致を損なう変更は行わない。

## 不変条件

- I1: `sanitize::assess` の採否結果および `Budget` 枯渇時の挙動は、v1.2 の狭 `LookupList` 失敗後の広 `LookupList` 検証経路を含めて変更前と全入力で一致する（[ADR 0059](0059-layout-sanitizer-diagnostics.md) I1）。
- I2: `ColdBufferUnique::hit_mask` の範囲棄却は、OpenType 仕様に従う整列済み `Coverage` Format 1 および Format 2 に対して従来二分探索と一致し、`self.min_cp > u16::MAX` の棄却は全入力で厳密に成立する（`first <= mid <= last` は簡易ガードであり、仕様外の非整列テーブルに対する全件検査ではない）。
- I3: `sofel-read` は `#![no_std]`、ゼロ確保、および `#![forbid(unsafe_code)]` を維持する。
- I4: `sofel-shape` は `#![no_std]`（`extern crate alloc` 範囲）および `#![forbid(unsafe_code)]` を維持し、全 43 項目の HB 出力と完全一致する。

## トレードオフ

- `TableMemo` を廃止するため、非常に多くの `Context` または `ChainContext` が同じ `Coverage` や `ClassDef` を共有する特殊なフォントでは再走査が発生し得る。
  ただし `Budget` による上限保護は維持され、通常フォントでの 4 KiB ゼロ初期化とスロット更新の固定費を大幅に削減できる。
- `as_chunks` と一括 `budget.take` の展開により `sanitize/lookups.rs` のコード量は増えるが、初回シェーピング全体の命令数を 17% 近く削減できる。
- `ColdBufferUnique::hit_mask` は全要素の整列検査を省くため、仕様外で部分的に非整列な `Coverage` が `first <= mid <= last` を偶然満たす場合に限り、従来二分探索と結果が異なり得る。

## 結果

`2ceed596` を基準とした `S3+H2` の `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`、43 項目、ロードアベレージ `228.29 237.59 255.34`）で次の結果を得た。

- 全 43 項目幾何平均: 対 HB サイクル比 `0.4896` から `0.4492`（`cyc_delta` `0.8944`、`ins_delta` `0.9129`）。
- 初回（冷状態）21 項目幾何平均: `0.3813` から `0.3235`（`cyc_delta` `0.8381`、`ins_delta` `0.8313`）。
  冷状態 21 項目のすべてで命令数が減少した。
- 温状態 22 項目幾何平均: `0.6216` から `0.6145`（`cyc_delta` `0.9517`、`ins_delta` `0.9982`）。
- 全 43 項目で最大の命令数増加は `Gulzar-Regular` の `fa-words.txt`（温状態）の `ins_delta` `1.0013` だった。

対象とした初回シェーピング 12 項目の結果を下に示す。

| 対象 | 入力 | 基準 → 試行（対 HB 比） | `cyc_delta` | `ins_delta` |
| --- | --- | --- | ---: | ---: |
| `Amiri-Regular` | `fa-thelittleprince.txt` | `1.2782` → `0.9728` | `0.7106` | `0.8464` |
| `NotoSansDuployan-Regular` | `duployan.txt` | `1.0470` → `1.0303` | `0.9899` | `0.9905` |
| `extra/balinese` | `role-default-und` | `0.9507` → `0.8457` | `0.8914` | `0.8605` |
| `extra/arabic` | `role-default-und` | `0.9226` → `0.6867` | `0.7339` | `0.7117` |
| `extra/source-han` 縦書き | `role-default-und` | `0.9003` → `0.7509` | `0.8172` | `0.8079` |
| `extra/khmer` | `role-default-und` | `0.7530` → `0.6102` | `0.8104` | `0.7803` |
| `extra/hebrew` | `role-default-und` | `0.7068` → `0.6171` | `0.8524` | `0.8285` |
| `Mplus1p-Regular` 縦書き | `ja-runs.txt` | `0.6975` → `0.5116` | `0.7256` | `0.7296` |
| `Gulzar-Regular` | `fa-thelittleprince.txt` | `0.6702` → `0.6426` | `0.9370` | `0.9362` |
| `extra/source-serif` | `role-default-und` | `0.6203` → `0.5652` | `0.8993` | `0.8588` |
| `Roboto-Regular` | `en-thelittleprince.txt` | `0.5810` → `0.5172` | `0.8798` | `0.8675` |
| `extra/myanmar` | `role-default-und` | `0.5365` → `0.4633` | `0.8535` | `0.8195` |

検証コマンドでは、`cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-read -p sofel-shape --all-targets -- -D warnings`、`cargo +1.99 test -p sofel-read -p sofel-shape`、および `sofel-bench --testdata target/testdata --once --filter "shaping"` を確認した（早期 `return false` 直前の `budget.take(total)` 補完後に `sofel-read` のテスト、`clippy`、および `fmt` を再実行）。

## テスト設計

- `sofel-read` および `sofel-shape` の既存テスト（`sanitize` テスト、損傷テーブル、`crates/sofel-read/tests/adr0438_sanitize_memo.rs`、および `crates/sofel-shape/tests/adr0438_cold_dedup.rs` を含む）で I1 から I4 の退行が無いことを確かめる。
- `sofel-bench --once --filter "shaping"` で全 43 項目の HB 出力一致を確かめる。
- `sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、および `RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` で依存、テスト名、skip 0 件、および C API 整合を確かめる。

## 受けいれ条件

- I1 から I4 を満たし、`sofel-read` と `sofel-shape` の全テストが通過する。
- `sofel-bench --once --filter "shaping"` で全 43 項目が HB と一致する。
- `fat` LTO 対計測の命令数幾何平均（`ins_delta`）が全 43 項目と冷状態 21 項目の双方で `1.0000` 未満であり、冷状態 21 項目で悪化が無い。
- `cargo +1.99 fmt --check`、`clippy -- -D warnings`、`check-deps.sh`、`check-test-names.sh`、`count-test-skips.sh`（`0`）、`check-capi.sh`、および `adr-guard`（`check-status`、`check-numbers`、`links`、`check-range`）がすべて通過する。

## 参考文献

- [ADR 0059](0059-layout-sanitizer-diagnostics.md)
- [ADR 0438](0438-deduplicate-cold-shaping-and-sanitize-lookups.md)
- [ADR 0454](0454-streamline-cold-planning-map-compile-and-lazy-entry.md)
