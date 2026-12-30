# カラーグリフとビットマップの試行 (poc/2x-color)

比は sofel ÷ 相手のサイクル。LTO ビルド。土台は out/lto2.tsv (sofel f3cda04e)、結果は out/color4.tsv と out/color5.tsv。

## C1: ColorIndex (採用)
- 字形ごとの形式、COLRv0 の層の範囲、切り抜き箱の位置を先に引いておく索引 (crates/sofel-color/src/index.rs)。
- 大きさは、最初と最後の色つき字形の間の 1 字形につき 12 バイト。作るときに 65536 字形を引く。作る時間は未計測。
- 色の形式 HB 比 0.04〜0.24、COLRv0 の層 FT 比 0.26〜0.27、COLRv0 の描画 HB 比 0.13。

## C2: ビットマップ (採用)
- 行を丸ごと写す Decoder::copy_rows、25 ビット以下を u32 で読む経路、表を一度だけ引く BitmapTables。
- EBDT FT 比 0.42、ビットマップのデータ HB 比 0.05〜0.25。

## C3: 色つき字形の箱 (採用、未達が残る)
- 切り抜き箱と描画から求める箱を分けた。既定の位置では GlyphScratch を作らない。倍率 1 では丸めを通さない。
- 未達: HB 比で color-svg 0.53、color-cff 0.57、test_glyphs 0.95、Twemoji 1.08 (color4。color-cff は color5)。
- Twemoji と test_glyphs は層の輪郭の読み込み、color-cff は CFF の箱が占めるので、輪郭の試行に依存する。

## C4: COLRv1 の描画 (採用)
- 変動しない変形は、描画の命令列を作るときに求めておく (Op::Push)。
- パレットは描画の始めに一度だけ切り出す (Cpal::palette)。不透明度が 1 のときは丸めを通さない。
- ColorIndex::paint: 版 1 の表の検査 (v1_fits) を、索引を作るときに一度だけ行う。
- 変動しない切り抜き箱は整数のまま返す。
- FT 比: test_glyphs 0.76 → 0.52、noto_handwriting 0.70 → 0.41、color-cff 1.07 → 0.53。HB 比は 0.23〜0.29。
- 命令列をその場で読む変更 (最後のコミット) は未計測。

## ベンチの変更
- ColorIndex と BitmapTables は、HB と FT の face が持つ索引と同じく計測の外で作る。
- SOFEL_ONLY で sofel だけを動かせる。回数決めは 3 回の最短。
