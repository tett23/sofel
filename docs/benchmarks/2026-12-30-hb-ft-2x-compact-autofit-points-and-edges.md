# 自動ヒンティングの点・辺・区間の表現を縮小する

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。固定基準 `675e3109` に `f904f055` の autofit 5 ファイルだけを適用した。このコミットは点表現 H1 と辺・区間の表現 H2 を含む。H1 単独の効果は計測していない。

9 フォントの normal/light に含まれる全 glyph を自前の対照と比較した。点・タグ・advance・エラーの出力の SHA-256 は両側とも `e9cd34071448242e4b0e8f6fe58978a8284b72c0bb9fa6b68cfba31e0312c6ee` で、両版の `--once` は終了コード 0 だった。sofel-outline の単体テスト 77 件も通った。

| 16 px の 9 フォント | 対照比サイクル数 | 対照比命令数 | FreeType に対するサイクル数比 |
| --- | ---: | ---: | ---: |
| normal | 0.8132 | 0.8450 | 1.153 → 0.935 |
| light | 0.8209 | 0.8404 | 1.131 → 0.932 |
| 全 18 項目 | 0.8170 | 0.8427 | 1.142 → 0.934 |

各版を交互に 3 プロセス実行し、同一項目の中央値を求め、項目間の幾何平均を示した。対照よりサイクル数が増えた項目は 0/18、FreeType 比 0.50 以下の項目は両側 0/18。経過時間の幾何平均は対照比 0.603 で、サイクル数の減少より大きかった。

Roboto だけを反復した `autohint-points --profile` の CPU サンプルでは、normal の `compute_segments` が 555/3,320→425/3,238、light の `GlyphHints::reload` が 684/3,330→366/3,244 標本だった。適合検査の一部で最初に参照実行体が足りず、通常 FT・HB と HB 付き FT の参照を揃え直した。Roboto subset・16 px に限定した適合テストは 11/11 件通った。フル corpus は時間がかかる 2 件を中断したため、全フォント・全 ppem の適合を完了したとは数えていない。

- [通常版](../research/2026-12-30-hb-ft-2x/raw/compact-autofit-base-1.tsv)と[変更版](../research/2026-12-30-hb-ft-2x/raw/compact-autofit-head-1.tsv)の第 1 反復、[全点のハッシュ](../research/2026-12-30-hb-ft-2x/raw/compact-autofit-head-points.sha)
- normal の [対照](../research/2026-12-30-hb-ft-2x/raw/compact-autofit-control-normal-profile.txt) と [試行](../research/2026-12-30-hb-ft-2x/raw/compact-autofit-trial-normal-profile.txt)、light の [対照](../research/2026-12-30-hb-ft-2x/raw/compact-autofit-control-light-profile.txt) と [試行](../research/2026-12-30-hb-ft-2x/raw/compact-autofit-trial-light-profile.txt)
- [Roboto subset の適合ログ](../research/2026-12-30-hb-ft-2x/raw/compact-autofit-conformance-roboto-subset-16px.txt)
- [試行差分](../research/2026-12-30-hb-ft-2x/compact-autofit-points-edges-trial.patch)
