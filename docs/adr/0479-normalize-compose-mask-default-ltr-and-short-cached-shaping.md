# ADR 0479: 正規化遅延出力、合成ビット判定、既定 LTR 融合、および短縮整形拡張

Status: accepted-pending

## 文脈

[ADR 0478](0478-shaper-trigger-skip-and-position-dirty-flag-gating.md) を適用した基準ツリー（`69be1948`）を `SOFEL_PAIRED_MS=250` のペア計測で再採取した `sofel-bench` `shaping` 43 項目における対 HarfBuzz（以下 HB）幾何平均は、サイクル比が全項目 `0.3611`、温状態 22 項目 `0.4642`、冷状態 21 項目 `0.2776` であり、命令数比は全項目 `0.3690`、温状態 `0.4798`、冷状態 `0.2802` であった。
対 HB サイクル比が `0.50` を超える項目は 17 項目（温状態 10 項目、冷状態 7 項目）残っており、温状態のボトルネックは正規化、初期プロパティとマスク設定、および短縮整形経路の適用漏れに集中していた。

温状態の走査負荷を構造的に削るため、次の五つの候補群を単独および累積でペア計測し、命令数とサイクル数の双方で改善した変更だけを残した。
G1 は継続文字を含む列（`scratch::HAS_CONTINUATIONS != 0`）の正規化 `normalize_with` における出力複製、長さ 1 マーク列の並べ替え、および再合成 `compose` の省略である。
G2 は `shape_internal`、`substitute_pre_ascii_default`、`rotate_chars`、および `propagate_flags::<false>` における冗長走査とデッドストアの除去である。
G3 は `collect_present`（表内の存在ビット収集処理）において `words <= 5` のルックアップ列ビットマスクを `LazyLayoutCache::column`（以下 `lc.column`）へ保持する多ワード列保持である。
G4 は `substitute_pre_short_cached` が `setup_masks`、フォールバックマーク配置、および非短絡正規化モードを弾いていた穴の解消である。
G5 は `apply_by_rules` から `apply_packed_chain_units` への近接ヒント `PackedSideHint` 受け渡しと規則単位キャッシュ `PackedChainCache` の再利用である。

## 調査した事項

各候補群は `impl/adr0479` 上で順に適用し、同一バイナリ設計のもとで `SOFEL_PAIRED_MS=250` のペア計測により対基準値（`0478`）を評価した。

