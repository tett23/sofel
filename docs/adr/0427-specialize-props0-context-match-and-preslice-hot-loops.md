# ADR 0427: 無視条件なし文脈照合のループ外分岐とシェーピング高温走査の事前スライス化

Status: accepted-pending

## 文脈

[ADR 0425](0425-eliminate-rule-mask-copies-and-cache-chain-offsets.md) と [ADR 0426](0426-streamline-cold-shaping-scratch-and-sanitize.md) を取り込んだ後の `origin/main`（`897cad60`）でも、温かいシェーピングの多くが HarfBuzz 比 `0.50x` に届いていない。
リポジトリ外のセッション一時領域（`scratch/adr0426-cold-shape.tsv`）に残した fat LTO 計測では、サイクル比が `SourceSerifVariable-Roman` で `0.56x` から `0.58x`、`Roboto-Regular` で `0.53x` から `0.55x`、`NotoSansDevanagari-Regular` で `0.83x`、`NotoNastaliqUrdu-Regular` で `0.88x` から `0.93x`、`Gulzar-Regular` で `0.50x` から `0.56x`、`Mplus1p-Regular`（TTB）で `0.90x`、`extra/*` 群の多くで `0.88x` から `1.14x` に留まっている。

これらの経路では、文脈照合の内側ループにおける `MatchFn` の列挙分岐と `SoaColumns` の要素ごとの境界検査、ならびにバッファ長に対する事前走査と終端処理の要素ごとの `Option` 検査が命令数を押し上げている。
この ADR は、`unsafe` を一切追加せずに、`lookup_props == 0 && !has_di` の文脈照合、`iter_next_slow`、および `collect_word0`、`set_unicode_props_all`、`normalize_ascii_default`、`substitute_pre`、`propagate_flags` の走査を軽量化する方針を決める。

## 調査した事項

`origin/main`（`897cad60`）の実装を確認し、次の三点を確認した。

第一に、`crates/sofel-shape/src/layout/apply.rs` の `match_input`、`match_lookahead`、および `match_backtrack` は、`lookup_props == 0 && !has_di` の高速経路でも `1..count` または `0..count` の反復ごとに `iter_next_fast_props0` または `iter_prev_fast_props0` を呼び出している。
そのため、ループ内で不変な `MatchFn` のバリアント分岐、`LazyLayoutCache` のクラス表や文脈スロット表の解決、`GlyphArray` の幅判定と乗算、および `SoaColumns` の `codepoints.get` や `masks.get` や `syllables.get` の境界検査を毎反復でやり直している。
さらに `match_input` の `match_input_check_at` は、`first_lig_id == 0` のときに絶対に進まない `ligbase` 関連の型を毎回引数で引き回し、かつ `iter_next_slow` と `iter_prev` も `!has_default_ignorables` のときに起こり得ない `Skip::Maybe` の判定と `kept_soa` での無条件の `codepoint` 読み出しを行っている。

第二に、`crates/sofel-shape/src/layout/glyph_lookups.rs` の `GlyphLookups::collect_word0` は、1 文字ごとに `dir.get(page)`、`bits.get(idx)`、`known.get(p_idx)` の三つの境界検査と `out.push(b)` の容量確認を繰り返している。
加えて `crates/sofel-shape/src/layout/apply.rs` の `collect_present` は、`words == 1` のたびに `lc.column.clear()` と `reserve(len)` を行って `Vec::push` 経由で書き込んでいる。

第三に、`crates/sofel-shape/src/shape.rs` の `set_unicode_props_all`、`substitute_pre`、`propagate_flags`、および `crates/sofel-shape/src/normalize.rs` の `normalize_ascii_default` に要素単位の境界検査と重複走査が残っている。
`set_unicode_props_all` と `normalize_ascii_default` は `codepoint_at` や `set_mask_at` や `set_unicode_props_at` や `set_glyph_index_at` を 1 文字ごとに呼び、文字ごとの `get` 検査を通っている。
`substitute_pre` は `cps`、`gps`、`colds` を事前スライスしているものの、ループ内で毎回 `lc.gdef_glyph_props` を呼んで `gdef_glyph_classes` と `gdef_mark_attach` の `Option` 判定を繰り返している。
`propagate_flags` は `!TRACK_UNSAFE` で共有クラスタの有無を調べるために `clusters` を全件走査した後、再び `masks` または `for_each_group` で全件を走査している。

