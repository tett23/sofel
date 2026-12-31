# ADR 0463: Arabic ポーズ整理と `joining_with_masks` 融合、スタックゼロ初期化回避、および Indic キャッシュと空ステージ整理

Status: accepted-pending

## 文脈

[ADR 0461](0461-lazy-parsed-cache-multi-word-collect-indic-trigger-and-chain-set-cache.md) を取り込んだ `954aa3f6` の時点の対計測（43 項目）では、全項目幾何平均の対 HarfBuzz（以下 HB）サイクル比は `0.4083` に到達していたが、温状態（`WARM` 22 項目）のホットパスに次の 3 種類のオーバーヘッドが残っていた。

- Arabic シェーパーが、`deallocate_buffer_var`（恒久的に何もしない）や、対象フォントに `stch` が無くフォールバックも不要な場合の `record_stch` および `fallback_shape` ポーズを毎回登録していた。また非 `Mong` スクリプトでも `joining` で `shaper_aux` を書き、続けて `setup_masks_plan` が `0..buffer.len` を再走査して `mask_array[aux]` を OR していた。
- `chain_context_apply_lookup_win`、`context_apply_lookup_win`、および `apply_flat_rule_slices` が `input <= 1` でも 512 B の `MatchPositions`（`[usize; 64]`）をゼロ初期化し、`try_chain_trie_plan` と `try_chain_trie_lazy` も `TrieSearchMemo`（64 要素配列群）を毎回ゼロ初期化した上で `MatchedChainTrie` へ 512 B コピーしていた。さらに純 ASCII かつ `Shaper::Default` 経路では `normalize_ascii_default` と `substitute_pre` の 2 回の全グリフ走査、`position` では `clear_positions` と `h_advances` の 2 回の `Pos` 走査が走っていた。
- Indic シェーパーが `update_consonant_positions` の `0..buffer.len` ループ内で毎回 `buffer.lazy_cache` の `layout_serial` と `indic_pos` の有無を確認し、また `collect_features` がフォントに存在しない `BASIC_FEATURES` ごとに空の `GSUB` ステージを追加していた。

