# HarfBuzz と FreeType に 2 倍の差（`0.5x` 以下）をつけるための設計調査（2026-12-18）

## 概要

本調査の問いは、現在の `sofel`（`c58632aa`）を HarfBuzz `3df40d9b` と FreeType `37515cf5` に追いつかせる（`1.0x`）だけでなく、両者に対して **`0.50x` 以下（2 倍以上の速度差）** で勝つにはどの構造差を突くべきかである。

[直近のベンチマーク記録](2026-12-18-post-adr0252-bench/raw/bench-post-adr0252.tsv) を見ると、すでに静的 `advance`（`0.03x` から `0.21x`）、サブセット前処理の `preprocess`（`0.004x` から `0.19x`）、`RobotoFlex` の `raster 96px`（FreeType 比 `0.42x`、CI macOS `0.43x`）などは `0.50x` 以下に達している。
これらで圧勝できた理由は、`sofel` が事前展開済みの密配列と静的ディスパッチを持ち、FreeType や HarfBuzz が ABI 互換や汎用性のために通る仮想関数テーブルと毎回の再計算を省けた点にある。

したがって、シェーピング、サブセット、カラー描画、ラスタライズ、アウトライン、およびヒンティングでも `0.50x` 以下へ引き離すには、HarfBuzz と FreeType が構造上捨てられない「C と C++ の設計制約」を逆手に取る必要がある。
具体的には、ゼロコピー逐次パース前提の HarfBuzz に対して「事前コンパイル済みのネイティブ配列と DFA と SoA バッファ」で勝ち、リスト管理とコールバック前提の FreeType に対して「中間バッファなしの 1 パス直書きと密セル SIMD 走査」で勝つ構成が鍵になる。

ただし、1 フォント 1 回限りの初回呼び出し、TrueType バイトコード VM 単体の命令実行、およびメモリ帯域が支配する極小グリフでは、`0.50x` 以下の差をつける物理的な限界が残る。

また、本報告で示す `0.50x` 以下の達成見込みはすべて実装前の設計仮説であり、プロトタイプごとの実測検証を要する。

## 範囲と方法

対象リビジョンは `main`（`c58632aa`、実装コードは `fc6a7684` 以降で同一）である。
一次資料として、`target/testdata/harfbuzz/src/`（`3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`）、`target/testdata/freetype/src/`（`37515cf56ba3349656049edbed89ffc6f6466f2d`）、[ベンチマーク生ログ](2026-12-18-post-adr0252-bench/raw/bench-post-adr0252.tsv)、および `sofel` 各クレートの実装を照合した。

まず、HarfBuzz と FreeType が公開 API 互換、メモリ制約、ゼロコピー前提のために払い続けている構造的オーバーヘッドをコード行レベルで抽出した。
次に、そのオーバーヘッドを持たない `sofel` の「前処理あり（`Prepared` / `ShapePlan` / `Outlines` / `Instance`）の連続処理パス」で、どこまで `0.50x` 以下を狙えるかを設計面から切り分けた。

```mermaid
flowchart LR
  subgraph Ceil["HB / FT が構造上捨てられない制約 (実コード観測)"]
    HB["HarfBuzz: mmap直読み + 512B極小キャッシュ\n+ 20B AoSバッファ + C仮想テーブル + 再帰集合閉包"]
    FT["FreeType: FT_Load_Glyph仮想呼出 + セル単方向リスト\n+ プール超過時再分解 + 点ごと関数ポインタ分解"]
  end
  subgraph Win["sofel が 0.5x 以下へ引き離す武器 (仮説)"]
    W1["AOT ネイティブ配列 + DFA + SoA+SIMD (Shape)"]
    W2["CSR 依存DAG + ビットBFS + 単一アリーナ (Subset)"]
    W3["コマンド直書き + L1密セルSIMD (Raster / Outline)"]
    W4["命令テープ + 静的ジェネリック + 事前ベイク (Color / Var)"]
  end
  HB --> W1
  HB --> W2
  HB --> W4
  FT --> W3
```

