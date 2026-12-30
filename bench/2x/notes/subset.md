# subset 担当の記録

計測の道具は `../subset-prof/`（LTO fat、cgu=1。フォント、文字数、retain-gids ごとに 1 回の subset のサイクル、命令数、計画だけのサイクル、出力の FNV ハッシュのサイクルを出す）。変更前の値は `../subset-prof/base.txt`。
出力の一致は、52 通りの長さとハッシュを変更前と比べて確かめる。

## 目標の読み方

- bench の subset の項目は、両側とも出力全体の FNV-1a（1 バイトずつ、約 4.04 サイクル/バイト）を計測に含む (bench/src/subset.rs の `fnv`、bench/c/shim.c の `bhb_subset_face`)。Mplus1p 10000 文字では出力 1.6 MB でハッシュだけが 6.57M サイクル、HarfBuzz 全体が 12.6M サイクルなので、ハッシュ以外を 0 にしても 0.50 に届かない。bench は変えず、ハッシュを引いた正味の比も併記する。
- bench/src/paired.rs は color 担当の版を写した（プロファイルのときに相手側を外す `SOFEL_ONLY` だけの違い）。

数値の出どころ: 「LTO」は lto.tsv（変更前）と、6b73da8f を LTO fat + cgu=1 で組んだ bench の計測（12-29、`'subset|preprocess'`、150 ms、機械は高負荷）。出力の .tsv は再起動で消えたので、作業の記録に残った値を写した。単位はサイクル、かっこ内は HB 比。

## 案 1: 直列化と repack の作り直し（c8bb480b、採用）

- 狙い: `Serializer` がオブジェクトごとに Vec を確保して移す。repack は BTreeSet/BTreeMap と複製が多い（Nastaliq 512 文字で repack が最上位）。
- 変えた所: crates/sofel-write/src/serialize.rs（作業中と詰め終えたバイト・リンクを共有の Vec に置く。`pop_pack`、`alloc`、`u16s`、`note_held`。`Serializer::object()` の戻り値が `Option<&Object>` から `Option<Object>` に変わった。リポジトリ内に利用はない）、repack/set.rs（2^20 未満はビット列）、repack/queue.rs（sift を穴あき方式に）、repack/graph.rs（距離とソートを密な配列で、所有権の受け取り、複製なしの BFS）、repack/pack.rs。
- 効果: Nastaliq 512 文字 prepared 90.9M → 57.1M（案 2 と合わせた値。大半がこの案の範囲という見立ては推測）。

## 案 2: 変わらないものをまとめて写す（6b73da8f、採用）

- 狙い: glyf・レイアウトの配列・CFF の文字列を 1 要素ずつ読んで書いていた。10/64 文字ではフォント全体に比例する準備が残っていた。
- 変えた所（crates/sofel-subset/src）: prepared.rs（`glyf_trimmed`: 検証済みの trim 後の長さ）、tables/glyf.rs（`copy_glyphs`）、layout/data.rs（レコードの直接走査、`subset_pairs`、`covered`）、layout/gpos.rs（PairPos の行と列の連続コピー）、layout/common.rs、tables/cff/mod.rs（呼び出しだけの一覧、連続グリフのまとめ写し、INDEX のオフセットの一括書き込み、非 Prepared も `RelocCffBank` 経由）、input.rs・set.rs（既定の集合を定数に）、tables/{cmap,hmtx,os2}.rs、room.rs・plan.rs。
- 前 → 後（案 1 と 2、LTO）: 75 項目の HB 比の幾何平均 0.904 → 0.592、0.50 以下 2 → 20 項目。
  - Roboto 10 文字 105k → 46k (0.42)、64 文字 276k → 155k (0.56)、512 文字 1581k → 863k (0.67)、1000 文字 2333k → 1269k (0.67)
  - Mplus 512 文字 1057k → 471k (0.62)、10000 文字 20178k → 10304k (0.81、うち FNV が約 6.6M)
  - SHS 10 文字 214k → 178k (1.09)、512 文字 2104k → 1055k (0.42)、10000 文字 29035k → 19632k (0.55)
  - SourceSans 2000 文字 4883k → 3067k (0.78)、10 文字 retain 664k → 603k (1.47)
  - Nastaliq 512 文字 85247k → 57134k (0.60)、Amiri 512 文字 6858k → 5217k (0.53)、Devanagari 512 文字 4705k → 3599k (0.70)
  - SHS preprocess 125142k → 113484k (0.80)
