# ADR 0484: マーク不在時 `GPOS` のマーク専用 `lookup_props` 除去と候補選別

Status: accepted-pending

## 文脈

[ADR 0483](0483-bt0-fore-trie-simple-recurse-present-reuse-and-boundary-trim.md) の適用後（`b539a603`）における `sofel-bench --filter "shaping"`（`SOFEL_PAIRED_MS=250`）全 43 項目の対 HarfBuzz（以下 HB）幾何平均は `cyc/HB = 0.3432`、`ins/HB = 0.3465` である一方、`extra/source-serif`（`ins/HB = 0.6653`）のマーク不在時 `IGNORE_MARKS` 付き `PairPos`、`GPOS::SINGLE` 再帰、複数レコード文脈、冷状態 `Coverage` 事前棄却、および短文字列多ワード `load_column` に改善余地が残っていた。
本 ADR では 4 つの候補群（L1〜L4）を `SOFEL_PAIRED_MS=250` のペア測定で 1 つずつ評価し、改善と無害性が確認できた施策のみを採用して他案を撤回する（なお [ADR 0482](0482-rule-classes-forward-cache-and-warm-boundary-elision.md) の後に検討候補として残っていた `P5` の `sofel-read` サニタイザ省略案は、[ADR 0059](0059-layout-sanitizer-diagnostics.md) I1 に反するため検証対象から除外した）。

## 決定

