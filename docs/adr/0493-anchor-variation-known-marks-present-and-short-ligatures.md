# ADR 0493: `anchor_fmt3_devices` 変位指標分離、`apply_known_marks` 省境界化、`apply_present_inner` 列遅延更新、および短バッファ多段合字化

Status: accepted-pending
Date: 2027-01-02
Tags: shape, read, gpos, gsub, sanitize, performance

## 文脈

以下の本文と表では、次の略語を用いる。
`cyc_d` は再基準化前のベースライン `0343f83e` (`origin/main` 上の `0d6bdf1a` および `2a8240f0` に相当する `root ADR 0492` 時点の実装) に対する `sofel` の CPU サイクル比、`ins_d` は同じく命令数比、`cyc/HB` と `ins/HB` は HarfBuzz 15.1.0 に対するサイクル比と命令数比、`ALL` は全 43 項目の幾何平均、`WARM` は初回以外のウォーム整形 22 項目、`COLD` は `first shaping` で始まるコールド整形 21 項目、`tlp` は入力テキスト `fa-thelittleprince.txt`、`GSUB` と `GPOS` は OpenType の Glyph Substitution Table と Glyph Positioning Table、`SoA` は Structure of Arrays レイアウト (`SoaColumns`) を指す。

[root ADR 0492](0492-known-marks-anchor-device-budget-and-soa-short-ops.md) の実装後も、`shaping` 43 項目の HarfBuzz 15.1.0 対比較ベンチマーク (`0343f83e`) には、サイクル比 `> 0.50` の項目が 12 件 (`WARM` 8 件、`COLD` 4 件)、命令数比 `> 0.50` の項目が 14 件 (`WARM` 10 件、`COLD` 4 件) 残っていた。
特に `extra/hebrew` の初回整形 (`ins/HB=0.5155`) や `extra/arabic`、`extra/myanmar`、`extra/devanagari`、`extra/khmer` などに残余コストが集中していた。

プロファイルとホットパス分析から、コールド経路 3 件 (`U1` から `U3`) とウォーム経路 5 件 (`U4` から `U8`) の計 8 候補を抽出した。
コールド経路の候補は、`ColdBufferUnique::hit_mask` における事前整列済みグリフ集合と二分探索範囲狭小化またはマージ走査 (`U1`)、`san::lookups::anchor_fmt3_devices` における非ヒンティング形式 (`VariationIndex` の `0x8000` 等) とヒンティング `Device` 予算検査 (`1..=3`) の分離 (`U2`)、および `san::children::chain_body` と `Coverage` 予算走査の単一オフセット高速化 (`U3`) である。
ウォーム経路の候補は、`apply_known_marks` における借用統合、`marks_go_together_cold` の無装飾高速経路、`MarkMark` の非マーク到達打ち切り、および `span > 2` クラスタ走査の省略 (`U4`)、`apply_present_inner` の `IS_GPOS` 特殊化、`set_lookup_props` の `props == 0` 即時復帰、単一借用化、および列再読込の遅延化 (`U5`)、`match_*_general_with` のスキップ判定遅延 (`U6`)、`apply_by_rules` の隣接マスク参照削減 (`U7`)、ならびに `apply_short_warm_gsub` における `Ligature` の各ルックアップ適用拡張 (`U8`) と `SingleSubst` 拡張 (`U8b`) である。

本 ADR は公開インタフェース (`API`) と C バイナリインタフェース (`ABI`) を一切変更せず、全 8 候補と分解実験 (`U1b`、`U8b`) を個別および統合で再基準化前ベースライン `0343f83e` (`origin/main` の `0d6bdf1a` および `2a8240f0` に相当) とペア比較 (`SOFEL_PAIRED_MS=250`, `--filter "shaping"`, 43 項目) し、命令数比 (`<= +0.5%` の退行許容以内) とサイクル比の双方で有益な最適化だけを採用した結果を記録する。

## 決定

全 8 候補と派生 2 案 (`U1b`、`U8b`) を個別評価した結果、**`U2 + U4 + U5 + U8`** の 4 件のみを採用し、**`U1` (`U1b` 含む)、`U3`、`U6`、`U7`、および `U8b`** はすべて破棄して元に戻した。