- 途中の失敗: `RangeSet::contains` の範囲 1 つの高速路が上端を見ておらず、GSUB/GPOS/GDEF が Failed になった（出力の照合で見つけて直した）。

## 案 3: 少ない文字数に残るフォント全体の仕事と、CFF・GPOS の小さな確保（d8ed17aa + 1731fd61、採用）

- 狙い: 案 2 の後の残りの上位。cmap 全体の BTreeMap、SID の BTreeMap、CFF の表頭の再読、GPOS の coverage の一時 Vec、小さい対応表の BTreeMap。
- 変えた所（crates/sofel-subset/src）: idmap.rs（1024 未満は表引きの `IdMap`）、cmap_accel.rs（残す文字の近くの区間だけ集める `collect_unicodes_of`）、plan.rs（`cmap_pairs`、複合グリフのない範囲の一括追加）、layout/{common,gpos,gsub,plan,data}.rs（`kept_glyphs`、`classes_of`）、tables/cff/cs.rs（数と経路演算子の連続を一度に読む `parse`）、tables/cff/mod.rs（`AccParts` を `Prepared` に置く、`SidMap`、`index_slices`）。sofel-read に `HbIndex::with_data`、`HbFdSelect::with_data` を追加。sofel-write は最初のオブジェクトの前に 4 KB だけ確保する。
- 前 → 後（LTO、案 2 の後 → 案 3 の後。12-30 の subset2.tsv）: 幾何平均 0.592 → 0.528、0.50 以下 20 → 21 項目。案の部品ごとの内訳は計っていない。
  - SourceSans 10 文字 retain 1.47 → 0.78、64 文字 retain 1.22 → 0.72、512 文字 retain 0.85 → 0.60
  - Roboto subset (42 glyphs, retain) 1.42 → 0.58、(2322 characters) 0.85 → 0.53
  - SHS subset (1918 glyphs) 1.01 → 0.72、(2322 characters) 1.00 → 0.74、64 文字 0.90 → 0.57、10 文字 1.09 → 0.68、preprocess 0.80 → 0.44
  - ほとんど変わらない: Roboto 1000 (0.67)、Devanagari 512 (0.70 → 0.66)、Nastaliq 512 (0.60 → 0.56)、Mplus 4096 (0.71)
- 途中の失敗: `Serializer` を見積りの量だけ先に確保する形は [ADR 0257](../../../docs/adr/0257-zero-alloc-subset-csr-dag-and-arena.md) I3 の確保回数の上限（16 回）を 17 回で超えた。上限は変えず、使い始めに小さく確保する形にした。

## 案 4: 出力ごとの繰り返しをなくす（93ceff57 ほか、採用）

- 狙い: 案 3 の後の残りは、GPOS/GSUB の coverage と class の一時 Vec、同じ coverage を何度も詰める仕事、retain-gids の CFF で残さない CID を 1 つずつ書く仕事、repack の二分ヒープ、CFF の命令列の細切れの写し。
- 変えた所:
  - crates/sofel-subset/src/layout/common.rs: `Scratch`（作業用 Vec の使い回し）、`coverage_child`（元の coverage の番地 → 詰めたオブジェクトの表。`Serializer::object_serial` で巻き戻し後の有効性を確かめる）、`write_class_def`（1 回の走査で形式を選ぶ）。
  - layout/gpos.rs `copy_pairs`（PairSet をまとめて書く）、tables/cff/mod.rs `create`（残さないグリフの列をまとめて進める）、`RelocCffBank::encode`（固定長の写し）、idmap.rs。
  - crates/sofel-write/src/repack/queue.rs `QuadQueue`、graph.rs `sort_with`（優先度がすべて異なるので、取り出す順は二分ヒープと同じ）、serialize.rs の 64 バイト以上のハッシュ。crates/sofel-read の `HbIndex::offsets_at`。
- 前 → 後（命令数の比、subset-prof、LTO）: Nastaliq 512 0.83、Amiri 512 0.85、Mplus 512 0.83、SHS 10 retain 0.78、64 retain 0.82、Devanagari 512 0.90、Roboto 1000 0.90、SourceSans 2000 0.95。悪くなった: SHS 10000 1.08（`encode` の固定長の写しが命令数を増やした）、Amiri 64 1.03。
- LTO bench（75 項目、案 3 の後 → この案の後。3 回の最短）: 幾何平均 0.528 → 0.506、0.50 以下 21 → 28 項目。命令数の幾何平均 0.952 倍。Nastaliq 512 0.56 → 0.44、Amiri 512 0.53 → 0.47、SHS 10 retain 1.02 → 0.85、64 retain 0.93 → 0.78。
- 途中の失敗: なし（115 通りの出力が一致）。

