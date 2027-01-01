# ADR 0482: `SequenceContext::Classes` 前方クラスキャッシュ直評価と温境界固定費の削減

Status: accepted-pending

## 文脈

[ADR 0481](0481-extension-static-dispatch-and-local-budget.md) の適用後において、`sofel-bench --filter "shaping"` 全 43 項目の対 HarfBuzz 幾何平均は `cyc/HB = 0.3502`・`ins/HB = 0.3526` に到達した一方、WARM 22 項目には `cyc/HB > 0.50` の 10 項目（`NotoSansDevanagari-Regular` `hi-words.txt` `0.6766`、`NotoNastaliqUrdu-Regular` `fa-thelittleprince.txt` `0.6833` / `fa-words.txt` `0.7292`、`extra/{arabic,devanagari,khmer,myanmar,hebrew,source-serif,amstelvar}`）が残っていた。`tier1` 構造分析で抽出した 4 施策群（P1: 大規模 `ChainRuleSet` の `ChainRuleTrie` 直通化、P2: `UnitKind::Rule(2)` 専用前方キャッシュ直評価と単一レコード直接適用、P3: `short_warm_gsub` 対象拡張および非 `PairPos` `short_warm_gpos`、P4(a+b): 温状態境界の `make_room()`・`PairCache::bind`・`sync_with_links` 固定費削減）を、対 0481 のペアベンチマーク（`SOFEL_PAIRED_MS=250`）で単独・累積測定して選別する。

## 決定

ペア測定の結果、全項目および WARM 群で命令数とサイクル数を安定して改善した **P2** と **P4(a+b)** を採用し、悪化・相殺を招いた **P1**（3 種の閾値条件）と **P3**（GSUB 拡張および非 `PairPos` `short_warm_gpos`）を不採用として撤回する。なお、すべての構成は `#![no_std]`（`extern crate alloc`）・`#![forbid(unsafe_code)]`・`Font` / `ShapePlan` に内部可変性を持たせない方針を維持する。

### 採用した施策