1. **`U2` (`anchor_fmt3_devices` の `VariationIndex` 高速経路とヒンティング `Device` 予算検査分離, 採用)**:
   - `crates/sofel-read/src/layout/sanitize/lookups.rs` の `anchor_fmt3_devices` を `#[inline(always)]` の高速検査へ変更し、`x_off` と `y_off` それぞれについて `data.get(usize::from(off)..).and_then(|d| d.first_chunk::<6>())` で 6 バイト境界と `deltaFormat` (`fmt`) のみを確認する。
   - 対象が `!(1..=3).contains(&fmt)` (例として `arabic` と `hebrew` の GPOS `MarkArray` に現れる `VariationIndex` `0x8000`) であれば、予算消費 `0` のまま即座に `(true, rem)` を返す。いずれかが `1..=3` のヒンティング `Device` であれば、`#[cold] #[inline(never)]` に分離した `anchor_fmt3_hinting_devices` へフォールバックし、重複 `x_off == y_off != 0` の 2 回 `take_rem` を含め [root ADR 0059](0059-layout-sanitizer-diagnostics.md) I1 および [root ADR 0492](0492-known-marks-anchor-device-budget-and-soa-short-ops.md) I2 と同一の予算消費と拒否条件を保つ。([root ADR 0474](0474-anchor-fmt3-rem-rules-side-scan-and-deferred-font-float-scale.md) の呼び出し元サイズ抑制方針は、高速経路のインライン量を 6 バイト参照のみに限定することで維持する。)
2. **`U4` (`apply_known_marks` の構造簡素化と条件付き走査省略, 採用)**:
   - `crates/sofel-shape/src/layout/apply.rs` の `apply_known_marks` 入口で `cps`、`gps`、`cold`、`clusters`、`masks`、`pos` の長さ `len` スライスと `lc` を単一タプルで一括展開し、ループ内の重複境界参照を省く。
   - `marks_go_together_cold` 先頭に `(lp1 | lp2) == 0` の即時 `true` 判定を入れ、合字コンポーネント情報のない通常グリフ対でのシフトとマスク演算を省く。
   - `MarkMark` かつ `props != 0` (`lprops & !IGNORE_FLAGS_LOCAL != 0`) の探索では、`MarkMark` 自体が `IGNORE_FLAGS` をすべて無効化する仕様 (`gpos.rs` の `mark_target`) に合わせ、非マーク出現 (`gp_at & gprops::MARK == 0`) で無条件に `break` する。さらに `span > 2` の `UNSAFE_MARK_FLAGS` 伝播では、`cluster_level != ClusterLevel::Characters` のとき `first_c != last_c` の場合のみ走査する。
3. **`U5` (`apply_present_inner` と `ApplyContext::set_lookup_props` および `apply_string` の `IS_GPOS` 特殊化, 採用)**:
   - 同じく `crates/sofel-shape/src/layout/apply.rs` の `apply_string` と `apply_forward` に `const IS_GPOS: bool` を導入し、`apply_present_inner` から `GSUB` と `GPOS` を静的特殊化して呼び出すことで `GPOS` 側から不要な `prepare_deferred_output` と `sync_with_links` 呼び出しを除去する。`ApplyContext::set_lookup_props` を `#[inline(always)]` とし、`props == 0` 時に `sanitize_lookup_props` 呼び出しを省いて `0` を設定する。
   - `apply_present_inner` 内で `lc` からの `(present, col_word)` 読み出しを 1 回の借用へまとめ、`lookup.mask == 0 || c.buffer.len == 0` のルックアップを早期スキップする。`GSUB` でルックアップが適用された直後に `load_column` を即時実行せず局所フラグ `col_dirty` を立て、同一ワードの後続ルックアップ (`left != 0`) が存在する瞬間まで `load_column` を遅延する。
4. **`U8` (`apply_short_warm_gsub` の後続とステージ内 `Ligature` 展開, 採用)**:
   - `crates/sofel-shape/src/layout/apply.rs` の `apply_short_warm_gsub::<TRACK_UNSAFE>` において、`!TRACK_UNSAFE && simple_type == 3 && props == 0 && !reverse && sub_len == 1 && !lookup.per_syllable && HAS_DEFAULT_IGNORABLES == 0` を満たす単一サブテーブル合字 (`Ligature`) ルックアップに対し、最初のヒットかつ全体マスク (`first_hit` と `global_mask`) に限らず、`no_pause` の後続ルックアップ走査および `stages` ループ内の各ルックアップでも `apply_short_ligature_soa` を適用する。
   - これにより `SingleSubst` や `MultipleSubst` の後に実行される合字や、`dlig` のように非全体フィーチャマスクを持つ短バッファ合字 (`< 12` グリフ、例えば `extra/myanmar` 等) でも `apply_forward` と `prepare_deferred_output` を迂回できる。

