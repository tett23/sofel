# ADR 0475: `ChainRulePacked` 位置別クラスキャッシュ直評価と `apply_by_rules` 遅延隣接走査

Status: accepted-pending

## 文脈

[ADR 0474](0474-anchor-fmt3-rem-rules-side-scan-and-deferred-font-float-scale.md) の導入後も、`sofel-bench` の `shaping` 43 項目のうち対 HarfBuzz（以下 HB）サイクル比が `0.50` を超える項目は `19` 件（初回整形 `9` 件、温状態 `10` 件）残っていた。
サンプリングプロファイルに基づく分析の結果、`Gulzar-Regular` や `NotoNastaliqUrdu-Regular` のようにクラス定義ベースの連鎖文脈規則（`ChainedSequenceContext::Classes`、`UnitKind::ChainRulePacked`、`width == 2`）が複数候補で競合するフォントで、既存経路は 2 箇所の過剰な抽象化費を払っていた。
第一に、[`apply_units`](../../crates/sofel-shape/src/layout/apply.rs#L2505-L2578) から `apply_one_unit` へ渡す度に `ChainRule::from_raw_counts` がビッグエンディアン配列を毎回デコードし、`rule_match`、`MatchFn`、`NeighborWindow` のラッパを経由し、同一の文脈深度に対するクラス値解決（`ClassDef` や `ClassValues` の検索）を候補ルール間で共有していなかった。
第二に、[`apply_by_rules`](../../crates/sofel-shape/src/layout/apply.rs#L2331-L2502) の `list.len > 16` 分岐は `around` を呼んで前後 4 方向をすべて先に走査してからマスクを引いていたため、`Next(0)` のマスクだけで候補が `0` 件になる場合でも `Prev(0)` と `Prev(1)` のスキップ走査を実行し、`props == 0` かつ `!has_di` のときも `kept_glyph` ループを回していた。

本 ADR は、`sofel-shape` の `#![no_std]` 維持（`extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、`Font` および `ShapePlan` への内部可変性禁止（[ADR 0003](0003-crate-layers.md)）、温状態再利用バッファでのゼロ割り当て契約、ならびに HB 出力との完全一致を保ったまま、この評価経路と隣接走査の固定費を削減する設計を定める。
なお、`NotoNastaliqUrdu-Regular` の `shaping fa-words.txt` のサンプリング計測（`shape_core_entry` 内 233 サンプル）では、`ChainRulePacked` 評価本体に加えて `apply_by_rules` 自己時間（48 サンプル）、`apply_forward` 走査、`Rule(2)`（`SequenceContext::Classes`、34 サンプル）、および `apply_sequence` 適用費が大半を占めることが判明したため、効果のあった最適化だけを採用し、効果のない拡張は計測に基づいて棄却する。

## 調査した事項

以下の `cyc_delta` と `ins_delta` は試行を基準で割ったサイクル比と命令数比であり、`1.0000` 未満が改善を表す。
全試行は `fat` LTO（`CARGO_INCREMENTAL=0`、`RUSTUP_TOOLCHAIN=1.99`、`CARGO_PROFILE_RELEASE_LTO=fat`、`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`、`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`）で `shaping` 43 項目を段階的に対計測した。
基準バイナリには `5609a50d` 時点の `sofel-bench-wave10p` を用い、環境負荷変動を切り分けるため `base-wave10p-fresh.tsv`（`10.65 15.35 17.20` → `11.66 14.98 16.95`）、`base-fresh2.tsv`（`6.59 9.47 12.88` → `5.73 8.89 12.49`）、`base-fresh4.tsv`（`4.62 5.37 6.27` → `4.35 5.19 6.16`）、および最終同時計測 `base-final.tsv`（`5.07 7.65 7.11` → `4.31 7.09 6.93`）を採取して比較した。

1. **C1（初期直評価から C1c を経て骨格を採用、`apply_packed_chain_units` の純 `bool` 末尾呼び出し化）**:
   - **C1（`&mut words/bits/first` 受け渡しと関数内 `rule_meta` 判定）**: `base-wave10p-fresh.tsv` 比で `ALL` `cyc_delta=0.9799`、`ins_delta=0.9680`、`WARM` `cyc_delta=0.9619`、`ins_delta=0.9391` となり、`Gulzar-Regular` `shaping fa-words.txt` は `ins_delta=0.4570`、`NotoNastaliqUrdu-Regular` `shaping fa-words.txt` は `0.9829` へ改善した一方、`NotoSansDuployan-Regular` 温状態が `&mut` 退避と非クラス表通過で `ins_delta=1.0414` へ後退した。
   - **C1b（入口での `rule_meta >= RULE_META_CLASSES_BASE` 判定と `PackedUnitsStep` 値返し）**: `base-wave10p-fresh.tsv` 比で `ALL` `cyc_delta=0.9777`、`ins_delta=0.9659`、`WARM` `ins_delta=0.9350`、`Gulzar-Regular` `shaping fa-words.txt` `0.4391`、`NotoSansDuployan-Regular` 温状態 `1.0239` へ改善した。
   - **C1c（`-> bool` 末尾呼び出し化と `#[cold] #[inline(never)] apply_units_tail` 分離）**: `base-wave10p-fresh.tsv` 比で `ALL` `cyc_delta=0.9655`、`ins_delta=0.9663`、`WARM` `cyc_delta=0.9397`、`ins_delta=0.9347`、`Gulzar-Regular` `shaping fa-words.txt` `0.4383`、`NotoSansDuployan-Regular` 温状態 `1.0244` を得た。
2. **C2（不採用、`UnitKind::RuleClasses(2)` と `UnitKind::ChainRulePackedClasses` の個別列挙子化）**:
   - **C2（不採用、`SequenceContext::Classes`（`RuleClasses(2)`）を `apply_packed_chain_units` へ統合）**: `base-fresh2.tsv` 比（ロードアベレージ `7.69 10.23 13.36` → `6.61 9.57 12.95`）で `ALL` `cyc_delta=0.9748`、`ins_delta=0.9686` となり、C1c 比で `NotoNastaliqUrdu-Regular` `shaping fa-words.txt` が `0.9829 -> 0.9887`、`Gulzar-Regular` が `0.4383 -> 0.4615`、`NotoSansDuployan-Regular` が `1.0244 -> 1.0443` へ悪化し、目標の `NotoSansDevanagari-Regular` も `1.0025` と伸びなかったため破棄した。
   - **C2b（経過確認、`RuleClasses(2)` を撤去し `ChainRulePackedClasses` のみ残置）**: `base-fresh2.tsv` 比（`5.97 7.36 11.16` → `5.72 7.11 10.87`）で `ALL` `cyc_delta=0.9688`、`ins_delta=0.9640`、`WARM` `ins_delta=0.9313`、`NotoNastaliqUrdu-Regular` `shaping fa-words.txt` `0.9723` へ回復した一方、`ChainRulePackedClasses` 列挙子追加により `NotoSansDuployan-Regular` は `1.0533` へ留まった。
3. **C3（採用、`apply_by_rules` の `Next(0) -> Prev(0) -> Next(1) -> Prev(1)` 遅延隣接走査と `props == 0 && !has_di` 直接参照）**:
   - C2b を基準とし `base-fresh2.tsv` 比（`4.12 5.89 9.55` → `6.28 6.19 9.47`）で `ALL` `cyc_delta=0.9640`、`ins_delta=0.9633`、`WARM` `cyc_delta=0.9291`、`ins_delta=0.9291` を達成し、`NotoNastaliqUrdu-Regular` `shaping fa-words.txt`（`0.9723 -> 0.9657`）、同 `shaping fa-thelittleprince.txt`（`0.9750 -> 0.9709`）、`Gulzar-Regular` `shaping fa-words.txt`（`0.4352 -> 0.4249`）、`extra/balinese`（`0.9788`）、および `NotoSansDuployan-Regular`（`1.0533 -> 1.0509`）が改善した。
4. **C4（C4b を採用、C4c を不採用、`rules::List::has_packed_classes` 分岐化）**:
   - **C4a（`UnitKind::ChainRulePackedClasses` を残した `list.has_packed_classes` 分岐）**: `base-fresh2.tsv` 比（`5.72 5.98 8.73` → `5.90 5.99 8.59`）で `ALL` `cyc_delta=0.9662`、`ins_delta=0.9617`、`WARM` `ins_delta=0.9267`、`NotoNastaliqUrdu-Regular` `shaping fa-words.txt` `0.9575`、`NotoSansDuployan-Regular` `1.0461` を得た。
   - **C4b（採用、`UnitKind` 列挙子を 9 種のまま据え置き `push_rules` で `has_packed_classes` を設定）**: `base-fresh2.tsv` 比（`6.05 5.88 8.15` → `5.92 5.90 8.04`）で `ALL` `cyc_delta=0.9706`、`ins_delta=0.9618`、`WARM` `ins_delta=0.9272`、`NotoSansDuployan-Regular` `1.0406`（C4a の `1.0461` より縮小）となり、`UnitKind` 増加を避けて採用した。
   - **C4c（不採用、`list.len <= 16` の `scan_next_one` 分離と `#[inline(always)] fill_deep_side_masks` 抽出）**: `base-fresh2.tsv` 比（`5.72 5.76 7.30` → `4.86 5.52 7.13`）で `ins_delta=0.9623` に対しコード配置変動で `cyc_delta=0.9867`（`WARM` `0.9746`、`NotoNastaliqUrdu-Regular` `fa-words` `0.9927`）へ後退したため破棄した。
5. **C5（不採用、インライン化制御による `apply_by_rules` 縮小試行）**:
   - **C5（不採用、`#[inline(never)] fill_deep_side_masks`）**: `base-fresh2.tsv` 比（`4.76 5.38 7.45` → `5.68 5.49 7.38`）で `ALL` `cyc_delta=0.9905`、`ins_delta=0.9631` へ悪化したため破棄した。
   - **C5b（不採用、`#[inline(never)] apply_units`）**: `base-fresh2.tsv` 比（`6.72 5.99 7.15` → `5.97 5.91 7.05`）で命令数は `ins_delta=0.9610`（`NotoSansDuployan-Regular` `1.0308`）へ減ったが、呼び出し費増で `cyc_delta=0.9858`（`WARM` `0.9729`）へ悪化したため破棄した。
   - **C5c（`masks: &[rules::Mask; 4]` 参照渡しのみ保持）**: `apply_units` へ `[rules::Mask; 4]` を 64 バイト値渡しから 1 ポインタ参照渡しへ変え、後続 C6c へ統合した。
6. **C6（C6c を採用、`PackedChainCache` の `[u32; 16]` 位置圧縮と `win_in_slots` 遅延書込み）**:
   - **C6 と C6b（経過測定、C5c 上で `PackedChainCache` 位置の `u32` 化と勝者確定後 `matched_positions` 生成を実施）**: `base-fresh4.tsv` 比で C6（`apply_units` 非インライン維持）が `ins_delta=0.9599`、`cyc_delta=0.9859`、C6b（`fill_deep_side_masks` 分離残置で `#[inline(never)]` のみ解除）が `ins_delta=0.9617`、`cyc_delta=0.9784` を示した。
   - **C6c（採用、C4b の統合 `apply_by_rules` へ `masks: &[rules::Mask; 4]` と C6 のキャッシュ圧縮を結合）**: `base-fresh4.tsv` 比（`5.90 5.35 6.05` → `4.46 5.05 5.91`）で `ALL` `cyc_delta=0.9721`、`ins_delta=0.9618`、`WARM` `cyc_delta=0.9454`、`ins_delta=0.9260`、`Gulzar-Regular` `shaping fa-thelittleprince.txt` `0.4726` 命令比（C4b の `0.4851` から改善）と `shaping fa-words.txt` `0.4277`、`NotoNastaliqUrdu-Regular` `shaping fa-words.txt` `0.9579`、`NotoNastaliqUrdu-Regular` `shaping fa-thelittleprince.txt` `0.9633` を同時に達成し、最終採用版とした。

## 実装すること

以下の行番号は本 ADR 適用後のソースツリーを指す。

### 1. `rules::List::has_packed_classes` による直評価分岐の分離（C4b）

[`List`](../../crates/sofel-shape/src/layout/rules.rs#L84-L95) に `pub(crate) has_packed_classes: bool` を追加する。
従来のパディング 1 バイトに収まるため `List` のサイズは変わらない。
[`push_rules`](../../crates/sofel-shape/src/layout/rules.rs#L492-L671) は `ChainedSequenceContext::Classes`（`is_classes == true`）かつオフセット幅 `w == 2` の `UnitKind::ChainRulePacked` を 1 件でも追加したときだけ `has_packed_classes` を `true` に設定し、`MAX_LIST` 超過で `whole` へフォールバックした場合は `false` へ戻す。
`UnitKind` の既存 9 列挙子は増やさず、[`apply_by_rules`](../../crates/sofel-shape/src/layout/apply.rs#L2496-L2501) は `list.has_packed_classes` が真のときだけ `apply_packed_chain_units` へ進み、通常の `apply_units` ループへ余分な分岐とスタック枠を持ち込まない。

### 2. `apply_by_rules` 遅延隣接走査と `props == 0` 直接読み出し（C3）

[`scan_next_step`](../../crates/sofel-shape/src/layout/apply.rs#L1929-L1952)、[`scan_prev_step`](../../crates/sofel-shape/src/layout/apply.rs#L1956-L1979)、および [`lookup_side_mask`](../../crates/sofel-shape/src/layout/apply.rs#L1982-L1996) を新設し、従来の `around`、`scan_next_one`、`scan_prev_one`、`scan_next_side`、および `scan_prev_side` を置き換える。
[`apply_by_rules`](../../crates/sofel-shape/src/layout/apply.rs#L2331-L2502) は `list.side_mask != 0` のとき `Next(0)`、`Prev(0)`、次いで `list.len > 16` 時の `Next(1)` と `Prev(1)` の順に走査とマスク検索を行い、いずれかの段階で `left == 0` になった瞬間に残りの走査とハッシュ検索を省略して `Some(false)` を返す。
さらに `props == 0 && !has_di` のときは `kept_glyph` ループを通さず `b.soa.codepoints` と前側ソアスライスから直接隣接グリフを読み出す。
また [`apply_units`](../../crates/sofel-shape/src/layout/apply.rs#L2505-L2578) と [`apply_units_tail`](../../crates/sofel-shape/src/layout/apply.rs#L2587-L2649) には `masks: &[rules::Mask; 4]` を参照で渡し、64 バイト配列の値コピーを省く。

### 3. `apply_packed_chain_units` による `ChainRulePacked` 直評価と位置別クラスキャッシュ（C1c、C6c）

[`PackedClassSource`](../../crates/sofel-shape/src/layout/apply.rs#L2652-L2656)、[`PackedClassDef`](../../crates/sofel-shape/src/layout/apply.rs#L2658-L2692)、[`resolve_packed_subtable`](../../crates/sofel-shape/src/layout/apply.rs#L2694-L2732)、[`PackedChainCache`](../../crates/sofel-shape/src/layout/apply.rs#L2734-L3078)、および [`apply_packed_chain_units`](../../crates/sofel-shape/src/layout/apply.rs#L3092-L3709)（`#[inline(never)]`）を実装する。
入口で `c.buffer.len` と `c.buffer.backtrack_len()` が `u32` に収まることと先頭候補が `UnitKind::ChainRulePacked { width: 2, .. }` であることを確認し、満たさない場合は即座に [`apply_units_tail`](../../crates/sofel-shape/src/layout/apply.rs#L2587-L2649) へフォールバックする。
`PackedChainCache` は後方 16 位置と前方 16 位置のバッファ添字を `[u32; 16]`、符号点を `[u32; 16]`、状態フラグを `[u8; 16]` で保持し、後方、前方入力、および前方先読みの各クラス値（`[u16; 16]`）と準備済みビットマスク（`u16`）を位置別に遅延キャッシュする。
`subtable` が切り替わったときだけ `resolve_packed_subtable` が `rule_meta >= RULE_META_CLASSES_BASE` の `RuleClassMeta` から `(bt, in, la)` の `PackedClassDef` を解決し、`same_source` が一致する側の準備済みビットマスクはサブテーブルを跨いでも維持する。
ルール照合本体は `ChainRule::from_raw_counts` や `MatchFn` を生成せず `unit.value` からの生ビッグエンディアン `u16` 切片（`bt[]`、`in[]`、`la[]`、`rec[]`）を直接読み出し、`lprops == 0 && !has_di && !per_syl` の `simple_fast` 経路では `out_soa` と `soa` を直接走査し、`props != 0`、`has_di`、または `per_syl` 時は `step_fore_win_entry` および `step_back_win_entry` を使って既存の `IGNORE_*`、ZWNJ、`per_syllable`、`have_separate_output`、およびリガチャ成分規則を再現する。
`matched_positions`（`[usize; 17]`）は勝者が確定するまで確保および書込みを行わず、スキップ経由時だけ `[u8; 16]` のスロット添字を保持して勝者確定後に展開し、`unsafe_to_break_from_outbuffer` 記録のうえで `apply_lookup_from_slice` を呼び出す。
`width != 2`、`RuleMatch::Glyphs`（`rule_meta < RULE_META_CLASSES_BASE`）、`bt_n > 16` または `in_n + la_n > 16`、非ゼロ `first_lig_id` かつ `in_n > 0`、`in_n + 1 > MAX_CONTEXT_LENGTH`、またはスキップウィンドウが 16 位置を超える場合は、すべて `fallback` として [`apply_units_tail`](../../crates/sofel-shape/src/layout/apply.rs#L2587-L2649) へ引き継ぎ、既存の `apply_one_unit` 経路と 100% 等価に処理する。
なお、`apply_by_rules` は [ADR 0474](0474-anchor-fmt3-rem-rules-side-scan-and-deferred-font-float-scale.md) により `!TRACK_UNSAFE`（`PRODUCE_UNSAFE_TO_CONCAT` 無効）時のみ呼ばれるため、`TRACK_UNSAFE` 有効時は従来どおり既存経路が選ばれる。

## 実装しないこと

- `SequenceContext::Classes`（`UnitKind::Rule(2)`）の `apply_packed_chain_units` 統合（C2）は、`PackedChainCache` 初期化費により `NotoNastaliqUrdu-Regular`、`Gulzar-Regular`、`NotoSansDuployan-Regular`、および `NotoSansDevanagari-Regular` の命令数を悪化させたため実装しない。
- `UnitKind::ChainRulePackedClasses` の別列挙子追加（C2b、C4a）は、`UnitKind` の分岐肥大で `NotoSansDuployan-Regular` の命令数を悪化させたため実装しない。
- `fill_deep_side_masks` 分離および `apply_units` の `#[inline(never)]` 化（C4c、C5、C5b、C6、C6b）は、コード配置変動と呼び出し費増加によりサイクル幾何平均を悪化させたため実装しない。
- 展開されない長尺の非パック `UnitKind::ChainRule` への同一キャッシュ拡張は、実フォントの主要ホットパスを占めていないため本 ADR では実装しない。
- `Font` と `ShapePlan` への内部可変性導入（[ADR 0003](0003-crate-layers.md) 違反）、`sofel-shape` の公開 API 追加、ならびに温状態再利用バッファでのヒープ確保追加は行わない。

## 不変条件

- I1: `!TRACK_UNSAFE` 下の `ChainRulePacked`（形式 `6.2`）で同一の先頭、後方、および先読み深度を共有する複数候補規則が競合するとき、`props == 0`、`have_separate_output`（先行複数置換後 `out_soa` 参照）、`GDEF` クラス、ZWNJ、`IGNORE_MARKS`、および `MarkAttachmentType` のすべての条件下で `GSUB` と `GPOS` の出力グリフ列、位置、および `unsafe_to_break` 境界フラグが `ShapePlan::with_eager_lookups()` と一致する。
- I2: `TRACK_UNSAFE`（`BufferFlags::PRODUCE_UNSAFE_TO_CONCAT`）、`RuleMatch::Glyphs`（形式 `6.1`）混在、`bt_n > 16` または `in_n + la_n > 16` の超過規則、Devanagari `pres` 等の `per_syllable` 境界、および空リストや `max_ops = 0` の境界入力においてパニックせず `ShapePlan::with_eager_lookups()` と同一結果へフォールバックする。
- I3: 温状態再利用バッファによる連続整形ループ（`ChainRulePacked` 形式 `6.2` の `GSUB` と `GPOS`、`IGNORE_MARKS` 含む）でヒープ割り当てを 0 回に保つ。
- I4: `sofel-shape` の `#![no_std]` 性（`extern crate alloc`）、`#![forbid(unsafe_code)]`、公開 CAPI カバレッジ、ならびに `sofel-bench --once --filter "shaping"` 全 43 項目の HB 100% 一致を維持する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `props == 0`、`out_soa`、`IGNORE_MARKS`、`MarkAttachmentType`、ZWNJ 混在下での複数 `ChainRulePacked` 形式 `6.2` 競合（`GSUB` と `GPOS`） | `ShapePlan::with_eager_lookups()` とグリフ、位置、フラグが完全一致 | I1 |
| `PRODUCE_UNSAFE_TO_CONCAT`、形式 `6.1` 混在、`> 16` 規則、`per_syllable`（`Deva` `pres`）、空リスト、および `max_ops = 0` | パニック 0 件かつ `ShapePlan::with_eager_lookups()` と一致 | I2 |
| 温状態再利用バッファでの `ChainRulePacked` 形式 `6.2`（`GSUB` と `GPOS`）連続整形 | ヒープ割り当て 0 回 | I3 |
| `check-deps.sh`、`check-capi.sh`、および `sofel-bench --once --filter "shaping"` | 依存違反 0 件、CAPI 2428 件維持、HB 43 項目 100% 一致 | I4 |

## トレードオフ

- `apply_packed_chain_units` と `apply_by_rules` の遅延隣接走査により `Gulzar-Regular`（`-53%` から `-57%` 命令、`-47%` から `-49%` サイクル）と `NotoNastaliqUrdu-Regular`（`-3.6%` から `-4.2%` 命令）および温状態全体（`WARM` `cyc_delta=0.9462`、`ins_delta=0.9261`）が大きく改善した一方、命令列配置と条件増加により `ChainRulePacked` 形式 `6.1` 中心の `NotoSansDuployan-Regular` 温状態は `ins_delta=1.0409`（`0.2465 -> 0.2565` `ins/HB`、`cyc/HB = 0.2221 -> 0.2320`）へ約 4% 後退した。
- `NotoNastaliqUrdu-Regular` の `shaping fa-words.txt` と `shaping fa-thelittleprince.txt` は命令数がそれぞれ `-4.19%` と `-3.57%` 削減されたが、`shape_core_entry` に占める `ChainRulePacked` 照合費の割合が約 6% から 14% にとどまり、残余時間が `apply_by_rules` 辞書検索、`apply_forward` ループ、および `SequenceContext::Classes`（`Rule(2)`）にあるため、両項目の `cyc/HB` を `0.50` 以下へ反転させるには次段でそれらの経路を別 ADR として扱う必要がある。

## 結果

`5609a50d`（`sofel-bench-wave10p`、同時計測 `base-final.tsv`）を基準とした最終 `fat` LTO 対計測（`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`、`shaping` 43 項目、計測時ロードアベレージ 試行側 `7.73 8.44 7.35` → `5.07 7.65 7.11`、基準側 `5.07 7.65 7.11` → `4.31 7.09 6.93`、`scratch/adr0475-shape.tsv`）で次の結果を得た。

- 全 43 項目幾何平均: `cyc_delta=0.9691`（`-3.09%`）、`ins_delta=0.9617`（`-3.83%`）、対 HB 比 `cyc/HB = 0.3833 -> 0.3714`、`ins/HB = 0.3932 -> 0.3781`。
- 温状態 22 項目幾何平均: `cyc_delta=0.9462`（`-5.38%`）、`ins_delta=0.9261`（`-7.39%`）、対 HB 比 `cyc/HB = 0.4938 -> 0.4673`、`ins/HB = 0.5208 -> 0.4823`。
- 初回（冷状態）21 項目幾何平均: `cyc_delta=0.9937`（`-0.63%`）、`ins_delta=1.0005`（`+0.05%`）、対 HB 比 `cyc/HB = 0.2939 -> 0.2920`、`ins/HB = 0.2929 -> 0.2931`。
- `cyc/HB > 0.50` の件数は `19` 件から `19` 件であり、`0.50` 以下の跨ぎは発生しなかった（`NotoNastaliqUrdu-Regular` `shaping fa-thelittleprince.txt` `0.6281 -> 0.6239` `cyc/HB` と `0.8127 -> 0.7837` `ins/HB`、同 `shaping fa-words.txt` `0.6852 -> 0.6857` `cyc/HB` と `0.7560 -> 0.7243` `ins/HB`）。

| 対象 | 入力 | 基準 `cyc/HB` | 試行 `cyc/HB` | `cyc_delta` | 基準 `ins/HB` | 試行 `ins/HB` | `ins_delta` |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `Roboto-Regular` | `shaping en-thelittleprince.txt` | `0.3990` | `0.4023` | `1.0084` | `0.3678` | `0.3680` | `1.0005` |
| `Roboto-Regular` | `first shaping en-thelittleprince.txt` | `0.3944` | `0.3919` | `0.9936` | `0.3560` | `0.3568` | `1.0023` |
| `Roboto-Regular` | `shaping en-words.txt` | `0.4514` | `0.4526` | `1.0028` | `0.4788` | `0.4788` | `1.0001` |
| `Roboto-Regular` | `first shaping en-words.txt` | `0.1576` | `0.1558` | `0.9887` | `0.1358` | `0.1359` | `1.0002` |
| `SourceSerifVariable-Roman` | `shaping react-dom.txt` | `0.4370` | `0.4331` | `0.9912` | `0.3673` | `0.3672` | `0.9997` |
| `SourceSerifVariable-Roman` | `first shaping react-dom.txt` | `0.3387` | `0.3427` | `1.0117` | `0.3104` | `0.3103` | `0.9998` |
| `NotoSansDevanagari-Regular` | `shaping hi-words.txt` | `0.6659` | `0.6840` | `1.0272` | `0.7884` | `0.7882` | `0.9998` |
| `NotoSansDevanagari-Regular` | `first shaping hi-words.txt` | `0.2776` | `0.2763` | `0.9953` | `0.3285` | `0.3280` | `0.9985` |
| `Amiri-Regular` | `shaping fa-thelittleprince.txt` | `0.4044` | `0.4062` | `1.0043` | `0.5333` | `0.5325` | `0.9984` |
| `Amiri-Regular` | `first shaping fa-thelittleprince.txt` | `0.7542` | `0.7435` | `0.9859` | `0.7118` | `0.7120` | `1.0002` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-thelittleprince.txt` | `0.6281` | `0.6239` | `0.9933` | `0.8127` | `0.7837` | `0.9643` |
| `NotoNastaliqUrdu-Regular` | `first shaping fa-thelittleprince.txt` | `0.0380` | `0.0385` | `1.0132` | `0.0547` | `0.0548` | `1.0018` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-words.txt` | `0.6852` | `0.6857` | `1.0008` | `0.7560` | `0.7243` | `0.9581` |
| `NotoNastaliqUrdu-Regular` | `first shaping fa-words.txt` | `0.0184` | `0.0184` | `1.0014` | `0.0275` | `0.0275` | `1.0003` |
| `Gulzar-Regular` | `shaping fa-thelittleprince.txt` | `0.3240` | `0.1668` | `0.5148` | `0.2921` | `0.1380` | `0.4726` |
| `Gulzar-Regular` | `first shaping fa-thelittleprince.txt` | `0.5865` | `0.5939` | `1.0126` | `0.4604` | `0.4600` | `0.9991` |
| `Gulzar-Regular` | `shaping fa-words.txt` | `0.3040` | `0.1617` | `0.5321` | `0.2647` | `0.1132` | `0.4278` |
| `Gulzar-Regular` | `first shaping fa-words.txt` | `0.2179` | `0.2180` | `1.0002` | `0.2182` | `0.2181` | `0.9994` |
| `NotoSansDuployan-Regular` | `shaping duployan.txt` | `0.2221` | `0.2320` | `1.0443` | `0.2465` | `0.2565` | `1.0409` |
| `NotoSansDuployan-Regular` | `first shaping duployan.txt` | `0.7430` | `0.7279` | `0.9798` | `0.7330` | `0.7329` | `0.9998` |
| `Mplus1p-Regular` | `shaping ja-runs.txt` | `0.4817` | `0.4710` | `0.9776` | `0.5829` | `0.5828` | `0.9998` |
| `Mplus1p-Regular` | `first shaping ja-runs.txt` | `0.2971` | `0.2929` | `0.9859` | `0.2551` | `0.2543` | `0.9969` |
| `Mplus1p-Regular` | `shaping ja-runs.txt TTB` | `0.4244` | `0.4293` | `1.0116` | `0.5257` | `0.5257` | `1.0001` |
| `Mplus1p-Regular` | `first shaping ja-runs.txt TTB` | `0.4999` | `0.4968` | `0.9939` | `0.4582` | `0.4594` | `1.0026` |
| `extra/arabic` | `shaping role-default-und` | `0.8568` | `0.8521` | `0.9946` | `0.9362` | `0.9362` | `1.0000` |
| `extra/arabic` | `first shaping role-default-und` | `0.6419` | `0.6256` | `0.9747` | `0.6826` | `0.6842` | `1.0024` |
| `extra/devanagari` | `shaping role-default-und` | `0.9075` | `0.8797` | `0.9694` | `0.8559` | `0.8539` | `0.9977` |
| `extra/devanagari` | `first shaping role-default-und` | `0.0332` | `0.0331` | `0.9982` | `0.0328` | `0.0328` | `1.0000` |
| `extra/khmer` | `shaping role-default-und` | `0.7809` | `0.7943` | `1.0171` | `0.7759` | `0.7739` | `0.9975` |
| `extra/khmer` | `first shaping role-default-und` | `0.5505` | `0.5411` | `0.9829` | `0.5848` | `0.5850` | `1.0004` |
| `extra/myanmar` | `shaping role-default-und` | `0.7206` | `0.7194` | `0.9983` | `0.7843` | `0.7754` | `0.9887` |
| `extra/myanmar` | `first shaping role-default-und` | `0.4460` | `0.4431` | `0.9935` | `0.4380` | `0.4381` | `1.0003` |
| `extra/balinese` | `shaping role-default-und` | `0.1540` | `0.1526` | `0.9905` | `0.1630` | `0.1588` | `0.9742` |
| `extra/balinese` | `first shaping role-default-und` | `0.6836` | `0.6759` | `0.9888` | `0.6609` | `0.6600` | `0.9987` |
| `extra/hebrew` | `shaping role-default-und` | `0.7816` | `0.7828` | `1.0016` | `0.8272` | `0.8271` | `1.0000` |
| `extra/hebrew` | `first shaping role-default-und` | `0.5928` | `0.5844` | `0.9860` | `0.5897` | `0.5917` | `1.0033` |
| `extra/source-serif` | `shaping role-default-und` | `0.6502` | `0.6516` | `1.0021` | `0.6808` | `0.6786` | `0.9968` |
| `extra/source-serif` | `first shaping role-default-und` | `0.5270` | `0.5269` | `0.9997` | `0.4778` | `0.4776` | `0.9997` |
| `extra/source-han` | `shaping role-default-und TTB` | `0.4299` | `0.4528` | `1.0532` | `0.5226` | `0.5226` | `1.0000` |
| `extra/source-han` | `first shaping role-default-und TTB` | `0.7002` | `0.6981` | `0.9970` | `0.6428` | `0.6433` | `1.0008` |
| `extra/amstelvar` | `shaping role-default-und` | `0.6927` | `0.6871` | `0.9919` | `0.7349` | `0.7314` | `0.9953` |
| `extra/amstelvar` | `first shaping role-default-und` | `0.1999` | `0.1971` | `0.9859` | `0.2031` | `0.2038` | `1.0032` |
| `SourceSerifVariable-Roman` | `shaping react-dom.txt wght=500` | `0.4364` | `0.4369` | `1.0011` | `0.3482` | `0.3481` | `0.9998` |

## テスト設計

1. 統合テスト [`adr0475_i1_packed_chain_shared_depths_props0_and_out_soa`](../../crates/sofel-shape/tests/adr0475_packed_chain.rs#L83-L212) で、同一の後方、入力、および先読み深度を共有する 16 件超（17 件）の `ChainRulePacked`（形式 `6.2`）規則、`props == 0` 経路、先行複数置換による `out_soa` 参照、ならびに `GSUB` と `GPOS` の双方での適用が `ShapePlan::with_eager_lookups()` と一致することを検証する（I1）。
2. 統合テスト [`adr0475_i1_i2_packed_chain_ignore_marks_zwnj_and_fallbacks`](../../crates/sofel-shape/tests/adr0475_packed_chain.rs#L215-L344) と [`adr0475_i2_packed_chain_per_syllable_deva`](../../crates/sofel-shape/tests/adr0475_packed_chain.rs#L347-L406) で、`IGNORE_MARKS`、ZWNJ、`MarkAttachmentType`、形式 `6.1`（`RuleMatch::Glyphs`）混在フォールバック、`in_n + la_n > 16` 超過規則フォールバック、`PRODUCE_UNSAFE_TO_CONCAT` 無効化フォールバック、および Devanagari `pres` の `per_syllable` 境界が `ShapePlan::with_eager_lookups()` と一致することを検証する（I1、I2）。
   さらに単体テスト [`adr0475_i2_packed_chain_boundaries_and_max_ops`](../../crates/sofel-shape/src/layout/apply.rs#L13699-L13739) で、空リストの境界入力（`max_ops = 0` も設定するが、空リスト分岐で `max_ops` を参照せず即 `false` を返す）がパニックしないことを検証する（I2）。
   なお、`width != 2` 経路、不正短縮バイト列からのフォールバック、および `missing class meta` の直接構築は上記合成テストに含まれない。
3. 割り当て計測テスト [`adr0475_i3_warm_reused_buffer_packed_chain_zero_alloc`](../../crates/sofel-shape/tests/adr0475_zero_alloc.rs#L65-L184) で、`ChainRulePacked`（形式 `6.2`）の `GSUB` と `GPOS` を含む温状態再利用バッファ連続整形がヒープ割り当て 0 回であることを検証する（I3）。
4. `sh scripts/check-deps.sh`、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `sofel-bench --once --filter "shaping" --testdata target/testdata` で依存向き、公開 CAPI、および実フォント 43 項目の HB 100% 一致を検証する（I4）。

## 受けいれ条件

- A1: テスト設計の単体テストおよび統合テストを含む `cargo +1.99 test -p sofel-shape` と `cargo +1.99 clippy -p sofel-shape --all-targets -- -D warnings` が失敗および警告ゼロで通過すること。
- A2: `sofel-bench --once --filter "shaping" --testdata target/testdata` が終了コード 0（HB 100% 一致）で通過すること。
- A3: `fat` LTO 対計測（`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`）で `ALL` と `WARM` の幾何平均が `cyc_delta < 1.0000` かつ `ins_delta < 1.0000` であり、`Gulzar-Regular` と `NotoNastaliqUrdu-Regular` の温状態命令数が基準を下回ること。
- A4: `cargo +1.99 fmt --check`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`（`2428`）、および `adr-guard`（`check-status`、`check-numbers`、`links`）がすべて通過すること。

## 参考文献

- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0469: ルール探索とマークアタッチメントの遅延マークセット事前構築と短期実行仮説の検証](0469-lazy-mark-set-prepare-for-rules-and-marks.md)
- [ADR 0471: Cursive 逆方向 `IGNORE_FLAGS` 高速走査と `Kept::Cursive` キャッシュ](0471-cursive-prev-scan-and-kept-cursive-cache.md)
- [ADR 0472: 温状態短文字列、`GPOS` 長さ 1 判定、および文脈隣接走査の高速化](0472-warm-short-run-gpos-len1-digest-and-neighbor-fast-paths.md)
- [ADR 0473: 冷多サブテーブル適用維持、検証内側ループと `Budget` 集約、および `MapBuilder` 二方向走査合流](0473-cold-multi-subtable-sanitizer-budget-and-map-merge.md)
- [ADR 0474: `anchor_fmt3` 温化と `marks_fmt1` 予算局所化、ルール隣接走査融合、および浮動小数スケールと `advance` 分岐遅延](0474-anchor-fmt3-rem-rules-side-scan-and-deferred-font-float-scale.md)
