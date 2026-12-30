# ADR 0310: 自動ヒンティングの区間比較を順序保持ブロックで診断する

Status: proposed

## 文脈

[root ADR 0304](0304-experiment-compact-autofit-points-and-edges.md) の H1+H2 は 18 項目のサイクル数を対照比 0.817 に下げたが、FreeType 比は 0.934 である。
次の候補は、既に方向別に抽出した Span の連続ブロックを、比較順序を変えずに除外する方法とする。
まず除外可能な比較数と準備費を診断し、索引や最適化の実装は別の ADR で決める。

## 調査した事項

H1+H2 の隔離版 `.worktrees/hb-ft-2x-autofit-point/crates/sofel-outline/src/autofit/hints.rs:260` の `Span::collect` は元の segment 順を維持して方向別に抽出する。
同ファイルの `overlap` は位置と重なり長を比較する。
`latin.rs:1133` は抽出した全 Span を各 major segment に対して走査し、1157 行と 1161 行の score 更新は厳密な `<` である。
同点の候補を並べ替えるとリンクが変わる可能性があり、幾何条件だけを使う除外でも残る候補の順序を保つ必要がある。

normal の試行プロファイルは全 3,238 標本のうち reload が 441、Latin compute_segments が 425、Latin link_segments が 247、CJK link_segments が 85 だった。
light では全 3,244 標本のうち同順に 366、379、227、86 だった。
これらは Roboto 反復の記録であり、広い workload の費用割合と除外可能率は未確認である。
Latin link_segments 全体を消せても上限は normal 約 7.6%、light 約 7.0% で、この候補だけで 2 倍速に届くとは仮定しない。

## 実装すること

H1+H2 の隔離版を対照にして、計時用通常版と計数用診断版を別ビルドにする。
最初の診断対象は Latin linker に限定し、CJK の異なるリンク規則へ同じ除外を流用しない。
固定九フォントの normal/light 全 glyph に対し、Span 数、major segment 数、比較数、位置と重なりによる拒否数、score 更新数、同点数を数える。
フォント、モード、軸別に集計し、どのフォントが Latin linker を通るかも報告する。

診断では元の Span 列を連続する 8 個または 16 個のブロックとして別々に評価する。
各ブロックの位置最大値、min の最小値、max の最大値を一度求める。
位置最大値が要求位置未満、または `min(block_max, seg.max_coord) - max(block_min, seg.min_coord) < least` なら、全要素が overlap に失敗する候補として数える。
端の短いブロックも同じ規則で扱い、計算は i32 で行う。
元の全比較を必ず実行し、除外可能としたブロックに overlap 成功が一つもないことを検証する。

準備する要素数、ブロック判定数、残る要素比較数を記録し、全比較が減っても前払い費が増えるケースを残す。
診断領域は glyph と軸ごとに再構築し、保持容量と peak bytes を記録する。
無制限のイベント列は保存せず、固定項目の集計カウンターを使い、overflow を検出した診断は失敗とする。
CPU プロファイルと時間、cycles、instructions は診断コードをコンパイル時に外した通常版で採る。

## 実装しないこと

候補の並べ替え、実際の比較省略、score 枝刈り、Span の恒久キャッシュ、reload と compute_segments の変更は行わない。
CJK linker の変更、参照 FreeType の準備範囲変更、別の最適化との合成は含めない。

## 不変条件

- I1: 診断の有無で segment の score、link、serif、全輪郭点、タグ、advance、エラーと描画画像が一致する。
- I2: 除外可能としたブロックの全要素は、従来の overlap 判定で失敗する。
- I3: 元の比較順、同点時の選択、glyph と軸の状態分離を維持する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空、1 個、8/16 個の前後 | 同じ状態と正確なブロック計数 | I1, I2 |
| 位置境界、重なりが least と等しい、一つ不足、負座標 | 除外に成功候補を含めない | I2 |
| 同 score、複数の相互リンク候補、glyph と軸の切替 | 同じ link と serif と全出力 | I1, I3 |

## 受けいれ条件とテスト設計

A1 は `root_adr0310_i1_i3_*` で中間 segment 状態と全点を照合し、固定九フォントの両モードで既存の FreeType 照合結果が変わらないことを確認する。
A2 は `root_adr0310_i2_*` で境界例と全 glyph のブロック内全要素を検証する。
A3 は通常版の 18 項目を省略せず測り、全 FT 比較 workload のうち当該 linker を通る項目数を診断で分類し、適用外を改善対象に数えない。
計数のコマンド、固定入力一覧、ビルド識別子、容量、通常版の profiler とベンチマークを保存する。

## トレードオフと打切り

連続ブロックは順序を保つが、幾何的に離れた Span が混在すると除外できず、準備と判定が増える。
準備と残る比較を含めて削減を支持する入力が乏しい場合、または小さい glyph の負担が支配的な場合は診断で打ち切る。
計数だけから速度改善を主張せず、成功と負例を `docs/research/2026-12-30-hb-ft-2x/` に追記し、性能記録は `docs/benchmarks/` に新規保存する。

## 参考文献

- 調査コマンド: `sed -n '250,295p' .worktrees/hb-ft-2x-autofit-point/crates/sofel-outline/src/autofit/hints.rs`、`rg -n 'for span|score <' .worktrees/hb-ft-2x-autofit-point/crates/sofel-outline/src/autofit/latin.rs`。
- main の `docs/research/2026-12-30-hb-ft-2x/raw/compact-autofit-trial-normal-profile.txt:222–234` と `compact-autofit-trial-light-profile.txt:203–215`。
- main の `docs/benchmarks/2026-12-30-hb-ft-2x-compact-autofit-points-and-edges.md`。