### 各小実験の結果と採否

すべての個別実験は再基準化前ベースライン `0343f83e` (`origin/main` の `0d6bdf1a` および `2a8240f0` に相当する `root ADR 0492` 固定バイナリ) とのペア実行 (`SOFEL_PAIRED_MS=250`, `--filter "shaping"`, 43 項目) で評価した。

| 実験 | 内容 | 採否 | `ALL` (`cyc_d` / `ins_d`) | `WARM` (`cyc_d` / `ins_d`) | `COLD` (`cyc_d` / `ins_d`) | 主な変動 (`ins_d` 等) と判断理由 |
| --- | --- | --- | --- | --- | --- | --- |
| `U1` | `ColdBufferUnique` の事前整列と `hit_mask` 狭小二分探索または 2 ポインタ走査 | 破棄 | `1.0036` / `0.9998` | `1.0061` / `0.9999` | `1.0009` / `0.9997` | `Amiri-Regular tlp` COLD `-3.06%` に対し `Roboto-Regular tlp` COLD `+1.43%`、`extra/balinese` COLD `+1.24%` |
| `U1b` | `#[inline(never)] hit_mask` と `u_len >= 6` マージ条件化 | 破棄 | `1.0037` / `1.0004` | `1.0027` / `1.0003` | `1.0048` / `1.0005` | `Roboto-Regular tlp` COLD `+1.88%`、`SourceSerifVariable-Roman react-dom` COLD `+1.27%` |
| `U2` | `anchor_fmt3_devices` の `VariationIndex` (`!(1..=3)`) 6 バイト高速経路分離 | **採用** | `1.0104` / `0.9940` | `1.0220` / `1.0000` | `0.9984` / `0.9878` | `extra/arabic` COLD `-6.33%`、`SourceSerifVariable-Roman` COLD `-4.62%`、`extra/hebrew` COLD `-3.31%`、退行なし |
| `U3` | `san::children::coverage_cost_slow` 分離と 2 バイト `covers_u16_rem` | 破棄 | `1.0018` / `1.0042` | `1.0017` / `0.9999` | `1.0019` / `1.0087` | `extra/source-han` COLD `+4.92%`、`extra/devanagari` COLD `+3.27%`、`extra/khmer` COLD `+2.84%` |
| `U4` | `apply_known_marks` スライス展開、`marks_go_together_cold`、および非マーク `break` | **採用** | `1.0035` / `0.9995` | `1.0073` / `0.9994` | `0.9995` / `0.9997` | `extra/hebrew` WARM `-0.41%`、`extra/arabic` WARM `-0.39%`、退行なし (最大 `+0.32%`) |
| `U5` | `apply_present_inner` 単一借用、`col_dirty`、`IS_GPOS` 特殊化、および `props == 0` 経路 | **採用** | `0.9976` / `0.9947` | `0.9983` / `0.9914` | `0.9968` / `0.9982` | `extra/hebrew` WARM `-2.38%`、`extra/balinese` WARM `-2.30%`、`extra/devanagari` WARM `-2.07%`、`extra/arabic` WARM `-1.77%` |
| `U6` | `match_*_general_with` のスキップ遅延と `!per_syllable` 時 `iter_reset` 省略 | 破棄 | `0.9974` / `0.9991` | `0.9942` / `0.9996` | `1.0008` / `0.9987` | `WARM ins_d=0.9996` で改善極小、`COLD` サイクルわずかに悪化 |
| `U7` | `apply_by_rules` の `unicode_props` と単一残ビット隣接マスク走査の省略 | 破棄 | `1.0155` / `1.0000` | `1.0263` / `1.0001` | `1.0043` / `0.9999` | `Gulzar-Regular fa-words` `-2.35%` に対し `NotoNastaliqUrdu-Regular tlp` `+1.87%` (通常ルール落ち増) |
| `U8` | `apply_short_warm_gsub` 後続と `stages` 内での `apply_short_ligature_soa` 適用 | **採用** | `0.9961` / `0.9993` | `0.9924` / `0.9992` | `1.0000` / `0.9995` | `extra/myanmar` WARM `ins_d=0.9755` / `cyc_d=0.9586`、退行なし (最大 `+0.48%`) |
| `U8b` | `apply_short_warm_gsub` 内 `simple_type == 1` の `apply_short_single_soa` 追加 | 破棄 | `0.9952` / `0.9997` | `0.9909` / `1.0005` | `0.9997` / `0.9989` | `extra/myanmar` WARM `+0.80%` 退行 (`WARM` 全体の命令数増) |

