# 文字列描画の組み合わせ版に個別ベンチマークの PGO を適用する

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。フォント別レイアウト保持・直接描画・グレースケール行コピーの同じソースを使い、LTO と codegen unit を固定した。試行には、別の個別ベンチマークで Roboto と SourceSansPro の英語テキストから採取したプロファイルを使った。未収集関数の警告は 4,593 件だった。ビルドは通常版 2 分 48 秒、PGO 版 3 分 10 秒。バイナリはそれぞれ 4,910,584 バイト、5,451,448 バイトだった。

| 固定 100 字 | 通常版 | PGO 版 |
| --- | ---: | ---: |
| cold の自前サイクル数 | 1,495,056 | 1,190,438 |
| warm の自前サイクル数 | 809,274 | 862,647 |
| warm の自前命令数 | 2,362,283 | 2,372,651 |
| warm の HB+FT に対するサイクル数比 | 0.643 | 0.598 |

各版 3 プロセス。各プロセスの中央値を求め、3 回の中央値を示す。PGO 使用時のプロセス別の warm 比は 0.703、0.598、0.567。PGO 使用時の自前のサイクル数は warm で 6.6% 増え、採用を見送った。100、1,000、10,000 字の通常版と PGO 版の 655 行は全バイト一致した。HB+FT とも 100 字では 6 行すべてが一致した。

両版とも CPU サンプルの最多トップスタックは `render_points` だった。通常版は 61/170 標本、PGO 版は 707/1,524 標本だった。採取できた標本数の差が大きく、比率の変化はこの比較で確定していない。

- [100 字の全プロセス集計](../research/2026-12-30-hb-ft-2x/raw/combined-render-pgo-summary.tsv)と[全画像のバイト照合](../research/2026-12-30-hb-ft-2x/raw/combined-render-pgo-byte-comparison.txt)
- [通常版](../research/2026-12-30-hb-ft-2x/raw/combined-render-pgo-control-profile.txt)と[PGO 版](../research/2026-12-30-hb-ft-2x/raw/combined-render-pgo-trial-profile.txt)のプロファイル
- [PGO 使用時のビルドログ](../research/2026-12-30-hb-ft-2x/raw/combined-render-pgo-used-build.log.gz)と[入力プロファイルのハッシュ](../research/2026-12-30-hb-ft-2x/raw/combined-render-pgo-input-sha256.txt)
