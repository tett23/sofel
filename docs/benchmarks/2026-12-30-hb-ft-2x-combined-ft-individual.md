# 直接ラスタと compact autofit の個別比較

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。`675e3109` に [直接ラスタ](../research/2026-12-30-hb-ft-2x/direct-raster-trial.patch)と [compact autofit](../research/2026-12-30-hb-ft-2x/compact-autofit-points-edges-trial.patch)を重ねた。対照と試行は fat LTO、1 codegen unit、同じ HarfBuzz `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372`、FreeType `37515cf56ba3349656049edbed89ffc6f6466f2d` と同じ `bench-c` を使った。[結合差分](../research/2026-12-30-hb-ft-2x/combined-ft-individual-trial.patch)は固定基準に `patch -p1` で適用できる形に保存した。

双方の `--once` は終了コード 0 で、進捗と失敗を記す stderr は 399 行でバイト一致した。これはベンチマーク内で比較する出力を検査した結果であり、参照との `Compare::No` 項目のバイト同等性を示すものではない。先行の [autofit 全 glyph の点・タグ・advance・失敗照合](2026-12-30-hb-ft-2x-compact-autofit-points-and-edges.md)と[直接ラスタの画素照合](2026-12-30-hb-ft-2x-direct-raster.md)は別々の試行の結果である。

隔離版の関連テストでは `sofel-raster --test points` が 2/2 件通り、60,000 random outline を含む。`sofel-outline --lib autofit` は 12 件中 `adr0172_i6_adr0174_i2_face_loads_reuse_the_slot` が 60 秒を超えたため中断し、その 1 件を除く 11/11 件を 5.49 秒で再実行して通した。中断した 1 件を成功とは数えない。[実行コマンドと結果](../research/2026-12-30-hb-ft-2x/raw/sofel-0309-test-results.txt)を保存した。

## 全 387 項目

各項目を 150 ms 目安で、対照→試行、試行→対照、対照→試行の順に各 3 プロセスで測った。各プロセス内の最良サイクル数・命令数・経過時間を記録し、同じ項目の 3 プロセス中央値から前後比を求め、項目間を幾何平均した。参照比 0.50 以下の件数は、その項目で FreeType 又は HarfBuzz の参照を実行した場合だけ数えた。

| 項目 | 数 | 自前サイクル数の試行/対照 | 命令数の試行/対照 | 時間の試行/対照 | FreeType 比 ≤0.50 | HarfBuzz 比 ≤0.50 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 全件 | 387 | 0.9461 | 0.9444 | 0.8952 | 28/157 → 41/157 | 52/253 → 54/253 |
| raster | 39 | 0.6811 | 0.6492 | 0.6413 | 1/39 → 14/39 | 対象なし |
| autohint | 18 | 0.8200 | 0.8418 | 0.7685 | 0/18 → 0/18 | 対象なし |
| その他 | 330 | 0.9912 | 0.9933 | 0.9390 | 27/100 → 27/100 | 52/253 → 54/253 |

raster と autohint は各々 39/39、18/18 項目で自前サイクル数が減った。その他 330 項目では 10% を超えるサイクル数の悪化が 4 件あり、いずれも sbix の glyph format 又は extents だった。全件で FreeType の参照比が 0.50 以下の項目は 41/157、HarfBuzz は 54/253 で、全項目で 2 倍という目標には達していない。

## 重点項目と測定負荷

`raster|autohint` の filter では color raster を含む 75 項目を別に 3 組測った。ここでは FreeType 比 0.50 以下が 1/63→17/63、raster 39 項目だけでは 1/39→17/39 だった。全 387 項目の同じ raster 39 項目は 1/39→14/39 であり、件数を混同しない。重点測定の一部は別に採った 0309 CPU sample と重なった可能性がある。親の最初の 0310 sample は全件測定の第 1 対照プロセスの先頭に数秒重なった可能性がある。後続の全件測定に親の sample は併走させなかった。項目間の時間比はシステム負荷で揺れるため、サイクル数と命令数を主に比較した。

同じ focus の別プロセスで採った CPU sample では、raster の対照は `BandView::line_general` を含む曲線描画が主経路で、試行は `Rasterizer::render_points` 内の `sweep_deltas` と `Canvas::cubic` が上位に移った。autohint は両側とも `load_auto_hinted` から `autofit::load` を経て CFF の `load_cff_at_accel` に入る経路が目立った。sample の標本数は raster 対照/試行 2,952/2,032、autohint 2,961/2,946 で異なり、標本数の差を性能比とみなさない。[raster 対照](../research/2026-12-30-hb-ft-2x/raw/combined-ft-individual-baseline-raster-profile.txt)と[試行](../research/2026-12-30-hb-ft-2x/raw/combined-ft-individual-trial-raster-profile.txt)、[autohint 対照](../research/2026-12-30-hb-ft-2x/raw/combined-ft-individual-baseline-autohint-profile.txt)と[試行](../research/2026-12-30-hb-ft-2x/raw/combined-ft-individual-trial-autohint-profile.txt)を保存した。

[全件の集計](../research/2026-12-30-hb-ft-2x/raw/sofel-0309-all-summary.txt)と[重点の集計](../research/2026-12-30-hb-ft-2x/raw/sofel-0309-focus-summary.txt)を保存した。生の TSV は `sofel-0309-{all,focus}-{baseline,trial}-{1,2,3}.tsv`、比較前の出力は `sofel-0309-{baseline,trial}-once.{out,err}` として [raw ディレクトリ](../research/2026-12-30-hb-ft-2x/raw/)に保存した。
