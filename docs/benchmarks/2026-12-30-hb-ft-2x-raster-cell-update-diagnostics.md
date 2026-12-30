# ラスタ走査中に同じ差分セルを連続更新する回数

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。FT メトリクス主体の描画統合版に、`walk` の差分セルの計数をコンパイル時 feature で追加した。描画本体は従来の加算を使う。固定の 100、1,000、10,000 字の適用行は 5・40・440 で、draw/copy の位置と画素はすべて HB+FT と一致した。ラスタの単体 31 件と輪郭検査 2 件が通った。輪郭検査には random 60,000 例を含む。

| 文字数 | walk | add | 実効 index が重複した加算 | 連続した X ステップ | X/Y 切り替え |
| --- | ---: | ---: | ---: | ---: | ---: |
| 100 | 3,042 | 9,389 | 3,004 | 369 | 2,328 |
| 1,000 | 48,395 | 141,219 | 44,655 | 5,709 | 30,671 |
| 10,000 | 414,780 | 1,242,448 | 394,805 | 47,700 | 288,249 |

重複はすべて X の移動で、Y の移動と MASK wrap による重複は 0 件だった。各 add は 2 セルを更新するため、X の重複をまとめる場合の上限は、元のセル更新回数の 16.0%、15.8%、15.9% にあたる。命令数やサイクル数の削減率とは異なる。

1,000 字の非計時検査とは別の試行で、診断版の warm 5 回の中央値は 14.61 M サイクル、47.27 M 命令。既存の通常版 draw の warm 15 回の中央値は 7.20 M サイクル、24.34 M 命令だった。計測時刻は異なり、加算計数の費用の目安として扱う。診断版の CPU プロファイルでは `WalkTrace::add` がトップスタックに 322 標本、`WalkTrace::commit` が 251 標本現れた。

通常版の `render_points` のプロファイルに含まれる複数の命令位置は、差分セルのロードとストアに対応した。一方で座標計算の命令も入っており、関数全体の 1,117/2,726 標本をセル更新へ割り当てることはできない。最初の debug 版は 1,000 字の前処理が長く、100 字の計数後に release に切り替えて全 3 サイズを測った。

- [100 字](../research/2026-12-30-hb-ft-2x/raw/raster-cell-diagnostics-100.out)、[1,000 字](../research/2026-12-30-hb-ft-2x/raw/raster-cell-diagnostics-1000.out)、[10,000 字](../research/2026-12-30-hb-ft-2x/raw/raster-cell-diagnostics-10000.out) の計数
- [診断版の計時](../research/2026-12-30-hb-ft-2x/raw/raster-cell-diagnostics-cost-1000.out)、[CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/raster-cell-diagnostics-cpu.txt)、[通常版の命令位置の照合](../research/2026-12-30-hb-ft-2x/raw/raster-cell-diagnostics-instruction-map.txt)
- [診断差分](../research/2026-12-30-hb-ft-2x/raster-cell-diagnostics-trial.patch)
