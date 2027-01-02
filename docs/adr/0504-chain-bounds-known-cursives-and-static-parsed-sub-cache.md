# ADR 0504: 連鎖文脈の早期長不足足切り、既知筆記接続高速ループ、およびライフタイムパラメータを持たない ParsedSubCache

Status: accepted-pending
Date: 2027-01-03

## 背景

[root ADR 0503](0503-semitic-props-hebrew-digest-gsub-skip-di-and-syllables.md) 統合後の基準コミット (`base0503`、`7ee6a767`) に対し、`sofel-bench --filter "shaping"` の全 43 項目で 500ms 単一プロセス計測を実施した。
本計測では以降、`CPU` (Central Processing Unit) のサイクル数を `cyc`、実行命令数を `ins`、HarfBuzz を `HB`、対 `HB` 比を `cyc/HB` と `ins/HB`、比較基準との比を `cyc_d` と `ins_d` と表記する。
また、全 43 項目の幾何平均を `ALL`、ウォーム 22 項目の幾何平均を `WARM`、コールド 21 項目の幾何平均を `COLD` と定義する。

この基準計測 (`base0503`) において、`COLD` の 21 項目すべてが `cyc/HB <= 0.50` (`0.2166`) および `ins/HB <= 0.50` (`0.2218`) を維持していた。
一方、`WARM` では `extra/khmer` (`cyc/HB=0.6306`、`ins/HB=0.6244`)、`extra/arabic` (`0.7082`、`0.7480`)、`NotoNastaliqUrdu-Regular | fa-words.txt` (`0.5997`、`0.6510`)、`NotoNastaliqUrdu-Regular | fa-thelittleprince.txt` (`0.5505`、`0.6926`)、`extra/devanagari` (`0.6540`、`0.6579`)、`extra/hebrew` (`0.5218`、`0.5452`)、`NotoSansDevanagari-Regular | hi-words.txt` (`0.5357`、`0.6129`)、および `extra/myanmar` (`0.5911`、`0.6141`) の最終 8 項目 (`Final-8`) が `cyc/HB > 0.50` として残っていた。

これら `Final-8` の残余ホットスポットを削減するため、[root ADR 0502](0502-short-cached-wide-cmap-and-has-lig-props.md) の `AC` (`Additional Candidate`) 群から順に振られた開発連番の候補群 (`AD` 系、`AE` 系、および後続バッチの `AF` 系であり、それぞれ候補番号と派生記号で識別する `AD2`、`AD4`、`AD6`、`AE5`、`AE6a`、`AF1a`、`AF1b`、`AF2a`、`AF2b`、`AF3`) を評価した。
単体評価および合算比較の多くは [root ADR 0502](0502-short-cached-wide-cmap-and-has-lig-props.md) 統合後の基準コミット (`base0502`、`a3f4d069`) 比で実施し、悪化や過剰な回帰を伴った候補を除外した。
そのうえで、決定論的に改善する 3 施策 (`AD6`、`AE5`、および `AF1a`) を `Wave 17` (`w17`、第 17 波の高速化バッチ) の出荷候補スタック (`w17-0504-ship`) として `base0503` へ統合する。

## 決定事項

本 ADR では、`AD6`、`AE5`、および `AF1a` の 3 施策のみを採用し、`AD4`、`AD2`、`AE6a`、`AF3`、`AF2b`、および `AF2a` は単体計測または合算評価での回帰によりすべて棄却してコードには残さない。
いずれの施策でも [root ADR 0020](0020-shaping-foundation.md) で定めた `sofel-shape` の設計基盤、`#![no_std]` (`extern crate alloc`)、`#![forbid(unsafe_code)]`、および [root ADR 0003](0003-crate-layers.md) のゼロ内部可変性制約を維持し、公開 `API` (Application Programming Interface) および C 言語 `ABI` (Application Binary Interface) は変更しない。

