# ADR 0495: `GSUB Multiple` キャッシュ条件付け、構文検査スライス統合、および `Tag` 整数比較

Status: accepted-pending
Date: 2027-01-02
Tags: shape, read, font, sanitize, performance

## 文脈

以下の本文と表では、次の略語を用いる。
`cyc_d` はリベース前のベースライン `a713ba8b` ([root ADR 0494](0494-sanitize-pair-mark-headers-known-marks-and-ignorable-gc-mask.md) 時点の実装であり、`origin/main` `b75bdefd` / `1b2b4858` に相当する) に対する `sofel` の `CPU` (Central Processing Unit) サイクル比である。
`ins_d` は同じく `a713ba8b` に対する `sofel` の命令数比である。
`HB` は比較対象の HarfBuzz 15.1.0 を指す。
`cyc/HB` と `ins/HB` は `HB` に対するサイクル比と命令数比である。
`ALL` は全 43 項目の幾何平均、`WARM` は初回以外のウォーム整形 22 項目、`COLD` は `first shaping` で始まるコールド整形 21 項目、`tlp` は入力テキスト `fa-thelittleprince.txt` を指す。
`GSUB` と `GPOS` は OpenType の Glyph Substitution Table と Glyph Positioning Table、`GDEF` は Glyph Definition Table、`SFNT` は OpenType フォントコンテナ形式、`API` は公開インタフェース、`ABI` は C バイナリインタフェースである。

[root ADR 0494](0494-sanitize-pair-mark-headers-known-marks-and-ignorable-gc-mask.md) の実装後も、`shaping` 43 項目の `HB` 対比較ベンチマーク (リベース前 `a713ba8b`、`origin/main` `b75bdefd` / `1b2b4858` 相当) には、サイクル比 `> 0.50` の項目が 12 件 (`WARM` 8 件、`COLD` 4 件)、命令数比 `> 0.50` の項目が 14 件 (`WARM` 10 件、`COLD` 4 件) 残っていた。
特に `extra/hebrew` の `COLD` は `ins/HB` が `0.5023`、`cyc/HB` が `0.5160` であり、`<= 0.50` の目前に迫っていた。

そこで、`W1` から `W7` の 7 件の小実験を設計し、全件を個別に `a713ba8b` (`origin/main` `b75bdefd` 相当) とペア比較 (`SOFEL_PAIRED_MS=250`, `--filter "shaping"`, 43 項目) して採否を決めることにした。

## 調査した事項

[root ADR 0494](0494-sanitize-pair-mark-headers-known-marks-and-ignorable-gc-mask.md) で破棄した `V7b` は `Amiri-Regular tlp` と `NotoNastaliqUrdu-Regular tlp` を大きく改善したが、短いバッファでも `parsed_cache` 経由へ流したことで `extra/arabic` の `WARM` を退行させていた。
`apply_present` はバッファ長 16 未満のときに `parsed_cache` を `None` で呼び出すため、`c.parsed_cache.is_some()` で分岐すれば短いバッファのゼロ割り当て経路を維持したまま長いバッファのみ `GSUB Multiple` をキャッシュできる。

また、`a713ba8b` (`origin/main` `b75bdefd` 相当) における `extra/hebrew` の `COLD` を `sample` で計測したところ、`ShapePlan::new_from_layout` の `MapBuilder::compile` が `7.9%`、`marks_fmt1` が `5.8%`、`ColdBufferUnique::hit_mask` が `5.7%`、`lookup_bytes` が `4.4%`、`FontTables::collect` が `3.2%`、および `_platform_memcmp` が `3.8%` を占めていた。
さらに呼び出し元を辿ると、`Tag` の `Ord` 実装が `[u8; 4]` の派生比較を用いて `memcmp` を呼び出していたほか、`marks_fmt1` と `anchor_fmt3` の `ah[6..10] != [0; 4]` もスライス比較で `memcmp` を呼び出していた。

## 決定

全 7 実験を個別評価した結果、**`W1 + W2 + W7`** の 3 件を採用し、**`W3`、`W4`、`W5`、および `W6`** は命令数の退行または無改善のため破棄して元に戻した。

