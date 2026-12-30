# HarfBuzz と FreeType の 2 倍の性能に対する、五つの試行をまとめた後の位置（2026-12-30）

## 概要

この記録は、`sofel` の速さを HarfBuzz と FreeType の 2 倍にする試行のうち、五つの領域の変更を一つの枝にまとめて測ったものである。
比は `sofel` の CPU サイクル数を相手の CPU サイクル数で割った値であり、`0.50` 以下を「2 倍に届いた」と数える。

変更の前と後の両方にある 410 個の比較では、届いた数が 84 個から 316 個に増えた。
`sofel` のサイクル数は、両方にある 387 項目の幾何平均で 0.47 倍になった。
一つの項目を二つの相手と比べることも、どちらとも比べないこともあるので、項目の数と比較の数は違う。
変更の後だけにある項目も含めると、495 個の比較のうち 348 個が届いた。
変更の前に届いていて、後に届かなくなった比較は無い。

2 倍には、まだ全体では届いていない。
文字組みは 22 個の比較のうち 1 個、自動ヒントは 18 個のうち 0 個、TrueType 命令は 10 個のうち 0 個しか届いていない。

## 測定経路

```mermaid
flowchart LR
  Data["同じフォントと同じ入力"] --> S["sofel（変更の前、または後）"]
  Data --> F["FreeType（C の API）"]
  Data --> H["HarfBuzz（C の API）"]
  S --> R["一つのプロセスの中で短い組を交互に動かす"]
  F --> R
  H --> R
  R --> M["組ごとの最小のサイクル数、命令数、経過時間"]
  M --> B["2 回の実行の小さいほうを採る"]
```

## 環境と方法

計測は、ほかの作業が動いている Mac で行った。
計測の前後に見た load average は 269 から 525 で、論理 CPU は 10 個である。
サイクル数を比の指標とし、三者を交互に動かして最小の組の値を採った。
変更の前と後のそれぞれを 2 回測り、項目と相手ごとに小さいほうの値を使った。

| 項目 | 値 |
| --- | --- |
| 変更の前の `sofel` | `f3cda04e`（計測プログラムだけを直した枝 `poc/2x-base` の `632659db`） |
| 変更の後の `sofel` | 枝 `poc/hb-ft-2x` の `b49581cc` |
| HarfBuzz | `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`（`-O2`） |
| FreeType | `37515cf56ba3349656049edbed89ffc6f6466f2d`（`-O2`） |
| CPU とメモリ | Apple M1 Max、64 GiB |
| OS | macOS 27.0 |
| コンパイラ | `rustc` 1.99.1、Apple clang 21.0.0 |
| ビルド | リンク時最適化（`lto=fat`、`codegen-units=1`、`panic=abort`）。前と後で同じ |
| 1 項目の計測時間 | 250 ms、最低 3 組、3 本を並行 |

変更の後の `sofel` は、`sofel-bench --once` を終了コード 0 で終えた。
このモードは、計測の対象を一度ずつ動かして、結果の値かハッシュを比べる。

### 前の記録から変えたこと

計測の方法は、[2026-12-29 の記録](2026-12-29-hb-ft-2x-baseline.md)から次の点を変えた。

- **ハッシュを計測から外した:** 前の記録では、サブセット化の項目が、出力全体のハッシュを両側とも計測に含んでいた。この記録では長さだけを読む。変更の前と後の両方に当てはめた。
- **索引を計測の外で作る:** 変更の後では、`ColorIndex`、`BitmapTables`、`CmapIndex` を計測の外で作る。HarfBuzz と FreeType が、face の中に同じ役割の索引を持つためである。変更の前の `sofel` には、これらの索引が無い。
- **項目を足した:** 変更の後には、索引を使わない `cmap (no index)`、描画しない `load`、FreeType と比べる `native hint` がある。
- **作業場を使い回す:** 変更の後の `box wght=500` は、作業場を渡し続ける。

cmap、色の形式、COLR、ビットマップの項目の差には、索引を作る時間が入っていない。

## 結果

表の「届いた数」は比が `0.50` 以下の比較の数、「平均」は幾何平均である。
「—」は、変更の前に比較が無いことを示す。

