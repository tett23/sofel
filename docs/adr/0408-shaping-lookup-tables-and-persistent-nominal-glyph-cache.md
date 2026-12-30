# ADR 0408: 文字組みで、グリフごとの lookup と規則の控えを持ち、文字の対応の表を行をまたいで残す

Status: superseded-pending [{"part":"実装すること > lookup と規則の控え（PairCache の Device 表除外）","by":["docs/adr/0420-allow-device-pairs-in-pair-cache-and-bypass-rule-moves.md"],"kind":"replace"}]

## 文脈

文字組みの時間は、掛からない lookup と規則を試すことに多く使われている。
土台のコード（`f3cda04e`）では、lookup ごとに行の全グリフを走査し、グリフに合う規則を先頭から順に試す。
印を無視する lookup は、同じグリフの連なりを何度も戻り、位置の lookup は同じ字の組の値を毎回計算する。

目標は、同じフォントと同じ入力に対する sofel の CPU サイクル数を、HarfBuzz と FreeType の半分以下にすることである。
この ADR は、文字組みの試行で採用した変更を決め、[ADR 0208](0208-cache-nominal-glyphs-in-long-shaping-runs.md) の決まりの一部を変える。
試行の枝 `poc/hb-ft-2x`（`b49581cc`）は、main にマージせず Codex の作業の参考に残すと、指示者が 2026-12-30 に決めた。

この文書で「HB 比」と「FT 比」は、sofel のサイクル数を HarfBuzz または FreeType のサイクル数で割った値を指し、小さいほど速い。
「LTO のビルド」は、fat LTO と codegen-units=1 を付けたビルドを指す。
「lookup」は GSUB と GPOS の置換か位置決めの一単位、「部分表」はその中の表（subtable）を指す。
「控え」は、フォントから計算し直せる結果をバッファに残す表を、「単位」は、規則の一覧の中の一つの試し（規則、合字、または部分表まるごと）を指す。
「初回」は、新しいバッファで最初の行を組むこと（計測の `first shaping`）を指す。

## 調査した事項

試行の記録は枝の `bench/2x/notes/shape.md` にある。
次の表は、文字組みの項目の sofel のサイクルを、LTO のビルドの変更前と比べた幾何平均である。
各段は、その前の段の変更をすべて含む。

| 段 | 変更の前に対する倍率 |
| --- | --- |
| 飛ばすリンク、グリフごとの lookup、組の控え、Unicode の表（案 1 から 3） | 0.930 |
| 規則の一覧、組の一走り、印の表、初回の扱い（案 4b から 8） | 0.782 |
| 規則の読み方の控え、長い一覧のビット、短い初回の絞り込み、右から左の字送り（案 9 から 12） | 0.741 |
| 二つ先の隣と、逆向きの連鎖の絞り込み（案 13 と 14） | 0.694 |
| 短い回転（案 15。44 項目、負荷 450〜530） | 0.712 |

最後の段は、前の段との命令の数の比が全項目で 0.96〜1.01 倍なので、サイクルの差は負荷の揺れと推測する。

個別の値は次のとおりである。

- Unicode の性質の HB 比は、0.57 → 0.26 になった。
- 次の words と little は、計測の文章 `fa-words.txt` と `fa-thelittleprince.txt`（Roboto では `en-`）を指す。
- Gulzar の長い一覧では、案 13 と 14 の前後で HB 比が words 3.13 → 0.62、little 4.12 → 0.68 になった。
- 初回の HB 比は、案 4b から 8 の段で Roboto little 2.00 → 0.81、Amiri 3.10 → 1.81 になった。

五つの試行をまとめた枝の最終値は、[2026-12-30 の計測の記録](../audits/2026-12-30-hb-ft-2x-trials.md)にある。
最終値の HB 比は、文字組みの 22 項目が 0.20〜1.27（幾何平均 1.45 → 0.80）で、0.50 以下は balinese の 1 項目だけである。初回の 21 項目は 0.05〜1.98（0.66 → 0.56）で、0.50 以下は変更の前と同じ 6 項目である。Gulzar は words 0.69、little 0.70 である。
最終値は、ほかの ADR の変更も含む。
上の試行の途中の値と違うときは、最終値を採る。

[ADR 0208](0208-cache-nominal-glyphs-in-long-shaping-runs.md) の実装は、`f3cda04e` では `normalize.rs` の `use_nominal_glyph_cache` が、256 文字以上で `SubFont` の無い行だけに表を使わせる。
1024 文字以上の行では、先頭の 64 文字に繰り返しが 8 回以上あるときだけ使う。
この 1024 文字の条件は [ADR 0208](0208-cache-nominal-glyphs-in-long-shaping-runs.md) の本文には無く、`docs/specifications/shaping.md` に書かれている。

## 実装すること

### lookup と規則の控え