1. **`W1` (`apply_lazy_other_gsub` の `GSUB Multiple` キャッシュ条件付け, 採用)**:
   - `crates/sofel-shape/src/layout/apply.rs` の `apply_lazy_other_gsub` において、`!(meta.effective_type == gsub_view::MULTIPLE && c.parsed_cache.is_some())` のときだけ即時構文解析経路を通り、`c.parsed_cache.is_some()` となる長いバッファの `GSUB Multiple` は `pc.slots` に解析結果をキャッシュする。
   - バッファ長 16 未満で `c.parsed_cache` が `None` のときは従来の即時経路を維持し、ヒープ割り当てを増やさない。
2. **`W2` (`sofel-read` 構文検査ヘッダとスライス参照の統合, 採用)**:
   - `crates/sofel-read/src/layout/sanitize/lookups.rs` の `class_bytes_cost` において、`data.first_chunk::<6>()` の単一境界検査で形式 1 と形式 2 を処理し、6 バイト未満の入力のみ短い形式 2 と形式 4 の経路へ逃がす。
   - 同ファイル `subtable_body_const` の `gpos::PAIR` 形式 1 と形式 2、および `lookup_bytes` と `marks_fmt1` において、`first_chunk` と `get(N..)` の二重検査を `split_first_chunk` へ統合し、`POSITIONING && matches!(TY, 4..=6)` 非ワイド経路の到達不能なフォールバック分岐を除去する。
   - `marks_fmt1` のアンカー検査では `d.first_chunk::<6>()` で形式 1 の境界検査を 1 回へ減らしつつ、6 バイト未満の未知形式も従来どおり通過させて [root ADR 0059](0059-layout-sanitizer-diagnostics.md) I1 の採否整合および従来の予算消費を保つ。
3. **`W7` (`Tag` 32 ビット整数順序比較、アンカー非ゼロ配列比較、および `FontTables::collect` 整数分岐, 採用)**:
   - `crates/sofel-read/src/types.rs` の `Tag` について、`#[derive(PartialEq, Eq)]` によるパターンマッチ互換性を保ったまま `PartialOrd` と `Ord` を `self.to_u32().cmp(&other.to_u32())` で手動実装し、`Tag` 比較時の `memcmp` 呼び出しを除去する。
   - `crates/sofel-read/src/layout/sanitize/lookups.rs` の `marks_fmt1` と `anchor_fmt3` において、4 バイトのデバイスオフセット零判定をスライス比較から固定長配列比較 `[ah[6], ah[7], ah[8], ah[9]] != [0; 4]` へ改める。
   - `crates/sofel-font/src/lib.rs` の `FontTables::collect` において、`r.tag.to_u32()` の整数 `match` で 31 個の `SFNT` テーブルを照合する。

### 各小実験の結果と採否

すべての個別実験はリベース前の `root ADR 0494` 固定バイナリ `a713ba8b` (`origin/main` `b75bdefd` / `1b2b4858` 相当) とのペア実行 (`SOFEL_PAIRED_MS=250`, `--filter "shaping"`, 43 項目) で評価した。

