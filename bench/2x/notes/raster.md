# raster の担当の記録

比は sofel サイクル ÷ FreeType サイクル。特に断らないとき非 LTO の release ビルド。

## 計測側 (bench) の変更

- `load {ppem}px` を足した。輪郭の読み込みだけ (ラスタ化なし) を両者で計る。既存の `raster` は変えていない。
- `native hint 16px normal/light` に FreeType との比較を足した (`FT_LOAD_NO_AUTOHINT | FT_LOAD_NO_BITMAP`)。前は sofel だけだった。
- `--filter` に `FONT&ITEM` の記法を足した。計る中身には触れない。
- `bench/src/paired.rs` は color の担当の `SOFEL_ONLY` 対応を写した。

## 案 R1: セルの一覧をやめ、差分配列 1 本に描く (採用)

- 狙い: `begin_placed` 経路は点ごとに Pen を通し、`[cover, area]` のセルを 2 語で持ち、行の範囲も管理していた。小さい字ではこの固定費が大きい。
- 変えた所: `crates/sofel-raster/src/direct.rs` (新規、`render_points`)、`crates/sofel-glyph-render/src/lib.rs` の `render_loaded`、`crates/sofel-simd` の `sweep_deltas` と `sweep_deltas_4x4`。
- 中身: 値 `512*cover の累積 - area` を差分 `d[x] += 512a - a*s; d[x+1] += a*s` に直し、i32 1 本に足す。直線は歩数 `|Δex|+|Δey|` の分岐なしの歩み。掃き出しは行ごとの prefix sum (NEON 8 セルずつ)。box の外に点がある字形と大きい字形は従来経路に戻す。
- 結果 (../out/r1.tsv 対 ../out/lto.tsv。前が LTO、後が非 LTO なので後に不利な比べ方):
  Roboto 12/24/48/96px 0.84/0.75/0.74/0.79 → 0.54/0.52/0.46/0.41、SourceHanSans 0.72/0.58/0.59/0.64 → 0.49/0.47/0.39/0.39、Comfortaa 1.00/0.85/0.80/0.86 → 0.64/0.53/0.52/0.48。
- 残り: 12px は読み込み (`load` 項目) が大半。Roboto の読み込みだけの比は 1.0、AdobeVF は 1.4。

### R1 の続き: 差分配列を 1 MiB に広げる (採用、bf8e1bd5)

- 変えた所: `crates/sofel-raster/src/direct.rs:20` の `CELLS` を `1 << 14` から `1 << 18` に。配列は `vec![0]` から作る。
- 結果 (../out/r1.tsv → ../out/r2.tsv、sofel のサイクル比): RobotoFlex 96px 0.56、48px 0.57、NotoSerifMyanmar 96px 0.76、NotoNastaliqUrdu 96px 0.87。命令数はそれぞれ 0.61、0.66、0.91、0.91。57 項目の幾何平均 0.965。64 KiB を超えて従来経路に落ちていた字形が新しい経路に入った。

### R1 の SIMD

- aarch64 は NEON、x86_64 は SSE2、wasm32 は simd128 (`crates/sofel-simd/src/delta_rows.rs` が行の回し方を共有)。どれもスカラー版と比べる試験がある。速さを計ったのは aarch64 だけ。

### 内訳 (LTO、../out/rlto.tsv)

- 描画だけの比 (`raster` − `load`、両者とも引く) は 39 項目で 0.26〜0.51。0.50 を超えたのは NotoNastaliqUrdu 96px の 0.51 だけ。
- `raster` が 0.50 を超えて残る 23 項目は、読み込みの比 (0.59〜2.38) が原因。例: AdobeVFPrototype 12px は読み込み 1.29、描画 0.50、全体 1.09 で、sofel の時間の 89% が読み込み。

## 案 H1: autohint の点を小さくし、点ごとの写しを省く (採用)

