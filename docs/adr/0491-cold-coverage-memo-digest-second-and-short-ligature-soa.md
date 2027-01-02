# ADR 0491: コールド `Coverage` メモ、`digest_second` の既定無視文字解禁、および短文字列単一 `Ligature` 直走査

Status: accepted-pending
Date: 2027-01-02
Tags: shape, performance, gsub, gpos

## 文脈

[root ADR 0490](0490-known-pairs-ignore-marks-and-shaper-overhead.md) までの最適化後も、`shaping` 43 項目の HarfBuzz 15.1.0 対比較ベンチマーク (`449f369b`) には比 `> 0.50` の項目がサイクル比で 14 件 (`WARM` 10、`COLD` 4)、命令数比で 17 件 (`WARM` 12、`COLD` 5) 残っていた。

ボトルネックは大きく 7 点に見積もられた。
(1) `Rules` の前後クラスマスク索引における生グリフ ID キーによる配列およびルール展開過多、`S1`、
(2) `Map::lookup_bits`、`GlyphLookups`、および `column` の密インデックス化、`S2`、
(3) コールド整形時の `sofel-read` サニタイズと `apply_cold_*` における共有 `Coverage` の重複走査、`S3` (`S3a` および `S3b`)、
(4) `HAS_DEFAULT_IGNORABLES` 時に `!TRACK_UNSAFE` でも無効化されていた `digest_second` 枝刈り、`S4`、
(5) `HAS_MARKS == 0` 時の `GPOS MarkMark` 除外、`S5`、
(6) 短文字列 1 ルックアップ単一 `GSUB Ligature` での `ApplyContext` と `Rules` の迂回、`S6`、および
(7) `MapBuilder` の初期ベクタ容量縮小、`S7` である。

本 ADR は公開 API および C ABI を一切変更せず、`S1` から `S7` (`S3` は `S3a` と `S3b` に分解検証) を 1 件ずつベースライン `449f369b` に対してペア測定 (`SOFEL_PAIRED_MS=250`) し、命令数比 (`ins_d`) とサイクル比 (`cyc_d`) で確実に優位かつ許容できない退行のない最適化だけを採用した結果を記録する。
以下の表で、`cyc_d` と `ins_d` はベースライン比のサイクル比と命令数比、`>0.50_cyc` と `>0.50_ins` は HarfBuzz 15.1.0 比が `0.50` を超える項目数、`tlp` は入力テキスト `fa-thelittleprince.txt`、`S3b v2` は 32 スロット化と 2 サブテーブル以下でのメモ抑止を試した `S3b` の変形案を指す。

## 決定

全 7 実験 (`S3` は前後半を分解検証) を個別評価した結果、**`S3b + S4 + S6`** の 3 件のみを採用し、**`S1`、`S2`、`S3a`、`S5`、`S7`** はすべて破棄して元に戻した。

1. **`S3b` (`ColdBufferUnique::hit_mask_memo`, 採用)**:
   `crates/sofel-shape/src/layout/apply.rs` の `ColdBufferUnique` に 64 スロットのスタック上ダイレクトマップキャッシュ (`cov_keys: [u32; 64]`, `cov_hits: [M; 64]`) を追加し、`raw_bytes.as_ptr().addr()` からの相対オフセットに 1 を加算した非零センチネル (`checked_add(1)` と `u32::try_from` が失敗した場合は非メモ化経路へフォールバック) をキーとして `Coverage` ごとのバッファ出現ビットマスクをメモ化する。
   `collect_cold_gsub_subtables`、`apply_cold_gpos_lookup`、`prefilter_cold_forward_array`、および `prefilter_cold_chain_parts` がこのメモを共有し、`ColdBufferUnique::ensure` でのバッファ変更無効化時に `cov_keys.fill(0)` で確実に破棄する。
   一方、前半案 `S3a` (`crates/sofel-read/src/layout/sanitize/children.rs` の `CovCostMemo`) は全コールド項目でスタック初期化費用が上回り退行したため破棄した。