## 実装すること

### 1. `lookup_props == 0 && !has_di` の文脈照合特化と `iter_next_slow` 整理

`crates/sofel-shape/src/layout/apply.rs` の `match_input`、`match_lookahead`、および `match_backtrack` について、`lookup_props == 0 && !has_di` が成り立つ場合は専用の高速経路を呼び出す。
この高速経路では、`MatchFn` のバリアント分岐、`LazyLayoutCache::class_defs` の `ClassValues` 解決、文脈カバレッジのスロット配列解決、および幅 2 の `GlyphArray` チャンク化をループの外側へくくり出す。
さらに `match_input_props0_zero_lig` と `match_input_props0_lig` では `codepoints`、`masks`、`glyph_props`、`cold` を、`match_lookahead_props0_with` では `codepoints`、`masks` を、`match_backtrack_props0_with` では `out_soa` の `codepoints`、`masks`、`syllables` を必要な範囲へ一度だけスライスし、文字ごとの `Option` 境界検査をなくす。
エラー時の `unsafe_to` と `unsafe_from` の位置、ならびに `iter_input` と `iter_context` の `idx` と `data_pos` の最終状態は従来の実装と一致させる。

`match_input` では `first_lig_id == 0` の場合に `match_input_props0_zero_lig` で合字基底追跡（`LigBase` 判定と `out_soa` 遡及）を完全に省いた特化経路を用いる。
`first_lig_id != 0` の場合も `match_input_props0_lig` が `lookup_props == 0 && !has_di` により `out_soa` のスキップ走査（`may_skip_out_at`）を省き、`glyph_props` と `cold` だけから `lig_id` と `lig_comp` の一致判定および `lig_num_comps` の更新を行う。
`iter_next_slow` と `iter_prev` では、`end == 0` 判定をループ外へ出し、`kept_soa` では `gp & gprops::MARK != 0 && props & USE_MARK_FILTERING_SET != 0` の場合だけ `codepoint` を読む。
さらに `!has_default_ignorables` の場合は `may_skip_kept` と `Match::Skip` 再試行を省いた単一判定経路を通し、`has_default_ignorables` の場合も `may_skip_kept` で `uprops::IGNORABLE` を先に確認し、`it.matcher.is_none()` かつ `Skip::Maybe` のときは `mask` と `codepoint` の読み出しを省く。

### 2. `collect_word0` と `collect_present` の事前スライス化

`crates/sofel-shape/src/layout/glyph_lookups.rs` の `GlyphLookups` に、事前スライス済み出力バッファへ直接書き込む `collect_word0_into(&self, cps: &[u32], out: &mut [u64], all: &mut u64) -> Option<(usize, u32)>` を追加する。
`collect_word0_into` と既存の `collect_word0` はともに、`self.dir.first_chunk::<DIR>()` で固定長ディレクトリ配列を取得し、`self.bits.as_chunks::<PAGE>()` と `self.known` を共通のページ数で事前に切り出すことで、1 文字ごとの境界検査を減らす。

`crates/sofel-shape/src/layout/apply.rs` の `collect_present`（`words == 1` 経路）は、`col` の長さが `len` 未満のときだけ `col.resize(len, 0)` で不足分を伸ばし、残りスライスを `collect_word0_into` へ渡して `Vec::push` の容量判定と先頭ゼロ埋めを省き、終了時に `col.truncate(len)` で長さを合わせる。

### 3. `shape.rs` と `normalize.rs` の事前スライス化と GDEF 判定くくり出し

`crates/sofel-shape/src/shape.rs` の `set_unicode_props_all` は `codepoints`、`masks`、`unicode_props` を、`crates/sofel-shape/src/normalize.rs` の `normalize_ascii_default` は `codepoints`、`cold`、`unicode_props` をループ前に対象長へ一度だけスライスする。
これにより `set_unicode_props_all` の ASCII 前置ループと `normalize_ascii_default` の既知 ASCII ループで要素ごとの `Option` 境界検査を省き、`set_unicode_props_all` の非 ASCII 経路はスライス後の `.get()` と `.get_mut()` に留める。
`normalize.rs` には `compute_unicode_props` ヘルパを切り出して `set_unicode_props_soa` と共有する。

