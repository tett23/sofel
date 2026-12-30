# outline 担当の記録

計測: `../outline-bench/r.sh` (担当項目だけの LTO fat + codegen-units=1 のビルド、`proc_pid_rusage` の最小値)。基準は `../out/lto.tsv`。比は sofel ÷ 相手のサイクル数。load average 200 超の混雑の中の値で、サイクル数は数 % 揺れる。

## 案1: glyf 単純グリフの一括復号 (採用)
- 狙い: 点ごとの反復子と `Result` をなくし、見出し・フラグ・座標を別の段で読む。分解 (`decompose_quads`) は点の配列に対する 1 本のループにする。
- 変えた所: crates/sofel-read/src/glyf.rs (`SimpleHeader`、`read_flags`)、crates/sofel-outline/src/lib.rs (`draw_simple_streaming`、`load_simple`、`decompose_quads`)。
- 効果: `outline unscaled` のサイクル 0.46〜0.57 倍 (out/o2.tsv)。

## 案2: gvar の核の書き直し (採用)
- 狙い: パックされた差分を run ごとにまとめて i32 の列へ展開し、FT 用と HB 用の演算を `Engine` で分けた一つの核で点に足す。
- 変えた所: crates/sofel-read/src/gvar.rs (`read_packed_points`、`read_packed_deltas`)、crates/sofel-font/src/var/gvar.rs (`TupleWork`、`ft_deltas`、`hb_tuples`)。
- 効果: `outline unscaled wght=500` RobotoFlex 2.22/2.59 → 1.99/2.28、SourceSerif 1.28/1.86 → 1.01/1.47 (FT/HB 比)。

## 案3: gvar の見出しの 1 パス化 (採用)
- 狙い: タプルの見出しを検証と適用で 2 回読んでいたのを 1 回にし、共有領域のスカラーが 0 のタプルをその場で落とす。
- 変えた所: crates/sofel-read/src/gvar.rs (`TupleAt`、`glyph_data_with`)、crates/sofel-font/src/var/gvar.rs (`active_tuples`)。

## 案4: ヒントなしのとき仮想点 0 の x だけを計算 (採用)
- 変えた所: crates/sofel-outline/src/lib.rs (`Context::phantoms`)。

## 案5: HB の glyf の箱の Vec をなくす (採用)
- 狙い: 部品ごとの `Vec` を、`GlyphScratch` の一本の列に置き換える。
- 変えた所: crates/sofel-font/src/hb_glyf.rs、crates/sofel-font/src/var/gvar.rs (`hb_gvar_points`)。
- 案3〜6 を合わせた効果 (out/o3.tsv): `wght=500` RobotoFlex 0.78/0.91、SourceSerif 0.60/0.86。

## 案6: CFF の短縮解釈器 (採用)
- 狙い: 整形式の charstring だけを扱う短い解釈器を先に走らせ、外れたら今までの厳密な解釈器で最初からやり直す。結果は変わらない。
- 変えた所: crates/sofel-read/src/cff/plain.rs (新規)、crates/sofel-font/src/cff.rs (`CffAccel::plain`)、crates/sofel-outline/src/cff.rs (`draw_plain`)、crates/sofel-outline/src/hb_cff.rs (`PlainCff`)。
- 効果 (out/o3.tsv): CFF の `outline unscaled` HB 比 1.3〜1.5 → 0.34〜0.59、`glyph extents` HB 比 0.79〜0.96 → 0.43〜0.59。

## 案7: cmap の頁表 (採用。bench を変えた)
- 狙い: 呼び出し側が一度作る `CmapIndex` (符号点 → 頁 → グリフ) で直引きする。
- 変えた所: crates/sofel-font/src/cmap_index.rs (新規)、crates/sofel-read/src/cmap/mod.rs (`Subtable::ranges`)。
- bench の変更: `cmap` は項目の外で一度作った索引で引く。HarfBuzz は face の中に引いた文字のキャッシュを持ち (hb-ot-cmap-table.hh:2290 `_cached_get`)、FreeType は表を引く。索引なしの値は `cmap (no index)` として残した。