2. **`S4` (`!TRACK_UNSAFE && HAS_DEFAULT_IGNORABLES` での `digest_second` 解禁, 採用)**:
   `crates/sofel-shape/src/layout/apply.rs` の `apply_present_inner`、`apply_short_warm_gsub`、および `apply_map_fallback_cold` における `digest_second.may_intersect` 検査から `HAS_DEFAULT_IGNORABLES == 0` ガードを外し、`!TRACK_UNSAFE` であれば既定無視文字を含むバッファでも複数グリフ系ルックアップ (`Ligature`、`Context`、`ChainContext`、`Pair`) を `digest_second` で枝刈りできるようにする。
   `hide_default_ignorables` は `crates/sofel-shape/src/shape.rs` の `substitute_post` (`GSUB` と `GPOS` の完了後) で走り、かつ単一グリフ系ルックアップ (`Single`、`Multiple`、`Alternate`、`ReverseChainSingle`、`GPOS Single`、`Mark*`、`Cursive`) は `Digest::full()` を持つため出力は変わらない。
3. **`S6` (`apply_short_ligature_soa`, 採用)**:
   `crates/sofel-shape/src/layout/apply.rs` の `LazyLookupEntry::simple_type` に `3` (`LIGATURE`) を追加し、`apply_short_warm_gsub` において `!TRACK_UNSAFE`、ポーズなし、`simple_type == 3`、`props == 0`、`!reverse`、1 サブテーブル (`sub_len == 1`)、`global_mask` 一致、`!per_syllable`、かつ `HAS_DEFAULT_IGNORABLES == 0` と先在 `lig_props == 0` を満たす単一 `GSUB Ligature` ルックアップを `ApplyContext` や `Rules` を構築せず `SoaColumns` 上で直接走査し縮約する。
   `compCount == 1` (`count == 1`) の置換型エントリは、`!buffer.have_output` の時点では `None` を返して通常経路へフォールバックし、既に `count >= 2` の合字を出力済み (`buffer.have_output == true`) で途中退避できない場合のみ `replace_glyph` と等価な分岐 (`merge_clusters` なし、`LIGATED` と `allocate_lig_id` なし、`NonspacingMark` 昇格なし) で置換する。
   `count >= 2` の合字では `buffer.merge_clusters` 呼び出しにより `ClusterLevel` (非単調時の `unsafe_to_break` 伝播と `max_ops` 消費および `successful` 判定を含む)、`allocate_lig_id`、`set_lig_props_for_ligature_at`、`GeneralCategory::NonspacingMark` の `OtherLetter` 昇格、`GDEF` クラス引き継ぎ、および後続ルックアップへの引き継ぎを厳密に保持する。

### 各小実験の結果と採否

すべての個別実験はベースライン `449f369b` (`root ADR 0490` HEAD) の固定バイナリとのペア実行 (`SOFEL_PAIRED_MS=250`, `--filter "shaping"`, 43 項目) で評価した。