`substitute_pre` では `gdef` と `LazyLayoutCache` のクラス索引およびマーク付着クラス索引の解決をループの外へ出し、事前スライスしたループ内では解決済みの索引または表を直接参照する。
`propagate_flags` では `clusters` と `masks` を先頭で一度だけスライスし、`!TRACK_UNSAFE` の非共有クラスタ検査では従来の `clusters.iter().zip(next).fold(...)` と `masks` 走査を維持する。
共有クラスタまたは `TRACK_UNSAFE` の区間では `for_each_group` をやめ、事前スライス済み `clusters` と `masks` の `.get()` と `.get_mut()` でクラスタ単位の集約と反映を直接進める。

### 文書

計測結果でパリティと改善を確認した後、`docs/specifications/shaping.md` のシェーピング最適化の説明へ本 ADR の内容を追記する。

## 実装しないこと

- `unsafe` コードの追加、および `Cargo.toml` のワークスペース lint（`unsafe_code = "forbid"`、`indexing_slicing = "deny"` など）の緩和。
- `sofel-shape` の公開 API、`GlyphInfo` や `GlyphPosition` のレイアウト、および `ShapePlan` と `LazyLayoutCache` のキャッシュ上限や無効化規則の変更。
- 既存の冷たい経路のしきい値（`LAZY_DIGEST_THRESHOLD` と `WARM_RUN`）の変更。
- `ApplyContext` への大型キャッシュ領域の再追加（[ADR 0420](0420-allow-device-pairs-in-pair-cache-and-bypass-rule-moves.md) で削除した `memmove` を戻さない）。

## 型とデータ構造

公開型および `ApplyContext` と `LazyLayoutCache` の構造体定義は変更しない。
`crates/sofel-shape/src/layout/glyph_lookups.rs` の `GlyphLookups` に `pub(crate) fn collect_word0_into` を追加し、`crates/sofel-shape/src/normalize.rs` に `pub(crate) fn compute_unicode_props` を追加し、`crates/sofel-shape/src/layout/apply.rs` に `lookup_props == 0 && !has_di` 用の非公開ヘルパ群を追加する。

## 不変条件

- I1: `lookup_props == 0 && !has_di` に特化した `match_input`、`match_lookahead`、`match_backtrack`、および `first_lig_id == 0` 経路は、任意の `MatchFn`（`Always`、`Glyph`、`Class`、`ChainedClass`、`Coverage`、`PreindexedCoverage`、`LazyCoverage`、および幅 2 と幅 3）、`per_syllable` 区切り、合字の `lig_id` と `lig_comp` 混在、短尺や空のバッファ、および失敗時の `unsafe_to` と `unsafe_from` 境界について、従来の一般経路と一致する。
- I2: 整理後の `iter_next_slow` と `iter_prev`（`kept_soa`、`may_skip_kept`、および `iter_match_kept`）は、`lookup_props != 0`、`USE_MARK_FILTERING_SET`、`MARK_ATTACHMENT_TYPE_MASK`、および既定無視文字（ZWJ、ZWNJ、隠し文字、通常無視文字）の有無について従来の結果と一致する。
- I3: `collect_word0_into` と `collect_present` のスライス書き込み経路は、既知グリフのみ、未知グリフ混在、ディレクトリ範囲外（`gid >= 65536`）、複数語（`words > 1`）、およびバッファ再利用時の長さ増減（短尺から長尺、長尺から短尺）において、`lc.column` と `lc.present` を従来とビット単位で一致させる。
- I4: 事前スライス化と GDEF 索引くくり出し後の `set_unicode_props_all`、`normalize_ascii_default`、`substitute_pre`、および `propagate_flags` は、空列、純 ASCII、非 ASCII と結合記号と ZWJ と分数スラッシュ混在、GDEF クラスとマーク付着クラス有無、および単一クラスタと共有クラスタ混在（`TRACK_UNSAFE` 有無と `PRODUCE_SAFE_TO_INSERT_TATWEEL` 有無）について従来の出力、`GlyphFlags`、および `scratch_flags` と一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空、1 文字、`lookup_props == 0` と非ゼロ、`has_di == true` と `false`、合字後続マークを含む文脈規則 | 特化経路と一般経路で成否、`total_component_count`、および `UNSAFE_TO_*` 境界が一致する | I1, I2 |
| 既知グリフ、未知グリフ、`gid >= 65536`、および長尺から短尺を経て再び長尺になる再利用バッファ | `collect_word0_into` と `collect_present` が従来の `lc.column` と `lc.present` と一致する | I3 |
| 純 ASCII、非 ASCII（ZWJ と分数スラッシュと結合記号）、GDEF 有無、および共有クラスタを含む `shape` | 出力グリフ、位置、`GlyphFlags`、および `scratch_flags` が従来と一致する | I4 |