- `SkipLinks`: 無視するグリフの連なりの終わりを、lookup の飛ばし方ごとに覚える。4 種まで持ち、書き換えた位置のリンクは捨てる。
- `GlyphLookups`: グリフごとに、そこから始まりうる lookup をビットで持つ。lookup とグリフの組には、覆う部分表の一覧も持つ。Indic の並べ替えなどの後は、必ず読み直す。
- 規則の一覧（`Rules`）: lookup とグリフの組ごとに、試す順の単位の一覧を持つ。中身が同じ一覧は、lookup の中で共有する。前か次のグリフごとに、合いうる単位のビットを持つ。17 単位以上の一覧では、二つ先の隣も見る。逆向きの連鎖（GSUB の種別 8）も絞り込む。
- `PairCache`: 送り幅と横の位置だけを変える字の組と、印の位置の結果を持つ。Device 表のある組は入れない。倍率と座標が変わったら捨てる。

### 初回と小さな固定費

- 新しいバッファの最初の行が 128 文字に満たないときは、後の行のための控えを作らない。その行では、控えの場所だけを先に取り、[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md) の「温めた後の短い行の確保は 0 回」を保つ。
- 8 グリフ以下の初回では、どのグリフからも始まらない lookup を先に外す。
- 16 要素以下の並びを 1 つか 2 つ回すときは、`memmove` を呼ばない。
- 一般カテゴリ、結合クラス、文字体系、鏡像の 4 つを、一度の表引きで得る。この表は `tools/gen-unicode` が生成する。

### [ADR 0208](0208-cache-nominal-glyphs-in-long-shaping-runs.md) の変更

- 「実装すること」の、256 文字以上の行だけで表を使い、1 行の中だけで再利用する決まりをやめる。`SubFont` が無く、バッファに控えがある、バッファを使い回している、または 256 文字以上であるときに、長さに依らず表を使う。
- 「アルゴリズム」の 512 枠を、2,048 枠に変える。ASCII の文字は、`f3cda04e` にすでにある 128 枠の表で引く。2,048 枠の表は、ASCII でない文字を初めて引くときに確保する。
- I4 の「1 ランにつき 4 KiB 以内で、別のランやフェイスから参照されない」を、この ADR の I5 で置き換える。
- I1、I2、I3 は変えない。仕様書に書いた 1024 文字以上の条件をやめ、`docs/specifications/shaping.md` を直す。採択のときに、[ADR 0208](0208-cache-nominal-glyphs-in-long-shaping-runs.md) のステータスの行に、この ADR が置き換える部分を書く。

## 実装しないこと

- 表の検査（sanitize）を省くこと、操作の数や入れ子の上限を変えること。
- グリフの箱を返す関数の答えを、呼び出しをまたいで覚えること。渡された関数が同じかを確かめられない。
- 前、今、次の三つ組をキーに規則の有無を覚えること（案 4a）。Gulzar words の命令が 1.58 倍になった。

## 不変条件

- I1: 任意のフォント、文字列、設定で、`shape` のグリフ、クラスタ、フラグ、位置、誤りは、新しいバッファで組むとき、変更の前と一致する。バッファを使い回しても、新しいバッファと同じ結果になる。
- I2: 控えの絞り込みは、合う可能性のある lookup、部分表、規則を外さない。知らないグリフは「合いうる」と答える。
- I3: 控えは、フォントの表、`GDEF`、倍率、座標のうち、結果を決めるものが変わったら使わない。フォントの表の中身が、同じアドレスと同じ長さのまま変わったときも使わない。
- I4: 控えには大きさの上限があり、超えたら全部捨てるか、控えずに今の経路で試す。
- I5: 文字の対応の表は 1 バッファにつき ASCII の 512 バイトと 16 KiB で、引くフォントが変わったら空にする。
- I6: 温めたバッファで短い行を組むとき、確保は 0 回である。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空の行、1 文字、127、128、255、256、257 文字の行 | 変更の前と一致する | I1 |
| 8 グリフと 9 グリフの初回 | 変更の前と一致する | I1, I2 |
| 16、17、64、65 単位の一覧、4096 単位を超える一覧 | 絞り込みの有無で結果が変わらない | I2, I4 |
| 65535 を超えるグリフ番号 | 控えに入れず、今の経路で試す | I2 |
| 同じバッファでフォント、倍率、座標を変える | 前の控えを使わない | I3, I5 |
| 下位 11 ビットが同じ 2 文字、欠けた字、字形 `u32::MAX` | 控えない照会と一致する | I5 |
| `SubFont` のある行 | 表を使わず、呼び出しの順と回数が変わらない | I1 |

## 受けいれ条件

- A1: 「テスト設計」の試験と、変えたクレートの既存の試験がすべて通る。
- A2: 枝と同じ条件（LTO のビルド、相手と交互の計測）で、変更の前後のサイクル数、命令数、比を測り、記録する。0.50 を超えて残る項目と、前より遅くなった項目を、記録に挙げる。
- A3: [ADR 0208](0208-cache-nominal-glyphs-in-long-shaping-runs.md) の A2 が挙げる、ほぼすべて異なる文字からなる長い行と、結合する印の多い長い行を測る。試行では測っていない。