| 実験 | 内容 | 採否 | `ALL` (`cyc_d` / `ins_d`) | `WARM` (`cyc_d` / `ins_d`) | `COLD` (`cyc_d` / `ins_d`) | 主な変動 (`ins_d` 等) と判断理由 |
| --- | --- | --- | --- | --- | --- | --- |
| `W1` | `GSUB Multiple` を `c.parsed_cache.is_some()` のみキャッシュ | **採用** | `0.9929` / `0.9985` | `0.9914` / `0.9982` | `0.9945` / `0.9988` | `Amiri tlp` `-3.05%`、`Urdu tlp` `-1.58%`、短バッファ退行なし |
| `W2` | `sofel-read` の `split_first_chunk` と `class_bytes_cost` 統合 | **採用** | `0.9931` / `0.9981` | `0.9919` / `0.9998` | `0.9943` / `0.9964` | `Roboto` COLD `-1.99%`、`Amiri` `-0.68%`、`balinese` `-0.68%` |
| `W3` | `ColdBufferUnique` の 1 件メモ迂回と 2 件直接比較 | 破棄 | `1.0131` / `1.0012` | `1.0243` / `1.0003` | `1.0016` / `1.0022` | `Gulzar tlp` COLD `+2.91%`、`Amiri` COLD `+1.57%` |
| `W4` | `MapBuilder::compile` の `active_stages` と空テーブル省略 | 破棄 | `1.1104` / `1.0009` | `1.1245` / `1.0028` | `1.0959` / `0.9989` | コード配置変化で `WARM` 全体が `+0.28%` 退行 |
| `W5` | `mark_array_apply` の `AnchorMatrix::offset` 重複除去 | 破棄 | `1.0162` / `1.0000` | `1.0276` / `1.0005` | `1.0044` / `0.9994` | 命令数無改善のため見送り |
| `W6` | `apply_short_ligature_soa` `GDEF` 同期巻き上げと `win_in_slots` 遅延 | 破棄 | `1.0149` / `0.9999` | `1.0280` / `1.0005` | `1.0013` / `0.9991` | `Gulzar fa-words` `+0.50%`、`extra/myanmar` `+0.29%` |
| `W7` | `Tag` の `u32` 比較、非スライス零検査、`FontTables` 整数分岐 | **採用** | `0.9784` / `0.9766` | `1.0151` / `0.9987` | `0.9414` / `0.9539` | `extra/hebrew` COLD `-5.55%` (`ins/HB 0.4727`)、`extra/arabic` COLD `-6.71%` |

## 実装すること

1. **`crates/sofel-shape/src/layout/apply.rs` とテスト (`crates/sofel-shape/tests/adr0495_fast_paths.rs`、`crates/sofel-shape/tests/adr0495_zero_alloc.rs`)**:
   - `apply_lazy_other_gsub` で `meta.effective_type == gsub_view::MULTIPLE && c.parsed_cache.is_some()` のときだけ `pc.slots` 経由へ流す。
   - `adr0495_i1_gsub_multiple_short_and_long_parsed_cache_parity` と `adr0495_i1_gsub_multiple_short_warm_zero_alloc` を追加する。
2. **`crates/sofel-read/src/layout/sanitize/lookups.rs`**:
   - `class_bytes_cost` の `first_chunk::<6>()` 統合、`gpos::PAIR` 形式 1 と 2 の `split_first_chunk` 化、`MARK_*` 非ワイド到達不能分岐の除去、`lookup_bytes` の `split_first_chunk::<6>()` 化、`marks_fmt1` の `split_first_chunk` と `d.first_chunk::<6>()` 化、および `marks_fmt1` と `anchor_fmt3` の固定長配列零比較を実装する。
   - `adr0493_tests` に `adr0495_i2_class_bytes_cost_and_lookup_bytes_boundary_parity` と `adr0495_i3_anchor_fmt3_nonzero_device_offset_bytes` を追加する。
3. **`crates/sofel-read/src/types.rs` と `crates/sofel-font/src/lib.rs` および `crates/sofel-font/tests/adr0495_font_tables.rs`**:
   - `Tag` に `to_u32()` を使う `PartialOrd` と `Ord` を実装し、`adr0495_tests::adr0495_i3_tag_ord_matches_byte_lexicographical_order` を追加する。
   - `FontTables::collect` を `r.tag.to_u32()` による `match` へ変更し、`adr0495_i3_font_tables_collect_wide_and_duplicate_tags` を追加する。

## 実装しないこと

- `sofel-read`、`sofel-font`、`sofel-shape`、`sofel-capi` を含む公開 `API`、構造体公開フィールド、および C `ABI` シンボルは変更しない。
- 破棄した `W3`、`W4`、`W5`、および `W6` のコードは一切残さない。

## 不変条件

- **I1 (`apply_lazy_other_gsub` の `GSUB Multiple` キャッシュ条件付け整合と短バッファ非確保)**:
  `apply_lazy_other_gsub` は `apply_present` 経由で `c.parsed_cache` が `None` となるバッファ長 16 未満の短実行でヒープ確保を行わず、かつバッファ長 16 以上で `c.parsed_cache.is_some()` となる長実行を含めた全 4 `ClusterLevel` で `with_eager_lookups()` および `TRACK_UNSAFE = true` と完全に一致しなければならない。