1. **`AD6`: 連鎖文脈の早期長不足足切りおよび共用 `match_lookahead` 不変更**
   - [apply.rs](../../crates/sofel-shape/src/layout/apply.rs) の `apply_chain_coverages_unit` 冒頭において、`bt_len > c.buffer.backtrack_len()` または `c.buffer.idx.saturating_add(in_len).saturating_add(la_len) > c.buffer.len` が成り立つときはプリフィルタ呼び出しやマッチングに入らず `false` を返す。
   - 同 [apply.rs](../../crates/sofel-shape/src/layout/apply.rs) の `chain_context_apply_lookup_win` では `!TRACK_UNSAFE` (不安全結合追跡を行わない通常経路) において、`backtrack.0 > c.buffer.backtrack_len()` または `idx.saturating_add(input.0.max(1)).saturating_add(lookahead.0) > c.buffer.len` を満たす場合に即座に `false` を返す。
   - さらに `chain_context_apply_lookup_win` 内の `input.0 <= 1` 経路および `input.0 > 1` で `match_input` が `Ok((match_end, _, fore_cursor))` を返した直後においても、`!TRACK_UNSAFE && lookahead.0 > 0 && match_end.saturating_add(lookahead.0) > c.buffer.len` を検査して `match_lookahead_win` 呼び出しを足切りし、共用ヘルパである `match_lookahead` (`match_lookahead_win`) 自体は [root ADR 0502](0502-short-cached-wide-cmap-and-has-lig-props.md) の `AC5c` で判明した回帰を避けるため変更しない。
   - 後方参照の可用長には `idx` ではなく `c.buffer.backtrack_len()` を用いることで、`have_output` が真 (`Multiple` や `Ligature` により出力長と `idx` が異なる状態) でも `with_eager_lookups` と完全一致させる。

2. **`AE5`: 既知筆記接続高速ループ (`apply_known_cursives`)**
   - [pair_cache.rs](../../crates/sofel-shape/src/layout/pair_cache.rs) の `PairCache` に `raw_cursive_slots` と `probe_cursive_slice` を追加し、筆記接続 (`Cursive`) キャッシュスロットのスライス参照と探索を直接提供する。
   - [gpos.rs](../../crates/sofel-shape/src/layout/gpos.rs) の `reverse_cursive_minor_offset` の可視性を `pub(super)` へ変更し、[apply.rs](../../crates/sofel-shape/src/layout/apply.rs) の高速ループから逆方向連鎖オフセット補正を共有する。
   - [apply.rs](../../crates/sofel-shape/src/layout/apply.rs) に `apply_known_cursives`、`apply_known_cursives_spec` (`IGNORE_MARKS | IGNORE_LIGATURES` および `IGNORE_MARKS` 特殊化)、`apply_known_cursives_dyn`、および `apply_known_cursives_inner` を追加し、`apply_cursives` から呼び出す。
   - 入口条件として水平書字方向 (`LTR` すなわち Left-to-Right または `RTL` すなわち Right-to-Left)、`b.successful`、`!c.per_syllable`、`!b.have_output`、既定無視文字なし (`HAS_DEFAULT_IGNORABLES == 0`)、15 ビット以内ルックアップ番号、`IGNORE_FLAGS` 外のフラグなし、`clean_tail >= len`、`column_word == (index >> 6)`、`!column_tail_only`、`!present.is_empty()`、`GPOS` (Glyph Positioning table) アクティブ化済み、`column_len.min(column.len()) >= len`、および `raw_cursive_slots().is_some()` を検査する。
   - いずれかの入口条件を満たさない場合、または `TTB` (Top-to-Bottom) や `BTT` (Bottom-to-Top) の垂直方向である場合は `KNOWN_FALLBACK` を返す。
   - ループ内でキー未キャッシュ等に遭遇したときは現在の走査位置を `b.idx` に保存して `KNOWN_FALLBACK` で既存ループへ引き継ぎ、末尾まで完走したときは `b.idx` を更新して `KNOWN_DONE` を返す。
   - ループ内部では `SoA` (Structure of Arrays) の各スライス (`codepoints`、`glyph_props`、`clusters`、`masks`、および `pos`) 境界を入口で 1 回だけ確保し、`RTL` (`lookup_flag::RIGHT_TO_LEFT`) フラグ、全 4 種類の `ClusterLevel`、および `max_ops` 減算と `UNSAFE_TO_BREAK` と `UNSAFE_TO_CONCAT` フラグ伝播を既存 `apply_cursives` と等価に処理する。