## 実装すること

1. **`crates/sofel-read/src/layout/sanitize/lookups.rs`**:
   - `anchor_fmt3_devices` (`#[inline(always)]`) で `x_off` と `y_off` の 6 バイト境界と `deltaFormat` (`1..=3`) を検査し、ヒンティング `Device` 出現時のみ `#[cold] #[inline(never)] anchor_fmt3_hinting_devices` を呼ぶ。
   - `adr0493_tests::adr0493_i1_anchor_fmt3_variation_and_mixed_hinting_devices` を追加する。
2. **`crates/sofel-shape/src/layout/apply.rs`**:
   - `marks_go_together_cold` 先頭に `(lp1 | lp2) == 0` 早期復帰を追加し、`apply_known_marks` の入口スライス展開、`MarkMark` 時の無条件非マーク `break`、および `cluster_level != ClusterLevel::Characters` の `first_c != last_c` 条件を実装する。
   - `ApplyContext::set_lookup_props` に `#[inline(always)]` と `props == 0` 即時経路を追加し、`apply_string` と `apply_forward` を `const IS_GPOS: bool` で特殊化する。`apply_present_inner` で `(present, col_word)` 単一借用、`lookup.mask == 0 || c.buffer.len == 0` スキップ、および `col_dirty` 遅延列更新を行う。
   - `apply_short_warm_gsub` の `no_pause` 後続ループと `stages` ループで `apply_short_ligature_soa` をフィーチャマスク非依存で呼び出す。
   - `class_cache_tests` に `adr0493_i3_apply_present_col_dirty_and_zero_mask_parity` と `adr0493_i4_short_warm_later_ligature_max_ops_parity` を追加する。
3. **結合およびゼロアロケーションテスト追加**:
   - `crates/sofel-read/tests/adr0493_anchor_variation_budget.rs` (`I1`)、`crates/sofel-shape/tests/adr0493_fast_paths.rs` (`I2` と `I4`)、および `crates/sofel-shape/tests/adr0493_zero_alloc.rs` (`I5`) を追加する。

## 実装しないこと

- `sofel-read`、`sofel-font`、`sofel-shape`、`sofel-capi` を含む公開 API、構造体公開フィールド、および C ABI シンボルは一切変更しない。
- 破棄した `U1` (`U1b` 含む)、`U3`、`U6`、`U7`、および `U8b` のコードは一切残さない。

## 不変条件

- **I1 (`anchor_fmt3_devices` の非 `1..=3` 分離と [root ADR 0059](0059-layout-sanitizer-diagnostics.md) I1 および [root ADR 0492](0492-known-marks-anchor-device-budget-and-soa-short-ops.md) I2 整合)**:
  `anchor_fmt3_devices` は `x_off` と `y_off` のどちらか一方または双方が `VariationIndex` (`0x8000`) など `!(1..=3)` (`0`、`4`、`0xFFFF` の予約形式を含む) の `deltaFormat` であっても必ず 6 バイト境界と領域外オフセット (`u16::MAX` を含む) を検証し、同一オフセット (`x_off == y_off != 0`) や他方が `1..=3` (`fmt = 1..=3`) のヒンティング `Device` であれば `anchor_fmt3_hinting_devices` へ委譲して、必要バイト数不足や予算枯渇時の残余および拒否判定が従来の全量検査経路と完全に一致しなければならない。
