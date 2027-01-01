# ADR 0483: 前方深達 `ChainRuleTrie` 分岐、単一/複数置換直適用、`present` 再利用、および温境界軽量化

Status: accepted-pending

## 文脈

[ADR 0482](0482-rule-classes-forward-cache-and-warm-boundary-elision.md) の適用後において、`sofel-bench --filter "shaping"`（`SOFEL_PAIRED_MS=250`）全 43 項目の対 HarfBuzz 幾何平均は基準再計測（`base0482.tsv`）で `cyc/HB = 0.3462`、`ins/HB = 0.3505` に到達した一方、`Gulzar` の `-19.7%` 改善余地、`NotoNastaliqUrdu` と `NotoSansDevanagari` のネスト置換固定費、および `extra/*` 9 フォントの温状態境界固定費が残っていた。
そこで、4 つの候補群 K1〜K4 を 1 つずつ単独および累積でペア測定（`SOFEL_PAIRED_MS=250`）して選別し、改善した施策だけを採用する。

## 決定

ペア測定の結果、`bt == 0` かつ先頭入力を除く前方深さ `inp + la > 2` 限定の `ChainRuleTrie` 分岐（**K1v3**）、`apply_lookup_from_slice` の `seq_index < count` 拡張と `Single`/`Multiple`（`lprops == 0`）直接適用（**K2**）、`lc.present` 保持および `LazyParsedCache` 短文字列非初期化（**K3**）、ならびに `zero_mark_widths_by_gdef` 単一走査化と `ByGdefEarly` 非調整マークの `hmtx` 省略と `shape_core` 境界軽量化（**K4**）の 4 群すべてを採用する。
一方、K1 の初期実装（`K1_init`：`TRIE_ONLY` 制限なしで `apply_compiled_chain_rules_lazy` へ流した版）と中間版（`K1v2`：`apply_packed_chain_units` 内部で分岐した版）は、それぞれ `Gulzar` の退行や `NotoNastaliqUrdu` の微増を招いたため撤回する。
なお、すべての変更は `#![no_std]`（`extern crate alloc`）、`#![forbid(unsafe_code)]`、および [ADR 0003](0003-crate-layers.md)（`Font` / `ShapePlan` に内部可変性なし）を厳守する。

### 採用した施策

