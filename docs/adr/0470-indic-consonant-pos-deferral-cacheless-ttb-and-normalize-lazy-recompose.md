# ADR 0470: Indic 子音位置遅延、冷縦書き 1 パス、`MapBuilder` 特徴表再利用、および正規化段階 3 遅延出力

Status: accepted-pending

## 文脈

[ADR 0469](0469-lazy-mark-set-prepare-for-rules-and-marks.md) の導入後も、HarfBuzz（以下 HB）に対する命令数比が高い項目および冷縦書き（TTB）と初回（`first shaping`）の固定費が残っていた。
具体的には、Indic シェーパーの `update_consonant_positions` が 1 子音音節に対しても全バッファへ `would_substitute` 問い合わせを行っていた（`extra/devanagari` `0.9056`、`NotoSansDevanagari-Regular` `0.83`）。
冷短縦書き（`shape_count == 0 && len < 16`）では `v_advances_and_origins` が `advance_cache` 不在により 2 パスへフォールバックし、さらに `!has_vertical_metrics()` 経路で `scaled_h_extents` をグリフごとに再計算していた（`Mplus1p-Regular` 初回 TTB、`extra/source-han` TTB）。
加えて、`MapBuilder` の `has_feature` と `has_gsub_feature` が特徴列を毎回線形走査した後に `compile` が同じ表を再構築しており、`normalize` 正規化段階 3 も再合成 0 件で `clear_output`、`next_glyph`、および `sync` を無条件実行していた（`extra/hebrew`、`extra/khmer`、`extra/myanmar`、`extra/balinese`、`extra/arabic`）。

本 ADR は、`sofel-shape` の `#![no_std]`（`extern crate alloc`）、`#![forbid(unsafe_code)]`、`Font` および `ShapePlan` への内部可変性禁止（[ADR 0003](0003-crate-layers.md)）、再利用バッファでのゼロ確保契約、ならびに HB 出力との完全一致を保ったまま、これら 3 群の構造的オーバーヘッドを削減する設計を定める。

## 調査した事項

以下の `cyc_delta` と `ins_delta` は試行 ÷ 基準（`impl/adr0469`、`39887402`）のサイクル比と命令数比であり、`1.0000` 未満が改善を表す。
`fat` LTO（`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`）で `shaping` 43 項目を段階的に対計測し、3 群（P1、P2、P3 改）を採用し、P3 のうち `sort_unstable_by_key` 置換のみを不採用とした。

1. **P1（採用、Indic `update_consonant_positions` の 2 子音以上遅延と `would_substitute` および `ip.pref` のダイジェスト枝刈り）**: 基準比で `ALL` `cyc_delta=0.9988`、`ins_delta=0.9998`（`WARM` `ins_delta=0.9996`、`COLD` `cyc_delta=0.9963`、`ins_delta=1.0000`）、`NotoSansDevanagari-Regular` `shaping hi-words.txt` が `171,036,069 -> 168,762,536` 命令（`ins_delta=0.9867`）、同 `first shaping` が `214,391 -> 212,690` 命令（`ins_delta=0.9921`）、`extra/devanagari` `shaping` が `3,277 -> 3,224` サイクル（`cyc_delta=0.9838`）だった。
2. **P2（採用、冷短縦書き 1 パス `v_advances_and_origins` と `!has_vertical_metrics()` の `scaled_h_extents` ループ外括り出し）**: P1 比で `ALL` `cyc_delta=0.9995`、`ins_delta=0.9996`（`COLD` `cyc_delta=0.9988`、`ins_delta=0.9993`）、`Mplus1p-Regular` `first shaping ja-runs.txt TTB` が `62,912 -> 62,548` 命令（`ins_delta=0.9942`）、`extra/source-han` `first shaping TTB` が `300,019 -> 299,606` 命令（`ins_delta=0.9986`）だった。
3. **P3 原案（一部不採用、`sort_unstable_by_key` 置換を含む P3）**: P2 比で `WARM` `ins_delta=0.9953`（`extra/hebrew` `0.9778`、`extra/khmer` `0.9835`、`extra/myanmar` `0.9856`、`extra/balinese` `0.9863`、`extra/arabic` `0.9909`）を得た一方、`COLD` `ins_delta=1.0009`（`extra/khmer` 初回 `1.0067`、`Amiri-Regular` 初回 `1.0046`、`SourceSerifVariable-Roman` 初回 `1.0032`）へ後退した。OpenType の `LangSys` 特徴列およびステージ内探索列は既にほぼ整列済みであるため、安定整列 `sort_by_key`（driftsort）から不安定整列 `sort_unstable_by_key`（複合キー比較）への変更がかえって比較回数を増やした。
4. **P3 改（採用、`MapBuilder` の整列済み特徴表再利用と `normalize` 段階 3 遅延 `clear_output`、`sort_by_key` は維持）**: `sort_by_key` を維持したまま `MapBuilder` の `feature_indices` 再利用と `normalize` 段階 3 遅延化を残したところ、P3 原案比で `COLD` `ins_delta=0.9989`（`cyc_delta=0.9967`）を取り戻し、P2 比で `ALL` `ins_delta=0.9974`、`WARM` `ins_delta=0.9952`、`COLD` `ins_delta=0.9997` を達成した。