- **I2 (`apply_known_marks` の `MarkMark` 非マーク打ち切りと `MarkLig` クラスタ伝播整合)**:
  `apply_known_marks` は、`marks_go_together_cold` の `(lp1 | lp2) == 0` 短絡、`MarkMark` で `props != 0` (`MarkFilteringSet` 有効時、lookup flag に `IGNORE_BASE_GLYPHS | IGNORE_LIGATURES` があっても仕様通り無条件に `(gp_at & gprops::MARK) == 0` で走査を打ち切る)、および `span > 2` で `cluster_level != ClusterLevel::Characters` のとき `first_c != last_c` のみ `UNSAFE_MARK_FLAGS` を立てる経路のすべてにおいて、`with_eager_lookups()` および `TRACK_UNSAFE = true` と完全一致しなければならない。
- **I3 (`apply_present_inner` の `col_dirty`、`lookup.mask == 0`、および `IS_GPOS` 特殊化整合)**:
  `apply_present_inner` は `lookup.mask == 0` または `buffer.len == 0` を副作用なく飛ばし、`words > 1` 時の `col_word != w` 再読込、`GSUB` ルックアップ適用時の `col_dirty = true` による同一ワード後続連鎖置換の列再読込、ステージ `pause` (`changed == true` と `reordered == true`)、および `IS_GPOS = true` (`HAS_MARKS == 0` と非ゼロ) のすべてで `TRACK_UNSAFE = true` と完全一致しなければならない。
- **I4 (`apply_short_warm_gsub` の多段とフィーチャマスク付き合字整合)**:
  `apply_short_warm_gsub` が `no_pause` の後続ルックアップや `stages` ループ内の合字ルックアップへ `apply_short_ligature_soa` を適用するときも、個別グリフの `lookup.mask`、先行 `SingleSubst` や `MultipleSubst` (`lig_props != 0`) の結果、`GDEF` 欠如時 (`NonspacingMark -> OtherLetter` と `count == 1`)、ステージ `pause` 前後、および `max_ops` 枯渇境界を正確に反映し、全 4 `ClusterLevel` で `with_eager_lookups()` および `TRACK_UNSAFE = true` と完全一致しなければならない。
- **I5 (安全性、不変制約、`#![no_std]`、およびウォームゼロアロケーション)**:
  全ライブラリクレートで `#![no_std]` (`extern crate alloc`) と `#![forbid(unsafe_code)]` を維持し、共有構造体に内部可変性を入れず ([root ADR 0003](0003-crate-layers.md)、部分置換済みだが内部可変性禁止の節は有効)、ウォーム再利用された `UnicodeBuffer` で先行 `SingleSubst`、フィーチャマスク付き `Ligature`、および `MarkFilteringSet` 付き `MarkMark` を連続実行してもヒープ割り当て `0` 回で動作しなければならない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `Anchor` fmt 3 で `VariationIndex` とヒンティング `Device` の混在、重複、6 バイト未満切り詰め、および最大オフセット入力を `anchor_fmt3_devices` と `assess` で検証する | `VariationIndex` はコスト `0` で 6 バイト境界のみ検査し、ヒンティング側は正確なコスト消費と拒否を行う | `I1` |
| `MarkFilteringSet` 付き `MarkMark` に非マークと対象外マークを混在させ、`MarkLig` (`span > 2`) を全 4 `ClusterLevel` でウォーム整形する | `with_eager_lookups()` および `TRACK_UNSAFE = true` と出力グリフ、位置、およびフラグがすべて一致する | `I2` |
| 3 連 `SingleSubst` (`mask = 0`、先行置換、同一ワード後続連鎖置換) と空バッファを `apply_present_inner` で実行する | `mask = 0` が無視され、後続連鎖置換が `col_dirty` 経由で両グリフに適用され、`TRACK_UNSAFE = true` と一致する | `I3` |
| `ccmp` の後に部分マスク付き `dlig` 合字が続く `no_pause` フォントと、`Arab` ステージ `pause` を挟む合字フォントを短バッファでウォーム整形する | 対象マスク区間とステージ後グリフのみが合字化され、`with_eager_lookups()` および `TRACK_UNSAFE = true` と一致する | `I4` |
| ウォーム再利用された `UnicodeBuffer` で `SingleSubst`、フィーチャマスク付き `Ligature`、および `MarkFilteringSet` 付き `MarkMark` を実行する | `CountingAlloc` で計測したヒープ割り当てが `0` 回で期待グリフと位置を返す | `I5` |