- **I2 (`sofel-read` ヘッダ統合の境界および [root ADR 0059](0059-layout-sanitizer-diagnostics.md) I1 予算整合)**:
  `class_bytes_cost`、`subtable_body_const` の `gpos::PAIR` 形式 1 と 2 および `MARK_*` 形式 1、`lookup_bytes` の `USE_MARK_FILTERING_SET` 境界検査、ならびに `marks_fmt1` の行およびアンカー検証は、[root ADR 0059](0059-layout-sanitizer-diagnostics.md) I1 の採否整合および従来の予算消費を保ち、真偽値と残余予算の双方で従来の参照実装と完全に一致しなければならない。
- **I3 (`Tag` 順序一致、アンカーデバイス非ゼロ検出、および `FontTables::collect` 一致)**:
  任意の `Tag(a)` と `Tag(b)` について `Tag(a).cmp(&Tag(b)) == a.cmp(&b)` が成り立ち、`marks_fmt1` と `anchor_fmt3` は 4 バイトのデバイスオフセット領域 `6..10` のいずれか 1 バイトでも非ゼロならデバイス検査へ進み、`FontTables::collect` はワイドテーブルと重複タグ先頭優先を含めて `sfnt.table` と一致しなければならない。
- **I4 (安全性、不変制約、および `#![no_std]`)**:
  全ライブラリクレートで `#![no_std]` (`extern crate alloc`) と `#![forbid(unsafe_code)]` を維持し、共有構造体に内部可変性を入れない ([root ADR 0003](0003-crate-layers.md)、部分置換済みだが内部可変性禁止の節は有効)。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `GSUB Multiple` を含む長さ 1、4、8、16、32 の入力を全 4 `ClusterLevel` で整形する | 短実行は確保 0 回で通り、全入力で `with_eager_lookups()` および `TRACK_UNSAFE = true` と出力が一致する | `I1` |
| `class_bytes_cost` の 6 バイト未満境界、`USE_MARK_FILTERING_SET` 欠損 `Lookup`、2 バイト未知アンカー、および 5 バイト切り詰めアンカーを検査する | 形式 2 の 4 バイト入力と形式 4 の 5 バイト入力は `Cost::Bytes(0)` を返し、`marks_fmt1` の残余予算が一致する | `I2` |
| 上位ビット境界を含む `Tag` 対、オフセット `6..10` の各バイトのみ非ゼロの `Anchor` 形式 3、および `MAXP`/`HHEA`/`HMTX` 併存フォントを検査する | `Tag` 順序はバイト辞書順と一致し、領域外デバイスは拒否され、ワイドテーブルが選ばれる | `I3` |

## トレードオフ

- `Tag` から `#[derive(PartialOrd, Ord)]` を外して手動実装にしたが、`#[derive(PartialEq, Eq)]` は残しているため `match` 式の構造的同値性および公開 `API` は変わらない。
- `FontTables::collect` は 31 個の `u32` 定数分岐へ展開しているが、文字列スライス比較による `memcmp` 呼び出しが消えるためコールド経路の命令数と分岐コストが大きく下がる。

## 結果

採用 3 件 (`W1 + W2 + W7`) を統合し、リベース前のベースライン `a713ba8b` ([root ADR 0494](0494-sanitize-pair-mark-headers-known-marks-and-ignorable-gc-mask.md) HEAD、`origin/main` `b75bdefd` / `1b2b4858` 相当) とペア比較 (`SOFEL_PAIRED_MS=250`, `--filter "shaping"`, 43 項目) した最終結果は次のとおりである。

| 区分 | 件数 | `cyc_d` | `ins_d` | `cyc/HB` 推移 | `ins/HB` 推移 |
| --- | --- | --- | --- | --- | --- |
| `ALL` | 43 | `0.9488` (`-5.12%`) | `0.9737` (`-2.63%`) | `0.3106 -> 0.3030` | `0.3167 -> 0.3088` |
| `WARM` | 22 | `0.9716` (`-2.84%`) | `0.9962` (`-0.38%`) | `0.3987 -> 0.4023` | `0.4128 -> 0.4116` |
| `COLD` | 21 | `0.9255` (`-7.45%`) | `0.9508` (`-4.92%`) | `0.2392 -> 0.2252` | `0.2399 -> 0.2284` |

