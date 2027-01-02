# root ADR 0501: AB1 Chain2 2次元平坦参照表および前方決定トライ

Status: accepted-pending
Date: 2027-01-02

## 背景

シェーピングの既定比較対象である HarfBuzz (以下 `HB`) は `ChainedSequenceContext` 形式 2 (以下 `Chain2`) と `SequenceContext` 形式 2 (以下 `Context2`) の規則集合を線形走査で評価する。
従来の `sofel-shape` は `apply_by_rules` の内部で 4 方向の `mask_key` ハッシュ探索を行った後、残余候補を規則単位で処理していた。
しかし、規則数が大きい定型 2 軸の `Chain2` ルックアップや、後方参照が 0 かつ前方参照が 2 以上で多数の規則を持つ `Chain2` ルックアップでは、4 回のハッシュ探索と規則リスト展開の固定費が支配的になる。
統合先 `origin/main` の `6cda84ec` へ統合される前の `impl/adr0500` ベースライン `23080766` (500ms ペア計測で全 43 項目の `HB` に対するサイクル数 `cyc` の比 `cyc/HB` が `0.2960`、命令数 `ins` の比 `ins/HB` が `0.3001`) において、`NotoNastaliqUrdu` や `extra/devanagari` や `Gulzar` はこの `Chain2` 処理が主要ボトルネックになっていた。

そこで、`LazyLayoutCache` 所有のキャッシュ上で `Chain2` を 2 次元平坦参照表 (`LUT`: Lookup Table) と決定トライで高速化する手法 (以下 `AB1`) を導入する。
ただし、命令キャッシュの肥大化を防ぐ方針 ([root ADR 0500](0500-utf8-two-byte-raw-ligature-pure-pause-and-shaper-dirty.md)) に従い、`AB1` の各要素を個別にペア計測し、`ins` および `cyc` の両方で純増益が確認できた要素だけを採用する。

## 決定

`apply_by_rules` の 4 回 `mask_key` ハッシュ探索の直前に `try_ab1_dispatch` を配置し、公開 `API` (Application Programming Interface) および C 言語 `ABI` (Application Binary Interface) を変更せず、`LazyLayoutCache` が所有する `Ab1Cache` と `LazySubtableCache` が保持する `(ab1_off, ab1_len)` を用いて次の 2 要素を遅延構築する。

1. `AB1` のうち均一 2 次元平坦参照表を構築する手法 (以下 `AB1a`) では、単一クラス `Chain2` の 8 規則 (`MIN_DISPATCH_RULES`) 以上の集合であって全規則が均一な後方参照 1 と追加の入力グリフ数 0 と先読み 1 (`Bt1La1`)、前方先読み 2 (`La2`)、または後方参照 2 (`Bt2`) の形式を満たし、セル数が `4,096` (`MAX_LUT2D_CELLS`) 以下であるものに限り、クラス対から最小規則番号 (`u16`) を 1 回の配列参照で引く平坦表を構築する。
2. `AB1` のうち前方専用決定トライを構築する手法 (以下 `AB1b`) では、後方参照を持たず前方長が 2 以上の 65 規則 (`MIN_FORE_TRIE_RULES`) 以上の単一クラス `Chain2` 集合に限り、入力列 (以下 `AXIS_IN`) と先読み列 (以下 `AXIS_LA`) のクラス識別子で分岐する決定トライ (`try_compile_chain_fore_trie`) を構築し、元規則順の最小一致規則番号と任意軸での先勝ちを保つ。

`apply_ab1_lut2d` および `apply_ab1_trie` は既定無視文字 (`scratch_flags` の `HAS_DEFAULT_IGNORABLES` で検出されるゼロ幅接合子 `ZWJ`、ゼロ幅非接合子 `ZWNJ`、その他の既定無視文字) を含むバッファであっても直ちに全体を諦めず、歩進先の実グリフに対して `may_skip_kept_flags` がスキップ判定保留 (`Skip::Maybe`) を返した段階でのみ `None` を返して既存マスク経路へフォールバックする。
これにより、既定無視文字を含む単語中の大部分の非無視文字近傍では `AB1` が適用され、実際にスキップ判定が要る箇所だけが既存経路と一致する。
また、`LazySubtableCache` に `ab1_off` と `ab1_len` を保持し、`shape_count == 0` の初回実行 (以下 `COLD`) では同一集合への到達回数が `AB1_COLD_COMPILE_HITS` (`4`) に達するまで構築を遅延させ、`reset_tables` で `Ab1Cache` を破棄し、2 回目以降または長文のウォーム実行 (以下 `WARM`) では初回到達時に構築する。
さらに、`try_ab1_dispatch` 以外の部分へ大きな検索構造を展開しないため、`apply_by_rules` のインライン部には定数比較の判定条件だけを置き、構築器 (`ab1_maybe_compile`) と実行器 (`apply_ab1_lut2d` および `apply_ab1_trie`) を `#[inline(never)]` で分離する。