## 実装すること

以下の行番号は本 ADR 適用後のソースツリーを指す。

### 1. Indic `update_consonant_positions` の遅延実行とダイジェスト事前枝刈り（P1）

[`IndicPlan::has_consonant_positions`](../../crates/sofel-shape/src/shapers/indic.rs#L351-L357) を追加し、`virama_glyph == 0` または `blwf`、`vatu`、`pstf`、`pref` のすべてが空である場合に位置更新を完全に省略する。
[`initial_reordering`](../../crates/sofel-shape/src/shapers/indic.rs#L1070-L1090) 冒頭の全バッファ走査 `update_consonant_positions` を廃し、[`update_consonant_positions_range`](../../crates/sofel-shape/src/shapers/indic.rs#L533-L625) として範囲走査へ切り替える。
[`initial_reordering_consonant_syllable`](../../crates/sofel-shape/src/shapers/indic.rs#L732-L749) では `limit..end` に子音が `2` つ以上あるか、`has_reph` かつ子音 `1` つで `H + ZWJ` を含む場合にのみ `update_consonant_positions_range` を呼ぶ（1 子音音節では後続処理で `shaper_position` が `BASE_C` または `PRE_C` へ確定上書きされるため出力位置は等価であり、`would_substitute` と `indic_pos` の `max_ops` 消費が減る）。

[`insert_dotted_circles`](../../crates/sofel-shape/src/shapers/syllabic.rs#L27-L57) で破断音節へ点線丸を挿入する前に `buffer.digest.add(glyph)`（[`syllabic.rs#L47`](../../crates/sofel-shape/src/shapers/syllabic.rs#L47)）を呼び、`initial_reordering` 内の `buffer.digest` を健全な上位集合に保つ。
[`WouldSubstituteFeature::may_intersect`](../../crates/sofel-shape/src/shapers/indic.rs#L266-L289) を追加し、[`initial_reordering_consonant_syllable`](../../crates/sofel-shape/src/shapers/indic.rs#L1013-L1017) の `ip.pref` ループ入口で全 `pref` 探索の既知ダイジェストが `buffer.digest` と交差しない場合にループを飛ばす。
[`lookup_would_substitute`](../../crates/sofel-shape/src/layout/would.rs#L272-L276) の遅延キャッシュ経路では、`lc.sync_gsub_only` 直後に既存の `lc.gsub[index]` ダイジェストを確認し、`!entry.digest.may_have(first)` であればハッシュ計算や `lc.would_subst` 挿入の前に `false` を返す（`0` `max_ops` 課金。ハッシュ計算と `would_subst` 挿入を省略する）。

### 2. 冷短縦書き 1 パスと `scaled_h_extents` ループ外括り出し（P2）

[`ShapeFont::v_advances_and_origins`](../../crates/sofel-shape/src/font.rs#L851-L920) において、`has_fast_vertical_metrics() && self.font.has_vertical_metrics()` を満たすものの `advance_cache` または `vertical` が未生成である場合、`!self.varied` に限り [`font.rs#L912-L919`](../../crates/sofel-shape/src/font.rs#L912-L919) で `scaled_v_advance` と `v_origin_scaled` を 1 パスで計算して `true` を返す。
[`ShapeFont::origins`](../../crates/sofel-shape/src/font.rs#L984-L1030) では `!direction && self.subfont.is_none() && !self.font.has_vertical_metrics() && !self.font.has_direct_vertical_origins()` のとき `scaled_h_extents` をバッチ外へ 1 回だけ括り出し、[`lookup_v_origin`](../../crates/sofel-shape/src/font.rs#L1039-L1149)（`1060-1084` 行目）がその値を参照してグリフごとの再計算を省く。

### 3. `MapBuilder` 特徴表再利用と正規化段階 3 遅延 `clear_output`（P3 改）

[`MapBuilder`](../../crates/sofel-shape/src/layout/map.rs#L165-L177) に `feature_indices: [Option<Vec<(Tag, u16)>>; 2]` を追加し、[`ensure_feature_indices`](../../crates/sofel-shape/src/layout/map.rs#L255-L272) で `GSUB` と `GPOS` の整列済み `(Tag, u16)` 表を必要なテーブルごとに 1 回だけ構築する。
[`has_feature`](../../crates/sofel-shape/src/layout/map.rs#L275-L281) と [`has_gsub_feature`](../../crates/sofel-shape/src/layout/map.rs#L284-L288) は `&mut self` を取り二分探索を行い、[`compile`](../../crates/sofel-shape/src/layout/map.rs#L437-L448) は既に生成済みの `feature_indices` を `take()` で再利用する。

[`normalize_with`](../../crates/sofel-shape/src/normalize.rs#L518-L738) の正規化段階 3（`655-737` 行目の再合成）では、`buffer.soa` を走査して最初の `c.compose(starter_cp, cur_cp)` と `nominal_glyph(font, composed)` の同時命中が出るまで `clear_output()` および `next_glyph()` を遅延し、初命中時にのみ `buffer.clear_output()` と `buffer.next_glyphs(idx.wrapping_add(1))` を実行して後続の `buffer.have_output` ループおよび `buffer.sync()` へ合流する。

## 実装しないこと

- `Table::features_map`（[`layout/mod.rs`](../../crates/sofel-shape/src/layout/mod.rs#L1258-L1285)）および `MapBuilder::compile` の `tail` 整列（[`layout/map.rs`](../../crates/sofel-shape/src/layout/map.rs#L566-L569)）における `sort_unstable_by_key` への置換は、`COLD` の命令数増加を招くため実装しない。
- `Font` や `ShapePlan` への内部可変性（[ADR 0003](0003-crate-layers.md) 違反）、`crates/sofel-shape` の公開 API 変更、および温状態再利用バッファでのヒープ確保追加は行わない。

## 不変条件

- I1: Indic の `update_consonant_positions_range` 遅延実行、`insert_dotted_circles` における `buffer.digest` 更新、`ip.pref.may_intersect` 事前検査、および `lookup_would_substitute` の既存 `lc.gsub[index].digest` 事前枝刈りは、`0` と `1` グリフ音節、`1` 子音音節、`Ra + H + C`、`Ra + H + C + H + ZWJ`、複数子音合字、点線丸挿入を含むすべての入力と冷温両バッファで `ShapePlan::with_eager_lookups()` と同一のグリフ、クラスタ、フラグ、位置を返し、`!entry.digest.may_have(first)` 時は `max_ops` を消費せず `lc.would_subst` へ書き込まない。
- I2: 冷短縦書きのキャッシュ無し 1 パス `v_advances_and_origins`（`!self.varied` 時。`varied == true` でキャッシュ不在時は `false` を返して既存経路へ戻る）および `origins` の括り出し `scaled_h_extents` は、`VORG`、`vmtx + glyf`、および縦書き指標なしフォールバックの各フォントにおいて長さ `0`、`1`、`2`、`15`、`16` の冷実行と温実行とも `Instance::scaled_v_advance_with_scratch` および `Instance::scaled_v_origin_with_scratch` と同一の位置を出力する。
- I3: `MapBuilder::ensure_feature_indices` は `LangSys` 内の重複タグ先勝ち規約を維持した `Map` を構築し、正規化段階 3 の遅延 `clear_output` は空、`1` グリフ、非再合成マーク列、途中初再合成、連続再合成のすべてで `ShapePlan::with_eager_lookups()` と一致する。
- I4: `sofel-shape` は `#![no_std]`（`extern crate alloc`）、`#![forbid(unsafe_code)]`、温状態再利用バッファでのゼロ割り当て契約、および `sofel-bench --once --filter "shaping"` 全 43 項目の HB 出力完全一致を維持する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空、`1` グリフ、`1` 子音、`Ra + H + C (+ H + ZWJ)`、複数子音合字、破断音節（冷および温） | `ShapePlan::with_eager_lookups()` と全出力一致 | I1 |
| `lc.gsub[index]` 既構築かつ `!entry.digest.may_have(first)` の `would_substitute` 問い合わせ | `false`、消費 `max_ops = 0`、`lc.would_subst` 未書き込み | I1 |
| `VORG`、`vmtx + glyf`、および縦メトリクス無しフォントでの長さ `0`、`1`、`2`、`15`、`16` の冷温 TTB 整形 | `Instance` 個別問い合わせおよび温キャッシュ実行と完全一致 | I2 |
| `LangSys` 重複タグあり `Arab` 計画、ならびに空、`1` 文字、非合成、途中初合成、連続合成の正規化 | `ShapePlan::with_eager_lookups()` と完全一致 | I3 |
| `sofel-bench --once --filter "shaping"` 全 43 項目、`check-deps.sh`、および既存ゼロ確保テスト | HB 100% 一致、依存違反なし、温経路ゼロ確保維持 | I4 |

## トレードオフ

- `MapBuilder` は `has_feature` または `has_gsub_feature` を呼ぶシェーパー（`Indic` と `Arabic`）でのみ `feature_indices` を構築して `compile()` へ引き渡すため、`MapBuilder` 本体のスタックサイズは `Option<Vec<(Tag, u16)>>` 2 要素分（48 バイト）増えるが、ヒープ割り当て回数は従来と同等以下となる。
- `initial_reordering_consonant_syllable` は `ip.has_consonant_positions()` が真のときに音節範囲 `limit..end` の子音数走査を行うため、`extra/devanagari` のような 2 子音以上音節では走査 1 回分増える一方、`normalize` 段階 3 遅延化との相乗により実命令数は `17,536 -> 17,477`（`0.9966`）へ純減している。

## 結果

`impl/adr0469`（`39887402`）を基準（開始時ロードアベレージ `6.41 5.99 6.94` → 終了時 `6.18 6.00 6.89`）とした `fat` LTO 対計測（`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`、`shaping` 43 項目、最終実装計測時ロードアベレージ `7.53 5.99 6.14` → `6.49 5.94 6.12`）で次の結果を得た。

- 全 43 項目幾何平均: `cyc_delta=0.9964`（`-0.36%`）、`ins_delta=0.9969`（`-0.31%`）、対 HB 比 `cyc/HB = 0.3971 -> 0.3975`、`ins/HB = 0.4079 -> 0.4066`。
- 温状態 22 項目幾何平均: `cyc_delta=0.9957`（`-0.43%`）、`ins_delta=0.9946`（`-0.54%`）、対 HB 比 `cyc/HB = 0.5179 -> 0.5178`、`ins/HB = 0.5489 -> 0.5460`。
- 初回（冷状態）21 項目幾何平均: `cyc_delta=0.9971`（`-0.29%`）、`ins_delta=0.9993`（`-0.07%`）、対 HB 比 `cyc/HB = 0.3006 -> 0.3014`、`ins/HB = 0.2989 -> 0.2986`。

| 対象 | 入力 | 基準命令数 → 試行命令数 | `cyc_delta` | `ins_delta` | 試行 `cyc/HB` | 試行 `ins/HB` |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `NotoSansDevanagari-Regular` | `shaping hi-words.txt` | `171,036,069 -> 166,513,154` | `1.0024` | `0.9736` | `0.7144` | `0.8177` |
| `NotoSansDevanagari-Regular` | `first shaping hi-words.txt` | `214,391 -> 210,964` | `0.9835` | `0.9840` | `0.2931` | `0.3394` |
| `extra/hebrew` | `shaping role-default-und` | `12,296 -> 12,021` | `0.9672` | `0.9776` | `0.7781` | `0.8272` |
| `extra/khmer` | `shaping role-default-und` | `8,864 -> 8,713` | `0.9689` | `0.9830` | `0.7867` | `0.8106` |
| `extra/myanmar` | `shaping role-default-und` | `15,084 -> 14,862` | `0.9818` | `0.9853` | `0.7438` | `0.8208` |
| `extra/balinese` | `shaping role-default-und` | `13,252 -> 13,064` | `0.9821` | `0.9858` | `0.1583` | `0.1671` |
| `extra/arabic` | `shaping role-default-und` | `16,089 -> 15,938` | `0.9834` | `0.9906` | `0.8586` | `0.9523` |
| `Amiri-Regular` | `shaping fa-thelittleprince.txt` | `227,864,386 -> 226,839,394` | `0.9838` | `0.9955` | `0.4533` | `0.5846` |
| `extra/devanagari` | `shaping role-default-und` | `17,536 -> 17,477` | `0.9756` | `0.9966` | `0.9299` | `0.9026` |
| `extra/devanagari` | `first shaping role-default-und` | `501,975 -> 500,156` | `1.0060` | `0.9964` | `0.0354` | `0.0340` |
| `Mplus1p-Regular` | `first shaping ja-runs.txt TTB` | `62,899 -> 62,659` | `0.9941` | `0.9962` | `0.4952` | `0.4579` |
| `extra/source-han` | `first shaping role-default-und TTB` | `299,625 -> 299,485` | `0.9901` | `0.9995` | `0.7311` | `0.6837` |
| `extra/source-han` | `shaping role-default-und TTB` | `2,406 -> 2,408` | `1.0145` | `1.0008` | `0.4685` | `0.5586` |

## テスト設計

1. 単体テスト [`adr0470_i1_lookup_would_substitute_digest_pre_prune_skips_memo_and_ops`](../../crates/sofel-shape/src/layout/would.rs#L653-L696) で、`lc.gsub[index]` 既構築時の `!entry.digest.may_have(first)` 事前枝刈りが `max_ops` 消費ゼロかつ `lc.would_subst` 非挿入で `false` を返すことを検証する（I1）。
2. 統合テスト [`adr0470_i1_indic_deferred_consonant_pos_and_pref_digest_match_eager`](../../crates/sofel-shape/tests/adr0470_indic_ttb_and_normalize.rs#L72-L186) で、Indic 各種音節境界（Devanagari `dev2`）および点線丸挿入が `with_eager_lookups()` と一致することを検証する（I1）。
3. 統合テスト [`adr0470_i2_cold_short_ttb_v_advances_and_origins_and_fallback_h_extents`](../../crates/sofel-shape/tests/adr0470_indic_ttb_and_normalize.rs#L204-L304) で、`VORG`、`vmtx + glyf`、および縦書き指標無しフォントの冷温 TTB 境界（`0`、`1`、`2`、`15`、`16`）を検証する（I2）。
4. 統合テスト [`adr0470_i3_map_builder_reuse_and_normalize_lazy_stage3_match_eager`](../../crates/sofel-shape/tests/adr0470_indic_ttb_and_normalize.rs#L307-L387) で、重複タグあり `Arab` 計画と正規化段階 3 各境界での一致を検証する（I3）。
5. `./target/lto/release/sofel-bench --once --filter "shaping" --testdata target/testdata` で実フォント 43 項目の HB 100% パリティ（終了コード 0）を検証する（I4）。

## 受けいれ条件

- A1: テスト設計の単体テストおよび統合テスト 3 件を含む `cargo +1.99 test -p sofel-shape` と `cargo +1.99 clippy -p sofel-shape --all-targets -- -D warnings` が失敗および警告ゼロで通過すること。
- A2: `./target/lto/release/sofel-bench --once --filter "shaping" --testdata target/testdata` が終了コード 0（HB 100% 一致）で通過すること。
- A3: `fat` LTO 対計測（`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`）で `ALL`、`WARM`、`COLD` のすべての幾何平均が `cyc_delta < 1.0000` かつ `ins_delta < 1.0000` であること。
- A4: `cargo +1.99 fmt --check`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `adr-guard`（`check-status`、`check-numbers`、`links`）がすべて通過すること。

## 参考文献

- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0461: `LazyParsedCache` 遅延初期化、多ワード `collect_words_into`、Indic トリガ短絡、`chain_rules` 添字キャッシュ、および冷経路 `hit_mask` 維持](0461-lazy-parsed-cache-multi-word-collect-indic-trigger-and-chain-set-cache.md)
- [ADR 0468: 温状態短文字列の直接ダイジェスト適用と would_substitute メモ化](0468-short-run-direct-digest-and-would-subst-memo.md)
- [ADR 0469: ルール探索とマークアタッチメントの遅延マークセット事前構築と短期実行仮説の検証](0469-lazy-mark-set-prepare-for-rules-and-marks.md)
