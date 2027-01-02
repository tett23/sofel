# ADR 0503: ヘブライ語とアラビア語の文字属性高速化、ヘブライ語少数置換ルックアップのダイジェスト省略、スキップ可能既定無視文字の分離追跡、および音節スキャン融合

Status: accepted-pending
Date: 2027-01-03

## 背景

[root ADR 0502](0502-short-cached-wide-cmap-and-has-lig-props.md) 統合後の基準コミット (`base0502`、`a3f4d069`) に対する `sofel-bench --filter "shaping"` の全 43 項目 500ms 単一プロセス計測では、以降 `CPU` (Central Processing Unit) のサイクル数を `cyc`、実行命令数を `ins`、HarfBuzz を `HB`、対 `HB` 比を `cyc/HB` と `ins/HB`、`base0502` との比を `cyc_d` と `ins_d`、全 43 項目の幾何平均を `ALL`、ウォーム 22 項目の幾何平均を `WARM`、コールド 21 項目の幾何平均を `COLD` と定義する。

この基準計測において、`COLD` の 21 項目すべてが `cyc/HB <= 0.50` (`0.2163`) および `ins/HB <= 0.50` (`0.2218`) を満たしている。
一方、`WARM` では `extra/devanagari` (`cyc/HB=0.6885`、`ins/HB=0.6784`)、`extra/hebrew` (`0.5246`、`0.5583`)、`NotoNastaliqUrdu-Regular | fa-thelittleprince.txt` (`0.5627`、`0.6995`)、`extra/arabic` (`0.7226`、`0.7549`)、`NotoNastaliqUrdu-Regular | fa-words.txt` (`0.6045`、`0.6541`)、`NotoSansDevanagari-Regular | hi-words.txt` (`0.5499`、`0.6149`)、`extra/myanmar` (`0.5680`、`0.6139`)、および `extra/khmer` (`0.5910`、`0.6240`) の最終 8 項目 (`Final-8`) が `cyc/HB > 0.50` として残っていた。

これら `Final-8` を含むシェーピングの残余ホットスポットを削減するため、本 ADR では [root ADR 0502](0502-short-cached-wide-cmap-and-has-lig-props.md) の `AC` 系最適化候補群に続く開発連番の候補群 (`AD` 系および `AE` 系) のうち、文字正規化、短入力前処理、レイアウト適用、および音節シェーパにわたる 5 施策 (`AE1`、`AE2`、`AE3`、`AD1`、および `AD5`) を一括で導入して評価する。

## 決定事項

本 ADR では、`AE1`、`AE2`、`AE3`、`AD1`、および `AD5` の 5 施策すべてを採用し、`Wave 17` (`w17`、すなわち本 ADR で統合する第 17 波の高速化バッチ) における ADR 0503 候補スタック (`w17-0503`、`8cb8a874`) として統合する。
いずれの施策でも [root ADR 0020](0020-shaping-foundation.md) で定めた `sofel-shape` の設計基盤、`#![no_std]` (`extern crate alloc`)、`#![forbid(unsafe_code)]`、および [root ADR 0003](0003-crate-layers.md) のゼロ内部可変性制約を維持し、公開 `API` (Application Programming Interface) および C 言語 `ABI` (Application Binary Interface) は変更しない。

1. **`AE1`: Hebrew と Arabic の `OtherLetter` (`Lo`) 高速判定および `RTL` (Right-to-Left) ミラーリング省略**
   - [normalize.rs](../../crates/sofel-shape/src/normalize.rs) の `compute_unicode_props` において、既存の `CJK` (Chinese, Japanese, and Korean) 範囲 (`0x4E00..=0x9FFF`、`0x3041..=0x3096`、`0x30A1..=0x30FA`、`0xAC00..=0xD7A3`) に加えて、Hebrew (`0x05D0..=0x05EA`) と Arabic (`0x0621..=0x063F` および `0x0641..=0x064A`) の `OtherLetter` (`Lo`) 範囲を直接判定し、`UCD` (Unicode Character Database) 参照を省いて `(GeneralCategory::OtherLetter, u16::from(gc as u8))` を返す。
   - 間に挟まれる `U+0640` (Arabic Tatweel) は一般カテゴリが `ModifierLetter` (`Lm`) であるため、高速判定範囲から除外して通常の `UCD` 参照へ通す。
   - [shape.rs](../../crates/sofel-shape/src/shape.rs) の `rotate_chars` において、`RTL` 方向で符号位置が `0x0590..=0x06FF` (Hebrew ブロックと Arabic ブロック) に含まれる場合は、`sofel_unicode::mirroring` と `font.has_glyph` を呼ばずにスキップする。
   - `rtlm_mask != 0` の分岐ではスキップ前に `*mask |= rtlm_mask;` を実行し、`rtlm_mask` 付与の振る舞いを維持する。