3. **`AF1a`: ライフタイムパラメータを持たない (`'static` 境界を満たす) 相対位置型 `ParsedSubCache` (512 KiB 上限)、`PARSED_SUB_INVALID` センチネル、および関連不変条件保持**
   - [buffer.rs](../../crates/sofel-shape/src/buffer.rs) に、ライフタイムパラメータを持たず (`'static` 境界を満たし) フォントバイト列先頭からの相対位置を保持する `RawSlice`、`RawCov`、`RawClassDef`、`ParsedSub`、`ParsedSubCache`、`PARSED_SUB_BUDGET_BYTES` (`512 * 1024` バイト、すなわち 512 KiB、Kibibyte)、およびセンチネル定数 `PARSED_SUB_UNSET`、`PARSED_SUB_FALLBACK`、`PARSED_SUB_INVALID` を追加し、`LazySubtableCache::parsed_sub` と `LazyLayoutCache::parsed_subs` へ組み込む。
   - `LazyLayoutCache::reset_tables` は `self.parsed_subs.clear()` を呼んでエントリを消去する一方、内部 `Vec<ParsedSub>` の確保済み容量を保持してバッファ再利用時の再割り当てを抑える。
   - `RawClassDef::get` の形式 1 では `glyph.checked_sub(self.start)` を用いて `glyph < start` のアンダーフローを防ぎ、範囲外グリフに対してクラス `0` を返す。
   - [apply.rs](../../crates/sofel-shape/src/layout/apply.rs) の `ensure_parsed_sub` は `LazySubMeta::raw_slice` から `parse_parsed_sub_gsub` または `parse_parsed_sub_gpos` を呼び、解析失敗時 (`ParsedSub::Invalid`) には `parsed_subs` へ格納せず `LazySubtableCache::parsed_sub` へ `PARSED_SUB_INVALID` を記録し、512 KiB 上限超過時には `PARSED_SUB_FALLBACK` を記録して従来のオンデマンド `parse_sub` 経路へ委譲する。
   - `apply_parsed_gsub` と `apply_parsed_gpos` は解析済み記述子から各適用関数 ([gsub.rs](../../crates/sofel-shape/src/layout/gsub.rs) の `apply_sequence_data`、`apply_alternates_data`、`apply_ligature_set`、`apply_reverse_chain_with`、および [gpos.rs](../../crates/sofel-shape/src/layout/gpos.rs) の `apply_single_value`、`apply_pair_glyph_set`、`apply_pair_class_values`、`apply_cursive_raw`、`apply_mark_base_with`、`apply_mark_lig_with`、`apply_mark_mark_with`、さらに `apply_parsed_context_coverages` と `apply_parsed_chain_coverages` と `MatchFn::RawCoverage`) を直接呼び出して毎回のサブテーブル再パースを省く。
   - なお、`apply_parsed_gpos` の `ParsedSub::GposPairClasses` において `digest_second` 不一致による早抜け時は、`k1 >= u32::from(c1) || c2 == 0` (`k1` は第 1 クラス番号 `class1`、`c1` は第 1 クラス総数 `class1_count`、`c2` は第 2 クラス総数 `class2_count`) を判定し、`c2 == 0` の空クラス表で `c.buffer.idx` が誤って進まないよう修正している。
   - また、[gsub.rs](../../crates/sofel-shape/src/layout/gsub.rs) の `apply_sequence_data` は [root ADR 0502](0502-short-cached-wide-cmap-and-has-lig-props.md) で定めた `set_sequence_component_lig_props` 呼び出しを維持し、`GSUB` (Glyph Substitution table) `Multiple` 経路での `scratch::HAS_LIG_PROPS` 単調追跡を保持する。

## ベンチマーク結果

本計測は `base0503` (`7ee6a767`) と 3 施策を採用した `w17-0504-ship` スタックをローカル環境で `SOFEL_PAIRED_MS=500`、単一プロセス、`sofel-bench --filter "shaping"` の全 43 項目で比較した結果であり、全 43 項目で `HB` とシェーピング出力が一致した。

- `ALL (n=43)`: `cyc_d=0.9967` (`-0.33%`)、`ins_d=0.9965` (`-0.35%`)、`cyc/HB=0.2885 -> 0.2856` (`>0.50` は `8 -> 8`)、`ins/HB=0.2959 -> 0.2948` (`>0.50` は `9 -> 9`)。
- `WARM (n=22)`: `cyc_d=0.9908` (`-0.92%`)、`ins_d=0.9928` (`-0.72%`)、`cyc/HB=0.3792 -> 0.3712` (`>0.50` は `8 -> 8`)、`ins/HB=0.3896 -> 0.3868` (`>0.50` は `9 -> 9`)。
- `COLD (n=21)`: `cyc_d=1.0030` (`+0.30%`)、`ins_d=1.0003` (`+0.03%`)、`cyc/HB=0.2166 -> 0.2171` (`>0.50` は `0 -> 0`)、`ins/HB=0.2218 -> 0.2218` (`>0.50` は `0 -> 0`)。

