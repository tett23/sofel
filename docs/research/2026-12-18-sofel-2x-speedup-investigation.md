# `sofel` をさらに 2 倍高速化するための構造調査（2026-12-18）

## 概要

本調査の問いは、一連の高速化（[ADR 0242](../adr/0242-include-nested-lookups-in-prepared-chain-rules.md) から [ADR 0252](../adr/0252-fast-validation-charstring-check-and-selective-layout-accel.md) まで）が完了した現在の `sofel`（`fd196ba9`、実装コードは `fc6a7684` と同一）を、単発の局所修正を超えて全体としてさらに 2 倍以上速く動かすためにどこをどう変えるべきかである。

[直近ベンチマークの生 TSV](2026-12-18-post-adr0252-bench/raw/bench-post-adr0252.tsv)（全 387 項目）と HarfBuzz `3df40d9b` および FreeType `37515cf5` の実ソースを突き合わせた結果、静的 `advance`（`0.03x`〜`0.21x`）、`CBDT`（`0.636x`）、`COLRv0`（`0.653x`）、および静的 `raster`（FreeType 幾何平均 `1.00x`）はすでに同等以上の水準に達していることが分かった。
一方で、主要 5 領域である `shaping`（HarfBuzz 比幾何平均 `2.08x`、`Gulzar` `4.46x`〜`4.50x`、`Roboto` `3.04x`〜`3.79x`、`Duployan` `2.45x`）、可変および CFF `outline` と可変 `advance`（`2.44x`〜`5.43x`）、`subset` レイアウト閉包（`NotoNastaliqUrdu` 64 文字 `8.60x`、CI `7.08x`〜`8.34x`）、複数フォント混在 `COLRv1` とカラー判定（`47.115x` と `28.00x`）、および `first shaping`（最大 `6.76x`）には 2 倍以上の遅延を生む明確な構造差が存在する。

したがって、`sofel` 全体を 2 倍速く動かすには、既存プロファイルの小さな割り当てを削る段階から進み、2 文字目 `digest`、O(1) の `GDEF` ビットページとクラスキャッシュ、`gvar` の $O(P \times C)$ 走査とタプル単位確保の排除、CFF と `HVAR` と `COLR` の事前解決済みアクセラレータ、`ShapePlan` のルックアップ単位遅延構築を導入する必要がある。
他方で、これらの改善を行った場合の実測倍率と `NotoNastaliqUrdu` 64 文字サブセットの CPU 割合は、実装前のため未確認である。

## 範囲と方法

調査対象のリビジョンは `main`（`fd196ba9`、計測対象のベンチマーク数値は `fc6a7684` で採取済みでありコード変更は文書のみ）である。
比較対象の一次資料として、`target/testdata/harfbuzz/src/`（`3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`）および [ベンチマーク集計結果](2026-12-18-post-adr0252-bench-and-speedups.md) とその [生データ群](2026-12-18-post-adr0252-bench/raw/)、ならびに `sofel` の各クレートソースコードを用いた。

まず、全 387 項目の `bench-post-adr0252.tsv` を操作カテゴリ別に集計し、幾何平均および `2.0x` 以上遅れている項目数から、2 倍化の対象となる支配的領域を抽出した。
次に、抽出した領域ごとに `sofel` と HarfBuzz の該当実装を行単位で対照し、なぜ 2 倍から 47 倍の差がつくのかをデータ構造とアルゴリズムのレベルで特定した。

```mermaid
flowchart LR
  subgraph Obs["観測済みベンチマークとプロファイル (fc6a7684)"]
    S["shaping: HB幾何平均 2.08x\n(Roboto 3.6-5.0x / Gulzar 4.2-5.4x / Duployan 2.2-2.9x)"]
    O["可変や CFF の outline と advance: 2.4-5.4x"]
    C["COLRv1混在 47.1x / color_format 5.8x"]
    U["subset closure: Urdu64 7.1-8.3x"]
    F["first_shaping: 最大 6.8x"]
  end
  subgraph Hyp["2倍以上高速化するための構造レバー (実装前、仮説)"]
    L1["レバー1: digest_second + GDEF O(1) + 遅延Plan"]
    L2["レバー2: gvar O(P)化 & スクラッチ化 + CFF/HVARキャッシュ"]
    L3["レバー3: colr_fits 多エントリ化 + 1回walk + Faceキャッシュ"]
    L4["レバー4: ゼロ確保規則走査 + BitSet増分pop"]
  end
  S --> L1
  F --> L1
  O --> L2
  C --> L3
  U --> L4
```