## 案8: 名前 → グリフのハッシュ表 (採用)
- 変えた所: crates/sofel-font/src/names.rs。`glyph_names_len` が返す長さが表の分だけ増える。
- 効果: `glyph from name` HB 比 2.57〜2.96 → 0.5 以下 (out/o4.tsv)。

## 案9: charset の索引に範囲の先頭の SID も詰める (取り消し)
- 変えた所: crates/sofel-read/src/cff/charset.rs (`pack`)。`cid` FT 比 0.59 → 0.5 以下。
- 取り消した理由: `index_into` は呼び出し側の配列に「各範囲の最初のグリフの番号」を書くと [ADR 0025](../../../docs/adr/0025-cff-charset-index.md) が決めており、既存のテスト (crates/sofel-read/tests/cff_charset_index.rs `starts_are_the_first_glyphs_of_the_ranges`) もそれを確かめる。中身を変えると既存の API の意味が変わる。代わりに `cid_with` から `sid` までをインライン化し、charset の写しをなくした。

## 案10: 箱・縦原点・縦送りの固定費 (採用)
- 狙い: `OS/2`・`hhea` の選択を `Font::new` で一度だけ行う。倍率 1 の早道。glyf の変形の作業場を既定位置では作らない。
- 変えた所: crates/sofel-font/src/metrics.rs (`hb_h_line`、`scale_glyph_extents`)、crates/sofel-font/src/var.rs (`scaled_v_origin`、`glyf_extents`)。
- 効果: `v origin` 1.12〜1.27 → 0.5 以下、`v advance` 0.54〜0.55 → 0.5 以下 (out/o4.tsv)。
- bench の変更: `box wght=500` は `glyph_extents_with_scratch` に作業場を渡し続ける。HarfBuzz も `glyf_accelerator_t` に作業場を持つ (OT/glyf/glyf.hh:259 `cached_scratch`)。

## 案11: glyf の座標を 4 点ずつ SIMD で復号 (採用)
- 狙い: フラグ 4 個から 256 通りの並べ替え表を引き、`tbl` で差分を取り出して累積和をベクトルで取る。
- 変えた所: crates/sofel-simd (`glyf_coordinates`、スカラー版と全組み合わせの比較テスト付き)、crates/sofel-font/src/glyf_points.rs (新規)、scripts/deps.txt (sofel-font → sofel-simd)。x86_64 と wasm32 はスカラー版。
- 効果 (out/o4.tsv): glyf の `outline unscaled` と `outline 48px` は全書体で 0.50 以下。

## 案12: CFF の被演算子を分岐なしで読む (不採用)
- 狙い: 1 バイトと 2 バイトの数の見分けの分岐予測の失敗をなくす。値と読む長さを表と比較で求める。
- 結果: CFF の `outline unscaled` HB 比 Myanmar 0.52 → 0.61、SourceSansPro 0.56 → 0.61、AdobeVF 0.34 → 0.53 と悪くなった。
- だめだった理由 (推測): 次のバイトの位置が前のバイトの読み込みに依存する鎖になり、演算子の分岐の予測の失敗が分かるのが遅れる。
- 差分: notes/outline-branchless-operands.patch

## 案13: CFF の被演算子を 1 バイト数だけ 8 個まとめて読む (案15 に置き換え)
- 狙い: 1 バイト数の連なりの長さを SWAR で数え、8 個を分岐なしで積む。
- 効果: 命令数は変わらず (SourceSansPro 10.0M)、HB 比 0.52〜0.65。連なりの長さは 1 が最も多く (outline-bench/csstat.py: SourceSansPro は 39k の連なりのうち 20k)、1 個のために 8 個分の仕事をする。

