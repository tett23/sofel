# ADR 0457: 分岐なし 2-way `PairCache` 探索と `clean == len` 時の `advance_to_next_match` 高速化

Status: accepted-pending

## 文脈

[ADR 0456](0456-neighbor-window-and-format3-chain-indexing.md) を取り込んだ `2f68275a` の時点で、macOS `xctrace` Time Profiler により `SourceSerifVariable-Roman`（`react-dom.txt`）は対 HarfBuzz（以下 HB）命令数比が `0.391` 倍であるにもかかわらずサイクル比が `0.499` 倍にとどまり、命令あたりサイクル数（IPC）の差が支配的であることが分かっていた。
同プロファイルでは `apply_forward::<false>` が全体の `33.8%` を占め、その内訳は `apply_pairs` および `apply_known_pairs` が `19.9%`、`advance_to_next_match` が `11.9%` だった。

本 ADR は、`sofel-shape` の `#![no_std]`（`extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、再利用バッファのゼロ確保契約（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)、およびフォント識別を行う [ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）、および HB 出力との完全一致を維持したまま、`PairCache` の 2-way 探索分岐、`advance_to_next_match` の反復スライス境界検査、および `glyph_lookups::position` の先頭重複検査を削減して IPC と命令数の双方を改善する方針を決める。

## 調査した事項

以下の `cyc_delta` と `ins_delta` は試行側 ÷ 基準側のサイクル比と命令数比であり、`1.0000` 未満が改善を表す。
また、本節の `PairSlots` は `PairCache::slots`（`Slots<PairResult>`）の作業用略称である。
縮小、直接参照、`PairCache` 回避、`Slots::get` 置換、`advance_to_next_match` 変更除外、および無条件更新の 8 案を検証したが、いずれも命令数またはサイクル数で悪化したため棄却し、最終的に採用構成に絞った。

1. 採用構成（`Slots::probe_slice` + `advance_to_next_match` `clean == len` + `position` `split_first`）: `PairCache` の容量 `SLOTS = 8192` を維持したまま、2-way ペアの探索だけを分岐なしに改め、`clean == len` 時にスライスをループ外へ括り出した。
   `ALL`（43 項目）幾何平均で `cyc_delta` `0.9802`、`ins_delta` `0.9982` を得た。
2. E1a（1-way 直接写像 2048 × 16 B = 32 KiB `PairSlots`、不採用）: `SourceSerifVariable-Roman` `wght=500` の IPC は `3.081` から `3.465`（`cyc_delta` `0.9578`）へ上がったが、1-way 衝突ミスで `react-dom.txt` の `ins_delta` `1.0753`、`Roboto-Regular` `en-words.txt` の `ins_delta` `1.0503`、`ALL` `ins_delta` `1.0046` へ悪化した。
3. E1b（2-way 4096 × 16 B = 64 KiB `PairSlots`、不採用）: 容量ミスと 2-way 分岐で `SourceSerifVariable-Roman`（`cyc_delta` `1.0570`、`ins_delta` `1.0065`）、`Roboto-Regular` `en-words.txt`（`cyc_delta` `1.3678`、`ins_delta` `1.0174`）、および `ALL`（`cyc_delta` `1.0237`、`ins_delta` `1.0021`）が悪化した。
4. E2a（2-way 4096 × 8 B パック `u64`、不採用）: 17 行計測の時点で `SourceSerifVariable-Roman` `react-dom.txt` が `+14.0%` 命令、`Roboto-Regular` `en-thelittleprince.txt` が `+12.9%` 命令となり中止した。
5. E3b（単一 `PairPosFormat2` の `PairCache` 回避、不採用）: 15 行計測の時点で `Amiri-Regular` が `+14M` サイクル（`+1.8M` 命令）、`SourceSerifVariable-Roman` が `+2.5M` 命令となり中止した。
   高ヒット率時は `PairCache` 1 回参照が `Coverage` と 2 回の `ClassValues` 参照より速い。
6. E4a（1-way 直接写像 4096 × 16 B = 64 KiB、不採用）: `SourceSerifVariable-Roman` で IPC `3.069` から `3.465`（`cyc_delta` `0.9162`）だが衝突ミスで `ins_delta` `1.0345`、`Roboto-Regular` `en-words.txt` `ins_delta` `1.0467`、`ALL` `ins_delta` `1.0009` だった。
7. E4b（`Slots::get` 自体の `probe_slice` 化、不採用）: `MarkResult`、`rules`、および `glyph_lookups` まで不要な 2 スロット読込が増えて `Amiri-Regular` `ins_delta` `1.0242`、`NotoNastaliqUrdu-Regular` `1.0165`、`ALL` `cyc_delta` `1.0073`、`ins_delta` `1.0029` へ悪化した。
8. E5a（`advance_to_next_match` 変更の除外、不採用）: `ALL` `cyc_delta` `1.0075`、`ins_delta` `1.0017`（`SourceSerifVariable-Roman` `ins_delta` `1.0063`）となり、`advance_to_next_match` 変更が必須であることを確認した。
9. E5b（`apply_known_pairs` の無条件 `delta` / `shift` / `broke` 更新、不採用）: 非 `broke` ペアへの余剰命令で `SourceSerifVariable-Roman` `ins_delta` `1.0322`、`Roboto-Regular` `en-thelittleprince.txt` `1.0436`、`ALL` `ins_delta` `1.0005` へ悪化した。

## 実装すること

以下の行番号は本 ADR 適用後のソースツリーを指す。

### 1. `Slots::probe_slice` と `PairCache::probe_slice` の追加

[`slots.rs`](../../crates/sofel-shape/src/layout/slots.rs#L44) に `Slots::raw_slots` と、分岐なし 2-way 探索 `Slots::probe_slice`（[`slots.rs`](../../crates/sofel-shape/src/layout/slots.rs#L49)）を追加する。
`probe_slice` は `len < 2` で `None` を返し、`base = h & (len - 1) & !1` から連続する 2 スロット `[(k0, v0), (k1, v1)]` を 1 回のスライス境界検査で取得し、`hit0 | hit1` と条件選択で結果を返す。
既存の `Slots::get` は他用途（`marks`、`rules`、`glyph_lookups`）での退行を防ぐため変更しない。

[`pair_cache.rs`](../../crates/sofel-shape/src/layout/pair_cache.rs#L171) に `PairCache::raw_slots` と `PairCache::probe_slice`（`SLOTS = 8192` 維持）を追加し、`apply_known_pairs`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L8924)）では `pair_slots = lc.pairs.raw_slots()`（`8986` 行目）をループ外へ括り出して `PairCache::probe_slice(pair_slots, k)`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L9024)）を呼ぶ。

### 2. `advance_to_next_match` の `clean == len` 高速経路

`advance_to_next_match`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L8664)）の `8686` 行目で `clean == len` のとき、`col` と `masks`（および `lprops != 0` 時の `cps` と `gps`）のスライス取得をループ外へ括り出す。
`lprops == 0` 専用のループを分離し、`lprops != 0` 側では `IGNORE_FLAGS` のビット判定を先に行ってから `gprops::MARK` と `check_glyph_property_soa_ready` を確認する。
また、`!c.buffer.have_output` のときは `c.buffer.idx = j` として `j < len` を直接返す。

### 3. `glyph_lookups::position` の先頭分離

[`position`](../../crates/sofel-shape/src/layout/glyph_lookups.rs#L356) で `column.split_first()?` を使い、先頭要素の検査後に残りの `rest` に対して `as_chunks::<4>()` を走査して（`i = 1` 開始）、先頭要素の二重検査を省く。

## 実装しないこと

不採用とした E1a、E1b、E2a、E3b、E4a、E4b、E5a、および E5b は実装しない。
`PairCache` の容量縮小や `Slots::get` 自体の置換は行わない。

## 不変条件

- I1: `Slots` が保つ前提（`len == 0` または `2` 以上の 2 冪、かつ同一 2 要素ペア内に重複キーが存在しないこと）のもとで、`Slots::probe_slice` は `Slots::get` と同一の組 `(base, base + 1)`（`base = at & !1`）を検査し、全キーで同一の結果を返す。
- I2: `advance_to_next_match` の `clean == len` 経路は、`col_len >= len`、`masks.len() >= len`、ならびに `lprops != 0` 時の `codepoints.len() >= len` および `glyph_props.len() >= len`（`SoaColumns` の不変条件）が成立する前提のもとで、既存経路と同じ停止位置と戻り値を返す。
- I3: `glyph_lookups::position` は空スライスで `None`、先頭一致で `Some(0)`、それ以降は従来と同じ最小一致添字を返す。
- I4: `sofel-shape` は `#![no_std]`（`extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、および再利用バッファのゼロ確保契約（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)、[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）を維持し、全 43 項目の HB 出力と完全一致する。