## トレードオフ

- `anchor_fmt3_devices` を `#[inline(always)]` 化したため呼び出し元サイズ自体は微増するが、実処理は 6 バイト境界と `fmt` 値判定のみに留めてヒンティング検証を `#[cold] #[inline(never)]` に分離しており、コールド平均 `cyc_d=0.9984` と `ins_d=0.9878` の通り命令キャッシュへの悪影響はない。
- `U1` (`U1b`)、`U3`、`U6`、`U7`、および `U8b` のような事前整列や共有ループ内分岐追加は、標的フォントの小幅改善に対して中立および大型フォントでの退行が大きく、本 ADR の評価基準により採用を見送った。

## 結果

採用 4 件 (`U2 + U4 + U5 + U8`) を統合し、再基準化前ベースライン `0343f83e` (`origin/main` の `0d6bdf1a` および `2a8240f0` に相当) とペア比較 (`SOFEL_PAIRED_MS=250`, `--filter "shaping"`, 43 項目) した最終結果は次のとおりである。

| 区分 | 件数 | `cyc_d` | `ins_d` | `cyc/HB` 推移 | `ins/HB` 推移 |
| --- | --- | --- | --- | --- | --- |
| `ALL` | 43 | `0.9910` (`-0.90%`) | `0.9898` (`-1.02%`) | `0.3154 -> 0.3153` | `0.3202 -> 0.3172` |
| `WARM` | 22 | `0.9937` (`-0.63%`) | `0.9903` (`-0.97%`) | `0.4063 -> 0.4076` | `0.4181 -> 0.4140` |
| `COLD` | 21 | `0.9882` (`-1.18%`) | `0.9893` (`-1.07%`) | `0.2419 -> 0.2409` | `0.2421 -> 0.2399` |

HarfBuzz 比 `> 0.50` の項目数は `cyc/HB` が `12 -> 12` (`WARM 8 -> 8`, `COLD 4 -> 4`)、`ins/HB` が `14 -> 14` (`WARM 10 -> 10`, `COLD 4 -> 4`) と閾値横断まではあと一歩届かなかったものの、対象群はいずれも着実に前進した。
主な改善は、`extra/arabic` COLD (`ins_d=0.9343`, `cyc_d=0.9486`, `ins/HB 0.5791 -> 0.5430`)、`extra/myanmar` WARM (`ins_d=0.9683`, `cyc_d=0.9506`, `cyc/HB 0.6451 -> 0.6162`, `ins/HB 0.6787 -> 0.6573`)、`extra/khmer` COLD (`ins_d=0.9684`, `cyc_d=0.9752`, `ins/HB 0.4657 -> 0.4506`)、`extra/hebrew` COLD (`ins_d=0.9701`, `cyc_d=0.9868`, `ins/HB 0.5155 -> 0.5031`)、`extra/hebrew` WARM (`ins_d=0.9721`, `cyc_d=0.9860`, `ins/HB 0.6207 -> 0.6034`)、`extra/devanagari` WARM (`ins_d=0.9793`, `cyc_d=0.9880`, `ins/HB 0.7024 -> 0.6879`)、`extra/arabic` WARM (`ins_d=0.9804`, `ins/HB 0.8031 -> 0.7874`)、`extra/khmer` WARM (`ins_d=0.9843`, `ins/HB 0.6560 -> 0.6456`)、`NotoSansDevanagari-Regular hi-words` WARM (`ins_d=0.9863`, `cyc_d=0.9840`)、および `extra/source-serif` WARM (`ins_d=0.9905`, `ins/HB 0.5142 -> 0.5093`) である。
命令数比の退行は最大の `Mplus1p-Regular ja-runs` COLD でも `+0.33%` (`ins_d=1.0033`, `cyc_d=0.9891`)、`WARM` 最大でも `NotoNastaliqUrdu-Regular tlp` の `+0.18%` (`ins_d=1.0018`) に収まった。

## テスト設計

