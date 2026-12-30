# ADR 0340: FreeType 互換 gvar の整数 delta を直接乗算する試行

Status: discarded

## 文脈

[root ADR 0264](0264-experiment-gvar-ft-original-points.md) では、FreeType 互換 gvar の元の点列のコピーを省いた。試行後の CPU プロファイルでも `gvar::apply_ft` が上位だった。
tuple が持つ delta は符号付き 16 ビット整数である。現行の `apply_ft` は各 delta を 16.16 へ左シフトし、`FT_MulFix` 相当の丸めを行う。この入力では積が 65,536 の倍数なので、丸め後の値は delta と scalar の整数積を i32 へ飽和した値と等しい。

## 決定

[root ADR 0264](0264-experiment-gvar-ft-original-points.md) のコピー削減版を対照とし、`apply_ft` の dense と sparse の tuple で delta を反映する 4 箇所だけ、整数積を i32 に飽和する処理へ置き換える。
FreeType の補間、tuple の選択、phantom 専用経路、HarfBuzz の演算規則、公開 `mul_fix` は従来どおりとする。32 ビットを超える積は 64 ビットで求めて同じ境界に飽和する。

## 不変条件と受けいれ条件

- I1: すべての i16 delta と i32 scalar に対して、旧 `mul_fix` と整数積の飽和結果が一致する。
- I2: 同じ輪郭、位置、ppem の前後比較で全点・タグ・輪郭終点・cbox が一致する。FT との出力同等性が確かめられた条件のみ、FT に対する達成判定に含める。
- A1: 符号と飽和境界の厳密な比較、および既存 gvar テストと確保回数のテストを通す。
- A2: Roboto Flex と Source Serif の固定位置の輪郭を各 3 プロセスで前後計時し、Roboto Flex の前後の CPU プロファイルを採取する。

## トレードオフ

乗算だけが占める比率はプロファイルから分離できていない。デコード、輪郭の補間、描画の負荷が大きいケースでは、命令数が減っても全体への効果は限られる。

## 参考文献

- sofel、`crates/sofel-geom/src/fixed.rs` の `mul_fix`、`crates/sofel-font/src/var/gvar.rs` の `apply_ft`。
- sofel、`docs/benchmarks/2026-12-30-hb-ft-2x-gvar-and-unicode.md`。
