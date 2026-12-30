# ADR 0326: 直接ラスタで小さい除数の逆数を表引きする試行

Status: discarded

## 文脈

[root ADR 0321](0321-experiment-simple-glyf-validated-flags.md) の対照で、1,000 字の標準 QoS の CPU プロファイルでは `Rasterizer::render_points` が最も多く採取された。
直接ラスタの `Canvas::walk` は、斜辺ごとに `abs(dx)` と `abs(dy)` で `u32::MAX` を割り、各セル境界の計算に使う。
入力ごとの違いは除数にあり、小さい除数の結果は固定値として共有できる。

## 決定

[root ADR 0308](0308-experiment-batched-ft-integrated-measurement.md) の描画統合版から、`Canvas::walk` の二つの除算だけを共通の逆数取得関数に置き換える。
0 から 4,095 までの固定表をコンパイル時に生成し、範囲外は既存の除算を使う。0 に対する返り値も従来の 0 とする。
1 セル内と垂直辺の処理、4 方向の走査、符号、境界の丸め、差分セルの書き込みおよび出力は維持する。

## 不変条件と受けいれ条件

- I1: 指定除数の逆数は従来と整数値が一致し、表の境界・範囲外で以前と同じ値を返す。
- I2: 既存の直接ラスタの乱数照合と fallback 検査が通る。HB+FT と同等な 100、1,000、10,000 字の 5、40、440 行について、全 glyph の位置と画像を照合する。
- A1: 固定三サイズを標準 QoS で各 3 プロセスずつ前後計時し、自前のサイクル数、命令数と HB+FT 比を記録する。
- A2: 1,000 字の同じ比較経路の CPU プロファイルを前後で採取する。

## トレードオフ

固定表のデータは 16 KiB である。キャッシュ負荷と範囲検査が除算の削減を上回る場合は、後退した条件を含めて記録する。

## 参考文献

- sofel、`crates/sofel-raster/src/direct.rs` の `Canvas::walk`。
- sofel、`docs/research/2026-12-30-hb-ft-2x/raw/glyf-expanded-control-standard-profile.txt`。
