# CFF1 の展開済み輪郭を保持する試行

[root ADR 0355](../adr/0355-experiment-static-cff1-retained-geometry.md) の試行では、静的 CFF1 の展開済み輪郭を保持し、毎回ラスタ化した。CFF1 の 10,000 字で出力一致した 83 行の warm サイクル数は、HB+FT の 0.430～0.460 だった。同じ 4 MiB を glyf と CFF1 が共有する 523 行では 0.494～0.518 で、3 回中 2 回は 0.50 を超えた。

## 正しさと比較の範囲

root [ADR 0352](../adr/0352-experiment-static-cff1-integrated-admission.md) の短縮インタプリタは両版で使用した。同じバイナリで `SOFEL_0355_RETAIN_CFF1` のみを切り替えた。CFF1 の 1,000 字 8 行、10,000 字 83 行と、混在の 100、1,000、10,000 字の 5、48、523 行で、位置、glyph ID、cluster、送り、オフセット、画像の寸法と全画素が HB+FT と一致した。cold で採った画像と輪郭を保持した後の画像も同じだった。

- [差分](../research/2026-12-30-hb-ft-2x/retained-cff1-geometry-trial.patch)・[バイナリ SHA-256](../research/2026-12-30-hb-ft-2x/raw/retained-cff1-geometry-binary.sha256)
- CFF1 の [対照](../research/2026-12-30-hb-ft-2x/raw/retained-cff1-geometry-cff-control-verify.out)・[試行](../research/2026-12-30-hb-ft-2x/raw/retained-cff1-geometry-cff-trial-verify.out) と混在の [対照](../research/2026-12-30-hb-ft-2x/raw/retained-cff1-geometry-mixed-control-verify.out)・[試行](../research/2026-12-30-hb-ft-2x/raw/retained-cff1-geometry-mixed-trial-verify.out)

## 性能

各条件を同一プロセス内で 12 warm ラウンド、対照・試行を 3 組交互に計測した。表の対 HB+FT 比は対応するラウンドの CPU サイクル数比から各プロセスの中央値を取り、3 プロセスの中央値を示した。cold は各プロセス 1 回。ファイルの読み込みと照合は計時外に置いた。

| 入力 | 文字数 | 行 | warm 対 HB+FT | 試行の 3 回の範囲 | cold 対 HB+FT |
| --- | ---: | ---: | ---: | ---: | ---: |
| CFF1 | 1,000 | 8 | 0.432 → 0.300 | 0.281～0.305 | 1.019 → 0.983 |
| CFF1 | 10,000 | 83 | 0.611 → 0.458 | 0.430～0.460 | 0.829 → 0.944 |
| 混在 | 100 | 5 | 0.347 → 0.372 | 0.367～0.403 | 0.938 → 0.819 |
| 混在 | 1,000 | 48 | 0.475 → 0.427 | 0.419～0.444 | 0.739 → 0.828 |
| 混在 | 10,000 | 523 | 0.523 → 0.507 | 0.494～0.518 | 0.748 → 0.756 |

混在 10,000 字の warm の自前命令数のプロセス別中央値は、いずれも約 2.32 億でほぼ同じだった。実時間はホスト負荷により大きく振れた。

- CFF1 [1,000 字集計](../research/2026-12-30-hb-ft-2x/raw/retained-cff1-geometry-cff-summary-1000.tsv)・[10,000 字集計](../research/2026-12-30-hb-ft-2x/raw/retained-cff1-geometry-cff-summary-10000.tsv)
- 混在 [100 字集計](../research/2026-12-30-hb-ft-2x/raw/retained-cff1-geometry-mixed-summary-100.tsv)・[1,000 字集計](../research/2026-12-30-hb-ft-2x/raw/retained-cff1-geometry-mixed-summary-1000.tsv)・[10,000 字集計](../research/2026-12-30-hb-ft-2x/raw/retained-cff1-geometry-mixed-summary-10000.tsv)
- [実行スクリプト](../research/2026-12-30-hb-ft-2x/run-retained-cff1-geometry.zsh)・[CFF1 計時時刻と負荷](../research/2026-12-30-hb-ft-2x/raw/retained-cff1-geometry-cff-host.log)・[混在計時時刻と負荷](../research/2026-12-30-hb-ft-2x/raw/retained-cff1-geometry-mixed-host.log)

## 輪郭の保持容量と CPU プロファイル

CFF1 の 10,000 字は 1,424 件を 1,549,242 B で保持し、warm の 34,824 回すべてが hit した。混在の 10,000 字では 6,824 件を 4,194,295 B に保持した。warm の 206,808 回のうち hit は 165,984 回、拒否は 40,824 回だった。4 MiB に達したため、両フォーマットの輪郭を併せて保持すると約 20% が未保持で残った。

10,000 字の標準 QoS で両条件を各版 4 秒ずつプロファイルした。混在の `load_cff_at_accel` は対照 148/2,691 標本、試行 99/3,193 標本だった。`render_points` は双方で最大で、909/2,691 と 976/3,193 だった。

- [CFF1 の保持診断](../research/2026-12-30-hb-ft-2x/raw/retained-cff1-geometry-cff-diagnostic.err)・[混在の保持診断](../research/2026-12-30-hb-ft-2x/raw/retained-cff1-geometry-mixed-diagnostic.err)
- CFF1 [対照 CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/retained-cff1-geometry-cff-control-profile-10000.txt)・[試行 CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/retained-cff1-geometry-cff-trial-profile-10000.txt)
- 混在 [対照 CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/retained-cff1-geometry-mixed-control-profile-10000.txt)・[試行 CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/retained-cff1-geometry-mixed-trial-profile-10000.txt)
