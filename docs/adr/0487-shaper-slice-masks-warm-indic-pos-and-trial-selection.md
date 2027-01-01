# ADR 0487: シェーパースライスマスク設定、温 Indic 位置配列省略、および候補選別

Status: accepted-pending

## 文脈

[ADR 0486](0486-hebrew-two-mark-short-swap-and-trial-selection.md) の適用後（`6dcd18aa`）における `sofel-bench --filter "shaping"`（`SOFEL_PAIRED_MS=250`、ロードアベレージ `14.23 -> 14.73`）全 43 項目の対 HarfBuzz（以下 HB）幾何平均は、`cyc/HB = 0.3422`（WARM `0.4479`、COLD `0.2581`）および `ins/HB = 0.3419`（WARM `0.4484`、COLD `0.2574`）である。
しかし WARM 22 項目の中で `extra/{arabic,devanagari,khmer,myanmar,hebrew,source-serif}` や `NotoSansDevanagari-Regular` のような短語および複雑用字系の項目は依然として `ins/HB = 0.6141..0.8948` を占めており、公開 API を変えずにシェーパー内部とレイアウト適用入口の固定費を削る余地が残っていた。
本 ADR では 4 群の候補（`Q1`、`Q2`、`Q3`、`Q4`）を `SOFEL_PAIRED_MS=250` のペア測定で 1 つずつ検証し、命令数とサイクル数を改善した案のみを採用して退行案を撤回する。

## 決定

