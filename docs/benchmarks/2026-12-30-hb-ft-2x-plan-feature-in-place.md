# ShapePlan の feature を同じ配列内でソート・統合する試行

root [ADR 0324](../adr/0324-experiment-shape-plan-feature-sort-in-place.md) の試行では、root [ADR 0318](../adr/0318-experiment-shape-plan-stage-feature-borrow.md) の stage 借用版を対照に、各 feature の `(tag, seq)` 順の安定ソートを不安定ソートに置き換えた。使用するキーは投入順まで区別する。同じ tag の統合には既存の作業配列を使った。Apple M1 Max、macOS 27.0、rustc 1.100.1 で計測した。両バイナリは同じ C 静的ライブラリを参照した。

`sofel-shape --lib` は 66 件が通った。対照と試行から統合部分を採った [独立比較](../research/2026-12-30-hb-ft-2x/plan-feature-in-place-differential.rs) では、simple と複雑な経路、重複 tag、global・range の混在を含む 200,000 組が一致した。4 フォントの 25,686 件では U/T/B が各版内で一致し、対照・試行間でも glyph ID、位置、cluster、flags の全出力がバイト一致した。Gulzar 追加系列の既知の 1 件は HarfBuzz と差があるため、その系列を対 HB 比から外した。

## 性能

各版について順序を反転した組を含む 3 組を測った。プロセスごとに同じ保持済み face から plan を 50 回構築・破棄した。表は、HarfBuzz と出力が一致する 7 条件の幾何平均である。試行／対照比は対応するプロセス組ごとの比の中央値、対 HB 比は各版のサイクル数中央値を同じ版の HB サイクル数中央値で割った値を使う。

| 経路 | warm サイクル数 試行／対照 | warm 命令数 試行／対照 | warm 対照／HB | warm 試行／HB | cold サイクル数 試行／対照 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 未準備の Font（U） | 1.064 | 0.999 | 11.399 | 10.591 | 0.926 |
| 検証済みの Font（T） | 1.009 | 0.985 | 0.826 | 0.728 | 0.849 |
| ShapePlanBuilder（B） | 1.016 | 0.985 | 0.807 | 0.716 | 1.022 |

Gulzar 基準系列の B は中央値どうしで試行／HB が 0.466 だったが、同一プロセス内の 3 反復では 0.466、0.702、0.606 だった。試行の B の自前サイクル数は 7 条件の幾何平均で 1.6% 増えた。ほかの試行のビルドと外部の処理が併走し、全体の負荷平均は計時の前後とも 470 を超えた。Gulzar の比を再現性のある 2 倍速とは扱わず、この変更は採用を見送った。

## CPU プロファイル

Gulzar 基準系列の warm B を前後で各 4 秒、1 ms 間隔で採取した。主スレッドの標本は対照 2,576、試行 2,492。表示された feature ソートのトップスタックは対照 222、試行 145、`MapBuilder::compile` 本体は 423 と 334 だった。各シンボルの標本数は処理費の相対的な分布を示す。全条件の速度の判定には通常計時のサイクル数を使った。

- [項目別集計](../research/2026-12-30-hb-ft-2x/raw/plan-feature-in-place-summary.tsv)、[計測時の負荷](../research/2026-12-30-hb-ft-2x/raw/plan-feature-in-place-measure-load.log)、[計測スクリプト](../research/2026-12-30-hb-ft-2x/run-plan-feature-in-place.zsh)
- [対照・試行の全出力照合](../research/2026-12-30-hb-ft-2x/raw/plan-feature-in-place-exact-preflight.log)、[照合コード](../research/2026-12-30-hb-ft-2x/plan-feature-in-place-exact-preflight.patch)、[unit test](../research/2026-12-30-hb-ft-2x/raw/plan-feature-in-place-tests.log)
- [対照の CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/plan-feature-in-place-control-profile.txt)、[試行の CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/plan-feature-in-place-trial-profile.txt)、[試行差分](../research/2026-12-30-hb-ft-2x/plan-feature-in-place-trial.patch)