| 処理 | 相手 | 前の届いた数 | 前の平均 | 後の届いた数 | 後の平均 | 後の最大 | 後の最大の項目 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| advance | FT | 19 / 21 | 0.11 | 21 / 21 | 0.12 | 0.50 | SourceSerifVariable-Roman: advance wght=500 |
| advance | HB | 19 / 21 | 0.14 | 21 / 21 | 0.14 | 0.38 | AdobeVFPrototype: advance wght=500 |
| autohint | FT | 0 / 18 | 1.13 | 0 / 18 | 0.75 | 0.90 | Comfortaa-Regular-new: autohint 16px normal |
| bitmap | FT | 0 / 1 | 1.14 | 1 / 1 | 0.40 | 0.40 | EBDT (built, 200 glyphs): bitmap pixels 16 ppem |
| bitmap | HB | 12 / 12 | 0.21 | 12 / 12 | 0.14 | 0.27 | NotoColorEmoji.subset: bitmap data 16 ppem |
| box | HB | 0 / 3 | 1.75 | 2 / 3 | 0.48 | 0.64 | SourceSerifVariable-Roman: box wght=500 |
| cid | FT | 0 / 1 | 0.55 | 0 / 1 | 0.54 | 0.54 | SourceHanSans-Regular_subset: cid |
| cid (no index) | FT | 0 / 1 | 845.50 | 0 / 1 | 893.55 | 893.55 | SourceHanSans-Regular_subset: cid (no index) |
| cmap | FT | 0 / 18 | 0.97 | 18 / 36 | 0.24 | 1.11 | RobotoFlex-Variable: cmap (no index) |
| cmap | HB | 0 / 18 | 0.82 | 18 / 36 | 0.20 | 1.16 | extra/source-han: cmap (no index) |
| color glyph extents | HB | 0 / 9 | 1.04 | 7 / 9 | 0.40 | 0.89 | test_glyphs-glyf_colr_1: color glyph extents |
| COLRv0 | FT | 0 / 8 | 0.90 | 4 / 8 | 0.43 | 0.56 | TwemojiMozilla.subset: COLRv0 raster 12px |
| COLRv0 | HB | 1 / 3 | 0.45 | 3 / 3 | 0.12 | 0.14 | TwemojiMozilla.subset: COLRv0 paint |
| COLRv1 | FT | 0 / 3 | 0.90 | 1 / 3 | 0.47 | 0.51 | extra/color-cff: COLRv1 paint |
| COLRv1 | HB | 2 / 3 | 0.48 | 3 / 3 | 0.25 | 0.28 | noto_handwriting-glyf_colr_1: COLRv1 paint |
| first shaping | HB | 6 / 21 | 0.66 | 6 / 21 | 0.56 | 1.98 | Amiri-Regular: first shaping fa-thelittleprince.txt |
| glyph color format | HB | 0 / 9 | 1.37 | 9 / 9 | 0.09 | 0.23 | chromacheck-svg: glyph color format |
| glyph extents | HB | 0 / 4 | 0.90 | 3 / 4 | 0.45 | 0.54 | SourceSansPro-Regular: glyph extents |
| glyph from name | HB | 0 / 2 | 2.86 | 2 / 2 | 0.14 | 0.20 | NotoSerifMyanmar-Regular: glyph from name |
| glyph names | HB | 1 / 2 | 0.27 | 1 / 2 | 0.26 | 0.59 | NotoSerifMyanmar-Regular: glyph names |
| load | FT | — | — | 32 / 39 | 0.42 | 0.55 | RobotoFlex-Variable: load 24px wght=500 |
| location | FT | 2 / 6 | 3.70 | 2 / 6 | 2.23 | 27.89 | RobotoFlex-Variable: location wght=500 |
| location | HB | 2 / 6 | 0.93 | 3 / 6 | 0.55 | 2.28 | SourceSerifVariable-Roman: location wght=500 |
| MATH | HB | 1 / 1 | 0.05 | 1 / 1 | 0.05 | 0.05 | extra/stix-math: MATH constants |
| native hint | FT | — | — | 0 / 10 | 0.65 | 0.94 | Comfortaa-Regular-new: native hint 16px light |
| open | FT | 2 / 4 | 0.47 | 4 / 4 | 0.16 | 0.36 | AdobeVFPrototype: open (FreeType) |
| open | HB | 1 / 4 | 0.58 | 4 / 4 | 0.35 | 0.43 | AdobeVFPrototype: open (HarfBuzz) |
| outline 48px | FT | 0 / 12 | 0.97 | 11 / 12 | 0.36 | 0.52 | RobotoFlex-Variable: outline 48px wght=500 |
| outline 48px | HB | 0 / 12 | 1.36 | 7 / 12 | 0.51 | 0.72 | SourceSerifVariable-Roman: outline 48px wght=500 |
| outline unscaled | FT | 4 / 25 | 0.88 | 24 / 25 | 0.30 | 0.55 | RobotoFlex-Variable: outline unscaled wght=500 |
| outline unscaled | HB | 0 / 12 | 1.30 | 7 / 12 | 0.47 | 0.68 | SourceSerifVariable-Roman: outline unscaled wght=500 |
| preprocess | HB | 2 / 3 | 0.20 | 3 / 3 | 0.18 | 0.47 | SourceHanSans-Regular_subset: preprocess |
| raster | FT | 1 / 39 | 0.77 | 39 / 39 | 0.38 | 0.48 | NotoNastaliqUrdu-Regular: raster 12px |
| shaping | HB | 0 / 22 | 1.45 | 1 / 22 | 0.80 | 1.27 | extra/arabic: shaping role-default-und |
| subset | HB | 1 / 6 | 0.99 | 4 / 6 | 0.42 | 0.71 | SourceHanSans-Regular_subset: subset (2322 characters) |
| subset prepared | HB | 0 / 6 | 0.77 | 6 / 6 | 0.39 | 0.43 | NotoNastaliqUrdu-Bold: subset prepared (5 glyphs, retain-gids) |
| subset range | HB | 2 / 60 | 0.99 | 54 / 60 | 0.38 | 0.70 | SourceSansPro-Regular.otf: subset unicode range 10, retain-gids |
| SVG | HB | 2 / 2 | 0.43 | 2 / 2 | 0.42 | 0.48 | extra/color-svg: SVG documents |
| Unicode | HB | 0 / 1 | 0.57 | 1 / 1 | 0.26 | 0.26 | perf/texts: Unicode properties (1682970 characters) |
| v advance | HB | 3 / 5 | 0.42 | 5 / 5 | 0.29 | 0.38 | Comfortaa-Regular-new: v advance |
| v origin | HB | 0 / 5 | 1.18 | 5 / 5 | 0.28 | 0.30 | Comfortaa-Regular-new: v origin |
| vertical advance | HB | 1 / 1 | 0.40 | 1 / 1 | 0.36 | 0.36 | extra/source-han: vertical advance |

