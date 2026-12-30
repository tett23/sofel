# 静的 glyf の描画前の輪郭を保持する試行

[root ADR 0346](../adr/0346-experiment-retained-static-glyf-geometry.md) の試行では、静的 glyf の点・タグ・輪郭終点・輪郭情報を保持し、使用のたびにラスタ化した。固定 1,000 字から同等の描画条件を満たす 40 行を選ぶと、warm のサイクル数は HB+FT の 0.440～0.475 だった。10,000 字の 440 行は 0.543～0.559。cold は全サイズで 0.50 を上回った。

## 出力照合

[root ADR 0308](../adr/0308-experiment-batched-ft-integrated-measurement.md) の隔離版に試験機能を追加した。同一 fat LTO バイナリを使い、`SOFEL_0346_GEOMETRY=1` の有無で保持を切り替えた。固定 100、1,000、10,000 字から選んだ 5、40、440 行は、保持前後で glyph の位置、画像の寸法と全画素が HB+FT と一致した。保持済みの同じ行を再度描画しても全出力が一致した。衝突時の拒否、異なる ppem、世代切替とバイト上限を検査する合成テストは 1/1 通過した。

- [計測の差分](../research/2026-12-30-hb-ft-2x/retained-glyf-geometry-trial.patch)・[合成テスト](../research/2026-12-30-hb-ft-2x/raw/retained-glyf-geometry-tests.log)・[対照の照合](../research/2026-12-30-hb-ft-2x/raw/retained-glyf-geometry-control-verify.out)・[試行の照合](../research/2026-12-30-hb-ft-2x/raw/retained-glyf-geometry-trial-verify.out)

## 計測結果

標準 QoS で 3 組を計測した。各プロセスの warm は 12 ラウンド。1 ラウンドでの処理回数は 100、1,000、10,000 字で 32、8、2 回。対 HB+FT 比は各ラウンドの比をプロセス内で中央値にした。表の対照と試行の値はさらに 3 プロセスの中央値を取り、対照に対する自前サイクルと命令の比は 3 組それぞれの比の中央値を取った。

| 文字数 | 自前 warm サイクル数比 | 自前 warm 命令数比 | warm 対 HB+FT | 試行の 3 回の範囲 | cold 対 HB+FT |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 100 | 0.826 | 0.793 | 0.478 → 0.385 | 0.368～0.403 | 0.793 → 0.932 |
| 1,000 | 0.827 | 0.746 | 0.593 → 0.459 | 0.440～0.475 | 0.700 → 0.774 |
| 10,000 | 0.913 | 0.876 | 0.587 → 0.547 | 0.543～0.559 | 0.669 → 0.654 |

warm の自前壁時計の試行/対照比は、組ごとの中央値で 100 字 1.151、1,000 字 0.842、10,000 字 0.874 だった。ホストの 1 分負荷平均は 375～383 で、壁時計と cold の組間変動が大きかった。100 字の 3 回すべてで CPU サイクル数の対 HB+FT 比は 0.50 以下だったが、同じ環境で自前壁時計の再現性は確認できなかった。

- [100 字集計](../research/2026-12-30-hb-ft-2x/raw/retained-glyf-geometry-summary-100.tsv)・[1,000 字集計](../research/2026-12-30-hb-ft-2x/raw/retained-glyf-geometry-summary-1000.tsv)・[10,000 字集計](../research/2026-12-30-hb-ft-2x/raw/retained-glyf-geometry-summary-10000.tsv)
- [対照 1](../research/2026-12-30-hb-ft-2x/raw/retained-glyf-geometry-control-1.out)・[対照 2](../research/2026-12-30-hb-ft-2x/raw/retained-glyf-geometry-control-2.out)・[対照 3](../research/2026-12-30-hb-ft-2x/raw/retained-glyf-geometry-control-3.out)
- [試行 1](../research/2026-12-30-hb-ft-2x/raw/retained-glyf-geometry-trial-1.out)・[試行 2](../research/2026-12-30-hb-ft-2x/raw/retained-glyf-geometry-trial-2.out)・[試行 3](../research/2026-12-30-hb-ft-2x/raw/retained-glyf-geometry-trial-3.out)
- [ホスト負荷](../research/2026-12-30-hb-ft-2x/raw/retained-glyf-geometry-host.log)・[再現スクリプト](../research/2026-12-30-hb-ft-2x/run-retained-glyf-geometry.zsh)・[バイナリ SHA-256](../research/2026-12-30-hb-ft-2x/raw/retained-glyf-geometry-binary.sha256)

## CPU プロファイルと保持容量

1,000 字の描画を各 4 秒採取した。主スレッドのトップスタックでは、対照・試行の順に `Points::next` が 241/2,598 から 50/3,101、`load_glyph` が 134/2,598 から 44/3,101 に減った。`render_points` は両版で最大の項目で、1,158/2,598 から 1,667/3,101 を占めた。

計時外の診断で、100、1,000、10,000 字が保持した glyph は 73、739、3,365 件、slot と輪郭の計は 381,261、727,953、2,033,495 B だった。10,000 字は cold を含む 179,150 回の照会で 81,810 回が hit し、warm のみでは 171,984 回中 81,768 回だった。直接割当で衝突したキーは保持しないため、4 MiB の予算に達する前に未保持が残る。

- [対照プロファイル](../research/2026-12-30-hb-ft-2x/raw/retained-glyf-geometry-control-profile.txt)・[試行プロファイル](../research/2026-12-30-hb-ft-2x/raw/retained-glyf-geometry-trial-profile.txt)・[保持の診断](../research/2026-12-30-hb-ft-2x/raw/retained-glyf-geometry-diagnostic.err)