## 全ベンチマークにおける 2 倍化の余地

全 387 項目のカテゴリ別集計から、2 倍以上高速化すべき主戦場と、すでに単体では限界に近い領域がはっきり分かれた。

| カテゴリ | 項目数 | HB 比 幾何平均 | HB 比 2.0x 以上 | FT 比 幾何平均 | FT 比 2.0x 以上 | 2 倍高速化の判定と主因 |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| `color_format` | 9 | 5.76x | 9 / 9 | - | 0 / 0 | 大幅短縮可（キャッシュなし、重複テーブル探索） |
| `color_extents` | 9 | 2.16x | 6 / 9 | - | 0 / 0 | 大幅短縮可（毎回 `GlyphScratch` 初期化、2 回 walk） |
| `shaping` | 22 | 2.08x | 10 / 22 | - | 0 / 0 | 大幅短縮可（2 文字目棄却欠如、BE 逐次検索） |
| `outline` | 46 | 1.75x | 11 / 24 | 1.23x | 4 / 37 | 可変と CFF のみ 2〜5 倍短縮可（静的 TTF は互角） |
| `colr_paint_raster` | 15 | 1.71x | 1 / 6 | 1.56x | 5 / 11 | 混在 `COLRv1`（`47.1x`）で 10 倍以上短縮可 |
| `subset` | 72 | 1.70x | 21 / 72 | - | 0 / 0 | 複雑スクリプト閉包で 2〜8 倍短縮可 |
| `first_shaping` | 21 | 1.30x | 7 / 21 | - | 0 / 0 | 初回準備で 2〜6 倍短縮可（遅延構築で対応） |
| `location` | 6 | 0.86x | 3 / 6 | 2.98x | 3 / 6 | 参照ありは既に優位、単体 `Location::new` は残差 |
| `raster` | 39 | - | 0 / 0 | 1.00x | 1 / 39 | 単体では FT 同等、`AdobeVF 12px`（`2.12x`）のみ可変 CFF が主因 |
| `advance`（全体） | 21 | 0.20x | 2 / 21 | 0.14x | 1 / 21 | 静的フォントは既に 5〜30 倍速、可変 `SourceSerif` のみ `3.8x`〜`5.4x` |

上記のとおり、すでに FreeType や HarfBuzz を上回る静的 `advance`、`raster`、`CBDT`、および `COLRv0` をさらに 2 倍にするのは難しい。
これに対し、比較対象より `1.7x` から `5.8x`（混在 `COLRv1` は `47.1x`）遅い 5 つの基幹領域は原因が明確なため、2 倍以上の高速化を狙える（仮説）。

## 詳細：2 倍以上の差を生む構造要因と対策

### 1. シェーピング（`shaping` 幾何平均 `2.08x`、`first_shaping` 最大 `6.76x`）

