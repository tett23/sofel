# ADR 0480: 冷経路閾値調整、文脈先行足切り、計画構築の非確保化、および検証分離

Status: accepted-pending

## 文脈

[ADR 0479](0479-normalize-compose-mask-default-ltr-and-short-cached-shaping.md) 適用後の形状計測において、温状態 22 項目の対 HarfBuzz（以下 HB）幾何平均がサイクル比 `0.46` 台に到達した一方、冷状態 `first shaping` 21 項目には対 HB サイクル比 `0.50` を超える 7 項目が残った。

7 項目の内訳は `Amiri-Regular`（`fa-thelittleprince.txt`、入力長 `len = 12`、`0.7437`）、`extra/balinese`（`0.6686`）、`extra/source-han` TTB（`0.6462`）、`extra/arabic`（`0.6445`）、`extra/hebrew`（`0.5903`）、`extra/khmer`（`0.5372`）、および `extra/source-serif`（`0.5369`）であり、短尺冷経路での `LazyLayoutCache` 構築過剰、`ChainContext` 形式 3 の不要走査、`ShapePlan` と `MapBuilder` のヒープ確保および SFNT 多重走査、ならびに `sofel-read` 検証時の `dyn FnMut` と汎用ループ分岐が主要因であった。

## 調査した事項

[ADR 0467](0467-defer-unused-font-open-tables-and-shape-plan-fast-paths.md)、[ADR 0473](0473-cold-multi-subtable-sanitizer-budget-and-map-merge.md) 内の不採用案、[ADR 0476](0476-cold-u32-u128-handoff-backward-window-and-cold-chain-rules.md)、[ADR 0477](0477-local-register-budget-in-layout-sanitizer.md)、および [ADR 0478](0478-shaper-trigger-skip-and-position-dirty-flag-gating.md) で既却下となった最適化案は再提案の対象外とし、冷経路の構造的削減候補 H1 から H4 を [ADR 0479](0479-normalize-compose-mask-default-ltr-and-short-cached-shaping.md) 基準（同一ワークツリーで計測した基準版、ロードアベレージ `86.88 -> 139.50`）に対して `SOFEL_PAIRED_MS=250` で 1 段階ずつ累積ペア検証した。

最初に試した H1（`LAZY_DIGEST_THRESHOLD = 32`、ロードアベレージ `142.04 -> 135.06`）では、全項目 `cyc_d = 1.0170`、`ins_d = 1.0215`、冷状態 `cyc_d = 1.0378`、`ins_d = 1.0457` と悪化した。
原因は先頭行が `29` 文字の `NotoSansDuployan-Regular | first shaping duployan.txt` が閾値以下となって `LazyLayoutCache` 構築が省略され、命令数が `3.1438` 倍（`43831315 -> 137797049`）、サイクルが `2.8277` 倍（`9411865 -> 26614231`）へ激増したためであり、閾値 `32` は却下して `fa-thelittleprince.txt`（`len = 12`）のみを捕捉しつつ `duployan.txt`（`len = 29`）を外す `LAZY_DIGEST_THRESHOLD = 16`（H1b、ロードアベレージ `71.62 -> 43.34`）を再検証した結果、対基準版で全項目 `cyc_d = 1.0103`（環境負荷差を含む）、`ins_d = 0.9962`、冷状態 `cyc_d = 0.9928`、`ins_d = 0.9918` へ改善したため H1b を採用した。

続いて H1b へ累積した H2 初期案（サブテーブル走査ループ内で `primary_coverage` より前に `ChainedSequenceContext::new` と `SequenceContext::new` を全解析する `cold_chain_fmt3` と `cold_seq_fmt3_6`、ロードアベレージ `23.29 -> 38.78`）は、対 H1b で冷状態 `cyc_d = 0.9978`、`ins_d = 1.0016` と命令数が悪化した。
短い入力でも `input[0]` が外れて即座に棄却されるサブテーブル群に対し、全配列の境界検証を先行させたため `extra/source-han` TTB（`+5.82%` 命令）、`extra/devanagari`（`+4.09%` 命令）、および `extra/balinese`（`+3.10%` 命令）が逆行したことが判明したため初期案を撤回し、代わりに形式 3 の 3 個のカウントだけを先に読む `chain_fmt3_exceeds_len` で `bt + in + la > cps.len()` を判定したあと既存の `primary_coverage` と `glyphs.hit_mask` を行う順序（H2v2、ロードアベレージ `83.72 -> 64.79`）へ改めたところ、対 H1b で全項目 `cyc_d = 0.9930`、`ins_d = 0.9936`、冷状態 `cyc_d = 0.9925`、`ins_d = 0.9870` へ改善したため H2v2 を採用した。

