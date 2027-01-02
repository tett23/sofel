# ADR 0496: 32 ビットタグ分岐、事前整列単純フィーチャーマップ、およびアンカー境界検査の統合

Status: accepted-pending
Date: 2027-01-02
Tags: shape, read, font, sanitize, performance

## 文脈

以下の本文と表では、次の略語を用いる。
`cyc_d` はベースライン `89ae7488` (リベース前の [root ADR 0495](0495-gsub-multiple-cache-read-header-slices-and-tag-u32-ord.md) 実装、`origin/main` の `bd324ec2` および `cc628b0f` に相当) に対する `sofel` の `CPU` (Central Processing Unit) サイクル比である。
`ins_d` は同じく `89ae7488` (`bd324ec2` / `cc628b0f` に相当) に対する `sofel` の命令数比である。
`HB` は比較対象の HarfBuzz 15.1.0 を指す。
`cyc/HB` と `ins/HB` は `HB` に対するサイクル比と命令数比である。
`ALL` は全 43 項目の幾何平均、`WARM` は初回以外のウォーム整形 22 項目、`COLD` は `first shaping` で始まるコールド整形 21 項目、`tlp` は入力テキスト `fa-thelittleprince.txt` を指す。
`GSUB` と `GPOS` は OpenType の Glyph Substitution Table と Glyph Positioning Table、`GDEF` は Glyph Definition Table、`SFNT` は OpenType フォントコンテナ形式、`AAT` は Apple Advanced Typography、`cmap` は文字コードからグリフ番号への対応表、`API` は公開インタフェース、`ABI` は C バイナリインタフェースである。

[root ADR 0495](0495-gsub-multiple-cache-read-header-slices-and-tag-u32-ord.md) により `extra/hebrew` の `COLD` は `HB` 比 `<= 0.50` へ到達したが、ベースライン `89ae7488` (`origin/main` の `bd324ec2` / `cc628b0f` に相当) のペア計測 (`SOFEL_PAIRED_MS=250`, `--filter "shaping"`, 43 項目) には `cyc/HB > 0.50` の項目が 11 件 (`WARM` 8 件、`COLD` 3 件)、`ins/HB > 0.50` の項目が 13 件 (`WARM` 10 件、`COLD` 3 件) 残っていた。
特に `extra/arabic` の `COLD` は `cyc/HB` が `0.5028` かつ `ins/HB` が `0.5001` であり、`extra/balinese` の `COLD` も `cyc/HB` が `0.5039` かつ `ins/HB` が `0.5248` で、両項目とも `<= 0.50` の直前にあった。

そこで、既知の不採用実験と重ならない範囲で `X1` から `X6b` までの小実験を設計し、全件を個別に `89ae7488` (`bd324ec2` / `cc628b0f` に相当) とペア比較して採否を決めることにした。

## 調査した事項

`89ae7488` (`bd324ec2` / `cc628b0f` に相当) のコード経路を調べたところ、`sofel-read`、`sofel-font`、および `sofel-shape` の複数箇所で 4 バイトタグが `&tag.0` や `&script.to_be_bytes()` のスライス `match` として残っており、バイト比較と余分な分岐がコールド整形に累積していた。
また、`ShapePlan::new_from_layout` の単純フィーチャー計画 (`MapBuilder::is_simple == true`) では `collect_features` の出力順がすでに固定順に近いにもかかわらず `MapBuilder::compile` で毎回ソート、重複統合ループ、および最大 48 回の `binary_search_by_key` を実行していた。
さらに、`sofel-read` の `marks_fmt1` は 6 バイト検査と形式 3 の 10 バイト検査の二段階分岐を持ち、`cmap::Cmap::records` と `TagRecords` も 1 件ごとの境界再計算を行っていた。
ウォーム経路では `apply_short_warm_gsub` が毎回 `apply_string` を経由して常に `sync_with_links` を呼び出し、`apply_known_marks` も `IGNORE_FLAGS_LOCAL` (`0x000E`) のみを含む `lprops` に対して `check_glyph_property_soa_ready` の分岐を残していた。

## 決定

