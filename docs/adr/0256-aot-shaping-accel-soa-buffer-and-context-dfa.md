# ADR 0256: AOT シェーピング加速器、文脈 DFA、SoA バッファ、および遅延構築による HarfBuzz 比 0.50x 以下への高速化

Status: superseded {"changes":[{"part":"型とデータ構造（LazyLayoutCache と RecycledAdvanceCache の鍵）、実装すること > 1.（LazyLayoutCache の世代管理）、不変条件 I6","by":["docs/adr/0418-identify-fonts-by-serial-in-reused-buffers.md"]}],"depends":["docs/adr/0242-include-nested-lookups-in-prepared-chain-rules.md","docs/adr/0243-preindex-context-coverages-and-reuse-match-positions.md","docs/adr/0244-zero-copy-container-shaping-table-and-text-work-reuse.md","docs/adr/0247-eliminate-per-line-shape-buffer-and-font-allocations.md","docs/adr/0252-fast-validation-charstring-check-and-selective-layout-accel.md"]}

## 文脈

[ADR 0242](0242-include-nested-lookups-in-prepared-chain-rules.md) から [ADR 0252](0252-fast-validation-charstring-check-and-selective-layout-accel.md) までの一連の高速化により、入れ子連鎖ルールのヒープ確保、形式 3 文脈の `CoverageArray` 再パース、複数行シェーピングのバッファ確保、および到達不能ルックアップの構築は解消された。
しかし、2026-12-18 時点の実測ベンチマーク（[bench-post-adr0252.tsv](../research/2026-12-18-post-adr0252-bench/raw/bench-post-adr0252.tsv)）では、`sofel-shape` の `shaping` は HarfBuzz 比幾何平均 `2.08x` に留まり、`first shaping` も幾何平均 `1.30x`（最大 `6.76x`）と遅れている。
特に `Roboto-Regular`（`3.04x` から `3.79x`、CI 環境では `3.6x` から `5.0x`）、`Gulzar-Regular`（`4.46x` から `4.50x`、CI 環境では `4.2x` から `5.4x`）、`NotoSansDuployan-Regular`（`2.45x`、CI 環境では `2.2x` から `2.9x`）、および可変フォント `SourceSerifVariable-Roman`（通常 `2.37x`、`wght=500` で `4.22x`）では HarfBuzz に対して 2 倍以上遅い状態が続いている。

これらの遅れは、ゼロコピー逐次読取を前提とする HarfBuzz の弱点を `sofel` の前処理モデルで逆転できていない構造要因から生じている。
第一に、[ADR 0252](0252-fast-validation-charstring-check-and-selective-layout-accel.md) の `selective = true` は到達不能ルックアップを除外しているものの、`ShapePlan::new` は毎回 `Font::shaping_tables` で `sanitize::assess` を再実行し、到達可能だが実行時に一度も訪問されないルックアップや全 `MarkGlyphSets` まで即座に構築する。
第二に、ルックアップ加速器 `LookupAccel` が 1 文字目の `Digest` しか持たず、`MarkSetIndex::covers` も `u16` 配列の二分探索を行うため、`Roboto` の合字とペアカーニング突入や `Duployan` のマークセット照合に大きな CPU 負荷がかかる。
第三に、`skipping_iterator` が毎歩 `Iter` 構造体を値コピーしながら `Info` の一般カテゴリを都度復号し、`ChainRuleSet` 照合も 64 ビット `ruleset_digest` や接頭辞トライを持たない線形走査のままとなっている。
第四に、内部作業配列が 28 バイトの AoS 構造体 `Info` を保持し、`shape_internal` が無条件で 4 KiB の `ClassCache` 初期化や `&dyn Fn` コールバックと `SubFont` 分岐を通り、可変フォントの `AdvanceCache` も行ごとに確保と破棄を繰り返している。

本 ADR は、`#![no_std]` と `#![forbid(unsafe_code)]` および HarfBuzz 15.1.0 とのグリフ ID と位置とクラスタとフラグの完全一致を保ったまま、`shaping` と `first shaping` の両方を HarfBuzz 比 `0.50x` 以下（2 倍以上の高速化）へ引き離すための四つの構造刷新を定める。

## 調査した事項

対象クレートの実装とベンチマーク計測を照合して確認した事実は次のとおりである。

- `ShapingTables` 再評価と選択的構築の残余コスト:
  - `crates/sofel-font/src/lib.rs#L288-L316` の `Font<'a>` は `Copy` を導出しており、`shaping_tables`（`L895-L901`）は呼び出しのたびに `sofel_read::layout::sanitize::assess`（`crates/sofel-read/src/layout/sanitize/mod.rs#L62-L78`）を `GDEF` と `GSUB` と `GPOS` の全体へ走らせる。
  - `crates/sofel-shape/src/plan.rs#L406-L527` の `ShapePlan::new` は `selective = true` で `Table::new_for_lookups`（`crates/sofel-shape/src/layout/mod.rs#L455-L475`）を呼ぶため到達不能ルックアップは既に省かれるが、到達可能な全ルックアップの `LookupAccel` と `Digest`、全 `MarkGlyphSets` の `MarkSetIndex`（`L181-L183`）、`glyph_class_index`（`L188-L193`）、`PairIndex`（`L746-L749`）、および `ContextCoverages`（`L751-L761`）を即座に構築している。
  - そのため、短文を 1 回だけ処理する `first shaping` では、`extra/source-han TTB`（`6.76x`）、`extra/balinese`（`5.61x`）、および `Amiri-Regular`（`4.07x`）のように、実行時に一度も発火しない到達可能ルックアップの `Coverage` 全走査が支配的になる。
  - なお、`crates/sofel-shape/src/lib.rs#L15-L16` は `#![no_std]` と `#![forbid(unsafe_code)]` を指定しており、`crates/sofel-shape/src/layout/chain_rules_tests.rs#L277-L278` は `ShapePlan<'static>: Send + Sync` を検証している。
  - `core::cell::OnceCell` は `!Sync` であり `OnceLock` は `std` を要するため、`unsafe` なしで `&ShapePlan<'_>` 内部のヒープ領域を遅延初期化することはできない。

