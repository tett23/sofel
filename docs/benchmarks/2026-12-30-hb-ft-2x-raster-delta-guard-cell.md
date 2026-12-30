# 直接ラスタの差分配列に折り返し用セルを追加する

## 比較条件

2026-12-30 に Apple M1 Max、macOS 27.0、rustc 1.100.1 で測った。直接ラスタへ i32 の追加セルを一つ入れ、二つ目のセルの加算が末尾を越えるときにそこへ加算した。輪郭走査後、sweep の前にその寄与を先頭セルへ wrapping 加算した。fat LTO、1 codegen unit とし、32 ppem の FT 互換描画で、標準 QoS の対照・試行を各 3 プロセス交互に計時した。別の試行のビルドが並行した可能性があり、経過時間よりプロセスのサイクル数と命令数を重視した。

ラスタの単体 30 件と輪郭比較 3 件が通った。折り返し、符号付きの加算、失敗後の再利用、乱数輪郭 60,000 例を含む。各プロセスで選んだ 5/6、40/52、440/597 行は対照・試行とも HB+FT と位置・画素が一致した。

## 結果

| 文字数 | warm 自前サイクルの試行 / 対照 | 自前の命令数の試行 / 対照 | warm 対照 / HB+FT | warm 試行 / HB+FT |
| --- | ---: | ---: | ---: | ---: |
| 100 | 1.105 | 1.091 | 0.492 | 0.532 |
| 1,000 | 0.990 | 1.006 | 0.569 | 0.558 |
| 10,000 | 0.933 | 1.003 | 0.587 | 0.587 |

試行で 10,000 字の自前サイクル数は 6.7% 減った。HB+FT のサイクル数も下がり、同サイズで参照比の改善は見られなかった。100 字では自前のサイクル数と命令数が増えたため、全サイズへの採用は見送った。

1,000 字の実行区間を両版で 4 秒、1 ms 間隔で CPU サンプリングした。対照では `render_points` がトップスタック 1,232/3,206 標本、試行では直接ラスタをインライン化した `render_loaded` が 995/2,889 標本で、両方の最多だった。関数の範囲と採取総数が異なる。最初は試行でも `render_points` 単体を逆アセンブルしようとしたが、独立したシンボルがなかった。呼び出し元を逆アセンブルすると、対照で更新のたびに二つのマスクがあった経路に対応する試行版では、一つのマスクで隣接セルへのアクセスが行われた。一部では `ldp` と `stp` のペアになった。

- [100 字](../research/2026-12-30-hb-ft-2x/raw/raster-delta-guard-summary-100.txt)、[1,000 字](../research/2026-12-30-hb-ft-2x/raw/raster-delta-guard-summary-1000.txt)、[10,000 字](../research/2026-12-30-hb-ft-2x/raw/raster-delta-guard-summary-10000.txt)の cold と warm の反復
- [対照の CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/raster-delta-guard-control-profile.txt)、[試行の CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/raster-delta-guard-trial-profile.txt)
- [対照の render_points](../research/2026-12-30-hb-ft-2x/raw/raster-delta-guard-control-render-points.asm)、[試行の render_loaded](../research/2026-12-30-hb-ft-2x/raw/raster-delta-guard-trial-render-loaded.asm)、[最初のシンボル指定の出力](../research/2026-12-30-hb-ft-2x/raw/raster-delta-guard-standalone-symbol-missing.log)
- [テストログ](../research/2026-12-30-hb-ft-2x/raw/raster-delta-guard-tests.log)、[試行差分](../research/2026-12-30-hb-ft-2x/raster-delta-guard-trial.patch)
