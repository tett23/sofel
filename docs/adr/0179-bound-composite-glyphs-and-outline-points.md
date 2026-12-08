# ADR 0179: 輪郭の点の数を FreeType と同じく 65535 に限り、複合グリフの成分の辺の数を HarfBuzz と同じく 16384 に限る

Status: accepted-pending

## 文脈

この ADR は次の語を使う。

- 「一回の読み込み」は、一つのグリフの輪郭を得る次の関数の一回の呼び出しを指す。
  - `sofel-outline` の `Outlines` の `draw`、`load`、`load_with_hint`。
    それらを通る自動ヒンタ、glyph-render、C の ABI の呼び出しを含む。
  - Type 1 と CID の `draw_type1`、`draw_type1_native`、`draw_type1_native_with_properties`、`draw_cid`、`draw_cid_native`、`draw_cid_native_with_properties`（[ADR 0176](0176-type1-charstring-limits.md) の「一回の読み込み」と同じ）。
- 「点の数」は、一回の読み込みで FreeType のグリフローダー（`FT_GlyphLoader`）に積んだ点の合計を指す。
  幻の点は積まない。
  FreeType は、TrueType の単純グリフを読むときだけ、今読むグリフの 4 つの幻の点を足した数を上限と比べる（調査した事項）。
  「点の上限の検査」は、この FreeType と同じ比べ方を指す。
- 「成分の辺」は、複合グリフがその成分の一つを参照することを指す。
  一回の読み込みで、複合グリフの木をたどるたびに、参照を一つの辺と数える。
  同じ成分を二度参照すれば、二つの辺と数える。

2026-12-08 の 2 回目のセキュリティの監査（[docs/audits/2026-12-08-security-audit-2.md](../audits/2026-12-08-security-audit-2.md) の指摘 1 と 6）は、次の二つを見つけた。

- 複合グリフに深さの上限しか無く、成分の合計の上限が無い。
  グリフ i が グリフ i+1 を二度参照する鎖で、2 KB のフォントの一つのグリフの読み込みが、指数的な時間と GiB 単位の確保になる。
- CFF の charstring の命令の数の上限の中で、3 KB のフォントの一つのグリフが数百 MB を確保する。

FreeType は、どちらの入力も、輪郭の点の数の上限 65535 で止める。
ただし、葉のグリフが点を持たない鎖では、FreeType にも上限が無く、時間を使い続ける。

この ADR は、輪郭の点の数の上限を FreeType と同じ 65535 にすることを決める。
加えて、点を持たない葉の鎖を止めるため、複合グリフの成分の辺の数を HarfBuzz と同じ 16384 に限る。

## 調査した事項

調べたのは main の `589b9ed6` と、`testdata.lock` で固定した FreeType 37515cf5 と HarfBuzz 3df40d9b である。

### sofel の今の作り

- `sofel-outline` の glyf の読み込みは、`load_glyph` の深さが 100 を超えると `InvalidComposite` を返す（`crates/sofel-outline/src/lib.rs:268-269`、`:1300-1301`）。
  `load_composite` は、今の経路の上に同じグリフがあるかだけを見る（`:1534-1536`）。
  成分ごとに `load_glyph` を再帰して呼ぶ（`:1607`）。
  点、輪郭、成分の合計の上限は無い。
- この経路は、`lib.rs:1180` から深さ 0 で始まる、ただ一つの glyf の輪郭の読み込みである。
  自動ヒンタも `outlines.load` でこの経路を通る（`crates/sofel-outline/src/autofit/mod.rs:734`）。
- sofel のほかの glyf の経路は、それぞれ上限を持つ。
  - HarfBuzz の箱を求める経路は、深さ 64、自己参照、グリフ一つごとに 16 を引く予算 `1 << 24` で止める（`crates/sofel-font/src/hb_glyf.rs:10`、`:27`、`:89-92`、`:240-243`）。
  - subset は、グリフの数の 64 倍の操作、バイト、深さ 64 で止める（`crates/sofel-subset/src/limits.rs:4`、`:8`、`crates/sofel-subset/src/plan.rs:785-791`、`:1383-1399`）。
  - VARC は、経路の循環、深さ、辺の数 16384 で止める（`crates/sofel-outline/src/varc_draw.rs:557-566`、`:889`）。
  - validate は直下の成分を数えるだけで、再帰しない（`crates/sofel-read/src/validate.rs:390-408`）。
