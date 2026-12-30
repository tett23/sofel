# シェーピングの初回計画構築と定常時の比較回数

Apple M1 Max、macOS 27.0、rustc 1.100.1 で、`675e3109` と HarfBuzz `3df40d9b` の同一出力を前提に、固定 4 入力の計画構築、初回シェーピング全体、定常時のシェーピングを分けて測る。
計画構築は先頭の非空行で文字列属性を推測し、同じフォントで新規計画を 64 個ずつ交互に構築した。HarfBuzz は `hb_shape_plan_create` を使った。計画の破棄は別の区間で測った。

| フォント | sofel の計画構築サイクル数 | HB の計画構築サイクル数 | HB 比 |
| --- | ---: | ---: | ---: |
| Roboto | 37,085 | 6,042 | 6.12 |
| Noto Sans Devanagari | 59,112 | 12,269 | 4.80 |
| Gulzar | 1,413,349 | 11,608 | 122.91 |
| Noto Sans Duployan | 963,054 | 15,271 | 62.34 |

表は 3 プロセスの中央値である。両実装で計画の構築時と適用時に準備する処理の範囲が異なる。計画単独の比をシェーピング全体の比には使わない。

| フォント | 初回シェーピングの HB 比 | 定常シェーピングの HB 比 |
| --- | ---: | ---: |
| Roboto | 1.492 | 1.322 |
| Noto Sans Devanagari | 0.561 | 1.512 |
| Gulzar | 1.460 | 1.085 |
| Noto Sans Duployan | 1.586 | 1.529 |

比は 3 反復のサイクル数比の中央値である。初回は先頭行で face の準備から出力まで、定常時は計画を再利用し入力全行の出力を測った。Duployan の計画構築だけを採取するため先頭行に絞った CPU サンプリングを試したが、処理が短くスタックを取得できなかった。Gulzar の定常時のプロファイルには実際の計測区間が含まれた。
計画単独の計測を省いた別の 3 反復でも、定常時の HB 比は Roboto 1.311、Devanagari 1.477、Gulzar 1.102、Duployan 1.536 だった。[初回・定常だけの再計測](../research/2026-12-30-hb-ft-2x/raw/shape-diagnostics-steady-summary.tsv)。

## 定常照合の計数

診断 feature を有効にしたビルドで固定 4 入力の全行を実行した。診断の有無による出力差と HB との出力差は 4 入力ですべて 0 だった。

| フォント | 行数 | lookup 呼出 | digest 棄却 | backtrack 比較 | backtrack 位置 0 で失敗 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Roboto | 1,893 | 0 | 0 | 0 | 0 |
| Noto Sans Devanagari | 10,000 | 8,503 | 0 | 5,702 | 5,457 |
| Gulzar | 923 | 129,275 | 49,938,610 | 6,964,887 | 6,835,704 |
| Noto Sans Duployan | 27 | 618,450 | 10,831,545 | 34,817,779 | 1,729,816 |

lookup 呼出は計装した経路での数である。compiled trie と u16 経路の規則候補総数や、lookup と subtable ごとの失敗理由は計数できていない。Gulzar と Duployan で backtrack 失敗位置の分布が異なるため、次の試行では対象階層を明確にして先頭条件の反復と失敗境界を採取する。

[3 反復の集計](../research/2026-12-30-hb-ft-2x/raw/shape-diagnostics-plan-summary.tsv)、[第 1 反復](../research/2026-12-30-hb-ft-2x/raw/shape-diagnostics-plan-1.tsv)、[第 2 反復](../research/2026-12-30-hb-ft-2x/raw/shape-diagnostics-plan-2.tsv)、[第 3 反復](../research/2026-12-30-hb-ft-2x/raw/shape-diagnostics-plan-3.tsv)、[診断の計数](../research/2026-12-30-hb-ft-2x/raw/shape-diagnostics-counts.tsv)、[Gulzar の計時経路のプロファイル](../research/2026-12-30-hb-ft-2x/raw/shape-diagnostics-steady-timed-profile.txt)。
