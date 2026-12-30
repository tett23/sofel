# ADR 0266: 点列からの直接ラスタ描画を隔離試行する

Status: proposed

## 文脈

HB+FT の文字列描画との比較では、sofel の輪郭を `Pen` の中間コマンドへ変換する経路に時間がかかる。2026-12-30 の予備プロファイルで `BandView::line_general` が上位に現れ、掃引と conic の処理も現れた。既存の root [ADR 0255](0255-direct-dense-rasterizer-and-simd-sweep.md) は中間コマンドを省く直接描画を決めているため、その試作の描画部分だけを取り出して前後比較する。

## 調査した事項

`poc/2x-raster` の `e2fb3230` には、`sofel-raster` の `direct.rs`、`sofel-simd` の差分配列掃引、`sofel-glyph-render` の `render_loaded` からの呼び出しがある。同じブランチにはヒンティングと autofit の変更もある。試作の記録には直接経路で改善したラスタ項目と、アウトライン読込みが残る項目の両方が記載されている。

## 実装すること

`675e3109` を起点に隔離した作業ツリーで、直接描画に必要な `sofel-raster`、`sofel-simd`、`sofel-glyph-render` の変更だけを適用する。`render_loaded` は点列を直接描画できる入力では直接経路を選び、対象外では既存の `Pen` 経路を使う。各項目で変更前後の画素と失敗分類を照合し、同じフォントと入力の FreeType 単体および HB+FT 結合経路を測る。前後のプロファイル、CPU サイクル数、命令数、経過時間を記録する。

## 実装しないこと

ヒンティング、autofit、アウトライン読込みの試作はこの比較に含めない。

## 不変条件

- I1: 直接描画の対象となる点列では、既存経路と画素、位置、寸法が一致する。
- I2: 直接描画の対象外の点列は、既存経路で処理した結果とエラー分類が一致する。
- I3: 掃引の SIMD 実装は、対応するスカラー実装と画素および差分配列の後状態が一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空の輪郭 | 空の出力が一致する | I1, I2 |
| 単純な輪郭 | 画素と配置が一致する | I1, I3 |
| overlap を持つ輪郭 | 4×4 集約後の画素が一致する | I1, I3 |
| 直接経路の容量を超える輪郭 | 既存経路の結果と一致する | I2 |
| 箱の外へ出る点列 | 既存経路の結果と一致する | I2 |

## 受けいれ条件

- A1: `sofel-raster`、`sofel-simd`、`sofel-glyph-render` の関連テストと前後の出力照合が通る。
- A2: 同条件の FreeType 単体と HB+FT 結合経路の前後性能を保存する。
- A3: 前後の同じ項目の CPU プロファイルを保存し、採否を決める。

## テスト設計

`sofel-raster` の点列描画テストと `sofel-simd` のスカラー照合テストで I1 から I3 を確かめる。`sofel-bench --once` と文字列描画の出力照合で A1 を確かめる。`SOFEL_PAIRED` と文字列描画の計測で A2 を、`sample` で A3 を確かめる。

## トレードオフ

差分配列は大きいグリフの描画中にメモリを使う。点列が直接経路の条件を満たさない場合は既存経路の負荷が残る。

## 参考文献

- [root ADR 0255](0255-direct-dense-rasterizer-and-simd-sweep.md)
- [試行の研究記録](../research/2026-12-30-hb-ft-2x/README.md)
- `poc/2x-raster`、コミット `e2fb3230` の `crates/sofel-raster/src/direct.rs` と `crates/sofel-simd/src/lib.rs`