全実験を個別にペア計測 (`SOFEL_PAIRED_MS=250`, `--filter "shaping"`, 43 項目) した結果、**`X1`、`X3b`、`X4`、`X5` の一部 (`Sfnt::record`)、および `X6b`** の 5 群を採用し、退行または無改善だった **`X2`、`X2b`、`X3`、`X5` の残部 (`FontTables::collect<FOR_SHAPING>`)、および `X6`** は破棄して元に戻した。

1. **`X1` (32 ビット整数タグ比較への統一, 採用)**:
   - `crates/sofel-read/src/sfnt.rs` (下記 `Sfnt::record` と統合)、`crates/sofel-read/src/layout/mod.rs` の `TagRecords::find`、`crates/sofel-read/src/layout/sanitize/lists.rs` の `feature_rem`、`crates/sofel-font/src/lib.rs` の `ShapingTables::table` と `Font::shaping_tables`、`crates/sofel-shape/src/tag.rs` の `old_tag_from_script`、`crates/sofel-shape/src/layout/mod.rs` の `Table::find_feature`、および `crates/sofel-shape/src/plan.rs` の `Shaper::categorize` と `AatTables::collect` について、`[u8; 4]` 比較とバイト列 `match` を `u32` 整数比較へ置き換える。
2. **`X3b` (事前整列単純フィーチャー放出と二本ポインタ照合, 採用)**:
   - `crates/sofel-shape/src/layout/map.rs` に指定ステージへ登録する `MapBuilder::add_feature_at_stage` を追加し、`crates/sofel-shape/src/plan.rs` の `collect_features` でカスタム収集フックも利用者指定フィーチャーも上書きもない既定単純計画のときに `rvrn` を含む固定フィーチャー群を `Tag` の昇順かつ重複なしで放出する。
   - `crates/sofel-shape/src/layout/map.rs` の `MapBuilder::compile` で、`is_simple == true` のときは `merged.is_sorted_by_key(|a| a.tag)` が成り立てば整列と重複統合ループを省き、`feature_indices` の計算では `is_simple` を含めて常に二本ポインタ走査を使い、末尾の重複ソート条件を除去する。
3. **`X4` (`marks_fmt1` と `anchor_fmt3` のスライス境界統合、`Cmap::records`、および `TagRecords` チャンク参照, 採用)**:
   - `crates/sofel-read/src/layout/sanitize/lookups.rs` の `subtable_body_const` で `MARK_BASE` と `MARK_MARK` かつ形式 1 のときに不要な再度の長さ検査を省き、`marks_fmt1` では `d.first_chunk::<10>()` を先に試して形式 3 かつ 4 バイトデバイス領域 `u32` 非ゼロの検査を行い、10 バイト未満のときだけ `d.first_chunk::<6>()` へ流す。
   - 同 `anchor_fmt3` の 4 バイトデバイス領域零判定も `u32::from_be_bytes` へ改め、`crates/sofel-read/src/cmap/mod.rs` の `Cmap::records` は `self.records.iter()` から直接レコードを構築し、`crates/sofel-read/src/layout/mod.rs` の `TagRecords::{record, tag, get}` は `as_chunks::<6>()` で 6 バイト固定長チャンクを直接読む。
4. **`X5` の採否 (`Sfnt::record` のみ採用、`FontTables::collect<FOR_SHAPING>` 等は破棄)**:
   - `crates/sofel-read/src/sfnt.rs` の `Sfnt::record` でディレクトリ配列を `u32` タグ一致まで先に走査し、一致した 1 件だけ `TableRecord::parse` を呼ぶ変更のみ採用する。
   - `FontTables::collect<const FOR_SHAPING: bool>` による `Font::open` の二重単相化とメトリクス同時読み出しは命令数退行のため破棄する。
5. **`X6b` (`apply_short_warm_gsub` の遅延出力同期と `apply_known_marks` の `lprops` 絞り込み, 採用)**:
   - `crates/sofel-shape/src/layout/apply.rs` の `apply_short_warm_gsub` で、`prepare_deferred_output` をステージ開始前とポーズ復帰後へ移し、空バッファやマスク 0 のルックアップを先に弾き、`apply_forward` の後に `ret || c.buffer.have_output || !c.buffer.successful` のときだけ `sync_with_links` を呼ぶ。
   - 同ファイルの `apply_known_marks` で、`check_glyph_property_soa_ready` の前に `(lprops & !IGNORE_FLAGS_LOCAL) != 0` を確かめ、マーク添付クラスやマークフィルタ集合を使わない通常ルックアップの分岐を省く。