- 変えた所: `crates/sofel-outline/src/autofit/hints.rs` (`HintPoint` を 104 バイトから 16 バイトに、位置は軸ごとの配列に、`v` は出所だけを持つ)、`latin.rs`、`cjk.rs`、`mod.rs` (`OutlineRef` が `Point` を直に読む)。
- 結果 (../out/h1.tsv → ../out/h2.tsv): サイクル比 0.78〜0.92、命令数 0.82〜0.96。Roboto normal は FreeType 比 1.14 → 0.99。

## 案 H2: 区間と辺を小さくし、青ゾーンは有効なものだけ見る (採用)

- 変えた所: `hints.rs` の `Segment` (36 バイト)、`Edge`、`Span` (8 バイト)、`latin.rs` の `ActiveBlue`、`iup_interp` の割り算を要るときだけにする。
- 結果 (../out/h2.tsv → ../out/h4.tsv): 18 項目の幾何平均 0.951。SourceHanSans 0.85 と 0.86、ほかは 0.94〜1.00。命令数は 0.95〜0.99。

## 案 H2a: 区間の比較を 8 本ずつの i16 配列にして自動ベクトル化に任せる (不採用)

- 結果 (../out/h3.tsv): Roboto の `link_segments` の標本が 179/約2600 から 312/約2200 に増えた。
- だめだった理由: 逆アセンブルで、コンパイラが 8 本の比較を一つずつの読み出しと `mov.h` の組み立てに展開していた (`ldrsh` と `mov.h` が並ぶ)。8 バイトの `Span` をスカラーで比べる形に置き換えた。
- 差分は書き換えで失い、patch は残していない。形は 1 組 64 バイトの `Spans { pos, min, max, segments: [_; 8] }` と、組ごとの u64 マスク。

## 案 N1: 命令の無い字形では点の区画を作らない (採用、9a0ecdbc)

- 狙い: Roboto、RobotoFlex、NotoNastaliqUrdu、SourceSerif のプロファイルに `execute_frame` が出ず、点の二度読みと `fill_points` が上位にあった。
- 変えた所: `crates/sofel-outline/src/tt_hint.rs` の `round_phantoms` (仮想点の丸めとタグだけを行う)。
- 結果 (../out/h2.tsv → ../out/h3.tsv、N2 と一緒): Roboto 0.67〜0.69、NotoNastaliqUrdu 0.64、RobotoFlex 0.72、SourceSerif 0.69〜0.74。

## 案 N2: CALL と LOOPCALL を再帰なしで回し、関数を番号で引く (採用、9a0ecdbc)

- 変えた所: `tt_hint.rs` の `Caller`、`SharedBodies`、演算ごとの `binary::<OP>`、`operands`。実行数、呼び出しの深さ、LOOPCALL の上限は同じ所で数える。
- 結果: 命令が多い Comfortaa で 0.61 と 0.67、命令数 0.66。FreeType 比 1.53 → 1.06 (normal)。

## 届かない項目と理由

- autohint (LTO で幾何平均 0.92): 時間が一か所に集まっていない。Roboto normal のプロファイル (../out/raster-bench4) で最大の `compute_segments` は約 16%。上位三つ (`compute_segments`、`reload`、`hints_apply`) をゼロにできたとしても 0.97 × (1 − 0.37) ≒ 0.61 で、0.50 に届かない。同じ字形の結果を覚える案は、FreeType に無い条件なので試していない。
- native hint (LTO で 1.04〜1.73): 命令の無い書体で残る時間は、`Sfnt::table`、`Points::next`、`load_glyph`、`parse_simple` が占める。どれも outline の担当の範囲 (`lib.rs`、sofel-read)。Comfortaa は `execute_frame` が残りの大半。

## 追記 (12-30、再起動の後)

- `bench/src/paired.rs` の回数決めを 3 回の最短にした (../color と同じ形)。相手も同じ条件。
- 計測の道具: `raster-cmp.py A B` (2 回以上の実行の最短で比べる)、`raster-lines.sh` (LTO のバイナリの関数ごとの標本)、`raster-merged.sh` (outline の枝を合わせた写し ../out/raster-merged の LTO ビルド。衝突は sofel-simd の追加どうしだけで、`raster-merge.py` が両方を残す)。
- 一致試験は、再起動で消えた参照ツール (ft-dump、hb-dump) を `scripts/build-ci-reference-tools.sh` で、caveat.ttf を `scripts/fetch-fonts.sh gallery-fonts.lock conformance/gallery-fonts.tsv` で戻してから動かす。再起動の前の exit 101 の原因は、記録が消えたため確かめられない。