| 対象 | `cyc_d` | `ins_d` | `cyc/HB` (`base0503 -> w17-0504-ship`) | `ins/HB` (`base0503 -> w17-0504-ship`) | `ins` (`base0503 -> w17-0504-ship`) |
| --- | ---: | ---: | --- | --- | --- |
| `extra/khmer` | `0.8862` | `0.9422` | `0.6306 -> 0.5395` | `0.6244 -> 0.5883` | `6712 -> 6324` |
| `extra/arabic` | `0.9560` | `0.9550` | `0.7082 -> 0.6701` | `0.7480 -> 0.7143` | `12518 -> 11955` |
| `NotoNastaliqUrdu-Regular \| fa-words.txt` | `0.9825` | `0.9713` | `0.5997 -> 0.5944` | `0.6510 -> 0.6324` | `435691571 -> 423204496` |
| `NotoNastaliqUrdu-Regular \| fa-thelittleprince.txt` | `0.9938` | `0.9917` | `0.5505 -> 0.5517` | `0.6926 -> 0.6868` | `417078892 -> 413629989` |
| `extra/devanagari` | `1.0104` | `0.9988` | `0.6540 -> 0.6504` | `0.6579 -> 0.6571` | `12738 -> 12723` |
| `extra/hebrew` | `1.0008` | `0.9990` | `0.5218 -> 0.5143` | `0.5452 -> 0.5447` | `7923 -> 7915` |
| `NotoSansDevanagari-Regular \| hi-words.txt` | `1.0106` | `0.9991` | `0.5357 -> 0.5388` | `0.6129 -> 0.6124` | `124789333 -> 124675672` |
| `extra/myanmar` | `0.9892` | `0.9993` | `0.5911 -> 0.5789` | `0.6141 -> 0.6137` | `11120 -> 11112` |

個別項目ではトレードオフとして `NotoSansDuployan-Regular | duployan.txt` (`ins_d=1.0395`、`cyc_d=1.0144`)、`NotoSansDuployan-Regular | first shaping duployan.txt` (`ins_d=1.0218`、`cyc_d=1.0121`)、および `SourceSerifVariable-Roman | first shaping react-dom.txt` (`ins_d=0.9999`、`cyc_d=1.0216`) に命令数またはサイクル数の増加が見られた。
しかし、これら 3 項目はいずれも `cyc/HB <= 0.50` かつ `ins/HB <= 0.50` の範囲内に収まっており、`>0.50` 超過件数の増加は生じていない。

本バッチの候補選定では、`base0502` (`a3f4d069`) 比の単体計測および合算評価で回帰を示した次の 6 試行を棄却した。
なお、`AF1b` は `Map` の `short_ops` と `present_ops` を事前平坦化する `AF1` 系の派生候補であり、`AF2a` と `AF2b` の合算試験に含めて評価した。

| 試行 | 計測基準 | 内容と主な回帰 | 判定 |
| --- | --- | --- | --- |
| `AD4` | `base0502` 比単体計測 | `short ligature SoA` の `per_syllable` とマーク無し `IGNORE_MARKS` 拡張: `WARM ins_d=1.0014` と悪化 | 棄却 |
| `AD2` | `base0502` 比単体計測 | `apply_ligature_units` の `u16` 先読み比較: `WARM ins_d=1.0021` と悪化 | 棄却 |
| `AE6a` | `base0502` 比単体計測 | 長い単一クラス連鎖の側マスク重複排除: `WARM ins_d=1.0057` および `NotoNastaliqUrdu-Regular \| fa-words.txt` `ins_d=1.0146` と悪化 | 棄却 |
| `AF3` | `base0502` 比合算 (`AE5+AE6a+AF3`、単体未計測) | 1 次元分解 `GPOS` 結合と筆記接続キャッシュ: 合算で `WARM ins_d=1.0056` と悪化 | 除外 |
| `AF2b` | `base0502` 比合算 (`1cd9a423+8fde4bcd`、`AF1a+AF1b+AF2b`、`AF2a` 除外) | `all_digest` 省略と短対および短マークキャッシュ付き `short_warm_gpos`: `COLD cyc_d=1.0266`、`COLD ins_d=1.0214`、`hi-words ins_d=1.0485`、`myanmar ins_d=1.0730`、および `hebrew ins_d=1.1097` と悪化 | 棄却 |
| `AF2a` | `base0502` 比合算 (`w17-0506` スタック、`AF1a+AF1b+AF2a+AF2b`) | `short_warm_gsub` の Indic と Khmer と Hebrew 拡張: `hi-words ins_d=1.1759`、`hebrew ins_d=1.1432`、`khmer ins_d=1.1147`、および `myanmar ins_d=1.0732` と悪化 | 除外 |