2. **`AE2`: `substitute_pre_short_cached_inner` のループ統合および短入力 `saved_cps` スタック退避**
   - [shape.rs](../../crates/sofel-shape/src/shape.rs) の `allow_short_char` において、引数 `ups: &[u16]` と添字 `done: usize` を要素値 `up: u16` へ置き換え、呼び出し側ループの `zip(ups.iter())` で境界検査をループ外へ持ち上げる。
   - `allow_short_char` の `HAS_CONT` 経路において、`unicode::is_variation_selector(orig_cp)` の呼び出しを `orig_cp >= 0xFE00` でガードし、非 `VS` (Variation Selector) 文字に対する関数呼び出しを省く。
   - さらに [root ADR 0486](0486-hebrew-two-mark-short-swap-and-trial-selection.md) の `HEBREW_SWAP` が真のときは、[root ADR 0499](0499-zero-dm-range-tail-column-reverse-output-match-clip-and-shaper-scans.md) で導入した非分解範囲に基づき `orig_cp < 0x00C0` または `0x04FA..=0x0621` の範囲で `normalize::may_decompose_for_plan` 呼び出しを省く。
   - `substitute_pre_short_cached_inner` において、`lazy_cache` 同期 (`sync_cmap` と `sync_gdef_for_shape`) を `HEBREW_SWAP` 分岐と `else` 分岐の各内側へ移し、`HEBREW_SWAP` 分岐では `lazy_cache` 不在時にも `LazyLayoutCache::new()` を確保して継続し、`while` ループを `loop` と `swap_at` 継続判定へ統合する。
   - `HAS_CONT && len <= 32` (`stack_save`) の場合は `[u32; 32]` のスタック配列 `saved_cps` に元の符号位置 `orig_cp` を退避して `cold.glyph_index` への書き込みを省き、`HEBREW_SWAP` の `swap_at` が `2..32` で発火したときは `saved_cps` も同期交換し、フォールバック時は `finish_substitute_pre_short_fallback` へ `saved_cps` スライスを渡して復元する。

3. **`AE3`: Hebrew の少数 `GSUB` (Glyph Substitution table) ルックアップに対する結合ダイジェストキャッシュ省略**
   - [buffer.rs](../../crates/sofel-shape/src/buffer.rs) の `LazyLayoutCache` に `hebrew_gsub_union: Option<([u16; 4], u8, Digest)>` フィールドを追加し、`LazyLayoutCache::new` およびフォントシリアル切替等の `LazyLayoutCache::reset_tables` で `None` に初期化する。
   - [root ADR 0491](0491-cold-coverage-memo-digest-second-and-short-ligature-soa.md) のダイジェスト判定を拡張し、[apply.rs](../../crates/sofel-shape/src/layout/apply.rs) の `apply_map` において、`use_lazy` が真、`table == GSUB`、`plan.shaper == Shaper::Hebrew`、`lookups.len() <= 4`、`!plan.fast_caps.has_range_user_features`、および全ステージにポーズが無い (`stages.iter().all(|s| s.pause.is_none())`) 条件をすべて満たす場合に `hebrew_gsub_non_intersecting` を呼ぶ。
   - `hebrew_gsub_non_intersecting` は `lc.warm |= warm` を更新したうえで、空の `lookups` に対しては `true` を返し、非空時は最大 4 個の `lookup.index` と長さ `key_len` をキーに `lc.hebrew_gsub_union` を参照して未キャッシュ時のみ `ensure_lazy_gsub_entry` の和集合ダイジェスト `union_digest` を構築し、`!union_digest.may_intersect(&buffer.digest)` なら `apply_map` から即リターンする。

