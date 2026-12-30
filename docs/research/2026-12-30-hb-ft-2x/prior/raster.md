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
