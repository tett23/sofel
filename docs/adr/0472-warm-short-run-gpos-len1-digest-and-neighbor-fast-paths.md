# ADR 0472: 温状態短文字列、`GPOS` 長さ 1 判定、および文脈隣接走査の高速化

Status: accepted-pending

## 文脈

[ADR 0471](0471-cursive-prev-scan-and-kept-cursive-cache.md) の導入後も、HarfBuzz（以下 HB）に対する温状態整形の命令数比とサイクル比には改善余地が残っていた（`impl/adr0471` `37f0d6f0` 時点で温状態 22 項目の幾何平均は `cyc/HB=0.5142`、`ins/HB=0.5422`、全 43 項目は `cyc/HB=0.3963`、`ins/HB=0.4053`）。
特に短文字列の温整形では、1 グリフ行が約半数を占める `Mplus1p-Regular` `ja-runs.txt` で毎回 `PairCache::bind` と `collect_present` が走り、`apply_map`、`sync_tables`、`set_glyph_class`、`apply_short_warm_gsub` の同期と再借用が累積していた。
さらに、非 ASCII の既定整形（`Shaper::Default`）では `normalize` が `Box<LazyLayoutCache>` の `take()` とクロージャ経由で `cold.glyph_index` を書いた直後に `substitute_pre` が同じ配列をもう 1 周走査していた。
また、文脈ルールの `apply_by_rules` は `props == 0` かつデフォルト無視可能文字がない場合でも `around` 経由の 4 要素配列構築とループを実行し、`apply_lazy_subtables_with_win` は添字が既知の `list` と `only` の分岐でも `next_lazy_sub_hit` のスライス反復子を通過していた。

本 ADR は、`sofel-shape` の `#![no_std]`（`extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、`Font` および `ShapePlan` への内部可変性禁止（[ADR 0003](0003-crate-layers.md)）、再利用バッファでのゼロ割り当て契約、ならびに HB 出力との完全一致を維持したまま、これら温状態経路の重複走査と余剰判定を除く方針を定める。

## 調査した事項

以下の `cyc_delta` と `ins_delta` は試行 ÷ 基準のサイクル比と命令数比であり、`1.0000` 未満が改善を表す。
全試行は `fat` LTO（`CARGO_INCREMENTAL=0`、`RUSTUP_TOOLCHAIN=1.99`、`CARGO_PROFILE_RELEASE_LTO=fat`、`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`、`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`）で `shaping` 43 項目を段階的に計測した。
基準の `sofel-bench-0471` を同環境で再計測した `base-0471-fresh.tsv`（ロードアベレージ `6.06 5.26 5.40` → `6.22 5.47 5.47`）では `adr0471-shape.tsv` 比 `ALL` `ins_delta=1.0000`（`WARM` `0.9999`、`COLD` `1.0001`）と高い再現性を確認し、各小試行はこの再現基準に対して積上げ比較した。

1. **B3（不採用、`Digest::may_have` と `Digest::may_intersect` の `#[inline(always)]` と 3 ワード直書き）**: `base-0471-fresh.tsv` 比（ロードアベレージ `8.75 7.14 6.17` → `8.72 7.38 6.31`）で `ALL` `cyc_delta=1.0019`、`ins_delta=0.9998`（`WARM` `ins_delta=0.9999`、`COLD` `ins_delta=0.9997`）となり、`NotoNastaliqUrdu-Regular` `fa-words.txt` も `ins=1.0003`（`533,750,386 -> 533,911,834`）へ微増、`Gulzar-Regular` `first shaping fa-thelittleprince.txt` も `ins=1.0057`（`12,256,438 -> 12,326,085`）へ後退した。`fat` LTO では元の `.iter().zip(...).all(...)` が既に展開済みであり、強制インライン化が冷経路の命令数増だけを招いたため破棄した。
2. **A1 原案と派生（原案と `#[cold]` 版を不採用、`apply_map` `table == GPOS` ブロック内 `#[inline(never)] skip_gpos_short` を採用）**:
   - 原案（`#[inline] gpos_can_match_len1` を `if lc.warm` 直下へ配置、ロードアベレージ `37.12 23.80 13.61` → `50.67 28.51 15.92`）は `Mplus1p-Regular` `ja-runs.txt` を `ins=0.9855` へ削減したものの、他フォントの呼び出しごとに `+18` 命令増えて `ALL` `ins_delta=1.0001`（`WARM` `1.0000`、`COLD` `1.0001`）となり相殺された。
   - `#[inline(never)]` 化（`if lc.warm` 直下、ロードアベレージ `73.97 52.68 29.26` → `46.06 48.63 29.46`）では `WARM` `ins_delta=0.9994` となったが、`NotoSansDevanagari-Regular` `hi-words.txt` が `ins=1.0060` へ後退した。
   - `#[cold] #[inline(never)]` 化（ロードアベレージ `85.99 61.55 38.49` → `41.99 56.27 39.11`）では `apply_map` のインライン展開が崩れて `COLD` `ins_delta=1.0024`（`ALL` `1.0012`）へ後退した。
   - **採用版（`#[inline(never)] skip_gpos_short` を既存の `if table == GPOS` ブロック内へ配置、ロードアベレージ `17.93 39.79 35.25` → `58.05 46.75 38.17`）**: `GSUB` 経路の分岐増を完全に防ぎ、`Mplus1p-Regular` `ja-runs.txt` で `ins=0.9856`、同 `TTB` で `ins=0.9851` を得つつ、基準比 `ALL` `ins_delta=0.9995`（`WARM` `0.9992`、`COLD` `0.9998`）を達成した。
