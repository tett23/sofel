# HarfBuzz と FreeType の 2 倍の性能に対する、試行前の位置（2026-12-29）

## 概要

この記録は、`sofel` の速さを HarfBuzz と FreeType の 2 倍にする試行を始める前に、同じ入力で同じ処理をさせたときの比を測ったものである。
比は `sofel` の CPU サイクル数を相手の CPU サイクル数で割った値であり、`0.50` 以下を「2 倍に届いた」と数える。

既定のビルドでは、410 個の比較のうち 64 個が `0.50` 以下だった。
リンク時最適化を有効にし、コード生成の単位を一つにしたビルドでは、84 個が `0.50` 以下だった。
`sofel` のサイクル数は、387 項目の幾何平均でこのビルドの設定だけで 11% 減った。

## 測定経路

```mermaid
flowchart LR
  Data["同じフォントと同じ入力"] --> S["sofel"]
  Data --> F["FreeType（C の API）"]
  Data --> H["HarfBuzz（C の API）"]
  S --> R["一つのプロセスの中で短い組を交互に動かす"]
  F --> R
  H --> R
  R --> M["組ごとの最小のサイクル数、命令数、経過時間"]
```

## 環境と方法

計測は、ほかの作業が動いている Mac で行った。
開始の前後の load average は 20 から 140 で、論理 CPU は 10 個である。
このため経過時間ではなくサイクル数を比の指標とし、三者を交互に動かして、項目ごとに最小の組の値を採った。

| 項目 | 値 |
| --- | --- |
| `sofel` のコード | `f3cda04e` |
| 計測プログラム | `a515a0bd` に、`location` の項目が残す軸の値を戻す修正を足したもの（`bench/src/paired.rs`） |
| HarfBuzz | `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`（`-O2`） |
| FreeType | `37515cf56ba3349656049edbed89ffc6f6466f2d`（`-O2`） |
| CPU とメモリ | Apple M1 Max、64 GiB |
| OS | macOS 27.0 |
| コンパイラ | `rustc` 1.99.1、Apple clang 21.0.0 |
| サイクル数と命令数 | `proc_pid_rusage` の `ri_cycles` と `ri_instructions` |
| 1 項目の計測時間 | 既定のビルド 250 ms、リンク時最適化のビルド 150 ms。どちらも最低 3 組 |

結果が同じであることは、計測とは別に `sofel-bench --once` で確かめ、不一致は無かった。
このモードは、計測の対象を一度ずつ動かして、結果の値かハッシュを比べる。
点の数え方が違うなどの理由で値を比べない項目が一部にある。

同じコマンドは次のとおりである。

```sh
sh scripts/fetch-testdata.sh && sh scripts/fetch-fonts.sh && sh bench/build-c.sh
cargo build --release --manifest-path bench/Cargo.toml
for i in 0 1 2; do
  SOFEL_SHARD=$i/3 SOFEL_PAIRED_MS=250 SOFEL_PAIRED=base-$i.tsv bench/target/release/sofel-bench &
done
```

リンク時最適化のビルドは、`CARGO_PROFILE_RELEASE_LTO=fat`、`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`、`CARGO_PROFILE_RELEASE_PANIC=abort` を付けた。

## 結果

表の「届いた数」は比が `0.50` 以下の項目の数、「平均」は幾何平均である。
項目ごとの値は、生のデータの [base.tsv](2026-12-29-hb-ft-2x-baseline/base.tsv) と [lto.tsv](2026-12-29-hb-ft-2x-baseline/lto.tsv) にある。
集計は [summarize.sh](2026-12-29-hb-ft-2x-baseline/summarize.sh) で行った。

### 既定のビルド