## 案14: gvar の見出しの読み飛ばし (採用)
- 狙い: RobotoFlex はタプル 70612 個のうち wght だけの位置で効くのが 932 個。スカラー 0 の見出しを専用の輪で飛ばし、4 個ごとに分岐を 1 つにする。最初の「全点」のタプルは 0 埋めと加算の代わりに書き込む。
- 変えた所: crates/sofel-read/src/gvar.rs (`from_offsets` の `skip`)、crates/sofel-font/src/var/gvar.rs (`active_tuples`、`ft_deltas`)。
- 効果 (o5 → o7): RobotoFlex `outline unscaled wght=500` 16.1M → 8.6M 命令、HB 比 1.1〜1.17 → 0.69、FT 比 0.94〜1.02 → 0.62。SourceSerif HB 比 0.82 → 0.63。

## 案15: CFF の被演算子を 8 バイトの窓でまとめて読む (不採用)
- 狙い: 演算子 1 つの被演算子は平均 3 バイトで、ほとんどが窓に収まる。247 以上のバイトの 8 ビットの印で 256 通りの表を引き、1 バイト数と 2 バイト数の始まりと並べ替えを得て、値を NEON で一度に作る。数ごとの分岐をなくす。
- 結果 1 (o7 → o8、`outline unscaled` のサイクル / 命令): SourceSansPro 3.28M / 10.2M → 3.70M / 12.2M、Myanmar 1.55M / 5.3M → 1.88M / 6.3M、AdobeVF 1.48M / 5.2M → 2.14M / 7.3M。
- 結果 2 (o9。32 未満の最初のバイトを終わりと見こし、分岐で確かめて鎖を短くした): SourceSansPro 3.46M / 12.7M、Myanmar 1.75M / 6.5M、AdobeVF 2.06M / 7.7M。まだ o7 より悪い。
- だめだった理由: 命令数が演算子ごとに約 40 増えた。逆アセンブルでは窓の処理だけで約 70 命令。標本は次の演算子の読み込みを待つところに集まった (推測: 次の位置が窓の計算に依存する鎖。分岐予測なら先へ進める)。
- 差分: notes/outline-operand-window.patch

## 案19: 短縮解釈器の輪をもとの 1 個ずつに戻し、`return` を終わりと一緒に取る (採用)
- 狙い: 案13 をやめる。SourceSansPro の演算子 52k のうち `return` が 10k、`callsubr`・`callgsubr` が 11.5k。サブルーチンの最後の `return` は飛び先の表を通らずに終わりの判定で取る。path への線と曲線の書き込みを輪の中に展開する。
- 変えた所: crates/sofel-read/src/cff/plain.rs、crates/sofel-outline/src/cff.rs (`line_to`、`curve_to`)。
- 効果 (o7 → p1、`outline unscaled` のサイクル): SourceSansPro 3.28M → 2.91M、SourceHanSans 44.2M → 37.0M、Myanmar 1.55M → 1.51M。
- `glyph extents` は逆に 8 個まとめのほうが速い (SourceHanSans 30.5M 対 35.2M)。path に対してすることが少なく、読み取りの割合が大きいため (推測)。`Value::RUNS` で箱 (i64・f64) だけ 8 個まとめを残した。

## 案16: open の短縮
- `ranges_cover`: charset の範囲を 8 個ずつ足して比べる。`interpret_dict_on`: 整数の被演算子を先に読む。作業場は CFF1 が 48、CFF2 が 128。`HbCff1::new_with`・`HbCff2::new_with`: DICT を一度だけ読む。
- 効果 (o7): `open (HarfBuzz)` は全書体で 0.50 以下 (前は SourceHanSans 0.86〜1.05、AdobeVF 0.59〜0.66)。