生のデータは [base1.tsv](2026-12-30-hb-ft-2x-trials/base1.tsv)、[base2.tsv](2026-12-30-hb-ft-2x-trials/base2.tsv)、[merged1.tsv](2026-12-30-hb-ft-2x-trials/merged1.tsv)、[merged2.tsv](2026-12-30-hb-ft-2x-trials/merged2.tsv) にある。
2 回の値は [best.sh](2026-12-30-hb-ft-2x-trials/best.sh) でまとめ、[summarize.sh](2026-12-30-hb-ft-2x-trials/summarize.sh) で集計した。

### 遅くなった項目

次の項目は、`sofel` のサイクル数が 5% より多く増え、命令数も増えた。

| 項目 | サイクル | 命令数 |
| --- | ---: | ---: |
| advance（18 書体） | 1.18〜1.21 倍 | 1.12〜1.13 倍 |
| HVAR item delta（2 書体、4 項目） | 1.21〜1.35 倍 | 1.31〜1.45 倍 |
| outlines new（4 書体） | 1.06〜1.12 倍 | 1.11〜1.19 倍 |
| preprocess（Roboto） | 1.30 倍 | 1.31 倍 |
| native hint 16px first load（Nastaliq） | 1.22 倍 | 1.13 倍 |
| first shaping fa-words（Nastaliq、Gulzar） | 1.07〜1.08 倍 | 1.05〜1.09 倍 |

このうち HarfBuzz か FreeType と比べる advance、preprocess、first shaping では、2 倍に届いた比較の数は減っていない。

## 限界

- 計測の間の負荷が高い。変更の後の 2 回の実行では、495 個の比較のうち 106 個で比が 10% より大きく違い、22 個で `0.50` の内と外が入れ替わった。`0.50` に近い比較の合否は確かではない。
- 前と後は別の時刻に測った。`sofel` のサイクル数の前後の比には、Mac の混み具合の違いが入りうる。
- 一致試験（`sofel-conformance`）は、まとめた枝では動かしていない。ラスタライズ、サブセット化、輪郭の枝では、関係する一致試験を動かし、`adr0180_tt_limits` のほかは合格した。カラーグリフと文字組みの枝で一致試験を動かした記録は、確かめていない。`adr0180_tt_limits` は実時間 0.1 秒の上限で落ち、変更の前の実行ファイルでも同じく落ちた。
- 速さは aarch64 だけで測った。
- `cid (no index)` は、索引を持つ FreeType とは同じ処理ではない。`location wght=500` では、FreeType は座標が前と同じなら計算を省く。

## 参考文献

- [P1] `sofel` の計測プログラム: [bench/src](../../bench/src)、コミットは上の表のとおり。
- [P2] HarfBuzz と FreeType のソース: [testdata.lock](../../testdata.lock) が固定するコミット。
- [P3] 試行ごとの記録: [bench/2x/notes](../../bench/2x/notes/)。
