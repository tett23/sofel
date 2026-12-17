# ADR 0242: 連鎖文脈ルールの事前準備を入れ子ルックアップへ広げフォールバックと RuleSet の確保を省く

Status: accepted-pending

## 文脈

[ADR 0123](0123-prepare-chained-context-rule-sets.md) と [ADR 0127](0127-opt-in-chain-rule-preparation.md) により、計画に含まれる連鎖文脈置換および連鎖文脈配置（Chained Sequence Context 形式1と形式2）のルールセットは `PreparedChainRules` に展開され、照合ごとの `Vec<ChainRule>` 確保を避けられるようになった。
しかしプロファイル調査（[allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md) 優先度1）により、アラビア文字やデュプロワイエ速記のような入れ子構造を多用するフォントでは、依然としてギガバイト級のヒープ確保と高い CPU 負荷が残っていることが判明した。

第一の原因は、`PreparedChainRules::new`（[chain_rules.rs](../../crates/sofel-shape/src/layout/chain_rules.rs#L54-L115)）が `MapBuilder` の直下の `map.lookups` だけを対象にしており、`SequenceLookupRecord::lookup_index` 経由でのみ到達可能な入れ子の文脈ルックアップを除外している点である。
その結果、`shape/gulzar/full_planned_chain` では `chain_rule_set_apply`（[apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L1264-L1267)）のフォールバック経路で `274,059` 回、合計 `10.95 GB`（全体の `99.77%`）の再確保と `67%` 近い CPU 負荷が発生し、`shape/duployan/full_planned_chain` でも `80,388` 回、`28.30 MB` の確保が生じている。

第二の原因は、`PreparedChainRules` 自身の構築コストと非準備フォールバック経路の設計にある。
`PreparedChainRules::new` はセットごとに一時 `Vec<ChainRule>` を確保してソートおよび拡張を行っており（`L97-L99`）、`shape/gulzar/stage_plan_chain_prep` で `9,273` イベント、`54.36 MB` を消費している。
さらに `MAX_PREPARED_CHAIN_RULES = 32_768`（`L20`）を超える場合や単純文脈（`SequenceContext` 形式1および形式2）の `rule_set_apply`（[apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L1052-L1054)）を通る場合は、現在も `Vec::new()` で毎試合ルール列を確保している。

本 ADR は、入れ子ルックアップを推移閉包で事前準備の対象に含めるとともに、事前準備中の一時 `Vec` とフォールバック時および `RuleSet` 適用時のヒープ確保を排除する方式を決定する。

## 調査した事項

対象としたコードと計測数値は次のとおりである。

- `crates/sofel-shape/src/layout/chain_rules.rs`: `MAX_PREPARED_CHAIN_RULES`（`L20`）、`PreparedSet`（`L22-L28`）、`PreparedChainRules::new`（`L54-L115`）。
  セットごとに `Vec<ChainRule>` を作って `self.rules` に移している。
- `crates/sofel-shape/src/layout/chain_rules_tests.rs`: 既存テスト（`L345-L389`）が「入れ子専用のルックアップ 2 は事前準備されないこと」および `MAX_PREPARED_CHAIN_RULES == 32_768` を直接検証している。
- `crates/sofel-shape/src/layout/apply.rs`: `ApplyContext`（`L188-L212`）、単純文脈 `rule_set_apply`（`L1052-L1054`）が `Vec<Rule>` を、連鎖文脈 `chain_rule_set_apply`（`L1245-L1269`）が `Vec<ChainRule>` を毎回確保している。
- `crates/sofel-shape/src/plan.rs`: `ShapePlan::with_prepared_chain_rules`（`L544-L562`）が `Table` と `map.lookups` を渡している。
- `docs/research/2026-12-17-alloc-hot-profile/raw/allocations-summary.tsv`: `shape/gulzar/full_planned_chain` が `393,132` イベント、10,980,211,300 B`、`shape/duployan/full_planned_chain` が `503,419` イベント、56,836,006 B`、`shape/gulzar/stage_plan_chain_prep` が `9,273` イベント、54,359,070 B` を記録している。

## 実装すること

### 1. 入れ子ルックアップの推移閉包収集

`ShapePlan::with_prepared_chain_rules`（および `PreparedChainRules::new`）へ渡す対象ルックアップ集合に、`map.lookups` から `SequenceLookupRecord::lookup_index` で推移的に到達可能なすべての GSUB と GPOS の文脈ルックアップを含める。
探索はテーブル単位（GSUB と GPOS を分離）で行い、フォントのルックアップ総数を上限とした訪問済みビット集合（`Vec<bool>` またはビット列）を用いて、不正な自己参照や循環参照があっても有限時間で停止させる。

入れ子から到達可能な連鎖文脈サブテーブルは、親ルックアップが形式1、2、3のいずれであっても形式1および形式2の `ChainRuleSet` 展開対象に含める。
なお、本 ADR を採択する際は、[ADR 0123](0123-prepare-chained-context-rule-sets.md) と [ADR 0127](0127-opt-in-chain-rule-preparation.md) のステータスに、入れ子対象と上限変更について本 ADR へ追記リンクを加え、`chain_rules_tests.rs` の非入れ子前提テストを本仕様へ更新する。

### 2. 事前準備の一時確保除去と容量設計

`PreparedChainRules::new` でセットごとに確保していた一時 `Vec<ChainRule<'a>>` を廃止し、`PreparedChainRules` 構築中に 1 本の再利用スクラッチ `Vec` または直接 `rules` の末尾スライスへ展開してソートおよび書き戻しを行う。
`MAX_PREPARED_CHAIN_RULES`（現在 `32_768`）は入れ子を含めた実用フォント（Gulzar と Duployan を含む）の事前準備を覆える値、もしくはメモリ上限に基づく総バイト数とレコード数上限へ見直し、極端に巨大な悪意あるフォントでのみ安全側へ打ち切る。

事前準備済みデータのメモリ配置は、`ChainRule` ごとに複数の可変長スライスや補助構造を持つ代わりに、フラットな配列上の範囲で参照できる形を優先し、`stage_plan_chain_prep` の再確保回数を最小限に抑える。

### 3. フォールバック経路と単純文脈 `RuleSet` の作業領域再利用

`PreparedChainRules` が無効（`full_planned` の初期状態や上限超過時）の `chain_rule_set_apply`（`apply.rs:1245`）と、単純文脈（`SequenceContext` 形式1および形式2）の `rule_set_apply`（`apply.rs:1052`）が毎回 `Vec::new()` を確保する構造を廃止する。
代わりに `ApplyContext`（`apply.rs:188`）に再帰を跨いで再利用できるスクラッチスライス（`scratch_chain_rules` および `scratch_rules`、再帰前後の長さを記録して戻る際に `truncate` する方式）を持たせ、定常状態のルール収集でヒープ確保をゼロにする。
あるいは `ChainRuleSet` と `RuleSet` のイテレータを直接走査できる場合は `ApplyContext` スクラッチすら介さずに評価し、必要な場合でもバッファを再利用する。

## 実装しないこと

- `CoverageArray`（形式3文脈）の索引化や `ApplyContext::match_positions` の再利用（[ADR 0243](0243-preindex-context-coverages-and-reuse-match-positions.md) で扱う）。
- ルックアップ計画（`Map`）の順序や OpenType 適用規則、ネスト深さ上限 `MAX_NESTING_LEVEL`（`64`）の変更。
- `sofel-shape` の `#![no_std]` および `#![forbid(unsafe_code)]` の緩和。

## 不変条件

- I1: 事前準備（入れ子ルックアップを含む状態と含まない状態、およびフォールバック経路）のすべてにおいて、任意のフォントと入力文字列のシェーピング結果（グリフ ID、クラスタ、フラグ、位置、進行幅）が変更前と一致する。
- I2: 相互再帰や自己参照を含む不正な `SequenceLookupRecord::lookup_index` が与えられても、事前準備の探索は無限ループせず有限回で停止する。
- I3: 一旦 `ShapePlan::with_prepared_chain_rules` で事前準備を完了し、`MAX_PREPARED_CHAIN_RULES`（または更新後上限）内に収まるフォントでは、通常および入れ子の連鎖文脈適用中に `chain_rule_set_apply` のヒープ確保が発生しない。
- I4: フォールバック経路および単純文脈の `rule_set_apply` において、必要な作業配列容量が `ApplyContext` 内で一度確保された後は、再帰ネストを含め新たなヒープ確保を行わない。
- I5: 構築済み `ShapePlan` は `Send + Sync` を保ち、並行シェーピング間で共有できる。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 親ルックアップが非連鎖で、入れ子先にのみ連鎖文脈ルールを持つ GSUB/GPOS | 入れ子先も事前準備され、未準備時と同一のグリフ列と位置を返す | I1, I3 |
| ルックアップ A から B、B から A へ循環する `SequenceLookupRecord` | 探索が 1 回の訪問だけで停止し、シェーピング結果も一致する | I1, I2 |
| 上限を超える大規模な連鎖文脈セットを持つフォント | 上限に達したセット以降は安全にフォールバックし、シェーピング結果が一致する | I1, I4 |
| 単純文脈（形式1および2）が連続して発火するテキスト | `ApplyContext` のスクラッチが再利用され、定常状態の確保が 0 になる | I1, I4 |
| Gulzar 全文（`74,975` 文字）を計画済み+連鎖事前準備でシェーピング | `full_planned_chain` の確保バイト数がほぼゼロ近傍まで減り、HarfBuzz との出力が一致する | I1, I3 |

## 受けいれ条件

- A1: `cargo test -p sofel-shape` と `cargo test -p sofel-conformance` の全テストが失敗およびスキップなしで通過すること。
- A2: [ADR 0118](0118-profile-roadmap-performance-cases.md) の比較手順に従い、`scripts/bench-compare.sh --filter Gulzar-Regular` と `NotoSansDuployan-Regular` を含むシェーピング計測で `shape/gulzar/full_planned_chain` および `shape/duployan/full_planned_chain` が有意に高速化され、他フォントに退行がないこと。
- A3: [ADR 0185](0185-unsafe-counting-allocators-in-tests.md) の計数アロケータを用いたテストで、入れ子連鎖ルックアップの連続実行時および `stage_plan_chain_prep` の一時 `Vec` 確保が削減されていることを確認できること。
- A4: `scripts/check-deps.sh` が成功し、`sofel-shape` が `#![no_std]` と `#![forbid(unsafe_code)]` を維持すること。

## テスト設計

- `adr0242_i1_nested_chain_rule_lookup_matches_unprepared`: 親ルックアップが単一置換または形式3文脈であり、入れ子でのみ呼ばれる形式1および2の連鎖文脈ルックアップを持つ最小テーブルで、事前準備有無の結果一致を検証する（`crates/sofel-shape/src/layout/chain_rules_tests.rs`）。
- `adr0242_i2_cyclic_nested_lookup_graph_terminates`: 自己参照および相互参照する `SequenceLookupRecord` を持つテーブルで `PreparedChainRules::new` が停止することを検証する。
- `adr0242_i3_nested_prepared_chain_rules_allocate_zero_during_apply`: 計数アロケータ下で事前準備後に再 `shape` した際、`chain_rule_set_apply` によるヒープ確保が 0 であることを検証する。
- `adr0242_i4_fallback_and_context_ruleset_reuse_scratch`: 上限超過時フォールバックと単純文脈形式1および2の再帰呼び出しにおいて、初回ウォームアップ後の追加確保が 0 かつ結果が一致することを検証する。
- `adr0242_a1_corpus_gulzar_and_duployan_parity`: Gulzar と NotoSansDuployan の全文で、既存の未準備経路および HarfBuzz 基準出力と全項目一致することを検証する。

## トレードオフ

事前準備対象を入れ子ルックアップまで広げると、`ShapePlan::with_prepared_chain_rules` 実行時の初期メモリ使用量と準備時間は増える可能性がある。
ただし一時 `Vec` を取り除きフラットな配置へまとめることで、現在 `stage_plan_chain_prep` で浪費している `54.36 MB` の大半を抑えられる。
また、`ApplyContext` 内のフォールバック用スクラッチ（`truncate` 方式）を採用することで、万一準備上限を超えるフォントであっても適用中の確保爆発（`10.95 GB`）を防げる。

別の案として、準備上限を撤廃して全ルール無条件に展開する案もあるが、細工されたフォントによるメモリ枯渇攻撃を防ぐため、明示的な上限と無確保のフォールバック経路を併用するほうが安全である。

## 参考文献

- [docs/research/2026-12-17-allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md)
- [crates/sofel-shape/src/layout/chain_rules.rs](../../crates/sofel-shape/src/layout/chain_rules.rs)
- [crates/sofel-shape/src/layout/apply.rs](../../crates/sofel-shape/src/layout/apply.rs)
- [ADR 0123: 計画済みルックアップの連鎖文脈ルールを事前準備する](0123-prepare-chained-context-rule-sets.md)
- [ADR 0127: 連鎖文脈ルールの事前準備をオプトインにする](0127-opt-in-chain-rule-preparation.md)
- [ADR 0185: テスト用の計数アロケータでの unsafe 許可範囲](0185-unsafe-counting-allocators-in-tests.md)
