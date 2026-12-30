# ADR 0338: 直接ラスタの方向別 walk を呼出し可能な関数へ分ける

Status: discarded

## 文脈

[root ADR 0308](0308-experiment-batched-ft-integrated-measurement.md) の固定三サイズでは、FreeType と同じ位置・画像の5、40、440行を用いて描画を比較できる。`crates/sofel-raster/src/direct.rs` の `Canvas::line`、`conic` と方向別 `walk` は `#[inline(always)]` であり、固定対照の `Rasterizer::render_points` は次の text symbol まで15,388 Bあった。1,000字の対照 CPU sample では同関数が主スレッド3,072標本中1,332標本の上位 stack に現れた。機械語の複製を減らす単独の変更を試す。

## 調査した事項

`Canvas::line` は同一セルと垂直線を先に処理し、セル横断の斜線だけを `(dx > 0, dy > 0)` で4つの `walk::<RIGHT,UP>` に分ける。各方向の `walk` は整数の除算、セルごとの `udiv`、wrapping の差分更新を行う。呼出し側の `conic` は既存の `high()` 丸めで各線分を渡し、`cubic` も自分の分割点を `line` へ渡す。単一セル、垂直線、fallback は今回の対象ではない。

## 実装すること

[root ADR 0308](0308-experiment-batched-ft-integrated-measurement.md) の固定対照 binary を SHA-256 で識別し、source のみの隔離版を用意する。変更は `crates/sofel-raster/src/direct.rs` に限定し、方向別 `Canvas::walk::<RIGHT,UP>` の強制 inline を `#[inline(never)]` へ変える。4方向の const generic 特化は残す。`line`、`conic`、`cubic` からの呼出し境界だけを変え、引数、演算、走査順と `add` は保つ。計時入口とC参照は両版で同一にする。

対照と試行の Mach-O の関数シンボルと逆アセンブルを採り、`render_points`、方向別 `walk`、関連する呼出し側の機械語の長さを同じ規則で集計する。従来の15,388 Bの中でどの部分が外へ移ったかを分け、総量の変化と単一関数の変化を区別する。シンボルが統合・改名された場合は、その範囲を明記して推定値として扱う。

## 実装しないこと

4方向の式の統合、`udiv` と除算の置換、セル差分の保持やまとめ、`line` の単一セル・垂直線経路、`conic` の区分点と `high()`、`cubic` の分割、Fallback と公開 API は変えない。PGO や CPU 固有の最適化を重ねない。

## 不変条件

- I1: 同じ入力輪郭に対する差分配列の全要素、配置、画像、fallback とエラーは対照と一致する。
- I2: 斜線の4方向について `walk` が通るセルと各セルの wrapping 更新、境界での整数丸めは対照と一致する。
- I3: 固定100、1,000、10,000字の適用行5、40、440の全 glyph 位置と画像は対照・HB+FTと一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 同一セル、垂直線、4方向の斜線 | 既存の分岐と差分配列が一致 | I1, I2 |
| 水平・負座標・セル境界・MASK境界 | 丸めと wrapping が一致 | I1, I2 |
| conic と cubic、fallback の発生 | flatten 点、配置、画像が一致 | I1, I3 |

## 受けいれ条件

A1 は既存の直接ラスタ unit と60,000輪郭の乱数テストを通し、必要な境界を追加検査する。A2 は固定三サイズの5/40/440行で全 glyph の位置・画像と分類を対照およびHB+FTと照合する。A3 は対照と試行の関連関数の機械語サイズと15,388 Bとの差の内訳を保存する。A4 は各サイズ3組の交互プロセスでwarm/coldのcycles、instructions、ns、HB+FT比を記録する。A5 は1,000字の標準QoS warmを両版4秒ずつ CPU sample し、変更した呼出し境界と stack を確認する。失敗と未達も research に残す。

## テスト設計

`root_adr0338_i1_i2_*` は既存の線分・曲線・fallback と60,000輪郭の全セル比較を用いる。`root_adr0338_i3_*` は固定三サイズの既存計時外検証を再利用し、適用行数と位置・画像の出力を対照と byte 比較する。機械語長は同じ `nm` と逆アセンブルの方法で両版を読み、方向別特化と呼出し側を別表にする。

## トレードオフ

inline を外すとコードの複製は減り得るが、セル横断線分ごとの関数呼出し費用とレジスタ退避が増える。関数長の縮小だけで性能改善とは判断しない。シンボル長は配置とアラインメントを含むため、機械語本体の正確な命令数と区別する。

## 参考文献

- [root ADR 0308](0308-experiment-batched-ft-integrated-measurement.md)。固定三サイズの描画比較。
- [root ADR 0326 の逆アセンブル記録](../benchmarks/2026-12-30-hb-ft-2x-raster-reciprocal.md)。`render_points` の長さ15,388 Bと CPU sample。
- `crates/sofel-raster/src/direct.rs:68–225`。方向別 `walk` と呼出し側。