## トレードオフ

- `Slots::probe_slice` は 2 スロット（論理サイズ 32 バイト、`Vec` の 8 バイト境界配置では 64 バイトラインを跨ぎうる）を常に読むため、`Slots::get` と異なり先頭スロット一致時にも隣のスロットを参照するが、分岐予測ミスを削減して IPC を大きく改善できる。
- 一部項目では `Roboto-Regular` `en-thelittleprince.txt`（`ins_delta` `1.0063`、`cyc_delta` `0.9770`）や `en-words.txt`（`ins_delta` `1.0037`、`cyc_delta` `0.9933`、HB 側揺らぎにより対 HB 比 `0.5041` → `0.5070`）のように命令数がわずかに増え、`Gulzar-Regular` の `fa-words.txt`（`cyc_delta` `1.1988`、`ins_delta` `0.9977`）と `fa-thelittleprince.txt`（`cyc_delta` `1.0689`、`ins_delta` `0.9993`）や `extra/source-serif`（`cyc_delta` `1.0438`、`ins_delta` `1.0003`）ではサイクル比も揺らぎにより上昇しているが、全幾何平均（`ALL`、`WARM`、`COLD`）はサイクルと命令数の双方で改善している。

## 結果

`2f68275a` 相当（`ca2f2f62`）を基準とした `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`、43 項目）で次の結果を得た。
ロードアベレージは `ctrl` 計測前後 `151.05 119.80 115.94` から `157.50 127.54 119.10`、最終採択計測後 `52.34 48.28 66.30` だった。

