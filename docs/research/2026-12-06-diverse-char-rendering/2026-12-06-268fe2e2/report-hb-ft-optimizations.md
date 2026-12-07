# HarfBuzz および FreeType の高速化手法と設計比較

本報告は、`ghq` で取得した HarfBuzz 15.1.0 (`4cbeba18e`) および FreeType 2.15.0 (`c4a3c188e`) のソースコードから、今回の多様な文字描画ベンチマークで速度とヒープ確保量に差がついた最適化機構を調査してまとめたものである。
ベンチマークの全体値は [単体描画報告](./report-single-char.md) と [文字列描画報告](./report-string-rendering.md) に、関数別 CPU 時間とヒープ確保量は [cargo-instruments プロファイル報告](./report-instruments-alloc-and-cpu.md) に記載した。
調査の結果、`sofel` が未ヒント輪郭描画で FreeType や `HB + FT` 連携より高速かつ省メモリである一方、カラー描画およびヒンティングで生じている `10` 倍超のアロケーション差と遅延は、主としてキャッシュ粒度の違いと作業用スクラッチ再利用の有無に起因することが判明した。

## COLRv1 の事前検証とグラフ走査コスト

HarfBuzz は `COLRv1` ペイントグラフの事前全走査を行わず、テーブル構造の検証と描画時の循環検査を分離することで定数オーバーヘッドを抑えている。
具体的には、テーブル初回参照時に `COLR::sanitize` (`src/OT/Color/COLR/COLR.hh#L2851-L2865`) がヘッダとオフセット範囲のみを検査し、個別グリフのグラフ循環と深度の検証は描画中に `hb_paint_context_t` (`COLR.hh#L84-L89`) 上で実行する。
循環検出にはヒープ確保を伴わない Floyd の亀と兎ポインタ方式 `hb_decycler_t` (`src/hb-decycler.hh#L87-L120`) をスタック上の `hb_decycler_node_t` で構成し、深度制限 `depth_left` と辺数制限 `edge_count` および `budget` は `hb_paint_context_t::recurse` (`COLR.hh#L3315-L3322`) で訪問ノードごとに O(1) で更新する。
さらに、`PaintGlyph` (`COLR.hh#L3325-L3340`) は単色塗りつぶしのみの子要素を `fill_glyph` へ短絡し、バウンディングボックス取得用の `hb_colr_scratch_t` も `COLR::accelerator_t::cached_scratch` (`COLR.hh#L2672-L2697`) で CAS ベースの lock-free 再利用を行っている。

