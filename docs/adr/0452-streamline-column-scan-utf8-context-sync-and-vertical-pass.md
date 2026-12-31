# ADR 0452: 列走査、UTF-8 一括復号、文脈反復子遅延同期、および縦書き指標統合の最適化

Status: accepted-pending

## 文脈

[ADR 0435](0435-bypass-vertical-glyph-scratch-tag-skip-links-and-cache-lazy-subtables.md)、[ADR 0438](0438-deduplicate-cold-shaping-and-sanitize-lookups.md)、[ADR 0443](0443-streamline-warm-shaping-dispatch-buffer-pairs-and-vertical-cache.md)、[ADR 0447](0447-streamline-present-dispatch-skip-iters-and-cold-coverage.md)、および [ADR 0449](0449-streamline-shaping-skip-links-candidate-dispatch-and-cold-paths.md) を統合した `c1f1ef79` の Wave 7 記録（[Wave 5–7 ベンチマーク記録](../benchmarks/2026-12-31-hb-ft-2x-wave5-to-wave7.md)、`07bd0f2d`）において、全 43 件のシェーピング項目のうち多くが対 HarfBuzz（以下 HB）サイクル比 `0.50` 倍を超えている。
具体的には、その Wave 7 記録上の温状態では `SourceSerifVariable-Roman` の `react-dom.txt` が `0.508` 倍、`Roboto-Regular` の `en-words.txt` が `0.523` 倍、`Amiri-Regular` が `0.525` 倍、`Mplus1p-Regular` の縦書きが `0.528` 倍、`extra/source-han` の縦書きが `0.564` 倍、`Mplus1p-Regular` の横書きが `0.603` 倍、`NotoSansDuployan-Regular` が `0.622` 倍、`NotoNastaliqUrdu-Regular` の `fa-words.txt` と `fa-thelittleprince.txt` がともに `0.762` 倍、`NotoSansDevanagari-Regular` が `0.779` 倍、`extra/source-serif` が `0.809` 倍、`extra/hebrew` が `0.838` 倍、`extra/khmer` が `0.860` 倍、`extra/myanmar` が `0.869` 倍、`extra/amstelvar` が `0.875` 倍、`extra/devanagari` が `1.010` 倍、および `extra/arabic` が `1.058` 倍に位置している。
同 Wave 7 記録の冷状態でも `extra/myanmar` が `0.550` 倍、`Roboto-Regular` が `0.600` 倍、`extra/source-serif` が `0.640` 倍、`Gulzar-Regular` が `0.683` 倍、`Mplus1p-Regular` 縦書きが `0.725` 倍、`extra/hebrew` が `0.763` 倍、`extra/khmer` が `0.785` 倍、`extra/source-han` 縦書きが `0.933` 倍、`extra/arabic` が `0.960` 倍、`extra/balinese` が `0.963` 倍、`NotoSansDuployan-Regular` が `1.055` 倍、および `Amiri-Regular` が `1.106` 倍である。

本 ADR は、`unsafe` 禁止、`sofel-read` の `#![no_std]` とゼロ確保制約、再利用バッファのゼロ確保契約（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）、および HB との完全一致出力を保ったまま、基準コミット `c1f1ef79` のプロファイルで特定した列走査、テキスト取り込み、事前設定、文脈反復子同期、および縦書き指標の過剰コストを取り除く方針を定める。

## 調査した事項

以下の行番号は基準コミット `c1f1ef79`（およびソースコードが同一の `bf249793`）を指す。
`07bd0f2d`（`c1f1ef79` と Rust ソースコードが同一）の `fat` LTO バイナリ（`SOFEL_ONLY=1`）に対して macOS `sample` プロファイルを 8 項目（`SourceSerif react-dom`、`Roboto en-words`、`Amiri warm`、`Mplus1p TTB`、`extra/source-han TTB`、`extra/arabic`、`extra/devanagari`、および `Amiri cold`）で取得し、加えて `NotoSansDuployan`、`NotoSansDevanagari`、および `NotoNastaliqUrdu` を確認した結果、二つの層の構造的無駄を特定した。

