# ADR 0271: load_simple の flags 展開と座標復号を試す

Status: discarded

## 文脈

HB+FT の文字列描画に直接ラスタ描画を適用した後も、TrueType 輪郭の読み込みが残る。計測側の `raster-strings-trial-profile.txt` は 1,856 標本中、`Points::next` に 89 標本、`Glyph::simple` に 53 標本を記録した。`Outlines::load` の simple glyph は、点ごとに repeat flag と x/y delta を iterator で復号する。旗の展開を caller の再利用可能な scratch に移し、点の座標を連続して復号する効果を隔離して測る。

## 調査した事項

root [ADR 0254](0254-zero-alloc-gvar-streaming-outline-and-cff-accel.md) は可変輪郭の確保と復号、root [ADR 0255](0255-direct-dense-rasterizer-and-simd-sweep.md) は直接ラスタ描画を対象とする。現在の `Simple::points` は各点で flag の repeat と x/y delta を読み、`load_simple` はその結果を points と tags に積む。`Glyph::simple` は輪郭終端、repeat 数、座標列の長さを先に検証する。静的 `draw_simple_streaming` と CBox 同時計算は別経路なので、この試行の対象に含めない。

## 実装すること

基準コミット `675e3109` の隔離コピーで、`Outlines::load` から呼ぶ `load_simple` の simple glyph 読み込みに限り、repeat flags を一度展開して caller の `Scratch` に保持する。検証済みの x/y 列をスカラーで連続復号し、既存と同じ未スケール座標、tags、輪郭終端を作る。ヒント処理で必要な生座標も同じ意味で供給する。点数上限と失敗時のエラーを保ち、gvar、HVAR、phantom、座標の丸めを変えない。

## 実装しないこと

静的 `draw_simple_streaming`、CBox 同時計算、`poc/2x-outline` の `SimpleHeader` 等の一括移植は行わない。

## 不変条件

- I1: repeat flags と x/y delta の不足または過剰を基準と同じ失敗として扱い、点数上限を越えない。
- I2: 各点の未スケール座標、on-curve/cubic tags、輪郭終端、命令は基準と一致する。
- I3: gvar、HVAR、phantom、hinting およびスケーリング後の丸めは基準と一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| repeat なしと連続 repeat | 同じ点列と tags | I1, I2 |
| 負の long delta と座標の飽和境界 | 同じ座標 | I2, I3 |
| 切れた flags・x/y・命令と repeat 過剰 | 同じエラー | I1 |
| 可変・hinted・複合 glyph 内の simple | 同じ輪郭と phantom | I2, I3 |

## 受けいれ条件

- A1: 既存の glyf と outline のテストが通り、境界入力の出力とエラーが基準と一致する。
- A2: 同一入力の unhinted/hinted・可変/静的の点、tags、輪郭終端、phantom、CBox が一致する。
- A3: 同じ文字列条件の profiler とベンチマークで、総標本・経過時間・CPU サイクル数を記録する。

## テスト設計

`A1` は repeat なし・最大 repeat・短い座標列・不正な輪郭終端の既存テストと境界テストを実行する。`A2` は既存の可変と hinted load の検査を実行する。`A3` は基準版と試行版を同じフォント、文字列、描画条件で交互に計測し、出力が一致するケースだけ性能判定に使う。

## トレードオフ

展開済み flags の caller scratch は点数分のメモリを使う。反復使用では再確保を避けられるが、短い glyph では展開の費用が復号の節約を上回り得る。改善しない結果も research に記録する。

## 参考文献

- [root ADR 0254](0254-zero-alloc-gvar-streaming-outline-and-cff-accel.md)
- [root ADR 0255](0255-direct-dense-rasterizer-and-simd-sweep.md)
- [glyf の点復号](../../crates/sofel-read/src/glyf.rs)
- [outline の読み込み](../../crates/sofel-outline/src/lib.rs)
- 計測側チェックアウトの `docs/research/2026-12-30-hb-ft-2x/raw/raster-strings-trial-profile.txt`。