次に H1b と H2v2 へ累積した H3（ロードアベレージ `21.00 -> 14.48`）では、対 H2v2 で全項目 `cyc_d = 0.9775`、`ins_d = 0.9952`、温状態 `cyc_d = 0.9731`、`ins_d = 0.9996`、冷状態 `cyc_d = 0.9821`、`ins_d = 0.9905` となり、冷状態 21 項目すべてで命令数が減少したため採用した。

最後に H4（ロードアベレージ `36.69 -> 63.28`）を累積した結果、対 H3 で全項目 `cyc_d = 0.9943`、`ins_d = 0.9837`、温状態 `cyc_d = 1.0154`、`ins_d = 1.0002`、冷状態 `cyc_d = 0.9726`、`ins_d = 0.9667` となり、冷状態 21 項目すべてで命令数がさらに減少（`extra/balinese` `-8.15%`、`extra/source-han` TTB `-7.66%`、`Amiri-Regular` `-6.61%`、`extra/khmer` `-5.90%`）したため採用した。

## 決定

冷状態の 4 層（バッファ閾値、文脈適用前段、計画構築、および読み取り検証）について、H1b、H2v2、H3、および H4 の 4 施策をすべて実装する。

## 実装すること

- **H1b（冷小尺閾値の引き上げ）**: [buffer.rs](../../crates/sofel-shape/src/buffer.rs#L1269) の `LAZY_DIGEST_THRESHOLD` を `8` から `16` へ引き上げ、[apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L11304) の `shape_count == 0` 時において `len <= 16` の `LazyLayoutCache` 構築を遅延する。
- **H2（冷文脈足切り、マークスキップ、および検査済みルックアップ）**: [context.rs](../../crates/sofel-read/src/layout/context.rs#L724-L794) の `ChainedSequenceContext::new` 形式 3 を `split_first_chunk` と `split_at_checked` による単一前方スライス分割へ統一し、[apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L12733-L13040) にて `chain_fmt3_exceeds_len` による `bt + in + la > cps.len()` 先行足切り、`raw_ty` と `is_ext` のループ外出し、`filter_props_mask`（[apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L12395-L12408)）と `refresh_cold_gsub_scratch`（[apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L12423-L12445)）における `HAS_MARKS == 0 && !(IGNORE_BASE_GLYPHS | IGNORE_LIGATURES)` 時のマーク系属性走査（`IGNORE_MARKS`、`USE_MARK_FILTERING_SET`、`MARK_ATTACHMENT_TYPE_MASK`）省略、および `Admission::Accepted` 済み `raw_lookup` 呼び出し元（[apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L1167-L1184)、[L13267-L13480](../../crates/sofel-shape/src/layout/apply.rs#L13267-L13480)）の冗長な `extension_types_agree` 除去を行う。
- **H3（計画構築の非確保化と SFNT 単一走査）**: [tag.rs](../../crates/sofel-shape/src/tag.rs#L140-L629) へ固定長スタックバッファ実装 `TagSink` と `ot_tags_from_script_and_language_inline`（[L586-L629](../../crates/sofel-shape/src/tag.rs#L586-L629)）を追加して [plan.rs](../../crates/sofel-shape/src/plan.rs#L609-L616) から呼び出すとともに `parse_private_use_subtag` の `Vec` を排除し、[map.rs](../../crates/sofel-shape/src/layout/map.rs#L244-L650) にて `stages` と `m.stages` および `m.lookups` の事前予約（重複 `index` マージ時の非可換フィールド `random`、`per_syllable`、`feature_tag` 順序を保つため安定な `sort_by_key` を維持）を行い、[plan.rs](../../crates/sofel-shape/src/plan.rs#L650-L668) と [arabic.rs](../../crates/sofel-shape/src/shapers/arabic.rs#L210-L226) の重複 `map.feature` 二分探索を統合し、[lib.rs](../../crates/sofel-font/src/lib.rs#L1076-L1115) の `Font::shaping_tables` を `self.sfnt.records()` の単一走査と 3 ビット既出マスクへ統合する。
- **H4（`sofel-read` 検証の局所残余化と非 `dyn` 分離）**: [gdef.rs](../../crates/sofel-read/src/layout/sanitize/gdef.rs#L1-L253) を `rem: &mut usize` 受け渡しと関数ポインタ引数 `narrow_target` および `wide_target`（`lig_caret_list::<const WIDE: bool>` 含む）へ改めて `dyn FnMut` を排除し、[lookups.rs](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L16-L824) の `coverage_cost` 単一ヘッダ読取と `subtable_body_const::<const POSITIONING: bool, const TY: u16>` による `check_chunks` 局所 `local_rem` 分離ループ（`Extension` の `Option<u16>` センチネルと `*rem = saved` 維持）を実装し、[mod.rs](../../crates/sofel-read/src/layout/mod.rs#L526-L532) の `TagRecords::find` を `hb_bsearch_records` へ置き換える。

## 実装しないこと

- 閾値 `32` の `LAZY_DIGEST_THRESHOLD`（H1）は `NotoSansDuployan-Regular | first shaping duployan.txt`（`len = 29`）の `LazyLayoutCache` 構築をスキップして冷状態命令数比を `1.0457`（対象項目 `3.1438` 倍）へ悪化させるため実装しない。
- 冷サブテーブルループで `primary_coverage` と `glyphs.hit_mask` の前に `ChainedSequenceContext::new` と `SequenceContext::new` を全解析する構成（H2 初期案）は、`input[0]` ミス時に不要な配列検証が増え `extra/source-han` TTB（`+5.82%`）や `extra/devanagari`（`+4.09%`）を悪化させるため実装しない。

## 不変条件

| 項目 | 境界と条件 | 契約 |
| --- | --- | --- |
| I1 (`LAZY_DIGEST_THRESHOLD`) | `shape_count == 0` かつ `len <= 16` / `len >= 17` / 再利用 `shape_count >= 1` | `16` 以下かつ初回のみ遅延し、`17` 以上および再利用時はキャッシュを構築して `ShapePlan::with_eager_lookups()` と出力一致する |
| I2 (冷文脈、属性、および拡張) | `bt + in + la > cps.len()` と `== cps.len()`、`HAS_MARKS == 0` と `!= 0`、`Extension` | 全境界で `ShapePlan::with_eager_lookups()` とグリフ、クラスタ、フラグ、および位置が一致する |
| I3 (`ot_tags`、`MapBuilder`、および `shaping_tables`) | `-x-hbsc-`、`-x-hbot-`、重複ルックアップ統合、および順不同または重複 OOB ディレクトリ | 既存公開タグ API と計画出力が一致し、`Font::shaping_tables()` は全テーブルで `shaping_table(tag)` と先頭一致する |
| I4 (`sofel-read` 検証と二分探索) | `GDEF` 1.0–1.4 の 1B 過不足、`Extension` 型不一致、`TagRecords::find` | [ADR 0059](0059-layout-sanitizer-diagnostics.md) と [ADR 0464](0464-cold-gdef-deferral-single-pass-font-tables-and-extension-sanitize.md) の `Option<u16>` センチネルと `*rem = saved` および全探索結果を厳密に保つ |

- I1: [buffer.rs](../../crates/sofel-shape/src/buffer.rs#L1269) と [apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L11304) の閾値 `16` 分岐は、初回実行の `len <= 16` と `len >= 17` および温状態再利用バッファにおいて `ShapePlan::with_eager_lookups()` と同一の結果を返し、温状態再利用バッファではヒープ確保を行わない。
- I2: [apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L12395-L13040) と [context.rs](../../crates/sofel-read/src/layout/context.rs#L724-L794) の冷経路変更は、長さ足切り境界、`HAS_MARKS == 0` のマーク系属性検査省略、および検査済み `Extension` ルックアップにおいて `ShapePlan::with_eager_lookups()` と一致する。
- I3: [tag.rs](../../crates/sofel-shape/src/tag.rs#L586-L629)、[map.rs](../../crates/sofel-shape/src/layout/map.rs#L244-L650)、[plan.rs](../../crates/sofel-shape/src/plan.rs#L609-L668)、[arabic.rs](../../crates/sofel-shape/src/shapers/arabic.rs#L210-L226)、および [lib.rs](../../crates/sofel-font/src/lib.rs#L1076-L1115) は `Font::shaping_tables` の先頭一致（順不同や重複 OOB 含む）と計画出力の同一性を保ち、公開 C API 関数数（`2428`）および `#![no_std]` と `#![forbid(unsafe_code)]` を保つ。
- I4: [gdef.rs](../../crates/sofel-read/src/layout/sanitize/gdef.rs#L1-L253)、[lookups.rs](../../crates/sofel-read/src/layout/sanitize/lookups.rs#L16-L824)、および [mod.rs](../../crates/sofel-read/src/layout/mod.rs#L526-L532) は `GDEF` 予算境界、`Extension` 異種サブテーブル検知時の `*rem = saved` 復元、および `TagRecords::find` 二分探索結果を保持し、0 回のヒープ確保で完結する。

## トレードオフ

`LAZY_DIGEST_THRESHOLD = 16` は初回短文（`Amiri` や `NotoNastaliqUrdu`）のキャッシュ構築費を省く一方、入力長が 17 から 29 の範囲にある重文脈フォントには消化表を維持するため、`duployan.txt`（`len = 29`）の逆行を防ぎつつ `fa-thelittleprince.txt`（`len = 12`）を高速化できる。

`subtable_body_const::<POS, TY>` の 17 通りモノモルフィゼーション（うち `(false, 7)` と `(true, 9)` の `EXTENSION` 分岐は `lookup_bytes` が事前分岐および内部型拒否を行うため到達不能）は `sofel-read` 検証コードサイズをわずかに増やす一方、非拡張ルックアップのサブテーブル走査ループからテーブル種別とルックアップ種別の分岐を完全に消し、`local_rem` をレジスタに留めて冷経路命令数を `3.33%` 削減する利点が上回る。

## 結果

最終採用版（H1b、H2v2、H3、および H4）と [ADR 0479](0479-normalize-compose-mask-default-ltr-and-short-cached-shaping.md) 保存バイナリの同一時間帯連続 `SOFEL_PAIRED_MS=250` 計測（ロードアベレージ: 基準 `0479` `51.31 -> 48.77`、最終 `0480` `48.77 -> 52.86`）における幾何平均は、対 [ADR 0479](0479-normalize-compose-mask-default-ltr-and-short-cached-shaping.md) のサイクル比が全 43 項目 `0.9658`、温状態 22 項目 `0.9952`、冷状態 21 項目 `0.9359`、命令数比が全項目 `0.9684`、温状態 `0.9999`、冷状態 `0.9364` であった。
なお、中間段階（H1、H1b、H2 初期案、H2v2、H3、H4）の比較値およびロードアベレージは最終 TSV（`adr0480-shape.tsv`）には含まれない中間測定記録である。
また精読後、`map.rs` の重複ルックアップソートのみ非可換フィールド保護のため安定な `sort_by_key` へ戻した。

対 HB サイクル比の幾何平均は全項目 `0.3639 -> 0.3481`（HB ÷ sofel `2.7477 -> 2.8723`）、温状態 `0.4667 -> 0.4573`、冷状態 `0.2804 -> 0.2616`（HB ÷ sofel `3.5660 -> 3.8220`）へ、対 HB 命令数比は全項目 `0.3663 -> 0.3546`、温状態 `0.4724 -> 0.4724`、冷状態 `0.2805 -> 0.2625` へそれぞれ低下した。

対 HB サイクル比 `0.50` 超の項目数は `17 -> 16`（温状態 `10 -> 10`、冷状態 `7 -> 6`）へ減少し、`extra/khmer | first shaping role-default-und` が `0.5372 -> 0.4566`（命令数比 `0.4945`）へ反転したほか、冷状態目標の `Amiri-Regular`（`0.7437 -> 0.6478`）、`extra/balinese`（`0.6686 -> 0.6099`）、`extra/source-han` TTB（`0.6462 -> 0.5806`）、`extra/arabic`（`0.6445 -> 0.6036`）、`extra/hebrew`（`0.5903 -> 0.5617`）、および `extra/source-serif`（`0.5369 -> 0.5149`、命令数比 `0.4566`）も軒並み短縮した。

| フォント | 項目 | 0479 cyc | 0480 cyc | cyc比 | 0479 ins | 0480 ins | ins比 | 0479 cyc/HB | 0480 cyc/HB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Roboto-Regular | shaping en-thelittleprince.txt | 6701482 | 6674345 | 0.9960 | 24263785 | 24263856 | 1.0000 | 0.4045 | 0.4010 |
| Roboto-Regular | first shaping en-thelittleprince.txt | 62235 | 59968 | 0.9636 | 334381 | 323837 | 0.9685 | 0.3968 | 0.3833 |
| Roboto-Regular | shaping en-words.txt | 10145845 | 10158898 | 1.0013 | 47818611 | 47818598 | 1.0000 | 0.4535 | 0.4457 |
| Roboto-Regular | first shaping en-words.txt | 22266 | 20721 | 0.9306 | 117518 | 108745 | 0.9253 | 0.1567 | 0.1459 |
| SourceSerifVariable-Roman | shaping react-dom.txt | 95768041 | 94462300 | 0.9864 | 341890181 | 341755823 | 0.9996 | 0.4352 | 0.4359 |
| SourceSerifVariable-Roman | first shaping react-dom.txt | 14671 | 13966 | 0.9519 | 74794 | 71122 | 0.9509 | 0.3430 | 0.3266 |
| NotoSansDevanagari-Regular | shaping hi-words.txt | 42633812 | 41582001 | 0.9753 | 151263947 | 151236926 | 0.9998 | 0.6711 | 0.6637 |
| NotoSansDevanagari-Regular | first shaping hi-words.txt | 36043 | 33503 | 0.9295 | 201709 | 186965 | 0.9269 | 0.2737 | 0.2538 |
| Amiri-Regular | shaping fa-thelittleprince.txt | 55553867 | 55308894 | 0.9956 | 206442034 | 206435057 | 1.0000 | 0.4104 | 0.4144 |
| Amiri-Regular | first shaping fa-thelittleprince.txt | 86994 | 75488 | 0.8677 | 464502 | 410614 | 0.8840 | 0.7437 | 0.6478 |
| NotoNastaliqUrdu-Regular | shaping fa-thelittleprince.txt | 129022815 | 127962161 | 0.9918 | 472864717 | 472768141 | 0.9998 | 0.6284 | 0.6383 |
| NotoNastaliqUrdu-Regular | first shaping fa-thelittleprince.txt | 186943 | 162504 | 0.8693 | 965062 | 833540 | 0.8637 | 0.0337 | 0.0294 |
| NotoNastaliqUrdu-Regular | shaping fa-words.txt | 161141759 | 150802801 | 0.9358 | 485730259 | 485536383 | 0.9996 | 0.7092 | 0.6768 |
| NotoNastaliqUrdu-Regular | first shaping fa-words.txt | 101628 | 99782 | 0.9818 | 541976 | 535304 | 0.9877 | 0.0185 | 0.0182 |
| Gulzar-Regular | shaping fa-thelittleprince.txt | 478860391 | 469375037 | 0.9802 | 1811656054 | 1811353204 | 0.9998 | 0.1845 | 0.1790 |
| Gulzar-Regular | first shaping fa-thelittleprince.txt | 2240914 | 2100863 | 0.9375 | 10217346 | 9626752 | 0.9422 | 0.4825 | 0.4552 |
| Gulzar-Regular | shaping fa-words.txt | 368197610 | 355449168 | 0.9654 | 1025895830 | 1025099738 | 0.9992 | 0.1854 | 0.1825 |
| Gulzar-Regular | first shaping fa-words.txt | 868510 | 806409 | 0.9285 | 4728733 | 4401910 | 0.9309 | 0.2148 | 0.1979 |
| NotoSansDuployan-Regular | shaping duployan.txt | 1269586291 | 1285269171 | 1.0124 | 6745120926 | 6745740802 | 1.0001 | 0.2310 | 0.2390 |
| NotoSansDuployan-Regular | first shaping duployan.txt | 9223401 | 9381686 | 1.0172 | 43801394 | 43570428 | 0.9947 | 0.4673 | 0.4716 |
| Mplus1p-Regular | shaping ja-runs.txt | 20573490 | 20716210 | 1.0069 | 105391798 | 105391772 | 1.0000 | 0.4664 | 0.4550 |
| Mplus1p-Regular | first shaping ja-runs.txt | 11995 | 11606 | 0.9676 | 66393 | 64321 | 0.9688 | 0.2923 | 0.2817 |
| Mplus1p-Regular | shaping ja-runs.txt TTB | 24309581 | 25087485 | 1.0320 | 119242136 | 119254742 | 1.0001 | 0.4182 | 0.4084 |
| Mplus1p-Regular | first shaping ja-runs.txt TTB | 11166 | 10948 | 0.9805 | 62541 | 61100 | 0.9770 | 0.4858 | 0.4741 |
| extra/arabic | shaping role-default-und | 2546 | 2543 | 0.9988 | 15434 | 15434 | 1.0000 | 0.8467 | 0.8201 |
| extra/arabic | first shaping role-default-und | 33308 | 31630 | 0.9496 | 188576 | 180497 | 0.9572 | 0.6445 | 0.6036 |
| extra/devanagari | shaping role-default-und | 3060 | 3091 | 1.0101 | 16198 | 16198 | 1.0000 | 0.9003 | 0.8939 |
| extra/devanagari | first shaping role-default-und | 84453 | 74955 | 0.8875 | 477640 | 425943 | 0.8918 | 0.0333 | 0.0294 |
| extra/khmer | shaping role-default-und | 1461 | 1466 | 1.0034 | 8111 | 8111 | 1.0000 | 0.7558 | 0.7491 |
| extra/khmer | first shaping role-default-und | 32684 | 27761 | 0.8494 | 193773 | 165389 | 0.8535 | 0.5372 | 0.4566 |
| extra/myanmar | shaping role-default-und | 2333 | 2331 | 0.9991 | 13737 | 13737 | 1.0000 | 0.7050 | 0.7006 |
| extra/myanmar | first shaping role-default-und | 63259 | 59144 | 0.9349 | 348878 | 332246 | 0.9523 | 0.4441 | 0.4150 |
| extra/balinese | shaping role-default-und | 2149 | 2143 | 0.9972 | 11839 | 11839 | 1.0000 | 0.1447 | 0.1466 |
| extra/balinese | first shaping role-default-und | 81331 | 74604 | 0.9173 | 434757 | 400883 | 0.9221 | 0.6686 | 0.6099 |
| extra/hebrew | shaping role-default-und | 1881 | 1892 | 1.0058 | 11324 | 11324 | 1.0000 | 0.7374 | 0.7076 |
| extra/hebrew | first shaping role-default-und | 15862 | 15361 | 0.9684 | 85111 | 81951 | 0.9629 | 0.5903 | 0.5617 |
| extra/source-serif | shaping role-default-und | 906 | 913 | 1.0077 | 5347 | 5346 | 0.9998 | 0.6633 | 0.6416 |
| extra/source-serif | first shaping role-default-und | 31596 | 30472 | 0.9644 | 161530 | 155046 | 0.9599 | 0.5369 | 0.5149 |
| extra/source-han | shaping role-default-und TTB | 323 | 322 | 0.9969 | 2211 | 2211 | 1.0000 | 0.4480 | 0.3951 |
| extra/source-han | first shaping role-default-und TTB | 45492 | 41222 | 0.9061 | 269046 | 238134 | 0.8851 | 0.6462 | 0.5806 |
| extra/amstelvar | shaping role-default-und | 588 | 585 | 0.9949 | 3475 | 3475 | 1.0000 | 0.6229 | 0.5781 |
| extra/amstelvar | first shaping role-default-und | 5900 | 5723 | 0.9700 | 31029 | 30356 | 0.9783 | 0.1947 | 0.1885 |
| SourceSerifVariable-Roman | shaping react-dom.txt wght=500 | 104448581 | 104931893 | 1.0046 | 373279998 | 373346452 | 1.0002 | 0.4329 | 0.4256 |

## テスト設計

- [adr0480_cold_paths.rs](../../crates/sofel-shape/tests/adr0480_cold_paths.rs) の `adr0480_i1_cold_digest_threshold_16_and_reused_buffer_parity` で、閾値 `16` 境界（`len = 15/16/17`）の冷状態と温状態再利用バッファ一致を検証する。
- 同ファイルの `adr0480_i2_chain_fmt3_cutoff_has_marks_and_extension_parity` と `adr0480_i3_inline_ot_tags_and_map_compile_parity` で、`ChainContext` 形式 3 長さ足切り、`HAS_MARKS == 0` 時のマーク系属性省略、検査済み `Extension` ルックアップ、および `ot_tags` とアラビア計画構築について `ShapePlan::with_eager_lookups()` との完全一致を検証する。
- [adr0480_zero_alloc.rs](../../crates/sofel-shape/tests/adr0480_zero_alloc.rs) の `adr0480_i1_i2_warm_reused_buffer_shape_and_sanitize_zero_alloc` で、`sofel-read` のテーブル検証および `latn` と `arab` 両計画の温状態再利用バッファ連続実行が `GlobalAlloc` カウンタ上で 0 回のヒープ確保であることを検証する。
- [adr0480_shaping_tables.rs](../../crates/sofel-font/tests/adr0480_shaping_tables.rs) の `adr0480_i3_single_pass_shaping_tables_unsorted_and_duplicate_oob` で、`Font::shaping_tables` が順不同ディレクトリ、先頭 OOB 重複レコード、および検証棄却テーブルにおいて `shaping_table(tag)` と厳密に一致することを検証する。
- [adr0480_sanitizer.rs](../../crates/sofel-read/tests/adr0480_sanitizer.rs) の `adr0480_i4_gdef_local_rem_budget_and_wide_targets` と `adr0480_i4_lookup_bytes_const_dispatch_and_tag_records_find` で、GDEF 1.4 ワイドオフセットと予算枯渇、非拡張 `ty` 別分離ディスパッチ、`Extension` 型不一致拒否、および `TagRecords::find` 二分探索を検証する（`GDEF` 1.0–1.4 の 1B 過不足および大きな予算での `*rem = saved` 境界は既存 `sofel-read` サニタイザテスト群と合わせて担保する）。

## 受けいれ条件

- A1: 新設した 4 本の統合テストを含む `sofel-read`、`sofel-font`、および `sofel-shape` の全テストが合格し、`sofel-bench --once --filter "shaping" --testdata target/testdata` が 43 項目すべてで HarfBuzz と一致すること。
- A2: `cargo fmt --check`、変更 3 クレートの `cargo clippy --all-targets -- -D warnings`、`check-deps.sh`、`check-test-names.sh`、`count-test-skips.sh`（`0`）、`check-capi.sh`（`2428` 関数維持）、および `adr-guard` 検査（`check-status`、`check-numbers`、`links`）がすべて終了コード 0 で通ること。

## 参考文献

- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0020: シェーピングの土台（`sofel-shape`、GDEF、GSUB、GPOS、バッファ、計画、既定のシェーパー）](0020-shaping-foundation.md)
- [ADR 0059: シェーピングで破損したレイアウト表を扱う規則を HarfBuzz に合わせ、検証時に結果を報告する](0059-layout-sanitizer-diagnostics.md)
- [ADR 0464: 冷経路 `LazyLayoutCache` 確保と GDEF 展開の遅延、単一走査 `FontTables`、および単一走査 `EXTENSION` 検証](0464-cold-gdef-deferral-single-pass-font-tables-and-extension-sanitize.md)
- [ADR 0477: レイアウト検証の局所レジスタ `rem` 貫通および計画遅延候補の選別](0477-local-register-budget-in-layout-sanitizer.md)
- [ADR 0479: 正規化遅延出力、合成ビット判定、既定 LTR 融合、および短縮整形拡張](0479-normalize-compose-mask-default-ltr-and-short-cached-shaping.md)
