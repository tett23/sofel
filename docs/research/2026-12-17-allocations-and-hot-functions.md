# sofel のヒープ割り当て回数とホット関数のプロファイル（2026-12-17）

## 概要

本調査は、main ブランチの `2a2da46e` における sofel のヒープ割り当て回数、要求バイト数、割り当て元スタックおよび release ビルドの CPU ホット関数（self-time と呼出頻度）を、全 264 ケースにわたって実測したものである。
[root ADR 0118](../adr/0118-profile-roadmap-performance-cases.md) が定める「項目ごとの切り分け」の 5 領域（長文と最初のシェーピング、サブセット化、COLRv0 とカラーおよびビットマップ、重なりのある輪郭、その他の項目）に加えて、[ロードマップ](../roadmap.md) の各項目および `ktav` が頻繁に呼ぶ API 経路を対象にした。

最大の知見は、特定の局所的な再確保とキャッシュ漏れが全体のヒープ割り当て回数と CPU 消費の大半を支配している点である。
Gulzar 全文のシェーピングは、通常プラン（`full_planned`）で 2,167,438 回（19.72 GB）を割り当て、連鎖ルール準備済みプラン（`full_planned_chain`）でも 393,132 回（10.98 GB）が残り、残余の 99.77%（274,059 回、10.95 GB）はネストされた `apply_lookup` 配下の未準備な連鎖ルール集合から発生していた。
Duployan 全文では `full_planned_chain` でも `ApplyContext::iter_match` が CPU self-time の 59.95% を占め、`CoverageArray` と `Coverage::get` を合わせた照合経路が時間の 80% 超を消費し、さらに `recurse_func` の `match_positions` 退避が 422,603 回の小型 `Vec` 確保を起こしていた。

`ktav` の呼び出し経路でも 4 つの重い反復コストが見つかった。
`sofel_glyph_render::render_glyph_color` はグリフごとに `ColorScratch::default()` を作るため `Colr::v1_fits` が全 39,793 グリフを毎回再検査し、スクラッチ再利用版（`render_glyph_color_with`）より 17.3 倍（433.97 ms 対 25.09 ms）遅かった。
`sofel_validate::validate` は非圧縮 SFNT でも `sofel_container::unwrap` でファイル全体を `Vec` へ複製し、さらに SourceHanSans では `cff::check::char_strings` が全 10,452 グリフの charstring を復号して 369.04 ms を費やした。
`ShapePlan::new` を都度呼ぶ `ktav` のプローブと `render_text_gray_sfnt` は、`Font::shaping_table` 内の `layout::sanitize::assess` を毎回やり直すため、Gulzar 短文でも CPU の 28% 超を検証に消費していた。

## 測定経路

```mermaid
flowchart LR
    Target["共通テストデータ (2a2da46e と ktav 呼び出し経路)"] --> Probe["独立ハーネス crate (release, debug=1)"]
    Probe --> AllocCount["TracingAlloc 計測 (全 264 ケース)"]
    Probe --> AllocStack["backtrace + atos スタック集計 (29 ケース)"]
    Probe --> WallTime["プロファイラなし計時 (median と MAD, 全 264 ケース)"]
    Probe --> CpuLoop["cpu モード定常ループ"]
    CpuLoop --> MacSample["macOS sample 1ms 標本 (23 ケース)"]
    AllocCount --> Joined["結合表とホットスポット記録 (raw/)"]
    AllocStack --> Joined
    WallTime --> Joined
    MacSample --> Joined
```

## 環境と方法

計測対象は main のコミット `2a2da46e332f90995a1fd3c19c0422843259880a` とし、独立した worktree 上に計測クレート [sofel-alloc-hot-profile](2026-12-17-alloc-hot-profile/Cargo.toml) を作成して実測した。
テストフォントとコーパスはリポジトリ直下の読み取り専用データセットを使い、変更対象であるワークスペース側の `crates/` には一切手を加えず計測した。

| 項目 | 値 |
| --- | --- |
| 対象コミット | `2a2da46e332f90995a1fd3c19c0422843259880a` |
| CPU とメモリ | Apple M1 Max（論理 CPU 10）、64 GB |
| OS | macOS 27.0（Build `26A428`） |
| コンパイラ | `rustc 1.99.1 (58cf8f9c3 2026-10-13)`、`cargo 1.99.1 (5f94df478 2026-08-27)` |
| ビルド設定 | `--release`、`[profile.release] debug = 1`、`CARGO_INCREMENTAL=0` |
| 計測時ホスト負荷平均 | `load averages` 146.60〜350.00（並列ビルド他プロセスとの競合あり） |

割り当て計測には `std::alloc::System` を包む独自の `#[global_allocator]`（[alloc_tracker.rs](2026-12-17-alloc-hot-profile/src/alloc_tracker.rs)）を使い、3 つのモードを分離して実行した。
`allocs` モードでは全 264 ケースについて `alloc`、`alloc_zeroed`、`realloc`、`dealloc` の呼び出し回数、要求バイト累計、`realloc` 増分、およびピーク生存バイト数を計測した（`Box` 等の初期確保は `alloc`、`Vec` 伸長時は `realloc` として数えるため、`alloc_calls + realloc_calls` を総割り当てイベント数とする）。
`alloc-stacks` モードでは主要 24 ケースと追試 5 ケースの計 29 ケースで割り当てごとに最大 24 段のバックトレースを採取し、開始アドレス基準で `atos` により関数名と行番号へ解決した。
`timing` モードでは `ALLOC_MODE` をオフにしてプロファイラの負荷を除き、ウォームアップ後に通常ケースで 15 標本（150 ms 超は 7 標本、1 s 超は 3 標本）の中央値と中央絶対偏差（MAD）を記録した。

CPU ホットスポットは `cpu` モードで事前ウォームアップ後の定常ループを動かし、`CPU_READY` 出力直後に macOS の `/usr/bin/sample`（1 ms 間隔、4 秒または 6 秒）を接続して 23 ケースの実行時スタックを採取した。
`sample` の `Sort by top of stack` から各関数の排他サンプル数（self-time）と割合を、`Call graph` から包含サンプル数（inclusive）を集計し、[cpu-hotspots.tsv](2026-12-17-alloc-hot-profile/raw/cpu-hotspots.tsv) へ保存した。