| 実験 | 内容 | 採否 | `ALL` (`cyc_d` / `ins_d`) | `WARM` (`cyc_d` / `ins_d`) | `COLD` (`cyc_d` / `ins_d`) | 主な変動 (`ins_d` 等) と判断理由 |
| --- | --- | --- | --- | --- | --- | --- |
| `S1` | `Rules` 側マスクおよび単一 `Classes` をクラス ID キー化 | 破棄 | `0.9936` / `1.0053` | `0.9891` / `1.0099` | `0.9984` / `1.0005` | `NotoNastaliqUrdu-Regular fa-words` `+6.75%`、`tlp` `+6.52%`、`Gulzar-Regular tlp` `+2.18%`、`hi-words` `+1.89%` (`class_of_meta` 費用超過) |
| `S2` | 密計画ローカル `lookup_bits`、`GlyphLookups`、`column` | 破棄 | `1.0238` / `1.0218` | `1.0302` / `1.0268` | `1.0172` / `1.0167` | 単一スクリプト WARM は改善 (`balinese` `-2.98%`、`myanmar` `-2.27%`) するが、`Mplus1p-Regular TTB` `+83.19%` (`1.8319`) 退行と COLD 全悪化 |
| `S3` | `S3a` (`sofel-read` メモ) + `S3b` (`apply_cold_*` メモ) 合算 | 分解 | `0.9958` / `1.0007` | `0.9918` / `0.9995` | `1.0000` / `1.0018` | `Amiri-Regular first` `-5.47%` 改善と `khmer` および `source-han` `+3.4%` 退行が混在したため `S3a` と `S3b` を分離測定 |
| `S3a` | `sofel-read` `CovCostMemo` (サニタイズのみ) | 破棄 | `1.0004` / `1.0046` | `0.9846` / `0.9999` | `1.0173` / `1.0096` | `source-han first` `+3.96%`、`khmer first` `+3.24%`、`balinese first` `+2.99%`、`Amiri-Regular first` `+2.12%` (512B 枠費用超過) |
| `S3b` | `apply_cold_*` `ColdBufferUnique::hit_mask_memo` | **採用** | `0.9919` / `0.9962` | `0.9875` / `0.9996` | `0.9965` / `0.9927` | `Amiri-Regular first` `-7.72%` (`-9.30%` cyc)、`balinese first` `-6.67%`、`Gulzar-Regular tlp first` `-3.98%`、`>0.50_ins 17->16` |
| `S4` | `!TRACK_UNSAFE && HAS_DEFAULT_IGNORABLES` で `digest_second` 解禁 | **採用** | `0.9844` / `0.9949` | `0.9677` / `0.9905` | `1.0023` / `0.9996` | `extra/devanagari` `-12.04%` (`-14.83%` cyc)、`Amiri-Regular` `-6.79%`、`Gulzar-Regular tlp` `-0.93%`、`>0.50_ins 17->15` |
| `S5` | `HAS_MARKS == 0` 時の `GPOS MarkMark` 除外 (`gpos_non_mkmk_bits`) | 破棄 | `1.0013` / `1.0042` | `0.9936` / `1.0017` | `1.0094` / `1.0069` | `Roboto-Regular en-words first` `+1.91%`、`hebrew first` `+1.58%`、`khmer first` `+1.34%` (計画走査費が利得を超過) |
| `S6` | 単一 `GSUB Ligature` の `SoaColumns` 直走査 (`apply_short_ligature_soa`) | **採用** | `0.9864` / `0.9923` | `0.9744` / `0.9842` | `0.9992` / `1.0008` | `extra/amstelvar` `-19.02%` (`cyc/HB 0.5567->0.4469`)、`extra/source-serif` `-13.15%` (`0.5607->0.4605`) |
| `S7` | `MapBuilder::new` および `add_pause` の初期容量縮小 (`24` / `8`) | 破棄 | `0.9961` / `1.0031` | `0.9867` / `0.9997` | `1.0060` / `1.0068` | `extra/amstelvar first` `+3.98%`、`Mplus1p-Regular first` `+1.35%`、`hebrew first` `+1.34%` (`feature_infos` 再確保) |

注記として、`S3b v2` は `Amiri-Regular first` (`0.9359`) と `balinese first` (`0.9413`) のヒット率を下げ、構造体分岐増加で `extra/amstelvar first` (`+4.00%`) 等を悪化 (`ALL ins_d=0.9990`) させたため採らなかった。

## 実装すること

1. **`crates/sofel-shape/src/layout/apply.rs`**:
   - `ColdBufferUnique` に `cov_keys: [u32; 64]`、`cov_hits: [M; 64]`、および `hit_mask_memo` を追加し、`ColdBufferUnique::ensure` 時に `cov_keys.fill(0)` で無効化する。`collect_cold_gsub_subtables`、`apply_cold_gpos_lookup`、`prefilter_cold_forward_array`、および `prefilter_cold_chain_parts` へ `raw_bytes.as_ptr().addr()` 起点の `base_addr` を渡してメモを参照させる。
   - `apply_present_inner`、`apply_short_warm_gsub`、および `apply_map_fallback_cold` の `digest_second.may_intersect` 条件から `HAS_DEFAULT_IGNORABLES == 0` および `!has_default_ig` の制約を外す。
   - `build_lazy_gsub_entry` で `eff_type == gsub_view::LIGATURE` に `simple_type = 3` を記録し、`apply_short_warm_gsub` で `!TRACK_UNSAFE`、ポーズなし、1 サブテーブル、`props == 0`、`!reverse`、`global_mask` 一致、`!per_syllable`、かつ `HAS_DEFAULT_IGNORABLES == 0` 時に `apply_short_ligature_soa` を呼び、`ApplyContext` と `Rules` を構築せずに `SoaColumns` 上で直接合字置換する (`compCount == 1` は `!buffer.have_output` で `None` により通常経路へフォールバックし、合字出力後の途中遭遇時は `replace_glyph` 等価分岐を使う)。
   - ユニットテスト `adr0491_i3_short_ligature_soa_max_ops_parity` を追加する。