4. **`AD1`: `GSUB` でスキップ可能な `DI` (Default Ignorable) 文字の分離追跡 (`HAS_GSUB_SKIP_DI`)**
   - [buffer.rs](../../crates/sofel-shape/src/buffer.rs) の `mod scratch` に `pub(crate) const HAS_GSUB_SKIP_DI: u32 = 0x0000_1000;` を追加し、`Buffer::clear()` による `scratch_flags = 0` リセットの対象に含める。
   - [normalize.rs](../../crates/sofel-shape/src/normalize.rs) の `compute_unicode_props` (`u >= 0x80` かつ `((1u32 << (gc as u8)) & DEFAULT_IGNORABLE_GC_MASK) != 0` かつ `is_default_ignorable(u)` のとき) と `set_unicode_props` (`u >= 0x80` かつ `is_default_ignorable(u)` のとき) において、`ZWNJ` (Zero Width Non-Joiner、`U+200C`)、`ZWJ` (Zero Width Joiner、`U+200D`)、モンゴル自由異体字選択子 (`U+180B..=U+180D` と `U+180F`)、タグ文字 (`U+E0020..=U+E007F`)、および初期状態で `uprops::HIDDEN` となる Combining Grapheme Joiner (`CGJ`、`U+034F`) を除く既定無視文字 (`U+200B` や `U+2060` や `U+FE00` 等) でのみ `scratch::HAS_GSUB_SKIP_DI` を立てる。
   - 同 `normalize.rs` の `reorder_and_recompose` において、`buffer.soa.unhide_at(i)` により `U+034F` の `HIDDEN` 属性が解除された時点で `buffer.scratch_flags |= scratch::HAS_GSUB_SKIP_DI` を立てる。
   - [apply.rs](../../crates/sofel-shape/src/layout/apply.rs) の `apply_rule_classes_units` (`table == GPOS` で判定) と `match_input` (`c.table == GPOS` で判定) において、`GPOS` (Glyph Positioning table) は全 `DI` をスキップし `GSUB` は `auto_zwj` または `HAS_GSUB_SKIP_DI` 設定時のみ入力側で `DI` スキップが起き得るため、`has_in_di` を算出して `simple_fast` 判定と入力マッチングで `has_di` の代わりに使う。

5. **`AD5`: 音節スキャンと `unsafe_to_break` の融合および Indic 並び替えのスライス最適化**
   - [machine.rs](../../crates/sofel-shape/src/machine.rs) に `Machine::syllables_from_cold` を追加し、入口で 1 回だけ `cold.get(..len)` と `syls.get_mut(..len)` の境界検査を行い、音節範囲ごとに `syls` を一括充填しつつ `on_syllable(start, end, action)` コールバックを呼ぶ。
   - [syllabic.rs](../../crates/sofel-shape/src/shapers/syllabic.rs) に `find_syllables_from_cold` を追加し、`Machine::syllables_from_cold` のコールバック内で `HAS_BROKEN_SYLLABLE` 判定と `unsafe_to_break` 処理 (`max_ops` 課金と `UNSAFE_TO_BREAK` および `UNSAFE_TO_CONCAT` フラグ付与) を 1 パスに融合する。
   - [indic.rs](../../crates/sofel-shape/src/shapers/indic.rs)、[khmer.rs](../../crates/sofel-shape/src/shapers/khmer.rs)、および [myanmar.rs](../../crates/sofel-shape/src/shapers/myanmar.rs) の `setup_syllables` を `find_syllables_from_cold` 呼び出しに統合し、個別の `find_syllables` と `for_each_syllable` の二重走査を廃止する。
   - [indic.rs](../../crates/sofel-shape/src/shapers/indic.rs) の `update_consonant_positions_range` において、`lazy_cache` から `indic_pos` テーブルを先取りして `codepoints[start..end]` と `cold[start..end]` のスライス対でキャッシュヒット分を一括処理し、キャッシュ不在またはミス発生位置 `resume` からだけ従来の `resolve_consonant_pos` へ戻る。
   - 同 `indic.rs` の `initial_reordering_consonant_syllable` において、[root ADR 0499](0499-zero-dm-range-tail-column-reverse-output-match-clip-and-shaper-scans.md) に続く走査削減として、単一グリフ音節分岐、`limit..end` (`colds.get(rel_limit..)`) の子音数計測および `any_halant_zwj` 走査、末尾からの基底子音探索、マーク位置および後続子音所有権の割り当て、マスク設定、ならびに `ZWNJ` による `HALF` マスク解除を音節単位のスライス参照へ書き換える。

