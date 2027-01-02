# ADR 0497: 形式 3 連鎖文脈の単一走査、既知マークの特殊化、7 列融合回転、および複数置換の事前同期

Status: accepted-pending
Date: 2027-01-02
Tags: shape, performance

## 文脈

以下の本文と表では、次の略語を用いる。
`cyc_d` はベースライン `aabcb0b1` ([root ADR 0496](0496-u32-tag-dispatch-presorted-simple-map-and-anchor-slice-bounds.md) 実装、`impl/adr0496`、PR #733 でマージされた `origin/main` の `ec65153d` と同一ツリー) に対する `sofel` の `CPU` (Central Processing Unit) サイクル比である。
`ins_d` は同じく `aabcb0b1` に対する `sofel` の命令数比である。
`HB` は比較対象の HarfBuzz 15.1.0 を指す。
`cyc/HB` と `ins/HB` は `HB` に対するサイクル比と命令数比である。
`ALL` は全 43 項目の幾何平均、`WARM` は初回以外のウォーム整形 22 項目、`COLD` は `first shaping` で始まるコールド整形 21 項目、`tlp` は入力テキスト `fa-thelittleprince.txt` を指す。
`GSUB` と `GPOS` は OpenType の Glyph Substitution Table と Glyph Positioning Table、`GDEF` は Glyph Definition Table、`SoA` (Structure of Arrays) は列指向バッファ表現、`MRU` (Most Recently Used) は直近使用方式、`API` (Application Programming Interface) は公開インタフェース、`ABI` (Application Binary Interface) は C バイナリインタフェースである。

`aabcb0b1` のペア計測 (`SOFEL_PAIRED_MS=250`、`--filter "shaping"`、43 項目) では、`cyc/HB > 0.50` の項目が 10 件から 11 件 (`WARM` 8 件、`COLD` 2 件から 3 件) あり、`ins/HB > 0.50` の項目が 12 件 (`WARM` 10 件、`COLD` 2 件) 残っていた。
具体的には、`COLD` において `Amiri-Regular tlp` (`cyc/HB 0.5433` から `0.5479`、`ins/HB 0.5395` から `0.5404`) と `extra/balinese` (`cyc/HB 0.5020` から `0.5078`、`ins/HB 0.5244` から `0.5258`)、および比較計測時の `extra/arabic` (`cyc/HB 0.5017`) が `0.50` 付近にとどまっていた。
また、`WARM` においては `extra/arabic`、`extra/hebrew`、`extra/khmer`、`extra/myanmar`、および `NotoNastaliqUrdu-Regular` に未削りのループと分岐が残っていた。

そこで、コールド整形とウォーム整形の残余ホットスポットを対象に `Y1` から `Y9` (`Y4b` を含む 10 案) の小実験を設計し、すべて `aabcb0b1` と個別にペア計測して採否を決めることにした。

## 調査した事項

`aabcb0b1` のソースコードを調査したところ、コールド整形とウォーム整形に複数の重複処理と過度な汎用分岐が見つかった。
第一に、`crates/sofel-shape/src/layout/apply.rs` の `collect_cold_gsub_subtables` と `apply_cold_gpos_lookup` は、形式 3 の連鎖文脈参照テーブルに対して `chain_fmt3_exceeds_len` でヘッダを走査した後、長さ超過しなかった場合に再び `primary_coverage` で同じオフセット計算を繰り返していた。
第二に、`apply_known_marks` は毎回 `kind` (`MarkBase`、`MarkLig`、`MarkMark`) と `lprops == 0` をループ内で分岐し、`MarkBase` でも不要な `cold` スライスを保持し、さらに非カーシブ基底に対して `attach_chain == 0` より先に `attach_type` を読んでいた。
第三に、`crates/sofel-shape/src/buffer.rs` の `SoaColumns::rotate_right` は `k == 1` または `k == 2` かつ `len <= 16` の短配列回転で 7 列それぞれを別ループで回しており、`merge_clusters_impl` も同じ `clusters` スライスへ複数回アクセスしていた。
第四に、`crates/sofel-shape/src/layout/gsub.rs` の `apply_sequence` は要素数 2 以上の複数置換ループの各要素で `output_glyph_for_component` を呼び出し、不変の `GDEF` 同期検査、列無効化 (`column_word`)、および基礎 `glyph_props` 計算を毎回繰り返していた。

一方で、コールド整形向けの検査メモ化や 2 ウェイ連想キャッシュについては、既存のインライン高速経路や命令キャッシュ容量とのトレードオフが不明だったため、個別計測によって退行有無を確かめる必要があった。

## 決定

全 10 案を `aabcb0b1` と個別にペア計測 (`SOFEL_PAIRED_MS=250`、`--filter "shaping"`、43 項目) した結果、**`Y3`、`Y5`、`Y7`、および `Y8`** の 4 群を採用し、無改善または退行した **`Y1`、`Y2`、`Y4`、`Y4b`、`Y6`、および `Y9`** の 6 群は破棄して元に戻した。

### 採用した最適化

1. **`Y3` (形式 3 連鎖文脈の単一走査化)**:
   `crates/sofel-shape/src/layout/apply.rs` の `chain_fmt3_exceeds_len` を `chain_fmt3_primary_coverage_within` に置き換える。
   この関数は形式 3 について `backtrack`、`input`、`lookahead` の合計長検査 (`max_len` 上限) と先頭入力カバレッジ取得を 1 回のヘッダ走査で同時に行い、形式 1、2、4、5 は `ChainedSequenceContext::primary_coverage` へ委譲する。
   また、戻り値を `ChainFmt3Primary` (`Cov`、`ExceedsLen`、`None`) とし、`collect_cold_gsub_subtables` と `apply_cold_gpos_lookup` は `!TRACK_UNSAFE` (かつ `GSUB` では `can_prefilter`) のときに `ExceedsLen` でのみ `skipped_any = true` (または `GPOS` の `pos` 加算のみ) を立ててスキップし、無効または他形式の `None` では `pos` を進めずにスキップする。
2. **`Y5` (`apply_known_marks` の種別と属性フラグによる特殊化)**:
   `crates/sofel-shape/src/layout/apply.rs` の `apply_known_marks` を `const KIND: u8` (`MarkBase`、`MarkLig`、`MarkMark`) と `const PROPS_ZERO: bool` (`lprops == 0`) で 6 通りにコンパイル時特殊化する。
   `MarkBase` では高速ループから `cold` スライス参照を外し、`MULTIPLIED` 基底かつ非零成分のフォールバック分岐内だけで `b.soa.cold` を参照する。
   また、出力位置の十字オフセット判定では `p.attach_chain == 0` を `p.attach_type` より先に検査し、`last_base` と `last_base_until` の書き戻し、`!b.successful` 時の非再入 ([root ADR 0494](0494-sanitize-pair-mark-headers-known-marks-and-ignorable-gc-mask.md))、および全 4 段階の `ClusterLevel` を維持する。
3. **`Y7` (`SoaColumns::rotate_right` の 7 列融合と `merge_clusters_impl` の単一走査化)**:
   `crates/sofel-shape/src/buffer.rs` の `SoaColumns::rotate_right` で、`k == 1` または `k == 2` かつ `len <= 16` の短配列回転について 7 列 (`codepoints`、`masks`、`clusters`、`glyph_props`、`unicode_props`、`syllables`、`cold`) を `zip` による 1 本のループへ融合する。
   あわせて、`merge_clusters_impl` の先頭で `clusters[start..end]` から `(first_c, last_c, min_c)` を 1 回の走査で取得する。
4. **`Y8` (`apply_sequence` の `GDEF` 同期と基礎 `glyph_props` のループ外括り出し)**:
   `crates/sofel-shape/src/layout/apply.rs` に `prepare_sequence_component_props` と `output_glyph_for_component_synced` を追加し、`crates/sofel-shape/src/layout/gsub.rs` の `apply_sequence` で要素数 2 以上の置換を行う前に `GDEF` 同期、`column_word` 無効化、および基礎 `glyph_props` (`has_glyph_classes` と `is_ligature_at` を反映した値) を 1 回だけ計算する。
   ループ内では各要素の `set_lig_props_for_component_at(idx, comp)` を維持し、使わなくなった `output_glyph_for_component` を削除する。

### 破棄した実験と理由

1. **`Y1` (`inspect` 内の 32 スロット `Coverage` コストメモ, 破棄)**:
   `crates/sofel-read/src/layout/sanitize/lookups.rs` と `children.rs` へ `!list.is_wide() && list.len() >= 16` 時の 256 バイト `CovMemo` を導入したが、`ALL` で `ins_d=1.0071`、`COLD` で `ins_d=1.0149`、`Amiri-Regular COLD` で `ins_d=1.0344`、`extra/balinese COLD` で `ins_d=1.0436` と退行した。
   `coverage_cost` 自体の境界検査は 6 命令程度と軽く、ポインタ差分とハッシュスロット計算および単相化済み `subtable_body_const` の命令キャッシュ膨張がキャッシュヒットの利得を上回った。
2. **`Y2` (`ColdBufferUnique::hit_mask_memo` の 32 セット 2 ウェイ `MRU` 化, 破棄)**:
   `[u32; 64]` と `[M; 64]` を 32 セット × 2 ウェイ `MRU` に変更したが、`COLD` で `ins_d=1.0051`、`Amiri-Regular COLD` で `ins_d=1.0107`、`extra/balinese COLD` で `ins_d=1.0025` と退行した。
   2 ウェイの比較と `MRU` 入れ替えの分岐コストが、コールド時のミス削減分を上回った。
3. **`Y4` と `Y4b` (`hit_mask_full` の分離および `#[inline(never)]` 化, 破棄)**:
   `active_props` 積と `u16::try_from` をループ外へ出した `hit_mask_full` を分離したところ、`Y4` (`#[inline]`) では `COLD ins_d=1.0011`、`extra/balinese COLD ins_d=1.0151` となり、`Y4b` (`#[inline(never)]`) でも `COLD ins_d=1.0041`、`extra/balinese COLD ins_d=1.0187` と退行した。
   既存の `hit_mask` とのコード共有が失われ命令キャッシュ負荷が増えたためである。
4. **`Y6` (`apply_ligature_set` の 2 要素合字直接適用, 破棄)**:
   `components.len() == 1 && components.get(0) == Some(second)` に対する `ligate_input` 直接呼び出しは、標的の `extra/myanmar WARM` で `ins_d=1.0000` と無改善であり、`Roboto-Regular COLD` で `ins_d=1.0140` の退行を招いた。
5. **`Y9` (`lookup_bytes` の `GSUB Multiple` 1 サブテーブル直接経路, 破棄)**:
   `(false, 2)` の直接分岐を追加したところ、`COLD` で `cyc_d=1.0027`、`ins_d=1.0013` となり、`lookup_bytes` のコード肥大が呼び出し削減を上回った。

## 実装しないこと

- 公開 `API` および C `ABI` の変更は行わない。
- `sofel-read` のサニタイズ境界と動作予算 ([root ADR 0059](0059-layout-sanitizer-diagnostics.md)) は変更しない。
- `#![no_std]`、`#![forbid(unsafe_code)]`、および内部可変性禁止 ([root ADR 0003](0003-crate-layers.md)) の制約は緩めない。

## 不変条件

- **I1 (`chain_fmt3_primary_coverage_within` の長さと安全フラグ整合)**:
  `chain_fmt3_primary_coverage_within` は、形式 3 の連鎖文脈テーブルで `in_count == 0` またはヘッダ切り詰め時に `ChainFmt3Primary::None` を返し、必要長が `max_len` を超えるとき `ChainFmt3Primary::ExceedsLen` を返し、収まるときは先頭入力カバレッジ (ヌルや境界外カバレッジは空カバレッジ) を返し、無効な形式 3 の後ろに有効なサブテーブルが続く場合を含め `entry.pos` と `PRODUCE_UNSAFE_TO_CONCAT` が `with_eager_lookups()` と一致しなければならない。
- **I2 (`apply_known_marks` の特殊化経路と遅いフォールバックの一致)**:
  `apply_known_marks` は `MarkBase`、`MarkLig`、`MarkMark` の全種別、`lprops == 0` と非零の各設定、`attach_chain == 0` の基底、および全 4 段階の `ClusterLevel` において遅い経路 (`column_word = usize::MAX`) と位置、マスク、および `last_base` が一致し、`MULTIPLIED` 基底へのフォールバック時にループ内更新を巻き戻して元の `last_base` と `last_base_until` を書き戻さなければならない。
- **I3 (7 列融合回転と 1 パス `merge_clusters_impl` の列整合)**:
  `SoaColumns::rotate_right` は `k = 0`、`1`、`2` の融合経路 (`len <= 16`) と非融合経路 (`len >= 17`)、および `end > len` の切り詰めと `reordered` フラグで全 7 列が `<[T]>::rotate_right` と一致し、`merge_clusters_impl` はクラスター最小値伝播、`max_ops < 0` への遷移時の `successful = false` 設定、および呼び出し時点で既に `!successful` な場合の拡張スキップで従来仕様と一致しなければならない。
- **I4 (`apply_sequence` の事前同期とマーク属性伝播の整合)**:
  `apply_sequence` は `lazy_cache` 有無、`present.len() > 1` 時の `note_glyph` 経路、`GDEF` 有無、`is_ligature_at` 有無、および `lig_id == 0` 有無の全組で、複数置換要素へのコンポーネント番号設定、`HAS_MARKS` フラグ設定、および後続 `GPOS` マーク配置を含めて `with_eager_lookups()` と出力が一致しなければならない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 形式 3 連鎖文脈の `max_len = 3` (不足) と `4` (境界一致)、`in_count = 0`、ヌルカバレッジ、形式 1、および無効形式 3 の後ろに有効サブテーブルを含むフォントへの `PRODUCE_UNSAFE_TO_CONCAT` 有無のコールド整形 | 長さ不足は `ExceedsLen`、無効値は `None`、境界一致と形式 1 は `Cov` を返し、両フラグで遅延と先行評価の出力、安全フラグ、および `entry.pos` が一致する | `I1` |
| `MarkBase`、`MarkLig`、`MarkMark` の各種別で `lprops` (`0`、`IGNORE_LIGATURES`、`0x0100`)、非カーシブ `attach_chain = 0`、4 `ClusterLevel`、およびループ内更新後に `MULTIPLIED` 基底へ当たるフォールバックを検査する | 位置、マスク、`last_base` が遅い経路と一致し、フォールバック時は直前状態 `before` の `last_base` と `last_base_until` が保持される | `I2` |
| 長さ 0、1、2、16 (融合境界)、および 17 (非融合) に対する `k = 0`、`1`、`2` の `rotate_right` (`end > len` と `reordered` を含む)、および `merge_clusters` での `max_ops` 余裕時、`max_ops < 0` 遷移時、ならびに呼び出し時 `!successful` 時 | 全 7 列と `reordered` フラグが標準回転と一致し、クラスター最小値伝播と呼び出し時 `!successful` 時の非拡張が保たれる | `I3` |
| `lazy_cache` 有無、`65` ルックアップ (`present.len() > 1`)、`GDEF` 有無、合字後と単独文字の 2 要素と 4 要素の `MultipleSubst`、および後続 `MarkBase` を再利用バッファで 8 回整形する | 全反復で `with_eager_lookups()` とグリフ、位置、および安全フラグが一致する | `I4` |

## トレードオフ

- `apply_known_marks` を `(kind, PROPS_ZERO)` の 6 通りに単相化したためコードサイズはわずかに増えるが、各呼び出しで不要な `cold` 参照や `lprops` 検査が消え、`extra/arabic` と `extra/hebrew` の命令数とサイクル数を削減できた。
- `SoaColumns::rotate_right` の融合ループは `len <= 16` かつ `k = 1 | 2` に限って展開しているため、将来 `SoaColumns` へ列を足す際はこの融合ループにも同じ列を追加する必要がある。
- 一方、テスト `adr0497_i3_soa_rotate_right_fused_and_merge_clusters_parity` が全 7 列の完全一致を検証するため、列の追加漏れは直ちに検出される。

## 結果

### 個別実験のペア比較 (`aabcb0b1` 比、`SOFEL_PAIRED_MS=250`、`--filter "shaping"`、43 項目)

| 実験 | 対象 | `ALL cyc_d` | `ALL ins_d` | `WARM ins_d` | `COLD ins_d` | 採否 | 備考 |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| `Y1` | `inspect` 32 スロット `Coverage` メモ | `1.0025` | `1.0071` | `0.9997` | `1.0149` | 破棄 | `Amiri-Regular COLD 1.0344`、`extra/balinese COLD 1.0436` |
| `Y2` | `ColdBufferUnique` 32×2 ウェイ `MRU` | `1.0003` | `1.0025` | `1.0001` | `1.0051` | 破棄 | `Amiri-Regular COLD 1.0107`、`extra/balinese COLD 1.0025` |
| `Y3` | `chain_fmt3_primary_coverage_within` | `0.9844` | `0.9976` | `0.9996` | `0.9955` | 採用 | `extra/balinese COLD 0.9692`、`Amiri-Regular COLD 0.9749` |
| `Y4` | `hit_mask_full` (`#[inline]`) | `0.9909` | `1.0004` | `0.9998` | `1.0011` | 破棄 | `extra/balinese COLD 1.0151` |
| `Y4b` | `hit_mask_full` (`#[inline(never)]`) | `0.9979` | `1.0019` | `0.9997` | `1.0041` | 破棄 | `Amiri-Regular COLD 1.0102`、`extra/balinese COLD 1.0187` |
| `Y5` | `apply_known_marks` 特殊化 | `0.9994` | `0.9997` | `0.9996` | `0.9997` | 採用 | `extra/arabic WARM 0.9952`、`extra/hebrew WARM 0.9988` |
| `Y6` | `apply_ligature_set` 2 要素直接化 | `0.9897` | `0.9998` | `0.9994` | `1.0002` | 破棄 | `extra/myanmar WARM 1.0000`、`Roboto-Regular COLD 1.0140` |
| `Y7` | 7 列融合回転と単一走査クラスター統合 | `0.9989` | `0.9988` | `0.9973` | `1.0003` | 採用 | `extra/khmer WARM 0.9783`、`extra/myanmar WARM 0.9865` |
| `Y8` | `apply_sequence` 事前同期括り出し | `0.9874` | `0.9990` | `0.9984` | `0.9997` | 採用 | `extra/arabic WARM 0.9914`、`NotoNastaliqUrdu-Regular tlp 0.9939` |
| `Y9` | `lookup_bytes` `(false, 2)` 直接経路 | `0.9990` | `1.0007` | `1.0002` | `1.0013` | 破棄 | コード膨張による `COLD` 退行 |

### 統合版 (`Y3 + Y5 + Y7 + Y8`) と `aabcb0b1` のペア比較

| 区分 | 件数 | `cyc_d` | `ins_d` | `cyc/HB` 推移 | `ins/HB` 推移 |
| --- | --- | ---: | ---: | --- | --- |
| `ALL` | 43 | `0.9991` | `0.9956` | `0.2998 -> 0.2986` | `0.3060 -> 0.3046` |
| `WARM` | 22 | `1.0022` | `0.9957` | `0.3999 -> 0.3958` | `0.4116 -> 0.4097` |
| `COLD` | 21 | `0.9960` | `0.9955` | `0.2216 -> 0.2223` | `0.2244 -> 0.2233` |

上表の `cyc/HB` は同一プロセス内で計測した同回実行の `HB` サイクル数を分母とするため、別プロセス間比である `cyc_d` とわずかにずれることがある。

`HB` 比 `> 0.50` の項目数は、サイクル比が `11 -> 9` (`WARM 8 -> 8`、`COLD 3 -> 1`) に減少し、命令数比が `12 -> 12` (`WARM 10 -> 10`、`COLD 2 -> 2`) となった。
この結果、`extra/balinese` `COLD` (`cyc/HB 0.5078 -> 0.4910`、`cyc_d=0.9714`、`ins_d=0.9694`、`ins/HB 0.5244 -> 0.5093`) と `extra/arabic` `COLD` (`cyc/HB 0.5017 -> 0.4986`、`cyc_d=0.9766`、`ins_d=0.9934`、`ins/HB 0.4972 -> 0.4940`) がともにサイクル比 `<= 0.50` へ反転した。
一方、`Amiri-Regular tlp` `COLD` は命令数が `2.50%` 減った (`ins_d=0.9750`、`ins/HB 0.5395 -> 0.5246`) ものの、`cyc/HB 0.5534` (`cyc_d=0.9962`) で `<= 0.50` には到達しなかった。
その他の主な改善項目は、`extra/khmer` `WARM` (`ins_d=0.9774`、`cyc_d=0.9836`)、`extra/arabic` `WARM` (`ins_d=0.9854`、`cyc_d=0.9688`、`cyc/HB 0.7278 -> 0.6923`)、`extra/myanmar` `WARM` (`ins_d=0.9857`、`cyc_d=0.9640`、`cyc/HB 0.6042 -> 0.5807`)、`NotoNastaliqUrdu-Regular fa-words.txt` `WARM` (`ins_d=0.9909`、`cyc_d=0.8610`)、`NotoNastaliqUrdu-Regular tlp` `WARM` (`ins_d=0.9920`、`cyc_d=0.9366`)、および `extra/hebrew` `WARM` (`ins_d=0.9941`、`cyc_d=0.9843`) である。

## テスト設計

- `crates/sofel-shape/src/layout/apply.rs` (`class_cache_tests`):
  1. `adr0497_i1_chain_fmt3_primary_coverage_within_and_unsafe_parity`: 形式 3 連鎖文脈の境界長、`in_count == 0`、ヌルカバレッジ、形式 1 フォールバック、無効形式 3 の後ろに有効サブテーブルが続く場合の `entry.pos` 一致、および `PRODUCE_UNSAFE_TO_CONCAT` 有無での遅延評価と先行評価一致を検証する。
  2. `adr0497_i2_known_marks_specialized_kind_props_and_attach_chain_parity`: `MarkBase`、`MarkLig`、`MarkMark` の各 `lprops`、非カーシブ `attach_chain == 0`、全 4 `ClusterLevel`、およびループ内更新後に `MULTIPLIED` 基底へ当たるフォールバック時の直前状態 `before` (`last_base` と `last_base_until`) 書き戻しを検証する。
- `crates/sofel-shape/src/buffer.rs` (`tests`):
  1. `adr0497_i3_soa_rotate_right_fused_and_merge_clusters_parity`: 長さ 0、1、2、16、および 17 での `k = 0`、`1`、`2` の全 7 列回転 (`end > len` と `reordered` フラグを含む)、および `merge_clusters_impl` の最小値伝播、`max_ops < 0` 遷移、ならびに呼び出し時 `!successful` 時非拡張を検証する。
- `crates/sofel-shape/tests/adr0497_sequence_and_cold_parity.rs`:
  1. `adr0497_i4_apply_sequence_hoisted_sync_and_props_parity`: `lazy_cache` 有無、`65` ルックアップ (`present.len() > 1` の `note_glyph` 経路)、`GDEF` 有無、合字後、複数置換 2 要素と 4 要素、およびマーク成分への `GPOS` 接続を 8 回反復して `with_eager_lookups()` との完全一致を検証する。

## 受けいれ条件

- `cargo +1.99 fmt --all -- --check` および `cargo +1.99 clippy -p sofel-shape -p sofel-read -p sofel-font --all-targets -- -D warnings` が通ること。
- `cargo +1.99 test -p sofel-read`、`cargo +1.99 test -p sofel-font`、`cargo +1.99 test -p sofel-shape`、および `shape_random_agrees_with_harfbuzz` が全件通過すること。
- `sofel-bench --once --filter "shaping"` で `HB` との出力一致 43/43 が通ること。
- `sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh` (`0`)、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` (`2442`)、および `adr-guard` (`check-status`、`check-numbers`、`links`、`check-range --allow-status origin/main HEAD`、ここで `origin/main` の `ec65153d` は `aabcb0b1` と同一ツリー) がすべて通ること。

## 参考文献

なし