## 不変条件

- I1: `apply_chain_coverages_unit` と `chain_context_apply_lookup_win` の `AD6` 早期長不足足切りは、`!TRACK_UNSAFE` 時に `c.buffer.backtrack_len()` と `match_end.saturating_add(lookahead.0)` を基準として長さ不足入力のみを打ち切り、`have_output` が真の入力および `TRACK_UNSAFE == true` の入力を含めて `with_eager_lookups` とシェーピング出力が一致する。
- I2: `apply_known_cursives` は水平書字方向 (`LTR` と `RTL`)、`lookup_flag::RIGHT_TO_LEFT` と `IGNORE_FLAGS` の組み合わせ、全 4 種類の `ClusterLevel`、および `max_ops` 境界において既存 `apply_cursives` ループと同一の返り値、`masks`、`pos`、`broke`、`max_ops`、および `scratch_flags` を生成し、前提条件外 (`!successful`、`HAS_DEFAULT_IGNORABLES`、`per_syllable`、`have_output`、非水平方向、およびキャッシュミス) では `KNOWN_FALLBACK` で既存ループへ安全に引き継ぐ。
- I3: `ParsedSubCache` は総量 `PARSED_SUB_BUDGET_BYTES` (`512 KiB`) を超えて格納せず、超過時は `PARSED_SUB_FALLBACK` によりオンデマンド解析へフォールバックし、解析不能時は `PARSED_SUB_INVALID` を記録して予算を消費せず、`LazyLayoutCache::reset_tables` は確保済み容量を保ったままエントリを消去し、`RawClassDef` 形式 1 は `glyph < start` で `0` を返し、`GposPairClasses` の `c2 == 0` 早期判定と `apply_sequence_data` の `HAS_LIG_PROPS` 更新を含めて `with_eager_lookups` とシェーピング出力が一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `have_output == true` (`Multiple` で `out_len > idx`、または `Ligature` で `out_len < idx`) と `IGNORE_MARKS` 末尾 `la_len` 不足の `ChainContext` 列 (`DEFAULT` および `PRODUCE_UNSAFE_TO_CONCAT`、初回と再利用) | `backtrack_len()` と `match_end + lookahead.0` に基づき判定され、`with_eager_lookups` と同一のグリフ列とクラスタとフラグになる | I1 |
| 筆記接続キャッシュ有り無しの `LTR` と `RTL` 列、4 種 `lookup_props`、4 種 `ClusterLevel`、`max_ops` `-1..=6`、および `HAS_DEFAULT_IGNORABLES` や `per_syllable` や `have_output` や `TTB` 列 | 既知経路と低速経路が完全一致し、条件外入力は `KNOWN_FALLBACK` を返す | I2 |
| `PARSED_SUB_BUDGET_BYTES` 境界飽和、無効 `effective_type = 99`、`reset_tables` 再利用、`RawClassDef` `glyph = start - 1`、長さ `1..=17` の `GSUB` と `GPOS` 列、および `c2 == 0` の `GposPairClasses` | 予算超過や無効時も破綻せず容量を保ち、境界入力と `c2 == 0` を含めて `with_eager_lookups` と出力が一致する | I3 |

## テスト設計