## ベンチマーク結果

本計測は未統合の `Wave 17` (`w17`) 統合前における `base0502` (`a3f4d069`) と 5 項目一括の `w17-0503` スタック (`8cb8a874`) をローカル環境で `SOFEL_PAIRED_MS=500`、単一プロセス、`sofel-bench --filter "shaping"` の全 43 項目で比較した結果であり、全 43 項目で `HB` と出力が一致した。

- `ALL (n=43)`: `cyc_d=0.9969` (`-0.31%`)、`ins_d=0.9981` (`-0.19%`)、`cyc/HB=0.2881 -> 0.2871` (`>0.50` は `8 -> 8`)、`ins/HB=0.2964 -> 0.2958` (`>0.50` は `9 -> 9`)。
- `WARM (n=22)`: `cyc_d=0.9939` (`-0.61%`)、`ins_d=0.9967` (`-0.33%`)、`cyc/HB=0.3788 -> 0.3761` (`>0.50` は `8 -> 8`)、`ins/HB=0.3908 -> 0.3896` (`>0.50` は `9 -> 9`)。
- `COLD (n=21)`: `cyc_d=1.0001` (`+0.01%`)、`ins_d=0.9996` (`-0.04%`)、`cyc/HB=0.2163 -> 0.2163` (`>0.50` は `0 -> 0`)、`ins/HB=0.2218 -> 0.2217` (`>0.50` は `0 -> 0`)。

| 対象 | `cyc_d` | `ins_d` | `cyc/HB` (`base0502 -> w17-0503`) | `ins/HB` (`base0502 -> w17-0503`) | `ins` (`base0502 -> w17-0503`) |
| --- | ---: | ---: | --- | --- | --- |
| `extra/devanagari` | `0.9259` | `0.9697` | `0.6885 -> 0.6458` | `0.6784 -> 0.6579` | `13136 -> 12738` |
| `extra/hebrew` | `0.9919` | `0.9766` | `0.5246 -> 0.5189` | `0.5583 -> 0.5452` | `8113 -> 7923` |
| `NotoNastaliqUrdu-Regular \| fa-thelittleprince.txt` | `0.9820` | `0.9901` | `0.5627 -> 0.5604` | `0.6995 -> 0.6927` | `421297101 -> 417130375` |
| `extra/arabic` | `0.9780` | `0.9908` | `0.7226 -> 0.6945` | `0.7549 -> 0.7480` | `12634 -> 12518` |
| `NotoNastaliqUrdu-Regular \| fa-words.txt` | `1.0005` | `0.9954` | `0.6045 -> 0.6080` | `0.6541 -> 0.6511` | `437700646 -> 435700027` |
| `NotoSansDevanagari-Regular \| hi-words.txt` | `0.9655` | `0.9967` | `0.5499 -> 0.5367` | `0.6149 -> 0.6129` | `125205562 -> 124789251` |
| `extra/myanmar` | `1.0233` | `1.0004` | `0.5680 -> 0.5835` | `0.6139 -> 0.6141` | `11116 -> 11120` |
| `extra/khmer` | `1.0148` | `1.0007` | `0.5910 -> 0.6009` | `0.6240 -> 0.6244` | `6707 -> 6712` |

なお、上記の計測値は 5 項目を一括適用した `w17-0503` スタックの計測であり、施策ごとの単独切り分け計測は行っていない。
また、`extra/myanmar` と `extra/khmer` の `ins_d` 微増 (`1.0004` と `1.0007`) の実差はそれぞれ `+4` 命令 (`11116 -> 11120`) と `+5` 命令 (`6707 -> 6712`) である。

## 不変条件

