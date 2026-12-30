# ADR 0366: Native TrueType の完成した glyph slot を bounded に保持する

Status: rejected

## 文脈

[root ADR 0354](0354-experiment-native-prepared-simple-geometry.md) は命令なし単純glyphのhint前の点を保持し、復号を省いた。命令を実行するComfortaaなどではVMを毎回走らせる。[root ADR 0363](0363-experiment-native-geometry-lazy-first-use.md) は最初のnative loadにcacheを作らず、2回目以降の保持へ遅らせた。現在の`Outlines::load_native_truetype`は、同じglyphとsizeを繰り返しても、size準備、輪郭の組立、hint、phantomからのadvance計算を通る。成功済みの完成slotを保持すればこれらをまとめて省けるが、hint前の保持も残すと点配列を二重に持つ。

## 決定

固定0363版のpre-hint `PreparedSimpleCache`を置き換え、`Outlines`の同じlocationの寿命内で、成功したnative TrueType loadの完成slotだけをimmutableに保持する。cacheのキーはglyph ID、ppem、target、VM versionとし、locationは`Outlines`の境界に含める。保存する値はhintとphantomによる位置調整後の点、生タグ、輪郭終点、4個のphantom、`OutlineInfo`、advanceである。cache hitでは`Scratch::clear`後にこれらをコピーし、VM準備と実行を省く。scratchへの斜体などの後処理は保存値を変えない。`Outlines::clone`は公開済みcacheを共有し、`with_location`は空のcacheを作る。

cacheは固定slot数と各slotの実データ量を上限約4MiB内に制限する。最初のnative loadではcacheを確保せず、2回目以降の成功だけを格納候補とする。衝突、上限超過、保存用配列の確保失敗は従来のロードへ戻す。VARC、CFF、エラー、異なるsize・target・version・locationは誤ってhitさせない。glyph内部のhint、複合、空glyphの既存経路とエラー順を変更しない。公開APIとnative size準備の保持方式は維持する。

## 受けいれ条件

- 最初のロードにcache確保がないこと、2回目の成功後の保持量とhit、衝突・上限・確保失敗のfallbackを短いtestで確認する。clone、with_location、ppem変更、Normal/Light混在、同一glyph反復、Scratchの斜体変形後の再loadを計時外で完全照合する。
- 固定5フォントのFreeType v40 Normal/Light全15,498件とfresh face cold30組について、点座標、生タグ、輪郭終点、phantom、`OutlineInfo`、advance、成否を比較する。計時に使う対照と試行のfat LTO、1 codegen unit、debug level 1、C参照ライブラリ、featureを揃える。
- warm10、fresh face cold10、first load5を各3組交互に測り、前後のRobotoとComfortaaをCPU sampleする。完成slotを保持する効果は反復したwarm loadだけに帰属し、coldの費用と切り分ける。実保持量、hit/miss、採否、失敗をresearchとbenchmark snapshotに保存する。