## 現状と `0.5x` 到達可能性の一覧

主要領域ごとに、現在の位置づけ、相手ライブラリの越えられない壁、および `sofel` が `0.50x` 以下を狙うための決め手をまとめる。

| 領域 | 現状（`fc6a7684`） | HB や FT 側の構造制約 | `sofel` で `0.5x` 以下を狙う決め手 | `0.5x` 到達見込みと前提 |
| --- | --- | --- | --- | --- |
| 静的 `advance` と `location` 参照 | `0.03x`〜`0.34x`（静的 `advance`） | `hb_font_funcs_t` 仮想呼び出しと座標ごとのキャッシュ参照 | 達成済み（平坦 `hmtx` 配列と事前評価済みキャッシュ） | 達成済み |
| `CBDT` と `COLRv0` 描画 | `0.636x` HB（`CBDT`）、`0.653x` HB（`COLRv0`） | テーブル参照の関数間接呼び出しと矩形コピーの非一括化 | `ColorTables` 共有と逆乗算除算の固定小数点 SIMD 化 | 高（連続描画で達成見込み、仮説） |
| `shaping`（連続テキスト） | HB 比幾何平均 `2.08x`（最大 `5.37x`） | ゼロコピー大端テーブル二分探索、20B AoS、段階 `pause` と `unsafe_to_concat` | AOT ネイティブ配列化、文脈 DFA、SoA バッファ、SIMD 適用判定、軽量高速モード | 高（`Prepared`/`ShapePlan` 共有前提、仮説） |
| `subset`（`Prepared` と非準備） | `Prepared`: `SourceHanSans` `1.08x`〜`1.17x`（CI `1.02x`〜`1.13x`）、`NotoNastaliqUrdu-Bold` `1.15x`〜`2.52x`。非準備 `Urdu 64`: `7.68x`〜`8.60x`（CI `7.08x`〜`8.34x`） | 再帰クロージャ（`hb_map_t`）、グリフ単位 `hb_malloc` と `gvar` 全再エンコード | `Prepared` 時の CSR 依存 DAG 化、ビット BFS 閉包、単一アリーナ出力、リロケータブル CFF IR | 極めて高（`Prepared` の事前構築を許容する運用、仮説） |
| `COLRv1`（描画と境界と判定） | 混在 `47.1x`、単体 `1.67x`〜`1.78x`（CI `1.79x`〜`2.20x`）、`format` `28.0x` | `hb_paint_funcs_t` 仮想呼び出しと都度 `hb_decycler_t` と `ItemVariationStore` 評価 | サイクル検証済みフラット命令テープ化と静的ジェネリック `Painter`、事前開済みハンドル共有 | 高（キャッシュ共有と命令テープ化、仮説） |
| `raster`（中から大サイズと複合） | FT 比幾何平均 `1.00x`（`96px` は `0.42x`〜`0.87x`） | リンクリスト `TCell` 挿入、プール超過時のバンド半減再分解、`FT_Span` 経由合成 | `commands` 配列バイパスによる L1 密セル直書きと `sweep_row` および `PaintMask` の SIMD 化 | 条件付き（中大グリフと重複合成は高、極小 12px は限界、仮説） |
| `outline`（可変と CFF と静的） | 静的 FT `0.58x`〜`0.98x`、可変と CFF は `2.4x`〜`5.4x` | `FT_Load_Glyph` 仮想枠、2 回ヘッダ開閉、点ごと関数ポインタ、毎回 `gvar` 再確保 | 非ヒント経路の `Scratch` 中間保存廃止による 1 パス直書き、CFF 1 回走査、`PreparedLocation` キャッシュ | 高（可変と CFF で大幅逆転、静的は `1` パスで 0.5x 近辺、仮説） |
| `native_hint` と `autofit` | `native_hint` `0.58x`〜`0.81x`、`hint_auto` `0.91x`〜`1.01x` | `TT_RunIns` の 256 分岐 switch と毎回ロード判定、`af_glyph_hints_reload` の再構築 | `fpgm` 事前展開フラット IR、`BTreeMap` 廃止、`autofit` 3 重配列コピーと `Vec::insert` 排除 | 中（`autofit` と前後合算では狙えるが VM 単体は物理限界、仮説） |