- CFF の charstring の解釈器は、命令の数を 20,000,000、サブルーチンの入れ子を 16 に限る（`crates/sofel-read/src/cff/charstring.rs:1219`、`:280`）。
  出力の点の数の上限は無い。
- `OutlineError` に、大きすぎることを表す変種は無い（`crates/sofel-outline/src/lib.rs:189-213`）。

### FreeType 37515cf5

- TrueType の複合グリフの読み込みは、再帰が 100 を超えると `Invalid_Composite` を返す（`src/truetype/ttgload.c:1446-1451`）。
  `maxComponentDepth` は上限に使わない（`:1454-1460`）。
  今の経路に同じグリフがあると `Invalid_Composite` を返す（`:1695-1707`）。
  成分の数の合計の上限は無い（`:1851-1879`）。
- 輪郭の点と輪郭の数の上限は、どちらも `USHRT_MAX`（65535）である（`include/freetype/ftimage.h:368-369`）。
  グリフローダーは、積んだ点の合計がこれを超えると `Array_Too_Large` を返す（`src/base/ftgloadr.c:224-232`、`:270-276`）。
  - 単純グリフは、輪郭を積む前に輪郭の数を、点を積む前に、積んだ点の合計に今のグリフの点の数と 4 つの幻の点を足した数を確かめる（`ttgload.c:366`、`:392`、`ftgloadr.c:223-224`）。
    幻の点は積まない（`ttgload.c:538`）。
  - 複合グリフの点は、成分を読むたびに積まれる（`:1666`、`:1848`）。
    そのため、上限は展開した後の合計にかかる。
  - 複合グリフも、幻の点のために 4 を確かめる（`:1209`）。
- 輪郭の数が 0xFFF 以上の単純グリフは、FreeType も sofel も誤りにする（`ttgload.c:371`、`crates/sofel-read/src/glyf.rs:69-70`）。
  各輪郭は 1 点以上を持つので、glyf では、輪郭の数の上限より先に点の数の上限に届く。
- cf2（CFF、Type 1、CID）の点も、同じグリフローダーの検査を通る（`src/psaux/psft.c:182-183`、`:227`、`src/psaux/psobjs.c:2173-2176`）。
  `cf2_getGlyphOutline` の誤りは、すべて `Invalid_File_Format` に置き換えて返す（`psft.c:433-435`）。
- 成分の記録の配列は、2 ずつ伸び、上限が無い（`ftgloadr.c:309-331`）。

### HarfBuzz 3df40d9b

- glyf の描画は、深さ 64（`src/OT/glyf/Glyph.hh:342`）、一つのグリフの再帰の全体で共有する辺の数 16384（`:345-346`、`src/hb-limits.hh:103`）、点 200000（`Glyph.hh:558-561`、`hb-limits.hh:111`）で止める。
- CFF は、一つのグリフの操作の数を 200000 に限る（`hb-limits.hh:115`、`src/hb-cff-interp-cs-common.hh:898-906`）。
- 監査の記録が挙げた「一グリフに 64 操作」（`HB_MAX_COMPOSITE_OPERATIONS_PER_GLYPH`）は、subset の閉包だけで使う（`src/hb-subset-plan.cc:513`）。

### 確かめ

2026-12-08 に、監査と同じ形の入力を作り、FreeType（`FT_Load_Glyph`、ppem 16）と sofel で読んだ。
comp-D は、グリフ i が グリフ i+1 を二度参照し、深さ D の葉が 3 点の三角形の鎖である。
compE-D は、葉を点の無いグリフにした同じ鎖である。
cff-D4-K8 は、大域サブルーチンが次の段を 8 回呼び、葉が 48 個の引数の `rlineto` を 50 個持つ CFF である。
入力と計測の道具はリポジトリの外の使い捨てのもので、実装のプルリクエストで同じ形の入力をテストの中で作る。
確保は、それぞれのプログラムのアロケータで数えた値である。