## 案 5: 閉包とオブジェクトの表の写しを減らす（da05fcd9、採用）

- 変えた所: bits.rs `for_each_range`、plan.rs `populate_unicodes`（連続する文字をまとめて足す）、layout/prepared.rs `recurse_clause`（位置の集合を複製せず移す）、serialize.rs のハッシュ表の項を u64 に。
- 前 → 後（命令数の比、subset-prof）: SourceSans 2000 retain 0.88、512 0.95、Mplus 512 0.95、Nastaliq 512 0.97、Roboto 1000 0.97。悪くなった: Mplus 10000 1.05、SHS 10 1.04。効果は小さい。

## 案 6: 既に読んだサブルーチンを実行せず効果だけ当てる（82d1be44 で入れ、のちに戻した、不採用）

- 狙い: 非 Prepared の SHS（`subset (1918 glyphs)`、`(2322 characters)`）は `parse_glyph` が自己時間の 71%。数と経路演算子だけのサブルーチンは 2 回目から引数の変化だけを当てる。
- 差分: `subset-subr-effect.patch`（tables/cff/cs.rs の `Effect`、`find_effect`、`pass_over`）。
- 前 → 後（LTO bench6 → bench8、2 回の最短）: SHS (1918 glyphs) 命令数 1.049、サイクル 1.03。(2322 characters) 1.052、1.03。preprocess 1.032、1.01。
- だめだった理由: 命令数が減らず増えた。効果を求める走査と条件の確かめが、省けた実行より高い。時間の大半が 2 回目以降の呼び出しではなく初めて読む命令列にあるという見立ては推測（当たりの回数は数えていない）。

## 案 7: repack のグラフのバイトを 1 本のバッファに置く（82d1be44、採用）

- 変えた所: crates/sofel-write/src/repack/graph.rs（`Part`、`from_parts`、`add_buf`）、repack/mod.rs（`packed_graph`、`write_resolved_offsets`）、serialize.rs の読み出し。バッファの境界は頂点ごとの範囲で調べるので、隣の頂点は読み書きできない。
- 前 → 後（LTO bench6 → bench8）: Nastaliq 512 命令数 0.965、サイクル 0.99〜1.01。サイクルの差は雑音の幅に入る。

## 案 8: class とグリフの集合を 64 ビットずつ歩く（ea0f8bf9、f5bca720、3a2fbc53、0621258a、採用）

- 狙い: ClassDef の区間ごとに集合を 1 要素ずつ探していた。グリフの閉包は区間の Vec へ 1 つずつ差し込んでいた。
- 変えた所: bits.rs `for_each_in`、layout/data.rs（`subset_pairs_into`、`range_classes`、次に残すグリフまで区間を飛ばす）、plan.rs（`close_glyphs`: 64 グリフを超えるときだけビット列。`unicode_closure`: 鏡文字のある 12 の範囲だけ引く。`populate_unicodes` の事前確保）、tables/cff/mod.rs `copy_short`（16/32/64 バイトの固定長）。
- 前 → 後（命令数の比、subset-prof b8 → b9）: Mplus 10000 0.78、Devanagari 512 0.86、Amiri 4096 0.86、512 0.88、Roboto 1000 0.92、SourceSans 2000 0.95、SHS 10000 0.96。悪くなった: Roboto 10 1.18、Amiri 10 1.13（ビット列の確保と、区間ごとの `for_each_in`。どちらも後の WIP で直した）。
- 途中の失敗: 閉包をいつもビット列にすると、[ADR 0257](../../../docs/adr/0257-zero-alloc-subset-csr-dag-and-arena.md) I3 の `Plan::with_prepared` の上限 8 回を 9 回で超えた。上限は変えず、少ないときは従来の集合を使う形にした。その境を「区間が 8 以下」にすると、連続した 10000 文字の Mplus で複合グリフの部品を 1 つずつ区間の集合へ差し込み、命令数が 10.46M → 12.78M に戻った（b9 → b10）。境を 64 グリフにした。

