# ADR 0404: サブセットの直列化と repack を共有の配列で行い、表の変わらない部分をまとめて写す

Status: accepted-pending

## 文脈

サブセットの時間は、小さな確保と、1 要素ずつの写しに散っている。
土台のコード（`f3cda04e`）の `sofel-write` は、オブジェクトごとに `Vec` を確保し、オフセットのあふれを直す repack では木の集合と複製を多く使う。
`sofel-subset` は、`glyf`、レイアウトの配列、CFF の命令列を 1 要素ずつ読んで書く。
10 文字や 64 文字のサブセットでも、フォント全体に比例する準備が残る。

目標は、同じフォントと同じ入力に対する sofel の CPU サイクル数を、HarfBuzz と FreeType の半分以下にすることである。
この ADR は、サブセットの試行の案 1 から 5、7、8、10 を決める。
試行の枝 `poc/hb-ft-2x`（`b49581cc`）は、main にマージせず Codex の作業の参考に残すと、指示者が 2026-12-30 に決めた。

この文書で「HB 比」と「FT 比」は、sofel のサイクル数を HarfBuzz または FreeType のサイクル数で割った値を指し、小さいほど速い。
「LTO のビルド」は、fat LTO と codegen-units=1 を付けたビルドを指す。
「repack」は、オフセットがあふれた GSUB と GPOS のオブジェクトを並べ直す処理を指す。
「オブジェクト」は、直列化でひとかたまりとして詰めるバイト列と、そこから出るオフセット（リンク）の組を指す。
「ハッシュ」は、計測の道具が出力の一致を見るために計算する FNV-1a を指す。

## 調査した事項

試行の記録は枝の `bench/2x/notes/subset.md` にある。
次の表は、サブセットの 75 項目の HB 比（LTO）である。

| 段 | 幾何平均 | 0.50 以下の項目 |
| --- | --- | --- |
| 変更の前 | 0.904 | 2 |
| 案 1 と 2 の後 | 0.592 | 20 |
| 案 3 の後 | 0.528 | 21 |
| 案 4 の後 | 0.506 | 28 |
| 案 8 の後 | 0.490 | 34 |
| 案 10 の後の最終の計測 | 0.493 | 34 |

この表の計測は、両者とも出力全体のハッシュ（1 バイトあたり約 4.04 サイクル）を時間に含む。
ハッシュを引いた正味の比は、出力の長さを記録した 52 項目のうち 45 項目で 0.50 以下である。
計測の機械は負荷平均 300 前後で、同じ実行ファイルでも比が 0.02〜0.05 揺れた。

五つの試行をまとめた枝の最終値は、[2026-12-30 の計測の記録](../audits/2026-12-30-hb-ft-2x-trials.md)にある。
最終値の計測ではハッシュを時間から外したので、上の表の比とは直に比べられない。HB 比の幾何平均は、文字の範囲を選ぶ 60 項目が 0.99 → 0.38（0.50 以下は 2 → 54 項目）、`Prepared` を使う 6 項目が 0.77 → 0.39（0 → 6 項目）である。
最終値は、ほかの ADR の変更も含む。
上の試行の途中の値と違うときは、最終値を採る。

## 実装すること

### 直列化

- `Serializer` は、作業中と詰め終えたオブジェクトのバイトとリンクを、共有の `Vec` に続けて置く。オブジェクトは範囲で指す。
- 最初のオブジェクトの前に 4 KiB だけ確保する。見積りの量を先に確保する形は、[ADR 0257](0257-zero-alloc-subset-csr-dag-and-arena.md) の確保回数の上限（16 回）を 17 回で超えたので採らない。
- 公開 API の `Serializer::object()` の戻り値を、`Option<&Object>` から `Option<Object>` に変える。バイトとリンクが共有の配列にあり、貸し出せる `Object` が無くなるためである。呼ぶたびに `Object` を複製する。リポジトリの中に利用は無い。
- 公開 API に `object_serial`、`note_held`、`extend_with`、`alloc`、`u16s` を足す。`object_serial` は、巻き戻しの後もオブジェクトが同じものかを、複製なしで確かめるために使う。

### repack

- グラフのバイトを 1 本のバッファに置き、頂点は範囲で指す。読み書きは頂点の範囲で調べ、隣の頂点に届かないようにする。
- 番号の集合は、2^20 未満をビット列で持つ。取り出しの列は、子を 4 つずつ持つヒープにする。優先度はすべて異なるので、取り出す順は変わらない。

### 表の写し

- 変わらない並びは、`glyf` の連続する字形、PairPos の行と列、CFF の命令列のそれぞれで、続いている分をまとめて写す。
- 1024 未満の番号の対応表は、木ではなく表引きにする。
- 残す文字と字形の近くの区間だけを読み、フォント全体を走査しない。
- 同じ coverage を二度詰めず、詰めたオブジェクトを使い回す。
- 字形の閉包は、64 字形を超えるときだけビット列で行う。いつもビット列にすると、[ADR 0257](0257-zero-alloc-subset-csr-dag-and-arena.md) の `Plan::with_prepared` の上限（8 回）を 9 回で超える。

## 実装しないこと

- `Plan`、`Prepared`、`subset` の公開のシグネチャを変えること。
- [ADR 0257](0257-zero-alloc-subset-csr-dag-and-arena.md) の確保回数の上限を緩めること。
- 次の案は、効かなかったので入れない。
  - 案 6: 一度読んだ CFF のサブルーチンの効果だけを当てる。SourceHanSans で命令が 1.049 倍と 1.052 倍。
  - 案 9: CFF の命令列を分岐なしで読む。SourceHanSans でサイクル 1.02 倍、命令 1.05 倍。