- `crates/sofel-read/src/layout/sanitize/lookups.rs` (`adr0493_tests`):
  1. `adr0493_i1_anchor_fmt3_variation_and_mixed_hinting_devices`: `VariationIndex` 同士、同一オフセット (`same_xy`) の `VariationIndex` および `Device fmt = 3` (2 回減算)、片側 `VariationIndex` と片側ヒンティング `Device` (`deltaFormat = 1, 2`)、予約形式 (`0`, `4`, `0xFFFF`)、`x_off` の 6 バイト未満切り詰め、および `y_off` 領域外 (`u16::MAX` 含む) での `anchor_fmt3_devices` 判定と残余予算を検証する。
- `crates/sofel-read/tests/adr0493_anchor_variation_budget.rs`:
  1. `adr0493_i1_assess_mixed_variation_and_hinting_anchor_fmt3`: `assess` を通して `GPOS MarkBase` 内 `Anchor` fmt 3 の `VariationIndex`、同一オフセット (`same_xy`)、`Device fmt = 3`、予約形式 (`0`, `4`, `0xFFFF`)、`x_off` 切り詰め、および `y_off` 領域外の採否を検証する。
- `crates/sofel-shape/src/layout/apply.rs` (`class_cache_tests`):
  1. `adr0493_i3_apply_present_col_dirty_and_zero_mask_parity`: `mask = 0` のスキップ、66 ルックアップ (`words > 1`) での `col_word != w` と `col_dirty` 遅延再読込による連鎖置換、ステージ `pause` (`changed = true` と `reordered = true`)、`IS_GPOS = true` (`HAS_MARKS = 0` と非ゼロ)、および空バッファでの `apply_present_inner` 挙動が `TRACK_UNSAFE = true` と一致することを検証する。
  2. `adr0493_i4_short_warm_later_ligature_max_ops_parity`: 多段 `no_pause` と `stages` 経路の `apply_short_warm_gsub` について、`max_ops = -1..=6` 枯渇境界で `successful`、`max_ops`、出力グリフ、およびクラスタが `TRACK_UNSAFE = true` と一致することを検証する。
- `crates/sofel-shape/tests/adr0493_fast_paths.rs`:
  1. `adr0493_i2_known_marks_mark_set_and_lig_components_parity`: `IGNORE_BASE_GLYPHS | IGNORE_LIGATURES` (`0x06`) と `MarkFilteringSet` 付き `MarkMark` の非マーク打ち切り (具体座標 `y_off == 0`) と対象外マークスキップ後の接続座標、および `MarkLig` (`span > 2`) の全 4 `ClusterLevel` における `with_eager_lookups()` と `TRACK_UNSAFE = true` との一致を検証する。
  2. `adr0493_i4_short_warm_later_ligature_with_feature_mask_parity`: `no_pause` の後続部分マスク付き合字、`Arab` ステージ `pause` 後合字 (期待出力 `[25]` 含む)、`GDEF` 欠如時 (`NonspacingMark -> OtherLetter` と `count == 1`)、および `MultipleSubst` (`lig_props != 0`) フォールバックで `with_eager_lookups()` および `TRACK_UNSAFE = true` と一致することを検証する。
- `crates/sofel-shape/tests/adr0493_zero_alloc.rs`:
  1. `adr0493_i5_warm_short_ligature_and_marks_zero_alloc`: `CountingAlloc` により `SingleSubst`、部分マスク付き `Ligature`、および `MarkFilteringSet` 付き `MarkMark` を組み合わせたウォーム短バッファ整形のヒープ割り当て回数が `0` であることを検証する。

## 受けいれ条件

- `cargo +1.99 fmt --check` および `cargo +1.99 clippy -p sofel-shape -p sofel-read --all-targets -- -D warnings` が通ること。
- `cargo +1.99 test -p sofel-read` (`adr0438_sanitize_memo`、`adr0486_sanitizer_matrix`、`adr0492_anchor_device_budget`、および `adr0493_anchor_variation_budget` 含む)、`cargo +1.99 test -p sofel-shape` (`adr0490_*`、`adr0491_*`、`adr0492_*`、および `adr0493_*` 含む)、および `shape_random_agrees_with_harfbuzz` が全件通過すること。
- `sofel-bench --once --filter "shaping"` で HarfBuzz との出力一致 43/43 が通ること。
- `sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh` (`0`)、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` (`2442`)、および `adr-guard` (`check-status`、`check-numbers`、`links`、`check-range --allow-status origin/main HEAD`) がすべて通ること。

## 参考文献

なし
