# ADR 0449: スキップ機構、候補索引ディスパッチ、シラブル確定、および冷間重複排除の構造的整理

Status: accepted-pending

## 文脈

[ADR 0438](0438-deduplicate-cold-shaping-and-sanitize-lookups.md)、[ADR 0443](0443-streamline-warm-shaping-dispatch-buffer-pairs-and-vertical-cache.md)、および [ADR 0447](0447-streamline-present-dispatch-skip-iters-and-cold-coverage.md) の統合を終えた `origin/main`（`3971fe92`）では、全 `shaping` 項目および全 `first shaping` 項目 43 件のうち 30 件が対 HarfBuzz（以下 HB）サイクル比 `0.50` 倍を超えている。
`3971fe92` の `fat` LTO 構成（`adr0447-shape.tsv` の `head` 系列）における温状態の最上位は `extra/devanagari` の `1.123` 倍（`3,824` 対 `3,406` サイクル、`20,614` 命令）および `extra/arabic` の `1.122` 倍（`3,377` 対 `3,009` サイクル、`19,684` 命令）であり、続いて `extra/khmer` `0.876` 倍、`extra/myanmar` `0.873` 倍、`extra/hebrew` `0.853` 倍、`extra/amstelvar` `0.853` 倍、`NotoNastaliqUrdu-Regular` の `fa-words.txt` `0.829` 倍と `fa-thelittleprince.txt` `0.812` 倍、`NotoSansDevanagari-Regular` `0.822` 倍、`extra/source-serif` `0.807` 倍、`NotoSansDuployan-Regular` `0.721` 倍、`Mplus1p-Regular` LTR `0.628` 倍と TTB `0.523` 倍、`extra/source-han` TTB `0.594` 倍、`Amiri-Regular` `0.529` 倍、`Roboto-Regular` `0.525` 倍、`Gulzar-Regular` `0.522` 倍、および `SourceSerifVariable-Roman` `0.519` 倍が並ぶ。
冷状態 `first shaping` でも `NotoSansDuployan-Regular` が `1.242` 倍（`24,469,865` 対 `19,704,992` サイクル、`114,348,387` 命令）、`Amiri-Regular` が `1.208` 倍（`140,764` 対 `116,528` サイクル、`749,824` 命令）、`extra/balinese` が `0.970` 倍、`extra/arabic` が `0.969` 倍、`extra/source-han` TTB が `0.940` 倍を占める。

本 ADR は、`unsafe` 禁止、`sofel-read` の `#![no_std]` およびゼロ確保制約、再利用バッファのゼロ確保契約（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）、ならびに HB との完全一致出力を保ったまま、HB と比べて残存している四つの構造的過剰コストを取り除く方針を定める。

## 調査した事項

以下の行番号は基準コミット `3971fe92` を指す。
`3971fe92` の `fat` LTO バイナリと HB ソースの対応実装を比較しながら macOS `sample` プロファイルを取得した結果、四つの構造的原因を確認した。