3. **A2（採用、`tables_synced` フラグ、および `apply_short_warm_gsub` の `no_pause` と `lc` 巻き上げ）**: A1 採用版比（ロードアベレージ `58.71 52.88 42.67` → `29.00 45.62 40.66`）で `ALL` `ins_delta=0.9986`、`WARM` `ins_delta=0.9972`（`Mplus1p` `ja-runs.txt` `0.9886`、`Roboto` `en-words.txt` `0.9906`、`extra/source-han` `0.9901`、`extra/source-serif` `0.9935`）、累積基準比 `ALL` `ins_delta=0.9981`、`WARM` `ins_delta=0.9963` を得た。
4. **A3（採用、`Utf8::add_context` と `add_utf` 単一塊高速経路）**: A2 比（ロードアベレージ `14.26 32.16 35.91` → `16.31 29.26 34.53`）で `ALL` `cyc_delta=0.9869`、`ins_delta=0.9992`、`WARM` `cyc_delta=0.9801`、`ins_delta=0.9981`（`extra/source-han` `ins=0.9908`、`extra/amstelvar` `0.9944`、`Roboto` `en-words.txt` `0.9945`）、累積基準比 `ALL` `ins_delta=0.9973`、`WARM` `ins_delta=0.9945` を得た。
5. **A4（採用、`substitute_pre_short_cached` と `normalize_short_cached` による閉包除去と 1 パス化）**: A3 比（ロードアベレージ `9.83 17.40 27.01` → `40.52 23.08 28.28`）で `ALL` `cyc_delta=0.9936`、`ins_delta=0.9965`、`WARM` `cyc_delta=0.9885`、`ins_delta=0.9934`（`Roboto` `en-thelittleprince.txt` `ins=0.9546`、`extra/source-han` `0.9742`、`Mplus1p` `ja-runs.txt` `0.9759`、同 `TTB` `0.9790`）、累積基準比 `ALL` `ins_delta=0.9938`、`WARM` `ins_delta=0.9879` を得た。
6. **A5 全案（不採用、`#[inline(never)]` を `apply_marks` と `apply_pairs` へ付与し `len < 2` を `apply_forward` へ追加）と A5a 部分案（採用、`apply_lazy_subtables_with_win` の `lc.subtables` 直接添字のみ）**:
   - A5 全案（A4 比、ロードアベレージ `38.43 28.10 29.40` → `23.10 26.88 28.86`）は `NotoSansDuployan` `first shaping` を `ins=0.9773` へ縮めた一方、`apply_marks` と `apply_pairs` のインライン展開を止めた影響で `ALL` `cyc_delta=1.0087`、`ins_delta=1.0007`（`WARM` `1.0009`、`COLD` `1.0004`）へ後退したため、`#[inline(never)]` と `len < 2` 分岐を破棄した。
   - **A5a 部分案（採用、ロードアベレージ `11.17 21.66 26.61` → `8.42 19.32 25.46`）**: `apply_lazy_subtables_with_win` の `list` と `only` に対する直接添字 `lc.subtables.get` のみを残したところ、A4 比で `ALL` `ins_delta=0.9985`（`WARM` `0.9991`、`cyc_delta=0.9974`、`COLD` `ins_delta=0.9979`、`NotoSansDuployan` `first shaping` `0.9771`、`Gulzar` `first shaping fa-thelittleprince.txt` `0.9912`、`extra/arabic` `0.9945`）を達成した。
7. **B4 原案（不採用、`DEEP` 分岐と二重インライン化）と B4 整理版（採用、`!DEEP && props == 0 && !has_di` と `!deep` 専用経路）**:
   - B4 原案（A5a 比、ロードアベレージ `6.43 15.14 23.03` → `6.47 13.80 22.08`）は `Amiri` `0.9417`、`NotoSansDevanagari` `0.9769` を大きく改善した一方、`DEEP == true` 側と `need_next ^ need_prev` 側へ `scan_next_side` と `scan_prev_side` が重複展開されて `NotoSansDuployan` `shaping duployan.txt` が `ins=1.0079` へ後退した。
   - **B4 整理版（採用、ロードアベレージ `5.39 11.33 20.11` → `5.21 10.47 19.34`）**: `props == 0 && !has_di` 高速経路を `!DEEP` に限定し、`apply_by_rules` の `list.len <= 16` 経路と `around(..., true)` 経路を排他に分けて重複展開を解消したことで、`NotoSansDuployan` `shaping duployan.txt` を `ins=0.9853`（基準比）へ逆転させ、A5a 比 `ALL` `cyc_delta=0.9847`、`ins_delta=0.9925`、`WARM` `cyc_delta=0.9758`、`ins_delta=0.9849` を達成した。