- 全 43 項目幾何平均: 対 HB サイクル比 `0.4296` から `0.4278`（`cyc_delta` `0.9802`、`ins_delta` `0.9982`）。
- 温状態 22 項目幾何平均: `0.5649` から `0.5644`（`cyc_delta` `0.9738`、`ins_delta` `0.9985`）。
- 初回（冷状態）21 項目幾何平均: `0.3225` から `0.3201`（`cyc_delta` `0.9868`、`ins_delta` `0.9978`）。
- 全 43 項目で最大の命令数増加は `Roboto-Regular` の `en-thelittleprince.txt`（温状態）の `ins_delta` `1.0063`（`cyc_delta` `0.9770`）だった。

主要項目の結果を下に示す。

| 対象 | 入力 | 基準 → 試行（対 HB 比） | `cyc_delta` | `ins_delta` | IPC（基準 → 試行） |
| --- | --- | --- | ---: | ---: | --- |
| `SourceSerifVariable-Roman` | `shaping react-dom.txt` | `0.4994` → `0.4765` | `0.9076` | `0.9972` | `3.069` → `3.372` |
| `SourceSerifVariable-Roman` | `shaping react-dom.txt wght=500` | `0.4923` → `0.4639` | `0.8726` | `0.9973` | `3.081` → `3.521` |
| `Amiri-Regular` | `shaping fa-thelittleprince.txt` | `0.4779` → `0.4572` | `0.9078` | `0.9906` | `3.665` → `3.999` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-thelittleprince.txt` | `0.8335` → `0.7328` | `0.8876` | `0.9962` | `3.300` → `3.704` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-words.txt` | `0.7004` → `0.6839` | `0.9180` | `0.9982` | `3.318` → `3.608` |
| `NotoSansDuployan-Regular` | `shaping duployan.txt` | `0.2535` → `0.2439` | `0.9307` | `0.9983` | `4.587` → `4.920` |
| `Mplus1p-Regular` | `shaping ja-runs.txt` | `0.6964` → `0.5398` | `0.8416` | `0.9950` | `4.337` → `5.127` |
| `Roboto-Regular` | `shaping en-words.txt` | `0.5041` → `0.5070` | `0.9933` | `1.0037` | `4.653` → `4.701` |

検証コマンドでは、`cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-read -p sofel-shape --all-targets -- -D warnings`、`cargo +1.99 test -p sofel-read -p sofel-shape`（全テストスイート通過、失敗 0、無視 0）、`sofel-bench --testdata target/testdata --once --filter "shaping"`（全 43 項目 HB 一致、終了コード 0）、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`（`2428` 関数）、および `adr-guard`（`check-status`、`check-numbers`、`links`）が通過した。

## テスト設計

- [`slots.rs`](../../crates/sofel-shape/src/layout/slots.rs#L123) の単体テスト `adr0408_i4_slots_grow_and_keep_only_what_was_put`（追加検証は `137` 行目）で、`Slots::probe_slice` が衝突する `4999` と `twin` の双方で `Slots::get` と一致することを確かめる。
- `sofel-read` および `sofel-shape` の既存テスト全スイートおよび `sofel-bench --once --filter "shaping"`（全 43 項目 HB 一致）で I1 から I4 の退行が無いことを確かめる。
- `sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、および `RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` で依存、テスト名、skip 0 件、および C API 整合を確かめる。

## 受けいれ条件

- I1 から I4 を満たし、`sofel-read` と `sofel-shape` の全テストが通過する。
- `sofel-bench --once --filter "shaping"` で全 43 項目が HB と一致する。
- `fat` LTO 対計測の幾何平均が全 43 項目、温状態 22 項目、および初回 21 項目のすべてで `cyc_delta < 1.0000` かつ `ins_delta < 1.0000` である。
- `cargo +1.99 fmt --check`、`clippy -- -D warnings`、`check-deps.sh`、`check-test-names.sh`、`count-test-skips.sh`（`0`）、`check-capi.sh`、および `adr-guard`（`check-status`、`check-numbers`、`links`、`check-range`）がすべて通過する。

## 参考文献

- [ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)
- [ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- [ADR 0408](0408-shaping-lookup-tables-and-persistent-nominal-glyph-cache.md)
- [ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)
- [ADR 0456](0456-neighbor-window-and-format3-chain-indexing.md)