一方、`sofel` はカラーグリフを描画するたびに `COLR` テーブル全体の再検証を走らせている。
具体的には、[colr_raster.rs#L134](../../../../crates/sofel-glyph-render/src/colr_raster.rs#L134) が毎グリフ `sofel_color::Scratch::default()` を新規生成して [paint_colr](../../../../crates/sofel-color/src/paint.rs#L129) へ渡しているため、[Scratch::v1_fits](../../../../crates/sofel-color/src/lib.rs#L93) が毎回未評価状態 (`None`) から始まる。
その結果、[Colr::v1_fits](../../../../crates/sofel-read/src/colr.rs#L1088) が対象外のベースグリフやレイヤー記録を含むテーブル全要素を描画のたびに走査し、`colrv1` 単体計測で `47.350` 倍の速度差 (`1834.248` vs `38.738 us/ch`) を生んでいた。

## TrueType tricky フォント判定の保持単位

FreeType は TrueType の tricky フォント判定を Face 初期化時の 1 回だけに限定し、以後はビットフラグ参照のみで完了させている。
具体的には、`tt_face_init` (`src/truetype/ttobjs.c#L716-L719`) の中で `tt_check_trickyness` (`ttobjs.c#L541-L567`) を 1 度だけ実行し、ファミリー名一覧および `cvt` / `fpgm` / `prep` テーブル長とチェックサムを照合した結果を `ttface->face_flags` の `FT_FACE_FLAG_TRICKY` ビットに格納する。
その後はネイティブヒンタ (`src/truetype/ttgload.c#L2313`) もドライバも `FT_IS_TRICKY` マクロでこのフラグを参照するだけである。

対照的に、`sofel` はヒント付きグリフを描画するたびに `sfnt` の `name` テーブルを走査している。
[tt_policy::tricky](../../../../crates/sofel-outline/src/tt_policy.rs#L125) が [tt_hint.rs#L633](../../../../crates/sofel-outline/src/tt_hint.rs#L633) と [autofit/mod.rs#L837](../../../../crates/sofel-outline/src/autofit/mod.rs#L837) の双方から毎グリフ呼ばれ、さらに下位の `ascii_name` ヘルパーが `name` レコード全件を線形走査して `Vec<u8>` を確保する構造となっている。
この違いだけで、`sofel` 混合モード全体の CPU 時間の約 `10` から `11%` に相当する `3.0` から `3.5 us/ch` の差が生じていた。

## TrueType ネイティブヒンティングの VM と作業領域再利用

FreeType のネイティブヒンティングが高速かつ一時確保を抑えられている最大の理由は、バイトコード VM とサイズ状態および輪郭バッファの寿命分離である。
FreeType はサイズ単位で初回のみ `tt_size_init_bytecode` (`src/truetype/ttobjs.c#L1094-L1184`) を実行し、`TT_ExecContext`、`FDefs` と `IDefs` の連結配列 (`L1117-L1120`)、`stack` と `storage` と `cvt` をまとめた単一の連続配列 (`L1148-L1150`)、および `size->twilight` (`L1160`) をまとめて確保したうえで `fpgm` を一度だけ実行して `size->bytecode_ready` に記録する。
また `prep` も初回またはレンダーモード変更時のみ実行して `size->cvt_ready` にキャッシュし (`src/truetype/ttgload.c#L2280-L2285`)、各グリフのロード時には `TT_Load_Context` (`src/truetype/ttinterp.c#L276-L300`) が既存の `exec->stack` 上でポインタを付け替えるだけで再確保しない。
さらに輪郭点群も、スロット寿命の `FT_GlyphLoader` が `FT_GlyphLoader_Rewind` (`src/base/ftgloadr.c#L87-L99`) で要素数だけをゼロに戻して 1.5 倍成長済みバッファを維持し (`ftgloadr.c#L205-L261`)、`tt_prepare_zone` (`ttgload.c#L764-L777`) がそれを仮想マシンの通常ゾーン (`zone1`) として直接参照するため、グリフ命令 `exec->glyphIns` 以外のアロケーションが抑えられている。

一方、`sofel` はネイティブヒントを実行するたびに VM の生成と複数回の構造体複製を繰り返している。
[lib.rs#L959](../../../../crates/sofel-outline/src/lib.rs#L959) から毎グリフ呼ばれる [Interpreter::native](../../../../crates/sofel-outline/src/tt_hint.rs#L514) 配下の [prepare_programs](../../../../crates/sofel-outline/src/tt_hint.rs#L673-L704) は、毎回新規に `Self::new` (`functions` と `instructions` の `BTreeMap` ほか) を確保したのち `vm.clone()` を作って `fpgm` と `prep` を再実行している。
そのうえで [hint_outline](../../../../crates/sofel-outline/src/tt_hint.rs#L561-L584) が `points: Vec<HintPoint>` を `.collect()` し、直後の [execute_glyph](../../../../crates/sofel-outline/src/tt_hint.rs#L743-L779) がもう一度 `self.clone()` で `BTreeMap<_, Rc<[u8]>>` ごと複製し、`Vec::new()` の新しいスタックで `execute_frame` を実行する。
これが `sofel_mixed_cached` で `tt_hint::hint_outline` (`210.48 MB`) と `execute_frame` (`65.85 MB`) を中心に計 `276 MB` 超の一時確保を生んだ直接の原因である。

## 自動ヒンティングと Unicode マッピングの構築頻度

FreeType の自動ヒンタ (`src/autofit/`) は、フォント全体の Unicode マッピングを単一割り当てでキャッシュし、個別グリフの解析を固定長スタック構造体で処理する。
初回ロード時のみ `af_loader_reset` (`src/autofit/afloader.c#L43-L64`) から `af_face_globals_new` (`src/autofit/afglobal.c#L331-L393`) を呼び出し、`AF_FaceGlobalsRec` と全グリフ数分の `glyph_styles` 配列を単一の `FT_QALLOC` で連結確保して `face->autohint.data` に保持する。
同時に `af_face_globals_compute_style_coverage` (`afglobal.c#L131-L327`) が一度だけ `FT_ENCODING_UNICODE` のマップを走査して各グリフの所属文字体系を配列へ確定させるため、2 文字目以降は `globals->glyph_styles[gindex]` (`afglobal.c#L467-L468`) を引くだけで文字体系と遅延生成済み `AF_StyleMetrics` に到達できる。
さらにグリフ単体の解析用構造体 `AF_GlyphHintsRec` と `AF_AxisHintsRec` (`src/autofit/afhints.h#L311-L375`) は 96 個の点、8 個の輪郭、軸あたり 18 個のセグメントと 12 個のエッジを構造体内部の固定長配列に埋め込んでいるため、`af_autofitter_load_glyph` (`src/autofit/afmodule.c#L489-L504`) でスタックに置かれたまま大多数のグリフをヒープ確保なしで解析できる。

これに対し、`sofel` は [AutoHintCache::new](../../../../crates/sofel-outline/src/autofit/mod.rs#L263) を持ちながらも、グリフごとの再構築とクローンが残存している。
まず [autofit::load](../../../../crates/sofel-outline/src/autofit/mod.rs#L854) の `Face::new(outlines)` が毎回 [unicode_subtable](../../../../crates/sofel-outline/src/autofit/mod.rs#L492) を呼んで `Cmap` をパースして `Vec` を生成するため、`sofel_mixed_cached` では 100,000 文字あたり `34.10 MB` (`54,377` 回) の確保が発生した。
加えて [autofit::hint](../../../../crates/sofel-outline/src/autofit/mod.rs#L911-L963) 内で毎回 `metrics.clone()` と `x` / `y` 用 `Vec<i64>` を新規確保し、[load_unscaled](../../../../crates/sofel-outline/src/autofit/mod.rs#L595) でも `Scratch::default()` を毎回新規作成している点が FreeType との差 (`250.58 MB` / 20,000 文字) に現れている。

## ラスタライザと PaintMask および PNG 展開の再利用

HarfBuzz と FreeType はいずれも、スキャンライン作業領域と出力画像バッファの再確保を極小化する設計を採っている。
FreeType のグレースケールラスタライザ `gray_raster_render` (`src/smooth/ftgrays.c#L2044-L2070`) は推定セル数が定数 `FT_MAX_GRAY_POOL` (`FT_RENDER_POOL_SIZE / sizeof( TCell )`、16 KB 既定プール、少なくとも 2,048 B 分) 以下なら C スタック上の `TCell buffer[FT_MAX_GRAY_POOL]` だけを使い、溢れた場合は再確保せずに `gray_convert_glyph` で描画帯域を二分割して同じプールを再利用する。
また HarfBuzz の `hb_raster_draw_t` (`src/hb-raster-draw.cc#L104-L116`, `L1685-L1735`) は `edges`、`row_area`、および `edge_buckets` 内の各行ベクタを `clear()` で容量維持したまま再利用し、`hb_raster_draw_recycle_image()` で返却された `recycled_image` に `resize_dirty()` (`src/hb-raster-image.cc#L530`) を呼んで 1 グリフごとの画像アロケーションを解消している。
同様に `hb_raster_paint_t` (`src/hb-raster-paint.hh#L196-L248`) も `surface_cache` と `clip_cache` をプールし、矩形クリップ時には `hb_raster_clip_t::is_rect` (`src/hb-raster-paint.hh#L44-L46`) によってアルファ配列自体を割り当てない。

`sofel` の通常ラスタライザはキャッシュ時にわずか `170` 回 (`0.56 MB` / 100,000 文字) の確保で動作する優秀な構造を持つ一方、カラー用マスクと PNG 展開のみ再利用経路を持たない。
具体的には [PaintMask::intersect](../../../../crates/sofel-raster/src/paint_mask.rs#L134) がマスク交差ごとに画面全体の `vec![(0i64, 0i64); parent.len()]` を新規確保し、`sofel_color` 計測 (`6,002` 文字集合) で `571.83 MB` (`53.1%`)、混合 100,000 文字でも `151.72 MB` (`16.7%`) を占めた。
さらに `CBDT` と `sbix` の展開でも、`CBDT.hh#L1038-L1058` や `sbix.hh#L119-L138` がサブブロブ参照から一時 PNG デコードバッファを使い回し、FreeType の `Load_SBit_Png` (`src/sfnt/pngshim.c#L67-L130`) が入力コピーなしのストリーム直読と `vector_size(16)` による 4 画素同時の乗算済みアルファ変換を行うのに対し、`sofel` は [sofel_png](../../../../crates/sofel-png/src/lib.rs#L94) と [sofel_inflate](../../../../crates/sofel-inflate/src/blocks.rs#L130) がハフマン木と展開バッファを毎回新規確保していた。

## CFF 解釈とシェイプ計画のアーキテクチャ

HarfBuzz と FreeType が CFF 解析およびシェイプ計画で用いるキャッシュと固定スタック手法は、`sofel` が既に強い領域のメカニズムと一致しつつ、さらなる改善余地を示している。
HarfBuzz は CFF と CFF2 のチャーストリング解釈において固定長配列 `ELEM arrayZ[LIMIT]` を持つ `cff_stack_t` (`src/hb-cff-interp-common.hh#L360-L445`、引数スタック 513 要素、コールスタック 10 要素) をスタックフレームへ埋め込み、CFF2 バリアントのスカラ配列も `cached_scalars_vector` (`src/hb-cff2-interp-cs.hh#L90-L118`) で原子的に再利用する。
FreeType も `CF2_FontRec` を `cff->cf2_instance` にフェイス単位で保持し、`cf2_font_setup` (`src/psaux/psfont.c#L267-L376`) で直前の `subfont`、`ppem`、変換行列、および変異ベクトルと一致するときはブルーゾーンとステムダークニングの再計算を完全に省略する。
シェイプ処理では、HarfBuzz は `hb_shape_plan_t` 内に `hb_ot_map_t` の平滑化配列 `features`、`lookups[2]`、および `stages[2]` (`src/hb-ot-map.hh#L181-L183`) を格納して `face->last_shape_plan` (`src/hb-shape-plan.cc#L570-L609`) に 1 件 MRU キャッシュし、`hb_buffer_t` (`src/hb-buffer.hh#L98-L105`) も呼び出しを跨いで `info` と `pos` 配列を保持する。

今回の実測で `sofel` の未ヒント文字列描画が `10.890 us/ch` と `HB + FT` (`11.956 us/ch`) を速度面で上回り、ヒープ確保量も `132.93 MB` と `HB + FT` (`254.57 MB`) の約半分に収まった事実は、計画キャッシュ後の `sofel_shape` とラスタライザの基本構造がこれらと遜色ない水準にあることを証明している。
残る構造上の差は、未ヒントでもフェイス都度構築時に呼ばれる [Outlines::new](../../../../crates/sofel-outline/src/lib.rs#L578) 内の [Cff::new](../../../../crates/sofel-font/src/cff.rs#L298) 負荷 (`90.472 us/ch`) が大きいため呼び出し側でのキャッシュ依存度が高い点と、上記のカラーおよびヒンティング領域に未再利用の一時確保が集中している点にある。

## まとめと改善効果の整理

| 対象領域 | HarfBuzz と FreeType の高速化手法 | `sofel` 側の現状と要因 | 改善時に期待される効果 |
| --- | --- | --- | --- |
| `COLRv1` 検証 | 描画時のスタック `hb_decycler_t` と `depth_left` で O(訪問ノード) 検査 | `Scratch::default()` 毎文字生成により [v1_fits](../../../../crates/sofel-read/src/colr.rs#L1088) が毎回全走査 | 混合 CPU 約 `23` から `25%` 削減、`colrv1` 単体の最大 `47x` 差を解消 |
| `tricky` 判定 | `tt_face_init` で 1 回計算し `FT_FACE_FLAG_TRICKY` にキャッシュ | [tt_policy::tricky](../../../../crates/sofel-outline/src/tt_policy.rs#L125) が毎グリフ `name` テーブルを線形走査 | 混合 CPU 約 `10` から `11%` 削減、ヒント単体 `35` から `40%` 削減 |
| TrueType VM | `TT_Size` に配列と `fpgm` を保持、`TT_Load_Context` で再利用 | [prepare_programs](../../../../crates/sofel-outline/src/tt_hint.rs#L673) と `execute_glyph` が毎文字 `fpgm`、`BTreeMap`、`HintPoint` を確保 | 混合ヒープ確保から `276 MB` 規模の `tt_hint` 割り当てを大幅削減 |
| 自動ヒンタ | `AF_FaceGlobalsRec` で Unicode マップ保持、固定配列スタック利用 | [unicode_subtable](../../../../crates/sofel-outline/src/autofit/mod.rs#L492)、`metrics.clone()`、`x` と `y` を毎文字確保 | 混合ヒープ確保 `34 MB` (`54,377` 回) 超の削減と前処理高速化 |
| カラーと PNG | プール再利用 (`surface_cache` / `clip_cache`)、矩形短絡、ストリーム直読 | [PaintMask::intersect](../../../../crates/sofel-raster/src/paint_mask.rs#L134) と PNG/inflate が都度 `Vec` 確保 | 混合ヒープ確保から `216 MB` 超 (`color` 単体は `900 MB` 超) を削減 |