2. **テスト追加**:
   - `crates/sofel-shape/tests/adr0491_fast_paths.rs` (`I1`、`I2`、`I3`) と `crates/sofel-shape/tests/adr0491_zero_alloc.rs` (`I4`) を追加する。

## 実装しないこと

- `sofel-read`、`sofel-font`、`sofel-shape`、`sofel-capi` を含む公開 API、構造体公開フィールド、および C ABI シンボルは一切変更しない。
- 破棄した `S1`、`S2`、`S3a`、`S5`、`S7` のコードは一切残さない (`crates/sofel-read` は未変更のまま維持する)。

## 不変条件

- **I1 (`ColdBufferUnique::hit_mask_memo` のコールド整合と変異後無効化)**:
  多サブテーブルの `ChainContext` フォーマット 3、`len > 32` (`N=128` 経路)、および 64 スロット衝突を含むコールド整形において、同一 `Coverage` オフセットを跨ぐメモ参照と先行ルックアップの置換による `ColdBufferUnique::invalidate` 後の再構築の双方が、`with_eager_lookups()` および `BufferFlags::PRODUCE_UNSAFE_TO_CONCAT` (`TRACK_UNSAFE = true`) と完全に同じグリフ、クラスタ、および位置を出力しなければならない。
- **I2 (`!TRACK_UNSAFE && HAS_DEFAULT_IGNORABLES` での `digest_second` 枝刈り整合)**:
  `U+200D`、`U+200C`、および `U+00AD` などの既定無視文字を含むバッファを `!TRACK_UNSAFE` で整形するとき、`Ligature`、`Context`、`ChainContext` (`IGNORE_MARKS` と `MarkFilteringSet` 含む)、`ReverseChainSingle`、および `PairPos` 併用下で `digest_second` スキップが有効であっても、該当組合せを含まない列、含む列、および単一グリフルックアップのすべてで `with_eager_lookups()` と `TRACK_UNSAFE = true` の出力と一致しなければならない。
- **I3 (`apply_short_ligature_soa` の `ClusterLevel`、`GDEF`/`MarkLig`、`max_ops`、`count == 1`、部分マスク整合)**:
  単一 `GSUB Ligature` ルックアップの `SoaColumns` 直走査は、複数候補の `LigatureSet`、非単調クラスタを含む全 4 `ClusterLevel` (`UNSAFE_TO_BREAK` フラグ含む)、`GDEF` 合字クラスありと後続 `GPOS MarkLig`、`GDEF` クラスなし時の `NonspacingMark -> OtherLetter` 昇格、`count == 1` フォールバックと途中置換、先在 `lig_props != 0` フォールバック、部分範囲での `liga=0` やバッファ側マスク不一致、および `max_ops` 枯渇境界 (`-1..=6`) のすべてで `with_eager_lookups()` および `TRACK_UNSAFE = true` と完全に一致しなければならない。
- **I4 (安全性、不変制約、`#![no_std]`、およびウォームゼロアロケーション)**:
  全ライブラリクレートで `#![no_std]` (`extern crate alloc`) と `#![forbid(unsafe_code)]` を維持し、共有構造体に内部可変性を入れず ([root ADR 0003](0003-crate-layers.md)、部分置換済みだが内部可変性禁止の節は有効)、[root ADR 0059](0059-layout-sanitizer-diagnostics.md) の I1 を保ち、ウォーム再利用された `UnicodeBuffer` での単一 `GSUB Ligature` および既定無視文字付き `digest_second` スキップ経路がヒープ割り当て `0` 回で動作し期待グリフ列を出力しなければならない。