| 入力 | FreeType（スケール無し、ヒント無し、v40、描画） | sofel |
| --- | --- | --- |
| comp-D16 | 4 つとも `Array_Too_Large`、約 26 ms、5 MB | 描く。draw 16 ms、v40 144 ms |
| comp-D20 | 4 つとも `Array_Too_Large`、約 25 ms、5 MB | 描く。draw 697 ms、v40 6,168 ms、描画 217 MB |
| comp-D24 | 4 つとも `Array_Too_Large`、約 28 ms、5 MB | 描く。draw 3,387 ms、v40 34,141 ms、描画 3.3 GB |
| comp-D60 | 4 つとも `Array_Too_Large`、約 30 ms、5 MB | 4 GiB の確保の失敗で abort |
| compE-D16 | 4 つとも点 0 で成功、49〜58 ms | 成功。draw 8 ms |
| compE-D20 | 4 つとも成功、790〜1,837 ms | 成功。draw 296 ms、v40 1,948 ms |
| compE-D24 | スケール無しとヒント無しは 60 秒で打ち切り、確保は 430 MB | 成功。draw 2,181 ms、v40 10,629 ms |
| compE-D60 | スケール無しは 30 秒で打ち切り | draw、v40、描画は 60 秒で打ち切り |
| cff-D4-K8 | 4 つとも `Invalid_File_Format`（内部は `Array_Too_Large`）、3〜4 ms | draw 969 ms、100 MB。描画は 408 MB の後に `Raster(TooLarge)` |

FreeType のトレースは、cff-D4-K8 で `rlineto` を 2731 個積んだ後に `Array_Too_Large` を出した。

### ADR と仕様書

- [ADR 0011](0011-glyf-outlines.md) は、glyf の輪郭が FreeType と座標まで一致することを求め（`:8`）、再帰が 100 を超えるか同じグリフに戻ると誤りにすると決める（`:15`）。
  FreeType との突き合わせでは、FreeType と sofel がともに誤りにするグリフを一致とみなし、片方だけが誤りなら不一致とする（`:47-48`）。
- [ADR 0005](0005-conformance-tests.md) は、輪郭の座標が FreeType と一致することを求める（`:59`）。
- [ADR 0021](0021-cff-outlines.md) は、CFF の入れ子 16 を決める（`:27`）。
- [ADR 0176](0176-type1-charstring-limits.md) は、cf2 の上限の誤りを `Invalid_Glyph_Format`（error 3）と書く（`:81`、`:122`、`:135`）。
  FreeType の error 3 は `Invalid_File_Format` で、`Invalid_Glyph_Format` は 0x12 である（`include/freetype/fterrdef.h:65`、`:92`）。
  cf2 は誤りを `Invalid_File_Format` に置き換えて返すので（`psft.c:433-435`）、FreeType が返す値は error 3 で、[ADR 0176](0176-type1-charstring-limits.md) の誤りの名前だけが違う。
- 輪郭の点の数の上限を glyf か CFF に決めた ADR は見つからなかった。
- 監査の記録は複合グリフの深さの ADR として [ADR 0116](0116-otvalid-math-jstf-upstream-exceptions.md) を挙げたが、[ADR 0116](0116-otvalid-math-jstf-upstream-exceptions.md) は otvalid の MATH と JSTF の ADR で、複合グリフの深さを決めていない。
- 仕様書 `docs/specifications/rendering.md` は、glyf の単純グリフと複合グリフを FreeType と同じ座標で出すと書く（`:20`）。
  深さ 100 や点の数の上限は書いていない。

## 実装すること

- 一回の読み込みで、FreeType と同じ数え方で点の数と輪郭の数を数え、点の上限の検査か輪郭の数が 65535 を超えたら、その読み込みを誤りにする。
  - glyf の単純グリフは、FreeType と同じく、輪郭の数を確かめてから、点の数に今のグリフの点と 4 つの幻の点を足した数を確かめる。
  - glyf の複合グリフは、成分を読むたびに点を合計に足して確かめる。
    合計が上限を超えたら、残りの成分を読まずに止める。
  - CFF、CFF2、Type 1、CID の charstring は、出力に点を足すたびに合計を確かめ、上限を超えたら charstring の解釈を止める。