## 詳細：HarfBuzz の構造的弱点を突く 2 倍差設計

### 1. シェーピング（AOT 平坦化、文脈 DFA、SoA バッファ、軽量ディスパッチ）

HarfBuzz がゼロコピー読みを維持するために払っている代償を、`sofel-shape` の前処理モデルで完全に逆転できる見込みがある（仮説）。
HarfBuzz は `hb_ot_layout_mapping_cache_t`（`hb-ot-layout-common.hh:40`、サブテーブル当たり 512 バイト）の外では毎回ビッグエンディアンの二分探索を行い、`OT/Layout/GPOS/PairPosFormat2.hh:252-269` や `ChainRuleSetOf::apply`（`hb-ot-layout-gsubgpos.hh:4951-5050`）でも大端配列を直接辿る。
さらに `hb-buffer.hh:38-39,102-104` が 20 バイトの AoS 構造体 `hb_glyph_info_t` を保持し、`hb-ot-layout.cc:2069-2131` が段階ごとの `pause_func` と `update_digest()` を実行し、`skipping_iterator_t` が毎要素 `unsafe_to_break` と `unsafe_to_concat` を追跡する。

これに対し、`sofel` が HarfBuzz に 2 倍の差をつける設計は次の 3 本柱になる。

- **事前コンパイル済みネイティブ配列と文脈 DFA**: `ShapePlan` 構築時に `Coverage`、`ClassDef`、`PairSet`、`GDEF` ビットページをすべてネイティブエンディアンの密配列またはハッシュなし直引きテーブルへ展開し、さらに `Gulzar` のような長い `ChainRuleSet` 列を接頭辞トライまたは DFA 状態遷移へコンパイルして線形ルール照合を消す。
- **SoA バッファと SIMD 適用走査**: [Info](../../crates/sofel-shape/src/buffer.rs#L181) の 28 バイト AoS 構造（`Buffer` は [buffer.rs#L458](../../crates/sofel-shape/src/buffer.rs#L458)）を `codepoint`、`mask`、`glyph_props`、`syllable` の 1D 配列群（SoA）へ分離し、`set_unicode_props_all` と各ルックアップの対象グリフ検出を 16 から 32 グリフ単位の SIMD で一括処理する。
- **コールバックと `unsafe_to_concat` なしの既定高速パス**: サブセット連携用のブレークポイント記録（`unsafe_to_concat`）やデバッグ通知（`messaging`）および動的 `SubFont` クロージャを呼ばない専用生成経路を静的ディスパッチで用意し、毎グリフの条件分岐を除く。

### 2. サブセット（CSR 依存 DAG と単一出力アリーナ）

`sofel-subset` の `Prepared` モデル（[prepared.rs](../../crates/sofel-subset/src/prepared.rs#L38-L132)）を徹底すると、オンデマンド再帰型の `hb-subset` に対して 2 倍以上の差をつけられる見込みがある（仮説）。
HarfBuzz はサブセット呼び出しのたびに `hb-subset-plan.cc:243-371` で `hb_map_t` や `hb_set_t` を構築し、`hb_closure_context_t`（`hb-ot-layout-gsubgpos.hh:68-203`）が `done_lookups_glyph_count` と `done_lookups_glyph_set` をヒープ管理しながら `OT/glyf/glyf.hh:93-170` や `hb-ot-var-gvar-table.hh:92-140` をグリフ単位の `hb_malloc` で再解釈する。

これに対して `sofel` は、事前準備の段階でフォント全体の「文字からグリフ、GSUB 文脈閉包、複合 `glyf`、および `COLR` レイヤまでの依存グラフ」を CSR 形式の隣接配列として構築しておける。
そうすれば、実際のサブセット呼び出し時にはテーブルの構文解析も [context.rs](../../crates/sofel-subset/src/layout/context.rs#L406-L447) のルール走査も [Closure](../../crates/sofel-subset/src/layout/closure.rs#L17-L27) の `BTreeMap` も一切通らず、密なビットセット上の BFS だけで閉包が完了する。
さらに出力生成でも、`Prepared` にリロケータブルな CFF 命令列（サブルーチン参照位置と SID 位置を記録済み）を持たせ、単一の出力アリーナへ一括書き出しすれば、`NotoNastaliqUrdu` を含む全フォントで HarfBuzz の 2 倍以上の速度が見込める（仮説）。

### 3. カラー描画と可変メトリクス（命令テープ化、静的ジェネリック、事前ベイク）

HarfBuzz のカラーと可変計算が遅れる主因は、毎回の構造デコードと仮想関数呼び出しにある。
HarfBuzz は `OT/Color/COLR/COLR.hh:2577-2627` で C の仮想テーブル `hb_paint_funcs_t` 越しに再帰サイクル検査 `hb_decycler_t` と `ItemVariationStore` デルタ評価を毎回行い、`hb-ot-cff1-table.hh` や `OT/glyf/Glyph.hh` でもメトリクスと境界ごとにスタック解釈や全点展開を走る。

そのため `sofel` 側で次の設計を採れば、HarfBuzz に対して決定的な差をつけられる（仮説）。

- **サイクル検証済み `COLR` 命令テープと静的ジェネリック描画**: 顔の準備段階で `COLRv1` グラフをサイクル検査済みの連続バイトコード（`Op` スライス）へ直列化し、[v1::paint](../../crates/sofel-color/src/v1.rs#L525-L580) の 2 回走査とノード単位の大端復号とトレイトオブジェクトの間接呼び出しを廃する。
- **`Instance` 単位の可変デルタ事前ベイク**: 軸座標が決まった `Instance`（または座標キャッシュ）生成時に `HVAR` と `COLR` の変動スカラーを事前評価し、よく使われるグリフの境界とアドバンスをフラット配列へベイクするか、複数リージョン積和を SIMD で一括計算する。

## 詳細：FreeType の構造的弱点を突く 2 倍差設計

### 1. ラスタライズ（中間コマンド廃止と L1 密セル直書き SIMD）

FreeType のアンチエイリアスラスタライザ（`smooth/ftgrays.c`、`smooth/ftsmooth.c`）はメモリ節約設計ゆえの大きな足枷を抱えている。
`ftgrays.c:575-631` の `gray_set_cell` はすべてのセルを単方向連結リスト（`TCell`）へ線形探索で挿入し、`FT_MAX_GRAY_POOL` を超えると `gray_convert_glyph`（`1884-1956`）がバンド幅を半減させて `FT_Outline_Decompose` ごと全曲線を再平坦化する。
また、`ft_smooth_raster_overlap`（`ftsmooth.c:470-557`）も全点を 4 倍座標へ変換した上で 16 ビット `FT_Span` 経由の別合成を行う。

一方、[sofel-raster](../../crates/sofel-raster/src/lib.rs#L168-L191) はすでに L1 に収まる 64 KiB の密セル配列とビットマスク走査（[sweep_row](../../crates/sofel-raster/src/lib.rs#L1598-L1651)）を持つため、構造的には FreeType より有利な位置にいる。
それにもかかわらず静的ラスタの幾何平均が `1.00x`（`RobotoFlex 96px` のみ `0.42x`）に留まるのは、いったん全輪郭を `commands: Vec<Command>` に溜めて `control_box` を走査してからエッジ生成し、1 セル更新ごとに境界検査とビット更新を行い、最後の [sweep_row](../../crates/sofel-raster/src/lib.rs#L1598-L1651) でクロージャ `put` を介したスカラー集計を実行しているためである。

したがって、`commands` 中間配列を廃して輪郭を受け取りながら L1 密セル配列へ直接書き込み、事前検査したバンド範囲では境界検査を省き、`sweep_row` の prefix-sum と 4x4 畳み込みと [PaintMask::intersect の合成ループ](../../crates/sofel-raster/src/paint_mask.rs#L218-L230) を SIMD 化（加えて `touched` 行範囲外のゼロクリア省略）すれば、中サイズから大サイズのラスタおよび重なり合成で FreeType の 2 倍速を狙える（仮説）。

### 2. アウトライン分解（`1` パス直描きとキャッシュ）

FreeType の `FT_Load_Glyph`（`ftobjs.c:911-1200`）はドライバ仮想テーブルとスロット検証を通った後、`TT_Load_Glyph` がフレームを 2 回開閉し、複合再帰のたびにヒープ割り当てを行い、`cf2_getGlyphOutline`（`psfont.c:486-560`）は巻き方向が逆のときに文字ストリーム全体を再解釈する。
また、`FT_Outline_Decompose`（`ftoutln.c:43-319`）も点ごとに関数ポインタを呼び出す。

対して現在の `sofel` も、[Outlines::draw](../../crates/sofel-outline/src/lib.rs#L809-L827) がいったん `Scratch` に全点を溜めてから `Scratch::decompose` を呼ぶ 2 パス構成であり、[load_cff_with_blend](../../crates/sofel-outline/src/cff.rs#L262-L335) も逆巻き時に再デコードする点で FreeType と同じ負担を背負っている。
そのため、非ヒンティング時の `Outlines::draw` をテーブル読取から `Pen` やラスタ直書きへ直結する 1 パス設計に改め、CFF の逆巻き時は 1 パス目で保持した点列の向き反転で済ませ、`gvar` の `O(P * C)` 走査とタプル確保を除けば、可変だけでなく静的アウトラインでも FreeType に大きく差をつけられる（仮説）。

### 3. TrueType ヒンティングとオートヒンティング（事前変換 IR と配列一本化）

`native_hint_v40` はすでに `NativeSizeCache`（[tt_prepared.rs](../../crates/sofel-outline/src/tt_prepared.rs#L30-L53)）による `fpgm` と `prep` の共有で FreeType 比 `0.58x` から `0.81x` に達している。
一方、[tt_hint.rs](../../crates/sofel-outline/src/tt_hint.rs#L1081-L1125) はグリフごとに状態とポイントを丸ごとコピーする `reset_work` を走らせ、命令デコード時も `BTreeMap` ベースの関数検索を引いている。
また [autofit](../../crates/sofel-outline/src/autofit/mod.rs#L1252-L1278) では、`Scratch::points`、`x`/`y` の `Vec<i64>`、`HintPoint`、`Scratch::points` という 3 重の座標配列コピーと、[Axis::new_edge](../../crates/sofel-outline/src/autofit/hints.rs#L271-L289) の線形 `Vec::insert` が発生している。

これらから、`fpgm` の関数本体を即値展開済みのフラット中間表現へ事前コンパイルして `BTreeMap` と `reset_work` コピーを削り、`autofit` の中間コピーと `Vec::insert` をなくせば、`hint_auto` と前後処理を含むネイティブヒンティング全体はさらに大幅な短縮を見込める（仮説）。

## 物理的限界と `0.5x` 達成のための前提条件

以上の設計を採っても、次の 3 領域だけは物理的あるいは仕様上の理由から HarfBuzz と FreeType に対して常に `0.50x` 以下へすることは難しい。

- **TrueType バイトコード VM 単体の実行時間**: TrueType 命令は動的分岐（`IF`、`JMPR`）とスタック副作用を持つチューリング完全な逐次 VM であり、C 版 FreeType の `ttinterp.c` もテーブル駆動で高度に最適化されているため、VM 命令実行単体では 2 倍差に届かない場合がある。
- **極小サイズ（`12px` 前後）の単一文字ラスタライズ**: FreeType の `ftgrays.c` がスタック上の小さな固定配列に収まる範囲では、演算量よりもメモリ読み書きと命令長が律速となり、SIMD や密セル配列による差がつきにくい。
- **前処理投資を回収できない「1 フォント 1 回限り」の単発実行**: 事前展開（AOT フラット化、CSR DAG、`COLR` 命令テープ）は作成コストを要するため、フォントあたり数十文字から数千文字以上を連続処理するか、プランや準備済みデータを保持して再利用する呼び出し形態（`ktav` の長寿命キャッシュ運用など）でのみ `0.50x` 以下が成立する。

それでも、`sofel` は `#![no_std]` と `#![forbid(unsafe_code)]` を保ったまま、HarfBuzz の「ゼロコピー mmap と C ABI」および FreeType の「連結リストセルと汎用スロット」という構造的制約の外側に立てる。
すなわち、`sofel` 独自の価値である事前コンパイル型データ表現、SoA バッファ、および L1 密セル SIMD パイプラインへ舵を切ることで、主要ワークロード全般で HarfBuzz と FreeType に 2 倍以上の速度差をつける設計が可能である（仮説）。

## 参考文献

- [P1] 直近のベンチマーク記録と分析：`docs/research/2026-12-18-post-adr0252-bench-and-speedups.md`、`docs/research/2026-12-18-post-adr0252-bench/chart-vs-hb-ft-ratios.png`（CI ランナー実行 https://github.com/tett23/sofel/actions/runs/50100286502 ）、`docs/research/2026-12-18-sofel-2x-speedup-investigation.md`、および `docs/research/2026-12-18-post-adr0252-bench/raw/bench-post-adr0252.tsv`（コミット `fc6a7684`、`c58632aa`、2026-12-18 参照）。
- [P2] HarfBuzz 一次ソース（`3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`）：`target/testdata/harfbuzz/src/` の `hb-ot-layout-gsubgpos.hh`、`hb-ot-layout-common.hh`、`hb-ot-layout.cc`、`hb-buffer.hh`、`hb-subset-plan.cc`、`hb-subset-cff1.cc`、`hb-ot-cff1-table.hh`、`hb-ot-var-gvar-table.hh`、`OT/glyf/glyf.hh`、`OT/glyf/Glyph.hh`、`OT/Layout/GPOS/PairPosFormat2.hh`、`OT/Color/COLR/COLR.hh`（2026-12-18 参照）。
- [P3] FreeType 一次ソース（`37515cf56ba3349656049edbed89ffc6f6466f2d`）：`target/testdata/freetype/src/` の `smooth/ftgrays.c`、`smooth/ftsmooth.c`、`base/ftobjs.c`、`base/ftgloadr.c`、`base/ftoutln.c`、`truetype/ttgload.c`、`truetype/ttgxvar.c`、`truetype/ttinterp.c`、`autofit/afloader.c`、`autofit/aflatin.c`、`psaux/psfont.c`（2026-12-18 参照）。
- [P4] `sofel` 実装ソース（`c58632aa`）：`crates/sofel-raster/src/{lib.rs,paint_mask.rs}`、`crates/sofel-outline/src/{lib.rs,cff.rs,tt_hint.rs,tt_prepared.rs,autofit/mod.rs,autofit/hints.rs}`、`crates/sofel-shape/src/{buffer.rs,layout/mod.rs}`、`crates/sofel-subset/src/{prepared.rs,plan.rs,layout/context.rs,layout/closure.rs}`、`crates/sofel-color/src/v1.rs`（2026-12-18 参照）。