## 受けいれ条件

- A1: 「テスト設計」の試験と、`sofel-shape` の既存試験がすべて通る。
- A2: `CARGO_INCREMENTAL=0 cargo +1.99 test -p sofel-shape`、`cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-shape --all-targets -- -D warnings`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（出力 `0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `adr-guard` の全検査が通る。
- A3: `fat` LTO の `sofel-bench` で `--once --testdata target/testdata` パリティ（終了コード `0`）を確認し、`shaping` 項目で退行なくサイクルまたは命令数の明確な改善を確認する。

## テスト設計

- I1、I2: `crates/sofel-shape/tests/adr0427_shaping_hotspots.rs` を新設し、`adr0427_i1_i2_context_match_props0_di_and_lig_parity` で `lookup_props == 0` と非ゼロ、`HAS_DEFAULT_IGNORABLES` の有無、合字生成後の `lig_id` と `lig_comp` 一致と不一致、幅 2（`u16`）の文脈照合、および空と短尺バッファのパリティを検証する。
- I3: `crates/sofel-shape/src/layout/glyph_lookups.rs` に `adr0427_i3_collect_word0_into_matches_collect_word0` を追加し、空、既知と未知混在、`gid >= 65536`、および非ゼロ開始位置を含む `collect_word0_into` の一致を検証する（あわせて `crates/sofel-shape/tests/adr0427_shaping_hotspots.rs` の `adr0427_i3_reused_buffer_collect_present_length_transitions` で長尺から短尺を経て再び長尺になるバッファ再利用時の出力一致を検証する）。
- I4: `crates/sofel-shape/tests/adr0427_shaping_hotspots.rs` の `adr0427_i4_presliced_props_gdef_and_propagate_flags_parity` で、純 ASCII、非 ASCII（ZWJ、結合記号、分数スラッシュ `U+2044`）、GDEF クラスとマーク付着クラス有無、および共有クラスタ（`PRODUCE_UNSAFE_TO_CONCAT` と `PRODUCE_SAFE_TO_INSERT_TATWEEL` 有無）における出力と `GlyphFlags` 一致を検証する。

## トレードオフ

- `match_input`、`match_lookahead`、および `match_backtrack` の `lookup_props == 0 && !has_di` 経路で `MatchFn` ごとにループを特化するためコード量はわずかに増えるが、`first_lig_id == 0` の内側ループだけを簡潔に展開して命令キャッシュへの負荷を抑える。
- `collect_present` が `lc.column` の前回要素を保持したまま `len` まで上書きし末尾を切り詰めるため、使用済み容量が前回長から縮まないが、すでに再利用バッファとして維持されていた容量そのものなので追加の確保はない。

## 参考文献

- [ADR 0408](0408-shaping-lookup-tables-and-persistent-nominal-glyph-cache.md)
- [ADR 0420](0420-allow-device-pairs-in-pair-cache-and-bypass-rule-moves.md)
- [ADR 0425](0425-eliminate-rule-mask-copies-and-cache-chain-offsets.md)
- [ADR 0426](0426-streamline-cold-shaping-scratch-and-sanitize.md)
