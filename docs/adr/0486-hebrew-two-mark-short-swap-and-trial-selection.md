# ADR 0486: ヘブライ語 2 マーク短縮スワップ、サニタイザ検証網羅、および候補選別

Status: accepted-pending

## 文脈

[ADR 0485](0485-one-subtable-sanitize-cold-mask-pair-and-continuations-short-path.md) の適用後（`ce3a7c20`）における `sofel-bench --filter "shaping"`（`SOFEL_PAIRED_MS=250`）全 43 項目の対 HarfBuzz（以下 HB）幾何平均は `cyc/HB = 0.3404` および `ins/HB = 0.3430` である。
一方、同 ADR の `M3b2`（`HAS_CONTINUATIONS != 0` 短縮経路）では、ヘブライ語データ（`שָׁלוֹם` の `U+05B8`（`mcc = 21`）と `U+05C1`（`mcc = 10`）のような降順 2 マーク）で `cur_mcc < prev_mcc` により `allow_short_char` から脱落し、二重の `setup_masks` 呼び出しを起こす結果 `extra/hebrew | shaping role-default-und` が `11178 -> 11767 ins`（`+5.27%`、`ins/HB = 0.7692 -> 0.8097`）へ退行していた。
さらに、[ADR 0483](0483-bt0-fore-trie-simple-recurse-present-reuse-and-boundary-trim.md) の対象外である `NotoNastaliqUrdu-Regular` の 64 ルール超かつ `bt > 0` な `ChainRuleSet`（最大 1,305 ルール）10 箇所の高速化、`ZWJ`（`U+200D`）と `ZWNJ`（`U+200C`）を含む文字列での短縮経路維持、および `ADR 0485 M1a3` の 1 サブテーブル高速検証における残余サブテーブル型の網羅テストが課題として残っていた。
本 ADR では 4 群の候補（`N1a` / `N1b`、`N2`、`N3`、`N4`）を `SOFEL_PAIRED_MS=250` のペア測定およびテストで 1 つずつ評価し、改善と無害性が確認できた施策のみを採用して他案を撤回する。

## 決定