`HB` 比 `> 0.50` の項目数は `cyc/HB` が `12 -> 11` (`WARM 8 -> 8`, `COLD 4 -> 3`)、`ins/HB` が `14 -> 13` (`WARM 10 -> 10`, `COLD 4 -> 3`) へ減少し、**`extra/hebrew` の `COLD` が `cyc/HB 0.5160 -> 0.4772` (`cyc_d=0.9255`) および `ins/HB 0.5023 -> 0.4750` (`ins_d=0.9470`) として新たに `<= 0.50` へ到達した**。
その他の目標項目の推移は、`extra/arabic` `COLD` (`ins_d=0.9331`, `ins/HB 0.5451 -> 0.5093`, `cyc/HB 0.5444 -> 0.5092`)、`Amiri-Regular tlp` `COLD` (`ins_d=0.9651`, `ins/HB 0.5591 -> 0.5418`, `cyc/HB 0.5683 -> 0.5453`)、`extra/balinese` `COLD` (`ins_d=0.9638`, `ins/HB 0.5460 -> 0.5263`)、`Amiri-Regular tlp` `WARM` (`ins_d=0.9696`, `ins/HB 0.4810 -> 0.4692`, `cyc/HB 0.3930 -> 0.3691`)、`NotoNastaliqUrdu-Regular tlp` `WARM` (`ins_d=0.9830`, `ins/HB 0.7468 -> 0.7327`, `cyc/HB 0.7291 -> 0.5898`)、および `extra/balinese` `WARM` (`ins_d=0.9713`, `cyc_d=0.9408`) である。

## テスト設計

- `crates/sofel-shape/tests/adr0495_fast_paths.rs`:
  1. `adr0495_i1_gsub_multiple_short_and_long_parsed_cache_parity`: `GSUB Multiple` を含む長さ 1、8、16、32 の入力を全 4 `ClusterLevel` でウォーム整形し、`with_eager_lookups()` および `TRACK_UNSAFE = true` との完全一致を検証する。
- `crates/sofel-shape/tests/adr0495_zero_alloc.rs`:
  1. `adr0495_i1_gsub_multiple_short_warm_zero_alloc`: `GSUB Multiple` を含む長さ 4 のウォーム整形でヒープ確保が 0 回であることを検証する。
- `crates/sofel-read/src/layout/sanitize/lookups.rs` (`adr0493_tests`):
  1. `adr0495_i2_class_bytes_cost_and_lookup_bytes_boundary_parity`: `class_bytes_cost` の 6 バイト未満境界、`USE_MARK_FILTERING_SET` 付き `lookup_bytes` 境界、および `marks_fmt1` の形式 1 と未知形式の予算一致を検証する。
  2. `adr0495_i3_anchor_fmt3_nonzero_device_offset_bytes`: オフセット `6..10` の各バイト単独非ゼロ時の検査実行と全ゼロ通過を検証する。
- `crates/sofel-read/src/types.rs` (`adr0495_tests`):
  1. `adr0495_i3_tag_ord_matches_byte_lexicographical_order`: `Tag` の `Ord`、`PartialOrd`、および `PartialEq` が `[u8; 4]` と全件一致することを検証する。
- `crates/sofel-font/tests/adr0495_font_tables.rs`:
  1. `adr0495_i3_font_tables_collect_wide_and_duplicate_tags`: ワイドテーブル優先と `FontTables::collect` の一致を検証する。

## 受けいれ条件

- `cargo +1.99 fmt --all -- --check` および `cargo +1.99 clippy -p sofel-shape -p sofel-read -p sofel-font --all-targets -- -D warnings` が通ること。
- `cargo +1.99 test -p sofel-read`、`cargo +1.99 test -p sofel-font`、`cargo +1.99 test -p sofel-shape`、および `shape_random_agrees_with_harfbuzz` が全件通過すること。
- `sofel-bench --once --filter "shaping"` で `HB` との出力一致 43/43 が通ること。
- `sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh` (`0`)、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` (`2442`)、および `adr-guard` (`check-status`、`check-numbers`、`links`、`check-range --allow-status origin/main HEAD` すなわち `b75bdefd HEAD`) がすべて通ること。

## 参考文献

なし