### 個別検証の結果と不採用事項

リベース前コミット `23080766` (統合先 `origin/main` の `6cda84ec` に対応) を基準とした 500ms ペア計測 (ベースラインに対する `cyc` の比を `cyc_d`、`ins` の比を `ins_d` と表記する) で 3 要素を個別評価した結果は次のとおりである。

- `AB1a` 単独では全体 `cyc_d=0.9819` かつ `ins_d=0.9999` となり、`NotoNastaliqUrdu fa-words` で `cyc_d=0.9200` かつ `ins_d=0.9863`、`NotoNastaliqUrdu fa-thelittleprince` で `cyc_d=0.8948` かつ `ins_d=0.9956`、`extra/devanagari` で `cyc_d=0.9958` かつ `ins_d=0.9982` を達成したため採用した。
- `AB1b` のうち `Context2` トライと `min_rules=8` の `Chain2` 前方トライの併用は `Gulzar fa-thelittleprince` で `ins_d=0.5478` と大幅改善した一方、`NotoNastaliqUrdu` で `Context2` が `apply_by_rules` のマスク早抜けより低速となり `ins_d=1.0644` へ悪化したため、`Context2` トライを不採用とし、`Chain2` 前方トライも `NotoNastaliqUrdu` の 62 規則集合を外す 65 規則以上に限定して採用した。
- `AB1` のうち後方参照 (`bt >= 1`) を含む多軸 `Chain2` 決定トライ (以下 `AB1c`) は全体 `cyc_d=1.0070` かつ `ins_d=1.0018` (`NotoNastaliqUrdu fa-thelittleprince` が `ins_d=1.0147`、`extra/myanmar` が `ins_d=1.0215`) と悪化したため不採用とし、コードを除去した。

採用構成 (`AB1a` および `MIN_FORE_TRIE_RULES=65` の `AB1b` 前方 `Chain2` トライ) の `23080766` に対する 500ms 最終ペア計測の結果は次のとおりである。

- 全体 43 項目 (以下 `ALL`) は `cyc_d=0.9714`、`ins_d=0.9871`、`cyc/HB` が `0.2960` から `0.2895` (`0.50` 超 8 件)、`ins/HB` が `0.3001` から `0.2966` (`0.50` 超 9 件) となった。
- `WARM` 22 項目は `cyc_d=0.9491`、`ins_d=0.9754`、`cyc/HB` が `0.3995` から `0.3822`、`ins/HB` が `0.4010` から `0.3913` となった。
- `COLD` 21 項目は `cyc_d=0.9954`、`ins_d=0.9995`、`cyc/HB` が `0.2162` から `0.2163` となり、`cyc/HB` と `ins/HB` の両方で全 21 項目が `0.50` 以下を維持した。
- 個別項目では `Gulzar fa-thelittleprince` が `cyc_d=0.6466` (`ins_d=0.6321`)、`Gulzar fa-words` が `cyc_d=0.8391` (`ins_d=0.9347`)、`NotoNastaliqUrdu fa-words` が `cyc_d=0.8762` (`ins_d=0.9868`、`cyc/HB` `0.6836` から `0.6168`)、`NotoNastaliqUrdu fa-thelittleprince` が `cyc_d=0.8879` (`ins_d=0.9916`、`cyc/HB` `0.6392` から `0.5869`)、`extra/devanagari` が `ins_d=0.9982` となった。

## 設計

[root ADR 0003](0003-crate-layers.md) と [root ADR 0020](0020-shaping-foundation.md) に従い、`crates/sofel-shape/src/layout/context_trie.rs` は `#![no_std]` および `#![forbid(unsafe_code)]` の範囲で `Ab1Cache` とコンパイル処理を提供する。
`crates/sofel-shape/src/layout/rules.rs` の `List` はサイズ 16 バイトを保ったまま `subtable: u16` と `set_index: u16` および `LIST_SINGLE_CLASS_CHAIN` フラグを保持し、`try_ab1_dispatch` が追加ハッシュ探索なしに対象サブテーブルと集合番号へ到達できるようにする。
`Ab1Cache` は 1 バッファあたり `MAX_AB1_BYTES` (`1 MiB`、`ab1.slots` は算定対象外) および `MAX_AB1_SLOTS` (`65,536`) と 1 サブテーブルあたり `MAX_AB1_SETS_PER_SUBTABLE` (`8,192`) の上限を持ち、上限超過時は `LazySubtableCache::ab1_len` に無効番兵 `AB1_DISABLED` (`u32::MAX`) を設定して以後の再走査を抑止し、クラス範囲外や先頭入力グリフが合字基底または合字成分 (`lig_id_at(idx) != 0`) かつ `has_in` が真の場合は `None` を返して既存マスク経路へ安全に委譲する。