ペア測定の結果、**`Q2`（[arabic.rs](../../crates/sofel-shape/src/shapers/arabic.rs#L237-L395) における前後コンテキスト空時コピー回避）** と **`Q4`（[vowel_constraints.rs](../../crates/sofel-shape/src/shapers/vowel_constraints.rs#L27-L118)、[indic.rs](../../crates/sofel-shape/src/shapers/indic.rs#L486-L1081)、[khmer.rs](../../crates/sofel-shape/src/shapers/khmer.rs#L123-L139)、および [myanmar.rs](../../crates/sofel-shape/src/shapers/myanmar.rs#L85-L123) の短文字列走査、マスク設定、および温 `indic_pos` 軽量化）** の組み合わせ（`Q2+Q4`）のみを採用する。
一方、全シェーパー対象の `apply_short_warm_gpos`（`Q1`）と `Shaper::Hebrew` の `short_warm_gsub` 有効化（`Q3`）は命令数とサイクル数を悪化させたため撤回した。
なお、本番コードは `#![no_std]`（`extern crate alloc`）、`#![forbid(unsafe_code)]`、[ADR 0003](0003-crate-layers.md)（部分置換済みだが `Font` および `ShapePlan` への内部可変性禁止の節は有効）、[ADR 0059](0059-layout-sanitizer-diagnostics.md) I1（HarfBuzz との採否一致、本 ADR では `sofel-read` サニタイザ無変更）、および公開 C/Rust API 不変を厳守する。

### 採用した施策（`Q2` と `Q4`）

#### `Q2`: `arabic::joining` と `joining_with_masks` の前後コンテキストコピー回避

[joining](../../crates/sofel-shape/src/shapers/arabic.rs#L237-L302) と [joining_with_masks](../../crates/sofel-shape/src/shapers/arabic.rs#L317-L395) では、`buffer.context_len[1] == 0` の通常実行でも `buffer.context.get(1).copied().unwrap_or_default()` によって 20 バイト（`[u32; 5]`）の無条件スタックコピーを行っていた。
前後コンテキストとも先に `pre_len` / `post_len` を読み取り、`> 0` の場合だけ `buffer.context` の参照スライスを借用することで、単体実行および文脈境界なしの連続呼び出しから不要なコピーを除いた。
単独測定では `extra/arabic | shaping role-default-und` が `14976 -> 14972 ins`（`ins_d = 0.9997`、`cyc_d = 0.9912`）、`NotoNastaliqUrdu-Regular` と `Gulzar-Regular` の全 WARM 項目が `ins_d = 0.9997..0.9998` へ改善した。

#### `Q4`: 複雑用字系シェーパーの走査、マスク設定、および温 `indic_pos` 軽量化

[vowel_constraints.rs](../../crates/sofel-shape/src/shapers/vowel_constraints.rs#L27-L118) の [preprocess_vowel_constraints](../../crates/sofel-shape/src/shapers/vowel_constraints.rs#L54-L118) は、毎回の呼び出しで `VOWEL_CONSTRAINTS` を 2 度走査して `firsts` ビットマスクを構築していた点と、`buffer.len < 2` または最終文字 `len - 1` 位置の検査を省く余地があった。
`const FIRST_MASKS` で 16 スクリプト分の先頭文字 64 ビットマスクをコンパイル時定数化し、`buffer.len < 2` の即時復帰、単一の `position` 検索、`text.len().saturating_sub(1)` までの走査、および `sequences` 直接照合のインライン判定へ整理した。

[indic.rs](../../crates/sofel-shape/src/shapers/indic.rs#L486-L506)、[khmer.rs](../../crates/sofel-shape/src/shapers/khmer.rs#L123-L139)、および [myanmar.rs](../../crates/sofel-shape/src/shapers/myanmar.rs#L85-L101) の各 `setup_masks` は、`0..buffer.len` のインデックス毎アクセサ呼び出しを `codepoints[..len]` と `cold[..len]` の同時スライス反復に置き換え、境界チェックと SoA インデックス計算をまとめた。
さらに [myanmar::find_syllables](../../crates/sofel-shape/src/shapers/myanmar.rs#L105-L123) は、`c.shaper_position = c.shaper_category` へ全要素を複写する前処理ループを削除し、状態機械から直接 `c.shaper_category` を参照するように改めた。

[indic::update_consonant_positions_range](../../crates/sofel-shape/src/shapers/indic.rs#L592-L658) は、温状態バッファかつ `has_indic_pos && end.wrapping_sub(start) <= 8` の短音節において、256 バイトの `known: [Option<(u32, u8)>; 32]` スタック配列のゼロ初期化を省略して共通インライン補助 [resolve_consonant_pos](../../crates/sofel-shape/src/shapers/indic.rs#L540-L588)（`#[inline(always)]`）で直接解決する。
あわせて [initial_reordering_consonant_syllable](../../crates/sofel-shape/src/shapers/indic.rs#L1067-L1080) の結合子後退ループは `is_joiner` ではなく `category(buffer, i) == cat::ZWNJ` を直接判定し、`ZWJ` に対する無操作の逆順走査を省いた。
単独測定では `NotoSansDevanagari-Regular | shaping hi-words.txt` が `ins_d = 0.9835`（`cyc_d = 0.9722`）、`extra/devanagari` が `ins_d = 0.9773`（`16117 -> 15751 ins`）、`extra/myanmar` が `ins_d = 0.9950`、`extra/khmer` が `ins_d = 0.9984` へ改善し、WARM 全体で `ins_d = 0.9979` を記録した。

### 試行および撤回した施策（`Q1`、`Q3`）

**`Q1`（全シェーパー向け `apply_short_warm_gpos`）** は、[apply_map](../../crates/sofel-shape/src/layout/apply.rs#L14110-L14119) の `table == GPOS && len <= SHORT_WARM_LIMIT (12)` かつ非垂直かつ `lookups[GPOS].len() <= 40` で pauses なしの場合に、`collect_present` と `lc.column` を飛ばして `lc.pairs.bind` 後に全 GPOS ルックアップを線形走査する方式を検証した。
しかし [ADR 0482](0482-rule-classes-forward-cache-and-warm-boundary-elision.md) の `P3` / `P3b` と同様に、GPOS ルックアップ数が 5〜14 本のフォントでも O(len) の `collect_present` と `GlyphLookups` による即座の空打ち切りおよび直接絞り込み（および `apply_known_pairs` が利用する `lc.column` 構築）の方が圧倒的に速く、`extra/khmer` が `ins_d = 1.3805`、`extra/devanagari` が `1.2833`、`extra/source-han` が `1.2085`、`Roboto-Regular | shaping en-words.txt` が `1.1096`、`NotoSansDevanagari-Regular | shaping hi-words.txt` が `1.1101` へ悪化し、ALL `ins_d = 1.0264`、WARM `ins_d = 1.0518` となったため撤回した。

**`Q3`（`short_warm_gsub` への `Shaper::Hebrew` 追加）** は、[plan.rs](../../crates/sofel-shape/src/plan.rs#L728-L733) の除外リストから `Shaper::Hebrew` を外して `apply_short_warm_gsub` を通す案を検証した。
しかし `testdata` の `extra/hebrew` フォントは 10 本の GSUB ルックアップがいずれも入力グリフ（6 グリフ）に当たらず、`collect_present` + `apply_present` が 6 回のグリフ照会だけで `present == 0` により全 10 本をスキップしていたため、10 本を線形走査する `apply_short_warm_gsub` へ移すと `extra/hebrew` が `10389 -> 10594 ins`（`ins_d = 1.0197`、`ins/HB = 0.7149 -> 0.7290`）へ退行し撤回した。

### 全試行のペア測定サマリ（すべて対基準版 `6dcd18aa`）

全試行は [ADR 0486](0486-hebrew-two-mark-short-swap-and-trial-selection.md) の `6dcd18aa`（`sofel-bench-0486-base`）を基準として `SOFEL_PAIRED_MS=250` で測定した。

| 試行 | 採否 | 計測条件 / ロードアベレージ | `ALL cyc_d` | `ALL ins_d` | `WARM cyc_d` | `WARM ins_d` | `COLD cyc_d` | `COLD ins_d` | 主な個別変動（`ins_d` / `cyc_d`） |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `Q1`（`apply_short_warm_gpos`, `<=40`） | 撤回 | `250ms` / `13.97 -> 12.12` | `1.0320` | `1.0264` | `1.0642` | `1.0518` | `0.9993` | `1.0005` | `extra/khmer` `1.3805` / `1.3271`、`extra/devanagari` `1.2833` / `1.2725`、`hi-words` `1.1101` / `1.1342` |
| `Q2`（`arabic` コンテキストコピー省略） | 採用 | `250ms` / `12.66 -> 15.34` | `0.9971` | `1.0001` | `0.9946` | `0.9999` | `0.9997` | `1.0003` | `extra/arabic` `0.9997` / `0.9912`、`Urdu tlp` `0.9997` / `0.9612`、`Gulzar tlp` `0.9997` / `0.9997` |
| `Q3`（`Hebrew` in `short_warm_gsub`） | 撤回 | `250ms` / `18.69 -> 47.80` | `1.0012` | `1.0004` | `1.0029` | `1.0008` | `0.9993` | `1.0001` | `extra/hebrew` `1.0197` / `1.0006`（`10389 -> 10594`） |
| `Q4` 単独（用字系シェーパー群最適化） | 採用 | `250ms` / `21.90 -> 26.91` | `0.9989` | `0.9994` | `0.9986` | `0.9979` | `0.9991` | `1.0010` | `hi-words` `0.9835` / `0.9722`、`extra/devanagari` `0.9773` / `0.9743`、`extra/myanmar` `0.9950` / `0.9724` |
| `Q2+Q4`（最終、共通インライン化込み） | 採用 | `250ms` / `22.48 -> 25.67` | `0.9964` | `0.9994` | `0.9961` | `0.9980` | `0.9967` | `1.0009` | `hi-words` `0.9874` / `0.9730`、`extra/devanagari` `0.9775` / `0.9984`、`extra/myanmar` `0.9950` / `0.9720`、`extra/arabic` `0.9997` / `0.9928` |

## 実装すること

採用した `Q2` と `Q4` について、`sofel-shape` の以下 5 ファイルのみを変更し、結合テスト 2 ファイルを追加する（公開 API と `sofel-read` は変更しない）。

- [arabic.rs](../../crates/sofel-shape/src/shapers/arabic.rs#L237-L395): [joining](../../crates/sofel-shape/src/shapers/arabic.rs#L237-L302) と [joining_with_masks](../../crates/sofel-shape/src/shapers/arabic.rs#L317-L395) で `pre_len > 0` / `post_len > 0` のときだけ `buffer.context` を借用し、`[u32; 5]` コピーを省く。
- [vowel_constraints.rs](../../crates/sofel-shape/src/shapers/vowel_constraints.rs#L27-L118): `const FIRST_MASKS` と `first_mask` を追加し、[preprocess_vowel_constraints](../../crates/sofel-shape/src/shapers/vowel_constraints.rs#L54-L118) を `buffer.len < 2` 早期復帰、単一 `position` 検索、`text.len().saturating_sub(1)` 上限、および直接照合へ置き換える。
- [indic.rs](../../crates/sofel-shape/src/shapers/indic.rs#L486-L1081): [setup_masks](../../crates/sofel-shape/src/shapers/indic.rs#L486-L506) を同時スライス反復にし、[resolve_consonant_pos](../../crates/sofel-shape/src/shapers/indic.rs#L540-L588) を切り出して [update_consonant_positions_range](../../crates/sofel-shape/src/shapers/indic.rs#L592-L658) の `has_indic_pos && end.wrapping_sub(start) <= 8` 分岐で 256 バイトの `known` 初期化を省略し、[initial_reordering_consonant_syllable](../../crates/sofel-shape/src/shapers/indic.rs#L1067-L1080) を `cat::ZWNJ` 直接判定にする。
- [khmer.rs](../../crates/sofel-shape/src/shapers/khmer.rs#L123-L139) と [myanmar.rs](../../crates/sofel-shape/src/shapers/myanmar.rs#L85-L123): 各 `setup_masks` を同時スライス反復にし、[myanmar::find_syllables](../../crates/sofel-shape/src/shapers/myanmar.rs#L105-L123) の `shaper_position` 事前複写ループを削除する。
- [adr0487_shaper_fast_paths.rs](../../crates/sofel-shape/tests/adr0487_shaper_fast_paths.rs) と [adr0487_zero_alloc.rs](../../crates/sofel-shape/tests/adr0487_zero_alloc.rs) を追加する。

## 実装しないこと

- `Q1`（`apply_short_warm_gpos`）は実装しない。
- `Q3`（`short_warm_gsub` への `Shaper::Hebrew` 追加）は実装しない。
- [ADR 0059](0059-layout-sanitizer-diagnostics.md) I1 に反する `sofel-read` の変更、[ADR 0003](0003-crate-layers.md) に反する内部可変性、公開 API の変更、および本番コードへの `unsafe` 導入は行わない（`adr0487_zero_alloc.rs` の `GlobalAlloc` カウンタのみ `#![allow(unsafe_code)]` を用いる）。

## 不変条件

- I1: [arabic::joining](../../crates/sofel-shape/src/shapers/arabic.rs#L237-L302)（モンゴル語）および [arabic::joining_with_masks](../../crates/sofel-shape/src/shapers/arabic.rs#L317-L395)（アラビア語）の前後コンテキスト空（`[0, 0]`）経路と非空コンテキスト（`UnicodeBuffer::append`）経路は、冷状態および温状態再利用バッファともに `ShapePlan::with_eager_lookups()` と出力（グリフ ID、クラスター、フラグ、位置）が一致しなければならない。
- I2: [indic::setup_masks](../../crates/sofel-shape/src/shapers/indic.rs#L486-L506)、`has_indic_pos && end.wrapping_sub(start) <= 8` 分岐を含む [indic::update_consonant_positions_range](../../crates/sofel-shape/src/shapers/indic.rs#L592-L658)（8 文字以下音節、同一子音反復、および 9 文字以上音節フォールバック）、および `ZWNJ` / `ZWJ` を含む [indic::initial_reordering_consonant_syllable](../../crates/sofel-shape/src/shapers/indic.rs#L1067-L1080) は、冷状態および温状態再利用バッファともに `ShapePlan::with_eager_lookups()` と出力が一致しなければならない。
- I3: [preprocess_vowel_constraints](../../crates/sofel-shape/src/shapers/vowel_constraints.rs#L54-L118)（空・1 文字、無該当 2 文字、2 文字禁止連鎖、3 文字禁止連鎖、`DO_NOT_INSERT_DOTTED_CIRCLE` フラグ）、[khmer::setup_masks](../../crates/sofel-shape/src/shapers/khmer.rs#L123-L139)、[myanmar::setup_masks](../../crates/sofel-shape/src/shapers/myanmar.rs#L85-L101)、および [myanmar::find_syllables](../../crates/sofel-shape/src/shapers/myanmar.rs#L105-L123) は、冷状態および温状態再利用バッファともに `ShapePlan::with_eager_lookups()` と出力が一致しなければならない。
- I4: アラビア語（`Arab`）、デーヴァナーガリー（`Deva` 短音節・無該当文字）、クメール語（`Khmr`）、およびミャンマー語（`Mymr`）を温状態再利用バッファ上で連続シェイピングするとき、`GlobalAlloc` 上のヒープ確保は 0 回でなければならない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `Arab` / `Mong` の空コンテキストおよび `append` 非空コンテキスト（冷温） | `with_eager_lookups()` と一致し、文脈ありで語中形になる | I1 |
| `Deva` 短音節（`<= 8`、反復子音）・長音節（`> 8`）・`ZWNJ` / `ZWJ`（冷温 2 巡目） | `with_eager_lookups()` と一致し、`ZWNJ` のみ `half` 合字を抑止する | I2 |
| `Deva` 0/1/2/3 文字禁止母音列・`DO_NOT_INSERT_DOTTED_CIRCLE`・`Khmr`・`Mymr`（冷温） | `with_eager_lookups()` と一致し、禁止連鎖にだけ `U+25CC` が入る | I3 |
| 温状態再利用バッファ上の `Arab` / `Deva` / `Khmr` / `Mymr` シェーピング | `CountingAlloc` の新規ヒープ確保が 0 回 | I4 |

## トレードオフ

- 各 `setup_masks` と `vowel_constraints`、`myanmar::find_syllables`、および `arabic::joining*` の変更は余分な複製と反復ごとの境界検査を純粋に削るため、他スクリプトの実行経路へ悪影響を与えない。
- 一方、`indic::update_consonant_positions_range` の `has_indic_pos && end.wrapping_sub(start) <= 8` 分岐は関数コードサイズをわずかに増やし、かつ同一子音が反復する極端に狭い `max_ops` 予算下でのみ `known` キャッシュ省略に伴う `max_ops` 減算回数の差を生じ得るものの、通常の予算下では出力は完全一致し、`known` スタック配列 256 バイトの初期化を省くことで温短音節と `NotoSansDevanagari-Regular` の命令数とサイクル数を一貫して削減できた（`resolve_consonant_pos` の `#[inline(always)]` 共通化で実装重複も抑えた）。
- また `Q1` と `Q3` が示したように、対象ルックアップ数が 5〜14 本でも空振りやスパースヒットが多い実フォントでは `collect_present` の O(len) 絞り込みが線形走査より常に有利であり、今後の最適化は GSUB/GPOS 入口ではなくシェーパー本体および実ルール適用側のホットスポットに絞るべきである。

## 結果

最終採用版（`Q2+Q4`）と [ADR 0486](0486-hebrew-two-mark-short-swap-and-trial-selection.md) 基準版（`6dcd18aa`）の `sofel-bench --paired`（`SOFEL_PAIRED_MS=250`、ロードアベレージ `22.48 -> 25.67`）における幾何平均は、ALL 43 項目が `cyc_d = 0.9964`（`cyc/HB 0.3422 -> 0.3404`）および `ins_d = 0.9994`（`ins/HB 0.3419 -> 0.3416`）、WARM 22 項目が `cyc_d = 0.9961`（`cyc/HB 0.4479 -> 0.4450`）および `ins_d = 0.9980`（`ins/HB 0.4484 -> 0.4476`）、COLD 21 項目が `cyc_d = 0.9967`（`cyc/HB 0.2581 -> 0.2571`）および `ins_d = 1.0009`（`ins/HB 0.2574 -> 0.2574`）である。
対 HB `<= 0.50` から `> 0.50` への反転項目は 0 件であり（`cyc/HB > 0.50` は ALL `16 -> 15`、`ins/HB > 0.50` は `17 -> 17`）、`NotoSansDevanagari-Regular | shaping hi-words.txt` が `ins_d = 0.9874` / `cyc_d = 0.9730`、`extra/devanagari` が `ins_d = 0.9775`（`ins/HB 0.8324 -> 0.8137`）、`extra/myanmar` が `ins_d = 0.9950` / `cyc_d = 0.9720`、`extra/khmer` が `ins_d = 0.9984` / `cyc_d = 0.9696`、`extra/arabic` が `ins_d = 0.9997` / `cyc_d = 0.9928` へ改善した。

| フォント | 項目 | 0486 cyc | 0487 cyc | `cyc_d` | 0486 ins | 0487 ins | `ins_d` | 0487 cyc/HB | 0487 ins/HB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Roboto-Regular | shaping en-thelittleprince.txt | 6701002 | 6675389 | 0.9962 | 24159927 | 24159932 | 1.0000 | 0.4032 | 0.3662 |
| Roboto-Regular | first shaping en-thelittleprince.txt | 55944 | 55891 | 0.9991 | 300757 | 301197 | 1.0015 | 0.3582 | 0.3200 |
| Roboto-Regular | shaping en-words.txt | 9861544 | 9937052 | 1.0077 | 46689914 | 46689926 | 1.0000 | 0.4496 | 0.4623 |
| Roboto-Regular | first shaping en-words.txt | 20402 | 20190 | 0.9896 | 107032 | 107427 | 1.0037 | 0.1420 | 0.1233 |
| SourceSerifVariable-Roman | shaping react-dom.txt | 95746262 | 94928351 | 0.9915 | 341683150 | 341476704 | 0.9994 | 0.4377 | 0.3629 |
| SourceSerifVariable-Roman | first shaping react-dom.txt | 13731 | 13364 | 0.9733 | 69550 | 69868 | 1.0046 | 0.3096 | 0.2865 |
| NotoSansDevanagari-Regular | shaping hi-words.txt | 38071314 | 37043800 | 0.9730 | 135888421 | 134178976 | 0.9874 | 0.5901 | 0.6591 |
| NotoSansDevanagari-Regular | first shaping hi-words.txt | 33311 | 33167 | 0.9957 | 184277 | 184303 | 1.0001 | 0.2517 | 0.2963 |
| Amiri-Regular | shaping fa-thelittleprince.txt | 56054034 | 54578557 | 0.9737 | 202055973 | 202005728 | 0.9998 | 0.4091 | 0.5208 |
| Amiri-Regular | first shaping fa-thelittleprince.txt | 74240 | 74318 | 1.0011 | 400173 | 400568 | 1.0010 | 0.6446 | 0.6095 |
| NotoNastaliqUrdu-Regular | shaping fa-thelittleprince.txt | 124054662 | 124162060 | 1.0009 | 453142564 | 452972327 | 0.9996 | 0.6193 | 0.7523 |
| NotoNastaliqUrdu-Regular | first shaping fa-thelittleprince.txt | 162376 | 161276 | 0.9932 | 824290 | 824568 | 1.0003 | 0.0293 | 0.0409 |
| NotoNastaliqUrdu-Regular | shaping fa-words.txt | 151597178 | 153092195 | 1.0099 | 463711031 | 463479231 | 0.9995 | 0.6916 | 0.6926 |
| NotoNastaliqUrdu-Regular | first shaping fa-words.txt | 99505 | 99354 | 0.9985 | 528560 | 528794 | 1.0004 | 0.0180 | 0.0263 |
| Gulzar-Regular | shaping fa-thelittleprince.txt | 439646419 | 474932006 | 1.0803 | 1727732114 | 1728849224 | 1.0006 | 0.1833 | 0.1317 |
| Gulzar-Regular | first shaping fa-thelittleprince.txt | 2041180 | 2056515 | 1.0075 | 9306662 | 9325204 | 1.0020 | 0.4472 | 0.3716 |
| Gulzar-Regular | shaping fa-words.txt | 279591308 | 296381681 | 1.0601 | 788031243 | 787535337 | 0.9994 | 0.1535 | 0.0870 |
| Gulzar-Regular | first shaping fa-words.txt | 771283 | 762583 | 0.9887 | 4110792 | 4111128 | 1.0001 | 0.1878 | 0.1868 |
| NotoSansDuployan-Regular | shaping duployan.txt | 1294362053 | 1267147480 | 0.9790 | 6652438257 | 6649361022 | 0.9995 | 0.2355 | 0.2531 |
| NotoSansDuployan-Regular | first shaping duployan.txt | 9304958 | 9198704 | 0.9886 | 43049174 | 43006356 | 0.9990 | 0.4660 | 0.4501 |
| Mplus1p-Regular | shaping ja-runs.txt | 20002544 | 19851274 | 0.9924 | 101484192 | 101484172 | 1.0000 | 0.4384 | 0.5643 |
| Mplus1p-Regular | first shaping ja-runs.txt | 11626 | 11591 | 0.9970 | 64084 | 64019 | 0.9990 | 0.2799 | 0.2449 |
| Mplus1p-Regular | shaping ja-runs.txt TTB | 24401234 | 24506676 | 1.0043 | 114836248 | 114853081 | 1.0001 | 0.3978 | 0.4982 |
| Mplus1p-Regular | first shaping ja-runs.txt TTB | 10886 | 10928 | 1.0039 | 60934 | 60937 | 1.0000 | 0.4724 | 0.4445 |
| extra/arabic | shaping role-default-und | 2494 | 2476 | 0.9928 | 14976 | 14972 | 0.9997 | 0.8196 | 0.8946 |
| extra/arabic | first shaping role-default-und | 31435 | 31641 | 1.0066 | 178343 | 178570 | 1.0013 | 0.6060 | 0.6451 |
| extra/devanagari | shaping role-default-und | 3035 | 3030 | 0.9984 | 16117 | 15755 | 0.9775 | 0.8867 | 0.8137 |
| extra/devanagari | first shaping role-default-und | 74481 | 74392 | 0.9988 | 420828 | 420541 | 0.9993 | 0.0289 | 0.0286 |
| extra/khmer | shaping role-default-und | 1382 | 1340 | 0.9696 | 7480 | 7468 | 0.9984 | 0.7082 | 0.6948 |
| extra/khmer | first shaping role-default-und | 27480 | 27652 | 1.0063 | 163528 | 163822 | 1.0018 | 0.4549 | 0.4899 |
| extra/myanmar | shaping role-default-und | 2212 | 2150 | 0.9720 | 12706 | 12643 | 0.9950 | 0.6445 | 0.6982 |
| extra/myanmar | first shaping role-default-und | 58697 | 58472 | 0.9962 | 324217 | 324086 | 0.9996 | 0.4103 | 0.4035 |
| extra/balinese | shaping role-default-und | 1990 | 1994 | 1.0020 | 11094 | 11097 | 1.0003 | 0.1362 | 0.1419 |
| extra/balinese | first shaping role-default-und | 72563 | 72469 | 0.9987 | 391411 | 391053 | 0.9991 | 0.5961 | 0.5878 |
| extra/hebrew | shaping role-default-und | 1761 | 1722 | 0.9779 | 10389 | 10389 | 1.0000 | 0.6703 | 0.7149 |
| extra/hebrew | first shaping role-default-und | 15089 | 15126 | 1.0025 | 80846 | 81001 | 1.0019 | 0.5594 | 0.5578 |
| extra/source-serif | shaping role-default-und | 874 | 834 | 0.9542 | 4881 | 4881 | 1.0000 | 0.6048 | 0.6141 |
| extra/source-serif | first shaping role-default-und | 29899 | 29474 | 0.9858 | 152657 | 152657 | 1.0000 | 0.4966 | 0.4493 |
| extra/source-han | shaping role-default-und TTB | 303 | 304 | 1.0033 | 2091 | 2091 | 1.0000 | 0.4021 | 0.4850 |
| extra/source-han | first shaping role-default-und TTB | 40250 | 40493 | 1.0060 | 235730 | 236039 | 1.0013 | 0.5734 | 0.5389 |
| extra/amstelvar | shaping role-default-und | 600 | 586 | 0.9767 | 3450 | 3450 | 1.0000 | 0.6104 | 0.6326 |
| extra/amstelvar | first shaping role-default-und | 5776 | 5743 | 0.9943 | 30157 | 30227 | 1.0023 | 0.1889 | 0.1947 |
| SourceSerifVariable-Roman | shaping react-dom.txt wght=500 | 104715617 | 105385015 | 1.0064 | 372993690 | 373099109 | 1.0003 | 0.4318 | 0.3445 |

## テスト設計

- [adr0487_shaper_fast_paths.rs](../../crates/sofel-shape/tests/adr0487_shaper_fast_paths.rs#L154-L219) の `adr0487_i1_arabic_joining_empty_and_nonempty_context_parity` で、`Arab`（`joining_with_masks`）と `Mong`（`joining`）の空コンテキスト（`[0, 0]`）および `UnicodeBuffer::append` による非空コンテキストを冷温双方で `ShapePlan::with_eager_lookups()` と照合する（I1）。
- [adr0487_shaper_fast_paths.rs](../../crates/sofel-shape/tests/adr0487_shaper_fast_paths.rs#L289-L343) の `adr0487_i2_indic_warm_pos_and_joiner_parity` で、`Deva` の 8 文字以下音節（冷状態と温 2 巡目の `indic_pos` 直解決、反復子音を含む）、9 文字以上音節フォールバック、`ZWNJ` の `half` 抑止、および `ZWJ` 通過を `ShapePlan::with_eager_lookups()` と照合する（I2）。
- [adr0487_shaper_fast_paths.rs](../../crates/sofel-shape/tests/adr0487_shaper_fast_paths.rs#L346-L442) の `adr0487_i3_vowel_constraints_khmer_myanmar_parity` で、`Deva` 禁止母音連鎖（0/1/2/3 文字、`DO_NOT_INSERT_DOTTED_CIRCLE`）、`Khmr`、および `Mymr` の冷温出力を `ShapePlan::with_eager_lookups()` と照合する（I3）。
- [adr0487_zero_alloc.rs](../../crates/sofel-shape/tests/adr0487_zero_alloc.rs#L129-L221) の `adr0487_i4_shaper_fast_paths_warm_zero_alloc` で、`CountingAlloc`（`GlobalAlloc`）を用いて温状態再利用バッファ上の `Arab` / `Deva` / `Khmr` / `Mymr` シェーピングのヒープ確保が 0 回であることを検証する（I4）。

## 受けいれ条件

- A1: [adr0487_shaper_fast_paths.rs](../../crates/sofel-shape/tests/adr0487_shaper_fast_paths.rs) と [adr0487_zero_alloc.rs](../../crates/sofel-shape/tests/adr0487_zero_alloc.rs) の I1〜I4 テスト、`sofel-read` と `sofel-shape` の既存全単体テストと結合テスト、`shape_random_agrees_with_harfbuzz`、および `sofel-bench --once --filter "shaping" --testdata target/testdata` の 43/43 項目が HarfBuzz と一致すること。
- A2: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-read -p sofel-shape --all-targets -- -D warnings`、`scripts/check-deps.sh`、`scripts/check-test-names.sh`、`scripts/ci/count-test-skips.sh`（`0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`（`2428` 関数維持）、および `adr-guard` 検査（`check-status`、`check-numbers`、`links`、`check-range`）が終了コード `0` で通ること。

## 参考文献

- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0059: シェーピングで破損したレイアウト表を扱う規則を HarfBuzz に合わせ、検証時に結果を報告する](0059-layout-sanitizer-diagnostics.md)
- [ADR 0482: `SequenceContext::Classes` 前方クラスキャッシュ直評価と温境界固定費の削減](0482-rule-classes-forward-cache-and-warm-boundary-elision.md)
- [ADR 0486: ヘブライ語 2 マーク短縮スワップ、サニタイザ検証網羅、および候補選別](0486-hebrew-two-mark-short-swap-and-trial-selection.md)