第一に、文脈一致におけるスキップ機構と反復子のフォールバック条件が過剰である。
HB の `skipping_iterator_t`（`src/hb-ot-layout-gsubgpos.hh:946`）および `match_input`、`match_backtrack`、`match_lookahead`（同 `:1940`、`:2199`、`:2238`）は、`MarkFilteringSet` や `HAS_DEFAULT_IGNORABLES` の有無にかかわらずテンプレート展開された単一の走査器を駆動する。
対して本リポジトリの [`match_input`](../../crates/sofel-shape/src/layout/apply.rs#L4060)、[`match_backtrack`](../../crates/sofel-shape/src/layout/apply.rs#L4250)、および [`match_lookahead`](../../crates/sofel-shape/src/layout/apply.rs#L4325) は `!has_di && lprops & !IGNORE_FLAGS == 0` の場合しか [`with_props0_matcher!`](../../crates/sofel-shape/src/layout/apply.rs#L3770) を通さず、ZWJ を含む `extra/devanagari` や `MarkFilteringSet` を `101` 個持つ `NotoSansDuployan` では [`iter_next`](../../crates/sofel-shape/src/layout/apply.rs#L783) および [`iter_prev`](../../crates/sofel-shape/src/layout/apply.rs#L811) の汎用クロージャ経路へ毎回脱落する。
さらに [`SkipLinks`](../../crates/sofel-shape/src/layout/skip_links.rs#L99) は固定枠 [`SLOTS = 8`](../../crates/sofel-shape/src/layout/skip_links.rs#L12) しか持たないため、`NotoSansDuployan` で `slot` スラッシングを起こし、`Duployan` 温状態で `iter_prev` が `293` 標本および `iter_prev0` が `101` 標本、`Duployan` 冷状態では加えて [`CoverageArray::get`](../../crates/sofel-read/src/layout/context.rs#L163) が `172` 標本を占めている。

第二に、候補索引で得たカバレッジ索引を適用段で破棄している。
[`Candidates`](../../crates/sofel-shape/src/layout/glyph_lookups.rs#L274) は [`CandidateKind::Other`](../../crates/sofel-shape/src/layout/glyph_lookups.rs#L257) の `value` へすでに解決済みの `coverage_index` を保持しているにもかかわらず、[`apply_lazy_subtables`](../../crates/sofel-shape/src/layout/apply.rs#L3002) は `CandidateKind::Single` 以外では `one.value` を捨てて [`next_lazy_sub_hit`](../../crates/sofel-shape/src/layout/apply.rs#L2803) へ進み、[`apply_lazy_other_gsub`](../../crates/sofel-shape/src/layout/apply.rs#L3189) と [`apply_lazy_other_gpos`](../../crates/sofel-shape/src/layout/apply.rs#L3251) が `LazyParsedCache` の `4,352` バイト枠初期化と [`gsub::apply`](../../crates/sofel-shape/src/layout/gsub.rs#L20) および [`gpos::apply`](../../crates/sofel-shape/src/layout/gpos.rs#L545) 内の `coverage.get` 再二分探索をやり直す。
この二重処理は `extra/arabic` で `Coverage::get` `98` 標本と `apply_lazy_subtables` `81` 標本および `apply_lazy_other_gsub` `40` 標本を生み、`extra/hebrew`、`extra/source-serif`、`extra/amstelvar`、および `NotoNastaliqUrdu` でも `MarkBase` や `PairPos` の再探索を生んでいる。
また [`apply_sequence`](../../crates/sofel-shape/src/layout/gsub.rs#L206) の分割伸長呼び出しと [`set_glyph_class`](../../crates/sofel-shape/src/layout/apply.rs#L921) の条件分岐が短列の適用費を押し上げている。

第三に、指示系シラブル検出の毎行確保と周囲の短ループ固定費が積み上がっている。
[`indic::find_syllables`](../../crates/sofel-shape/src/shapers/indic.rs#L425)、[`khmer::find_syllables`](../../crates/sofel-shape/src/shapers/khmer.rs#L134)、および [`use_::find_syllables`](../../crates/sofel-shape/src/shapers/use_.rs#L277) は毎回のシェーピングで `Vec` をヒープ確保して破棄し（`extra/devanagari` で解放関数 `_xzm_free_tc` が表出）、[`update_consonant_positions`](../../crates/sofel-shape/src/shapers/indic.rs#L456) は行ごとに `lookup_would_substitute` を再実行してサブテーブル解析を繰り返す（HB の `src/hb-ot-shaper-indic.cc:437` 相当の `indic_plan` 相当結果がキャッシュされていない）。
さらに [`read_rule_match`](../../crates/sofel-shape/src/layout/apply.rs#L2429) の `ClassDef::new` 再生成、[`apply_map`](../../crates/sofel-shape/src/layout/apply.rs#L8170) の GSUB と GPOS 双方での `make_room` 二重実行、[`position`](../../crates/sofel-shape/src/layout/glyph_lookups.rs#L346) の短列時 8 語チャンク化、[`rotate_right`](../../crates/sofel-shape/src/buffer.rs#L485) の短スライス時 `_platform_memmove` 呼び出し、[`bind`](../../crates/sofel-shape/src/buffer.rs#L2135) の空スライス `_platform_memcmp` 比較、[`sync_with_links`](../../crates/sofel-shape/src/buffer.rs#L2678) の非ゼロ時処理への無条件呼び出し、[`Utf8::add_ascii`](../../crates/sofel-shape/src/utf.rs#L52) と [`Utf8::next`](../../crates/sofel-shape/src/utf.rs#L71) の非 ASCII 1 文字ごとの境界検査、ならびに [`script_horizontal_direction`](../../crates/sofel-shape/src/props.rs#L75) の 37 分岐照合が `Mplus1p` と `devanagari` と `khmer` の基本費を占めている。

第四に、冷間経路でユニークグリフ集合をルックアップごとに再構築している。
`Amiri first shaping` では [`apply_cold_gsub_lookup`](../../crates/sofel-shape/src/layout/apply.rs#L8016)（`137` 標本）、[`ColdUnique::hit_mask`](../../crates/sofel-shape/src/layout/apply.rs#L7548)（`187` 標本）、および `ColdGlyphs::Direct` 由来の `Coverage::get`（`111` 標本）が全体の約 3 割を占める。
`Amiri` は GSUB の `208` ルックアップ中 `186` 件と GPOS の `75` ルックアップ中 `50` 件が単一サブテーブルであり、現行の [`ColdGlyphs::from_active`](../../crates/sofel-shape/src/layout/apply.rs#L7652) は単一サブテーブルで重複グリフを含む全位置へ `Coverage::get` を直接呼び、複数サブテーブルでは毎回 [`ColdUnique::populate`](../../crates/sofel-shape/src/layout/apply.rs#L7512) で配列重複排除をやり直している。

## 検討した選択肢

冷状態 `Amiri` や `Duployan` を高速化するためにロード時へ GSUB と GPOS の全サブテーブル探索構造を先行生成する案も考えられる。
しかし本プロジェクトが対象とする極短文の `first shaping` 項目群（`Amiri`、`NotoNastaliqUrdu`、`extra/devanagari`）では、使用されないルックアップの前処理コストが HB の `hb_ot_layout_substitute_lookup`（`src/hb-ot-layout.cc:2138`）より大幅に遅くなるため採らない。
そのため、温状態の既存 `LazyLayoutCache` と `Candidates` および冷状態のオンデマンド適用骨格を維持したまま、重複排除と事前解決値の受け渡しおよびスキップ機構の統合で四領域の無駄を同時に削る案を採択する。

## 実装すること

### 1. `SkipLinks` の適応拡張、汎用文脈高速一致、および `CoverageArray::get` のインライン化

[`SkipLinks`](../../crates/sofel-shape/src/layout/skip_links.rs#L99) は固定 8 枠 `[Slot; 8]` を初期確保ゼロの標準経路として保ちつつ、9 種類目以降の `lookup_props` が現れた場合のみヒープ上の `overflow: Option<Box<OverflowTable>>`（固定 8 枠と超過分 `OVERFLOW_SLOTS: usize = 120` 枠を合わせて最大 `128` 枠まで）へ拡張し、1 エントリの `last_props` ヒントおよび `used_bits: [u64; 2]` による世代巻き戻しリセットを備える。
`reset()` では `overflow` と各 `Slot` の `back` と `fore` バッファを解放せず再利用する。
また [`match_input`](../../crates/sofel-shape/src/layout/apply.rs#L4060)、[`match_backtrack`](../../crates/sofel-shape/src/layout/apply.rs#L4250)、および [`match_lookahead`](../../crates/sofel-shape/src/layout/apply.rs#L4325) は、`MarkFilteringSet` のページ参照を事前に解決して不変参照で保持し、`with_props0_matcher!` マクロ内で `HAS_DEFAULT_IGNORABLES` および任意 `lookup_props`（`MarkAttachmentType` と `MarkFilteringSet` を含む）を直接駆動する `match_input_general_with`、`match_backtrack_general_with`、および `match_lookahead_general_with` へ接続する（`match_input` は `first_lig_id == 0` のときに限り `match_input_general_with` へ入り、`first_lig_id != 0` かつ `lprops & !IGNORE_FLAGS != 0` の場合は `has_di` の有無にかかわらず従来どおり `iter_next` を用いる）。
あわせて [`CoverageArray::get`](../../crates/sofel-read/src/layout/context.rs#L163) へ `#[inline(always)]` と 2 バイト幅オフセット直読み高速経路を導入する。

### 2. `Candidate.value` の適用段引き回しと `apply_sequence` および `set_glyph_class` の簡素化

[`apply_lazy_subtables`](../../crates/sofel-shape/src/layout/apply.rs#L3002) から [`next_lazy_sub_hit`](../../crates/sofel-shape/src/layout/apply.rs#L2803)、[`apply_lazy_other_gsub`](../../crates/sofel-shape/src/layout/apply.rs#L3189)、および [`apply_lazy_other_gpos`](../../crates/sofel-shape/src/layout/apply.rs#L3251) へ解決済みカバレッジ索引 `cov_index: Option<u32>`（`CandidateKind::Other` の `one.value`）および既カバーフラグを引き渡す。
非文脈サブテーブル（`SingleDelta`、`SingleList`、`Multiple`、`Alternate`、`Ligature`、`ReverseChainSingle`、`SinglePos`、`PairPos`、`Cursive`、`MarkBase`、`MarkLig`、`MarkMark`）で `meta.raw_slice` が有効かつ `cov_index` が確定しているときは、`LazyParsedCache`（`4,352` バイト枠）を触れずに直接生スライスを解釈し、内部の `coverage.get` を省略する。
`Context` および `ChainContext` でも `cov_index` により先頭入力カバレッジ確定済みとして `apply_context_cold` および `apply_chain_context_cold` 相当経路へ分岐する。
あわせて [`gsub::apply_sequence`](../../crates/sofel-shape/src/layout/gsub.rs#L206) の配列伸長と [`set_glyph_class`](../../crates/sofel-shape/src/layout/apply.rs#L921) の分岐順序を整理する。

### 3. シラブル検出のゼロ確保化、前置判定キャッシュ、および短ループ固定費削減

[`indic::find_syllables`](../../crates/sofel-shape/src/shapers/indic.rs#L425)、[`khmer::find_syllables`](../../crates/sofel-shape/src/shapers/khmer.rs#L134)、および [`use_::find_syllables`](../../crates/sofel-shape/src/shapers/use_.rs#L277) から `Vec` 確保を取り除く。
`indic` と `khmer` は `buffer.soa` を直接読み、固定長状態走査のみでシラブル境界を確定する。
`use_` は長さ `64` 以下の入力をスタック配列で処理し、`64` 超時のみ `Buffer` に付属するスクラッチバッファを再利用する。
また [`indic::update_consonant_positions`](../../crates/sofel-shape/src/shapers/indic.rs#L456) の `lookup_would_substitute` 判定結果と操作予算消費量 `(pos, ops_cost)` を `LazyLayoutCache` へキャッシュし、`initial_reordering` での重複走査を除く。
さらに以下の定数固定費を削減する。

- [`read_rule_match`](../../crates/sofel-shape/src/layout/apply.rs#L2429): `bt_cd_idx`、`in_cd_idx`、および `la_cd_idx` が `LazyLayoutCache::class_defs` に保持済みのときは `ClassDef::new` の再構築を省略する。
- [`apply_map`](../../crates/sofel-shape/src/layout/apply.rs#L8170): `lc.candidates.make_room()` と `lc.rules.make_room()` の呼び出しを行頭（GSUB 時、または GSUB が無ければ GPOS 時）の 1 回へまとめる。
- [`position`](../../crates/sofel-shape/src/layout/glyph_lookups.rs#L346): 列長が `8` 以下の場合は `as_chunks::<8>()` を通さず直接走査する。
- [`rotate_right`](../../crates/sofel-shape/src/buffer.rs#L485): スライス長が `SHORT_ROTATION`（`16`）以下かつ `k == 1` の場合は `copy_within` を呼ばずレジスタ回転を行う。
- [`VerticalCache::bind`](../../crates/sofel-shape/src/buffer.rs#L2030)、[`RecycledAdvanceCache::bind`](../../crates/sofel-shape/src/buffer.rs#L2135)、および `sync_gdef_var`: `coords` と既存の空配列がともに空のときは `_platform_memcmp` となるスライス等価比較を避ける。
- [`sync_with_links`](../../crates/sofel-shape/src/buffer.rs#L2678): `!reset_links` の高速経路をインライン化する。
- [`Utf8::add_ascii`](../../crates/sofel-shape/src/utf.rs#L52) と [`Utf8::next`](../../crates/sofel-shape/src/utf.rs#L71): 先頭バイトの ASCII 判定とスライスパターン一致により境界検査を減らす。
- [`script_horizontal_direction`](../../crates/sofel-shape/src/props.rs#L75): `Latin`、`Common`、`Inherited`、`Han`、`Hiragana`、`Katakana`、`Hangul` などの高頻度 LTR スクリプトを早期分岐する。

### 4. 冷間バッファユニークキャッシュと小規模カバレッジ照合の簡素化

[`apply_map_fallback`](../../crates/sofel-shape/src/layout/apply.rs#L8226) に最大 32 グリフのスタック完結型バッファ単位重複排除 `ColdBufferUnique` を導入し、GSUB 置換やバッファ長変化がない限りルックアップ間の重複排除計算を共有する。
[`ColdGlyphs::from_active`](../../crates/sofel-shape/src/layout/apply.rs#L7652) は `num_subtables <= 1` かつ既構築の重複排除集合がまだ無効（`!valid`）な場合は従来どおり `Direct` を選び、複数サブテーブル経由などで既に `valid` な集合を保持している場合のみ単一サブテーブルでも `ColdBufferUnique` を再利用する。
また `ColdBufferUnique::hit_mask`（旧 [`ColdUnique::hit_mask`](../../crates/sofel-shape/src/layout/apply.rs#L7548)）は 1 要素（`[only]` または Format 2 の単一範囲）の直接比較と 2 要素以上の二分探索を行い、未整列 `records` のフォールバック安全性を保つ。

## 実装しないこと

- `crates/sofel-read/src/glyf/`、`crates/sofel-read/src/gvar/`、`crates/sofel-font/src/var/`、`hb_glyf.rs`、`crates/sofel-read/src/cff/`、および `crates/sofel-subset/` は変更しない。
- `crates/sofel-read/src/` へのヒープ確保、`unsafe` コード、または新規公開 API の追加は行わない（`scripts/public-api.sh` の出力を変えない）。
- HB と異なるシェーピング結果や、未整列 `Coverage` テーブルで HB の二分探索と食い違う事前枝刈りは行わない。

## 不変条件

- **I1（`SkipLinks` 適応拡張と汎用スキップ走査の等価性）**: `SkipLinks` の `overflow` 拡張（`> 8` 種類から最大 `128` 種類）と `reset()` による再利用、ならびに `match_input_general_with`、`match_backtrack_general_with`、および `match_lookahead_general_with` は、`IgnoreFlags`、`MarkAttachmentType`、`MarkFilteringSet`、`HAS_DEFAULT_IGNORABLES`、および合字コンポーネントの有無を問わず、旧汎用 `iter_next` と `iter_prev` と同一のマッチ位置と `unsafe_to` と成否を返す。
- **I2（既定カバレッジ索引ディスパッチの厳密一致）**: `apply_lazy_subtables` から引き渡す `cov_index: Some(idx)` は、`Single*`、`Multiple`、`Alternate`、`Ligature`、`ReverseChainSingle`、`SinglePos`、`Pair*`、`Cursive`、`MarkBase`、`MarkLig`、`MarkMark`、`Context`、および `ChainContext` において各サブテーブル自身が `coverage.get(cur_cp)` で求めた値と常に一致し、`LazyParsedCache` を経由した場合と同一の置換、位置調整、および `unsafe_to` を生む。
- **I3（ゼロ確保シラブル検出、`update_consonant_positions` キャッシュ、および短ループ忠実性）**: `indic`、`khmer`、`use_` の各 `find_syllables`、`update_consonant_positions` の `(pos, ops_cost)` キャッシュ（`max_ops` 超過による早期打ち切り一致を含む）、`read_rule_match`、`position`、`rotate_right`、空 `coords` 比較、`sync_with_links`、`Utf8` 変換、および `script_horizontal_direction` は、全境界入力（空入力、長さ 64 超、最大操作数到達、不正 UTF-8、非ゼロ変位座標、降順回転）で従来とビット単位に等価な結果を返す。
- **I4（冷間重複排除キャッシュの無効化整合性と未整列安全）**: `ColdBufferUnique` は `GSUB` によるバッファ書き換えが発生した直後のルックアップで必ず再構築され、未整列 `Coverage` レコードを含むテーブルであっても `ColdGlyphs` と `ColdBufferUnique::hit_mask` の判定が従来の `apply_cold_gsub_lookup` および `apply_cold_gpos_lookup` と矛盾しない。
- **I5（温状態再利用および複雑スクリプトのゼロ確保契約）**: 本 ADR の全変更を含めても、`NotoSansDuployan`（9 種類以上の `MarkFilteringSet` 使用）、`NotoSansDevanagari`、`extra/khmer`、`use_`、および `Arabic` 系の十分ウォームアップ済み再利用シェーピングにおいてヒープ確保（`alloc` と `realloc`）が 0 回である。

次の境界条件表に主要経路の境界動作を整理する。

| 対象 | 境界条件 | 期待される動作 |
| --- | --- | --- |
| `SkipLinks` | 異なる `lookup_props` が `8` 種類超かつ `128` 種類以下 | `overflow` へ保持し `reset()` 後も解放せず再利用する |
| `SkipLinks` | 異なる `lookup_props` が `128` 種類超 | 末尾スロットまたは世代管理で上書きしパニックしない |
| `match_*` 一般経路 | `HAS_DEFAULT_IGNORABLES` と `UseMarkFilteringSet` 共存 | `with_props0_matcher!` 内で `Skip::Maybe` を含め判定する |
| `Candidate` 直接適用 | `cov_index == Some(idx)` かつ `meta.raw_slice` が有効 | `LazyParsedCache` を触らず直接サブテーブルを適用する |
| `use_::find_syllables` | グリフ数 `64` 以下と `64` 超 | `64` 以下はスタック、超過時のみ再利用スクラッチを使う |
| `ColdBufferUnique` | `GSUB` で 1 個以上のグリフが置換された直後 | 有効フラグを落とし次ルックアップでユニーク集合を更新する |

## 受けいれ条件

- **A1（全数テストとパリティ一致）**: `cargo +1.99 test -p sofel-read -p sofel-shape` が全件通過し、`sofel-bench --once --filter "shaping"` で HB 出力との差分が 0 件であること。
- **A2（制約および静的検査の維持）**: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-read -p sofel-shape --all-targets -- -D warnings`、`cargo +1.99 clippy --manifest-path bench/Cargo.toml --all-targets -- -D warnings`、`scripts/check-deps.sh`、`scripts/check-test-names.sh`、`scripts/ci/count-test-skips.sh`（0 件）、`scripts/check-capi.sh`、および `scripts/public-api.sh` の出力不変を満たすこと。
- **A3（`fat` LTO 対計測の改善と無後退）**: `3971fe92` を基準とした `SOFEL_PAIRED_MS=250` 対計測（全 `shaping` および `first shaping` 項目 43 件）において、対象群の対 HB サイクル比と命令数が改善し、他の項目に有意な後退が生じないこと。

## テスト設計

不変条件 `I1..I5` および受けいれ条件 `A1..A3` に対応し、新規テストファイルを以下に追加する。
`crates/sofel-read/tests/adr0449_coverage_array.rs` では、`I1` 関連として `CoverageArray::get` の幅 2 バイトと幅 3 バイトおよび範囲外オフセットの境界動作を検証する。
`crates/sofel-shape/tests/adr0449_shaping_hotpaths.rs` では、`I1` として 14 種類および 140 種類の `props` 切り替え後の `SkipLinks` 一致と `HAS_DEFAULT_IGNORABLES` 併用文脈一致、`I2` として `CandidateKind::Other` 経由の各種 GSUB と GPOS サブテーブル適用と遅延キャッシュ経路の一致、`I3` として 64 グリフ超 USE シラブルおよび `update_consonant_positions` の冷温一致と不正 UTF-8 境界クラスター保持、さらに `I4` として GSUB 連続置換と未整列 `Coverage` を含む冷間適用比較を記述する。
`crates/sofel-shape/tests/adr0449_zero_alloc.rs` では、独立バイナリにカスタム `GlobalAlloc` を設定し、`I5` として `12` 種類の `MarkFilteringSet`、ZWJ、`Ligature`、および `MarkBase` を含む合成フォントと、`Deva`、`Khmr`、および `64` グリフ超 `Bali`（USE）を共有する合成フォントの 2 本に対し、2 回目以降の再利用シェーピングがゼロ確保であることを検証する。

## トレードオフ

`SkipLinks` が 9 種類以上の `lookup_props` を保持する際、初回のみヒープ上に `overflow: Option<Box<OverflowTable>>`（インライン 8 枠と超過分 `OVERFLOW_SLOTS = 120` 枠の計 `128` 枠）を確保する。
ただし大半の書体では 8 枠以内で完結するため一切確保が発生せず、`NotoSansDuployan` のような 100 種類規模の `MarkFilteringSet` を持つ書体でも初回ウォームアップ後に再確保は起きないため、温状態ゼロ確保契約を損なわずにスラッシングを解消できる。
また `SOFEL_PAIRED_MS=250` の `fat` LTO 対計測では、`Roboto en-thelittleprince` で命令数が `+4.14%`（サイクル比 `0.463` から `0.464`）、`SourceSerif react-dom` で命令数が `+2.69%`（`wght=500` で `+2.61%`、サイクル比はいずれも `-0.6%` 改善）増える一方、対象とした複雑スクリプト、TTB、および冷間項目群では `-3.3%` から `-15.0%` のサイクル削減を得て、対 HB サイクル比 `0.50` 倍超の項目数を `30` 件から `27` 件（`Mplus1p TTB` `0.478x`、`Amiri warm` `0.496x`、`Gulzar fa-thelittleprince` `0.486x` が新規 `0.50` 倍以下）へ減らした。

## 参考文献

- [`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs)
- [`skip_links.rs`](../../crates/sofel-shape/src/layout/skip_links.rs)
- [`glyph_lookups.rs`](../../crates/sofel-shape/src/layout/glyph_lookups.rs)
- [`gsub.rs`](../../crates/sofel-shape/src/layout/gsub.rs)
- [`gpos.rs`](../../crates/sofel-shape/src/layout/gpos.rs)
- [`indic.rs`](../../crates/sofel-shape/src/shapers/indic.rs)
- [`khmer.rs`](../../crates/sofel-shape/src/shapers/khmer.rs)
- [`use_.rs`](../../crates/sofel-shape/src/shapers/use_.rs)
- [`buffer.rs`](../../crates/sofel-shape/src/buffer.rs)
- [`utf.rs`](../../crates/sofel-shape/src/utf.rs)
- [`props.rs`](../../crates/sofel-shape/src/props.rs)
- [`context.rs`](../../crates/sofel-read/src/layout/context.rs)