| 処理 | 相手 | 項目数 | 届いた数 | 平均 | 最小 | 最大 | 最大の項目 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| advance | FT | 21 | 19 | 0.13 | 0.09 | 1.22 | AdobeVFPrototype: advance wght=500 |
| advance | HB | 21 | 19 | 0.16 | 0.10 | 0.99 | AdobeVFPrototype: advance wght=500 |
| autohint | FT | 18 | 0 | 1.16 | 0.86 | 1.37 | AdobeVFPrototype: autohint 16px light |
| bitmap | FT | 1 | 0 | 1.25 | 1.25 | 1.25 | EBDT (built, 200 glyphs): bitmap pixels 16 ppem |
| bitmap | HB | 12 | 8 | 0.41 | 0.30 | 0.65 | NotoColorEmoji.subset: bitmap data 16 ppem |
| box | HB | 3 | 0 | 1.80 | 0.90 | 3.08 | SourceSerifVariable-Roman: box wght=500 |
| cid  | FT | 1 | 0 | 0.60 | 0.60 | 0.60 | SourceHanSans-Regular_subset: cid |
| cid (no | FT | 1 | 0 | 925.72 | 925.72 | 925.72 | SourceHanSans-Regular_subset: cid (no index) |
| cmap | FT | 18 | 0 | 1.19 | 1.05 | 1.38 | extra/amstelvar: cmap |
| cmap | HB | 18 | 0 | 1.03 | 0.82 | 1.42 | extra/source-han: cmap |
| color glyph | HB | 9 | 0 | 1.25 | 0.77 | 2.58 | chromacheck-svg: color glyph extents |
| COLRv0 | FT | 8 | 0 | 1.22 | 0.60 | 5.27 | test_glyphs-glyf_colr_1: COLRv0 layers |
| COLRv0 | HB | 3 | 0 | 1.13 | 0.52 | 1.95 | test_glyphs-glyf_colr_1: COLRv0 layers |
| COLRv1 | FT | 3 | 0 | 1.01 | 0.80 | 1.31 | extra/color-cff: COLRv1 paint |
| COLRv1 | HB | 3 | 0 | 0.55 | 0.51 | 0.58 | extra/color-cff: COLRv1 paint |
| first shaping | HB | 21 | 5 | 0.71 | 0.05 | 2.78 | Amiri-Regular: first shaping fa-thelittleprince.txt |
| glyph color | HB | 9 | 0 | 2.41 | 1.83 | 3.99 | NotoColorEmoji.subset: glyph color format |
| glyph extents | HB | 4 | 0 | 0.88 | 0.74 | 0.97 | SourceHanSans-Regular_subset: glyph extents |
| glyph from | HB | 2 | 0 | 2.80 | 2.55 | 3.07 | NotoSerifMyanmar-Regular: glyph from name |
| glyph names | HB | 2 | 1 | 0.29 | 0.13 | 0.65 | NotoSerifMyanmar-Regular: glyph names |
| location | FT | 6 | 1 | 4.57 | 0.07 | 115.97 | RobotoFlex-Variable: location wght=500 |
| location | HB | 6 | 2 | 1.14 | 0.08 | 8.03 | RobotoFlex-Variable: location wght=500 |
| MATH | HB | 1 | 1 | 0.16 | 0.16 | 0.16 | extra/stix-math: MATH constants |
| open | FT | 4 | 2 | 0.49 | 0.34 | 0.65 | SourceHanSans-Regular_subset: open (FreeType) |
| open | HB | 4 | 1 | 0.62 | 0.41 | 1.02 | SourceHanSans-Regular_subset: open (HarfBuzz) |
| outline 48px | FT | 12 | 0 | 1.01 | 0.50 | 2.33 | RobotoFlex-Variable: outline 48px wght=500 |
| outline 48px | HB | 12 | 0 | 1.42 | 1.10 | 3.00 | RobotoFlex-Variable: outline 48px wght=500 |
| outline unscaled | FT | 25 | 2 | 1.01 | 0.19 | 4.19 | extra/source-serif: outline unscaled sampled |
| outline unscaled | HB | 12 | 0 | 1.37 | 1.02 | 2.82 | RobotoFlex-Variable: outline unscaled wght=500 |
| preprocess | HB | 3 | 2 | 0.21 | 0.10 | 0.89 | SourceHanSans-Regular_subset: preprocess |
| raster | FT | 39 | 1 | 0.79 | 0.46 | 1.30 | AdobeVFPrototype: raster 12px |
| shaping | HB | 22 | 0 | 1.49 | 0.67 | 2.31 | NotoNastaliqUrdu-Regular: shaping fa-thelittleprince.txt |
| subset | HB | 6 | 0 | 1.08 | 0.55 | 1.61 | Roboto-Regular: subset (42 glyphs, retain-gids) |
| subset prepared | HB | 6 | 0 | 0.86 | 0.72 | 1.12 | Roboto-Regular: subset prepared (42 glyphs, retain-gids) |
| subset range | HB | 60 | 0 | 1.02 | 0.55 | 1.85 | SourceSansPro-Regular.otf: subset unicode range 10, retain-gids |
| SVG | HB | 2 | 0 | 0.57 | 0.54 | 0.61 | extra/color-svg: SVG documents |
| Unicode | HB | 1 | 0 | 1.05 | 1.05 | 1.05 | perf/texts: Unicode properties (1682970 characters) |
| v advance | HB | 5 | 0 | 0.76 | 0.59 | 1.09 | Comfortaa-Regular-new: v advance |
| v origin | HB | 5 | 0 | 1.72 | 1.59 | 1.89 | RobotoFlex-Variable: v origin |
| vertical advance | HB | 1 | 0 | 0.57 | 0.57 | 0.57 | extra/source-han: vertical advance |

### リンク時最適化のビルド

| 処理 | 相手 | 項目数 | 届いた数 | 平均 | 最小 | 最大 | 最大の項目 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| advance | FT | 21 | 19 | 0.11 | 0.07 | 1.13 | AdobeVFPrototype: advance wght=500 |
| advance | HB | 21 | 19 | 0.14 | 0.10 | 0.93 | AdobeVFPrototype: advance wght=500 |
| autohint | FT | 18 | 0 | 1.14 | 0.80 | 1.50 | NotoNastaliqUrdu-Regular: autohint 16px light |
| bitmap | FT | 1 | 0 | 1.13 | 1.13 | 1.13 | EBDT (built, 200 glyphs): bitmap pixels 16 ppem |
| bitmap | HB | 12 | 12 | 0.22 | 0.14 | 0.43 | NotoColorEmoji.subset: bitmap data 16 ppem |
| box | HB | 3 | 0 | 1.76 | 0.94 | 2.80 | SourceSerifVariable-Roman: box wght=500 |
| cid  | FT | 1 | 0 | 0.59 | 0.59 | 0.59 | SourceHanSans-Regular_subset: cid |
| cid (no | FT | 1 | 0 | 980.50 | 980.50 | 980.50 | SourceHanSans-Regular_subset: cid (no index) |
| cmap | FT | 18 | 1 | 0.85 | 0.15 | 1.08 | extra/stix-math: cmap |
| cmap | HB | 18 | 0 | 0.81 | 0.67 | 1.15 | extra/source-han: cmap |
| color glyph | HB | 9 | 0 | 1.05 | 0.58 | 2.19 | chromacheck-svg: color glyph extents |
| COLRv0 | FT | 8 | 0 | 0.91 | 0.58 | 1.76 | test_glyphs-glyf_colr_1: COLRv0 layers |
| COLRv0 | HB | 3 | 1 | 0.46 | 0.29 | 0.66 | test_glyphs-glyf_colr_1: COLRv0 layers |
| COLRv1 | FT | 3 | 0 | 0.87 | 0.71 | 1.12 | extra/color-cff: COLRv1 paint |
| COLRv1 | HB | 3 | 3 | 0.48 | 0.44 | 0.50 | extra/color-cff: COLRv1 paint |
| first shaping | HB | 21 | 6 | 0.66 | 0.04 | 2.56 | Amiri-Regular: first shaping fa-thelittleprince.txt |
| glyph color | HB | 9 | 0 | 1.39 | 0.96 | 2.56 | NotoColorEmoji.subset: glyph color format |
| glyph extents | HB | 4 | 0 | 0.88 | 0.79 | 0.96 | SourceHanSans-Regular_subset: glyph extents |
| glyph from | HB | 2 | 0 | 2.76 | 2.57 | 2.96 | NotoSerifMyanmar-Regular: glyph from name |
| glyph names | HB | 2 | 1 | 0.26 | 0.12 | 0.60 | NotoSerifMyanmar-Regular: glyph names |
| location | FT | 6 | 2 | 3.69 | 0.05 | 100.84 | RobotoFlex-Variable: location wght=500 |
| location | HB | 6 | 2 | 0.93 | 0.06 | 6.98 | RobotoFlex-Variable: location wght=500 |
| MATH | HB | 1 | 1 | 0.05 | 0.05 | 0.05 | extra/stix-math: MATH constants |
| open | FT | 4 | 2 | 0.47 | 0.34 | 0.64 | SourceHanSans-Regular_subset: open (FreeType) |
| open | HB | 4 | 1 | 0.58 | 0.42 | 0.86 | SourceHanSans-Regular_subset: open (HarfBuzz) |
| outline 48px | FT | 12 | 0 | 0.97 | 0.54 | 2.22 | RobotoFlex-Variable: outline 48px wght=500 |
| outline 48px | HB | 12 | 0 | 1.34 | 0.99 | 2.72 | RobotoFlex-Variable: outline 48px wght=500 |
| outline unscaled | FT | 25 | 4 | 0.88 | 0.20 | 2.27 | RobotoFlex-Variable: outline unscaled wght=500 |
| outline unscaled | HB | 12 | 0 | 1.30 | 0.97 | 2.59 | RobotoFlex-Variable: outline unscaled wght=500 |
| preprocess | HB | 3 | 2 | 0.21 | 0.10 | 0.82 | SourceHanSans-Regular_subset: preprocess |
| raster | FT | 39 | 2 | 0.78 | 0.43 | 1.20 | AdobeVFPrototype: raster 12px |
| shaping | HB | 22 | 0 | 1.46 | 0.70 | 2.10 | NotoNastaliqUrdu-Regular: shaping fa-thelittleprince.txt |
| subset | HB | 6 | 0 | 1.01 | 0.53 | 1.57 | Roboto-Regular: subset (2322 characters) |
| subset prepared | HB | 6 | 0 | 0.84 | 0.73 | 1.09 | Roboto-Regular: subset prepared (42 glyphs, retain-gids) |
| subset range | HB | 60 | 0 | 0.97 | 0.52 | 1.72 | SourceSansPro-Regular.otf: subset unicode range 10, retain-gids |
| SVG | HB | 2 | 2 | 0.43 | 0.37 | 0.50 | extra/color-svg: SVG documents |
| Unicode | HB | 1 | 0 | 0.57 | 0.57 | 0.57 | perf/texts: Unicode properties (1682970 characters) |
| v advance | HB | 5 | 3 | 0.42 | 0.34 | 0.55 | Comfortaa-Regular-new: v advance |
| v origin | HB | 5 | 0 | 1.20 | 1.12 | 1.27 | RobotoFlex-Variable: v origin |
| vertical advance | HB | 1 | 1 | 0.34 | 0.34 | 0.34 | extra/source-han: vertical advance |

## 限界

- 二つのビルドは別の時刻に測ったので、ビルド間の差には Mac の混み具合の違いが入りうる。一つのビルドの中の三者の比は、交互に動かしたので、この影響を受けにくい。
- `cid (no index)` は、索引を作らない経路を意図して測る項目であり、索引を持つ FreeType と同じ処理ではない。
- `location` は、`sofel` では座標の計算を終えるまでを、FreeType では同じ座標の再設定を測る。FreeType は、座標が前と同じなら計算を省く。
- C のライブラリは `-O2` でビルドした。`-O3` や CPU を指定したビルドとは比べていない。

## 参考文献

- [P1] `sofel` の計測プログラム: [bench/src](../../bench/src)、コミットは上の表のとおり。
- [P2] HarfBuzz と FreeType のソース: [testdata.lock](../../testdata.lock) が固定するコミット。