- `ad6_chain_bounds_have_output_and_eager_parity`: [apply.rs](../../crates/sofel-shape/src/layout/apply.rs) の単体テストとして、`Multiple` (`out_len = 3`、`idx = 1`) および `Ligature` (`out_len = 1`、`idx = 3`) による `have_output == true` 状態と `IGNORE_MARKS` 先読み長不足を含む 4 種類の入力列について、`DEFAULT` と `PRODUCE_UNSAFE_TO_CONCAT` の両フラグかつ初回実行と再利用バッファの双方で `with_eager_lookups` 一致を検証する (`I1`)。
- `ae5_apply_known_cursives_parity_and_fallbacks`: [apply.rs](../../crates/sofel-shape/src/layout/apply.rs) の単体テストとして、`apply_cursives` 呼び出しにより `Direction::{Ltr, Rtl}`、4 種類の `lookup_props` (`IGNORE_MARKS | IGNORE_LIGATURES`、`RIGHT_TO_LEFT | IGNORE_MARKS | IGNORE_LIGATURES`、`IGNORE_MARKS`、および `0`)、全 4 種類の `ClusterLevel`、および `max_ops` (`-1..=6`) の全組合せで既知経路と低速経路のパリティを検証し、さらに `apply_known_cursives` 直接呼び出しで `HAS_DEFAULT_IGNORABLES`、`per_syllable`、`have_output`、および `Direction::Ttb` の条件外 4 ケースが `KNOWN_FALLBACK` を返すことを検証する (`I2`)。
- `af1a_parsed_sub_cache_budget_512kib_and_reset_tables_preserves_capacity`: [buffer.rs](../../crates/sofel-shape/src/buffer.rs) の単体テストとして、`PARSED_SUB_BUDGET_BYTES` (`512 KiB`) 上限までの格納と上限到達時の拒否、`LazyLayoutCache::reset_tables` によるエントリ消去と容量維持、および `RawClassDef` 形式 1 の `glyph < start` (`9`) と範囲内 (`10`、`11`) と範囲外 (`12`) のクラス `0` 返却を検証する (`I3`)。
- `af1a_parsed_sub_cache_parity_boundaries_and_budget_fallback`: [apply.rs](../../crates/sofel-shape/src/layout/apply.rs) の単体テストとして、合成 `sfnt` (OpenType フォントコンテナ) 上で `GSUB` (`SingleDelta`、`SingleList`、`Multiple`、`Ligature`) と `GPOS` (`Single`、`PairGlyphs`) を長さ `1`、`4`、`8`、`9`、`12`、`13`、`15`、`16`、`17` および `track_unsafe` 両方で `with_eager_lookups` と照合し、512 KiB 上限飽和時のフォールバック一致も検証する (`I3`)。
  さらに、同テスト内で `GposPairClasses` の `c2 == 0` かつ `digest_second` 不一致時の `idx` と `masks` の `with_eager_lookups` 一致、および `GSUB` 側の `ensure_parsed_sub` による `PARSED_SUB_INVALID` 非課金記録を検証する (`I3`)。

## 受けいれ条件

- A1: `cargo +1.99 fmt --all -- --check`、`cargo +1.99 clippy -p sofel-shape --all-targets -- -D warnings`、`cargo +1.99 test -p sofel-shape`、`cargo +1.99 test -p sofel-conformance --test harfbuzz_shape_dump shape_random_agrees_with_harfbuzz`、および `sofel-bench --once --filter "shaping"` の 43 項目すべてが合格する。
- A2: `scripts/check-deps.sh`、`scripts/check-test-names.sh`、`scripts/ci/count-test-skips.sh` (スキップ 0 件)、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、`scripts/public-api.sh`、および `adr-guard` (`check-status`、`check-numbers`、`links`、`check-range --allow-status origin/main HEAD`) の全検査が合格し、公開 `API` や C 言語 `ABI` の変更がない。
- A3: `base0503` (`7ee6a767`) との 500ms ペア計測で `ALL ins_d < 1.0`、`ALL cyc_d < 1.0`、`WARM ins_d < 1.0`、および `WARM cyc_d < 1.0` を満たし、`COLD` の 21/21 が `cyc/HB <= 0.50` と `ins/HB <= 0.50` を維持したまま `Final-8` 全 8 項目の `ins` が改善し、`>0.50` 超過件数の増加がない。

## 参考文献

- [root ADR 0003](0003-crate-layers.md)
- [root ADR 0020](0020-shaping-foundation.md)
- [root ADR 0502](0502-short-cached-wide-cmap-and-has-lig-props.md)
- [root ADR 0503](0503-semitic-props-hebrew-digest-gsub-skip-di-and-syllables.md)