ペア測定の結果、全 43 項目幾何平均（ALL）および WARM 群で命令数とサイクル数を改善し既存テストと無矛盾であった **`L1f`（[apply_present_inner](../../crates/sofel-shape/src/layout/apply.rs#L12304-L12407) における `HAS_MARKS == 0` 時 `GPOS` マーク専用 `lookup_props` マスク）** のみを採用する。
一方、`GPOS::SINGLE` 再帰拡張（`L1` / `L1a` / `L1d`）、`set_lookup_props` / `apply_known_pairs` 直接変更（`L1b` / `L1e`）、`apply_lookup_from_slice` の `GPOS` 複数レコード分岐（`L2`）、`Coverage::min_max` と `apply_raw_lookup_at` 事前 `Coverage` 検査（`L3` / `L3b`）、および短バッファ `load_column(GPOS, w > 0)` 省略（`L4`）は、命令数またはサイクル数の悪化や利得ゼロによりすべて撤回した。
なお、本番コードは `#![no_std]`（`extern crate alloc`）、`#![forbid(unsafe_code)]`、[ADR 0003](0003-crate-layers.md)（部分置き換え済みだが `Font` / `ShapePlan` に内部可変性を持たせない節は有効）、および [ADR 0059](0059-layout-sanitizer-diagnostics.md) I1（`sofel-read` サニタイザ非変更）を厳守する。

### 採用した施策（`L1f`）

[apply_present_inner](../../crates/sofel-shape/src/layout/apply.rs#L12304-L12407) は、ループ直前で `let gpos_no_marks = TABLE == GPOS && (buffer.scratch_flags & scratch::HAS_MARKS == 0);` を計算し、`gpos_no_marks` が真のときだけ `entry.props` を `IGNORE_BASE_GLYPHS | IGNORE_LIGATURES | RIGHT_TO_LEFT`（`0x0007`）とビット論理積して `apply_string`（[apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L12083)）経由で `c.set_lookup_props(props)` へ渡す（`0x0007` との論理積は予約ビット `0x00E0` および上位 16 ビットの `markFilteringSet` 番号も同時に落とす）。
このマスクが健全である理由は 2 つある。
第一に、[check_glyph_property_soa](../../crates/sofel-shape/src/layout/apply.rs#L283-L309) および [kept_soa](../../crates/sofel-shape/src/layout/apply.rs#L359-L387) は、非マークグリフ（`BASE_GLYPH`、`LIGATURE`、未定義）を `IGNORE_BASE_GLYPHS | IGNORE_LIGATURES` だけで判定し、`IGNORE_MARKS`、`USE_MARK_FILTERING_SET`、および `MARK_ATTACHMENT_TYPE_MASK` はすべて `glyph_props & gprops::MARK != 0` の内側でのみ参照するため、`HAS_MARKS == 0` のバッファでは一切のフィルタリングに影響しない（`RIGHT_TO_LEFT` は `Cursive` のため保持する）。
第二に、`GPOS` はグリフ置換および分割を行わず [set_glyph_class](../../crates/sofel-shape/src/layout/apply.rs#L990-L1094) を呼ばないため、シェーピング中に `HAS_MARKS` が 0 から 1 へ変化することはない（一方 `GSUB` はルックアップ適用中にマークグリフを生成し得るため `TABLE == GPOS` に限定している）。
また、`apply_present_inner` 上でマスクを適用することで、`shape()` と `apply_present_inner` を経由しない単体テスト（`adr0465_i1_next_pair_pos_ignore_marks_and_apply_pairs_props`）の `Buffer` 前提を壊さずに、`apply_known_pairs`、`apply_pairs`、`apply_by_rules`、および `advance_to_next_match` の `props == 0` 高速経路をすべて有効化でき、`extra/source-serif | shaping role-default-und` で `ins_d = 0.9232`（`-7.68%`）、`cyc_d = 0.9302`（`-6.98%`）を達成した。

### 試行および撤回した施策（`L1`〜`L4`）とスキップした項目（`P5`）

**`L1` 系（`L1` / `L1a` / `L1b` / `L1c` / `L1d` / `L1e`）** のうち、`GPOS::SINGLE` を `try_recurse_gpos_simple` で直適用する拡張（`L1`、`L1a`、`L1d`）は、`NotoSansDuployan-Regular | shaping duployan.txt` を `ins_d = 0.9930..0.9938` へ改善した一方、`recurse()` 周辺のコード膨張により `Amiri-Regular`、`NotoNastaliqUrdu-Regular`、`extra/arabic`、`extra/khmer` の命令数と `WARM cyc_d`（`1.0371..1.0561`）を悪化させたため撤回した。
`set_lookup_props` 内でのマーク専用 `props` 除去（`L1b`）は `recurse_func` と `apply_string` 双方へインライン展開されて `NotoNastaliqUrdu` を `ins_d = 1.0448` へ悪化させたため撤回した。
`apply_known_pairs` / `apply_pairs` のみでマーク専用 `props` を許容した `L1e` は `extra/source-serif`（`ins_d = 0.9236`）を改善したが、手組み `Buffer` で `HAS_MARKS` を立てずに `apply_pairs` を直接呼ぶ既存単体テスト `adr0465_i1_next_pair_pos_ignore_marks_and_apply_pairs_props` と衝突するため、既存の全テストを無変更で通す `L1f` へ置き換えた。

**`L2`（`apply_lookup_from_slice` の `GPOS` `record_count > 1` 高速経路）** は、`c.table == GPOS && !c.buffer.have_output` のときに `delta0` と `move_to(pos)` と `spill` シフトを省く専用ループを追加した。
しかし `lookup_record_at` 分岐増により `ALL cyc_d = 1.0127`、`ALL ins_d = 1.0022`（`WARM ins_d = 1.0007`、`COLD ins_d = 1.0038`、`SourceSerifVariable-Roman first +3.22%`）と悪化したため撤回した。

**`L3` / `L3b`（`Coverage::min_max` と `apply_raw_lookup_at` 事前検査）** は、`Coverage::min_max()` を追加して `ColdGlyphs::Single`、`ColdBufferUnique::hit_mask` fmt 3/4、および `apply_raw_lookup_at` で境界外を早期棄却する `L3` を測定した。
しかし小規模 `Coverage` での二重読み出しにより `Gulzar-Regular | first shaping fa-words.txt` が `ins_d = 1.0216` へ悪化し（`ALL ins_d = 1.0008`、`COLD ins_d = 1.0017`）、`ColdGlyphs::Single` と `min_max` を外して `apply_raw_lookup_at` の `primary_coverage` と `hit_mask` fmt 3/4 のみを残した `L3b` でも `COLD ins_d = 1.0000`（`ALL ins_d = 0.9998`）と冷状態の純減が得られなかったため撤回した。

**`L4`（短バッファ `load_column(GPOS, w > 0)` 省略）** は、`apply_present_inner` で `TABLE == GPOS && words > 1 && c.buffer.len <= 16` の列読み込みを省略した。
`extra/myanmar` が `ins_d = 0.9953` へ改善した一方、1 単語ずつ（`len <= 16`）整形し 64 本超の `GPOS` ルックアップを持つ `Gulzar-Regular | shaping fa-words.txt` が `advance_to_next_match` でのビット再取得増により `ins_d = 1.0214` へ悪化し（`ALL ins_d = 1.0001`、`WARM ins_d = 1.0006`）、撤回した。

**`P5`（`sofel-read` テーブル検証とサニタイザ省略）** は、[ADR 0059](0059-layout-sanitizer-diagnostics.md) I1（シェーピング時のサニタイズ採否と HarfBuzz の対応する段階との一致）に反するため実施しなかった。

### 全試行のペア測定サマリ（対 [ADR 0483](0483-bt0-fore-trie-simple-recurse-present-reuse-and-boundary-trim.md)）

| 試行 | 採否 | 計測条件 / ロードアベレージ | `ALL cyc_d` | `ALL ins_d` | `WARM cyc_d` | `WARM ins_d` | `COLD cyc_d` | `COLD ins_d` | 主な個別変動（`ins_d` / `cyc_d`） |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `L1` (`GPOS::SINGLE` + `set_lookup_props`) | 撤回 | `250ms` / `48.61 -> 31.81` | `1.0206` | `0.9990` | `1.0399` | `0.9979` | `1.0008` | `1.0003` | `extra/source-serif` `0.9251` / `0.9792`、`extra/arabic` `1.0072` / `1.0338` |
| `L1a` (`GPOS::SINGLE` 単独) | 撤回 | `250ms` / `16.13 -> 18.88` | `1.0304` | `1.0010` | `1.0561` | `1.0012` | `1.0041` | `1.0008` | `Duployan` `0.9935` / `1.0477`、`Amiri` `1.0054` / `1.1642` |
| `L1b` (`set_lookup_props` 単独) | 撤回 | `250ms` / `32.37 -> 31.28` | `0.9993` | `1.0016` | `0.9997` | `1.0027` | `0.9990` | `1.0005` | `extra/source-serif` `0.9234` / `0.9293`、`Urdu prince` `1.0448` / `1.0936` |
| `L1c` (`GPOS::SINGLE` + `apply_present_inner`) | 撤回 | `250ms` / `55.93 -> 73.61` | `1.0053` | `1.0025` | `1.0008` | `1.0020` | `1.0100` | `1.0031` | `extra/source-serif` `0.9228` / `0.9290`、`Urdu words` `1.0410` / `1.1613` |
| `L1d` (`GPOS::SINGLE inline(never)` + `known_pairs`) | 撤回 | `250ms` / `44.46 -> 38.19` | `1.0178` | `0.9988` | `1.0371` | `0.9972` | `0.9979` | `1.0005` | `extra/source-serif` `0.9249` / `0.9855`、`Amiri` `1.0056` / `1.2339` |
| `L1e` (`apply_known_pairs` / `apply_pairs` のみ) | 置換 | `400ms` / `32.66 -> 29.97` | `0.9926` | `0.9985` | `0.9876` | `0.9967` | `0.9978` | `1.0003` | `extra/source-serif` `0.9236` / `0.9280`（`adr0465_i1` 衝突のため `L1f` へ） |
| `L1f` (`apply_present_inner` `gpos_no_marks`) | 採用 | `250ms` / `45.45 -> 33.85` | `0.9823` | `0.9987` | `0.9800` | `0.9969` | `0.9848` | `1.0006` | `extra/source-serif` `0.9232` / `0.9302` |
| `L2` (`apply_lookup_from_slice` `GPOS` 複数) | 撤回 | `250ms` / `38.64 -> 47.23` | `1.0127` | `1.0022` | `1.0230` | `1.0007` | `1.0020` | `1.0038` | `SourceSerif first` `1.0322` / `1.0111`、`Roboto first words` `1.0138` / `0.9980` |
| `L3` (`Coverage::min_max` + `raw` + `ColdGlyphs`) | 撤回 | `250ms` / `42.14 -> 49.00` | `0.9930` | `1.0008` | `0.9839` | `1.0000` | `1.0026` | `1.0017` | `Gulzar first words` `1.0216` / `1.0551`、`Mplus1p first` `0.9922` / `0.9839` |
| `L3b` (`raw primary_cov` + `hit_mask` fmt 3/4) | 撤回 | `250ms` / `54.82 -> 32.16` | `0.9842` | `0.9998` | `0.9782` | `0.9996` | `0.9906` | `1.0000` | `Mplus1p first` `0.9941` / `0.9771`、`extra/balinese first` `1.0043` / `0.9816` |
| `L4` (`len <= 16` `load_column(GPOS, w>0)` 省略) | 撤回 | `250ms` / `44.68 -> 39.96` | `0.9975` | `1.0001` | `0.9941` | `1.0006` | `1.0011` | `0.9996` | `extra/myanmar` `0.9953` / `0.9957`、`Gulzar words` `1.0214` / `1.0722` |

## 実装すること

採用した `L1f` について、本番コードは [apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L12304-L12407) の `apply_present_inner` のみを変更し、結合テスト 2 ファイルを追加する。

- `apply_present_inner` 冒頭（[apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L12305)）で `let gpos_no_marks = TABLE == GPOS && (buffer.scratch_flags & scratch::HAS_MARKS == 0);` を算出する。
- ループ内の `c.set_lookup_props(props)` へ渡す前に、`if gpos_no_marks` のとき `entry.props & (u32::from(lookup_flag::IGNORE_BASE_GLYPHS) | u32::from(lookup_flag::IGNORE_LIGATURES) | u32::from(lookup_flag::RIGHT_TO_LEFT))` でマーク専用フラグ（`IGNORE_MARKS`、`USE_MARK_FILTERING_SET`、および `MARK_ATTACHMENT_TYPE_MASK`）を落とす。
- [adr0484_known_pairs_mark_props.rs](../../crates/sofel-shape/tests/adr0484_known_pairs_mark_props.rs) および [adr0484_zero_alloc.rs](../../crates/sofel-shape/tests/adr0484_zero_alloc.rs) を追加する。

## 実装しないこと

- サイクルまたは命令数を悪化させた `L1` / `L1a` / `L1b` / `L1c` / `L1d`（`GPOS::SINGLE` 再帰拡張と `set_lookup_props` 直接分岐）、および `adr0465_i1` と衝突する `L1e` は実装しない。
- `L2`（`apply_lookup_from_slice` の `GPOS` 複数レコード経路）、`L3` / `L3b`（`Coverage::min_max` と `apply_raw_lookup_at` 事前 `Coverage` 検査）、および `L4`（短バッファ `load_column(GPOS, w > 0)` 省略）は実装しない。
- [ADR 0059](0059-layout-sanitizer-diagnostics.md) I1 に反する `sofel-read` サニタイザ省略（`P5`）、[ADR 0003](0003-crate-layers.md) に反する内部可変性、および本番コードへの `unsafe` は導入しない（`adr0484_zero_alloc.rs` の `GlobalAlloc` カウンタのみ `#![allow(unsafe_code)]` を用いる）。

## 不変条件

- I1: [apply_present_inner](../../crates/sofel-shape/src/layout/apply.rs#L12304-L12407) の `gpos_no_marks` マスク（`IGNORE_BASE_GLYPHS | IGNORE_LIGATURES | RIGHT_TO_LEFT` 保持）は、`IGNORE_MARKS`（`0x0008`）、`MARK_ATTACHMENT_TYPE`（`0x0100`）、`USE_MARK_FILTERING_SET`（`0x0010`）、`IGNORE_BASE_GLYPHS`（`0x0002`）、および `IGNORE_LIGATURES`（`0x0004`）を含む `PairPos` に対し、マーク不在（`HAS_MARKS == 0`）、マーク混在（`HAS_MARKS != 0`）、および温状態再利用バッファ上でのマークあり／なし交互切替のすべてで、冷状態および温状態再利用バッファともに `ShapePlan::with_eager_lookups()` と出力（グリフ ID、クラスター、フラグ、位置）が一致しなければならない。
- I2: マーク専用 `lookup_props`（`IGNORE_MARKS` および `MARK_ATTACHMENT_TYPE`）付き `PairPos` を持つフォントでマーク不在入力を温状態再利用バッファ上で連続シェイピングするとき、`GlobalAlloc` 上のヒープ確保は 0 回でなければならない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `HAS_MARKS == 0` かつ `IGNORE_MARKS` / `MARK_ATTACHMENT_TYPE` / `USE_MARK_FILTERING_SET` 付き `PairPos` | `with_eager_lookups()` と一致しカーニングが適用される | I1 |
| `HAS_MARKS == 0` かつ `IGNORE_BASE_GLYPHS` / `IGNORE_LIGATURES` 併用 `PairPos` | 非マークスキップが維持され `with_eager_lookups()` と一致 | I1 |
| 同一温再利用バッファでのマークなし → マークあり → マークなし切替 | `HAS_MARKS` に応じてマークスキップと高速経路が切り替わり一致 | I1 |
| 温再利用バッファ上の `PairPos`（`IGNORE_MARKS` / `MARK_ATTACHMENT_TYPE`） | `CountingAlloc` の新規ヒープ確保が 0 回 | I2 |

## トレードオフ

- `apply_present_inner` は `TABLE == GSUB` と `TABLE == GPOS` で単相化されるため、`gpos_no_marks` の判定は `GSUB` 側では定数畳み込みで消滅し、`GPOS` 側でもループ外の 1 ビット検査とループ内の 1 回のビット積に留まる。
- `extra/source-serif` 以外の `PairPos` 中心フォントでは既に `props == 0` が主流であるため全体幾何平均の削減幅は控えめだが、コード増加と命令数退行ともにほぼゼロで `extra/source-serif` の温状態 `-7.68%` を獲得できた。

## 結果

最終採用版（`L1f`）と [ADR 0483](0483-bt0-fore-trie-simple-recurse-present-reuse-and-boundary-trim.md) 基準版（`b539a603`）の `sofel-bench --paired`（`SOFEL_PAIRED_MS=250`、ロードアベレージ `45.45 -> 33.85`）における幾何平均（未丸めの生値から算出。下表の 4 桁丸め値からの再計算とは最大 `0.0001` の差が生じる）は、ALL 43 項目が `cyc_d = 0.9823`（`cyc/HB 0.3432 -> 0.3442`）および `ins_d = 0.9987`（`ins/HB 0.3465 -> 0.3460`）、WARM 22 項目が `cyc_d = 0.9800`（`cyc/HB 0.4547 -> 0.4512`）および `ins_d = 0.9969`（`ins/HB 0.4572 -> 0.4557`）、COLD 21 項目が `cyc_d = 0.9848`（`cyc/HB 0.2556 -> 0.2591`）および `ins_d = 1.0006`（`ins/HB 0.2592 -> 0.2593`）である。
対 HB `<= 0.50` から `> 0.50` への反転項目は 0 件であり（`cyc/HB > 0.50` は `16 -> 16`、`ins/HB > 0.50` は `17 -> 17`）、`extra/source-serif | shaping role-default-und` が `ins_d = 0.9232`（`ins/HB 0.6653 -> 0.6141`）、`cyc_d = 0.9302`（`cyc/HB 0.6642 -> 0.6036`）へ改善した。

| フォント | 項目 | 0483 cyc | 0484 cyc | `cyc_d` | 0483 ins | 0484 ins | `ins_d` | 0483 cyc/HB | 0484 cyc/HB | 0483 ins/HB | 0484 ins/HB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Roboto-Regular | shaping en-thelittleprince.txt | 6819730 | 6678496 | 0.9793 | 24109244 | 24118942 | 1.0004 | 0.4017 | 0.4010 | 0.3655 | 0.3656 |
| Roboto-Regular | first shaping en-thelittleprince.txt | 62051 | 60575 | 0.9762 | 323802 | 324756 | 1.0029 | 0.3860 | 0.3777 | 0.3439 | 0.3447 |
| Roboto-Regular | shaping en-words.txt | 10327558 | 9966976 | 0.9651 | 46616375 | 46689934 | 1.0016 | 0.4631 | 0.4491 | 0.4616 | 0.4624 |
| Roboto-Regular | first shaping en-words.txt | 20850 | 20610 | 0.9885 | 107593 | 107918 | 1.0030 | 0.1439 | 0.1430 | 0.1232 | 0.1236 |
| SourceSerifVariable-Roman | shaping react-dom.txt | 98150765 | 99171602 | 1.0104 | 341583628 | 341965762 | 1.0011 | 0.4252 | 0.4383 | 0.3624 | 0.3626 |
| SourceSerifVariable-Roman | first shaping react-dom.txt | 13864 | 13711 | 0.9890 | 70145 | 70282 | 1.0020 | 0.3168 | 0.3174 | 0.2887 | 0.2888 |
| NotoSansDevanagari-Regular | shaping hi-words.txt | 40588857 | 40066523 | 0.9871 | 144404270 | 144638635 | 1.0016 | 0.6150 | 0.6015 | 0.7084 | 0.7080 |
| NotoSansDevanagari-Regular | first shaping hi-words.txt | 34972 | 33551 | 0.9594 | 186078 | 186066 | 0.9999 | 0.2549 | 0.2548 | 0.2978 | 0.2986 |
| Amiri-Regular | shaping fa-thelittleprince.txt | 57999256 | 60951113 | 1.0509 | 203054450 | 203156833 | 1.0005 | 0.4096 | 0.4203 | 0.5230 | 0.5208 |
| Amiri-Regular | first shaping fa-thelittleprince.txt | 77595 | 75589 | 0.9741 | 407741 | 407646 | 0.9998 | 0.6539 | 0.6466 | 0.6181 | 0.6181 |
| NotoNastaliqUrdu-Regular | shaping fa-thelittleprince.txt | 151803231 | 126790386 | 0.8352 | 455200449 | 455194730 | 1.0000 | 0.7078 | 0.6273 | 0.7544 | 0.7552 |
| NotoNastaliqUrdu-Regular | first shaping fa-thelittleprince.txt | 165703 | 162046 | 0.9779 | 826617 | 826256 | 0.9996 | 0.0289 | 0.0287 | 0.0410 | 0.0410 |
| NotoNastaliqUrdu-Regular | shaping fa-words.txt | 162836744 | 150179237 | 0.9223 | 464168127 | 464306739 | 1.0003 | 0.6704 | 0.6743 | 0.6915 | 0.6938 |
| NotoNastaliqUrdu-Regular | first shaping fa-words.txt | 104432 | 100414 | 0.9615 | 528344 | 528035 | 0.9994 | 0.0183 | 0.0182 | 0.0263 | 0.0263 |
| Gulzar-Regular | shaping fa-thelittleprince.txt | 463856110 | 461190528 | 0.9943 | 1731941371 | 1729174020 | 0.9984 | 0.1692 | 0.1751 | 0.1318 | 0.1315 |
| Gulzar-Regular | first shaping fa-thelittleprince.txt | 2167995 | 2042814 | 0.9423 | 9313049 | 9325088 | 1.0013 | 0.4492 | 0.4456 | 0.3710 | 0.3715 |
| Gulzar-Regular | shaping fa-words.txt | 305385449 | 291231425 | 0.9537 | 787872522 | 789771845 | 1.0024 | 0.1510 | 0.1495 | 0.0869 | 0.0871 |
| Gulzar-Regular | first shaping fa-words.txt | 787162 | 759552 | 0.9649 | 4112493 | 4112412 | 1.0000 | 0.1890 | 0.1881 | 0.1868 | 0.1868 |
| NotoSansDuployan-Regular | shaping duployan.txt | 1327912747 | 1267759115 | 0.9547 | 6660691280 | 6653073590 | 0.9989 | 0.2422 | 0.2299 | 0.2534 | 0.2531 |
| NotoSansDuployan-Regular | first shaping duployan.txt | 9205114 | 9121106 | 0.9909 | 43051979 | 43038272 | 0.9997 | 0.4662 | 0.4621 | 0.4505 | 0.4503 |
| Mplus1p-Regular | shaping ja-runs.txt | 19903134 | 19755746 | 0.9926 | 101643568 | 101643528 | 1.0000 | 0.4494 | 0.4577 | 0.5652 | 0.5652 |
| Mplus1p-Regular | first shaping ja-runs.txt | 11647 | 11716 | 1.0059 | 64118 | 64270 | 1.0024 | 0.2821 | 0.2808 | 0.2445 | 0.2448 |
| Mplus1p-Regular | shaping ja-runs.txt TTB | 23918813 | 23302744 | 0.9742 | 114990304 | 114995596 | 1.0000 | 0.4065 | 0.4115 | 0.4989 | 0.4990 |
| Mplus1p-Regular | first shaping ja-runs.txt TTB | 10991 | 10913 | 0.9929 | 60977 | 61045 | 1.0011 | 0.4786 | 0.4734 | 0.4439 | 0.4427 |
| extra/arabic | shaping role-default-und | 2503 | 2544 | 1.0164 | 15325 | 15347 | 1.0014 | 0.8318 | 0.8429 | 0.9157 | 0.9170 |
| extra/arabic | first shaping role-default-und | 31913 | 31370 | 0.9830 | 180309 | 179849 | 0.9974 | 0.6031 | 0.6002 | 0.6434 | 0.6442 |
| extra/devanagari | shaping role-default-und | 3002 | 2993 | 0.9970 | 16164 | 16170 | 1.0004 | 0.8624 | 0.8728 | 0.8348 | 0.8351 |
| extra/devanagari | first shaping role-default-und | 76003 | 75530 | 0.9938 | 424889 | 424715 | 0.9996 | 0.0213 | 0.0295 | 0.0289 | 0.0288 |
| extra/khmer | shaping role-default-und | 1459 | 1454 | 0.9966 | 7987 | 7986 | 0.9999 | 0.7299 | 0.7613 | 0.7430 | 0.7430 |
| extra/khmer | first shaping role-default-und | 27747 | 27717 | 0.9989 | 164433 | 164511 | 1.0005 | 0.4548 | 0.4571 | 0.4898 | 0.4900 |
| extra/myanmar | shaping role-default-und | 2312 | 2294 | 0.9922 | 13515 | 13521 | 1.0004 | 0.6958 | 0.6960 | 0.7464 | 0.7467 |
| extra/myanmar | first shaping role-default-und | 59164 | 58690 | 0.9920 | 329091 | 328694 | 0.9988 | 0.3944 | 0.4114 | 0.4092 | 0.4086 |
| extra/balinese | shaping role-default-und | 2097 | 2091 | 0.9971 | 11747 | 11757 | 1.0009 | 0.1432 | 0.1438 | 0.1502 | 0.1504 |
| extra/balinese | first shaping role-default-und | 75081 | 74127 | 0.9873 | 396807 | 397110 | 1.0008 | 0.6016 | 0.6016 | 0.5935 | 0.5942 |
| extra/hebrew | shaping role-default-und | 1850 | 1858 | 1.0043 | 11156 | 11178 | 1.0020 | 0.7224 | 0.7292 | 0.7677 | 0.7692 |
| extra/hebrew | first shaping role-default-und | 15110 | 15087 | 0.9985 | 81675 | 81739 | 1.0008 | 0.5610 | 0.5564 | 0.5625 | 0.5597 |
| extra/source-serif | shaping role-default-und | 902 | 839 | 0.9302 | 5287 | 4881 | 0.9232 | 0.6642 | 0.6036 | 0.6653 | 0.6141 |
| extra/source-serif | first shaping role-default-und | 29943 | 30209 | 1.0089 | 153946 | 153946 | 1.0000 | 0.5018 | 0.5112 | 0.4511 | 0.4519 |
| extra/source-han | shaping role-default-und TTB | 304 | 305 | 1.0033 | 2095 | 2095 | 1.0000 | 0.4193 | 0.3982 | 0.4860 | 0.4860 |
| extra/source-han | first shaping role-default-und TTB | 41441 | 41602 | 1.0039 | 237245 | 237359 | 1.0005 | 0.5852 | 0.5860 | 0.5404 | 0.5400 |
| extra/amstelvar | shaping role-default-und | 582 | 580 | 0.9966 | 3450 | 3450 | 1.0000 | 0.6094 | 0.6125 | 0.6326 | 0.6326 |
| extra/amstelvar | first shaping role-default-und | 5829 | 5788 | 0.9930 | 30297 | 30365 | 1.0022 | 0.1904 | 0.1903 | 0.1953 | 0.1958 |
| SourceSerifVariable-Roman | shaping react-dom.txt wght=500 | 104747700 | 107857094 | 1.0297 | 372833912 | 373389131 | 1.0015 | 0.4310 | 0.4328 | 0.3443 | 0.3440 |

## テスト設計

- [adr0484_known_pairs_mark_props.rs](../../crates/sofel-shape/tests/adr0484_known_pairs_mark_props.rs#L147-L231) の `adr0484_i1_known_pairs_mark_only_props_when_no_marks_and_fallbacks` で、`IGNORE_MARKS`、`MARK_ATTACHMENT_TYPE`、および `USE_MARK_FILTERING_SET` 付き `PairPos` と、`IGNORE_BASE_GLYPHS` および `IGNORE_LIGATURES` 併用 `PairPos` について、マーク不在、マーク混在、および温状態再利用バッファでの切替が `ShapePlan::with_eager_lookups()` と一致し、カーニング値も期待どおりであることを検証する（I1）。
- [adr0484_zero_alloc.rs](../../crates/sofel-shape/tests/adr0484_zero_alloc.rs#L62-L116) の `adr0484_i2_warm_reused_buffer_known_pairs_mark_props_zero_alloc` で、`CountingAlloc`（`GlobalAlloc`）を用いて温状態再利用バッファ上の `PairPos`（`IGNORE_MARKS` / `MARK_ATTACHMENT_TYPE`）がヒープ確保 0 回であることを検証する（I2）。

## 受けいれ条件

- A1: [adr0484_known_pairs_mark_props.rs](../../crates/sofel-shape/tests/adr0484_known_pairs_mark_props.rs) と [adr0484_zero_alloc.rs](../../crates/sofel-shape/tests/adr0484_zero_alloc.rs) の I1 および I2 テスト、`sofel-read` と `sofel-shape` の既存全単体テストと結合テスト、`shape_random_agrees_with_harfbuzz`、および `sofel-bench --once --filter "shaping" --testdata target/testdata` の 43/43 項目が HarfBuzz と一致すること。
- A2: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-read -p sofel-shape --all-targets -- -D warnings`、`scripts/check-deps.sh`、`scripts/check-test-names.sh`、`scripts/ci/count-test-skips.sh`（`0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`（`2428` 関数維持）、および `adr-guard` 検査（`check-status`、`check-numbers`、`links`、`check-range`）が終了コード `0` で通ること。

## 参考文献

- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0059: シェーピングで破損したレイアウト表を扱う規則を HarfBuzz に合わせ、検証時に結果を報告する](0059-layout-sanitizer-diagnostics.md)
- [ADR 0465: `apply_pairs` 内の `apply_known_pairs` 判定のループ外への移動と `next_pair_pos` の `IGNORE_MARKS` 高速経路](0465-apply-pairs-known-check-and-next-pair-ignore-marks.md)
- [ADR 0481: 拡張ルックアップの静的ディスパッチと局所レジスタ予算保持](0481-extension-static-dispatch-and-local-budget.md)
- [ADR 0482: `SequenceContext::Classes` 前方クラスキャッシュ直評価と温境界固定費の削減](0482-rule-classes-forward-cache-and-warm-boundary-elision.md)
- [ADR 0483: 前方深達 `ChainRuleTrie` 分岐、単一/複数置換直適用、`present` 再利用、および温境界軽量化](0483-bt0-fore-trie-simple-recurse-present-reuse-and-boundary-trim.md)