ペア測定とテスト網羅性の結果、**`N1a`（[substitute_pre_short_cached](../../crates/sofel-shape/src/shape.rs#L1193-L1233) における `Shaper::Hebrew` 限定の遅延 2 マーク交換）** と **`N4`（[adr0486_sanitizer_matrix.rs](../../crates/sofel-read/tests/adr0486_sanitizer_matrix.rs) による `ADR 0485 M1a3` 残余 1 サブテーブル型および真の予算超過の網羅テスト）** のみを採用する。
一方、`Shaper::Hebrew` を `HAS_CONT == true` 入口から除外する案（`N1b`）、`NotoNastaliqUrdu-Regular` 向け `bt > 0` 大規模 `ChainRuleSet` の `#[inline(never)]` 別経路ディスパッチ（`N2`〜`N2v5`）、および `ZWJ` / `ZWNJ` を短縮経路へ通す案（`N3`）は、利得が小さいか命令数およびサイクル数の悪化を招いたためすべて撤回した。
なお、本番コードは `#![no_std]`（`extern crate alloc`）、`#![forbid(unsafe_code)]`、[ADR 0003](0003-crate-layers.md)（部分置換済みだが `Font` および `ShapePlan` への内部可変性禁止の節は有効）、および [ADR 0059](0059-layout-sanitizer-diagnostics.md) I1（HarfBuzz との採否一致を維持し、本 ADR では `sofel-read` サニタイザを変更しない）を厳守する。

### 採用した施策（`N1a` と `N4`）

#### `N1a`: `Shaper::Hebrew` 短縮経路内での遅延 2 マーク交換

[substitute_pre_short_cached](../../crates/sofel-shape/src/shape.rs#L1193-L1233) は、`has_cont && short_circuit && plan.shaper == Shaper::Hebrew` の場合のみ `const HEBREW_SWAP: bool = true` で [substitute_pre_short_cached_inner](../../crates/sofel-shape/src/shape.rs#L1296-L1614) を単相化し、[allow_short_char](../../crates/sofel-shape/src/shape.rs#L1237-L1282) 内で連続するマークの正規結合クラス降順（`mcc_run_len == 1 && cur_mcc < *prev_mcc`）を検出する。
この条件が成立した時点では `buffer` 上の隣接 2 マークを即座に入れ替えず、`pending_swap = true` を記録してより大きい側の `*prev_mcc` を維持し `*mcc_run_len = 2` へ進めるだけとする（3 つ目のマークや直後の異体字セレクタによりフォールバックが起きた場合に、入れ替えや `merge_clusters` が既に適用された入力を `normalize` や `handle_variation_selector_cluster` へ渡さないため）。
保留された交換は、次の `cur_mcc == 0` 文字が `allow_short_char` と `nominal_glyph_parts` の双方を通過した直前、または全文字を完走して `done == len` に到達した直後でのみ [apply_hebrew_two_mark_swap](../../crates/sofel-shape/src/shape.rs#L1286-L1293)（`#[cold] #[inline(never)]`）から `buffer.merge_clusters(a, at)` と `buffer.soa.swap_items(a, b)` を呼んで確定する。
これは 2 マーク降順（`cur_mcc < prev_mcc`）の正規順序整列に限定した交換であり、[hebrew::reorder_marks](../../crates/sofel-shape/src/shapers/hebrew.rs#L87-L103) が関与する 3 マーク以上の並び替え、および `mcc` が等しい 2 マークの非交換はそのまま通常経路または未交換で扱う。
フォールバック時には `pending_swap` を破棄して未交換のまま `done` 以降の通常 `normalize` へ引き継ぐため、全 `ClusterLevel` および `GSUB` / `GPOS` の各組み合わせで HB と完全一致する。
実測では `extra/hebrew | shaping role-default-und` が `11767 -> 10389 ins`（`ins_d = 0.8829`、`ins/HB = 0.8097 -> 0.7149`、`cyc_d = 0.8977`）となり、[ADR 0485](0485-one-subtable-sanitize-cold-mask-pair-and-continuations-short-path.md) での退行を解消した上で適用前（`11178 ins`）比でも `-7.06%` 高速化した。

#### `N4`: `ADR 0485 M1a3` 残余サブテーブル検証と真の予算超過テスト

[adr0486_sanitizer_matrix.rs](../../crates/sofel-read/tests/adr0486_sanitizer_matrix.rs) を新規追加し、[adr0485_sanitizer.rs](../../crates/sofel-read/tests/adr0485_sanitizer.rs) で直接テストされていなかった残余の 1 サブテーブル fast-path 対象型を網羅した。
具体的には、非拡張 `GSUB 4 / 6` および `GPOS 1 / 2 / 4 / 8`、拡張 `GSUB 4` および `GPOS 2 / 4 / 8` の各型について、null オフセット、外側 OOB オフセット、内側 OOB オフセット、および正常サブテーブルの各境界が `Admission::Accepted` と `Admission::Discarded` を正しく返すことを検証する。
さらに、全オフセットが有効でありながら重複 `Coverage`（256 グリフ）および重複 `LigatureSet` オフセットの繰り返しだけで総コストが `budget = clamp(bytes * 64, 16384, 0x3fffffff)` を超える入力を構築し、真の予算超過時に非拡張と拡張の双方が `Admission::Discarded` を返すことを検証する。

### 試行および撤回した施策（`N1b`、`N2`、`N3`）

**`N1b`（`HAS_CONT == true` からの `Shaper::Hebrew` 除外）** は、`plan.shaper != Shaper::Hebrew` を入口条件に加えるだけで `extra/hebrew` の二重 `setup_masks` を避け `11767 -> 11240 ins`（`ins_d = 0.9552`、`ins/HB = 0.7735`）まで戻したが、同一入力を短縮経路のまま処理できる `N1a`（`10389 ins`、`ins_d = 0.8829`）に明確に劣り、`ALL cyc_d = 1.0091` となったため `N1a` で置き換えて撤回した。

**`N2` 系（`N2`〜`N2v5`: `bt > 0` かつ `list.len() > 64` の `ChainRuleSet` 向け `#[inline(never)]` 補助関数）** は、`NotoNastaliqUrdu-Regular` の `GSUB` に存在する `rc > 64` かつ `bt > 0` の 10 集合（最大 1,305 ルール、合計 5 種類の変異実験）を対象に、`apply_by_rules`（[apply.rs](../../crates/sofel-shape/src/layout/apply.rs)）から `#[inline(never)]` の `try_packed_chain_bt` へ分岐する最適化を検証した。
事前展開した `BtRule` ヘッダ配列（[rules.rs](../../crates/sofel-shape/src/layout/rules.rs)）と `prev2` / `next2` ビットマスク（`N2`）、`masks_and.count_ones() >= 2` 併用（`N2v2`）、`long_packed_kind` 統一（`N2v3`）、`#[inline(always)] resolve_packed_subtable`（`N2v4`）、および閾値 `len > 256` 限定（`N2v5`）の全 5 案で、`Gulzar-Regular` の一部は命令数を減らしたものの主目標の `NotoNastaliqUrdu-Regular | shaping fa-words.txt` がすべて `ins_d = 1.0017..1.0062` と退行した。
プロファイル（`sample`）でも主たるボトルネックは `apply_packed_chain_units` 内の線形デコードではなく `apply_by_rules` 本体側にあり、`BtRule` と 2 ワードマスクの事前構築および余分な分岐コストが回収できないことを確認して全案を撤回した。

**`N3`（`ZWJ` / `ZWNJ` の短縮経路維持）** は、`U+200C` と `U+200D` 以外の既定無視文字を区別する `HAS_OTHER_DEFAULT_IGNORABLES` ビットを `Buffer` に追加し、フォントが `0x200C` / `0x200D` を `cmap` で写像する前提の下で短縮経路への進入を許可した。
しかし `devanagari.ttf`、`Amiri-Regular.ttf`、および `NotoNastaliqUrdu-Regular.ttf` がいずれも `0x200C` / `0x200D` を `cmap` に持つ状況で短縮経路への進入を許したところ、`extra/devanagari` が `ins_d = 1.0422`（`16118 -> 16798`、`cyc_d = 1.0250`）、`Amiri-Regular | shaping fa-thelittleprince.txt` が `ins_d = 1.0180`（`202.2M -> 205.8M`）、`NotoNastaliqUrdu-Regular | shaping fa-thelittleprince.txt` が `ins_d = 1.0051` へ悪化し、`ALL ins_d = 1.0015`、`WARM ins_d = 1.0034` の純増となったため撤回した。

### 全試行のペア測定サマリ（対基準版および対累積勝者）

`N1b` と `N1a`（`n1a-final`）は [ADR 0485](0485-one-subtable-sanitize-cold-mask-pair-and-continuations-short-path.md)（`ce3a7c20`）を基準とし、`N2` 系および `N3` は累積勝者である `N1a` を基準として測定した。

| 試行 | 採否 | 計測条件 / ロードアベレージ | `ALL cyc_d` | `ALL ins_d` | `WARM cyc_d` | `WARM ins_d` | `COLD cyc_d` | `COLD ins_d` | 主な個別変動（`ins_d` / `cyc_d`） |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `N1b`（`Shaper::Hebrew` 除外） | 撤回 | `250ms` / `31.25 -> 121.74` | `1.0091` | `0.9994` | `1.0157` | `0.9983` | `1.0023` | `1.0006` | `extra/hebrew` `0.9552` / `0.9690` |
| `N1a`（遅延 2 マーク交換、最終） | 採用 | `250ms` / `19.82 -> 46.01` | `0.9991` | `0.9970` | `0.9948` | `0.9943` | `1.0037` | `0.9998` | `extra/hebrew` `0.8829` / `0.8977`（`ins/HB 0.7149`） |
| `N2`（`BtRule` + `prev2/next2`） | 撤回 | `250ms` / `96.20 -> 129.91` | `0.9944` | `0.9976` | `0.9917` | `0.9952` | `0.9972` | `1.0001` | `Urdu words` `1.0042` / `0.9941`、`Gulzar tlp` `0.9161` / `1.0198` |
| `N2v2`（`count_ones >= 2` 併用） | 撤回 | `250ms` / `53.21 -> 20.41` | `1.0011` | `0.9978` | `0.9982` | `0.9952` | `1.0042` | `1.0006` | `Urdu words` `1.0038` / `1.0464`、`Urdu tlp` `1.0036` / `1.0352` |
| `N2v3`（`long_packed_kind` 統一） | 撤回 | `250ms` / `30.27 -> 82.35` | `0.9963` | `0.9974` | `0.9972` | `0.9952` | `0.9952` | `0.9998` | `Urdu words` `1.0062` / `1.0592`、`Urdu tlp` `1.0043` / `1.0392` |
| `N2v4`（`#[inline(always)]` 解決） | 撤回 | `250ms` / `86.13 -> 132.84` | `0.9916` | `0.9997` | `0.9823` | `0.9987` | `1.0014` | `1.0008` | `Urdu words` `1.0017` / `0.9725`、`Urdu tlp` `0.9975` / `0.9681` |
| `N2v5`（`len > 256` 閾値限定） | 撤回 | `250ms` / `40.92 -> 19.50` | `0.9937` | `0.9994` | `0.9885` | `0.9988` | `0.9992` | `1.0000` | `Urdu words` `1.0021` / `0.9606`、`Urdu tlp` `0.9998` / `0.9854` |
| `N3`（`ZWJ` / `ZWNJ` 短縮進入） | 撤回 | `250ms` / `29.65 -> 23.00` | `1.0072` | `1.0015` | `1.0169` | `1.0034` | `0.9971` | `0.9995` | `extra/devanagari` `1.0422` / `1.0250`、`Amiri tlp` `1.0180` / `1.0222` |

## 実装すること

採用した `N1a` と `N4` について、本番コードは [shape.rs](../../crates/sofel-shape/src/shape.rs#L1193-L1614) のみを変更し、結合テスト 3 ファイルを追加する。

- [substitute_pre_short_cached](../../crates/sofel-shape/src/shape.rs#L1193-L1233) に `has_cont && short_circuit && plan.shaper == Shaper::Hebrew` 分岐を追加し、`HEBREW_SWAP = true` として [substitute_pre_short_cached_inner](../../crates/sofel-shape/src/shape.rs#L1296-L1614) を呼び出す。
- [allow_short_char](../../crates/sofel-shape/src/shape.rs#L1237-L1282) で `HEBREW_SWAP` 有効時の `mcc_run_len == 1 && cur_mcc < *prev_mcc` を 2 マーク降順（`pending_swap = true`）として受理し、後続の `cur_mcc == 0` 通過後または末端到達時に [apply_hebrew_two_mark_swap](../../crates/sofel-shape/src/shape.rs#L1286-L1293)（`#[cold] #[inline(never)]`）で 2 マークを交換し `merge_clusters` する。
- [adr0486_sanitizer_matrix.rs](../../crates/sofel-read/tests/adr0486_sanitizer_matrix.rs)、[adr0486_hebrew_short_swap.rs](../../crates/sofel-shape/tests/adr0486_hebrew_short_swap.rs)、および [adr0486_zero_alloc.rs](../../crates/sofel-shape/tests/adr0486_zero_alloc.rs) を追加する。

## 実装しないこと

- `N1b`（`HAS_CONT == true` からの `Shaper::Hebrew` 除外）は実装しない。
- `N2`〜`N2v5`（`NotoNastaliqUrdu-Regular` 等の `bt > 0` 大規模 `ChainRuleSet` 向け `try_packed_chain_bt` と `BtRule` 追加キャッシュ）は実装しない。
- `N3`（`HAS_OTHER_DEFAULT_IGNORABLES` と `U+200C` / `U+200D` の短縮経路許可）は実装しない。
- [ADR 0059](0059-layout-sanitizer-diagnostics.md) I1（HarfBuzz との採否一致）を損なう `sofel-read` サニタイザの変更、[ADR 0003](0003-crate-layers.md)（内部可変性禁止の未置換部分）に反する内部可変性、および本番コードへの `unsafe` は導入しない（`adr0486_zero_alloc.rs` の `GlobalAlloc` カウンタのみ `#![allow(unsafe_code)]` を用いる）。

## 不変条件

- I1: [substitute_pre_short_cached](../../crates/sofel-shape/src/shape.rs#L1193-L1233) の `HEBREW_SWAP = true` 経路は、ヘブライ語の 2 マーク降順（語中の次ベース確定およびバッファ末尾確定）、複数語混在、3 マーク連続フォールバック、2 マーク直後の異体字セレクタ（`U+FE00` 等）フォールバック、およびフラッシュ後の未定義グリフフォールバックについて、すべての `ClusterLevel` および `GPOS mark` 有無（合成表示形経路を含む）で、冷状態および温状態再利用バッファともに `ShapePlan::with_eager_lookups()` と出力（グリフ ID、クラスター、フラグ、位置）が一致しなければならない。
- I2: ヘブライ語の `HAS_CONTINUATIONS != 0` かつ 2 マーク降順を含む入力を温状態再利用バッファ上で連続シェイピングするとき、`GlobalAlloc` 上のヒープ確保は 0 回でなければならない。
- I3: [sofel_read::layout::sanitize::assess](../../crates/sofel-read/src/layout/sanitize/mod.rs) は、非拡張 `GSUB 4 / 6`、非拡張 `GPOS 1 / 2 / 4 / 8`、拡張 `GSUB 4`、および拡張 `GPOS 2 / 4 / 8` の各 1 サブテーブルについて null オフセットと正常サブテーブルを受理し、外側および内側 OOB と重複オフセットによる真の予算超過を棄却しなければならない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| ヘブライ語 2 マーク降順（語中、末尾、3 マーク、VS、未定義後続、`mark` 有無） | 全 `ClusterLevel` で `with_eager_lookups()` と冷温ともに一致 | I1 |
| 温状態再利用バッファ上のヘブライ語 2 マーク降順実行 | `CountingAlloc` の新規ヒープ確保が 0 回 | I2 |
| 非拡張 `GSUB 4 / 6`、`GPOS 1 / 2 / 4 / 8` と拡張 `GSUB 4`、`GPOS 2 / 4 / 8`（null / 正常 / OOB / 予算超過） | null と正常が `Accepted`、OOB と予算超過が `Discarded` | I3 |

## トレードオフ

- `HEBREW_SWAP` の条件判定と交換遅延は `const HEBREW_SWAP: bool` によって `Shaper::Hebrew` かつ `has_cont && short_circuit` の単相化インスタンスだけに限定されるため、他スクリプトの命令数とコード配置へ悪影響を与えない。
- 遅延交換のための分岐増はあるものの、ヘブライ語 2 マーク降順のたびに `normalize` と二重 `setup_masks` へ落ちていた固定費が消えるため、`extra/hebrew` だけでなく 43 項目全体の `WARM ins_d = 0.9943` へ寄与する。
- 一方、`NotoNastaliqUrdu-Regular` の `bt > 0` 大規模集合や `ZWJ` / `ZWNJ` 混在経路を短縮経路側で扱う案は固定費超過のため採用せず、`apply_by_rules` 本体の構造最適化を別課題として残す。

## 結果

最終採用版（`N1a`）と [ADR 0485](0485-one-subtable-sanitize-cold-mask-pair-and-continuations-short-path.md) 基準版（`ce3a7c20`）の `sofel-bench --paired`（`SOFEL_PAIRED_MS=250`、ロードアベレージ `19.82 -> 46.01`）における幾何平均は、ALL 43 項目が `cyc_d = 0.9991`（`cyc/HB 0.3404 -> 0.3399`）および `ins_d = 0.9970`（`ins/HB 0.3430 -> 0.3419`）、WARM 22 項目が `cyc_d = 0.9948`（`cyc/HB 0.4433 -> 0.4407`）および `ins_d = 0.9943`（`ins/HB 0.4510 -> 0.4484`）、COLD 21 項目が `cyc_d = 1.0037`（`cyc/HB 0.2581 -> 0.2590`）および `ins_d = 0.9998`（`ins/HB 0.2575 -> 0.2573`）である。
幾何平均は未丸めの生値から算出しており、下表の 4 桁丸め値からの再計算とは最大 `0.0001` の差が生じるほか、各行の `cyc` および `ins` は整数丸め表示のため小数値行の `cyc_d` は表示比と最大 `0.0016` 程度の差が生じ得る。
対 HB `<= 0.50` から `> 0.50` への反転項目は 0 件であり（`cyc/HB > 0.50` は `16 -> 16`、`ins/HB > 0.50` は `17 -> 17`）、`extra/hebrew | shaping role-default-und` が `ins_d = 0.8829`（`ins/HB -> 0.7149`）および `cyc_d = 0.8977`（`cyc/HB -> 0.6685`）へ改善した。

| フォント | 項目 | 0485 cyc | 0486 cyc | `cyc_d` | 0485 ins | 0486 ins | `ins_d` | 0486 cyc/HB | 0486 ins/HB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Roboto-Regular | shaping en-thelittleprince.txt | 6658614 | 6658638 | 1.0000 | 24159932 | 24159914 | 1.0000 | 0.4000 | 0.3662 |
| Roboto-Regular | first shaping en-thelittleprince.txt | 55738 | 55914 | 1.0031 | 301474 | 301554 | 1.0003 | 0.3601 | 0.3200 |
| Roboto-Regular | shaping en-words.txt | 9901128 | 9925895 | 1.0025 | 46689930 | 46689926 | 1.0000 | 0.4463 | 0.4624 |
| Roboto-Regular | first shaping en-words.txt | 20038 | 20345 | 1.0153 | 107502 | 107496 | 0.9999 | 0.1447 | 0.1232 |
| SourceSerifVariable-Roman | shaping react-dom.txt | 94487766 | 94599238 | 1.0012 | 341476784 | 341482404 | 1.0000 | 0.4371 | 0.3629 |
| SourceSerifVariable-Roman | first shaping react-dom.txt | 13333 | 13561 | 1.0171 | 69374 | 69476 | 1.0015 | 0.3178 | 0.2854 |
| NotoSansDevanagari-Regular | shaping hi-words.txt | 37474832 | 37448840 | 0.9993 | 136014324 | 135987293 | 0.9998 | 0.6010 | 0.6679 |
| NotoSansDevanagari-Regular | first shaping hi-words.txt | 33346 | 33340 | 0.9998 | 184514 | 184431 | 0.9995 | 0.2544 | 0.2971 |
| Amiri-Regular | shaping fa-thelittleprince.txt | 54249628 | 53970797 | 0.9949 | 202000523 | 202001100 | 1.0000 | 0.4033 | 0.5208 |
| Amiri-Regular | first shaping fa-thelittleprince.txt | 74330 | 75935 | 1.0216 | 400470 | 400760 | 1.0007 | 0.6536 | 0.6098 |
| NotoNastaliqUrdu-Regular | shaping fa-thelittleprince.txt | 120641424 | 120921542 | 1.0023 | 453160336 | 453008820 | 0.9997 | 0.6076 | 0.7524 |
| NotoNastaliqUrdu-Regular | first shaping fa-thelittleprince.txt | 160803 | 161433 | 1.0039 | 824245 | 824640 | 1.0005 | 0.0293 | 0.0409 |
| NotoNastaliqUrdu-Regular | shaping fa-words.txt | 145287702 | 145713020 | 1.0029 | 463523442 | 463520022 | 1.0000 | 0.6547 | 0.6927 |
| NotoNastaliqUrdu-Regular | first shaping fa-words.txt | 99272 | 99456 | 1.0019 | 528646 | 528803 | 1.0003 | 0.0181 | 0.0263 |
| Gulzar-Regular | shaping fa-thelittleprince.txt | 440284989 | 433715214 | 0.9851 | 1727310355 | 1727077677 | 0.9999 | 0.1660 | 0.1315 |
| Gulzar-Regular | first shaping fa-thelittleprince.txt | 2044455 | 2042674 | 0.9991 | 9342890 | 9316206 | 0.9971 | 0.4468 | 0.3711 |
| Gulzar-Regular | shaping fa-words.txt | 294604112 | 294470446 | 0.9995 | 788172586 | 788168113 | 1.0000 | 0.1544 | 0.0870 |
| Gulzar-Regular | first shaping fa-words.txt | 761250 | 760766 | 0.9994 | 4111132 | 4111274 | 1.0000 | 0.1892 | 0.1868 |
| NotoSansDuployan-Regular | shaping duployan.txt | 1265170652 | 1252447864 | 0.9899 | 6650431862 | 6649454094 | 0.9999 | 0.2317 | 0.2531 |
| NotoSansDuployan-Regular | first shaping duployan.txt | 9142292 | 9195540 | 1.0058 | 43065367 | 43061542 | 0.9999 | 0.4653 | 0.4505 |
| Mplus1p-Regular | shaping ja-runs.txt | 19900709 | 19762978 | 0.9931 | 101484167 | 101484192 | 1.0000 | 0.4470 | 0.5643 |
| Mplus1p-Regular | first shaping ja-runs.txt | 11580 | 11644 | 1.0056 | 64092 | 64102 | 1.0002 | 0.2853 | 0.2454 |
| Mplus1p-Regular | shaping ja-runs.txt TTB | 23768947 | 23674235 | 0.9960 | 114836295 | 114836284 | 1.0000 | 0.3996 | 0.4983 |
| Mplus1p-Regular | first shaping ja-runs.txt TTB | 10879 | 10868 | 0.9990 | 60937 | 60934 | 1.0000 | 0.4770 | 0.4443 |
| extra/arabic | shaping role-default-und | 2470 | 2512 | 1.0172 | 14974 | 14976 | 1.0001 | 0.8247 | 0.8948 |
| extra/arabic | first shaping role-default-und | 31337 | 31642 | 1.0097 | 178222 | 178483 | 1.0015 | 0.6065 | 0.6421 |
| extra/devanagari | shaping role-default-und | 3014 | 3050 | 1.0121 | 16118 | 16118 | 1.0000 | 0.8933 | 0.8324 |
| extra/devanagari | first shaping role-default-und | 74668 | 74870 | 1.0027 | 420810 | 420770 | 0.9999 | 0.0293 | 0.0286 |
| extra/khmer | shaping role-default-und | 1382 | 1400 | 1.0134 | 7480 | 7480 | 1.0000 | 0.7153 | 0.6959 |
| extra/khmer | first shaping role-default-und | 27589 | 27548 | 0.9985 | 163716 | 163825 | 1.0007 | 0.4543 | 0.4887 |
| extra/myanmar | shaping role-default-und | 2175 | 2160 | 0.9931 | 12706 | 12706 | 1.0000 | 0.6500 | 0.7017 |
| extra/myanmar | first shaping role-default-und | 58834 | 58567 | 0.9955 | 324204 | 324217 | 1.0000 | 0.4114 | 0.4039 |
| extra/balinese | shaping role-default-und | 1978 | 1986 | 1.0040 | 11094 | 11094 | 1.0000 | 0.1357 | 0.1419 |
| extra/balinese | first shaping role-default-und | 72719 | 72980 | 1.0036 | 391225 | 391259 | 1.0001 | 0.6031 | 0.5879 |
| extra/hebrew | shaping role-default-und | 1940 | 1742 | 0.8977 | 11767 | 10389 | 0.8829 | 0.6685 | 0.7149 |
| extra/hebrew | first shaping role-default-und | 14876 | 15081 | 1.0138 | 81001 | 80891 | 0.9986 | 0.5622 | 0.5562 |
| extra/source-serif | shaping role-default-und | 840 | 834 | 0.9929 | 4881 | 4881 | 1.0000 | 0.5989 | 0.6141 |
| extra/source-serif | first shaping role-default-und | 29630 | 29633 | 1.0001 | 152726 | 152542 | 0.9988 | 0.5021 | 0.4492 |
| extra/source-han | shaping role-default-und TTB | 303 | 304 | 1.0017 | 2091 | 2091 | 1.0000 | 0.3921 | 0.4850 |
| extra/source-han | first shaping role-default-und TTB | 40872 | 40652 | 0.9946 | 236133 | 235832 | 0.9987 | 0.5783 | 0.5382 |
| extra/amstelvar | shaping role-default-und | 581 | 580 | 0.9983 | 3450 | 3450 | 1.0000 | 0.6001 | 0.6326 |
| extra/amstelvar | first shaping role-default-und | 5718 | 5650 | 0.9880 | 30227 | 30159 | 0.9978 | 0.1862 | 0.1944 |
| SourceSerifVariable-Roman | shaping react-dom.txt wght=500 | 104905462 | 104242614 | 0.9937 | 372980598 | 372999916 | 1.0001 | 0.4238 | 0.3444 |

## テスト設計

- [adr0486_hebrew_short_swap.rs](../../crates/sofel-shape/tests/adr0486_hebrew_short_swap.rs#L73-L220) の `adr0486_i1_hebrew_two_mark_swap_and_fallback_parity` で、語中確定、末尾確定、複数語、3 マーク連続フォールバック、異体字セレクタ直前フォールバック、フラッシュ後未定義グリフフォールバック、および `GPOS mark` 有無について、全 `ClusterLevel` かつ冷温双方が `ShapePlan::with_eager_lookups()` と一致することを検証する（I1）。
- [adr0486_zero_alloc.rs](../../crates/sofel-shape/tests/adr0486_zero_alloc.rs#L64-L126) の `adr0486_i2_hebrew_two_mark_swap_warm_zero_alloc` で、`CountingAlloc`（`GlobalAlloc`）を用いて温状態再利用バッファ上のヘブライ語 2 マーク降順実行のヒープ確保が 0 回であることを検証する（I2）。
- [adr0486_sanitizer_matrix.rs](../../crates/sofel-read/tests/adr0486_sanitizer_matrix.rs#L158-L354) の `adr0486_i3_remaining_one_subtable_types_and_true_budget_exhaustion` で、非拡張 `GSUB 4 / 6`、非拡張 `GPOS 1 / 2 / 4 / 8`、拡張 `GSUB 4`、拡張 `GPOS 2 / 4 / 8` の null、外側 OOB、内側 OOB、正常、および重複オフセットによる真の予算超過を検証する（I3）。

## 受けいれ条件

- A1: [adr0486_hebrew_short_swap.rs](../../crates/sofel-shape/tests/adr0486_hebrew_short_swap.rs)、[adr0486_zero_alloc.rs](../../crates/sofel-shape/tests/adr0486_zero_alloc.rs)、および [adr0486_sanitizer_matrix.rs](../../crates/sofel-read/tests/adr0486_sanitizer_matrix.rs) の I1〜I3 テスト、`sofel-read` と `sofel-shape` の既存全単体テストと結合テスト、`shape_random_agrees_with_harfbuzz`、および `sofel-bench --once --filter "shaping" --testdata target/testdata` の 43/43 項目が HarfBuzz と一致すること。
- A2: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-read -p sofel-shape --all-targets -- -D warnings`、`scripts/check-deps.sh`、`scripts/check-test-names.sh`、`scripts/ci/count-test-skips.sh`（`0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`（`2428` 関数維持）、および `adr-guard` 検査（`check-status`、`check-numbers`、`links`、`check-range`）が終了コード `0` で通ること。

## 参考文献

- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0059: シェーピングで破損したレイアウト表を扱う規則を HarfBuzz に合わせ、検証時に結果を報告する](0059-layout-sanitizer-diagnostics.md)
- [ADR 0483: 前方深達 `ChainRuleTrie` 分岐、単一/複数置換直適用、`present` 再利用、および温境界軽量化](0483-bt0-fore-trie-simple-recurse-present-reuse-and-boundary-trim.md)
- [ADR 0485: 1 サブテーブル検証簡略化、冷状態キャッシュ統合、および継続あり短縮経路](0485-one-subtable-sanitize-cold-mask-pair-and-continuations-short-path.md)