第一に、`glyph_lookups::position`、`advance_to_next_match`、および `apply_known_pairs` の列走査と境界検査が温状態の最上位を占めている。
[`glyph_lookups::position`](../../crates/sofel-shape/src/layout/glyph_lookups.rs#L346) は長さ `8` 超で `as_chunks::<8>()` を走査したあと、`wrapping_mul(8)` で求めた添字から `column.get(skip..)?` で再スライスして先頭から再び探索するため、`Amiri warm` で `33.0%`（`wrapping_mul` `26.4%` と `map` `6.6%`）、`SourceSerif react-dom` で `13.3%` を費やしている。
加えて [`advance_to_next_match`](../../crates/sofel-shape/src/layout/apply.rs#L7200) は `c.buffer.idx >= c.buffer.len` であっても毎回 `lazy_cache` と `column` の確認へ入り、さらに `while j < len` ループ内で毎回 `lc.column.get(from..col_len)` を切り出すため、`extra/arabic` で `16.1%`、`NotoNastaliqUrdu` で `14.4%`、`extra/devanagari` で `7.2%` を占め、[`apply_known_pairs`](../../crates/sofel-shape/src/layout/apply.rs#L7393) と合わせて `Roboto en-words` でも `14.5%` の境界減算費を生んでいる。

第二に、非 ASCII UTF-8 取り込み、事前設定、文脈反復子初期化、および縦書き指標ループに反復固定費が残っている。
[`Buffer::add_utf`](../../crates/sofel-shape/src/buffer.rs#L2492) は非 ASCII 文字ごとに `text.get(next..end)`、[`Utf8::add_ascii`](../../crates/sofel-shape/src/utf.rs#L100) 呼出し、再度の `text.get(next..end)`、[`Utf8::next`](../../crates/sofel-shape/src/utf.rs#L122)、および `cps` と `clusters` の `get_mut` を繰り返すため、`Mplus1p TTB` で `16.2%`、`extra/source-han TTB` で `7.3%`（うち `get_mut` が `6.8%`）を占めている。
[`script_horizontal_direction`](../../crates/sofel-shape/src/props.rs#L76) は `&[u8; 4]` バイト列の照合が `Mplus1p TTB` で `3.2%` と `extra/source-han TTB` で `2.4%` を占め、[`substitute_pre`](../../crates/sofel-shape/src/shape.rs#L727) は非マークフォントでもループ内で `mark_index` と `mark_def` の分岐を抱えて `SourceSerif` で `9.2%` と `Roboto` で `11.2%` を占めている。
さらに [`ApplyContext::set_lookup_props`](../../crates/sofel-shape/src/layout/apply.rs#L570) は非文脈ルックアップでも毎回 `iter_context` に対して [`Iter::reset_props`](../../crates/sofel-shape/src/layout/apply.rs#L206) を実行して `Option<MatchFn>` の判定を行っており、`extra/arabic` で `4.2%`、`extra/devanagari` で `2.6%`、`NotoNastaliqUrdu` で `2.1%`、`Amiri warm` で `1.3%`、`Roboto` で `1.1%`（および `ApplyContext::new` `2.3%`）を費やしている。
縦書きでも [`ShapeFont::new`](../../crates/sofel-shape/src/font.rs#L610) と [`position`](../../crates/sofel-shape/src/shape.rs#L1044) 内の `ensure_advance_cache` が [`RecycledAdvanceCache::bind_vertical_if_present`](../../crates/sofel-shape/src/buffer.rs#L2205) 経由で `VerticalCache::bind` を二重に呼び（`extra/source-han TTB` で `2.6%`）、[`ShapeFont::v_advances`](../../crates/sofel-shape/src/font.rs#L780) と [`ShapeFont::v_origins`](../../crates/sofel-shape/src/font.rs#L828) が同じ `VerticalSlot` を 2 パスに分けて引いている（`Mplus1p TTB` で計 `5.6%`、`extra/source-han TTB` で計 `5.6%`）。

## 検討した選択肢

`Slots<T>` のバケット配列化（`Vec<[(u64, T); 2]>` への変更）も検討して実測したが、一次配置先が半減して衝突と負荷率の悪化を招き、`Roboto en-words` などの温状態サイクル数が増えたため採用しない。
同様に `ColdBufferUnique::hit_mask` への固定長スタック配列抽出および 3 段ピボット展開も実測したが、サブテーブル呼出しごとのスタック初期化とインライン展開による命令数増を招き、冷状態シェーピング項目（`Amiri`、`extra/balinese`、`extra/devanagari`、`extra/khmer`、`extra/source-han`）のサイクル数を増やしたため採用しない。
このため `Slots<T>` と `ColdBufferUnique::hit_mask` は基準の実装を保ち、列走査、UTF-8 一括復号、方向判定、前処理分岐、文脈反復子遅延同期、および縦書き指標統合だけを採用する。

## 実装すること

### 1. 列走査とペア適用ループの境界検査整理

[`glyph_lookups::position`](../../crates/sofel-shape/src/layout/glyph_lookups.rs#L346) では `column.first()` の即時返却に続いて `as_chunks::<4>()` の直接ループを使い、`(c[0] | c[1] | c[2] | c[3]) & bit != 0` が成立したブロックから再スライスなしで即座に一致位置を返す。
あわせて [`GlyphLookups::activate`](../../crates/sofel-shape/src/layout/glyph_lookups.rs#L51) に `words == 1` 専用の単一比較経路を置き、[`GlyphLookups::collect_word0_into`](../../crates/sofel-shape/src/layout/glyph_lookups.rs#L123) では `cp < 65536` の場合にページ添字を `2047` でマスクしてディレクトリ境界検査を省く。

[`advance_to_next_match`](../../crates/sofel-shape/src/layout/apply.rs#L7200) の冒頭に `if c.buffer.idx >= c.buffer.len { return false; }` を置き、`clean_col` スライスの取得を `while j < len` ループの外側へ括り出す。
[`apply_known_pairs`](../../crates/sofel-shape/src/layout/apply.rs#L7393) では `starts & bit == 0` 時に `j + 1` から `position` を検索し、`masks.get(j..=next)`、`cps.get(j..=next)`、および `clusters.get(j..=next)` によってペア単位の境界検査をまとめ、[`apply_pairs`](../../crates/sofel-shape/src/layout/apply.rs#L7501) でも `apply_known_pairs` の戻り後に `c.buffer.idx >= c.buffer.len` なら即座に終了する。

### 2. UTF-8 一括復号、方向判定、前処理分岐、文脈反復子遅延、および縦書き指標の統合

[`Utf`](../../crates/sofel-shape/src/utf.rs#L9) トレイトに `add_chunk(text, replacement, cps, clusters, base_cluster) -> (usize, usize)` を追加し、[`Buffer::add_utf`](../../crates/sofel-shape/src/buffer.rs#L2492) の内側ループから `Utf8::add_ascii` と 1 文字ごとのスライス再取得を取り除く。
`Utf8::add_chunk` は `dst_cp` と `dst_cl` を先頭で 1 度だけスライスし、先頭文字が ASCII なら連続 ASCII 区間を一括複写する前段ループと、残余の先頭から `decode_utf8_step` を呼んで 1 バイトから 4 バイトの文字および不正シーケンスの `replacement` 置換を書き込む後段ループの 2 段階走査で処理する。

[`script_horizontal_direction`](../../crates/sofel-shape/src/props.rs#L76) では `script.tag()` を `u32::from_be_bytes` へ変換して定数 `u32` タグと照合する。
[`substitute_pre`](../../crates/sofel-shape/src/shape.rs#L727) では `mark_index.is_none() && mark_def.is_none()` をグリフループ外へ括り出して非マークフォントの GDEF 分類ループを単純化し、[`Digest::add`](../../crates/sofel-shape/src/digest.rs#L33) の 3 語ループを展開する。

[`ApplyContext`](../../crates/sofel-shape/src/layout/apply.rs#L469) に `iter_context_synced: bool` を導入し、[`ApplyContext::new`](../../crates/sofel-shape/src/layout/apply.rs#L499) と [`ApplyContext::set_lookup_props`](../../crates/sofel-shape/src/layout/apply.rs#L570) で `iter_context` への毎ルックアップ初期化を省いて `Which::Context` 参照時にのみ同期する。
[`ApplyContext::set_glyph_class`](../../crates/sofel-shape/src/layout/apply.rs#L921) では `present.len() == 1` の場合に `fill_glyph_lookups` の判定と更新後に取得する `g.word(glyph, 0)` の結果を、`lc.present[0]` と GSUB の `lc.column[cur_idx]` の両方でそのまま使い回して 2 度目の `g.word(glyph, 0)` 参照を省く。

[`ShapeFont::new`](../../crates/sofel-shape/src/font.rs#L610) から重複している `bind_vertical_if_present` 呼出しを除き、[`position`](../../crates/sofel-shape/src/shape.rs#L1044) の縦書き高速経路では新設する `ShapeFont::v_advances_and_origins` によって `VerticalSlot` から `v_advance` と `(x_origin, y_origin)` を 1 パスで適用する。

## 実装しないこと

- `crates/sofel-subset/`（ADR 0451 対象）は変更しない。
- `crates/sofel-read/` の変更は行わず、`#![no_std]` とゼロ確保および `scripts/public-api.sh` の出力を維持する。
- `unsafe` コードの追加およびワークスペース lint の緩和は行わない。
- `Slots<T>` のバケット配列化および `ColdBufferUnique::hit_mask` のスタック配列展開は、退行を確認したため実装しない。

## 型とデータ構造

[`crates/sofel-shape/src/layout/apply.rs`](../../crates/sofel-shape/src/layout/apply.rs#L469) の `ApplyContext` は既存フィールドに加えて `iter_context_synced: bool` を保持し、`Which::Context` を取得またはリセットする内部ヘルパ `ensure_iter_context` で未同期時のみ `iter_context.reset_props(...)` を実行する。

[`crates/sofel-shape/src/buffer.rs`](../../crates/sofel-shape/src/buffer.rs) の `VerticalCache` には `v_metrics(glyph) -> Option<(i32, (i32, i32))>` を追加し、同一 `VerticalSlot` から `v_advance` と `(x_origin, y_origin)` を同時に返す。

## 不変条件

- **I1（列走査とペア適用ループの厳密等価性）**: `glyph_lookups::position` の 4 語走査、`GlyphLookups::activate` と `collect_word0_into` の単一語および BMP マスク分岐、ならびに `advance_to_next_match`、`apply_known_pairs`、と `apply_pairs` の走査整理は、空スライス、境界 4、8、9 要素、および `clean_tail` 境界を含む全入力で従来と同一の検索結果、クラスタ分割禁止フラグ、および位置調整を返す。
- **I2（UTF-8 一括復号、方向判定、文脈遅延同期、および縦書き統合の忠実性）**: `Utf::add_chunk`（ASCII 連続、2 から 4 バイト UTF-8、不正バイト、およびサロゲート境界を含む）、`script_horizontal_direction`、`substitute_pre`、`ApplyContext` の `iter_context_synced` 遅延同期（`recurse` の入れ子を含む）、`set_glyph_class` の `g.word(glyph, 0)` 再利用更新、ならびに `v_advances_and_origins` は、全境界入力で従来とビット単位に同一のバッファ列、フラグ、および位置を返す。
- **I3（温状態再利用および `sofel-read` のゼロ確保契約）**: 本変更後の温状態再利用シェーピング（横書き `pair`、縦書き `VORG`、および入れ子文脈置換を含む）は 2 回目以降のシェーピングでヒープ確保を行わない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空バッファおよび長さ 1、4、8、9、17 の `position` とペア列 | 従来と同一の最小添字、送り幅調整、および分割禁止フラグを返す | I1 |
| ASCII、2 から 4 バイト UTF-8、不正バイト混在、および空の `add_utf` | 従来の `codepoints` と `clusters` と一致する | I2 |
| 入れ子 `SequenceLookupRecord` を伴う `Context` と `ChainContext` | `iter_context` の遅延同期が `recurse` 前後で同一の照合位置とフラグを保つ | I2 |
| `VORG` または `vmtx` と `glyf` を持つ縦書き `ShapeFont` 連続実行 | 1 パスの `v_advances_and_origins` が従来の `v_advances` と `v_origins` と同じ位置を返す | I2 |
| 十分ウォームアップ済みの再利用 `UnicodeBuffer` と `ShapePlan` | 2 回目以降の `shape` 呼出しで `alloc` と `realloc` が 0 回である | I3 |

## 受けいれ条件

- **A1（全テストと HB パリティ完全一致）**: `cargo +1.99 test -p sofel-read -p sofel-shape` が全件通過し、`sofel-bench --once --filter "shaping"` で全 43 シェーピング項目の出力が HB と完全一致すること。
- **A2（静的検査と制約の維持）**: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-read -p sofel-shape --all-targets -- -D warnings`、`cargo +1.99 clippy --manifest-path bench/Cargo.toml --all-targets -- -D warnings`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（`0`）、および `RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` がすべて通過すること。
- **A3（`fat` LTO 対計測での改善と無退行）**: 同一対計測バイナリを用いた `c1f1ef79` との `SOFEL_PAIRED_MS=250` 全 43 `shaping` および `first shaping` 対計測（`adr0452-shape.tsv` の `ctrl_ratio` は Wave 7 非対記録とは別個に取得した同条件の `c1f1ef79` 基準値であり、たとえば `NotoNastaliqUrdu-Regular` の基準比は `0.792` と `0.764`）において、地理平均の対 HB サイクル比および命令数が改善し、有意な退行がないこと。なお `adr0452-shape.tsv` での `ins_delta > 1.0` は 4 件の微小誤差（`1.0003` から `1.0005`）のみであり、最大 `cyc_delta` の `extra/khmer`（`1.0273`）および `extra/arabic`（`1.0093`）でも命令数はそれぞれ `ins_delta 0.9954` と `0.9853` へ減少している。

## テスト設計

不変条件 `I1..I3` および受けいれ条件 `A1..A3` に対応し、単体テストと結合テストを組み合わせる。
単体テストでは、`crates/sofel-shape/src/layout/glyph_lookups.rs` の `adr0452_i1_position_boundary_lengths` が `position` の長さ `0..=40` と先頭と末尾の境界を、`crates/sofel-shape/src/utf.rs` の `adr0452_i2_utf8_add_chunk_matches_next` が `Utf8::add_chunk` と `Utf8::next` の全境界一致を直接検証する。
結合テストでは、`crates/sofel-shape/tests/adr0452_shaping_hotpaths.rs` の `adr0452_i1_pair_cache_and_column_scan_parity` が `I1` として `PairCache` ペア適用列の温冷一致を検証し、同ファイルの `adr0452_i2_utf8_chunk_mixed_and_invalid_bytes`、`adr0452_i2_iter_context_lazy_sync_across_recurse_and_single_lookups`、および `adr0452_i2_vertical_vorg_single_pass_matches_cold_and_short` が `I2` として混在および不正 UTF-8 取り込み、入れ子 `SequenceLookupRecord` 前後の `iter_context` 遅延同期、ならびに `VORG` 縦書き 1 パス適用の一致を検証する。
また `crates/sofel-shape/tests/adr0452_zero_alloc.rs` の `adr0452_i3_warm_pair_vorg_and_nested_context_zero_alloc` はカスタム `GlobalAlloc` を用いて `I3` の温状態再利用（横書き `pair`、縦書き `VORG`、および入れ子文脈置換）で 2 回目以降のヒープ確保 0 回を検証する。
一方、`clean_tail`、`GlyphLookups::activate`、`collect_word0_into` の BMP ページマスク、`script_horizontal_direction`、`substitute_pre`、`Digest::add`、および `set_glyph_class` は専用の `adr0452_*` テストを新設せず、既存の `sofel-shape` テスト群（`801` 件）および `A1` の `sofel-bench --once --filter "shaping"`（全 43 項目の HB 完全一致）ならびに `A2` と `A3` の実測によって退行と出力等価性を保証する。

## トレードオフ

`Utf8::add_chunk` と `substitute_pre` の非マーク分岐は関数内の分岐をわずかに増やすが、文字単位のスライス再取得と非マーク書体における毎グリフの表判定を省くため、温状態と冷状態の双方で命令数とサイクル数をともに抑えられる。
`ApplyContext` の `iter_context_synced` は文脈参照時に 1 ビットの同期確認を足すが、非文脈ルックアップでの無条件 `reset_props` を全て省けるため全体の固定費が下がる。

## 参考文献

- [`glyph_lookups.rs`](../../crates/sofel-shape/src/layout/glyph_lookups.rs)
- [`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs)
- [`utf.rs`](../../crates/sofel-shape/src/utf.rs)
- [`buffer.rs`](../../crates/sofel-shape/src/buffer.rs)
- [`props.rs`](../../crates/sofel-shape/src/props.rs)
- [`shape.rs`](../../crates/sofel-shape/src/shape.rs)
- [`font.rs`](../../crates/sofel-shape/src/font.rs)
- [`digest.rs`](../../crates/sofel-shape/src/digest.rs)
- [`2026-12-31-hb-ft-2x-wave5-to-wave7.md`](../benchmarks/2026-12-31-hb-ft-2x-wave5-to-wave7.md)
- HarfBuzz ソース（`src/hb-ot-layout.cc`、`src/hb-utf.hh`、`src/hb-ot-layout-common.hh`）