1. **G1（採用）: `normalize_with` の遅延出力、長さ 2 以上のマーク列限定、および合成ビット省略**
   [buffer.rs](../../crates/sofel-shape/src/buffer.rs#L185-L186) に合成可能第二成分の存在ビット `scratch::HAS_COMPOSABLE` とヘブライ表現形用 `scratch::HAS_HEBREW_COMPOSABLE` を追加し、[normalize.rs](../../crates/sofel-shape/src/normalize.rs#L95-L187) の `mark_compose_flag` でマーク走査時に設定するようにした。
   さらに [normalize.rs](../../crates/sofel-shape/src/normalize.rs#L734-L986) の `normalize_with` と `reorder_and_recompose` において、マーク含有ブランチ冒頭で `prepare_deferred_output()` を呼び、`out_soa` の確保と複製は分解またはマップ済み異体字セレクタ（VS）発生時の `make_room_for()` 内 `ensure_output()`（[buffer.rs](../../crates/sofel-shape/src/buffer.rs#L2801-L2827)）まで遅延させ、`reorder_marks` は連続マーク長 `2..=MAX_COMBINING_MARKS`（長さ 1 で `HAS_CGJ` が立っている場合のみ従来通り実行）へ絞り、Round 3 の `compose` は合成候補ビット成立時のみ実行した。
   ペア計測（ロードアベレージ `121.32 208.16 236.84 -> 68.24 133.38 196.56`）では、対 [ADR 0478](0478-shaper-trigger-skip-and-position-dirty-flag-gating.md) で `ALL cyc_d=0.9917`（`ins_d=0.9939`）、`WARM cyc_d=0.9879`（`ins_d=0.9893`）、`COLD cyc_d=0.9956`（`ins_d=0.9987`）となり、`extra/hebrew` の命令数が `12036 -> 11343`（`0.9424`）、`extra/arabic` が `15716 -> 15417`（`0.9810`）、`extra/myanmar` が `14112 -> 13735`（`0.9733`）、`hi-words` が `156413442 -> 151612383`（`0.9693`）へ減少したため採用した。

2. **G2（採用、G1 上へ累積）: `is_default_ltr` 融合、`rotate_chars` ガード、`propagate_flags::<false>` 省略**
   [shape.rs](../../crates/sofel-shape/src/shape.rs#L778-L1065) の `substitute_pre_ascii_default` から `cold.glyph_index` へのデッドストアを削り、ASCII 主経路で `default_gp = gprops::BASE_GLYPH` を直接設定して後続の `synthesize_glyph_classes` 二度走査を除去したうえで、`try_prepare_ascii_default_ltr` により `is_default_ltr && !has_frac && !has_range_user_features` かつ非 RTL 時に `set_unicode_props_all` と `substitute_pre_ascii_default::<true>` を一括融合した。
   あわせて [shape.rs](../../crates/sofel-shape/src/shape.rs#L615-L653) の `rotate_chars` で `rtlm_mask == 0` 時にマスク配列の読み書きを省き、[shape.rs](../../crates/sofel-shape/src/shape.rs#L1831-L1890) の `propagate_flags::<false>` で `!TRACK_UNSAFE && !shared` 時のループを省略した（ただし [shape.rs](../../crates/sofel-shape/src/shape.rs#L331-L373) の `into_glyph_buffer` 側で `!TRACK_UNSAFE` 時は `UNSAFE_TO_BREAK` のみ残し、呼び出し元の `shape_core_entry` [L216](../../crates/sofel-shape/src/shape.rs#L216)、`shape_fallback` [L1903](../../crates/sofel-shape/src/shape.rs#L1903)、`shape_fallback_with_subfont` [L1923](../../crates/sofel-shape/src/shape.rs#L1923)、および `fallback_with_font` [L1983](../../crates/sofel-shape/src/shape.rs#L1983) を更新する）。
   ペア計測（ロードアベレージ `22.47 78.59 157.21 -> 10.68 48.44 129.57`）では、対 [ADR 0478](0478-shaper-trigger-skip-and-position-dirty-flag-gating.md) で `ALL cyc_d=0.9935`（`ins_d=0.9921`）、`WARM cyc_d=0.9888`（`ins_d=0.9856`）、`COLD cyc_d=0.9984`（`ins_d=0.9989`）となり、`extra/amstelvar` の命令数が `3699 -> 3478`（`0.9403`）、`SourceSerifVariable-Roman shaping react-dom.txt` が `345341202 -> 342127063`（`0.9907`）へ改善したため採用した。

3. **G3（不採用、撤回済み）: `words <= 5` の多ワード `lc.column` 保持**
   `collect_present` で `words <= 5` の列ビットマスクを `lc.column` へ保持してステージ間の再走査を省く案を G1 と G2 の上へ載せて測定した（撤回済みのため現行ツリーには存在しない）。
   ペア計測（ロードアベレージ `8.28 28.69 102.14 -> 4.11 18.35 84.90`）では対 [ADR 0478](0478-shaper-trigger-skip-and-position-dirty-flag-gating.md) で `ALL cyc_d=1.0013`（`ins_d=0.9967`）、`WARM cyc_d=1.0042`（`ins_d=0.9942`）とサイクルが逆転し、`Amiri-Regular shaping fa-thelittleprince.txt` の命令数が `+2.45%`（`206983593 -> 212051320`）、`hi-words` サイクルが `+1.65%`（`42107121 -> 42801031`）悪化したため撤回した。

4. **G4（採用、G1 と G2 の上へ累積）: `substitute_pre_short_cached` の事前マスク実行と非短絡シェーパ拡張**
   [normalize.rs](../../crates/sofel-shape/src/normalize.rs#L589-L666) に `can_short_cached_plan` と `may_decompose_for_plan` を導入し、`ComposedDiacriticsNoShortCircuit` モード（インド系、クメール、ミャンマー、バリなど）でも分解対象外のコードポイントであれば短縮経路へ通すようにした。
   同時に [shape.rs](../../crates/sofel-shape/src/shape.rs#L1187-L1460) で `HAS_CONTINUATIONS == 0` かつ `Hangul`/`Thai` 以外（`preprocess_text` で `UNSAFE_TO_BREAK` を立てるシェーパを除外）のときに `setup_masks` を先行実行して `!fallback_mark_positioning` 制約を外し、`ran_setup_masks == true` または `short_circuit == false` の場合に `SAVE_ORIG_CP = true` で元コードポイントを `cold.glyph_index` へ退避しておいて、`done < len` のフォールバック時に `finish_substitute_pre_short_fallback` が元コードポイントを復元し、`plan.map.global_mask` で再初期化しつつ `plan.rtlm_mask` を保持する設計とした。
   `substitute_pre_short_cached_inner` を `#[inline(always)]` にした初版では `shape_internal` のコード膨張により `ALL cyc_d=0.9922`、`ins_d=0.9937`、`WARM ins_d=0.9887` に留まり、`Mplus1p-Regular shaping ja-runs.txt` の命令数が `+2.94%`（`104252921 -> 107312935`）増えた。
   同関数を `#[inline(never)]`（3 種特殊化のみ別関数化）へ改めた再試行（ロードアベレージ `4.40 7.17 50.91 -> 3.78 5.93 42.70`）では対 [ADR 0478](0478-shaper-trigger-skip-and-position-dirty-flag-gating.md) で `ALL cyc_d=0.9962`（`ins_d=0.9918`）、`WARM cyc_d=0.9893`（`ins_d=0.9844`）、`COLD cyc_d=1.0034`（`ins_d=0.9996`）を達成し、`hi-words` が命令数 `156370450 -> 151318338`（`0.9677`）とサイクル `42118077 -> 41265996`（`0.9798`）へ改善したため採用した。

5. **G5（不採用、撤回済み）: `PackedChainCache` 再利用と `PackedSideHint` 受け渡し**
   `Box<PackedChainCache>` を `Buffer` で再利用しつつ `apply_by_rules` から隣接ヒット位置 `PackedSideHint` を渡す G5a 案は、ロードアベレージ `50.41 25.23 40.34 -> 95.92 68.69 56.21` のもとで `ALL cyc_d=0.9925`（`ins_d=0.9924`）、`WARM cyc_d=0.9871`（`ins_d=0.9856`）となり、`NotoNastaliqUrdu-Regular shaping fa-words.txt`（命令数 `0.9883`）は改善したものの `Amiri-Regular`（命令数 `+0.70%`）悪化により G1+G2+G4 単体より命令数比が劣化したため見送った。
   ヒント渡しを外して `Box<PackedChainCache>` 再利用のみにした G5b 案も、ロードアベレージ `86.15 72.17 59.37 -> 172.54 115.57 81.05` のもとで `ALL cyc_d=0.9937`（`ins_d=0.9925`）、`WARM cyc_d=0.9906`（`ins_d=0.9867`）となり、ポインタ間接参照により `Gulzar-Regular shaping fa-words.txt`（命令数 `+2.07%`）と `fa-thelittleprince.txt`（命令数 `+1.78%`）が悪化したため両案とも撤回した。

## 実装すること

採用した G1、G2、および G4（`#[inline(never)]` 版）の次の変更を実装する。

- [buffer.rs](../../crates/sofel-shape/src/buffer.rs#L185-L186) に `scratch::HAS_COMPOSABLE`（`0x200`）と `scratch::HAS_HEBREW_COMPOSABLE`（`0x400`）を追加し、[normalize.rs](../../crates/sofel-shape/src/normalize.rs#L95-L187) の `COMPOSE_0300_MASK` および `mark_compose_flag` で Unicode 合成第二成分マークおよびヘブライ表現形対象マークの出現を追跡する。
- [normalize.rs](../../crates/sofel-shape/src/normalize.rs#L734-L986) の `normalize_with` と `reorder_and_recompose` で、マーク含有ブランチ冒頭に `prepare_deferred_output()` を呼び（実際の `out_soa` 確保と複製は分解またはマップ済み異体字セレクタ発生時の `make_room_for()` 内 `ensure_output()` まで遅延）、Round 2 の `reorder_marks` を連続マーク長 `2..=MAX_COMBINING_MARKS` または長さ 1 かつ `HAS_CGJ != 0` のときのみ実行し、Round 3 の再合成を合成候補ビット成立時（ヘブライのみ `!plan.has_gpos_mark` 条件付き）に限定する。
- [shape.rs](../../crates/sofel-shape/src/shape.rs#L778-L1065) で `substitute_pre_ascii_default` のデッドストア除去と `BASE_GLYPH` 直接書き込みにより `synthesize_glyph_classes` 再走査を省き、`is_default_ltr && !has_frac && !has_range_user_features` かつ非 RTL 時に `try_prepare_ascii_default_ltr` と `substitute_pre_ascii_default::<true>` で Unicode プロパティ設定を融合する。
- [shape.rs](../../crates/sofel-shape/src/shape.rs#L615-L653) の `rotate_chars` に `rtlm_mask != 0` ガードを設け、[shape.rs](../../crates/sofel-shape/src/shape.rs#L1831-L1890) の `propagate_flags::<false>` で `!shared` 時のループを省き、[shape.rs](../../crates/sofel-shape/src/shape.rs#L331-L373) の `into_glyph_buffer` にて `!TRACK_UNSAFE` 時のみ `GlyphFlags::UNSAFE_TO_BREAK.0` でマスクする（呼び出し元の `shape_core_entry` [L216](../../crates/sofel-shape/src/shape.rs#L216)、`shape_fallback` [L1903](../../crates/sofel-shape/src/shape.rs#L1903)、`shape_fallback_with_subfont` [L1923](../../crates/sofel-shape/src/shape.rs#L1923)、`fallback_with_font` [L1983](../../crates/sofel-shape/src/shape.rs#L1983) を更新）。
- [normalize.rs](../../crates/sofel-shape/src/normalize.rs#L589-L666) に `can_short_cached_plan` と `may_decompose_for_plan` を追加し、[shape.rs](../../crates/sofel-shape/src/shape.rs#L1187-L1468) で `HAS_CONTINUATIONS == 0` かつ `Hangul`/`Thai` 以外のときに `setup_masks` 先行実行と `!fallback_mark_positioning` 緩和を許可したうえで、`#[inline(never)]` の `substitute_pre_short_cached_inner` を通し、`ran_setup_masks == true` または `short_circuit == false` では `SAVE_ORIG_CP = true` とし、途中終了時は `finish_substitute_pre_short_fallback` で元コードポイントを復元し、`plan.map.global_mask` で再初期化しつつ `plan.rtlm_mask` を保持して `normalize_from_done` へ引き継ぐ。

## 実装しないこと

- 温状態命令数を悪化させた G3（`words <= 5` の多ワード `lc.column` 保持）は実装しない。
- 主系の命令数比を劣化させた G5（`Box<PackedChainCache>` 再利用および `PackedSideHint` 受け渡し）は実装しない。
- [ADR 0003](0003-crate-layers.md) に反する `Font` や `ShapePlan` への内部可変性導入、および `unsafe` コード導入は行わない。

## 不変条件

- I1: [normalize.rs](../../crates/sofel-shape/src/normalize.rs#L734-L986) の遅延出力化、`reorder_marks` の長さ限定、および合成ビット省略は、合成可能と非合成可能マーク、CGJ、異体字セレクタ、GPOS `mark` 有無のヘブライ文字、アラビア文字、およびデーヴァナーガリー文字に対し、冷状態と温状態再利用バッファの双方で `ShapePlan::with_eager_lookups()` と同一のグリフ列、クラスタ、フラグ、および位置を出力する。
- I2: [shape.rs](../../crates/sofel-shape/src/shape.rs#L615-L1065) と [shape.rs](../../crates/sofel-shape/src/shape.rs#L1831-L1890) の既定 LTR 融合、`rtlm_mask` ガード、および `propagate_flags::<false>` 省略は、GDEF 有無、範囲指定ユーザ機能、`frac` 機能、`rtlm` 有無の RTL、および共有クラスタに対し `ShapePlan::with_eager_lookups()`（`DEFAULT` フラグ時は `UNSAFE_TO_BREAK` と位置、クラスタ、およびグリフ）と一致する。
- I3: [normalize.rs](../../crates/sofel-shape/src/normalize.rs#L589-L666) と [shape.rs](../../crates/sofel-shape/src/shape.rs#L1187-L1468) の `substitute_pre_short_cached` 拡張は、`setup_masks` 先行実行、`ComposedDiacriticsNoShortCircuit` モード、および分解対象文字や未マップ文字を含む途中フォールバック後（`plan.rtlm_mask` の保持および `Hangul`/`Thai` での `UNSAFE_TO_BREAK` 非破壊を含む）において、`ShapePlan::with_eager_lookups()` と完全一致する。
- I4: [ADR 0020](0020-shaping-foundation.md) と [ADR 0003](0003-crate-layers.md) が定める `#![no_std]` と `#![forbid(unsafe_code)]` および `Font` と `ShapePlan` の不変性ならびに温状態再利用バッファでのヒープ確保ゼロを保つ。

## トレードオフ

- `substitute_pre_short_cached_inner` を `#[inline(never)]` に保つことで命令キャッシュ膨張を防げる一方、特殊化関数への直接呼び出し 1 段分のコストが残るが、G4 の実測で `#[inline(always)]` より温状態命令数比（`0.9887 -> 0.9844`）および汎用文字群での逆行抑制（`Mplus1p-Regular` 命令数 `+2.94% -> +0.93%`）において明らかに優位であるため非インライン版を採る。
- `HAS_COMPOSABLE` 判定はテーブル引きではなく文字範囲比較と `u128` ビットマスクで行うため、新規 Unicode バージョンで `sofel-unicode::tables::DM2`（以下 `DM2`）の第二成分種別が増えた場合には [mark_compose_flag](../../crates/sofel-shape/src/normalize.rs#L127-L187) の更新を要するが、判定誤りがあっても既定の `false` 側ではなく保守的 `true` 側へ倒せば正しさを損なわない。

## 結果

最終採用版（G1、G2、および非インライン G4）と [ADR 0478](0478-shaper-trigger-skip-and-position-dirty-flag-gating.md) 基準との `SOFEL_PAIRED_MS=250` ペア計測結果における幾何平均は、サイクル比の対 [ADR 0478](0478-shaper-trigger-skip-and-position-dirty-flag-gating.md) 変化が全 43 項目 `0.9962`、温状態 22 項目 `0.9893`、冷状態 21 項目 `1.0034` であり、命令数比の対 [ADR 0478](0478-shaper-trigger-skip-and-position-dirty-flag-gating.md) 変化は全項目 `0.9918`、温状態 `0.9844`、冷状態 `0.9996` であった。
対 HB サイクル比の幾何平均は全項目 `0.3611 -> 0.3585`、温状態 `0.4642 -> 0.4551`、冷状態 `0.2776 -> 0.2791`（丸め済み 21 行再計算値 `0.2792`）へ、対 HB 命令数比の幾何平均は全項目 `0.3690 -> 0.3659`、温状態 `0.4798 -> 0.4723`、冷状態 `0.2802 -> 0.2800` へそれぞれ移行した。
対 HB サイクル比 `0.50` 超の項目数は `17 -> 17`（温状態 `10 -> 10`、冷状態 `7 -> 7`）で反転項目はなかった。

| フォント | 項目 | 0478 cyc | 0479 cyc | cyc比 | 0478 ins | 0479 ins | ins比 | 0478 cyc/HB | 0479 cyc/HB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Roboto-Regular | shaping en-thelittleprince.txt | 6627623 | 6687224 | 1.0090 | 24397755 | 24273148 | 0.9949 | 0.4014 | 0.4004 |
| Roboto-Regular | first shaping en-thelittleprince.txt | 61661 | 61514 | 0.9976 | 336150 | 335290 | 0.9974 | 0.3960 | 0.3989 |
| Roboto-Regular | shaping en-words.txt | 9984728 | 9942300 | 0.9958 | 48274734 | 47838161 | 0.9910 | 0.4513 | 0.4435 |
| Roboto-Regular | first shaping en-words.txt | 21884 | 22228 | 1.0157 | 117518 | 117671 | 1.0013 | 0.1542 | 0.1574 |
| SourceSerifVariable-Roman | shaping react-dom.txt | 95733700 | 95401860 | 0.9965 | 345287613 | 341989624 | 0.9904 | 0.4397 | 0.4374 |
| SourceSerifVariable-Roman | first shaping react-dom.txt | 14256 | 14299 | 1.0030 | 74594 | 74647 | 1.0007 | 0.3304 | 0.3316 |
| NotoSansDevanagari-Regular | shaping hi-words.txt | 42118077 | 41265996 | 0.9798 | 156370450 | 151318338 | 0.9677 | 0.6726 | 0.6555 |
| NotoSansDevanagari-Regular | first shaping hi-words.txt | 35870 | 35978 | 1.0030 | 201592 | 201462 | 0.9994 | 0.2736 | 0.2738 |
| Amiri-Regular | shaping fa-thelittleprince.txt | 54891260 | 57034775 | 1.0391 | 207165855 | 206129048 | 0.9950 | 0.4089 | 0.4312 |
| Amiri-Regular | first shaping fa-thelittleprince.txt | 86667 | 86586 | 0.9991 | 464297 | 464698 | 1.0009 | 0.7476 | 0.7444 |
| NotoNastaliqUrdu-Regular | shaping fa-thelittleprince.txt | 129065830 | 128244626 | 0.9936 | 473503061 | 473389182 | 0.9998 | 0.6301 | 0.6313 |
| NotoNastaliqUrdu-Regular | first shaping fa-thelittleprince.txt | 185818 | 187227 | 1.0076 | 965788 | 966708 | 1.0010 | 0.0334 | 0.0339 |
| NotoNastaliqUrdu-Regular | shaping fa-words.txt | 150484041 | 153570313 | 1.0205 | 485912851 | 485985815 | 1.0002 | 0.6616 | 0.6772 |
| NotoNastaliqUrdu-Regular | first shaping fa-words.txt | 101444 | 100989 | 0.9955 | 542146 | 542246 | 1.0002 | 0.0180 | 0.0185 |
| Gulzar-Regular | shaping fa-thelittleprince.txt | 435632696 | 426963769 | 0.9801 | 1813634094 | 1812460303 | 0.9994 | 0.1690 | 0.1661 |
| Gulzar-Regular | first shaping fa-thelittleprince.txt | 2179844 | 2227820 | 1.0220 | 10143074 | 10146444 | 1.0003 | 0.4780 | 0.4898 |
| Gulzar-Regular | shaping fa-words.txt | 317055055 | 313089089 | 0.9875 | 1025989261 | 1025982160 | 1.0000 | 0.1676 | 0.1665 |
| Gulzar-Regular | first shaping fa-words.txt | 868815 | 866727 | 0.9976 | 4728980 | 4729347 | 1.0001 | 0.2161 | 0.2154 |
| NotoSansDuployan-Regular | shaping duployan.txt | 1281987263 | 1273277680 | 0.9932 | 6747922359 | 6748191670 | 1.0000 | 0.2367 | 0.2358 |
| NotoSansDuployan-Regular | first shaping duployan.txt | 9044060 | 9196888 | 1.0169 | 43813728 | 43812998 | 1.0000 | 0.4618 | 0.4686 |
| Mplus1p-Regular | shaping ja-runs.txt | 20775338 | 20353849 | 0.9797 | 104291053 | 105261391 | 1.0093 | 0.4713 | 0.4429 |
| Mplus1p-Regular | first shaping ja-runs.txt | 11998 | 11994 | 0.9997 | 66336 | 66455 | 1.0018 | 0.2892 | 0.2917 |
| Mplus1p-Regular | shaping ja-runs.txt TTB | 24394912 | 24057543 | 0.9862 | 120603012 | 119149480 | 0.9879 | 0.4234 | 0.3966 |
| Mplus1p-Regular | first shaping ja-runs.txt TTB | 11253 | 11257 | 1.0004 | 62561 | 62619 | 1.0009 | 0.4881 | 0.4843 |
| extra/arabic | shaping role-default-und | 2556 | 2545 | 0.9957 | 15716 | 15432 | 0.9819 | 0.8419 | 0.8301 |
| extra/arabic | first shaping role-default-und | 32822 | 33091 | 1.0082 | 188841 | 188663 | 0.9991 | 0.6282 | 0.6336 |
| extra/devanagari | shaping role-default-und | 3029 | 3039 | 1.0033 | 16504 | 16196 | 0.9813 | 0.8823 | 0.8959 |
| extra/devanagari | first shaping role-default-und | 83828 | 83450 | 0.9955 | 477793 | 477636 | 0.9997 | 0.0330 | 0.0327 |
| extra/khmer | shaping role-default-und | 1510 | 1477 | 0.9781 | 8365 | 8108 | 0.9693 | 0.7968 | 0.7301 |
| extra/khmer | first shaping role-default-und | 32427 | 32950 | 1.0161 | 194295 | 194313 | 1.0001 | 0.5345 | 0.5416 |
| extra/myanmar | shaping role-default-und | 2378 | 2384 | 1.0025 | 14112 | 13739 | 0.9736 | 0.7143 | 0.7187 |
| extra/myanmar | first shaping role-default-und | 62063 | 62610 | 1.0088 | 348911 | 348800 | 0.9997 | 0.4335 | 0.4396 |
| extra/balinese | shaping role-default-und | 2194 | 2132 | 0.9717 | 12263 | 11838 | 0.9653 | 0.1488 | 0.1458 |
| extra/balinese | first shaping role-default-und | 80929 | 80997 | 1.0008 | 435133 | 434829 | 0.9993 | 0.6696 | 0.6661 |
| extra/hebrew | shaping role-default-und | 2012 | 1884 | 0.9364 | 12035 | 11321 | 0.9407 | 0.7856 | 0.7288 |
| extra/hebrew | first shaping role-default-und | 15815 | 15738 | 0.9951 | 85491 | 84799 | 0.9919 | 0.5839 | 0.5813 |
| extra/source-serif | shaping role-default-und | 908 | 901 | 0.9923 | 5374 | 5347 | 0.9950 | 0.6486 | 0.6431 |
| extra/source-serif | first shaping role-default-und | 30821 | 30857 | 1.0012 | 161313 | 161469 | 1.0010 | 0.5210 | 0.5220 |
| extra/source-han | shaping role-default-und TTB | 323 | 322 | 0.9969 | 2238 | 2208 | 0.9866 | 0.4239 | 0.4118 |
| extra/source-han | first shaping role-default-und TTB | 45494 | 45139 | 0.9922 | 268956 | 269111 | 1.0006 | 0.6432 | 0.6434 |
| extra/amstelvar | shaping role-default-und | 622 | 585 | 0.9405 | 3698 | 3476 | 0.9400 | 0.6527 | 0.5969 |
| extra/amstelvar | first shaping role-default-und | 5922 | 5901 | 0.9965 | 31231 | 31102 | 0.9959 | 0.1947 | 0.1942 |
| SourceSerifVariable-Roman | shaping react-dom.txt wght=500 | 105982401 | 105058123 | 0.9913 | 376793586 | 373609644 | 0.9915 | 0.4287 | 0.4278 |

## テスト設計

- [adr0479_fast_paths.rs](../../crates/sofel-shape/tests/adr0479_fast_paths.rs) の `adr0479_i1_normalize_deferred_round2_and_compose_bit_parity`、`adr0479_i2_default_ltr_fusion_rtlm_guard_and_propagate_flags_parity`、および `adr0479_i3_short_cached_setup_masks_no_short_circuit_and_fallback_parity` で、正規化の遅延出力と長さ限定並び替えおよび合成ビットと異体字セレクタ、既定 LTR 融合と `rtlm_mask` ガードおよび `propagate_flags::<false>`、ならびに `substitute_pre_short_cached` の事前マスク実行と非短絡正規化およびフォールバック復元について、冷状態と温状態再利用バッファの双方で `ShapePlan::with_eager_lookups()` との完全一致を検証する。
- [adr0479_zero_alloc.rs](../../crates/sofel-shape/tests/adr0479_zero_alloc.rs) の `adr0479_a1_warm_reused_buffer_zero_alloc` で、既定 LTR ASCII、非合成マルチマーク、ヘブライ GPOS マーク、アラビア短縮経路、およびデーヴァナーガリー非短絡短縮経路を連続実行する温状態再利用バッファ（`ShapePlan::with_eager_lookups()` 使用）がウォームアップ後に 0 回のヒープ確保で動作することを `GlobalAlloc` カウンタで検証する。

## 受けいれ条件

- A1: `adr0479_fast_paths.rs` の I1〜I3 および `adr0479_zero_alloc.rs` の `adr0479_a1_warm_reused_buffer_zero_alloc` が合格し、既存の `sofel-shape` テストおよび `sofel-bench --once --filter "shaping" --testdata target/testdata` の HB 一致（43/43 項目）に回帰がないこと。
- A2: `cargo fmt --check`、`cargo clippy -p sofel-shape --all-targets -- -D warnings`、`check-deps.sh`、`check-test-names.sh`、`check-capi.sh`（`2428` 関数維持）、および `adr-guard` 検査（`check-status`、`check-numbers`、`links`）がすべて通ること。

## 参考文献

- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0020: シェーピングの土台（`sofel-shape`、GDEF、GSUB、GPOS、バッファ、計画、既定のシェーパー）](0020-shaping-foundation.md)
- [ADR 0443: 温状態シェーピング分岐の合理化、バッファ対キャッシュ、および縦組みキャッシュ](0443-streamline-warm-shaping-dispatch-buffer-pairs-and-vertical-cache.md)
- [ADR 0478: シェーパートリガースキップと位置ダーティフラグ制御](0478-shaper-trigger-skip-and-position-dirty-flag-gating.md)
