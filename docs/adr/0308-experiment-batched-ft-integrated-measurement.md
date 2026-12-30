# ADR 0308: FT メトリクス互換の固定三サイズで連続描画を比較する試行

Status: proposed

## 文脈

[root ADR 0298](0298-experiment-ft-metrics-render-integration.md) の適用行は固定 100、1,000、10,000 字で 5、40、440 行だった。ウォームの HB+FT 比が最小だった条件は順に 0.556、0.590、0.600 だった。
[root ADR 0305](0305-experiment-batched-workspace-measurement.md) では、100 字の全 6 行が一致する別系列において、連続実行とスレッド QoS を揃えると既存コードでも HB+FT 比が変動した。固定 5・40・440 行の系列にも同じ計測方法を適用し、[root ADR 0307](0307-experiment-raster-adjacent-cell-merge.md) の差分セル更新の効果を参照側の変動と区別する。

## 実装すること

同じ FT メトリクス、ShapePlan と作業領域の再利用、描画オプションを持つ [root ADR 0298](0298-experiment-ft-metrics-render-integration.md) の draw 版を対照とする。
試行版には [root ADR 0307](0307-experiment-raster-adjacent-cell-merge.md) の差分セル更新だけを適用する。同じ計測入口を両版で使い、カウンターによる描画の計装や PGO を含めない。
固定 3 サイズを同じ読み込み済み corpus 上で順に実行できるようにする。サイズが変わるときに各エンジンの plan、face、作業領域を新規に作る。

warm の一回の計測で固定 100 字系列を 32 回、1,000 字系列を 8 回、10,000 字系列を 2 回描画する。各反復は全適用行の shape、glyph 描画、合成を行い、合計時間とカウンターを反復数で割る。cold は各サイズで 1 回だけ処理して計測する。
標準 QoS と [root ADR 0305](0305-experiment-batched-workspace-measurement.md) と同じ QoS 指定を別プロセスで採取する。両エンジンと両版で同じ設定を使う。

## 受けいれ条件

- 3 サイズの適用集合が 5/40/440、全位置・画素の照合結果が同じ。適用外の行は基準の分類を維持する。
- 各条件を 3 プロセス交互に実行し、自前のサイクル数・命令数の変化と、対 HB+FT 比を併記する。参照側のサイクル数と QoS の戻り値も保存する。
- 対照と変更版の同じウォームの CPU プロファイルを保存し、cold と warm を区別した結果を research へ記録する。

## トレードオフ

連続反復の warm は単発での実際の遅延と異なる。別プロセスの cold は再現性に限界があるため、計測範囲と順番を記録する。