- `LookupAccel` と `MarkSetIndex` の構造:
  - `crates/sofel-shape/src/layout/mod.rs#L255-L273` の `Sub` と `LookupAccel` は 1 文字目用の `digest: Digest` しか持たず、2 文字目用の `digest_second` を持たないため、`PairGlyphs`、`PairClasses`、`Ligature`、`Context`、および `ChainContext` で 2 文字目が存在しない位置でも `Coverage::get` や `PairSet::find` へ突入する。
  - 同ファイル `L70-L140` の `MarkSetIndex` は各マークセットを最大 `1024` 個のソート済み `u16` スライスに格納し、`covers`（`L132-L139`）で `slice.binary_search(&g)` を毎回実行している（`NotoSansDuployan-Regular` は 123 個のマークセットを持ち、`iter_match` が CPU の `68.6%` を占める）。

- `skipping_iterator` と `ChainRuleSet` の構造:
  - `crates/sofel-shape/src/layout/apply.rs#L434-L478` の `iter_next` と `iter_prev` は呼び出しごとに `*self.iter(which)` で `Iter<'m>` 全体を値コピーし、処理末尾で書き戻している。
  - 同ファイル `L332-L383` の `may_skip` と `iter_match` はスキップ対象ごとに `info.is_default_ignorable()`、`info.is_zwnj()`、`info.is_zwj()` を呼び、その都度 `general_category()` 経由で `unicode::category_from_u8`（`crates/sofel-shape/src/buffer.rs#L226-L229`）を復号する。
  - 同ファイル `L365-L368` は `per_syllable` が有効な間も毎要素 `it.syllable != info.syllable` を比較しており、音節境界やアクティブなマスク区間を事前にメモ化していない。
  - `crates/sofel-shape/src/layout/chain_rules.rs#L92-L95` の `PreparedChainRules` は `Vec<ChainRule<'a>>` を平坦保持するだけで 64 ビット `ruleset_digest` も接頭辞トライも持たず、`apply_chain_rules`（`apply.rs#L1301-L1403`）が線形走査中に毎回 `ClassCache`（`L159-L192`）のハッシュ計算と `GlyphArray::get` のビッグエンディアン復号を繰り返している。

- `Buffer`、`ShapeFont`、`AdvanceCache` の構造:
  - `crates/sofel-shape/src/buffer.rs#L181-L207` と `L2021` にある `Info` は `pub(crate)` 型で 28 バイトの AoS 構造体であり、ホットパスで必要な `codepoint`、`mask`、`glyph_props`、`unicode_props`、`syllable` が、`cluster`、`glyph_index`、`lig_props`、`shaper_*` と同じ配列に混在している。
  - `crates/sofel-shape/src/shape.rs#L46-L64` と `L124-L140` は `extents: &dyn Fn(GlyphId) -> Option<GlyphExtents>` トレイトオブジェクト経由で `ShapeFont` を構築し、`shape_internal` が無条件に 128 スロットの `ClassCache::new()` をスタック上へゼロ初期化する。
  - `crates/sofel-shape/src/font.rs#L565-L623` の `ShapeFont` は `GlyphScratch` と `DeferredAdvanceCache` を値で保持してスタックとレジスタ圧迫を増やし、かつ行の終了時に `Box<AdvanceCache>`（`1,040 B`、`crates/sofel-font/src/var.rs#L1344-L1394`）を破棄するため、`SourceSerifVariable-Roman wght=500` の複数行処理で依然として `19.93 MB`（`56,193` 回）の確保が発生する。
  - さらに `DeferredAdvanceCache::advance_with_scratch`（`font.rs#L605-L607`）は `16` グリフ未満の短文行で `instance.advance(glyph)` を呼び、`crates/sofel-font/src/var.rs#L1424-L1427` がグリフごとに `GlyphScratch::default()` を作って `HVAR` を再パースしている。

## 実装すること

### 1. `ShapingTables` のキャッシュ共有とルックアップ単位の遅延構築

