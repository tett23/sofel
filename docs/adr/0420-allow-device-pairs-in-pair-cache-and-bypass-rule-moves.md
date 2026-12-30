# ADR 0420: `PairCache` に Device 表付きペアを許可し非文脈 lookup の規則表経由を省く

Status: accepted-pending

## 文脈

可変フォントと短文のシェーピングで、HarfBuzz に対する速度差が残っている。
2026-12-30 の Wave 1 統合計測（`origin/main` `866e33f5`、`sample` 採取 966 標本）では、`SourceSerifVariable-Roman` による `react-dom.txt` のシェーピングが HB 比 1.46 倍（`wght=500` で 1.41 倍）、`extra/source-serif` が 1.33 倍、`extra/hebrew` が 1.32 倍、`extra/arabic` が 1.26 倍である。

遅さの主な原因は四つのホットパスに集中している。
この ADR は、[ADR 0408](0408-shaping-lookup-tables-and-persistent-nominal-glyph-cache.md) が決めた `PairCache` からの Device 表除外を改訂し、あわせて非文脈 lookup の規則経路迂回、`apply_pair_x_advance_dev` の遅延パース、および `words == 1` の `collect_present` 高速化を決める。

## 調査した事項

2026-12-30 の `origin/main`（`866e33f5`）のコードと `sample` プロファイルを照合して、次の四点を確認した。

第一に、`crates/sofel-shape/src/layout/gpos.rs` の `is_simple_pair` は `ValueFormat::X_PLACEMENT | ValueFormat::X_ADVANCE` だけを許可し、`X_PLACEMENT_DEVICE`（`0x10`）と `X_ADVANCE_DEVICE`（`0x40`）を除外している。
可変フォントの標準的な `PairPos` は `valueFormat1 = 0x0044`（`X_ADVANCE | X_ADVANCE_DEVICE`）を持つため、`PairCache` が完全に無効化されていた。
一方、`crates/sofel-shape/src/layout/pair_cache.rs` の `PairCache::bind` はすでに `font_serial`、`scale`、`ppem`、`coords` の 4 軸すべてを比較して `slots` と `marks` を消去しており、`crates/sofel-shape/src/layout/apply.rs` の `apply_map` が GPOS 開始時にこれらすべてを渡している。
さらに、`crates/sofel-shape/src/buffer.rs` の `LazyLayoutCache::sync_tables` も `ShapePlan` 側の `font_serial` 変化時に `pairs.clear()` を呼んでいる。

第二に、`apply_lazy_lookup_at` が温まったバッファ（`!TRACK_UNSAFE && lc.warm`）ですべての lookup を `apply_by_rules` へ流している。
そのため `PairPos`、`Mark*`、`SinglePos`、`Cursive`、`SingleSubst`、`MultipleSubst`、`AlternateSubst` のような非文脈 lookup でも `Rules` 検索と `apply_units` を通り、`UnitKind::Whole` 経路で `ApplyContext::parsed`（約 200 バイト）を `core::mem::take` と書き戻しで 2 回コピーして `apply_lazy_subtables` へ再入している。
Wave 1 プロファイルでは `_platform_memmove` が 141 標本、`apply_lazy_subtables` 再入が 324 標本、`apply_by_rules` が 130 標本を占めた。

第三に、`apply_pair_x_advance_dev` は `use_x`（`x_ppem != 0 || instance.location().hb_nonzero()`）を調べる前に `Device::new` を呼んでいる。
`use_x` が偽のとき、構築した `Device` は使われずに捨てられる。

第四に、`collect_present` は `words == 1` のとき `lc.column.resize(len, 0)` で全要素をゼロ埋めした上で、`zip().enumerate().skip(from)` のループで各文字ごとに `GlyphLookups::word` と `GlyphLookups::knows` を二重に引いている（62 標本）。

## 実装すること

### `PairCache` での Device 表付きペアの許可

`crates/sofel-shape/src/layout/gpos.rs` の `is_simple_pair` で、第 1 値に許可するビットへ `ValueFormat::X_PLACEMENT_DEVICE` と `ValueFormat::X_ADVANCE_DEVICE` を加える。
第 2 値形式 `format2` が `0` でなければならない条件は変えない。

水平シェーピングでは、`apply_pair_x_advance_dev` は `x_advance` だけを更新し、`apply_value` はこれら 4 ビットに対して `x_offset` と `x_advance` だけを更新するため、`PairResult`（`delta` と `shift`）で表現できる。
この変更により、[ADR 0408](0408-shaping-lookup-tables-and-persistent-nominal-glyph-cache.md) の「実装すること > lookup と規則の控え」にある `PairCache` の「Device 表のある組は入れない。」を置き換える。
コミット済みの [ADR 0408](0408-shaping-lookup-tables-and-persistent-nominal-glyph-cache.md) の本文は変更せず、採択時に同 ADR の `Status` 行だけを `superseded-pending` に改める。