LTO bench（案 8 まで、bench10、2 回の最短、75 項目）: 幾何平均 0.506 → 0.490、0.50 以下 28 → 34 項目。Mplus 10000 0.80 → 0.74（正味 0.58 → 0.49）、Devanagari 512 0.62 → 0.60、1000 retain 0.62 → 0.57、Amiri 4096 0.51 → 0.50 以下、SourceSans 2000 0.64 → 0.56、512 retain 0.64 → 0.53、Roboto 512 0.57 → 0.55。

## 案 9: CFF の命令列を分岐なしで読む（ef8d63e2 で入れ、のちに戻した、不採用）

- 狙い: `SubrSubset::run` はトークンごとに数か演算子かで分岐する。並びが予測できないので、マスクで選んで分岐の外れをなくす。
- 差分: `subset-branchless-parse.patch`（tables/cff/cs.rs の `run`）。
- 前 → 後（subset-prof b9 → b10。この間に案 6 も戻した）: SHS plain 2000 サイクル 1.02、命令数 1.05。preprocess サイクル 1.00、命令数 1.08。SourceSans preprocess 命令数 1.04。LTO bench の SHS (2322 characters) は 0.70 → 0.74、(1918 glyphs) は 0.66 → 0.73 で、よくならなかった（雑音の幅を含む）。
- だめだった理由: 命令数が増え、サイクルは減らなかった。分岐の外れが主な費用ではなかった、または次のトークンの位置が前のトークンの長さに依存する連鎖が同じだけかかる、という説明は推測。

## 案 10: CFF の命令列を丸ごと写し、読まれない差し替え表を作らない（案 9 を戻した後、採用の判定は下の表）

- 狙い: 非 Prepared の SHS で `RelocCffBank::push` が 16%、memmove が 10%。
- 変えた所: tables/cff/mod.rs `push`（切れ目のない命令列は 1 回で写す）、`without_patches`（ヒントを落とさないときは `patches` を作らない。読むのは `encode` のヒントを落とす経路だけ）、`from_sparse`（個数と合計を先に数えて確保）。
- 前 → 後（subset-prof b9 → b11）: SHS plain 2000 サイクル 0.92、命令数 0.95。LTO bench の SHS (2322 characters) は bench10 → 最終で 31.8M → 30.8M サイクル。命令数の比は 0.57 → 0.52。HB 比 0.74 → 0.76 は HB 側の値の揺れ（42.8M → 40.3M）による。採用。

## 最終の計測（LTO fat、cgu=1、bench13、3 回の最短、75 項目。out/subset-final-{a,b,c}.tsv）

HB 比の幾何平均 0.904 → 0.493、0.50 以下 2 → 34 項目。機械は load 300 前後で、同じバイナリでも 0.02〜0.05 揺れる（0.50〜0.56 の項目は計るたびに合否が変わる）。
出力の FNV-1a（4.04 サイクル/バイト、両側に同じだけ入る）を引いた正味の比は、長さを記録した 52 項目のうち 45 項目で 0.50 以下。

届かない項目と理由:

- ハッシュだけで 0.50 を超え、subset を 0 にしても届かない: Mplus 10000（下限 0.53、正味 0.44〜0.45）、Mplus 512 retain（0.52、0.35）、SHS 10 retain（0.59、0.73）、64 retain（0.54、0.59）。
- 正味は 0.50 以下だが、ハッシュの分で超える: Roboto 512/1000（正味 0.39〜0.42）、Mplus 512（0.34）、SHS 10000（0.36）、Devanagari 512（0.48）と 64 retain（0.37）、Amiri 64（0.46、retain 0.49）、SourceSans 512/2000（0.47〜0.50）、Nastaliq 10 retain（0.33）。
- 正味でも超える: 少ない文字数の CFF（SHS 10/64、SourceSans 10 と各 retain、正味 0.53〜0.73）。プロファイルは平らで、最大の関数（cff::create）でも 6〜13%。確保と小さな表の準備が残る。
- SHS の非 Prepared（1918 glyphs 0.73、2322 characters 0.76）: 命令数の比は 0.52 だが、サイクルの比が悪い。`parse_glyph` が 64%。案 6 と案 9 は効かなかった。1 命令あたりのサイクルが多い原因は特定していない。
- 4096 文字、`subset (42 glyphs)`、`subset prepared (…)` の 6 項目は出力の長さを記録していないので、正味の比は出していない。