本 ADR は、[ADR 0059](0059-layout-sanitizer-diagnostics.md) I1、再利用バッファのゼロ確保契約（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)、[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）、`sofel-shape` の `#![no_std]`（`extern crate alloc` 範囲）および `#![forbid(unsafe_code)]`、ならびに HB 出力との完全一致を保ったまま、これらを削減する方針を決める。

## 調査した事項

以下の `cyc_delta` と `ins_delta` は試行側 ÷ 基準側のサイクル比と命令数比であり、`1.0000` 未満が改善を表す。
すべて `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`、43 項目）で段階的に検証し、3 案を採用して 2 案を棄却した。

1. `H1a`（採用、Arabic ポーズ整理 + `joining_with_masks` 融合）: `ctrl`（`954aa3f6`）比で `ALL` `cyc_delta` `1.0085`、`ins_delta` `0.9996`（`WARM` `ins_delta` `0.9992`、`COLD` `0.9999`）だった。`extra/arabic` 温状態が `ins_delta` `0.9919`、`Amiri-Regular` 温状態が `0.9953`、`NotoNastaliqUrdu-Regular` `fa-thelittleprince.txt` 温状態が `0.9964` 改善した。
高負荷下（ロードアベレージ `74.91`）のため `cyc_delta` は揺れたが、対象命令数が確実に減ったため採択した。
2. `H1b`（不採用、`apply_present_inner` で `left.count_ones() <= 1` の `load_column` を省略し GPOS の `lc.present[w]` 上書きを抑止）: `H1a` と合わせた状態で `WARM` `ins_delta` `1.0005`（`ALL` `1.0075` / `0.9998`）となり、`extra/balinese` `1.0051`、`extra/devanagari` `1.0035`、`extra/arabic` `1.0026`、`extra/khmer` `1.0023`、`Roboto-Regular` `en-words.txt` `1.0021` が悪化した。1 ルックアップだけの段階でも列キャッシュを外すと `advance_to_next_match` がブルームフィルタ走査へ落ちて命令数が増えるため、`H1b` を棄却して `H1a` のみ残した。
3. `H2`（採用、`MatchPositions` 1 要素スライス化と `TrieSearchMemo<8>` 縮小 + `substitute_pre_ascii_default` / `h_advances_zeroed` 融合）: `H1a` 比で `ALL` `cyc_delta` `0.9937`、`ins_delta` `0.9972`（`WARM` `cyc_delta` `0.9847`、`ins_delta` `0.9945`、`COLD` `ins_delta` `1.0001`）だった。`SourceSerifVariable-Roman` 温状態 `react-dom.txt` が `ins_delta` `0.9753`（`cyc_delta` `0.9310`）、`Roboto-Regular` 温状態 `en-words.txt` が `0.9787`、`en-thelittleprince.txt` が `0.9803`、`SourceSerifVariable-Roman` `wght=500` が `0.9803` 改善した。
4. `H3`（不採用、`Cursive`/`MarkMark` の 1 歩 `prev_input_pos` 高速経路 + `propagate_attachment_offsets` 反復化）: `H2` 比で `ALL` `cyc_delta` `1.0040`、`ins_delta` `1.0003`（`WARM` `cyc_delta` `1.0099`、`ins_delta` `1.0012`）となり、`extra/arabic` 温状態が `1.0097`、`NotoNastaliqUrdu-Regular` 温状態が両入力とも `1.0030`〜`1.0035`、`Amiri-Regular` 温状態が `1.0035` 悪化した。`IgnoreMarks` 指定の直前走査外れ時と多段筆記体チェーン時の `steps` 配列ゼロ初期化が重荷となるため、`H3` をすべて戻した。
5. `H4`（採用、Indic `indic_pos` キャッシュ判定のループ外巻き上げ + 空 `BASIC_FEATURES` ステージ省略）: `H2` 比で `ALL` `cyc_delta` `0.9917`、`ins_delta` `0.9996`（`WARM` `cyc_delta` `0.9923`、`ins_delta` `0.9994`、`COLD` `cyc_delta` `0.9911`、`ins_delta` `0.9997`）だった。`NotoSansDevanagari-Regular` 温状態が `ins_delta` `0.9926`（`cyc_delta` `0.9782`）、`extra/devanagari` 温状態が `0.9947` 改善した。

## 実装すること

以下の行番号は本 ADR 適用後のソースツリーを指す。

### 1. Arabic ポーズ整理と `joining_with_masks` 融合（`H1a`）

[`map.rs`](../../crates/sofel-shape/src/layout/map.rs#L264) に `MapBuilder::has_gsub_feature` を追加する。
[`arabic.rs`](../../crates/sofel-shape/src/shapers/arabic.rs#L173) の `collect_features` で恒久無効だった `deallocate_buffer_var` ポーズを削除し、`record_stch` は `map.has_gsub_feature(Tag(*b"stch"))` が真のときのみ登録する。
`fallback_shape` は `is_arabic` かつ `FEATURES` に非 Syriac なフォールバック対象があるときのみ登録し、不要時は `None` ポーズで `rlig` と `calt` のステージ境界だけを維持する。
なお `map.has_gsub_feature` は GSUB のみを見るため GPOS のみの `stch` では `ap.has_stch` と差が出るが、GSUB に無ければ `record_stch` は不要であり動作は変わらない。
また `collect_features` の `!has_feature` 判定はユーザー指定無効化やビット上限到達時に `plan_data` の `needs_fallback` より広く登録しうるが、`fallback_shape` 冒頭の `!ap.do_fallback` 検査で即座に `false` を返すため安全側である。
また [`joining_with_masks`](../../crates/sofel-shape/src/shapers/arabic.rs#L311) を追加し、[`setup_masks_plan`](../../crates/sofel-shape/src/shapers/arabic.rs#L388) は非 `Mong` スクリプトでは `prev_action` 確定時に `ap.mask_array` を直接 OR して `shaper_aux` 書き込みと 2 周目ループを省く（`Mong` は既存の `joining` + `mongolian_variation_selectors` + OR ループを維持する）。

### 2. スタックゼロ初期化回避と `substitute_pre` / `Pos` 走査融合（`H2`）

[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L6546) に `apply_lookup_from_slice`（8 要素超過スピル用 `#[cold] #[inline(never)] fn apply_lookup_from_spill` あり、[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L6393)）を追加し、`chain_context_apply_lookup_win`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L7120)、`7140` 行目、`7184` 行目）、`context_apply_lookup_win` 内の呼び出し（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L6819)）、および `apply_flat_rule_slices` 内の呼び出し（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L8314)）で `input <= 1` のとき `&mut [idx]` のみ渡して 512 B の `MatchPositions::new()` を避ける。
また [`TrieSearchMemo`](../../crates/sofel-shape/src/layout/apply.rs#L7265) を `const CAP: usize` で総称化し、[`try_chain_trie_plan_apply`](../../crates/sofel-shape/src/layout/apply.rs#L7916) と [`try_chain_trie_lazy_apply`](../../crates/sofel-shape/src/layout/apply.rs#L8003) で `TRIE_INLINE_CAP = 8` を使って検索し、成功時は `memo.in_pos` を直接 `apply_lookup_from_slice` へ渡して `MatchedChainTrie` コピーを省く（8 要素を超える規則は `memo.overflow` で `#[cold]` な `MAX_CONTEXT_LENGTH` 版へフォールバックする）。

[`buffer.rs`](../../crates/sofel-shape/src/buffer.rs#L2831) に `Pos` 配列をゼロ化せず状態フラグだけ整える `Buffer::prepare_positions`、[`font.rs`](../../crates/sofel-shape/src/font.rs#L745) に `Pos::default()` 構築と水平アドバンス書き込みを 1 周で行う `ShapeFont::h_advances_zeroed` を追加する。
[`normalize.rs`](../../crates/sofel-shape/src/normalize.rs#L144) では融合先から再利用するため `map_ascii_miss` を公開し、元の `normalize_ascii_default` に `#[allow(dead_code)]` を付ける。
[`shape.rs`](../../crates/sofel-shape/src/shape.rs#L953) の `substitute_pre` では `Shaper::Default && !has_non_ascii && !HAS_SUBFONT` のときに `setup_masks` と `fallback::recategorize_marks` を先に済ませ、[`substitute_pre_ascii_default`](../../crates/sofel-shape/src/shape.rs#L750) で ASCII cmap 引き、`codepoints` 更新、`digest` 構築、および `GDEF` クラス設定を 1 周に融合する。
[`position`](../../crates/sofel-shape/src/shape.rs#L1296) では `horizontal && !has_h_origin` のときに `prepare_positions` と `h_advances_zeroed` を呼ぶ。

### 3. Indic キャッシュ判定巻き上げと空ステージ省略（`H4`）

[`map.rs`](../../crates/sofel-shape/src/layout/map.rs#L272) に `MapBuilder::gsub_required_tag` を追加し、[`indic.rs`](../../crates/sofel-shape/src/shapers/indic.rs#L333) の `collect_features` では `map.has_feature(t) || req == Some(t)` のときだけ `BASIC_FEATURES` 各段階の `add_gsub_pause(None)` を積む（`GPOS` のみの機能では安全側に空ステージが残る）。
[`update_consonant_positions`](../../crates/sofel-shape/src/shapers/indic.rs#L498) では `layout_serial` 一致と `indic_pos` テーブル有無の判定（`has_cache`、`has_indic_pos`）を `0..buffer.len` ループの外へ巻き上げる。

## 実装しないこと

不採用とした `H1b`（`apply_present_inner` の `left.count_ones() <= 1` における `load_column` 省略と GPOS `lc.present` 更新抑止）および `H3`（`Cursive`/`MarkMark` の 1 歩 `prev_input_pos` 高速経路と `propagate_attachment_offsets` 反復化）は実装しない。

## 不変条件

- I1: Arabic シェーパーは `stch` を GSUB に持つプランでのみ `record_stch`、フォールバックが必要なプランでのみ `fallback_shape` を実行し、`joining_with_masks` は非 `Mong` スクリプトにおいて `prev_action` 上書きおよび前後文脈（`context[0]`、`context[1]`）を含め従来の `joining` + `mask_array` OR と同一のマスク、`safe_to_insert_tatweel`、`unsafe_to_concat`、および `unsafe_to_concat_from_outbuffer` を出力する。
- I2: `apply_lookup_from_slice` は `positions.len() == 1` で開始したあとに後続レコードが残る状態で `MultipleSubst` 等により `count` が増加した場合も `apply_lookup_from_spill` により `MAX_CONTEXT_LENGTH` まで従来と同一に追跡し、`TrieSearchMemo<8>` は `RuleMatch::Classes` 等でインライン容量 `CAP`（8）に達した際に `memo.overflow` により `MAX_CONTEXT_LENGTH` 経路へ再実行される（`RuleMatch::Glyphs` は `la_memo_len` を使わないため溢れずインライン経路で完了する）。
- I3: `substitute_pre_ascii_default` は `Shaper::Default && !has_non_ascii && !HAS_SUBFONT` において `setup_masks`（非 ASCII の画分記号 `U+2044` を含まない前提の動作）と `GDEF` クラス、`digest`、および `cold.lig_props = 0` を従来と同一に維持し、`h_advances_zeroed` は `glyphs.len() != pos.len()` 時にも残余を `Pos::default()` で埋める。
- I4: Indic の空ステージ省略は `map.has_feature(t) || req == Some(t)` が偽のときのみ行い、`WouldSubstituteFeature` が参照する `feature_stage` および `stage_lookups` の対応を壊さない。また `sofel-shape` は `#![no_std]`（`extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、および再利用バッファのゼロ確保契約を維持し、全 43 項目の HB 出力と完全一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `stch` あり / なし、フォールバックあり / なし、`Mong` / 非 `Mong` の Arabic 入力 | 従来と同一のマスクおよび `GSUB` ステージ順序と出力 | I1 |
| `input <= 1` かつ `MultipleSubst` を含む複数レコード連鎖、8 要素超の ChainTrie 規則 | `apply_lookup_from_spill` および `memo.overflow` による `64` 要素フォールバックで出力一致 | I2 |
| `Shaper::Default` 純 ASCII 入力、TTB 回転後非 ASCII、および `horizontal && !has_h_origin` 配置 | `substitute_pre_ascii_default` と `h_advances_zeroed` で従来と同一のグリフと `Pos` 出力 | I3 |
| Indic 一部機能欠落フォント、`required_feature` ありフォント、および全 43 項目の HB 比較 | `WouldSubstituteFeature` と全 43 項目の出力が HB と完全一致 | I4 |

## トレードオフ

- `collect_features` で `map.has_gsub_feature` および `map.has_feature` を事前照会するため、Indic の初回（`ShapePlan::new` を含む冷状態 `first shaping hi-words.txt`）は累積 `ctrl` 比で `ins_delta` `1.0049` とわずかに増えるが、温状態では `NotoSansDevanagari-Regular` `hi-words.txt` が `ctrl` 比 `ins_delta` `0.9937`（`H4` 単体の `H2` 比 `cyc_delta` `0.9782`、`ins_delta` `0.9926`）、`extra/devanagari` が `ctrl` 比 `ins_delta` `0.9936`（`H4` 単体の `H2` 比 `0.9947`）改善し、全体の幾何平均でも冷状態と温状態がともに改善した。
- `TrieSearchMemo<8>` から `MAX_CONTEXT_LENGTH` 版へのスピルや `apply_lookup_from_slice` からのスピルは、超過時に `#[cold] #[inline(never)]` 経路で再実行および退避するため超過規則では僅かな分岐コストを払うが、8 要素以下の通常規則では 1.9 KB 近いゼロ初期化と 512 B コピーを完全に除ける。

## 結果

`954aa3f6` を基準とした `fat` LTO 対計測（`SOFEL_PAIRED_MS=250`、43 項目、ロードアベレージ `63.15 63.27 84.82`）で次の結果を得た。

- 全 43 項目幾何平均: 試行側の対 HB サイクル比 `0.4083`（対計測 `cyc_delta` `0.9939`、`ins_delta` `0.9964`。基準側と丸め後の値がともに `0.4083` なのは別ビルド対計測時の `uptime` および基準側 `hb_cyc` 変動による）。
- 温状態 22 項目幾何平均: `cyc_delta` `0.9918`、`ins_delta` `0.9932`。
- 初回（冷状態）21 項目幾何平均: `cyc_delta` `0.9961`、`ins_delta` `0.9997`。
- 全 43 項目で最大の命令数増加は `NotoSansDevanagari-Regular` 初回 `hi-words.txt` の `ins_delta` `1.0049`（対 HB 比 `0.2996` → `0.3003`）だった。

主な改善項目および変化の大きい項目の結果を下に示す。

| 対象 | 入力 | 基準 → 試行（対 HB サイクル比） | `cyc_delta` | `ins_delta` |
| --- | --- | --- | ---: | ---: |
| `SourceSerifVariable-Roman` | `shaping react-dom.txt` | `0.4604` → `0.4401` | `0.9511` | `0.9756` |
| `Roboto-Regular` | `shaping en-words.txt` | `0.4853` → `0.4833` | `0.9752` | `0.9787` |
| `Roboto-Regular` | `shaping en-thelittleprince.txt` | `0.4344` → `0.4159` | `0.9645` | `0.9802` |
| `SourceSerifVariable-Roman` | `shaping react-dom.txt wght=500` | `0.4586` → `0.4363` | `0.9662` | `0.9809` |
| `extra/arabic` | `shaping role-default-und` | `1.0106` → `1.0141` | `1.0104` | `0.9905` |
| `extra/source-serif` | `shaping role-default-und` | `0.8168` → `0.7752` | `0.9763` | `0.9905` |
| `Mplus1p-Regular` | `shaping ja-runs.txt` | `0.4858` → `0.4895` | `1.0043` | `0.9933` |
| `extra/devanagari` | `shaping role-default-und` | `0.9450` → `0.9714` | `1.0228` | `0.9936` |
| `extra/amstelvar` | `shaping role-default-und` | `0.8721` → `0.8417` | `0.9733` | `0.9937` |
| `NotoSansDevanagari-Regular` | `shaping hi-words.txt` | `0.7199` → `0.7336` | `1.0060` | `0.9937` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-thelittleprince.txt` | `0.7559` → `0.7294` | `0.9110` | `0.9961` |
| `Amiri-Regular` | `shaping fa-thelittleprince.txt` | `0.4645` → `0.4621` | `0.9899` | `0.9970` |

検証コマンドでは、`sofel-bench --testdata target/testdata --once --filter "shaping"`（全 43 項目 HB 一致、終了コード 0）、`cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-shape --all-targets -- -D warnings`、`cargo +1.99 test -p sofel-shape`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`、および `RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` の通過を確認した。

## テスト設計

新規テストは追加せず、`sofel-shape` の既存全テストスイート（`arabic_stch_repeats_tiles_to_fill_the_word`、`arabic_fallback_forms_follow_joining`、`use_mongolian_free_variation_selectors_join`、`adr0243_*`、`adr0449_i5_warm_overflow_skip_links_and_indic_use_zero_alloc`、`shapers` テストを含む）および `sofel-bench --once --filter "shaping"` の全 43 項目 HB 一致検査で I1 から I4 を検証する。
依存、テスト名、skip 0 件、および C API 整合は `sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、および `RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` で確かめる。

## 受けいれ条件

- A1: I1 から I4 を満たし、`sofel-shape` の全テストが通過する。
- A2: `sofel-bench --once --filter "shaping"` で全 43 項目が HB と一致する。
- A3: `fat` LTO 対計測の幾何平均が全 43 項目、温状態 22 項目、および初回 21 項目のすべてで `cyc_delta < 1.0000` かつ `ins_delta < 1.0000` である。
- A4: `cargo +1.99 fmt --check`、`clippy -p sofel-shape --all-targets -- -D warnings`、`check-deps.sh`、`check-test-names.sh`、`count-test-skips.sh`（`0`）、`check-capi.sh`、および `adr-guard` がすべて通過する。

## 参考文献

- [ADR 0059](0059-layout-sanitizer-diagnostics.md)
- [ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)
- [ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- [ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)
- [ADR 0461](0461-lazy-parsed-cache-multi-word-collect-indic-trigger-and-chain-set-cache.md)