計測したフォントとテキストコーパスの概要は [fonts.tsv](2026-12-17-alloc-hot-profile/raw/fonts.tsv) に記録した。
`ktav` 連携のケース設計は `/Users/tett23/repositories/src/github.com/tett23/ktav/src/probe.rs`（`L400-L460`、`L732-L972`）および関連モジュールの呼び出し実態に合わせて再現した。

## 結果

### 1. 全 264 ケースのヒープ割り当て上位

要求バイト累計と割り当てイベント数の上位は長文シェーピングと CFF の前処理およびサブセット化が占めた。
一方で `TwemojiMozilla` の COLRv0（`iter` 経路）、`RobotoFlex` の通常および重なりラスタライズ、`Font::new`、`cmap`、単一値メトリクス照会（`VarAdvance`）は定常状態で 0 回、0 バイトだった。

| 順位 | ケース | `alloc` 回数 | `realloc` 回数 | 総イベント数 | 要求バイト累計 | ピーク生存 B | 中央値 ± MAD |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | --- |
| 1 | `shape/gulzar/full_unplanned` | 870,383 | 1,811,040 | 2,683,269 | 23,144,685,206 B | 2,272,050 B | 50.467 s ± 3.839 s |
| 2 | `shape/gulzar/full_planned` | 461,319 | 1,706,119 | 2,167,438 | 19,717,835,140 B | 180,672 B | 36.151 s ± 1.002 s |
| 3 | `shape/gulzar/full_planned_chain` | 114,790 | 278,342 | 393,132 | 10,980,211,300 B | 180,672 B | 23.860 s ± 0.189 s |
| 4 | `shape/gulzar/stage_gsub_only` | 181,888 | 675,305 | 857,193 | 4,122,107,044 B | 90,144 B | 7.593 s ± 0.043 s |
| 5 | `shape/sourceserif/full_unplanned` | 2,237,086 | 321,379 | 2,827,286 | 2,182,214,846 B | 101,158 B | 8.050 s ± 0.730 s |
| 6 | `shape/mplus1p_lines/full_unplanned` | 1,809,800 | 231,441 | 2,086,486 | 1,695,867,714 B | 35,314 B | 5.108 s ± 0.591 s |
| 7 | `shape/duployan/full_unplanned` | 934,055 | 32,541 | 966,623 | 337,685,666 B | 4,943,148 B | 17.806 s ± 0.369 s |
| 8 | `subset/shs/prepare_new` | 77,450 | 110,745 | 188,195 | 242,944,328 B | 65,319,688 B | 658.813 ms ± 102.197 ms |
| 9 | `shape/duployan/full_planned` | 921,332 | 19,835 | 941,167 | 221,953,926 B | 2,537,668 B | 21.785 s ± 1.110 s |
| 10 | `shape/roboto/full_unplanned` | 159,552 | 43,122 | 210,246 | 214,247,654 B | 94,736 B | 487.576 ms ± 150.581 ms |
| 11 | `shape/sourceserif/full_planned_wght500` | 107,550 | 82,427 | 189,977 | 107,425,736 B | 38,644 B | 2.356 s ± 0.302 s |
| 12 | `subset/shs/1918g_retain_unprepared/full` | 22,574 | 44,792 | 67,372 | 78,108,233 B | 36,734,672 B | 216.247 ms ± 139.575 ms |
| 13 | `color/cbdt_noto_full/render_color_fresh_32px` | 9,587 | 16,130 | 25,717 | 72,464,088 B | 210,248 B | 495.359 ms ± 93.343 ms |
| 14 | `shape/duployan/full_planned_chain` | 503,141 | 278 | 503,419 | 56,836,006 B | 2,537,668 B | 22.547 s ± 1.334 s |
| 15 | `color/colrv1_noto_emoji/render_color_with_96px` | 11,479 | 31,971 | 43,450 | 46,871,712 B | 43,264 B | 4.264 s ± 0.046 s |

### 2. 長文シェーピングと最初のシェーピング（[root ADR 0118](../adr/0118-profile-roadmap-performance-cases.md) 切り分け）