## 案 H3: 区間を探すループを、区間の外と中の二つに分ける

- 狙い: `compute_segments` が Roboto で約 16%。1 点ごとに「区間の中か」「継ぎ足しか」を分岐していた。
- 変えた所: `crates/sofel-outline/src/autofit/latin.rs` の `find_segments`、`Extent`。向きの合わない点は短いループで飛ばす。

## 案 N3: オペランドのスタックを固定長の区画にする

- 狙い: Comfortaa は `execute_frame` が大半。`Vec` の長さの読み書きと容量の検査を命令ごとに行っていた。
- 変えた所: `crates/sofel-outline/src/tt_hint.rs` の `Stack`。命令数の残りも局所変数に置く。上限 (max_stack、命令数、呼び出しの深さ) は同じ値で検査する。

## 案 N4: 軸に沿う移動と、IF/ELSE の読み飛ばしの近道

- 変えた所: `tt_hint.rs` の `move_point` (射影と自由の向きが同じ軸のときは係数の除算を省く)、`skip_block` (256 要素の表で関係のない命令を飛ばす)。

## 案 C1: 色の層を重ねるとき、16 画素が全部 0 の区画を飛ばし、全部 255 で不透明なら色を写す

- 狙い: Twemoji 48px で `blend_layer` が約 20%。
- 変えた所: `crates/sofel-raster/src/blend.rs` の `blend_row`。1 画素ずつの式との比較テストを足した。

## 追記の結果 (LTO、../notes/raster-cmp.py)

- H3 (採用): autohint 18 項目の幾何平均でサイクル 0.991、命令 0.987 (../out/jbase[123].tsv → ../out/jn2[123].tsv)。小さい。
- N3 (採用): Comfortaa の native hint でサイクル 0.91 と 0.96、命令 0.96。ほかの 4 書体は命令が無いので変わらない。
- N4 (不採用、raster-N4.patch): n1 → n3 (既定のビルド) で Comfortaa のサイクル 1.05 と 1.06、命令 0.99。`skip_block` は表引きにしても 1 命令ごとの読み出しが残り、軸の比較 2 回が係数の計算とほぼ同じ費用になる (推測)。
- H3a (不採用、raster-H3a.patch): 区間の走査で `next` を読まずに番号を 1 足す案。サイクル 0.997、命令 1.001 で差が無い。
- C1 (不採用、raster-C1.patch): COLRv0 6 項目の幾何平均でサイクル 1.022、命令 1.023。層のビットマップは輪郭の箱に切ってあり、16 画素が全部 0 または 255 の区画が少ないため、判定の費用が勝つ (推測)。元のループは自動ベクトル化されている。
- outline の枝 (40085942) を合わせた写し (../out/raster-merged、LTO): native hint の幾何平均 1.456 → 1.149、autohint 0.920 → 0.868 (../out/hbase[12].tsv、hmerged[12].tsv)。

## 届かない理由 (追記)

- autohint: 合わせた後の Roboto normal の標本は、`hint` (hints_apply などを含む) 約 18%、`compute_segments` 14%、`reload` 14%、`load_glyph` 10%、`link_segments` 7%、残りは 7% 未満の関数に散る。上の三つを全部 0 にしても 0.85 × 0.54 = 0.46 で、一か所の改善では 0.50 に届かない。
- native hint の Comfortaa: 命令数は FreeType の 0.86〜0.88 倍だが、サイクルは約 1.0 倍。標本 2820 のうち 1067 (38%) が命令 1 個ごとの取り出し、残り回数の検査、`match` の分岐 (`tt_hint.rs` の 1602、1620、1621、1632 行) にある。実行する命令の列はフォントが決め、FreeType も同じ列を 1 個ずつ振り分ける。

## 最終の計測 (LTO、../out/kraster[12].tsv と kload[12].tsv、2 回の最短)