### 各小実験の結果と採否

すべての個別実験は `89ae7488` (`origin/main` の `bd324ec2` / `cc628b0f` に相当) 固定バイナリとのペア実行 (`SOFEL_PAIRED_MS=250`, `--filter "shaping"`, 43 項目) で評価した。

| 実験 | 内容 | 採否 | `ALL` (`cyc_d` / `ins_d`) | `WARM` (`cyc_d` / `ins_d`) | `COLD` (`cyc_d` / `ins_d`) | 主な変動 (`ins_d` 等) と判断理由 |
| --- | --- | --- | --- | --- | --- | --- |
| `X1` | 32 ビット整数タグ比較への統一 | **採用** | `0.9746` / `0.9971` | `0.9630` / `0.9993` | `0.9869` / `0.9948` | `SourceSerif` COLD `-1.86%`、`extra/arabic` COLD `-1.07%`、全項目で命令数退行 0 |
| `X2` | `hit_mask` の 1 件直接比較と形式 1 と 2 の 2 件直接比較 | 破棄 | `0.9767` / `0.9979` | `0.9617` / `0.9992` | `0.9926` / `0.9966` | `extra/balinese` COLD `+0.13%`、`Amiri tlp` COLD `+0.03%` 退行のため破棄 |
| `X2b` | `hit_mask` の形式 1 のみ 2 件直接比較 | 破棄 | `0.9783` / `0.9982` | `0.9648` / `0.9995` | `0.9927` / `0.9968` | `extra/balinese` COLD `+0.20%` 退行のため破棄 |
| `X3` | `MapBuilder::compile` の単純整列と二本ポインタ照合 | 破棄 | `0.9873` / `0.9986` | `0.9787` / `0.9996` | `0.9963` / `0.9976` | `SourceSerif` `-2.80%` だが `extra/amstelvar` COLD `+2.34%` 退行のため `X3b` へ置換 |
| `X3b` | `collect_features` 事前整列放出と重複統合省略 | **採用** | `0.9754` / `0.9933` | `0.9658` / `0.9993` | `0.9856` / `0.9871` | `SourceSerif` `-5.44%`、`extra/amstelvar` `-4.88%`、`extra/hebrew` `-3.34%` |
| `X4` | アンカー 10 バイト先検査、`Cmap::records`、および `TagRecords` チャンク化 | **採用** | `0.9942` / `0.9972` | `0.9968` / `0.9998` | `0.9916` / `0.9944` | `extra/arabic` COLD `ins_d=0.9720` (`ins/HB 0.4941` へ反転) |
| `X5` | `FontTables::collect<FOR_SHAPING>` と `Sfnt::record` 整数走査 | 一部採用 | `0.9785` / `0.9986` | `0.9645` / `0.9994` | `0.9934` / `0.9978` | 全体は `Mplus1p` `+0.21%` 退行のため `Sfnt::record` のみ残し残部破棄 |
| `X6` | `apply_lazy_subtables_with_win` 1 件展開と統合変更 | 破棄 | `0.9828` / `0.9987` | `0.9695` / `1.0000` | `0.9969` / `0.9974` | `extra/arabic` WARM `+0.80%`、`Amiri tlp` WARM `+0.56%` 退行のため破棄 |
| `X6b` | `apply_short_warm_gsub` 同期遅延と `apply_known_marks` `lprops` 絞込 | **採用** | `0.9788` / `0.9981` | `0.9606` / `0.9991` | `0.9984` / `0.9971` | `extra/myanmar` WARM `ins_d=0.9882` (`ins/HB 0.6553 -> 0.6476`) |

## 実装すること

1. **`crates/sofel-read/src/{sfnt.rs, cmap/mod.rs, layout/mod.rs, layout/sanitize/lists.rs, layout/sanitize/lookups.rs}`**:
   - `Sfnt::record` で `u32` タグ一致走査の後に `TableRecord::parse` を呼び出し、`Cmap::records` で `&self.records` から直接 `EncodingRecord` を生成する。
   - `TagRecords::{record, tag, find, get}` を `as_chunks::<6>()` と `u32` 比較へ改め、`feature_rem` を `SIZE`、`SS`、および `CV` の `u32` 比較にする。
   - `lookups.rs` の `subtable_body_const`、`marks_fmt1`、および `anchor_fmt3` の境界検査と `u32` 零判定を実装し、`adr0496_i3_marks_fmt1_anchor_length_boundaries_and_budget` と統合テスト `crates/sofel-read/tests/adr0496_sfnt_cmap_layout.rs` を追加する。