Gulzar、Duployan、SourceSerif、Mplus1p、Roboto の 5 フォントで `Font::new`、`ShapePlan::new`、`with_prepared_chain_rules`、`UnicodeBuffer` 構築、`normalize`、`GSUB`、および全体の処理を分離して測った（全行は [joined-metrics.tsv](2026-12-17-alloc-hot-profile/raw/joined-metrics.tsv#L196-L265)）。

| フォントと経路 | `alloc+realloc` | 要求バイト累計 | 中央値 ± MAD | 主なホットスポット（割り当てと CPU self-time） |
| --- | ---: | ---: | ---: | --- |
| `gulzar/stage_font_new` | 0 | 0 B | 3.00 µs ± 1.39 µs | 割り当てなし |
| `gulzar/stage_plan_new` | 1,632 | 11,118,886 B | 6.49 ms ± 3.36 ms | `Layout::new`（`Table::new`、`sanitize`） |
| `gulzar/stage_plan_chain_prep` | 9,273 | 54,359,070 B | 4.76 ms ± 0.68 ms | 一時 `rules: Vec<ChainRule>` 先行確保（`6.17 MB` ピーク） |
| `gulzar/stage_buffer_guess` | 0 | 0 B | 4.22 ms ± 3.53 ms | `Buffer` 再利用時は 0 回 |
| `gulzar/stage_fallback_shape` | 1,542 | 2,073,456 B | 48.06 ms ± 11.90 ms | `into_glyph_buffer`（923 行×2 Vec） |
| `gulzar/stage_normalize_only` | 6,760 | 6,896,640 B | 68.81 ms ± 18.99 ms | `Buffer::groups` + `into_glyph_buffer` |
| `gulzar/stage_gsub_only` | 857,193 | 4,122,107,044 B | 7.59 s ± 0.04 s | `chain_rule_set_apply` Vec 収集（98.31%） |
| `gulzar/stage_gsub_only_chain` | 9,501 | 7,457,604 B | 2.99 s ± 0.31 s | GSUB 準備によりバイト累計を −99.82% 削減 |
| `gulzar/full_unplanned` | 2,683,269 | 23,144,685,206 B | 50.47 s ± 3.84 s | 行ごとの `ShapePlan::new` + `chain_rule_set_apply` |
| `gulzar/full_planned` | 2,167,438 | 19,717,835,140 B | 36.15 s ± 1.00 s | 入れ子 55.56% + GPOS 23.14% + GSUB 20.55% |
| `gulzar/full_planned_chain` | 393,132 | 10,980,211,300 B | 23.86 s ± 0.19 s | 入れ子 `apply_lookup` 99.77%（`10.95 GB`） |
| `duployan/full_planned` | 941,167 | 221,953,926 B | 21.79 s ± 1.11 s | `ChainRule` 66.32% + 入れ子 12.75% + `match_input` 8.07% |
| `duployan/full_planned_chain` | 503,419 | 56,836,006 B | 22.55 s ± 1.33 s | 入れ子 `ChainRule` 49.79% + `iter_match` CPU 59.95% |
| `duployan/stage_gsub_only_chain` | 503,409 | 56,835,686 B | 21.65 s ± 1.34 s | 全処理時間の約 99% が GSUB に集中 |
| `sourceserif/full_planned` | 160,108 | 76,361,976 B | 1.79 s ± 0.15 s | `Buffer::groups` 59.55% + `into_glyph_buffer` 38.22% |
| `sourceserif/full_planned_wght500` | 189,977 | 107,425,736 B | 2.36 s ± 0.30 s | `ShapeFont::new` 内の `Box<AdvanceCache>`（+29,869 回） |
| `sourceserif/full_unplanned` | 2,827,286 | 2,182,214,846 B | 8.05 s ± 0.73 s | 行ごとの `ShapePlan::new` |
| `mplus1p_lines/full_planned` | 140,951 | 6,460,736 B | 175.54 ms ± 83.26 ms | `Buffer::groups` 56.66% + `into_glyph_buffer` 43.33% |
| `mplus1p_lines/full_unplanned` | 2,086,486 | 1,695,867,714 B | 5.11 s ± 0.59 s | 行ごとの `ShapePlan::new`（`ShapePlan` 作成が支配） |
| `mplus1p_single/full_planned` | 18 | 6,994,240 B | 67.54 ms ± 48.15 ms | 単一ランのため行ループの確保が消滅 |
| `roboto/full_planned` | 9,861 | 6,327,740 B | 177.91 ms ± 55.85 ms | `into_glyph_buffer` + `Buffer::groups` |
| `roboto/full_unplanned` | 210,246 | 214,247,654 B | 487.58 ms ± 150.58 ms | 行ごとの `ShapePlan::new` |

Gulzar の切り分けでは、2 つの重要な事実が判明した。
第一に、`full_planned` で発生していた 3 本の巨大割り当てスタック（[alloc-stacks.tsv](2026-12-17-alloc-hot-profile/raw/alloc-stacks.tsv#L4-L6)）のうち、上位層からの直接呼び出しである GPOS（756,746 回、4.56 GB）と GSUB（671,031 回、4.05 GB）は `full_planned_chain` で完全に消滅した。
しかし `apply_forward -> apply_chain_context -> chain_context_apply_lookup -> apply_lookup -> apply_chain_context -> chain_rule_set_apply` という入れ子経路の 274,059 回（10.95 GB、最大 180,224 B の `Vec<ChainRule>`）は `full_planned_chain` でも無傷で残り、これが CPU self-time 4,767 サンプル中 `RuleMatch::chain_value` 791（16.59%）、`Vec<ChainRule>::from_iter` 660（13.85%）、`ChainRule::new` 655（13.74%）、`ChainRuleSet::get` 492（10.32%）、`chain_rule_set_apply` 403（8.45%）を生む主因となっている。
原因は [MapBuilder::compile](../../crates/sofel-shape/src/layout/map.rs#L492-L527) が機能タグに直結した lookup だけを `map.lookups` へ集めるため、[ShapePlan::with_prepared_chain_rules](../../crates/sofel-shape/src/plan.rs#L544-L561) が渡す配列に `SequenceLookupRecord` 経由で呼ばれる副次コンテキスト lookup が含まれない点と、[PreparedChainRules::new](../../crates/sofel-shape/src/layout/chain_rules.rs#L54-L100) の全量上限 [MAX_PREPARED_CHAIN_RULES](../../crates/sofel-shape/src/layout/chain_rules.rs#L20)（`32_768`）および事前読込時の仮 `Vec` 構築にある。
さらに Gulzar の段階比較では、`normalize`（68.81 ms）、`fallback`（48.06 ms）、および `GSUB` 準備済み（2.99 s）の合計約 3.1 s を除いた約 20.8 s（全体の約 87%）を GPOS が占めることが示された。

Duployan の切り分けでは、割り当てを半減しても壁時間が縮まない（`full_planned` 21.79 s 対 `full_planned_chain` 22.55 s）構造が明確になった。
割り当て面では、`full_planned_chain` でも入れ子 `apply_lookup` 配下の `chain_rule_set_apply` が 80,388 回（28.30 MB、49.79%）残るうえ、[recurse_func](../../crates/sofel-shape/src/layout/apply.rs#L566-L571) が再帰ごとに `core::mem::take(&mut self.match_positions)` で配列を奪うため、内側の `match_input` が 32 B の `Vec<usize>` を 422,603 回（13.52 MB）再確保している（[alloc-stacks-extra.tsv](2026-12-17-alloc-hot-profile/raw/alloc-stacks-extra.tsv#L13-L18)）。
CPU 面では、Duployan の `sample` 4,819 サンプル中 `ApplyContext::iter_match` が 2,889（59.95% self-time）、`Coverage::get` が 422（8.76%）、`chain_context_apply_lookup` が 419（8.69%）、`CoverageArray::get` が 246（5.10%）、`match_input` が 224（4.65%）を占めた（[apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L66-L68) と [apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L354-L378)）。
これは過去報告 [データ構造を含む高速化の検討](2026-12-05-performance-data-structures.md#L71-L80) の後に `MarkSetIndex`（[layout/mod.rs](../../crates/sofel-shape/src/layout/mod.rs#L69)）が導入されてマーク集合検索が高速化された結果、ボトルネックが `ChainedContextFormat3` の `MatchFn::Coverage` による毎回バイナリサーチと `CoverageArray::get` へ移ったことを示す。

SourceSerif と Mplus1p の複数行ケースは、1 行ごとのオーバーヘッドが際立つ。
`sourceserif/full_planned`（24,709 非空行）の割り当ては、[Buffer::groups](../../crates/sofel-shape/src/buffer.rs#L1329-L1338) が [propagate_flags](../../crates/sofel-shape/src/shape.rs#L715) から 82,427 回呼ばれて確保する `Vec<(usize, usize)>`（45.48 MB、59.55%）と、[into_glyph_buffer](../../crates/sofel-shape/src/shape.rs#L89-L140) による出力バッファ新規確保（24,709 回×2 = 29.19 MB、38.22%）で 97.77% を占める。
SourceSerif の `sample` CPU では `Coverage::get`（11.73%）、`apply_forward`（11.58%）、`accel_apply`（8.63%）、`ValueRecord::read`（5.90%）、`gpos::apply`（5.32%）が上位に並んだ。
さらに可変位置 `wght=500` を与えた `sourceserif/full_planned_wght500` では、[ShapeFont::new](../../crates/sofel-shape/src/font.rs#L615-L618) が空行判定前の全 29,869 行で `Box<AdvanceCache>`（1,040 B 固定、計 31.06 MB、割り当て全体の 28.92%）を確保していた（[sourceserif wght=500 追跡ログ](2026-12-17-alloc-hot-profile/raw/alloc-stacks-extra.tsv#L47-L52) と同定作業による）。

### 3. サブセット化（[root ADR 0118](../adr/0118-profile-roadmap-performance-cases.md) 切り分け）

SourceHanSans-Regular_subset（10,452 グリフ、CFF）について、先頭 10 文字と 1918 グリフ、`retain-gids` 有無、前処理（`Prepared::new`）有無、および CFF とレイアウト除去の切り分けを測った。

| サブセットと切り分け条件 | `alloc+realloc` | 要求バイト累計 | ピーク生存 B | 中央値 ± MAD |
| --- | ---: | ---: | ---: | ---: |
| `shs/prepare_new` | 188,195 | 242,944,328 B | 65,319,688 B | 658.81 ms ± 102.20 ms |
| `shs/10c_default_unprepared/full` | 1,087 | 1,483,808 B | 966,840 B | 8.94 ms ± 7.26 ms |
| `shs/10c_default_prepared/full` | 873 | 252,752 B | 152,508 B | 138.39 µs ± 2.93 µs |
| `shs/10c_retain_unprepared/full` | 1,197 | 2,762,474 B | 1,748,496 B | 14.36 ms ± 5.20 ms |
| `shs/10c_retain_prepared/full` | 983 | 961,506 B | 420,754 B | 3.41 ms ± 1.26 ms |
| `shs/1918g_retain_unprepared/full` | 67,372 | 78,108,233 B | 36,734,672 B | 216.25 ms ± 139.57 ms |
| `shs/1918g_retain_unprepared/iso_drop_layout` | 32,826 | 37,268,657 B | 17,812,668 B | 70.57 ms ± 54.91 ms |
| `shs/1918g_retain_unprepared/iso_drop_cff` | 3,351 | 2,209,378 B | 576,380 B | 31.87 ms ± 12.71 ms |
| `shs/1918g_retain_unprepared/iso_drop_cff_layout` | 1,480 | 1,608,892 B | 529,966 B | 21.69 ms ± 10.17 ms |
| `shs/1918g_retain_unprepared/iso_no_layout_closure` | 33,920 | 37,423,087 B | 17,815,236 B | 231.13 ms ± 63.00 ms |
| `shs/1918g_retain_prepared/full` | 3,145 | 7,794,210 B | 2,962,669 B | 24.55 ms ± 19.25 ms |
| `shs/1918g_retain_prepared/iso_drop_layout` | 1,244 | 4,271,195 B | 1,708,479 B | 24.14 ms ± 20.11 ms |
| `shs/1918g_retain_prepared/iso_drop_cff` | 2,633 | 1,681,226 B | 576,380 B | 5.02 ms ± 2.95 ms |
| `shs/1918g_retain_prepared/iso_drop_cff_layout` | 762 | 1,080,740 B | 529,966 B | 4.75 ms ± 3.26 ms |
| `shs/1918g_retain_prepared/iso_no_layout_closure` | 2,338 | 4,425,625 B | 1,711,047 B | 33.44 ms ± 9.73 ms |
| `shs/1918g_default_prepared/full` | 3,116 | 7,460,192 B | 2,864,631 B | 38.53 ms ± 20.56 ms |

未準備経路と前処理コストは CFF charstring 解析に集中していた。
`prepare_new`（242.94 MB）と `1918g_retain_unprepared`（78.11 MB）のスタック最上位は、`parse_glyph` 内の `SubrSubset::Ops::process_op`（[cs.rs](../../crates/sofel-subset/src/tables/cff/cs.rs#L605-L617)）がトークン配列 `Parsed::values: Vec<Tok>` を `grow_one` で何度も伸ばす処理（`prepare_new` で 76,208 回、167.50 MB = 68.94%、未準備 1918g で 30,400 回、63.53 MB = 81.34%、なお 32 B 型の ICF によりスタック記号名上は `RawVec<BitSet>::grow_one` と畳み込まれる）と、直後の [Parsed::compact](../../crates/sofel-subset/src/tables/cff/cs.rs#L639-L658) による別ベクタ再構築（`prepare_new` で 25.07%）である。
さらに 10 文字未準備でも `empty_subrs`（[cff/mod.rs](../../crates/sofel-subset/src/tables/cff/mod.rs#L823-L829)）が全 10,452 グリフ＋サブルーチン分の `Vec<Parsed>` を毎回確保していた。

一方、前処理済みの `1918g_retain_prepared/full`（7.79 MB、24.55 ms）では `iso_drop_cff`（5.02 ms、1.68 MB）と `iso_drop_layout`（24.14 ms、4.27 MB）の比較から、**時間およびメモリの両方で CFF 処理が支配的**であることが確認できた。
`1918g_retain_prepared/full` の `sample` CPU 2,927 サンプルでは、[collect_subr_refs](../../crates/sofel-subset/src/tables/cff/mod.rs#L779-L808) が `BTreeSet<u32>` を使って全使用グリフのサブルーチン閉包を毎回再帰走査する処理が 18.04%（528 サンプル）で第 1 位となった。
続いて `_platform_memmove` が 16.57%（485）、[Subrs::encode](../../crates/sofel-subset/src/tables/cff/mod.rs#L1022-L1038) が 10.76%（315、割り当て側では出力バイト列の成長で 26.88%）、[HbFdSelect::fd_range](../../crates/sofel-read/src/cff/hb.rs#L1364-L1395) と `HbFdSelect::fd` が計 10.11%（168 + 128）を占めた。
[plan_fdselect](../../crates/sofel-subset/src/tables/cff/mod.rs#L615-L629) では `fd == prev` の場合に範囲末尾まで `gid` を進めず 1 グリフずつ二分探索をやり直しており、これが `fd_range` 増加の直接の原因になっている。

### 4. カラーと重なりのある輪郭のラスタライズ（[root ADR 0118](../adr/0118-profile-roadmap-performance-cases.md) 切り分け）

#### COLRv0（`TwemojiMozilla.subset`）

`TwemojiMozilla.subset` では、`stage_layers_vec_and_palette` が `Vec` 確保 2 回（64 B）に留まり、`stage_layers_iter_and_palette` と 12、24、48 ppem のラスタライズ全体および各分解区間はすべて **0 回、0 バイト** だった。
時間内訳では、`full_12px` 20.07 µs、`full_24px` 28.52 µs、`full_48px` 354.47 µs（48 ppem では `stage_layer_raster_no_blend_48px` が 307.67 µs、`stage_blend_only_48px` が 29.64 µs、`stage_layer_outlines_48px` が 55.38 µs）となり、`sample` CPU（3,252 サンプル）でも `Band::line`（35.18%）と `Rasterizer::render_box`（25.12%）が大部分を占め、レイヤー列挙や合成ではなくラスタライズ自体が支配的だった。

#### COLRv1、CBDT、sbix

| ケース | `alloc+realloc` | 要求バイト累計 | 中央値 ± MAD | 主なボトルネック（割り当てと CPU self-time） |
| --- | ---: | ---: | ---: | --- |
| `colrv1_noto_emoji/paint_reused_scratch` | 0 | 0 B | 6.08 ms ± 1.86 ms | CPU: `Colr::paint` 25.05% + `v1::Ctx::recurse` 20.59% + `Colors::solid` 14.06% |
| `colrv1_noto_emoji/paint_fresh_scratch` | 1,256 | 37,840 B | 8.021 s ± 0.023 s | `Scratch` 毎回生成による `Colr::v1_fits` 39,793 グリフ全走査 |
| `colrv1_noto_emoji/render_color_with_32px` | 37,179 | 28,395,872 B | 617.25 ms ± 105.77 ms | `PaintMask::edge` `Vec<Edge>`（88%+）、CPU: `composite_pixel` 36.18% + `PaintMask::intersect` 19.62% |
| `colrv1_noto_emoji/render_color_with_96px` | 43,450 | 46,871,712 B | 4.264 s ± 0.046 s | 同上（画素数増加により `composite_pixel` が拡大） |
| `colrv1_noto_emoji/render_color_fresh_32px` | 41,034 | 38,630,361 B | 6.065 s ± 0.471 s | `Colr::v1_fits` 再検査 + `PaintMask::edge` |
| `cbdt_noto_full/bitmap_data_16px` | 0 | 0 B | 638.23 µs ± 394.54 µs | 割り当てなし |
| `cbdt_noto_full/stage_png_decode_reused` | 14,997 | 2,007,266 B | 288.24 ms ± 57.56 ms | `sofel_inflate::blocks::Tree::new`（70%超）+ `Header::passes`（6.13%） |
| `cbdt_noto_full/render_color_with_32px` | 15,509 | 2,138,338 B | 230.13 ms ± 14.15 ms | CPU: `sofel_png::Pass::draw` 45.56% + `inflate::compressed` 21.79% + `decode_for_paint_into` 11.42% |
| `cbdt_noto_full/render_color_fresh_32px` | 25,717 | 72,464,088 B | 495.36 ms ± 93.34 ms | PNG `raw`/`out` と `inflate` 出力（`70.32 MB` 増） |
| `sbix_noto_hw/render_color_with_96px` | 201 | 22,646 B | 6.54 ms ± 2.95 ms | CPU: `BgraImage::paint_bitmap` 42.20% + `Pass::draw` 27.66% + `inflate::compressed` 15.56% |

[colr_raster::render](../../crates/sofel-glyph-render/src/colr_raster.rs#L321-L435) では、クリップとマスクセル配列は `Work` で再利用しているものの、グリフごとの `Recording::new()`（L321）とコマンドループ内の `PaintMask::new`（L428）で都度 `Vec::new()` を作っている。
その結果、NotoColorEmoji 全 512 グリフを `render_color_with_32px` で描画するたびに [PaintMask::edge](../../crates/sofel-raster/src/paint_mask.rs#L65-L89) が `edges` ベクタを 35,000 回以上伸長していた（`28.40 MB` 中 約 88%）。
また `sofel_inflate` の [Tree::new](../../crates/sofel-inflate/src/blocks.rs#L38-L64) はブロックごとに `sorted` と `symbols` の 2 本の `Vec` を確保し、`sofel_png` の `decode_pixels`（[lib.rs](../../crates/sofel-png/src/lib.rs#L283-L300)）は非インタレース画像でも毎回 `passes` ベクタを確保していた。

#### 重なりのある輪郭（`RobotoFlex-Variable`、947 グリフ）

`RobotoFlex-Variable` の 18 ケースは 12〜96 ppem のすべてで **割り当て 0 回、0 バイト** を達成していた。
一方で時間分解では、96 ppem の `stage_load_decompose_96px` が 1.80 ms に過ぎないのに対し、`stage_sweep_only_96px` が 435.41 ms、`full_96px` が 420.65 ms となり、重なり無効版 `no_overlap_96px`（21.75 ms）と比べて **19.3 倍** 遅い。
[Rasterizer::render_box](../../crates/sofel-raster/src/lib.rs#L742-L898) が `options.overlap` 有効時に `mul = 4` の 4×4 副標本格子でセル配列を 16 倍（縦 4 倍×横 4 倍）にして `sweep_bands` と `add_samples`（[lib.rs](../../crates/sofel-raster/src/lib.rs#L1074-L1106)）を走らせるためであり、`sample` CPU（3,335 サンプル）でも `Rasterizer::render_box`（53.70%）と `Band::line`（41.98%）の 2 関数だけで 95.68% を占めた。

### 5. その他の項目（ヒンティング、可変位置、CFF CID、複合コーパス）

| 項目 | `alloc+realloc` | 要求バイト累計 | 中央値 ± MAD | 要因（コード箇所とプロファイル根拠） |
| --- | ---: | ---: | ---: | --- |
| `hint_other/tt_hint_warm_16px/roboto` | 29,847 | 16,951,384 B | 50.11 ms ± 16.97 ms | [tt_hint::hint_outline](../../crates/sofel-outline/src/tt_hint.rs#L721-L747)（`Vec<HintPoint>` 93.2%）+ [run_glyph](../../crates/sofel-outline/src/tt_hint.rs#L926)（`self.clone()` + `contour_ends.to_vec()`） |
| `hint_other/autofit_warm_16px_normal/roboto` | 291 | 251,729 B | 126.78 ms ± 24.87 ms | CPU: `latin::compute_segments` 15.51% + `GlyphHints::reload` 14.21% + `link_segments` 9.60% |
| `hint_other/autofit_uncached_100g_16px/roboto` | 6,798 | 6,631,255 B | 198.35 ms ± 39.10 ms | `AutoHintCache::new` 毎グリフ構築（`StyleMetrics` 配列 34.64% + 変換表 23.38%、1 文字あたり warm 比 52.6 倍） |
| `hint_other/location_new/robotoflex` | 190 | 6,868 B | 104.29 µs ± 57.05 µs | [Location::from_coords](../../crates/sofel-font/src/var.rs#L916-L942) が 5 種類の `VariationStore`（HB 系と FT 系の両方）と `gvar` 共有タプルをすべて先行計算 |
| `hint_other/cff_cid_lookup_with_index/sourcehansans` | 0 | 0 B | 1.35 ms ± 1.16 ms | 事前索引により高速 |
| `hint_other/cff_cid_lookup_raw/sourcehansans` | 0 | 0 B | 2.389 s ± 0.108 s | `Charset` 範囲の先頭線形走査により索引ありの **1,765 倍** 遅延 |
| `diverse/mixed_2000_32px_cached` | 15,635 | 8,684,160 B | 671.01 ms ± 103.62 ms | 割り当て: `unpremultiply_bgra_to_rgba` 21.44% + `colr_raster`、CPU: `Pass::draw` 28.53% + `inflate` 12.69% |

`location_new/robotoflex` の `sample` CPU（2,888 サンプル）では、`gvar::Tuple::axis`（10.73%）、`gvar::peak_values`（10.56%）、`region_scalar::<Ft>`（10.32%）、`item_variation::Region::axis`（8.69%）、`gdef::variation_store`（8.10%）、および `tuple_scalar_hb/ft`（10.70%）が並んでおり、`Location::new` 時点で使われないテーブル係数まで先回りして計算および確保していることが [2026-12-15 の CI 基準記録](../benchmarks/2026-12-15-adr0118-baseline-ci-macos-arm64.md#L28)（97.85 倍差）の原因である。

### 6. `ktav` 呼び出し経路の測定とボトルネック

`/Users/tett23/repositories/src/github.com/tett23/ktav/src/probe.rs` が呼ぶ主要 API 群を単体再現した結果は、次のとおりである。

| `ktav` 再現ケース | `alloc+realloc` | 要求バイト累計 | 中央値 ± MAD | 支配的な要因（割り当てと CPU） |
| --- | ---: | ---: | ---: | --- |
| `ktav/validate/sourcehansans` | 2 | 2,708,056 B | 369.04 ms ± 24.50 ms | 確保 99.99%: [sofel_container::unwrap](../../crates/sofel-container/src/lib.rs#L66) `to_vec()`。CPU 88%+: [cff::check](../../crates/sofel-read/src/cff/check.rs#L441-L515) charstring 全件復号 |
| `ktav/validate/colrv1_noto` | 2 | 4,814,144 B | 100.00 ms ± 49.28 ms | 確保 99.99%: `sofel_container::unwrap` が 4.81 MB を毎回コピー |
| `ktav/validate/spleen_woff2` | 372 | 442,933 B | 19.27 ms ± 16.84 ms | WOFF2 展開テーブル構築 |
| `ktav/inspect/sourcehansans` | 88 | 12,008 B | 285.20 µs ± 238.20 µs | `FontInspection` の特徴一覧コピー |
| `ktav/shape_probe/gulzar_line` | 1,426 | 10,925,646 B | 54.73 ms ± 36.60 ms | 毎回 `ShapePlan::new`（`shaping_table` 検証 28.5% CPU）+ `ChainRule` 未準備（CPU `ChainRule::new` 24.68%） |
| `ktav/render_text_gray/gulzar_line` | 1,344 | 10,359,888 B | 10.08 ms ± 7.59 ms | `render_text_gray_sfnt` 内の `ShapePlan::new`（Digest と Sub の構築）+ `ChainRule` 未準備（42.84% CPU） |
| `ktav/render_text_gray/gulzar_line_plus_png` | 1,357 | 10,381,378 B | 22.15 ms ± 12.02 ms | 上記に加えグレースケール反転コピーと `encode_gray` |
| `ktav/render_text_color/noto_colrv1_seq` | 352 | 359,852 B | 32.49 ms ± 17.91 ms | `ShapePlan::new` + `PaintMask::edge` + `unpremultiply_bgra_to_rgba` 17.28 KB 複製 |
| `ktav/render_glyph_color/noto_colrv1_200_uncached` | 1,977 | 1,982,515 B | 433.97 ms ± 61.76 ms | `ColorScratch::default()` により CPU の 89.6% が `Colr::paint` と `v1_fits` 検査に集中 |
| `ktav/render_glyph_color/noto_colrv1_200_cached` | 1,841 | 1,655,035 B | 25.09 ms ± 20.69 ms | スクラッチ再利用で **17.3 倍高速**（残余は `PaintMask::edge` 56%+ と `unpremultiply`） |
| `ktav/render_face/roboto_200_32px` | 222 | 93,909 B | 5.84 ms ± 4.72 ms | `FaceImage::from(Bitmap)` が毎回画素を `Vec` コピー + `h_advance` 先読み |
| `ktav/render_direct/roboto_200_32px` | 27 | 25,068 B | 1.74 ms ± 1.23 ms | 事前キャッシュ再利用により `render_face` 比 3.36 倍高速かつ確保 8.2 倍減 |
| `ktav/png_encode/rgba_256x256` | 19 | 1,325,371 B | 10.33 ms ± 4.69 ms | [encode.rs](../../crates/sofel-png/src/encode.rs#L74-L133) `Bits.bytes` が 16 回倍増 realloc（79.11%）、CPU 97.18% が `encode_png` ビット書き出し |
| `ktav/inflate/svgz_noto_picosvg` | 27 | 67,203 B | 581.29 µs ± 473.20 µs | `Tree::new` と出力バッファの確保 |

特に `ktav` 側と `sofel` 側の境界で即効性が高い箇所が 3 点ある。
第一に `ktav/src/probe.rs`（`L956`）は `sofel_glyph_render::render_glyph_color` を呼んで毎回 `ColorScratch` を捨てており、`render_glyph_color_with` で `ColorScratch` を 1 つ使い回すだけで `noto_colrv1_200` は 433.97 ms から 25.09 ms へ短縮する。
第二に `sofel-container::unwrap`（[lib.rs](../../crates/sofel-container/src/lib.rs#L46-L67)）は生 SFNT/TTC 入力でも `Vec<u8>` を返す設計のため `data.to_vec()` で数 MB のコピーを起こしており、`Cow<'_, [u8]>` 化または `validate` 側での非圧縮ショートサーキットにより確保を 0 にできる。
第三に `Font::shaping_table`（[lib.rs](../../crates/sofel-font/src/lib.rs#L834-L838)）が `sanitize::assess` の結果を保持しないため、`ktav` や `render_text_*` が `ShapePlan::new` を呼ぶたびに GSUB/GPOS 全体を再検証するほか、`probe.rs` の `open_font` 相当が `FontInspection::new` と `inspect_face` を操作のたびに再実行している。

### 7. 最適化候補の優先順位とロードマップへの対応

| 優先度 | 対象と変更案 | 削減できるコスト（実測根拠） | 対応するロードマップ項目と ADR |
| ---: | --- | --- | --- |
| 1 | `PreparedChainRules` に入れ子 `apply_lookup` 対象を含め、`RuleMatch` とビュー変換の割り当てをなくす（`ChainRule` スライスまたは索引化） | Gulzar 残余 10.95 GB（99.77%）と CPU 67%、Duployan 28.30 MB（49.79%） | ロードマップ「Gulzar の連鎖ルールの事前準備の計測」、[ADR 0123](../adr/0123-prepare-chained-context-rule-sets.md)、[ADR 0127](../adr/0127-opt-in-chain-rule-preparation.md) |
| 2 | `ChainedContextFormat3` の `CoverageArray` と `Coverage::get` の事前索引またはビットセット化、および `recurse_func` の `match_positions` 固定領域管理 | Duployan CPU `iter_match` + `Coverage` 計 80%超、`match_input` 422,603 回（13.52 MB） | 同上（長文シェーピングの残余） |
| 3 | `ktav` および `render_text_*` の `ColorScratch` と `ShapePlan` 再利用、`Font::shaping_table` の `Admission` 記憶、`unwrap` の借用対応 | `ktav` COLRv1 17.3 倍短縮、`ShapePlan` 再構築 28.5% CPU 削減、`validate` 4.81 MB 複製除去 | `ktav` CI 予算改善、[ADR 0157](../adr/0157-expose-font-validation-and-damage-summary.md)、[ADR 0165](../adr/0165-reuse-color-rendering-work-area.md) |
| 4 | `colr_raster::render` の `Work` へ `Recording` と `PaintMask`（`Vec<Edge>`）を統合、および `sofel_inflate`/`sofel_png` バッファ再利用と固定長配列化 | `colrv1` 28.40〜46.87 MB（88%+）、`cbdt` 14,997〜25,717 回（最大 72.46 MB）、`diverse` 最上位 | ロードマップ「PaintMask と PNG 展開の作業領域再利用および SBit 高速化」 |
| 5 | `Buffer::groups` の一時バッファ化またはスライス走査、`into_glyph_buffer` の再利用、`ShapeFont::new` の空行前チェックおよび `AdvanceCache` 遅延確保 | `sourceserif` 76.36→107.43 MB のほぼ全量、`mplus1p_lines` 6.46 MB | ロードマップ「多数フォント混在時のテーブル索引とシェーピングプラン構築の軽量化」 |
| 6 | `Location::from_coords` の 5 種 `VariationStore` と `gvar` 共有タプル係数の遅延計算（必要テーブルだけ初回照会時に計算） | `location_new/robotoflex` 104.29 µs（CI 基準 97.85 倍差）、`adobevf` 174.22 µs（200.87 倍差） | ロードマップ「可変フォントの位置」 |
| 7 | `subset` CFF の `collect_subr_refs` `BitSet` 化とインライン構築、`plan_fdselect` の同 FD 範囲スキップ、`Parsed::values` 事前予約と単パス圧縮、`Subrs::encode` 容量予約 | `1918g_retain_prepared` CPU `collect_subr_refs` 18.04% + `fd_range` 5.74%、`prepare_new` 242.94 MB | ロードマップ「CFF サブセット化の性能差」 |
| 8 | `tt_hint` の作業領域（`Vec<HintPoint>`、VM 状態、`contour_ends`）再利用、`autofit` の `AutoHintCache` 必須化と `ShapePlan` 連携 | `tt_hint` 29,847 回（16.95 MB）、`autofit` uncached 52.6 倍差 | ロードマップ「TrueType ネイティブヒンティングの実行領域の再利用」「AutoHint のフェイス情報と作業領域の再利用」、[ADR 0144](../adr/0144-cache-native-truetype-size-preparation.md) |
| 9 | `sofel-raster` の `overlap = true` 時 4×4 副標本と `sweep_bands`/`Band::line` の高速化、`sofel_png::encode_png` `Bits.bytes` 容量予約とバイト単位固定 Huffman 符号化 | `RobotoFlex` 96 ppem の `overlap` 19.3 倍差（420.65 ms 対 21.75 ms）、`png_encode` 16 回 realloc、97.18% CPU | ロードマップ「カラーとラスタライズ」、[ADR 0014](../adr/0014-raster-sweep-touched-cells.md) |
| 10 | `sofel_read::cff::check` の高速 charstring 検証パス、`Table::new` の選択 lookup 限定構築 | `ktav/validate/sourcehansans` 369.04 ms（88% CPU）、`unplanned` シェーピング各種 | `ktav` CI 予算改善、ロードマップ「多数フォント混在時のテーブル索引とシェーピングプラン構築の軽量化」 |

## 詳細と再現

### 集計と生ログ

全 264 ケースの一覧、割り当て集計、上位スタック、壁時間、CPU ホットスポット、フォント情報は [docs/research/2026-12-17-alloc-hot-profile/raw/](2026-12-17-alloc-hot-profile/raw/) に保存した。
主な集計表として、[joined-metrics.tsv](2026-12-17-alloc-hot-profile/raw/joined-metrics.tsv)（全 264 ケースの割り当てと計時の結合表）、[allocations-summary.tsv](2026-12-17-alloc-hot-profile/raw/allocations-summary.tsv)、[alloc-stacks.tsv](2026-12-17-alloc-hot-profile/raw/alloc-stacks.tsv)、[alloc-stacks-extra.tsv](2026-12-17-alloc-hot-profile/raw/alloc-stacks-extra.tsv)、[timing-summary.tsv](2026-12-17-alloc-hot-profile/raw/timing-summary.tsv)、[cpu-hotspots.tsv](2026-12-17-alloc-hot-profile/raw/cpu-hotspots.tsv)、および各ケースの生 `sample` 出力（[cpu-samples/](2026-12-17-alloc-hot-profile/raw/cpu-samples/)）がある。

### 再現コマンド

独立 worktree（ベース `2a2da46e`）上で以下を実行すると、プローブのビルド、全 264 ケースの割り当て計測、スタック採取、プロファイラなし計時、および `sample` による CPU 標本採取を再現できる。

```sh
unset RUSTUP_TOOLCHAIN
export CARGO_TARGET_DIR=/Users/tett23/repositories/src/github.com/tett23/sofel/target/profile-2026-12-17
export CARGO_INCREMENTAL=0

cargo build --manifest-path docs/research/2026-12-17-alloc-hot-profile/Cargo.toml --release
BIN="$CARGO_TARGET_DIR/release/sofel-alloc-hot-profile"

"$BIN" allocs > docs/research/2026-12-17-alloc-hot-profile/raw/allocations-summary.tsv
"$BIN" timing > docs/research/2026-12-17-alloc-hot-profile/raw/timing-summary.tsv
"$BIN" alloc-stacks --case shape/gulzar/full_planned_chain --top 12
```

## 限界

第一に、計測実行中のホストは他ビルドや検証プロセスと競合し、`load averages` が 146.60〜350.00、アイドル CPU が 0% 付近まで低下した時間帯を含んでいた。
この結果、絶対壁時間（`median`）と中央絶対偏差（`MAD`）にはホスト負荷由来の大きな膨張と揺れが含まれ、たとえば `shape/gulzar/full_planned` は CI 基準の 3.84 s に対して 36.15 s となった。
ただし同一環境内の相対比較（段階分解、`prepared` 対 `unprepared`、cached 対 uncached）および決定論的なヒープ割り当て回数、バイト数、スタック割合はホスト負荷の影響を受けない。

第二に、macOS の `sample` は 1 ms 周期の統計サンプリングであり、極めて短時間に終わる 1 回処理ではなく `--secs` 秒間の定常ループを対象としているため、命令キャッシュのコールドミス率は連続実行寄りである。
また LTO や同一コード畳み込み（ICF）により、同じメモリレイアウト（例として 32 バイトの `Tok` と `BitSet`）を持つ型同士で `RawVec<T>::grow_one` の記号名が共有されるため、必ず呼び出し元フレームと該当ソース行を突合して解釈する必要がある。

第三に、`ktav` の再現ケースは `/Users/tett23/repositories/src/github.com/tett23/ktav/src/probe.rs` の呼び出しシーケンスを本プローブクレート内へ移して測定したものであり、実際の `ktav` プロセス全体（CLI 引数解析やファイル I/O）の壁時間とは一致しない。

## 参考文献

- [P1] sofel `2a2da46e` 実装ソース（[apply.rs](../../crates/sofel-shape/src/layout/apply.rs)、[chain_rules.rs](../../crates/sofel-shape/src/layout/chain_rules.rs)、[map.rs](../../crates/sofel-shape/src/layout/map.rs)、[plan.rs](../../crates/sofel-shape/src/plan.rs)、[shape.rs](../../crates/sofel-shape/src/shape.rs)、[font.rs](../../crates/sofel-shape/src/font.rs)、[buffer.rs](../../crates/sofel-shape/src/buffer.rs)、[colr_raster.rs](../../crates/sofel-glyph-render/src/colr_raster.rs)、[paint_mask.rs](../../crates/sofel-raster/src/paint_mask.rs)、[raster/lib.rs](../../crates/sofel-raster/src/lib.rs)、[tt_hint.rs](../../crates/sofel-outline/src/tt_hint.rs)、[autofit/mod.rs](../../crates/sofel-outline/src/autofit/mod.rs)、[cff/mod.rs](../../crates/sofel-subset/src/tables/cff/mod.rs)、[cff/cs.rs](../../crates/sofel-subset/src/tables/cff/cs.rs)、[var.rs](../../crates/sofel-font/src/var.rs)、[sofel-font/lib.rs](../../crates/sofel-font/src/lib.rs)、[sofel-container/lib.rs](../../crates/sofel-container/src/lib.rs)、[sofel-read/cff/check.rs](../../crates/sofel-read/src/cff/check.rs)、[encode.rs](../../crates/sofel-png/src/encode.rs)、[blocks.rs](../../crates/sofel-inflate/src/blocks.rs)）
- [P2] [root ADR 0118: 性能差を切り分け、まれな入力の互換性を見直す](../adr/0118-profile-roadmap-performance-cases.md)
- [P3] [ADR 0118 の開始時計測（2026-12-15）](../benchmarks/2026-12-15-adr0118-baseline.md) と [macos-arm64 の記録](../benchmarks/2026-12-15-adr0118-baseline-ci-macos-arm64.md)
- [P4] [ロードマップ](../roadmap.md)
- [P5] [データ構造を含む高速化の検討](2026-12-05-performance-data-structures.md)
- [P6] [cargo-instruments によるヒープ確保と関数別 CPU プロファイル報告](2026-12-06-diverse-char-rendering/2026-12-06-268fe2e2/report-instruments-alloc-and-cpu.md)
- [P7] [sofelのシェーピングをInstrumentsと割り当て計測で調べる（2026-12-13）](../benchmarks/2026-12-13-sofel-rust-profiling.md)
- [P8] `ktav` の `sofel` 呼び出し箇所（`/Users/tett23/repositories/src/github.com/tett23/ktav/src/probe.rs` `L400-L460`、`L732-L972`、同 `src/font_data.rs`）
- [P9] macOS `sample(1)` マニュアルページ（macOS 27.0 SDK `/usr/share/man/man1/sample.1`）