- raster 36 項目 (wght 指定を除く) の幾何平均 0.76 → 0.51。描画だけ (raster − load) は 0.26〜0.50 で、36 項目とも 0.50 以下。読み込みだけは 0.57〜1.32。
- outline の枝を合わせた写し (../out/m[12].tsv) では、glyf の書体 (Comfortaa、Nastaliq、Roboto、RobotoFlex、SourceSerif) は 22 項目のうち 21 が 0.50 以下で、NotoNastaliqUrdu 96px が 0.502。残るのは CFF と CFF2 の書体 (AdobeVFPrototype、NotoSerifMyanmar、SourceSansPro、SourceHanSans 12px) と Twemoji で、文字列の解釈 (outline の範囲) が原因。

## 案 N5: 命令の無い字形では縦の仮想点を求めない (試作、outline の範囲の lib.rs)

- 狙い: outline の枝を合わせても、Roboto の native hint は 4.83M サイクル、同じ字形の命令なしの読み込みは 1.84M サイクルで、差の 3.0M が残る。標本では `ft_v_advance_before_gvar_cached` 19%、`ft_top_side_bearing` 6%、`ft_mvar_delta_cached` 6%。`load_glyph` と `load_simple` が同じ仮想点を 2 回求めている。
- 縦の仮想点を読むのは、その字形か外側の複合字形の命令だけ。無ければ左右の 2 点だけを 1 回求める。
- lib.rs は outline の担当なので、../out/raster-merged の写しで試し、差分を `raster-N5.patch` に置く。
- N5 の結果 (LTO、../out/hmerged[12].tsv → ../out/n5m[12].tsv): 命令の無い 4 書体の native hint は 0.89〜1.39 → 0.56〜0.66、sofel のサイクルは 0.48〜0.65 倍。Comfortaa は 1.0 のまま。10 項目の幾何平均 1.149 → 0.684。
- 残りは読み込みそのもの (`load_simple`、`load_glyf_with_coords`) が上位で、同じ字形の `load 12px` の比は 0.50。
- 最終の作業ツリーの LTO (../out/raster-lto-final) は、COLRv0 の幾何平均 0.60、autohint 0.92、native hint 1.48 (../out/fin[12].tsv、finh[12].tsv)。
- 時間の上限の試験 `adr0180_i4_stopped_glyph_programs_match_freetype` は、「jmpr 60000」が実時間 0.1 秒を超えて落ちた (点の値は FreeType と同じ)。負荷平均 400 の下で、変更の前 (afca58c0) と後 (e3cdbbbb と同じ中身) の実行ファイルを交互に 5 回動かし、どちらも 5 回とも落ち、CPU 時間は両方とも 0.15〜0.16 秒 (全 12 例の合計) だった。空いた機械で動かし直していない。
- 書き出した写しの `target` を作業ツリーの `target` へのリンクにすると、cargo が別の木の成果物を使い回して失敗する。写しごとに別の `target` を置く。
- N5 の検査 (写しの上): `--once --filter 'raster |load |hint'` は終了コード 0。一致試験は freetype 3、glyph_render_unchanged 3、hint_selection 18、hint_slot 4 が合格。adr0180_tt_limits は上と同じ「jmpr 60000」の実時間だけで落ちた。
- outline の枝の `crates/sofel-simd/src/aarch64.rs` の `(lane as u32)` は、`cargo clippy -p sofel-outline` で `cast_possible_truncation` のエラーになる。
- N5 の写しでは `cargo test --release -p sofel-outline` も合格 (失敗 0)。
- 最終の作業ツリーの検査: 4 クレートのテスト 289 件合格、x86_64 の sofel-simd 7 件合格、clippy (all-targets、wasm32 simd128、x86_64) と fmt は指摘なし、deps=0。一致試験は autohint_gsub 5、adr0175_autohint_cmap 1、freetype 3、freetype_color 2、freetype_colr_raster 1、glyph_render_unchanged 3、hint_selection 18、hint_slot 4、legacy_autohint 3、raster 13 が合格。
- 一致試験 autohint は 11 件とも合格 (../out/raster-f.txt)。
