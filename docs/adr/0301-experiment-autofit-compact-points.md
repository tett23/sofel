# ADR 0301: 自動ヒンティングの点表現を縮小する隔離試行

Status: proposed {"depends":["docs/adr/0250-reuse-tt-hint-and-autohint-work-buffers.md"]}

## 文脈

FreeType 個別比較の自動ヒンティングは、2026-12-30 のベースラインで 18 項目すべて FreeType 比 0.50 を超えた。過去の `poc/2x-raster` の H1 試行は、点表現の縮小と点ごとの座標コピー削減により、変更前比 0.78〜0.92 のサイクル数を報告した。ただし元の生 TSV は現存せず、同じ改善が現在のベースラインで再現するか未確認である。

## 調査した事項

現行の `autofit::HintPoint` は座標と索引を含む構造体であり、`autofit::hint` は輪郭点を `scratch.points` から `x` と `y` にコピーし、`GlyphHints` へ取り込み、処理後に `scratch.points` へ書き戻す。先行コミット `f904f055` は H1 と H2 の両方を `autofit` の五ファイルに含むため、H1 単独には差分の分離が必要である。root [ADR 0258](0258-flat-hint-ir-and-zero-alloc-autofit.md) は広い IR 化とゼロ確保化を扱い、状態は `discarded` である。

## 実装すること

固定ベースラインの隔離コピーへ `f904f055` の H1 相当部分だけを分離して適用する。`HintPoint` の記録を小さくし、位置を軸ごとの作業配列へ置き、`OutlineRef` が元の輪郭点を直接読む。出所の保持と書き戻し順序は先行実装に合わせる。`Segment`、`Edge`、`Span` の縮小が混じった状態は root [ADR 0304](0304-experiment-compact-autofit-points-and-edges.md) の別試行として測る。

## 実装しないこと

H2 の区間と辺の縮小、N1/N2 の TrueType バイトコード変更、root [ADR 0258](0258-flat-hint-ir-and-zero-alloc-autofit.md) のフラット IR 化、およびフォントを跨ぐ結果キャッシュは対象外とする。

## 不変条件

- I1: 同一入力の H1 前後で全輪郭点、タグ、進行幅、およびエラー種別が一致する。
- I2: 同一入力と描画モードの FreeType 対応比較で、normal と light の照合条件を変えない。
- I3: キャッシュの有無、グリフ列の順序、およびフォントの切替えによって前グリフの作業状態が次へ漏れない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空輪郭と単一点 | 旧経路と点、タグ、進行幅、エラーが一致する | I1 |
| 複合グリフと多数点のグリフを交互に処理 | 作業領域を再利用しても全点が一致する | I1, I3 |
| normal と light の同一フォント全グリフ | 各モードで旧経路および FreeType と同じ照合結果を得る | I1, I2 |

## 受けいれ条件

- A1: `sofel-outline` と自動ヒンティングの既存適合テストが通る。
- A2: 自動ヒンティングの 18 項目を同じ入力、CPU 条件、ビルド設定の paired ベンチで前後測定し、各項目のサイクル比と FreeType 比を生ログに保存する。
- A3: 代表的な normal と light の CPU プロファイルを前後で採り、上位関数の変化を生ログに保存する。
- A4: 一致検査で全点、タグ、進行幅、エラーを照合し、不一致があれば性能改善として採用しない。

## テスト設計

既存の `sofel-outline` 自動ヒンティング適合テストを H1 前後で実行する。必要なら `root_adr0301_i1_i3_reused_autofit_points_match` を追加し、空輪郭、単一点、複合、フォント交替で旧経路と全点・タグ・進行幅・エラーを比較する。ベンチは既存 `bench` の normal/light 18 項目を同一条件で測り、`--once` の出力照合を先に通す。CPU プロファイルは固定 Roboto normal と light を対象とする。

## トレードオフ

小さい点表現と別配列はメモリ転送量を減らす一方、参照する配列が増える。先行値は非 LTO と LTO の条件が揃っていない可能性があるため、今回の採否は新たな同条件 paired 計測で決める。FreeType 比 0.50 の達成は本試行の前提にしない。

## 参考文献

- [2026-12-30 の性能調査](../research/2026-12-30-hb-ft-2x/README.md) と [baseline.tsv](../research/2026-12-30-hb-ft-2x/raw/baseline.tsv)
- [先行 H1 記録](../research/2026-12-30-hb-ft-2x/prior/raster.md)
- [現行コード](../../crates/sofel-outline/src/autofit/hints.rs)
- `f904f055`（`poc/2x-raster` の H1+H2 統合差分）