`Font<'a>: Copy` と `Font::new` の高速性を壊さずに `sanitize::assess` の重複実行をなくすため、`Font<'a>` に任意の `shaping_tables: Option<ShapingTables<'a>>` フィールドを持たせる（[ADR 0254](0254-zero-alloc-gvar-streaming-outline-and-cff-accel.md) の `var_tables` を併設した状態でも `Font<'a>: Copy` を保つ）。
`Font::new` ではこのフィールドを `None` のままにして非シェーピング用途のオーバーヘッドをゼロに保ち、シェーピング用の `Font::for_shaping` および新規公開関数 `Font::with_shaping_tables(&self) -> Font<'a>` は一度だけ `assess` を評価した `ShapingTables<'a>` を埋め込む。
さらに `sofel-shape` に `ShapePlanBuilder<'a>` を導入し、同一フォントに対してスクリプトや言語や機能を変えながら複数の `ShapePlan` を作る際も、`ShapingTables<'a>`、`Gdef<'a>`、および `Table::for_planning`（[layout/mod.rs](../../crates/sofel-shape/src/layout/mod.rs#L409)）が返す `Table` 基盤と `PlanningLists<'a>`（同 `L652`）を共有して再評価と再パースを省く。

次に、`ShapePlan::new` および `ShapePlan::new_with_tables` における到達可能ルックアップと `GDEF` 索引の事前展開を廃止し、初回ヒット時のみ構築する遅延方式へ切り替える。
具体的には、`ShapePlan::new_inner`（[plan.rs](../../crates/sofel-shape/src/plan.rs#L455-L527)）から既定の `prepare_mark_index()`、`prepare_glyph_class_index()`、`prepare_selected_lookups()`、`prepare_selected_gpos_indexes()`、および `prepare_context_coverages()` の即時実行を外す。
`ShapePlan` 自体の `Send + Sync` と `#![forbid(unsafe_code)]` を両立させるため、`ShapePlan` の `Table` は既定では `LookupList<'a>` と計画済み `LookupMap` だけを保持して各スロットを `LookupSlot::Deferred` とし、呼び出し側が明示したときのみ `ShapePlan::with_eager_lookups(self) -> Self` または `ShapePlan::with_prepared_chain_rules(self) -> Self` で `LookupSlot::Prepared` を埋める。
通常の `shape` 呼び出しでは、再利用される `Buffer`（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md) により `GlyphBuffer::into_unicode()` で引き継がれる）の内部にライフタイム非依存の所有型キャッシュ `LazyLayoutCache` を持たせ、各テーブルバイト列のポインタと長さの組で世代管理しながら、実行時に初めて到達したルックアップだけをオンデマンドで構築して保持する。

初回単発の `first shaping` で 10,000 グリフ規模の `Coverage` 走査を避けるため、未構築のルックアップに対しては二段階の遅延戦略を採る。
バッファ長が閾値 `LAZY_DIGEST_THRESHOLD`（既定 `8` グリフ）以下かつ `LazyLayoutCache` に未登録のルックアップについては、`Digest` 構築のために `Coverage` 全範囲を走査せず、アクティブマスクと `lookup_props` を満たすグリフに対してだけ生の `Lookup<'a>` サブテーブルから `Coverage::get` を直接引く。
閾値を超えるか 2 回目以降の呼び出しで実際にそのルックアップへ突入した時点で、`LazyLayoutCache` がそのルックアップ単体の `LazyLookupEntry`（`Digest`、`digest_second`、必要な `PairIndex`、および所有型 `ContextCoverage` スロット）と参照された `MarkSetPages` エントリを構築する。
実際のサブテーブル解析は `ShapePlan` が保持する `LookupList<'a>` からオンデマンドに行い、`LazyLayoutCache` 自身には `'a` 借用を持たせない。
入れ子ルックアップ（`SequenceLookupRecord`）についても同様に、親の文脈ルールが実際に一致して `recurse` された時点で初めて構築する。

### 2. 二段階 `digest_second` と `hb_bit_page_t` 形式の $O(1)$ `MarkSetPages`

`LookupAccel<S, I>` と `Sub<S, I>` に 2 文字目以降を事前棄却するための `digest_second: Digest` を追加する。
2 文字目の集合を安全に限定できないサブテーブル（`SingleDelta`、`SingleList`、`Multiple`、`Alternate`、`ReverseChainSingle`、GPOS の `Single` や `Cursive` や `Mark*`、1 グリフのみの `Ligature`、クラス `0` が非ゼロ値を持つ `PairClasses`、入力長と先読み長の合計が `1` 以下のルールを含む文脈表）では `digest_second` を `Digest::full()` に飽和させ、偽陰性を構造的に防ぐ。
一方、2 文字目が必須である `PairGlyphs`（`PairSet::second_glyph` 群）、クラス `0` が無効果の `PairClasses`（`class_def2` のクラス `1..class2_count` 群）、全合字が `2` 文字以上の `Ligature`（`components[0]` 群）、および入力長 `2` 以上または先読み `1` 以上の `Context` と `ChainContext` では、`digest_second` に 2 文字目候補だけを蓄積する。

実行時の `digest_second` 判定は二段階で適用する。
ルックアップ単位の入口（`apply_map` および `apply_forward`）では、`digest.may_intersect(&buffer.digest)` に加えて `digest_second.may_intersect(&buffer.digest)` を確認し、バッファ全体に 2 文字目候補が存在しないルックアップを 1 命令のビットマスク積で即座にスキップする。
さらに `PairPos`、`LigatureSet`、および文脈ルールセットの局所適用では、先読みまたは `iter_next` で後続グリフ `second` を取得した時点でサブテーブル単位の `sub.digest_second.may_have(second)` を検査し、一致しない場合は `PairSet::find` や `LigatureSet` 走査やルール列走査へ入らずに抜ける（ただし `BufferFlags::PRODUCE_UNSAFE_TO_CONCAT` が有効な場合は HarfBuzz と同一の `unsafe_to_concat` 範囲を記録する）。

次に、`Gdef::mark_set_index`（[layout/mod.rs](../../crates/sofel-shape/src/layout/mod.rs#L70-L140)）の `binary_search` を廃止し、`hb_bit_page_t` 互換の 64 バイト固定ページ構造 `MarkSetPages` へ置き換える。
各ページ `BitPage([u64; 8])` は連続する `512` グリフ（`glyph >> 9` でページ番号、`glyph & 511` でビット位置）を表現し、マークセットごとに `(base_page: u16, page_count: u16, dir_start: u32)` と密なディレクトリ `dir: Vec<u16>`（空ページは `u16::MAX`）を保持する。
これにより `MarkSetPages::covers(set, glyph)` は範囲減算とディレクトリ参照と 1 回のビットテストだけの完全な $O(1)$ 演算となり、形式 `1` から `4` までの全 `Coverage` をバイト予算 `MARK_SET_PAGE_BUDGET`（`256 KiB`）内で処理し、予算またはスパン上限を超えるセットのみ `MarkGlyphSets::covers` にフォールバックする。
遅延構築時は、実際に `mark_set_covers` で参照されたマークセットだけをオンデマンドで `BitPage` 化する。

### 3. コンパクト高速スキップ走査、音節とマスクのランメモ化、64 ビット `ruleset_digest` と平坦化文脈 DFA

`skipping_iterator`（`crates/sofel-shape/src/layout/apply.rs`）の呼び出し規約を改め、`iter_next` と `iter_prev` が毎回 `Iter` 構造体を値コピーする処理を廃止し、`&mut Iter` へのインプレース更新に統一する。
また、`lookup_props == 0` かつ `buffer.scratch_flags & HAS_DEFAULT_IGNORABLES == 0` の最頻出ケースに対して専用の高速スキップループ（`iter_next_fast_props0`）を設け、`check_glyph_property`、`may_skip`、および `general_category` 復号を完全に省略する。
`lookup_props != 0` の場合も、マークセット指定がない通常フラグでは `u16` の `glyph_props` 列と `unicode_props` 列に対してビットマスク演算 `uprops & (IGNORABLE | HIDDEN | CF_ZWNJ | CF_ZWJ) == 0` を先に評価し、一般カテゴリ復号をスキップ対象候補だけに限定する。

音節および機能マスクの判定コストを削るため、実行中のラン境界をメモ化する。
`per_syllable` が有効な場合は、`iter_reset` および `apply_forward` で現在位置の音節終端 `syllable_end` を一度だけ求めて `Iter::end`（または `ApplyContext::syllable_end`）を締め、内側走査ループから毎要素の `syllable` 比較を取り除く。
さらに、SoA 化された `masks: &[u32]` 列に対する 8 要素または 16 要素単位のチャンク走査により、`masks[j] & lookup_mask != 0` と `digest.may_have(codepoints[j])` を高密度に評価する。

`ChainRuleSet` および `RuleSet` の照合には、3 段の最適化を導入する。
第一に、`ChainRuleSet`（および `RuleSet`）ごとに 64 ビットの `ruleset_digest: u64` を持たせ、各ルールの 2 番目入力要素（`input[0]`、または `input` が空のときは `lookahead[0]`）の `value & 63` ビットを事前集計して、2 番目グリフまたはクラスが一致しないセットをビット積 1 回で棄却する（1 要素以下のルールを含むセットは `u64::MAX` とする）。
第二に、現在位置 `idx` における `RuleSet` / `ChainRuleSet` 走査中の前方および後方グリフのクラス値をスタック上の `PosClassMemo`（`[u32; MAX_CONTEXT_LENGTH]` 等、または `ClassValues` 事前展開表）にメモ化し、同一ルールセット内の複数ルールで `ClassDef::get` や `ClassCache` ハッシュを繰り返さないようにする。
第三に、`PreparedChainRules`（`crates/sofel-shape/src/layout/chain_rules.rs`）を単なる `Vec<ChainRule<'a>>` から、ネイティブエンディアン `u16` 配列と平坦化前方接頭辞トライ `ChainRuleTrie` へコンパイルする。

```
ChainRuleSet (レコード順 0..N)
  ├── rules: FlatChainRule (u16ネイティブ配列上の backtrack / input / lookahead / lookup_records 範囲)
  ├── ruleset_digest: u64 (2番目入力要素の 64-bit ビットマスク)
  └── trie: Vec<TrieNode>
        ├── terminals: ascending rule_idx の範囲 (前方一致完了時に backtrack のみ検証)
        └── edges: (symbol: u16, child_node: u32, min_subtree_rule_idx: u32)
```

`ChainRuleTrie` は前方列（`input[0..] ++ lookahead[0..]`）で木を構築しつつ、各枝に部分木の最小元レコード番号 `min_subtree_rule_idx` を保持し、各ノードの終端リストを元のレコード番号昇順に並べる。
照合時は現在ノードの終端ルール番号と次に一致する子枝の `min_subtree_rule_idx` を比較し、常に元のレコード番号が小さい側から優先して `backtrack` を検証し、失敗した場合のみ次の候補へ戻るため、重複接頭辞や `backtrack` 条件が絡む `Gulzar` 等でも OpenType の厳密な先勝ち規則を 100% 保存する。
なお、`BufferFlags::PRODUCE_UNSAFE_TO_CONCAT` が有効な場合は、トライ走査中に探索した最遠の参照位置を記録して HarfBuzz と同一の `unsafe_to_concat` を出力するか、既存の記録順フォールバックへ分岐してビット完全一致を保証する。

### 4. SoA ホット列バッファ、コールバックなし高速ディスパッチ、および低スピル `AdvanceCache`

`crates/sofel-shape/src/buffer.rs` の内部 `Buffer` 表現を、28 バイト AoS の `Items<Info>` から、キャッシュ密度の高い 1D SoA ホット列群とコールド補助列群へ分離する。
公開 API である `UnicodeBuffer`、`GlyphBuffer`、`GlyphInfo`、および `GlyphPosition` の型定義と振る舞いは一切変更せず、`pub(crate)` である `Info` 依存コードだけを内部的に SoA 列アクセサへ移行する。
具体的には、`codepoints: Vec<u32>`、`masks: Vec<u32>`、`glyph_props: Vec<u16>`、`unicode_props: Vec<u16>`、`syllables: Vec<u8>` を独立した 1D ベクタ（出力分離時は `out_*` 列をスワップ）に格納し、64 バイトのキャッシュラインあたり 16 個から 64 個の要素が収まる配置とする。
`clusters: Vec<u32>` と、正規化および特定シェーパーのみが触る `ColdInfo`（`glyph_index: u32`、`lig_props: u8`、`shaper_category: u8`、`shaper_position: u8`、`shaper_aux: u8` の 8 バイト）は別ベクタへ分離し、`apply_forward` や `set_unicode_props_all` のキャッシュ汚染を防ぐ。

ディスパッチ層（`crates/sofel-shape/src/shape.rs` と `font.rs`）では、コールバックなし専用の静的ディスパッチ経路を設ける。
現在の `shape` が `shape_with_extents` 経由で `&dyn Fn(GlyphId) -> Option<GlyphExtents>` と `Option<&SubFont>` を通っている構造を改め、コア実行関数をコンパイル時定数ジェネリクス `shape_core<const HAS_SUBFONT: bool, const TRACK_UNSAFE: bool>` へモノモーフィゼーションする。
これにより、既定の `shape()`（`HAS_SUBFONT = false`）では `SubFont` 判定と `&dyn Fn` 間接呼び出しが消滅し、`BufferFlags::PRODUCE_UNSAFE_TO_CONCAT | PRODUCE_SAFE_TO_INSERT_TATWEEL` が未設定の実行（`TRACK_UNSAFE = false`）では全ルックアップ内の `unsafe_to_break` と `unsafe_to_concat` とフラグ伝播処理がコンパイル時に除去される。
さらに `ShapePlan` に構築時フラグ `FastShapeCaps`（`Shaper::Default`、`Ltr`、`morx/kerx/legacy_kern/tracking` なし、`has_h_origin == false`、文脈クラスルールの有無、`GSUB/GPOS` 空判定など）を持たせ、文脈クラスルールを持たない計画では `shape_internal` 冒頭の 4 KiB の `ClassCache::new()` 初期化を完全に省く。
加えて、ASCII のみ（全文字 `< 0x80`）かつ `has_frac == false` かつレンジ指定 `user_features` なしの通常ラテン入力で、さらにプランが `GSUB` と `GPOS` を一切適用しない（特徴もカーニングも不要な）場合は、`cmap` 解決と `hmtx` 送り幅充填を 1 パスで直結する超高速経路を実行する。

最後に、`crates/sofel-shape/src/font.rs` の `DeferredAdvanceCache` と `GlyphScratch` を毎行生成される `ShapeFont` から切り離し、再利用される `Buffer` 側へ移管する。
`Buffer` が `recycled_advance_cache: Option<Box<RecycledAdvanceCache>>`（`hmtx` と `HVAR` のスライス識別子、正規化座標列、128 スロット配列 `[u64; 128]`、および `GlyphScratch` を保持）を持ち、`ShapeFont` からは `GlyphScratch` と `1,040 B` 相当の状態を外してレジスタおよびスタックスピルを削減する。
静的フォント（`!instance.location().hb_nonzero()`）では `RecycledAdvanceCache` に一切触れずに平坦な `hmtx` 配列を直接読み、可変フォントでは初回生成した `[u64; 128]` スロットと `GlyphScratch`（`Hvar` テーブルビューおよびリージョンスカラーキャッシュを含む）を `GlyphBuffer::into_unicode()` 経由で次行へ引き継ぐことで、16 文字未満の短文行での毎グリフ `Hvar::new` 再パースと `SourceSerifVariable-Roman wght=500` の行単位 `19.93 MB` 確保をゼロにする。

## 実装しないこと

- 公開 API（`UnicodeBuffer`、`GlyphBuffer`、`GlyphInfo`、`GlyphPosition`、`ShapePlan::new`、`shape`、`shape_with_extents`、`shape_with_subfont`）のシグネチャ破壊、および `Font<'a>: Copy` や `ShapePlan<'a>: Send + Sync` の解除。
- `sofel-font` と `sofel-shape` における `#![no_std]` および `#![forbid(unsafe_code)]` の緩和。
- `sofel-subset`、`sofel-color`、`sofel-raster`、`sofel-outline` の最適化（それぞれ別の ADR で扱う）。
- OpenType 適用順序、クラスタ結合規則、再帰上限 `MAX_NESTING_LEVEL = 64`、文脈長上限 `MAX_CONTEXT_LENGTH = 64`、または `MAX_PREPARED_CHAIN_BYTES = 8 MiB` の変更による HarfBuzz 15.1.0 非互換動作の導入。

## 型とデータ構造

追加および変更する主要な型とデータ構造は次のとおりである。

```rust
// crates/sofel-font/src/lib.rs
pub struct Font<'a> {
    // 既存フィールドに加え、Copy を保つ 48B の任意キャッシュ
    shaping_tables: Option<ShapingTables<'a>>,
}

impl<'a> Font<'a> {
    /// GDEF/GSUB/GPOS の sanitize::assess を一度だけ評価して保持した Font を返す。
    pub fn with_shaping_tables(&self) -> Self { /* ... */ }
}

// crates/sofel-shape/src/plan.rs
/// 同一フォントで複数の ShapePlan を作る際に sanitize::assess とヘッダ解析を共有する。
pub struct ShapePlanBuilder<'a> {
    font: Font<'a>,
    tables: ShapingTables<'a>,
    gdef: Gdef<'a>,
    gsub_base: Table<'a, SubstSubtable<'a>>,
    gpos_base: Table<'a, PosSubtable<'a>, pair_index::Index>,
    lists: PlanningLists<'a>,
}

impl<'a> ShapePlan<'a> {
    /// 遅延スロットを明示的に事前構築した新しい ShapePlan を返す。
    #[must_use]
    pub fn with_eager_lookups(self) -> Self { /* ... */ }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct FastShapeCaps {
    pub(crate) is_default_ltr: bool,
    pub(crate) needs_class_cache: bool,
    pub(crate) no_gsub_gpos: bool,
    pub(crate) no_aat_or_origin: bool,
}

// crates/sofel-shape/src/layout/mod.rs
#[derive(Clone, Debug)]
pub(crate) enum LookupSlot<S, I> {
    Deferred,
    Prepared(LookupAccel<S, I>),
}

#[derive(Clone, Debug)]
pub(crate) struct LookupAccel<S, I = ()> {
    pub(crate) props: u32,
    pub(crate) reverse: bool,
    pub(crate) subtables: Vec<Sub<S, I>>,
    pub(crate) digest: Digest,
    pub(crate) digest_second: Digest,
}

/// 512 グリフ単位 (64B) の O(1) ビットページ。
#[derive(Clone, Copy, Debug, Default)]
struct BitPage([u64; 8]);

#[derive(Clone, Copy, Debug)]
struct MarkSetDir {
    base_page: u16,
    page_count: u16,
    dir_start: u32,
}

#[derive(Clone, Debug, Default)]
struct MarkSetPages {
    sets: Vec<Option<MarkSetDir>>, // None は遅延未構築またはフォールバック
    dir: Vec<u16>,                 // u16::MAX は空ページ
    pages: Vec<BitPage>,
    budget_left: usize,
}

// crates/sofel-shape/src/layout/chain_rules.rs
#[derive(Clone, Copy, Debug)]
pub(crate) struct FlatChainRule {
    pub(crate) backtrack_start: u32,
    pub(crate) backtrack_len: u16,
    pub(crate) input_start: u32,
    pub(crate) input_len: u16,     // 2文字目以降の長さ
    pub(crate) lookahead_start: u32,
    pub(crate) lookahead_len: u16,
    pub(crate) lookups_start: u32,
    pub(crate) lookups_len: u16,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct TrieEdge {
    pub(crate) symbol: u16,
    pub(crate) child: u32,
    pub(crate) min_subtree_rule: u32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct TrieNode {
    pub(crate) term_start: u32,
    pub(crate) term_len: u16,
    pub(crate) edge_start: u32,
    pub(crate) edge_len: u16,
}

pub(crate) struct PreparedSet {
    key: Key,
    ruleset_digest: u64,
    rules_start: u32,
    rules_len: u32,
    root_node: Option<u32>,
}

// crates/sofel-shape/src/buffer.rs
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ColdInfo {
    pub(crate) glyph_index: u32,
    pub(crate) lig_props: u8,
    pub(crate) shaper_category: u8,
    pub(crate) shaper_position: u8,
    pub(crate) shaper_aux: u8,
}

pub(crate) struct SoaColumns {
    pub(crate) codepoints: Vec<u32>,
    pub(crate) masks: Vec<u32>,
    pub(crate) glyph_props: Vec<u16>,
    pub(crate) unicode_props: Vec<u16>,
    pub(crate) syllables: Vec<u8>,
    pub(crate) clusters: Vec<u32>,
    pub(crate) cold: Vec<ColdInfo>,
}

pub(crate) struct LazyLookupEntry {
    pub(crate) props: u32,
    pub(crate) reverse: bool,
    pub(crate) digest: Digest,
    pub(crate) digest_second: Digest,
    pub(crate) sub_range: (u32, u32), // LazyLayoutCache 内サブテーブル配列の範囲
}

pub(crate) struct LazySubtableCache {
    pub(crate) digest: Digest,
    pub(crate) digest_second: Digest,
    pub(crate) pair_index: Option<u32>,
    pub(crate) context_id: Option<context_index::ContextSubtableId>,
}

pub(crate) enum LazyCoverageEntry {
    Empty,
    Bits(pair_index::CoverageBits),
    TableSlice { table_kind: u8, offset: u32, len: u32 },
}

pub(crate) struct LazyLayoutCache {
    gsub_key: (usize, usize),
    gpos_key: (usize, usize),
    gdef_key: (usize, usize),
    pub(crate) gsub: Vec<Option<LazyLookupEntry>>,
    pub(crate) gpos: Vec<Option<LazyLookupEntry>>,
    pub(crate) subtables: Vec<LazySubtableCache>,
    pub(crate) pair_indexes: Vec<PairIndex>,
    pub(crate) context_entries: Vec<LazyCoverageEntry>,
    pub(crate) context_slots: Vec<u32>,
    pub(crate) context_subtables: Vec<context_index::ContextSubtable>,
    pub(crate) mark_pages: MarkSetPages,
}

pub(crate) struct RecycledAdvanceCache {
    hmtx_key: (usize, usize),
    hvar_key: (usize, usize),
    units_per_em: u16,
    num_glyphs: u32,
    coords: Vec<i32>,
    slots: [u64; 128],
    scratch: sofel_font::GlyphScratch,
}
```

上掲の `LazyLayoutCache` はライフタイム `'a` を一切持たず、`Digest`、`digest_second`、`PairIndex`、所有型 `LazyCoverageEntry`、`ContextSubtable`、および `MarkSetPages` だけを保持して `LookupList<'a>` は `ShapePlan` 側から参照するため、`#![forbid(unsafe_code)]` とライフタイム安全性を完全に保つ。
また `RecycledAdvanceCache` は `Font<'a>` のスタック住所ではなく不変の `hmtx` と `HVAR` バイトスライス識別子（先頭ポインタと長さ）と `units_per_em` と `num_glyphs`、および `Location::hb_coords` の完全一致比較でヒット判定を行うため、`Font: Copy` のコピーやアドレス再利用やハッシュ衝突による誤キャッシュを起こさない。

## 不変条件

- I1: 任意のフォント、スクリプト、言語、機能指定、方向、可変座標、および文字列（全コーパスとファズ入力を含む）について、遅延構築、二段階 `digest_second`、`MarkSetPages`、高速スキップ、`ChainRuleTrie`、SoA バッファ、およびコールバックなし高速ディスパッチを有効にした `shape` 出力（グリフ ID、座標、送り幅、クラスタ、およびフラグ）が HarfBuzz 15.1.0 および変更前の `sofel-shape` とビット一致する。
- I2: `LookupAccel` と `Sub` の `digest_second` は、1 グリフ一致ルール、クラス `0` 参照ペア、および形式エラーを含むいかなるサブテーブルに対しても偽陰性を起こさず、一致し得る 2 文字目グリフを必ず通す。
- I3: `MarkSetPages` は `MARK_SET_PAGE_BUDGET` 内外および任意の `Coverage` 形式（形式 1 から 4、512 グリフ境界跨ぎ、範囲外または壊れたオフセット）について `MarkGlyphSets::covers` と同一の真偽値を返し、パニックしない。
- I4: `ChainRuleTrie` は、重複する前方接頭辞、空の `input` または `lookahead`、および失敗し得る `backtrack` 条件が混在する場合でも、常に元の OpenType レコード番号が最も小さい一致ルールを選択し、かつメモリ消費を `MAX_PREPARED_CHAIN_BYTES`（`8 MiB`）以下に抑える。
- I5: `SoaColumns` による出力分離（`have_separate_output`）、`sync`、`move_to`、`shift_forward`、`delete_glyphs_inplace`、および合字のコンポーネント伝播は、すべての列の長さと要素対応を常に一致させ、範囲外読み書きや残留データを生じない。
- I6: 複数行ループで `UnicodeBuffer` と `GlyphBuffer::into_unicode` を再利用するとき、ウォームアップ完了後の定常状態では `LazyLayoutCache`、`ClassCache`、`RecycledAdvanceCache`、および `SoaColumns` のいずれからも追加のヒープ確保（0 回）が発生せず、フォントや可変座標が切り替わった場合は `hmtx` と `HVAR` のスライス識別子と正規化座標列の不一致を正確に検知して誤用を防ぐ。
- I7: `ShapePlan::new` は `LookupSlot::Deferred` により到達可能だが未訪問のルックアップに対して `LookupAccel` と `PairIndex` と `ContextCoverages` を事前構築せず、`Gdef::prepare_mark_index()` と `Gdef::prepare_glyph_class_index()` も遅延してスキップし、`Font::with_shaping_tables` および `ShapePlanBuilder` 経由で複数プランを作る際は `sanitize::assess` を 1 フォントにつき 1 回しか実行しない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空文字列 `""` または全グリフが `Coverage` 外の長文 | 遅延構築も `RecycledAdvanceCache` も確保せず 0 グリフまたは既定送り幅を返し、出力が一致する | I1, I6, I7 |
| 1 文字目のみ一致し 2 文字目が存在しない（または `digest_second` 外の）`PairPos` と `Ligature` 列（`PRODUCE_UNSAFE_TO_CONCAT` 有無両方） | `digest_second` で棄却されつつ、`PRODUCE_UNSAFE_TO_CONCAT` 有効時は HarfBuzz 同一のフラグを付与する | I1, I2 |
| 123 個以上のマークセットと 512 グリフ境界（511、512、65535）および予算超過を含む `GDEF` | 予算内のセットは `BitPage` で $O(1)$ 判定し、超過セットはフォールバックして全グリフで結果一致する | I1, I3 |
| 短いルール（例: `[A]` + 失敗 `backtrack`）の後に長い同接頭辞ルール（`[A, B]`）が続く `ChainRuleSet` | 元のレコード順を保ち、失敗時に次順位ルールへ正しくフォールバックして結果一致する | I1, I4 |
| 合字による出力短縮と複数置換（`Multiple`）による出力伸長（`have_separate_output` 移行）が混在する行 | 全 SoA 列（`codepoints`、`masks`、`glyph_props`、`unicode_props`、`syllables`、`clusters`、`cold`）が同期し残留しない | I1, I5 |
| `SourceSerifVariable-Roman wght=500` を含む複数行の `into_unicode` 再利用ループおよび `Font` 切替 | ウォームアップ後 2 周目の確保回数が 0 となり、異なる `Font` または `Location` を渡しても正しい送り幅を返す | I1, I6 |
| 多スクリプト巨大フォント（例: `SourceHanSans`）に対する 5 文字の `first shaping` | 未訪問の到達可能ルックアップの `LookupAccel` 構築をスキップし、`ShapePlanBuilder` 再利用時は `assess` を再実行しない | I1, I7 |

## 受けいれ条件

- A1: `cargo test -p sofel-font -p sofel-shape -p sofel-conformance` が全件（スキップと緩和なしで）通過し、HarfBuzz 15.1.0 との対照コーパステストおよびファズ回帰テストで全グリフ、位置、クラスタ、およびフラグが一致すること。
- A2: `scripts/bench-compare.sh` の全体実行および個別フィルタ実行（`--filter Roboto-Regular`、`--filter Gulzar-Regular`、`--filter NotoSansDuployan-Regular`、`--filter SourceSerifVariable-Roman` の各単独実行）において、`shaping` 幾何平均と `first shaping` 幾何平均がともに HarfBuzz 比 `0.50x` 以下（主要 4 フォントと遅延対象フォント `extra/source-han TTB`、`extra/balinese`、`Amiri-Regular` も `0.50x` 以下）を達成し、既存ベンチマークに退行がないこと。
- A3: [ADR 0185](0185-unsafe-counting-allocators-in-tests.md) の計数アロケータを用いたテストで、`SourceSerifVariable-Roman wght=500` を含む複数行ループの 2 周目定常状態のヒープ確保が 0 回であることを確認すること。
- A4: `scripts/check-deps.sh` と `scripts/check-capi.sh` が通り、`sofel-font` と `sofel-shape` が `#![no_std]` と `#![forbid(unsafe_code)]`、および `Font: Copy` と `ShapePlan: Send + Sync` を維持すること。
- A5: プロトタイプ実装と改善反復を経ても `scripts/bench-compare.sh` で目標の `<= 0.50x` HarfBuzz に到達しない項目が残る場合は、本 ADR をそのまま採用せず、ステータスを `discarded` へ移すか後継 ADR へ分割すること。

## テスト設計

- `adr0256_i1_i2_digest_second_parity_and_unsafe_to_concat`: 1 文字合字、クラス `0` 非ゼロの `PairClasses`、および通常 `PairGlyphs` / `Ligature` / `ChainContext` で、`digest_second` の有無および `BufferFlags::PRODUCE_UNSAFE_TO_CONCAT` の有無にかかわらず HarfBuzz と完全一致することを検証する（`crates/sofel-shape/src/layout/` 内ユニットテスト）。
- `adr0256_i3_mark_set_pages_matches_coverage_across_boundaries`: グリフ ID `0`、`511`、`512`、`65535`、`Coverage` 形式 1 から 4、予算超過時フォールバック、および壊れたオフセット入力について、`MarkSetPages::covers` が `MarkGlyphSets::covers` と全グリフで一致することを検証する（`crates/sofel-shape/src/layout/mod.rs`）。
- `adr0256_i4_chain_rule_trie_preserves_record_order_with_backtrack`: 短いルールと長い同接頭辞ルールが混在し `backtrack` の成否で優先順位が切り替わるテーブルと、`Gulzar-Regular` 実データで、`ChainRuleTrie` が元の線形照合と同一の出力と `MAX_PREPARED_CHAIN_BYTES` 上限遵守を満たすことを検証する（`crates/sofel-shape/src/layout/chain_rules_tests.rs`）。
- `adr0256_i5_soa_buffer_sync_and_separate_output_consistency`: `Multiple` 置換による `have_separate_output` 遷移、`Ligature` 縮小、`move_to` 後退、`delete_glyphs_inplace`、および合字コンポーネント伝播の後に全 SoA 列と出力 `GlyphBuffer` が整合することを検証する（`crates/sofel-shape/src/buffer.rs`）。
- `adr0256_i6_reused_buffer_lazy_and_advance_cache_zero_alloc`: 計数アロケータ上で `SourceSerifVariable-Roman wght=500` の長短混在 20 行を `into_unicode()` で 2 周させ、2 周目の確保が 0 回であること、さらに別フォント（別 `hmtx`/`HVAR` スライス）または別 `Location`（別 `hb_coords`）への切替時に誤ったキャッシュ値が返らないことを検証する（`crates/sofel-shape/tests/adr0256_allocation.rs`）。
- `adr0256_i7_deferred_lookup_accel_and_builder_assess_once`: [ADR 0252](0252-fast-validation-charstring-check-and-selective-layout-accel.md) の計画テストを更新し、`ShapePlan::new` 直後は到達可能ルックアップも `LookupSlot::Deferred` に留まり `MarkSetPages` も未構築であること、`ShapePlan::with_eager_lookups` では従来どおり到達可能のみ構築し未到達は `Deferred` に留まること、および `ShapePlanBuilder` による複数計画構築で `sanitize::assess` が 1 回しか呼ばれないことを検証する（`crates/sofel-shape/src/plan.rs`）。
- `adr0256_a1_a2_corpus_and_bench_target`: `sofel-conformance` 全コーパスの一致と、`scripts/bench-compare.sh` による `shaping` および `first shaping` の `<= 0.50x` HarfBuzz 達成を手順として確認する。

## トレードオフ

`LookupAccel` の遅延構築結果を `&ShapePlan` 内ではなく `Buffer` 側の `LazyLayoutCache` に置く設計は、1 本の `UnicodeBuffer` を使い捨てる呼び出し形態では各呼び出しが自分の訪問分だけを構築することになる。
しかし、`#![forbid(unsafe_code)]` と `#![no_std]` を保ったまま `ShapePlan: Send + Sync` を維持するには、`&ShapePlan` への安全でない内部可変性（`UnsafeCell` やロックフリー生ポインタ）を持ち込むより、`&mut Buffer` 所有のキャッシュと明示的な `ShapePlan::with_eager_lookups(self) -> Self` を組み合わせる方が型安全で保守しやすい。
また、`Buffer` 自体は [ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md) により複数行ループで `into_unicode()` を通じて再利用されるため、実運用およびベンチマークの連続シェーピングでは 1 行目以降の再構築コストは生じない。

`SoaColumns` への移行は、`Buffer` 内部のコード（特に各スクリプトシェーパーと `buffer.rs`）の読み書きインタフェースを `Info` 参照から列アクセスまたはプロキシへ書き換える作業を伴う。
それでも、公開 API（`UnicodeBuffer` と `GlyphBuffer`）には一切手を触れず、28 バイト AoS から 1D `u32` / `u16` 列へ移すことで `apply_forward` のキャッシュライン効率を数倍に高められるため、HarfBuzz の 20 バイト AoS に対する決定的な優位を築ける。

`ChainRuleTrie` の導入は `PreparedChainRules` のメモリ使用量を少し増やす可能性があるが、最大サイズを既存の `MAX_PREPARED_CHAIN_BYTES`（`8 MiB`）で厳密に制限し、超過時は既存の無確保イテレータ経路へ退避することで安全性を保つ。

## 参考文献

- [docs/research/2026-12-18-beating-hb-ft-by-2x.md](../research/2026-12-18-beating-hb-ft-by-2x.md)
- [docs/research/2026-12-18-sofel-2x-speedup-investigation.md](../research/2026-12-18-sofel-2x-speedup-investigation.md)
- [docs/research/2026-12-18-post-adr0252-bench/raw/bench-post-adr0252.tsv](../research/2026-12-18-post-adr0252-bench/raw/bench-post-adr0252.tsv)
- [crates/sofel-font/src/lib.rs](../../crates/sofel-font/src/lib.rs)
- [crates/sofel-font/src/var.rs](../../crates/sofel-font/src/var.rs)
- [crates/sofel-font/src/hb_glyf.rs](../../crates/sofel-font/src/hb_glyf.rs)
- [crates/sofel-read/src/layout/sanitize/mod.rs](../../crates/sofel-read/src/layout/sanitize/mod.rs)
- [crates/sofel-shape/src/plan.rs](../../crates/sofel-shape/src/plan.rs)
- [crates/sofel-shape/src/font.rs](../../crates/sofel-shape/src/font.rs)
- [crates/sofel-shape/src/buffer.rs](../../crates/sofel-shape/src/buffer.rs)
- [crates/sofel-shape/src/shape.rs](../../crates/sofel-shape/src/shape.rs)
- [crates/sofel-shape/src/layout/mod.rs](../../crates/sofel-shape/src/layout/mod.rs)
- [crates/sofel-shape/src/layout/apply.rs](../../crates/sofel-shape/src/layout/apply.rs)
- [crates/sofel-shape/src/layout/chain_rules.rs](../../crates/sofel-shape/src/layout/chain_rules.rs)
- [ADR 0003: クレート間の依存関係と層構造](0003-crate-layers.md)
- [ADR 0049: HVAR の水平送り幅キャッシュ](0049-hvar-advance-cache.md)
- [ADR 0185: テスト用の計数アロケータでの unsafe 許可範囲](0185-unsafe-counting-allocators-in-tests.md)
- [ADR 0242: 連鎖文脈ルールの事前準備を入れ子ルックアップへ広げフォールバックと RuleSet の確保を省く](0242-include-nested-lookups-in-prepared-chain-rules.md)
- [ADR 0243: CoverageArray 参照の事前索引化と再帰照合位置の固定長再利用](0243-preindex-context-coverages-and-reuse-match-positions.md)
- [ADR 0244: 非圧縮コンテナのゼロコピー参照、shaping_table の判定再利用、テキスト描画ワークの引き渡し](0244-zero-copy-container-shaping-table-and-text-work-reuse.md)
- [ADR 0247: 複数行シェーピングのグループ反復、出力バッファ回収、および AdvanceCache 遅延確保](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)
- [ADR 0252: 検証専用の CFF CharString 解釈と ShapePlan に応じた Layout ルックアップ構築](0252-fast-validation-charstring-check-and-selective-layout-accel.md)
- [ADR 0254: ゼロ確保 gvar と 1 パス輪郭出力および CFF アクセラレータで可変と CFF の輪郭と幅を 0.50x 以下にする](0254-zero-alloc-gvar-streaming-outline-and-cff-accel.md)