| 境界条件 | 期待される振る舞い |
| --- | --- |
| 先行ルックアップ置換後に `ChainContext` が再走査される | `ColdBufferUnique::invalidate` 後の `ensure` が `cov_keys` を 0 クリアし、古い出現ビットマスクを再利用しない |
| `HAS_DEFAULT_IGNORABLES != 0` かつ `TRACK_UNSAFE == false` | `digest_second` 不一致の `Ligature` や `Pair` はスキップし、`Single`、`ReverseChainSingle`、および一致 `ChainContext` は正常適用する |
| `apply_short_ligature_soa` で `compCount == 1` (`count == 1`) に遭遇する | `!buffer.have_output` なら `None` を返して通常経路へフォールバックし、合字出力後なら `merge_clusters` と `LIGATED` なしの `replace_glyph` 等価置換を行う |
| `apply_short_ligature_soa` 途中で `max_ops < 0` (`merge_clusters`) | 当該合字の `ligate` を終えた後でループを抜け、`successful == false` 時は `buffer.len` を縮めない |
| バッファ中に `lig_props != 0` や部分マスク不一致が含まれる | `lig_props != 0` は事前に通常 `ApplyContext` 経路へフォールバックし、マスク不一致グリフは合字化を行わない |

## トレードオフ

- `ColdBufferUnique` に 64 スロット (`cov_keys` と `cov_hits`) を保持するため、`extra/arabic first` で `+1.11%` (`+1,969` 命令) のわずかな初期化費が発生するが、`Amiri-Regular first` `-7.72%` (`-30,801` 命令)、`extra/balinese first` `-6.67%` (`-26,036` 命令)、`Gulzar-Regular tlp first` `-3.98%` (`-371,677` 命令) のコールド削減が圧倒的に上回る。
- `S1` (毎回の `class_of_meta` 変換)、`S2` (マルチスクリプトバッファ再利用時の `GlyphLookups` 再構築および `MapBuilder` ソート費)、`S3a` (`ChainContext` fmt 3 毎の 512B 枠確保)、`S5` (計画生成時の全 GPOS ルックアップ種別走査)、`S7` (`feature_infos` 再確保) のように、共有経路へ無条件の検査と初期化を載せる案は平均と最悪ケースとも悪化しやすいため採用しない。

## 結果

採用 3 件 (`S3b + S4 + S6`) を統合し、ベースライン `449f369b` (`root ADR 0490` HEAD) とペア比較 (`SOFEL_PAIRED_MS=250`, `--filter "shaping"`, 43 項目) した最終結果は次のとおりである。

| 区分 | 件数 | `cyc_d` | `ins_d` | `cyc/HB` 推移 | `ins/HB` 推移 |
| --- | --- | --- | --- | --- | --- |
| `ALL` | 43 | `0.9817` (`-1.83%`) | `0.9835` (`-1.65%`) | `0.3257 -> 0.3225` | `0.3303 -> 0.3251` |
| `WARM` | 22 | `0.9685` (`-3.15%`) | `0.9751` (`-2.49%`) | `0.4292 -> 0.4189` | `0.4347 -> 0.4241` |
| `COLD` | 21 | `0.9957` (`-0.43%`) | `0.9924` (`-0.76%`) | `0.2439 -> 0.2452` | `0.2477 -> 0.2460` |

HarfBuzz 比 `> 0.50` の項目数は `cyc/HB` が `14 -> 12` (`WARM 10 -> 8`, `COLD 4 -> 4`)、`ins/HB` が `17 -> 14` (`WARM 12 -> 10`, `COLD 5 -> 4`) へ減少し、次の 3 項目が `<= 0.50` を達成した。
- `extra/amstelvar | shaping role-default-und`: `ins_d=0.8062` (`3292 -> 2654`)、`cyc_d=0.7982`、`cyc/HB 0.5567 -> 0.4471`、`ins/HB 0.6036 -> 0.4866` (サイクル比と命令数比ともに `<= 0.50`)
- `extra/source-serif | shaping role-default-und`: `ins_d=0.8657` (`4722 -> 4088`)、`cyc_d=0.8464`、`cyc/HB 0.5607 -> 0.4695` (`ins/HB 0.5941 -> 0.5143`)
- `Amiri-Regular | shaping fa-thelittleprince.txt`: `ins_d=0.9340` (`200.9M -> 187.7M`)、`cyc_d=0.9612`、`ins/HB 0.5176 -> 0.4838` (`cyc/HB 0.3998 -> 0.3935`)