- I1: `compute_unicode_props` は Hebrew (`0x05D0..=0x05EA`) と Arabic (`0x0621..=0x063F` と `0x0641..=0x064A`) で `GeneralCategory::OtherLetter` かつ `scratch_flags == 0` を返して `0x0640` を `ModifierLetter` とし、`rotate_chars` は `0x0590..=0x06FF` に対してミラー置換を行わずに `rtlm_mask` 付与有無を保つ。
- I2: `substitute_pre_short_cached_inner` は `len <= 32` と `len > 32` の双方で `cold.lig_props` を `0` へ初期化し、`HEBREW_SWAP` の `saved_cps` 同期交換および `0..0xFE00` 非 `VS` ガード付きフォールバックを含めて `with_eager_lookups` と同一出力に一致する。
- I3: `apply_map` の Hebrew 少数 `GSUB` (`lookups.len() <= 4`) 結合ダイジェスト省略は空または非交差時のみ省略し、5 ルックアップ以上、ステージポーズ有り、範囲指定ユーザー機能有り、および `reset_tables` によるフォントシリアル切替時に `with_eager_lookups` と同一出力に一致する。
- I4: `scratch::HAS_GSUB_SKIP_DI` は `ZWNJ`、`ZWJ`、非解除 `CGJ` (`U+034F`)、モンゴル自由異体字選択子、およびタグ文字では立たず、その他の `DI` 文字および `reorder_and_recompose` での `CGJ` 解除時に立ち、`GSUB` と `GPOS` の出力が `with_eager_lookups` と一致する。
- I5: `find_syllables_from_cold` と `indic` のスライス化並び替えは、`INDIC_MACHINE`、`MYANMAR_MACHINE`、および `KHMER_MACHINE` について `serial` の `15` から `1` へのラップ、壊れた音節、全 `ClusterLevel`、`max_ops`、`broke`、および `HAS_BROKEN_SYLLABLE` が従来の 2 パス実装および `HB` と一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `0x05D0..=0x05EA`、`0x0621..=0x063F`、`0x0641..=0x064A`、境界 `0x0640`、および `0x0590..=0x06FF` と `U+0028`/`U+0029` 混在 `RTL` 列 | `OtherLetter` と `0x0640` の `ModifierLetter` が `UCD` と一致し、`rotate_chars` の `rtlm_mask` 有無双方で `codepoints` と `masks` が保たれる | I1 |
| `len <= 32` と `len > 32` の `HEBREW_SWAP` と `!HEBREW_SWAP` 入力、事前設定 `cold.lig_props != 0`、および `U+FE00` 含むフォールバック列 | `lig_props` が `0` に消去され、スタック退避と `cold` 退避の双方で `with_eager_lookups` と出力が一致する | I2 |
| Hebrew 0 件および 1 から 4 件の非交差と交差 `GSUB`、5 件 `GSUB`、ポーズ有り、範囲ユーザー機能有り、およびフォント切替 | 非交差時のみキャッシュスキップし、条件外およびフォント切替後に `hebrew_gsub_union` を再構築して一致する | I3 |
| `U+200C`、`U+200D`、`U+034F` (隠蔽と解除)、`U+180B..=U+180D`、`U+180F`、`U+E0020`、`U+200B`、`U+2060`、および `U+FE00` | スキップ可能 `DI` のみ `HAS_GSUB_SKIP_DI` が立ち、`Latn` と `Arab` の合字と文脈置換が一致する | I4 |
| 22 反復で `serial` 15 超過する Indic、Myanmar、Khmer 音節列 (単一グリフ、非単調クラスタ、壊れた音節) 全 3 `ClusterLevel` | `syllables`、`masks`、`max_ops`、`broke`、`HAS_BROKEN_SYLLABLE`、および `HB` 一致が 2 パス実装と同一となる | I5 |

## テスト設計