## 不変条件

- I1: 任意のフォントと任意の `Input` で、`subset`、`Plan::execute`、`Plan::with_prepared` の出力のバイト列と誤りの種類は、変更の前と一致する。
- I2: `Serializer::object(i)` が返すバイトとリンクは、変更の前の `Serializer::object(i)` が指した `Object` と等しい。
- I3: repack が頂点を取り出す順は、優先度がすべて異なる入力で、二分ヒープの順と等しい。
- I4: 1024 の前後の番号が混ざる対応表は、`BTreeMap` と同じ答えを返す。
- I5: [ADR 0257](0257-zero-alloc-subset-csr-dag-and-arena.md) の試験が決める確保回数の上限を保つ。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空の `Input`、1 文字、1 字形 | 出力が一致する | I1 |
| 閉包の字形が 64 個と 65 個 | 出力が一致する | I1, I5 |
| 番号 1023 と 1024、集合の 2^20 - 1 と 2^20 | 木の対応表、木の集合と同じ答え | I3, I4 |
| 範囲外の番号の `object()`、巻き戻した後の `object()` | `None` | I2 |
| オフセットがちょうど 65535 と 65536 になる表 | 前者は repack せず、後者は repack する | I1 |
| 壊れた coverage、切れた CFF の命令列 | 変更の前と同じ誤りか、同じ出力 | I1 |

## 受けいれ条件

- A1: 「テスト設計」の試験と、`sofel-write`、`sofel-subset` の既存の試験がすべて通る。
- A2: 枝と同じ条件（LTO のビルド、相手と交互の計測）で、変更の前後のサイクル数、命令数、比を測り、記録する。0.50 を超えて残る項目と、前より遅くなった項目を、記録に挙げる。
- A3: 公開 API の変更を、リリースノートに書く。

## テスト設計

- I1: 既存の `subsetting_agrees_with_harfbuzz`、`repacking_agrees_with_harfbuzz`、`serialization_agrees_with_harfbuzz`、`adr0257_i1_i7_table_arena_preserves_room_limits_and_sfnt_parity`、`adr0257_i1_i6_reloc_cff_bank_matches_legacy_encode`、`adr0111_i1_prepared_cases_match_unprepared_sofel`。
- I1 の部品: 枝の `parse_is_interpret`、`closure_is_that_of_every_character`、`mirrored_ranges_cover_the_data`、`default_sets_equal_the_sets_of_their_tags`、`ranges_walked_together_give_the_bits_of_each_character`。
- I3: 枝の `four_children_give_the_same_order_of_different_priorities` と `is_a_set`。
- I4: 枝の `it_answers_as_a_tree`。
- I5: 既存の `adr0257_a2_i3_dedicated_counting_allocator_bounds`。
- I2: `object()` を直に確かめる試験は枝に無いので、実装で足す。
- 枝で名前と中身を変えた試験: `adr0249_i5_program_index_reserves_exact_bytes` を `adr0249_i5_program_index_is_reserved_once` に変えた。確保した大きさが長さと等しいことではなく、数バイトの余りまでに収まることを確かめる。
- 枝で足した試験は番号の無い名前か、ほかの ADR の番号の名前を持つ。実装では、この ADR の不変条件を確かめるものを、この ADR の番号の名前に付け直す。

## 届かなかった項目

- SourceHanSans の準備なし（1918 字形と 2322 文字）は、試行で 0.73 と 0.76、最終値で 0.65 と 0.71 で残った。命令の数の比は 0.52 で、1 命令あたりのサイクルが多い原因は特定していない。
- 少ない文字数の CFF（SourceHanSans の 10 と 64 文字、SourceSans の 10 文字）は、試行の正味で 0.53〜0.73、最終値で 0.53〜0.70 が残る。時間は平らに散り、最大の関数でも 6〜13% である。
- 試行の計測に限ると、ハッシュの時間だけで 0.50 を超える項目があった。Mplus の 10000 文字はハッシュだけで 0.53 である。ハッシュを外した最終値は 0.43 である。
- Roboto の `preprocess` は、最終値で、変更の前よりサイクルが 1.30 倍、命令が 1.31 倍に増えた。HB 比は 0.13 である。原因は調べていない。

## トレードオフ

- `Serializer::object()` は、呼ぶたびにバイトとリンクを複製する。多く呼ぶ利用者では遅くなる。外部の利用者には、参照を期待するコードの書き換えが要る。版は `1.0.0-rc6` で、1.0.0 の前に変える。
- 案ごとに悪くなった項目がある。案 4 では SourceHanSans の 10000 文字の命令が 1.08 倍、案 5 では Mplus の 10000 文字の命令が 1.05 倍になった。
- 番号の集合のビット列は、最大で 2^20 ビット（128 KiB）を使う（計算値）。
- 範囲と番号で指す形は、所有する `Vec` より誤りが見えにくい。範囲の外を読まないことは、`#![forbid(unsafe_code)]` の下の検査つきの添字が守る。
- 速さを計測したのは aarch64（Apple シリコン）だけである。x86_64 と wasm32 では計測していない。

## 参考文献

- [ADR 0022](0022-subsetting.md)
- [ADR 0249](0249-optimize-cff-subset-subr-closure-fdselect-and-parsed-buffers.md)
- [ADR 0257](0257-zero-alloc-subset-csr-dag-and-arena.md)
- `bench/2x/notes/subset.md`（枝 `poc/hb-ft-2x`）
