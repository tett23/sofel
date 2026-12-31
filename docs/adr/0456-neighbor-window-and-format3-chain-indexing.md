# ADR 0456: 共有近傍ウィンドウと `ChainedSequenceContext::Coverages`（Format 3）索引化

Status: accepted-pending

## 文脈

[ADR 0455](0455-fast-sanitize-assess-and-cold-range-bounds.md) を取り込んだ `7d3de21f` 基準の `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`）において、`NotoSansDuployan-Regular` は温状態で対 HarfBuzz（以下 HB）サイクル比 `0.6362`（`18,573,310,600` 命令）、初回（冷状態）で `1.0513`（`103,870,604` 命令）だった。
macOS `xctrace` Time Profiler による実測プロファイルでは、`NotoSansDuployan-Regular` 温状態の CPU 時間が次の箇所に集中していた。

- `match_backtrack`: `24.0%`
- `step_back_kept`: `11.3%`
- `apply_lazy_subtables`: `11.0%`
- `SkipLinks::back`: `8.7%`
- `SkipLinks::slot`: `3.4%`

原因は、`GSUB` に含まれる 4,388 個の `type=6 fmt=3`（`ChainedSequenceContext::Coverages`）が `rules.rs` で `None` を返して呼び出し元で `UnitKind::WholeContext` 経由の `apply_lazy_subtables` に落ち、同じ `(idx, lookup_props)` で各部分表を先頭から `match_input`、`match_lookahead`、`match_backtrack`、および `SkipLinks::back` でやり直していることにある。
本 ADR は、`sofel-shape` の `#![no_std]`（`extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、再利用バッファのゼロ確保契約（[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）、および HB 出力との完全一致を維持したまま、共有近傍ウィンドウキャッシュと Format 3 の `Rules` 索引化でこれらの重複走査を取り除く方針を決める。

## 調査した事項

以下の行番号は `7d3de21f` を指す。
また、本節の `cyc_delta` と `ins_delta` は試行側 ÷ 基準側のサイクル比と命令数比であり、`1.0000` 未満が改善を表す。

1. Component 1（共有近傍ウィンドウ + `SkipLinks::slot` 分離、採用）: `apply_lazy_subtables`、`apply_units`、および冷経路で同一位置 `(idx, lookup_props)` の候補群を順に試す際、バッファが無変更であればスキップ後の前後グリフ列と `SkipLinks` のスロット番号はすべて共通である。
   単独計測で `ALL`（43 項目）`ins_delta` `0.9735`、`NotoSansDuployan-Regular` 温状態 `ins_delta` `0.6599`、同初回 `ins_delta` `0.7326` を得た。
2. Component 2（Format 3 索引化 + 単一グリフアンカー + `MatchPositions` 遅延、採用）: `rules.rs`（`7d3de21f:474`）が `ChainedSequenceContext::Coverages` で `None` を返し、呼び出し元の `rules.rs:231-233` および `whole()`（`384-389` 行目）が `UnitKind::WholeContext` へ落としていた。
   また `chain_context_apply_lookup` が一致前でも 64 ビット環境で 512 バイトの `MatchPositions::new()`（`[usize; 64]`）を初期化していた。
   単独計測で `ALL`（43 項目）`ins_delta` `0.9924`、`NotoSansDuployan-Regular` 温状態 `ins_delta` `0.8670` を得た。
   Component 1 と併用したときは相乗効果により `NotoSansDuployan-Regular` 温状態が `ins_delta` `0.3654`（最終 43 項目連続計測）まで低下した。
3. 不採用案（`#[inline(never)]` 分離）: `apply_chain_coverages_unit`、`apply_units_win`、および `apply_lazy_subtables_local_win` を `#[inline(never)]` で分離する案は、別回の切り分け計測において採用構成（`ALL` `0.9584`、`Duployan` 温 `0.3655`、初回 `0.6984`）から `NotoSansDuployan-Regular` 温状態が `0.3852`（`+5.4%` 命令）、初回が `0.7180`（`+2.8%` 命令）、`ALL`（43 項目）が `0.9588` へ悪化した。
4. 不採用案（`NeighborWindow` 発動閾値引き上げ）: 現行の `> 1` から `> 2` へ引き上げて `SkipLinks::slot` を `#[inline]` 化する案は、同じ切り分け計測で `NotoSansDuployan-Regular` 温状態 `0.3859`、初回 `0.7186`、`ALL`（43 項目）`0.9592` となり採用構成（`0.9584`）より劣った。

## 実装すること

### 1. `SkipLinks::slot` の高速経路分離と `NeighborWindow`