- `ae1_hebrew_arabic_lo_fast_path_exhaustive`: [normalize.rs](../../crates/sofel-shape/src/normalize.rs) の単体テストとして `0x05D0..=0x05EA`、`0x0621..=0x063F`、`0x0641..=0x064A` の `OtherLetter` 判定、および `0x0640` の `ModifierLetter` 判定を全数検証する (`I1`)。
- `ae1_rotate_chars_hebrew_arabic_no_mirroring`: [shape.rs](../../crates/sofel-shape/src/shape.rs) の単体テストとして `0x0590..=0x06FF` 全符号位置の非ミラーリングを確認し、`rotate_chars` 直接呼び出しによる `rtlm_mask == 0` と `rtlm_mask != 0` 双方の `codepoints` と `masks` を検証する (`I1`)。
- `ae2_substitute_pre_short_stack_save_and_hebrew_parity`: [shape.rs](../../crates/sofel-shape/src/shape.rs) の単体テストとして `0..0xFE00` の非 `VS` 性、`len == 4` 直接呼び出しでの事前設定 `cold.lig_props` 消去、および `len <= 32` と `len > 32` の `HEBREW_SWAP` と `!HEBREW_SWAP` 出力一致を検証する (`I2`)。
- `ae3_hebrew_gsub_union_digest_skip_and_font_serial_invalidation`: [apply.rs](../../crates/sofel-shape/src/layout/apply.rs) の単体テストとして `apply_map` による非交差時の結合ダイジェストキャッシュ省略 (`present.is_empty()`)、交差時の正常置換、および異なる `font_serial` のフォント切替による `hebrew_gsub_union` 無効化を検証する (`I3`)。
- `ad1_has_gsub_skip_di_flags_and_input_parity`: [apply.rs](../../crates/sofel-shape/src/layout/apply.rs) の単体テストとして `HAS_GSUB_SKIP_DI` のフラグ分類 (`CGJ` 単体隠蔽時の非設定を含む)、および `Latn` と `Arab` の合字、文脈置換、連鎖文脈置換における `CGJ` (`normalize` での `HIDDEN` 解除経路を含む) と各種 `DI` 入力の `with_eager_lookups` 一致を検証する (`I4`)。
- `ad5_syllables_from_cold_fused_parity`: [syllabic.rs](../../crates/sofel-shape/src/shapers/syllabic.rs) の単体テストとして 3 音節状態機械と全 3 `ClusterLevel` の融合走査パリティを検証する (`I5`)。

## 受けいれ条件

- A1: `cargo +1.99 fmt --all -- --check`、`cargo +1.99 clippy -p sofel-shape --all-targets -- -D warnings`、`cargo +1.99 test -p sofel-shape`、`cargo +1.99 test -p sofel-conformance --test harfbuzz_shape_dump shape_random_agrees_with_harfbuzz`、および `sofel-bench --once --filter "shaping"` の 43 項目すべてが合格する。
- A2: `scripts/check-deps.sh`、`scripts/check-test-names.sh`、`scripts/ci/count-test-skips.sh` (`0`)、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` (`2442`)、および `adr-guard` (`check-status`、`check-numbers`、`links`、`check-range --allow-status origin/main HEAD`) の全検査が合格し、公開 `API` や C 言語 `ABI` の変更がない。
- A3: `base0502` (`a3f4d069`) との 500ms ペア計測で `ALL ins_d < 1.0`、`ALL cyc_d < 1.0`、`WARM ins_d < 1.0`、および `COLD ins_d <= 1.0` を満たし、`COLD` の 21/21 が `cyc/HB <= 0.50` と `ins/HB <= 0.50` を維持したまま `Final-8` の上位 6 項目 (`extra/devanagari`、`extra/hebrew`、`NotoNastaliqUrdu-Regular | fa-thelittleprince.txt`、`extra/arabic`、`NotoNastaliqUrdu-Regular | fa-words.txt`、`NotoSansDevanagari-Regular | hi-words.txt`) が改善する。

## 参考文献

- [root ADR 0003](0003-crate-layers.md)
- [root ADR 0020](0020-shaping-foundation.md)
- [root ADR 0486](0486-hebrew-two-mark-short-swap-and-trial-selection.md)
- [root ADR 0491](0491-cold-coverage-memo-digest-second-and-short-ligature-soa.md)
- [root ADR 0499](0499-zero-dm-range-tail-column-reverse-output-match-clip-and-shaper-scans.md)
- [root ADR 0502](0502-short-cached-wide-cmap-and-has-lig-props.md)