## 不変条件

- I1: 2 次元平坦参照表と前方専用決定トライのいずれも同一クラス入力に対して元規則順の最小規則番号を優先し、短い先行規則が長い後続規則より先に一致する場合は先行規則を選択する。
- I2: 既定無視文字、マーク除外フラグ、マークフィルタ集合、`lookup_mask`、音節境界 (`per_syllable`)、合字成分、およびテーブル範囲外クラスに対して、既存マスク経路および事前構築計画 (`with_eager_lookups`) と同一のグリフ列と位置とフラグを返す。
- I3: `Ab1Cache` は `LazyLayoutCache` 所有で内部可変性を持たず、`reset_tables` で初期化され、`COLD` 初回は `AB1_COLD_COMPILE_HITS` 到達まで構築を遅延し、超過サブテーブルは `AB1_DISABLED` で即座にスキップし、ウォーム済み再利用バッファにおける連続シェーピングは 0 回のヒープ割り当てで完了する。

## テスト設計

- `::tests::adr0501_i1_lut2d_first_match_wins_and_bt2_kind`: `crates/sofel-shape/src/layout/context_trie.rs` で I1 (`Bt1La1` 重複規則優先、`La2` 境界 `4096`/`4097`、および `Bt2` 構築) を検証する。
- `::tests::adr0501_i1_chain_fore_trie_min_rule_and_bt_rejection`: `crates/sofel-shape/src/layout/context_trie.rs` で I1 (前方トライの最小規則優先、多段 `AXIS_IN`、混合 `(in=1, la=1)`、空集合と不正入力、および `bt > 0` 拒否) を検証する。
- `::class_cache_tests::adr0501_i3_whitebox_ab1_lut_trie_cold_hits_and_disabled_sentinel`: `crates/sofel-shape/src/layout/apply.rs` で I3 (`AB1_COLD_COMPILE_HITS = 4` の遅延構築、`luts`/`tries` 構築確認、および `AB1_DISABLED` 番兵) を検証する。
- `adr0501_i1_chain_lut2d_and_fore_trie_rule_order_parity`: `crates/sofel-shape/tests/adr0501_context_tries.rs` で I1 (`Bt1La1`、`La2`、`Bt2`、66 規則と混合前方トライの先勝ち、空集合やヌル規則との共存、および `with_eager_lookups` 一致) を検証する。
- `adr0501_i2_di_ignore_marks_mark_set_mask_syllable_and_oor_parity`: `crates/sofel-shape/tests/adr0501_context_tries.rs` で I2 (`ZWJ` と `ZWNJ`、マーク除外および基底と合字除外、`MarkAttachmentType`、Glyph Definition table `GDEF` マークフィルタ集合、文脈代替 `calt` 部分範囲マスク、デーヴァナーガリー `per_syllable` 境界、合字 `lig_id != 0` 委譲、`GPOS`、およびクラス範囲外) を検証する。
- `adr0501_i3_warm_reused_buffer_zero_alloc_and_reset_parity`: `crates/sofel-shape/tests/adr0501_context_tries.rs` で I3 (ウォーム後 0 回割り当て、複数 `ShapePlan` 再利用、およびフォント切替時の再設定整合) を検証する。

## 受けいれ条件

- A1: `cargo +1.99 test -p sofel-shape`、`shape_random_agrees_with_harfbuzz`、および `sofel-bench --once --filter "shaping"` の 43 項目すべてが合格する。
- A2: `scripts/check-deps.sh`、`scripts/check-test-names.sh`、`scripts/ci/count-test-skips.sh` (`0`)、`scripts/check-capi.sh` (`2442`)、および `adr-guard` (`check-status`、`check-numbers`、`links`、`check-range --allow-status origin/main HEAD`) の全検査が合格し、公開 `API` や C 言語 `ABI` の変更がない。
- A3: `23080766` (統合先 `origin/main` の `6cda84ec` に対応) との 500ms ペア計測で `ALL ins_d < 1.0`、`WARM ins_d < 1.0`、かつ `COLD` 全 21 項目が `cyc/HB` と `ins/HB` の両方で `0.50` 以下を維持する。

## 参考文献

- [root ADR 0003](0003-crate-layers.md)
- [root ADR 0020](0020-shaping-foundation.md)
- [root ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- [root ADR 0497](0497-chain-fmt3-single-pass-known-marks-fused-rotate-and-sequence-sync.md)
- [root ADR 0500](0500-utf8-two-byte-raw-ligature-pure-pause-and-shaper-dirty.md)
