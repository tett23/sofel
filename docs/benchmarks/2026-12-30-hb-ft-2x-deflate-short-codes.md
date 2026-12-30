# 混在描画における DEFLATE の短い符号の表引き

Apple M1 Max、macOS 27.0 で、直接ラスタライズ版を対照にして、DEFLATE の短い canonical code の 8 bit 表引きを追加した。
100、1,000、10,000 字の混在文字列の先頭シードで、各バイナリが sofel と HB+FT を同一プロセス内で 5 回交互に実行した。
表は各反復の CPU カウンターの比の中央値である。

| 文字数 | 試行対対照のサイクル数比 | 命令数比 | 試行版の HB+FT サイクル比 |
| ---: | ---: | ---: | ---: |
| 100 | 0.941 | 0.974 | 2.140 |
| 1,000 | 1.015 | 0.957 | 1.055 |
| 10,000 | 1.007 | 0.945 | 0.898 |

sofel の前後で、全反復の成功数、フォールバック数、エラー数、画素数、画素値の総和が一致した。
HB+FT とは全サイズで出力集計に差があり、表の HB+FT 比は参照値である。
sofel-inflate のテストは 12 件成功し、Wuffs 参照テスト 1 件は既存設定により実行対象外だった。

前の CPU プロファイルの最多は `blocks::compressed` だった。
後のプロファイルでは `Rasterizer::render_points` が最多で、`ShortTable::symbol` が次いだ。
1,000 字と 10,000 字でサイクル数は減らなかったため、混在描画の高速化策としての採用は保留する。

[基準版の生ログ](../research/2026-12-30-hb-ft-2x/raw/inflate-mixed-generic.txt)と[試行版の生ログ](../research/2026-12-30-hb-ft-2x/raw/inflate-mixed-trial.txt)、[前](../research/2026-12-30-hb-ft-2x/raw/inflate-mixed-generic-profile.txt)と[後](../research/2026-12-30-hb-ft-2x/raw/inflate-mixed-trial-profile.txt)のプロファイルを保存した。
