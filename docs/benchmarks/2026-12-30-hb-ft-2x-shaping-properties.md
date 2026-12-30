# シェーピングでのカテゴリと結合クラスの同時照会

Apple M1 Max、macOS 27.0、rustc 1.100.1 上で、`675e3109` と、同じコードへカテゴリと結合クラスの組の照会を加えた試行版を比較した。
両方とも fat LTO と 1 codegen unit でビルドした。
参照は HarfBuzz `3df40d9b` である。
150 ms を目安とする計測を各条件で 3 回繰り返した。

29 項目の試行対対照比は、サイクル数の幾何平均 0.9987、命令数の幾何平均 0.9999 だった。
HB 比 0.50 以下は 3/29 で変化しなかった。
横書きデーヴァナーガリーのサイクル数中央値比は 0.941、命令数比は 0.998 だった。
縦書き日本語はサイクル数比 1.027、命令数比 1.002 だった。

両方の `--once` は終了コード 0 だった。
組の照会と単独 API の全点照合および再生成した表のバイト照合が成功した。
組の表は 28,640 バイトで、release ベンチマークの実行ファイルは 33,040 バイト増えた。
シェーピング全体のサイクル数減少は幾何平均 0.13% だったため、この表の追加は不採用とする。

Unicode の単独 API は別ハーネスでも再計測した。
4 単独属性のサイクル数比の中央値は 0.982 から 1.000、4 属性の一括実行は 1.007 だった。
[単独 API の集計](../research/2026-12-30-hb-ft-2x/raw/shape-props-unicode/summary.tsv)を保存した。

[項目別 TSV](../research/2026-12-30-hb-ft-2x/raw/shape-props-summary.tsv)、[再生成ログ](../research/2026-12-30-hb-ft-2x/raw/shape-props-regeneration.txt)、[対照版](../research/2026-12-30-hb-ft-2x/raw/shape-props-generic-profile.txt)と[試行版](../research/2026-12-30-hb-ft-2x/raw/shape-props-trial-profile.txt)のプロファイルを保存した。
両方でトップスタック最多は `apply_forward` だった。
