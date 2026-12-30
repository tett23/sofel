# ADR 0321: simple glyf の検証時に flags を展開して描画へ渡す試行

Status: discarded

## 文脈

固定1,000字版の CPU profile では `Points::next`、`Glyph::simple`、`load_glyph` の合計が対照標本の20.37〜22.07%を占め、canvas copy 等は8.2〜11.1%だった。根拠は `docs/research/2026-12-30-hb-ft-2x/raw/ft-integrated-batched-control-profile.txt`、`raster-placement-scale-control-profile.txt`、`raster-delta-guard-control-profile.txt` にある。この割合は標本の所在であり、取り除ける時間の割合ではない。

`crates/sofel-read/src/glyf.rs` の `parse_simple` は flags の repeat と座標ストリーム長を検証する。既存の `Points::next` は同じ flags を再読して座標を復元する。`crates/sofel-outline/src/lib.rs` の `load_simple` は点数上限を確認し、座標とタグを caller-owned `Scratch` に格納する。[root ADR 0282](0282-experiment-streaming-glyf-simd-decode.md) の検証後 SIMD とは別の一要因として、検証時の flags 展開が有効か調べる。

## 実装すること

`sofel-read` に allocation-free の opt-in API を追加し、simple glyf の検証走査中に repeat を展開して呼出側の byte slice に flags を書く。既存の `simple` と `points` の入口は維持する。呼出側が容量を満たさない場合と、非default variation、hinting、unsupported/extended glyph は既存経路へ戻す。`sofel-outline` の caller-owned `Scratch` は flags 用領域を再利用し、対応する通常 simple glyph だけで検証済み flags と座標ストリームから同じ点とタグを格納する。flags の再走査を増やす実装や、別の SIMD・canvas 処理は混ぜない。

## 不変条件

- I1: `sofel-read` の既存 API と allocation-free 性を保ち、同じ malformed glyph に同じエラー優先順を返す。
- I2: 点数・contour 上限、座標の saturating/wrapping、OVERLAP_SIMPLE とタグ、phantom、fallback の結果を保つ。
- I3: 固定3サイズの出力とエラー、点・タグ・advance を対照と一致させる。
- I4: 基準と試行の C 参照、入力、feature、CPU 条件をそろえ、paired benchmark と CPU sample を両側で採る。

## 検査と判定

最初に既存の `glyf` と `outline` の境界テストへ、repeat、末尾、overrun、座標飽和、unsupported fallback を追加して短いテストを `-j2` で実行する。release build の後、計時の前に固定3サイズの同一出力と、実際に新経路へ入った glyph 数を非計時で確認する。新経路に入る範囲を安全に確定できなければ、診断だけを保存して性能比較を見送る。比較できる場合は固定3サイズを3反復以上 paired 計測し、CPU sample とともに成功・失敗を `docs/research/2026-12-30-hb-ft-2x/` に追記し、計測スナップショットを `docs/benchmarks/` に新規保存する。2倍判定には出力が一致した同一条件だけを用いる。