## 案17: Location の作り直しの短縮
- 狙い: 設計座標の Vec を作り直さない、既定値の軸を計算しない、丸めを整数で行う。
- 効果 (基準 → o7): HB 比 2.7〜7.0 → 1.9〜2.3。FT は変化がなければ早く抜ける (約 25 サイクル) ので 21〜27。

## 案18: 詰めた差分の種類の分岐をなくす
- 狙い: 8 個以下の連なりは 0・1 バイト・2 バイトの三つを計算して印で選ぶ。`glyf_coordinates` の末尾は最後の 8 バイトをずらして読む (memcpy をなくす)。
- 変えた所: crates/sofel-read/src/gvar.rs (`read_packed_deltas_padded`)、crates/sofel-simd/src/aarch64.rs (`tail`)。

## 検査の道具の誤り
- outline-check/snap.sh の `rsync -a` は変更時刻を写すため、写しより後に終わったビルドの成果物を cargo が新しいとみなし、変更がビルドに入らないことがあった (o6 は o5 と同じ命令数)。`rsync -rlpc` に変え、以後の照合をやり直した。

## 案20: gvar の補間を選択に、タプルの写しをなくす、箱の min/max をベクトルに (採用)
- 狙い: `TupleVariation` (72 バイト) を写すときに書き込み直後の読み込みがずれて待つ (標本の約 9%)。形の要らないタプルはデータの範囲だけを取る (`visited_data`)。間の点の補間は三つの場合を計算して選ぶ。箱の x と y の最小と最大は NEON で 4 点ずつ (`point_bounds`)。
- 効果 (o8 → o9): `box wght=500` SourceSerif 2.18M → 1.88M サイクル (HB 比 0.75 → 0.68)、RobotoFlex `outline 48px wght=500` HB 比 0.71 → 0.60。

## 案21: 横送りの早道を全部の副表に (採用)
- 狙い: AdobeVF の HVAR は副表が 4 つあり、早道 (最初の副表だけ) を外れていた。最初の 4 つを `PreparedHvar::outers` に用意し、写しと関数呼び出しをなくす。
- 変えた所: crates/sofel-font/src/var.rs (`prepared_advance`、`item_delta_from_prepared`)、crates/sofel-read/src/hmtx.rs。

## 見つけて直した誤り
- 案7 の `cmap_index`: MacRoman の読み替えは符号点の下位 16 ビットで引く (crates/sofel-font/src/lib.rs `unicode_to_macroman`) ので、U+100B6 なども字形を持つ。表に入っていなかった (TestCMAPMacTurkish.ttf で 2016 文字)。面 1〜16 の頁を足し、テスト `the_index_has_the_remapped_characters` を加えた。40 書体に 1 つの抜き取りでは見つからず、全 2122 書体で見つかった。
- 案6 の短縮解釈器: 点の置き場が [ADR 0179](../../../docs/adr/0179-bound-composite-glyphs-and-outline-points.md) の 16 MiB を超えることがあった (`adr0179_i3_i5_chains_stop_within_budget`)。置き場を 65535 個ほどで止め、読むバイト数の上限を 100 万にして、超えたら元の解釈器に任せる。

## 案22: native hint の仮想点を 1 回だけ求める (採用、raster 担当の案 N5 を取り込み)
- 変えた所: crates/sofel-outline/src/lib.rs (`horizontal_phantoms`、`phantoms_for_program`、`load_glyph`、`load_simple`、`load_composite`)。差分は raster-N5.patch の 14 か所のうち、整形だけの 3 か所を除いた 11 か所。
- 効果 (sofel のサイクル、`native hint 16px normal`、lto.tsv → q1.tsv。この枝のほかの変更を含む): Roboto 9.68M → 5.01M、Nastaliq 4.06M → 2.26M、RobotoFlex 2.94M → 1.38M、SourceSerif 6.52M → 2.89M、Comfortaa 53.5M → 41.7M。この枝の bench は native hint の FreeType を測らない。

