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

## 案9: charset の索引に範囲の先頭の SID も詰める (採用)
- 変えた所: crates/sofel-read/src/cff/charset.rs (`pack`)。`cid` FT 比 0.59 → 0.5 以下。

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