- glyf の読み込みの誤りは `OutlineError::InvalidOutline`、charstring の読み込みの誤りは `OutlineError::InvalidCharString` とする。
- 一回の glyf の読み込みで成分の辺を数え、16384 を超える辺をたどる前に `OutlineError::InvalidComposite` を返す。
  数は、一回の読み込みの再帰の全体で共有する。
- テストが誤りの理由を見分けられるように、点、輪郭、辺のどの上限で止まったかを返す内部の関数を `#[cfg(test)]` で置く。
- 深さ 100 と自己参照の検査は、今のまま残す。
- 仕様書 `docs/specifications/rendering.md` の `:20` の項目と、CFF の輪郭の項目に、二つの上限と誤りを書く。

## 実装しないこと

- 新しい `OutlineError` の変種を足すこと。
  FreeType も、点の上限を `Array_Too_Large` か `Invalid_File_Format` で返すだけで、呼び出し側が理由で振る舞いを変える場面は見つけていない。
  [ADR 0176](0176-type1-charstring-limits.md) も、既存の変種を使う形を選んだ。
- 訪れたグリフを覚えて、同じ成分の読み込みを一度にまとめること。
  成分ごとに変換と軸座標が違い、輪郭の結果が FreeType と一致することを保つのが難しくなる。
- CFF の命令の数の上限 20,000,000 を変えること。
  点の数の上限で、確保と時間の両方が抑えられる（確かめの表の cff-D4-K8）。
- HarfBuzz の箱を求める経路、subset、VARC の上限を変えること。
  これらはすでに上限を持つ。
- 葉に点の無い鎖を、FreeType と同じく描き続けること。
  FreeType に上限が無いので、ここだけは HarfBuzz の辺の数に合わせる。

## 不変条件

- I1: 成分の辺が 16384 以下のグリフについて、FreeType 37515cf5 が点か輪郭の数の上限で誤りにするとき、sofel の一回の読み込みは点か輪郭の数の上限で誤りを返す。
- I2: 成分の辺が 16384 以下のグリフについて、FreeType 37515cf5 が点と輪郭の数の上限で誤りにしないとき、sofel の一回の読み込みは点と輪郭の数の上限で誤りを返さない。
- I3: 一回の glyf の読み込みでたどる成分の辺は、16384 を超えない。
- I4: 成分の辺が 16384 以下で、点と輪郭の数が上限に届かないグリフの輪郭は、この ADR の前と同じである。
- I5: 一回の読み込みの `draw` と `load_with_hint` の中の確保のピークは、フォントのバイト列を除いて 16 MiB を超えない。

境界の入力は次のとおりである。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 点 65531 の単純グリフ（検査の数は 65535） | 描く | I2, I4 |
| 点 65532 の単純グリフ（検査の数は 65536） | 点の上限で誤り | I1 |
| 輪郭 4095 の単純グリフ | FreeType も sofel も誤り | I1 |
| 二つの単純グリフの成分を持つ複合グリフで、一つ目の点の合計と二つ目の点と 4 の和が 65535 | 描く | I2, I4 |
| 同じ形で、和が 65536 | 点の上限で誤り | I1 |
| comp-D16（葉 3 点、深さ 16） | 辺の上限で `InvalidComposite`、0.1 秒以内 | I3, I5 |
| comp-D60 | 辺の上限で `InvalidComposite`、0.1 秒以内 | I3, I5 |
| 成分の辺が 16384 の複合グリフ（点 0 の葉） | 描く | I3, I4 |
| 成分の辺が 16385 の複合グリフ（点 0 の葉） | 辺の上限で `InvalidComposite` | I3 |
| compE-D60 | 辺の上限で `InvalidComposite`、0.1 秒以内 | I3, I5 |
| 点の合計が FreeType の上限にちょうど届く CFF のグリフ | 描く | I2, I4 |
| moveto を重ねて輪郭の数が FreeType の上限を 1 超える CFF のグリフ | 輪郭の上限で `InvalidCharString` | I1 |
| cff-D4-K8 | 点の上限で `InvalidCharString`、0.1 秒以内 | I1, I5 |
| `testdata.lock` の glyf と CFF のフォントのすべて | 今と同じ輪郭 | I4 |