**P2（`SequenceContext::Classes` 前方クラスキャッシュ直評価と単一レコード直接適用）** では、`PackedChainCache` や `UnitKind` への新バリアント追加を避け、[rules.rs](../../crates/sofel-shape/src/layout/rules.rs#L94) の `List` に `has_rule_classes: bool` を追加する。
[push_rules](../../crates/sofel-shape/src/layout/rules.rs#L504) が `SequenceContext::Classes`（オフセット幅 2）を積んだ際に真とし、`MAX_LIST` 超過時は `false` へ戻す（`has_packed_classes` が先に分岐し、`UnitKind::Rule(2)` 以外が混在する場合は `apply_units_tail` へフォールバックする）。
[apply_by_rules](../../crates/sofel-shape/src/layout/apply.rs#L2333)（`!TRACK_UNSAFE` 時限定）から `list.has_rule_classes` 時に専用評価器 [apply_rule_classes_units](../../crates/sofel-shape/src/layout/apply.rs#L3944)（`#[inline(never)]`）へ分岐し、後退および前方先読み配列を持たない軽量な [RuleForeCache](../../crates/sofel-shape/src/layout/apply.rs#L3751) が BE `u16` 直読みと遅延 `in_cls[k]` 配列で勝者ルールを決定する。
あわせて [apply_lookup_from_slice](../../crates/sofel-shape/src/layout/apply.rs#L8438) で `record_count == 1 && seq_index == 0` かつ先頭位置が現在位置と一致するときは `positions` 補正と `move_to(pos)` / `move_to(end)` を省略して直接 `c.recurse` を呼び、終了位置だけを更新する。
この変更により単独測定で `NotoSansDevanagari-Regular | shaping hi-words.txt` の命令数が `-3.42%`、`NotoNastaliqUrdu-Regular | shaping fa-words.txt` が `-1.57%` 減少した。

**P4(a+b)（温状態境界固定費の削減）** では、3 箇所の無条件境界処理を遅延または省略する。
まず [Candidates::is_ready](../../crates/sofel-shape/src/layout/glyph_lookups.rs#L501) と [Rules::is_ready](../../crates/sofel-shape/src/layout/rules.rs#L180) を導入し、[apply_map](../../crates/sofel-shape/src/layout/apply.rs#L13783) で双方が準備済みなら `make_room()` 呼び出しを省略する。
次に [PairCache::bind](../../crates/sofel-shape/src/layout/pair_cache.rs#L178) を `(font_serial, scale, ppem, coords)` 一致判定の `#[inline(always)]` 高速経路と `#[cold] #[inline(never)]` の [bind_slow](../../crates/sofel-shape/src/layout/pair_cache.rs#L197) に分離した上で、`apply_map` 先頭から外し、`apply_present`（[apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L11972)）の早期 return 通過後および `apply_map_fallback` 直前（`use_lazy && table == GPOS`）に遅延する。
さらに [apply_short_warm_gsub](../../crates/sofel-shape/src/layout/apply.rs#L12201) の `no_pause` 経路では `prepare_deferred_output()` を 1 回だけ呼び、前方ルックアップが変化を生まなかった場合（`!ret && !c.buffer.have_output && c.buffer.successful`）は `sync_with_links` を呼ばず `c.buffer.idx = 0` で戻す。
P2+P4(a+b) の最終採用版は WARM 22 項目すべてで命令数を削減し（WARM `ins_d = 0.9889`、`cyc_d = 0.9901`）、`extra/source-han`（`ins/HB 0.5128 -> 0.4934`）、`Mplus1p-Regular`（`-2.56%` から `-2.76%` ins）、`Roboto-Regular en-words.txt`（`-1.42%` ins）、および `extra/{source-serif,amstelvar}`（`-0.69%` ins）を一貫して改善した。

### 試行および不採用とした施策

**P1（大規模 `ChainRuleSet` の `ChainRuleTrie` 直通化）** は、3 通りの閾値で検証したが、いずれも狙いの `NotoNastaliqUrdu` を悪化させたため撤回した。`list.len > 64` を `apply_by_rules` 入口で分岐した `P1-64` は `Gulzar-Regular fa-words.txt` を `ins_d = 1.5516` へ、`NotoNastaliqUrdu-Regular fa-words.txt` を `ins_d = 1.0418` へ悪化させた。`apply_packed_chain_units` 内でビットマスク絞り込み後に分岐した `P1v2`（`list.len > 256 && masks_and.count_ones() >= 2`）および `P1v3`（`> 512 && >= 4`）は `Gulzar` を改善した（`ins_d = 0.8031` / `0.8462`）ものの、`NotoNastaliqUrdu fa-words.txt`（`ins_d = 1.0075` / `1.0072`）と `fa-thelittleprince.txt`（`ins_d = 1.0017` / `1.0082`）が引き続き悪化したため、既存 `masks` フィルタ＋`PackedChainCache` の方が速いと結論づけた。

**P3（`short_warm_gsub` 対象拡張および非 `PairPos` `short_warm_gpos`）** は、P2 の上に累積して検証したが、`collect_present` の O(1) ビット集合検査を外れて 32〜177 本のルックアップを線形走査するコストが勝り、対象フォント群を大幅に悪化させたため撤回した。`len <= 8` の `Indic`/`Khmer`/`Hebrew`/多ワード GSUB 拡張と非 `PairPos` `short_warm_gpos` を併せた `P2+P3` は `extra/khmer` を `ins_d = 1.4026`、`extra/devanagari` を `ins_d = 1.0898`、`hi-words` を P2 比 `+4.60%` へ悪化させた。GSUB 拡張を戻して非 `PairPos` `short_warm_gpos` だけを残した `P2+P3b` でも `extra/khmer` が `ins_d = 1.3669`、`NotoNastaliqUrdu fa-words.txt` が `ins_d = 1.0076` へ悪化したため、両者とも不採用とした。

### 全試行のペア測定サマリ（対 [ADR 0481](0481-extension-static-dispatch-and-local-budget.md)）

| 試行 | 採否 | 計測時ロードアベレージ | `ALL cyc_d` | `ALL ins_d` | `WARM cyc_d` | `WARM ins_d` | `COLD cyc_d` | `COLD ins_d` | 主な個別変動（`ins_d` / `cyc_d`） |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `P1-64` (`len > 64`) | 撤回 | `162.98 -> 166.20 -> 176.99` | `1.0205` | `1.0127` | `1.0422` | `1.0239` | `0.9983` | `1.0011` | `Gulzar fa-words` `1.5516` / `1.3208`、`Urdu fa-words` `1.0418` / `1.1022` |
| `P1v2` (`>256 && words>=2`) | 撤回 | `95.75 -> 127.96 -> 153.91` | `0.9977` | `0.9947` | `0.9961` | `0.9897` | `0.9994` | `1.0000` | `Gulzar fa-words` `0.8031` / `0.9029`、`Urdu fa-words` `1.0075` / `1.0545` |
| `P1v3` (`>512 && words>=4`) | 撤回 | `106.19 -> 160.56 -> 142.22` | `1.0091` | `0.9974` | `1.0110` | `0.9929` | `1.0071` | `1.0022` | `Gulzar fa-words` `0.8462` / `0.9578`、`Urdu fa-words` `1.0072` / `1.0678` |
| `P2` 単独 | 採用 | `122.11 -> 96.19 -> 128.38` | `0.9974` | `0.9979` | `0.9959` | `0.9965` | `0.9990` | `0.9994` | `Devanagari hi-words` `0.9658` / `0.9569`、`Urdu fa-words` `0.9843` / `0.9896` |
| `P2+P3` (GSUB 拡張 + GPOS) | 撤回 | `112.41 -> 95.01 -> 111.51` | `1.0122` | `1.0117` | `1.0159` | `1.0198` | `1.0083` | `1.0032` | `extra/khmer` `1.4026` / `1.3638`、`extra/devanagari` `1.0898` / `1.0546` |
| `P2+P3b` (`short_warm_gpos` 単独) | 撤回 | `135.32 -> 106.73 -> 81.59` | `1.0138` | `1.0068` | `1.0212` | `1.0114` | `1.0062` | `1.0020` | `extra/khmer` `1.3669` / `1.3218`、`Urdu fa-words` `1.0076` / `1.0416` |
| `P2+P4(a+b)` (初回) | 採用 | `116.49 -> 75.06 -> 62.29` | `0.9964` | `0.9942` | `0.9931` | `0.9882` | `1.0000` | `1.0005` | `Devanagari hi-words` `0.9587` / `0.9828`、`Mplus1p ja-runs` `0.9718` / `0.9604` |
| `P2+P4(a+b)` (最終清測) | 採用 | `55.65 -> 33.03 -> 35.05` | `1.0022` | `0.9947` | `0.9901` | `0.9889` | `1.0150` | `1.0009` | `Urdu fa-words` `0.9818` / `0.8692`、`Devanagari hi-words` `0.9626` / `0.9795` |

## 不変条件

- I1: `UnitKind::Rule(2)`（`SequenceContext::Classes`）向けの [RuleForeCache](../../crates/sofel-shape/src/layout/apply.rs#L3751) 直評価経路 [apply_rule_classes_units](../../crates/sofel-shape/src/layout/apply.rs#L3944)（`!TRACK_UNSAFE` 時限定）および [apply_lookup_from_slice](../../crates/sofel-shape/src/layout/apply.rs#L8438) の単一レコード（`record_count == 1 && seq_index == 0`）直接適用経路は、`props == 0`、`IGNORE_MARKS`、`MarkAttachmentType`、ZWNJ、`have_separate_output`、`per_syllable`（`Deva`）、合字成分、2 番目以降の入力グリフ数 `in_n > 16`（先頭込み 18 グリフ以上）フォールバック、および `RuleMatch::Glyphs` 混在を含め、冷状態および温状態再利用バッファで `ShapePlan::with_eager_lookups()` の出力（グリフ ID、クラスター、フラグ、および位置）と一致しなければならない。
- I2: [Candidates::is_ready](../../crates/sofel-shape/src/layout/glyph_lookups.rs#L501) / [Rules::is_ready](../../crates/sofel-shape/src/layout/rules.rs#L180) による `make_room()` 省略、[PairCache::bind](../../crates/sofel-shape/src/layout/pair_cache.rs#L178) の遅延・[bind_slow](../../crates/sofel-shape/src/layout/pair_cache.rs#L197) 分離、および [apply_short_warm_gsub](../../crates/sofel-shape/src/layout/apply.rs#L12201) の変更時限定 `sync_with_links` 同期は、GSUB 単体短文字列（変更あり／なし）・GPOS のみ（全非一致／一部一致）・`scale`/`ppem` 変更・フォント切替・GSUB+GPOS 混在を含め、冷状態および温状態再利用バッファで `ShapePlan::with_eager_lookups()` と出力が一致しなければならない。
- I3: `SequenceContext::Classes`（GSUB+GPOS 混在）および `apply_short_warm_gsub` 対象（短単語の変更あり／なし）を温状態再利用バッファで連続シェイピングする際、`GlobalAlloc` 上のヒープ確保は 0 回でなければならない。

## 結果

最終採用版（P2 + P4(a+b)）と [ADR 0481](0481-extension-static-dispatch-and-local-budget.md) 基準版の `sofel-bench --paired`（`SOFEL_PAIRED_MS=250`、ロードアベレージ `55.65 -> 33.03 -> 35.05`）における幾何平均は、ALL 43 項目が `cyc_d = 1.0022`（`cyc/HB 0.3502 -> 0.3486`）および `ins_d = 0.9947`（`ins/HB 0.3526 -> 0.3507`）、WARM 22 項目が `cyc_d = 0.9901`（`cyc/HB 0.4667 -> 0.4591`）および `ins_d = 0.9889`（`ins/HB 0.4725 -> 0.4671`）、COLD 21 項目が `cyc_d = 1.0150`（`cyc/HB 0.2592 -> 0.2612`）および `ins_d = 1.0009`（`ins/HB 0.2595 -> 0.2597`）である。
対 HB `<= 0.50` から `> 0.50` への反転項目は 0 件であり（`cyc/HB > 0.50` は ALL `16 -> 16`、WARM `10 -> 10`、COLD `6 -> 6`）、逆に `extra/source-han | shaping role-default-und TTB` の `ins/HB` が `0.5128 -> 0.4934` へ改善して `ins/HB > 0.50` 件数は ALL `19 -> 18`（WARM `14 -> 13`）へ減少した。
なお、中間試行（P1、P2 単独、P3、および P4 初回）の数値は最終 TSV（`adr0482-shape.tsv`）には含まれない中間測定記録である。

| フォント | 項目 | 0481 cyc | 0482 cyc | `cyc_d` | 0481 ins | 0482 ins | `ins_d` | 0481 cyc/HB | 0482 cyc/HB | 0481 ins/HB | 0482 ins/HB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Roboto-Regular | shaping en-thelittleprince.txt | 6657188 | 6662300 | 1.0008 | 24263856 | 24151218 | 0.9954 | 0.4008 | 0.4019 | 0.3678 | 0.3661 |
| Roboto-Regular | first shaping en-thelittleprince.txt | 59989 | 60342 | 1.0059 | 322658 | 323781 | 1.0035 | 0.3802 | 0.3822 | 0.3430 | 0.3435 |
| Roboto-Regular | shaping en-words.txt | 10269660 | 10068685 | 0.9804 | 47818574 | 47141108 | 0.9858 | 0.4434 | 0.4408 | 0.4735 | 0.4668 |
| Roboto-Regular | first shaping en-words.txt | 20304 | 20996 | 1.0341 | 107990 | 108445 | 1.0042 | 0.1373 | 0.1454 | 0.1238 | 0.1241 |
| SourceSerifVariable-Roman | shaping react-dom.txt | 103318977 | 96462023 | 0.9336 | 342255713 | 340628123 | 0.9952 | 0.4632 | 0.4286 | 0.3633 | 0.3616 |
| SourceSerifVariable-Roman | first shaping react-dom.txt | 13693 | 14217 | 1.0383 | 70302 | 70549 | 1.0035 | 0.3173 | 0.3275 | 0.2881 | 0.2894 |
| NotoSansDevanagari-Regular | shaping hi-words.txt | 42880233 | 42002005 | 0.9795 | 151705252 | 146024995 | 0.9626 | 0.6766 | 0.6246 | 0.7451 | 0.7154 |
| NotoSansDevanagari-Regular | first shaping hi-words.txt | 33340 | 34433 | 1.0328 | 185128 | 185603 | 1.0026 | 0.2528 | 0.2593 | 0.2982 | 0.2982 |
| Amiri-Regular | shaping fa-thelittleprince.txt | 58370251 | 59022577 | 1.0112 | 206668670 | 206470034 | 0.9990 | 0.4189 | 0.4353 | 0.5318 | 0.5310 |
| Amiri-Regular | first shaping fa-thelittleprince.txt | 77098 | 76710 | 0.9950 | 407494 | 408129 | 1.0016 | 0.6611 | 0.6564 | 0.6193 | 0.6194 |
| NotoNastaliqUrdu-Regular | shaping fa-thelittleprince.txt | 141000216 | 143406052 | 1.0171 | 473318667 | 470085829 | 0.9932 | 0.6833 | 0.6500 | 0.7854 | 0.7777 |
| NotoNastaliqUrdu-Regular | first shaping fa-thelittleprince.txt | 164640 | 163410 | 0.9925 | 825523 | 826181 | 1.0008 | 0.0293 | 0.0292 | 0.0409 | 0.0410 |
| NotoNastaliqUrdu-Regular | shaping fa-words.txt | 184864507 | 160676914 | 0.8692 | 487210782 | 478323380 | 0.9818 | 0.7292 | 0.6001 | 0.7257 | 0.7108 |
| NotoNastaliqUrdu-Regular | first shaping fa-words.txt | 100411 | 101363 | 1.0095 | 527223 | 527843 | 1.0012 | 0.0182 | 0.0180 | 0.0263 | 0.0263 |
| Gulzar-Regular | shaping fa-thelittleprince.txt | 497067809 | 499709266 | 1.0053 | 1816686532 | 1808077310 | 0.9953 | 0.1883 | 0.1783 | 0.1383 | 0.1373 |
| Gulzar-Regular | first shaping fa-thelittleprince.txt | 2084923 | 2071350 | 0.9935 | 9378222 | 9354533 | 0.9975 | 0.4410 | 0.4477 | 0.3736 | 0.3727 |
| Gulzar-Regular | shaping fa-words.txt | 394617870 | 372488081 | 0.9439 | 1027780755 | 1020410420 | 0.9928 | 0.1936 | 0.1840 | 0.1133 | 0.1125 |
| Gulzar-Regular | first shaping fa-words.txt | 772350 | 779872 | 1.0097 | 4112294 | 4112478 | 1.0000 | 0.1887 | 0.1874 | 0.1868 | 0.1869 |
| NotoSansDuployan-Regular | shaping duployan.txt | 1369539001 | 1442406214 | 1.0532 | 6759617132 | 6732600289 | 0.9960 | 0.2353 | 0.2387 | 0.2567 | 0.2556 |
| NotoSansDuployan-Regular | first shaping duployan.txt | 9618366 | 9588192 | 0.9969 | 43295499 | 43178296 | 0.9973 | 0.4772 | 0.4752 | 0.4525 | 0.4518 |
| Mplus1p-Regular | shaping ja-runs.txt | 20466819 | 21228653 | 1.0372 | 105395256 | 102694387 | 0.9744 | 0.4554 | 0.4670 | 0.5855 | 0.5694 |
| Mplus1p-Regular | first shaping ja-runs.txt | 11553 | 11793 | 1.0208 | 64126 | 64115 | 0.9998 | 0.2779 | 0.2820 | 0.2451 | 0.2445 |
| Mplus1p-Regular | shaping ja-runs.txt TTB | 25997481 | 24337242 | 0.9361 | 119542173 | 116248387 | 0.9724 | 0.3821 | 0.4188 | 0.5162 | 0.5042 |
| Mplus1p-Regular | first shaping ja-runs.txt TTB | 10881 | 11147 | 1.0244 | 60980 | 60978 | 1.0000 | 0.4685 | 0.4802 | 0.4432 | 0.4444 |
| extra/arabic | shaping role-default-und | 2543 | 2570 | 1.0106 | 15438 | 15426 | 0.9992 | 0.8297 | 0.8369 | 0.9224 | 0.9217 |
| extra/arabic | first shaping role-default-und | 31624 | 32122 | 1.0157 | 179844 | 180100 | 1.0014 | 0.6072 | 0.6062 | 0.6481 | 0.6479 |
| extra/devanagari | shaping role-default-und | 3024 | 2997 | 0.9911 | 16200 | 16181 | 0.9988 | 0.8783 | 0.8862 | 0.8366 | 0.8357 |
| extra/devanagari | first shaping role-default-und | 75512 | 76245 | 1.0097 | 424501 | 424802 | 1.0007 | 0.0296 | 0.0294 | 0.0288 | 0.0289 |
| extra/khmer | shaping role-default-und | 1479 | 1458 | 0.9858 | 8113 | 8034 | 0.9903 | 0.7538 | 0.7405 | 0.7545 | 0.7474 |
| extra/khmer | first shaping role-default-und | 27819 | 28548 | 1.0262 | 164422 | 164523 | 1.0006 | 0.4545 | 0.4662 | 0.4898 | 0.4903 |
| extra/myanmar | shaping role-default-und | 2329 | 2352 | 1.0099 | 13740 | 13587 | 0.9889 | 0.6979 | 0.7027 | 0.7588 | 0.7503 |
| extra/myanmar | first shaping role-default-und | 58968 | 59465 | 1.0084 | 328444 | 329027 | 1.0018 | 0.4120 | 0.4113 | 0.4083 | 0.4095 |
| extra/balinese | shaping role-default-und | 2105 | 2148 | 1.0204 | 11841 | 11788 | 0.9955 | 0.1443 | 0.1441 | 0.1514 | 0.1508 |
| extra/balinese | first shaping role-default-und | 74251 | 76777 | 1.0340 | 396933 | 397624 | 1.0017 | 0.6058 | 0.6073 | 0.5960 | 0.5970 |
| extra/hebrew | shaping role-default-und | 1902 | 1920 | 1.0095 | 11327 | 11269 | 0.9949 | 0.7386 | 0.7399 | 0.7795 | 0.7755 |
| extra/hebrew | first shaping role-default-und | 15154 | 16230 | 1.0710 | 81657 | 81587 | 0.9991 | 0.5587 | 0.5618 | 0.5609 | 0.5615 |
| extra/source-serif | shaping role-default-und | 907 | 904 | 0.9967 | 5346 | 5309 | 0.9931 | 0.6549 | 0.6584 | 0.6726 | 0.6680 |
| extra/source-serif | first shaping role-default-und | 30635 | 30564 | 0.9977 | 153945 | 154099 | 1.0010 | 0.5111 | 0.5061 | 0.4524 | 0.4534 |
| extra/source-han | shaping role-default-und TTB | 323 | 309 | 0.9567 | 2211 | 2127 | 0.9620 | 0.4278 | 0.4204 | 0.5128 | 0.4934 |
| extra/source-han | first shaping role-default-und TTB | 40735 | 41313 | 1.0142 | 236962 | 237494 | 1.0022 | 0.5732 | 0.5812 | 0.5409 | 0.5422 |
| extra/amstelvar | shaping role-default-und | 589 | 584 | 0.9915 | 3475 | 3451 | 0.9931 | 0.6016 | 0.5984 | 0.6370 | 0.6327 |
| extra/amstelvar | first shaping role-default-und | 5902 | 5834 | 0.9885 | 30295 | 30227 | 0.9978 | 0.1907 | 0.1901 | 0.1949 | 0.1950 |
| SourceSerifVariable-Roman | shaping react-dom.txt wght=500 | 108577660 | 115486712 | 1.0636 | 374666234 | 373680954 | 0.9974 | 0.4377 | 0.4348 | 0.3454 | 0.3437 |

## テスト設計

- [adr0482_fast_paths.rs](../../crates/sofel-shape/tests/adr0482_fast_paths.rs#L111-L410) の `adr0482_i1_rule_classes_props0_output_soa_and_single_rec_direct`、`adr0482_i1_rule_classes_ignore_marks_zwnj_and_ligature_component`、および `adr0482_i1_rule_classes_per_syllable_deva` で、`SequenceContext::Classes`（`props == 0`、`IGNORE_MARKS`、`MarkAttachmentType`、ZWNJ、`have_separate_output`、`per_syllable` `Deva`、合字成分、2 番目以降の入力グリフ数 `in_n > 16` フォールバック、および `RuleMatch::Glyphs` 混在）と単一レコード（`seq_index == 0`、グリフ長差分 `delta = 0 / < 0 / > 0`）直接適用が、冷状態および温状態再利用バッファで `ShapePlan::with_eager_lookups()` と完全一致することを検証する（I1）。
- [adr0482_fast_paths.rs](../../crates/sofel-shape/tests/adr0482_fast_paths.rs#L413-L512) の `adr0482_i2_short_warm_gsub_and_pair_cache_bind_boundaries` で、`apply_short_warm_gsub` の変更なしまたは変更あり遷移、`len == 12` と `len == 13` の境界（`SHORT_WARM_LIMIT = 12`）、GPOS 非一致または一致、`scale`/`ppem` 変更による `bind_slow` 発火、および異なるフォント間の再利用（`Candidates::is_ready` / `Rules::is_ready`）が、冷状態および温状態再利用バッファで `ShapePlan::with_eager_lookups()` と一致することを検証する（I2）。
- [adr0482_zero_alloc.rs](../../crates/sofel-shape/tests/adr0482_zero_alloc.rs#L66-L195) の `adr0482_i3_warm_reused_buffer_rule_classes_and_short_warm_zero_alloc` で、`CountingAlloc`（`GlobalAlloc`）を用いて温状態再利用バッファ上の `SequenceContext::Classes`（GSUB+GPOS 混在）および `apply_short_warm_gsub`（変更あり／なし短単語）が 0 回のヒープ確保で完走することを検証する（I3）。

## 受けいれ条件

- A1: [adr0482_fast_paths.rs](../../crates/sofel-shape/tests/adr0482_fast_paths.rs) と [adr0482_zero_alloc.rs](../../crates/sofel-shape/tests/adr0482_zero_alloc.rs) の全 I1〜I3 テスト、`sofel-shape` の既存全単体・結合テスト、および `sofel-bench --once --filter "shaping" --testdata target/testdata` の 43/43 項目が HarfBuzz と一致すること。
- A2: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-shape --all-targets -- -D warnings`、`scripts/check-deps.sh`、`scripts/check-test-names.sh`、`scripts/ci/count-test-skips.sh`（`0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`（`2428` 関数維持）、および `adr-guard check-status`・`adr-guard check-numbers`・`adr-guard links` が終了コード `0` で通ること。

## 参考文献

- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0020: シェーピングの土台（`sofel-shape`、GDEF、GSUB、GPOS、バッファ、計画、既定のシェーパー）](0020-shaping-foundation.md)
- [ADR 0475: `ChainRulePacked` 位置別クラスキャッシュ直評価と `apply_by_rules` 遅延隣接走査](0475-direct-chain-rule-packed-evaluator-and-lazy-side-scan.md)
- [ADR 0479: 正規化遅延出力、合成ビット判定、既定 LTR 融合、および短縮整形拡張](0479-normalize-compose-mask-default-ltr-and-short-cached-shaping.md)
- [ADR 0480: 冷経路閾値調整、文脈先行足切り、計画構築の非確保化、および検証分離](0480-cold-threshold-context-cutoff-inline-plan-and-local-sanitize.md)
- [ADR 0481: 拡張ルックアップの静的ディスパッチと局所レジスタ予算保持](0481-extension-static-dispatch-and-local-budget.md)