[`skip_links.rs`](../../crates/sofel-shape/src/layout/skip_links.rs#L311) で `slot` を `#[inline(always)]` とし、直前の `last_props` に一致する高速経路を展開して不一致時を `#[cold] #[inline(never)] fn slot_slow`（[`skip_links.rs`](../../crates/sofel-shape/src/layout/skip_links.rs#L282)）へ分離する。

[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L5258) にスタック上の `NeighborWindow`（`NEIGHBOR_CAP = 12`、`back` および `fore` 配列を遅延取得）を追加し、`match_backtrack_win`、`match_input_win`、`match_lookahead_win`、`context_apply_lookup_win`、および `chain_context_apply_lookup_win`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L6853)）を設ける。
適用は、同一 `(idx, lookup_props)` に対して複数候補を走査する次の経路に限定する。

- `apply_units`: `list.contextual && list.len > 1` かつ残り候補がある場合（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L2413)）。
- `apply_lazy_subtables_with_win`: `only.is_none()` かつ `multi_sub`（`> 1`）の場合（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L3275)）。
- `apply_forward_cold_gsub`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L9976)）および `apply_forward_cold_gpos`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L10118)）: `inline_len > 1` の場合。
- [`gsub.rs`](../../crates/sofel-shape/src/layout/gsub.rs#L31) と [`gpos.rs`](../../crates/sofel-shape/src/layout/gpos.rs#L573) の `apply_covered_win` および `apply_cold_win`。

`NEIGHBOR_CAP`（`12`）要素まではウィンドウで返し、0 始まり添字 `>= 12` に入る部分のみ `step_*_win_entry` から従来の `step_*_kept` と `SkipLinks` 経路へ部分フォールバックする。
`match_input_win` および両アンカー検査は `first_lig_id == 0` を条件とし、`apply_lazy_subtables_with_win` のアンカー事前棄却は `!TRACK_UNSAFE` 時にのみ有効にする。

### 2. Format 3 の `Rules` 索引化、単一グリフアンカー、および `MatchPositions` 遅延

[`buffer.rs`](../../crates/sofel-shape/src/buffer.rs#L1316) に `LazyCoverageEntry::Single(u32)` および `single_coverage_glyph`（`1326` 行目）を追加し、`coverage_weight` と `push_context_subtable`（[`buffer.rs`](../../crates/sofel-shape/src/buffer.rs#L1999)）で最小重みアンカーを選択する。
[`context_index.rs`](../../crates/sofel-shape/src/layout/context_index.rs#L47) の `ContextSubtable::Chained` に `anchor_part` と `anchor_idx`（`52-53` 行目）を追加し、[`pair_index.rs`](../../crates/sofel-shape/src/layout/pair_index.rs#L126) に `CoverageBits::word_len` を追加する。

[`rules.rs`](../../crates/sofel-shape/src/layout/rules.rs#L56) に `UnitKind::ChainCoverages` を追加し、`ChainedSequenceContext::Coverages` を `Rules` に直接収録する。
[`apply_chain_coverages_unit`](../../crates/sofel-shape/src/layout/apply.rs#L2544) では `NeighborWindow::check_chain_prefilter`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L5469)）と `NeighborWindow::check_chain_id_anchor`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L5544)）で入力長と単一グリフアンカーを先に検査して非一致部分表を早期に弾く（添字 `>= 12` では早期棄却を行わず `true` を返す）。
また、`chain_context_apply_lookup_win` では `input <= 1` の場合に `MatchPositions::new()`（`[usize; 64]`、64 ビット環境で 512 バイト）の初期化を一致確認後まで遅延させる。

## 実装しないこと

不採用とした `#[inline(never)]` 分離および `NeighborWindow` 発動閾値の引き上げは実装しない。
`PairPos` キャッシュ構造の見直しおよび短尺行での `collect_present` 迂回は本 ADR の対象外とする。

## 不変条件

- I1: `NeighborWindow` は `(idx, lookup_props)` 単位に局所生成し、バッファを変更する適用は `true` 返却や `break` で抜けてウィンドウを破棄する（`apply_one_unit` や `apply_lazy_other_*` がバッファ変更後に `false` を返さないことを前提とする）。
  これにより、バッファ未変更中は `step_back_kept` および `step_fore_kept` の結果と一致する。
- I2: 0 始まり添字 `0..NEIGHBOR_CAP`（`0..12`）はウィンドウから取得し、添字 `12` 以降のみ `step_*_win_entry` 経由で従来経路へフォールバックする。
  また両アンカー検査も添字 `>= 12` では早期棄却をスキップするため、任意長の入力およびルールに対して欠落や不一致を起こさない。
- I3: `check_chain_prefilter` と `check_chain_id_anchor` は、`!TRACK_UNSAFE` 下で `back_has_skip`、`fore_in_has_skip`、および `fore_ctx_has_skip` が `false` の間に長さ不足または単一グリフ不一致が確定する場合にのみ早期棄却し、一致する可能性のある部分表を棄却しない。
- I4: `sofel-shape` は `#![no_std]`（`extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、および再利用バッファのゼロ確保契約（[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）を維持し、全 43 項目の HB 出力と完全一致する。

## トレードオフ

- `NeighborWindow` と `Rules` の `ChainCoverages` 分岐が増えるため、`extra/amstelvar`（`ins_delta` `1.0115`）、`NotoSansDevanagari-Regular`（`1.0111`）、および `extra/devanagari`（`1.0101`）など小規模ルールや短い温状態項目では約 `1%` の定数増が生じる。
- 一方で、`NotoSansDuployan-Regular` 温状態で約 `118` 億命令（`-63.46%`）、同初回で `-30.11%`、`Gulzar-Regular` 温状態の `fa-thelittleprince.txt` で `-27.86%`、および `fa-words.txt` で `-15.51%` の大幅な削減を達成し、`ALL`、`WARM`、および `COLD` の全幾何平均を改善している。

## 結果

`7d3de21f` を基準とした最終 43 項目連続の `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`、ロードアベレージ `ctrl` 前 `68.25`、`ctrl` 後 / `trial` 前 `63.91`、`trial` 後 `65.75`）で次の結果を得た。

- 全 43 項目幾何平均: 対 HB サイクル比 `0.4475` から `0.4346`（`cyc_delta` `0.9611`、`ins_delta` `0.9586`）。
- 温状態 22 項目幾何平均: `0.6191` から `0.5858`（`cyc_delta` `0.9428`、`ins_delta` `0.9354`）。
- 初回（冷状態）21 項目幾何平均: `0.3184` から `0.3178`（`cyc_delta` `0.9806`、`ins_delta` `0.9835`）。
- 全 43 項目で最大の命令数増加は `extra/amstelvar` 温状態の `ins_delta` `1.0115` だった。

主要項目の結果を下に示す。

| 対象 | 入力 | 基準 → 試行（対 HB 比） | `cyc_delta` | `ins_delta` |
| --- | --- | --- | ---: | ---: |
| `NotoSansDuployan-Regular` | `shaping duployan.txt` | `0.6362` → `0.2498` | `0.3984` | `0.3654` |
| `NotoSansDuployan-Regular` | `first shaping duployan.txt` | `1.0513` → `0.7625` | `0.7190` | `0.6989` |
| `Gulzar-Regular` | `shaping fa-thelittleprince.txt` | `0.5518` → `0.4005` | `0.7248` | `0.7214` |
| `Gulzar-Regular` | `shaping fa-words.txt` | `0.4825` → `0.4154` | `0.8470` | `0.8449` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-thelittleprince.txt` | `0.7976` → `0.7388` | `0.9230` | `0.9868` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-words.txt` | `0.7987` → `0.8249` | `1.0618` | `0.9964` |
| `NotoSansDevanagari-Regular` | `shaping hi-words.txt` | `0.7884` → `0.7769` | `1.1103` | `1.0111` |
| `extra/arabic` | `shaping role-default-und` | `1.0167` → `1.0254` | `1.0016` | `1.0056` |
| `extra/devanagari` | `shaping role-default-und` | `0.9861` → `1.0211` | `1.0135` | `1.0101` |
| `extra/amstelvar` | `shaping role-default-und` | `0.8448` → `0.8712` | `1.0207` | `1.0115` |

`NotoSansDuployan-Regular` 温状態の命令数は `18,573,310,600` から `6,786,755,344` へ、初回は `103,870,604` から `72,594,598` へ減少した。

検証コマンドでは、`cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-read -p sofel-shape --all-targets -- -D warnings`、`cargo +1.99 test -p sofel-read -p sofel-shape`（全スイート通過、失敗 0、無視 0）、`sofel-bench --testdata target/testdata --once --filter "shaping"`（全 43 項目 HB 一致、終了コード 0）、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`（`2428` 関数）、および `adr-guard`（`check-status`、`check-numbers`、`links`）が通過した。

## テスト設計

- `sofel-read` および `sofel-shape` の既存テスト全スイートおよび `sofel-bench --once --filter "shaping"`（全 43 項目 HB 一致）で I1 から I4 の退行が無いことを確かめる。
- `sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、および `RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` で依存、テスト名、skip 0 件、および C API 整合を確かめる。

## 受けいれ条件

- I1 から I4 を満たし、`sofel-read` と `sofel-shape` の全テストが通過する。
- `sofel-bench --once --filter "shaping"` で全 43 項目が HB と一致する。
- `fat` LTO 対計測の命令数幾何平均（`ins_delta`）が全 43 項目、温状態 22 項目、および初回 21 項目のすべてで `1.0000` 未満である。
- `cargo +1.99 fmt --check`、`clippy -- -D warnings`、`check-deps.sh`、`check-test-names.sh`、`count-test-skips.sh`（`0`）、`check-capi.sh`、および `adr-guard`（`check-status`、`check-numbers`、`links`、`check-range`）がすべて通過する。

## 参考文献

- [ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)
- [ADR 0455](0455-fast-sanitize-assess-and-cold-range-bounds.md)
