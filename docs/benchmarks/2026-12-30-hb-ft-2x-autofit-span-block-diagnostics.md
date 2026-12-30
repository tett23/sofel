# autofit で順序を維持したまま除外できる区間比較

2026-12-30、Apple M1 Max、macOS 27.0、rustc 1.100.1。点と辺を縮小した版の Latin linker で、元順序の連続した 8 または 16 span をまとめて除外できる場合を数えた。リンクやタイブレークの処理は変えていない。9 フォントの normal/light で両軸を検査し、全点・タグ・advance・エラーの SHA-256 は従来版と一致した。release と debug の 36 行の計数も完全一致した。

| 候補 | 元の span 比較 | 除外できる比較 | ブロック準備の要素数 | ブロック判定数 |
| --- | ---: | ---: | ---: | ---: |
| 8 要素 | 283,740 | 14,663（5.17%） | 72,240 | 71,386 |
| 16 要素 | 283,740 | 11,952（4.21%） | 72,240 | 69,732 |

元の比較 283,740 回の内訳は位置の不一致 72,363、重なりの長さによる不一致 97,158、候補成立 114,219。準備、ブロックの判定、残る比較の回数を足した単純な見積もりは 8 要素で 412,703、16 要素で 413,760。各操作の CPU コストは異なるが、固定入力では除外できる比較が少ないため、最適化本体は実装を見送った。Noto Nastaliq Urdu では 8 要素で 20.6～27.1% を除外できる条件があったが、元の比較数は normal 5,899 回、light 2,779 回だった。

Roboto の別個の 10 秒反復では、実行回数が normal で通常版 473 回・診断版 470 回、light で 647 回・585 回だった。診断版の CPU サンプルでは `link_segments` がトップスタックに 285 標本現れた。計数版の経過時間と CPU スタックは診断費の観察に使い、実装していない最適化の速度としては扱わない。

- [release の全計数](../research/2026-12-30-hb-ft-2x/raw/autofit-span-diagnostic-release.tsv)、[全点のハッシュ](../research/2026-12-30-hb-ft-2x/raw/autofit-span-diagnostic-release.sha256)、[集計](../research/2026-12-30-hb-ft-2x/raw/autofit-span-diagnostic-summary.json)
- [診断版の CPU プロファイル](../research/2026-12-30-hb-ft-2x/raw/autofit-span-diagnostic-cpu.txt)と[通常版を取得した先行比較](2026-12-30-hb-ft-2x-compact-autofit-points-and-edges.md)
- [計数用の差分](../research/2026-12-30-hb-ft-2x/autofit-span-diagnostic-trial.patch)