### 非文脈 lookup での `apply_by_rules` 迂回と `parsed_cache` 借用分離

`LazyLookupEntry`（`crates/sofel-shape/src/buffer.rs`）に `use_rules: bool` を追加し、サブテーブルの型に文脈または合字（GSUB は `LIGATURE`、`CONTEXT`、`CHAIN_CONTEXT`、`REVERSE_CHAIN_SINGLE`、GPOS は `CONTEXT`、`CHAIN_CONTEXT`）が一つ以上含まれるときだけ `true` にする。

`apply_lazy_lookup_at` は、`use_rules` が偽のとき `apply_by_rules` を迂回して直接 `apply_lazy_subtables` を呼ぶ。
あわせて `ApplyContext::parsed` を削除し、`apply_forward`、`apply_backward`、`apply_pairs`、および `apply_marks` がローカルに持つ `parsed_cache: LazyParsedSub<'a>` の可変参照を `apply_lazy_lookup_at`、`apply_by_rules`、`apply_units`、`apply_lazy_subtables` へそのまま渡す。
これにより `core::mem::take(&mut c.parsed)` と書き戻しによる `memmove` をなくす。

### `apply_pair_x_advance_dev` の遅延 `Device::new`

`apply_pair_x_advance_dev` で `use_x` を先に判定し、`use_x && dev_off != 0` のときだけ `Device::new` を呼ぶ。

### `words == 1` の `collect_present` 最適化

`GlyphLookups`（`crates/sofel-shape/src/layout/glyph_lookups.rs`）に `words == 1` 専用の 1 パス収集メソッド `collect_word0` を追加する。
`dir`、`bits`、`known` のスライスを直接参照し、`dir[page] == 0` で未知を即判定し、`bits != u64::MAX` なら `knows` の参照を省く。

`collect_present` の `words == 1` 経路では `lc.column` を `core::mem::take` で取り出して `clear()` と `reserve(len)` のみを行い、`resize(len, 0)` によるゼロ初期化と `skip(from)` の重複走査をなくす。
未知グリフに当たったときだけ `fill_glyph_lookups` を呼び、その位置のビットを積んで残りのスライスを続ける。

### 文書

`docs/specifications/shaping.md` の `PairCache` の記述から「Device 表を持たない」の除外条件を外し、Device および `VariationIndex` を持つペアも `(font_serial, scale, ppem, coords)` 無効化の下で保持する旨に更新する。あわせて `Rules` の対象を文脈と合字の lookup に限る旨を追記する。

## 実装しないこと

- `PairCache::bind` の無効化キー（`font_serial`、`scale`、`ppem`、`coords`）の形を変えない。
- 第 2 値形式 `format2 != 0` のペアや縦書きまたは垂直調整を含むペアを `PairCache` に入れない。
- `words > 1` の `collect_present` や `load_column` のアルゴリズムを変えない。
- 文脈 lookup における `Rules` の構築規則と上限を変えない。

## 型とデータ構造

`crates/sofel-shape/src/buffer.rs` の `LazyLookupEntry` に `pub(crate) use_rules: bool` を追加する。
`crates/sofel-shape/src/layout/apply.rs` の `ApplyContext` から `parsed: (usize, LazyParsedSub<'a>)` を削除する。

## 不変条件

