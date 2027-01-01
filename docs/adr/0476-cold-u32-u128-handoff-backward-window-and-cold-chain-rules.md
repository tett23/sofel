# ADR 0476: 冷状態 `u32 -> u128` 引き継ぎ、逆連鎖単一ウィンドウ共有、および冷文脈規則列の事前解決

Status: accepted-pending

## 文脈

[ADR 0475](0475-direct-chain-rule-packed-evaluator-and-lazy-side-scan.md) の導入後も、`sofel-bench` の `shaping` 43 項目のうち対 HarfBuzz（以下 HB）サイクル比が `0.50` を超える項目は `19` 件（温状態 `10` 件、初回整形 `9` 件）残っていた。
そのうち初回整形の代表対象である `NotoSansDuployan-Regular` の `first shaping duployan.txt`（対 HB サイクル比 `0.7303`、`69,990,065` 命令）および `Gulzar-Regular` の `first shaping fa-thelittleprince.txt`（対 HB サイクル比 `0.5875`、`11,520,579` 命令）は、それぞれ初期長 `29` 文字および `12` 文字から始まる冷状態経路を通過していた。

サンプリングプロファイルとコード経路の調査により、この 2 項目には 3 つの固定費が存在することが判明した。
第一に、`NotoSansDuployan-Regular` の `first shaping duployan.txt` は初期長 `29` で [`apply_map_fallback_cold`](../../crates/sofel-shape/src/layout/apply.rs#L13120-L13489) の `<u32, 32>` 経路に入った後、`MultipleSubst` による展開でバッファ長が `33..=128` を経て `> 128`（`WARM_RUN = 128` を超える長さ）へ到達するが、中間の `33..=128` 区間で `<u128, 128>` 冷経路へ引き継がれず、さらに `> 128` へ達した後も `lc.warm` が偽のまま据え置かれていた。
そのため、後続の文脈照合や再帰ルックアップで `ensure_lazy_lookup_accel` や `apply_by_rules` が有効化されず、未加速のまま毎回カバレッジ走査と規則評価を繰り返していた。

第二に、`Gulzar-Regular` の `first shaping fa-thelittleprince.txt`（バッファ長 `12`、`!lc.warm`）では、`GPOS` の連鎖文脈位置決め（lookup type 8、`ChainedSequenceContext::Classes`）が [`chain_rule_set_apply`](../../crates/sofel-shape/src/layout/apply.rs#L9328-L9372) を呼び出す際、`lc.warm` を確認せずに `try_chain_lazy_set` へ入り、`PreparedChainRules::compile_one_lazy` が巨大な `ChainRuleSet` 全体を単発の冷評価のためにコンパイルしていた（全サンプル `475` 件中 `438` 件）。
さらに `try_chain_lazy_set` を冷状態で避けた後の [`apply_chain_rules`](../../crates/sofel-shape/src/layout/apply.rs#L10141-L10273) でも、規則ループ内で定数の第 1 位置および第 2 位置のグリフに対して毎回クラス解決を呼び直していた。

第三に、逆連鎖単一置換（`ReverseChainSingle`）の冷逆方向経路 [`apply_backward_cold_gsub`](../../crates/sofel-shape/src/layout/apply.rs#L12567-L12665) では、複数候補サブテーブル間で `NeighborWindow` を共有せず毎回 `win = None` を渡していた。

本 ADR は、`sofel-shape` の `#![no_std]` 維持（`extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、`Font` および `ShapePlan` への内部可変性禁止（[ADR 0003](0003-crate-layers.md)）、温状態再利用バッファでのゼロ割り当て契約、ならびに HB 出力との完全一致を保ったまま、これらの冷経路固定費を削減し両対象の対 HB サイクル比を `0.50` 以下へ反転させる設計を定める。

## 調査した事項

以下の `cyc_delta` と `ins_delta` は試行を `de614e60`（[ADR 0475](0475-direct-chain-rule-packed-evaluator-and-lazy-side-scan.md)）基準で割ったサイクル比と命令数比であり、`1.0000` 未満が改善を表す。
全試行は `fat` LTO（`CARGO_INCREMENTAL=0`、`RUSTUP_TOOLCHAIN=1.99`、`CARGO_PROFILE_RELEASE_LTO=fat`、`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`、`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`）で `shaping` 43 項目を段階的に対計測した。
基準には `de614e60` に同時計測パッチのみを当てた `sofel-bench-0475-paired` の実行結果 `base-0475.tsv`（ロードアベレージ `5.10 4.94 5.50` から `4.72 4.88 5.45`）を用いた。

| 試行 | 内容 | 採否 | `ALL cyc` | `ALL ins` | `WARM cyc` | `WARM ins` | `COLD cyc` | `COLD ins` | ロードアベレージ（前後） |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| D1 | `<u32, 32>` で `len` が `33..=128` へ増えた際の `<u128, 128>` 冷経路引き継ぎ | 採用 | `0.9971` | `0.9999` | `0.9959` | `1.0001` | `0.9982` | `0.9996` | `4.21 4.72 5.29` → `5.91 5.07 5.39` |
| D2 | D1 上で `collect_cold_gsub_subtables` に `ReverseChainSingle` の `prefilter_cold_chain_parts` を追加し先読み変更時に生経路へ戻す | 不採用 | `0.9917` | `1.0027` | `0.9853` | `1.0000` | `0.9985` | `1.0055` | `4.26 4.64 5.14` → `4.85 4.70 5.13` |
| D3 | D1 上で `apply_backward_cold_gsub` に `at` 単位の `NeighborWindow` 共有を追加 | 採用 | `1.0022` | `0.9993` | `1.0030` | `1.0000` | `1.0014` | `0.9986` | `4.82 4.93 5.18` → `4.01 4.70 5.08` |
| D4a | D1 と D3 上で `chain_rule_set_apply` の `try_chain_lazy_set` を `lc.warm \|\| len >= WARM_RUN` に限定 | 採用 | `0.9897` | `0.9943` | `1.0021` | `1.0001` | `0.9769` | `0.9884` | `3.67 4.47 4.93` → `2.89 4.14 4.79` |
| D4b | D4a 上で `apply_map_fallback_cold` の `use_lazy && !is_warm && len > WARM_RUN`（`> 128`）時に `lc.warm = true` へ昇格 | 採用 | `0.9820` | `0.9842` | `1.0002` | `1.0001` | `0.9632` | `0.9678` | `4.72 4.57 4.88` → `4.46 4.48 4.83` |
| D4c | D4b 上で `apply_chain_rules` の第 1 位置および第 2 位置クラス値をループ前に遅延 1 回解決へ変更（`RuleMatch::chain_value` 削除） | 採用 | `0.9780` | `0.9836` | `0.9955` | `1.0000` | `0.9599` | `0.9666` | `4.26 4.51 4.78` → `3.94 4.40 4.73` |

各試行の判断根拠は次のとおりである。

1. **D1（採用）**: `apply_map_fallback_cold<TRACK_UNSAFE, u32, 32>` 内の `len > N` 分岐に限定して引き継ぎ判定を置いたため、`<= 32` に留まる通常実行へ分岐負荷を足さず、`WARM` 命令比 `1.0001` を保ったまま `NotoSansDuployan-Regular` の `first shaping duployan.txt` を `69,990,065 -> 69,778,047` 命令（`0.9968`）へ削った。
2. **D2（不採用）**: `ReverseChainSingle` は逆方向走査中に `at` をその場置換するため、初期バッファに無い先読みグリフが上位添字の置換で生成される連鎖を考慮すると、先読み不一致でサブテーブルを除外した際に置換発生後の生フォールバックが避けられない。
   その結果、`Gulzar-Regular` の `first shaping fa-thelittleprince.txt` が `0.4589 -> 0.5210` `ins/HB`（`+13.52%` 命令増）へ大きく悪化し、`COLD` 命令幾何平均も `1.0059`（対 D1）へ後退したため破棄した。
3. **D3（採用）**: `apply_backward_cold_gsub` で `at` ごとの `NeighborWindow` を共有することで、`Gulzar-Regular` の `first shaping fa-thelittleprince.txt` が `0.4589 -> 0.4549` `ins/HB`（`0.5875 -> 0.5839` `cyc/HB`）、`NotoSansDuployan-Regular` の `first shaping duployan.txt` が `0.7324 -> 0.7291` `ins/HB` へ改善し、`COLD` 命令幾何平均も `0.9990`（対 D1）へ低下した。
4. **D4a（採用）**: `Gulzar-Regular` の `first shaping fa-thelittleprince.txt` が `11.52M` 命令の `92%`（475 サンプル中 438 件）を冷状態での `PreparedChainRules::compile_one_lazy` に費やしていたため、`try_chain_lazy_set` 呼び出しを `lc.warm || c.buffer.len >= WARM_RUN` に限定した。
   これにより同項目が `0.5875 -> 0.5009` `cyc/HB`（`-14.74%`）かつ `0.4589 -> 0.4206` `ins/HB`（`10,559,707` 命令）へ改善し、`NotoNastaliqUrdu-Regular` の `first shaping fa-thelittleprince.txt` も `0.0548 -> 0.0484` `ins/HB`（`-11.67%`）へ改善した。
5. **D4b（採用）**: `NotoSansDuployan-Regular` の `first shaping duployan.txt` は初期長 `29` から `<u128, 128>` へ移った後も `MultipleSubst` で `> 128` へ伸びていたが、`lc.warm` が偽のまま残り `ensure_lazy_lookup_accel` と `apply_by_rules` が動いていなかった。
   `len > 128`（`WARM_RUN` 超過、`len >= 129`）到達時に `lc.warm = true` へ昇格させた結果、同項目は `0.7303 -> 0.4622` `cyc/HB`（`-36.71%`）、`0.7324 -> 0.4589` `ins/HB`（`69,990,065 -> 43,859,211` 命令）へ急減し、`0.50` を下回った。
6. **D4c（採用）**: `apply_chain_rules` 内の定数位置（第 1 位置および第 2 位置）クラス照合をループ外（最初の必要時に 1 回だけ評価する遅延キャッシュ）へ移した結果、`Gulzar-Regular` の `first shaping fa-thelittleprince.txt` がさらに `0.5022 -> 0.4778` `cyc/HB`（対基準 `0.8131`）、`0.4224 -> 0.4070` `ins/HB`（`10,215,685` 命令）へ改善し、目標 2 項目がともに `<= 0.50` へ到達した。

## 実装すること

以下の行番号は本 ADR 適用後のソースツリーを指す。

### 1. `<u32, 32>` から `<u128, 128>` への冷状態引き継ぎと `WARM_RUN` 昇格（D1、D4b）

[`apply_map_fallback_cold`](../../crates/sofel-shape/src/layout/apply.rs#L13120-L13489) に `start_stage: usize` と `start_lookup: usize` を追加し、[`apply_map_fallback`](../../crates/sofel-shape/src/layout/apply.rs#L13100-L13115) からは `(0, 0)` で開始する。
`GSUB` 走査の `len <= N` を満たさない分岐において、`N == 32 && !is_warm && len <= 128` が成り立つとき（`use_lazy` の真偽を問わず）、現在ステージ `stage_idx` と未実行ルックアップ位置 `lookup_pos` を `handoff` に記録してステージループを抜け、[`apply_map_fallback_cold`](../../crates/sofel-shape/src/layout/apply.rs#L13478-L13488) を `<TRACK_UNSAFE, u128, 128>` で再帰呼び出しする。
`N == 128` の実体化では `N == 32` がコンパイル時定数 `false` となるため引き継ぎコードは消去され、`<= 32` に留まる実行でも `len <= N` の高速経路には分岐が増えない。

また、`use_lazy && !is_warm && len > 128`（`len >= 129`、`len == 128` は `<= 128` 分岐に留まる）に到達したとき、[`apply_map_fallback_cold`](../../crates/sofel-shape/src/layout/apply.rs#L13213-L13219) は `lc.warm = true`、`lc.make_room_seq = c.buffer.shape_count`、および `is_warm = true` を設定し、以後のルックアップで `ensure_lazy_lookup_accel`、`apply_by_rules`、`mark_pages`、および `gdef_glyph_classes` を有効化する。
`c.buffer.max_ops`、`c.buffer.successful`、`c.buffer.out_soa` 同期（直前ルックアップ末の `sync_with_links` 済み状態）、およびステージ間 `pause` フックは `buffer` と `(stage_idx, lookup_pos)` により引き継がれる。

### 2. `apply_backward_cold_gsub` での位置別 `NeighborWindow` 共有（D3）

[`apply_backward_cold_gsub`](../../crates/sofel-shape/src/layout/apply.rs#L12567-L12665) の各文字位置 `at` の評価ブロック内で `local_win: Option<NeighborWindow> = None` を用意し、`scratch.inline_len > 1` かつ対象サブテーブルが `Context`、`ChainContext`、または `ReverseChainSingle` のときだけ `NeighborWindow::new()` を遅延初期化して共有する。
`hit_mask_valid` が真のときは `super::gsub::apply_cold_win`、偽のときは `super::gsub::apply_covered_win` へ `win` を渡し、1 件でも一致した時点で `break` して次の `at` へ進む際に新しい `local_win` を使うため、その場置換後の古い隣接キャッシュは次位置へ持ち越されない。

### 3. 冷状態 `ChainRuleSet` コンパイル抑止と `apply_chain_rules` 先頭 2 位置クラス値の遅延事前解決（D4a、D4c）

[`chain_rule_set_apply`](../../crates/sofel-shape/src/layout/apply.rs#L9328-L9372) の `try_chain_lazy_set` 呼び出し条件を `c.buffer.lazy_cache.as_deref().is_some_and(|lc| lc.warm || c.buffer.len >= WARM_RUN)` へ改め、短尺かつ初回の冷状態実行では `PreparedChainRules::compile_one_lazy` を行わず [`apply_chain_rules`](../../crates/sofel-shape/src/layout/apply.rs#L10141-L10273) へ流す。

[`apply_chain_rules`](../../crates/sofel-shape/src/layout/apply.rs#L10173-L10267) では、ループ全体で不変な `first_cp` と `second` に対する入力側および先読み側の比較値（`first_in_val`、`first_la_val`、`second_in_val`、`second_la_val`）を最初に必要となった時点で 1 回だけ `c.chain_class_with_idx` で計算して `Option<u32>` に保持し、各ルールの照合を単純整数比較へ置き換える。
これに伴い不要となった `RuleMatch::chain_value` を削除する。

## 実装しないこと

- `collect_cold_gsub_subtables` への `ReverseChainSingle` 事前フィルタおよびその変異時生フォールバック（D2）は、連鎖的な逆順置換の安全保証に伴う `raw_fallback` 復帰により `Gulzar-Regular` の `first shaping fa-thelittleprince.txt` 命令数を `+13.52%` 悪化させたため実装しない。
- `ColdBufferUnique` のビットマスク幅を常時 `u64` へ広げる変更（[ADR 0474](0474-anchor-fmt3-rem-rules-side-scan-and-deferred-font-float-scale.md) で棄却済み）は採用しない。
- `Font` と `ShapePlan` への内部可変性導入（[ADR 0003](0003-crate-layers.md) 違反）、`sofel-shape` の公開 API 追加、および温状態再利用バッファでのヒープ確保追加は行わない。

## 不変条件

- I1: 冷状態（`shape_count == 0`、`len <= 32` かつ `use_lazy` の真偽双方を含む）から `GSUB` 中の複数置換により `33..=128` へ展開されて `<u32, 32>` から `<u128, 128>` へ引き継ぐ場合、さらに `pause` フックを経て `> 128`（`len >= 129`）へ展開されて `lc.warm` が昇格する場合、ならびに後続 `GPOS` が実行される場合において、`DEFAULT` と `PRODUCE_UNSAFE_TO_CONCAT` の双方で出力が `ShapePlan::with_eager_lookups()` と一致する。
- I2: `apply_backward_cold_gsub` が複数サブテーブルの `ReverseChainSingle` を `NeighborWindow` 共有付きで評価する際、先行位置 `> at` のその場置換に連鎖する先読み一致、不一致の背後および先読み、`IGNORE_MARKS`、`ZWNJ`、ならびに `PRODUCE_UNSAFE_TO_CONCAT` の全条件で `ShapePlan::with_eager_lookups()` と一致する。
- I3: `!lc.warm && len < WARM_RUN` の冷状態で `ChainContext` 形式 `6.2`（`RuleMatch::Classes`）および形式 `6.1`（`RuleMatch::Glyphs`）の 4 件超規則集合を評価する際、`apply_chain_rules` の事前解決経路が温状態および `ShapePlan::with_eager_lookups()` と一致する。
- I4: 温状態再利用バッファによる連続整形ループ（`MultipleSubst`、`ReverseChainSingle` 複数サブテーブル、および `GPOS` `ChainContext` を含む）でヒープ割り当てを 0 回に保つ。
- I5: `sofel-shape` の `#![no_std]` 性（`extern crate alloc`）、`#![forbid(unsafe_code)]`、公開 CAPI カバレッジ（`2428` 件）、および `sofel-bench --once --filter "shaping"` 全 43 項目の HB 100% 一致を維持する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 初期長 `7`（`!use_lazy`）と `10..=28`（`use_lazy`）が `ccmp` や `rlig` で `33..=128` や `> 128` へ展開し、`pause` と `GPOS` を経るアラビア文字入力 | `DEFAULT` と `PRODUCE_UNSAFE_TO_CONCAT` の双方で `with_eager_lookups()` と一致 | I1 |
| 5 サブテーブルの `ReverseChainSingle`（連鎖先読み一致、`IGNORE_MARKS`、`ZWNJ`、`33..=128`、および `> 128`） | `with_eager_lookups()` とグリフ列および位置が完全一致 | I2 |
| 12 文字冷行と 140 文字温行の `ChainContext` 形式 `6.2` および `6.1`（`> 4` 規則、複合 `input` と空 `input` 混在） | `with_eager_lookups()` と一致 | I3 |
| `MultipleSubst`、`ReverseChainSingle`、および `GPOS` `ChainContext` を含む温状態再利用バッファ連続整形 | ヒープ割り当て 0 回 | I4 |
| `check-deps.sh`、`check-capi.sh`、および `sofel-bench --once --filter "shaping"` | 依存違反 0 件、CAPI 2428 件維持、HB 43 項目 100% 一致 | I5 |

## トレードオフ

- `<u32, 32>` から `<u128, 128>` への引き継ぎ、`WARM_RUN` 昇格、および冷状態 `ChainRuleSet` コンパイル抑止により `NotoSansDuployan-Regular` の `first shaping duployan.txt`（`-36.35%` サイクル、`-37.33%` 命令）と `Gulzar-Regular` の `first shaping fa-thelittleprince.txt`（`-18.69%` サイクル、`-11.32%` 命令）が大きく改善し、`cyc/HB > 0.50` 項目は `19` 件から `17` 件（温状態 `10` 件、初回 `7` 件）へ減った。
- 初回整形から中間長へ展開する経路で `<u128, 128>` スタック枠（`ColdBufferUnique<u128, 128>` 等）を 1 段深く確保するため、該当する冷状態拡張時のみスタック使用量が約 `2.6 KiB` 増えるが、`<= 32` に留まる通常冷呼び出しおよび温状態呼び出しには発生しない。
- `cyc/HB > 0.50` の残存 `17` 件（温状態 `NotoSansDevanagari-Regular`、`NotoNastaliqUrdu-Regular`、`extra/*`、および初回 `Amiri-Regular` 等）は本 ADR の対象外であり、後続 ADR で扱う。

## 結果

`de614e60`（`sofel-bench-0475-paired`、同時計測 `base-0475.tsv`）を基準とした最終 `fat` LTO 対計測（`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`、`shaping` 43 項目、計測時ロードアベレージ 試行側 `4.26 4.51 4.78` → `3.94 4.40 4.73`、基準側 `5.10 4.94 5.50` → `4.72 4.88 5.45`、`scratch/adr0476-shape.tsv`）で次の結果を得た。

- 全 43 項目幾何平均: `cyc_delta=0.9780`（`-2.20%`）、`ins_delta=0.9836`（`-1.64%`）、対 HB 比 `cyc/HB = 0.3711 -> 0.3629`、`ins/HB = 0.3780 -> 0.3718`。
- 温状態 22 項目幾何平均: `cyc_delta=0.9955`（`-0.45%`）、`ins_delta=1.0000`（`0.00%`）、対 HB 比 `cyc/HB = 0.4650 -> 0.4629`、`ins/HB = 0.4822 -> 0.4822`。
- 初回（冷状態）21 項目幾何平均: `cyc_delta=0.9599`（`-4.01%`）、`ins_delta=0.9666`（`-3.34%`）、対 HB 比 `cyc/HB = 0.2930 -> 0.2813`、`ins/HB = 0.2929 -> 0.2831`。
- `cyc/HB > 0.50` の件数は `19` 件から `17` 件へ減少し、`NotoSansDuployan-Regular` の `first shaping duployan.txt`（`0.7303 -> 0.4648` `cyc/HB`、`0.7324 -> 0.4590` `ins/HB`）と `Gulzar-Regular` の `first shaping fa-thelittleprince.txt`（`0.5875 -> 0.4778` `cyc/HB`、`0.4589 -> 0.4070` `ins/HB`）の双方が `<= 0.50` へ反転した。

| 対象 | 入力 | 基準 `cyc/HB` | 試行 `cyc/HB` | `cyc_delta` | 基準 `ins/HB` | 試行 `ins/HB` | `ins_delta` |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `Roboto-Regular` | `shaping en-thelittleprince.txt` | `0.4029` | `0.3999` | `0.9925` | `0.3680` | `0.3680` | `1.0000` |
| `Roboto-Regular` | `first shaping en-thelittleprince.txt` | `0.3980` | `0.3908` | `0.9820` | `0.3564` | `0.3573` | `1.0026` |
| `Roboto-Regular` | `shaping en-words.txt` | `0.4489` | `0.4554` | `1.0146` | `0.4787` | `0.4788` | `1.0002` |
| `Roboto-Regular` | `first shaping en-words.txt` | `0.1567` | `0.1555` | `0.9924` | `0.1357` | `0.1357` | `0.9996` |
| `SourceSerifVariable-Roman` | `shaping react-dom.txt` | `0.4423` | `0.4359` | `0.9857` | `0.3673` | `0.3671` | `0.9993` |
| `SourceSerifVariable-Roman` | `first shaping react-dom.txt` | `0.3375` | `0.3420` | `1.0133` | `0.3098` | `0.3110` | `1.0038` |
| `NotoSansDevanagari-Regular` | `shaping hi-words.txt` | `0.6709` | `0.6983` | `1.0409` | `0.7874` | `0.7881` | `1.0009` |
| `NotoSansDevanagari-Regular` | `first shaping hi-words.txt` | `0.2748` | `0.2778` | `1.0110` | `0.3286` | `0.3283` | `0.9993` |
| `Amiri-Regular` | `shaping fa-thelittleprince.txt` | `0.4236` | `0.4083` | `0.9637` | `0.5323` | `0.5322` | `0.9999` |
| `Amiri-Regular` | `first shaping fa-thelittleprince.txt` | `0.7458` | `0.7497` | `1.0052` | `0.7111` | `0.7111` | `1.0000` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-thelittleprince.txt` | `0.6235` | `0.6044` | `0.9695` | `0.7836` | `0.7836` | `0.9999` |
| `NotoNastaliqUrdu-Regular` | `first shaping fa-thelittleprince.txt` | `0.0380` | `0.0337` | `0.8861` | `0.0548` | `0.0483` | `0.8826` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-words.txt` | `0.6617` | `0.6588` | `0.9955` | `0.7242` | `0.7242` | `0.9999` |
| `NotoNastaliqUrdu-Regular` | `first shaping fa-words.txt` | `0.0182` | `0.0183` | `1.0014` | `0.0275` | `0.0275` | `0.9992` |
| `Gulzar-Regular` | `shaping fa-thelittleprince.txt` | `0.1573` | `0.1613` | `1.0255` | `0.1380` | `0.1380` | `1.0001` |
| `Gulzar-Regular` | `first shaping fa-thelittleprince.txt` | `0.5875` | `0.4778` | `0.8131` | `0.4589` | `0.4070` | `0.8868` |
| `Gulzar-Regular` | `shaping fa-words.txt` | `0.1553` | `0.1592` | `1.0253` | `0.1132` | `0.1132` | `1.0003` |
| `Gulzar-Regular` | `first shaping fa-words.txt` | `0.2251` | `0.2176` | `0.9667` | `0.2181` | `0.2181` | `0.9997` |
| `NotoSansDuployan-Regular` | `shaping duployan.txt` | `0.2367` | `0.2346` | `0.9912` | `0.2566` | `0.2566` | `1.0000` |
| `NotoSansDuployan-Regular` | `first shaping duployan.txt` | `0.7303` | `0.4648` | `0.6365` | `0.7324` | `0.4590` | `0.6267` |
| `Mplus1p-Regular` | `shaping ja-runs.txt` | `0.4635` | `0.4670` | `1.0076` | `0.5830` | `0.5829` | `0.9999` |
| `Mplus1p-Regular` | `first shaping ja-runs.txt` | `0.2955` | `0.2916` | `0.9869` | `0.2547` | `0.2551` | `1.0015` |
| `Mplus1p-Regular` | `shaping ja-runs.txt TTB` | `0.4313` | `0.4184` | `0.9702` | `0.5257` | `0.5258` | `1.0002` |
| `Mplus1p-Regular` | `first shaping ja-runs.txt TTB` | `0.4955` | `0.4898` | `0.9884` | `0.4577` | `0.4582` | `1.0011` |
| `extra/arabic` | `shaping role-default-und` | `0.8489` | `0.8653` | `1.0192` | `0.9363` | `0.9362` | `0.9999` |
| `extra/arabic` | `first shaping role-default-und` | `0.6346` | `0.6346` | `1.0001` | `0.6841` | `0.6831` | `0.9986` |
| `extra/devanagari` | `shaping role-default-und` | `0.8926` | `0.9083` | `1.0175` | `0.8539` | `0.8538` | `0.9999` |
| `extra/devanagari` | `first shaping role-default-und` | `0.0333` | `0.0332` | `0.9947` | `0.0328` | `0.0328` | `0.9986` |
| `extra/khmer` | `shaping role-default-und` | `0.7733` | `0.7707` | `0.9967` | `0.7739` | `0.7738` | `1.0000` |
| `extra/khmer` | `first shaping role-default-und` | `0.5442` | `0.5489` | `1.0087` | `0.5849` | `0.5845` | `0.9994` |
| `extra/myanmar` | `shaping role-default-und` | `0.7039` | `0.7121` | `1.0116` | `0.7754` | `0.7754` | `1.0000` |
| `extra/myanmar` | `first shaping role-default-und` | `0.4423` | `0.4418` | `0.9987` | `0.4381` | `0.4373` | `0.9982` |
| `extra/balinese` | `shaping role-default-und` | `0.1529` | `0.1508` | `0.9863` | `0.1588` | `0.1588` | `1.0000` |
| `extra/balinese` | `first shaping role-default-und` | `0.6815` | `0.6794` | `0.9969` | `0.6606` | `0.6598` | `0.9988` |
| `extra/hebrew` | `shaping role-default-und` | `0.7786` | `0.7669` | `0.9850` | `0.8270` | `0.8271` | `1.0001` |
| `extra/hebrew` | `first shaping role-default-und` | `0.5906` | `0.5915` | `1.0015` | `0.5903` | `0.5901` | `0.9996` |
| `extra/source-serif` | `shaping role-default-und` | `0.6765` | `0.6755` | `0.9984` | `0.6784` | `0.6784` | `1.0000` |
| `extra/source-serif` | `first shaping role-default-und` | `0.5279` | `0.5252` | `0.9949` | `0.4779` | `0.4778` | `0.9998` |
| `extra/source-han` | `shaping role-default-und TTB` | `0.4446` | `0.4083` | `0.9183` | `0.5225` | `0.5225` | `1.0000` |
| `extra/source-han` | `first shaping role-default-und TTB` | `0.7081` | `0.6981` | `0.9858` | `0.6434` | `0.6430` | `0.9995` |
| `extra/amstelvar` | `shaping role-default-und` | `0.6918` | `0.6909` | `0.9986` | `0.7314` | `0.7316` | `1.0002` |
| `extra/amstelvar` | `first shaping role-default-und` | `0.1967` | `0.1954` | `0.9933` | `0.2039` | `0.2038` | `0.9997` |
| `SourceSerifVariable-Roman` | `shaping react-dom.txt wght=500` | `0.4353` | `0.4332` | `0.9952` | `0.3481` | `0.3482` | `1.0003` |

## テスト設計

1. 統合テスト [`adr0476_i1_cold_u32_to_u128_handoff_mid_stage_pause_and_gpos_parity`](../../crates/sofel-shape/tests/adr0476_cold_handoff.rs#L231-L285) で、初期長 `7`（`!use_lazy`）および `10..=28`（`use_lazy`）の冷状態入力が `GSUB` 中で `33..=128` へ展開する途中引き継ぎ、アラビア文字 `pause` フックを跨ぐ後続 `GSUB` ステージ、`> 128`（`len >= 129`）への `lc.warm` 昇格、および後続 `GPOS` のすべてで `DEFAULT` と `PRODUCE_UNSAFE_TO_CONCAT` の双方について `ShapePlan::with_eager_lookups()` と一致することを検証する（I1）。
2. 統合テスト [`adr0476_i2_reverse_chain_single_multi_subtable_and_fallbacks_parity`](../../crates/sofel-shape/tests/adr0476_cold_handoff.rs#L288-L361) で、5 サブテーブル構成（Subtable 1 の `'d'` カバレッジは入力未収録）の `ReverseChainSingle` における非一致背後および先読み、上位位置のその場置換に連鎖する先読み一致、`IGNORE_MARKS`、`ZWNJ`、`PRODUCE_UNSAFE_TO_CONCAT`、ならびに `33..=128` および `> 128` 入力が `ShapePlan::with_eager_lookups()` と一致することを検証する（I2）。
3. 統合テスト [`adr0476_i3_cold_chain_rule_set_precomputed_class_parity`](../../crates/sofel-shape/tests/adr0476_cold_handoff.rs#L364-L452) で、12 文字冷行（`!lc.warm && len < WARM_RUN`）と 140 文字温行の双方において、`ChainContext` 形式 `6.2`（`RuleMatch::Classes`、`first_in_val`、`first_la_val`、および `second_la_val` を含む。`second_in_val` を単独で踏む入力は弱い）および形式 `6.1`（`RuleMatch::Glyphs`）の 4 件超規則集合が `ShapePlan::with_eager_lookups()` と一致することを検証する（I3）。
4. 割り当て計測テスト [`adr0476_i4_warm_reused_buffer_zero_alloc`](../../crates/sofel-shape/tests/adr0476_zero_alloc.rs#L94-L175) で、`MultipleSubst`、`ReverseChainSingle` 複数サブテーブル、および `GPOS` `ChainContext` 形式 `6.2` を含む温状態再利用バッファ連続整形がヒープ割り当て 0 回であることを検証する（I4、出力検証は `glyph == 20` のみで `GPOS` `pos` は直接アサートしない）。
5. `sh scripts/check-deps.sh`、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `sofel-bench --once --filter "shaping" --testdata target/testdata` で依存向き、公開 CAPI、および実フォント 43 項目の HB 100% 一致を検証する（I5）。

## 受けいれ条件

- A1: テスト設計の統合テストを含む `cargo +1.99 test -p sofel-shape` と `cargo +1.99 clippy -p sofel-shape --all-targets -- -D warnings` が失敗および警告ゼロで通過すること。
- A2: `sofel-bench --once --filter "shaping" --testdata target/testdata` が終了コード 0（HB 100% 一致）で通過すること。
- A3: `fat` LTO 対計測（`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`）で `ALL` と `WARM` と `COLD` の幾何平均が `cyc_delta < 1.0000` かつ `ins_delta <= 1.0000` であり、`NotoSansDuployan-Regular` の `first shaping duployan.txt` と `Gulzar-Regular` の `first shaping fa-thelittleprince.txt` の双方が `cyc/HB <= 0.50` となること。
- A4: `cargo +1.99 fmt --check`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`（`2428`）、および `adr-guard`（`check-status`、`check-numbers`、`links`）がすべて通過すること。

## 参考文献

- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0256: AOT シェーピング加速器、文脈 DFA、SoA バッファ、および遅延構築による HarfBuzz 比 0.50x 以下への高速化](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- [ADR 0426: 短尺初回シェーピングの作業領域再利用、飽和ダイジェスト早期終了、および表受理検証の軽量化](0426-streamline-cold-shaping-scratch-and-sanitize.md)
- [ADR 0471: Cursive 逆方向 `IGNORE_FLAGS` 高速走査と `Kept::Cursive` キャッシュ](0471-cursive-prev-scan-and-kept-cursive-cache.md)
- [ADR 0472: 温状態短文字列、`GPOS` 長さ 1 判定、および文脈隣接走査の高速化](0472-warm-short-run-gpos-len1-digest-and-neighbor-fast-paths.md)
- [ADR 0473: 冷多サブテーブル適用維持、検証内側ループと `Budget` 集約、および `MapBuilder` 二方向走査合流](0473-cold-multi-subtable-sanitizer-budget-and-map-merge.md)
- [ADR 0474: `anchor_fmt3` 温化と `marks_fmt1` 予算局所化、ルール隣接走査融合、および浮動小数スケールと `advance` 分岐遅延](0474-anchor-fmt3-rem-rules-side-scan-and-deferred-font-float-scale.md)
- [ADR 0475: `ChainRulePacked` 位置別クラスキャッシュ直評価と `apply_by_rules` 遅延隣接走査](0475-direct-chain-rule-packed-evaluator-and-lazy-side-scan.md)
