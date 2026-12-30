# ADR 0264: gvar の FreeType 算術で元の点列のコピーを省く試行

Status: proposed

## 文脈

可変グリフのアウトライン取得は、2026-12-30 の予備計測で RobotoFlex の `outline 48px wght=500` が FreeType 比 2.14、HarfBuzz 比 2.67 だった。CPU プロファイルでは `gvar::apply_ft` が上位に現れた。このため、グリフごとの点列コピーを省く試行を行う。

## 調査した事項

現在の `apply_ft` は `points` を `scratch.original` に複製し、全点分の `scratch.out` と `scratch.explicit` を初期化している。`points` にデルタを書き戻す処理は関数の末尾にある。疎なタプルの補間は元の点列と `scratch.out` の双方を読む。既存の root [ADR 0254](0254-zero-alloc-gvar-streaming-outline-and-cff-accel.md) は暖機後のゼロ確保を要求している。

## 実装すること

`apply_ft` の計算中は入力の `points` を元の点列として読む。`scratch.original` は利用せず、`scratch.out` と `scratch.explicit` は疎なタプルが現れたときだけ長さと初期値を整える。デルタの算術と加算順序を保ち、成功時の最後のループまで `points` を書き換えない。同じソースと比較ライブラリを使って、変更前後の出力照合、プロファイル、CPU サイクル数と命令数を記録する。

## 実装しないこと

`gvar` のデコード方法、HarfBuzz 算術、公開 API は変更しない。

## 不変条件

- I1: 同じ `gvar`、座標、点列から得る戻り値と点列が変更前後で一致する。
- I2: エラー時の入力点列は変更前後とも変わらない。
- I3: 同じ `FtScratch` で密なタプルと疎なタプルを交互に実行しても結果が一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `gvar` のないグリフ | `Ok(false)` と入力点列 | I1 |
| 点が 4 個未満 | `Err(InvalidData)` と入力点列 | I2 |
| 全点を指定するタプル | 既存の各点の値 | I1, I3 |
| 一部だけ指定するタプル | 補間後の各点の値 | I1, I3 |
| 不正なタプル | エラーと入力点列 | I2 |

## 受けいれ条件

- A1: 既存の gvar テストと新しい境界テストが通り、変更前後のベンチマーク出力が一致する。
- A2: 同条件の前後で可変アウトラインの CPU サイクル数と命令数を採り、採否を記録する。
- A3: 同じ項目の前後プロファイルを採り、取得失敗時は理由を記録する。

## テスト設計

`adr0264_i1_dense_tuple_skips_sparse_work_buffers` は密なタプルの結果と一時領域を照合する。`adr0264_i2_short_points_leave_input_unchanged` は短い入力のエラーと入力点列を照合する。既存テストに root ADR 0264 I3 を追加した `adr0030_i7_adr0264_i3_generated_phantom_deltas_and_ft_tuple_order` は同じ `FtScratch` を使う反復で疎なタプルを含む結果を照合する。A1 は `sofel-bench --once`、A2 は `SOFEL_PAIRED`、A3 は `sample` で確かめる。

## トレードオフ

元の点列を直接参照するため、`apply_ft` の計算中に入力点列を書き換える後続の変更はできない。疎なタプルの一時列は引き続き必要になる。

## 参考文献

- [root ADR 0254](0254-zero-alloc-gvar-streaming-outline-and-cff-accel.md)
- [予備計測](../benchmarks/2026-12-30-hb-ft-2x-focused-baseline.md)
- [gvar の実装](../../crates/sofel-font/src/var/gvar.rs)