- I1: 第 1 値形式が `X_PLACEMENT`、`X_ADVANCE`、`X_PLACEMENT_DEVICE`、`X_ADVANCE_DEVICE` の部分集合で第 2 値形式が `0` である `PairPos` を `PairCache` で再利用したとき、任意の `scale`、`ppem`、`coords` における `shape` のグリフ、位置、`GlyphFlags` は `PairCache` を使わない新しいバッファの結果と一致する。
- I2: 使い回したバッファで `Font` の通し番号、`scale`、`ppem`、または `coords` を切り替えてシェーピングしたとき、`PairCache` は前の設定や前のフォントの `Device` または `VariationIndex` 値を返さず、新しいバッファの結果と一致する。
- I3: 非文脈 lookup が `apply_by_rules` を迂回し、かつ `apply_units` が外側の `parsed_cache` 参照を使った場合でも、`shape` の結果と `GlyphFlags`（`PRODUCE_UNSAFE_TO_CONCAT` 有無を含む）は変更前と一致する。
- I4: `apply_pair_x_advance_dev` は `x_ppem == 0` かつ既定の可変座標のとき `Device` を評価せず、`adv == 0` ならば `unsafe_to_break` を立てない。
- I5: `words == 1` の `collect_present` が構築する `lc.column` と `lc.present` は、既知グリフのみ、未知グリフ混在、およびディレクトリ範囲外（グリフ番号 `65536` 以上）を含め、変更前の実装とビット単位で一致する（`MAX_WORDS` 到達は `words >= 5` の別条件）。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `valueFormat1 = 0x0044` または `0x0055`、`valueFormat2 = 0` の `PairPos`（format 1 と 2）を同一バッファで複数回組む | 1 回目と 2 回目以降で `x_advance`、`x_offset`、`GlyphFlags` が新しいバッファと一致する | I1 |
| 同一バッファと同一フォントで `ppem`（`0` と複数の非ゼロ）、`scale`、`coords`（既定と非既定）を切り替える | 切り替えごとに新しいバッファの結果と一致する | I2 |
| 同じメモリ領域を `Device` 表または `ItemVariationStore` が異なる別のフォントで上書きし、同一バッファで組む | 新しいフォントの値で組まれ、古い値が残らない | I2 |
| `x_ppem == 0` かつ既定座標で `dev_off != 0`、`adv == 0` の `PairPos` を組む | `Device` を評価せず、`x_advance` 加算も `UNSAFE_TO_BREAK` も起きない | I4 |
| 非文脈 lookup と文脈 lookup（`Ligature`、`Context`、`ChainContext`、`ReverseChainSingle`）が混在する温かいバッファ | 出力と `GlyphFlags` が新しいバッファと一致する | I3 |
| `words == 1` で空列、既知グリフ、未知グリフ、`gid >= 65536` を含む列 | `lc.column` と `lc.present` が変更前と一致する | I5 |

## 受けいれ条件

- A1: 「テスト設計」の試験と、`sofel-shape` の既存試験がすべて通る。
- A2: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-shape --all-targets -- -D warnings`、`cargo +1.99 check -p sofel-shape --target wasm32-unknown-unknown`、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、`sh scripts/ci/count-test-skips.sh`（出力 `0`）、および `adr-guard` の検査がすべて通る。
- A3: `SourceSerifVariable-Roman`（`react-dom.txt`、`wght=500` を含む）、`extra/source-serif`、`extra/hebrew`、`extra/arabic` の HB 比を計測し、改善を記録する。

## テスト設計

- I1、I2、I4: `crates/sofel-shape/tests/adr0420_device_pair_cache.rs` を新設し、`adr0420_i1_...`、`adr0420_i2_...`、`adr0420_i4_...` のテストを置く。合成フォントで format 1（`0x0044` と `0x0055`）と format 2（`0x0044`、`0x0055` の判定は `gpos.rs` 単体試験）の `PairPos`、`Device` 表、`VariationIndex` と `GDEF` `ItemVariationStore` を構築し、同一バッファでの `ppem`、`scale`、`coords` 切替と `font_serial` 切替、および `x_ppem == 0` 既定座標時の `UNSAFE_TO_BREAK` 非設定を検証する。
- I3: 既存の `harfbuzz_shaping_tests`、`shape_hash`、`adr0408_i1_i2_cold_and_warm_run_boundaries_match_fresh_buffer`（`Context` と `ChainContext` を含む）に加え、`adr0420_device_pair_cache.rs` で非文脈と文脈混在（`Ligature` と `ReverseChainSingle` を含む）lookup の温かいバッファ再シェーピング（`PRODUCE_UNSAFE_TO_CONCAT` 有無）を検証する。
- I5: `crates/sofel-shape/src/layout/glyph_lookups.rs` の単体テスト `adr0420_i5_collect_word0_matches_word_lookup` で、既知、未知、`65536` 以上のディレクトリ範囲外の結果を検証する。

## トレードオフ

- `LazyLookupEntry` に `use_rules: bool` が増えるが、すでに `accel_built: bool` と `reverse: bool` の並びでパディング領域に収まるため構造体サイズは増えない。
- `ApplyContext` から `parsed` を除くことで、逆に同構造体のサイズは縮小する。
- `PairCache` が Device 表付きのペアを保持するため、`PairPos` 結果の再利用率が上がる一方、`scale`、`ppem`、`coords` を 1 文字ごとに変えるような呼び出しではキャッシュが毎回空になる。この挙動は従来の `PairCache::bind` と同じであり、追加コストはない。

## 参考文献

- [ADR 0408](0408-shaping-lookup-tables-and-persistent-nominal-glyph-cache.md)
- [ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)
