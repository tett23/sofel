# 訓練と未学習入力を分離した Rust PGO

`675e3109`、Rust 1.100.1、LLVM 23.1.5、fat LTO、1 codegen unit、同じ HarfBuzz `3df40d9b` と FreeType `37515cf5` で比較した。ビルドと訓練は Apple M1 Max、macOS 27.0 で行った。

訓練は Roboto と SourceSansPro の 2 フォント、3 つの英語テキストに限定した。5 回とも各 35 項目で、1 回 3.8～4.9 秒だった。5 つの生プロファイルを約 0.2 秒で 3,145,392 バイトに統合した。ベンチマークの計測外ビルドは、通常版 916.3 秒、計装版 1,185.3 秒、PGO 使用版 510.9 秒だった。通常版は 9,088,168 バイト、計装版は 19,312,408 バイト、PGO 使用版は 9,197,960 バイトだった。

[訓練と未学習のファイルハッシュ](../research/2026-12-30-hb-ft-2x/raw/pgo-heldout-split.json)、[初回訓練の記録](../research/2026-12-30-hb-ft-2x/raw/pgo-train-1.log)、[統合ログ](../research/2026-12-30-hb-ft-2x/raw/pgo-merge.log)、[統合プロファイルのハッシュ](../research/2026-12-30-hb-ft-2x/raw/pgo-merged-profile-sha256.txt)。

## HB+FT の文字列描画

同じプロファイルを、固定文字列の描画を計測する別の Rust バイナリに適用した。ビルドでは未収集関数の警告が 974 件あった。通常版と PGO 版で sofel の全 655 行の出力はバイト単位で一致した。HB+FT とはそれぞれ 6/6、51/52、589/597 行のピクセルが一致した。

| 文字数 | PGO / 通常のサイクル数比 | 命令数比 | 通常版の HB+FT 比 | PGO 版の HB+FT 比 |
| --- | ---: | ---: | ---: | ---: |
| 100 | 0.924 | 0.928 | 1.143 | 1.089 |
| 1,000 | 0.882 | 0.938 | 0.953 | 0.996 |
| 10,000 | 0.946 | 0.936 | 0.993 | 0.941 |

5 回の中央値でプロセス内の比を求め、実行順を交替させた 3 反復の中央値を示す。文字列描画は両版とも `675e3109` の元の描画経路で、画像照合のために計測ハーネスを共通変更した。HB+FT と一致した 100 字では、3 回とも PGO 版の HB+FT 比が 1.05 を超えた。この系列には訓練と同じフォントの入力が含まれ得る。

汎用プロファイラ入口の初回は 100,000 種の文字を要求して停止した。利用できる 72,632 種から固定の文字列比較を行う入口に替え、CPU プロファイルを採取した。

[文字列描画の集計](../research/2026-12-30-hb-ft-2x/raw/pgo-combined-summary.tsv)、[全バイト照合](../research/2026-12-30-hb-ft-2x/raw/pgo-combined-byte-comparison.txt)、[初回プロファイル停止ログ](../research/2026-12-30-hb-ft-2x/raw/pgo-combined-normal-profile.err)、[通常版プロファイル](../research/2026-12-30-hb-ft-2x/raw/pgo-combined-normal-paired-profile.txt)、[PGO 版プロファイル](../research/2026-12-30-hb-ft-2x/raw/pgo-combined-used-paired-profile.txt)。

## 個別ベンチマークの 3 反復

通常・PGO 版を各 3 プロセスで実行し、順番を交替した。各実行結果は 387 行で、両版の計測外の事前照合は 399 件とも成功した。訓練に使ったフォント・項目の組と評価結果の積集合は 33 行だった。未学習の固定フォント・項目だけを選んだ集合も 33 行で、残り 321 行の中には訓練対象から除いた Roboto の subset と preprocess 5 行がある。

| 対象 | PGO/通常のサイクル数比の中央値 | 同じ比の最大値 |
| --- | ---: | ---: |
| 厳密な未学習 33 行 | 0.9514 | 2.1904 |
| 訓練した 33 行 | 0.8585 | 2.1957 |
| 全 387 行 | 1.0528 | 7.0608 |

厳密な未学習 33 行の PGO/通常比の中央値は、経過時間 0.8369、命令数 0.9506 だった。サイクル数が PGO によって半分以下になった行は 0 件だった。全体の最大回帰は `pixel loops bitmap embolden` で観測した。

| 厳密な未学習集合の参照 | 通常版の対参照サイクル数比中央値 | PGO 版の中央値 | 0.50 以下の項目数 |
| --- | ---: | ---: | ---: |
| HB、23 比較 | 1.0812 | 0.9845 | 4 → 4 |
| FT、16 比較 | 0.9970 | 0.8952 | 2 → 1 |

同一行の比を各反復の中央値から求めた。経過時間の改善が見られた一方で、全行のサイクル数比の中央値は増加したため、この一般向け設定の採用は見送った。最初の shaping の CPU サンプルは、主に計時前の出力照合で HarfBuzz を実行する区間を捉えた。PGO で変わる sofel 計時区間の比較には用いていない。続いて `SOFEL_ONLY=1 SOFEL_PAIRED_MS=18000` と `--filter "raster 96px"` を使い、実際のラスタ描画を両版で採取した。通常版の最多トップスタックは `BandView::line_general`、PGO 版は `render_loaded` で、PGO によるインライン化の違いを含む。

- [厳密な訓練・未学習の分類と集計](../research/2026-12-30-hb-ft-2x/raw/pgo-individual-summary.json)
- [通常版の第1反復](../research/2026-12-30-hb-ft-2x/raw/pgo-individual-normal-1.tsv)と[PGO 版の第1反復](../research/2026-12-30-hb-ft-2x/raw/pgo-individual-used-1.tsv)
- shaping 事前照合のプロファイル [通常版](../research/2026-12-30-hb-ft-2x/raw/pgo-individual-normal-profile.txt)と[PGO 版](../research/2026-12-30-hb-ft-2x/raw/pgo-individual-used-shape-preflight-profile.txt)
- ラスタ計時区間のプロファイル [通常版](../research/2026-12-30-hb-ft-2x/raw/pgo-individual-normal-raster-profile.txt)と[PGO 版](../research/2026-12-30-hb-ft-2x/raw/pgo-individual-used-raster-profile.txt)
