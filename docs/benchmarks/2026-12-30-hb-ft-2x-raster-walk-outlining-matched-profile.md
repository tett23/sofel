# 直接ラスタの方向別 walk を同じ release 設定で再計測した結果

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。root [ADR 0338](../adr/0338-experiment-direct-raster-walk-outlining.md) の方向別 `Canvas::walk` に付けた `#[inline(never)]` を再計測した。[初回の試行](2026-12-30-hb-ft-2x-raster-walk-outlining.md)では、試行バイナリの Cargo release profile が対照と異なっていた。固定 root [ADR 0308](../adr/0308-experiment-batched-ft-integrated-measurement.md) の対照に揃えて fat LTO、codegen-units 1、debug 1 で試行をビルドした。計測プログラム、sofel-raster、sofel-outline の profile fingerprint は前後で一致した。固定 5/40/440 行について、位置と画像の HB+FT 照合を含む 9 行の出力が既存の照合と全 6 プロセスで一致した。

各プロセスで cold を 1 回、warm を 12 回採り、2 組目は試行を先に実行した。自前の比は組内の試行/対照比の 3 組の中央値、HB+FT 比は各プロセスの対応する比の中央値を集計した。1 分ホスト負荷平均は 409～463 だった。

| 文字数 | 自前 warm サイクル | 自前 warm 命令 | 自前 warm 経過時間 | 対照 warm / HB+FT | 試行 warm / HB+FT | 自前 cold サイクル |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 100 | 1.065 | 1.082 | 1.825 | 0.467 | 0.519 | 0.947 |
| 1,000 | 1.041 | 1.097 | 1.080 | 0.593 | 0.613 | 1.080 |
| 10,000 | 1.068 | 1.091 | 1.890 | 0.613 | 0.614 | 1.047 |

試行の warm は全サイズでサイクル数と命令数が増えた。HB+FT の半分以下を 3 回とも満たしたサイズはなく、この差分の採用を見送る。1,000 字の warm を 4 秒ずつ採った CPU sample では、対照の主スレッド 3,236 標本のうち `render_points` がトップスタックに 1,241 標本あった。試行は主スレッド 2,852 標本で `render_loaded` が 880 標本、方向別 `Canvas::walk` のうち上位二つが 106 と 74 標本だった。

- [release fingerprint](../research/2026-12-30-hb-ft-2x/raw/raster-walk-outline-fat-fingerprints.txt)、[ビルドログ](../research/2026-12-30-hb-ft-2x/raw/raster-walk-outline-fat-build.log)、[実行手順](../research/2026-12-30-hb-ft-2x/run-raster-walk-outline-fat.zsh)
- [100 字集計](../research/2026-12-30-hb-ft-2x/raw/raster-walk-outline-fat-summary-100.tsv)、[1,000 字集計](../research/2026-12-30-hb-ft-2x/raw/raster-walk-outline-fat-summary-1000.tsv)、[10,000 字集計](../research/2026-12-30-hb-ft-2x/raw/raster-walk-outline-fat-summary-10000.tsv)
- [対照プロファイル](../research/2026-12-30-hb-ft-2x/raw/raster-walk-outline-fat-control-profile.txt)、[試行プロファイル](../research/2026-12-30-hb-ft-2x/raw/raster-walk-outline-fat-trial-profile.txt)