2. **`crates/sofel-font/src/lib.rs` と `crates/sofel-font/tests/adr0496_shaping_tables.rs`**:
   - `ShapingTables::table` と `Font::shaping_tables` を `to_u32()` による `match` へ改め、`adr0496_i1_shaping_tables_and_table_u32_dispatch` を追加する。
3. **`crates/sofel-shape/src/{tag.rs, layout/mod.rs, layout/map.rs, plan.rs, layout/apply.rs}` と `crates/sofel-shape/tests/adr0496_warm_parity.rs`**:
   - `old_tag_from_script`、`Table::find_feature`、`Shaper::categorize`、および `AatTables::collect` を `u32` タグ比較へ改める。
   - `collect_features` に事前整列済みの単純フィーチャー放出経路を入れ、`MapBuilder::{add_feature_at_stage, compile}` を更新して二本ポインタ照合へ統一する。
   - `apply_short_warm_gsub` の遅延出力準備と `sync_with_links` 呼び出し条件、および `apply_known_marks` の `(lprops & !IGNORE_FLAGS_LOCAL) != 0` 条件を実装し、ユニットテストと統合テスト `crates/sofel-shape/tests/adr0496_warm_parity.rs` を追加する。

## 実装しないこと

- `sofel-read`、`sofel-font`、`sofel-shape`、`sofel-capi` を含む公開 `API`、公開構造体フィールド、および C `ABI` シンボルは変更しない。
- 破棄した `X2`、`X2b`、`X3`、`X5` の `FontTables::collect<FOR_SHAPING>`、および `X6` の `apply_lazy_subtables_with_win` 展開は残さない。

## 不変条件

- **I1 (`u32` タグ比較、`Sfnt::record`、`ShapingTables`、`old_tag_from_script`、`Table::find_feature`、`Shaper::categorize`、および `AatTables::collect` の一致)**:
  `Sfnt::record`、`TagRecords::find`、`feature_rem`、`ShapingTables::table`、`Font::shaping_tables`、`old_tag_from_script`、`Table::find_feature`、`Shaper::categorize`、および `AatTables::collect` は、重複タグの先頭優先と大文字小文字および数値の境界を含め、従来のバイト列照合と全入力で完全に一致しなければならない。
- **I2 (事前整列単純フィーチャー計画と `MapBuilder::compile` の一致)**:
  `collect_features` の単純計画経路は、すべての方向 (`Ltr`、`Rtl`、`Ttb`、`Btt`) において `is_simple == false` の完全経路 (手動ソートおよび重複統合) と同じ `Map` (マスク、ステージ、および各フラグ) を生成しなければならない。
- **I3 (`marks_fmt1` と `anchor_fmt3` の [root ADR 0059](0059-layout-sanitizer-diagnostics.md) I1 予算整合および `Cmap::records` と `TagRecords` 境界一致)**:
  `subtable_body_const` の `MARK_*` 検査、`marks_fmt1` の 6 から 10 バイト境界と未知形式通過、`anchor_fmt3` の 4 バイト非ゼロ検出、`Cmap::records` の末尾切り詰め、および `TagRecords` の切り詰め読み取りは、真偽値と残余予算と反復子の全要素で従来実装と完全に一致しなければならない。
- **I4 (`apply_short_warm_gsub` のポーズ整合と `apply_known_marks` の `lprops` 整合、および安全性)**:
  `apply_short_warm_gsub` の遅延出力同期と `apply_known_marks` の属性検査省略は、全 4 段階の `ClusterLevel` で `with_eager_lookups()` および `PRODUCE_UNSAFE_TO_CONCAT` と出力が完全に一致し、全クレートで `#![no_std]` と `#![forbid(unsafe_code)]` および内部可変性禁止 ([root ADR 0003](0003-crate-layers.md)) を維持しなければならない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 重複 `cmap` や重複 `morx` や重複 `GSUB` を含むフォント、`ss01` と `cv01` の 4 バイト境界、および `dev2`/`dev3`/`mymr`/`mym2` タグを検査する | 先頭レコードが選ばれ、`cv01` の 4 バイトパラメータが拒否され、全シェイパー判定が一致する | `I1` |