## テスト設計

- I1: 既存の `harfbuzz_shaping_tests`、`shape_hash`、`adr0208_i2_normalized_shape_matches_the_uncached_path`、`adr0208_i3_long_run_preserves_nominal_callback_sequence`、`adr0120_i2_i3_reusing_the_buffer_across_faces_preserves_shaping`、`unicode_agrees_with_harfbuzz`。枝の `short_rotations_are_those_of_slices`。
- I2: 枝の `links_match_plain_walks_under_rewrites`、`unknown_glyphs_may_start_everything_and_filled_ones_are_exact`、`candidates_are_found_by_lookup_and_glyph`、`a_ligature_needs_its_second_component`、`a_chain_needs_both_neighbours`、`the_second_glyph_on_a_side_counts`、`a_reverse_chain_asks_for_its_neighbours`、`a_long_list_has_a_bit_for_each_unit`。
- I3 と I4: 枝の `a_pair_is_kept_for_its_scale_and_coordinates`、`keys_differ_by_side_and_edge`、 `slots_grow_and_keep_only_what_was_put`、`glyphs_of_one_lookup_share_a_list`。
- I1、I3、I5: 枝の `bench/2x/notes/reused_buffer_other_font.rs.txt` の `a_reused_buffer_reads_the_font_it_is_given`。枝のコードでは失敗する（「トレードオフ」を参照）。
- I5: 既存の `adr0208_i1_i4_caches_raw_results_and_replaces_collisions`。枝では、期待する大きさを 4,096 から 16,384 バイトに、衝突する文字を U+0261 から U+0861 に変えた。名前の `i4` は、この ADR の番号に付け直す。
- I6: 既存の `adr0247_i2_i5_reused_glyph_buffer_loop_zero_allocs`、`adr0256_i6_reused_buffer_lazy_and_advance_cache_zero_alloc`。
- 消す試験は `adr0208_i4_cache_threshold_excludes_short_runs_and_subfonts` と `adr0208_a2_little_reuse_in_long_runs_keeps_direct_lookup` の 2 つである。どちらも `use_nominal_glyph_cache` だけを確かめる。この変更で本番のコードがその関数を使わなくなり、関数ごと消すためである。`SubFont` を除く決まりは、`adr0208_i3_…` が引き続き確かめる。
- 枝で足した試験は番号の無い名前か、ほかの ADR の番号の名前を持つ。実装では、この ADR の不変条件を確かめるものを、この ADR の番号の名前に付け直す。

## 届かなかった項目

- 最終値の HB 比で、extra の arabic、hebrew、source-serif、amstelvar、khmer、devanagari、myanmar は 0.92〜1.27 で残った。1 回の呼び出しが短く、時間が平らに散る。縦書きは、Mplus が 1.00、source-han が 1.12 である。
- 初回は、最終値で Amiri が 1.98、balinese が 1.71 である。試行の計測では、Amiri が 1.98 と 2.71 に割れた。検査と、控えを作る費用が大きい。
- 初回の `fa-words.txt` は、最終値で、変更の前よりサイクルが Nastaliq で 1.07 倍、Gulzar で 1.08 倍に増えた。命令も 1.05 倍と 1.09 倍に増えた。

## トレードオフ

- バッファが持ち続けるメモリが増える。上限は、グリフごとの lookup のビットが GSUB と GPOS のそれぞれで約 2 MiB、長い一覧のビットが 4 MiB、規則の単位が 262,144 個である。ほかに、一覧、組、印の表がある。
- 文字の対応の表は、4 KiB から 16 KiB に増える。1024 文字以上の条件をやめたので、繰り返しの少ない長い行では、外れた照会の費用が増えうる（推測）。
- 枝のコードは、I1、I3、I5 をまだ満たしていない。文字の対応の表のキーが cmap の表のアドレス、長さ、字形の数だけなので、フォントを解放または書き換えた後に、別の中身が同じアドレスに同じ長さで置かれると、使い回したバッファが前のフォントの字形を返す。合成したフォントの試験 (`bench/2x/notes/reused_buffer_other_font.rs.txt`) で再現した。変更の前（main の `f3cda04e`）の ASCII の表にも同じ誤りがあり、この変更は範囲を ASCII の外に広げる（枝ではキリル文字の 4000 文字で再現した）。GSUB、GPOS、GDEF、hmtx、HVAR の控えもアドレスと長さをキーに使うので、同じ誤りが起きうると推測するが、試験していない。実装の前に、直しかたを決めてこの試験を通す。
- 新しい 5 つのファイルは合わせて 1,718 行あり、`apply.rs` も 1,372 行が変わる。
- 速さを計測したのは aarch64（Apple シリコン）だけである。x86_64 と wasm32 では計測していない。

## 参考文献

- [ADR 0208](0208-cache-nominal-glyphs-in-long-shaping-runs.md)
- [ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)
- [ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- `bench/2x/notes/shape.md`（枝 `poc/hb-ft-2x`）