**K1（`K1v3`：`bt == 0` かつ先頭入力を除く前方深さ `inp + la > 2` 限定の `ChainRuleTrie` 分岐）** では、[List](../../crates/sofel-shape/src/layout/rules.rs#L84) に `trie_fore_candidate: bool` を追加し、単一サブテーブルかつ単一セットの `ChainedSequenceContext::Classes`（幅 2、非切り詰め）で `len > 64`、`(side_mask & (SIDE_PREV0 | SIDE_PREV1)) == 0`（全規則 `bt == 0`）、かつ少なくとも 1 規則が `inp + la > 2`（`inp = rule.input.len()`）のときに限り真とする。
分岐判定は [apply_packed_chain_units](../../crates/sofel-shape/src/layout/apply.rs#L3309) の内側ではなく、[apply_by_rules](../../crates/sofel-shape/src/layout/apply.rs#L2454) 内の `apply_packed_chain_units` 呼び出し直前（[L2620-L2629](../../crates/sofel-shape/src/layout/apply.rs#L2620-L2629)）に置き、`apply_packed_chain_units` 側のレジスタ圧を [ADR 0482](0482-rule-classes-forward-cache-and-warm-boundary-elision.md) と同一に保つ。
さらに [apply_by_rules](../../crates/sofel-shape/src/layout/apply.rs#L2622) が `(scratch_flags & HAS_DEFAULT_IGNORABLES) == 0` を事前確認したうえで [try_packed_chain_trie](../../crates/sofel-shape/src/layout/apply.rs#L3226) を呼び出し、[try_chain_lazy_set](../../crates/sofel-shape/src/layout/apply.rs#L10251)（`TRIE_ONLY = true`）がトライ木へ入れない場合（ZWNJ 混在、`root_node` なし、`fast_path_glyphs == None`）は `apply_compiled_chain_rules_lazy` の無マスク線形走査へ流さず `None` を返してマスク付き `PackedChainCache` へ戻す。
この構成により、`NotoNastaliqUrdu-Regular`（全大セットが `bt >= 1`）を悪化させずに `Gulzar-Regular | shaping fa-words.txt` を `ins_d = 0.7734`（`-22.66%`）、`fa-thelittleprince.txt` を `ins_d = 0.9607`（`-3.93%`）へ改善した。

**K2（`seq_index < count` 拡張と `Single`/`Multiple` `c.recurse` バイパス直適用）** では、[apply_lookup_from_slice](../../crates/sofel-shape/src/layout/apply.rs#L8648) の `record_count == 1 && count > 0` 高速経路を `seq_index == 0` 限定から `seq_index < count && seq_index < positions.len()` へ拡張し、`pos != bl` のときだけ `move_to(pos)` を呼び出して終了位置下限を `pos` へ合わせる（`move_to(pos)` 失敗時は即座に `return` する）。
あわせて [LazyLookupEntry](../../crates/sofel-shape/src/buffer.rs#L1272) にパディング内で `simple_type: u8`（`1`: 全サブテーブルが `GSUB Single`、`2`: 全サブテーブルが `GSUB Multiple`、`0`: その他）を持たせる。
[recurse](../../crates/sofel-shape/src/layout/apply.rs#L1122) 入口で `nesting_level_left == 0` 検査と `max_ops` 減算を行った直後に、`self.table == GSUB && lookup(li).is_none()` かつ `entry.accel_built && entry.props == 0 && entry.simple_type != 0` のとき [try_recurse_gsub_simple](../../crates/sofel-shape/src/layout/apply.rs#L1146) を呼び出す。
`entry.digest.may_have(cur_cp)` かつ `candidates` 取得成功時は `lookup_props` や `subtable_index` の退避復元および多段ディスパッチを省いて `replace_glyph` または [apply_sequence](../../crates/sofel-shape/src/layout/gsub.rs#L229) を直接適用する（単一候補以外の複数候補、有効型不一致、またはパース失敗時は `None` を返して通常経路へ戻す）。
`Single` と `Multiple` は `lookup_props` と `nesting_level_left` を参照せず、`replace_glyph` / `apply_sequence` が `have_separate_output` と `glyph_props` 継承をそのまま保つため、`K1+K2` 段階の中間計測では `NotoNastaliqUrdu` で `-2.79%` から `-2.92%`、`Amiri` で `-1.81%`、`NotoSansDevanagari` で `-0.85%` の命令数削減を得た。

**K3（`lc.present` 再利用と `LazyParsedCache` 短文字列非初期化）** では、[apply_map](../../crates/sofel-shape/src/layout/apply.rs#L14051) 末尾の無条件 `lc.present.clear()` と [apply_short_warm_gsub](../../crates/sofel-shape/src/layout/apply.rs#L12472) のクリアを削除し、`ApplyContext` に `track_present: bool`（[apply_present_inner](../../crates/sofel-shape/src/layout/apply.rs#L12294) のみ `true`）を導入して経路外の `set_glyph_class` による不要な `lc.present` 更新を防ぐ。
[collect_present](../../crates/sofel-shape/src/layout/apply.rs#L4873) では `lc.present.len() != words` のときだけ `resize(words, 0)` し、`words > 1` 時は `fill(0)` で残存ビットを消去する（`words == 1` 時は末尾の代入で上書きされる）。
さらに [apply_present](../../crates/sofel-shape/src/layout/apply.rs#L12202) は `buffer.len < 16` のとき `parsed_cache = None` で `apply_present_inner` を呼び、`buffer.len >= 16` のときだけ `#[inline(never)]` の [apply_present_with_parsed_cache](../../crates/sofel-shape/src/layout/apply.rs#L12270) 上で `LazyParsedCache::default()` を確保して短文字列のスタック初期化を除去した。

**K4（マーク幅ゼロ化、`ByGdefEarly` `hmtx` 省略、および `shape_core` 境界軽量化）** では、[zero_mark_widths_by_gdef](../../crates/sofel-shape/src/shape.rs#L1625) の事前 `fold` 走査を廃止して 1 回の `zip` ループへ統合する。
`position` においては `horizontal && !has_h_origin && plan.zero_marks && zwm == ZeroWidthMarks::ByGdefEarly && !adjust && HAS_MARKS && !HAS_SPACE_FALLBACK` のとき [h_advances_zeroed_skip_marks](../../crates/sofel-shape/src/font.rs#L743) を呼び、マークグリフの `hmtx` / 変動送り幅取得と事後の `zero_mark_widths_by_gdef` を省く。
さらに [shape_core](../../crates/sofel-shape/src/shape.rs#L238-L252) の `recycled_advance_cache` に対する `is_some()` ガード化、[ShapeFont::new](../../crates/sofel-shape/src/font.rs#L609) / `take_advance_cache`、[enter](../../crates/sofel-shape/src/buffer.rs#L3869)（`len <= 16` 定数高速経路での `MAX_LEN_MIN` / `65536` 設定）および [leave](../../crates/sofel-shape/src/buffer.rs#L3905)（`MAX_LEN_DEFAULT` / `MAX_OPS_DEFAULT` / `serial = 0` の不変条件復元）、ならびに [sync_cmap](../../crates/sofel-shape/src/buffer.rs#L1643) / [sync_gdef_for_shape](../../crates/sofel-shape/src/buffer.rs#L1716) の冷経路分離により、`extra/*` 全 9 項目（WARM）で命令数とサイクル数を一貫して削減した。

### 試行および撤回した中間版

**`K1_init`（`TRIE_ONLY` 制限および `!has_di` 事前検査なし）** は、`fa-thelittleprince.txt` の ZWNJ 混在時（`has_di == true`）と `IGNORE_MARKS` マークスキップ時（`fast_path_glyphs == None`）に `try_chain_lazy_set` が無マスクの `apply_compiled_chain_rules_lazy` へ落ちて全規則を線形走査し、`Gulzar fa-thelittleprince.txt` を `ins_d = 2.9020`、`fa-words.txt` を `1.0825` へ大幅悪化させたため撤回した。

**`K1v2`（`TRIE_ONLY` + `!has_di` 付きで `apply_packed_chain_units` 内部から分岐）** は、`Gulzar fa-words.txt` を `ins_d = 0.7784` へ改善した一方、`apply_packed_chain_units` 内の関数呼び出し追加によるレジスタ退避増で `NotoNastaliqUrdu fa-words.txt` を `ins_d = 1.0081`（`cyc_d = 1.1454`）へ悪化させたため、`apply_by_rules` 側へ分岐を移した `K1v3` へ置き換えた。

### 全試行のペア測定サマリ（対 `base0482.tsv`）

| 試行 | 採否 | 計測時ロードアベレージ | `ALL cyc_d` | `ALL ins_d` | `WARM cyc_d` | `WARM ins_d` | `COLD cyc_d` | `COLD ins_d` | 主な個別変動（`ins_d` / `cyc_d`） |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `K1_init` | 撤回 | `75.43 -> 61.17` | `1.0392` | `1.0276` | `1.0745` | `1.0540` | `1.0034` | `1.0007` | `Gulzar prince` `2.9020` / `2.9815`、`Gulzar words` `1.0825` / `1.2509` |
| `K1v2` (`apply_packed` 内分岐) | 撤回 | `45.53 -> 39.82` | `1.0062` | `0.9937` | `1.0058` | `0.9880` | `1.0066` | `0.9997` | `Gulzar words` `0.7784` / `0.9925`、`Urdu words` `1.0081` / `1.1454` |
| `K1v3` (`apply_by_rules` 分岐) | 採用 | `51.41 -> 37.16` | `1.0000` | `0.9934` | `0.9956` | `0.9864` | `1.0047` | `1.0007` | `Gulzar words` `0.7744` / `1.0014`、`Gulzar prince` `0.9592` / `1.0265` |
| `K1+K2` | 採用 | `53.51 -> 61.47` | `1.0107` | `0.9909` | `1.0123` | `0.9828` | `1.0090` | `0.9994` | `Urdu prince` `0.9708` / `1.0069`、`Urdu words` `0.9721` / `0.9777` |
| `K1+K2+K3` | 採用 | `87.66 -> 76.17` | `0.9944` | `0.9895` | `0.9878` | `0.9804` | `1.0014` | `0.9991` | `extra/source-han` `0.9887` / `0.9871`、`extra/khmer` `0.9959` / `0.9873` |
| `K1+K2+K3+K4` (初回) | 採用 | `148.94 -> 153.63` | `0.9951` | `0.9889` | `0.9906` | `0.9788` | `0.9998` | `0.9996` | `extra/hebrew` `0.9900` / `0.9672`、`extra/myanmar` `0.9947` / `0.9927` |
| `Final` (最終清測) | 採用 | `166.35 -> 124.13` | `0.9902` | `0.9886` | `0.9847` | `0.9785` | `0.9961` | `0.9993` | `Gulzar words` `0.7734` / `0.9368`、`Urdu prince` `0.9668` / `0.9736` |

## 不変条件

- I1: `list.trie_fore_candidate` による [try_packed_chain_trie](../../crates/sofel-shape/src/layout/apply.rs#L3226) 分岐（`masks_and.count_ones() >= 2`、`(scratch_flags & HAS_DEFAULT_IGNORABLES) == 0`、`TRIE_ONLY = true`）は、70 規則以上の `bt == 0` かつ先頭入力を除く前方深さ `inp + la >= 3` の `ChainedSequenceContext::Classes` セット、`bt >= 1` 除外、ZWNJ（`has_di`）と `IGNORE_MARKS` による `PackedChainCache` フォールバック、および複数サブテーブル混在を含め、冷状態および温状態再利用バッファで `ShapePlan::with_eager_lookups()` と出力（グリフ ID、クラスター、フラグ、位置）が一致しなければならない。
- I2: [apply_lookup_from_slice](../../crates/sofel-shape/src/layout/apply.rs#L8648) の `record_count == 1 && seq_index < count` 拡張および `LazyLookupEntry::simple_type`（`1`/`2`、`props == 0`）の [try_recurse_gsub_simple](../../crates/sofel-shape/src/layout/apply.rs#L1146) 直接適用は、`seq_index == 0` と `seq_index > 0`、`seq_index >= count` 境界、`Single` 置換、`Multiple` 0/1/多グリフ展開（`have_separate_output` 両状態）、親 `IGNORE_MARKS` 継承、および `max_ops`/`nesting_level_left` 制限を含め、冷状態および温状態再利用バッファで `ShapePlan::with_eager_lookups()` と出力が一致しなければならない。
- I3: [apply_map](../../crates/sofel-shape/src/layout/apply.rs#L14051) の `lc.present` 保持と [collect_present](../../crates/sofel-shape/src/layout/apply.rs#L4873) の `words` 変化時 `resize`/`fill(0)`、[apply_present_inner](../../crates/sofel-shape/src/layout/apply.rs#L12294) の `len < 16` 非キャッシュ経路と `len >= 16` `LazyParsedCache` 経路、[h_advances_zeroed_skip_marks](../../crates/sofel-shape/src/font.rs#L743)（`ByGdefEarly` `!adjust` 時および `HAS_SPACE_FALLBACK` 非スキップ境界）、および [enter](../../crates/sofel-shape/src/buffer.rs#L3869)/[leave](../../crates/sofel-shape/src/buffer.rs#L3905)/[sync_cmap](../../crates/sofel-shape/src/buffer.rs#L1643)/[sync_gdef_for_shape](../../crates/sofel-shape/src/buffer.rs#L1716)（フォント切替と `MAX_LEN_DEFAULT`/`MAX_OPS_DEFAULT`/`serial == 0` 復元）は、冷状態および温状態再利用バッファで `ShapePlan::with_eager_lookups()` と出力およびバッファ上限初期値が一致しなければならない。
- I4: `trie_fore_candidate`（K1）、`seq_index > 0` 直接置換と展開（K2）、`len < 16` と `len >= 16` の `apply_present` 反復（K3）、および `ByGdefEarly` `!adjust` マークゼロ化（K4）を温状態再利用バッファで連続シェイピングする際、`GlobalAlloc` 上のヒープ確保は 0 回でなければならない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `bt == 0`、`inp + la >= 3`、80 規則の `Classes`（ZWNJ と `IGNORE_MARKS` 含む） | `with_eager_lookups()` と同一出力（`TRIE_ONLY` とフォールバック整合） | I1 |
| `rec == 1` で `seq_index == 0, 1, 2` および `seq_index >= count`、`Single`/`Multiple`（0/1/2 グリフ） | `with_eager_lookups()` と同一出力、`have_separate_output` と親 `lprops` 維持 | I2 |
| `Mymr` `ByGdefEarly`（マーク `hmtx = 777`、`space` あり/なし）と `Latn`（`words = 2`）切替 | マーク幅 `0`、スペース保持、`len < 16` / `>= 16` と `MAX_LEN_DEFAULT`/`MAX_OPS_DEFAULT` 一致 | I3 |
| 温状態再利用バッファでの短/長文字列連続シェイピング（`Latn` K1〜K3 と `Mymr` K4） | `CountingAlloc` の新規ヒープ確保が 0 回 | I4 |

## 結果

なお、中間試行（`K1_init`、`K1v2`、`K1v3`、`K1+K2`、`K1+K2+K3`、`K1+K2+K3+K4` 初回）の数値は最終 TSV（`adr0483-shape.tsv`）には含まれない中間測定記録である。

最終採用版（`adr0483-shape.tsv`）と同一環境再計測の基準版（`base0482.tsv`、`load averages 132.11 -> 120.21`）における `sofel-bench --paired`（`SOFEL_PAIRED_MS=250`）の幾何平均は、ALL 43 項目が `cyc_d = 0.9902`（`cyc/HB 0.3462 -> 0.3422`）および `ins_d = 0.9886`（`ins/HB 0.3505 -> 0.3466`）、WARM 22 項目が `cyc_d = 0.9847`（`cyc/HB 0.4547 -> 0.4454`）および `ins_d = 0.9785`（`ins/HB 0.4671 -> 0.4571`）、COLD 21 項目が `cyc_d = 0.9961`（`cyc/HB 0.2602 -> 0.2597`）および `ins_d = 0.9993`（`ins/HB 0.2594 -> 0.2593`）である。
対 HB `<= 0.50` から `> 0.50` への反転項目は 0 件であり（`cyc/HB > 0.50` は `16 -> 16`）、逆に `Mplus1p-Regular | shaping ja-runs.txt TTB` の `ins/HB` が `0.5033 -> 0.4980` へ改善して `ins/HB > 0.50` 件数は `18 -> 17` へ減少した。

| フォント | 項目 | 0482 cyc | 0483 cyc | `cyc_d` | 0482 ins | 0483 ins | `ins_d` | 0482 cyc/HB | 0483 cyc/HB | 0482 ins/HB | 0483 ins/HB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Roboto-Regular | shaping en-thelittleprince.txt | 6665640 | 6638396 | 0.9959 | 24151292 | 24109238 | 0.9983 | 0.4021 | 0.3952 | 0.3661 | 0.3655 |
| Roboto-Regular | first shaping en-thelittleprince.txt | 59954 | 61421 | 1.0245 | 324400 | 323414 | 0.9970 | 0.3849 | 0.3874 | 0.3447 | 0.3432 |
| Roboto-Regular | shaping en-words.txt | 10008820 | 10018626 | 1.0010 | 47141233 | 46616374 | 0.9889 | 0.4424 | 0.4400 | 0.4668 | 0.4616 |
| Roboto-Regular | first shaping en-words.txt | 20310 | 20410 | 1.0049 | 108379 | 107865 | 0.9953 | 0.1438 | 0.1423 | 0.1243 | 0.1237 |
| SourceSerifVariable-Roman | shaping react-dom.txt | 93953935 | 99201102 | 1.0558 | 340440695 | 341835207 | 1.0041 | 0.4262 | 0.4383 | 0.3615 | 0.3627 |
| SourceSerifVariable-Roman | first shaping react-dom.txt | 13777 | 13709 | 0.9951 | 70155 | 70371 | 1.0031 | 0.3216 | 0.3185 | 0.2891 | 0.2887 |
| NotoSansDevanagari-Regular | shaping hi-words.txt | 39826249 | 38889071 | 0.9765 | 145833936 | 144269535 | 0.9893 | 0.6141 | 0.6174 | 0.7156 | 0.7086 |
| NotoSansDevanagari-Regular | first shaping hi-words.txt | 33428 | 33539 | 1.0033 | 185339 | 185280 | 0.9997 | 0.2537 | 0.2531 | 0.2980 | 0.2974 |
| Amiri-Regular | shaping fa-thelittleprince.txt | 57733267 | 58975346 | 1.0215 | 206696909 | 203423517 | 0.9842 | 0.4410 | 0.4251 | 0.5327 | 0.5233 |
| Amiri-Regular | first shaping fa-thelittleprince.txt | 75624 | 75789 | 1.0022 | 407654 | 407337 | 0.9992 | 0.6479 | 0.6512 | 0.6203 | 0.6198 |
| NotoNastaliqUrdu-Regular | shaping fa-thelittleprince.txt | 133573863 | 130053260 | 0.9736 | 469462529 | 453883386 | 0.9668 | 0.6456 | 0.6305 | 0.7788 | 0.7527 |
| NotoNastaliqUrdu-Regular | first shaping fa-thelittleprince.txt | 163898 | 162092 | 0.9890 | 825543 | 825576 | 1.0000 | 0.0292 | 0.0294 | 0.0409 | 0.0409 |
| NotoNastaliqUrdu-Regular | shaping fa-words.txt | 151127971 | 153826746 | 1.0179 | 477752023 | 463688854 | 0.9706 | 0.6478 | 0.6562 | 0.7127 | 0.6914 |
| NotoNastaliqUrdu-Regular | first shaping fa-words.txt | 100519 | 100247 | 0.9973 | 527388 | 527040 | 0.9993 | 0.0181 | 0.0182 | 0.0263 | 0.0262 |
| Gulzar-Regular | shaping fa-thelittleprince.txt | 449335975 | 458624146 | 1.0207 | 1801747336 | 1730952676 | 0.9607 | 0.1676 | 0.1717 | 0.1371 | 0.1317 |
| Gulzar-Regular | first shaping fa-thelittleprince.txt | 2048491 | 2064776 | 1.0079 | 9334567 | 9352842 | 1.0020 | 0.4458 | 0.4472 | 0.3718 | 0.3725 |
| Gulzar-Regular | shaping fa-words.txt | 321196033 | 300900161 | 0.9368 | 1019368048 | 788381273 | 0.7734 | 0.1659 | 0.1523 | 0.1125 | 0.0870 |
| Gulzar-Regular | first shaping fa-words.txt | 765622 | 762303 | 0.9957 | 4112158 | 4111508 | 0.9998 | 0.1891 | 0.1892 | 0.1868 | 0.1868 |
| NotoSansDuployan-Regular | shaping duployan.txt | 1351904498 | 1299739314 | 0.9614 | 6721612844 | 6654385917 | 0.9900 | 0.2340 | 0.2331 | 0.2554 | 0.2530 |
| NotoSansDuployan-Regular | first shaping duployan.txt | 9569413 | 9371100 | 0.9793 | 43179036 | 43071492 | 0.9975 | 0.4824 | 0.4746 | 0.4518 | 0.4506 |
| Mplus1p-Regular | shaping ja-runs.txt | 21198377 | 19865561 | 0.9371 | 102621763 | 101648846 | 0.9905 | 0.4728 | 0.4391 | 0.5699 | 0.5651 |
| Mplus1p-Regular | first shaping ja-runs.txt | 11732 | 11575 | 0.9866 | 64272 | 64123 | 0.9977 | 0.2803 | 0.2814 | 0.2453 | 0.2447 |
| Mplus1p-Regular | shaping ja-runs.txt TTB | 26618618 | 24061639 | 0.9039 | 116468846 | 114995621 | 0.9874 | 0.3881 | 0.3591 | 0.5033 | 0.4980 |
| Mplus1p-Regular | first shaping ja-runs.txt TTB | 11065 | 10915 | 0.9864 | 60978 | 60980 | 1.0000 | 0.4721 | 0.4737 | 0.4414 | 0.4441 |
| extra/arabic | shaping role-default-und | 2585 | 2523 | 0.9760 | 15426 | 15325 | 0.9935 | 0.8526 | 0.8283 | 0.9217 | 0.9156 |
| extra/arabic | first shaping role-default-und | 32665 | 31559 | 0.9661 | 180112 | 179693 | 0.9977 | 0.6139 | 0.6011 | 0.6479 | 0.6456 |
| extra/devanagari | shaping role-default-und | 3065 | 2975 | 0.9706 | 16181 | 16164 | 0.9989 | 0.8980 | 0.8768 | 0.8356 | 0.8348 |
| extra/devanagari | first shaping role-default-und | 75893 | 75488 | 0.9947 | 424493 | 424533 | 1.0001 | 0.0296 | 0.0295 | 0.0288 | 0.0288 |
| extra/khmer | shaping role-default-und | 1465 | 1453 | 0.9918 | 8034 | 7987 | 0.9941 | 0.7638 | 0.7383 | 0.7474 | 0.7430 |
| extra/khmer | first shaping role-default-und | 27852 | 27597 | 0.9908 | 164646 | 164292 | 0.9978 | 0.4545 | 0.4541 | 0.4901 | 0.4903 |
| extra/myanmar | shaping role-default-und | 2334 | 2306 | 0.9880 | 13587 | 13515 | 0.9947 | 0.7036 | 0.6960 | 0.7504 | 0.7464 |
| extra/myanmar | first shaping role-default-und | 59295 | 58551 | 0.9875 | 328525 | 328357 | 0.9995 | 0.4134 | 0.4105 | 0.4087 | 0.4087 |
| extra/balinese | shaping role-default-und | 2116 | 2096 | 0.9905 | 11788 | 11747 | 0.9965 | 0.1454 | 0.1412 | 0.1508 | 0.1502 |
| extra/balinese | first shaping role-default-und | 73695 | 73870 | 1.0024 | 396860 | 396688 | 0.9996 | 0.6097 | 0.6067 | 0.5962 | 0.5952 |
| extra/hebrew | shaping role-default-und | 1921 | 1846 | 0.9610 | 11269 | 11156 | 0.9900 | 0.7495 | 0.7078 | 0.7755 | 0.7677 |
| extra/hebrew | first shaping role-default-und | 15015 | 15002 | 0.9991 | 81578 | 81534 | 0.9995 | 0.5559 | 0.5526 | 0.5586 | 0.5602 |
| extra/source-serif | shaping role-default-und | 908 | 903 | 0.9945 | 5310 | 5287 | 0.9957 | 0.6547 | 0.6427 | 0.6681 | 0.6652 |
| extra/source-serif | first shaping role-default-und | 30117 | 30352 | 1.0078 | 153870 | 154019 | 1.0010 | 0.5064 | 0.5066 | 0.4523 | 0.4530 |
| extra/source-han | shaping role-default-und TTB | 307 | 304 | 0.9902 | 2127 | 2095 | 0.9850 | 0.4121 | 0.3963 | 0.4934 | 0.4859 |
| extra/source-han | first shaping role-default-und TTB | 40510 | 40567 | 1.0014 | 237117 | 237121 | 1.0000 | 0.5755 | 0.5744 | 0.5405 | 0.5409 |
| extra/amstelvar | shaping role-default-und | 588 | 587 | 0.9983 | 3451 | 3450 | 0.9997 | 0.6043 | 0.5972 | 0.6327 | 0.6324 |
| extra/amstelvar | first shaping role-default-und | 5710 | 5701 | 0.9984 | 30227 | 30229 | 1.0001 | 0.1871 | 0.1878 | 0.1941 | 0.1946 |
| SourceSerifVariable-Roman | shaping react-dom.txt wght=500 | 105424233 | 106581818 | 1.0110 | 372448780 | 373143619 | 1.0019 | 0.3938 | 0.4154 | 0.3430 | 0.3439 |

## テスト設計

- [adr0483_fast_paths.rs](../../crates/sofel-shape/tests/adr0483_fast_paths.rs#L136-L308) の `adr0483_i1_packed_chain_trie_fore_deep_and_fallbacks` は、80 規則（`bt == 0`、`inp + la >= 3`、ワード 0/1 跨ぎ）と `bt >= 1` 除外および複数サブテーブル混在、ZWNJ（`has_di`）と `IGNORE_MARKS` による `PackedChainCache` フォールバックを冷/温再利用バッファで `ShapePlan::with_eager_lookups()` と照合し、非空転も確認する（I1）。
- [adr0483_fast_paths.rs](../../crates/sofel-shape/tests/adr0483_fast_paths.rs#L311-L447) の `adr0483_i2_seq_index_gt0_and_simple_recurse_bypass` は、`seq_index == 0/1/2` および `seq_index >= count`、`Single`（2 サブテーブル）および `Multiple`（0/1/2 グリフ展開）直接適用を冷/温再利用バッファで `ShapePlan::with_eager_lookups()` と照合する（`have_separate_output == true` 下の置換・展開、`props != 0` 除外、`HAS_SPACE_FALLBACK` 非スキップ境界、およびバッファ内部フィールド復元は既存テスト群と `sofel-bench` 43 項目 HB 一致で担保する）。
- [adr0483_fast_paths.rs](../../crates/sofel-shape/tests/adr0483_fast_paths.rs#L450-L586) の `adr0483_i3_present_reuse_parsed_cache_skip_marks_and_buffer_bounds` は、`Mymr` `ByGdefEarly`（マーク `hmtx = 777` ゼロ化とスペース混在）と `Latn`（`words = 2`）間のバッファ再利用切替、`len < 16` と `len >= 16` の `apply_present` 混在、および公開定数 `MAX_LEN_DEFAULT`/`MAX_OPS_DEFAULT` を確認する（I3）。
- [adr0483_zero_alloc.rs](../../crates/sofel-shape/tests/adr0483_zero_alloc.rs#L68-L236) の `adr0483_i4_warm_reused_buffer_k1_k2_k3_k4_zero_alloc` は、`CountingAlloc`（`GlobalAlloc`）を用いて温状態再利用バッファ上の `Latn`（K1〜K3 混在）と `Mymr`（K4 `ByGdefEarly`）が 0 回のヒープ確保で完走することを検証する（I4）。

## 受けいれ条件

- A1: [adr0483_fast_paths.rs](../../crates/sofel-shape/tests/adr0483_fast_paths.rs) と [adr0483_zero_alloc.rs](../../crates/sofel-shape/tests/adr0483_zero_alloc.rs) の全 I1〜I4 テスト、`sofel-shape` の既存全単体・結合テスト、および `sofel-bench --once --filter "shaping" --testdata target/testdata` の 43/43 項目が HarfBuzz と一致すること。
- A2: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-shape --all-targets -- -D warnings`、`scripts/check-deps.sh`、`scripts/check-test-names.sh`、`scripts/ci/count-test-skips.sh`（`0`）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`（`2428` 関数維持）、および `adr-guard check-status`、`adr-guard check-numbers`、`adr-guard links` が終了コード `0` で通ること。

## 参考文献

- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0020: シェーピングの土台（`sofel-shape`、GDEF、GSUB、GPOS、バッファ、計画、既定のシェーパー）](0020-shaping-foundation.md)
- [ADR 0256: AOT シェーピング加速器、文脈 DFA、SoA バッファ、および遅延構築による HarfBuzz 比 0.50x 以下への高速化](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- [ADR 0475: `ChainRulePacked` 位置別クラスキャッシュ直評価と `apply_by_rules` 遅延隣接走査](0475-direct-chain-rule-packed-evaluator-and-lazy-side-scan.md)
- [ADR 0481: 拡張ルックアップの静的ディスパッチと局所レジスタ予算保持](0481-extension-static-dispatch-and-local-budget.md)
- [ADR 0482: `SequenceContext::Classes` 前方クラスキャッシュ直評価と温境界固定費の削減](0482-rule-classes-forward-cache-and-warm-boundary-elision.md)