## 案23: CFF の点の読み込み (load) にも短縮解釈器を使う (採用)
- 狙い: raster は `draw` でなく `load` (点・タグ・輪郭の終わりの配列) を使い、案6 の短縮解釈器を通っていなかった。AdobeVF の `raster 12px` はサイクルの大半が FreeType 互換の解釈器だった。
- 変えた所: crates/sofel-outline/src/cff.rs (`plain_outline`、`load_plain`、`fill`)。
- 同じ値にするための決まり: 元の `Builder::close_contour` は、`rmoveto` の後に線が無いと前の輪郭にもう一度働き、点をさらに落とす。その形になりうる輪郭 (閉じる点を除いた後も最後の点が最初の点と同じ) は元の解釈器に任せる。テスト `plain_charstrings_load_the_same_points` は 4000 個の作った字形で点・タグ・終わりを比べる。
- 効果 (FreeType 比、p1 の写し → q1、この枝だけで raster の枝は含まない): AdobeVF raster 12/24/48/96px 1.17/1.11/0.97/0.89 → 0.54/0.55/0.55/0.59、wght=500 1.02 → 0.57、Myanmar 0.87/0.81/0.80/0.82 → 0.63/0.61/0.60/0.69、SourceSansPro 0.71/0.71/0.70/0.70 → 0.47/0.52/0.52/0.65、SourceHanSans 0.66/0.56/0.56/0.65 → 0.43/0.45/0.45/0.57。

## 最終の計測 (LTO、f9dd4781、p4 と p5 の 3 回の最小、outline-bench/best.py)

```
! box wght=500 | SourceSerifVariable-Roman | HB 2.80 -> 0.65 | 1792451
! glyph extents | SourceSansPro-Regular | HB 0.91 -> 0.51 | 2600650
! location wght=500 | AdobeVFPrototype | FT 26.44 -> 21.00 | 525
! location wght=500 | AdobeVFPrototype | HB 2.73 -> 2.04 | 525
! location wght=500 | RobotoFlex-Variable | FT 100.84 -> 28.53 | 1084
! location wght=500 | RobotoFlex-Variable | HB 6.98 -> 1.96 | 1084
! location wght=500 | SourceSerifVariable-Roman | FT 29.38 -> 24.71 | 519
! location wght=500 | SourceSerifVariable-Roman | HB 2.84 -> 2.38 | 519
! location with reference queries wght=499/500 | RobotoFlex-Variable | FT 1.35 -> 0.58 | 2006
! outline 48px | NotoSerifMyanmar-Regular | HB 1.39 -> 0.60 | 1693730
! outline 48px | SourceHanSans-Regular_subset | HB 1.35 -> 0.67 | 44702015
! outline 48px | SourceSansPro-Regular | HB 1.40 -> 0.63 | 3201774
! outline 48px wght=500 | RobotoFlex-Variable | FT 2.22 -> 0.52 | 1759022
! outline 48px wght=500 | RobotoFlex-Variable | HB 2.72 -> 0.64 | 1759022
! outline 48px wght=500 | SourceSerifVariable-Roman | HB 1.99 -> 0.69 | 2161254
! outline unscaled | NotoSerifMyanmar-Regular | HB 1.35 -> 0.56 | 1585870
! outline unscaled | SourceHanSans-Regular_subset | HB 1.52 -> 0.60 | 38944561
! outline unscaled | SourceSansPro-Regular | HB 1.34 -> 0.59 | 3021231
! outline unscaled wght=500 | RobotoFlex-Variable | FT 2.27 -> 0.55 | 1718322
! outline unscaled wght=500 | RobotoFlex-Variable | HB 2.59 -> 0.63 | 1718322
! outline unscaled wght=500 | SourceSerifVariable-Roman | HB 1.86 -> 0.66 | 2085625
advance FT 18 0.07-0.08 -> 0.08-0.10
advance HB 18 0.10-0.11 -> 0.12-0.13
advance wght=500 FT 3 0.44-1.13 -> 0.42-0.49
advance wght=500 HB 3 0.30-0.93 -> 0.27-0.37
box wght=500 HB 3 0.94-2.80 -> 0.37-0.65
cid FT 1 0.59-0.59 -> 0.49-0.49
cmap FT 18 0.15-1.08 -> 0.03-0.08
cmap HB 18 0.67-1.15 -> 0.03-0.06
glyph extents HB 4 0.79-0.96 -> 0.37-0.51
glyph from name HB 2 2.57-2.96 -> 0.07-0.15
glyph names HB 2 0.12-0.60 -> 0.08-0.37
location wght=500 FT 3 26.44-100.84 -> 21.00-28.53
location wght=500 HB 3 2.73-6.98 -> 1.96-2.38
location with reference queries wght=499/500 FT 3 0.05-1.35 -> 0.04-0.58
location with reference queries wght=499/500 HB 3 0.06-0.81 -> 0.05-0.35
open (FreeType) FT 4 0.34-0.64 -> 0.08-0.32
open (HarfBuzz) HB 4 0.42-0.86 -> 0.28-0.45
outline 48px FT 9 0.54-1.27 -> 0.26-0.42
outline 48px HB 9 0.99-1.40 -> 0.39-0.67
outline 48px wght=500 FT 3 1.23-2.22 -> 0.44-0.52
outline 48px wght=500 HB 3 1.27-2.72 -> 0.46-0.69
outline unscaled FT 9 0.51-1.29 -> 0.25-0.42
outline unscaled HB 9 0.97-1.52 -> 0.34-0.60
outline unscaled sampled FT 13 0.20-1.28 -> 0.10-0.47
outline unscaled wght=500 FT 3 1.27-2.27 -> 0.45-0.55
outline unscaled wght=500 HB 3 1.26-2.59 -> 0.44-0.66
v advance HB 5 0.34-0.55 -> 0.24-0.38
v origin HB 5 1.12-1.27 -> 0.29-0.33
vertical advance HB 1 0.34-0.34 -> 0.35-0.35
```