その他の主要目標項目の改善は `extra/devanagari` WARM (`ins_d=0.8796`, `cyc_d=0.8558`)、`Amiri-Regular` COLD (`ins_d=0.9237`, `cyc_d=0.8923`)、`extra/balinese` COLD (`ins_d=0.9338`, `cyc_d=0.8886`)、`Gulzar-Regular tlp` COLD (`ins_d=0.9558`)、`extra/devanagari` COLD (`ins_d=0.9828`)、`NotoNastaliqUrdu-Regular tlp` WARM (`cyc_d=0.9191`, `ins_d=0.9966`)、`NotoNastaliqUrdu-Regular fa-words` WARM (`cyc_d=0.9365`, `ins_d=0.9983`) であり、命令数比の退行は最大の `extra/arabic` COLD でも `+1.23%` (`177071 -> 179241`) に収まった。

## テスト設計

- `crates/sofel-shape/src/layout/apply.rs` (`class_cache_tests`):
  1. `adr0491_i3_short_ligature_soa_max_ops_parity`: `apply_short_warm_gsub::<false>` と `<true>` を `max_ops = -1..=6`、部分バッファ側マスク不一致、先在 `lig_props != 0`、`count == 1` の単独と混在、および `GDEF` なし `NonspacingMark -> OtherLetter` 昇格について比較し、`successful`、`max_ops`、出力長、グリフ、`glyph_props`、`lig_props`、および `general_category` の一致を検証する。
- `crates/sofel-shape/tests/adr0491_fast_paths.rs`:
  1. `adr0491_i1_cold_coverage_memo_parity_across_mutations`: 先行 `Single` 置換による `ColdBufferUnique::invalidate` を跨ぐ多サブテーブル共有 `ChainContext` フォーマット 3 (`len > 32` および 64 スロット衝突含む) のコールド出力を `with_eager_lookups()` および `TRACK_UNSAFE = true` と比較する。
  2. `adr0491_i2_digest_second_default_ignorable_parity`: `U+200D`、`U+200C`、および `U+00AD` を含む入力で `Ligature`、`Context`、`ChainContext` (`MarkFilteringSet` と `IGNORE_MARKS` 含む)、`ReverseChainSingle`、および `PairPos` 併用時のコールドとウォーム出力を `with_eager_lookups()` および `TRACK_UNSAFE = true` と比較する。
  3. `adr0491_i3_short_ligature_soa_cluster_level_and_mark_lig_parity`: 複数候補 `LigatureSet`、全 4 `ClusterLevel` (非単調クラスタと `UNSAFE_TO_BREAK` 含む)、`GDEF` と後続 `GPOS MarkLig`、ウォーム再利用バッファでの部分範囲 `liga=0` マスク、および `GDEF` なし `NonspacingMark` 合字と `count == 1` フォールバックを検証する。
- `crates/sofel-shape/tests/adr0491_zero_alloc.rs`:
  1. `adr0491_i4_warm_ligature_and_default_ignorable_zero_alloc`: `CountingAlloc` によりウォーム単一 `GSUB Ligature` と既定無視文字付き `digest_second` 経路のヒープ割り当て回数が `0` であり期待グリフ列を出力することを検証する。

## 受けいれ条件

- `cargo +1.99 fmt --check` および `cargo +1.99 clippy -p sofel-shape -p sofel-read --all-targets -- -D warnings` が通ること。
- `cargo +1.99 test -p sofel-read` (`adr0486_sanitizer_matrix` 含む)、`cargo +1.99 test -p sofel-shape` (`adr0491_*` 含む)、および `shape_random_agrees_with_harfbuzz` が全件通過すること。
- `sofel-bench --once --filter "shaping"` で HarfBuzz との出力一致 43/43 が通ること。
- `sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh` (`0`)、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` (`2442`)、および `adr-guard` (`check-status`、`check-numbers`、`links`、`check-range --allow-status origin/main HEAD`) がすべて通ること。
