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
- 途中の失敗: `Serializer` を見積りの量だけ先に確保する形は [ADR 0257](../../../adr/0257-zero-alloc-subset-csr-dag-and-arena.md) I3 の確保回数の上限（16 回）を 17 回で超えた。上限は変えず、使い始めに小さく確保する形にした。
