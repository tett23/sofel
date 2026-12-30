# 直接ラスタの小さい除数に逆数表を使う試行

root [ADR 0326](../adr/0326-experiment-raster-small-divisor-reciprocal.md) では、root [ADR 0308](../adr/0308-experiment-batched-ft-integrated-measurement.md) の描画統合版で斜辺がセル境界を越えるときの `u32::MAX / divisor` を、除数 0〜4,095 に限り 16 KiB の固定表から読んだ。対照の走査順、セル値の更新と画像への変換を保った。Apple M1 Max、macOS 27.0、rustc 1.100.1 で計測した。試行は fat LTO、codegen-units=1、`-j2` の release ビルドで 5 分 07 秒だった。

unit test 30 件と points の integration test 2 件が通った。前者では除数 0〜8,191 と大きい除数の逆数を従来式と比較した。後者は乱数輪郭 60,000 件と従来経路に戻る条件を検査した。非計時照合では、100／1,000／10,000 字の 5／40／440 行について、sofel の draw、copy と HB+FT の全 glyph の位置と画像が一致した。対照の検証出力 9 行とも一致した。

## 計測

標準 QoS で前後 3 プロセスずつを交互に実行した。各 warm 計測は 12 ラウンドで、100／1,000／10,000 字のバッチは 32／8／2 回。以下はラウンド中央値のプロセス中央値である。対 HB+FT 比は同じラウンド内で計算した値の中央値。準備を含む cold は各プロセスで一度計った。

| 入力 | warm 自前サイクル 試行／対照 | warm 自前命令数 試行／対照 | warm 対照／HB+FT | warm 試行／HB+FT | cold 対照／HB+FT | cold 試行／HB+FT |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 100 字 | 1.075 | 1.015 | 0.462 | 0.512 | 0.757 | 0.828 |
| 1,000 字 | 1.036 | 1.018 | 0.562 | 0.593 | 0.648 | 0.734 |
| 10,000 字 | 1.016 | 1.016 | 0.607 | 0.627 | 0.698 | 0.709 |

100 字で HB+FT の 0.50 以下だったのは対照が 2/3、試行が 1/3 だった。他のサイズの warm と、全サイズの cold は両版とも中央値が 0.50 を上回った。ホストの負荷平均は約 465〜479 で、他のビルドも進行していた。命令数とサイクル数は warm の全サイズで増えたため、この試行は採用を見送った。

## CPU プロファイル

1,000 字の sofel を標準 QoS で各 4 秒、1 ms 間隔で採取した。主スレッドは対照 3,072、試行 2,241 標本。最多だった `Rasterizer::render_points` のトップスタックは 1,332/3,072（43.4%）と 967/2,241（43.2%）だった。逆アセンブルでは関数内の静的な `udiv` の命令位置が 32→64、次のテキストシンボルまでの長さが 15,388→16,976 バイトとなった。これはコード配置の差を示す。定数表に当たった除数の割合と実行した除算数は計数していない。

- [100 字](../research/2026-12-30-hb-ft-2x/raw/raster-reciprocal-100-summary.tsv)、[1,000 字](../research/2026-12-30-hb-ft-2x/raw/raster-reciprocal-1000-summary.tsv)、[10,000 字](../research/2026-12-30-hb-ft-2x/raw/raster-reciprocal-10000-summary.tsv)、[計測スクリプト](../research/2026-12-30-hb-ft-2x/run-raster-reciprocal.zsh)
- [対照の CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/raster-reciprocal-control-profile.txt)、[試行の CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/raster-reciprocal-trial-profile.txt)、[逆アセンブル集計](../research/2026-12-30-hb-ft-2x/raw/raster-reciprocal-disassembly.tsv)
- [出力照合](../research/2026-12-30-hb-ft-2x/raw/raster-reciprocal-preflight.out)、[unit test](../research/2026-12-30-hb-ft-2x/raw/raster-reciprocal-tests.log)、[points test](../research/2026-12-30-hb-ft-2x/raw/raster-reciprocal-points-test.log)