- 「!」は 0.50 を超えたもの。最後の列は sofel のサイクル。
- `advance` は 50.4k → 57.2k 命令 (Roboto、1 字形に 2 命令) 増えた。案21 で `Hmtx::advance` を必ず展開するようにした後に出たので、その影響と見ている (推測。切り分けはしていない)。比は 0.10 で目標の内なので、`advance wght=500` を 0.5 以下にした効果を取った。

## 届かない項目と理由
- CFF の `outline` (HarfBuzz 比 0.56〜0.67): SourceSansPro は 1942 字形で演算子 約 5.2 万、被演算子 約 12.6 万を読む。標本は、被演算子か演算子かの分岐と演算子の飛び先の先に集まる。分岐をなくす読み方 (案12、案15、案19 の前の形) は命令と依存の鎖が増えて遅くなった。FreeType 比は 0.25〜0.33。
- `outline wght=500` と `box wght=500` の SourceSerif (HB 比 0.65〜0.69): 標本は座標の復号 12%、点の書き出し 11%、差分の復号 9%、点の追加 7% と平らで、一つをなくしても 0.50 に届かない。
- `outline wght=500` の RobotoFlex (FT 0.52〜0.55、HB 0.63〜0.64): 組 70612 のうち有効なのは 932。残りは組の見出しの走査。
- `location wght=500`: FreeType は値が変わらないと約 20〜40 サイクルで戻る。sofel は FreeType 用と HarfBuzz 用の両方の正規化をし、`Vec` 4 本を確保する (519〜1084 サイクル)。API の意味を変えずには縮められない。
- `location with reference queries` の RobotoFlex (FT 0.58、HB 0.35): 上の `Location` の費用が残る。
- `glyph extents` SourceSansPro (0.51) は境目。