`sofel-shape` が標準ラテン（`Roboto` `3.04x`〜`3.79x`、CI `3.60x`〜`5.03x`）でも HarfBuzz より遅い最大の理由は、2 文字目の事前棄却と O(1) ルックアップキャッシュの不足である。
HarfBuzz はルックアップ単位の 2 文字目マスク `digest_second`（`hb-ot-layout-gsubgpos.hh`、`hb-ot-layout.cc`）を持ち、`PairPosFormat1` や `LigatureSubstFormat1` や `ChainContextFormat3` を 2 文字目の時点で弾くが、`sofel-shape` の [LookupAccel](../../crates/sofel-shape/src/layout/mod.rs#L265-L273) と [apply_map](../../crates/sofel-shape/src/layout/apply.rs#L1672-L1696) は 1 文字目 `digest` しか持たない。
さらに HarfBuzz は `PairPosFormat2` の `Coverage`/`ClassDef` や `GDEF::glyph_props` を 1 エントリごとにキャッシュし、`ValueFormat::apply_value` はポインタを直接進める一方、`sofel-shape` は `Coverage::get` や [PairSet::find](../../crates/sofel-read/src/gpos.rs#L459-L462) や `Gdef::glyph_props` で境界検査付きビッグエンディアン復号を毎回繰り返す。

次に、複雑スクリプトの `NotoSansDuployan`（`iter_match` が CPU の `68.6%`）では、`GDEF` のマークセット判定の計算量が決定的な差を生んでいる。
HarfBuzz の `GDEF::accelerator_t::mark_set_covers` はビットページ配列で O(1) 判定を行うのに対し、`sofel-shape` の [MarkSetIndex::covers](../../crates/sofel-shape/src/layout/mod.rs#L132-L139) は 123 個のマークセットを持つ同フォントでも毎回 `u16` スライスを `binary_search` している。

さらに、スキップ判定ループ自体の構造も負荷を増やしている。
`iter_next` と `iter_prev` が呼ばれるたびに `Iter` 構造体全体を値コピーして書き戻すため、スキップ走査だけで過半の CPU を消費している。

一方で、アラビア語ナスタアリーク系の `Gulzar`（`chain_prep` 付きでも HarfBuzz 比 4〜5 倍遅い）では、チェーン文脈ルールの絞り込み方式が異なる。
HarfBuzz の `ChainContextFormat2_5` は各 `ChainRuleSet` の 2 番目入力クラスを表す 64 ビットマスク `hb_ot_layout_ruleset_digest_t` を持ち、さらに `buffer->info[i].syllable()` にクラス値をメモ化して O(1) 照合を行う。
対して `sofel-shape` の [RuleMatch::chain_value](../../crates/sofel-shape/src/layout/apply.rs#L969-L985) は 128 スロットのハッシュキャッシュ（`ClassCache`）を引きながらルール列を線形走査し、`PreparedChainRules::get` 自体も全テーブル共通ベクタの二分探索を行っている。

また、`first_shaping`（`extra/source-han TTB` `6.76x`、`extra/balinese` `5.61x`、`Amiri` `4.07x`）では、プラン構築時の事前準備が重荷になっている。
[ShapePlan::new](../../crates/sofel-shape/src/plan.rs#L406-L527) は到達可能ルックアップへの絞り込み（`selective = true`）をすでに持つものの、そのうち実際の入力文字に現れない到達ルックアップ、全 `MarkGlyphSets`、および `ContextCoverages` まで即座に構築し、さらに毎回 `font.shaping_tables()` でレイアウトの `assess`（`sanitize`）を走らせるため、短文では構築費が支配的になる。
これらを解消する対策として、次の一式が `shaping` 全体の 2 倍から 4 倍の高速化につながる（仮説）。

- 2 文字目 `digest_second` を [LookupAccel](../../crates/sofel-shape/src/layout/mod.rs#L265-L273) と合字やペアの索引へ追加し、`Roboto` の `Coverage::get`（15.6%）と `LigatureSet::get`（10.6%）の突入回数を減らす。
- [MarkSetIndex::covers](../../crates/sofel-shape/src/layout/mod.rs#L132-L139) をビットページ化し、`iter_match` に `lookup_props == 0` 向けの専用高速ループを加えて `Duployan` の 68.6% を圧縮する。
- `PreparedChainRules` をルールセット単位のフラット配列と 64 ビット `ruleset_digest`（加えてバッファ側クラス値メモ化）へ置き換え、`Gulzar` の `chain_value`（26.0%）と `GlyphArray::get`（13.6%）を除く。
- `Font` または共有キャッシュ側で `ShapingTables`（`assess` 結果）と `ShapePlan` 自体を保持し、`LookupAccel` の構築を「初回適用時のみ遅延生成する方式」へ切り替えて `first_shaping` を縮める。

### 2. 可変フォントと静的 CFF のアウトラインおよびメトリクス（`2.4x`〜`5.4x`）

静的 TTF のアウトライン（`RobotoFlex` 静的 `0.94x` FreeType）はすでに同等以上であるのに、同じ `RobotoFlex` に `wght=500` を与えた途端に `3.13x`〜`4.18x` 遅くなる原因は、`sofel-outline` と `sofel-font` の `gvar` 適用ループにある。
第 1 に、[load_simple](../../crates/sofel-outline/src/lib.rs#L1521-L1576) の 1569 行目が点ごとの変換ループの中で `s.ends[0..].contains(&(base + index))` を呼んでおり、1 グリフにつき $O(\text{点数} \times \text{輪郭数})$ の線形走査を発生させている。
第 2 に、[apply_gvar_ft](../../crates/sofel-font/src/var/gvar.rs#L311-L341) と [apply_ft](../../crates/sofel-font/src/var/gvar.rs#L648-L719) が呼ばれるたびに、`point_indices`（[527〜543 行目](../../crates/sofel-font/src/var/gvar.rs#L527-L543)）が**全点タプルであっても `(0..count).collect()` で `Vec<usize>` を確保し**、さらに [infer_ft](../../crates/sofel-font/src/var/gvar.rs#L808-L856) が非全点タプル時に**輪郭ごとに `Vec<usize>` を確保**している。

さらに、可変フォントの横送り幅 `advance`（`SourceSerifVariable wght=500` で FreeType 比 `5.43x`、HarfBuzz 比 `3.82x`）も同様の構造問題を抱えている。
[Instance::advance](../../crates/sofel-font/src/var.rs#L1415-L1427) は単発呼び出しの `varied_advance` 内で毎回 `GlyphScratch::default()` を作って `cache_store = false` で [advance_with_scratch_mode](../../crates/sofel-font/src/var.rs#L1445-L1476) を呼ぶため、毎グリフ `font.table(b"HVAR")` と `Hvar::new` を再パースし、準備済みでない `Location` では `ItemVariationStore::region` を毎回計算し直す。
加えて、`shape/sourceserif/full_planned_wght500` の残存確保 `19.93 MB`（`56,193` 回）も、`ShapeFont` が行の終了ごとに `Box<AdvanceCache>` を捨てる構造から生じている（[DeferredAdvanceCache と ShapeFont](../../crates/sofel-shape/src/font.rs#L565-L632)）。

次に、静的 CFF（`SourceSansPro` `outline unscaled` で HarfBuzz 比 `5.04x`）および可変 CFF2（`AdobeVF` `2.12x`〜`3.28x`）が遅い理由は、Private DICT の再パースと 2 段階パス分解にある。
HarfBuzz は顔ロード時に解決した `FDSelect` と `LocalSubrs` から `draw_session` へ直接パスを書き出すが、`sofel-outline` の [load_cff_with_blend](../../crates/sofel-outline/src/cff.rs#L262-L335) は毎グリフ [subfont_with_blend](../../crates/sofel-font/src/cff.rs#L636-L654) から `PrivateDict::parse` を呼び出し、さらに中間バッファ（`points`、`tags`、`ends`）へ全点を溜めて `control_box` を取った後で [Outlines::draw](../../crates/sofel-outline/src/lib.rs#L809-L827) の `Scratch::decompose` に渡す。

これらに対して次の修正を行えば、可変アウトライン、可変 `advance`、および CFF アウトラインの 2 倍から 5 倍の高速化を見込める（仮説）。

- `load_simple` の `s.ends.contains` を単調増える輪郭カーソルの比較（$O(1)$）へ直し、`point_indices` と `infer_ft` の `Vec` 確保を `FtScratch` 内の再利用スライスへ置き換える。
- `Instance` または共有キャッシュ構造体に `Hvar`、`Gvar`、および `Cff` の事前解析済み `PrivateDict`（座標ごとにキャッシュ）を持たせ、単発 `advance` の再パースと `Buffer` 側退避による `AdvanceCache` の破棄をなくす。
- バウンディングボックス不要の [Outlines::draw](../../crates/sofel-outline/src/lib.rs#L809-L827) に、中間ベクタを経由せず `Pen` へ直接流す 1 パス経路を設ける。

### 3. カラー描画と形式判定と境界計算（`47.1x`、`28.0x`、`8.0x`）

カラーグリフ処理には `sofel` 全体で最も大きい倍率差が残っている。
複数フォントが混在する `diverse` の `COLRv1`（HarfBuzz 比 `47.115x`、CPU サンプルの `94.1%`）では、[Scratch::colr_fits](../../crates/sofel-color/src/lib.rs#L87-L110) が直前 1 テーブルしか記憶しないため、フォントが切り替わるたびにテーブル全体の全 Paint グラフを再走査する `v1_fits`（`29.2%`）が走る。
さらに `Colr::paint` とクロージャが `64.9%` を占める背景には、`clip_box` が無いグリフに対して [v1::paint](../../crates/sofel-color/src/v1.rs#L525-L580) が `Bounded` パスと本描画パスの 2 回グラフ走査を行い、ノードごとに `Paint` をビッグエンディアン復号している構造がある。

単発の [glyph_color_format](../../crates/sofel-color/src/lib.rs#L319-L344)（HarfBuzz 比最大 `28.00x`）と [colr_extents](../../crates/sofel-color/src/lib.rs#L394-L474)（`7.99x`）も、事前パースの欠如で遅くなっている。
HarfBuzz は顔オブジェクトが保持するカラーテーブルを直接引くのに対し、`glyph_color_format` は毎回 `COLR`、`SVG `、`CBDT`、`sbix` を順に探索してヘッダを読み直し、`cbdt_png` にヒットした場合でも不要な `sbix_extents` まで呼んでいる。

また、境界計算自体にも毎回一時構造体を初期化する無駄がある。
[colr_extents](../../crates/sofel-color/src/lib.rs#L394-L474) は `clip_box` が無いたびに毎回 `GlyphScratch::default()` を新規生成している（421 行目）。

したがって、`Scratch::colr_fits` を固定長配列（例: 16 スロット）キャッシュへ拡張し、`ColorTables`（事前検証済み `COLR`/`SVG`/`CBDT`/`sbix` の軽量ハンドル）を顔やスクラッチと共有し、`v1::paint` の二重走査と `glyph_color_format` の重複探索を取り除けば、`COLRv1` 混在は一桁台の倍率へ、`glyph_color_format` と `colr_extents` は数倍以上高速化できる（仮説）。

### 4. サブセットのレイアウト閉包（`NotoNastaliqUrdu` 64 文字 `7.08x`〜`8.34x`）

`sofel-subset` は全体幾何平均でも HarfBuzz 比 `1.70x` であり、中でも文脈ルールの連鎖が多い `NotoNastaliqUrdu`（64 文字）は `7.08x`（Linux CI）から `8.34x`（macOS CI）遅い。
HarfBuzz の `hb_closure_context_t` はサニタイズ済み構造体をゼロコピーで走査しつつ `hb_set_t` へ直接追加する。
これに対し `sofel-subset` の [chain_rule_set_closure](../../crates/sofel-subset/src/layout/context.rs#L406-L447) は、候補ルールごとに `offsets()` でベクタを作り、さらに `chain_rule()` で `backtrack`、`input`、`lookahead`、`lookups` の 4 本のベクタを確保し、その上 `chain_all_intersect` が短絡せずに 3 列すべてを評価している。

加えて集合演算を担う [BitSet](../../crates/sofel-subset/src/bits.rs#L18-L251) も、`add_range`（134 行目）、`union`（241 行目）、`subtract`（250 行目）のたびに `recount()` を呼んで全ワードの `count_ones()` を合計し、`truncate`（149 行目）も一度 `Vec<u32>` へ集めてから削除している。
さらに `Closure` 状態が `BTreeMap` と `c.parent().clone()` や `c.glyphs.clone()` を伴うため、ルックアップ再帰のたびに確保とビット走査が膨らむ。

したがって、ルール列の走査をゼロ確保イテレータと短絡交差へ改め、`BitSet` の `pop` 数を差分更新（または遅延再計算）し、サブテーブル単位の `Digest` で閉包前の早期スキップを入れれば、`NotoNastaliqUrdu` をはじめとするレイアウト閉包は数倍高速化できる（仮説）。

## 2 倍高速化への優先ロードマップ（見込み）

ここまでの分析を、実装難易度、既存テストや `#![no_std]` および `#![forbid(unsafe_code)]` 制約との整合、ならびに期待効果の観点から 3 段階に整理する（各項目の期待倍率は仮説であり、変更ごとの実測検証を要する）。

| 段階 | 対象施策 | 主な変更ファイル | 狙う改善幅（仮説） | 期待効果と波及 |
| ---: | --- | --- | --- | --- |
| Phase 1 | `load_simple:1569` の $O(P \times C)$ 修正、`apply_ft` / `infer_ft` のスクラッチ配列化、`Scratch::colr_fits` 16 スロット化、`glyph_color_format` 無駄呼び出し削除と `colr_extents` `GlyphScratch` 再利用、`AdvanceCache` のバッファ退避、`subset` 短絡評価と `BitSet::recount` 削減 | `sofel-outline/src/lib.rs`、`sofel-font/src/var/gvar.rs`、`sofel-color/src/lib.rs`、`sofel-shape/src/font.rs`、`sofel-subset/src/{bits.rs,layout/context.rs}` | 混在 `COLRv1` 5〜10 倍、可変 `outline` 2〜3 倍、`color_format` / `extents` 2〜4 倍、`SourceSerif wght=500` 確保ゼロ | 公開 API を変えずに即効性の高い異常遅延と不必要な $O(N^2)$ / 毎回確保を一掃する |
| Phase 2 | `LookupAccel::digest_second` 導入、`MarkSetIndex` のビットページ化と `iter_match` 高速ループ、`PreparedChainRules` の 64 ビット `ruleset_digest` とバッファ側クラスメモ化、`subset/context.rs` ゼロ確保イテレータ化 | `sofel-shape/src/layout/{mod.rs,apply.rs,chain_rules.rs,gsub.rs,gpos.rs}`、`sofel-subset/src/layout/{context.rs,closure.rs}` | `shaping` 全体 2〜3 倍（`Roboto` / `Gulzar` / `Duployan`）、`Urdu subset` 3〜6 倍 | `sofel` 最重要のホットパスであるシェーピングとサブセットの幾何平均を HarfBuzz 水準（`~1.0x`）へ引き上げる |
| Phase 3 | `Font` 共有 `ShapingTables` 保持と `ShapePlan` ルックアップ単位遅延構築、`Hvar` と `Cff PrivateDict` と `Colr` のキャッシュ、`Outlines::draw` 1 パス直描き、カラー `v1::paint` 1 回ウォーク化 | `sofel-shape/src/plan.rs`、`sofel-outline/src/{lib.rs,cff.rs}`、`sofel-font/src/{var.rs,cff.rs}`、`sofel-color/src/v1.rs` | `first_shaping` 2〜5 倍、CFF/可変 `outline` と可変 `advance` 2〜4 倍、`COLRv1` 単体描画 1.5〜2 倍 | 単発呼び出し、初回起動、CFF と可変メトリクスを含め、`sofel` 全体の主力パスを 2 倍以上へ到達させる |

## 限界と残る問い

本調査で示した Phase 1 から Phase 3 の高速化倍率はいずれも、実測プロファイルと HarfBuzz ソース対照から導いた実装前の仮説である。
また、前調査から引き続き `NotoNastaliqUrdu-Regular.ttf` の 64 文字サブセットでは `sample` の実測プロファイルを取得できていないため、同項目の内部比率の根拠はコード精査に基づいている。

さらに、`raster`（FreeType 比幾何平均 `1.00x`）や静的 TTF の `outline unhinted`（同 `0.58x`〜`0.84x`）のようにすでに比較対象と同等以上の経路は、1 文字単位のアルゴリズムでさらに 2 倍速くするのは難しく、バッチ並列処理やメモリ配置の検討が別に必要になる。
そのため、まずは Phase 1 と Phase 2 を順に実装し、`bench-post-adr0252.tsv` と同一条件のベンチマークで実測の幾何平均が `2.0x` 以上縮んだかを確かめる手順が妥当である。

## 参考文献

- [P1] 直近のベンチマーク総括報告と図表：`docs/research/2026-12-18-post-adr0252-bench-and-speedups.md`、`docs/research/2026-12-18-post-adr0252-bench/chart-vs-hb-ft-ratios.png`、`chart-diverse-and-hotspots.png`、および `raw/bench-post-adr0252.tsv`、`post-adr0252-alloc-summary.tsv`、`post-adr0252-alloc-stacks.tsv`（コミット `fc6a7684`、2026-12-18 参照）。
- [P2] CI ランナー確定計測（`macos-arm64`、`linux-x64`）：https://github.com/tett23/sofel/actions/runs/50100286502 （2026-12-18 参照）。
- [P3] HarfBuzz 比較対象ソース（`3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`、取得元 `testdata.lock`）：`target/testdata/harfbuzz/src/` 配下の `hb-ot-layout-gsubgpos.hh`、`hb-ot-layout.cc`、`hb-ot-shape.cc`、`hb-shape-plan.cc`、`hb-ot-map.cc`、`hb-ot-font.cc`、`hb-ot-color.cc`、`hb-ot-cff1-table.cc`、`hb-ot-var-hvar-table.hh`、`hb-ot-var-gvar-table.hh`、`OT/glyf/glyf.hh`、`OT/Layout/GDEF/GDEF.hh`、`OT/Color/COLR/COLR.hh`（2026-12-18 参照）。
- [P4] `sofel` 実装ソース（`fd196ba9`）：`crates/sofel-shape/src/{plan.rs,font.rs,layout/mod.rs,layout/apply.rs,layout/chain_rules.rs}`、`crates/sofel-outline/src/{lib.rs,cff.rs}`、`crates/sofel-font/src/{var.rs,var/gvar.rs,cff.rs}`、`crates/sofel-color/src/{lib.rs,v1.rs}`、`crates/sofel-subset/src/{bits.rs,layout/context.rs,layout/closure.rs}`（2026-12-18 参照）。