| `Latn`、`Hebr`、`Thai`、`Qaag` と `Ltr`/`Rtl`/`Ttb`/`Btt` の全組で、空および非空の `GSUB` と `GPOS` に対して単純計画と非単純 `compile()` を比較する | 生成された `Map` の `global_mask` と全 `FeatureInfo` フィールドが一致する | `I2` |
| 11 バイトと 12 バイトの `MARK_BASE` と `MARK_MARK`、6 バイトと 10 バイトの `Anchor` 形式 1、7 と 8 バイトの形式 2、9 と 10 バイトおよび非ゼロ `Device` (正常、予算不足、および境界外) の形式 3、2 と 10 バイトの未知形式 5、および切り詰め済み `cmap` と `FeatureList` を検査する | 真偽値、残余予算 (`40 -> 36`、`40 -> 28`、`11 -> 0` 等)、前後方向反復、および境界外 `OutOfBounds` が一致する | `I3` |
| アラビア文字 `init` と合字 `liga` のポーズ境界およびフラグ 0 と `markAttachClass` (`0x0100`) 付き `GPOS` を 8 回連続整形する | 全 4 `ClusterLevel` で遅延評価、先行評価、および安全フラグ生成ありの結果が一致する | `I4` |

## トレードオフ

- `collect_features` の単純計画経路ではフィーチャーリストを `Tag` の辞書順にハードコードして放出するため、将来ここへ新しい共通フィーチャーを足す場合はアルファベット順を保つ位置に挿入する必要がある。
- 万一順序が崩れても `MapBuilder::compile` の `is_sorted_by_key` 判定とユニットテスト `adr0496_i2_simple_collect_features_presorted_matches_full_compile` が退行と不整合を直ちに防ぐ。
- `apply_short_warm_gsub` では高速化のために空バッファとマスク 0 判定および `apply_forward` 呼び出しを直接展開しているため、`apply_string` 本体の呼び出し規約を変える場合は同時更新が要る。

## 結果

採用 5 群 (`X1 + X3b + X4 + Sfnt::record + X6b`) を統合し、ベースライン `89ae7488` (リベース前の [root ADR 0495](0495-gsub-multiple-cache-read-header-slices-and-tag-u32-ord.md) HEAD、`origin/main` の `bd324ec2` / `cc628b0f` に相当) とペア比較 (`SOFEL_PAIRED_MS=250`, `--filter "shaping"`, 43 項目) した最終結果は次のとおりである。

| 区分 | 件数 | `cyc_d` | `ins_d` | `cyc/HB` 推移 | `ins/HB` 推移 |
| --- | --- | --- | --- | --- | --- |
| `ALL` | 43 | `0.9697` (`-3.03%`) | `0.9885` (`-1.15%`) | `0.3027 -> 0.2970` | `0.3085 -> 0.3056` |
| `WARM` | 22 | `0.9679` (`-3.21%`) | `0.9990` (`-0.10%`) | `0.4004 -> 0.3953` | `0.4118 -> 0.4116` |
| `COLD` | 21 | `0.9716` (`-2.84%`) | `0.9776` (`-2.24%`) | `0.2258 -> 0.2201` | `0.2280 -> 0.2237` |

