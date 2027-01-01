# ADR 0468: 温状態短文字列の直接ダイジェスト適用と would_substitute メモ化

Status: accepted-pending

## 文脈

7 件の温状態短文字列ベンチマーク（`extra/arabic`、`extra/devanagari`、`extra/amstelvar`、`extra/khmer`、`extra/myanmar`、`extra/hebrew`、`extra/source-serif`）は、いずれも 2 から 6 グリフの小規模入力である。
にもかかわらず、[`apply_map`](../../crates/sofel-shape/src/layout/apply.rs#L11497) の温状態経路はすべての長さで `collect_present` を呼び出し、`GlyphLookups::dir[2048]` 走査と `lc.column` ビット行列構築を実行していたため、2 から 12 グリフ程度の入力では前処理費用が実適用費用を上回っていた。

一方で、過去の探索仮説 `W2`（`apply_present_inner` 内部から `lc.column` を除去する案）は、`GPOS` の `apply_pairs` 内 [`apply_known_pairs`](../../crates/sofel-shape/src/layout/apply.rs#L9459) が `lc.column` に依存して高スループットを保っていたため、`Roboto-Regular` `en-words.txt` の後退により不採用となった。
加えて、`shapers/indic` などが呼び出す [`lookup_would_substitute`](../../crates/sofel-shape/src/layout/would.rs#L239) は、温状態かつ 1 から 3 グリフの頻出問い合わせでも毎回 `LazySubtableCache` からサブテーブルを再構築していた。

本 ADR は、`sofel-shape` の `#![no_std]`（`extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、`Font` と `ShapePlan` への内部可変性禁止（[ADR 0003](0003-crate-layers.md)）、再利用バッファ温状態でのゼロ割り当て、ならびに HarfBuzz（以下 HB）との出力完全一致を保ったまま、温状態の短い `GSUB` 実行における直接ダイジェスト分岐（D1）と `would_substitute` メモ化（D2）を導入する方針を定める。

## 調査した事項

以下の `cyc_delta` と `ins_delta` は試行 ÷ 基準（`impl/adr0467`、`81e2acba`）のサイクル比と命令数比であり、`1.0000` 未満が改善を表す。
`fat` LTO（`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`）による `shaping` 43 項目の対計測で複数の設計案を検証し、効果が確認された変更だけを残した。

1. 案 A（却下、`GSUB` と `GPOS` の双方を `len <= 8` で直接ダイジェスト化する案）: `extra/amstelvar`（`ins_delta=0.9061`）、`extra/source-serif`（`0.9229`）、`extra/arabic`（`0.9255`）を大きく改善した一方、`GPOS` から `lc.column` を外したことで `apply_known_pairs` が無効化され、`Roboto-Regular` `en-words.txt` が `ins_delta=1.0619` へ悪化した。さらに `NotoSansDevanagari-Regular` `hi-words.txt`（`1.1354`）、`Mplus1p-Regular` `TTB`（`1.1169`）、`extra/devanagari`（`1.3555`）、`extra/khmer`（`1.3508`）、`extra/hebrew`（`1.0975`）、`extra/source-han`（`1.2380`）でも悪化し、全体 `ALL cyc_delta=1.0349`、`ins_delta=1.0232` で却下した。
2. 案 B（部分的採用、`would_subst` メモ化と `apply_present_inner` からの `LazyParsedCache` 除去）: `LazyLayoutCache` 上の 128 スロット `would_subst` メモ単体は `Roboto-Regular` `en-words.txt`（`ins_delta=0.9951`）、`extra/devanagari`（`0.9975`）、`NotoSansDevanagari-Regular` `hi-words.txt`（`0.9982`）を改善した。しかし `apply_present_inner` からスタック上の `LazyParsedCache` を除くと、`NotoSansDuployan-Regular` `duployan.txt` が `ins_delta=1.0084`（`cyc_delta=1.0090`）へ悪化したため、`apply_present_inner` の `LazyParsedCache` は維持し、短い `GSUB` 専用経路（[`apply_short_warm_gsub`](../../crates/sofel-shape/src/layout/apply.rs#L10174)）側でのみ省略した。
3. 案 C（却下、`apply_present_inner` の長短複製と無条件 `ApplyContext::new`）: `apply_present_inner` を `len > 16` 用に分岐複製するとコード膨張により `Gulzar-Regular` `fa-thelittleprince.txt` が `ins_delta=1.0121` へ悪化し、短い `GSUB` 経路の先頭で無条件に `ApplyContext::new` を作ると命中 0 件の実行（`extra/source-han` `1.0580`、`Mplus1p-Regular` `TTB` `1.0908`）が悪化した。このため `apply_present_inner` は単一のまま保ち、休止関数（`pause`）が無い計画では最初の命中まで `ApplyContext::new` を遅延した。
4. 案 D（却下、`LazyLayoutCache` 上の `plan.serial` 連動 `ShortLookupHot` 配列と文字集合事前走査）: アクティブ探索の圧縮コピーを `plan.serial` でキャッシュする案は、`Mplus1p-Regular` `ja-runs.txt` の `Hani`、`Kana`、`Hira`、`Latn` 切り替えで `serial` が毎回切り替わって配列再構築が多発し、`Mplus1p-Regular` `LTR`（`ins_delta=1.0462`）、`TTB`（`1.1610`）、`ALL`（`ins_delta=1.0042`）が悪化したため差し戻した。
5. 閾値および適用対象（`FastShapeCaps::short_warm_gsub` と `SHORT_WARM_LIMIT`）の調整: `GPOS` を除外して `GSUB` のみに限定し、さらに [`FastShapeCaps::short_warm_gsub`](../../crates/sofel-shape/src/plan.rs#L720-L725) で縦書き方向、`lookups[GSUB].len() > 40`、および `GlyphLookups` が勝る `Shaper::{Indic, Khmer, Use, Hebrew}` を除外した上で、`SHORT_WARM_LIMIT` を `8`、`12`、`16` で比較した。上限 `8` は `ALL cyc_delta=0.9931`、`ins_delta=0.9921`、`16` は `ALL cyc_delta=0.9956`、`ins_delta=0.9909` で `12` に比べサイクルが悪化したため、`SHORT_WARM_LIMIT = 12` を採択した。
6. 案 E（見送り、`into_glyph_buffer`、`into_unicode`、および `Buffer::clear` の削減）: D3 候補を点検したところ、すでに再利用バッファでは追加割り当てゼロかつ最小のフィールド初期化のみを行っていたため変更しなかった。

## 実装すること

以下の行番号は本 ADR 適用後のソースツリーを指す。

### 1. 計画時の短文字列高速経路判定（`FastShapeCaps::short_warm_gsub`）

[`FastShapeCaps`](../../crates/sofel-shape/src/plan.rs#L311-L318) に `pub(crate) short_warm_gsub: bool`（[`plan.rs#L317`](../../crates/sofel-shape/src/plan.rs#L317)）を追加し、[`ShapePlan::new_from_layout`](../../crates/sofel-shape/src/plan.rs#L720-L725) で `!props.direction.is_vertical() && map.lookups[GSUB].len() <= 40 && !matches!(shaper, Shaper::Indic | Shaper::Khmer | Shaper::Use | Shaper::Hebrew)` を事前計算する。
これにより `apply_map` 側の分岐条件を実行時ループ外の定数参照に保つ。

### 2. 温状態の短い `GSUB` 直接ダイジェスト適用（`apply_short_warm_gsub`）

[`apply_map`](../../crates/sofel-shape/src/layout/apply.rs#L11544-L11548) の温状態分岐で、`table == GSUB && buffer.len <= SHORT_WARM_LIMIT && plan.fast_caps.short_warm_gsub`（[`SHORT_WARM_LIMIT = 12`](../../crates/sofel-shape/src/layout/apply.rs#L10149)）を満たすとき `collect_present` を呼ばずに [`apply_short_warm_gsub`](../../crates/sofel-shape/src/layout/apply.rs#L10174-L10350) へ分岐する。

[`apply_short_warm_gsub`](../../crates/sofel-shape/src/layout/apply.rs#L10181-L10184) は先頭で `lc.present.clear()` と `lc.column_word = usize::MAX` を設定し、直前の長文字列実行が残した列キャッシュ状態を無効化する。
その後、[`buffer_mask_union`](../../crates/sofel-shape/src/layout/apply.rs#L10151-L10160) で得たバッファマスク和と `buffer.digest` を使い、休止関数（`stage.pause`）が全く無い計画では [`ShortWarmHit`](../../crates/sofel-shape/src/layout/apply.rs#L10162-L10171) に最初の命中探索を捕捉するまで `ApplyContext::new` を作らずに `digest.may_intersect` と `digest_second.may_intersect`（`!TRACK_UNSAFE && !has_default_ig` の場合）を検査し、命中時にのみ `ApplyContext::new` と `apply_string` を呼ぶ。
休止関数がある計画ではステージごとに同様の走査を行い、`pause` 変更時に `buffer.update_digest()` と `buf_masks` を更新する。

### 3. `would_substitute` メモ化（`WouldSubstEntry` と `lookup_would_substitute`）

[`LazyLayoutCache`](../../crates/sofel-shape/src/buffer.rs#L1545) に `would_subst: Option<Box<[WouldSubstEntry; 128]>>` を追加し、要素型 [`WouldSubstEntry`](../../crates/sofel-shape/src/buffer.rs#L1549-L1558)（`lookup_index`、`zero_context`、`len`、`result`、`ops_cost`、`g0`、`g1`、`g2`）を定義する。
テーブル切替時または再初期化時の [`reset_tables`](../../crates/sofel-shape/src/buffer.rs#L1819-L1821) では割り当て済み配列を既定値で埋めて再割り当てを避ける。

[`lookup_would_substitute`](../../crates/sofel-shape/src/layout/would.rs#L272-L385) の遅延キャッシュ経路では、`glyph_len <= 3 && (lc.warm || buf.shape_count > 0)` を満たす場合に 128 スロットの直接マップハッシュを引く。
命中時は記録済みの `ops_cost` を `c.charge_ops` で課金してから `hit.result` を返し、外れ時は `buf.successful` が保たれた場合のみ結果と `ops_cost` を記録する（`would_subst` 本体は最初の書き込み時に 1 回だけヒープ確保する）。

## 実装しないこと

- `GPOS` における `collect_present` と `lc.column` の省略は、`apply_known_pairs` の高速化を壊し `Roboto-Regular` `en-words.txt` を悪化させるため実装しない。
- 縦書き実行、`lookups[GSUB].len() > 40`、および `Shaper::{Indic, Khmer, Use, Hebrew}` への `apply_short_warm_gsub` 適用は、`GlyphLookups` による絞り込みより劣るため実装しない。
- `apply_present_inner` からの `LazyParsedCache` 除去は `NotoSansDuployan-Regular` を悪化させるため実装しない。
- `Font` や `ShapePlan` への内部可変キャッシュ追加（[ADR 0003](0003-crate-layers.md) 違反）および `LazyLayoutCache` 上の `plan.serial` 連動圧縮探索配列は実装しない。
- `into_glyph_buffer`、`into_unicode`、および `Buffer::clear` は既に最小構成のため変更しない。

## 不変条件

- I1: `apply_short_warm_gsub` は、空入力、`1` グリフ、`12` グリフ境界、`13` グリフ以上、GSUB 途中展開による `12` グリフ超過、長文字列実行の直後（`lc.column_word` が古い状態）、複数ステージ休止関数、ならびに `PRODUCE_UNSAFE_TO_CONCAT` フラグ有効時のすべてにおいて、`ShapePlan::with_eager_lookups()` と同一のグリフ列、クラスタ、フラグ、位置出力を返す。
- I2: `LazyLayoutCache::would_subst` によるメモ化は、非ゼロかつ一意な `layout_serial`（`NEXT_FONT_SERIAL` が保証）を持つ遅延テーブル上の 1 から 3 グリフ問い合わせにおいて非メモ化実行と同じ真偽値と `ops_cost` 課金を返し、`zero_context` の違いを混同せず、`max_ops` 枯渇時に失敗状態を汚染せず、`layout_serial` 更新時に無効化され、`buf.shape_count == 0` かつ非温状態の一発呼び出しでは確保されない。
- I3: `sofel-shape` は `#![no_std]`（`extern crate alloc` 範囲）および `#![forbid(unsafe_code)]` を保ち、既存の再利用バッファゼロ割り当て契約および `sofel-bench --once --filter "shaping"` 全 43 項目の HB 出力完全一致を維持する。

| 入力と境界条件 | 期待 | 不変条件 |
| --- | --- | --- |
| 長文字列（15 グリフ、2 回整形）直後の 0、1、4（4 から 16 へ GSUB 途中で膨張）、12、13 グリフ入力および `PRODUCE_UNSAFE_TO_CONCAT` | `ShapePlan::new` と `with_eager_lookups()` の出力（グリフ、クラスタ、フラグ、位置）が完全一致 | I1 |
| 遅延 `Table::for_planning` 上の `would_subst` 連続呼出、`zero_context` 切替、`max_ops` 枯渇、および `layout_serial` 更新 | 同一結果と同一 `ops_cost` 課金を返し、枯渇汚染や旧シリアル誤一致を起こさない | I2 |
| `sofel-bench --once --filter "shaping"` 全 43 項目、`cargo test -p sofel-shape`、および `check-deps.sh` | 43 項目すべて HB と出力一致、単体と結合の全テスト通過、禁止依存追加なし | I3 |

## トレードオフ

- `WouldSubstEntry` 128 スロット（`Box<[WouldSubstEntry; 128]>`、24 バイト × 128 = 3,072 バイト）は 1 回目の条件付き `would_substitute` 書き込み時にヒープへ 3 KiB を確保する一方、`buf.shape_count == 0 && !lc.warm` の一発冷状態経路には一切割り当てず、直接マップの衝突上書きだけを許すことで探索負荷を定数時間に抑えている。
- `apply_short_warm_gsub` は `collect_present` の `O(len)` 列収集を省く代わりにマスク一致する最大 40 件の探索の `digest` と `digest_second` を順に判定する。探索数 40 かつ長さ 12 以下に限定することで、零命中時のオーバーヘッドを最小化し、より大きい表や複雑用字系は従来の `GlyphLookups` 経路へ委ねている。

## 結果

`impl/adr0467`（`81e2acba`）を基準（`ctrl`、基準時ロードアベレージ `12.06 19.26 29.08` → `9.87 17.60 27.90`）とした `fat` LTO 対計測（`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`、`shaping` 43 項目、本実装計測時ロードアベレージ `9.98 9.49 10.46` → `11.34 9.94 10.58`）で次の結果を得た。

- 全 43 項目幾何平均: 対 HB サイクル比 `0.4024` → `0.4003`（`cyc_delta=0.9921`）、対 HB 命令数比 `0.4119` → `0.4083`（`ins_delta=0.9911`）。
- 温状態 22 項目幾何平均: 対 HB サイクル比 `0.5321` → `0.5248`（`cyc_delta=0.9832`）、対 HB 命令数比 `0.5595` → `0.5500`（`ins_delta=0.9827`）。
- 初回（冷状態）21 項目幾何平均: 対 HB サイクル比 `0.3003` → `0.3015`（`cyc_delta=1.0015`）、対 HB 命令数比 `0.2989` → `0.2988`（`ins_delta=1.0000`）。

| 対象（温状態） | 入力 | 基準命令数 → 試行命令数 | `ins_delta` | `cyc_delta` | 試行 `ins/HB` |
| --- | --- | ---: | ---: | ---: | ---: |
| `extra/amstelvar` | `role-default-und` | `4740` → `4261` | `0.8989` | `0.8512` | `0.7813` |
| `extra/arabic` | `role-default-und` | `18050` → `16541` | `0.9164` | `0.8960` | `0.9883` |
| `extra/source-serif` | `role-default-und` | `6058` → `5664` | `0.9350` | `0.8989` | `0.7127` |
| `extra/myanmar` | `role-default-und` | `15381` → `15099` | `0.9817` | `0.9366` | `0.8339` |
| `extra/devanagari` | `role-default-und` | `17542` → `17553` | `1.0006` | `0.9842` | `0.9065` |
| `extra/khmer` | `role-default-und` | `8856` → `8867` | `1.0012` | `0.9899` | `0.8249` |
| `extra/balinese` | `role-default-und` | `13373` → `13384` | `1.0008` | `1.0000` | `0.1712` |
| `extra/hebrew` | `role-default-und` | `12260` → `12271` | `1.0009` | `0.9923` | `0.8444` |
| `extra/source-han` | `role-default-und TTB` | `2395` → `2406` | `1.0046` | `1.0146` | `0.5581` |
| `Roboto-Regular` | `en-words.txt` | `51884822` → `49754224` | `0.9589` | `0.9713` | `0.4927` |
| `Mplus1p-Regular` | `ja-runs.txt` | `117769267` → `112818933` | `0.9580` | `0.9798` | `0.6273` |
| `Mplus1p-Regular` | `ja-runs.txt TTB` | `128639719` → `129106396` | `1.0036` | `1.0116` | `0.5601` |
| `Gulzar-Regular` | `fa-words.txt` | `2510093831` → `2461526656` | `0.9807` | `1.0551` | `0.2719` |
| `SourceSerifVariable-Roman` | `react-dom.txt` | `354161560` → `350563575` | `0.9898` | `0.9878` | `0.3725` |
| `NotoSansDevanagari-Regular` | `hi-words.txt` | `171094670` → `171258891` | `1.0010` | `0.9985` | `0.8412` |
| `NotoNastaliqUrdu-Regular` | `fa-words.txt` | `569847909` → `569997368` | `1.0003` | `1.0825` | `0.8516` |

## テスト設計

- I1 を検証する統合テスト [`adr0468_i1_short_warm_gsub_matches_eager_across_boundaries`](../../crates/sofel-shape/tests/adr0468_short_warm_and_would_memo.rs#L53) は、長文字列（15 グリフ）で `lc.warm = true` と `lc.column_word = 0` を作った直後に `0`、`1`、`4`（`MultipleSubst` で `16` グリフへ膨張）、`12`、`13` グリフ、および `PRODUCE_UNSAFE_TO_CONCAT` の各境界で `ShapePlan::new` と `with_eager_lookups()` の出力を比較する（複数ステージ休止関数は既存 Arabic 系テストと `sofel-bench --once` で担保する）。
- I2 を検証する単体テスト [`adr0468_i2_would_subst_memo_matches_uncached_and_resets`](../../crates/sofel-shape/src/layout/would.rs#L540) は、遅延 [`Table::for_planning`](../../crates/sofel-shape/src/layout/mod.rs#L1058) 上で `would_subst` の初回設定と 2 回目一致、同一課金コスト、`zero_context` 分離、キャッシュ命中時の `max_ops` 枯渇での非汚染、`layout_serial` 更新による無効化を確認する（未キャッシュ枯渇と冷状態非確保は実装コード上で `!buf.successful` および `lc.warm || buf.shape_count > 0` により担保する）。
- I3 は既存のゼロ割り当てテスト群、`cargo test -p sofel-shape`、および `./target/lto/release/sofel-bench --once --filter "shaping" --testdata target/testdata` で検証する。

## 受けいれ条件

- A1: `cargo +1.99 clippy -p sofel-shape --all-targets -- -D warnings`、`cargo +1.99 test -p sofel-shape`、および `./target/lto/release/sofel-bench --once --filter "shaping" --testdata target/testdata` が失敗 0 件で完了すること。
- A2: `extra/amstelvar`、`extra/arabic`、`extra/source-serif`、`extra/myanmar`、`Roboto-Regular` `en-words.txt`、および `Mplus1p-Regular` `ja-runs.txt` を含む `WARM` 22 項目幾何平均の `ins_delta` と `cyc_delta` が `0.9900` 未満であり、`extra/arabic` の対 HB 命令数比とサイクル比がいずれも `1.0000` 未満であること。
- A3: `COLD` 21 項目幾何平均の `ins_delta` が `1.0010` 以下であり、`NotoSansDevanagari-Regular`、`NotoNastaliqUrdu-Regular`、`NotoSansDuployan-Regular`、および全 `extra/*` で `ins_delta` の `1.0100` 超の後退が無いこと。
- A4: `cargo +1.99 fmt --check`、`sh scripts/check-deps.sh && sh scripts/check-test-names.sh && sh scripts/ci/count-test-skips.sh`、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `adr-guard`（`check-status`、`check-numbers`、`links`、`check-range`）が成功すること。

## 参考文献

- [crates/sofel-shape/src/layout/apply.rs](../../crates/sofel-shape/src/layout/apply.rs)
- [crates/sofel-shape/src/layout/would.rs](../../crates/sofel-shape/src/layout/would.rs)
- [crates/sofel-shape/src/buffer.rs](../../crates/sofel-shape/src/buffer.rs)
- [crates/sofel-shape/src/plan.rs](../../crates/sofel-shape/src/plan.rs)
- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0443: 温状態シェーピングの適用経路固定費、バッファ再初期化、ペア連続走査、および縦書き指標キャッシュの整理](0443-streamline-warm-shaping-dispatch-buffer-pairs-and-vertical-cache.md)
- [ADR 0461: `LazyParsedCache` 遅延初期化、多ワード `collect_words_into`、Indic トリガ短絡、`chain_rules` 添字キャッシュ、および冷経路 `hit_mask` 維持](0461-lazy-parsed-cache-multi-word-collect-indic-trigger-and-chain-set-cache.md)
- [ADR 0465: `apply_pairs` 内の `apply_known_pairs` 判定のループ外への移動と `next_pair_pos` の `IGNORE_MARKS` 高速経路](0465-hoist-known-pairs-guard-and-ignore-marks-next-pair-pos.md)
- [ADR 0467: Font::open 未使用テーブルの遅延構築および ShapePlan::new 速径路の統合](0467-defer-unused-font-open-tables-and-shape-plan-fast-paths.md)