## 実装すること

以下の行番号は本 ADR 適用後のソースツリーを指す。

### 1. 温状態 `GPOS` 長さ 1 以下の早期スキップ（A1）

[`LazyLayoutCache`](../../crates/sofel-shape/src/buffer.rs#L1502-L1506) に `gpos_len1_known: u64` と `gpos_len1_possible: u64` を追加し、[`LazyLayoutCache::new`](../../crates/sofel-shape/src/buffer.rs#L1580-L1590)、[`reset_tables`](../../crates/sofel-shape/src/buffer.rs#L1809-L1812)、および [`sync_tables`](../../crates/sofel-shape/src/buffer.rs#L1878-L1882) で `gpos` 長変更またはレイアウト切替時に必ず `0` へ戻す。
[`apply_map`](../../crates/sofel-shape/src/layout/apply.rs#L11819-L11825) の既存の `if table == GPOS` ブロック先頭で `lc.warm && len <= 1` なら `#[inline(never)] fn skip_gpos_short`（[`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L11730-L11775)）を呼び出す。
`skip_gpos_short` は全ステージに休止フックがないこと（`stages.iter().all(|s| s.pause.is_none())`）を確かめた上で、`len == 0` なら `true` を返す。
`len == 1` かつ `!TRACK_UNSAFE` のときは、先頭グリフのマスクに一致する各 `GPOS` ルックアップについて、添字 `idx < 64` ごとに初回のみ `raw_lookup(idx).effective_type(gpos_view::EXTENSION)` を確認して単一位置調整系（`SINGLE`、`CONTEXT`、`CHAIN_CONTEXT` の型 `1`、`7`、`8`）なら `gpos_len1_possible` ビットを立て、`idx >= 64` または可能性ありなら `false`、すべて対象外なら `true` を返して `pairs.bind` と `collect_present` の手前で早期帰還する。
`TRACK_UNSAFE == true`（`PRODUCE_UNSAFE_TO_CONCAT` 設定時）は、`len == 1` でも `Pair`、`Cursive`、および `Mark` 系ルックアップが先頭グリフへ `UNSAFE_TO_CONCAT` フラグを立てうるため `false` を返して通常経路へ流す。

### 2. `tables_synced` 同期省略と短文字列 `GSUB` 巻き上げ（A2）

[`LazyLayoutCache`](../../crates/sofel-shape/src/buffer.rs#L1502) に `tables_synced: bool` を追加し、[`reset_tables`](../../crates/sofel-shape/src/buffer.rs#L1809-L1810) および `gsub` 長変化時の [`sync_gsub_only`](../../crates/sofel-shape/src/buffer.rs#L1855-L1858) で `false` に戻す。
[`sync_tables`](../../crates/sofel-shape/src/buffer.rs#L1862-L1887) は末尾で `tables_synced = true` を設定し、入口で `self.tables_synced && self.layout_serial == layout_serial` なら即帰還する。
[`sync_gdef_key`](../../crates/sofel-shape/src/buffer.rs#L1686-L1696) も同様に `self.tables_synced && self.layout_serial == layout_serial` で即帰還し（`tables_synced` 自体は設定しない）、[`ensure_buffer_lazy_cache`](../../crates/sofel-shape/src/layout/apply.rs#L10169-L10177) は `!lc.tables_synced || lc.layout_serial() != plan.layout.font_serial` のときだけ `sync_tables` を呼ぶ。
[`ApplyContext::set_glyph_class`](../../crates/sofel-shape/src/layout/apply.rs#L994-L1005) は `!lc.tables_synced || lc.layout_serial() != self.plan.layout.font_serial` のときだけ `sync_gdef_key` を呼び、`lc.warm && (lc.gdef_glyph_classes.is_none() || lc.gdef_mark_attach.is_none())` のときだけ `ensure_gdef_classes` を呼ぶことで、直前まで別フォントを遅延計画で組んだ後に `ShapePlan::with_eager_lookups()` へ切り替えた場合でも古い `GDEF` クラスを使わない。
[`apply_short_warm_gsub`](../../crates/sofel-shape/src/layout/apply.rs#L10411-L10462) では `!lc.present.is_empty()` のときだけ `lc.present.clear()` を実行し、`no_pause = stages.iter().all(|s| s.pause.is_none())` と `buffer.lazy_cache.as_deref_mut()` の借用を先頭探索ループの外へ巻き上げる。

### 3. `Utf8::add_context` 特化と `add_utf` 単一塊高速経路（A3）

[`Utf::add_context`](../../crates/sofel-shape/src/utf.rs#L48-L60) を追加し、[`Utf8::add_context`](../../crates/sofel-shape/src/utf.rs#L204-L216) でローカルな残余スライス `rem` を進める `decode_utf8_step` ループへ特化する。
[`Buffer::add_utf`](../../crates/sofel-shape/src/buffer.rs#L2691-L2759) では `self.len == 0 && item_offset == 0 && item_len < self.room` を満たす場合に `ensure` と `while` ループを省略して `U::add_chunk` を 1 回だけ呼び出し、末尾の残余文字列（`next < text_len`）がある場合のみ `U::add_context` で `context[1]` を埋める（`room == 0` または `item_len >= room` は既存ループへ落ちる）。

### 4. 非継続かつ短絡正規化の直接キャッシュと 1 パス置換（A4）

[`LazyLayoutCache::nominal_glyph_parts`](../../crates/sofel-shape/src/buffer.rs#L1663-L1683) を切り出して `ascii_cmap` および `wide_cmap` の可変借用を `gdef_glyph_classes` と分離する。
[`normalize.rs`](../../crates/sofel-shape/src/normalize.rs#L493-L618) では `might_short_circuit_plan` と `#[inline(always)] fn normalize_short_cached` および `#[cold] #[inline(never)] pub(crate) fn normalize_from_done` を導入し、`HAS_CONTINUATIONS == 0` かつ短絡可能時に `Box::take()` とクロージャを介さず `buffer.lazy_cache` を直接使って `cold.glyph_index` を埋める。
[`shape.rs`](../../crates/sofel-shape/src/shape.rs#L953-L1256) では `finish_substitute_pre_glyphs` を共通化した上で、非サブフォント、非空、`lazy_cache` 対象、継続文字および `CGJ` なし、短絡可能、`plan.funcs().setup_masks.is_none()`、`!plan.fallback_mark_positioning`、かつ分数スラッシュ処理不要という全条件を満たす場合に [`substitute_pre_short_cached`](../../crates/sofel-shape/src/shape.rs#L1062-L1196) を実行し、`nominal_glyph_parts` 引き当てと同時に `codepoints[i]`、`digest`、`glyph_props`、`cold.lig_props = 0` を 1 パスで書き込む（未登録字の分解が必要な位置で打ち切った場合は `#[cold]` な `finish_substitute_pre_short_fallback` で `cold.glyph_index` へ退避し `normalize_from_done` 以降へ合流する）。

### 5. 既知サブテーブルの直接参照（A5a）と `props == 0` 隣接走査高速化（B4）

[`lazy_sub_hit_at`](../../crates/sofel-shape/src/layout/apply.rs#L3232-L3312) を切り出し、[`apply_lazy_subtables_with_win`](../../crates/sofel-shape/src/layout/apply.rs#L3505-L3566) で `list.is_some()` または `only.is_some()` のときに二重スライスを省いて `lc.subtables.get(sub_start.wrapping_add(from_pos))` から直接取得する。
[`scan_next_side`](../../crates/sofel-shape/src/layout/apply.rs#L1972-L1991) と [`scan_prev_side`](../../crates/sofel-shape/src/layout/apply.rs#L2026-L2039) では `!DEEP && props == 0 && !has_di` のときにループを省き、`soa.codepoints.get(from)` または `end.checked_sub(1)` から隣接グリフ 1 個を直接返す。
[`apply_by_rules`](../../crates/sofel-shape/src/layout/apply.rs#L2426-L2502) では `list.len <= 16` のときに 4 要素配列構築を省き、前後の要求ビット（`SIDE_NEXT0 | SIDE_NEXT1` と `SIDE_PREV0 | SIDE_PREV1`）ごとに `scan_next_side::<false>` または `scan_prev_side::<false>` を直接呼んでマスクを照合し、`list.len > 16` のときだけ `around(c, list.side_mask, true)` を呼ぶ。

## 実装しないこと

- `Digest::may_have` と `Digest::may_intersect` への `#[inline(always)]` と 3 ワード直接展開（B3）は、`fat` LTO 下で改善がなく冷経路命令数だけを増やしたため実装しない。
- `apply_marks` と `apply_pairs` への `#[inline(never)]` 付与および `apply_forward` での `c.buffer.len < 2` 分岐追加（A5 の残部）は、LTO インライン化を妨げて `WARM` と `COLD` 両方を後退させたため実装しない。
- `scan_next_side::<true>` と `scan_prev_side::<true>`（`DEEP == true`）への `props == 0 && !has_di` 重複展開（B4 原案）は、`NotoSansDuployan` のコード膨張と命令数増を招いたため実装しない。

## 不変条件

- I1: `skip_gpos_short` は `GPOS` の休止フックがなく温状態かつ `len <= 1` において、`len == 0` なら全例、また `len == 1` かつ `!TRACK_UNSAFE` なら全有効ルックアップの添字が `64` 未満で型 `1`、`7`、`8`（Extension `9` の解決先を含む）に該当しない場合のみ `true` を返して `ShapePlan::with_eager_lookups()` と同一出力を与え、`TRACK_UNSAFE == true`、添字 `>= 64`、単一位置調整系あり、およびフォント切替後は安全側へフォールバックする。
- I2: `tables_synced` はレイアウト状態変更時（`reset_tables`、`sync_gsub_only` での `gsub` 長変化、および `font_serial` 不一致時）に必ず無効化され、`set_glyph_class` を含む全経路で直前の `LazyLayoutCache` 所有フォントと異なるフォント（`with_eager_lookups()` 切替を含む）に対して古い `GDEF` クラスやテーブル長を再利用しない。
- I3: `Buffer::add_utf` の `len == 0 && item_offset == 0 && item_len < room` 単一塊経路と `Utf8::add_context` は、`room == 0`、`item_len == 0`、`item_len == room`、`item_offset > 0`、およびマルチバイトや不正バイト列を含む末尾文脈境界において既存の `while` 反復および `Utf8::next` と同一の `codepoints`、`clusters`、`context[1]`、および整形結果を与える。
- I4: `normalize_short_cached` と `substitute_pre_short_cached` は、`HAS_CONTINUATIONS` や `HAS_CGJ` がある場合、`setup_masks` や `fallback_mark_positioning` や分数スラッシュ処理が必要な場合、および未登録文字の分解により `done < len` となる場合のすべてで `ShapePlan::with_eager_lookups()` と同一出力を与える。
- I5: `apply_lazy_subtables_with_win` の `list` と `only` 直接添字参照は、複数サブテーブル規則および `Format 3` 文脈サブテーブルのすべてで `with_eager_lookups()` と同一の置換結果を与える（サブテーブル添字の範囲外は `lc.subtables.get` の `None` 分岐で安全に抑止する）。
- I6: `scan_next_side`、`scan_prev_side`、および `apply_by_rules` の `!deep` 分岐は、`props == 0` におけるデフォルト無視可能文字（`ZWNJ`）混在時、先頭および末尾境界、`list.len <= 16` の単一側および両側参照、ならびに `list.len > 16` の `DEEP` 規則集合のすべてで `with_eager_lookups()` と同一出力を与える。
- I7: `sofel-shape` は `#![no_std]`（`extern crate alloc` 範囲）、`#![forbid(unsafe_code)]`、`Font` と `ShapePlan` への内部可変性禁止（[ADR 0003](0003-crate-layers.md)）、温状態再利用バッファでのヒープ割り当て 0 回、ならびに `sofel-bench --once --filter "shaping"` 全 43 項目の HB 100% パリティを維持する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `GPOS` 型 `2`、`3`、`4`、`6`、および `9`（ならびに型 `1`、`7`、`8`）、`len` が `0`、`1`、および `2`、添字 `65`、`PRODUCE_UNSAFE_TO_CONCAT`、およびフォント切替 | `with_eager_lookups()` と出力および `flags` が一致 | I1 |
| 温状態フォント切替（遅延計画間および遅延から `with_eager_lookups()` への切替）と短文字列 `GSUB` | 古い `GDEF` クラスを混用せず `with_eager_lookups()` と一致 | I2 |
| `room == 0`、`item_len` が `0`、`31`、`32`、および `33`、オフセットあり、不正バイト混在 UTF-8 末尾文脈 | `with_eager_lookups()` と全出力一致 | I3 |
| 非 ASCII `Default`（`GDEF` ありとなし、範囲指定 feature、未登録合成文字 `é`、および `CGJ`）と `Arabic` | 部分短絡フォールバックを含め `with_eager_lookups()` と一致 | I4 |
| 複数サブテーブル `ChainContext` および `SequenceContextFormat3` | `list` と `only` 経路ともに `with_eager_lookups()` と一致 | I5 |
| `props == 0` の単一側、両側、`DEEP`（19 規則）、`ZWNJ`、およびバッファ両端入力 | `with_eager_lookups()` と全出力一致 | I6 |
| 温状態再利用ループ（A1、A2、A3、A4、A5a、B4 横断）と `sofel-bench --once` 43 項目 | ヒープ割り当て 0 回、HB 100% 一致（終了コード 0） | I7 |

## トレードオフ

- `LazyLayoutCache` に `gpos_len1_known: u64` と `gpos_len1_possible: u64` の 16 バイトおよび `tables_synced: bool`（既存 `bool` 隣接パディングに収容）が増えるが、バッファ単位の遅延構造体であり `Font` と `ShapePlan` は一切肥大しない。
- `gpos_len1_known` ビットセットは `GPOS` ルックアップ数 `64` 未満のみを高速判定し、64 個以上のルックアップを `map.lookups[GPOS]` に含むフォントの `len == 1` では保守的に `collect_present` へフォールバックする。
- `substitute_pre_short_cached` は `plan.funcs().setup_masks.is_none()` かつ `!plan.fallback_mark_positioning` かつ分数スラッシュ処理不要時に限定して 1 パス融合を行うため、`Arabic` や `Indic` など `setup_masks` を持つスクリプトは従来の 2 パス（閉包除去済みの `normalize_short_cached` と `finish_substitute_pre_glyphs`）で動作する。

## 結果

`impl/adr0471`（`37f0d6f0`、`adr0471-shape.tsv`）に対する最終 `fat` LTO 対計測（`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`、`shaping` 43 項目、計測時ロードアベレージ `5.39 11.33 20.11` → `5.21 10.47 19.34`）で次の結果を得た。

- 全 43 項目幾何平均: `cyc_delta=0.9851`（`-1.49%`）、`ins_delta=0.9848`（`-1.52%`）、対 HB 比 `cyc/HB = 0.3963 -> 0.3895`、`ins/HB = 0.4053 -> 0.3992`（`<= 0.50` は 24 項目、`> 0.50` は 19 項目）。
- 温状態 22 項目幾何平均: `cyc_delta=0.9707`（`-2.93%`）、`ins_delta=0.9721`（`-2.79%`）、対 HB 比 `cyc/HB = 0.5142 -> 0.4973`（温状態幾何平均が `0.50` 以下へ到達）、`ins/HB = 0.5422 -> 0.5270`。
- 初回（冷状態）21 項目幾何平均: `cyc_delta=1.0003`（`+0.03%`）、`ins_delta=0.9984`（`-0.16%`）、対 HB 比 `cyc/HB = 0.3016 -> 0.3016`、`ins/HB = 0.2988 -> 0.2983`。
- `cyc/HB <= 0.50` 達成への反転: `Mplus1p-Regular` `shaping ja-runs.txt` が `0.5033 -> 0.4674` へ到達した。

全 43 項目の結果（`scratch/adr0472-shape.tsv` と一致）は以下のとおりである。

| 対象 | 入力 | 基準命令数 → 試行命令数 | `cyc_delta` | `ins_delta` | 試行 `cyc/HB` | 試行 `ins/HB` |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `Roboto-Regular` | `shaping en-thelittleprince.txt` | `25,735,891 -> 24,364,654` | `0.9495` | `0.9467` | `0.4028` | `0.3693` |
| `Roboto-Regular` | `first shaping en-thelittleprince.txt` | `336,793 -> 336,776` | `0.9969` | `0.9999` | `0.3987` | `0.3577` |
| `Roboto-Regular` | `shaping en-words.txt` | `49,695,753 -> 48,743,334` | `0.9870` | `0.9808` | `0.4473` | `0.4827` |
| `Roboto-Regular` | `first shaping en-words.txt` | `120,159 -> 119,954` | `1.0078` | `0.9983` | `0.1555` | `0.1376` |
| `SourceSerifVariable-Roman` | `shaping react-dom.txt` | `350,392,314 -> 348,071,516` | `1.0017` | `0.9934` | `0.4380` | `0.3697` |
| `SourceSerifVariable-Roman` | `first shaping react-dom.txt` | `74,931 -> 74,883` | `1.0140` | `0.9994` | `0.3462` | `0.3086` |
| `NotoSansDevanagari-Regular` | `shaping hi-words.txt` | `166,560,076 -> 161,911,772` | `1.0142` | `0.9721` | `0.6957` | `0.7950` |
| `NotoSansDevanagari-Regular` | `first shaping hi-words.txt` | `211,285 -> 211,242` | `1.0111` | `0.9998` | `0.2936` | `0.3402` |
| `Amiri-Regular` | `shaping fa-thelittleprince.txt` | `226,672,145 -> 211,280,849` | `0.9223` | `0.9321` | `0.4083` | `0.5444` |
| `Amiri-Regular` | `first shaping fa-thelittleprince.txt` | `493,404 -> 493,064` | `1.0064` | `0.9993` | `0.7855` | `0.7511` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-thelittleprince.txt` | `511,181,013 -> 493,632,498` | `0.9678` | `0.9657` | `0.6509` | `0.8194` |
| `NotoNastaliqUrdu-Regular` | `first shaping fa-thelittleprince.txt` | `1,111,912 -> 1,111,204` | `0.9921` | `0.9994` | `0.0382` | `0.0551` |
| `NotoNastaliqUrdu-Regular` | `shaping fa-words.txt` | `533,769,242 -> 517,348,211` | `1.0232` | `0.9692` | `0.7226` | `0.7727` |
| `NotoNastaliqUrdu-Regular` | `first shaping fa-words.txt` | `558,396 -> 558,114` | `1.0044` | `0.9995` | `0.0187` | `0.0278` |
| `Gulzar-Regular` | `shaping fa-thelittleprince.txt` | `3,876,580,009 -> 3,855,660,219` | `1.0260` | `0.9946` | `0.3436` | `0.2936` |
| `Gulzar-Regular` | `first shaping fa-thelittleprince.txt` | `12,263,863 -> 12,231,766` | `1.0206` | `0.9974` | `0.6431` | `0.4872` |
| `Gulzar-Regular` | `shaping fa-words.txt` | `2,432,316,294 -> 2,412,125,937` | `0.8916` | `0.9917` | `0.3110` | `0.2664` |
| `Gulzar-Regular` | `first shaping fa-words.txt` | `4,832,774 -> 4,832,655` | `0.9982` | `1.0000` | `0.2207` | `0.2195` |
| `NotoSansDuployan-Regular` | `shaping duployan.txt` | `6,681,977,322 -> 6,584,953,386` | `0.9818` | `0.9855` | `0.2271` | `0.2506` |
| `NotoSansDuployan-Regular` | `first shaping duployan.txt` | `71,973,774 -> 70,352,980` | `0.9825` | `0.9775` | `0.7347` | `0.7361` |
| `Mplus1p-Regular` | `shaping ja-runs.txt` | `112,777,774 -> 107,173,812` | `0.9422` | `0.9503` | `0.4674` | `0.5958` |
| `Mplus1p-Regular` | `first shaping ja-runs.txt` | `66,312 -> 66,429` | `1.0008` | `1.0018` | `0.2933` | `0.2539` |
| `Mplus1p-Regular` | `shaping ja-runs.txt TTB` | `129,192,622 -> 123,504,312` | `0.9392` | `0.9560` | `0.4070` | `0.5358` |
| `Mplus1p-Regular` | `first shaping ja-runs.txt TTB` | `62,662 -> 62,713` | `0.9942` | `1.0008` | `0.4979` | `0.4588` |
| `extra/arabic` | `shaping role-default-und` | `15,960 -> 15,761` | `0.9958` | `0.9875` | `0.8614` | `0.9417` |
| `extra/arabic` | `first shaping role-default-und` | `189,369 -> 189,009` | `1.0007` | `0.9981` | `0.6880` | `0.6828` |
| `extra/devanagari` | `shaping role-default-und` | `17,470 -> 16,770` | `0.9443` | `0.9599` | `0.8966` | `0.8661` |
| `extra/devanagari` | `first shaping role-default-und` | `500,419 -> 500,173` | `0.9969` | `0.9995` | `0.0353` | `0.0340` |
| `extra/khmer` | `shaping role-default-und` | `8,716 -> 8,447` | `0.9630` | `0.9691` | `0.7962` | `0.7858` |
| `extra/khmer` | `first shaping role-default-und` | `207,453 -> 207,088` | `0.9981` | `0.9982` | `0.6000` | `0.6192` |
| `extra/myanmar` | `shaping role-default-und` | `14,867 -> 14,485` | `0.9801` | `0.9743` | `0.7251` | `0.8000` |
| `extra/myanmar` | `first shaping role-default-und` | `353,601 -> 353,675` | `1.0028` | `1.0002` | `0.4578` | `0.4405` |
| `extra/balinese` | `shaping role-default-und` | `13,079 -> 12,827` | `0.9970` | `0.9807` | `0.1568` | `0.1641` |
| `extra/balinese` | `first shaping role-default-und` | `466,787 -> 466,706` | `0.9928` | `0.9998` | `0.7105` | `0.7018` |
| `extra/hebrew` | `shaping role-default-und` | `12,019 -> 11,947` | `0.9921` | `0.9940` | `0.7749` | `0.8221` |
| `extra/hebrew` | `first shaping role-default-und` | `84,131 -> 84,150` | `0.9952` | `1.0002` | `0.5916` | `0.5804` |
| `extra/source-serif` | `shaping role-default-und` | `5,648 -> 5,475` | `0.9556` | `0.9694` | `0.6450` | `0.6889` |
| `extra/source-serif` | `first shaping role-default-und` | `161,859 -> 161,648` | `1.0063` | `0.9987` | `0.5388` | `0.4761` |
| `extra/source-han` | `shaping role-default-und TTB` | `2,408 -> 2,306` | `0.9377` | `0.9576` | `0.4132` | `0.5349` |
| `extra/source-han` | `first shaping role-default-und TTB` | `299,947 -> 299,504` | `0.9919` | `0.9985` | `0.7317` | `0.6838` |
| `extra/amstelvar` | `shaping role-default-und` | `4,260 -> 4,106` | `0.9614` | `0.9638` | `0.6952` | `0.7528` |
| `extra/amstelvar` | `first shaping role-default-und` | `31,510 -> 31,518` | `0.9940` | `1.0003` | `0.1965` | `0.2034` |
| `SourceSerifVariable-Roman` | `shaping react-dom.txt wght=500` | `381,594,270 -> 379,279,598` | `0.9950` | `0.9939` | `0.4328` | `0.3502` |

## テスト設計

1. 統合テスト [`adr0472_i1_gpos_len01_skip_types_extension_overflow_and_unsafe_flags`](../../crates/sofel-shape/tests/adr0472_fast_paths.rs#L113-L242) で、`GPOS` ルックアップ型 `2`、`3`、`4`、`6`、`9`（Extension `9` が型 `1` と `2` を包む場合、および添字 `65` を含む 66 ルックアップ。型 `5` は未収録）、`len` が `0`、`1`、および `2`、`PRODUCE_UNSAFE_TO_CONCAT`、ならびに温再利用バッファでのフォント切替について `ShapePlan::with_eager_lookups()` との一致を検証する（I1）。
2. 統合テスト [`adr0472_i2_tables_synced_swap_and_short_warm_gsub`](../../crates/sofel-shape/tests/adr0472_fast_paths.rs#L246-L359) で、遅延計画でのフォント間切替、遅延から `ShapePlan::with_eager_lookups()` への切替時における `set_glyph_class` 無効化、および温状態短文字列 `GSUB` の一致を検証する（I2）。
3. 統合テスト [`adr0472_i3_utf8_add_context_and_add_utf_boundaries`](../../crates/sofel-shape/tests/adr0472_fast_paths.rs#L362-L456) で、`room == 0`、`item_len` が `0`、`31`、`32`、および `33`、`item_offset > 0`、ならびにマルチバイトと不正バイト列混在の UTF-8 末尾文脈境界について `ShapePlan::with_eager_lookups()` との一致を検証する（I3）。
4. 統合テスト [`adr0472_i4_short_cached_normalize_and_fused_substitute_pre`](../../crates/sofel-shape/tests/adr0472_fast_paths.rs#L459-L549) で、非 ASCII `Default`（`GDEF` あり、なし、範囲指定 feature、未登録合成文字 `é` による `done < len` 部分短絡、`CGJ`）および `Arabic` について `ShapePlan::with_eager_lookups()` との一致を検証する（I4）。
5. 統合テスト [`adr0472_i5_i6_lazy_subtables_direct_and_props0_neighbor_fast_paths`](../../crates/sofel-shape/tests/adr0472_fast_paths.rs#L552-L649) で、`list` と `only`（`SequenceContextFormat3` と 19 規則 `DEEP` 規則集合）、`props == 0` の単一側および両側参照、`ZWNJ`、ならびにバッファ両端について `ShapePlan::with_eager_lookups()` との一致を検証する（I5、I6）。サブテーブル添字の範囲外入力は同テストに含まれない。
6. 割り当て計測テスト [`adr0472_i7_warm_fast_paths_zero_alloc`](../../crates/sofel-shape/tests/adr0472_zero_alloc.rs#L75-L142) で、A1、A2、A3、A4、A5a、および B4 を横断する温状態再利用ループがヒープ割り当て 0 回であることを検証する（I7）。
7. `sofel-bench --once --filter "shaping" --testdata target/testdata` で実フォント 43 項目の HB 100% パリティ（終了コード 0）を検証する（I7）。

## 受けいれ条件

- A1: テスト設計の統合テスト 6 件を含む `cargo +1.99 test -p sofel-shape` と `cargo +1.99 clippy -p sofel-shape --all-targets -- -D warnings` が失敗および警告ゼロで通過すること。
- A2: クリーン構成でビルドした `sofel-bench --once --filter "shaping" --testdata target/testdata` が終了コード 0（HB 100% 一致）で通過すること。
- A3: `fat` LTO 対計測（`CARGO_PROFILE_RELEASE_PANIC=abort`、`SOFEL_PAIRED_MS=250`）で `ALL` と `WARM` の `cyc_delta < 1.0000` かつ `ins_delta < 1.0000` を満たすこと。
- A4: `cargo +1.99 fmt --check`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`（`2428`）、および `adr-guard`（`check-status`、`check-numbers`、`links`）がすべて通過すること。

## 参考文献

- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0256: AOT シェーピング加速器、文脈 DFA、SoA バッファ、および遅延構築による HarfBuzz 比 0.50x 以下への高速化](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- [ADR 0408: 文字組みで、グリフごとの lookup と規則の控えを持ち、文字の対応の表を行をまたいで残す](0408-shaping-lookup-tables-and-persistent-nominal-glyph-cache.md)
- [ADR 0420: `PairCache` に Device 表付きペアを許可し非文脈 lookup の規則表経由を省く](0420-allow-device-pairs-in-pair-cache-and-bypass-rule-moves.md)
- [ADR 0452: 列走査、UTF-8 一括復号、文脈反復子遅延同期、および縦書き指標統合の最適化](0452-streamline-column-scan-utf8-context-sync-and-vertical-pass.md)
- [ADR 0461: `LazyParsedCache` 遅延初期化、多ワード `collect_words_into`、Indic トリガ短絡、`chain_rules` 添字キャッシュ、および冷経路 `hit_mask` 維持](0461-lazy-parsed-cache-multi-word-collect-indic-trigger-and-chain-set-cache.md)
- [ADR 0468: 温状態短文字列の直接ダイジェスト適用と would_substitute メモ化](0468-short-run-direct-digest-and-would-subst-memo.md)
- [ADR 0470: Indic 子音位置遅延、冷縦書き 1 パス、`MapBuilder` 特徴表再利用、および正規化段階 3 遅延出力](0470-indic-consonant-pos-deferral-cacheless-ttb-and-normalize-lazy-recompose.md)
- [ADR 0471: Cursive 逆方向 `IGNORE_FLAGS` 高速走査と `Kept::Cursive` キャッシュ](0471-cursive-prev-scan-and-kept-cursive-cache.md)