`HB` 比 `> 0.50` の項目数は `cyc/HB` が `11 -> 9` (`WARM 8 -> 8`, `COLD 3 -> 1`)、`ins/HB` が `13 -> 12` (`WARM 10 -> 10`, `COLD 3 -> 2`) へ減少し、新たに **`extra/arabic` の `COLD` が両指標で `<= 0.50` (`cyc/HB 0.5028 -> 0.4829`、`cyc_d=0.9551`、`ins/HB 0.5001 -> 0.4896`、`ins_d=0.9647`) へ反転し、`extra/balinese` の `COLD` も `cyc/HB 0.5039 -> 0.4987` (`cyc_d=0.9925`、`ins/HB 0.5248 -> 0.5221`) としてサイクル比 `<= 0.50` に到達した**。
これにより `COLD` 21 項目のうち残る `> 0.50` は、サイクル比では `Amiri-Regular tlp` (`0.5425`) の 1 件、命令数比では `Amiri-Regular tlp` (`0.5373`) と `extra/balinese` (`0.5221`) の 2 件だけとなった。
そのほかの主要項目は、`extra/hebrew` `COLD` (`ins_d=0.9562`、`ins/HB 0.4720 -> 0.4573`、`cyc/HB 0.4810 -> 0.4519`)、`SourceSerifVariable-Roman` `COLD` (`ins_d=0.9284`)、`Roboto-Regular` `COLD` (`ins_d=0.9452`)、`extra/amstelvar` `COLD` (`ins_d=0.9454`)、`extra/myanmar` `WARM` (`ins_d=0.9882`、`ins/HB 0.6553 -> 0.6476`、`cyc/HB 0.6138 -> 0.5929`)、`NotoNastaliqUrdu-Regular tlp` `WARM` (`ins_d=0.9981`、`ins/HB 0.7353 -> 0.7340`)、および `hi-words` `WARM` (`ins_d=0.9977`、`ins/HB 0.6255 -> 0.6241`) である。

## テスト設計

- `crates/sofel-read/tests/adr0496_sfnt_cmap_layout.rs`:
  1. `adr0496_i1_sfnt_record_and_layout_tag_u32_parity`: 未整列重複タグ付き `SFNT` の先頭優先、`ScriptList` と `LangSys` の二分探索一致、および `feature_rem` の `liga`/`size`/`ss01`/`cv01` 境界を検証する。
  2. `adr0496_i3_cmap_records_and_tag_records_truncation_parity`: 切り詰めを含む `Cmap::records` の前後反復と `TagRecords` の切り詰め読み取りを検証する。
- `crates/sofel-read/src/layout/sanitize/lookups.rs` (`adr0493_tests`):
  1. `adr0496_i3_marks_fmt1_anchor_length_boundaries_and_budget`: `MARK_BASE` の `Anchor` 形式 1、2、3 (非ゼロ `Device` 正常、予算不足、および境界外を含む)、および未知形式 5 の各バイト長境界と残余予算消費、ならびに 11 バイトと 12 バイトの `MARK_BASE` と `MARK_MARK` 境界を検証する。
- `crates/sofel-font/tests/adr0496_shaping_tables.rs`:
  1. `adr0496_i1_shaping_tables_and_table_u32_dispatch`: `Font::shaping_tables` の重複 `GSUB` 先頭優先および `ShapingTables::table` と `Font::shaping_table` の `u32` ディスパッチを検証する。
- `crates/sofel-shape/src/plan.rs` (`adr0252_tests`):
  1. `adr0496_i1_shaper_categorize_and_aat_collect_u32_parity`: `Shaper::categorize` のスクリプト別分岐と `AatTables::collect` の未整列重複 `morx` 先頭優先を検証する。
  2. `adr0496_i2_simple_collect_features_presorted_matches_full_compile`: 空および非空の `GSUB` と `GPOS` に対して全 4 方向とスクリプト組で単純事前整列計画と非単純計画の `Map` 全項目一致を検証する。
- `crates/sofel-shape/tests/adr0496_warm_parity.rs`:
  1. `adr0496_i4_short_warm_with_pause_and_known_marks_props_parity`: ポーズ境界付きアラビア語 `GSUB` と `markAttachClass` 有無の `GPOS` を 8 回反復して全 4 `ClusterLevel` での `with_eager_lookups()` および `PRODUCE_UNSAFE_TO_CONCAT` 一致を検証する。

## 受けいれ条件

- `cargo +1.99 fmt --all -- --check` および `cargo +1.99 clippy -p sofel-shape -p sofel-read -p sofel-font --all-targets -- -D warnings` が通ること。
- `cargo +1.99 test -p sofel-read`、`cargo +1.99 test -p sofel-font`、`cargo +1.99 test -p sofel-shape`、および `shape_random_agrees_with_harfbuzz` が全件通過すること。
- `sofel-bench --once --filter "shaping"` で `HB` との出力一致 43/43 が通ること。
- `sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh` (`0`)、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` (`2442`)、および `adr-guard` (`check-status`、`check-numbers`、`links`、`check-range --allow-status origin/main HEAD`、`bd324ec2 HEAD`) がすべて通ること。

## 参考文献

なし
