# 命令のない TrueType の単純 glyph で作業領域の初期化を省く

## 比較条件

2026-12-30 に Apple M1 Max、macOS 27.0、rustc 1.100.1 で測った。縦 phantom の準備を省いた 0319 の試行版を対照とし、同じコードに空命令専用の経路だけを加えた。輪郭点の再復号と TrueType VM の作業領域の初期化を省き、タグと phantom の丸め結果を維持した。fat LTO、1 codegen unit、同じ C 静的ライブラリを用いた。

5フォントの 7,749 glyph に Normal と Light を適用した 15,498 件について、試行の出力と照合ログは FreeType v40 と全件一致した対照版とバイト一致した。synthetic 1件と、実データを用いた TrueType ヒントの既存 12 件も成功した。新規 face から同じ最初の glyph を読む非計時テストでは、5 フォント × 2 target × 3 回の 30 組で点座標、生タグ、輪郭終点、送り幅が FT と一致した。[cold face のテストログ](../research/2026-12-30-hb-ft-2x/raw/native-empty-glyph-zone-cold-test.log)を保存した。

`SOFEL_PAIRED_MS=150`、`--filter 'native hint 16px '` で対照→試行、試行→対照、対照→試行の順に採った。各プロセス 25 項目の出力を保存した。cold face は事前読込済みの同じフォント bytes から新規 face と size を用意する経路であり、保持済みの `Font` と `Scratch` を使って `Outlines` だけ作り直す first load の 5 項目は別に集計した。

## 結果

| 経路 | 項目数 | 自前サイクルの試行 / 対照 | 自前の命令数の試行 / 対照 | 対照 / FT | 試行 / FT |
| --- | ---: | ---: | ---: | ---: | ---: |
| warm、Normal・Light | 10 | 0.6383 | 0.6260 | 1.7824 | 1.1339 |
| cold face、Normal・Light | 10 | 0.9056 | 0.8964 | 0.5365 | 0.4851 |
| first load | 5 | 0.8913 | 0.8733 | 対象なし | 対象なし |

表は偶然の最短値を避けるため項目ごとの 3 プロセス中央値を使い、それらの比を幾何平均した。cold face は中央値が FT 比 0.50 以下の条件が 4/10 から 8/10 になった。試行の同 8 条件は各反復でも 0.50 以下だった。warm の 10 条件に FT 比 0.50 以下はなかった。

## CPU プロファイル

Roboto の warm Normal を sofel のみで 4 秒、1 ms 間隔で両版採取した。対照 3,190 標本のうち、トップスタックで `Points::next` は 1,271、`load_simple` は 754、`finish_hint_with_work` は 299。試行 2,248 標本のうち、`Points::next` は 780、`load_simple` は 376 で、`finish_hint_with_work` は上位 5 フレームに現れなかった。標本数と関数の構成は異なるため、削減率はプロファイルの標本数から求めない。

- [25項目の集計](../research/2026-12-30-hb-ft-2x/raw/native-empty-glyph-zone-summary.tsv)、[出力確認ログ](../research/2026-12-30-hb-ft-2x/raw/native-empty-glyph-zone-verify.err)、[試行の実装差分](../research/2026-12-30-hb-ft-2x/native-empty-glyph-zone-trial.patch)
- [対照のプロファイル](../research/2026-12-30-hb-ft-2x/raw/native-empty-glyph-zone-control-profile.txt)、[試行のプロファイル](../research/2026-12-30-hb-ft-2x/raw/native-empty-glyph-zone-trial-profile.txt)