## 受けいれ条件

- A1: 上の不変条件のテストが `cargo test -p sofel-outline -p sofel-conformance` で通る。
- A2: [ADR 0005](0005-conformance-tests.md)、[ADR 0011](0011-glyf-outlines.md)、[ADR 0021](0021-cff-outlines.md) の FreeType との突き合わせの適合テストが、今と同じく通る。
- A3: 確かめの表の comp-D60、compE-D60、cff-D4-K8 を、sofel が release のビルドで、draw、v40、描画のどれも 0.1 秒以内に、確保 16 MiB 以下で読む。
  手で確かめ、コマンドと時間と確保を実装のプルリクエストに書く。

## テスト設計

- 入力のフォントは、テストの中で、点の数、成分、鎖の深さ、charstring を変えて組み立てる。
- `adr0179_i1_i2_point_limit_matches_freetype`（sofel-conformance）：境界の表の点と輪郭の数の行を、FreeType（`tools/ft-dump`）と sofel で読み、成否が一致し、描けたときに輪郭が一致することを確かめる。
  sofel の誤りの理由は、`#[cfg(test)]` の内部の関数で確かめる。
- `adr0179_i3_composite_edge_limit`（sofel-outline）：点 0 の葉の複合グリフで、辺が 16384 なら描き、16385 なら辺の上限で `InvalidComposite` を返すことを確かめる。
  辺は、深さの浅い木（一つの複合グリフが多くの成分を参照する形）と、鎖の両方で作る。
- `adr0179_i3_i5_chains_stop_within_budget`（sofel-outline）：comp-D16、comp-D60、compE-D60、cff-D4-K8 の形の入力で、境界の表の誤りを返し、確保のピークが 16 MiB を超えないことを確かめる。
  確保を数えるアロケータは、そのテストのバイナリだけに置く。
  時間は A3 で手で確かめる。
- I4 は、A2 の適合テストで確かめる。
- A3 は手で確かめる。

## トレードオフ

- 成分の辺の上限は FreeType に無いので、辺が 16384 を超え、点が 65535 に届かない複合グリフでは、FreeType は描き、sofel は誤りを返す。
  [ADR 0011](0011-glyf-outlines.md) の突き合わせでは、片方だけが誤りなので不一致になる。
  このような複合グリフを持つ実際のフォントは見つけていない（未確認）。
- 辺が 16384 を超え、点も上限を超える複合グリフ（comp-D16 など）では、FreeType は点の上限で、sofel は辺の上限で誤りにする。
  どちらも誤りなので、[ADR 0011](0011-glyf-outlines.md) の突き合わせでは一致とみなす。
- 点の数を数えるので、一回の読み込みごとにわずかな処理が増える。
- FreeType は点の上限を cf2 で `Invalid_File_Format` に、TrueType で `Array_Too_Large` にするが、sofel は既存の変種で返すので、誤りの種類は FreeType と対応しない。

## 参考文献

- [docs/audits/2026-12-08-security-audit-2.md](../audits/2026-12-08-security-audit-2.md)
- [docs/research/2026-12-08-font-attack-techniques.md](../research/2026-12-08-font-attack-techniques.md)
- FreeType 37515cf5: `src/truetype/ttgload.c`、`src/base/ftgloadr.c`、`include/freetype/ftimage.h`、`src/psaux/psft.c`、`src/psaux/psobjs.c`
- HarfBuzz 3df40d9b: `src/hb-limits.hh`、`src/OT/glyf/Glyph.hh`、`src/hb-cff-interp-cs-common.hh`、`src/hb-subset-plan.cc`
- [ADR 0005](0005-conformance-tests.md)、[ADR 0011](0011-glyf-outlines.md)、[ADR 0021](0021-cff-outlines.md)、[ADR 0176](0176-type1-charstring-limits.md)
