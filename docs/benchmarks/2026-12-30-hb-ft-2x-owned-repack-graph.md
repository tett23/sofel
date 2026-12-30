# 既存 Serializer の作業用 Object を repack の graph へ移動する

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1、fat LTO、1 codegen unit、HarfBuzz `3df40d9b`。公開 Serializer の型とシグネチャを維持し、offset 解決後に所有している作業用 Object から graph を作る際の重複コピーを除いた。

既存 75 項目の `--once` は両側とも終了コード 0。cold 6、prepared 66、preprocess 3。実際のサブセット出力がある 72 項目で全バイト一致し、出力のない preprocess 3 項目は記録 marker が一致した。write の 83 テストと no-default-features の型・ビルド検査が通った。計時外の到達診断では、Noto Nastaliq Urdu の 512 と 1,400 文字、retain-gids 有無の 4 項目だけが overflow repack を通った。

| 比較範囲 | G/通常のサイクル数比 | 命令数比 | 経過時間比 |
| --- | ---: | ---: | ---: |
| 全 75 項目 | 0.9995 | 0.9991 | 1.0620 |
| repack 到達 4 項目 | 0.9729 | 0.9787 | 0.9663 |

対照と G を各 3 プロセス交互に実行した。比は項目ごとの中央値の幾何平均。全項目の HB に対するサイクル数比の幾何平均は 0.899→0.909、0.50 以下は 3→2 件だった。到達項目では 4 件合計の確保回数が 458,504→390,416（−14.85%）、確保要求バイト数が 972,705,280→969,760,860（−0.30%）、各呼び出しの生存バイト数のピークを足した値が 79,847,796→73,017,392（−8.55%）だった。確保の値は overflow checks を無効にした debug の計時外の診断である。Serializer 単体の容量を示す値ではない。

1,400 文字の Noto Nastaliq Urdu の sofel の計時区間を採取し、両版で `resolve_graph_overflows` 以下のスタックを確認した。対象 4 項目の命令数には改善があったが、全体のサイクル数はほぼ同じだった。queue と set の個別候補は同じ repack 経路を対象とするので、ここでは未試行として記録する。

- [全項目・到達項目の集計](../research/2026-12-30-hb-ft-2x/raw/owned-repack-g-summary.json)と[到達診断](../research/2026-12-30-hb-ft-2x/raw/owned-repack-g-reached.err)
- [通常版](../research/2026-12-30-hb-ft-2x/raw/owned-repack-g-control-profile.txt)と[変更版](../research/2026-12-30-hb-ft-2x/raw/owned-repack-g-trial-profile.txt)の CPU プロファイル
- [対照](../research/2026-12-30-hb-ft-2x/raw/owned-repack-g-alloc-base.err)と[変更版](../research/2026-12-30-hb-ft-2x/raw/owned-repack-g-alloc-g.err)の確保診断
- [試行差分](../research/2026-12-30-hb-ft-2x/owned-repack-g-trial.patch)
