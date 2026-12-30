# Source Han Sans の CFF CID を準備済み配列で照会する

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1、FreeType `37515cf5`、fat LTO、1 codegen unit。利用側が確保した 20,904 バイトの配列へ、charset の全 10,452 glyph の CID を展開した。既存の範囲索引は 12,276 バイト。全 glyph を従来の scalar、範囲索引、準備済み配列と FreeType の間で一件ずつ照合し、すべて一致した。短い作業領域、非 CID、範囲外を含む CFF のテスト 11 件が通った。

| 固定 Source Han Sans の照会 | sofel のサイクル数 | FreeType のサイクル数 | 対 FreeType 比 |
| --- | ---: | ---: | ---: |
| 範囲索引・順次 | 436,775 | 701,038 | 0.6233 |
| 配列・順次 | 17,981 | 703,594 | 0.0256 |
| 範囲索引・シャッフル | 436,848 | 701,255 | 0.6228 |
| 配列・シャッフル | 17,997 | 701,307 | 0.0257 |
| 開く・準備する・全 glyph を順次照会 | 314,377 | 970,318 | 0.3266 |

3 プロセスの中央値。比は同一プロセス内の比を 3 回集計した。ウォームの配列照会は順次・シャッフルとも 3 回すべてで 0.026 以下。open から全 glyph の照会まで含む条件でも 0.320～0.332 で、約 3.0～3.1 倍だった。固定の 1 フォントの測定である。

割り当て済みの領域へ配列を準備する費用は 133,301 サイクル、範囲索引の準備は 11,471 サイクル。単発の新規 face を開いて配列を準備するだけの費用は 289,812 サイクルで、FreeType の face を開く費用は 268,560 サイクルだった。既存の scalar API は従来の allocation-free で値を読む経路を保つ。

照会の CPU サンプルでは、範囲索引の最多はバイナリ検索を行う `CharsetIndex::sid` の 1,897 標本。配列ではインライン化された照会ループが 2,986 標本を占めた。

- [3 プロセスの集計](../research/2026-12-30-hb-ft-2x/raw/dense-cff-cid-summary.tsv)、[全 glyph の照合](../research/2026-12-30-hb-ft-2x/raw/dense-cff-cid-verify.err)、[単体テスト](../research/2026-12-30-hb-ft-2x/raw/dense-cff-cid-tests.log)
- [範囲索引](../research/2026-12-30-hb-ft-2x/raw/dense-cff-cid-range-profile.txt)と[配列](../research/2026-12-30-hb-ft-2x/raw/dense-cff-cid-dense-profile.txt)の CPU プロファイル
- [試行差分](../research/2026-12-30-hb-ft-2x/dense-cff-cid-trial.patch)
